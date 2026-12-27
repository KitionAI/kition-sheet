//! A code that only looks like a time or a date (`3A`, `1.2.3`) stays the text it is when it is
//! typed, pasted or imported, and in the file. A formula reads such a text as before.
#![allow(clippy::unwrap_used)]

use kition_sheet_engine::Session;
use kition_sheet_engine::core::{CellRef, Value};
use kition_sheet_engine::io::{open_bytes, save_bytes};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn value(s: &Session, at: &str) -> Value {
    s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(at).unwrap())
}

#[test]
fn a_code_stays_text_when_it_is_typed_pasted_and_imported() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "cell.set", json!({"cell": "A1", "input": "3A"}));
    run(&mut s, "edit.paste", json!({"at": "B1", "text": "12P\t1.2.3"}));
    for (at, code) in [("A1", "3A"), ("B1", "12P"), ("C1", "1.2.3")] {
        assert_eq!(value(&s, at), Value::text(code), "{at}");
    }
    let csv = save_bytes(&s.doc().unwrap().wb, "Seats.csv").unwrap();
    assert!(String::from_utf8(csv.clone()).unwrap().contains("3A,12P,1.2.3"));
    let (back, _) = open_bytes("Seats.csv", &csv).unwrap();
    assert_eq!(back.sheet(0).unwrap().value(CellRef::new(0, 0)), Value::text("3A"));
    run(&mut s, "data.fromTextCsv", json!({"text": "Seat,Version\n3A,1.2.3"}));
    assert_eq!((value(&s, "A2"), value(&s, "B2")), (Value::text("3A"), Value::text("1.2.3")));
}

#[test]
fn a_formula_reads_the_number_in_a_text_as_before() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "cell.set", json!({"cell": "A1", "input": "0.125"}));
    for (formula, result) in [("=\"3A\"+1", 1.125), ("=TIMEVALUE(\"3P\")", 0.625), ("=COUNTIF(A1,\"3A\")", 1.0), ("=DATEVALUE(\"10.7.26\")", 46302.0)]
    {
        run(&mut s, "cell.set", json!({"cell": "B1", "input": formula}));
        assert_eq!(value(&s, "B1"), Value::Number(result), "{formula}");
    }
}

/// A rule compares with what the text is in a cell.
#[test]
fn a_rule_that_compares_with_a_code_keeps_it_as_text() {
    let mut s = Session::new();
    s.new_workbook();
    let rule = json!({"kind": "cellValue", "operator": "equal", "value": "3A"});
    run(&mut s, "conditionalFormat.apply", json!({"range": "A1", "rule": rule}));
    let wb = &s.doc().unwrap().wb;
    let kition_sheet_engine::model::CfRule::CellIs { a, .. } = &wb.active().unwrap().cond_formats[0].rule else { panic!("another rule") };
    assert_eq!(a, "\"3A\"");
}
