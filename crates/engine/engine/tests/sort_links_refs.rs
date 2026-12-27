//! A sort takes each cell's link with the cell. A formula it moves keeps its references that name
//! another sheet, and one that names the sorted sheet follows its line. A filter then shows the rows
//! by the values the sorted cells have.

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

/// A moved formula still reads the cells of the other sheets it names, and those of its own row,
/// also when it names the sorted sheet.
#[test]
fn a_moved_formula_keeps_the_references_to_other_sheets_and_reads_its_own_row() {
    let mut s = rows();
    sort_rows(&mut s);
    assert_eq!(["C2", "C3", "C4"].map(|a| formula(&s, a)), ["B2+Other!A3", "B3+Other!A4", "B4+Other!A2"]);
    assert_eq!(["D2", "D3", "D4"].map(|a| formula(&s, a)), ["Sheet1!B2+B2", "Sheet1!B3+B3", "Sheet1!B4+B4"]);
    assert_eq!(["C2", "C3", "C4"].map(|a| value(&s, a)), [310.0, 420.0, 230.0].map(Value::Number));
    assert_eq!(["D2", "D3", "D4"].map(|a| value(&s, a)), [20.0, 40.0, 60.0].map(Value::Number));
}

/// Only a relative reference to cells of one sorted row follows that row.
#[test]
fn an_absolute_reference_a_total_and_one_beside_the_rows_stay() {
    let mut s = rows();
    set(&mut s, "Sheet1", "D2", "=Sheet1!$B$2");
    set(&mut s, "Sheet1", "D3", "=SUM(Sheet1!B2:B4)");
    set(&mut s, "Sheet1", "D4", "=Sheet1!H4+SUM(Sheet1!A4:B4)");
    sort_rows(&mut s);
    assert_eq!(["D2", "D3", "D4"].map(|a| formula(&s, a)), ["SUM(Sheet1!B2:B4)", "Sheet1!H4+SUM(Sheet1!A3:B3)", "Sheet1!$B$2"]);
}

/// The running total of a row is another number once the rows are sorted: the filter shows the rows
/// by the new one.
#[test]
fn a_filter_shows_the_rows_by_the_values_after_the_sort() {
    let mut s = workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [["Key", "Total"], [3, null], [1, null], [2, null]]}));
    for r in 2..=4 {
        set(&mut s, "Sheet1", &format!("B{r}"), &format!("=SUM(A$2:A{r})"));
    }
    run(&mut s, "data.filter", json!({"range": "A1:B4"}));
    run(&mut s, "data.filterBy", json!({"column": "B", "values": ["3", "6"]}));
    let shown = |s: &Session| {
        let sh = s.doc().unwrap().wb.active().unwrap();
        [2, 3, 4].map(|r| (value(s, &format!("B{r}")), !sh.rows.get(&(r - 1)).is_some_and(|row| row.hidden)))
    };
    let totals = |of: [(f64, bool); 3]| of.map(|(total, shown)| (Value::Number(total), shown));
    let before = shown(&s);
    assert_eq!(before, totals([(3.0, true), (4.0, false), (6.0, true)]));

    run(&mut s, "data.sort", json!({"range": "A1:B4", "header": true, "keys": [{"column": "A"}]}));
    assert_eq!(shown(&s), totals([(1.0, false), (3.0, true), (6.0, true)]));

    run(&mut s, "edit.undo", json!({}));
    assert_eq!(shown(&s), before);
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

#[test]
fn a_reference_that_names_the_sorted_sheet_follows_its_column() {
    let mut s = workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [[3, 1, 2]]}));
    set(&mut s, "Sheet1", "A2", "=Sheet1!A1");
    run(&mut s, "data.sort", json!({"range": "A1:C2", "orientation": "columns", "header": false, "keys": [{"row": 1}]}));
    assert_eq!((formula(&s, "C2"), value(&s, "C2")), ("Sheet1!C1".to_string(), Value::Number(3.0)));
}
