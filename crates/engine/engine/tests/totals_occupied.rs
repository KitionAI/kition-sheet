use kition_sheet_engine::{
    Session,
    core::CellRef,
    io::{open_bytes, save_bytes},
};
use serde_json::{Value, json};

fn orders(row: Value) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Order","Status","Amount"],["A","Paid",100],["B","Paid",200],row]})).unwrap();
    s.execute("table.insert", json!({"range":"A1:C3","header":true,"name":"Orders"})).unwrap();
    s
}

#[test]
fn a_total_row_does_not_replace_the_next_record() {
    for row in [json!(["Deposit", "paid", 900, "=C4-20"]), json!([null, "=C2+C3"]), json!([null, null, 0]), json!([null, "=\"\""])] {
        let mut s = orders(row);
        let before = s.doc().unwrap().wb.clone();
        assert!(s.execute("table.totalRow", json!({"table":"Orders","totalRow":true})).is_err());
        let sh = s.doc().unwrap().wb.active().unwrap();
        assert_eq!(sh.tables[0].range.a1(), "A1:C3");
        assert!(!sh.tables[0].totals_row);
        for name in ["A4", "B4", "C4", "D4"] {
            let c = CellRef::parse(name).unwrap();
            assert_eq!(sh.input_text(c), before.active().unwrap().input_text(c));
            assert_eq!(sh.value(c), before.active().unwrap().value(c));
        }
    }
}

#[test]
fn an_adjacent_table_or_merge_is_in_the_way() {
    let mut s = orders(json!(["Name", "Qty", "Price"]));
    s.execute("table.insert", json!({"range":"A4:C5","header":true,"name":"Other"})).unwrap();
    assert!(s.execute("table.totalRow", json!({"table":"Orders"})).is_err());
    let mut s = orders(json!([]));
    s.execute("cell.merge", json!({"range":"B4:C4"})).unwrap();
    assert!(s.execute("table.totalRow", json!({"table":"Orders"})).is_err());
}

#[test]
fn a_free_row_can_be_used_and_undone() {
    let mut s = orders(json!([null, null, null, "Keep"]));
    s.execute("table.totalRow", json!({"table":"Orders"})).unwrap();
    let bytes = save_bytes(&s.doc().unwrap().wb, "orders.xlsx").unwrap();
    let (wb, _) = open_bytes("orders.xlsx", &bytes).unwrap();
    let sh = wb.active().unwrap();
    assert_eq!(sh.tables[0].range.a1(), "A1:C4");
    assert_eq!(sh.value(CellRef::parse("C4").unwrap()).as_f64(), Some(300.0));
    assert_eq!(sh.input_text(CellRef::parse("D4").unwrap()), "Keep");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().tables[0].range.a1(), "A1:C3");
}

#[test]
fn no_total_beyond_the_bottom_of_the_sheet() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1048575","values":[["Item","Value"],["A",12]]})).unwrap();
    s.execute("table.insert", json!({"range":"A1048575:B1048576","header":true,"name":"Last"})).unwrap();
    assert!(s.execute("table.totalRow", json!({"table":"Last","totalRow":true})).is_err());
    assert_eq!(s.doc().unwrap().wb.active().unwrap().tables[0].range.a1(), "A1048575:B1048576");
}
