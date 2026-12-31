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

#[test]
fn a_function_a_formula_names_itself_is_no_total() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute(
        "range.setValues",
        json!({"range":"A1","values":[["=LET(subtotal,LAMBDA(qty,price,qty*price),subtotal(2,5))"],[20],["=LET(part,SUBTOTAL(9,A2),part)"]]}),
    )
    .unwrap();
    assert_eq!(value(&mut s, "A1"), 10.0);
    for (formula, want) in [("SUBTOTAL(109,A1:A3)", 30.0), ("SUBTOTAL(9,A1:A3)", 30.0), ("SUM(A1:A3)", 50.0)] {
        s.execute("cell.set", json!({"cell":"C1","input":format!("={formula}")})).unwrap();
        assert_eq!(value(&mut s, "C1"), want, "{formula}");
    }
}

#[test]
fn a_function_a_formula_may_call_is_a_total() {
    let mut s = Session::new();
    s.new_workbook();
    // The name is a number the first time, so the function is called, and a LAMBDA the second.
    s.execute("range.setValues", json!({"range":"A1","values":[[10],["=LET(part,LAMBDA(subtotal,SUBTOTAL(9,A1)),part(0)+part(LAMBDA(x,y,0)))"]]}))
        .unwrap();
    assert_eq!(value(&mut s, "A2"), 10.0);
    for (formula, want) in [("SUBTOTAL(9,A1:A2)", 10.0), ("SUBTOTAL(109,A1:A2)", 10.0), ("SUM(A1:A2)", 20.0)] {
        s.execute("cell.set", json!({"cell":"C1","input":format!("={formula}")})).unwrap();
        assert_eq!(value(&mut s, "C1"), want, "{formula}");
    }
}
