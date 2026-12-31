//! A filter copy is all or nothing, including at the last row or column.
use kition_sheet_engine::Session;
use serde_json::{Value, json};

fn sales() -> Session {
    let mut session = Session::new();
    session.new_workbook();
    session.execute("range.setValues", json!({"range":"A1","values":[["Region","Sales"],["East",50],["West",150],["North",200]]})).unwrap();
    session.execute("range.setValues", json!({"range":"H1","values":[["Sales"],[">160"]]})).unwrap();
    session
}
fn extract(dest: &str) -> Value {
    json!({"range":"A1:B4","criteria":"H1:H2","copyTo":dest})
}
fn get(s: &mut Session, cell: &str) -> Value {
    s.execute("cell.get", json!({"cell":cell})).unwrap()["value"].clone()
}

#[test]
fn a_partial_result_is_not_written_at_the_sheet_edge() {
    let mut s = sales();
    for cell in ["XFD1", "J1048576"] {
        s.execute("cell.set", json!({"cell":cell,"input":"Keep"})).unwrap();
        let before = s.doc().unwrap().undo.len();
        assert!(s.execute("data.advancedFilter", extract(cell)).is_err(), "{cell}");
        assert_eq!(s.doc().unwrap().undo.len(), before);
        assert_eq!(get(&mut s, cell), "Keep");
    }
    let out = s.execute("data.advancedFilter", extract("XFC1048575")).unwrap();
    assert_eq!(out["range"], "XFC1048575:XFD1048576");
    assert_eq!(get(&mut s, "XFD1048576").as_f64(), Some(200.0));
}

#[test]
fn only_the_header_needs_to_fit_if_nothing_matches() {
    let mut s = sales();
    s.execute("cell.set", json!({"cell":"H2","input":">500"})).unwrap();
    let out = s.execute("data.advancedFilter", extract("XFC1048576")).unwrap();
    assert_eq!(out["matched"], 0);
    assert_eq!(out["range"], "XFC1048576:XFD1048576");
    assert_eq!(get(&mut s, "XFD1048576"), "Sales");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(get(&mut s, "XFD1048576"), Value::Null);
    assert!(s.execute("data.advancedFilter", extract("B2")).is_err());
}
