use kition_sheet_engine::Session;
use serde_json::{Value, json};

#[test]
fn a_malformed_source_never_writes_a_partial_total() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[[100,200],[300,400]]})).unwrap();
    s.execute("cell.set", json!({"cell":"D1","input":"Keep"})).unwrap();
    let before = s.doc().unwrap().undo.len();
    for invalid in [json!({"range":"A2:B2"}), Value::Null, json!(7), json!(false)] {
        let out = s.execute("data.consolidate", json!({"sources":["A1:B1",invalid],"destination":"D1"}));
        assert!(out.is_err(), "{invalid}: {out:?}");
        assert_eq!(s.doc().unwrap().undo.len(), before);
        assert_eq!(s.execute("cell.get", json!({"cell":"D1"})).unwrap()["value"], "Keep");
    }
    for sources in [json!(["A1:B1", "A2:B2"]), json!("A1:B1;A2:B2")] {
        s.execute("data.consolidate", json!({"sources":sources,"destination":"D1"})).unwrap();
        assert_eq!(s.execute("cell.get", json!({"cell":"D1"})).unwrap()["value"].as_f64(), Some(400.0));
        assert_eq!(s.execute("cell.get", json!({"cell":"E1"})).unwrap()["value"].as_f64(), Some(600.0));
        s.execute("edit.undo", json!({})).unwrap();
    }
}
