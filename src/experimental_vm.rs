//! Isolated, `wasm32`-compatible Experimental VM foundation module.
//!
//! This module is intentionally decoupled from the strict Sonolus 1.1.5 Watch
//! runtime (`src/runtime.rs`), `src/sono_gcc.rs`, and the browser Watch-to-WASM
//! JIT. It provides:
//!
//! 1. The runtime mode activation matrix (`Strict`, `Additive`, `FullExperimental`).
//! 2. The experimental instruction registry and precedence validation rules.
//! 3. `ExperimentalMemory` with genuine `f64`, `i64`, and `u64` storage, entry
//!    budgets, fuel accounting, and snapshot/restore checkpoints.
//! 4. Pure FP64 and genuine 64-bit integer Priority A core operations shared
//!    across desktop and `wasm32`.

#[path = "experimental_vm/bezier.rs"]
mod bezier;
#[path = "experimental_vm/bulk.rs"]
mod bulk;
#[path = "experimental_vm/dispatch.rs"]
mod dispatch;
#[path = "experimental_vm/integer.rs"]
mod integer;
#[path = "experimental_vm/linalg.rs"]
mod linalg;
#[path = "experimental_vm/memory.rs"]
mod memory;
#[path = "experimental_vm/mode.rs"]
mod mode;
#[path = "experimental_vm/registry.rs"]
mod registry;
#[path = "experimental_vm/scalar_math.rs"]
mod scalar_math;
#[cfg(test)]
#[path = "experimental_vm/tests.rs"]
mod tests;

pub use bezier::*;
pub use bulk::*;
pub use dispatch::*;
pub use integer::*;
pub use linalg::*;
pub use memory::*;
pub use mode::*;
pub use registry::*;
pub use scalar_math::*;
