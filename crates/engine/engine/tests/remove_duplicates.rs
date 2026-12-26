//! Remove Duplicates: the rows left move up whole (formulas, notes, links), and columns that name
//! nothing to compare by are refused before a cell changes.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn at(cell: &str) -> CellRef {
    CellRef::parse(cell).unwrap()
}

fn formula(s: &Session, cell: &str) -> String {
    s.doc().unwrap().wb.active().unwrap().input_text(at(cell))
}

fn value(s: &Session, cell: &str) -> Value {
    s.doc().unwrap().wb.active().unwrap().value(at(cell))
}

fn num(n: f64) -> Value {
    Value::Number(n)
}

/// Quantity, total, running total: 10, 10 (a duplicate), 20 and 30.
fn orders() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let rows =
        json!([["Quantity", "Total", "So far"], [10, "=A2*2", "=B2"], [10, "=A3*2", "=C2+B3"], [20, "=A4*$F$1", "=C3+B4"], [30, "=A5*2", "=C4+B5"]]);
    run(&mut s, "range.setValues", json!({"range": "A1", "values": rows}));
    run(&mut s, "cell.set", json!({"cell": "F1", "input": "3"}));
    s
}

#[test]
fn the_rows_left_keep_their_formulas_on_their_row() {
    let mut s = orders();
    let answer = run(&mut s, "data.removeDuplicates", json!({"range": "A1:C5", "header": true, "columns": ["A"]}));
    assert_eq!(answer, json!({"removed": 1, "remaining": 3}));
    assert_eq!(["B2", "B3", "B4"].map(|c| formula(&s, c)), ["=A2*2", "=A3*$F$1", "=A4*2"]);
    assert_eq!(["A3", "B3", "A4", "B4"].map(|c| value(&s, c)), [20.0, 60.0, 30.0, 60.0].map(num));
    assert_eq!(["C2", "C3", "C4"].map(|c| value(&s, c)), [20.0, 80.0, 140.0].map(num), "the running total runs on");
    assert_eq!(value(&s, "B5"), Value::Empty);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((formula(&s, "B4"), value(&s, "B4")), ("=A4*$F$1".to_owned(), num(60.0)));
}

#[test]
fn notes_and_links_move_with_their_row() {
    let mut s = orders();
    for (row, name) in [(2, "first"), (3, "again"), (5, "last")] {
        run(&mut s, "comment.addNote", json!({"cell": format!("A{row}"), "body": name}));
        run(&mut s, "link.insert", json!({"cell": format!("D{row}"), "target": format!("https://example.com/{name}"), "text": name}));
    }
    // A note beside the range stays where it is.
    run(&mut s, "comment.addNote", json!({"cell": "F5", "body": "aside"}));
    run(&mut s, "data.removeDuplicates", json!({"range": "A1:D5", "header": true, "columns": ["A"]}));
    let sh = s.doc().unwrap().wb.active().unwrap();
    let notes: Vec<(String, &str)> = sh.comments.iter().map(|(c, n)| (c.a1(), n.text.as_str())).collect();
    assert_eq!(notes, [("A2".to_owned(), "first"), ("A4".to_owned(), "last"), ("F5".to_owned(), "aside")]);
    let links: Vec<(String, &str)> = sh.hyperlinks.iter().map(|(c, l)| (c.a1(), l.target.as_str())).collect();
    assert_eq!(links, [("D2".to_owned(), "https://example.com/first"), ("D4".to_owned(), "https://example.com/last")]);
}

#[test]
fn columns_that_name_nothing_are_refused() {
    let before = orders();
    let cells = |s: &Session| {
        let sh = s.doc().unwrap().wb.active().unwrap();
        sh.cells.iter().map(|(c, _)| (c, sh.input_text(c))).collect::<Vec<_>>()
    };
    let kept = cells(&before);
    // No column; no column's letters; a header's name, which reads as the letters of a column with
    // nothing in it; a column past the sheet's last.
    for columns in [json!([]), json!(["A", "Quantity"]), json!(["AGE"]), json!(["A", null]), json!([1.5]), json!([99_999]), json!("A")] {
        let mut s = orders();
        let error = s.execute("data.removeDuplicates", json!({"range": "A1:C5", "header": true, "columns": columns})).unwrap_err().to_string();
        assert!(error.contains("columns"), "{columns}: {error}");
        assert_eq!(cells(&s), kept, "{columns}");
        run(&mut s, "table.insert", json!({"range": "A1:C5", "header": true, "name": "Orders"}));
        assert!(s.execute("table.removeDuplicates", json!({"table": "Orders", "columns": columns})).is_err(), "{columns}: the table's");
        assert_eq!(cells(&s), kept, "{columns}: the table's");
    }
    // By number from the range's first column, and by a column beside the range.
    let mut s = orders();
    assert_eq!(run(&mut s, "data.removeDuplicates", json!({"range": "A1:C5", "header": true, "columns": [0]}))["removed"], json!(1));
    let mut s = orders();
    run(&mut s, "range.setValues", json!({"range": "E2", "values": [["x"], ["y"], ["x"], ["z"]]}));
    assert_eq!(run(&mut s, "data.removeDuplicates", json!({"range": "A1:C5", "header": true, "columns": ["E"]}))["removed"], json!(1));
    assert_eq!(["A2", "A3", "A4"].map(|c| value(&s, c)), [10.0, 10.0, 30.0].map(num));
}

#[test]
fn a_header_with_no_rows_under_it_stays() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [["Quantity", "Total"]]}));
    let answer = run(&mut s, "data.removeDuplicates", json!({"range": "A1:B1", "header": true}));
    assert_eq!((answer, value(&s, "A1")), (json!({"removed": 0, "remaining": 0}), Value::text("Quantity")));
}
