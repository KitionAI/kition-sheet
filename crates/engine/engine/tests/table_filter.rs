//! A table's header buttons filter its rows, as the sheet's AutoFilter does: the column's values for the list, values and conditions, clearing,
//! sorting with a filter on, and the criteria kept in the .xlsx.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// A table on A1:B6: 名称 (苹果, 香蕉, 苹果, 橙子, empty) and 数量 (3, 8, 5, 1, 9).
fn fruit() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let rows = [["名称", "数量"], ["苹果", "3"], ["香蕉", "8"], ["苹果", "5"], ["橙子", "1"], ["", "9"]];
    for (r, row) in rows.iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            if !value.is_empty() {
                let cell = format!("{}{}", ["A", "B"][c], r + 1);
                run(&mut s, "cell.set", json!({"cell": cell, "input": value}));
            }
        }
    }
    run(&mut s, "table.insert", json!({"range": "A1:B6", "header": true}));
    s
}

fn hidden(s: &Session) -> Vec<u32> {
    let sh = s.doc().unwrap().wb.active().unwrap();
    (1..=6).filter(|r| sh.is_row_hidden(r - 1)).collect()
}

#[test]
fn the_header_lists_the_column_values_with_counts() {
    let mut s = fruit();
    let answer = run(&mut s, "data.filterValues", json!({"cell": "A1"}));
    assert_eq!(answer["range"], json!("A1:B6"));
    assert!(answer["table"].is_string());
    assert_eq!(answer["kind"], json!("text"));
    let values: Vec<(String, u64)> =
        answer["values"].as_array().unwrap().iter().map(|v| (v["text"].as_str().unwrap().to_owned(), v["count"].as_u64().unwrap())).collect();
    assert_eq!(values, vec![("橙子".to_owned(), 1), ("苹果".to_owned(), 2), ("香蕉".to_owned(), 1)]);
    assert_eq!(answer["blanks"]["count"], json!(1));
    let numbers = run(&mut s, "data.filterValues", json!({"cell": "B1"}));
    assert_eq!(numbers["kind"], json!("number"));
    assert_eq!(numbers["values"][0]["text"], json!("1"), "numbers in numeric order");
}

/// The list has the first 10,000 values: each is counted in every row, also below those with others,
/// and the rows whose values are not listed are told.
#[test]
fn a_long_list_counts_every_row_and_says_what_it_leaves_out() {
    let mut s = Session::new();
    s.new_workbook();
    let mut rows = vec![json!(["Code"])];
    rows.extend((0..10_002).map(|n| json!([format!("v{n:05}")])));
    rows.extend(["v00007", "v10001", "v00007"].map(|again| json!([again])));
    run(&mut s, "range.setValues", json!({"range": "A1", "values": rows}));
    run(&mut s, "data.filter", json!({"range": "A1:A10006"}));
    let answer = run(&mut s, "data.filterValues", json!({"cell": "A1"}));
    let values = answer["values"].as_array().unwrap();
    assert_eq!((values.len(), &answer["unlisted"]), (10_000, &json!(3)));
    assert_eq!((&values[7]["text"], &values[7]["count"]), (&json!("v00007"), &json!(3)));
    run(&mut s, "range.setValues", json!({"range": "A10002", "values": [["v00001"], ["v00001"], ["v00007"], ["v00001"], ["v00007"]]}));
    let answer = run(&mut s, "data.filterValues", json!({"cell": "A1"}));
    assert!(answer.get("unlisted").is_none(), "all are listed");
}

#[test]
fn a_full_column_filter_counts_the_last_rows() {
    let mut s = Session::new();
    s.new_workbook();
    let mut rows = vec![json!(["Code"])];
    rows.extend((0..10_000).map(|n| json!([format!("v{n:05}")])));
    run(&mut s, "range.setValues", json!({"range": "A1", "values": rows}));
    run(&mut s, "range.setValues", json!({"range": "A1048575", "values": [["other"], ["v00007"]]}));
    run(&mut s, "data.filter", json!({"range": "A1:A1048576"}));
    let answer = run(&mut s, "data.filterValues", json!({"cell": "A1"}));
    assert_eq!(answer["unlisted"], 1);
    assert_eq!(answer["values"][7]["count"], 2);
    assert_eq!(answer["blanks"]["count"], 1_048_576 - 1 - 10_002);
}

#[test]
fn a_table_filters_by_values_and_conditions_and_clears() {
    let mut s = fruit();
    run(&mut s, "data.filterBy", json!({"cell": "A1", "values": ["苹果"]}));
    assert_eq!(hidden(&s), [3, 5, 6], "only the apples show");
    let table = &s.doc().unwrap().wb.active().unwrap().tables[0];
    assert_eq!(table.criteria.len(), 1, "the criterion is the table's own");
    assert!(s.doc().unwrap().wb.active().unwrap().autofilter.is_none(), "no sheet filter appears");
    let answer = run(&mut s, "data.filterValues", json!({"cell": "A1"}));
    let ticked: Vec<&str> =
        answer["values"].as_array().unwrap().iter().filter(|v| v["checked"] == json!(true)).map(|v| v["text"].as_str().unwrap()).collect();
    assert_eq!(ticked, ["苹果"]);
    // A number condition on the second column adds to the first.
    run(&mut s, "data.filterBy", json!({"cell": "B1", "custom": {"operator": ">", "value": "4"}}));
    assert_eq!(hidden(&s), [2, 3, 5, 6], "apples above 4");
    // The first column's condition cleared: every row above 4.
    run(&mut s, "data.filterBy", json!({"cell": "A1", "clear": true}));
    assert_eq!(hidden(&s), [2, 5]);
    run(&mut s, "data.clearFilter", json!({"cell": "B1"}));
    assert!(hidden(&s).is_empty());
    // One step each: undo brings the last condition back.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(hidden(&s), [2, 5]);
}

#[test]
fn a_sort_keeps_the_filter_on_the_rows_it_lets_through() {
    let mut s = fruit();
    run(&mut s, "data.filterBy", json!({"cell": "B1", "custom": {"operator": ">=", "value": "5"}}));
    assert_eq!(hidden(&s), [2, 5]);
    run(&mut s, "data.sort", json!({"range": "A1:B6", "header": true, "keys": [{"column": "B", "order": "asc"}]}));
    // Sorted 1 3 5 8 9: the rows holding 5, 8 and 9 show.
    assert_eq!(hidden(&s), [2, 3]);
}

#[test]
fn table_criteria_are_saved_in_the_xlsx() {
    let mut s = fruit();
    run(&mut s, "data.filterBy", json!({"cell": "A1", "values": ["香蕉", "橙子"]}));
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().wb, "Fruit.xlsx").unwrap();
    let (wb, _) = kition_sheet_engine::io::open_bytes("Fruit.xlsx", &bytes).unwrap();
    let table = &wb.sheet(0).unwrap().tables[0];
    assert_eq!(table.criteria.len(), 1, "{:?}", table.criteria);
    assert!(table.filter_button);
}

fn column_a(s: &Session, rows: u32) -> Vec<String> {
    let sh = s.doc().unwrap().wb.active().unwrap();
    (0..rows).map(|r| sh.value(kition_sheet_core::CellRef::new(r, 0)).display()).collect()
}

#[test]
fn deleting_the_rows_in_view_keeps_the_rows_a_table_filter_hides() {
    let mut s = fruit();
    run(&mut s, "data.filterBy", json!({"cell": "A1", "values": ["苹果"]}));
    assert_eq!(hidden(&s), [3, 5, 6]);
    // Rows 2 to 4 across the hidden row 3: the two apples go, 香蕉 stays, hidden as it was.
    run(&mut s, "row.delete", json!({"rows": "2:4"}));
    assert_eq!(column_a(&s, 5), ["名称", "香蕉", "橙子", "", ""]);
    assert_eq!(hidden(&s), [2, 3, 4]);
    let table = &s.doc().unwrap().wb.active().unwrap().tables[0];
    assert_eq!((table.range.a1(), table.criteria.len()), ("A1:B4".to_owned(), 1));
    run(&mut s, "data.clearFilter", json!({"cell": "A1"}));
    assert!(hidden(&s).is_empty());
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(column_a(&s, 6), ["名称", "苹果", "香蕉", "苹果", "橙子", ""]);
}

#[test]
fn formatting_a_range_leaves_the_rows_a_table_filter_hides() {
    let mut s = fruit();
    run(&mut s, "data.filterBy", json!({"cell": "A1", "values": ["苹果"]}));
    run(&mut s, "format.bold", json!({"range": "A2:A6"}));
    let wb = &s.doc().unwrap().wb;
    let bold = |row: u32| wb.styles.get(wb.active().unwrap().style_id(kition_sheet_core::CellRef::new(row - 1, 0))).font.bold;
    assert_eq!((2..=6).filter(|r| bold(*r)).collect::<Vec<_>>(), [2, 4]);
}

/// The rows of A2:A6 in bold.
fn bold(s: &Session) -> Vec<u32> {
    let wb = &s.doc().unwrap().wb;
    (2..=6).filter(|r| wb.styles.get(wb.active().unwrap().style_id(kition_sheet_core::CellRef::new(r - 1, 0))).font.bold).collect()
}

#[test]
fn a_row_hidden_by_hand_that_the_filter_lets_through_is_deleted_and_formatted() {
    let hand_hidden = || {
        let mut s = fruit();
        run(&mut s, "data.filterBy", json!({"cell": "A1", "values": ["苹果"]}));
        run(&mut s, "row.hide", json!({"rows": "2:2"}));
        assert_eq!(hidden(&s), [2, 3, 5, 6]);
        s
    };
    let mut s = hand_hidden();
    run(&mut s, "row.delete", json!({"rows": "2:2"}));
    assert_eq!(column_a(&s, 5), ["名称", "香蕉", "苹果", "橙子", ""]);
    // With a row in view, and without the one the filter hides between them.
    let mut s = hand_hidden();
    run(&mut s, "row.delete", json!({"rows": "2:4"}));
    assert_eq!(column_a(&s, 4), ["名称", "香蕉", "橙子", ""]);
    let mut s = hand_hidden();
    run(&mut s, "format.bold", json!({"range": "A2:B2"}));
    assert_eq!(bold(&s), [2]);
    run(&mut s, "format.bold", json!({"range": "A2:A6", "bold": true}));
    assert_eq!(bold(&s), [2, 4]);
}

#[test]
fn a_command_on_rows_the_filter_leaves_out_is_no_step() {
    let mut s = fruit();
    run(&mut s, "data.filterBy", json!({"cell": "A1", "values": ["苹果"]}));
    let (wb, steps) = (s.doc().unwrap().wb.clone(), s.doc().unwrap().undo.len());
    run(&mut s, "row.delete", json!({"rows": "3:3"}));
    run(&mut s, "format.bold", json!({"range": "A5:B6"}));
    assert!(std::sync::Arc::ptr_eq(&wb, &s.doc().unwrap().wb), "the workbook is the one it was");
    assert_eq!(s.doc().unwrap().undo.len(), steps);
}

#[test]
fn the_sheet_s_own_filter_keeps_what_it_hid_when_a_value_changed_since() {
    let filtered = || {
        let mut s = Session::new();
        s.new_workbook();
        run(&mut s, "range.setValues", json!({"range": "A1", "values": [["n"], [1], [2], [1], [3]]}));
        run(&mut s, "data.filter", json!({"range": "A1:A5"}));
        run(&mut s, "data.filterBy", json!({"cell": "A1", "values": ["1"]}));
        assert_eq!(hidden(&s), [3, 5]);
        s
    };
    let mut s = filtered();
    run(&mut s, "cell.set", json!({"cell": "A3", "input": "1"}));
    assert_eq!(hidden(&s), [3, 5], "a filter does not run again by itself");
    run(&mut s, "row.delete", json!({"rows": "2:4"}));
    assert_eq!(column_a(&s, 4), ["n", "1", "3", ""], "only the rows in view went");
    // Named alone, a row hidden by hand is the one meant.
    let mut s = filtered();
    run(&mut s, "row.hide", json!({"rows": "2:2"}));
    run(&mut s, "row.delete", json!({"rows": "2:2"}));
    assert_eq!(column_a(&s, 4), ["n", "2", "1", "3"]);
}

/// The orders A 100, B 20, C 50 and D 10 in a table that shows the two largest amounts: A and C.
fn two_largest() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [["Order", "Amount"], ["A", 100], ["B", 20], ["C", 50], ["D", 10]]}));
    run(&mut s, "table.insert", json!({"range": "A1:B5", "header": true}));
    run(&mut s, "data.filterBy", json!({"cell": "B1", "top": {"count": 2}}));
    assert_eq!(hidden(&s), [3, 5]);
    s
}

#[test]
fn a_row_the_table_filter_hid_stays_when_an_amount_changed_since() {
    // B would be among the two largest now; the filter has not run again, and B is not in view.
    let changed = || {
        let mut s = two_largest();
        run(&mut s, "cell.set", json!({"cell": "B2", "input": "15"}));
        assert_eq!(hidden(&s), [3, 5], "a filter does not run again by itself");
        s
    };
    for (command, params) in [("row.delete", json!({"rows": "2:4"})), ("cell.delete", json!({"range": "A2:B4", "shift": "row"}))] {
        let mut s = changed();
        run(&mut s, command, params);
        assert_eq!(column_a(&s, 4), ["Order", "B", "D", ""], "{command}");
        assert_eq!(hidden(&s), [2, 3], "{command}");
        run(&mut s, "data.clearFilter", json!({"cell": "B1"}));
        assert!(hidden(&s).is_empty(), "{command}");
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(column_a(&s, 5), ["Order", "A", "B", "C", "D"], "{command}");
    }
    // Named alone it is no step, and a format goes to the rows in view.
    let mut s = changed();
    let steps = s.doc().unwrap().undo.len();
    run(&mut s, "row.delete", json!({"rows": "3:3"}));
    assert_eq!(s.doc().unwrap().undo.len(), steps);
    run(&mut s, "format.bold", json!({"range": "A2:B5", "bold": true}));
    assert_eq!(bold(&s), [2, 4]);
}

#[test]
fn a_row_hidden_by_hand_goes_with_those_in_view_after_an_amount_changed() {
    let mut s = two_largest();
    run(&mut s, "row.hide", json!({"rows": "2:2"}));
    run(&mut s, "cell.set", json!({"cell": "B3", "input": "70"}));
    run(&mut s, "row.delete", json!({"rows": "2:4"}));
    assert_eq!(column_a(&s, 4), ["Order", "B", "D", ""], "A was hidden by hand, B by the filter");
}

#[test]
fn the_rows_an_advanced_filter_hides_are_kept_too() {
    let mut s = Session::new();
    s.new_workbook();
    let rows = json!([["Order", "Amount", null, "Amount"], ["A", 100, null, ">=50"], ["B", 20], ["C", 50], ["D", 10]]);
    run(&mut s, "range.setValues", json!({"range": "A1", "values": rows}));
    run(&mut s, "data.advancedFilter", json!({"range": "A1:B5", "criteria": "D1:D2"}));
    assert_eq!(hidden(&s), [3, 5]);
    run(&mut s, "row.delete", json!({"rows": "2:5"}));
    assert_eq!(column_a(&s, 4), ["Order", "B", "D", ""]);
}

#[test]
fn a_filter_that_goes_with_its_column_shows_every_row_it_hid() {
    let mut s = two_largest();
    run(&mut s, "cell.set", json!({"cell": "B2", "input": "15"}));
    run(&mut s, "column.delete", json!({"cols": "B:B"}));
    assert!(hidden(&s).is_empty(), "{:?}", hidden(&s));
    // The sheet's own filter goes whole, and no button is left to show a row with.
    let amounts = || {
        let mut s = Session::new();
        s.new_workbook();
        run(&mut s, "range.setValues", json!({"range": "A1", "values": [["Amount"], [100], [20], [50], [10]]}));
        run(&mut s, "data.filter", json!({"range": "A1:A5"}));
        run(&mut s, "data.filterBy", json!({"cell": "A1", "top": {"count": 2}}));
        run(&mut s, "cell.set", json!({"cell": "A2", "input": "15"}));
        assert_eq!(hidden(&s), [3, 5]);
        s
    };
    let mut s = amounts();
    run(&mut s, "column.delete", json!({"cols": "A:A"}));
    assert!(s.doc().unwrap().wb.active().unwrap().autofilter.is_none());
    assert!(hidden(&s).is_empty(), "{:?}", hidden(&s));
    // A row hidden by hand stays hidden.
    let mut s = amounts();
    run(&mut s, "row.hide", json!({"rows": "4:4"}));
    run(&mut s, "column.delete", json!({"cols": "A:A"}));
    assert_eq!(hidden(&s), [4]);
}

/// The texts and amounts of `two_largest`'s rows 2 to 5, as `A 100`.
fn orders(s: &Session) -> Vec<String> {
    let sh = s.doc().unwrap().wb.active().unwrap();
    let text = |row: u32, col: u32| sh.value(kition_sheet_core::CellRef::new(row, col)).display();
    (1..5).map(|row| format!("{} {}", text(row, 0), text(row, 1)).trim().to_owned()).collect()
}

#[test]
fn clearing_leaves_the_rows_a_filter_hides() {
    for changed in [false, true] {
        for (command, range) in
            [("edit.clearContents", "A2:B5"), ("edit.clearAll", "A2:B5"), ("edit.clearContents", "A2:B3"), ("edit.clearContents", "2:5")]
        {
            let mut s = two_largest();
            if changed {
                // B is among the two largest now, and still not in view.
                run(&mut s, "cell.set", json!({"cell": "B2", "input": "15"}));
            }
            let before = orders(&s);
            run(&mut s, command, json!({"range": range}));
            let c = if range == "A2:B3" { "C 50" } else { "" };
            assert_eq!(orders(&s), ["", "B 20", c, "D 10"], "{command} {range}");
            assert_eq!(hidden(&s), [3, 5], "{command} {range}");
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(orders(&s), before, "one step: {command} {range}");
        }
    }
    // The selection, as the Delete key clears it, and nothing but a hidden row: no step.
    let mut s = two_largest();
    run(&mut s, "select.set", json!({"range": "B2:B5"}));
    run(&mut s, "edit.clearContents", json!({}));
    assert_eq!(orders(&s), ["A", "B 20", "C", "D 10"]);
    let steps = s.doc().unwrap().undo.len();
    run(&mut s, "edit.clearContents", json!({"range": "A3:B3"}));
    assert_eq!((orders(&s), s.doc().unwrap().undo.len()), (vec!["A".into(), "B 20".into(), "C".into(), "D 10".into()], steps));
}

#[test]
fn clearing_formats_links_and_the_whole_table_leaves_the_hidden_rows_theirs() {
    let mut s = two_largest();
    run(&mut s, "data.clearFilter", json!({"cell": "B1"}));
    run(&mut s, "format.bold", json!({"range": "A2:B5", "bold": true}));
    for cell in ["A2", "A3"] {
        run(&mut s, "link.insert", json!({"cell": cell, "target": "https://example.com/"}));
    }
    run(&mut s, "data.filterBy", json!({"cell": "B1", "top": {"count": 2}}));
    run(&mut s, "edit.clearFormats", json!({"range": "A2:B5"}));
    assert_eq!(bold(&s), [3, 5]);
    let links = |s: &Session| s.doc().unwrap().wb.active().unwrap().hyperlinks.keys().map(|c| c.a1()).collect::<Vec<_>>();
    assert_eq!(links(&s), ["A2", "A3"]);
    run(&mut s, "edit.clearHyperlinks", json!({"range": "A2:B5"}));
    assert_eq!(links(&s), ["A3"]);
    // A table that keeps rows is not cleared whole: it stays, with its filter.
    run(&mut s, "edit.clearAll", json!({"range": "A1:B5"}));
    assert_eq!(orders(&s), ["", "B 20", "", "D 10"]);
    let sh = s.doc().unwrap().wb.active().unwrap();
    assert_eq!((sh.tables.len(), sh.tables[0].criteria.len(), hidden(&s)), (1, 1, vec![3, 5]));
}

#[test]
fn clearing_takes_the_rows_hidden_by_hand_and_those_of_a_filter_without_criteria() {
    let mut s = two_largest();
    run(&mut s, "data.clearFilter", json!({"cell": "B1"}));
    run(&mut s, "row.hide", json!({"rows": "3:3"}));
    run(&mut s, "edit.clearContents", json!({"range": "A2:B5"}));
    assert_eq!(orders(&s), ["", "", "", ""]);
    // Hidden by hand under a filter that is on.
    let mut s = two_largest();
    run(&mut s, "row.hide", json!({"rows": "2:2"}));
    run(&mut s, "edit.clearContents", json!({"range": "A2:B5"}));
    assert_eq!(orders(&s), ["", "B 20", "", "D 10"]);
}

#[test]
fn clearing_comments_leaves_those_of_the_rows_a_filter_hides() {
    let noted = |s: &Session| s.doc().unwrap().wb.active().unwrap().comments.keys().map(|c| c.a1()).collect::<Vec<_>>();
    for (command, params) in
        [("comment.delete", json!({})), ("comment.delete", json!({"range": "A2:B5"})), ("edit.clearAll", json!({"range": "A2:B5"}))]
    {
        let mut s = two_largest();
        for cell in ["A2", "A3", "B4"] {
            run(&mut s, "comment.addNote", json!({"cell": cell, "body": "Ask again"}));
        }
        run(&mut s, "select.set", json!({"range": "A2:B5"}));
        run(&mut s, command, params.clone());
        assert_eq!(noted(&s), ["A3"], "{command} {params}");
        // Nothing but a hidden row: no step.
        let steps = s.doc().unwrap().undo.len();
        run(&mut s, command, json!({"range": "A3:B3"}));
        assert_eq!((noted(&s).len(), s.doc().unwrap().undo.len()), (1, steps), "{command} {params}");
        // The very comment, by its cell, goes.
        run(&mut s, "comment.delete", json!({"cell": "A3"}));
        assert!(noted(&s).is_empty(), "{command} {params}");
    }
}

#[test]
fn clearing_the_formats_of_a_whole_filtered_table_takes_its_look_and_the_merges_in_view() {
    let mut s = two_largest();
    for row in 2..=5 {
        run(&mut s, "cell.merge", json!({"range": format!("D{row}:E{row}")}));
    }
    let of = |s: &Session| {
        let sh = s.doc().unwrap().wb.active().unwrap();
        (sh.tables[0].style.clone(), sh.merges.iter().map(|m| m.a1()).collect::<Vec<_>>())
    };
    let (style, _) = of(&s);
    assert!(!style.is_empty());
    run(&mut s, "edit.clearFormats", json!({"range": "A1:E5"}));
    assert_eq!(of(&s), (String::new(), vec!["D3:E3".to_owned(), "D5:E5".to_owned()]));
    assert_eq!(hidden(&s), [3, 5]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((of(&s).0, of(&s).1.len()), (style, 4));
}
