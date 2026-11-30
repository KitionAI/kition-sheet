//! Arrow keys through a merged area (case regressions/issue-arrows-through-merge): the area is entered at its top-left cell, and
//! the next arrow leaves it along the row or column the arrows came in by.
//! Extending from the area with Shift still starts from its corner.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.merge", json!({"range": "D23:E24"})).unwrap();
    s
}

fn moved(s: &mut Session, dr: i64, dc: i64) -> String {
    let r: Json = s.execute("select.move", json!({"dr": dr, "dc": dc})).unwrap();
    r["active"].as_str().unwrap().to_string()
}

fn at(s: &mut Session, cell: &str) {
    s.execute("select.set", json!({"range": cell})).unwrap();
}

#[test]
fn arrows_leave_a_merged_area_along_the_line_they_came_in_by() {
    let mut s = session();
    at(&mut s, "C24");
    assert_eq!(moved(&mut s, 0, 1), "D23", "entered at the area's top-left");
    assert_eq!(moved(&mut s, 0, 1), "F24", "right again: on row 24, the row it came along");
    at(&mut s, "E22");
    assert_eq!(moved(&mut s, 1, 0), "D23");
    assert_eq!(moved(&mut s, 1, 0), "E25", "down again: in column E");
    at(&mut s, "F24");
    assert_eq!(moved(&mut s, 0, -1), "D23");
    assert_eq!(moved(&mut s, 0, -1), "C24", "left again: on row 24");
    at(&mut s, "E25");
    assert_eq!(moved(&mut s, -1, 0), "D23");
    assert_eq!(moved(&mut s, -1, 0), "E22", "up again: in column E");
    at(&mut s, "D23");
    assert_eq!(moved(&mut s, 0, 1), "F23", "a click on the area leaves it from its top-left");
}

#[test]
fn shift_arrows_from_a_merged_area_start_at_its_corner() {
    let mut s = session();
    at(&mut s, "C24");
    moved(&mut s, 0, 1);
    s.execute("select.move", json!({"dr": 0, "dc": 1, "extend": true})).unwrap();
    assert_eq!(s.doc().unwrap().selection.a1(), "D23:F24");
}
