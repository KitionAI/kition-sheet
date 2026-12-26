//! What a workbook makes from a table follows the table: its formulas, the names, rules and
//! PivotTables that use it, when it is renamed, and its PivotTables when it becomes a range. A
//! pivot whose source is lost would leave the file at the next save.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::{Session, io};
use kition_sheet_model::Workbook;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// The table `Sales` on `Data!A1:B4`, and its pivot on `Report`.
fn sales() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.rename", json!({"name": "Data"}));
    let rows = json!([["Region", "Amount"], ["North", 1], ["South", 2], ["North", 3]]);
    run(&mut s, "range.setValues", json!({"range": "A1", "values": rows}));
    run(&mut s, "table.insert", json!({"range": "A1:B4", "header": true, "name": "Sales"}));
    run(&mut s, "sheet.insert", json!({"name": "Report"}));
    run(&mut s, "pivot.insert", json!({"source": "Sales", "destination": "Report!A3", "rows": ["Region"], "values": ["Amount"]}));
    run(&mut s, "sheet.activate", json!({"sheet": "Data"}));
    s
}

/// The workbook saved as .xlsx and opened again.
fn reopened(s: &Session) -> Workbook {
    let bytes = io::save_bytes(&s.doc().unwrap().wb, "Book.xlsx").unwrap();
    io::open_bytes("Book.xlsx", &bytes).unwrap().0
}

fn pivot_source(wb: &Workbook) -> Option<String> {
    wb.sheets.iter().find_map(|sh| sh.pivots.first()).map(|p| p.source.clone())
}

/// The pivot is there, and follows a change of its data.
fn still_refreshes(mut s: Session) {
    run(&mut s, "cell.set", json!({"sheet": "Data", "cell": "B2", "input": "10"}));
    run(&mut s, "sheet.activate", json!({"sheet": "Report"}));
    let pivot = s.doc().unwrap().wb.active().unwrap().pivots[0].id;
    run(&mut s, "pivot.refresh", json!({"pivot": pivot}));
    assert_eq!(s.doc().unwrap().wb.active().unwrap().value(CellRef::parse("B4").unwrap()), Value::Number(13.0));
}

#[test]
fn a_renamed_table_keeps_its_pivots() {
    let mut s = sales();
    run(&mut s, "table.rename", json!({"table": "Sales", "name": "Sales2026"}));
    assert_eq!(pivot_source(&s.doc().unwrap().wb).as_deref(), Some("Sales2026"));
    assert_eq!(pivot_source(&reopened(&s)).as_deref(), Some("Sales2026"));
    still_refreshes(s);
}

#[test]
fn a_table_made_a_range_keeps_its_pivots() {
    let mut s = sales();
    run(&mut s, "table.convertToRange", json!({"table": "Sales"}));
    assert_eq!(pivot_source(&reopened(&s)).as_deref(), Some("Data!$A$1:$B$4"));
    still_refreshes(s);
}

#[test]
fn a_value_of_a_formulas_own_does_not_follow_the_table() {
    let mut s = sales();
    run(&mut s, "cell.set", json!({"cell": "D1", "input": "=LET(sales,2,LET(total,3,sales+total))"}));
    run(&mut s, "cell.set", json!({"cell": "E1", "input": "=LET(orders,1,ROWS(Sales)+orders)"}));
    run(&mut s, "table.rename", json!({"table": "Sales", "name": "Total"}));
    let cell = |s: &Session, at: &str| {
        let wb = &s.doc().unwrap().wb;
        let cell = wb.sheet(wb.sheet_index("Data").unwrap()).unwrap().cell(CellRef::parse(at).unwrap()).unwrap().clone();
        (cell.formula.unwrap().text.clone(), cell.value)
    };
    assert_eq!(cell(&s, "D1"), ("LET(sales,2,LET(total,3,sales+total))".to_owned(), Value::Number(5.0)));
    assert_eq!(cell(&s, "E1"), ("LET(orders,1,ROWS(Total)+orders)".to_owned(), Value::Number(4.0)));
    // There the table would be the formula's own value.
    let refused = s.execute("table.rename", json!({"table": "Total", "name": "Orders"})).unwrap_err().to_string();
    assert!(refused.contains("Orders"), "{refused}");
    assert_eq!(cell(&s, "E1").0, "LET(orders,1,ROWS(Total)+orders)");
    assert!(s.doc().unwrap().wb.table("Total").is_some());
}

#[test]
fn everything_that_names_a_table_follows_its_new_name() {
    let mut s = sales();
    run(&mut s, "name.define", json!({"name": "Total", "refersTo": "=SUM(Sales[Amount])"}));
    run(&mut s, "cell.set", json!({"cell": "D1", "input": "=SUM(sales[Amount])"}));
    run(&mut s, "cell.set", json!({"cell": "E1", "input": "=Total"}));
    run(&mut s, "select.set", json!({"range": "F1"}));
    run(&mut s, "cell.set", json!({"input": "=Sales[Amount]*2", "array": true}));
    run(&mut s, "data.validation", json!({"range": "H1", "kind": "custom", "value": "=SUM(Sales[Amount])<100"}));
    run(&mut s, "table.rename", json!({"table": "Sales", "name": "Orders"}));
    let wb = &s.doc().unwrap().wb;
    let sh = wb.sheet(wb.sheet_index("Data").unwrap()).unwrap();
    let cell = |at: &str| sh.cell(CellRef::parse(at).unwrap()).unwrap();
    assert_eq!(["D1", "E1"].map(|at| cell(at).value.clone()), [Value::Number(6.0), Value::Number(6.0)]);
    assert_eq!(cell("D1").formula.as_ref().unwrap().text, "SUM(Orders[Amount])");
    assert!(cell("F1").formula.as_ref().unwrap().array.is_some(), "still an array formula");
    assert!(wb.names.iter().any(|n| n.name == "Total" && n.formula.contains("Orders[Amount]")), "{:?}", wb.names);
    assert!(sh.validations[0].f1.contains("Orders[Amount]"), "{:?}", sh.validations);
}
