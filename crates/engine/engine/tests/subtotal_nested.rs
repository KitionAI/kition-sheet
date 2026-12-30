use kition_sheet_engine::{DocState, Session, io::save_bytes};
use serde_json::json;

fn value(s: &mut Session, cell: &str) -> f64 {
    s.execute("cell.get", json!({"cell":cell})).unwrap()["value"].as_f64().unwrap()
}

#[test]
fn table_total_skips_the_subtotal_after_edit_and_reopen() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Item","Value"],["A",100],["B",200],["Part","=SUBTOTAL(9,B2:B3)"],["C",50]]}))
        .unwrap();
    s.execute("table.insert", json!({"range":"A1:B5","name":"Sales","header":true})).unwrap();
    s.execute("table.totalRow", json!({"table":"Sales","totalRow":true})).unwrap();
    assert_eq!(value(&mut s, "B6"), 350.0);
    s.execute("cell.set", json!({"cell":"B2","input":"125"})).unwrap();
    assert_eq!(value(&mut s, "B6"), 375.0);
    let bytes = save_bytes(&s.doc().unwrap().wb, "sales.xlsx").unwrap();
    let mut r = Session::new();
    r.add_document(DocState::of_file("sales.xlsx", &bytes, "Sales".into()).unwrap());
    r.execute("formula.calculateNow", json!({})).unwrap();
    assert_eq!(value(&mut r, "B6"), 375.0);
}

#[test]
fn nested_calls_and_quoted_text_are_different() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[[100],["=IF(1=1,200,\"SUBTOTAL(\")"],["=SUBTOTAL(109,A1:A2)"],[50]]})).unwrap();
    for (formula, want) in [
        ("SUBTOTAL(9,A1:A4)", 350.0),
        ("SUBTOTAL(109,A1:A4)", 350.0),
        ("SUBTOTAL(102,A1:A4)", 3.0),
        ("AGGREGATE(9,0,A1:A4)", 350.0),
        ("AGGREGATE(9,5,A1:A4)", 650.0),
    ] {
        s.execute("cell.set", json!({"cell":"C1","input":format!("={formula}")})).unwrap();
        assert_eq!(value(&mut s, "C1"), want, "{formula}");
    }
}
