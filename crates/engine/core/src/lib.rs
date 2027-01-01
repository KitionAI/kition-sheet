//! Kition Sheet core types: cell addresses, values and their coercion rules, error values,
//! date serials and typed-input parsing. No dependencies on the rest of the workspace.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod addr;
pub mod date;
pub mod parse;
pub mod value;

pub use addr::{CellRef, MAX_COLS, MAX_ROW_IDS, MAX_ROWS, RangeRef, col_to_letters, letters_to_col, sheet_name_needs_quotes};
pub use date::DateSystem;
pub use value::{
    Array, CellError, Further, Together, Value, add_numbers, compare, compare_numbers, compare_text, number_to_text, round15, sort_compare,
    sum_numbers,
};
