//! A defined name's references carry their sheet: a workbook holding one without is a file Excel
//! cannot open.
#![allow(clippy::unwrap_used)]

use kition_sheet_engine::io::{open_bytes, save_bytes};
use kition_sheet_engine::{DocState, Session};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn refers_to(s: &mut Session, name: &str, refers: &str, scope: Option<&str>) -> Json {
    run(s, "name.define", json!({"name": name, "refersTo": refers, "scope": scope}))["refersTo"].clone()
}

/// As Excel: a reference typed without a sheet names the active sheet, or the sheet that is the
/// name's scope; one that names a sheet, and a name without references, stay as written.
#[test]
fn a_reference_without_a_sheet_takes_one() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.insert", json!({"name": "My Data"}));
    run(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));

    assert_eq!(refers_to(&mut s, "Opts", "=$A$2:$A$4", None), "=Sheet1!$A$2:$A$4");
    assert_eq!(refers_to(&mut s, "Total", "=SUM(A1:$A$3)+$B:$B+$2:$2", None), "=SUM(Sheet1!A1:$A$3)+Sheet1!$B:$B+Sheet1!$2:$2");
    assert_eq!(refers_to(&mut s, "Local", "=$A$1", Some("My Data")), "='My Data'!$A$1");
    assert_eq!(refers_to(&mut s, "Twice", "=LAMBDA(x,x+$A$1)", None), "=LAMBDA(x,x+Sheet1!$A$1)");
    assert_eq!(refers_to(&mut s, "Both", "='My Data'!$A$1+$A$1", None), "='My Data'!$A$1+Sheet1!$A$1");
    assert_eq!(refers_to(&mut s, "Rate", "=0.07", None), "=0.07");

    let names = run(&mut s, "name.manage", json!({}));
    assert!(names.to_string().contains("Sheet1!$A$2:$A$4"), "{names}");

    // The name keeps naming the same cells from another sheet.
    run(&mut s, "cell.set", json!({"cell": "A2", "input": "5"}));
    run(&mut s, "cell.set", json!({"sheet": "My Data", "cell": "B1", "input": "=SUM(Opts)"}));
    let cell = run(&mut s, "cell.get", json!({"sheet": "My Data", "cell": "B1"}));
    assert_eq!(cell["value"], json!(5.0), "{cell}");
}

/// The name of another sheet keeps the quotes that its sheet needs, in the definition, in a cell and
/// in the file.
#[test]
fn a_name_of_a_sheet_that_needs_quotes_keeps_them() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "cell.set", json!({"cell": "A1", "input": "5"}));
    for (sheet, rate) in [("2026", 2), ("My Data", 30), ("It's", 400)] {
        run(&mut s, "sheet.insert", json!({"name": sheet}));
        run(&mut s, "name.define", json!({"name": "Rate", "refersTo": format!("={rate}"), "scope": sheet}));
    }
    run(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));
    let formula = "='2026'!Rate+'My Data'!Rate+'It''s'!Rate";
    assert_eq!(refers_to(&mut s, "Total", &format!("{formula}+$A$1"), None), format!("{formula}+Sheet1!$A$1"));
    run(&mut s, "cell.set", json!({"cell": "B1", "input": formula}));
    run(&mut s, "cell.set", json!({"cell": "B2", "input": "=Total"}));

    let bytes = save_bytes(&s.doc().unwrap().wb, "Book.xlsx").unwrap();
    let (wb, _) = open_bytes("Book.xlsx", &bytes).unwrap();
    let mut reopened = Session::new();
    reopened.add_document(DocState::new(wb, None, "Book.xlsx".into()));
    for s in [&mut s, &mut reopened] {
        // Something else changes, so that the formulas are read and calculated again.
        run(s, "cell.set", json!({"cell": "A1", "input": "6"}));
        let cell = run(s, "cell.get", json!({"cell": "B1"}));
        assert_eq!((&cell["formula"], &cell["value"]), (&json!(formula), &json!(432.0)));
        assert_eq!(run(s, "cell.get", json!({"cell": "B2"}))["value"], json!(438.0));
    }
}
