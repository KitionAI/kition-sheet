//! A data table calculates the formulas above and beside its results. Where they are not in their place it
//! says so, and writes nothing.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn n(s: &Session, cell: &str) -> f64 {
    let d = s.doc().unwrap();
    let at = kition_sheet_engine::core::CellRef::parse(cell).unwrap();
    match d.wb.active().unwrap().value(at) {
        kition_sheet_engine::core::Value::Number(n) => n,
        other => panic!("{cell}: {other:?}"),
    }
}

/// Without a formula where the table has them nothing is calculated: refused with the cells they go
/// in, and the sheet stays as it was. A line without one is named in the answer.
#[test]
fn a_data_table_says_where_it_found_no_formula() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1:B2", "values": [["Price", 10], ["Quantity", 5]]})).unwrap();
    // The formula beside the place it belongs in, for each of the three tables.
    s.execute("range.setValues", json!({"range": "D1:F3", "values": [["=B1*B2", null, null], [1, 7, 8], [2, 9, null]]})).unwrap();
    let cells = |s: &mut Session| -> Json { s.execute("sheet.read", json!({"range": "A1:F3", "formulas": true})).unwrap() };
    let before = cells(&mut s);
    for (params, whereabouts, place) in [
        (json!({"range": "D1:F3", "columnInput": "B1"}), "in E1:F1:", "first row"),
        (json!({"range": "D1:F3", "rowInput": "B1"}), "in D2:D3:", "first column"),
        (json!({"range": "E1:F3", "rowInput": "B1", "columnInput": "B2"}), "in E1:", "top-left cell"),
    ] {
        let e = s.execute("data.dataTable", params.clone()).unwrap_err().to_string();
        assert!(e.contains(whereabouts) && e.contains(place), "{params}: {e}");
        assert_eq!(cells(&mut s), before, "{params}");
    }
    // A formula over one column of two: the other is named and left as it was.
    s.execute("cell.set", json!({"cell": "F1", "input": "=B1*B2"})).unwrap();
    let r = s.execute("data.dataTable", json!({"range": "D1:F3", "columnInput": "B1"})).unwrap();
    assert_eq!((&r["range"], &r["cells"], &r["withoutFormula"]), (&json!("E2:F3"), &json!(2), &json!(["E1"])));
    assert_eq!((n(&s, "F2"), n(&s, "F3"), n(&s, "E2"), n(&s, "E3")), (5.0, 10.0, 7.0, 9.0));
    // A value in the formula's place is every result of its column.
    s.execute("cell.set", json!({"cell": "E1", "input": "3"})).unwrap();
    let r = s.execute("data.dataTable", json!({"range": "D1:F3", "columnInput": "B1"})).unwrap();
    assert_eq!((&r["cells"], &r["withoutFormula"], n(&s, "E2"), n(&s, "E3")), (&json!(4), &json!(["E1"]), 3.0, 3.0));
    // Across a row, with a formula beside each line.
    s.execute("range.setValues", json!({"range": "H1:J2", "values": [[null, 1, 2], ["=B1*B2", null, null]]})).unwrap();
    let r = s.execute("data.dataTable", json!({"range": "H1:J2", "rowInput": "B1"})).unwrap();
    assert_eq!((&r["cells"], r.get("withoutFormula"), n(&s, "I2"), n(&s, "J2")), (&json!(2), None, 5.0, 10.0));
}
