//! A sort says what it did: a key it cannot read, or one with nothing in it, is refused with the
//! form or the place to give, and an order that is there already is answered `changed: false`,
//! without an edit.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

/// The first sheet is in view and empty; `Data` holds a header and four rows, at the same cells.
fn book() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("sheet.insert", json!({"name": "Data"})).unwrap();
    let rows = json!([["Name", "Count"], ["b", 300], ["d", 100], ["a", 500], ["c", 200]]);
    s.execute("range.setValues", json!({"range": "Data!A13:B17", "values": rows})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    s
}

fn names(s: &mut Session) -> Vec<String> {
    (14..=17).map(|row| s.execute("cell.get", json!({"cell": format!("Data!A{row}")})).unwrap()["input"].as_str().unwrap().to_owned()).collect()
}

/// What an edit would leave behind: the workbook itself, its revision and its undo steps.
fn state(s: &Session) -> (std::sync::Arc<kition_sheet_engine::model::Workbook>, u64, usize) {
    let d = s.doc().unwrap();
    (d.wb.clone(), d.revision, d.undo.len())
}

fn unchanged(s: &Session, before: &(std::sync::Arc<kition_sheet_engine::model::Workbook>, u64, usize), what: &str) {
    let now = state(s);
    assert!(now == *before, "{what} made an edit");
}

fn refused(s: &mut Session, command: &str, params: Json, says: &[&str]) {
    let before = state(s);
    let error = s.execute(command, params.clone()).err().unwrap_or_else(|| panic!("{command} {params} was taken")).to_string();
    for words in says {
        assert!(error.contains(words), "{command} {params}: `{error}` does not say `{words}`");
    }
    unchanged(s, &before, &format!("{command} {params}"));
}

#[test]
fn a_key_is_a_column_by_its_letter_or_a_row_by_its_number() {
    let mut s = book();
    let rows = |key: Json| json!({"range": "Data!A13:B17", "header": true, "keys": [key]});
    for key in [
        json!({"column": 0}),
        json!({"column": 1, "order": "desc"}),
        json!({"column": 2}),
        // 4294967297 is 1 past the numbers a column is counted with.
        json!({"column": 4_294_967_297_u64}),
        json!({"column": "B14"}),
        json!({"column": "2"}),
        json!({"column": "XFE"}),
        json!({"column": ""}),
        json!({"row": 14}),
        json!({"column": "B", "row": 14}),
        json!({"col": "B"}),
        json!({}),
        json!("B"),
    ] {
        refused(&mut s, "data.sort", rows(key), &["data.sort", r#"{"column": "B", "order": "desc"}"#]);
    }
    let columns = |key: Json| json!({"range": "Data!A13:B17", "header": false, "orientation": "columns", "keys": [key]});
    for key in [
        json!({"column": "B"}),
        json!({"column": 1}),
        json!({"row": 0}),
        json!({"row": 1_048_577}),
        json!({"row": "14"}),
        json!({"row": 14, "column": "B"}),
        json!({}),
    ] {
        refused(&mut s, "data.sort", columns(key), &["data.sort", "orientation", r#"{"row": 2, "order": "desc"}"#]);
    }
    // One key of several is enough.
    refused(&mut s, "data.sort", json!({"range": "Data!A13:B17", "header": true, "keys": [{"column": "B"}, {"column": 0}]}), &["letter"]);
    refused(&mut s, "data.sort", json!({"range": "Data!A13:B17", "keys": {"column": "B"}}), &["`keys` is a list"]);
    // A member given as null is left out.
    let sorted = s.execute("data.sort", rows(json!({"column": "B", "row": null, "order": "desc"}))).unwrap();
    assert_eq!(sorted, json!({"sorted": "A14:B17"}));
    assert_eq!(names(&mut s), ["a", "b", "c", "d"]);
    s.execute("data.sort", columns(json!({"row": 14}))).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "Data!A14"})).unwrap()["input"], json!("500"), "the numbers are the first column");
}

#[test]
fn a_key_has_no_other_members_than_its_own() {
    let mut s = book();
    let desc = r#""desc" for descending"#;
    for (name, value) in [("desc", json!(true)), ("direction", json!("desc")), ("descending", json!(true)), ("dir", Json::Null)] {
        let key = json!({"column": "B", name: value});
        let rows = json!({"range": "Data!A13:B17", "header": true, "keys": [{"column": "A"}, key]});
        refused(&mut s, "data.sort", rows, &["data.sort", &format!("no `{name}`"), desc, r#"{"column": "B", "order": "desc"}"#]);
        let key = json!({"row": 14, name: value});
        let columns = json!({"range": "Data!A14:B17", "header": false, "orientation": "columns", "keys": [key]});
        refused(&mut s, "data.sort", columns, &[&format!("no `{name}`"), desc, r#"{"row": 2, "order": "desc"}"#]);
    }
    // Every member it has.
    let key = json!({"column": "A", "order": "desc", "by": "values", "customList": ["b", "c", "a", "d"]});
    s.execute("data.sort", json!({"range": "Data!A13:B17", "header": true, "keys": [key]})).unwrap();
    assert_eq!(names(&mut s), ["d", "a", "c", "b"]);
}

#[test]
fn a_sort_where_nothing_is_says_which_cells_are_empty() {
    let mut s = book();
    let by = |range: &str, column: &str| json!({"range": range, "header": true, "keys": [{"column": column, "order": "desc"}]});
    // The sheet in view, which holds nothing: the data is on another.
    refused(&mut s, "data.sort", by("A13:B17", "B"), &["Sheet1!A14:B17", "nothing to sort"]);
    refused(&mut s, "data.sortAscending", json!({"range": "A13:B17", "column": "B"}), &["data.sortAscending", "Sheet1!A13:B17", "nothing to sort"]);
    refused(&mut s, "data.sortDescending", json!({}), &["data.sortDescending", "Sheet1!A1", "nothing to sort"]);
    // A key with nothing in it in the rows to sort, in the range or beside it, of the first level or the next.
    refused(&mut s, "data.sort", by("Data!A13:C17", "C"), &["column C", "rows 14 to 17", "`Data`"]);
    refused(&mut s, "data.sort", by("Data!A13:B17", "Z"), &["column Z", "rows 14 to 17", "`Data`"]);
    let keys = json!([{"column": "A"}, {"column": "C"}]);
    refused(&mut s, "data.sort", json!({"range": "Data!A13:C17", "header": true, "keys": keys}), &["column C"]);
    refused(&mut s, "data.sortAscending", json!({"range": "Data!A13:C17", "column": "C"}), &["data.sortAscending", "column C", "`Data`"]);
    let row = json!({"range": "Data!A14:B17", "header": false, "orientation": "columns", "keys": [{"row": 20}]});
    refused(&mut s, "data.sort", row, &["row 20", "columns A to B", "`Data`"]);
    // A header is not one of the rows: under it the column is empty.
    s.execute("cell.set", json!({"cell": "Data!C13", "input": "Note"})).unwrap();
    refused(&mut s, "data.sort", by("Data!A13:C17", "C"), &["column C"]);
    // An empty range by a key beside it moves nothing either.
    refused(&mut s, "data.sort", by("Data!D13:E17", "B"), &["Data!D14:E17", "nothing to sort"]);
}

#[test]
fn a_zero_a_formula_and_a_colour_are_something_to_sort_by() {
    let mut s = book();
    let by = |key: Json| json!({"range": "Data!A13:C17", "header": true, "keys": [key]});
    s.execute("cell.set", json!({"cell": "Data!C16", "input": "0"})).unwrap();
    s.execute("data.sort", by(json!({"column": "C"}))).unwrap();
    assert_eq!(names(&mut s), ["a", "b", "d", "c"], "the row with the zero, then the empty ones as they were");
    // A formula that answers an empty text.
    s.execute("cell.set", json!({"cell": "Data!C14", "input": "=\"\""})).unwrap();
    assert_eq!(s.execute("data.sort", by(json!({"column": "C"}))).unwrap(), json!({"sorted": "A14:C17", "changed": false}));
    // Cells that hold a colour and no value, on their own too.
    s.execute("edit.clearContents", json!({"range": "Data!C14:C17"})).unwrap();
    s.execute("format.set", json!({"range": "Data!C16", "style": {"fill": {"color": {"rgb": "#C00000"}}}})).unwrap();
    s.execute("data.sort", by(json!({"column": "C", "by": "cellColor"}))).unwrap();
    assert_eq!(names(&mut s), ["d", "a", "b", "c"], "the coloured row first");
    let alone = json!({"range": "Data!C14:C17", "header": false, "keys": [{"column": "C", "by": "cellColor", "order": "desc"}]});
    assert_eq!(s.execute("data.sort", alone).unwrap(), json!({"sorted": "C14:C17"}));
    let fill = |s: &mut Session, cell: &str| s.execute("cell.get", json!({"cell": cell})).unwrap()["style"]["fill"]["color"]["rgb"].clone();
    assert_eq!([fill(&mut s, "Data!C14"), fill(&mut s, "Data!C17")], [Json::Null, json!("#C00000")], "the coloured cell last");
    // Cells without a value whose notes go with them, by a key beside them.
    s.execute("comment.addNote", json!({"cell": "Data!E14", "body": "of d"})).unwrap();
    s.execute("data.sort", json!({"range": "Data!E14:E17", "header": false, "keys": [{"column": "B", "order": "desc"}]})).unwrap();
    let noted: Vec<String> = s.doc().unwrap().wb.sheets[1].comments.keys().map(|at| at.a1()).collect();
    assert_eq!(noted, ["E17"], "the note went to the smallest");
}

#[test]
fn an_order_that_is_there_already_is_no_edit() {
    let mut s = book();
    let by_count = json!({"range": "Data!A13:B17", "header": true, "keys": [{"column": "B", "order": "desc"}]});
    let before = state(&s);
    assert_eq!(s.execute("data.sort", by_count.clone()).unwrap(), json!({"sorted": "A14:B17"}));
    assert_eq!(names(&mut s), ["a", "b", "c", "d"]);
    assert_eq!((state(&s).1, state(&s).2), (before.1 + 1, before.2 + 1), "one edit, one step to undo");
    let sorted = state(&s);
    let there = json!({"sorted": "A14:B17", "changed": false});
    for (command, params) in [
        ("data.sort", by_count),
        ("data.sort", json!({"range": "Data!A13:B17", "header": true, "keys": [{"column": "A"}]})),
        ("data.sortAscending", json!({"range": "Data!A13:B17", "column": "A"})),
        ("data.sortDescending", json!({"range": "Data!A13:B17", "column": 1})),
    ] {
        assert_eq!(s.execute(command, params.clone()).unwrap(), there, "{command} {params}");
        unchanged(&s, &sorted, &format!("{command} {params}"));
    }
}

/// A shape on cell A1 of a new workbook, `width` by `height` points, that follows its cells as `mode` says.
fn with_shape(rows: Json, mode: &str, width: f64, height: f64) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1", "values": rows})).unwrap();
    let frame = json!({"x": 0, "y": 0, "width": width, "height": height});
    s.execute("drawing.insert", json!({"kind": "shape", "frame": frame, "placement": {"kind": "cell", "mode": mode}})).unwrap();
    s
}

fn anchor(s: &Session) -> (String, f32, f32) {
    let anchor = s.doc().unwrap().wb.active().unwrap().shapes[0].anchor;
    (anchor.cell.a1(), anchor.width, anchor.height)
}

#[test]
fn a_shape_goes_with_its_line_and_keeps_its_size() {
    // Each shape reaches into the line that trades places with its own.
    for mode in ["moveAndSize", "moveOnly"] {
        let mut s = with_shape(json!([[2], [1], [3]]), mode, 40.0, 20.0);
        let (_, width, height) = anchor(&s);
        assert!(width > 0.0 && height > 0.0);
        let by = |order: &str| json!({"range": "A1:A3", "header": false, "keys": [{"column": "A", "order": order}]});
        s.execute("data.sort", by("asc")).unwrap();
        assert_eq!(anchor(&s), ("A2".to_owned(), width, height), "{mode}");
        s.execute("data.sort", by("desc")).unwrap();
        assert_eq!(anchor(&s), ("A2".to_owned(), width, height), "{mode}: 3, 2, 1");
        s.execute("data.sortAscending", json!({"range": "A1:A3", "column": "A"})).unwrap();
        assert_eq!(anchor(&s), ("A2".to_owned(), width, height), "{mode}");
        // Lines of other heights: the height is the shape's own, not that of the rows it lands on.
        s.execute("row.setHeight", json!({"rows": "1:1", "height": 60})).unwrap();
        let (_, width, height) = anchor(&s);
        s.execute("data.sort", by("desc")).unwrap();
        s.execute("data.sort", json!({"range": "A1:A2", "header": false, "keys": [{"column": "A"}]})).unwrap();
        assert_eq!(anchor(&s), ("A1".to_owned(), width, height), "{mode}");

        // Columns that trade places, under a shape that is wider than one.
        let mut s = with_shape(json!([[2, 1]]), mode, 80.0, 10.0);
        let (_, width, height) = anchor(&s);
        s.execute("data.sort", json!({"range": "A1:B1", "header": false, "orientation": "columns", "keys": [{"row": 1}]})).unwrap();
        assert_eq!(anchor(&s), ("B1".to_owned(), width, height), "{mode}");

        // By a colour, in cells without a value.
        let mut s = with_shape(json!([[null], [null]]), mode, 40.0, 20.0);
        let (_, width, height) = anchor(&s);
        for (cell, rgb) in [("A1", "#0000FF"), ("A2", "#FF0000")] {
            s.execute("format.set", json!({"range": cell, "style": {"fill": {"color": {"rgb": rgb}}}})).unwrap();
        }
        s.execute("data.sort", json!({"range": "A1:A2", "header": false, "keys": [{"column": "A", "by": "cellColor", "order": "desc"}]})).unwrap();
        assert_eq!(anchor(&s), ("A2".to_owned(), width, height), "{mode}");
    }
}

#[test]
fn an_object_pinned_to_its_place_is_nothing_to_sort() {
    let by_b = json!({"range": "A1:A2", "header": false, "keys": [{"column": "B"}]});
    let mut s = with_shape(json!([[null, 2], [null, 1]]), "absolute", 40.0, 20.0);
    refused(&mut s, "data.sort", by_b.clone(), &["nothing to sort", "Sheet1!A1:A2 is empty"]);
    // Whatever the sort goes by.
    s.execute("format.set", json!({"range": "B1", "style": {"fill": {"color": {"rgb": "#0000FF"}}}})).unwrap();
    s.execute("format.set", json!({"range": "B2", "style": {"fill": {"color": {"rgb": "#FF0000"}}, "font": {"color": {"rgb": "#FF0000"}}}})).unwrap();
    for by in ["cellColor", "fontColor"] {
        for keys in [json!([{"column": "B", "by": by, "order": "desc"}]), json!([{"column": "B"}, {"column": "B", "by": by}])] {
            refused(&mut s, "data.sort", json!({"range": "A1:A2", "header": false, "keys": keys}), &["nothing to sort", "Sheet1!A1:A2 is empty"]);
        }
    }
    // One that follows its cells goes with them.
    let mut s = with_shape(json!([[null, 2], [null, 1]]), "moveOnly", 40.0, 20.0);
    assert_eq!(s.execute("data.sort", by_b).unwrap(), json!({"sorted": "A1:A2"}));
    assert_eq!(anchor(&s).0, "A2");
}

#[test]
fn a_key_may_hold_the_results_of_a_formula() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A2:A4", "values": [["a"], ["b"], ["c"]]})).unwrap();
    s.execute("cell.set", json!({"cell": "Z1", "input": "=SEQUENCE(4)"})).unwrap();
    let by_z = |range: &str| json!({"range": range, "header": false, "keys": [{"column": "Z", "order": "desc"}]});
    // Z2:Z4 hold what the formula in Z1 fills in there, beside the range.
    assert_eq!(s.execute("data.sort", by_z("A2:A4")).unwrap(), json!({"sorted": "A2:A4"}));
    let column = |s: &mut Session, column: &str| {
        [2, 3, 4].map(|row| s.execute("cell.get", json!({"cell": format!("{column}{row}")})).unwrap()["value"].clone())
    };
    assert_eq!(column(&mut s, "A"), ["c", "b", "a"].map(|name| json!(name)));
    // Those results alone stay where the formula puts them, so there is nothing a sort could do.
    refused(&mut s, "data.sort", by_z("Z2:Z4"), &["nothing to sort", "Sheet1!Z2:Z4", "results of a formula"]);
    refused(&mut s, "data.sortDescending", json!({"range": "Z2:Z4", "column": "Z"}), &["data.sortDescending", "results of a formula"]);
    // A formula that fills in nothing is no key.
    s.execute("cell.set", json!({"cell": "Z1", "input": ""})).unwrap();
    refused(&mut s, "data.sort", by_z("A2:A4"), &["column Z", "rows 2 to 4"]);
}

#[test]
fn keys_are_a_list_or_the_dialogs_to_ask_for() {
    let mut s = book();
    for keys in [json!("first"), json!("B"), json!(0), json!(true)] {
        refused(&mut s, "data.sort", json!({"range": "Data!A13:B17", "header": true, "keys": keys}), &["data.sort", "`keys` is a list"]);
    }
    // Without keys a person is asked for them.
    let before = state(&s);
    s.take_ui_requests();
    s.execute("data.sort", json!({"range": "Data!A13:B17", "header": true})).unwrap();
    assert!(matches!(s.take_ui_requests().as_slice(), [kition_sheet_engine::UiRequest::Dialog(name, _)] if name == "sort"));
    unchanged(&s, &before, "asking for the dialog");
}

#[test]
fn a_format_goes_with_its_line_without_a_value() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "B1:B2", "values": [[2], [1]]})).unwrap();
    let by_b = json!({"range": "A1:A2", "header": false, "keys": [{"column": "B"}]});
    refused(&mut s, "data.sort", by_b.clone(), &["Sheet1!A1:A2 is empty"]);
    let fill = |rgb: &str| json!({"fill": {"color": {"rgb": rgb}}});
    s.execute("format.set", json!({"range": "A1", "style": fill("#FF0000")})).unwrap();
    s.execute("format.set", json!({"range": "A2", "style": fill("#0000FF")})).unwrap();
    assert_eq!(s.execute("data.sort", by_b.clone()).unwrap(), json!({"sorted": "A1:A2"}));
    let read = |s: &mut Session, cell: &str| s.execute("cell.get", json!({"cell": cell})).unwrap()["style"]["fill"]["color"]["rgb"].clone();
    assert_eq!([read(&mut s, "A1"), read(&mut s, "A2")], [json!("#0000FF"), json!("#FF0000")]);
    // By a key with nothing in it, there is still no order.
    refused(&mut s, "data.sort", json!({"range": "A1:A2", "header": false, "keys": [{"column": "C"}]}), &["column C is empty"]);
    // The height a person gave a row goes with the row as well.
    s.execute("edit.clearFormats", json!({"range": "A1:A2"})).unwrap();
    s.execute("row.setHeight", json!({"rows": "1:1", "height": 60})).unwrap();
    assert_eq!(s.execute("data.sort", by_b).unwrap(), json!({"sorted": "A1:A2"}));
    let sheet = s.doc().unwrap().wb.active().unwrap().clone();
    assert!(sheet.row_height(1) > sheet.row_height(0));
}
