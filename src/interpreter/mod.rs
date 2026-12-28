//! Tree-walking interpreter for Fajar Lang.
//!
//! Evaluates AST nodes and produces runtime [`Value`]s.
//! Phase 1: accepts `&Program` directly (no analyzer).
//! Phase 2+: accepts `&TypedProgram` after semantic analysis.

pub mod budget;
pub mod env;
pub mod eval;
pub mod ffi;
pub mod value;
mod value_deep;

pub use eval::{EvalError, GuiState, GuiWidget, Interpreter, RuntimeError};
pub use ffi::FfiManager;
pub use value::Value;
