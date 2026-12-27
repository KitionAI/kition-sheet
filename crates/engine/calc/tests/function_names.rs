//! The formula crate's list of the program's functions is that of the functions there are.

use std::collections::BTreeSet;

use kition_sheet_formula::functions::FUNCTIONS;

#[test]
fn the_list_of_functions_is_that_of_the_functions() {
    let there: BTreeSet<&str> =
        kition_sheet_functions::all().iter().map(|spec| spec.name).chain(kition_sheet_calc::SPECIAL_FUNCTIONS.iter().copied()).collect();
    assert_eq!(FUNCTIONS, there.into_iter().collect::<Vec<_>>());
}
