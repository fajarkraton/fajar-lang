//! ML runtime — tensor operations and automatic differentiation.
//!
//! Only accessible from `@device` or `@unsafe` context.

pub mod autograd;
pub mod export;
pub mod fajarquant;
pub mod layers;
pub mod metrics;
pub mod npu;
pub mod ops;
pub mod optim;
pub mod quantize;
pub mod serialize;
pub mod tensor;
pub mod turboquant;

pub use autograd::{Tape, TensorId};
pub use ops as tensor_ops;
pub use tensor::{TensorError, TensorValue};

// Re-export advanced ML modules (transformer inference, diffusion, RL, serving).
pub use crate::ml_advanced;

/// Returns the list of advanced ML subsystem names.
pub fn ml_advanced_subsystems() -> Vec<&'static str> {
    vec!["transformer", "diffusion", "reinforcement", "serving"]
}
