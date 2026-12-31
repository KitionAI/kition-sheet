//! An array has no room over merged cells. Merging cells it is laid out over takes it away, taking the
//! merge apart lays it out again, and what reads its cells follows.

use kition_sheet_core::{CellError, CellRef, Value};
use kition_sheet_engine::Session;
use serde_json::json;

fn value(s: &Session, cell: &str) -> Value {
    s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(cell).unwrap())
}

fn sheet() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    for (cell, input) in [("A1", "=SEQUENCE(3)"), ("C1", "=SUM(A2:A3)"), ("E1", "=COUNT(A1#)")] {
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    s
}

const BLOCKED: Value = Value::Error(CellError::Spill);

#[test]
fn merging_cells_takes_the_array_over_them_away_and_unmerging_lays_it_out() {
    let mut s = sheet();
    assert_eq!((value(&s, "A3"), value(&s, "C1"), value(&s, "E1")), (Value::Number(3.0), Value::Number(5.0), Value::Number(3.0)));
    s.execute("cell.merge", json!({"range": "A3:B3"})).unwrap();
    assert_eq!((value(&s, "A1"), value(&s, "A2"), value(&s, "A3"), value(&s, "C1")), (BLOCKED, Value::Empty, Value::Empty, Value::Number(0.0)));
    s.execute("cell.unmerge", json!({"range": "A3:B3"})).unwrap();
    assert_eq!(
        (value(&s, "A1"), value(&s, "A3"), value(&s, "C1"), value(&s, "E1")),
        (Value::Number(1.0), Value::Number(3.0), Value::Number(5.0), Value::Number(3.0))
    );
    // And as it was, one step back and forth.
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!((value(&s, "A1"), value(&s, "C1")), (BLOCKED, Value::Number(0.0)));
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!((value(&s, "A3"), value(&s, "C1")), (Value::Number(3.0), Value::Number(5.0)));
}

#[test]
fn merging_across_and_in_the_middle_does_the_same() {
    for how in ["cell.mergeAcross", "cell.mergeCenter"] {
        let mut s = sheet();
        s.execute(how, json!({"range": "A2:B2"})).unwrap();
        assert_eq!((value(&s, "A1"), value(&s, "C1")), (BLOCKED, Value::Number(0.0)), "{how}");
    }
}
