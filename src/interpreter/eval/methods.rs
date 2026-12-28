//! Method call evaluation for the Fajar Lang interpreter.
//!
//! Contains `eval_method_call()` and all method dispatch for strings, arrays,
//! maps, tensors, iterators, GPU builtins, and system methods.

use std::sync::{Arc, Mutex};

use crate::interpreter::value::{FnValue, IteratorValue, LayerValue, Value};
use crate::parser::ast::{CallArg, Expr, TypeExpr};
use crate::runtime::ml::tensor_ops;

use super::place::Place;
use super::{EvalError, EvalResult, Interpreter, RuntimeError};

/// Returns `true` for the builtin methods that return their receiver with a
/// change applied: the ones a program calls for their effect.
fn returns_changed_receiver(obj: &Value, method: &str) -> bool {
    matches!(
        (obj, method),
        (
            Value::Array(_),
            "push" | "insert" | "remove" | "sort" | "reverse" | "rev" | "dedup"
        ) | (Value::Map(_), "insert" | "remove")
    )
}

/// Returns `true` for a method declared with `&mut self`: one that changes
/// the value it is called on.
fn changes_self(fv: &FnValue) -> bool {
    fv.params.first().is_some_and(|p| {
        p.name == "self" && matches!(p.ty, TypeExpr::Reference { mutable: true, .. })
    })
}

/// The software watchdogs of `watchdog_start`.
///
/// A watchdog is known by a number. `watchdog_kick` and `watchdog_stop`
/// used to take the number for the address of the watchdog's flag and
/// write to it, so any program could write one byte to any address:
/// `watchdog_kick(4096)` was a crash, and an address inside the
/// interpreter was a corruption.
mod watchdog {
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::time::Duration;

    /// What `watchdog_kick` and `watchdog_stop` set, and the thread reads.
    struct Flags {
        kicked: AtomicBool,
        stopped: AtomicBool,
    }

    /// The watchdogs that are running, by number.
    static RUNNING: Mutex<Vec<(i64, Arc<Flags>)>> = Mutex::new(Vec::new());

    /// The number of the next watchdog.
    static NEXT: AtomicI64 = AtomicI64::new(1);

    fn running() -> MutexGuard<'static, Vec<(i64, Arc<Flags>)>> {
        // The list is valid whatever a thread that held the lock did.
        RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes watchdog `id` off the list. `None` when it is not running.
    fn take(id: i64) -> Option<Arc<Flags>> {
        let mut list = running();
        let at = list.iter().position(|(known, _)| *known == id)?;
        Some(list.swap_remove(at).1)
    }

    /// Starts a watchdog that must be kicked every `timeout_ms`.
    pub(super) fn start(timeout_ms: u64) -> i64 {
        let flags = Arc::new(Flags {
            kicked: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
        });
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        running().push((id, Arc::clone(&flags)));
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(timeout_ms));
                if flags.stopped.load(Ordering::Relaxed) {
                    break;
                }
                // A kick sets the flag and this clears it: when it is
                // already clear, nothing kicked since the last look.
                if !flags.kicked.swap(false, Ordering::Relaxed) {
                    eprintln!("[watchdog] TIMEOUT after {timeout_ms}ms — process not responding");
                    take(id);
                    break;
                }
            }
        });
        id
    }

    /// Kicks watchdog `id`. `false` when it is not running.
    pub(super) fn kick(id: i64) -> bool {
        let list = running();
        match list.iter().find(|(known, _)| *known == id) {
            Some((_, flags)) => {
                flags.kicked.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    /// Stops watchdog `id`. `false` when it is not running.
    pub(super) fn stop(id: i64) -> bool {
        match take(id) {
            Some(flags) => {
                flags.stopped.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }
}

impl Interpreter {
    /// Evaluates a method call that is used as a value: `obj.method(args)`.
    pub(crate) fn eval_method_call(
        &mut self,
        receiver: &Expr,
        method: &str,
        args: &[CallArg],
    ) -> EvalResult {
        self.eval_method_call_at(receiver, method, args, false)
    }

    /// Evaluates a method call. `own_statement` says that the call stands on
    /// its own (see [`Self::eval_own_statement`]).
    ///
    /// The receiver is evaluated together with its place, the variable or
    /// part of a variable it names, because some methods change their
    /// receiver:
    ///
    /// - a method declared with `&mut self`: the value `self` has when the
    ///   call ends is stored back into the receiver;
    /// - `pop` on an array: the receiver loses its last element;
    /// - the builtin methods that return the changed collection (`push`,
    ///   `insert`, `remove`, `sort`, `reverse`, `dedup` on an array; `insert`
    ///   and `remove` on a map), when the call stands on its own: the result
    ///   is stored back, so `xs.push(v)` means `xs = xs.push(v)`. Used as a
    ///   value inside a larger expression they leave the receiver unchanged.
    ///
    /// A receiver without a place (the result of a call, a literal) is a
    /// temporary value: only the result of the call is kept.
    pub(super) fn eval_method_call_at(
        &mut self,
        receiver: &Expr,
        method: &str,
        args: &[CallArg],
        own_statement: bool,
    ) -> EvalResult {
        let (obj, place) = self.eval_place_expr(receiver)?;
        let mut arg_vals = Vec::with_capacity(args.len());
        for arg in args {
            arg_vals.push(self.eval_expr(&arg.value)?);
        }

        // A method of an `impl` block.
        if let Value::Struct { name, .. } = &obj {
            let key = (name.clone(), method.to_string());
            if let Some(fv) = self.impl_methods.get(&key).cloned() {
                return self.call_impl_method(&fv, obj, arg_vals, place.as_ref());
            }
        }

        // A `&mut self` method called through a trait object.
        if let Value::TraitObject { vtable, .. } = &obj {
            if let Some(fv) = vtable.get(method).filter(|fv| changes_self(fv)).cloned() {
                return self.call_mut_self_trait_method(&fv, obj, arg_vals, place.as_ref());
            }
        }

        // `pop`, and `push` standing on its own, change the array where it
        // is stored.
        let mut obj = obj;
        match (method, arg_vals.len(), &place) {
            ("pop", 0, _) => {
                if let Some(items) = obj.take_array() {
                    return self.pop_in_place(items, place.as_ref());
                }
            }
            ("push", 1, Some(place)) if own_statement => {
                if let Some(items) = obj.take_array() {
                    let value = arg_vals.pop().unwrap_or(Value::Null);
                    return self.push_in_place(items, value, place);
                }
            }
            _ => {}
        }

        let stores_result = own_statement && returns_changed_receiver(&obj, method);
        let result = self.call_method_on(obj, method, arg_vals)?;
        if let (true, Some(place)) = (stores_result, place) {
            self.write_place(&place, result.clone())?;
        }
        Ok(result)
    }

    /// Calls the impl method `fv` on the struct value `obj`, which was read
    /// from `place`.
    ///
    /// A method declared with `&mut self` works on its own copy of the
    /// receiver, like every call: the value `self` has when the call ends is
    /// stored back into `place`.
    fn call_impl_method(
        &mut self,
        fv: &FnValue,
        obj: Value,
        arg_vals: Vec<Value>,
        place: Option<&Place<'_>>,
    ) -> EvalResult {
        if fv.params.first().is_none_or(|p| p.name != "self") {
            // No `self` parameter: an associated function called on a value.
            return self.call_function(fv, arg_vals);
        }
        let mut call_args = Vec::with_capacity(arg_vals.len() + 1);
        call_args.push(obj);
        call_args.extend(arg_vals);
        if !changes_self(fv) {
            return self.call_function(fv, call_args);
        }
        let (result, changed) = self.call_function_keeping(fv, call_args, true)?;
        if let (Some(place), Some(changed)) = (place, changed) {
            self.write_place(place, changed)?;
        }
        Ok(result)
    }

    /// Calls the `&mut self` method `fv` on the value inside the trait object
    /// `object`, which was read from `place`, and stores the object back with
    /// the value `self` has when the call ends.
    fn call_mut_self_trait_method(
        &mut self,
        fv: &FnValue,
        object: Value,
        arg_vals: Vec<Value>,
        place: Option<&Place<'_>>,
    ) -> EvalResult {
        let mut object = object;
        let Value::TraitObject {
            trait_name,
            concrete,
            concrete_type,
            vtable,
        } = &mut object
        else {
            return Err(RuntimeError::TypeError("not a trait object".into()).into());
        };
        let trait_name = std::mem::take(trait_name);
        let concrete = std::mem::replace(&mut **concrete, Value::Null);
        let concrete_type = std::mem::take(concrete_type);
        let vtable = std::mem::take(vtable);
        let mut call_args = Vec::with_capacity(arg_vals.len() + 1);
        call_args.push(concrete);
        call_args.extend(arg_vals);
        let (result, changed) = self.call_function_keeping(fv, call_args, true)?;
        if let (Some(place), Some(changed)) = (place, changed) {
            let object = Value::TraitObject {
                trait_name,
                concrete: Box::new(changed),
                concrete_type,
                vtable,
            };
            self.write_place(place, object)?;
        }
        Ok(result)
    }

    /// `xs.pop()`: removes the last element of the array `items`, which was
    /// read from `place`, and returns it; null for an empty array.
    fn pop_in_place(
        &mut self,
        mut items: Arc<Vec<Value>>,
        place: Option<&Place<'_>>,
    ) -> EvalResult {
        // The variable gives up its copy first, so that the array is changed
        // where it is instead of being copied.
        if let Some(place) = place {
            self.write_place(place, Value::Null)?;
        }
        let last = Arc::make_mut(&mut items).pop().unwrap_or(Value::Null);
        if let Some(place) = place {
            self.write_place(place, Value::Array(items))?;
        }
        Ok(last)
    }

    /// `xs.push(v)` standing on its own: appends `value` to the array
    /// `items`, which was read from `place`, and returns the array.
    fn push_in_place(
        &mut self,
        mut items: Arc<Vec<Value>>,
        value: Value,
        place: &Place<'_>,
    ) -> EvalResult {
        // The variable gives up its copy first, so that the array is
        // extended where it is instead of being copied: appending n
        // elements one by one then takes O(n) steps, not O(n²).
        self.write_place(place, Value::Null)?;
        Arc::make_mut(&mut items).push(value);
        let array = Value::Array(items);
        self.write_place(place, array.clone())?;
        Ok(array)
    }

    /// Calls `method` on the value `obj` with the evaluated arguments.
    ///
    /// Methods of `impl` blocks on struct values are dispatched by the caller
    /// ([`Self::eval_method_call_at`]); everything else is here.
    fn call_method_on(&mut self, obj: Value, method: &str, arg_vals: Vec<Value>) -> EvalResult {
        // Trait object dynamic dispatch — look up method in vtable
        if let Value::TraitObject {
            vtable, concrete, ..
        } = &obj
        {
            if let Some(fv) = vtable.get(method).cloned() {
                let has_self = fv.params.first().is_some_and(|p| p.name == "self");
                let call_args = if has_self {
                    let mut all = vec![*concrete.clone()];
                    all.extend(arg_vals);
                    all
                } else {
                    arg_vals
                };
                return self.call_function(&fv, call_args);
            }
            return Err(
                RuntimeError::TypeError(format!("no method '{method}' on trait object")).into(),
            );
        }

        // V15 B2.4-B2.5: Layer method dispatch — layer.forward(input)
        if let Value::Layer(ref layer) = obj {
            if method == "forward" {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let input = match &arg_vals[0] {
                    Value::Tensor(t) => t,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "forward: argument must be a tensor".into(),
                        )
                        .into());
                    }
                };
                return match layer.as_ref() {
                    LayerValue::Dense(dense) => dense
                        .forward(input)
                        .map(Value::Tensor)
                        .map_err(|e| RuntimeError::TypeError(format!("forward: {e}")).into()),
                    LayerValue::Conv2d(conv) => conv
                        .forward(input)
                        .map(Value::Tensor)
                        .map_err(|e| RuntimeError::TypeError(format!("forward: {e}")).into()),
                    LayerValue::Attention(attn) => attn
                        .forward(input, input, input)
                        .map(Value::Tensor)
                        .map_err(|e| RuntimeError::TypeError(format!("attention: {e}")).into()),
                };
            }
            return Err(RuntimeError::TypeError(format!("no method '{method}' on Layer")).into());
        }

        // Iterator methods on collections: .iter()
        if method == "iter" {
            let mut obj = obj;
            let iter_val = if let Some(items) = obj.take_array_items() {
                IteratorValue::Array { items, pos: 0 }
            } else if let Some(text) = obj.take_string() {
                IteratorValue::Chars {
                    chars: text.chars().collect(),
                    pos: 0,
                }
            } else if let Some(entries) = obj.take_map() {
                IteratorValue::Map {
                    entries: entries.into_iter().collect(),
                    pos: 0,
                }
            } else {
                return Err(RuntimeError::TypeError(format!(
                    "cannot call .iter() on {}",
                    obj.type_name()
                ))
                .into());
            };
            return Ok(Value::Iterator(Arc::new(Mutex::new(iter_val))));
        }

        // Iterator combinator/consumer methods
        if let Value::Iterator(iter_rc) = &obj {
            let iter_rc = Arc::clone(iter_rc);
            return self.eval_iterator_method(iter_rc, method, arg_vals);
        }

        // Check impl methods for enum values
        if let Value::Enum { variant, .. } = &obj {
            let key = (variant.clone(), method.to_string());
            if let Some(fv) = self.impl_methods.get(&key).cloned() {
                let has_self = fv.params.first().is_some_and(|p| p.name == "self");
                let call_args = if has_self {
                    let mut all = vec![obj];
                    all.extend(arg_vals);
                    all
                } else {
                    arg_vals
                };
                return self.call_function(&fv, call_args);
            }
        }

        // Option/Result utility methods
        if let Value::Enum { variant, data } = &obj {
            match method {
                "unwrap" => {
                    return match variant.as_str() {
                        "Some" | "Ok" => {
                            Ok(data.as_ref().map(|d| (**d).clone()).unwrap_or(Value::Null))
                        }
                        "None" => Err(RuntimeError::TypeError(
                            "called unwrap() on None value".into(),
                        )
                        .into()),
                        "Err" => Err(RuntimeError::TypeError(format!(
                            "called unwrap() on Err({})",
                            data.as_ref().map(|d| format!("{d}")).unwrap_or_default()
                        ))
                        .into()),
                        _ => Err(RuntimeError::TypeError(format!(
                            "no method 'unwrap' on variant '{variant}'"
                        ))
                        .into()),
                    };
                }
                "unwrap_or" => {
                    return match variant.as_str() {
                        "Some" | "Ok" => {
                            Ok(data.as_ref().map(|d| (**d).clone()).unwrap_or(Value::Null))
                        }
                        "None" | "Err" => Ok(arg_vals.into_iter().next().unwrap_or(Value::Null)),
                        _ => Err(RuntimeError::TypeError(format!(
                            "no method 'unwrap_or' on variant '{variant}'"
                        ))
                        .into()),
                    };
                }
                "is_some" => return Ok(Value::Bool(variant == "Some")),
                "is_none" => return Ok(Value::Bool(variant == "None")),
                "is_ok" => return Ok(Value::Bool(variant == "Ok")),
                "is_err" => return Ok(Value::Bool(variant == "Err")),
                _ => {}
            }
        }

        // Phase 17.7 fast path: array .push(x) — when obj is an owned
        // Value::Array, push in-place by consuming + reconstructing instead of
        // deep-cloning. Eliminates O(n) cost per push, which made the chain
        // O(n²) across thousands of `ast = ast.push(...)` calls in the
        // self-host parser.
        let mut obj = obj;
        if method == "push" && arg_vals.len() == 1 {
            if let Some(mut a) = obj.take_array() {
                let v = arg_vals.into_iter().next().unwrap_or(Value::Null);
                std::sync::Arc::make_mut(&mut a).push(v);
                return Ok(Value::Array(a));
            }
        }

        // Built-in methods on primitive types
        match (&obj, method) {
            // String methods
            (Value::Str(s), "len") => Ok(Value::Int(s.len() as i64)),
            (Value::Str(s), "contains") => {
                if let Some(Value::Str(sub)) = arg_vals.first() {
                    Ok(Value::Bool(s.contains(sub.as_str())))
                } else {
                    Err(
                        RuntimeError::TypeError("contains() requires a string argument".into())
                            .into(),
                    )
                }
            }
            (Value::Str(s), "trim") => Ok(Value::Str(s.trim().to_string())),
            (Value::Str(s), "trim_start") => Ok(Value::Str(s.trim_start().to_string())),
            (Value::Str(s), "trim_end") => Ok(Value::Str(s.trim_end().to_string())),
            (Value::Str(s), "to_uppercase" | "to_upper") => Ok(Value::Str(s.to_uppercase())),
            (Value::Str(s), "to_lowercase" | "to_lower") => Ok(Value::Str(s.to_lowercase())),
            (Value::Str(s), "starts_with") => {
                if let Some(Value::Str(prefix)) = arg_vals.first() {
                    Ok(Value::Bool(s.starts_with(prefix.as_str())))
                } else {
                    Err(
                        RuntimeError::TypeError("starts_with() requires a string argument".into())
                            .into(),
                    )
                }
            }
            (Value::Str(s), "ends_with") => {
                if let Some(Value::Str(suffix)) = arg_vals.first() {
                    Ok(Value::Bool(s.ends_with(suffix.as_str())))
                } else {
                    Err(
                        RuntimeError::TypeError("ends_with() requires a string argument".into())
                            .into(),
                    )
                }
            }
            (Value::Str(s), "replace") => {
                if let (Some(Value::Str(from)), Some(Value::Str(to))) =
                    (arg_vals.first(), arg_vals.get(1))
                {
                    Ok(Value::Str(s.replace(from.as_str(), to.as_str())))
                } else {
                    Err(
                        RuntimeError::TypeError("replace() requires two string arguments".into())
                            .into(),
                    )
                }
            }
            (Value::Str(s), "split") => {
                if let Some(Value::Str(sep)) = arg_vals.first() {
                    let parts: Vec<Value> = s
                        .split(sep.as_str())
                        .map(|p| Value::Str(p.to_string()))
                        .collect();
                    Ok(Value::array_from_vec(parts))
                } else {
                    Err(RuntimeError::TypeError("split() requires a string argument".into()).into())
                }
            }
            (Value::Str(s), "repeat") => {
                if let Some(Value::Int(n)) = arg_vals.first() {
                    let times = super::checked_len("a repeated string", *n, s.len())?;
                    Ok(Value::Str(s.repeat(times)))
                } else {
                    Err(
                        RuntimeError::TypeError("repeat() requires an integer argument".into())
                            .into(),
                    )
                }
            }
            (Value::Str(s), "chars") => {
                let chars: Vec<Value> = s.chars().map(Value::Char).collect();
                Ok(Value::array_from_vec(chars))
            }
            (Value::Str(s), "substring") => {
                let start = match arg_vals.first() {
                    Some(Value::Int(n)) => *n as usize,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "substring() requires integer arguments".into(),
                        )
                        .into());
                    }
                };
                let end = match arg_vals.get(1) {
                    Some(Value::Int(n)) => *n as usize,
                    _ => s.len(),
                };
                // Phase 17.3: BYTE-indexed substring. Critical for the
                // fj-source-compiler chain — parser_ast.fj's `n = len(src)`
                // returns BYTE length, and tight loops advance `p` by 1
                // BYTE per iteration. The previous chars()-based fallback
                // treated the index as a CHAR offset, which gave wrong
                // results once a Unicode multi-byte char appeared in the
                // input (e.g. `═` in codegen.fj's section dividers).
                //
                // Behavior:
                //   - Both indices on UTF-8 char boundaries → return that slice.
                //   - Either index mid-char → return empty string. Callers
                //     compare with "\n" / " " / etc. and naturally skip
                //     across the multi-byte char one byte at a time.
                let clamped_end = end.min(s.len());
                let clamped_start = start.min(clamped_end);
                if s.is_char_boundary(clamped_start) && s.is_char_boundary(clamped_end) {
                    return Ok(Value::Str(s[clamped_start..clamped_end].to_string()));
                }
                Ok(Value::Str(String::new()))
            }
            (Value::Str(s), "parse_int") => match s.trim().parse::<i64>() {
                Ok(n) => Ok(Value::Enum {
                    variant: "Ok".into(),
                    data: Some(std::sync::Arc::new(Value::Int(n))),
                }),
                Err(e) => Ok(Value::Enum {
                    variant: "Err".into(),
                    data: Some(std::sync::Arc::new(Value::Str(format!(
                        "parse error: {}",
                        e
                    )))),
                }),
            },
            (Value::Str(s), "parse_float") => match s.trim().parse::<f64>() {
                Ok(f) => Ok(Value::Enum {
                    variant: "Ok".into(),
                    data: Some(std::sync::Arc::new(Value::Float(f))),
                }),
                Err(e) => Ok(Value::Enum {
                    variant: "Err".into(),
                    data: Some(std::sync::Arc::new(Value::Str(format!(
                        "parse error: {}",
                        e
                    )))),
                }),
            },
            (Value::Str(s), "is_empty") => Ok(Value::Bool(s.is_empty())),
            (Value::Str(s), "index_of") => {
                if let Some(Value::Str(needle)) = arg_vals.first() {
                    match s.find(needle.as_str()) {
                        Some(pos) => Ok(Value::Enum {
                            variant: "Some".into(),
                            data: Some(std::sync::Arc::new(Value::Int(pos as i64))),
                        }),
                        None => Ok(Value::Enum {
                            variant: "None".into(),
                            data: None,
                        }),
                    }
                } else {
                    Err(
                        RuntimeError::TypeError("index_of() requires a string argument".into())
                            .into(),
                    )
                }
            }
            (Value::Str(s), "rev") => Ok(Value::Str(s.chars().rev().collect())),
            (Value::Str(s), "bytes") => Ok(Value::array_from_vec(
                s.bytes().map(|b| Value::Int(b as i64)).collect(),
            )),
            // String v2 methods (v0.8)
            (Value::Str(s), "pad_left") => {
                let width = match arg_vals.first() {
                    // A negative width pads nothing.
                    Some(Value::Int(n)) => super::checked_len("a padded string", (*n).max(0), 4)?,
                    _ => 0,
                };
                let pad_char = match arg_vals.get(1) {
                    Some(Value::Str(c)) => c.chars().next().unwrap_or(' '),
                    _ => ' ',
                };
                let current = s.chars().count();
                if current >= width {
                    Ok(Value::Str(s.clone()))
                } else {
                    Ok(Value::Str(format!(
                        "{}{}",
                        std::iter::repeat_n(pad_char, width - current).collect::<String>(),
                        s
                    )))
                }
            }
            (Value::Str(s), "pad_right") => {
                let width = match arg_vals.first() {
                    // A negative width pads nothing.
                    Some(Value::Int(n)) => super::checked_len("a padded string", (*n).max(0), 4)?,
                    _ => 0,
                };
                let pad_char = match arg_vals.get(1) {
                    Some(Value::Str(c)) => c.chars().next().unwrap_or(' '),
                    _ => ' ',
                };
                let current = s.chars().count();
                if current >= width {
                    Ok(Value::Str(s.clone()))
                } else {
                    Ok(Value::Str(format!(
                        "{}{}",
                        s,
                        std::iter::repeat_n(pad_char, width - current).collect::<String>()
                    )))
                }
            }
            (Value::Str(s), "to_int") => match s.trim().parse::<i64>() {
                Ok(n) => Ok(Value::Int(n)),
                Err(_) => Ok(Value::Int(0)),
            },
            (Value::Str(s), "to_float") => match s.trim().parse::<f64>() {
                Ok(f) => Ok(Value::Float(f)),
                Err(_) => Ok(Value::Float(0.0)),
            },
            (Value::Str(s), "lines") => {
                let lines: Vec<Value> = s.lines().map(|l| Value::Str(l.to_string())).collect();
                Ok(Value::array_from_vec(lines))
            }
            (Value::Str(s), "words") => {
                let words: Vec<Value> = s
                    .split_whitespace()
                    .map(|w| Value::Str(w.to_string()))
                    .collect();
                Ok(Value::array_from_vec(words))
            }
            (Value::Str(s), "char_at") => {
                let idx = match arg_vals.first() {
                    Some(Value::Int(n)) => *n as usize,
                    _ => 0,
                };
                match s.chars().nth(idx) {
                    Some(c) => Ok(Value::Char(c)),
                    None => Ok(Value::Null),
                }
            }
            (Value::Str(s), "insert") => {
                let idx = match arg_vals.first() {
                    Some(Value::Int(n)) => *n as usize,
                    _ => 0,
                };
                let text = match arg_vals.get(1) {
                    Some(Value::Str(t)) => t.as_str(),
                    _ => "",
                };
                let mut result = s.clone();
                if idx <= result.len() {
                    result.insert_str(idx, text);
                }
                Ok(Value::Str(result))
            }
            (Value::Str(s), "remove") => {
                let start = match arg_vals.first() {
                    Some(Value::Int(n)) => *n as usize,
                    _ => 0,
                };
                let count = match arg_vals.get(1) {
                    Some(Value::Int(n)) => *n as usize,
                    _ => 1,
                };
                let mut result: Vec<char> = s.chars().collect();
                if start < result.len() {
                    let end = (start + count).min(result.len());
                    result.drain(start..end);
                }
                Ok(Value::Str(result.into_iter().collect()))
            }
            (Value::Str(s), "count") => {
                if let Some(Value::Str(sub)) = arg_vals.first() {
                    Ok(Value::Int(s.matches(sub.as_str()).count() as i64))
                } else {
                    Ok(Value::Int(s.len() as i64))
                }
            }
            // Array methods
            (Value::Array(a), "len") => Ok(Value::Int(a.len() as i64)),
            // FJARR_LEAK Phase 2 / E4: .clone() returns a fresh Array
            // value with the same elements. Pairs with self-host
            // codegen mapping (stdlib/codegen_driver.fj map_method) and
            // emit_preamble runtime helper (_fj_arr_clone). Interpreter
            // semantics: Vec deep-clone matches the C-side memcpy.
            (Value::Array(a), "clone") => {
                if !arg_vals.is_empty() {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 0,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                // FJARR_LEAK Phase 2 D-FULL: refcount-bump clone (O(1)) instead of
                // deep Vec clone. All array mutations (push/pop/insert/remove) use
                // Arc::make_mut for COW, so sharing the inner Arc is safe and avoids
                // O(n²) cascade in chain bootstrap (~7K LOC stdlib × N clones/fn).
                Ok(Value::Array(a.clone()))
            }
            (Value::Str(s), "clone") => {
                // D-FULL: str.clone() is Rc-based refcount-bump (O(1)).
                if !arg_vals.is_empty() {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 0,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                Ok(Value::Str(s.clone()))
            }
            (Value::Tensor(t), "clone") => {
                // D-FULL: tensor.clone() is Arc-based refcount-bump (O(1)).
                if !arg_vals.is_empty() {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 0,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                Ok(Value::Tensor(t.clone()))
            }
            (_, "clone") if !arg_vals.is_empty() => Err(RuntimeError::ArityMismatch {
                expected: 0,
                got: arg_vals.len(),
            }
            .into()),
            // D-FULL: catch-all .clone() for Struct/Enum/Tuple/Map/etc — Rust-side
            // Value::clone is Rc/Arc-based and effectively O(1).
            (
                v @ (Value::Struct { .. }
                | Value::Enum { .. }
                | Value::Tuple(_)
                | Value::Map(_)
                | Value::Quantized(_)),
                "clone",
            ) => Ok(v.clone()),
            (Value::Array(a), "push") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let mut new_arr: Vec<Value> = (**a).clone();
                new_arr.push(arg_vals.into_iter().next().unwrap_or(Value::Null));
                Ok(Value::array_from_vec(new_arr))
            }
            (Value::Array(a), "is_empty") => Ok(Value::Bool(a.is_empty())),
            // V16 L1.2: pop — remove and return last element
            (Value::Array(a), "pop") => {
                if a.is_empty() {
                    Ok(Value::Null)
                } else {
                    let mut new_arr: Vec<Value> = (**a).clone();
                    let last = new_arr.pop().unwrap_or(Value::Null);
                    // Return tuple: (popped_value, remaining_array)
                    Ok(last)
                }
            }
            // V16 L1: insert at index
            (Value::Array(a), "insert") => {
                if arg_vals.len() != 2 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 2,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let idx = match &arg_vals[0] {
                    Value::Int(n) => *n as usize,
                    _ => {
                        return Err(
                            RuntimeError::TypeError("insert: index must be int".into()).into()
                        );
                    }
                };
                let mut new_arr: Vec<Value> = (**a).clone();
                if idx <= new_arr.len() {
                    new_arr.insert(idx, arg_vals[1].clone());
                }
                Ok(Value::array_from_vec(new_arr))
            }
            // V16 L1: remove at index
            (Value::Array(a), "remove") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let idx = match &arg_vals[0] {
                    Value::Int(n) => *n as usize,
                    _ => {
                        return Err(
                            RuntimeError::TypeError("remove: index must be int".into()).into()
                        );
                    }
                };
                let mut new_arr: Vec<Value> = (**a).clone();
                if idx < new_arr.len() {
                    new_arr.remove(idx);
                }
                Ok(Value::array_from_vec(new_arr))
            }
            // V16 L1: index_of — find first occurrence
            (Value::Array(a), "index_of") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let target = &arg_vals[0];
                match a.iter().position(|v| v == target) {
                    Some(idx) => Ok(Value::Int(idx as i64)),
                    None => Ok(Value::Int(-1)),
                }
            }
            // Array higher-order methods with closures (v0.8)
            (Value::Array(a), "map") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                let mut result = Vec::with_capacity(a.len());
                for item in a.iter() {
                    let mapped = self.call_value(&func, vec![item.clone()])?;
                    result.push(mapped);
                }
                Ok(Value::array_from_vec(result))
            }
            (Value::Array(a), "filter") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                let mut result = Vec::new();
                for item in a.iter() {
                    let keep = self.call_value(&func, vec![item.clone()])?;
                    if keep == Value::Bool(true) {
                        result.push(item.clone());
                    }
                }
                Ok(Value::array_from_vec(result))
            }
            (Value::Array(a), "fold") => {
                if arg_vals.len() != 2 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 2,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let mut args_iter = arg_vals.into_iter();
                let mut acc = args_iter.next().unwrap_or(Value::Null);
                let func = args_iter.next().unwrap_or(Value::Null);
                for item in a.iter() {
                    acc = self.call_value(&func, vec![acc, item.clone()])?;
                }
                Ok(acc)
            }
            (Value::Array(a), "any") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                for item in a.iter() {
                    if self.call_value(&func, vec![item.clone()])? == Value::Bool(true) {
                        return Ok(Value::Bool(true));
                    }
                }
                Ok(Value::Bool(false))
            }
            (Value::Array(a), "all") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                for item in a.iter() {
                    if self.call_value(&func, vec![item.clone()])? != Value::Bool(true) {
                        return Ok(Value::Bool(false));
                    }
                }
                Ok(Value::Bool(true))
            }
            (Value::Array(a), "enumerate") => {
                let result: Vec<Value> = a
                    .iter()
                    .enumerate()
                    .map(|(i, v)| Value::Tuple(vec![Value::Int(i as i64), v.clone()]))
                    .collect();
                Ok(Value::array_from_vec(result))
            }
            (Value::Array(a), "reverse" | "rev") => {
                let mut reversed: Vec<Value> = (**a).clone();
                reversed.reverse();
                Ok(Value::array_from_vec(reversed))
            }
            (Value::Array(a), "sort") => {
                let mut sorted: Vec<Value> = (**a).clone();
                sorted.sort_by(|a, b| match (a, b) {
                    (Value::Int(x), Value::Int(y)) => x.cmp(y),
                    (Value::Float(x), Value::Float(y)) => {
                        x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal)
                    }
                    (Value::Str(x), Value::Str(y)) => x.cmp(y),
                    _ => std::cmp::Ordering::Equal,
                });
                Ok(Value::array_from_vec(sorted))
            }
            (Value::Array(a), "join") => {
                let sep = match arg_vals.first() {
                    Some(Value::Str(s)) => s.clone(),
                    _ => "".to_string(),
                };
                let result: Vec<String> = a.iter().map(|v| format!("{v}")).collect();
                Ok(Value::Str(result.join(&sep)))
            }
            (Value::Array(a), "flat_map") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                let mut result = Vec::new();
                for item in a.iter() {
                    let mapped = self.call_value(&func, vec![item.clone()])?;
                    if let Value::Array(inner) = &mapped {
                        result.extend(inner.iter().cloned());
                    } else {
                        result.push(mapped);
                    }
                }
                Ok(Value::array_from_vec(result))
            }
            (Value::Array(a), "take") => {
                let n = match arg_vals.first() {
                    Some(Value::Int(n)) => *n as usize,
                    _ => 0,
                };
                Ok(Value::array_from_vec(a.iter().take(n).cloned().collect()))
            }
            (Value::Array(a), "skip") => {
                let n = match arg_vals.first() {
                    Some(Value::Int(n)) => *n as usize,
                    _ => 0,
                };
                Ok(Value::array_from_vec(a.iter().skip(n).cloned().collect()))
            }
            (Value::Array(a), "zip") => {
                if let Some(Value::Array(ref b)) = arg_vals.into_iter().next() {
                    let result: Vec<Value> = a
                        .iter()
                        .zip(b.iter())
                        .map(|(x, y)| Value::Tuple(vec![x.clone(), y.clone()]))
                        .collect();
                    Ok(Value::array_from_vec(result))
                } else {
                    Err(RuntimeError::TypeError("zip() requires an array argument".into()).into())
                }
            }
            (Value::Array(a), "find") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                for item in a.iter() {
                    if self.call_value(&func, vec![item.clone()])? == Value::Bool(true) {
                        return Ok(Value::Enum {
                            variant: "Some".into(),
                            data: Some(std::sync::Arc::new(item.clone())),
                        });
                    }
                }
                Ok(Value::Enum {
                    variant: "None".into(),
                    data: None,
                })
            }
            (Value::Array(a), "position") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                for (i, item) in a.iter().enumerate() {
                    if self.call_value(&func, vec![item.clone()])? == Value::Bool(true) {
                        return Ok(Value::Enum {
                            variant: "Some".into(),
                            data: Some(std::sync::Arc::new(Value::Int(i as i64))),
                        });
                    }
                }
                Ok(Value::Enum {
                    variant: "None".into(),
                    data: None,
                })
            }
            (Value::Array(a), "count") => {
                if arg_vals.is_empty() {
                    return Ok(Value::Int(a.len() as i64));
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                let mut c: i64 = 0;
                for item in a.iter() {
                    if self.call_value(&func, vec![item.clone()])? == Value::Bool(true) {
                        c += 1;
                    }
                }
                Ok(Value::Int(c))
            }
            (Value::Array(a), "sum") => {
                let mut total: i64 = 0;
                for item in a.iter() {
                    if let Value::Int(n) = item {
                        total += n;
                    }
                }
                Ok(Value::Int(total))
            }
            (Value::Array(a), "min") => {
                let mut m = i64::MAX;
                for item in a.iter() {
                    if let Value::Int(n) = item {
                        if *n < m {
                            m = *n;
                        }
                    }
                }
                if a.is_empty() {
                    Ok(Value::Null)
                } else {
                    Ok(Value::Int(m))
                }
            }
            (Value::Array(a), "max") => {
                let mut m = i64::MIN;
                for item in a.iter() {
                    if let Value::Int(n) = item {
                        if *n > m {
                            m = *n;
                        }
                    }
                }
                if a.is_empty() {
                    Ok(Value::Null)
                } else {
                    Ok(Value::Int(m))
                }
            }
            (Value::Array(a), "flatten") => {
                let mut result = Vec::new();
                for item in a.iter() {
                    if let Value::Array(inner) = item {
                        result.extend((**inner).iter().cloned());
                    } else {
                        result.push(item.clone());
                    }
                }
                Ok(Value::array_from_vec(result))
            }
            (Value::Array(a), "dedup") => {
                let mut result = Vec::new();
                let mut prev: Option<Value> = None;
                for item in a.iter() {
                    if prev.as_ref() != Some(item) {
                        result.push(item.clone());
                    }
                    prev = Some(item.clone());
                }
                Ok(Value::array_from_vec(result))
            }
            (Value::Array(a), "chunks") => {
                let size = match arg_vals.first() {
                    Some(Value::Int(n)) if *n > 0 => *n as usize,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "chunks() requires a positive integer".into(),
                        )
                        .into());
                    }
                };
                let result: Vec<Value> = a
                    .chunks(size)
                    .map(|chunk| Value::array_from_vec(chunk.to_vec()))
                    .collect();
                Ok(Value::array_from_vec(result))
            }
            (Value::Array(a), "windows") => {
                let size = match arg_vals.first() {
                    Some(Value::Int(n)) if *n > 0 => *n as usize,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "windows() requires a positive integer".into(),
                        )
                        .into());
                    }
                };
                let result: Vec<Value> = a
                    .windows(size)
                    .map(|w| Value::array_from_vec(w.to_vec()))
                    .collect();
                Ok(Value::array_from_vec(result))
            }
            (Value::Array(a), "first") => match a.first() {
                Some(v) => Ok(Value::Enum {
                    variant: "Some".into(),
                    data: Some(std::sync::Arc::new(v.clone())),
                }),
                None => Ok(Value::Enum {
                    variant: "None".into(),
                    data: None,
                }),
            },
            (Value::Array(a), "last") => match a.last() {
                Some(v) => Ok(Value::Enum {
                    variant: "Some".into(),
                    data: Some(std::sync::Arc::new(v.clone())),
                }),
                None => Ok(Value::Enum {
                    variant: "None".into(),
                    data: None,
                }),
            },
            // Map methods
            (Value::Map(m), "len") => Ok(Value::Int(m.len() as i64)),
            (Value::Map(m), "is_empty") => Ok(Value::Bool(m.is_empty())),
            (Value::Map(m), "contains_key" | "contains") => {
                if let Some(Value::Str(k)) = arg_vals.first() {
                    Ok(Value::Bool(m.contains_key(k)))
                } else {
                    Err(
                        RuntimeError::TypeError("contains_key() requires a string argument".into())
                            .into(),
                    )
                }
            }
            (Value::Map(m), "get") => {
                if let Some(Value::Str(k)) = arg_vals.first() {
                    match m.get(k) {
                        Some(v) => Ok(Value::Enum {
                            variant: "Some".into(),
                            data: Some(std::sync::Arc::new(v.clone())),
                        }),
                        None => Ok(Value::Enum {
                            variant: "None".into(),
                            data: None,
                        }),
                    }
                } else {
                    Err(RuntimeError::TypeError("get() requires a string argument".into()).into())
                }
            }
            (Value::Map(m), "keys") => {
                let keys: Vec<Value> = m.keys().map(|k| Value::Str(k.clone())).collect();
                Ok(Value::array_from_vec(keys))
            }
            (Value::Map(m), "values") => {
                let vals: Vec<Value> = m.values().cloned().collect();
                Ok(Value::array_from_vec(vals))
            }
            (Value::Map(m), "insert") => {
                if arg_vals.len() != 2 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 2,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let mut args_iter = arg_vals.into_iter();
                let key = args_iter.next().ok_or_else(|| {
                    EvalError::Runtime(RuntimeError::ArityMismatch {
                        expected: 2,
                        got: 0,
                    })
                })?;
                let val = args_iter.next().ok_or_else(|| {
                    EvalError::Runtime(RuntimeError::ArityMismatch {
                        expected: 2,
                        got: 1,
                    })
                })?;
                let mut key = key;
                if let Some(k) = key.take_string() {
                    let mut new_map = m.clone();
                    new_map.insert(k, val);
                    Ok(Value::Map(new_map))
                } else {
                    Err(RuntimeError::TypeError("insert() requires a string key".into()).into())
                }
            }
            (Value::Map(m), "remove") => {
                if let Some(Value::Str(k)) = arg_vals.first() {
                    let mut new_map = m.clone();
                    new_map.remove(k);
                    Ok(Value::Map(new_map))
                } else {
                    Err(
                        RuntimeError::TypeError("remove() requires a string argument".into())
                            .into(),
                    )
                }
            }
            // Map higher-order methods (v0.8)
            (Value::Map(m), "entries") => {
                let entries: Vec<Value> = m
                    .iter()
                    .map(|(k, v)| Value::Tuple(vec![Value::Str(k.clone()), v.clone()]))
                    .collect();
                Ok(Value::array_from_vec(entries))
            }
            (Value::Map(m), "map_values") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                let mut new_map = std::collections::HashMap::new();
                for (k, v) in m.iter() {
                    let mapped = self.call_value(&func, vec![v.clone()])?;
                    new_map.insert(k.clone(), mapped);
                }
                Ok(Value::Map(new_map))
            }
            (Value::Map(m), "filter_entries") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                let mut new_map = std::collections::HashMap::new();
                for (k, v) in m.iter() {
                    let pair = Value::Tuple(vec![Value::Str(k.clone()), v.clone()]);
                    if self.call_value(&func, vec![pair])? == Value::Bool(true) {
                        new_map.insert(k.clone(), v.clone());
                    }
                }
                Ok(Value::Map(new_map))
            }
            (Value::Map(m), "merge") => {
                let other = arg_vals.into_iter().next().and_then(|mut v| v.take_map());
                if let Some(other) = other {
                    let mut merged = m.clone();
                    for (k, v) in other {
                        merged.insert(k, v);
                    }
                    Ok(Value::Map(merged))
                } else {
                    Err(RuntimeError::TypeError("merge() requires a map argument".into()).into())
                }
            }
            (Value::Map(m), "any") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let func = arg_vals.into_iter().next().unwrap_or(Value::Null);
                for (k, v) in m.iter() {
                    let pair = Value::Tuple(vec![Value::Str(k.clone()), v.clone()]);
                    if self.call_value(&func, vec![pair])? == Value::Bool(true) {
                        return Ok(Value::Bool(true));
                    }
                }
                Ok(Value::Bool(false))
            }
            // (join and reverse handled above in v0.8 methods)
            (Value::Array(a), "contains") => {
                if arg_vals.len() != 1 {
                    return Err(RuntimeError::ArityMismatch {
                        expected: 1,
                        got: arg_vals.len(),
                    }
                    .into());
                }
                let needle = &arg_vals[0];
                let found = a.iter().any(|v| v == needle);
                Ok(Value::Bool(found))
            }
            _ => Err(RuntimeError::TypeError(format!(
                "no method '{method}' on type {}",
                obj.type_name()
            ))
            .into()),
        }
    }

    // ── GPU/OpenCL builtins (v2.0 Q6A) ──

    /// OpenCL library search paths — standard locations plus the
    /// Adreno-specific library on the Radxa Dragon Q6A.
    const OPENCL_LIB_CANDIDATES: &'static [&'static str] = &[
        "libOpenCL.so",
        "libOpenCL.so.1",
        "libOpenCL_adreno.so.1",
        "/usr/lib/aarch64-linux-gnu/libOpenCL.so.1",
        "/vendor/lib64/libOpenCL_adreno.so.1",
    ];

    /// Attempt to detect OpenCL availability by loading the shared library.
    ///
    /// Tries standard names and the Adreno-specific path. Returns `true`
    /// if any of them can be loaded via `libloading`.
    fn detect_opencl() -> bool {
        for name in Self::OPENCL_LIB_CANDIDATES {
            // SAFETY: we only probe whether the library can be loaded.
            // No symbols are called; the library is dropped immediately.
            if unsafe { libloading::Library::new(name) }.is_ok() {
                return true;
            }
        }
        false
    }

    /// Query OpenCL platform/device info string via the OpenCL C API,
    /// loaded dynamically through `libloading`.
    ///
    /// Returns a human-readable info string on success, or `None` if
    /// OpenCL is not available or any FFI call fails.
    fn query_opencl_info() -> Option<String> {
        // OpenCL type aliases matching the C headers.
        type ClInt = i32;
        type ClUint = u32;
        type ClPlatformId = *mut std::ffi::c_void;
        type ClDeviceId = *mut std::ffi::c_void;
        type ClDeviceInfo = ClUint;
        type ClUlong = u64;

        // OpenCL constants.
        const CL_SUCCESS: ClInt = 0;
        const CL_DEVICE_TYPE_GPU: ClUlong = 4;
        const CL_DEVICE_NAME: ClDeviceInfo = 0x102B;
        const CL_DEVICE_VERSION: ClDeviceInfo = 0x102F;
        const CL_DEVICE_GLOBAL_MEM_SIZE: ClDeviceInfo = 0x101F;
        const CL_DEVICE_MAX_WORK_GROUP_SIZE: ClDeviceInfo = 0x1004;

        // OpenCL C function pointer types.
        type ClGetPlatformIDsFn =
            unsafe extern "C" fn(ClUint, *mut ClPlatformId, *mut ClUint) -> ClInt;
        type ClGetDeviceIDsFn = unsafe extern "C" fn(
            ClPlatformId,
            ClUlong,
            ClUint,
            *mut ClDeviceId,
            *mut ClUint,
        ) -> ClInt;
        type ClGetDeviceInfoFn =
            unsafe extern "C" fn(ClDeviceId, ClDeviceInfo, usize, *mut u8, *mut usize) -> ClInt;

        // Try to load OpenCL from any known path.
        let lib = {
            let mut found = None;
            for name in Self::OPENCL_LIB_CANDIDATES {
                // SAFETY: we load the library in order to call well-known
                // OpenCL entry points whose signatures match the C API.
                if let Ok(l) = unsafe { libloading::Library::new(name) } {
                    found = Some(l);
                    break;
                }
            }
            found?
        };

        // SAFETY: symbol names and type signatures match the OpenCL 1.0+ C API.
        let cl_get_platform_ids: libloading::Symbol<ClGetPlatformIDsFn> =
            unsafe { lib.get(b"clGetPlatformIDs\0") }.ok()?;
        let cl_get_device_ids: libloading::Symbol<ClGetDeviceIDsFn> =
            unsafe { lib.get(b"clGetDeviceIDs\0") }.ok()?;
        let cl_get_device_info: libloading::Symbol<ClGetDeviceInfoFn> =
            unsafe { lib.get(b"clGetDeviceInfo\0") }.ok()?;

        // Get first platform.
        let mut platform: ClPlatformId = std::ptr::null_mut();
        let mut num_platforms: ClUint = 0;
        // SAFETY: valid pointers, single-element output.
        let ret = unsafe { cl_get_platform_ids(1, &mut platform, &mut num_platforms) };
        if ret != CL_SUCCESS || num_platforms == 0 {
            return None;
        }

        // Get first GPU device on that platform.
        let mut device: ClDeviceId = std::ptr::null_mut();
        let mut num_devices: ClUint = 0;
        // SAFETY: valid platform handle, valid output pointers.
        let ret = unsafe {
            cl_get_device_ids(
                platform,
                CL_DEVICE_TYPE_GPU,
                1,
                &mut device,
                &mut num_devices,
            )
        };
        if ret != CL_SUCCESS || num_devices == 0 {
            return None;
        }

        // Helper closure: query a string-valued device info field.
        let query_string = |info: ClDeviceInfo| -> String {
            let mut size: usize = 0;
            // SAFETY: querying required buffer size; null data pointer.
            let ret =
                unsafe { cl_get_device_info(device, info, 0, std::ptr::null_mut(), &mut size) };
            if ret != CL_SUCCESS || size == 0 {
                return String::new();
            }
            let mut buf = vec![0u8; size];
            // SAFETY: buf is sized to hold the full result.
            let ret =
                unsafe { cl_get_device_info(device, info, size, buf.as_mut_ptr(), &mut size) };
            if ret != CL_SUCCESS {
                return String::new();
            }
            // Trim trailing NUL bytes.
            while buf.last() == Some(&0) {
                buf.pop();
            }
            String::from_utf8_lossy(&buf).to_string()
        };

        let dev_name = query_string(CL_DEVICE_NAME);
        let dev_version = query_string(CL_DEVICE_VERSION);

        // Query global memory size (u64).
        let mut global_mem: ClUlong = 0;
        let mut _ret_size: usize = 0;
        // SAFETY: output pointer correctly sized for u64.
        unsafe {
            cl_get_device_info(
                device,
                CL_DEVICE_GLOBAL_MEM_SIZE,
                std::mem::size_of::<ClUlong>(),
                std::ptr::addr_of_mut!(global_mem).cast::<u8>(),
                &mut _ret_size,
            );
        }

        // Query max work group size (usize on the host).
        let mut max_wg: usize = 0;
        // SAFETY: output pointer correctly sized for usize.
        unsafe {
            cl_get_device_info(
                device,
                CL_DEVICE_MAX_WORK_GROUP_SIZE,
                std::mem::size_of::<usize>(),
                std::ptr::addr_of_mut!(max_wg).cast::<u8>(),
                &mut _ret_size,
            );
        }

        let mem_mb = global_mem / (1024 * 1024);
        Some(format!(
            "{dev_name}, {dev_version}, {mem_mb}MB, max_workgroup={max_wg}"
        ))
    }

    /// `gpu_available() -> bool` — Check if an OpenCL GPU is available.
    pub(super) fn builtin_gpu_available(&self, args: Vec<Value>) -> EvalResult {
        if !args.is_empty() {
            return Err(RuntimeError::ArityMismatch {
                expected: 0,
                got: args.len(),
            }
            .into());
        }
        // Check Vulkan first, then OpenCL
        #[cfg(feature = "vulkan")]
        {
            if crate::bsp::dragon_q6a::vulkan::VulkanCompute::is_available() {
                return Ok(Value::Bool(true));
            }
        }
        Ok(Value::Bool(Self::detect_opencl()))
    }

    /// `gpu_info() -> str` — Return GPU info string via OpenCL, or a fallback message.
    pub(super) fn builtin_gpu_info(&self, args: Vec<Value>) -> EvalResult {
        if !args.is_empty() {
            return Err(RuntimeError::ArityMismatch {
                expected: 0,
                got: args.len(),
            }
            .into());
        }
        #[cfg(feature = "vulkan")]
        {
            if let Ok(vk) = crate::bsp::dragon_q6a::vulkan::VulkanCompute::new() {
                let info = vk.device_info();
                return Ok(Value::Str(format!(
                    "{} (Vulkan {}, {}, subgroup={})",
                    info.name, info.api_version, info.device_type, info.subgroup_size,
                )));
            }
        }
        match Self::query_opencl_info() {
            Some(info) => Ok(Value::Str(info)),
            None => Ok(Value::Str("GPU not available (CPU fallback mode)".into())),
        }
    }

    /// `gpu_matmul(a: Tensor, b: Tensor) -> Tensor` — GPU-accelerated matrix multiply.
    ///
    /// Priority: CUDA (RTX 4090) → Vulkan (Radxa Q6A) → CPU fallback.
    pub(super) fn builtin_gpu_matmul(&mut self, args: Vec<Value>) -> EvalResult {
        if args.len() != 2 {
            return Err(RuntimeError::ArityMismatch {
                expected: 2,
                got: args.len(),
            }
            .into());
        }
        let a = match &args[0] {
            Value::Tensor(t) => t.clone(),
            _ => {
                return Err(
                    RuntimeError::TypeError("gpu_matmul: first arg must be tensor".into()).into(),
                );
            }
        };
        let b = match &args[1] {
            Value::Tensor(t) => t.clone(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "gpu_matmul: second arg must be tensor".into(),
                )
                .into());
            }
        };
        // Try CUDA GPU first (RTX 4090)
        #[cfg(feature = "cuda")]
        {
            use crate::runtime::gpu::tensor_bridge;
            let device = crate::runtime::gpu::best_device();
            if device.info().backend == crate::runtime::gpu::GpuBackend::Cuda {
                if let Ok(ga) = tensor_bridge::tensor_to_gpu(device.as_ref(), &a) {
                    if let Ok(gb) = tensor_bridge::tensor_to_gpu(device.as_ref(), &b) {
                        if let Ok(gc) = tensor_bridge::gpu_matmul(device.as_ref(), &ga, &gb) {
                            let result = tensor_bridge::tensor_to_cpu(device.as_ref(), &gc);
                            tensor_bridge::free_gpu_tensor(device.as_ref(), &ga);
                            tensor_bridge::free_gpu_tensor(device.as_ref(), &gb);
                            tensor_bridge::free_gpu_tensor(device.as_ref(), &gc);
                            if let Ok(val) = result {
                                return Ok(Value::Tensor(val));
                            }
                        }
                    }
                }
            }
        }
        // Try Vulkan GPU (Radxa Q6A)
        #[cfg(feature = "vulkan")]
        {
            if let Ok(vk) = crate::bsp::dragon_q6a::vulkan::VulkanCompute::new() {
                let a_shape = a.shape();
                let b_shape = b.shape();
                if a_shape.len() == 2 && b_shape.len() == 2 && a_shape[1] == b_shape[0] {
                    let m = a_shape[0] as u32;
                    let k = a_shape[1] as u32;
                    let n = b_shape[1] as u32;
                    let a_f32: Vec<f32> = a.data().iter().map(|&v| v as f32).collect();
                    let b_f32: Vec<f32> = b.data().iter().map(|&v| v as f32).collect();
                    if let Ok(result_f32) = vk.tensor_matmul(&a_f32, &b_f32, m, k, n) {
                        let result_f64: Vec<f64> = result_f32.iter().map(|&v| v as f64).collect();
                        if let Ok(arr) = ndarray::ArrayD::from_shape_vec(
                            vec![m as usize, n as usize],
                            result_f64,
                        ) {
                            return Ok(Value::Tensor(
                                crate::runtime::ml::tensor::TensorValue::new(arr, false),
                            ));
                        }
                    }
                }
            }
        }
        // CPU fallback — delegates to existing tensor_matmul
        match tensor_ops::matmul(&a, &b) {
            Ok(t) => Ok(Value::Tensor(t)),
            Err(e) => Err(RuntimeError::TypeError(e.to_string()).into()),
        }
    }

    /// `gpu_add(a: Tensor, b: Tensor) -> Tensor` — GPU-accelerated element-wise add.
    ///
    /// Priority: CUDA → CPU fallback.
    pub(super) fn builtin_gpu_add(&mut self, args: Vec<Value>) -> EvalResult {
        if args.len() != 2 {
            return Err(RuntimeError::ArityMismatch {
                expected: 2,
                got: args.len(),
            }
            .into());
        }
        let a = match &args[0] {
            Value::Tensor(t) => t.clone(),
            _ => {
                return Err(
                    RuntimeError::TypeError("gpu_add: first arg must be tensor".into()).into(),
                );
            }
        };
        let b = match &args[1] {
            Value::Tensor(t) => t.clone(),
            _ => {
                return Err(
                    RuntimeError::TypeError("gpu_add: second arg must be tensor".into()).into(),
                );
            }
        };
        #[cfg(feature = "cuda")]
        {
            use crate::runtime::gpu::tensor_bridge;
            let device = crate::runtime::gpu::best_device();
            if device.info().backend == crate::runtime::gpu::GpuBackend::Cuda {
                if let Ok(ga) = tensor_bridge::tensor_to_gpu(device.as_ref(), &a) {
                    if let Ok(gb) = tensor_bridge::tensor_to_gpu(device.as_ref(), &b) {
                        if let Ok(gc) = tensor_bridge::gpu_add(device.as_ref(), &ga, &gb) {
                            let result = tensor_bridge::tensor_to_cpu(device.as_ref(), &gc);
                            tensor_bridge::free_gpu_tensor(device.as_ref(), &ga);
                            tensor_bridge::free_gpu_tensor(device.as_ref(), &gb);
                            tensor_bridge::free_gpu_tensor(device.as_ref(), &gc);
                            if let Ok(val) = result {
                                return Ok(Value::Tensor(val));
                            }
                        }
                    }
                }
            }
        }
        match tensor_ops::add(&a, &b) {
            Ok(t) => Ok(Value::Tensor(t)),
            Err(e) => Err(RuntimeError::TypeError(e.to_string()).into()),
        }
    }

    /// `gpu_relu(t: Tensor) -> Tensor` — GPU-accelerated ReLU activation.
    ///
    /// Priority: CUDA → CPU fallback.
    pub(super) fn builtin_gpu_relu(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        let t = match &args[0] {
            Value::Tensor(t) => t.clone(),
            _ => return Err(RuntimeError::TypeError("gpu_relu: arg must be tensor".into()).into()),
        };
        #[cfg(feature = "cuda")]
        {
            use crate::runtime::gpu::tensor_bridge;
            let device = crate::runtime::gpu::best_device();
            if device.info().backend == crate::runtime::gpu::GpuBackend::Cuda {
                if let Ok(gt) = tensor_bridge::tensor_to_gpu(device.as_ref(), &t) {
                    if let Ok(gr) = tensor_bridge::gpu_relu(device.as_ref(), &gt) {
                        let result = tensor_bridge::tensor_to_cpu(device.as_ref(), &gr);
                        tensor_bridge::free_gpu_tensor(device.as_ref(), &gt);
                        tensor_bridge::free_gpu_tensor(device.as_ref(), &gr);
                        if let Ok(val) = result {
                            return Ok(Value::Tensor(val));
                        }
                    }
                }
            }
        }
        Ok(Value::Tensor(tensor_ops::relu(&t)))
    }

    /// `gpu_sigmoid(t: Tensor) -> Tensor` — GPU-accelerated sigmoid activation.
    ///
    /// Priority: CUDA → CPU fallback.
    pub(super) fn builtin_gpu_sigmoid(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        let t = match &args[0] {
            Value::Tensor(t) => t.clone(),
            _ => {
                return Err(
                    RuntimeError::TypeError("gpu_sigmoid: arg must be tensor".into()).into(),
                );
            }
        };
        #[cfg(feature = "cuda")]
        {
            use crate::runtime::gpu::tensor_bridge;
            let device = crate::runtime::gpu::best_device();
            if device.info().backend == crate::runtime::gpu::GpuBackend::Cuda {
                if let Ok(gt) = tensor_bridge::tensor_to_gpu(device.as_ref(), &t) {
                    if let Ok(gr) = tensor_bridge::gpu_sigmoid(device.as_ref(), &gt) {
                        let result = tensor_bridge::tensor_to_cpu(device.as_ref(), &gr);
                        tensor_bridge::free_gpu_tensor(device.as_ref(), &gt);
                        tensor_bridge::free_gpu_tensor(device.as_ref(), &gr);
                        if let Ok(val) = result {
                            return Ok(Value::Tensor(val));
                        }
                    }
                }
            }
        }
        Ok(Value::Tensor(tensor_ops::sigmoid(&t)))
    }

    /// `gpu_mul(a, b) -> Tensor` — Element-wise multiply (CPU fallback).
    pub(super) fn builtin_gpu_mul(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 2 {
            return Err(RuntimeError::ArityMismatch {
                expected: 2,
                got: args.len(),
            }
            .into());
        }
        match (&args[0], &args[1]) {
            (Value::Tensor(a), Value::Tensor(b)) => {
                tensor_ops::mul(a, b).map(Value::Tensor).map_err(|e| {
                    crate::interpreter::EvalError::Runtime(RuntimeError::TypeError(format!(
                        "gpu_mul: {e}"
                    )))
                })
            }
            _ => Err(RuntimeError::TypeError("gpu_mul: args must be tensors".into()).into()),
        }
    }

    /// `gpu_transpose(t) -> Tensor` — Matrix transpose (CPU fallback).
    pub(super) fn builtin_gpu_transpose(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        match &args[0] {
            Value::Tensor(t) => tensor_ops::transpose(t).map(Value::Tensor).map_err(|e| {
                crate::interpreter::EvalError::Runtime(RuntimeError::TypeError(format!(
                    "gpu_transpose: {e}"
                )))
            }),
            _ => Err(RuntimeError::TypeError("gpu_transpose: arg must be tensor".into()).into()),
        }
    }

    /// `gpu_sum(t) -> Float` — Sum all elements (CPU fallback).
    pub(super) fn builtin_gpu_sum(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        match &args[0] {
            Value::Tensor(t) => {
                let sum: f64 = t.data().iter().sum();
                Ok(Value::Float(sum))
            }
            _ => Err(RuntimeError::TypeError("gpu_sum: arg must be tensor".into()).into()),
        }
    }

    // ── Edge AI / production builtins (v2.0 Q6A) ──

    /// `cpu_temp() -> i64` — Read maximum CPU temperature in millidegrees Celsius.
    pub(super) fn builtin_cpu_temp(&self, args: Vec<Value>) -> EvalResult {
        if !args.is_empty() {
            return Err(RuntimeError::ArityMismatch {
                expected: 0,
                got: args.len(),
            }
            .into());
        }
        let mut max_temp: i64 = 0;
        for i in 0..10 {
            let path = format!("/sys/class/thermal/thermal_zone{i}/temp");
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(temp) = content.trim().parse::<i64>() {
                    if temp > max_temp {
                        max_temp = temp;
                    }
                }
            }
        }
        Ok(Value::Int(max_temp))
    }

    /// `cpu_freq() -> i64` — Read current CPU frequency in kHz (max across all cores).
    pub(super) fn builtin_cpu_freq(&self, args: Vec<Value>) -> EvalResult {
        if !args.is_empty() {
            return Err(RuntimeError::ArityMismatch {
                expected: 0,
                got: args.len(),
            }
            .into());
        }
        let mut max_freq: i64 = 0;
        for i in 0..8 {
            let path = format!("/sys/devices/system/cpu/cpu{i}/cpufreq/scaling_cur_freq");
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(freq) = content.trim().parse::<i64>() {
                    if freq > max_freq {
                        max_freq = freq;
                    }
                }
            }
        }
        Ok(Value::Int(max_freq))
    }

    /// `mem_usage() -> i64` — Return memory usage percentage (0-100).
    pub(super) fn builtin_mem_usage(&self, args: Vec<Value>) -> EvalResult {
        if !args.is_empty() {
            return Err(RuntimeError::ArityMismatch {
                expected: 0,
                got: args.len(),
            }
            .into());
        }
        if let Ok(content) = std::fs::read_to_string("/proc/meminfo") {
            let mut total: i64 = 0;
            let mut available: i64 = 0;
            for line in content.lines() {
                if let Some(val) = line.strip_prefix("MemTotal:") {
                    total = val
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                } else if let Some(val) = line.strip_prefix("MemAvailable:") {
                    available = val
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                }
            }
            if total > 0 {
                return Ok(Value::Int((total - available) * 100 / total));
            }
        }
        Ok(Value::Int(0))
    }

    /// `sys_uptime() -> i64` — Return system uptime in seconds.
    pub(super) fn builtin_sys_uptime(&self, args: Vec<Value>) -> EvalResult {
        if !args.is_empty() {
            return Err(RuntimeError::ArityMismatch {
                expected: 0,
                got: args.len(),
            }
            .into());
        }
        if let Ok(content) = std::fs::read_to_string("/proc/uptime") {
            if let Some(secs_str) = content.split_whitespace().next() {
                if let Ok(secs) = secs_str.parse::<f64>() {
                    return Ok(Value::Int(secs as i64));
                }
            }
        }
        Ok(Value::Int(0))
    }

    /// `log_to_file(path: str, message: str) -> bool` — Append message to log file.
    pub(super) fn builtin_log_to_file(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 2 {
            return Err(RuntimeError::ArityMismatch {
                expected: 2,
                got: args.len(),
            }
            .into());
        }
        let path = match &args[0] {
            Value::Str(s) => s.clone(),
            _ => {
                return Err(
                    RuntimeError::TypeError("log_to_file: path must be string".into()).into(),
                );
            }
        };
        let message = match &args[1] {
            Value::Str(s) => s.clone(),
            _ => {
                return Err(
                    RuntimeError::TypeError("log_to_file: message must be string".into()).into(),
                );
            }
        };
        use std::io::Write;
        match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            Ok(mut file) => {
                let timestamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let _ = writeln!(file, "[{timestamp}] {message}");
                Ok(Value::Bool(true))
            }
            Err(_) => Ok(Value::Bool(false)),
        }
    }

    /// Software watchdog: starts a background thread that reports, once,
    /// when the watchdog is not kicked within `timeout_ms`. Returns the
    /// number of the watchdog, for `watchdog_kick` and `watchdog_stop`.
    pub(super) fn builtin_watchdog_start(&mut self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        let timeout_ms = match &args[0] {
            Value::Int(n) if *n >= 1 => n.unsigned_abs(),
            Value::Int(n) => {
                return Err(RuntimeError::TypeError(format!(
                    "watchdog_start: the timeout must be at least 1 ms, got {n}"
                ))
                .into());
            }
            _ => {
                return Err(RuntimeError::TypeError(
                    "watchdog_start: timeout must be integer (ms)".into(),
                )
                .into());
            }
        };
        Ok(Value::Int(watchdog::start(timeout_ms)))
    }

    /// Kick the watchdog to prevent timeout. `false` when no watchdog with
    /// this number is running.
    pub(super) fn builtin_watchdog_kick(&self, args: Vec<Value>) -> EvalResult {
        let id = Self::watchdog_number("watchdog_kick", &args)?;
        Ok(Value::Bool(watchdog::kick(id)))
    }

    /// Stop the watchdog. `false` when no watchdog with this number is
    /// running.
    pub(super) fn builtin_watchdog_stop(&self, args: Vec<Value>) -> EvalResult {
        let id = Self::watchdog_number("watchdog_stop", &args)?;
        Ok(Value::Bool(watchdog::stop(id)))
    }

    /// The one argument of `watchdog_kick` and `watchdog_stop`.
    fn watchdog_number(builtin: &str, args: &[Value]) -> Result<i64, EvalError> {
        match args {
            [Value::Int(id)] => Ok(*id),
            [_] => Err(RuntimeError::TypeError(format!("{builtin}: id must be integer")).into()),
            _ => Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into()),
        }
    }

    /// Sleep for given milliseconds.
    pub(super) fn builtin_sleep_ms(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        let ms = match &args[0] {
            Value::Int(n) => *n as u64,
            _ => {
                return Err(RuntimeError::TypeError(
                    "sleep_ms: duration must be integer (ms)".into(),
                )
                .into());
            }
        };
        std::thread::sleep(std::time::Duration::from_millis(ms));
        Ok(Value::Null)
    }

    /// Set a key-value pair in the inference cache.
    pub(super) fn builtin_cache_set(&mut self, args: Vec<Value>) -> EvalResult {
        if args.len() != 2 {
            return Err(RuntimeError::ArityMismatch {
                expected: 2,
                got: args.len(),
            }
            .into());
        }
        let key = match &args[0] {
            Value::Str(s) => s.clone(),
            _ => {
                return Err(RuntimeError::TypeError("cache_set: key must be string".into()).into());
            }
        };
        let val = match &args[1] {
            Value::Str(s) => s.clone(),
            other => format!("{other}"),
        };
        self.inference_cache.insert(key, val);
        Ok(Value::Bool(true))
    }

    /// Get a value from the inference cache. Returns "" if not found.
    pub(super) fn builtin_cache_get(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        let key = match &args[0] {
            Value::Str(s) => s.clone(),
            _ => {
                return Err(RuntimeError::TypeError("cache_get: key must be string".into()).into());
            }
        };
        match self.inference_cache.get(&key) {
            Some(val) => Ok(Value::Str(val.clone())),
            None => Ok(Value::Str(String::new())),
        }
    }

    /// Get file size in bytes. Returns -1 if file doesn't exist.
    pub(super) fn builtin_file_size(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        let path = match &args[0] {
            Value::Str(s) => s.clone(),
            _ => {
                return Err(
                    RuntimeError::TypeError("file_size: path must be string".into()).into(),
                );
            }
        };
        match std::fs::metadata(&path) {
            Ok(m) => Ok(Value::Int(m.len() as i64)),
            Err(_) => Ok(Value::Int(-1)),
        }
    }

    /// List directory contents. Returns array of filenames.
    pub(super) fn builtin_dir_list(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        let path = match &args[0] {
            Value::Str(s) => s.clone(),
            _ => {
                return Err(RuntimeError::TypeError("dir_list: path must be string".into()).into());
            }
        };
        let mut entries = Vec::new();
        if let Ok(dir) = std::fs::read_dir(&path) {
            for entry in dir.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    entries.push(Value::Str(name.to_string()));
                }
            }
        }
        Ok(Value::array_from_vec(entries))
    }

    /// Get environment variable value. Returns "" if not set.
    pub(super) fn builtin_env_var(&self, args: Vec<Value>) -> EvalResult {
        if args.len() != 1 {
            return Err(RuntimeError::ArityMismatch {
                expected: 1,
                got: args.len(),
            }
            .into());
        }
        let name = match &args[0] {
            Value::Str(s) => s.clone(),
            _ => return Err(RuntimeError::TypeError("env_var: name must be string".into()).into()),
        };
        match std::env::var(&name) {
            Ok(val) => Ok(Value::Str(val)),
            Err(_) => Ok(Value::Str(String::new())),
        }
    }
}
