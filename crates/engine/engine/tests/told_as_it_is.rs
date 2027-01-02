//! What a list or a count says of the workbook is so: Trace Precedents and Dependents follow names, tables, INDIRECT and
//! OFFSET, Circle Invalid Data tells the cells it did not get to, a blank cell with a format is no data, and a sheet is
//! called by the usual name only when it is.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_sheet_engine::Session;
use serde_json::{Value, json};

fn run(session: &mut Session, command: &str, params: Value) -> Value {
    session.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn book() -> Session {
    let mut session = Session::new();
    session.new_workbook();
    session
}

/// The cells traced from `cell`, as `Sheet!A1`, in order.
fn traced(session: &mut Session, command: &str, cell: &str) -> Vec<String> {
    let found = run(session, command, json!({ "cell": cell }));
    let place = |item: &Value| format!("{}!{}", item["sheet"].as_str().unwrap(), item.get("range").unwrap_or(&item["cell"]).as_str().unwrap());
    let mut places: Vec<String> = found.as_array().unwrap().iter().map(place).collect();
    places.sort();
    places
}

#[test]
fn tracing_follows_names_tables_indirect_and_offset() {
    let mut s = book();
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": [["Region", "Count"], ["North", 4], ["South", 6], ["West", 5]] }));
    run(&mut s, "table.insert", json!({ "range": "A1:B4", "name": "Sales", "header": true }));
    run(&mut s, "name.define", json!({ "name": "Counts", "refersTo": "=Sheet1!$B$2:$B$4" }));
    run(&mut s, "name.define", json!({ "name": "Same", "refersTo": "=Counts" }));
    // Two names that name each other.
    run(&mut s, "name.define", json!({ "name": "Round", "refersTo": "=Sheet1!$A$9+Trip" }));
    run(&mut s, "name.define", json!({ "name": "Trip", "refersTo": "=Round" }));
    for (cell, formula, reads) in [
        ("D1", "=SUM(Counts)", vec!["Sheet1!B2:B4"]),
        ("D2", "=A9+SUM(Same)", vec!["Sheet1!A9", "Sheet1!B2:B4"]),
        ("D3", "=SUM(Sales[Count])", vec!["Sheet1!B2:B4"]),
        ("D4", "=ROWS(Sales)", vec!["Sheet1!A2:B4"]),
        ("D5", "=INDIRECT(\"B\"&3)", vec!["Sheet1!B3"]),
        ("D6", "=OFFSET(A1,2,1)", vec!["Sheet1!A1", "Sheet1!B3"]),
        ("D7", "=Round", vec!["Sheet1!A9"]),
        ("D8", "=1+2", vec![]),
    ] {
        run(&mut s, "cell.set", json!({ "cell": cell, "input": formula }));
        assert_eq!(traced(&mut s, "formula.tracePrecedents", cell), reads, "{formula}");
    }
    assert_eq!(traced(&mut s, "formula.traceDependents", "B3"), ["D1", "D2", "D3", "D4", "D5", "D6"].map(|cell| format!("Sheet1!{cell}")));
    assert_eq!(traced(&mut s, "formula.traceDependents", "A9"), ["Sheet1!D2", "Sheet1!D7"]);
    assert_eq!(traced(&mut s, "formula.traceDependents", "B2"), ["D1", "D2", "D3", "D4"].map(|cell| format!("Sheet1!{cell}")));
    assert_eq!(traced(&mut s, "formula.traceDependents", "F9"), [""; 0]);

    // A name of a sheet is that sheet's own.
    run(&mut s, "sheet.insert", json!({ "name": "Other" }));
    run(&mut s, "name.define", json!({ "name": "Counts", "scope": "Other", "refersTo": "=Other!$C$1" }));
    run(&mut s, "cell.set", json!({ "cell": "A1", "input": "=SUM(Counts)" }));
    run(&mut s, "cell.set", json!({ "cell": "A2", "input": "=SUM(Sheet1!Counts)" }));
    assert_eq!(traced(&mut s, "formula.tracePrecedents", "A1"), ["Other!C1"]);
    assert_eq!(traced(&mut s, "formula.tracePrecedents", "A2"), ["Sheet1!B2:B4"]);
}

#[test]
fn the_cells_of_a_large_range_that_were_not_checked_are_counted() {
    let mut s = book();
    let values: Vec<[u32; 1]> = (0..100_005).map(|_| [3]).collect();
    run(&mut s, "range.setValues", json!({ "range": "A2", "values": values }));
    run(&mut s, "cell.set", json!({ "cell": "A9", "input": "30" }));
    run(&mut s, "data.validation", json!({ "range": "A1:A200000", "kind": "whole", "operator": "between", "value": "1", "secondValue": "10" }));
    assert_eq!(run(&mut s, "data.circleInvalid", json!({})), json!({ "invalid": ["A9"], "unchecked": 5 }));
    run(&mut s, "sheet.insert", json!({}));
    assert_eq!(run(&mut s, "data.circleInvalid", json!({})), json!({ "invalid": [] }), "all of it was checked");
}

#[test]
fn a_blank_cell_with_a_format_is_no_data() {
    let mut s = book();
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": [["Pens", 4]] }));
    run(&mut s, "format.bold", json!({ "range": "C1:D9" }));
    let counts = run(&mut s, "workbook.statistics", json!({}));
    assert_eq!((&counts["sheet"]["cellsWithData"], &counts["workbook"]["cellsWithData"]), (&json!(2), &json!(2)));
}

#[test]
fn only_the_usual_name_of_a_sheet_is_told() {
    let mut s = book();
    for name in ["Sheet metal", "Sheets", "Sheet"] {
        run(&mut s, "sheet.insert", json!({ "name": name }));
    }
    let issues = run(&mut s, "accessibility.check", json!({}));
    let sheets: Vec<&str> = issues.as_array().unwrap().iter().map(|issue| issue["sheet"].as_str().unwrap()).collect();
    assert_eq!(sheets, ["Sheet1"]);
}

#[test]
fn a_name_of_another_sheet_is_gone_to_by_its_sheet_and_name() {
    let mut s = book();
    run(&mut s, "sheet.insert", json!({ "name": "East 2" }));
    run(&mut s, "name.define", json!({ "name": "Rates", "scope": "East 2", "refersTo": "='East 2'!$C$3:$C$5" }));
    run(&mut s, "name.define", json!({ "name": "Rates", "refersTo": "=Sheet1!$A$1" }));
    run(&mut s, "sheet.activate", json!({ "sheet": "Sheet1" }));
    assert!(s.execute("edit.goTo", json!({ "reference": "West!Rates" })).is_err(), "there is no such sheet");
    let gone = run(&mut s, "edit.goTo", json!({ "reference": "'East 2'!Rates" }));
    assert_eq!((gone, s.doc().unwrap().wb.active_sheet), (json!({ "selection": "C3:C5", "active": "C3" }), 1));
}

#[test]
fn error_checking_counts_the_errors_it_does_not_list() {
    let mut s = book();
    run(&mut s, "range.setValues", json!({ "range": "A1:A10003", "values": vec![["=NA()"]; 10_003] }));
    run(&mut s, "sheet.insert", json!({ "name": "Other" }));
    run(&mut s, "range.setValues", json!({ "range": "B2", "values": [["=1/0", "=2"]] }));
    let found = run(&mut s, "formula.errorChecking", json!({}));
    assert_eq!((found["errors"].as_array().unwrap().len(), &found["unlisted"]), (10_000, &json!(4)));

    // All of them listed, there is nothing else to count.
    run(&mut s, "sheet.activate", json!({ "sheet": "Sheet1" }));
    run(&mut s, "edit.clearAll", json!({ "range": "A1:A10003" }));
    let found = run(&mut s, "formula.errorChecking", json!({}));
    assert_eq!(found, json!({ "errors": [{ "sheet": "Other", "cell": "B2", "error": "#DIV/0!", "formula": "=1/0" }], "circular": [] }));
}
