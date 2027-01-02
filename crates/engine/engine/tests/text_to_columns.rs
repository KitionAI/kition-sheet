//! Text to Columns splits one column, and tells which cells beside it it writes over, before it does when it is asked to.
#![allow(clippy::unwrap_used, clippy::panic)]

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

/// Visitors with their towns in A1:A3, and phone numbers beside them in B1 and B3.
fn visitors() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1:B3", "values": [["Ann,Oslo", 555], ["Bo,Bergen", null], ["Cy", 557]]})).unwrap();
    s
}

fn held(s: &mut Session, range: &str) -> Json {
    s.execute("sheet.read", json!({"range": range})).unwrap()["values"].clone()
}

#[test]
fn what_is_beside_the_column_is_told_before_it_is_written_over() {
    let mut s = visitors();
    let (was, steps) = (held(&mut s, "A1:C3"), s.doc().unwrap().undo.len());
    let split = json!({"range": "A1:A3", "delimiters": [","], "overwrite": false});
    // B3 stays: nothing is split off beside it.
    assert_eq!(s.execute("data.textToColumns", split.clone()).unwrap(), json!({"wouldReplace": 1}));
    assert_eq!((held(&mut s, "A1:C3"), s.doc().unwrap().undo.len()), (was, steps), "nothing changed");
    assert_eq!(s.execute("data.textToColumns", json!({"range": "A1:A3", "delimiters": [","]})).unwrap(), json!({"replaced": 1}));
    assert_eq!(held(&mut s, "A1:B3"), json!([["Ann", "Oslo"], ["Bo", "Bergen"], ["Cy", 557.0]]));
    // With room beside it there is nothing to ask.
    let mut s = visitors();
    s.execute("edit.clearAll", json!({"range": "B1:B3"})).unwrap();
    assert_eq!(s.execute("data.textToColumns", split).unwrap(), json!({"replaced": 0}));
    assert_eq!(held(&mut s, "A1:B3"), json!([["Ann", "Oslo"], ["Bo", "Bergen"], ["Cy", null]]));
}

#[test]
fn one_column_is_split_at_a_time() {
    let mut s = visitors();
    let was = held(&mut s, "A1:C3");
    let refused = s.execute("data.textToColumns", json!({"range": "A1:B3", "delimiters": [","]})).unwrap_err().to_string();
    assert!(refused.contains("one column"), "{refused}");
    assert_eq!(held(&mut s, "A1:C3"), was);
}
