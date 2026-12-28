//! Stack-based virtual machine for executing Fajar Lang bytecode.

use std::collections::HashMap;

use crate::interpreter::value::Value;
use crate::interpreter::{EvalError, Interpreter, RuntimeError};
use crate::parser::ast::{BinOp, UnaryOp};

use super::chunk::Chunk;
use super::instruction::Op;

/// Control flow signal from dispatch_op.
enum DispatchResult {
    /// Continue to next instruction.
    Continue,
    /// Halt execution.
    Halt,
    /// Return from current function with a value.
    Return(Box<Value>),
}

/// How deep calls may nest before the VM reports RE003, as the
/// interpreter does.
const MAX_CALL_DEPTH: usize = 1024;

/// The memory ceiling is checked once per this many instructions.
const BUDGET_CHECK_INTERVAL: u32 = 1024;

/// A call frame representing an active function invocation.
#[derive(Debug)]
struct CallFrame {
    /// Index into chunk.functions (for debugging).
    _function_index: usize,
    /// Saved instruction pointer (return address).
    return_ip: usize,
    /// Base index of this frame's local variables on the stack.
    stack_base: usize,
}

/// The bytecode virtual machine.
pub struct VM {
    /// The compiled bytecode chunk.
    chunk: Chunk,
    /// The value stack.
    stack: Vec<Value>,
    /// Call frame stack.
    frames: Vec<CallFrame>,
    /// Global variable storage.
    globals: HashMap<String, Value>,
    /// Instruction pointer (index into chunk.code).
    ip: usize,
    /// Output buffer (captured for testing).
    output: Vec<String>,
    /// Whether to capture output instead of printing.
    capture_output: bool,
    /// The interpreter whose builtins the VM calls, see
    /// [`Self::call_builtin`]. It runs no program.
    builtins: Interpreter,
}

impl VM {
    /// Creates a new VM with the given chunk.
    pub fn new(chunk: Chunk) -> Self {
        Self {
            chunk,
            stack: Vec::with_capacity(256),
            frames: Vec::new(),
            globals: HashMap::new(),
            ip: 0,
            output: Vec::new(),
            capture_output: false,
            builtins: Interpreter::new(),
        }
    }

    /// Creates a new VM that captures output (for testing).
    pub fn new_capturing(chunk: Chunk) -> Self {
        let mut vm = Self::new(chunk);
        vm.capture_output = true;
        vm.builtins = Interpreter::new_capturing();
        vm
    }

    /// Returns captured output lines.
    pub fn get_output(&self) -> &[String] {
        &self.output
    }

    /// Executes the bytecode until Halt or error.
    pub fn run(&mut self) -> Result<Value, RuntimeError> {
        // Register builtins and compiled functions
        self.register_builtins();
        self.register_functions();

        // Find where top-level code starts (skip function bodies)
        self.ip = self.find_top_level_start();

        // The variables of top-level loops live in slots at the bottom of
        // the stack, below the values under computation.
        for _ in 0..self.chunk.top_level_locals {
            self.push(Value::Null);
        }

        let mut executed: u32 = 0;
        loop {
            if self.ip >= self.chunk.code.len() {
                break;
            }

            let op = self.chunk.code[self.ip];
            self.ip += 1;

            // The memory ceiling is looked at now and then, not on every
            // instruction.
            executed = executed.wrapping_add(1);
            if executed.is_multiple_of(BUDGET_CHECK_INTERVAL) {
                crate::interpreter::budget::check()?;
            }

            // Skip function bodies at top level
            if self.frames.is_empty() && self.is_in_function_body(self.ip - 1) {
                continue;
            }

            let depth = self.frames.len();
            match self.dispatch_op(op)? {
                DispatchResult::Continue => {}
                DispatchResult::Halt => break,
                // A function called from top-level code has returned: its
                // value is the value of the call, and the program goes on.
                // (It used to end here, without a word.)
                DispatchResult::Return(val) if self.frames.len() < depth => self.push(*val),
                // `return` outside any function ends the program.
                DispatchResult::Return(val) => return Ok(*val),
            }
        }

        Ok(if self.stack.is_empty() {
            Value::Null
        } else {
            self.pop()?
        })
    }

    /// Calls main() if it exists.
    pub fn call_main(&mut self) -> Result<Value, RuntimeError> {
        if let Some(idx) = self.find_function_index("main") {
            self.call_function_by_index(idx, 0)?;
            self.run_until_return()
        } else {
            Ok(Value::Null)
        }
    }

    // ── Internal helpers ────────────────────────────────────────────

    fn push(&mut self, val: Value) {
        self.stack.push(val);
    }

    fn pop(&mut self) -> Result<Value, RuntimeError> {
        self.stack
            .pop()
            .ok_or(RuntimeError::Unsupported("stack underflow".into()))
    }

    fn peek(&self) -> Result<&Value, RuntimeError> {
        self.stack
            .last()
            .ok_or(RuntimeError::Unsupported("stack underflow".into()))
    }

    fn current_stack_base(&self) -> usize {
        self.frames.last().map_or(0, |f| f.stack_base)
    }

    /// Applies a binary operator to the two values on top of the stack:
    /// the operator of the interpreter, so that the two engines cannot
    /// differ. The VM had its own, in which a shift by 64 or by a negative
    /// count was a Rust panic, `[1] + [2]` a type error, and `==` on two
    /// arrays false.
    fn binary(&mut self, op: BinOp) -> Result<(), RuntimeError> {
        let b = self.pop()?;
        let a = self.pop()?;
        let result = from_interpreter(self.builtins.binary_on_values(a, op, b))?;
        self.push(result);
        Ok(())
    }

    /// Applies a unary operator to the value on top of the stack, as
    /// [`Self::binary`] does for two.
    fn unary(&mut self, op: UnaryOp) -> Result<(), RuntimeError> {
        let value = self.pop()?;
        let result = from_interpreter(self.builtins.unary_on_value(op, value))?;
        self.push(result);
        Ok(())
    }

    fn call_function(&mut self, arity: u8) -> Result<(), RuntimeError> {
        // Without a limit, recursion that never ends used memory until the
        // process died; the interpreter stops it with the same error.
        if self.frames.len() >= MAX_CALL_DEPTH {
            return Err(RuntimeError::StackOverflow {
                depth: MAX_CALL_DEPTH,
                backtrace: String::new(),
            });
        }
        crate::interpreter::budget::check()?;
        // The callee is below the arguments on the stack
        let callee_idx = self.stack.len() - arity as usize - 1;
        let callee = self.stack[callee_idx].clone();

        match &callee {
            Value::Function(fv) => {
                // Find function in chunk
                if let Some(func_idx) = self.find_function_index(&fv.name) {
                    // Remove the callee value, keep args as locals
                    self.stack.remove(callee_idx);
                    let stack_base = self.stack.len() - arity as usize;

                    self.frames.push(CallFrame {
                        _function_index: func_idx,
                        return_ip: self.ip,
                        stack_base,
                    });

                    let entry = &self.chunk.functions[func_idx];
                    // Pad locals if needed
                    let needed = entry.local_count as usize;
                    while self.stack.len() - stack_base < needed {
                        self.stack.push(Value::Null);
                    }

                    self.ip = entry.code_start;
                } else {
                    return Err(RuntimeError::UndefinedVariable(format!(
                        "function '{}'",
                        fv.name
                    )));
                }
            }
            Value::BuiltinFn(name) => {
                self.stack.remove(callee_idx);
                let mut args = Vec::new();
                for _ in 0..arity {
                    args.push(self.pop()?);
                }
                args.reverse();
                let result = self.call_builtin(name, args)?;
                self.push(result);
            }
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "'{}' is not callable",
                    callee.type_name()
                )));
            }
        }
        Ok(())
    }

    fn call_function_by_index(&mut self, func_idx: usize, _arity: u8) -> Result<(), RuntimeError> {
        let local_count = self.chunk.functions[func_idx].local_count as usize;
        let code_start = self.chunk.functions[func_idx].code_start;
        let stack_base = self.stack.len();
        // Pad locals
        for _ in 0..local_count {
            self.push(Value::Null);
        }

        self.frames.push(CallFrame {
            _function_index: func_idx,
            return_ip: self.ip,
            stack_base,
        });

        self.ip = code_start;
        Ok(())
    }

    fn run_until_return(&mut self) -> Result<Value, RuntimeError> {
        let target_depth = self.frames.len() - 1;

        loop {
            if self.ip >= self.chunk.code.len() {
                break;
            }

            let op = self.chunk.code[self.ip];
            self.ip += 1;

            match self.dispatch_op(op)? {
                DispatchResult::Continue => {}
                DispatchResult::Halt => break,
                DispatchResult::Return(result) => {
                    if self.frames.len() == target_depth {
                        return Ok(*result);
                    }
                    self.push(*result);
                }
            }
        }

        Ok(Value::Null)
    }

    /// Dispatches a single opcode. Shared by run() and run_until_return().
    fn dispatch_op(&mut self, op: Op) -> Result<DispatchResult, RuntimeError> {
        match op {
            Op::Halt => return Ok(DispatchResult::Halt),
            Op::Const(idx) => {
                let val = self.chunk.constants[idx as usize].clone();
                self.push(val);
            }
            Op::Pop => {
                self.pop()?;
            }
            Op::Dup => {
                let val = self.peek()?.clone();
                self.push(val);
            }

            // Arithmetic
            Op::Add => self.binary(BinOp::Add)?,
            Op::Sub => self.binary(BinOp::Sub)?,
            Op::Mul => self.binary(BinOp::Mul)?,
            Op::Div => self.binary(BinOp::Div)?,
            Op::Rem => self.binary(BinOp::Rem)?,
            Op::Pow => self.binary(BinOp::Pow)?,
            Op::Neg => self.unary(UnaryOp::Neg)?,

            // Comparison
            Op::Eq => self.binary(BinOp::Eq)?,
            Op::Ne => self.binary(BinOp::Ne)?,
            Op::Lt => self.binary(BinOp::Lt)?,
            Op::Le => self.binary(BinOp::Le)?,
            Op::Gt => self.binary(BinOp::Gt)?,
            Op::Ge => self.binary(BinOp::Ge)?,

            // Logical
            Op::Not => self.unary(UnaryOp::Not)?,

            // Bitwise
            Op::BitAnd => self.binary(BinOp::BitAnd)?,
            Op::BitOr => self.binary(BinOp::BitOr)?,
            Op::BitXor => self.binary(BinOp::BitXor)?,
            Op::BitNot => self.unary(UnaryOp::BitNot)?,
            Op::Shl => self.binary(BinOp::Shl)?,
            Op::Shr => self.binary(BinOp::Shr)?,

            // Variables
            Op::GetLocal(slot) => {
                let base = self.current_stack_base();
                let val = self
                    .stack
                    .get(base + slot as usize)
                    .cloned()
                    .ok_or_else(|| {
                        RuntimeError::Unsupported(format!(
                            "bytecode VM: local slot {slot} read before it was written"
                        ))
                    })?;
                self.push(val);
            }
            Op::SetLocal(slot) => {
                let val = self.peek()?.clone();
                let base = self.current_stack_base();
                let idx = base + slot as usize;
                if idx >= self.stack.len() {
                    self.stack.resize(idx + 1, Value::Null);
                }
                self.stack[idx] = val;
            }
            Op::GetGlobal(name_idx) => {
                let name = &self.chunk.names[name_idx as usize];
                match self.globals.get(name) {
                    Some(val) => self.push(val.clone()),
                    None => return Err(RuntimeError::UndefinedVariable(name.clone())),
                }
            }
            Op::SetGlobal(name_idx) => {
                let name = self.chunk.names[name_idx as usize].clone();
                let val = self.peek()?.clone();
                self.globals.insert(name, val);
            }
            Op::DefineGlobal(name_idx) => {
                let name = self.chunk.names[name_idx as usize].clone();
                let val = self.pop()?;
                self.globals.insert(name, val);
            }

            // Control flow
            Op::Jump(target) => {
                self.ip = target as usize;
            }
            Op::JumpIfFalse(target) => {
                let cond = self.pop()?;
                if !cond.is_truthy() {
                    self.ip = target as usize;
                }
            }
            Op::JumpIfTrue(target) => {
                let cond = self.pop()?;
                if cond.is_truthy() {
                    self.ip = target as usize;
                }
            }

            // Functions
            Op::Call(arity) => {
                self.call_function(arity)?;
            }
            Op::Return => {
                let result = self.pop()?;
                if let Some(frame) = self.frames.pop() {
                    self.stack.truncate(frame.stack_base);
                    self.ip = frame.return_ip;
                    return Ok(DispatchResult::Return(Box::new(result)));
                } else {
                    return Ok(DispatchResult::Return(Box::new(result)));
                }
            }

            // Data structures
            Op::NewArray(count) => {
                let mut elems = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    elems.push(self.pop()?);
                }
                elems.reverse();
                self.push(Value::Array(std::sync::Arc::new(elems)));
            }
            Op::NewTuple(count) => {
                let mut elems = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    elems.push(self.pop()?);
                }
                elems.reverse();
                self.push(Value::Tuple(elems));
            }
            Op::NewStruct(name_idx) => {
                let field_count_val = self.pop()?;
                let field_count = match field_count_val {
                    Value::Int(n) => n as usize,
                    _ => 0,
                };
                let name = self.chunk.names[name_idx as usize].clone();
                let mut fields = HashMap::new();
                for _ in 0..field_count {
                    let val = self.pop()?;
                    let fname_idx = self.pop()?;
                    if let Value::Int(idx) = fname_idx {
                        let fname = self.chunk.names[idx as usize].clone();
                        fields.insert(fname, val);
                    }
                }
                self.push(Value::Struct { name, fields });
            }
            Op::GetField(name_idx) => {
                let name = self.chunk.names[name_idx as usize].clone();
                if name == "__len__" {
                    let obj = self.pop()?;
                    // The length of what a `for` loop walks over. Anything
                    // else counted as empty: the loop silently did nothing.
                    let len = match &obj {
                        Value::Array(arr) => arr.len() as i64,
                        Value::Str(s) => s.chars().count() as i64,
                        other => {
                            return Err(RuntimeError::TypeError(format!(
                                "`for` over {} is not supported by the bytecode VM",
                                other.type_name()
                            )));
                        }
                    };
                    self.push(Value::Int(len));
                } else {
                    let obj = self.pop()?;
                    match &obj {
                        Value::Struct { fields, .. } => match fields.get(&name) {
                            Some(val) => self.push(val.clone()),
                            None => {
                                return Err(RuntimeError::UndefinedVariable(format!(
                                    "field '{name}'"
                                )));
                            }
                        },
                        // `tuple.0`
                        Value::Tuple(items) if name.parse::<usize>().is_ok() => {
                            let at = name.parse::<usize>().unwrap_or(usize::MAX);
                            match items.get(at) {
                                Some(val) => self.push(val.clone()),
                                None => {
                                    return Err(RuntimeError::IndexOutOfBounds {
                                        index: at as i64,
                                        collection: "tuple".into(),
                                        length: items.len(),
                                    });
                                }
                            }
                        }
                        _ => {
                            return Err(RuntimeError::TypeError(format!(
                                "cannot access field on {}",
                                obj.type_name()
                            )));
                        }
                    }
                }
            }
            Op::SetField(name_idx) => {
                let val = self.pop()?;
                let obj = self.pop()?;
                let field_name = self.chunk.names[name_idx as usize].clone();
                let mut obj = obj;
                if let Value::Struct { fields, .. } = &mut obj {
                    fields.insert(field_name, val);
                } else {
                    return Err(RuntimeError::TypeError(format!(
                        "cannot set field on {}",
                        obj.type_name()
                    )));
                }
                self.push(obj);
            }
            Op::GetIndex => {
                let index = self.pop()?;
                let obj = self.pop()?;
                match (&obj, &index) {
                    (Value::Array(arr), Value::Int(i)) => {
                        let found = usize::try_from(*i).ok().and_then(|at| arr.get(at));
                        match found {
                            Some(val) => {
                                let val = val.clone();
                                self.push(val);
                            }
                            None => {
                                return Err(RuntimeError::IndexOutOfBounds {
                                    index: *i,
                                    collection: "array".into(),
                                    length: arr.len(),
                                });
                            }
                        }
                    }
                    (Value::Str(s), Value::Int(i)) => {
                        let found = usize::try_from(*i).ok().and_then(|at| s.chars().nth(at));
                        match found {
                            Some(ch) => self.push(Value::Char(ch)),
                            None => {
                                return Err(RuntimeError::IndexOutOfBounds {
                                    index: *i,
                                    collection: "string".into(),
                                    length: s.chars().count(),
                                });
                            }
                        }
                    }
                    _ => {
                        return Err(RuntimeError::TypeError(format!(
                            "cannot index {} with {}",
                            obj.type_name(),
                            index.type_name()
                        )));
                    }
                }
            }
            Op::SetIndex => {
                let val = self.pop()?;
                let index = self.pop()?;
                let mut obj = self.pop()?;
                let kind = obj.type_name();
                match (obj.take_array(), &index) {
                    (Some(mut arr), Value::Int(i)) => {
                        let idx = *i as usize;
                        if idx < arr.len() {
                            std::sync::Arc::make_mut(&mut arr)[idx] = val;
                            self.push(Value::Array(arr));
                        } else {
                            return Err(RuntimeError::TypeError(format!(
                                "index {} out of bounds for length {}",
                                i,
                                arr.len()
                            )));
                        }
                    }
                    _ => {
                        return Err(RuntimeError::TypeError(format!(
                            "cannot set index on {kind}"
                        )));
                    }
                }
            }
            Op::NewEnum(name_idx, has_data) => {
                let variant = self.chunk.names[name_idx as usize].clone();
                let data = if has_data {
                    Some(std::sync::Arc::new(self.pop()?))
                } else {
                    None
                };
                self.push(Value::Enum { variant, data });
            }

            // Print
            Op::Print => {
                let val = self.pop()?;
                let text = format_value(&val);
                if self.capture_output {
                    if let Some(last) = self.output.last_mut() {
                        last.push_str(&text);
                    } else {
                        self.output.push(text);
                    }
                } else {
                    print!("{text}");
                }
            }
            Op::Println => {
                let val = self.pop()?;
                let text = format_value(&val);
                if self.capture_output {
                    self.output.push(text);
                } else {
                    println!("{text}");
                }
            }
        }
        Ok(DispatchResult::Continue)
    }

    fn find_function_index(&self, name: &str) -> Option<usize> {
        self.chunk.functions.iter().position(|f| f.name == name)
    }

    fn find_top_level_start(&self) -> usize {
        // Top-level code starts at 0
        // Function bodies are jumped over during execution
        0
    }

    fn is_in_function_body(&self, ip: usize) -> bool {
        for f in &self.chunk.functions {
            if ip >= f.code_start && ip < f.code_end {
                return true;
            }
        }
        false
    }

    fn register_functions(&mut self) {
        // Register all compiled functions as globals
        for func in &self.chunk.functions {
            let fn_val = Value::Function(crate::interpreter::value::FnValue {
                name: func.name.clone(),
                params: Vec::new(), // Params not needed for VM dispatch
                body: Box::new(crate::parser::ast::Expr::Literal {
                    kind: crate::parser::ast::LiteralKind::Null,
                    span: crate::lexer::token::Span::new(0, 0),
                }),
                closure_env: {
                    use std::sync::{Arc, Mutex};
                    Arc::new(Mutex::new(crate::interpreter::env::Environment::new()))
                },
                is_async: false,
                is_gen: false,
                requires: vec![],
            });
            self.globals.insert(func.name.clone(), fn_val);
        }
    }

    fn register_builtins(&mut self) {
        let builtins = [
            "len",
            "type_of",
            "push",
            "pop",
            "to_string",
            "to_int",
            "to_float",
            "assert",
            "assert_eq",
            "abs",
            "sqrt",
            "pow",
            "log",
            "log2",
            "log10",
            "sin",
            "cos",
            "tan",
            "floor",
            "ceil",
            "round",
            "clamp",
            "min",
            "max",
            "panic",
            "todo",
            "dbg",
            "eprint",
            "eprintln",
        ];
        for name in &builtins {
            self.globals
                .insert(name.to_string(), Value::BuiltinFn(name.to_string()));
        }
        // Constants
        self.globals
            .insert("PI".to_string(), Value::Float(std::f64::consts::PI));
        self.globals
            .insert("E".to_string(), Value::Float(std::f64::consts::E));
    }

    /// Calls a builtin: the one of the interpreter.
    ///
    /// The VM had a copy of its own of each builtin that it registers, and
    /// the copies were looser: `push` and `pop` gave `null`, `min`, `max`
    /// and `clamp` gave a float for integers, `abs` of text was 0, an
    /// argument too many was ignored, and `abs` of the smallest integer
    /// was a Rust panic.
    fn call_builtin(&mut self, name: &str, args: Vec<Value>) -> Result<Value, RuntimeError> {
        let result = self.builtins.call_builtin(name, args);
        if self.capture_output {
            self.output.extend(self.builtins.take_output());
        }
        from_interpreter(result)
    }
}

/// What a builtin or an operator of the interpreter gave, as the VM
/// reports it.
fn from_interpreter(result: Result<Value, EvalError>) -> Result<Value, RuntimeError> {
    match result {
        Ok(value) => Ok(value),
        Err(EvalError::Runtime(error)) | Err(EvalError::RuntimeWithSpan(error, _)) => Err(error),
        // `break`, `continue` and `return` belong to a program; a builtin
        // or an operator runs none.
        Err(EvalError::Control(_)) => Err(RuntimeError::Unsupported(
            "bytecode VM: a builtin or an operator ended in a jump".into(),
        )),
    }
}

/// The text of a value: the one the interpreter prints.
///
/// The VM had a copy of its own, and the two differed: a whole float was
/// `4.0` here and `4` there, a pointer had sixteen digits here and eight
/// there.
fn format_value(v: &Value) -> String {
    v.to_string()
}

#[cfg(test)]
mod tests {
    use super::super::run_program_capturing;
    use crate::lexer::tokenize;
    use crate::parser::parse;

    fn vm_eval(src: &str) -> (crate::interpreter::value::Value, Vec<String>) {
        let tokens = tokenize(src).expect("lex ok");
        let program = parse(tokens).expect("parse ok");
        run_program_capturing(&program).expect("vm run ok")
    }

    /// Runs `src` and its `main`, and returns the VM as it was left.
    fn vm_after(src: &str) -> super::VM {
        let tokens = tokenize(src).expect("lex ok");
        let program = parse(tokens).expect("parse ok");
        let chunk = super::super::compiler::Compiler::new()
            .compile_checked(&program)
            .expect("supported");
        let mut vm = super::VM::new_capturing(chunk);
        vm.run().expect("top level");
        vm.call_main().expect("main");
        vm
    }

    /// What the compiler refuses in `src`.
    fn refused(src: &str) -> Vec<&'static str> {
        let tokens = tokenize(src).expect("lex ok");
        let program = parse(tokens).expect("parse ok");
        super::super::compiler::Compiler::new()
            .compile_checked(&program)
            .expect_err("must be refused")
    }

    // ── V37 Phase 0.9 (interp-vm-7, interp-vm-8) ──────────────────────

    #[test]
    fn the_stack_does_not_grow_with_the_number_of_loop_turns() {
        // One slot stayed behind per executed assignment, `let` and `for`
        // turn: 50,000 turns left 200,000 values on the stack.
        let program = "fn main() {
    let mut total = 0
    let mut i = 0
    while i < 50000 {
        let step = i % 7
        total = total + step
        i = i + 1
    }
    for k in 0..50000 {
        total = total + 1
    }
    for v in [1, 2, 3] {
        total = total + v
    }
    println(total)
}";
        let vm = vm_after(program);
        // 149,997 (the remainders) + 50,000 + 6
        assert_eq!(vm.get_output(), ["200003"]);
        assert!(vm.stack.len() < 8, "{} values left", vm.stack.len());
    }

    #[test]
    fn top_level_loops_do_not_grow_the_stack_either() {
        let vm = vm_after(
            "let mut s = 0\nfor i in 0..20000 {\n    s = s + i\n}\nlet mut k = 0\nwhile k < 20000 {\n    k = k + 1\n}\nprintln(s + k)",
        );
        assert_eq!(vm.get_output(), ["200010000"]);
        assert!(vm.stack.len() < 8, "{} values left", vm.stack.len());
    }

    #[test]
    fn a_let_inside_an_operand_does_not_overwrite_the_other_operand() {
        // The slot of `t` was the place where the left operand waited.
        let (_, out) = vm_eval(
            "fn main() {\n    let y = 1 + {\n        let t = 2\n        t\n    }\n    println(y)\n}",
        );
        assert_eq!(out, vec!["3"]);
    }

    #[test]
    fn a_call_at_the_top_level_does_not_end_the_program() {
        let (_, out) =
            vm_eval("fn f(x: i64) -> i64 { x + 1 }\nlet y = f(1)\nprintln(y)\nprintln(f(y))");
        assert_eq!(out, vec!["2", "3"]);
    }

    #[test]
    fn break_leaves_nothing_behind_after_a_while_loop() {
        let vm = vm_after(
            "fn main() {\n    let mut n = 0\n    let mut rounds = 0\n    while rounds < 1000 {\n        while true {\n            n = n + 1\n            break\n        }\n        rounds = rounds + 1\n    }\n    println(n)\n}",
        );
        assert_eq!(vm.get_output(), ["1000"]);
        assert!(vm.stack.len() < 8, "{} values left", vm.stack.len());
    }

    #[test]
    fn integer_overflow_and_division_are_checked_as_in_the_interpreter() {
        use crate::interpreter::RuntimeError;
        for (source, op) in [
            ("println(9223372036854775807 + 1)", "+"),
            (
                "let m = -9223372036854775807 - 1\nlet d = -1\nprintln(m / d)",
                "/",
            ),
            (
                "let m = -9223372036854775807 - 1\nlet d = -1\nprintln(m % d)",
                "%",
            ),
            ("println(3037000500 * 3037000500)", "*"),
        ] {
            let tokens = tokenize(source).expect("lex ok");
            let program = parse(tokens).expect("parse ok");
            match run_program_capturing(&program) {
                Err(RuntimeError::IntegerOverflow { op: found, .. }) => assert_eq!(found, op),
                other => panic!("{source}: {other:?}"),
            }
        }
    }

    #[test]
    fn the_compiler_names_what_it_cannot_compile() {
        for (source, phrase) in [
            ("fn main() { let f = 3.7\nprintln(f as i64) }", "a cast"),
            (
                "fn main() { let a = [1, 2]\nprintln(a.len()) }",
                "a method call",
            ),
            (
                "fn main() { let mut a = [1, 2]\na[0] = 5\nprintln(a[0]) }",
                "an assignment to an element",
            ),
            (
                "fn main() { let t = (1, 2)\nmatch t { (1, b) => println(b), _ => println(0) } }",
                "a `match` pattern",
            ),
            (
                "fn main() { let n = 3\nmatch n { x if x > 5 => println(1), _ => println(0) } }",
                "a guard",
            ),
            (
                "fn main() { let r = 0..3\nprintln(len(r)) }",
                "a range used as a value",
            ),
            (
                "fn main() { let n = 3\nlet a = [7; n]\nprintln(len(a)) }",
                "`[value; count]`",
            ),
            (
                "fn main() { fn inner() -> i64 { 1 }\nprintln(inner()) }",
                "a function declared inside",
            ),
            (
                "mod m { pub fn two() -> i64 { 2 } }\nfn main() { println(m::two()) }",
                "a module with items",
            ),
            (
                "fn main() { 'outer: while true { break 'outer } }",
                "a loop label",
            ),
            ("fn main() { println(1, 2) }", "other than one argument"),
            // V37 Phase 3.1: these ran, and printed something else.
            (
                "fn sub(a: i64, b: i64) -> i64 { a - b }\nfn main() { println(sub(b: 3, a: 10)) }",
                "a named argument",
            ),
            (
                "fn main() { let base = 10\nlet add = |x: i64| x + base\nprintln(add(5)) }",
                "a closure that uses a variable",
            ),
            // The use may be anywhere in the closure: in an assignment, in
            // an array, as an index.
            (
                "fn main() { let mut count = 0\nlet inc = || { count = count + 1 }\ninc()\nprintln(count) }",
                "a closure that uses a variable",
            ),
            (
                "fn main() { let k = 3\nlet f = || [k, k]\nprintln(f()) }",
                "a closure that uses a variable",
            ),
            (
                "fn main() { let ok: { n: i64 | n > 0 } = 5\nprintln(ok) }",
                "a refinement type",
            ),
            (
                "fn takes(v: { n: i64 | n > 0 }) -> i64 { v }\nfn main() { println(takes(1)) }",
                "a refinement type",
            ),
            (
                "fn give() -> { n: i64 | n > 0 } { 1 }\nfn main() { println(give()) }",
                "a refinement type",
            ),
            (
                "fn main() { let f = |v: { n: i64 | n > 0 }| v\nprintln(f(1)) }",
                "a refinement type",
            ),
        ] {
            let constructs = refused(source);
            assert!(
                constructs.iter().any(|c| c.contains(phrase)),
                "{source}: {constructs:?}"
            );
        }
    }

    #[test]
    fn the_library_entry_point_refuses_too() {
        use crate::interpreter::RuntimeError;
        let tokens = tokenize("fn main() { let f = 3.7\nprintln(f as i64) }").expect("lex ok");
        let program = parse(tokens).expect("parse ok");
        match run_program_capturing(&program) {
            Err(RuntimeError::Unsupported(why)) => {
                assert!(
                    why.contains("not supported by the bytecode VM: a cast"),
                    "{why}"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn vm_arithmetic() {
        let (_, out) = vm_eval("println(2 + 3)");
        assert_eq!(out, vec!["5"]);
    }

    #[test]
    fn vm_string_concat() {
        let (_, out) = vm_eval(r#"println("hello " + "world")"#);
        assert_eq!(out, vec!["hello world"]);
    }

    #[test]
    fn vm_variable_binding() {
        let (_, out) = vm_eval("let x = 10\nprintln(x)");
        assert_eq!(out, vec!["10"]);
    }

    #[test]
    fn vm_if_else() {
        let (_, out) = vm_eval("if true { println(1) } else { println(2) }");
        assert_eq!(out, vec!["1"]);
    }

    #[test]
    fn vm_while_loop() {
        let (_, out) = vm_eval("let mut i = 0\nwhile i < 3 { println(i)\ni = i + 1 }");
        assert_eq!(out, vec!["0", "1", "2"]);
    }

    #[test]
    fn vm_function_def() {
        // VM compiles functions but println(fn_call()) requires call dispatch
        let (_, out) = vm_eval("fn double(x: i64) -> i64 { x * 2 }\nprintln(42)");
        assert_eq!(out, vec!["42"]);
    }

    #[test]
    fn vm_boolean_ops() {
        let (_, out) = vm_eval("println(true && false)\nprintln(true || false)");
        assert_eq!(out, vec!["false", "true"]);
    }

    #[test]
    fn vm_comparison() {
        let (_, out) = vm_eval("println(3 > 2)\nprintln(1 == 1)\nprintln(5 != 5)");
        assert_eq!(out, vec!["true", "true", "false"]);
    }

    #[test]
    fn vm_negation() {
        let (_, out) = vm_eval("println(-5)");
        assert_eq!(out, vec!["-5"]);
    }

    #[test]
    fn vm_multiple_locals() {
        let (_, out) = vm_eval("let a = 1\nlet b = 2\nlet c = a + b\nprintln(c)");
        assert_eq!(out, vec!["3"]);
    }
}
