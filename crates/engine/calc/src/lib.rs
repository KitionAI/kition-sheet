//! Kition Sheet's calculation engine: the evaluator (references, names, tables, LET/LAMBDA,
//! dynamic arrays) and dependency-driven recalculation with spills and cycle detection.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod arity;
pub mod display;
pub mod eval;
pub mod filter;
pub mod manual;
pub mod recalc;

pub use arity::argument_error;
pub use eval::{Area, SPECIAL_FUNCTIONS, is_known_function};
pub use recalc::{Calc, Key, evaluate, evaluate_areas, looked_up};

#[cfg(test)]
mod tests;
