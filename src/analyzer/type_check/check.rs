//! Expression and statement type checking.
//!
//! Contains all `check_*` functions for type-checking AST nodes,
//! `resolve_type()` for TypeExpr → Type conversion, and lifetime elision.

use crate::parser::ast::*;

use super::*;

// ═══ P1 (Compass §6.3): shape-aware tensor builtins — pure helpers ═══
// See docs/archive/TENSOR_SHAPE_CT_PLAN.md §1 + docs/archive/TENSOR_SHAPE_CT_B0_FINDINGS.md.

/// Extracts a positive integer literal usable as a tensor dimension.
fn int_literal_dim(e: &Expr) -> Option<u64> {
    match e {
        Expr::Literal {
            kind: LiteralKind::Int(v),
            ..
        } if *v > 0 => Some(*v as u64),
        _ => None,
    }
}

/// All call args are positive int literals → concrete dims (≥1 arg).
fn literal_args_dims(args: &[CallArg]) -> Option<Vec<Option<u64>>> {
    if args.is_empty() {
        return None;
    }
    args.iter()
        .map(|a| int_literal_dim(&a.value).map(Some))
        .collect()
}

/// `[2, 3]`-style array literal of positive int literals → concrete dims.
fn array_literal_dims(e: &Expr) -> Option<Vec<Option<u64>>> {
    if let Expr::Array { elements, .. } = e {
        if elements.is_empty() {
            return None;
        }
        elements
            .iter()
            .map(|el| int_literal_dim(el).map(Some))
            .collect()
    } else {
        None
    }
}

/// Concrete f64 tensor type (constructors default to f64 at runtime).
fn concrete_f64_tensor(dims: Vec<Option<u64>>) -> Type {
    Type::Tensor {
        element: Box::new(Type::F64),
        dims,
    }
}

/// Fully-known dims of a tensor type (`None` for dynamic/non-tensor).
fn concrete_dims(ty: &Type) -> Option<Vec<u64>> {
    if let Type::Tensor { dims, .. } = ty {
        if !dims.is_empty() && dims.iter().all(|d| d.is_some()) {
            return Some(dims.iter().filter_map(|d| *d).collect());
        }
    }
    None
}

/// Renders dims as `[2, 3]` for diagnostics.
fn dims_display(dims: &[Option<u64>]) -> String {
    let inner: Vec<String> = dims
        .iter()
        .map(|d| d.map_or("*".to_string(), |v| v.to_string()))
        .collect();
    format!("[{}]", inner.join(", "))
}

/// Returns true if every code path through `e` ends with a control-flow
/// terminator (`return`, `break`, `continue`) — i.e., execution does not
/// fall through past `e`. Used by branch-merge analysis (FJARR_LEAK
/// Phase 2 / E3) to skip propagating a terminating branch's consume
/// side-effects past the if/match.
///
/// Conservative: returns false if uncertain. False negatives just
/// reduce optimization (false SE024 fires); false positives would
/// hide real use-after-move and cannot happen with this rule.
fn branch_always_terminates(e: &Expr) -> bool {
    match e {
        Expr::Block { stmts, expr, .. } => {
            // A block terminates if any statement is a terminator OR if
            // the tail expression always terminates.
            for stmt in stmts {
                match stmt {
                    Stmt::Return { .. } | Stmt::Break { .. } | Stmt::Continue { .. } => {
                        return true;
                    }
                    Stmt::Expr { expr, .. } if branch_always_terminates(expr) => {
                        return true;
                    }
                    _ => {}
                }
            }
            expr.as_ref().is_some_and(|t| branch_always_terminates(t))
        }
        // Nested if: terminates if BOTH branches terminate (else must exist)
        Expr::If {
            then_branch,
            else_branch,
            ..
        } => else_branch.as_ref().is_some_and(|else_e| {
            branch_always_terminates(then_branch) && branch_always_terminates(else_e)
        }),
        // Match: terminates if ALL arms terminate
        Expr::Match { arms, .. } => arms.iter().all(|arm| branch_always_terminates(&arm.body)),
        // Other expressions don't unconditionally terminate
        _ => false,
    }
}

impl TypeChecker {
    /// Second pass: type-check an item.
    pub(super) fn check_item(&mut self, item: &Item) {
        match item {
            Item::FnDef(fndef) => {
                // `self` parameter is not allowed in free functions
                for param in &fndef.params {
                    if param.name == "self" {
                        self.errors.push(SemanticError::TypeMismatch {
                            expected: "regular parameter".into(),
                            found: "`self` outside impl block".into(),
                            span: param.span,
                            hint: None,
                        });
                    }
                }
                self.check_fn_def(fndef);
            }
            Item::ConstDef(cdef) => self.check_const_def(cdef),
            Item::StaticDef(sdef) => {
                // Treat static mut like a const def for type checking
                self.check_expr(&sdef.value);
            }
            Item::ServiceDef(svc) => {
                for h in &svc.handlers {
                    self.check_fn_def(h);
                }
                // E11: protocol completeness check
                if let Some(ref proto_name) = svc.implements {
                    if let Some(required_methods) = self.traits.get(proto_name) {
                        let handler_names: std::collections::HashSet<String> =
                            svc.handlers.iter().map(|h| h.name.clone()).collect();
                        for method_sig in required_methods {
                            if !handler_names.contains(&method_sig.name) {
                                self.errors.push(SemanticError::TypeMismatch {
                                    expected: format!(
                                        "method '{}' required by protocol '{}'",
                                        method_sig.name, proto_name
                                    ),
                                    found: format!("service '{}' is missing this method", svc.name),
                                    span: svc.span,
                                    hint: Some(format!(
                                        "add 'fn {}(...)' to service '{}'",
                                        method_sig.name, svc.name
                                    )),
                                });
                            }
                        }
                    }
                }
            }
            Item::ImplBlock(impl_block) => {
                for method in &impl_block.methods {
                    self.check_fn_def(method);
                }
            }
            Item::ModDecl(mod_decl) => {
                if let Some(items) = &mod_decl.body {
                    for item in items {
                        self.check_item(item);
                    }
                }
            }
            Item::EffectDecl(_) => {
                // Already registered in first pass (register_item).
            }
            Item::StructDef(sdef) if sdef.lifetime_params.is_empty() => {
                // B5: Warn if struct has &T fields but no lifetime params
                let has_ref_field = sdef
                    .fields
                    .iter()
                    .any(|f| matches!(f.ty, crate::parser::ast::TypeExpr::Reference { .. }));
                if has_ref_field {
                    self.errors.push(SemanticError::DanglingReference {
                        lifetime: format!(
                            "struct '{}' has reference fields but no lifetime parameters",
                            sdef.name
                        ),
                        span: sdef.span,
                    });
                }
            }
            Item::EffectComposition(_) => {
                // Already registered in first pass (register_item).
            }
            Item::Stmt(stmt) => {
                self.check_stmt(stmt);
            }
            _ => {}
        }
    }

    /// Checks a function definition.
    fn check_fn_def(&mut self, fndef: &FnDef) {
        let scope_kind = match &fndef.annotation {
            Some(ann) if ann.name == "kernel" => crate::analyzer::scope::ScopeKind::Kernel,
            Some(ann) if ann.name == "device" => {
                // Track device capability parameter for E6/E7 enforcement
                self.current_device_cap = ann.param.clone();
                crate::analyzer::scope::ScopeKind::Device
            }
            Some(ann) if ann.name == "npu" => crate::analyzer::scope::ScopeKind::Npu,
            Some(ann) if ann.name == "gpu" => crate::analyzer::scope::ScopeKind::Gpu,
            Some(ann) if ann.name == "unsafe" => crate::analyzer::scope::ScopeKind::Unsafe,
            Some(ann) if ann.name == "safe" => crate::analyzer::scope::ScopeKind::Safe,
            _ if fndef.is_async => crate::analyzer::scope::ScopeKind::AsyncFn,
            // Compass §4.4 "@safe sebagai default" — closure of the context
            // dimension (the type-system dimension was closed by v35.5.0
            // D-FULL affine semantics). Unannotated fns are now @safe by
            // default; explicit `@kernel`/`@device`/`@unsafe` is opt-in.
            // See docs/decisions/2026-05-10-default-safe-bridge.md (D-α)
            // and docs/archive/KERNEL_MODE_PHASE_A_B0_FINDINGS.md.
            _ => crate::analyzer::scope::ScopeKind::Safe,
        };
        self.symbols.push_scope_kind(scope_kind);

        // V14: Set up effect inference tracking for this function.
        let outer_fn_name = self.current_fn_name.take();
        let outer_inferred_effects = std::mem::take(&mut self.current_fn_inferred_effects);
        self.current_fn_name = Some(fndef.name.clone());
        self.current_fn_inferred_effects.clear();

        // Register generic type parameters as TypeVar in scope.
        // This allows `T` to be resolved as a type variable in parameter and return positions.
        // Also validate that trait bounds reference known traits.
        for gp in &fndef.generic_params {
            for bound in &gp.bounds {
                if !self.traits.contains_key(&bound.name) {
                    self.errors.push(SemanticError::UnknownTrait {
                        name: bound.name.clone(),
                        span: bound.span,
                    });
                }
            }
            self.symbols.define(Symbol {
                name: gp.name.clone(),
                ty: Type::TypeVar(gp.name.clone()),
                mutable: false,
                span: gp.span,
                used: true, // type params are always "used"
            });
        }

        // Register lifetime params into environment (push/pop around fn body)
        let saved_lt_env = self.push_lifetime_env(&fndef.lifetime_params);

        // Check lifetime annotations (always run — also catches undeclared lifetimes)
        self.check_lifetime_elision(fndef);

        // Validate where clause bounds reference known traits.
        for wc in &fndef.where_clauses {
            for bound in &wc.bounds {
                if !self.traits.contains_key(&bound.name) {
                    self.errors.push(SemanticError::UnknownTrait {
                        name: bound.name.clone(),
                        span: bound.span,
                    });
                }
            }
        }

        // Define parameters in function scope
        for param in &fndef.params {
            let ty = self.resolve_type(&param.ty);
            self.symbols.define(Symbol {
                name: param.name.clone(),
                ty,
                mutable: false,
                span: param.span,
                used: false,
            });
        }

        // Compute NLL liveness info for this function body
        let outer_nll = self.nll_info.take();
        self.nll_info = Some(crate::analyzer::cfg::NllInfo::analyze(&fndef.body));

        let declared_ret = fndef
            .return_type
            .as_ref()
            .map(|t| self.resolve_type(t))
            .unwrap_or(Type::Void);

        // P2 (Compass §6.3): expose the declared return type to the body
        // walk so explicit `return` statements are checked (previously only
        // the body tail type was). Save/restore for nested fn items.
        let outer_fn_return = self.current_fn_return.take();
        self.current_fn_return = Some(declared_ret.clone());
        let body_type = self.check_expr(&fndef.body);
        self.current_fn_return = outer_fn_return;

        // Check return type compatibility
        if !declared_ret.is_compatible(&body_type)
            && !matches!(declared_ret, Type::Void)
            && !matches!(body_type, Type::Void | Type::Never)
        {
            let hint = type_mismatch_hint(&declared_ret.display_name(), &body_type.display_name());
            self.errors.push(SemanticError::TypeMismatch {
                expected: declared_ret.display_name(),
                found: body_type.display_name(),
                span: fndef.span,
                hint,
            });
        }

        // ME010: Detect dangling references — returning &local_var
        if matches!(declared_ret, Type::Ref(..) | Type::RefMut(..)) {
            self.check_dangling_return(&fndef.body, &fndef.params, fndef.span);
        }

        // Validate const fn body: only allow const-evaluable operations
        if fndef.is_const {
            self.check_const_fn_body(&fndef.body, &fndef.name, fndef.span);
        }

        // ── Effect System Validation ────────────────────────────────────
        // Collect effect variable names from generic params
        let effect_vars: std::collections::HashSet<String> = fndef
            .generic_params
            .iter()
            .filter(|p| p.is_effect)
            .map(|p| p.name.clone())
            .collect();

        // 1. Validate all declared effect names exist in the registry
        //    (skip effect variables — they're resolved at call site)
        for effect_name in &fndef.effects {
            if !effect_vars.contains(effect_name)
                && self.effect_registry.lookup(effect_name).is_none()
            {
                self.errors.push(SemanticError::UnknownEffect {
                    name: effect_name.clone(),
                    span: fndef.span,
                });
            }
        }

        // 2. Check context-effect compatibility: effects declared in `with`
        //    must be allowed by the function's context annotation
        if let Some(ref ann) = fndef.annotation {
            let ctx = match ann.name.as_str() {
                "kernel" => Some(crate::analyzer::effects::ContextAnnotation::Kernel),
                "device" => Some(crate::analyzer::effects::ContextAnnotation::Device),
                "safe" => Some(crate::analyzer::effects::ContextAnnotation::Safe),
                "unsafe" => Some(crate::analyzer::effects::ContextAnnotation::Unsafe),
                _ => None,
            };
            if let Some(ctx) = ctx {
                let forbidden = crate::analyzer::effects::forbidden_effects(ctx);
                for effect_name in &fndef.effects {
                    // Skip effect variables (resolved at call site)
                    if effect_vars.contains(effect_name) {
                        continue;
                    }
                    if let Some(decl) = self.effect_registry.lookup(effect_name) {
                        if forbidden.contains(&decl.kind) {
                            self.errors.push(SemanticError::EffectForbiddenInContext {
                                effect: effect_name.clone(),
                                context: format!("@{}", ann.name),
                                span: fndef.span,
                            });
                        }
                    }
                }
            }
        }

        // 3. Register function's effect signature for callee checking
        if !fndef.effects.is_empty() {
            self.fn_effects
                .insert(fndef.name.clone(), fndef.effects.clone());
        }

        // V14: Effect inference — warn if function body performs effects not
        // declared in its `with` clause. Skip for main/test/anonymous functions
        // and when there are no inferred effects.
        if !self.current_fn_inferred_effects.is_empty() && !fndef.name.is_empty() {
            let declared: std::collections::BTreeSet<String> =
                fndef.effects.iter().cloned().collect();
            for inferred_effect in &self.current_fn_inferred_effects {
                if !declared.contains(inferred_effect) {
                    self.errors.push(SemanticError::UndeclaredEffect {
                        function: fndef.name.clone(),
                        effect: inferred_effect.clone(),
                        span: fndef.span,
                    });
                }
            }
        }

        // Restore outer effect inference state.
        self.current_fn_name = outer_fn_name;
        self.current_fn_inferred_effects = outer_inferred_effects;

        // Restore outer NLL info (for nested functions)
        self.nll_info = outer_nll;

        // Restore outer lifetime environment
        self.pop_lifetime_env(saved_lt_env);

        self.emit_unused_warnings();
    }

    /// Validates that a const fn body only contains const-evaluable expressions.
    /// Produces warnings for non-const operations (I/O, heap allocation, etc.).
    fn check_const_fn_body(&mut self, expr: &Expr, fn_name: &str, fn_span: Span) {
        match expr {
            // Allowed: literals, identifiers, binary/unary ops, if/match, blocks
            Expr::Literal { .. } | Expr::Ident { .. } | Expr::Grouped { .. } => {}
            Expr::Binary { left, right, .. } => {
                self.check_const_fn_body(left, fn_name, fn_span);
                self.check_const_fn_body(right, fn_name, fn_span);
            }
            Expr::Unary { operand, .. } => {
                self.check_const_fn_body(operand, fn_name, fn_span);
            }
            Expr::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.check_const_fn_body(condition, fn_name, fn_span);
                self.check_const_fn_body(then_branch, fn_name, fn_span);
                if let Some(eb) = else_branch {
                    self.check_const_fn_body(eb, fn_name, fn_span);
                }
            }
            Expr::Block {
                stmts, expr: tail, ..
            } => {
                for stmt in stmts {
                    match stmt {
                        Stmt::Let { value, .. } | Stmt::Const { value, .. } => {
                            self.check_const_fn_body(value, fn_name, fn_span);
                        }
                        Stmt::Return { value, .. } => {
                            if let Some(v) = value {
                                self.check_const_fn_body(v, fn_name, fn_span);
                            }
                        }
                        Stmt::Expr { expr, .. } => {
                            self.check_const_fn_body(expr, fn_name, fn_span);
                        }
                        _ => {
                            // While/for/assignment not allowed in const fn
                            self.errors.push(SemanticError::TypeMismatch {
                                expected: "const-evaluable statement".into(),
                                found: "non-const statement in const fn".into(),
                                span: fn_span,
                                hint: Some(format!(
                                    "const fn '{}' contains a statement that cannot be evaluated at compile time",
                                    fn_name
                                )),
                            });
                        }
                    }
                }
                if let Some(t) = tail {
                    self.check_const_fn_body(t, fn_name, fn_span);
                }
            }
            Expr::Call { callee, args, .. } => {
                // Allow calling other const fns (we check at codegen time if they're actually const)
                self.check_const_fn_body(callee, fn_name, fn_span);
                for arg in args {
                    self.check_const_fn_body(&arg.value, fn_name, fn_span);
                }
            }
            Expr::Array { elements, .. } => {
                for elem in elements {
                    self.check_const_fn_body(elem, fn_name, fn_span);
                }
            }
            Expr::Index { object, index, .. } => {
                self.check_const_fn_body(object, fn_name, fn_span);
                self.check_const_fn_body(index, fn_name, fn_span);
            }
            Expr::StructInit { fields, .. } => {
                for fi in fields {
                    self.check_const_fn_body(&fi.value, fn_name, fn_span);
                }
            }
            Expr::Field { object, .. } => {
                self.check_const_fn_body(object, fn_name, fn_span);
            }
            Expr::Tuple { elements, .. } => {
                for elem in elements {
                    self.check_const_fn_body(elem, fn_name, fn_span);
                }
            }
            Expr::ArrayRepeat { value, count, .. } => {
                self.check_const_fn_body(value, fn_name, fn_span);
                self.check_const_fn_body(count, fn_name, fn_span);
            }
            Expr::Cast { expr, .. } => {
                self.check_const_fn_body(expr, fn_name, fn_span);
            }
            // Disallowed in const fn
            Expr::MethodCall { span, .. } => {
                self.errors.push(SemanticError::TypeMismatch {
                    expected: "const-evaluable expression".into(),
                    found: "method call in const fn".into(),
                    span: *span,
                    hint: Some(format!(
                        "const fn '{}': method calls cannot be evaluated at compile time",
                        fn_name
                    )),
                });
            }
            Expr::Await { span, .. } | Expr::AsyncBlock { span, .. } => {
                self.errors.push(SemanticError::TypeMismatch {
                    expected: "const-evaluable expression".into(),
                    found: "async operation in const fn".into(),
                    span: *span,
                    hint: Some(format!(
                        "const fn '{}': async operations are not allowed in const context",
                        fn_name
                    )),
                });
            }
            Expr::InlineAsm { span, .. } => {
                self.errors.push(SemanticError::TypeMismatch {
                    expected: "const-evaluable expression".into(),
                    found: "inline assembly in const fn".into(),
                    span: *span,
                    hint: Some(format!(
                        "const fn '{}': inline assembly cannot be evaluated at compile time",
                        fn_name
                    )),
                });
            }
            _ => {
                // Other expressions: allow (may fail at codegen const eval, which is OK)
            }
        }
    }

    /// Pops the current scope and emits SE009 warnings for unused variables
    /// and ME010 errors for unconsumed linear variables.
    fn emit_unused_warnings(&mut self) {
        let unused = self.symbols.pop_scope_unused();
        for sym in &unused {
            // Check if this is a linear variable that wasn't consumed
            if let Some((span, consumed)) = self.linear_vars.get(&sym.name) {
                if !consumed {
                    self.errors.push(SemanticError::LinearNotConsumed {
                        name: sym.name.clone(),
                        span: *span,
                    });
                    continue;
                }
            }
            self.errors.push(SemanticError::UnusedVariable {
                name: sym.name.clone(),
                span: sym.span,
            });
        }
    }

    /// Checks if a function body returns a reference to a local variable (dangling).
    ///
    /// Walks the tail expression of the body to find `&local` or `&mut local` where
    /// `local` is not a function parameter. Such references would dangle after return.
    fn check_dangling_return(
        &mut self,
        body: &Expr,
        params: &[crate::parser::ast::Param],
        fn_span: Span,
    ) {
        let param_names: std::collections::HashSet<&str> =
            params.iter().map(|p| p.name.as_str()).collect();

        // Extract tail expression from block
        let tail = Self::extract_tail_expr(body);
        if let Some(tail_expr) = tail {
            self.check_dangling_expr(tail_expr, &param_names, fn_span);
        }
    }

    /// Extracts the tail (last) expression from a block or returns the expression itself.
    fn extract_tail_expr(expr: &Expr) -> Option<&Expr> {
        match expr {
            Expr::Block { expr: tail, .. } => tail.as_deref(),
            Expr::If {
                then_branch,
                else_branch,
                ..
            } => {
                // Check both branches — if either returns a dangling ref, it's bad
                // We just return the then_branch for simplicity; check_dangling_expr
                // is called on the full body anyway
                Self::extract_tail_expr(then_branch)
                    .or_else(|| else_branch.as_deref().and_then(Self::extract_tail_expr))
            }
            _ => Some(expr),
        }
    }

    /// Checks a single expression for dangling references to locals.
    fn check_dangling_expr(
        &mut self,
        expr: &Expr,
        param_names: &std::collections::HashSet<&str>,
        fn_span: Span,
    ) {
        match expr {
            Expr::Unary {
                op: UnaryOp::Ref | UnaryOp::RefMut,
                operand,
                ..
            } => {
                if let Expr::Ident { name, .. } = &**operand {
                    if !param_names.contains(name.as_str()) {
                        // Returning a reference to a local variable — dangling!
                        self.errors.push(SemanticError::DanglingReference {
                            lifetime: "local".into(),
                            span: fn_span,
                        });
                    }
                }
            }
            Expr::Block { expr: Some(t), .. } => {
                self.check_dangling_expr(t, param_names, fn_span);
            }
            Expr::If {
                then_branch,
                else_branch,
                ..
            } => {
                self.check_dangling_expr(then_branch, param_names, fn_span);
                if let Some(e) = else_branch {
                    self.check_dangling_expr(e, param_names, fn_span);
                }
            }
            _ => {}
        }
    }

    /// Releases borrows whose binding variable is no longer live (NLL).
    ///
    /// Called before each statement in a block. Checks all active borrow
    /// bindings against the NLL liveness info. If a borrow binding's last
    /// use position is before `current_pos`, its borrow is released early.
    fn release_dead_borrows_nll(&mut self, current_pos: usize) {
        if let Some(nll) = &self.nll_info {
            let active_refs = self.moves.active_borrow_refs();
            let mut to_release = Vec::new();
            for ref_name in active_refs {
                if !nll.is_live_at(&ref_name, current_pos) {
                    to_release.push(ref_name);
                }
            }
            for ref_name in to_release {
                self.moves.release_borrow_by_ref(&ref_name);
            }
        }
    }

    /// Checks a const definition.
    fn check_const_def(&mut self, cdef: &ConstDef) {
        let val_type = self.check_expr(&cdef.value);
        // Skip type check if type is inferred (written as `const X = expr` without annotation)
        let is_inferred = matches!(&cdef.ty, TypeExpr::Simple { name, .. } if name == "_");
        if !is_inferred {
            let declared = self.resolve_type(&cdef.ty);
            if !declared.is_compatible(&val_type) {
                self.errors.push(SemanticError::TypeMismatch {
                    expected: declared.display_name(),
                    found: val_type.display_name(),
                    span: cdef.span,
                    hint: None,
                });
            }
        }
    }

    /// Checks a statement, returns the type of its value (Void for most stmts).
    fn check_stmt(&mut self, stmt: &Stmt) -> Type {
        match stmt {
            Stmt::Let {
                mutable,
                linear,
                name,
                ty,
                value,
                span,
            } => {
                let val_type = self.check_expr(value);

                // Track linear ownership
                if *linear {
                    self.linear_vars.insert(name.clone(), (*span, false));
                }

                if let Some(ty_expr) = ty {
                    let declared = self.resolve_type(ty_expr);
                    if !declared.is_compatible(&val_type) {
                        // SE023: Quantized used where Tensor expected
                        if matches!(val_type, Type::Quantized { .. })
                            && matches!(declared, Type::Tensor { .. })
                        {
                            if let Type::Quantized { element, bits } = &val_type {
                                self.errors.push(SemanticError::QuantizedNotDequantized {
                                    element: element.display_name(),
                                    bits: *bits,
                                    span: *span,
                                });
                            }
                        } else {
                            let hint = type_mismatch_hint(
                                &declared.display_name(),
                                &val_type.display_name(),
                            );
                            self.errors.push(SemanticError::TypeMismatch {
                                expected: declared.display_name(),
                                found: val_type.display_name(),
                                span: *span,
                                hint,
                            });
                        }
                    }
                    self.symbols.define(Symbol {
                        name: name.clone(),
                        ty: declared,
                        mutable: *mutable,
                        span: *span,
                        used: false,
                    });
                } else {
                    // No explicit type annotation: default unsuffixed literals
                    // (IntLiteral → i64, FloatLiteral → f64)
                    self.symbols.define(Symbol {
                        name: name.clone(),
                        ty: val_type.default_literal(),
                        mutable: *mutable,
                        span: *span,
                        used: false,
                    });
                }

                // Move tracking: if RHS is a variable of Move type, mark it moved
                if let Expr::Ident {
                    name: src_name,
                    span: src_span,
                } = &**value
                {
                    let src_type = self
                        .symbols
                        .lookup(src_name)
                        .map(|s| s.ty.clone())
                        .unwrap_or(Type::Unknown);
                    if !self.is_copy(&src_type) {
                        // ME003: cannot move while borrowed
                        if let Some(borrow_span) = self.moves.check_can_move(src_name) {
                            self.errors.push(SemanticError::MoveWhileBorrowed {
                                name: src_name.clone(),
                                span: *src_span,
                                borrow_span,
                            });
                        }
                        self.moves.mark_moved(src_name, *src_span);
                    }
                }
                // Declare new binding as Owned
                self.moves.declare(name, *span);

                // Track borrow refs: if RHS is &target or &mut target,
                // register that this binding holds a borrow.
                if let Expr::Unary { op, operand, .. } = &**value {
                    if matches!(op, UnaryOp::Ref | UnaryOp::RefMut) {
                        if let Expr::Ident {
                            name: target_name, ..
                        } = &**operand
                        {
                            self.moves.register_borrow_ref(
                                name,
                                target_name,
                                matches!(op, UnaryOp::RefMut),
                            );
                        }
                    }
                }

                Type::Void
            }
            Stmt::Const {
                name,
                ty,
                value,
                span,
            } => {
                let val_type = self.check_expr(value);
                let is_inferred = matches!(ty, TypeExpr::Simple { name, .. } if name == "_");
                let final_ty = if is_inferred {
                    val_type
                } else {
                    let declared = self.resolve_type(ty);
                    if !declared.is_compatible(&val_type) {
                        self.errors.push(SemanticError::TypeMismatch {
                            expected: declared.display_name(),
                            found: val_type.display_name(),
                            span: *span,
                            hint: None,
                        });
                    }
                    declared
                };
                self.symbols.define(Symbol {
                    name: name.clone(),
                    ty: final_ty,
                    mutable: false,
                    span: *span,
                    used: false,
                });
                Type::Void
            }
            Stmt::Expr { expr, .. } => self.check_expr(expr),
            Stmt::Return { value, span } => {
                if !self.symbols.is_inside_function() {
                    self.errors
                        .push(SemanticError::ReturnOutsideFunction { span: *span });
                }
                let val_ty = if let Some(v) = value {
                    self.check_expr(v)
                } else {
                    Type::Void
                };
                // P2 (Compass §6.3): explicit `return` must match the
                // declared return type. Same exemptions as the body-tail
                // check above (Void declared, Never/Void value).
                if let Some(declared) = self.current_fn_return.clone() {
                    if !declared.is_compatible(&val_ty)
                        && !matches!(declared, Type::Void)
                        && !matches!(val_ty, Type::Void | Type::Never)
                    {
                        let hint =
                            type_mismatch_hint(&declared.display_name(), &val_ty.display_name());
                        self.errors.push(SemanticError::TypeMismatch {
                            expected: declared.display_name(),
                            found: val_ty.display_name(),
                            span: *span,
                            hint,
                        });
                    }
                }
                val_ty
            }
            Stmt::Break {
                label: _,
                value,
                span,
            } => {
                if !self.symbols.is_inside_loop() {
                    self.errors
                        .push(SemanticError::BreakOutsideLoop { span: *span });
                }
                if let Some(v) = value {
                    self.check_expr(v)
                } else {
                    Type::Void
                }
            }
            Stmt::Continue { label: _, span } => {
                if !self.symbols.is_inside_loop() {
                    self.errors
                        .push(SemanticError::BreakOutsideLoop { span: *span });
                }
                Type::Void
            }
            Stmt::Item(item) => {
                self.register_item(item);
                self.check_item(item);
                Type::Void
            }
        }
    }

    /// Type-checks an expression and returns its inferred type.
    pub fn check_expr(&mut self, expr: &Expr) -> Type {
        match expr {
            Expr::Literal { kind, .. } => self.check_literal(kind),
            Expr::Ident { name, span } => self.check_ident(name, *span),
            Expr::Binary {
                left, op, right, ..
            } => self.check_binary(left, *op, right),
            Expr::Unary { op, operand, .. } => self.check_unary(*op, operand),
            Expr::Call {
                callee, args, span, ..
            } => self.check_call(callee, args, *span),
            Expr::Block { stmts, expr, .. } => self.check_block(stmts, expr),
            Expr::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => self.check_if(condition, then_branch, else_branch),
            Expr::While {
                label: _,
                condition,
                body,
                ..
            } => {
                let cond_ty = self.check_expr(condition);
                if !cond_ty.is_compatible(&Type::Bool) && !cond_ty.is_integer() {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: "bool".into(),
                        found: cond_ty.display_name(),
                        span: condition.span(),
                        hint: None,
                    });
                }
                self.symbols
                    .push_scope_kind(crate::analyzer::scope::ScopeKind::Loop);
                self.check_expr(body);
                self.symbols.pop_scope();
                Type::Void
            }
            Expr::For {
                label: _,
                variable,
                iterable,
                body,
                ..
            } => {
                let iter_ty = self.check_expr(iterable);
                let elem_ty = match &iter_ty {
                    Type::Array(inner) => *inner.clone(),
                    Type::Str => Type::Char,
                    _ => Type::Unknown,
                };
                self.symbols
                    .push_scope_kind(crate::analyzer::scope::ScopeKind::Loop);
                self.symbols.define(Symbol {
                    name: variable.clone(),
                    ty: elem_ty,
                    mutable: false,
                    span: iterable.span(),
                    used: false,
                });
                self.check_expr(body);
                self.symbols.pop_scope();
                Type::Void
            }
            Expr::Loop { label: _, body, .. } => {
                self.symbols
                    .push_scope_kind(crate::analyzer::scope::ScopeKind::Loop);
                self.check_expr(body);
                self.symbols.pop_scope();
                Type::Void
            }
            Expr::Assign {
                target,
                op,
                value,
                span,
            } => self.check_assign(target, *op, value, *span),
            Expr::Match {
                subject,
                arms,
                span,
            } => self.check_match(subject, arms, *span),
            Expr::Array { elements, span } => self.check_array(elements, *span),
            Expr::ArrayRepeat {
                value, count, span, ..
            } => {
                let elem_ty = self.check_expr(value);
                self.check_expr(count);
                let _ = span;
                Type::Array(Box::new(elem_ty))
            }
            Expr::Tuple { elements, .. } => {
                let types: Vec<Type> = elements.iter().map(|e| self.check_expr(e)).collect();
                Type::Tuple(types)
            }
            Expr::Pipe { left, right, span } => self.check_pipe(left, right, *span),
            Expr::StructInit {
                name, fields, span, ..
            } => self.check_struct_init(name, fields, *span),
            Expr::Field {
                object,
                field,
                span,
            } => self.check_field(object, field, *span),
            Expr::Index {
                object,
                index,
                span,
            } => self.check_index(object, index, *span),
            Expr::Range { start, end, .. } => {
                let mut range_ty = Type::I64; // default if no bounds
                if let Some(s) = start {
                    let st = self.check_expr(s);
                    if !st.is_integer() && !matches!(st, Type::Unknown) {
                        self.errors.push(SemanticError::TypeMismatch {
                            expected: "integer".into(),
                            found: st.display_name(),
                            span: s.span(),
                            hint: None,
                        });
                    }
                    range_ty = st;
                }
                if let Some(e) = end {
                    let et = self.check_expr(e);
                    if !et.is_integer() && !matches!(et, Type::Unknown) {
                        self.errors.push(SemanticError::TypeMismatch {
                            expected: "integer".into(),
                            found: et.display_name(),
                            span: e.span(),
                            hint: None,
                        });
                    }
                }
                Type::Array(Box::new(range_ty))
            }
            Expr::Grouped { expr, .. } => self.check_expr(expr),
            Expr::Closure { params, body, .. } => {
                self.symbols
                    .push_scope_kind(crate::analyzer::scope::ScopeKind::Function);
                let param_types: Vec<Type> = params
                    .iter()
                    .map(|cp| {
                        let ty = cp
                            .ty
                            .as_ref()
                            .map(|t| self.resolve_type(t))
                            .unwrap_or(Type::Unknown);
                        self.symbols.define(Symbol {
                            name: cp.name.clone(),
                            ty: ty.clone(),
                            mutable: false,
                            span: cp.span,
                            used: false,
                        });
                        ty
                    })
                    .collect();
                // P2 (Compass §6.3): a closure's return type is inferred,
                // not declared — suspend the enclosing fn's declared type
                // so `return` inside the closure isn't checked against it.
                let outer_fn_return = self.current_fn_return.take();
                let ret_type = self.check_expr(body);
                self.current_fn_return = outer_fn_return;
                self.symbols.pop_scope();
                Type::Function {
                    params: param_types,
                    ret: Box::new(ret_type),
                }
            }
            Expr::Path { segments, span } => {
                // Try full qualified name first (e.g., "math::square")
                let qualified = segments.join("::");
                if self.symbols.lookup(&qualified).is_some() {
                    return self.check_ident(&qualified, *span);
                }
                // Fall back to last segment only (e.g., "square")
                let name = segments.last().map_or("", |s| s.as_str());
                self.check_ident(name, *span)
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                span,
            } => self.check_method_call(receiver, method, args, *span),
            Expr::Cast {
                expr: inner,
                ty: target_ty,
                span,
            } => {
                let src = self.check_expr(inner);
                let target = self.resolve_type(target_ty);

                // Validate cast compatibility: numeric↔numeric, bool↔int OK
                let src_numeric = src.is_numeric() || src == Type::Bool || src == Type::Unknown;
                let tgt_numeric =
                    target.is_numeric() || target == Type::Bool || target == Type::Unknown;

                if !src_numeric || !tgt_numeric {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: format!(
                            "numeric type for cast, got {} as {}",
                            src.display_name(),
                            target.display_name()
                        ),
                        found: src.display_name(),
                        span: *span,
                        hint: None,
                    });
                }
                target
            }
            // The operand is checked like any other expression: `f()?` used
            // to hide `f()`, its arguments and its context from the analyzer.
            Expr::Try { expr, .. } => {
                self.check_expr(expr);
                Type::Unknown
            }
            Expr::Await { expr, span: _ } => {
                // v0.7 "Illumination": allow .await in any context (cooperative eval)
                // Previously this was an error; now it's allowed for flexibility
                // Unwrap Future<T> → T
                let inner_ty = self.check_expr(expr);
                match inner_ty {
                    Type::Future { inner } => *inner,
                    _ => Type::Unknown,
                }
            }
            Expr::AsyncBlock { body, .. } => {
                // async { body } is effectively an async context
                self.symbols
                    .push_scope_kind(crate::analyzer::scope::ScopeKind::AsyncFn);
                let inner_ty = self.check_expr(body);
                let _ = self.symbols.pop_scope_unused();
                Type::Future {
                    inner: Box::new(inner_ty),
                }
            }
            Expr::FString { parts, .. } => {
                for part in parts {
                    if let FStringExprPart::Expr(expr) = part {
                        self.check_expr(expr);
                    }
                }
                Type::Str
            }
            Expr::InlineAsm { span, .. } => {
                // KE005/KE006: asm! only allowed in @kernel or @unsafe context
                let in_kernel = self.symbols.is_inside_kernel();
                let in_unsafe = self.symbols.is_inside_unsafe();
                if !in_kernel && !in_unsafe {
                    let in_device = self.symbols.is_inside_device();
                    if in_device {
                        self.errors
                            .push(SemanticError::AsmInDeviceContext { span: *span });
                    } else {
                        self.errors
                            .push(SemanticError::AsmInSafeContext { span: *span });
                    }
                }
                Type::Unknown
            }
            Expr::HandleEffect { body, handlers, .. } => {
                let old_in_handle = self.in_handle_expr;
                self.in_handle_expr = true;

                // V14: Track which effects are handled by this block so
                // effect inference doesn't flag them as undeclared.
                let outer_handled = self.handled_effects_in_scope.clone();
                for arm in handlers {
                    self.handled_effects_in_scope
                        .insert(arm.effect_name.clone());
                }

                let body_type = self.check_expr(body);

                // Restore outer handled effects scope.
                self.handled_effects_in_scope = outer_handled;
                // Check each handler arm
                for arm in handlers {
                    // Validate effect exists and look up op return type for resume checking.
                    let mut op_return_type = None;
                    if let Some(decl) = self.effect_registry.lookup(&arm.effect_name) {
                        if let Some(op) = decl.find_op(&arm.op_name) {
                            // V15 B1.8: Track expected resume type from effect op declaration.
                            op_return_type = Some(op.return_type.clone());
                            // V15 B1.9: Check arity — handler param count must match op param count.
                            if arm.param_names.len() != op.param_types.len() {
                                self.errors.push(SemanticError::ArgumentCountMismatch {
                                    expected: op.param_types.len(),
                                    found: arm.param_names.len(),
                                    span: arm.span,
                                    hint: Some(format!(
                                        "effect op {}::{} takes {} parameter(s)",
                                        arm.effect_name,
                                        arm.op_name,
                                        op.param_types.len()
                                    )),
                                });
                            }
                        }
                    } else {
                        self.errors.push(SemanticError::UnknownEffect {
                            name: arm.effect_name.clone(),
                            span: arm.span,
                        });
                    }
                    // V14: Push scope for handler arm params so they're visible in body.
                    self.symbols.push_scope();
                    for pname in &arm.param_names {
                        self.symbols.define(crate::analyzer::scope::Symbol::new(
                            pname.clone(),
                            Type::Unknown,
                            false,
                            arm.span,
                        ));
                    }
                    // V15: Set expected resume type for this handler arm.
                    let prev_resume_type = self.current_handler_resume_type.take();
                    if let Some(ref rt) = op_return_type {
                        self.current_handler_resume_type = match rt.as_str() {
                            "void" => Some(Type::Void),
                            "i32" => Some(Type::I32),
                            "i64" => Some(Type::I64),
                            "f32" => Some(Type::F32),
                            "f64" => Some(Type::F64),
                            "str" => Some(Type::Str),
                            "bool" => Some(Type::Bool),
                            _ => None, // Unknown/complex types — skip check
                        };
                    }
                    self.check_expr(&arm.body);
                    self.current_handler_resume_type = prev_resume_type;
                    let _ = self.symbols.pop_scope_unused();
                }
                self.in_handle_expr = old_in_handle;
                body_type
            }
            Expr::ResumeExpr { value, span, .. } => {
                if !self.in_handle_expr {
                    self.errors
                        .push(SemanticError::ResumeOutsideHandler { span: *span });
                }
                let val_type = self.check_expr(value);
                // V15 B1.8: Check resume value type matches effect op return type.
                if let Some(ref expected) = self.current_handler_resume_type {
                    // Allow compatible types: IntLiteral ↔ integer, FloatLiteral ↔ float.
                    let types_compatible = val_type == *expected
                        || val_type == Type::Void  // null is compatible with any type
                        || (val_type == Type::IntLiteral && matches!(expected,
                            Type::I8 | Type::I16 | Type::I32 | Type::I64 | Type::I128 |
                            Type::U8 | Type::U16 | Type::U32 | Type::U64 | Type::U128 |
                            Type::ISize | Type::USize | Type::IntLiteral))
                        || (val_type == Type::FloatLiteral && matches!(expected,
                            Type::F32 | Type::F64 | Type::FloatLiteral));
                    if val_type != Type::Unknown
                        && *expected != Type::Unknown
                        && *expected != Type::Void
                        && !types_compatible
                    {
                        self.errors.push(SemanticError::TypeMismatch {
                            expected: format!("{expected:?}"),
                            found: format!("{val_type:?}"),
                            span: *span,
                            hint: Some("resume value type must match effect op return type".into()),
                        });
                    }
                }
                val_type
            }
            Expr::Comptime { body, .. } => self.check_expr(body),
            Expr::MacroInvocation { name, args, span } => {
                self.check_macro_invocation(name, args, *span)
            }
            Expr::Yield { value, .. } => {
                if let Some(v) = value {
                    self.check_expr(v);
                }
                Type::Void
            }
            Expr::MacroVar { .. } => {
                // Macro vars are resolved at macro expansion time.
                Type::Unknown
            }
        }
    }

    // ── Expression checkers ──

    /// Returns the type of a literal.
    fn check_literal(&self, kind: &LiteralKind) -> Type {
        match kind {
            LiteralKind::Int(_) => Type::IntLiteral,
            LiteralKind::Float(_) => Type::FloatLiteral,
            LiteralKind::String(_) | LiteralKind::RawString(_) => Type::Str,
            LiteralKind::Char(_) => Type::Char,
            LiteralKind::Bool(_) => Type::Bool,
            LiteralKind::Null => Type::Void,
        }
    }

    /// Looks up an identifier in the symbol table.
    fn check_ident(&mut self, name: &str, span: Span) -> Type {
        // FJARR_LEAK Phase 2 / D-LITE: dispatch ME001 vs SE024 by type.
        // In strict_ownership mode, `mark_moved` fires for non-Copy types
        // (including `[T]`). This shim splits the resulting use-after-move
        // diagnostic: arrays → SE024 (FJARR_LEAK Phase 2 catalog code),
        // other types → ME001 (existing strict-ownership catalog code).
        // No consume-site changes — the `is_copy_type_strict` gate at
        // consume sites already enforces array affinity in strict mode.
        if let Some(move_span) = self.moves.check_use(name) {
            let was_array = self
                .symbols
                .lookup(name)
                .is_some_and(|s| matches!(s.ty, Type::Array(_)));
            if was_array {
                self.errors.push(SemanticError::UseAfterMoveArray {
                    name: name.to_string(),
                    span,
                    move_span,
                });
            } else {
                self.errors.push(SemanticError::UseAfterMove {
                    name: name.to_string(),
                    span,
                    move_span,
                });
            }
        }
        match self.symbols.lookup(name) {
            Some(sym) => {
                let ty = sym.ty.clone();
                self.symbols.mark_used(name);
                ty
            }
            None => {
                let mut suggestion = suggest_similar(name, &self.symbols.all_names());

                // If the name looks like a common function name but isn't defined,
                // suggest adding `fn` keyword (beginner forgot `fn`)
                if suggestion.is_none() || suggestion.as_deref() == Some("did you mean 'min'?") {
                    let common_fn_names = [
                        "main", "init", "setup", "run", "start", "test", "new", "create", "build",
                        "parse", "process", "handle", "update",
                    ];
                    if common_fn_names.contains(&name) {
                        suggestion = Some(format!(
                            "did you mean `fn {name}()`? (missing `fn` keyword)"
                        ));
                    }
                }

                self.errors.push(SemanticError::UndefinedVariable {
                    name: name.to_string(),
                    span,
                    suggestion,
                });
                Type::Unknown
            }
        }
    }

    /// Checks a binary expression.
    fn check_binary(&mut self, left: &Expr, op: BinOp, right: &Expr) -> Type {
        let lt = self.check_expr(left);
        let rt = self.check_expr(right);

        match op {
            // Arithmetic: both sides must be the same numeric type (no implicit promotion)
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem | BinOp::Pow => {
                // String concatenation with +
                if op == BinOp::Add && lt == Type::Str && rt == Type::Str {
                    return Type::Str;
                }
                // V16: Array concatenation with +
                if op == BinOp::Add {
                    if let (Type::Array(a), Type::Array(b)) = (&lt, &rt) {
                        if a == b || **a == Type::Unknown || **b == Type::Unknown {
                            return lt;
                        }
                    }
                }
                // Tensor elementwise ops: shape check when both have known dims
                if lt.is_tensor() && rt.is_tensor() {
                    match lt.elementwise_shape(&rt) {
                        Some(result) => return result,
                        None => {
                            let op_span = Span::new(left.span().start, right.span().end);
                            self.errors.push(SemanticError::TensorShapeMismatch {
                                detail: format!(
                                    "elementwise: {} and {}",
                                    lt.display_name(),
                                    rt.display_name()
                                ),
                                span: op_span,
                            });
                            return Type::dynamic_tensor();
                        }
                    }
                }
                if lt.is_numeric() && rt.is_numeric() {
                    if lt.is_compatible(&rt) {
                        // Resolve to the concrete type when mixing literal with concrete
                        lt.resolve_with(&rt)
                    } else {
                        let hint = type_mismatch_hint(&lt.display_name(), &rt.display_name());
                        self.errors.push(SemanticError::TypeMismatch {
                            expected: lt.display_name(),
                            found: rt.display_name(),
                            span: right.span(),
                            hint,
                        });
                        Type::Unknown
                    }
                } else if matches!(lt, Type::Unknown | Type::TypeVar(_))
                    || matches!(rt, Type::Unknown | Type::TypeVar(_))
                {
                    // TypeVar: inside generic fn body, defer check to call site
                    if matches!(lt, Type::TypeVar(_)) {
                        lt
                    } else if matches!(rt, Type::TypeVar(_)) {
                        rt
                    } else {
                        Type::Unknown
                    }
                } else {
                    // Generate helpful hint for common type mismatches
                    let hint = if (lt.is_numeric() && rt == Type::Str)
                        || (lt == Type::Str && rt.is_numeric())
                    {
                        if op == BinOp::Add {
                            Some("to concatenate, convert the number: `to_string(x) + s`".into())
                        } else {
                            Some("to do arithmetic, convert the string: `parse_int(s)`".into())
                        }
                    } else if lt == Type::Str && rt == Type::Str && op != BinOp::Add {
                        Some("strings only support `+` (concatenation), not arithmetic".into())
                    } else {
                        Some(format!(
                            "cannot use `{}` between {} and {}",
                            op,
                            lt.display_name(),
                            rt.display_name()
                        ))
                    };
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: "numeric".into(),
                        found: format!("{} and {}", lt.display_name(), rt.display_name()),
                        span: left.span(),
                        hint,
                    });
                    Type::Unknown
                }
            }
            // Comparison: both sides same type, result is bool
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                if !lt.is_compatible(&rt) {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: lt.display_name(),
                        found: rt.display_name(),
                        span: right.span(),
                        hint: None,
                    });
                }
                Type::Bool
            }
            // Logical: both bool, result bool
            BinOp::And | BinOp::Or => Type::Bool,
            // Bitwise: both same integer type, result same integer type
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                if lt.is_integer() && rt.is_integer() && lt.is_compatible(&rt) {
                    lt.resolve_with(&rt)
                } else if lt.is_integer() && rt.is_integer() {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: lt.display_name(),
                        found: rt.display_name(),
                        span: right.span(),
                        hint: None,
                    });
                    Type::Unknown
                } else if matches!(lt, Type::Unknown | Type::TypeVar(_))
                    || matches!(rt, Type::Unknown | Type::TypeVar(_))
                {
                    if matches!(lt, Type::TypeVar(_)) {
                        lt
                    } else if matches!(rt, Type::TypeVar(_)) {
                        rt
                    } else {
                        Type::Unknown
                    }
                } else {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: "i64".into(),
                        found: format!("{} and {}", lt.display_name(), rt.display_name()),
                        span: left.span(),
                        hint: None,
                    });
                    Type::Unknown
                }
            }
            BinOp::MatMul => {
                // Shape checking for @ operator when both operands have tensor types.
                // Uses both the built-in Type::matmul_shape() and the tensor_verify module
                // for richer shape error messages when dims are fully known.
                if lt.is_tensor() && rt.is_tensor() {
                    // Skip shape check when either has unknown rank (empty dims)
                    let lt_empty = matches!(&lt, Type::Tensor { dims, .. } if dims.is_empty());
                    let rt_empty = matches!(&rt, Type::Tensor { dims, .. } if dims.is_empty());
                    if lt_empty || rt_empty {
                        return Type::dynamic_tensor();
                    }

                    // Enhanced: use tensor_verify for concrete shapes
                    if let (Type::Tensor { dims: ld, .. }, Type::Tensor { dims: rd, .. }) =
                        (&lt, &rt)
                    {
                        let all_concrete_l = ld.iter().all(|d| d.is_some());
                        let all_concrete_r = rd.iter().all(|d| d.is_some());
                        if all_concrete_l && all_concrete_r {
                            use crate::verify::tensor_verify::{
                                ShapeCheckStatus, SymbolicShape, verify_matmul,
                            };
                            let ls: Vec<usize> =
                                ld.iter().filter_map(|d| d.map(|v| v as usize)).collect();
                            let rs: Vec<usize> =
                                rd.iter().filter_map(|d| d.map(|v| v as usize)).collect();
                            let lshape = SymbolicShape::concrete(&ls);
                            let rshape = SymbolicShape::concrete(&rs);
                            let constraint = verify_matmul(&lshape, &rshape);
                            if matches!(constraint.status, ShapeCheckStatus::Invalid(_)) {
                                let op_span = Span::new(left.span().start, right.span().end);
                                self.errors.push(SemanticError::TensorShapeMismatch {
                                    detail: constraint.description,
                                    span: op_span,
                                });
                                return Type::dynamic_tensor();
                            }
                        }
                    }

                    match lt.matmul_shape(&rt) {
                        Some(result) => result,
                        None => {
                            let op_span = Span::new(left.span().start, right.span().end);
                            self.errors.push(SemanticError::TensorShapeMismatch {
                                detail: format!(
                                    "matmul: {} @ {}",
                                    lt.display_name(),
                                    rt.display_name()
                                ),
                                span: op_span,
                            });
                            Type::dynamic_tensor()
                        }
                    }
                } else {
                    Type::dynamic_tensor()
                }
            }
        }
    }

    /// Checks a unary expression.
    fn check_unary(&mut self, op: UnaryOp, operand: &Expr) -> Type {
        let ty = self.check_expr(operand);
        match op {
            UnaryOp::Neg => {
                if ty.is_numeric() || matches!(ty, Type::Unknown | Type::TypeVar(_)) {
                    ty
                } else {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: "numeric".into(),
                        found: ty.display_name(),
                        span: operand.span(),
                        hint: None,
                    });
                    Type::Unknown
                }
            }
            UnaryOp::Not => Type::Bool,
            UnaryOp::BitNot => {
                if ty.is_integer() || matches!(ty, Type::Unknown | Type::TypeVar(_)) {
                    ty
                } else {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: "integer".into(),
                        found: ty.display_name(),
                        span: operand.span(),
                        hint: None,
                    });
                    Type::Unknown
                }
            }
            // The borrow rules are still applied, so that a program gets
            // every diagnostic at once; but no engine can run a reference.
            UnaryOp::Ref => {
                self.reject_reference("&", operand.span());
                self.check_borrow_ref(operand, &ty, false)
            }
            UnaryOp::RefMut => {
                self.reject_reference("&mut", operand.span());
                self.check_borrow_ref(operand, &ty, true)
            }
            UnaryOp::Deref => match &ty {
                Type::Ref(inner, _) | Type::RefMut(inner, _) => {
                    self.reject_reference("*", operand.span());
                    *inner.clone()
                }
                Type::Unknown => Type::Unknown,
                _ => {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: "reference type".into(),
                        found: ty.display_name(),
                        span: operand.span(),
                        hint: None,
                    });
                    Type::Unknown
                }
            },
        }
    }

    /// Reports that references are not implemented (SE027).
    fn reject_reference(&mut self, construct: &'static str, span: Span) {
        self.errors
            .push(SemanticError::ReferencesNotImplemented { construct, span });
    }

    /// Checks a borrow expression (`&x` or `&mut x`).
    fn check_borrow_ref(&mut self, operand: &Expr, ty: &Type, is_mutable: bool) -> Type {
        let span = operand.span();

        // Extract the target variable name (only idents supported)
        if let Expr::Ident { name, .. } = operand {
            if is_mutable {
                // Check variable is declared as `mut`
                if let Some(sym) = self.symbols.lookup(name) {
                    if !sym.mutable {
                        self.errors.push(SemanticError::TypeMismatch {
                            expected: "mutable variable for &mut".into(),
                            found: format!("immutable variable '{name}'"),
                            span,
                            hint: None,
                        });
                    }
                }
                // Try to create mutable borrow
                if let Err(err) = self.moves.borrow_mut(name, span) {
                    match err {
                        crate::analyzer::borrow_lite::BorrowError::MutWhileImmBorrowed {
                            imm_span,
                        } => {
                            self.errors.push(SemanticError::MutBorrowConflict {
                                name: name.clone(),
                                span,
                                borrow_span: imm_span,
                            });
                        }
                        crate::analyzer::borrow_lite::BorrowError::DoubleMutBorrow {
                            existing_span,
                        } => {
                            self.errors.push(SemanticError::MutBorrowConflict {
                                name: name.clone(),
                                span,
                                borrow_span: existing_span,
                            });
                        }
                        _ => {}
                    }
                }
                Type::RefMut(Box::new(ty.clone()), None)
            } else {
                // Try to create immutable borrow
                if let Err(crate::analyzer::borrow_lite::BorrowError::ImmWhileMutBorrowed {
                    mut_span,
                }) = self.moves.borrow_imm(name, span)
                {
                    self.errors.push(SemanticError::ImmBorrowConflict {
                        name: name.clone(),
                        span,
                        borrow_span: mut_span,
                    });
                }
                Type::Ref(Box::new(ty.clone()), None)
            }
        } else {
            // Non-identifier operand (e.g., &expr) — no borrow tracking
            if is_mutable {
                Type::RefMut(Box::new(ty.clone()), None)
            } else {
                Type::Ref(Box::new(ty.clone()), None)
            }
        }
    }

    /// Checks a function call.
    fn check_call(&mut self, callee: &Expr, args: &[CallArg], span: Span) -> Type {
        // Context checks for @kernel/@device isolation
        if let Expr::Ident { name, .. } = callee {
            self.check_context_call(name, span);
        }
        // Also check path-based calls (e.g., module::func)
        if let Expr::Path { segments, .. } = callee {
            if let Some(last) = segments.last() {
                self.check_context_call(last, span);
            }
            // V14: Effect inference — if call target is Effect::op, track it.
            if segments.len() == 2 {
                let effect_name = &segments[0];
                if self.effect_registry.lookup(effect_name).is_some()
                    && !self.handled_effects_in_scope.contains(effect_name)
                {
                    self.current_fn_inferred_effects.insert(effect_name.clone());
                }
            }
        }

        let callee_ty = self.check_expr(callee);

        // Evaluate argument types
        let arg_types: Vec<Type> = args.iter().map(|a| self.check_expr(&a.value)).collect();

        // SE018: thread::spawn Send check — all arguments must be Send
        if let Expr::Path { segments, .. } = callee {
            if segments.len() == 2 && segments[0] == "thread" && segments[1] == "spawn" {
                // Skip the first arg (function pointer — always Send)
                for (i, arg_ty) in arg_types.iter().enumerate().skip(1) {
                    if !arg_ty.is_send() {
                        self.errors.push(SemanticError::NotSendType {
                            ty: arg_ty.display_name(),
                            span: args[i].value.span(),
                        });
                    }
                }
            }
        }

        // IPC002: ipc_send/ipc_call with non-@message struct argument
        if let Expr::Ident { name, .. } = callee {
            if (name == "ipc_send" || name == "ipc_call") && args.len() >= 2 {
                // Check if second arg is a struct init expression
                if let Expr::StructInit {
                    name: struct_name, ..
                } = &args[1].value
                {
                    if !self.message_structs.contains(struct_name) {
                        self.errors.push(SemanticError::IpcTypeMismatch {
                            found: struct_name.clone(),
                            span: args[1].value.span(),
                        });
                    }
                }
            }
        }

        // Move tracking: if a move-type variable is passed as arg, mark moved
        // Exempt non-consuming builtins that logically take &T (read-only inspection)
        let is_non_consuming_builtin = if let Expr::Ident { name, .. } = callee {
            matches!(
                name.as_str(),
                "len"
                    | "type_of"
                    | "println"
                    | "print"
                    | "dbg"
                    | "assert"
                    | "assert_eq"
                    | "join"
                    | "timeout"
                    | "spawn"
            ) || name.starts_with("tensor_")
                || name.starts_with("optimizer_")
                || name.starts_with("model_")
                || name.starts_with("gpu_")
        } else {
            false
        };
        if !is_non_consuming_builtin {
            // Get callee param types to detect &T params (borrow, not move)
            let callee_param_types: Vec<Type> = if let Expr::Ident { name, .. } = callee {
                if let Some(sym) = self.symbols.lookup(name) {
                    if let Type::Function { params, .. } = &sym.ty {
                        params.clone()
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };

            for (i, (arg, arg_ty)) in args.iter().zip(arg_types.iter()).enumerate() {
                if let Expr::Ident {
                    name: arg_name,
                    span: arg_span,
                } = &arg.value
                {
                    // C5: If param type is &T or &mut T, borrow instead of move
                    let param_is_ref = callee_param_types
                        .get(i)
                        .is_some_and(|pt| matches!(pt, Type::Ref(..) | Type::RefMut(..)));

                    if param_is_ref {
                        // Borrow the argument — don't move
                        let _ = self.moves.borrow_imm(arg_name, *arg_span);
                    } else if !self.is_copy(arg_ty) {
                        if let Some(borrow_span) = self.moves.check_can_move(arg_name) {
                            self.errors.push(SemanticError::MoveWhileBorrowed {
                                name: arg_name.clone(),
                                span: *arg_span,
                                borrow_span,
                            });
                        }
                        self.moves.mark_moved(arg_name, *arg_span);
                    }
                }
            }
        }

        // Check if any args are named — if so, skip positional type checking
        // because the analyzer doesn't have parameter names to reorder against
        let has_named_args = args.iter().any(|a| a.name.is_some());

        // Track callee name for IPC @message struct pass-through
        let callee_name = match callee {
            Expr::Ident { name, .. } => Some(name.as_str()),
            _ => None,
        };

        // P1 (Compass §6.3): shape-aware tensor builtins — refine the
        // registered dynamic_tensor() return when shapes are statically
        // known, surfacing mismatches at check time instead of runtime.
        // Guard: only fire on a Function whose registered return is the
        // dynamic tensor, so a user fn shadowing a builtin name with a
        // concrete signature is never hijacked.
        if let Some(name) = callee_name {
            let ret_is_dyn_tensor = matches!(
                &callee_ty,
                Type::Function { ret, .. }
                    if matches!(ret.as_ref(), Type::Tensor { dims, .. } if dims.is_empty())
            );
            if ret_is_dyn_tensor {
                if let Some(ty) = self.shape_aware_builtin_return(name, args, &arg_types, span) {
                    return ty;
                }
            }
        }

        let result_ty = match callee_ty {
            Type::Function { params, ret } => {
                // Check arity (skip for variadic builtins with Unknown params)
                let is_variadic =
                    params.len() == 1 && matches!(params.first(), Some(Type::Unknown));
                if !is_variadic && params.len() != arg_types.len() {
                    let hint = if arg_types.len() < params.len() {
                        let missing = params.len() - arg_types.len();
                        Some(format!("missing {missing} argument(s)"))
                    } else {
                        let extra = arg_types.len() - params.len();
                        Some(format!("{extra} extra argument(s)"))
                    };
                    self.errors.push(SemanticError::ArgumentCountMismatch {
                        expected: params.len(),
                        found: arg_types.len(),
                        span,
                        hint,
                    });
                }

                // Generic function inference: if params contain TypeVars, use unification
                let is_generic = params.iter().any(crate::analyzer::inference::has_type_vars)
                    || crate::analyzer::inference::has_type_vars(&ret);

                if is_generic && !is_variadic && !has_named_args {
                    let generic_names =
                        crate::analyzer::inference::extract_generic_names(&Type::Function {
                            params: params.clone(),
                            ret: ret.clone(),
                        });
                    match crate::analyzer::inference::infer_type_args(
                        &params,
                        &arg_types,
                        &generic_names,
                        span,
                    ) {
                        Ok(subst) => {
                            // Apply substitution to return type
                            subst.apply(&ret)
                        }
                        Err(err) => match *err {
                            crate::analyzer::inference::InferError::UnificationFailed {
                                expected,
                                found,
                                span: err_span,
                                ..
                            } => {
                                self.errors.push(SemanticError::TypeMismatch {
                                    expected: expected.display_name(),
                                    found: found.display_name(),
                                    span: err_span,
                                    hint: None,
                                });
                                Type::Unknown
                            }
                            crate::analyzer::inference::InferError::Unbound {
                                param,
                                span: err_span,
                            } => {
                                self.errors.push(SemanticError::CannotInferType {
                                    param,
                                    reason: "type parameter not used in function arguments".into(),
                                    span: err_span,
                                });
                                *ret
                            }
                        },
                    }
                } else {
                    // Non-generic: check argument types directly (skip Unknown params and named args)
                    if !is_variadic && !has_named_args {
                        let is_ipc_fn = matches!(callee_name, Some("ipc_send" | "ipc_call"));
                        for (i, (expected, found)) in
                            params.iter().zip(arg_types.iter()).enumerate()
                        {
                            // Allow @message struct as ipc_send/ipc_call second arg
                            if is_ipc_fn && i == 1 {
                                if let Expr::StructInit { name: sn, .. } = &args[i].value {
                                    if self.message_structs.contains(sn) {
                                        continue; // valid @message struct — skip type check
                                    }
                                }
                            }
                            if !expected.is_compatible(found) {
                                let arg_span = args.get(i).map_or(span, |a| a.span);
                                // SE023: Quantized used where Tensor expected
                                if matches!(found, Type::Quantized { .. })
                                    && matches!(expected, Type::Tensor { .. })
                                {
                                    if let Type::Quantized { element, bits } = found {
                                        self.errors.push(SemanticError::QuantizedNotDequantized {
                                            element: element.display_name(),
                                            bits: *bits,
                                            span: arg_span,
                                        });
                                    }
                                } else {
                                    self.errors.push(SemanticError::TypeMismatch {
                                        expected: expected.display_name(),
                                        found: found.display_name(),
                                        span: arg_span,
                                        hint: None,
                                    });
                                }
                            }
                        }
                    }
                    *ret
                }
            }
            Type::Unknown => Type::Unknown,
            _ => {
                let suggestion =
                    suggest_similar(&format!("{callee_ty}"), &self.symbols.all_names());
                self.errors.push(SemanticError::UndefinedFunction {
                    name: format!("{callee_ty}"),
                    span,
                    suggestion,
                });
                Type::Unknown
            }
        };

        // P3 (Compass §6.3 / D3a): symbolic-dim unification + return
        // substitution for user fns like
        // `fn dense(x: Tensor<f64>[B, I], w: Tensor<f64>[I, O]) -> Tensor<f64>[B, O]`.
        if let Some(name) = callee_name {
            if let Some(sub) = self.symbolic_call_shape(name, args, &arg_types, &result_ty, span) {
                return sub;
            }
        }
        result_ty
    }

    /// P3 (Compass §6.3): unify a call's argument shapes against the callee's
    /// symbolic signature. Same symbol must bind one size across all args
    /// (conflict → TE011); bound symbols substitute into the return shape.
    /// Dynamic argument dims bind nothing (gradual). Returns the substituted
    /// return type, or `None` when the callee has no symbolic signature.
    fn symbolic_call_shape(
        &mut self,
        name: &str,
        args: &[CallArg],
        arg_types: &[Type],
        result_ty: &Type,
        span: Span,
    ) -> Option<Type> {
        let shape = self.symbolic_fn_shapes.get(name)?.clone();
        let mut bind: HashMap<String, u64> = HashMap::new();
        for (i, pdims) in shape.params.iter().enumerate() {
            let Some(pdims) = pdims else { continue };
            let Some(Type::Tensor { dims: adims, .. }) = arg_types.get(i) else {
                continue;
            };
            // Dynamic rank / rank mismatch: other checks own those cases.
            if adims.is_empty() || adims.len() != pdims.len() {
                continue;
            }
            for (pd, ad) in pdims.iter().zip(adims.iter()) {
                let (TensorDimExpr::Sym(s), Some(n)) = (pd, ad) else {
                    continue;
                };
                match bind.get(s) {
                    None => {
                        bind.insert(s.clone(), *n);
                    }
                    Some(prev) if prev != n => {
                        let arg_span = args.get(i).map_or(span, |a| a.value.span());
                        self.errors.push(SemanticError::SymbolicDimMismatch {
                            fn_name: name.to_string(),
                            symbol: s.clone(),
                            first: *prev,
                            second: *n,
                            arg_index: i + 1,
                            span: arg_span,
                        });
                    }
                    _ => {}
                }
            }
        }
        let ret_dims = shape.ret.as_ref()?;
        let element = if let Type::Tensor { element, .. } = result_ty {
            element.clone()
        } else {
            Box::new(Type::F64)
        };
        let dims: Vec<Option<u64>> = ret_dims
            .iter()
            .map(|d| match d {
                TensorDimExpr::Known(n) => Some(*n),
                TensorDimExpr::Wildcard => None,
                TensorDimExpr::Sym(s) => bind.get(s).copied(),
            })
            .collect();
        Some(Type::Tensor { element, dims })
    }

    /// P1 (Compass §6.3): shape-aware tensor builtin returns.
    ///
    /// When a tensor builtin is called with statically-known shapes, this
    /// refines its registered `dynamic_tensor()` return type and surfaces
    /// shape mismatches at check time (previously runtime-only — B0 P1).
    /// Returns `None` to fall back to the registered signature whenever a
    /// shape is not statically known: gradual by design, dims=[] keeps
    /// unifying with everything.
    fn shape_aware_builtin_return(
        &mut self,
        name: &str,
        args: &[CallArg],
        arg_types: &[Type],
        span: Span,
    ) -> Option<Type> {
        match name {
            "zeros" | "ones" | "randn" | "tensor_zeros" | "tensor_ones" | "tensor_randn"
            | "tensor_rand" => literal_args_dims(args).map(concrete_f64_tensor),
            "eye" | "tensor_eye" => {
                let n = int_literal_dim(&args.first()?.value)?;
                Some(concrete_f64_tensor(vec![Some(n), Some(n)]))
            }
            "tensor_full" => array_literal_dims(&args.first()?.value).map(concrete_f64_tensor),
            "matmul" | "tensor_matmul" => self.matmul_call_shape(arg_types, span),
            "transpose" | "tensor_transpose" => {
                let t = arg_types.first()?;
                let d = concrete_dims(t)?;
                if d.len() != 2 {
                    return None;
                }
                if let Type::Tensor { element, .. } = t {
                    Some(Type::Tensor {
                        element: element.clone(),
                        dims: vec![Some(d[1]), Some(d[0])],
                    })
                } else {
                    None
                }
            }
            "reshape" | "tensor_reshape" => self.reshape_call_shape(args, arg_types, span),
            "tensor_add" | "tensor_sub" | "tensor_mul" | "tensor_div" => {
                self.elementwise_call_shape(arg_types, span)
            }
            // Shape-preserving unary ops: output keeps the input's shape.
            "relu" | "sigmoid" | "softmax" | "sign" | "tensor_relu" | "tensor_sigmoid"
            | "tensor_tanh" | "tensor_softmax" | "tensor_gelu" | "tensor_leaky_relu"
            | "tensor_neg" | "exp_tensor" | "log_tensor" | "sqrt_tensor" | "abs_tensor" => {
                let t = arg_types.first()?;
                concrete_dims(t)?;
                Some(t.clone())
            }
            _ => None,
        }
    }

    /// `matmul(a, b)` call form: same static check as the `@` operator
    /// (check.rs BinOp::MatMul branch), incl. tensor_verify rich messages.
    fn matmul_call_shape(&mut self, arg_types: &[Type], span: Span) -> Option<Type> {
        if arg_types.len() != 2 {
            return None;
        }
        let (lt, rt) = (&arg_types[0], &arg_types[1]);
        let ls = concrete_dims(lt)?;
        let rs = concrete_dims(rt)?;
        use crate::verify::tensor_verify::{ShapeCheckStatus, SymbolicShape, verify_matmul};
        let lsu: Vec<usize> = ls.iter().map(|v| *v as usize).collect();
        let rsu: Vec<usize> = rs.iter().map(|v| *v as usize).collect();
        let constraint = verify_matmul(
            &SymbolicShape::concrete(&lsu),
            &SymbolicShape::concrete(&rsu),
        );
        if matches!(constraint.status, ShapeCheckStatus::Invalid(_)) {
            self.errors.push(SemanticError::TensorShapeMismatch {
                detail: constraint.description,
                span,
            });
            return Some(Type::dynamic_tensor());
        }
        match lt.matmul_shape(rt) {
            Some(result) => Some(result),
            None => {
                self.errors.push(SemanticError::TensorShapeMismatch {
                    detail: format!("matmul: {} @ {}", lt.display_name(), rt.display_name()),
                    span,
                });
                Some(Type::dynamic_tensor())
            }
        }
    }

    /// `reshape(t, [dims])`: result takes the literal target shape; when the
    /// source shape is also known, element counts must match (TE003-class).
    fn reshape_call_shape(
        &mut self,
        args: &[CallArg],
        arg_types: &[Type],
        span: Span,
    ) -> Option<Type> {
        if args.len() != 2 || arg_types.len() != 2 {
            return None;
        }
        let element = if let Type::Tensor { element, .. } = &arg_types[0] {
            element.clone()
        } else {
            return None;
        };
        let target = array_literal_dims(&args[1].value)?;
        if let Some(src_dims) = concrete_dims(&arg_types[0]) {
            let src_n: u64 = src_dims.iter().product();
            let dst_n: u64 = target.iter().filter_map(|d| *d).product();
            if src_n != dst_n {
                self.errors.push(SemanticError::TensorShapeMismatch {
                    detail: format!(
                        "reshape: {src_n} elements cannot reshape into {} = {dst_n} elements",
                        dims_display(&target)
                    ),
                    span,
                });
                return Some(Type::dynamic_tensor());
            }
        }
        Some(Type::Tensor {
            element,
            dims: target,
        })
    }

    /// `tensor_add/sub/mul/div(a, b)`: shapes must match when both known.
    fn elementwise_call_shape(&mut self, arg_types: &[Type], span: Span) -> Option<Type> {
        if arg_types.len() != 2 {
            return None;
        }
        let (lt, rt) = (&arg_types[0], &arg_types[1]);
        concrete_dims(lt)?;
        concrete_dims(rt)?;
        match lt.elementwise_shape(rt) {
            Some(result) => Some(result),
            None => {
                self.errors.push(SemanticError::TensorShapeMismatch {
                    detail: format!(
                        "elementwise: {} vs {}",
                        lt.display_name(),
                        rt.display_name()
                    ),
                    span,
                });
                Some(Type::dynamic_tensor())
            }
        }
    }

    /// Checks context isolation rules for a function call.
    fn check_context_call(&mut self, callee_name: &str, span: Span) {
        let in_kernel = self.symbols.is_inside_kernel();
        let in_device = self.symbols.is_inside_device();

        // V18 2.12: Track taint — if we're in a plain function and call tensor/OS/heap builtins,
        // mark the function as tainted for transitive enforcement.
        if !in_kernel && !in_device {
            if let Some(ref fn_name) = self.current_fn_name.clone() {
                if self.tensor_builtins.contains(callee_name)
                    || self.tensor_tainted_fns.contains(callee_name)
                {
                    self.tensor_tainted_fns.insert(fn_name.clone());
                }
                if self.os_builtins.contains(callee_name)
                    || self.os_tainted_fns.contains(callee_name)
                {
                    self.os_tainted_fns.insert(fn_name.clone());
                }
                // V25: Track heap taint for @kernel transitive enforcement
                if self.heap_builtins.contains(callee_name)
                    || self.heap_tainted_fns.contains(callee_name)
                {
                    self.heap_tainted_fns.insert(fn_name.clone());
                }
            }
        }

        if in_kernel {
            // @kernel cannot call @device functions
            if self.device_fns.contains(callee_name) {
                self.errors.push(SemanticError::DeviceCallInKernel { span });
            }
            // KE001: @kernel cannot use heap-allocating builtins
            if self.heap_builtins.contains(callee_name) {
                self.errors.push(SemanticError::HeapAllocInKernel { span });
            }
            // KE002: @kernel cannot use tensor/ML builtins
            if self.tensor_builtins.contains(callee_name) {
                self.errors.push(SemanticError::TensorInKernel { span });
            }
            // V18 2.12: Transitive — calling a function that contains tensor ops
            if self.tensor_tainted_fns.contains(callee_name) {
                self.errors.push(SemanticError::TensorInKernel { span });
            }
            // V25: Transitive — calling a function that contains heap ops
            if self.heap_tainted_fns.contains(callee_name) {
                self.errors.push(SemanticError::HeapAllocInKernel { span });
            }
        }

        // V16 G1: @gpu context restrictions
        let in_gpu = self.symbols.is_inside_gpu();
        if in_gpu {
            // @gpu cannot use OS builtins (no raw pointers, no syscalls)
            if self.os_builtins.contains(callee_name) {
                self.errors.push(SemanticError::RawPointerInDevice { span });
            }
            // @gpu cannot use heap-allocating builtins (no heap on GPU)
            if self.heap_builtins.contains(callee_name) {
                self.errors.push(SemanticError::HeapAllocInKernel { span });
            }
            // @gpu cannot use file I/O
            if matches!(
                callee_name,
                "read_file"
                    | "write_file"
                    | "read_binary"
                    | "write_binary"
                    | "append_file"
                    | "file_exists"
            ) {
                self.errors.push(SemanticError::HeapAllocInKernel { span });
            }
        }

        if in_device {
            // @device cannot call @kernel functions
            if self.kernel_fns.contains(callee_name) {
                self.errors.push(SemanticError::KernelCallInDevice { span });
            }
            // @device cannot use OS builtins (raw pointer operations)
            if self.os_builtins.contains(callee_name) {
                self.errors.push(SemanticError::RawPointerInDevice { span });
            }
            // E6/E7: @device("cap") restricts to capability-specific builtins
            if let Some(ref cap) = self.current_device_cap {
                let allowed = match cap.as_str() {
                    "net" => &self.cap_net,
                    "blk" => &self.cap_blk,
                    "port_io" => &self.cap_port_io,
                    "irq" => &self.cap_irq,
                    "dma" => &self.cap_dma,
                    _ => &self.cap_port_io, // unknown cap → allow port_io as default
                };
                // Check: if callee is a hardware builtin but NOT in the allowed set
                if (self.cap_port_io.contains(callee_name)
                    || self.cap_irq.contains(callee_name)
                    || self.cap_dma.contains(callee_name)
                    || self.cap_net.contains(callee_name)
                    || self.cap_blk.contains(callee_name))
                    && !allowed.contains(callee_name)
                {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: format!("builtin allowed by @device(\"{cap}\") capability"),
                        found: format!("'{}' requires different capability", callee_name),
                        span,
                        hint: Some(format!(
                            "@device(\"{cap}\") cannot call '{callee_name}'; add the correct capability"
                        )),
                    });
                }
            }
        }

        let in_npu = self.symbols.is_inside_npu();
        if in_npu {
            // NE001: @npu cannot use raw pointer/OS builtins
            if self.os_builtins.contains(callee_name) {
                self.errors.push(SemanticError::RawPointerInNpu { span });
            }
            // NE002: @npu cannot use heap-allocating builtins
            if self.heap_builtins.contains(callee_name) {
                self.errors.push(SemanticError::HeapAllocInNpu { span });
            }
            // NE003: @npu cannot use OS primitives
            if self.os_builtins.contains(callee_name) {
                self.errors.push(SemanticError::OsPrimitiveInNpu { span });
            }
            // NE004: @npu cannot call @kernel functions
            if self.kernel_fns.contains(callee_name) {
                self.errors.push(SemanticError::KernelCallInNpu { span });
            }
        }

        if in_kernel {
            // @kernel cannot call @npu functions
            if self.npu_fns.contains(callee_name) {
                self.errors.push(SemanticError::DeviceCallInKernel { span });
            }
        }

        // @safe context: cannot access hardware builtins (microkernel isolation).
        // Per docs/decisions/2026-05-10-default-safe-bridge.md (D-α), @safe IS
        // permitted to call @kernel and @device functions directly — it is the
        // ergonomic bridge layer per Compass §4.4 + CLAUDE.md §5.3 + the §5.4
        // worked `bridge() -> Action` example. Only direct hardware/OS builtin
        // access is blocked.
        let in_safe = self.symbols.is_inside_safe();
        if in_safe {
            // SE020: @safe cannot use hardware/OS builtins
            if self.safe_blocked_builtins.contains(callee_name) {
                self.errors
                    .push(SemanticError::HardwareAccessInSafe { span });
            }
        }
    }

    /// Returns the span start of a statement (for NLL ordering).
    fn stmt_span_start(stmt: &Stmt) -> usize {
        match stmt {
            Stmt::Let { span, .. }
            | Stmt::Const { span, .. }
            | Stmt::Expr { span, .. }
            | Stmt::Return { span, .. }
            | Stmt::Break { span, .. }
            | Stmt::Continue { span, .. } => span.start,
            Stmt::Item(_) => 0,
        }
    }

    /// Checks a block expression.
    fn check_block(&mut self, stmts: &[Stmt], tail: &Option<Box<Expr>>) -> Type {
        self.symbols.push_scope();
        self.moves.push_scope();
        let mut diverged = false;
        for stmt in stmts {
            if diverged {
                // SE010: Unreachable code after return/break/continue
                let span = match stmt {
                    Stmt::Let { span, .. }
                    | Stmt::Const { span, .. }
                    | Stmt::Expr { span, .. }
                    | Stmt::Return { span, .. }
                    | Stmt::Break { span, .. }
                    | Stmt::Continue { span, .. } => *span,
                    Stmt::Item(_) => Span::new(0, 0),
                };
                if span.start != 0 || span.end != 0 {
                    self.errors.push(SemanticError::UnreachableCode { span });
                }
                break;
            }
            // NLL: release borrows whose binding is no longer live
            self.release_dead_borrows_nll(Self::stmt_span_start(stmt));
            let stmt_ty = self.check_stmt(stmt);
            // Check if this statement diverges
            match stmt {
                Stmt::Return { .. } | Stmt::Break { .. } | Stmt::Continue { .. } => {
                    diverged = true;
                }
                Stmt::Expr { .. } => {
                    if matches!(stmt_ty, Type::Never) {
                        diverged = true;
                    }
                }
                _ => {}
            }
        }
        let ty = match tail {
            Some(e) => {
                if diverged {
                    self.errors
                        .push(SemanticError::UnreachableCode { span: e.span() });
                }
                // NLL: release dead borrows before tail expression
                self.release_dead_borrows_nll(e.span().start);
                self.check_expr(e)
            }
            // A block that ends in `return`, `break` or `continue` never
            // yields a value: `match x { 0 => { return 1 } _ => 7 }` has the
            // type of its other arm.
            None if diverged => Type::Never,
            None => Type::Void,
        };
        // C4: Drop order validation — in strict mode, check that borrow
        // bindings are declared AFTER their targets (reverse drop order safe).
        if self.strict_ownership {
            self.validate_drop_order(stmts);
        }

        self.emit_unused_warnings();
        self.moves.pop_scope();
        ty
    }

    /// Validates that borrow bindings are declared after their target variables.
    ///
    /// In Rust's drop order, bindings are dropped in reverse declaration order.
    /// A reference must be declared after its referent to ensure it drops first.
    fn validate_drop_order(&mut self, stmts: &[Stmt]) {
        // Collect (name, span, index) for let bindings
        let mut binding_order: Vec<(&str, Span)> = Vec::new();
        // Collect (borrow_name, target_name, span) for borrow refs
        let mut borrow_pairs: Vec<(String, String, Span)> = Vec::new();

        for stmt in stmts {
            if let Stmt::Let {
                name, value, span, ..
            } = stmt
            {
                binding_order.push((name, *span));
                // Check if RHS is a borrow
                if let Expr::Unary { op, operand, .. } = &**value {
                    if matches!(op, UnaryOp::Ref | UnaryOp::RefMut) {
                        if let Expr::Ident {
                            name: target_name, ..
                        } = &**operand
                        {
                            borrow_pairs.push((name.clone(), target_name.clone(), *span));
                        }
                    }
                }
            }
        }

        // For each borrow pair, check that the borrow is declared after its target
        for (borrow_name, target_name, borrow_span) in &borrow_pairs {
            let borrow_idx = binding_order
                .iter()
                .position(|(n, _)| *n == borrow_name.as_str());
            let target_idx = binding_order
                .iter()
                .position(|(n, _)| *n == target_name.as_str());
            if let (Some(b_idx), Some(t_idx)) = (borrow_idx, target_idx) {
                if b_idx < t_idx {
                    // Borrow declared BEFORE its target — drop order violation
                    self.errors.push(SemanticError::DanglingReference {
                        lifetime: format!(
                            "'{borrow_name}' borrows '{target_name}' but is declared before it \
                             (would be dropped after its referent)"
                        ),
                        span: *borrow_span,
                    });
                }
            }
        }
    }

    /// Checks an if expression.
    fn check_if(
        &mut self,
        condition: &Expr,
        then_branch: &Expr,
        else_branch: &Option<Box<Expr>>,
    ) -> Type {
        let cond_ty = self.check_expr(condition);
        if !cond_ty.is_compatible(&Type::Bool) && !cond_ty.is_integer() {
            self.errors.push(SemanticError::TypeMismatch {
                expected: "bool".into(),
                found: cond_ty.display_name(),
                span: condition.span(),
                hint: None,
            });
        }

        // FJARR_LEAK Phase 2 / E3: branch-merge analysis with terminator
        // awareness. Snapshot pre-branch ownership state. Evaluate then,
        // capture state. Restore pre. Evaluate else, capture state.
        // Merge with terminator skip: branches ending in
        // return/break/continue don't propagate their consume side-effects
        // past the if. Without this, `if cond { return pr_err(a, ...) }`
        // marks `a` Moved unconditionally, fires spurious SE024 on
        // continued use after the if.
        let pre_snap = self.moves.snapshot();
        let then_ty = self.check_expr(then_branch);
        let then_snap = self.moves.snapshot();
        let then_terminates = branch_always_terminates(then_branch);

        if let Some(else_e) = else_branch {
            self.moves.restore(pre_snap.clone());
            let else_ty = self.check_expr(else_e);
            let else_snap = self.moves.snapshot();
            let else_terminates = branch_always_terminates(else_e);

            match (then_terminates, else_terminates) {
                (true, true) => {
                    // Both escape → post-merge unreachable; restore pre to be safe
                    self.moves.restore(pre_snap);
                }
                (true, false) => {
                    // Only then escapes → post-merge inherits else state
                    self.moves.restore(else_snap);
                }
                (false, true) => {
                    // Only else escapes → post-merge inherits then state
                    self.moves.restore(then_snap);
                }
                (false, false) => {
                    // Neither escapes → conservative merge (any-moved-wins)
                    self.moves.restore(pre_snap);
                    self.moves.merge_snapshots(&then_snap, &else_snap);
                }
            }

            if !then_ty.is_compatible(&else_ty)
                && !matches!(then_ty, Type::Void)
                && !matches!(else_ty, Type::Void)
            {
                self.errors.push(SemanticError::TypeMismatch {
                    expected: then_ty.display_name(),
                    found: else_ty.display_name(),
                    span: else_e.span(),
                    hint: None,
                });
            }
            // A branch that never completes does not decide the type.
            if matches!(then_ty, Type::Never) {
                else_ty
            } else {
                then_ty
            }
        } else {
            // No else branch — implicit else is no-op (pre_snap state)
            if then_terminates {
                // then escapes → post-merge keeps pre-state
                self.moves.restore(pre_snap);
            } else {
                // then doesn't escape → merge then with pre (no-op else)
                self.moves.restore(pre_snap.clone());
                self.moves.merge_snapshots(&then_snap, &pre_snap);
            }
            Type::Void
        }
    }

    /// Checks a macro call: the macro must exist, and its arguments are
    /// expressions like any other.
    ///
    /// A macro call used to be skipped whole. An unknown macro, an undefined
    /// name or a type error in an argument failed only at run time, and a
    /// call that the context forbids (`zeros` in `@kernel`) went through when
    /// it stood inside `dbg!(..)` or `assert!(..)`.
    fn check_macro_invocation(&mut self, name: &str, args: &[Box<Expr>], span: Span) -> Type {
        // Context restrictions for the macros that allocate.
        if matches!(name, "alloc" | "vec" | "format" | "box") {
            self.check_context_call(name, span);
        }
        let known = self.user_macros.contains(name) || crate::macros::is_builtin_macro(name);
        if !known {
            self.errors.push(SemanticError::UndefinedMacro {
                name: name.to_string(),
                span,
            });
        }
        let arg_types: Vec<Type> = args.iter().map(|arg| self.check_expr(arg)).collect();
        if self.user_macros.contains(name) {
            return Type::Unknown; // decided by the macro body
        }
        match name {
            "concat" | "format" | "stringify" | "env" | "include_str" | "file" => Type::Str,
            "matches" | "cfg" => Type::Bool,
            "line" | "column" => Type::IntLiteral,
            "assert" | "assert_eq" | "println" => Type::Void,
            "todo" => Type::Never,
            "dbg" => arg_types.into_iter().next().unwrap_or(Type::Void),
            _ => Type::Unknown,
        }
    }

    /// Checks an assignment expression.
    fn check_assign(&mut self, target: &Expr, op: AssignOp, value: &Expr, span: Span) -> Type {
        // For `x = f(x)` pattern: temporarily revive the target variable before
        // evaluating the RHS. This allows the moved variable to be consumed by f()
        // and then reassigned. Without this, `state = define_fn(state, ...)` would
        // trigger ME001 because state was marked moved in a previous iteration.
        // E1.5 fix (FJARR_LEAK Phase 2): use `reset()` not `declare()` so
        // outer-scope bindings are reset in-place (not shadowed by inner-scope).
        if let Expr::Ident {
            name,
            span: id_span,
            ..
        } = target
        {
            self.moves.reset(name, *id_span);
        }

        let val_ty = self.check_expr(value);

        if let Expr::Ident {
            name,
            span: id_span,
        } = target
        {
            // Check mutability
            if let Some(sym) = self.symbols.lookup(name) {
                if !sym.mutable {
                    self.errors.push(SemanticError::ImmutableAssignment {
                        name: name.clone(),
                        span: *id_span,
                    });
                }
                // For simple assignment, check type compatibility
                if op == AssignOp::Assign && !sym.ty.is_compatible(&val_ty) {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: sym.ty.display_name(),
                        found: val_ty.display_name(),
                        span,
                        hint: None,
                    });
                }
            } else {
                let suggestion = suggest_similar(name, &self.symbols.all_names());
                self.errors.push(SemanticError::UndefinedVariable {
                    name: name.clone(),
                    span: *id_span,
                    suggestion,
                });
            }

            // ME004/ME005: assignment to a borrowed variable conflicts with active borrows
            if let Some(borrow_span) = self.moves.check_can_move(name) {
                self.errors.push(SemanticError::MutBorrowConflict {
                    name: name.clone(),
                    span,
                    borrow_span,
                });
            }

            // Revive moved variable on reassignment: `state = f(state)` is valid.
            // The old value was consumed by `f`, and a new value is being assigned.
            // E1.5 fix: reset() finds existing scope; declare() would shadow.
            self.moves.reset(name, *id_span);
        } else {
            // Field/index assignment — just check the value
            self.check_expr(target);
        }

        Type::Void
    }

    /// Checks a match expression.
    fn check_match(&mut self, subject: &Expr, arms: &[MatchArm], span: Span) -> Type {
        let subject_ty = self.check_expr(subject);
        let mut result_ty: Option<Type> = None;
        let mut has_wildcard_or_catch_all = false;
        let mut matched_variants: Vec<String> = Vec::new();
        let mut matched_enum_name: Option<String> = None;

        // Move tracking: if the subject is a move-type variable and any arm
        // destructures it (Enum/Tuple/Struct pattern), mark it as moved.
        if let Expr::Ident {
            name: subject_name,
            span: subject_span,
        } = subject
        {
            if !self.is_copy(&subject_ty) {
                let has_destructure = arms.iter().any(|arm| {
                    matches!(
                        arm.pattern,
                        Pattern::Enum { .. } | Pattern::Tuple { .. } | Pattern::Struct { .. }
                    )
                });
                if has_destructure {
                    if let Some(borrow_span) = self.moves.check_can_move(subject_name) {
                        self.errors.push(SemanticError::MoveWhileBorrowed {
                            name: subject_name.clone(),
                            span: *subject_span,
                            borrow_span,
                        });
                    }
                    self.moves.mark_moved(subject_name, *subject_span);
                }
            }
        }

        for arm in arms {
            // SE020: detect unreachable patterns (arms after a catch-all)
            if has_wildcard_or_catch_all {
                self.errors.push(SemanticError::UnreachablePattern {
                    span: arm.pattern.span(),
                });
            }

            // Check if this arm is a catch-all (wildcard or bare ident without guard)
            if arm.guard.is_none() {
                match &arm.pattern {
                    Pattern::Wildcard { .. } => has_wildcard_or_catch_all = true,
                    Pattern::Ident { name, .. } => {
                        // Check if this ident is a known enum variant (e.g. "None")
                        let is_variant = self.enum_variants.values().any(|vs| vs.contains(name));
                        if is_variant {
                            matched_variants.push(name.clone());
                            // Infer enum name from variant
                            if matched_enum_name.is_none() {
                                for (ename, vs) in &self.enum_variants {
                                    if vs.contains(name) {
                                        matched_enum_name = Some(ename.clone());
                                        break;
                                    }
                                }
                            }
                        } else {
                            has_wildcard_or_catch_all = true;
                        }
                    }
                    Pattern::Enum {
                        enum_name, variant, ..
                    } => {
                        matched_variants.push(variant.clone());
                        if matched_enum_name.is_none() {
                            if !enum_name.is_empty() {
                                matched_enum_name = Some(enum_name.clone());
                            } else {
                                // Infer enum name from variant
                                for (ename, vs) in &self.enum_variants {
                                    if vs.contains(variant) {
                                        matched_enum_name = Some(ename.clone());
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }

            self.symbols.push_scope();
            self.check_pattern(&arm.pattern);
            if let Some(guard) = &arm.guard {
                self.check_expr(guard);
            }
            let arm_ty = self.check_expr(&arm.body);
            // An arm that never completes (`=> return v`, `=> break`) does
            // not decide the type of the match.
            if matches!(result_ty, None | Some(Type::Never)) {
                result_ty = Some(arm_ty);
            }
            self.symbols.pop_scope();
        }

        // SE011: Non-exhaustive match
        if !has_wildcard_or_catch_all && !arms.is_empty() {
            if let Some(ref ename) = matched_enum_name {
                // Check if all variants of the known enum are covered
                if let Some(all_variants) = self.enum_variants.get(ename) {
                    let all_covered = all_variants.iter().all(|v| matched_variants.contains(v));
                    if !all_covered {
                        self.errors.push(SemanticError::NonExhaustiveMatch { span });
                    }
                }
                // Unknown enum — skip (can't verify)
            } else if matched_variants.is_empty() {
                // No enum variants and no wildcard — definitely non-exhaustive
                self.errors.push(SemanticError::NonExhaustiveMatch { span });
            }
        }

        result_ty.unwrap_or(Type::Void)
    }

    /// Registers pattern bindings in the current scope.
    fn check_pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Ident { name, span } => {
                self.symbols.define(Symbol {
                    name: name.clone(),
                    ty: Type::Unknown,
                    mutable: false,
                    span: *span,
                    used: false,
                });
            }
            Pattern::Tuple { elements, .. } => {
                for elem in elements {
                    self.check_pattern(elem);
                }
            }
            Pattern::Enum { fields, .. } => {
                for field in fields {
                    self.check_pattern(field);
                }
            }
            Pattern::Struct { fields, .. } => {
                for fp in fields {
                    if let Some(ref pat) = fp.pattern {
                        self.check_pattern(pat);
                    } else {
                        self.symbols.define(Symbol {
                            name: fp.name.clone(),
                            ty: Type::Unknown,
                            mutable: false,
                            span: fp.span,
                            used: false,
                        });
                    }
                }
            }
            Pattern::Wildcard { .. } | Pattern::Literal { .. } | Pattern::Range { .. } => {}
            Pattern::Or { patterns, .. } => {
                for p in patterns {
                    self.check_pattern(p);
                }
            }
            Pattern::Array {
                elements,
                rest,
                span,
                ..
            } => {
                for p in elements {
                    self.check_pattern(p);
                }
                if let Some(rest_name) = rest {
                    self.symbols.define(Symbol {
                        name: rest_name.clone(),
                        ty: Type::Unknown,
                        mutable: false,
                        span: *span,
                        used: false,
                    });
                }
            }
            Pattern::Binding {
                name,
                pattern,
                span,
                ..
            } => {
                self.symbols.define(Symbol {
                    name: name.clone(),
                    ty: Type::Unknown,
                    mutable: false,
                    span: *span,
                    used: false,
                });
                self.check_pattern(pattern);
            }
        }
    }

    /// Checks an array literal.
    fn check_array(&mut self, elements: &[Expr], _span: Span) -> Type {
        if elements.is_empty() {
            return Type::Array(Box::new(Type::Unknown));
        }
        let first_ty = self.check_expr(&elements[0]);
        for elem in elements.iter().skip(1) {
            let elem_ty = self.check_expr(elem);
            if !first_ty.is_compatible(&elem_ty) {
                self.errors.push(SemanticError::TypeMismatch {
                    expected: first_ty.display_name(),
                    found: elem_ty.display_name(),
                    span: elem.span(),
                    hint: None,
                });
            }
        }
        Type::Array(Box::new(first_ty))
    }

    /// Checks a pipeline expression: `x |> f`.
    fn check_pipe(&mut self, left: &Expr, right: &Expr, span: Span) -> Type {
        let arg_ty = self.check_expr(left);
        let fn_ty = self.check_expr(right);

        match fn_ty {
            Type::Function { params, ret } => {
                if params.len() != 1 {
                    self.errors.push(SemanticError::ArgumentCountMismatch {
                        expected: 1,
                        found: params.len(),
                        span,
                        hint: Some(
                            "pipeline `|>` requires a function that takes exactly 1 argument"
                                .into(),
                        ),
                    });
                } else if !params[0].is_compatible(&arg_ty) {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: params[0].display_name(),
                        found: arg_ty.display_name(),
                        span: left.span(),
                        hint: None,
                    });
                }
                *ret
            }
            Type::Unknown => Type::Unknown,
            _ => {
                self.errors.push(SemanticError::UndefinedFunction {
                    name: format!("{fn_ty}"),
                    span: right.span(),
                    suggestion: None,
                });
                Type::Unknown
            }
        }
    }

    /// Checks struct initialization.
    fn check_struct_init(
        &mut self,
        name: &str,
        fields: &[crate::parser::ast::FieldInit],
        span: Span,
    ) -> Type {
        let struct_ty = self.symbols.lookup(name).map(|s| s.ty.clone());

        match struct_ty {
            Some(Type::Struct {
                name: sname,
                fields: def_fields,
            }) => {
                // Build type variable substitution map for generic structs.
                // If a field type is TypeVar("T") and the value is i64, then T = i64.
                let mut subst: HashMap<String, Type> = HashMap::new();
                let is_generic = def_fields.values().any(|t| matches!(t, Type::TypeVar(_)));

                // Check each provided field
                for fi in fields {
                    let val_ty = self.check_expr(&fi.value);
                    if let Some(expected_ty) = def_fields.get(&fi.name) {
                        if is_generic {
                            if let Type::TypeVar(tv) = expected_ty {
                                // Infer: T = val_ty
                                if let Some(prev) = subst.get(tv) {
                                    if !prev.is_compatible(&val_ty) {
                                        self.errors.push(SemanticError::TypeMismatch {
                                            expected: prev.display_name(),
                                            found: val_ty.display_name(),
                                            span: fi.value.span(),
                                            hint: Some(format!(
                                                "type parameter `{tv}` was inferred as `{}` from another field",
                                                prev.display_name()
                                            )),
                                        });
                                    }
                                } else {
                                    subst.insert(tv.clone(), val_ty.clone());
                                }
                            } else if !expected_ty.is_compatible(&val_ty) {
                                self.errors.push(SemanticError::TypeMismatch {
                                    expected: expected_ty.display_name(),
                                    found: val_ty.display_name(),
                                    span: fi.value.span(),
                                    hint: None,
                                });
                            }
                        } else if !expected_ty.is_compatible(&val_ty) {
                            self.errors.push(SemanticError::TypeMismatch {
                                expected: expected_ty.display_name(),
                                found: val_ty.display_name(),
                                span: fi.value.span(),
                                hint: None,
                            });
                        }
                    }
                }

                // Check for missing required fields
                for fname in def_fields.keys() {
                    if !fields.iter().any(|fi| &fi.name == fname) {
                        self.errors.push(SemanticError::MissingField {
                            struct_name: sname.clone(),
                            field: fname.clone(),
                            span,
                        });
                    }
                }

                // Resolve generic fields with inferred types
                let resolved_fields = if is_generic && !subst.is_empty() {
                    def_fields
                        .iter()
                        .map(|(k, v)| {
                            let resolved = match v {
                                Type::TypeVar(tv) => {
                                    subst.get(tv).cloned().unwrap_or_else(|| v.clone())
                                }
                                other => other.clone(),
                            };
                            (k.clone(), resolved)
                        })
                        .collect()
                } else {
                    def_fields
                };

                Type::Struct {
                    name: sname,
                    fields: resolved_fields,
                }
            }
            _ => {
                // Struct not defined — duck-type it
                for fi in fields {
                    self.check_expr(&fi.value);
                }
                Type::Struct {
                    name: name.to_string(),
                    fields: HashMap::new(),
                }
            }
        }
    }

    /// Checks field access.
    fn check_field(&mut self, object: &Expr, field: &str, span: Span) -> Type {
        let obj_ty = self.check_expr(object);
        match &obj_ty {
            Type::Struct { fields, name } => {
                if let Some(ft) = fields.get(field) {
                    ft.clone()
                } else {
                    let field_names: Vec<String> = fields.keys().cloned().collect();
                    let suggestion = suggest_similar(field, &field_names);
                    self.errors.push(SemanticError::UndefinedVariable {
                        name: format!("{name}.{field}"),
                        span,
                        suggestion,
                    });
                    Type::Unknown
                }
            }
            Type::Tuple(elems) => {
                if let Ok(idx) = field.parse::<usize>() {
                    elems.get(idx).cloned().unwrap_or(Type::Unknown)
                } else {
                    Type::Unknown
                }
            }
            _ => Type::Unknown,
        }
    }

    /// Checks index access.
    ///
    /// When both the array length and index are compile-time constants,
    /// performs a static bounds check and emits a compile error on OOB.
    fn check_index(&mut self, object: &Expr, index: &Expr, _span: Span) -> Type {
        let obj_ty = self.check_expr(object);
        let idx_ty = self.check_expr(index);

        if !idx_ty.is_integer() && !matches!(idx_ty, Type::Unknown) {
            self.errors.push(SemanticError::TypeMismatch {
                expected: "integer".into(),
                found: idx_ty.display_name(),
                span: index.span(),
                hint: None,
            });
        }

        // Compile-time bounds check: if we know both array length and index value,
        // check at compile time that the index is within bounds.
        if let Type::Array(_) = &obj_ty {
            let known_len = self.try_const_array_len(object);
            let known_idx = self.try_const_index(index);
            if let (Some(len), Some(idx)) = (known_len, known_idx) {
                if idx < 0 || idx >= len as i64 {
                    self.errors.push(SemanticError::IndexOutOfBounds {
                        index: idx,
                        length: len,
                        span: index.span(),
                    });
                }
            }
        }

        match obj_ty {
            Type::Array(inner) => *inner,
            Type::Str => Type::Char,
            _ => Type::Unknown,
        }
    }

    /// Try to determine the compile-time length of an array expression.
    fn try_const_array_len(&self, expr: &Expr) -> Option<u64> {
        match expr {
            Expr::Array { elements, .. } => Some(elements.len() as u64),
            Expr::ArrayRepeat { count, .. } => {
                if let Expr::Literal {
                    kind: LiteralKind::Int(n),
                    ..
                } = count.as_ref()
                {
                    Some(*n as u64)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Try to determine the compile-time value of an index expression.
    fn try_const_index(&self, expr: &Expr) -> Option<i64> {
        match expr {
            Expr::Literal {
                kind: LiteralKind::Int(n),
                ..
            } => Some(*n),
            _ => None,
        }
    }

    /// Checks a method call.
    fn check_method_call(
        &mut self,
        receiver: &Expr,
        method: &str,
        args: &[CallArg],
        _span: Span,
    ) -> Type {
        let obj_ty = self.check_expr(receiver);
        for arg in args {
            self.check_expr(&arg.value);
        }

        // V18 2.11: Enforce @kernel/@device context for method calls
        self.check_context_call(method, _span);

        match (&obj_ty, method) {
            // String methods
            (Type::Str, "len") => Type::I64,
            (Type::Str, "contains" | "starts_with" | "ends_with" | "is_empty") => Type::Bool,
            (
                Type::Str,
                "trim" | "trim_start" | "trim_end" | "to_uppercase" | "to_lowercase" | "to_upper"
                | "to_lower" | "replace" | "rev" | "repeat",
            ) => Type::Str,
            (Type::Str, "split") => Type::Array(Box::new(Type::Str)),
            (Type::Str, "bytes") => Type::Array(Box::new(Type::I64)),
            (Type::Str, "chars") => Type::Array(Box::new(Type::Char)),
            (Type::Str, "index_of") => Type::Unknown, // returns Option
            (Type::Str, "parse_int") => Type::Unknown, // returns Result
            (Type::Str, "parse_float") => Type::Unknown, // returns Result
            (Type::Str, "substring") => Type::Str,
            // v35.3.2 (2026-05-09): char_at returns Char (not Str). The
            // interpreter has always returned Value::Char; the prior
            // analyzer-side Type::Str grouping caused SE004 mismatch
            // when callers compared `s.char_at(i) == 'X'`. Per
            // docs/archive/V35_3_2_LEXER_PERF_B0_FINDINGS.md.
            (Type::Str, "char_at") => Type::Char,
            // Array methods
            (Type::Array(_), "len") => Type::I64,
            (Type::Array(inner), "push") => Type::Array(inner.clone()),
            (Type::Array(_), "is_empty") => Type::Bool,
            (Type::Array(_), "contains") => Type::Bool,
            (Type::Array(_), "first" | "last") => Type::Unknown, // returns Option
            (Type::Array(_), "pop") => Type::Unknown,            // returns last element
            (Type::Array(inner), "insert") => Type::Array(inner.clone()),
            (Type::Array(inner), "remove") => Type::Array(inner.clone()),
            (Type::Array(_), "index_of") => Type::I64,
            (Type::Array(_), "reverse") => obj_ty.clone(),
            (Type::Array(_), "join") => Type::Str,
            // Map methods
            (Type::Unknown, "get" | "insert" | "remove" | "keys" | "values" | "entries") => {
                Type::Unknown
            }
            _ => Type::Unknown,
        }
    }

    // ── Type resolution ──

    /// Resolves a TypeExpr from the AST to a Type.
    pub(super) fn resolve_type(&mut self, ty: &TypeExpr) -> Type {
        match ty {
            TypeExpr::Simple { name, .. } => match name.as_str() {
                "void" => Type::Void,
                "never" => Type::Never,
                "bool" => Type::Bool,
                "i8" => Type::I8,
                "i16" => Type::I16,
                "i32" => Type::I32,
                "i64" => Type::I64,
                "i128" => Type::I128,
                "u1" | "u2" | "u3" | "u4" | "u5" | "u6" | "u7" => Type::U8,
                "u8" => Type::U8,
                "u16" => Type::U16,
                "u32" => Type::U32,
                "u64" => Type::U64,
                "u128" => Type::U128,
                "isize" => Type::ISize,
                "usize" => Type::USize,
                "f16" => Type::F16,
                "bf16" => Type::Bf16,
                "f32" => Type::F32,
                "f64" => Type::F64,
                "char" => Type::Char,
                "str" | "String" => Type::Str,
                "Tensor" => Type::dynamic_tensor(),
                "Quantized" => Type::Quantized {
                    element: Box::new(Type::F64),
                    bits: 0, // 0 = any bit width (polymorphic)
                },
                "any" => Type::Unknown,
                other => {
                    // Check type aliases first
                    if let Some(aliased) = self.type_aliases.get(other) {
                        return aliased.clone();
                    }
                    // Check if it's a known struct/enum
                    if let Some(sym) = self.symbols.lookup(other) {
                        sym.ty.clone()
                    } else {
                        Type::Named(other.to_string())
                    }
                }
            },
            TypeExpr::Array { element, .. } => Type::Array(Box::new(self.resolve_type(element))),
            TypeExpr::Tuple { elements, .. } => {
                Type::Tuple(elements.iter().map(|t| self.resolve_type(t)).collect())
            }
            TypeExpr::Fn {
                params,
                return_type,
                ..
            } => Type::Function {
                params: params.iter().map(|t| self.resolve_type(t)).collect(),
                ret: Box::new(self.resolve_type(return_type)),
            },
            TypeExpr::Reference {
                mutable,
                inner,
                lifetime,
                ..
            } => {
                let inner_ty = self.resolve_type(inner);
                let lt_id = lifetime
                    .as_ref()
                    .and_then(|name| self.resolve_lifetime(name));
                if *mutable {
                    Type::RefMut(Box::new(inner_ty), lt_id)
                } else {
                    Type::Ref(Box::new(inner_ty), lt_id)
                }
            }
            TypeExpr::Slice { element, .. } => Type::Array(Box::new(self.resolve_type(element))),
            TypeExpr::Generic { name, args, .. } => {
                // Resolve known generic containers
                match name.as_str() {
                    "Array" | "Vec" if args.len() == 1 => {
                        Type::Array(Box::new(self.resolve_type(&args[0])))
                    }
                    "Future" if args.len() == 1 => Type::Future {
                        inner: Box::new(self.resolve_type(&args[0])),
                    },
                    other => {
                        // Check type aliases
                        if let Some(aliased) = self.type_aliases.get(other) {
                            return aliased.clone();
                        }
                        Type::Named(other.to_string())
                    }
                }
            }
            TypeExpr::Path { segments, .. } => {
                Type::Named(segments.last().cloned().unwrap_or_default())
            }
            TypeExpr::Tensor {
                element_type,
                dims,
                span,
            } => {
                let elem = self.resolve_type(element_type);
                if elem.is_tensor() {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: "scalar element type (f32, f64, i32, ...)".into(),
                        found: elem.display_name(),
                        span: *span,
                        hint: None,
                    });
                }
                Type::Tensor {
                    element: Box::new(elem),
                    // P3 (D3a): symbolic dims erase to dynamic in the value
                    // type; per-call unification happens via the symbolic
                    // signature table in check_call.
                    dims: dims
                        .iter()
                        .map(|d| match d {
                            TensorDimExpr::Known(n) => Some(*n),
                            TensorDimExpr::Wildcard | TensorDimExpr::Sym(_) => None,
                        })
                        .collect(),
                }
            }
            TypeExpr::Pointer { .. } => Type::Unknown,
            TypeExpr::DynTrait {
                trait_name, span, ..
            } => {
                // Validate the trait exists
                if !self.traits.contains_key(trait_name) {
                    self.errors.push(SemanticError::UnknownTrait {
                        name: trait_name.clone(),
                        span: *span,
                    });
                }
                Type::DynTrait(trait_name.clone())
            }
            TypeExpr::Refinement { base_type, .. } => {
                // Resolve the base type; predicate checking deferred to runtime/SMT.
                self.resolve_type(base_type)
            }
            TypeExpr::Pi { return_type, .. } => {
                // Pi types resolve to their return type for basic type checking.
                self.resolve_type(return_type)
            }
            TypeExpr::Sigma {
                fst_type, snd_type, ..
            } => {
                // Sigma types resolve to a tuple of (fst, snd).
                let t1 = self.resolve_type(fst_type);
                let t2 = self.resolve_type(snd_type);
                Type::Tuple(vec![t1, t2])
            }
        }
    }

    /// Checks lifetime elision rules for a function definition.
    ///
    /// Implements the three Rust-inspired lifetime elision rules:
    /// 1. Each elided lifetime in input position becomes a distinct lifetime parameter.
    /// 2. If there is exactly one input lifetime, it is assigned to all elided output lifetimes.
    /// 3. If there is a `&self` or `&mut self` parameter, its lifetime is assigned to all
    ///    elided output lifetimes.
    ///
    /// This function validates that explicitly annotated lifetimes are consistent
    /// and warns about unnecessary annotations that match elision rules.
    pub fn check_lifetime_elision(&mut self, fndef: &crate::parser::ast::FnDef) {
        // Collect lifetimes from parameters
        let mut input_lifetimes = Vec::new();
        let mut has_self_ref = false;
        let mut self_lifetime: Option<String> = None;
        // Count total reference params (including elided) for elision rule checking
        let mut ref_param_count: usize = 0;

        for param in &fndef.params {
            let mut param_lifetimes = Vec::new();
            collect_lifetimes_from_type(&param.ty, &mut param_lifetimes);
            // Count if this param is or contains a reference
            if Self::has_elided_reference(&param.ty) || !param_lifetimes.is_empty() {
                ref_param_count += 1;
            }
            if param.name == "self" {
                has_self_ref = true;
                if let Some(lt) = param_lifetimes.first() {
                    self_lifetime = Some(lt.clone());
                }
            }
            input_lifetimes.extend(param_lifetimes);
        }

        // Check for duplicate lifetime param declarations
        let mut seen_lifetimes = std::collections::HashSet::new();
        for lp in &fndef.lifetime_params {
            if !seen_lifetimes.insert(lp.name.clone()) {
                self.errors.push(SemanticError::LifetimeConflict {
                    name: lp.name.clone(),
                    span: lp.span,
                });
            }
        }

        // Validate that lifetimes used in params are declared
        let declared: std::collections::HashSet<String> = fndef
            .lifetime_params
            .iter()
            .map(|lp| lp.name.clone())
            .collect();

        for lt in &input_lifetimes {
            if lt != "static" && lt != "_" && !declared.contains(lt) {
                self.errors.push(SemanticError::LifetimeMismatch {
                    expected: "declared lifetime".into(),
                    found: lt.clone(),
                    span: fndef.span,
                });
            }
        }

        // Collect output lifetimes (from return type)
        if let Some(ref ret_ty) = fndef.return_type {
            let mut output_lifetimes = Vec::new();
            collect_lifetimes_from_type(ret_ty, &mut output_lifetimes);

            for lt in &output_lifetimes {
                if lt != "static" && lt != "_" && !declared.contains(lt) {
                    self.errors.push(SemanticError::LifetimeMismatch {
                        expected: "declared lifetime".into(),
                        found: lt.clone(),
                        span: fndef.span,
                    });
                }
            }

            // Elision rule 2 & 3: validate output lifetimes
            // If there's exactly one input lifetime/ref-param or &self, output can use it
            let has_single_input =
                ref_param_count == 1 || (input_lifetimes.len() == 1 && ref_param_count <= 1);
            let elision_source = if has_self_ref {
                self_lifetime.clone().or(Some("self".to_string()))
            } else if has_single_input {
                input_lifetimes.first().cloned().or(Some("_".to_string()))
            } else {
                None
            };

            // Check for ambiguous elision: return type contains &T without lifetime
            // and there are multiple ref-params with no &self.
            if elision_source.is_none() && ref_param_count > 1 {
                let has_elided_output_ref =
                    Self::has_elided_reference(ret_ty) && output_lifetimes.is_empty();
                if has_elided_output_ref {
                    self.errors.push(SemanticError::LifetimeMismatch {
                        expected: "explicit lifetime annotation".into(),
                        found: "ambiguous elided lifetime in return type".into(),
                        span: fndef.span,
                    });
                }
            }
        }
    }

    /// Checks if a type expression contains a reference without an explicit lifetime.
    fn has_elided_reference(ty: &crate::parser::ast::TypeExpr) -> bool {
        match ty {
            crate::parser::ast::TypeExpr::Reference { lifetime: None, .. } => true,
            crate::parser::ast::TypeExpr::Reference {
                lifetime: Some(_),
                inner,
                ..
            } => Self::has_elided_reference(inner),
            crate::parser::ast::TypeExpr::Generic { args, .. } => {
                args.iter().any(Self::has_elided_reference)
            }
            crate::parser::ast::TypeExpr::Tuple { elements, .. } => {
                elements.iter().any(Self::has_elided_reference)
            }
            crate::parser::ast::TypeExpr::Array { element, .. }
            | crate::parser::ast::TypeExpr::Slice { element, .. } => {
                Self::has_elided_reference(element)
            }
            _ => false,
        }
    }
}

/// Collects all lifetime names referenced in a type expression.
///
/// Walks the type expression tree and extracts lifetime annotations
/// from reference types. Used by lifetime elision checking.
pub fn collect_lifetimes_from_type(ty: &crate::parser::ast::TypeExpr, out: &mut Vec<String>) {
    match ty {
        crate::parser::ast::TypeExpr::Reference {
            lifetime, inner, ..
        } => {
            if let Some(lt) = lifetime {
                out.push(lt.clone());
            }
            collect_lifetimes_from_type(inner, out);
        }
        crate::parser::ast::TypeExpr::Generic { args, .. } => {
            for arg in args {
                collect_lifetimes_from_type(arg, out);
            }
        }
        crate::parser::ast::TypeExpr::Tuple { elements, .. } => {
            for elem in elements {
                collect_lifetimes_from_type(elem, out);
            }
        }
        crate::parser::ast::TypeExpr::Array { element, .. }
        | crate::parser::ast::TypeExpr::Slice { element, .. } => {
            collect_lifetimes_from_type(element, out);
        }
        crate::parser::ast::TypeExpr::Pointer { inner, .. } => {
            collect_lifetimes_from_type(inner, out);
        }
        crate::parser::ast::TypeExpr::Fn {
            params,
            return_type,
            ..
        } => {
            for p in params {
                collect_lifetimes_from_type(p, out);
            }
            collect_lifetimes_from_type(return_type, out);
        }
        _ => {}
    }
}
