//! Subtotals and the outline's groups say what they did: a column that is not one of the range, or
//! the group's own, is refused before a row is inserted, as is a range without data, and lines in no
//! group have no detail to hide or show.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn book() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let rows = json!([["Region", "Q1", "Q2"], ["North", 1, 10], ["North", 2, 20], ["South", 3, 30]]);
    s.execute("range.setValues", json!({"range": "B1:D4", "values": rows})).unwrap();
    s
}

fn refused(s: &mut Session, command: &str, params: Json, says: &[&str]) {
    let before = (s.doc().unwrap().wb.clone(), s.doc().unwrap().revision, s.doc().unwrap().undo.len());
    let error = s.execute(command, params.clone()).err().unwrap_or_else(|| panic!("{command} {params} was taken")).to_string();
    for words in says {
        assert!(error.contains(words), "{command} {params}: `{error}` does not say `{words}`");
    }
    let d = s.doc().unwrap();
    assert!((&d.wb, d.revision, d.undo.len()) == (&before.0, before.1, before.2), "{command} {params} made an edit");
}

fn input(s: &mut Session, cell: &str) -> Json {
    s.execute("cell.get", json!({"cell": cell})).unwrap()["input"].clone()
}

#[test]
fn a_subtotal_checks_every_column_before_it_inserts_a_row() {
    let mut s = book();
    for group in [json!("Z"), json!("A"), json!("B0"), json!("Region"), json!(3), json!(4_294_967_296_u64), json!(true), json!(["B"])] {
        refused(&mut s, "data.subtotal", json!({"range": "B1:D4", "groupBy": group, "columns": ["C"]}), &["`groupBy`", "B1:D4", "such as \"B\""]);
    }
    for columns in [json!(["Z"]), json!(["C", "A0"]), json!(["C", "E"]), json!([4_294_967_297_u64]), json!([null]), json!([]), json!("C"), json!({})]
    {
        refused(&mut s, "data.subtotal", json!({"range": "B1:D4", "groupBy": "B", "columns": columns}), &["`columns`", "B1:D4", "such as [\"D\"]"]);
    }
    // Its total would take the place of the group's name.
    refused(&mut s, "data.subtotal", json!({"range": "B1:D4", "groupBy": "C", "columns": ["D", "C"]}), &["`columns`", "column C", "`groupBy`"]);
    refused(&mut s, "data.subtotal", json!({"range": "B1:D4", "groupBy": "D"}), &["`columns`", "column D", "`groupBy`"]);
    refused(&mut s, "data.subtotal", json!({"range": "B1:B4"}), &["`columns`", "column B", "`groupBy`"]);

    assert_eq!(s.execute("data.subtotal", json!({"range": "B1:D4", "groupBy": "B", "columns": ["C", "D"]})).unwrap(), json!({"groups": 2}));
    assert_eq!(["B4", "C4", "D4"].map(|cell| input(&mut s, cell)), [json!("North Total"), json!("=SUBTOTAL(9,C2:C3)"), json!("=SUBTOTAL(9,D2:D3)")]);
    // Left out, the group is the first column and the total the last.
    let mut s = book();
    assert_eq!(s.execute("data.subtotal", json!({"range": "B1:D4"})).unwrap(), json!({"groups": 2}));
    assert_eq!(["B4", "C4", "D4"].map(|cell| input(&mut s, cell)), [json!("North Total"), json!(""), json!("=SUBTOTAL(9,D2:D3)")]);
}

#[test]
fn a_subtotal_without_a_header_counts_the_first_row() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "B2:C4", "values": [["North", 1], ["North", 2], ["South", 3]]})).unwrap();
    refused(&mut s, "data.subtotal", json!({"range": "B2:C4", "header": "no"}), &["`header` is true or false"]);
    assert_eq!(s.execute("data.subtotal", json!({"range": "B2:C4", "header": false})).unwrap(), json!({"groups": 2}));
    let cells = |s: &mut Session| ["B4", "C4", "B6", "C6", "B7", "C7"].map(|cell| input(s, cell));
    let totals = ["North Total", "=SUBTOTAL(9,C2:C3)", "South Total", "=SUBTOTAL(9,C5)", "Grand Total", "=SUBTOTAL(9,C2:C6)"];
    assert_eq!(cells(&mut s), totals.map(|text| json!(text)));
    // One row is data enough.
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1:B1", "values": [["North", 0]]})).unwrap();
    assert_eq!(s.execute("data.subtotal", json!({"range": "A1:B1", "header": false})).unwrap(), json!({"groups": 1}));
    assert_eq!(["A2", "A3", "B3"].map(|cell| input(&mut s, cell)), ["North Total", "Grand Total", "=SUBTOTAL(9,B1:B2)"].map(|text| json!(text)));
}

#[test]
fn a_subtotal_where_no_data_is_says_which_cells_are_empty() {
    let mut s = book();
    s.execute("sheet.insert", json!({"name": "My notes"})).unwrap();
    let nothing = "nothing to subtotal";
    // The data is on the other sheet.
    refused(
        &mut s,
        "data.subtotal",
        json!({"range": "B1:D4", "groupBy": "B", "columns": ["C"]}),
        &["data.subtotal", nothing, "'My notes'!B2:D4 is empty"],
    );
    refused(&mut s, "data.subtotal", json!({"range": "B1:D4", "header": false}), &[nothing, "'My notes'!B1:D4 is empty"]);
    refused(&mut s, "data.subtotal", json!({}), &[nothing, "'My notes'!A1 is empty"]);
    // A header alone, and one with empty rows under it, which a format does not fill.
    refused(&mut s, "data.subtotal", json!({"range": "Sheet1!B1:D1"}), &[nothing, "Sheet1!B1:D1 is a header"]);
    s.execute("range.setValues", json!({"range": "B1:D1", "values": [["Region", "Q1", "Q2"]]})).unwrap();
    s.execute("format.set", json!({"range": "B2:D4", "style": {"font": {"bold": true}}})).unwrap();
    refused(&mut s, "data.subtotal", json!({"range": "B1:D4"}), &[nothing, "'My notes'!B2:D4 is empty"]);
}

#[test]
fn lines_in_no_group_have_no_detail() {
    let mut s = book();
    for command in ["data.hideDetail", "data.showDetail"] {
        refused(&mut s, command, json!({"rows": "2:3"}), &[command, "rows 2:3", "`Sheet1`", "data.group"]);
        refused(&mut s, command, json!({"rows": "7"}), &["rows 7:7"]);
        refused(&mut s, command, json!({"cols": "B:C"}), &["columns B:C", "data.group"]);
        refused(&mut s, command, json!({}), &["rows 1:1"]);
    }
    // Rows in a group are no group of columns.
    s.execute("data.group", json!({"rows": "3:4"})).unwrap();
    refused(&mut s, "data.hideDetail", json!({"cols": "B:C"}), &["columns B:C"]);
    // Of the lines named, those in the group alone, all of it.
    s.execute("row.setHeight", json!({"rows": "2:2", "height": 30})).unwrap();
    s.execute("row.setHeight", json!({"rows": "6:6", "height": 30})).unwrap();
    let hidden = |s: &Session| (0..8).filter(|row| s.doc().unwrap().wb.active().unwrap().is_row_hidden(*row)).map(|row| row + 1).collect::<Vec<_>>();
    for rows in ["2:6", "1:3", "4"] {
        s.execute("data.hideDetail", json!({"rows": rows})).unwrap();
        assert_eq!(hidden(&s), [3, 4], "{rows}");
        s.execute("data.showDetail", json!({"rows": rows})).unwrap();
        assert_eq!(hidden(&s), Vec::<u32>::new(), "{rows}");
    }
    // A row a person hid outside the group stays hidden.
    s.execute("row.hide", json!({"rows": "6"})).unwrap();
    s.execute("data.showDetail", json!({"rows": "2:6"})).unwrap();
    assert_eq!(hidden(&s), [6]);
}
