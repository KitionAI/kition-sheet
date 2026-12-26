//! Remove Duplicates: the rows left move up whole (formulas, array formulas, notes, links) and their
//! references follow the cells that moved, no others; columns that name nothing to compare by, and
//! rows that hold parts of one array formula, are refused before a cell changes.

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
fn only_references_to_the_rows_that_move_follow_them() {
    // Row 5 (30) goes to row 4: its own cells, the rows left above it and the rows under the header
    // follow; what lies outside the rows, on another sheet, or beside the range does not.
    for (formula, moved) in [
        ("=VLOOKUP(A5,Prices!A1:B100,2,0)", "=VLOOKUP(A4,Prices!A1:B100,2,0)"),
        ("=A5*F1", "=A4*F1"),
        ("=A5*G5", "=A4*G5"),
        ("=A5-A4", "=A4-A3"),
        ("=A5/SUM(A2:A5)", "=A4/SUM(A2:A4)"),
        ("=SUM(A1:A5)", "=SUM(A1:A4)"),
        ("=SUM(A3:A5)", "=SUM(A3:A4)"),
        ("=SUM(A3:C3)", "=SUM(A2:C2)"),
        ("=SUM(A2:A100)", "=SUM(A2:A100)"),
        ("=Sheet1!A5+$A$4+A$5", "=Sheet1!A4+$A$4+A$5"),
        ("=SUM(A:A)+SUM(9:9)", "=SUM(A:A)+SUM(9:9)"),
    ] {
        let mut s = orders();
        run(&mut s, "sheet.insert", json!({"name": "Prices"}));
        run(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));
        run(&mut s, "cell.set", json!({"cell": "B5", "input": formula}));
        run(&mut s, "data.removeDuplicates", json!({"range": "A1:C5", "header": true, "columns": ["A"]}));
        assert_eq!(self::formula(&s, "B4"), moved, "{formula}");
    }
}

/// The cells the array formula in `cell` fills.
fn array(s: &mut Session, cell: &str) -> Json {
    run(s, "cell.get", json!({"cell": cell}))["array"].clone()
}

#[test]
fn an_array_formula_goes_whole_with_its_row() {
    let mut s = orders();
    run(&mut s, "range.setValues", json!({"range": "B5", "values": [[{"formula": "=42", "array": "B5:C5"}]]}));
    run(&mut s, "data.removeDuplicates", json!({"range": "A1:C5", "header": true, "columns": ["A"]}));
    assert_eq!(array(&mut s, "B4"), json!("B4:C4"));
    assert_eq!(["B4", "C4", "B5", "C5"].map(|c| value(&s, c)), [num(42.0), num(42.0), Value::Empty, Value::Empty]);
    // Saved and opened again, the same cells.
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().wb, "a.xlsx").unwrap();
    let (wb, _) = kition_sheet_engine::io::open_bytes("a.xlsx", &bytes).unwrap();
    let of = |cell: &str| wb.active().unwrap().cell(at(cell)).and_then(|c| c.formula.as_ref()).and_then(|f| f.array).map(|a| a.a1());
    assert_eq!((of("B4"), of("B5")), (Some("B4:C4".to_owned()), None));

    // One over rows that all move alike.
    let mut s = orders();
    run(&mut s, "range.setValues", json!({"range": "B4", "values": [[{"formula": "=A4:A5*2", "array": "B4:B5"}]]}));
    run(&mut s, "data.removeDuplicates", json!({"range": "A1:C5", "header": true, "columns": ["A"]}));
    assert_eq!((array(&mut s, "B3"), formula(&s, "B3")), (json!("B3:B4"), "=A3:A4*2".to_owned()));
    assert_eq!(["B3", "B4"].map(|c| value(&s, c)), [40.0, 60.0].map(num));
}

#[test]
fn an_array_formula_is_not_split() {
    // Over a row that goes, over rows that part, and past the range beside a row that moves.
    for (cell, over, params) in [
        ("B2", "B2:B3", json!({"range": "A1:C5", "header": true, "columns": ["A"]})),
        ("B2", "B2:B5", json!({"range": "A1:C5", "header": true, "columns": ["A"]})),
        ("C5", "C5:D5", json!({"range": "A1:C5", "header": true, "columns": ["A"]})),
    ] {
        let mut s = orders();
        run(&mut s, "range.setValues", json!({"range": cell, "values": [[{"formula": "=7", "array": over}]]}));
        let steps = s.doc().unwrap().undo.len();
        let error = s.execute("data.removeDuplicates", params).unwrap_err().to_string();
        assert!(error.contains("part of an array"), "{over}: {error}");
        assert_eq!((value(&s, "A3"), value(&s, "A5"), array(&mut s, cell)), (num(10.0), num(30.0), json!(over)));
        assert_eq!(s.doc().unwrap().undo.len(), steps, "{over}");
    }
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
