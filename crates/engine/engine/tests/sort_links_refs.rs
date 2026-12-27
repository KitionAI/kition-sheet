//! A sort takes each cell's link with the cell, and a formula it moves keeps its references that
//! name a sheet.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn set(s: &mut Session, sheet: &str, cell: &str, input: &str) {
    run(s, "cell.set", json!({"sheet": sheet, "cell": cell, "input": input}));
}

fn link(s: &mut Session, cell: &str, target: &str) {
    run(s, "link.insert", json!({"cell": cell, "target": target}));
}

/// The sheet's links as (cell, target).
fn links(s: &Session) -> Vec<(String, String)> {
    s.doc().unwrap().wb.active().unwrap().hyperlinks.iter().map(|(c, v)| (c.a1(), v.target.clone())).collect()
}

fn pairs(of: &[(&str, &str)]) -> Vec<(String, String)> {
    of.iter().map(|(c, t)| (c.to_string(), t.to_string())).collect()
}

fn formula(s: &Session, a: &str) -> String {
    let sh = s.doc().unwrap().wb.active().unwrap();
    sh.cell(CellRef::parse(a).unwrap()).and_then(|c| c.formula.as_ref()).map(|f| f.text.clone()).unwrap_or_default()
}

fn value(s: &Session, a: &str) -> Value {
    s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(a).unwrap())
}

fn workbook() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.insert", json!({"name": "Other"}));
    run(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));
    for r in 1..=4 {
        set(&mut s, "Other", &format!("A{r}"), &(r * 100).to_string());
    }
    s
}

/// Rows 2 to 4 hold keys 3, 1, 2: sorted ascending they become the rows 4, 2 and 3.
fn rows() -> Session {
    let mut s = workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [["Key", "Value"], [3, 30], [1, 10], [2, 20]]}));
    for r in 2..=4 {
        set(&mut s, "Sheet1", &format!("C{r}"), &format!("=B{r}+Other!A{r}"));
        set(&mut s, "Sheet1", &format!("D{r}"), &format!("=Sheet1!B{r}+B{r}"));
    }
    s
}

fn sort_rows(s: &mut Session) {
    run(s, "data.sort", json!({"range": "A1:D4", "header": true, "keys": [{"column": "A"}]}));
}

#[test]
fn links_go_with_their_rows() {
    let mut s = rows();
    link(&mut s, "B2", "https://example.com/3");
    link(&mut s, "A4", "#Sheet1!B2");
    // Beside the sorted range: it stays.
    link(&mut s, "F2", "https://example.com/beside");
    let before = links(&s);

    sort_rows(&mut s);
    assert_eq!(links(&s), pairs(&[("F2", "https://example.com/beside"), ("A3", "#Sheet1!B2"), ("B4", "https://example.com/3")]));

    run(&mut s, "edit.undo", json!({}));
    assert_eq!(links(&s), before);
}

/// As Excel: a moved formula still reads the cells of the sheets it names.
#[test]
fn a_moved_formula_keeps_its_references_that_name_a_sheet() {
    let mut s = rows();
    sort_rows(&mut s);
    assert_eq!(["C2", "C3", "C4"].map(|a| formula(&s, a)), ["B2+Other!A3", "B3+Other!A4", "B4+Other!A2"]);
    assert_eq!(["D2", "D3", "D4"].map(|a| formula(&s, a)), ["Sheet1!B3+B2", "Sheet1!B4+B3", "Sheet1!B2+B4"]);
    assert_eq!(["C2", "C3", "C4"].map(|a| value(&s, a)), [310.0, 420.0, 230.0].map(Value::Number));
}

#[test]
fn links_go_with_their_columns() {
    let mut s = workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [[3, 1, 2]]}));
    for c in ["A", "B", "C"] {
        set(&mut s, "Sheet1", &format!("{c}2"), &format!("={c}1+Other!{c}1"));
    }
    link(&mut s, "A1", "https://example.com/3");

    run(&mut s, "data.sort", json!({"range": "A1:C2", "orientation": "columns", "header": false, "keys": [{"row": 1}]}));

    assert_eq!(links(&s), pairs(&[("C1", "https://example.com/3")]));
    assert_eq!(["A2", "B2", "C2"].map(|a| formula(&s, a)), ["A1+Other!B1", "B1+Other!C1", "C1+Other!A1"]);
}
