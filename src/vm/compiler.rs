//! AST → Bytecode compiler for the Fajar Lang VM.

use std::collections::HashMap;

use crate::interpreter::value::{FnValue, Value};
use crate::parser::ast::*;

use super::chunk::{Chunk, FunctionEntry};
use super::instruction::Op;

/// The largest literal count compiled for `[value; count]`: the elements
/// are compiled one by one.
const MAX_REPEAT_LITERAL: i64 = 4096;

/// Scope for tracking local variables during compilation.
#[derive(Debug)]
struct Local {
    name: String,
    depth: u32,
}

/// Break/continue target for loop compilation.
#[derive(Debug, Clone)]
struct LoopContext {
    /// Where to jump for `continue`, when that is already known: the start
    /// of a `while` or `loop`. A `for` loop continues at its increment,
    /// which is compiled after the body.
    continue_target: Option<usize>,
    /// Placeholder offsets for `continue` in a `for` loop, patched to the
    /// increment once it is compiled.
    continue_patches: Vec<usize>,
    /// Placeholder offsets for `break` that need patching.
    break_patches: Vec<usize>,
    /// Whether `break value` gives the loop its value (`loop`), or the loop
    /// is `null` whatever it was left with (`while`, `for`).
    yields_break_value: bool,
}

/// Compiles an AST into bytecode.
pub struct Compiler {
    /// The bytecode chunk being built.
    chunk: Chunk,
    /// Local variable stack for the current function scope.
    locals: Vec<Local>,
    /// Current scope depth (0 = global).
    scope_depth: u32,
    /// Active loop contexts for break/continue.
    loop_stack: Vec<LoopContext>,
    /// Map of function names → indices in chunk.functions.
    function_map: HashMap<String, usize>,
    /// Struct definitions (name → field names).
    struct_defs: HashMap<String, Vec<String>>,
    /// Whether we are currently compiling inside a function body.
    in_function: bool,
    /// Constructs met in the program that this compiler cannot compile.
    /// They used to be skipped or compiled into code that runs away.
    unsupported: std::collections::BTreeSet<&'static str>,
    /// The most local variables alive at once in the function (or the
    /// top-level code) being compiled. The VM reserves that many slots at
    /// the bottom of the frame; values under computation live above them.
    max_locals: usize,
}

impl Default for Compiler {
    fn default() -> Self {
        Self::new()
    }
}

impl Compiler {
    /// Creates a new compiler.
    pub fn new() -> Self {
        Self {
            chunk: Chunk::new(),
            locals: Vec::new(),
            scope_depth: 0,
            loop_stack: Vec::new(),
            function_map: HashMap::new(),
            struct_defs: HashMap::new(),
            in_function: false,
            unsupported: std::collections::BTreeSet::new(),
            max_locals: 0,
        }
    }

    /// Compiles a program, or returns the constructs in it that the
    /// bytecode VM does not support.
    ///
    /// [`Self::compile`] skips such constructs: a loop label is ignored, a
    /// macro call compiles to nothing. Code that runs a program for a user
    /// calls this function instead.
    pub fn compile_checked(mut self, program: &Program) -> Result<Chunk, Vec<&'static str>> {
        self.compile_program(program);
        if self.unsupported.is_empty() {
            Ok(self.chunk)
        } else {
            Err(self.unsupported.into_iter().collect())
        }
    }

    /// Compiles a program and returns the bytecode chunk.
    pub fn compile(mut self, program: &Program) -> Chunk {
        self.compile_program(program);
        self.chunk
    }

    /// Compiles `program` into `self.chunk`.
    fn compile_program(&mut self, program: &Program) {
        // First pass: register all function and struct definitions
        for item in &program.items {
            match item {
                // The functions of an impl block are called as `Type::name`.
                Item::ImplBlock(imp) => {
                    for method in &imp.methods {
                        let full_name = format!("{}::{}", imp.target_type, method.name);
                        let idx = self.chunk.functions.len();
                        self.function_map.insert(full_name.clone(), idx);
                        self.chunk.functions.push(FunctionEntry {
                            name: full_name,
                            arity: method.params.len() as u8,
                            local_count: 0,
                            code_start: 0,
                            code_end: 0,
                        });
                    }
                }
                Item::FnDef(f) => {
                    let idx = self.chunk.functions.len();
                    self.function_map.insert(f.name.clone(), idx);
                    // Placeholder entry, will be filled during compilation
                    self.chunk.functions.push(FunctionEntry {
                        name: f.name.clone(),
                        arity: f.params.len() as u8,
                        local_count: 0,
                        code_start: 0,
                        code_end: 0,
                    });
                }
                Item::StructDef(s) => {
                    let fields: Vec<String> = s.fields.iter().map(|f| f.name.clone()).collect();
                    self.struct_defs.insert(s.name.clone(), fields);
                }
                _ => {}
            }
        }

        // Second pass: compile top-level statements and function bodies
        for item in &program.items {
            self.compile_item(item);
        }

        self.emit(Op::Halt, 0);
        self.chunk.top_level_locals = self.max_locals as u32;
    }

    // ── Item compilation ────────────────────────────────────────────

    fn compile_item(&mut self, item: &Item) {
        match item {
            Item::FnDef(f) => self.compile_fn_def(f),
            Item::StructDef(_) => {} // Already registered
            Item::UnionDef(_) => {}  // Registered similarly to struct
            Item::EnumDef(e) => self.compile_enum_def(e),
            Item::ConstDef(c) => self.compile_const_def(c),
            Item::StaticDef(s) => {
                // For VM, treat static mut like a const def
                self.compile_const_def(&ConstDef {
                    is_pub: s.is_pub,
                    doc_comment: s.doc_comment.clone(),
                    annotation: s.annotation.clone(),
                    name: s.name.clone(),
                    ty: s.ty.clone(),
                    value: s.value.clone(),
                    span: s.span,
                });
            }
            Item::ServiceDef(svc) => {
                for handler in &svc.handlers {
                    self.compile_fn_def(handler);
                }
            }
            Item::Stmt(stmt) => self.compile_stmt(stmt),
            Item::ImplBlock(imp) => {
                for method in &imp.methods {
                    // Registered in the first pass as TypeName::method_name.
                    // The body used to be looked up under the bare name, not
                    // found and never compiled: a call jumped to offset 0.
                    let full_name = format!("{}::{}", imp.target_type, method.name);
                    self.compile_fn_def_as(method, &full_name);
                }
            }
            Item::ModDecl(module) => {
                // The items of a module are not compiled; a call to one of
                // them would find no function.
                if module.body.as_ref().is_some_and(|items| !items.is_empty()) {
                    self.unsupported
                        .insert("a module with items (`mod name { ... }`)");
                }
            }
            Item::GlobalAsm(_) => {
                self.unsupported.insert("`global_asm!`");
            }
            Item::MacroRulesDef(_) => {
                self.unsupported.insert("a macro definition");
            }
            Item::UseDecl(_)
            | Item::TraitDef(_)
            | Item::ExternFn(_)
            | Item::TypeAlias(_)
            | Item::EffectDecl(_)
            | Item::EffectComposition(_) => {
                // Declarations without code of their own. What they name is
                // unknown to the VM, which says so when it is used.
            }
        }
    }

    fn compile_fn_def(&mut self, f: &FnDef) {
        self.compile_fn_def_as(f, &f.name);
    }

    /// Compiles the body of `f` into the function registered as `name`.
    fn compile_fn_def_as(&mut self, f: &FnDef, name: &str) {
        let func_idx = match self.function_map.get(name) {
            Some(&idx) => idx,
            None => {
                // Only the functions at the top level and in `impl` blocks
                // are registered. This one used to be dropped.
                self.unsupported
                    .insert("a function declared inside another function");
                return;
            }
        };

        let saved_locals = std::mem::take(&mut self.locals);
        let saved_depth = self.scope_depth;
        let saved_in_fn = self.in_function;
        let saved_max = std::mem::take(&mut self.max_locals);

        self.scope_depth = 1;
        self.in_function = true;

        // Parameters become local variables
        for param in &f.params {
            self.add_local(&param.name);
        }

        let code_start = self.chunk.current_offset();

        // Compile body
        self.compile_expr(&f.body);
        self.emit(Op::Return, 0);

        let code_end = self.chunk.current_offset();
        let local_count = self.max_locals as u32;

        // Update function entry
        self.chunk.functions[func_idx].code_start = code_start;
        self.chunk.functions[func_idx].code_end = code_end;
        self.chunk.functions[func_idx].local_count = local_count;

        self.locals = saved_locals;
        self.scope_depth = saved_depth;
        self.in_function = saved_in_fn;
        self.max_locals = saved_max;
    }

    fn compile_enum_def(&mut self, e: &crate::parser::ast::EnumDef) {
        for variant in &e.variants {
            let qualified = format!("{}::{}", e.name, variant.name);
            let has_data = !variant.fields.is_empty();
            if !has_data {
                // Unit variant: register as global enum value
                let name_idx = self.chunk.add_name(&variant.name);
                self.emit(Op::NewEnum(name_idx, false), 0);
                let global_idx = self.chunk.add_name(&qualified);
                self.emit(Op::DefineGlobal(global_idx), 0);
            }
            // Variants with data are constructed at call site
        }
    }

    fn compile_const_def(&mut self, c: &ConstDef) {
        self.compile_expr(&c.value);
        let name_idx = self.chunk.add_name(&c.name);
        self.emit(Op::DefineGlobal(name_idx), 0);
    }

    // ── Statement compilation ───────────────────────────────────────

    fn compile_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { name, value, .. } => {
                self.compile_expr(value);
                if self.scope_depth > 0 && self.in_function {
                    // Local variable: the value goes into its slot and off
                    // the operand stack. It used to stay there, one more
                    // each time the `let` ran.
                    let slot = self.add_local(name);
                    self.store_local(slot);
                } else {
                    // Global variable
                    let name_idx = self.chunk.add_name(name);
                    self.emit(Op::DefineGlobal(name_idx), 0);
                }
            }
            Stmt::Const { name, value, .. } => {
                self.compile_expr(value);
                let name_idx = self.chunk.add_name(name);
                self.emit(Op::DefineGlobal(name_idx), 0);
            }
            Stmt::Expr { expr, .. } => {
                self.compile_expr(expr);
                self.emit(Op::Pop, 0);
            }
            Stmt::Return { value, .. } => {
                if let Some(val) = value {
                    self.compile_expr(val);
                } else {
                    let idx = self.chunk.add_constant(Value::Null);
                    self.emit(Op::Const(idx), 0);
                }
                self.emit(Op::Return, 0);
            }
            Stmt::Break { value, label, .. } => {
                if label.is_some() {
                    self.unsupported.insert("a loop label (`break 'name`)");
                }
                if let Some(val) = value {
                    self.compile_expr(val);
                } else {
                    let idx = self.chunk.add_constant(Value::Null);
                    self.emit(Op::Const(idx), 0);
                }
                // Only `loop` takes its value from `break`; after a `while`
                // or `for` the value would stay on the stack.
                if !self
                    .loop_stack
                    .last()
                    .is_some_and(|ctx| ctx.yields_break_value)
                {
                    self.emit(Op::Pop, 0);
                }
                let jump_offset = self.emit(Op::Jump(0), 0);
                if let Some(ctx) = self.loop_stack.last_mut() {
                    ctx.break_patches.push(jump_offset);
                }
            }
            Stmt::Continue { label, .. } => {
                if label.is_some() {
                    self.unsupported.insert("a loop label (`continue 'name`)");
                }
                let target = self.loop_stack.last().map(|ctx| ctx.continue_target);
                match target {
                    Some(Some(target)) => {
                        self.emit(Op::Jump(target as u32), 0);
                    }
                    // A `for` loop: the increment is not compiled yet.
                    // Jumping to the loop start skipped it, and the loop
                    // never ended.
                    Some(None) => {
                        let jump = self.emit(Op::Jump(0), 0);
                        if let Some(ctx) = self.loop_stack.last_mut() {
                            ctx.continue_patches.push(jump);
                        }
                    }
                    None => {}
                }
            }
            Stmt::Item(item) => self.compile_item(item),
        }
    }

    // ── Expression compilation ──────────────────────────────────────

    fn compile_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Literal { kind, .. } => self.compile_literal(kind),
            Expr::Ident { name, .. } => self.compile_ident(name),
            Expr::Binary {
                left, op, right, ..
            } => {
                match op {
                    BinOp::And => {
                        // Short-circuit: if LHS false, skip RHS, result is false
                        self.compile_expr(left);
                        self.emit(Op::Dup, 0);
                        let jump = self.emit(Op::JumpIfFalse(0), 0);
                        self.emit(Op::Pop, 0); // discard LHS true value
                        self.compile_expr(right);
                        let end = self.chunk.current_offset();
                        self.chunk.patch_jump(jump, end);
                    }
                    BinOp::Or => {
                        // Short-circuit: if LHS true, skip RHS, result is true
                        self.compile_expr(left);
                        self.emit(Op::Dup, 0);
                        let jump = self.emit(Op::JumpIfTrue(0), 0);
                        self.emit(Op::Pop, 0); // discard LHS false value
                        self.compile_expr(right);
                        let end = self.chunk.current_offset();
                        self.chunk.patch_jump(jump, end);
                    }
                    _ => {
                        self.compile_expr(left);
                        self.compile_expr(right);
                        self.emit_binop(*op);
                    }
                }
            }
            Expr::Unary { op, operand, .. } => {
                self.compile_expr(operand);
                match op {
                    UnaryOp::Neg => self.emit(Op::Neg, 0),
                    UnaryOp::Not => self.emit(Op::Not, 0),
                    UnaryOp::BitNot => self.emit(Op::BitNot, 0),
                    _ => {
                        self.unsupported.insert("a reference (`&`, `&mut`, `*`)");
                        0
                    }
                };
            }
            Expr::Call { callee, args, .. } => {
                self.compile_call(callee, args);
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                self.compile_method_call(receiver, method, args);
            }
            Expr::Field { object, field, .. } => {
                self.compile_expr(object);
                let name_idx = self.chunk.add_name(field);
                self.emit(Op::GetField(name_idx), 0);
            }
            Expr::Index { object, index, .. } => {
                self.compile_expr(object);
                self.compile_expr(index);
                self.emit(Op::GetIndex, 0);
            }
            Expr::Block { stmts, expr, .. } => {
                self.begin_scope();
                for stmt in stmts {
                    self.compile_stmt(stmt);
                }
                if let Some(tail) = expr {
                    self.compile_expr(tail);
                } else {
                    let idx = self.chunk.add_constant(Value::Null);
                    self.emit(Op::Const(idx), 0);
                }
                self.end_scope();
            }
            Expr::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.compile_expr(condition);
                let jump_false = self.emit(Op::JumpIfFalse(0), 0);
                self.compile_expr(then_branch);
                let jump_end = self.emit(Op::Jump(0), 0);
                let else_start = self.chunk.current_offset();
                self.chunk.patch_jump(jump_false, else_start);
                if let Some(else_b) = else_branch {
                    self.compile_expr(else_b);
                } else {
                    let idx = self.chunk.add_constant(Value::Null);
                    self.emit(Op::Const(idx), 0);
                }
                let end = self.chunk.current_offset();
                self.chunk.patch_jump(jump_end, end);
            }
            Expr::While {
                label,
                condition,
                body,
                ..
            } => {
                self.note_label(label);
                let loop_start = self.chunk.current_offset();
                self.loop_stack.push(LoopContext {
                    continue_target: Some(loop_start),
                    continue_patches: Vec::new(),
                    break_patches: Vec::new(),
                    yields_break_value: false,
                });

                self.compile_expr(condition);
                let exit_jump = self.emit(Op::JumpIfFalse(0), 0);

                self.compile_expr(body);
                self.emit(Op::Pop, 0); // discard body value

                self.emit(Op::Jump(loop_start as u32), 0);

                let after = self.chunk.current_offset();
                self.chunk.patch_jump(exit_jump, after);

                // Push null as the while expression's value
                let idx = self.chunk.add_constant(Value::Null);
                self.emit(Op::Const(idx), 0);

                let ctx = self
                    .loop_stack
                    .pop()
                    .expect("loop stack empty: while loop has no matching context");
                for patch in ctx.break_patches {
                    self.chunk.patch_jump(patch, after);
                }
            }
            Expr::Loop { label, body, .. } => {
                self.note_label(label);
                let loop_start = self.chunk.current_offset();
                self.loop_stack.push(LoopContext {
                    continue_target: Some(loop_start),
                    continue_patches: Vec::new(),
                    break_patches: Vec::new(),
                    yields_break_value: true,
                });

                self.compile_expr(body);
                self.emit(Op::Pop, 0); // discard body value

                self.emit(Op::Jump(loop_start as u32), 0);

                let after = self.chunk.current_offset();
                let ctx = self
                    .loop_stack
                    .pop()
                    .expect("loop stack empty: loop has no matching context");
                for patch in ctx.break_patches {
                    self.chunk.patch_jump(patch, after);
                }
            }
            Expr::For {
                label,
                variable,
                iterable,
                body,
                ..
            } => {
                self.note_label(label);
                self.compile_for(variable, iterable, body);
            }
            Expr::Match { subject, arms, .. } => {
                self.compile_match(subject, arms);
            }
            Expr::Assign {
                target, op, value, ..
            } => {
                self.compile_assign(target, op, value);
            }
            Expr::Pipe { left, right, .. } => {
                // x |> f  → f(x)
                // Stack needs: [callee, arg] then Call(1)
                self.compile_expr(right); // push callee (the function)
                self.compile_expr(left); // push arg (the value)
                self.emit(Op::Call(1), 0);
            }
            Expr::Array { elements, .. } => {
                for el in elements {
                    self.compile_expr(el);
                }
                self.emit(Op::NewArray(elements.len() as u32), 0);
            }
            Expr::ArrayRepeat { value, count, .. } => {
                // The elements are compiled one by one, so the count has
                // to be a small literal. Any other count gave one element.
                let n = match count.as_ref() {
                    Expr::Literal {
                        kind: LiteralKind::Int(n),
                        ..
                    } if (0..=MAX_REPEAT_LITERAL).contains(n) => *n as usize,
                    _ => {
                        self.unsupported
                            .insert("`[value; count]` with a count that is not a small literal");
                        0
                    }
                };
                for _ in 0..n {
                    self.compile_expr(value);
                }
                self.emit(Op::NewArray(n as u32), 0);
            }
            Expr::Tuple { elements, .. } => {
                for el in elements {
                    self.compile_expr(el);
                }
                self.emit(Op::NewTuple(elements.len() as u32), 0);
            }
            Expr::Range {
                start,
                end,
                inclusive,
                ..
            } => {
                // Only `for` over a range is compiled (in `compile_for`). A
                // range as a value was an array of its two bounds.
                let _ = (start, end, inclusive);
                self.unsupported
                    .insert("a range used as a value (outside `for ... in a..b`)");
                let idx = self.chunk.add_constant(Value::Null);
                self.emit(Op::Const(idx), 0);
            }
            Expr::Cast { expr, .. } => {
                // A cast did nothing: `3.7 as i64` stayed 3.7.
                self.compile_expr(expr);
                self.unsupported.insert("a cast (`value as Type`)");
            }
            Expr::Try { expr, .. } => {
                // `?` did nothing: an `Err` went on as a value.
                self.compile_expr(expr);
                self.unsupported.insert("the `?` operator");
            }
            Expr::Closure { params, body, .. } => {
                self.compile_closure(params, body);
            }
            Expr::StructInit { name, fields, .. } => {
                for f in fields {
                    let name_idx = self.chunk.add_name(&f.name);
                    let idx = self.chunk.add_constant(Value::Int(name_idx as i64));
                    self.emit(Op::Const(idx), 0);
                    self.compile_expr(&f.value);
                }
                // Push field count before NewStruct (engine pops it first)
                let fc = self.chunk.add_constant(Value::Int(fields.len() as i64));
                self.emit(Op::Const(fc), 0);
                let name_idx = self.chunk.add_name(name);
                self.emit(Op::NewStruct(name_idx), 0);
            }
            Expr::Grouped { expr, .. } => {
                self.compile_expr(expr);
            }
            Expr::Path { segments, .. } => {
                let full = segments.join("::");
                self.compile_ident(&full);
            }
            Expr::Await { expr, .. } => {
                self.compile_expr(expr);
                self.unsupported.insert("`await`");
            }
            Expr::AsyncBlock { body, .. } => {
                self.compile_expr(body);
                self.unsupported.insert("an `async` block");
            }
            Expr::InlineAsm { .. } => {
                self.unsupported.insert("inline assembly (`asm!`)");
            }
            Expr::FString { .. } => {
                self.unsupported.insert("an f-string");
            }
            Expr::HandleEffect { .. } | Expr::ResumeExpr { .. } => {
                self.unsupported
                    .insert("an effect handler (`handle`, `resume`)");
            }
            Expr::Comptime { body, .. } => {
                // In VM mode, comptime blocks are compiled normally.
                self.compile_expr(body);
            }
            Expr::MacroInvocation { .. } | Expr::MacroVar { .. } => {
                self.unsupported.insert("a macro call");
            }
            Expr::Yield { .. } => {
                self.unsupported.insert("`yield`");
            }
        }
    }

    fn compile_literal(&mut self, kind: &LiteralKind) {
        let value = match kind {
            LiteralKind::Int(n) => Value::Int(*n),
            LiteralKind::Float(f) => Value::Float(*f),
            LiteralKind::String(s) => Value::Str(s.clone()),
            LiteralKind::RawString(s) => Value::Str(s.clone()),
            LiteralKind::Char(c) => Value::Char(*c),
            LiteralKind::Bool(b) => Value::Bool(*b),
            LiteralKind::Null => Value::Null,
        };
        let idx = self.chunk.add_constant(value);
        self.emit(Op::Const(idx), 0);
    }

    fn compile_ident(&mut self, name: &str) {
        // Check locals first (innermost scope)
        for (i, local) in self.locals.iter().enumerate().rev() {
            if local.name == name {
                self.emit(Op::GetLocal(i as u32), 0);
                return;
            }
        }
        // Global
        let name_idx = self.chunk.add_name(name);
        self.emit(Op::GetGlobal(name_idx), 0);
    }

    fn emit_binop(&mut self, op: BinOp) {
        let instruction = match op {
            BinOp::Add => Op::Add,
            BinOp::Sub => Op::Sub,
            BinOp::Mul => Op::Mul,
            BinOp::Div => Op::Div,
            BinOp::Rem => Op::Rem,
            BinOp::Pow => Op::Pow,
            BinOp::Eq => Op::Eq,
            BinOp::Ne => Op::Ne,
            BinOp::Lt => Op::Lt,
            BinOp::Gt => Op::Gt,
            BinOp::Le => Op::Le,
            BinOp::Ge => Op::Ge,
            BinOp::And | BinOp::Or => unreachable!("handled in compile_expr"),
            BinOp::BitAnd => Op::BitAnd,
            BinOp::BitOr => Op::BitOr,
            BinOp::BitXor => Op::BitXor,
            BinOp::Shl => Op::Shl,
            BinOp::Shr => Op::Shr,
            BinOp::MatMul => {
                self.unsupported.insert("the matrix product (`@`)");
                Op::Mul
            }
        };
        self.emit(instruction, 0);
    }

    fn compile_call(&mut self, callee: &Expr, args: &[CallArg]) {
        // Check if callee is a known function name
        if let Expr::Ident { name, .. } = callee {
            // Check for builtins: print, println
            if name == "print" {
                if args.len() != 1 {
                    // The instruction prints one value; the others stayed
                    // on the stack.
                    self.unsupported
                        .insert("`print` or `println` with other than one argument");
                }
                for arg in args {
                    self.compile_expr(&arg.value);
                }
                self.emit(Op::Print, 0);
                let idx = self.chunk.add_constant(Value::Null);
                self.emit(Op::Const(idx), 0);
                return;
            }
            if name == "println" {
                if args.len() != 1 {
                    // The instruction prints one value; the others stayed
                    // on the stack.
                    self.unsupported
                        .insert("`print` or `println` with other than one argument");
                }
                for arg in args {
                    self.compile_expr(&arg.value);
                }
                self.emit(Op::Println, 0);
                let idx = self.chunk.add_constant(Value::Null);
                self.emit(Op::Const(idx), 0);
                return;
            }
        }

        // General function call: push callee, push args, Call
        self.compile_expr(callee);
        for arg in args {
            self.compile_expr(&arg.value);
        }
        self.emit(Op::Call(args.len() as u8), 0);
    }

    fn compile_method_call(&mut self, receiver: &Expr, _method: &str, args: &[CallArg]) {
        // There is no instruction for a method call. The code emitted here
        // read a field with the name of the method, which failed.
        self.unsupported
            .insert("a method call (`value.method(...)`)");
        self.compile_expr(receiver);
        for arg in args {
            self.compile_expr(&arg.value);
            self.emit(Op::Pop, 0);
        }
    }

    fn compile_assign(&mut self, target: &Expr, op: &AssignOp, value: &Expr) {
        match op {
            AssignOp::Assign => {
                self.compile_expr(value);
            }
            _ => {
                // Compound assignment: load target, compute, store
                self.compile_expr(target);
                self.compile_expr(value);
                match op {
                    AssignOp::AddAssign => self.emit(Op::Add, 0),
                    AssignOp::SubAssign => self.emit(Op::Sub, 0),
                    AssignOp::MulAssign => self.emit(Op::Mul, 0),
                    AssignOp::DivAssign => self.emit(Op::Div, 0),
                    AssignOp::RemAssign => self.emit(Op::Rem, 0),
                    AssignOp::BitAndAssign => self.emit(Op::BitAnd, 0),
                    AssignOp::BitOrAssign => self.emit(Op::BitOr, 0),
                    AssignOp::BitXorAssign => self.emit(Op::BitXor, 0),
                    AssignOp::ShlAssign => self.emit(Op::Shl, 0),
                    AssignOp::ShrAssign => self.emit(Op::Shr, 0),
                    AssignOp::Assign => unreachable!(),
                };
            }
        }

        // Store to target
        match target {
            Expr::Ident { name, .. } => {
                // The stored value stays on the stack as the value of the
                // assignment. (Loading it again left a copy behind on every
                // assignment.)
                for (i, local) in self.locals.iter().enumerate().rev() {
                    if local.name == *name {
                        self.emit(Op::SetLocal(i as u32), 0);
                        return;
                    }
                }
                let name_idx = self.chunk.add_name(name);
                self.emit(Op::SetGlobal(name_idx), 0);
            }
            _ => {
                // An element, a field or anything else: the code for these
                // changed a copy, or failed with a type error.
                self.unsupported
                    .insert("an assignment to an element or a field (`a[i] = v`, `p.x = v`)");
            }
        }
    }

    /// Records a loop label: the VM has no way to leave an outer loop.
    fn note_label(&mut self, label: &Option<String>) {
        if label.is_some() {
            self.unsupported.insert("a loop label (`'name: while ...`)");
        }
    }

    /// Points the `continue` jumps of the innermost loop at the instruction
    /// that is compiled next.
    fn patch_continues(&mut self) {
        let here = self.chunk.current_offset();
        let patches = match self.loop_stack.last_mut() {
            Some(ctx) => std::mem::take(&mut ctx.continue_patches),
            None => return,
        };
        for patch in patches {
            self.chunk.patch_jump(patch, here);
        }
    }

    fn compile_for(&mut self, variable: &str, iterable: &Expr, body: &Expr) {
        // For range expressions, use a simple counter-based loop
        if let Expr::Range {
            start,
            end,
            inclusive,
            ..
        } = iterable
        {
            self.compile_for_range(variable, start.as_deref(), end.as_deref(), *inclusive, body);
            return;
        }

        // For arrays: compile iterable, then iterate via index
        self.compile_expr(iterable);

        self.begin_scope();
        let iter_slot = self.add_local("__iter__");
        self.store_local(iter_slot);

        let zero = self.chunk.add_constant(Value::Int(0));
        self.emit(Op::Const(zero), 0);
        let idx_slot = self.add_local("__idx__");
        self.store_local(idx_slot);

        let var_slot = self.add_local(variable);

        let loop_start = self.chunk.current_offset();
        self.loop_stack.push(LoopContext {
            continue_target: None,
            continue_patches: Vec::new(),
            break_patches: Vec::new(),
            yields_break_value: false,
        });

        // Check: idx < len(iterable)
        self.emit(Op::GetLocal(idx_slot), 0);
        self.emit(Op::GetLocal(iter_slot), 0);
        let len_name = self.chunk.add_name("__len__");
        self.emit(Op::GetField(len_name), 0);
        self.emit(Op::Lt, 0);
        let exit_jump = self.emit(Op::JumpIfFalse(0), 0);

        // var = iterable[idx]
        self.emit(Op::GetLocal(iter_slot), 0);
        self.emit(Op::GetLocal(idx_slot), 0);
        self.emit(Op::GetIndex, 0);
        self.store_local(var_slot);

        self.compile_expr(body);
        self.emit(Op::Pop, 0);

        // idx += 1: where `continue` goes on
        self.patch_continues();
        self.emit(Op::GetLocal(idx_slot), 0);
        let one = self.chunk.add_constant(Value::Int(1));
        self.emit(Op::Const(one), 0);
        self.emit(Op::Add, 0);
        self.store_local(idx_slot);

        self.emit(Op::Jump(loop_start as u32), 0);

        let after = self.chunk.current_offset();
        self.chunk.patch_jump(exit_jump, after);

        let null2 = self.chunk.add_constant(Value::Null);
        self.emit(Op::Const(null2), 0);

        let ctx = self
            .loop_stack
            .pop()
            .expect("loop stack empty: for-in loop has no matching context");
        for patch in ctx.break_patches {
            self.chunk.patch_jump(patch, after);
        }

        self.end_scope();
    }

    fn compile_for_range(
        &mut self,
        variable: &str,
        start: Option<&Expr>,
        end: Option<&Expr>,
        inclusive: bool,
        body: &Expr,
    ) {
        self.begin_scope();

        // Initialize counter with start value
        if let Some(s) = start {
            self.compile_expr(s);
        } else {
            let zero = self.chunk.add_constant(Value::Int(0));
            self.emit(Op::Const(zero), 0);
        }
        let var_slot = self.add_local(variable);
        self.store_local(var_slot);

        // Compile end value into a hidden local
        if let Some(e) = end {
            self.compile_expr(e);
        } else {
            let max = self.chunk.add_constant(Value::Int(i64::MAX));
            self.emit(Op::Const(max), 0);
        }
        let end_slot = self.add_local("__end__");
        self.store_local(end_slot);

        let loop_start = self.chunk.current_offset();
        self.loop_stack.push(LoopContext {
            continue_target: None,
            continue_patches: Vec::new(),
            break_patches: Vec::new(),
            yields_break_value: false,
        });

        // Check: variable < end (or <= for inclusive)
        self.emit(Op::GetLocal(var_slot), 0);
        self.emit(Op::GetLocal(end_slot), 0);
        if inclusive {
            self.emit(Op::Le, 0);
        } else {
            self.emit(Op::Lt, 0);
        }
        let exit_jump = self.emit(Op::JumpIfFalse(0), 0);

        // Compile body
        self.compile_expr(body);
        self.emit(Op::Pop, 0);

        // variable += 1: where `continue` goes on
        self.patch_continues();
        self.emit(Op::GetLocal(var_slot), 0);
        let one = self.chunk.add_constant(Value::Int(1));
        self.emit(Op::Const(one), 0);
        self.emit(Op::Add, 0);
        self.store_local(var_slot);

        self.emit(Op::Jump(loop_start as u32), 0);

        let after = self.chunk.current_offset();
        self.chunk.patch_jump(exit_jump, after);

        let null = self.chunk.add_constant(Value::Null);
        self.emit(Op::Const(null), 0);

        let ctx = self
            .loop_stack
            .pop()
            .expect("loop stack empty: for-range loop has no matching context");
        for patch in ctx.break_patches {
            self.chunk.patch_jump(patch, after);
        }

        self.end_scope();
    }

    fn compile_match(&mut self, subject: &Expr, arms: &[MatchArm]) {
        self.compile_expr(subject);

        let mut end_patches = Vec::new();
        for (i, arm) in arms.iter().enumerate() {
            if arm.guard.is_some() {
                // The guard was never looked at: the arm always matched.
                self.unsupported
                    .insert("a guard in `match` (`pattern if condition`)");
            }
            // Stack: [subject]. Each arm tests a copy of the subject.
            self.emit(Op::Dup, 0);
            self.compile_match_arm(arm, i == arms.len() - 1, &mut end_patches);
        }

        let end = self.chunk.current_offset();
        for patch in end_patches {
            self.chunk.patch_jump(patch, end);
        }
    }

    /// Compiles one arm of a `match`. On entry the stack holds the subject
    /// and a copy of it; an arm that matches removes both and leaves the
    /// value of its body.
    fn compile_match_arm(&mut self, arm: &MatchArm, is_last: bool, end_patches: &mut Vec<usize>) {
        match &arm.pattern {
            Pattern::Wildcard { .. } => {
                // Always matches: drop the copy and the subject.
                self.emit(Op::Pop, 0);
                self.emit(Op::Pop, 0);
                self.compile_expr(&arm.body);
                end_patches.push(self.emit(Op::Jump(0), 0));
            }
            Pattern::Ident { name, .. } => {
                // Always matches: the copy becomes the variable.
                self.begin_scope();
                let slot = self.add_local(name);
                self.store_local(slot);
                self.emit(Op::Pop, 0); // the subject
                self.compile_expr(&arm.body);
                self.end_scope();
                end_patches.push(self.emit(Op::Jump(0), 0));
            }
            Pattern::Literal { kind, .. } => {
                self.compile_literal(kind);
                self.emit(Op::Eq, 0);
                let next_arm = self.emit(Op::JumpIfFalse(0), 0);

                self.emit(Op::Pop, 0); // the subject
                self.compile_expr(&arm.body);
                end_patches.push(self.emit(Op::Jump(0), 0));

                let next = self.chunk.current_offset();
                self.chunk.patch_jump(next_arm, next);
                if is_last {
                    self.match_without_arm();
                }
            }
            _ => {
                // Tuples, enum variants, structs, ranges, alternatives: the
                // arm used to be skipped, so the next arm (often `_`) ran
                // instead.
                self.unsupported
                    .insert("a `match` pattern other than a literal, a name or `_`");
                self.emit(Op::Pop, 0);
                if is_last {
                    self.match_without_arm();
                }
            }
        }
    }

    /// After the last arm: nothing matched. Drops the subject; the `match`
    /// is `null`.
    fn match_without_arm(&mut self) {
        self.emit(Op::Pop, 0);
        let idx = self.chunk.add_constant(Value::Null);
        self.emit(Op::Const(idx), 0);
    }

    fn compile_closure(&mut self, params: &[ClosureParam], body: &Expr) {
        // Find free variables: identifiers used in body that are in outer locals
        let param_names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        let free_vars = self.find_free_vars(body, &param_names);

        // For each free variable, capture its current value from outer scope
        // We'll pass them as hidden extra arguments
        let captured_slots: Vec<(String, u32)> = free_vars
            .iter()
            .filter_map(|name| {
                // Find in current locals (outer scope)
                self.locals
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, l)| l.name == *name)
                    .map(|(i, _)| (name.clone(), i as u32))
            })
            .collect();

        let name = format!("__closure_{}__", self.chunk.functions.len());
        let func_idx = self.chunk.functions.len();
        self.function_map.insert(name.clone(), func_idx);
        self.chunk.functions.push(FunctionEntry {
            name: name.clone(),
            arity: params.len() as u8,
            local_count: 0,
            code_start: 0,
            code_end: 0,
        });

        let saved_locals = std::mem::take(&mut self.locals);
        let saved_depth = self.scope_depth;
        let saved_in_fn = self.in_function;
        let saved_max = std::mem::take(&mut self.max_locals);

        self.scope_depth = 1;
        self.in_function = true;

        // Add params as locals
        for p in params {
            self.add_local(&p.name);
        }
        // Captured variables are stored as globals with unique names.
        // Map them so compile_ident resolves them as GetGlobal.
        // (They're NOT in self.locals, so compile_ident falls through to global lookup)

        // Jump over the closure body (it's called, not fallen into)
        let skip_jump = self.emit(Op::Jump(0), 0);

        let code_start = self.chunk.current_offset();
        self.compile_expr(body);
        self.emit(Op::Return, 0);
        let code_end = self.chunk.current_offset();
        let local_count = self.max_locals as u32;

        // Patch the skip jump to after the closure body
        self.chunk.patch_jump(skip_jump, code_end);

        self.chunk.functions[func_idx].code_start = code_start;
        self.chunk.functions[func_idx].code_end = code_end;
        self.chunk.functions[func_idx].local_count = local_count;

        self.locals = saved_locals;
        self.scope_depth = saved_depth;
        self.in_function = saved_in_fn;
        self.max_locals = saved_max;

        // Emit code to push the closure value
        let fn_val = Value::Function(FnValue {
            name: name.clone(),
            params: params
                .iter()
                .map(|p| Param {
                    name: p.name.clone(),
                    ty: p.ty.clone().unwrap_or(TypeExpr::Simple {
                        name: "any".into(),
                        span: crate::lexer::token::Span::new(0, 0),
                    }),
                    span: p.span,
                })
                .collect(),
            body: Box::new(body.clone()),
            closure_env: {
                use crate::interpreter::env::Environment;
                use std::sync::{Arc, Mutex};
                Arc::new(Mutex::new(Environment::new()))
            },
            is_async: false,
            is_gen: false,
            requires: vec![],
        });

        // Copy captured locals to globals so the closure body can access them
        for (cap_name, outer_slot) in &captured_slots {
            self.emit(Op::GetLocal(*outer_slot), 0);
            let name_idx = self.chunk.add_name(cap_name);
            self.emit(Op::DefineGlobal(name_idx), 0);
        }
        let idx = self.chunk.add_constant(fn_val);
        self.emit(Op::Const(idx), 0);
    }

    /// Find free variables in an expression (identifiers not in params and not globals).
    fn find_free_vars(&self, expr: &Expr, param_names: &[String]) -> Vec<String> {
        let mut free = Vec::new();
        self.collect_free_vars(expr, param_names, &mut free);
        free.sort();
        free.dedup();
        free
    }

    fn collect_free_vars(&self, expr: &Expr, param_names: &[String], free: &mut Vec<String>) {
        match expr {
            Expr::Ident { name, .. } => {
                // Is it a param? Skip.
                if param_names.contains(name) {
                    return;
                }
                // Is it a local in the current (outer) scope?
                if self.locals.iter().any(|l| l.name == *name) {
                    free.push(name.clone());
                }
                // Otherwise it's a global — don't need to capture
            }
            Expr::Binary { left, right, .. } => {
                self.collect_free_vars(left, param_names, free);
                self.collect_free_vars(right, param_names, free);
            }
            Expr::Unary { operand, .. } => {
                self.collect_free_vars(operand, param_names, free);
            }
            Expr::Call { callee, args, .. } => {
                self.collect_free_vars(callee, param_names, free);
                for arg in args {
                    self.collect_free_vars(&arg.value, param_names, free);
                }
            }
            Expr::Block { stmts, expr, .. } => {
                for stmt in stmts {
                    match stmt {
                        Stmt::Expr { expr, .. } => {
                            self.collect_free_vars(expr, param_names, free);
                        }
                        Stmt::Let { value, .. } => {
                            self.collect_free_vars(value, param_names, free);
                        }
                        _ => {}
                    }
                }
                if let Some(tail) = expr {
                    self.collect_free_vars(tail, param_names, free);
                }
            }
            Expr::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.collect_free_vars(condition, param_names, free);
                self.collect_free_vars(then_branch, param_names, free);
                if let Some(eb) = else_branch {
                    self.collect_free_vars(eb, param_names, free);
                }
            }
            Expr::Grouped { expr, .. } => {
                self.collect_free_vars(expr, param_names, free);
            }
            _ => {} // Other expressions: don't recurse for simplicity
        }
    }

    // ── Scope helpers ───────────────────────────────────────────────

    fn begin_scope(&mut self) {
        self.scope_depth += 1;
    }

    fn end_scope(&mut self) {
        self.scope_depth -= 1;
        while let Some(local) = self.locals.last() {
            if local.depth > self.scope_depth {
                self.locals.pop();
            } else {
                break;
            }
        }
    }

    /// Declares a local variable in the current scope and returns its slot.
    fn add_local(&mut self, name: &str) -> u32 {
        let slot = self.locals.len() as u32;
        self.locals.push(Local {
            name: name.to_string(),
            depth: self.scope_depth,
        });
        self.max_locals = self.max_locals.max(self.locals.len());
        slot
    }

    /// Moves the value on top of the stack into the slot of a local.
    fn store_local(&mut self, slot: u32) {
        self.emit(Op::SetLocal(slot), 0);
        self.emit(Op::Pop, 0);
    }

    fn emit(&mut self, op: Op, line: u32) -> usize {
        self.chunk.emit(op, line)
    }
}
