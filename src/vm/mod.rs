//! Bytecode virtual machine for Fajar Lang.
//!
//! Provides a stack-based VM that executes compiled bytecode,
//! offering significant performance improvements over tree-walking interpretation.
//!
//! # Architecture
//!
//! ```text
//! AST → Compiler → Chunk (bytecode + constants) → VM → Value
//! ```

pub mod chunk;
pub mod compiler;
pub mod engine;
pub mod instruction;

use crate::interpreter::RuntimeError;
use crate::interpreter::value::Value;
use crate::parser::ast::Program;

/// Compiles `program`, or reports the constructs in it that the VM does
/// not support (RE008). The VM is experimental: it runs a subset of the
/// language, and it used to compile the rest into something else.
fn compile(program: &Program) -> Result<chunk::Chunk, RuntimeError> {
    compiler::Compiler::new()
        .compile_checked(program)
        .map_err(|constructs| {
            RuntimeError::Unsupported(format!(
                "not supported by the bytecode VM: {}",
                constructs.join("; ")
            ))
        })
}

/// Compiles and runs a program using the bytecode VM.
///
/// This is the high-level entry point for VM execution.
///
/// # Errors
///
/// RE008 when the program uses a construct that the VM does not support,
/// or the run-time error that ended the program.
pub fn run_program(program: &Program) -> Result<Value, RuntimeError> {
    let chunk = compile(program)?;
    let mut vm = engine::VM::new(chunk);
    vm.run()?;
    vm.call_main()
}

/// Compiles and runs a program using the bytecode VM, capturing output.
///
/// # Errors
///
/// As [`run_program`].
pub fn run_program_capturing(program: &Program) -> Result<(Value, Vec<String>), RuntimeError> {
    let chunk = compile(program)?;
    let mut vm = engine::VM::new_capturing(chunk);
    vm.run()?;
    let result = vm.call_main()?;
    let output = vm.get_output().to_vec();
    Ok((result, output))
}
