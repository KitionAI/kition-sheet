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
    // A column is named by its letter, also one whose number is in the range.
    for group in [json!(0), json!(1), json!(2)] {
        refused(
            &mut s,
            "data.subtotal",
            json!({"range": "B1:D4", "groupBy": group, "columns": ["C"]}),
            &["`groupBy`", "by its letter, such as \"B\""],
        );
    }
    for columns in [json!([1]), json!([2]), json!(["C", 2])] {
        refused(
            &mut s,
            "data.subtotal",
            json!({"range": "B1:D4", "groupBy": "B", "columns": columns}),
            &["`columns`", "by their letters, such as [\"D\"]"],
        );
    }
    refused(&mut s, "data.subtotal", json!({"range": "B1:D4", "groupBy": 0, "columns": [1]}), &["`groupBy`"]);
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

#[test]
fn a_subtotal_inserts_all_its_rows_or_none() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1:B1", "values": [["North", 7]]})).unwrap();
    s.execute("cell.set", json!({"cell": "Z1048575", "input": "near the end"})).unwrap();
    let totals = json!({"range": "A1:B1", "header": false});
    // The group's total and the grand total take a row each, and there is one.
    refused(&mut s, "data.subtotal", totals.clone(), &["2 more rows", "`Sheet1`", "room for 1", "row 1048575"]);
    // One row higher, both have a place.
    s.execute("row.delete", json!({"rows": "1048574"})).unwrap();
    assert_eq!(s.execute("data.subtotal", totals).unwrap(), json!({"groups": 1}));
    assert_eq!([input(&mut s, "A3"), input(&mut s, "Z1048576")], [json!("Grand Total"), json!("near the end")]);

    // Whatever else refuses it: on a protected sheet rows go in, and no text in them.
    let mut s = book();
    s.execute("sheet.protect", json!({"insertRows": true})).unwrap();
    refused(&mut s, "data.subtotal", json!({"range": "B1:D4"}), &["protected sheet"]);
}

#[test]
fn a_total_is_a_formula_whatever_the_column_holds() {
    let mut s = book();
    s.execute("format.set", json!({"range": "D1:D4", "style": {"numberFormat": "@"}})).unwrap();
    s.execute("cell.set", json!({"cell": "B4", "input": "'-South"})).unwrap();
    assert_eq!(s.execute("data.subtotal", json!({"range": "B1:D4", "groupBy": "B", "columns": ["C", "D"]})).unwrap(), json!({"groups": 2}));
    let cell = |s: &mut Session, at: &str| {
        let read = s.execute("cell.get", json!({"cell": at})).unwrap();
        (read["formula"].clone(), read["value"].clone())
    };
    for (at, formula, value) in [
        ("C4", "=SUBTOTAL(9,C2:C3)", 3.0),
        ("D4", "=SUBTOTAL(9,D2:D3)", 30.0),
        ("D6", "=SUBTOTAL(9,D5)", 30.0),
        ("C7", "=SUBTOTAL(9,C2:C6)", 6.0),
        ("D7", "=SUBTOTAL(9,D2:D6)", 60.0),
    ] {
        assert_eq!(cell(&mut s, at), (json!(formula), json!(value)), "{at}");
    }
    // The rows of data keep their format, and a name is text however it starts.
    let format = s.execute("cell.get", json!({"cell": "D5"})).unwrap()["style"]["numberFormat"].clone();
    assert_eq!(format, json!("@"));
    assert_eq!(cell(&mut s, "B6"), (Json::Null, json!("-South Total")));
}

#[test]
fn empty_rows_under_the_list_are_no_part_of_it() {
    let mut s = book();
    s.execute("format.set", json!({"range": "B5:D9", "style": {"font": {"italic": true}}})).unwrap();
    assert_eq!(s.execute("data.subtotal", json!({"range": "B1:D100", "groupBy": "B", "columns": ["D"]})).unwrap(), json!({"groups": 2}));
    let names = (2..=9).map(|row| input(&mut s, &format!("B{row}"))).collect::<Vec<_>>();
    assert_eq!(names, ["North", "North", "North Total", "South", "South Total", "Grand Total", "", ""].map(|name| json!(name)));
    assert_eq!(input(&mut s, "D7"), json!("=SUBTOTAL(9,D2:D6)"));
    // One between rows of data is.
    let mut s = book();
    s.execute("row.insert", json!({"rows": "4"})).unwrap();
    assert_eq!(s.execute("data.subtotal", json!({"range": "B1:D9", "groupBy": "B", "columns": ["D"]})).unwrap(), json!({"groups": 3}));
}

#[test]
fn detail_is_that_of_the_groups_named() {
    let mut s = Session::new();
    s.new_workbook();
    let hidden = |s: &Session, rows: bool| {
        let doc = s.doc().unwrap();
        let sheet = doc.wb.active().unwrap();
        let hides = |line: u32| if rows { sheet.rows.get(&line) } else { sheet.cols.get(&line) }.is_some_and(|info| info.hidden);
        (0..9).filter(|line| hides(*line)).map(|line| line + 1).collect::<Vec<_>>()
    };
    for (axis, groups, named) in [
        ("rows", ["2:3", "5:6"], [("2:4", vec![2, 3]), ("3:4", vec![2, 3]), ("4:5", vec![5, 6]), ("1:4", vec![2, 3]), ("3:5", vec![2, 3, 5, 6])]),
        ("cols", ["B:C", "E:F"], [("B:D", vec![2, 3]), ("C:D", vec![2, 3]), ("D:E", vec![5, 6]), ("A:D", vec![2, 3]), ("C:E", vec![2, 3, 5, 6])]),
    ] {
        let rows = axis == "rows";
        for group in groups {
            s.execute("data.group", json!({axis: group})).unwrap();
        }
        for (lines, group) in named {
            s.execute("data.hideDetail", json!({axis: lines})).unwrap();
            assert_eq!(hidden(&s, rows), group, "{axis} {lines}");
            // All of it hidden, only the group named is shown again.
            for each in groups {
                s.execute("data.hideDetail", json!({axis: each})).unwrap();
            }
            s.execute("data.showDetail", json!({axis: lines})).unwrap();
            assert_eq!(hidden(&s, rows), [2, 3, 5, 6].into_iter().filter(|line| !group.contains(line)).collect::<Vec<_>>(), "{axis} {lines}");
            for each in groups {
                s.execute("data.showDetail", json!({axis: each})).unwrap();
            }
        }
    }
}
