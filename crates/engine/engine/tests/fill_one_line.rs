//! Fill with one row or column selected takes the cells beside it, in every direction.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_sheet_engine::Session;
use serde_json::{Value, json};

fn run(session: &mut Session, command: &str, params: Value) -> Value {
    session.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn book(values: Value) -> Session {
    let mut session = Session::new();
    session.new_workbook();
    run(&mut session, "range.setValues", json!({ "range": "A1", "values": values }));
    session
}

#[test]
fn one_cell_is_filled_from_the_cell_beside_it_in_every_direction() {
    for (command, cell, taken) in [("edit.fillDown", "B2", 2), ("edit.fillRight", "B2", 4), ("edit.fillUp", "B2", 8), ("edit.fillLeft", "B2", 6)] {
        let mut s = book(json!([[1, 2, 3], [4, 5, 6], [7, 8, 9]]));
        run(&mut s, "select.set", json!({ "range": cell }));
        run(&mut s, command, json!({}));
        assert_eq!(run(&mut s, "cell.get", json!({ "cell": cell }))["value"], json!(f64::from(taken)), "{command}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(run(&mut s, "cell.get", json!({ "cell": cell }))["value"], json!(5.0), "{command} is one step");
    }
}

#[test]
fn at_the_edge_of_the_sheet_it_says_that_there_is_nothing_to_take_from() {
    let mut s = book(json!([[1]]));
    run(&mut s, "cell.set", json!({ "cell": "XFD1048576", "input": "9" }));
    let undo = run(&mut s, "history.list", json!({}));
    for (command, cell, edge) in [
        ("edit.fillDown", "A1", "above row 1"),
        ("edit.fillRight", "A1", "before column A"),
        ("edit.fillUp", "XFD1048576", "below the last row"),
        ("edit.fillLeft", "XFD1048576", "after the last column"),
    ] {
        let said = s.execute(command, json!({ "range": cell })).unwrap_err().to_string();
        assert!(said.contains("Nothing was filled") && said.contains(edge), "{command}: {said}");
    }
    for (cell, value) in [("A1", 1.0), ("XFD1048576", 9.0)] {
        assert_eq!(run(&mut s, "cell.get", json!({ "cell": cell }))["value"], json!(value), "{cell} is as it was");
    }
    assert_eq!(run(&mut s, "history.list", json!({})), undo, "and there is nothing to undo");
}

#[test]
fn whole_rows_and_columns_are_filled_where_there_are_cells() {
    let read = |s: &mut Session, cell: &str| run(s, "cell.get", json!({ "cell": cell }))["value"].clone();
    // The row under the list, and the one over it, each selected whole.
    for (command, range, cells) in [
        ("edit.fillDown", "4:4", [("B4", 7.0), ("C4", 8.0)]),
        ("edit.fillUp", "1:1", [("B1", 1.0), ("C1", 2.0)]),
        ("edit.fillRight", "D:D", [("D2", 2.0), ("D3", 8.0)]),
        ("edit.fillLeft", "A:A", [("A2", 1.0), ("A3", 7.0)]),
    ] {
        let mut s = book(json!([[null, null, null], [null, 1, 2], [null, 7, 8]]));
        run(&mut s, command, json!({ "range": range }));
        for (cell, value) in cells {
            assert_eq!(read(&mut s, cell), json!(value), "{command} {range}: {cell}");
        }
    }
    // Whole columns of a sheet with one row have nothing to copy in them; the empty rows beside it are not taken.
    for command in ["edit.fillDown", "edit.fillUp"] {
        let mut s = book(json!([[null, null], [3, 4]]));
        run(&mut s, command, json!({ "range": "A:B" }));
        assert_eq!((read(&mut s, "A2"), read(&mut s, "B2")), (json!(3.0), json!(4.0)), "{command}");
    }
}
