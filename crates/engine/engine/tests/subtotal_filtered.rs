use kition_sheet_engine::{DocState, Session, io::save_bytes};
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
        assert!(sheet.filtered_rows.contains(&2));
        let stored = serde_json::to_value(sheet).unwrap();
        assert!(stored.get("filteredRows").is_none() && stored.get("filtered_rows").is_none());
        s.execute("row.hide", json!({"rows":"2"})).unwrap();
        assert_eq!(totals(&mut s), [150.0, 50.0, 350.0]);
        let mut peer = Session::new();
        let blobs = s.blobs_since(&kition_sheet_engine::Version::empty()).unwrap();
        peer.open_snapshot(&s.snapshot().unwrap(), blobs).unwrap();
        assert_eq!(totals(&mut peer), [150.0, 50.0, 350.0], "{cmd}: collaboration snapshot");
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
