//! Clear shows every row that a filter of the sheet hid, also those an Advanced Filter in place hid, whose conditions are in
//! no filter; and Clear and Reapply tell how many rows they changed.
#![allow(clippy::unwrap_used, clippy::panic)]

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// Regions and amounts in A1:B6, conditions beside them in D1:D2, and the cell `at` selected.
fn list(at: &str) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let rows = json!([["Region", "Amount"], ["East", 1], ["West", 2], ["East", 3], ["North", 4], ["East", 5]]);
    run(&mut s, "range.setValues", json!({"range": "A1:B6", "values": rows}));
    run(&mut s, "range.setValues", json!({"range": "D1:D2", "values": [["Region"], ["East"]]}));
    run(&mut s, "select.set", json!({"range": at}));
    s
}

/// The rows hidden, by number.
fn hidden(s: &mut Session) -> Json {
    run(s, "file.inspect", json!({}))["sheets"][0]["hiddenRows"].clone()
}

#[test]
fn clear_shows_what_an_advanced_filter_hid() {
    for buttons in [false, true] {
        let mut s = list("B3");
        if buttons {
            run(&mut s, "data.filter", json!({"range": "A1:B6"}));
        }
        run(&mut s, "row.hide", json!({"rows": "9"}));
        run(&mut s, "data.advancedFilter", json!({"range": "A1:B6", "criteria": "D1:D2"}));
        assert_eq!(hidden(&mut s), json!([3, 5, 9]));
        assert_eq!(run(&mut s, "data.clearFilter", json!({})), json!({"shown": 2, "hidden": 0}));
        assert_eq!(hidden(&mut s), json!([9]), "the one hidden by hand stays (filter buttons: {buttons})");
        assert_eq!(run(&mut s, "data.clearFilter", json!({})), json!({"shown": 0, "hidden": 0}), "nothing left to clear");
        run(&mut s, "edit.undo", json!({}));
        if hidden(&mut s) == json!([9]) {
            run(&mut s, "edit.undo", json!({}));
        }
        assert_eq!(hidden(&mut s), json!([3, 5, 9]), "and undo takes it back");
    }
}

#[test]
fn a_tables_conditions_stay_and_are_applied_again_from_anywhere() {
    let mut s = list("A1");
    run(&mut s, "table.insert", json!({"range": "A1:B6"}));
    let table = run(&mut s, "file.inspect", json!({}))["sheets"][0]["tables"][0]["name"].clone();
    run(&mut s, "data.filterBy", json!({"table": table, "column": "A", "values": ["East"]}));
    // A list of its own under the table, filtered in place, and the cell there.
    run(&mut s, "range.setValues", json!({"range": "A11:A13", "values": [["Region"], ["West"], ["East"]]}));
    run(&mut s, "data.advancedFilter", json!({"range": "A11:A13", "criteria": "D1:D2"}));
    run(&mut s, "select.set", json!({"range": "A13"}));
    assert_eq!(hidden(&mut s), json!([3, 5, 12]));
    assert_eq!(run(&mut s, "data.clearFilter", json!({})), json!({"shown": 1, "hidden": 0}));
    assert_eq!(hidden(&mut s), json!([3, 5]), "the table's filter stays");
    run(&mut s, "cell.set", json!({"cell": "A2", "input": "South"}));
    run(&mut s, "cell.set", json!({"cell": "A3", "input": "East"}));
    assert_eq!(run(&mut s, "data.reapply", json!({})), json!({"shown": 1, "hidden": 1}));
    assert_eq!(hidden(&mut s), json!([2, 5]));
    assert_eq!(run(&mut s, "data.reapply", json!({})), json!({"shown": 0, "hidden": 0}));
}
