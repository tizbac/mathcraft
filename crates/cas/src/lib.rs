//! MathCraft's computer algebra core.
//!
//! The crate is dependency-free and builds natively as well as for WebAssembly. It provides an
//! expression tree, a Maxima-like reader, exact rational arithmetic and symbolic simplification,
//! differentiation, basic integration, equation solving, matrices, and plain-text/LaTeX writers.
//!
//! ```
//! use mathcraft_cas::Engine;
//!
//! let mut engine = Engine::new();
//! let result = engine.evaluate("diff(sin(x)*x, x);");
//! assert!(result.ok());
//! assert!(!result.outputs[0].latex.is_empty());
//! ```

pub mod algebra;
pub mod ast;
pub mod calculus;
pub mod complex;
pub mod format;
pub mod parser;
pub mod ode;
pub mod numeric;
pub mod plot;
pub mod polysys;
pub mod session;
pub mod transforms;
pub mod simplify;

pub use session::{Engine, EvalOutput, EvalResponse};
