use kdm_model::kition_kit::kdm::live_port::LiveRequest;
use kition_sheet_engine::{DocState, Session, Version, io::save_bytes};
use serde_json::json;
fn totals(s: &mut Session) -> [f64; 3] {
    ["B6", "B7", "B8"].map(|cell| s.execute("cell.get", json!({"cell":cell})).unwrap()["value"].as_f64().unwrap())
}

#[test]
fn filtered_rows_and_manually_hidden_rows_have_different_rules() {
    for cmd in ["data.filter", "table.insert"] {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({"range":"A1","values":[["Status","Amount"],["Paid",100],["Void",200],["Paid",50],[],["All","=SUBTOTAL(9,B2:B4)"],["Visible","=SUBTOTAL(109,B2:B4)"],["Sum","=SUM(B2:B4)"]]})).unwrap();
        s.execute(cmd, json!({"range":"A1:B4","header":true})).unwrap();
        assert_eq!(totals(&mut s), [350.0; 3]);
        s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
        assert_eq!(totals(&mut s), [150.0, 150.0, 350.0], "{cmd}");
        let sheet = s.doc().unwrap().wb.active().unwrap();
        assert!(sheet.is_row_filtered(2) && !sheet.is_row_filtered(1));
        let stored = serde_json::to_value(sheet).unwrap();
        assert!(stored.get("filteredRows").is_none() && stored.get("filtered_rows").is_none());
        s.execute("row.hide", json!({"rows":"2"})).unwrap();
        assert_eq!(totals(&mut s), [150.0, 50.0, 350.0]);
        let bytes = save_bytes(&s.doc().unwrap().wb, "sales.xlsx").unwrap();
        let mut r = Session::new();
        r.add_document(DocState::of_file("sales.xlsx", &bytes, "Sales".into()).unwrap());
        r.execute("formula.calculateNow", json!({})).unwrap();
        assert_eq!(totals(&mut r), [150.0, 50.0, 350.0]);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(totals(&mut s), [150.0, 150.0, 350.0]);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(totals(&mut s), [350.0; 3]);
    }
}

#[test]
fn changing_the_filter_key_does_not_apply_the_filter_again() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["State","Amount"],["Paid",100],["Void",200],["Paid",50]]})).unwrap();
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    s.execute("cell.set", json!({"cell":"A3","input":"Paid"})).unwrap();
    s.execute("cell.set", json!({"cell":"B6","input":"=SUBTOTAL(9,B2:B4)"})).unwrap();
    assert!(s.doc().unwrap().wb.active().unwrap().is_row_hidden(2));
    assert_eq!(s.execute("cell.get", json!({"cell":"B6"})).unwrap()["value"], 150.0);
    s.execute("data.reapply", json!({})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell":"B6"})).unwrap()["value"], 350.0);
}

#[test]
fn changing_the_largest_value_does_not_reveal_a_hidden_runner_up() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Amount"],[100],[200],[50],["=SUBTOTAL(9,A2:A4)"]]})).unwrap();
    s.execute("data.filter", json!({"range":"A1:A4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","top":{"count":1}})).unwrap();
    s.execute("cell.set", json!({"cell":"A3","input":"10"})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell":"A5"})).unwrap()["value"], 10.0);
    s.execute("data.reapply", json!({})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell":"A5"})).unwrap()["value"], 100.0);
}

fn total(s: &mut Session) -> f64 {
    s.execute("cell.get", json!({"cell":"B6"})).unwrap()["value"].as_f64().unwrap()
}

/// The session's workbook opened from its KDM state, which holds no results.
fn reopened(s: &mut Session) -> Session {
    let mut r = Session::new();
    let blobs = s.blobs_since(&Version::empty()).unwrap();
    r.open_snapshot(&s.snapshot().unwrap(), blobs).unwrap();
    r
}

#[test]
fn a_row_hidden_by_hand_is_not_taken_for_a_filtered_one() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["State","Amount"],["Paid",10],["Paid",20]]})).unwrap();
    s.execute("cell.set", json!({"cell":"B6","input":"=SUBTOTAL(9,B2:B3)"})).unwrap();
    s.execute("data.filter", json!({"range":"A1:B3"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    s.snapshot().unwrap();
    s.execute("cell.set", json!({"cell":"A3","input":"Void"})).unwrap();
    s.execute("formula.calculateNow", json!({})).unwrap();
    assert_eq!(total(&mut s), 30.0);
    for step in ["edit.undo", "edit.redo"] {
        s.execute(step, json!({})).unwrap();
        assert_eq!(total(&mut s), 30.0, "{step}");
    }
    let window = s.execute("view.newWindow", json!({})).unwrap()["index"].as_u64().unwrap();
    s.set_active(window as usize);
    assert_eq!(total(&mut s), 30.0);
}

#[test]
fn the_rows_a_filter_hid_are_told_by_the_results_of_their_formulas() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["State","Amount"],["Paid",10],["=\"Pa\"&\"id\"",20],["=\"Vo\"&\"id\"",40]]}))
        .unwrap();
    s.execute("cell.set", json!({"cell":"B6","input":"=SUBTOTAL(9,B2:B4)"})).unwrap();
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    assert_eq!(total(&mut s), 30.0);
    assert_eq!(total(&mut reopened(&mut s)), 30.0);
}

#[test]
fn taking_back_another_filter_leaves_a_row_hidden_by_hand_what_it_was() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute(
        "range.setValues",
        json!({"range":"A1","values":[["Status","Amount"],["Paid",100],["Void",200],["Paid",50],[],["All","=SUBTOTAL(9,B2:B4)"],["Visible","=SUBTOTAL(109,B2:B4)"],["Sum","=SUM(B2:B4)"]]}),
    )
    .unwrap();
    s.snapshot().unwrap();
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    assert_eq!(totals(&mut s), [150.0, 50.0, 350.0]);
    s.execute("data.filterBy", json!({"column":"A","values":["Void"]})).unwrap();
    assert_eq!(totals(&mut s), [200.0, 200.0, 350.0]);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(totals(&mut s), [150.0, 50.0, 350.0]);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(totals(&mut s), [200.0, 200.0, 350.0]);
}

#[test]
fn a_row_a_filter_hid_stays_a_filtered_one_until_it_is_shown() {
    for (command, params) in [
        ("table.convertToRange", json!({"table":"Sales"})),
        ("table.filterButton", json!({"table":"Sales","filterButton":false})),
        ("table.headerRow", json!({"table":"Sales","headerRow":false})),
        ("table.resize", json!({"table":"Sales","range":"A1:B2"})),
        ("data.filter", json!({"range":"A1:B4"})),
    ] {
        let mut s = Session::new();
        s.new_workbook();
        s.execute(
            "range.setValues",
            json!({"range":"A1","values":[["Status","Amount"],["Paid",100],["Void",200],["Paid",50],[],["All","=SUBTOTAL(9,B2:B4)"],["Visible","=SUBTOTAL(109,B2:B4)"],["Sum","=SUM(B2:B4)"]]}),
        )
        .unwrap();
        s.execute("table.insert", json!({"range":"A1:B4","header":true,"name":"Sales"})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
        assert_eq!(totals(&mut s), [150.0, 150.0, 350.0], "{command}");
        s.execute(command, params).unwrap();
        assert_eq!(totals(&mut s), [150.0, 150.0, 350.0], "{command}");
        assert_eq!(totals(&mut reopened(&mut s)), [150.0, 150.0, 350.0], "{command}, opened again");
        // Shown and hidden by hand, it is a row a person hid.
        s.execute("row.show", json!({"rows":"2:4"})).unwrap();
        assert_eq!(totals(&mut s), [350.0, 350.0, 350.0], "{command}");
        s.execute("row.hide", json!({"rows":"3"})).unwrap();
        assert_eq!(totals(&mut s), [350.0, 150.0, 350.0], "{command}");
        assert_eq!(totals(&mut reopened(&mut s)), [350.0, 150.0, 350.0], "{command}, opened again");
    }
}

/// Sends what `from` has done since to `to`, a session that holds the same document.
fn send(from: &mut Session, to: &mut Session) {
    let since = to.version().unwrap();
    let blobs = from.blobs_since(&since).unwrap();
    to.add_blobs(&blobs).unwrap();
    let changes = from.export_changes(&since).unwrap();
    to.import_changes(&changes).unwrap();
}

/// What another person sees of the rows under the header: their states and amounts, and which are hidden.
fn rows_seen(s: &mut Session) -> Vec<(serde_json::Value, serde_json::Value, bool)> {
    let mut value = |cell: String| s.execute("cell.get", json!({"cell":cell})).unwrap()["value"].clone();
    let cells: Vec<_> = (2..6).map(|row| (value(format!("A{row}")), value(format!("B{row}")))).collect();
    let sheet = s.active().unwrap().wb.active().unwrap();
    cells.into_iter().zip(1..).map(|((state, amount), row)| (state, amount, sheet.is_row_hidden(row))).collect()
}

/// The amount in the first row under the header.
fn first(s: &mut Session) -> f64 {
    s.execute("cell.get", json!({"cell":"B2"})).unwrap()["value"].as_f64().unwrap()
}

/// Amounts in B2:B4 with a state in A told by `state`, filtered for the paid ones, the first hidden by hand.
fn paid_with_one_hidden(state: impl Fn(u32, f64) -> serde_json::Value) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let rows: Vec<_> = [10.0, 20.0, 0.0].into_iter().zip(2..).map(|(amount, row)| json!([state(row, amount), amount])).collect();
    s.execute("range.setValues", json!({"range":"A1","values":[["State","Amount"], rows[0], rows[1], rows[2]]})).unwrap();
    s.execute("cell.set", json!({"cell":"B6","input":"=SUBTOTAL(9,B2:B4)"})).unwrap();
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    assert_eq!(total(&mut s), 30.0);
    s
}

#[test]
fn a_sort_taken_back_leaves_a_row_hidden_by_hand_what_it_was() {
    let typed = |_: u32, amount: f64| json!(if amount > 0.0 { "Paid" } else { "Void" });
    let formula = |row: u32, _: f64| json!(format!("=IF(B{row}>0,\"Paid\",\"Void\")"));
    // Every state and amount is on another sheet, so a sort leaves each formula as it is written.
    let elsewhere = || {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("sheet.insert", json!({"name":"Data"})).unwrap();
        s.execute("range.setValues", json!({"range":"Data!B2","values":[[10],[20],[0]]})).unwrap();
        s.execute("sheet.activate", json!({"sheet":0})).unwrap();
        s.execute("range.setValues", json!({"range":"A1","values":[["State","Amount"],["","=Data!B2"],["","=Data!B3"],["","=Data!B4"]]})).unwrap();
        s.execute("cell.set", json!({"cell":"B6","input":"=SUBTOTAL(9,B2:B4)"})).unwrap();
        s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
        s.execute("data.filterBy", json!({"column":"B","custom":{"operator":">","value":"0"}})).unwrap();
        s.execute("row.hide", json!({"rows":"2"})).unwrap();
        assert_eq!(total(&mut s), 30.0);
        s
    };
    for (live, mut s) in [
        (false, elsewhere()),
        (true, elsewhere()),
        (false, paid_with_one_hidden(typed)),
        (false, paid_with_one_hidden(formula)),
        (true, paid_with_one_hidden(typed)),
        (true, paid_with_one_hidden(formula)),
    ] {
        // A reopened document, and one that is edited live, whose undo is the document's own.
        let mut s = if live {
            let mut joined = reopened(&mut s);
            LiveRequest::Start(0).through(|key| joined.import_changes(key).map_err(|e| e.to_string()), str::to_owned).unwrap();
            joined
        } else {
            s.snapshot().unwrap();
            s
        };
        s.execute("data.sort", json!({"range":"A2:B4","header":false,"keys":[{"column":"B"}]})).unwrap();
        // The filter runs again: it hides the row without an amount, and shows both that are paid.
        assert_eq!((total(&mut s), first(&mut s)), (30.0, 0.0));
        for (step, amount) in [("edit.undo", 10.0), ("edit.redo", 0.0), ("edit.undo", 10.0)] {
            s.execute(step, json!({})).unwrap();
            assert_eq!((total(&mut s), first(&mut s)), (30.0, amount), "{step}, live: {live}");
        }
    }
}

#[test]
fn a_sort_by_another_person_tells_the_hidden_rows_anew() {
    let mut s = paid_with_one_hidden(|_, amount| json!(if amount > 0.0 { "Paid" } else { "Void" }));
    let mut peer = reopened(&mut s);
    assert_eq!(total(&mut peer), 30.0);
    for (command, params, want) in [
        ("data.sort", json!({"range":"A2:B4","header":false,"keys":[{"column":"B"}]}), (30.0, 0.0)),
        ("edit.undo", json!({}), (30.0, 10.0)),
        ("edit.redo", json!({}), (30.0, 0.0)),
        ("edit.undo", json!({}), (30.0, 10.0)),
        // Another filter, and a row hidden by hand under it.
        ("data.filterBy", json!({"column":"B","custom":{"operator":">","value":"5"}}), (30.0, 10.0)),
        ("row.hide", json!({"rows":"3"}), (30.0, 10.0)),
    ] {
        s.execute(command, params).unwrap();
        send(&mut s, &mut peer);
        assert_eq!([(total(&mut s), first(&mut s)), (total(&mut peer), first(&mut peer))], [want; 2], "{command}");
        let hidden = |s: &Session| (0..5).filter(|row| s.active().unwrap().wb.active().unwrap().is_row_hidden(*row)).collect::<Vec<u32>>();
        assert_eq!(hidden(&s), hidden(&peer), "{command}");
    }
    assert!(peer.active().unwrap().wb.active().unwrap().is_row_hidden(2));
}

#[test]
fn rows_another_person_deletes_leave_a_row_hidden_by_hand_what_it_was() {
    let mut s = Session::new();
    s.new_workbook();
    let rows: Vec<_> = [10, 10, 20, 20, 0].into_iter().zip(2..).map(|(amount, row)| json!([format!("=COUNTIF(B:B,B{row})"), amount])).collect();
    s.execute("range.setValues", json!({"range":"A1","values":[["Times","Amount"], rows[0], rows[1], rows[2], rows[3], rows[4]]})).unwrap();
    s.execute("cell.set", json!({"cell":"D1","input":"=SUBTOTAL(9,B:B)"})).unwrap();
    s.execute("data.filter", json!({"range":"A1:B6"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["2"]})).unwrap();
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    let mut peer = reopened(&mut s);
    s.execute("row.delete", json!({"rows":"3:3"})).unwrap();
    send(&mut s, &mut peer);
    for one in [&mut s, &mut peer] {
        // The amount hidden by hand is the only one of its kind now, which no filter was asked about.
        assert_eq!(one.execute("cell.get", json!({"cell":"A2"})).unwrap()["value"], 1.0);
        assert_eq!(one.execute("cell.get", json!({"cell":"D1"})).unwrap()["value"], 50.0);
    }
}

#[test]
fn a_change_of_another_part_leaves_a_row_hidden_by_hand_what_it_was() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Amount"],[20],[30],[0]]})).unwrap();
    s.execute("cell.set", json!({"cell":"B6","input":"=SUBTOTAL(9,A2:A4)"})).unwrap();
    s.execute("data.filter", json!({"range":"A1:A4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","aboveAverage":true})).unwrap();
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    let mut peer = reopened(&mut s);
    assert_eq!([total(&mut s), total(&mut peer)], [50.0; 2]);
    // The row hidden by hand is below the average now, which no filter was asked about.
    s.execute("cell.set", json!({"cell":"A3","input":"100"})).unwrap();
    send(&mut s, &mut peer);
    s.execute("row.insert", json!({"rows":"1:1"})).unwrap();
    s.execute("sheet.rename", json!({"name":"Orders"})).unwrap();
    send(&mut s, &mut peer);
    for one in [&mut s, &mut peer] {
        assert_eq!(one.execute("cell.get", json!({"cell":"B7"})).unwrap()["value"], 120.0);
    }
    for step in ["edit.undo", "edit.undo"] {
        s.execute(step, json!({})).unwrap();
        send(&mut s, &mut peer);
    }
    assert_eq!([total(&mut s), total(&mut peer)], [120.0; 2]);
}

/// A table Orders in A1:B3 filtered for the paid ones, which hides row 3, and a table Places in D1:E3
/// filtered for North, which row 3 passes. G1 is the total of the orders, G2 that of the staff.
fn two_filters() -> Session {
    let rows = json!([["State", "Amount", "", "Place", "Staff"], ["Paid", 10, "", "North", 1], ["Void", 20, "", "North", 2]]);
    let mut s = sheet_of(rows, "G1", "=SUBTOTAL(9,B2:B3)");
    s.execute("cell.set", json!({"cell":"G2","input":"=SUBTOTAL(9,E2:E3)"})).unwrap();
    s.execute("table.insert", json!({"range":"A1:B3","header":true,"name":"Orders"})).unwrap();
    s.execute("table.insert", json!({"range":"D1:E3","header":true,"name":"Places"})).unwrap();
    s.execute("data.filterBy", json!({"table":"Places","column":"D","values":["North"]})).unwrap();
    s.execute("data.filterBy", json!({"table":"Orders","column":"A","values":["Paid"]})).unwrap();
    assert_eq!([at(&mut s, "G1"), at(&mut s, "G2")], [10.0, 1.0]);
    s
}

#[test]
fn a_filter_that_goes_or_comes_beside_another_changes_no_total() {
    let buttons = |table: &str, on: bool| ("table.filterButton", json!({"table":table,"filterButton":on}));
    for steps in [
        vec![("table.convertToRange", json!({"table":"Orders"}))],
        vec![("table.headerRow", json!({"table":"Orders","headerRow":false}))],
        vec![("table.resize", json!({"table":"Orders","range":"A1:B2"}))],
        vec![buttons("Orders", false), buttons("Orders", true)],
        vec![buttons("Places", false), buttons("Orders", false), buttons("Places", true)],
        // Edited to pass, and the filter not run again: the row is as hidden as before.
        vec![("cell.set", json!({"cell":"A3","input":"Paid"})), buttons("Places", false)],
        vec![("edit.clearAll", json!({"range":"D1:E3"}))],
    ] {
        let mut s = two_filters();
        let mut peer = reopened(&mut s);
        for (command, params) in steps {
            s.execute(command, params).unwrap();
            assert!(s.doc().unwrap().wb.sheets[0].is_row_hidden(2), "{command}");
            assert_eq!(at(&mut s, "G1"), 10.0, "{command}");
            send(&mut s, &mut peer);
            assert_eq!(at(&mut peer, "G1"), 10.0, "{command}, another person");
        }
        assert_eq!(at(&mut reopened(&mut s), "G1"), 10.0);
    }
}

#[test]
fn a_row_that_becomes_a_totals_row_stays_a_filtered_one() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute(
        "range.setValues",
        json!({"range":"A1","values":[["State","Amount","","Place","Staff"],["Paid",10,"","North",1],["Void",20,"","North",2]]}),
    )
    .unwrap();
    s.execute("cell.set", json!({"cell":"B6","input":"=SUBTOTAL(9,E2:E3)"})).unwrap();
    s.execute("table.insert", json!({"range":"A1:B3","header":true,"name":"Orders"})).unwrap();
    s.execute("table.insert", json!({"range":"D1:E3","header":true,"name":"Places"})).unwrap();
    s.execute("table.totalRow", json!({"table":"Orders","totalRow":true})).unwrap();
    s.execute("data.filterBy", json!({"table":"Places","column":"D","values":["North"]})).unwrap();
    s.execute("data.filterBy", json!({"table":"Orders","column":"A","values":["Paid"]})).unwrap();
    let mut peer = reopened(&mut s);
    assert_eq!([total(&mut s), total(&mut peer)], [1.0; 2]);
    s.execute("table.resize", json!({"table":"Orders","range":"A1:B3"})).unwrap();
    send(&mut s, &mut peer);
    assert_eq!([total(&mut s), total(&mut peer)], [1.0; 2]);
    s.execute("row.show", json!({"rows":"2:4"})).unwrap();
    send(&mut s, &mut peer);
    assert_eq!([total(&mut s), total(&mut peer)], [3.0; 2]);
}

#[test]
fn a_table_that_grows_over_a_row_hidden_by_hand_leaves_it_so() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["State","Amount"],["Paid",10],["Void",20]]})).unwrap();
    s.execute("cell.set", json!({"cell":"B6","input":"=SUBTOTAL(9,B2:B3)"})).unwrap();
    s.execute("table.insert", json!({"range":"A1:B2","header":true,"name":"Orders"})).unwrap();
    s.execute("data.filterBy", json!({"table":"Orders","column":"A","values":["Paid"]})).unwrap();
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    let mut peer = reopened(&mut s);
    s.execute("table.resize", json!({"table":"Orders","range":"A1:B3"})).unwrap();
    send(&mut s, &mut peer);
    assert_eq!([total(&mut s), total(&mut peer)], [30.0; 2]);
}

#[test]
fn a_column_deleted_beside_or_before_the_filtered_one_changes_no_row() {
    for column in ["A", "C"] {
        let mut s = Session::new();
        s.new_workbook();
        s.execute(
            "range.setValues",
            json!({"range":"A1","values":[["Code","Amount","Note"],["a",20,"x"],["b",30,"y"],["c",0,"z"],[],["","","","=SUBTOTAL(9,B2:B4)"]]}),
        )
        .unwrap();
        s.execute("data.filter", json!({"range":"A1:C4"})).unwrap();
        s.execute("data.filterBy", json!({"column":"B","aboveAverage":true})).unwrap();
        s.execute("row.hide", json!({"rows":"2"})).unwrap();
        let mut peer = reopened(&mut s);
        // The row hidden by hand is below the average now, which no filter was asked about.
        s.execute("cell.set", json!({"cell":"B3","input":"100"})).unwrap();
        send(&mut s, &mut peer);
        s.execute("column.delete", json!({"cols":format!("{column}:{column}")})).unwrap();
        send(&mut s, &mut peer);
        for one in [&mut s, &mut peer] {
            assert_eq!(one.execute("cell.get", json!({"cell":"C6"})).unwrap()["value"], 120.0, "{column}");
        }
    }
}

#[test]
fn a_row_hidden_by_hand_that_is_edited_stays_so_for_another_person() {
    // The edit is all, or another row is hidden by hand after it, sent with it or later.
    for (more, together) in [(false, false), (true, false), (true, true)] {
        let mut s = paid_with_one_hidden(|_, amount| json!(if amount > 0.0 { "Paid" } else { "Void" }));
        let mut peer = reopened(&mut s);
        assert_eq!([total(&mut s), total(&mut peer)], [30.0; 2]);
        s.execute("cell.set", json!({"cell":"A2","input":"Late"})).unwrap();
        if !together {
            send(&mut s, &mut peer);
            assert_eq!([total(&mut s), total(&mut peer)], [30.0; 2]);
        }
        if more {
            s.execute("row.hide", json!({"rows":"3"})).unwrap();
        }
        send(&mut s, &mut peer);
        let rows = rows_seen(&mut peer);
        assert_eq!(rows, rows_seen(&mut s));
        assert_eq!((&rows[0], &rows[1]), (&(json!("Late"), json!(10.0), true), &(json!("Paid"), json!(20.0), more)));
        assert_eq!([total(&mut s), total(&mut peer)], [30.0; 2], "another: {more}, together: {together}");
    }
}

#[test]
fn cells_another_person_deletes_leave_the_rows_hidden_by_hand_what_they_were() {
    // After it a paid record is in a hidden row, or the hidden rows are the ones that fail the filter.
    for (by_hand, hidden) in [("3:4", [false, true, true]), ("4", [false, false, true])] {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({"range":"A1","values":[["State","Amount"],["Paid",10],["Paid",20],["Paid",30],["Void",40]]})).unwrap();
        s.execute("cell.set", json!({"cell":"D1","input":"=SUBTOTAL(9,B2:B5)"})).unwrap();
        s.execute("data.filter", json!({"range":"A1:B5"})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
        s.execute("row.hide", json!({"rows":by_hand})).unwrap();
        let mut peer = reopened(&mut s);
        // Each record moves up a row, and the rows stay hidden as they are: no filter runs.
        s.execute("cell.delete", json!({"range":"A2:B2","shift":"up"})).unwrap();
        send(&mut s, &mut peer);
        let rows = rows_seen(&mut peer);
        assert_eq!(rows, rows_seen(&mut s));
        for ((_, amount, is_hidden), want) in rows.iter().zip([20.0, 30.0, 40.0].into_iter().zip(hidden)) {
            assert_eq!((amount.as_f64(), *is_hidden), (Some(want.0), want.1), "{by_hand}");
        }
        for one in [&mut s, &mut peer] {
            assert_eq!(one.execute("cell.get", json!({"cell":"D1"})).unwrap()["value"], 90.0, "{by_hand}");
        }
    }
}

#[test]
fn a_filter_that_another_person_moves_to_another_column_hides_no_row() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Id","State","Amount"],[1,"Paid",10],[2,"Paid",20]]})).unwrap();
    s.execute("cell.set", json!({"cell":"E1","input":"=SUBTOTAL(9,C2:C3)"})).unwrap();
    s.execute("table.insert", json!({"range":"B1:C3","header":true,"name":"Orders"})).unwrap();
    s.execute("data.filterBy", json!({"table":"Orders","column":"B","values":["Paid"]})).unwrap();
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    let mut peer = reopened(&mut s);
    s.execute("table.resize", json!({"table":"Orders","range":"A1:C3"})).unwrap();
    send(&mut s, &mut peer);
    assert_eq!(rows_seen(&mut peer), rows_seen(&mut s));
    for one in [&mut s, &mut peer] {
        assert!(one.active().unwrap().wb.active().unwrap().is_row_hidden(2));
        assert_eq!(one.execute("cell.get", json!({"cell":"E1"})).unwrap()["value"], 30.0);
    }
}

#[test]
fn a_filter_taken_back_live_leaves_a_row_hidden_by_hand_what_it_was() {
    for (command, params, between) in [("data.clearFilter", json!({}), 155.0), ("data.sortAscending", json!({"range":"A1:A5","column":"A"}), 100.0)] {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({"range":"A1","values":[["Amount"],[25],[30],[35],[0]]})).unwrap();
        s.execute("cell.set", json!({"cell":"C1","input":"=SUBTOTAL(9,A2:A5)"})).unwrap();
        s.execute("data.filter", json!({"range":"A1:A5"})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","aboveAverage":true})).unwrap();
        s.execute("row.hide", json!({"rows":"2"})).unwrap();
        let mut live = reopened(&mut s);
        LiveRequest::Start(0).through(|key| live.import_changes(key).map_err(|e| e.to_string()), str::to_owned).unwrap();
        // Two rows are below the average now, one of them in view: the filter was not asked about it.
        live.execute("cell.set", json!({"cell":"A4","input":"100"})).unwrap();
        for (step, params, want) in [(command, params, between), ("edit.undo", json!({}), 155.0)] {
            live.execute(step, params).unwrap();
            assert_eq!(live.execute("cell.get", json!({"cell":"C1"})).unwrap()["value"], want, "{command}, {step}");
        }
        assert_eq!(live.execute("cell.get", json!({"cell":"A2"})).unwrap()["value"], 25.0);
        let hidden = [1, 2, 3, 4].map(|row| live.active().unwrap().wb.active().unwrap().is_row_hidden(row));
        assert_eq!(hidden, [true, false, false, true], "{command}");
    }
}

#[test]
fn rows_another_person_hides_by_hand_count_while_no_filter_can_have_hidden_them() {
    // A row that fails is still in view, or one that does not is hidden, with it or before it.
    let cases: [(&[&str], &[&str]); 3] = [(&["A2", "A3"], &["3:3"]), (&["A3"], &["2:3"]), (&["A3"], &["2:2", "3:3"])];
    for (late, hides) in cases {
        for each_step_is_sent in [true, false] {
            let mut s = paid_with_one_hidden(|_, amount| json!(if amount > 0.0 { "Paid" } else { "Void" }));
            s.execute("row.show", json!({"rows":"2"})).unwrap();
            let mut peer = reopened(&mut s);
            let edits = late.iter().map(|cell| ("cell.set", json!({"cell":cell,"input":"Late"})));
            let steps: Vec<_> = edits.chain(hides.iter().map(|rows| ("row.hide", json!({"rows":rows})))).collect();
            for (command, parameters) in steps {
                s.execute(command, parameters).unwrap();
                if each_step_is_sent {
                    send(&mut s, &mut peer);
                }
            }
            send(&mut s, &mut peer);
            for one in [&mut s, &mut peer] {
                for cell in ["A2", "A3"] {
                    let state = if late.contains(&cell) { "Late" } else { "Paid" };
                    assert_eq!(one.execute("cell.get", json!({"cell":cell})).unwrap()["value"], state, "{hides:?}");
                }
                let hidden = [1, 2, 3].map(|row| one.active().unwrap().wb.active().unwrap().is_row_hidden(row));
                assert_eq!(hidden, [hides[0].starts_with('2'), true, true], "{hides:?}");
                assert_eq!(total(one), 30.0, "{hides:?}, each step sent: {each_step_is_sent}");
            }
        }
    }
}

/// The sheet of `rows` from A1 with a filter on it, its total in `at` over the last column.
fn sheet_of(rows: serde_json::Value, at: &str, total: &str) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":rows})).unwrap();
    s.execute("cell.set", json!({"cell":at,"input":total})).unwrap();
    s
}

fn at(s: &mut Session, cell: &str) -> f64 {
    s.execute("cell.get", json!({"cell":cell})).unwrap()["value"].as_f64().unwrap()
}

#[test]
fn a_row_hidden_by_hand_counts_where_the_filter_would_hide_the_same_rows() {
    // Edited to fail and then hidden by hand: the rows are hidden as after the filter runs again.
    let mut s = sheet_of(json!([["State", "Amount"], ["Paid", 10], ["Paid", 20], ["Void", 40]]), "D1", "=SUBTOTAL(9,B2:B4)");
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    let mut peer = reopened(&mut s);
    s.execute("cell.set", json!({"cell":"A3","input":"Late"})).unwrap();
    send(&mut s, &mut peer);
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    send(&mut s, &mut peer);
    assert_eq!([at(&mut s, "D1"), at(&mut peer, "D1"), at(&mut reopened(&mut s), "D1")], [30.0; 3]);
    peer.execute("data.reapply", json!({})).unwrap();
    send(&mut peer, &mut s);
    assert_eq!([at(&mut s, "D1"), at(&mut peer, "D1"), at(&mut reopened(&mut s), "D1")], [10.0; 3]);
    // Shown, with the hidden row beside it, and hidden again by hand.
    s.execute("row.show", json!({"rows":"4"})).unwrap();
    s.execute("row.hide", json!({"rows":"4"})).unwrap();
    send(&mut s, &mut peer);
    assert_eq!([at(&mut s, "D1"), at(&mut peer, "D1"), at(&mut reopened(&mut s), "D1")], [70.0; 3]);
}

#[test]
fn a_table_resized_to_the_left_keeps_what_hid_its_rows() {
    let rows = json!([["Old", "State", "Amount"], ["Yes", "Yes", 10], ["No", "Yes", 20], ["Yes", "Yes", 30], ["Yes", "No", 40]]);
    let mut s = sheet_of(rows, "E1", "=SUBTOTAL(9,C2:C5)");
    s.execute("table.insert", json!({"range":"B1:C5","header":true,"name":"Orders"})).unwrap();
    s.execute("data.filterBy", json!({"table":"Orders","column":"B","values":["Yes"]})).unwrap();
    s.execute("row.hide", json!({"rows":"3:4"})).unwrap();
    let mut peer = reopened(&mut s);
    s.execute("table.resize", json!({"table":"Orders","range":"A1:C5"})).unwrap();
    send(&mut s, &mut peer);
    assert_eq!([at(&mut s, "E1"), at(&mut peer, "E1")], [60.0; 2]);
}

#[test]
fn a_live_undo_and_a_copy_of_the_sheet_keep_what_hid_each_row() {
    for (command, params) in [("data.clearFilter", json!({})), ("data.sortAscending", json!({"range":"A1:A5","column":"A"}))] {
        let mut s = sheet_of(json!([["Amount"], [25], [30], [35], [0]]), "C1", "=SUBTOTAL(9,A2:A5)");
        s.execute("cell.set", json!({"cell":"C2","input":"=SUBTOTAL(2,A2:A5)"})).unwrap();
        s.execute("data.filter", json!({"range":"A1:A5"})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","aboveAverage":true})).unwrap();
        s.execute("row.hide", json!({"rows":"2:3"})).unwrap();
        let mut live = reopened(&mut s);
        LiveRequest::Start(0).through(|key| live.import_changes(key).map_err(|e| e.to_string()), str::to_owned).unwrap();
        live.execute("cell.set", json!({"cell":"A4","input":"50"})).unwrap();
        live.execute(command, params).unwrap();
        live.execute("edit.undo", json!({})).unwrap();
        assert_eq!([at(&mut live, "C1"), at(&mut live, "C2")], [105.0, 3.0], "{command}");
        let mut peer = reopened(&mut live);
        live.execute("sheet.move", json!({"to":1,"copy":true})).unwrap();
        send(&mut live, &mut peer);
        for one in [&mut live, &mut peer] {
            let copy = one.active().unwrap().wb.sheets[1].name.clone();
            assert_eq!([at(one, &format!("'{copy}'!C1")), at(one, &format!("'{copy}'!C2"))], [105.0, 3.0], "{command}");
        }
    }
}

#[test]
fn a_table_that_is_cleared_or_loses_cells_leaves_the_rows_what_they_were() {
    for (command, params) in [("edit.clearAll", json!({"range":"A1:B3"})), ("cell.delete", json!({"range":"A3:B3","shift":"up"}))] {
        let mut s = two_filters();
        s.execute(command, params).unwrap();
        assert!(s.doc().unwrap().wb.sheets[0].is_row_hidden(2), "{command}");
        assert_eq!([at(&mut s, "G2"), at(&mut reopened(&mut s), "G2")], [1.0; 2], "{command}");
    }
}

#[test]
fn a_file_that_says_what_hid_a_row_is_not_asked_its_criteria() {
    let mut s = two_filters();
    s.execute("row.show", json!({"rows":"2:4"})).unwrap();
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    assert_eq!(at(&mut s, "G1"), 30.0);
    for (name, want) in [("book.json", 30.0), ("book.ksheet", 30.0), ("book.xlsx", 10.0)] {
        let bytes = if name.ends_with("ksheet") { s.ksheet_bytes().unwrap() } else { save_bytes(&s.doc().unwrap().wb, name).unwrap() };
        let mut r = Session::new();
        r.add_document(DocState::of_file(name, &bytes, "Book".into()).unwrap());
        r.execute("formula.calculateNow", json!({})).unwrap();
        assert_eq!(at(&mut r, "G1"), want, "{name}");
    }
}

/// The workbook of `s` as an `.xlsx` that lacks the results of its formulas.
fn without_results(s: &Session) -> Vec<u8> {
    let mut wb = s.doc().unwrap().wb.as_ref().clone();
    for sheet in &mut wb.sheets {
        let sheet = std::sync::Arc::make_mut(sheet);
        let formulas: Vec<_> = sheet.cells.iter().filter(|(_, cell)| cell.formula.is_some()).map(|(at, _)| at).collect();
        for at in formulas {
            sheet.cells.get_mut(at).unwrap().value = Default::default();
        }
    }
    save_bytes(&wb, "book.xlsx").unwrap()
}

#[test]
fn a_criterion_on_a_total_of_filtered_rows_is_asked_after_them() {
    let mut s = sheet_of(json!([["State", "Amount"], ["Paid", 10], ["Void", 20]]), "D1", "=SUBTOTAL(9,B2:B3)");
    s.execute("data.filter", json!({"range":"A1:B3"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    s.execute("sheet.insert", json!({"name":"More"})).unwrap();
    s.execute("range.setValues", json!({"range":"A1","values":[["Total","Amount"],["=SUBTOTAL(9,Sheet1!B2:B3)",100],[30,200]]})).unwrap();
    s.execute("cell.set", json!({"cell":"D1","input":"=SUBTOTAL(9,B2:B3)"})).unwrap();
    s.execute("data.filter", json!({"range":"A1:B3"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["30"]})).unwrap();
    assert_eq!(at(&mut s, "D1"), 200.0);
    let mut r = Session::new();
    r.add_document(DocState::of_file("book.xlsx", &without_results(&s), "Book".into()).unwrap());
    r.execute("formula.calculateNow", json!({})).unwrap();
    assert_eq!([at(&mut r, "D1"), at(&mut r, "Sheet1!D1")], [200.0, 10.0]);
}

#[test]
fn an_xlsx_beside_its_document_leaves_what_hid_each_row() {
    let mut s = two_filters();
    s.execute("row.show", json!({"rows":"2:4"})).unwrap();
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    let bytes = save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap();
    let snapshot = s.snapshot().unwrap();
    let blobs = s.blobs_since(&Version::empty()).unwrap();
    let mut r = Session::new();
    r.open_with_kdm_state("book.xlsx", &bytes, &snapshot, blobs).unwrap();
    assert_eq!(at(&mut r, "G1"), 30.0);
}

#[test]
fn a_height_of_zero_hides_a_row_by_hand() {
    let mut s = two_filters();
    s.execute("cell.set", json!({"cell":"G3","input":"=SUBTOTAL(109,B2:B3)"})).unwrap();
    s.execute("row.show", json!({"rows":"2:4"})).unwrap();
    let mut peer = reopened(&mut s);
    for (height, want) in [(0, [30.0, 10.0]), (20, [30.0, 30.0])] {
        s.execute("row.setHeight", json!({"rows":"3","height":height})).unwrap();
        send(&mut s, &mut peer);
        for one in [&mut s, &mut peer] {
            assert_eq!([at(one, "G1"), at(one, "G3")], want, "{height}");
        }
    }
}

#[test]
fn a_mark_left_on_a_row_in_view_says_nothing_of_how_it_is_hidden_next() {
    for (command, params) in
        [("row.hide", json!({"rows":"3"})), ("row.setHeight", json!({"rows":"3","height":0})), ("data.hideDetail", json!({"rows":"3"}))]
    {
        let mut s = two_filters();
        s.execute("data.group", json!({"rows":"3"})).unwrap();
        let mut wb = s.doc().unwrap().wb.as_ref().clone();
        let line = std::sync::Arc::make_mut(&mut wb.sheets[0]).rows.get_mut(&2).unwrap();
        assert!(line.filtered);
        line.hidden = false;
        let mut s = Session::new();
        s.add_document(DocState::of_file("book.json", &save_bytes(&wb, "book.json").unwrap(), "Book".into()).unwrap());
        s.execute(command, params).unwrap();
        assert_eq!(at(&mut s, "G1"), 30.0, "{command}");
    }
}

#[test]
fn an_advanced_filter_hides_rows_as_a_filter_does() {
    let mut s = sheet_of(json!([["State", "Amount"], ["Paid", 10], ["Void", 20]]), "G1", "=SUBTOTAL(9,B2:B3)");
    s.execute("range.setValues", json!({"range":"D1","values":[["State"],["Paid"]]})).unwrap();
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    s.execute("data.advancedFilter", json!({"range":"A1:B3","criteria":"D1:D2"})).unwrap();
    assert_eq!([at(&mut s, "G1"), at(&mut reopened(&mut s), "G1")], [10.0; 2]);
    s.execute("row.show", json!({"rows":"2:4"})).unwrap();
    assert_eq!(at(&mut s, "G1"), 30.0);
}

#[test]
fn an_import_without_the_engine_tells_a_filtered_row_too() {
    let s = two_filters();
    let bytes = save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap();
    let blobs = kdm_model::kition_kit::session::MemoryBlobs::default();
    let actor = kdm_model::kition_kit::kdm::ActorId::from_u64(7).unwrap();
    let imported = kdm_model::kition_kit::session::KitSession::<kdm_model::SheetModel>::import("book.xlsx", &bytes, Box::new(blobs), actor).unwrap();
    let sheet = &imported.model().workbook.sheets[0];
    assert!(sheet.is_row_filtered(2) && !sheet.is_row_filtered(1));
    assert_eq!(sheet.value(kition_sheet_engine::core::CellRef::new(0, 6)).as_f64(), Some(10.0));
}

/// The sheet of `rows` with a total of B in D1, filtered in A for `values`.
fn filtered_for(rows: serde_json::Value, values: serde_json::Value) -> Session {
    let last = rows.as_array().unwrap().len();
    let mut s = sheet_of(rows, "D1", &format!("=SUBTOTAL(9,B2:B{last})"));
    s.execute("data.filter", json!({"range":format!("A1:B{last}")})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":values})).unwrap();
    s
}

fn opened(bytes: &[u8]) -> Session {
    let mut r = Session::new();
    r.add_document(DocState::of_file("book.xlsx", bytes, "Book".into()).unwrap());
    r.execute("formula.calculateNow", json!({})).unwrap();
    r
}

#[test]
fn criteria_that_hang_on_each_other_are_asked_until_they_agree() {
    let rows = json!([["State", "Amount"], [0, 1], ["=SUBTOTAL(9,B2)", 1], ["=SUBTOTAL(9,B3)", 1], [1, 1]]);
    let mut s = filtered_for(rows, json!(["1"]));
    for _ in 0..3 {
        s.execute("data.reapply", json!({})).unwrap();
    }
    assert_eq!(at(&mut s, "D1"), 1.0);
    assert_eq!(at(&mut opened(&without_results(&s)), "D1"), 1.0);
}

#[test]
fn a_criterion_on_a_result_that_spills_leaves_a_row_hidden_by_hand() {
    let mut s = filtered_for(json!([["State", "Amount"], ["=SEQUENCE(2)", 10], [null, 20]]), json!(["1", "2"]));
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    assert_eq!(at(&mut s, "D1"), 30.0);
    assert_eq!(at(&mut opened(&save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap()), "D1"), 30.0);
}

#[test]
fn a_criterion_reads_the_results_the_file_holds() {
    let mut s = filtered_for(json!([["State", "Amount", "Now"], ["=C2", 10, 1], ["=1", 20]]), json!(["1"]));
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    let mut wb = s.doc().unwrap().wb.as_ref().clone();
    let sheet = std::sync::Arc::make_mut(&mut wb.sheets[0]);
    let cell = |at: &str| kition_sheet_engine::core::CellRef::parse(at).unwrap();
    // Changed since, in a workbook that is not calculated on opening; and a result that is not there.
    sheet.cells.get_mut(cell("C2")).unwrap().value = 0.0.into();
    sheet.cells.get_mut(cell("A3")).unwrap().value = Default::default();
    kition_sheet_engine::calc::filter::mark_filtered(&mut wb, Vec::new());
    assert!(wb.sheets[0].is_row_hidden(1) && !wb.sheets[0].is_row_filtered(1));
}

#[test]
fn a_json_beside_its_document_that_says_another_mark_is_another_file() {
    let mut s = two_filters();
    let mut wb = s.doc().unwrap().wb.as_ref().clone();
    std::sync::Arc::make_mut(&mut wb.sheets[0]).rows.get_mut(&2).unwrap().filtered = false;
    let snapshot = s.snapshot().unwrap();
    let blobs = s.blobs_since(&Version::empty()).unwrap();
    let mut r = Session::new();
    r.open_with_kdm_state("book.json", &save_bytes(&wb, "book.json").unwrap(), &snapshot, blobs).unwrap();
    assert_eq!(at(&mut r, "G1"), 30.0);
}

#[test]
fn a_criterion_reads_results_where_the_sheet_shows_its_formulas() {
    let mut s = filtered_for(json!([["State", "Amount"], ["=\"Paid\"", 10], ["Paid", 20]]), json!(["Paid"]));
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    for criterion in [json!({"values":["Paid"]}), json!({"custom":{"operator":"=","value":"Paid"}})] {
        let mut params = json!({"column":"A"});
        params.as_object_mut().unwrap().extend(criterion.as_object().unwrap().clone());
        s.execute("data.filterBy", params).unwrap();
        s.execute("row.hide", json!({"rows":"2"})).unwrap();
        s.execute("formula.showFormulas", json!({})).unwrap();
        assert!(s.doc().unwrap().wb.sheets[0].show_formulas);
        assert_eq!(at(&mut opened(&save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap()), "D1"), 30.0, "{criterion}");
        s.execute("formula.showFormulas", json!({})).unwrap();
    }
}

#[test]
fn a_criterion_on_the_text_of_a_formula_leaves_a_row_hidden_by_hand() {
    let mut s = filtered_for(json!([["State", "Amount", "", "", 1], ["=E1+1", 10], ["Paid", 20], ["Void", 0]]), json!(["Paid"]));
    s.execute("formula.showFormulas", json!({})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid","=E1+1"]})).unwrap();
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    let mut r = opened(&save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap());
    let sheet = r.doc().unwrap().wb.sheets[0].clone();
    assert!(!sheet.is_row_filtered(1) && sheet.is_row_filtered(3));
    r.execute("formula.showFormulas", json!({})).unwrap();
    assert_eq!(at(&mut r, "D1"), 30.0);
}

#[test]
fn a_criterion_on_an_error_the_file_holds_leaves_a_row_hidden_by_hand() {
    let mut s = filtered_for(json!([["State", "Amount", "", "", "x"], ["=E1+1", 10], ["Paid", 20], ["Void", 0]]), json!(["Paid", "#VALUE!"]));
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    let mut wb = s.doc().unwrap().wb.as_ref().clone();
    // Changed in a workbook that is calculated by hand: the result is that of before.
    std::sync::Arc::make_mut(&mut wb.sheets[0]).cells.get_mut(kition_sheet_engine::core::CellRef::new(0, 4)).unwrap().value = 1.0.into();
    kition_sheet_engine::calc::filter::mark_filtered(&mut wb, Vec::new());
    assert!(!wb.sheets[0].is_row_filtered(1) && wb.sheets[0].is_row_filtered(3));
}

#[test]
fn a_criterion_on_an_error_a_file_has_no_word_for_is_calculated() {
    let mut s = filtered_for(json!([["State", "Amount"], ["=SEQUENCE(2)", 10], ["Paid", 20]]), json!(["Paid", "#SPILL!"]));
    assert_eq!(at(&mut s, "D1"), 30.0);
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    assert_eq!(at(&mut opened(&save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap()), "D1"), 30.0);
}

#[test]
fn criteria_that_hang_on_each_other_by_a_name_or_in_a_long_chain_agree() {
    let named = json!([["State", "Amount"], [0, 1], ["=KeepRow", 10], [1, 20]]);
    let mut chain = vec![json!(["State", "Amount"]), json!([0, 1])];
    chain.extend((3..=101).map(|row| json!([format!("=SUBTOTAL(9,B{})", row - 1), 1])));
    chain.extend([json!(["=1-SUBTOTAL(9,B101)", 10]), json!([1, 20])]);
    for (rows, hidden, total) in [(named, "2:3", "=SUBTOTAL(9,B3:B4)"), (json!(chain), "2:102", "=SUBTOTAL(9,B102:B103)")] {
        let last = rows.as_array().unwrap().len();
        let mut s = sheet_of(rows, "D1", total);
        s.execute("name.define", json!({"name":"KeepRow","refersTo":"=1-SUBTOTAL(9,Sheet1!$B$2)"})).unwrap();
        s.execute("data.filter", json!({"range":format!("A1:B{last}")})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","values":["1"]})).unwrap();
        s.execute("row.show", json!({"rows":format!("2:{last}")})).unwrap();
        s.execute("row.hide", json!({"rows":hidden})).unwrap();
        assert_eq!(at(&mut opened(&without_results(&s)), "D1"), 30.0, "{hidden}");
    }
}

#[test]
fn a_filter_on_results_that_spill_reads_all_of_them() {
    let rows = json!([["Rank", "Late", "Amount"], ["=SEQUENCE(3)", 0, 5], [null, "=SUBTOTAL(2,C2)", 10], [null, 0, 20]]);
    for (by_hand, first, want) in [(false, 5, 30.0), (true, 0, 30.0)] {
        let mut s = sheet_of(rows.clone(), "E1", "=SUBTOTAL(9,C2:C4)");
        s.execute("cell.set", json!({"cell":"C2","input":first.to_string()})).unwrap();
        s.execute("data.filter", json!({"range":"A1:C4"})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","top":{"count":2}})).unwrap();
        if by_hand {
            s.execute("data.filterBy", json!({"column":"B","values":["0"]})).unwrap();
            s.execute("row.hide", json!({"rows":"3"})).unwrap();
        }
        assert_eq!(at(&mut s, "E1"), want, "{by_hand}");
        assert_eq!(at(&mut opened(&save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap()), "E1"), want, "{by_hand}, opened again");
    }
}

#[test]
fn a_formula_that_turns_its_own_row_over_leaves_it_hidden_by_hand() {
    let mut s = filtered_for(json!([["State", "Amount"], ["=SEQUENCE(2,1,1,B3)", 10], [null, 1]]), json!(["1"]));
    s.execute("cell.set", json!({"cell":"A2","input":"=SEQUENCE(2,1,1,SUBTOTAL(9,B3))"})).unwrap();
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    assert!(!opened(&without_results(&s)).doc().unwrap().wb.sheets[0].is_row_filtered(2));
}

#[test]
fn a_result_that_spilled_from_what_has_changed_since_is_that_of_the_file() {
    let mut s = filtered_for(json!([["State", "Amount", "", "", "=F1", 1], ["=SEQUENCE(2,1,1,E1)", 10], [null, 20]]), json!(["1", "2"]));
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    let mut wb = s.doc().unwrap().wb.as_ref().clone();
    // Changed in a workbook that is calculated by hand: E1 is the result of before.
    std::sync::Arc::make_mut(&mut wb.sheets[0]).cells.get_mut(kition_sheet_engine::core::CellRef::new(0, 5)).unwrap().value = 2.0.into();
    assert_eq!(at(&mut opened(&save_bytes(&wb, "book.xlsx").unwrap()), "D1"), 30.0);
}

#[test]
fn marks_that_go_round_are_none() {
    let rows = json!([["State", "Amount"], ["=3-SUBTOTAL(2,B2,B4)", 2], ["=1+SUBTOTAL(2,B4)", 1], ["=SUBTOTAL(9,B2:B4)", -1]]);
    let mut s = filtered_for(rows, json!(["2", "3"]));
    s.execute("cell.set", json!({"cell":"D1","input":"=SUBTOTAL(9,B3)"})).unwrap();
    s.execute("row.show", json!({"rows":"2:4"})).unwrap();
    s.execute("row.hide", json!({"rows":"2:4"})).unwrap();
    assert_eq!(at(&mut opened(&without_results(&s)), "D1"), 1.0);
}

#[test]
fn a_filter_hides_rows_without_a_value_too() {
    let rows = json!([["State", "Amount", "", "", "", "=TODAY()"], ["=\"Pa\"&\"id\"", 10], [null, 20], ["Void", 40], [null, 80]]);
    let mut s = filtered_for(rows, json!(["Paid"]));
    assert_eq!(at(&mut s, "D1"), 10.0);
    for bytes in [save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap(), without_results(&s)] {
        assert_eq!(at(&mut opened(&bytes), "D1"), 10.0);
    }
}

#[test]
fn a_criterion_on_a_colour_that_a_rule_may_give_tells_nothing() {
    for ruled in [true, false] {
        let mut s = sheet_of(json!([["Size", "Amount"], [0, 0], [1, 10], [2, 20]]), "D1", "=SUBTOTAL(9,B2:B4)");
        s.execute("format.set", json!({"range":"A4","style":{"fill":{"color":{"rgb":"#FF0000"}}}})).unwrap();
        if ruled {
            let rule = json!({"kind":"cellValue","operator":"greaterThan","value":"0","style":{"fill":{"color":{"rgb":"#FF0000"}}}});
            s.execute("conditionalFormat.apply", json!({"range":"A2:A4","rule":rule})).unwrap();
        }
        s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
        let red = s.doc().unwrap().wb.sheets[0].style_id(kition_sheet_engine::core::CellRef::new(3, 0));
        let criterion = kition_sheet_engine::model::FilterCriterion::FillColor(s.doc().unwrap().wb.styles.get(red).fill.fg);
        s.execute("data.filterBy", json!({"cell":"A1","criterion":criterion})).unwrap();
        s.execute("row.show", json!({"rows":"2:4"})).unwrap();
        s.execute("row.hide", json!({"rows":"2:3"})).unwrap();
        let want = if ruled { 30.0 } else { 20.0 };
        assert_eq!(at(&mut opened(&save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap()), "D1"), want, "{ruled}");
    }
}

#[test]
fn a_cell_that_nothing_filled_when_the_file_was_saved_is_blank() {
    let mut s = filtered_for(json!([["State", "Amount", "", "", "Pending"], ["=SEQUENCE(E1)", 0], [null, 10], [null, 20]]), json!([]));
    s.execute("data.filterBy", json!({"column":"A","values":[],"blanks":true})).unwrap();
    s.execute("row.show", json!({"rows":"2:4"})).unwrap();
    s.execute("row.hide", json!({"rows":"2:3"})).unwrap();
    assert_eq!(at(&mut s, "D1"), 30.0);
    let mut wb = s.doc().unwrap().wb.as_ref().clone();
    // Changed in a workbook that is calculated by hand.
    std::sync::Arc::make_mut(&mut wb.sheets[0]).cells.get_mut(kition_sheet_engine::core::CellRef::new(0, 4)).unwrap().value = 2.0.into();
    assert_eq!(at(&mut opened(&save_bytes(&wb, "book.xlsx").unwrap()), "D1"), 30.0);
}

#[test]
fn a_filter_for_blanks_shows_the_rows_of_formulas_that_answer_an_empty_text() {
    let mut s =
        filtered_for(json!([["State", "Amount"], ["=IF(B2=0,\"Void\",\"\")", 0], ["=IF(B3=0,\"Void\",\"\")", 10], [null, 20]]), json!(["Void"]));
    let list = s.execute("data.filterValues", json!({"cell":"A1"})).unwrap();
    assert_eq!(list["values"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["blanks"]["count"], 2, "{list}");
    for (by, shown) in [(json!({"values":["Void"]}), false), (json!({"values":[""]}), true), (json!({"values":[],"blanks":true}), true)] {
        s.execute("data.filterBy", json!({"column":"A","values":by["values"],"blanks":by["blanks"]})).unwrap();
        let list = s.execute("data.filterValues", json!({"cell":"A1"})).unwrap();
        assert_eq!(list["blanks"]["checked"], shown, "{list}");
        assert_eq!([1, 2, 3].map(|row| s.doc().unwrap().wb.sheets[0].is_row_hidden(row)), [shown, !shown, !shown], "{by}");
    }
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    for bytes in [save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap(), without_results(&s)] {
        assert_eq!(at(&mut opened(&bytes), "D1"), 30.0);
    }
}

/// The copy lies where no filter hides a row, so its hidden row is one like those hidden by hand.
#[test]
fn a_filtered_row_copied_beside_the_filter_is_hidden_and_counted() {
    let mut s = sheet_of(json!([["State", "Amount"], ["Paid", 100], ["Void", 200], ["Paid", 50]]), "G1", "=SUBTOTAL(9,B10:B12)");
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    // The filter of this table hides none.
    s.execute("range.setValues", json!({"range":"D9:D12","values":[["Name"],["Ann"],["Bob"],["Cid"]]})).unwrap();
    s.execute("table.insert", json!({"range":"D9:D12","header":true})).unwrap();
    s.execute("edit.moveCells", json!({"from":"2:4","to":"A10","copy":true})).unwrap();
    let marks = |s: &Session, row| {
        let sheet = s.doc().unwrap().wb.active().unwrap();
        (sheet.is_row_hidden(row), sheet.is_row_filtered(row))
    };
    assert_eq!([marks(&s, 2), marks(&s, 10)], [(true, true), (true, false)]);
    assert_eq!([at(&mut s, "G1"), at(&mut reopened(&mut s), "G1")], [350.0; 2]);
}

#[test]
fn recalculate_keeps_a_manually_hidden_row_until_reapply() {
    for cmd in ["data.filter", "table.insert"] {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({"range":"A1","values":[["Status","Amount"],["Paid",100],["Paid",200],["Paid",50],[],["All","=SUBTOTAL(9,B2:B4)"],["Visible","=SUBTOTAL(109,B2:B4)"],["Sum","=SUM(B2:B4)"]]})).unwrap();
        s.execute(cmd, json!({"range":"A1:B4","header":true})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
        s.execute("row.hide", json!({"rows":"3"})).unwrap();
        assert_eq!(totals(&mut s), [350.0, 150.0, 350.0]);
        s.execute("cell.set", json!({"cell":"A3","input":"Void"})).unwrap();
        assert_eq!(totals(&mut s), [350.0, 150.0, 350.0], "{cmd}: after edit");
        s.execute("formula.calculateNow", json!({})).unwrap();
        assert_eq!(totals(&mut s), [350.0, 150.0, 350.0], "{cmd}: after recalculation");
        s.execute("data.reapply", json!({})).unwrap();
        assert_eq!(totals(&mut s), [150.0, 150.0, 350.0], "{cmd}: after reapply");
    }
}

fn orders() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Status","Amount"],["Paid",100],["Void",200],["Paid",50],[],["All","=SUBTOTAL(9,B2:B4)"],["Visible","=SUBTOTAL(109,B2:B4)"],["Sum","=SUM(B2:B4)"]]})).unwrap();
    s
}

#[test]
fn a_row_shown_then_hidden_by_hand_is_no_longer_filtered() {
    let mut s = orders();
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    assert_eq!(totals(&mut s), [150.0, 150.0, 350.0]);
    s.execute("row.show", json!({"rows":"3"})).unwrap();
    assert_eq!(totals(&mut s), [350.0; 3]);
    s.execute("row.hide", json!({"rows":"3"})).unwrap();
    assert_eq!(totals(&mut s), [350.0, 150.0, 350.0]);
}

fn hidden_formula_rows() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Status","Amount"],["=B2+0",100],["=B3+0",200],["=B4+0",50],[],["All","=SUBTOTAL(9,B2:B4)"],["Visible","=SUBTOTAL(109,B2:B4)"],["Sum","=SUM(B2:B4)"]]})).unwrap();
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["100","50"]})).unwrap();
    s.execute("row.hide", json!({"rows":"2"})).unwrap();
    s
}

#[test]
fn snapshot_restores_filter_membership_from_calculated_values() {
    let mut s = hidden_formula_rows();
    assert_eq!(totals(&mut s), [150.0, 50.0, 350.0]);
    let mut peer = Session::new();
    let blobs = s.blobs_since(&kition_sheet_engine::Version::empty()).unwrap();
    peer.open_snapshot(&s.snapshot().unwrap(), blobs).unwrap();
    assert_eq!(totals(&mut peer), [150.0, 50.0, 350.0]);
}

#[test]
fn manual_ksheet_uses_the_saved_filter_values() {
    let mut s = hidden_formula_rows();
    s.execute("formula.calculationOptions", json!({"mode":"manual"})).unwrap();
    let bytes = s.ksheet_bytes().unwrap();
    let mut wb = kdm_model::ksheet::decode(&bytes).unwrap();
    kition_sheet_calc::Calc::new().recalc_all(&mut wb);
    let mut r = Session::new();
    r.add_document(DocState::new(wb, None, "Sales".into()));
    assert_eq!(totals(&mut r), [150.0, 50.0, 350.0]);
}

#[test]
fn advanced_filter_excludes_only_rows_filtered_in_place() {
    let mut s = orders();
    s.execute("range.setValues", json!({"range":"H1","values":[["Status"],["Paid"]]})).unwrap();
    s.execute("data.advancedFilter", json!({"range":"A1:B4","criteria":"H1:H2","copyTo":"K1"})).unwrap();
    assert_eq!(totals(&mut s), [350.0; 3]);
    s.execute("data.advancedFilter", json!({"range":"A1:B4","criteria":"H1:H2"})).unwrap();
    assert_eq!(totals(&mut s), [150.0, 150.0, 350.0]);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(totals(&mut s), [350.0; 3]);
}

#[test]
fn a_row_revealed_by_its_height_or_outline_can_be_hidden_by_hand() {
    for (show, args) in [
        ("row.setHeight", json!({"rows":"3:3","height":20})),
        ("row.autofitHeight", json!({"rows":"3:3"})),
        ("data.ungroup", json!({"rows":"3:3"})),
        ("data.showDetail", json!({"rows":"3:3"})),
    ] {
        let mut s = orders();
        s.execute("data.group", json!({"rows":"3:3"})).unwrap();
        s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
        assert_eq!(totals(&mut s), [150.0, 150.0, 350.0]);
        s.execute(show, args).unwrap();
        assert_eq!(totals(&mut s), [350.0; 3], "{show}");
        s.execute("row.hide", json!({"rows":"3:3"})).unwrap();
        assert_eq!(totals(&mut s), [350.0, 150.0, 350.0], "hidden again after {show}");
    }
}

#[test]
fn column_commands_and_outline_changes_on_a_zero_height_row_keep_the_filter_exclusion() {
    let mut s = orders();
    s.execute("data.group", json!({"rows":"3:3"})).unwrap();
    s.execute("data.group", json!({"cols":"C:C"})).unwrap();
    s.execute("data.filter", json!({"range":"A1:B4"})).unwrap();
    s.execute("data.filterBy", json!({"column":"A","values":["Paid"]})).unwrap();
    for (cmd, args) in [
        ("data.showDetail", json!({"cols":"C:C"})),
        ("data.ungroup", json!({"cols":"C:C"})),
        ("row.setHeight", json!({"rows":"3:3","height":0})),
        ("data.showDetail", json!({"rows":"3:3"})),
        ("row.hide", json!({"rows":"3:3"})),
        ("data.ungroup", json!({"rows":"3:3"})),
    ] {
        s.execute(cmd, args).unwrap();
        s.execute("formula.calculateNow", json!({})).unwrap();
        assert_eq!(totals(&mut s), [150.0, 150.0, 350.0], "{cmd}");
    }
}
