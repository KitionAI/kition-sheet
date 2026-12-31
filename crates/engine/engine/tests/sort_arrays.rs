use kition_sheet_engine::{DocState, Session, io::save_bytes};
use serde_json::{Value, json};

fn orders(array: &str) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Order","Fee","Extra"],[2],[1,5,6],[3,7,8]]})).unwrap();
    s.execute("range.setValues", json!({"range":"B2","values":[[{"formula":"=A2*21","array":array}]]})).unwrap();
    s.execute("cell.set", json!({"cell":"D5","input":"=SUM(B2:C3)"})).unwrap();
    s
}

fn cell(s: &mut Session, c: &str) -> Value {
    s.execute("cell.get", json!({"cell":c})).unwrap()
}

#[test]
fn sorting_a_whole_array_keeps_both_values_and_their_total() {
    for cmd in ["data.sort", "data.sortAscending"] {
        let mut s = orders("B2:C2");
        assert_eq!(cell(&mut s, "D5")["value"], 95.0);
        s.execute(cmd, json!({"range":"A1:C3","keys":[{"column":"A"}],"header":true,"column":"A"})).unwrap();
        let bytes = save_bytes(&s.doc().unwrap().wb, "orders.xlsx").unwrap();
        let mut reopened = Session::new();
        reopened.add_document(DocState::of_file("orders.xlsx", &bytes, "Orders".into()).unwrap());
        for doc in [&mut s, &mut reopened] {
            assert_eq!(cell(doc, "B3")["array"], "B3:C3");
            assert_eq!(cell(doc, "B3")["formula"], "=A3*21");
            assert_eq!(cell(doc, "C3")["value"], 42.0);
            assert_eq!(cell(doc, "D5")["value"], 95.0);
        }
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(cell(&mut s, "B2")["array"], "B2:C2");
    }
}

#[test]
fn a_sort_cannot_split_or_reverse_an_array() {
    for (array, range) in [("B2:C2", "A1:B3"), ("B2:B3", "A1:C3"), ("B2:C2", "A1:C3")] {
        let mut s = orders(array);
        let p = if array == "B2:C2" && range == "A1:C3" {
            s.execute("cell.set", json!({"cell":"C1","input":"AAA"})).unwrap();
            json!({"range":"B1:C3","orientation":"columns","header":false,"keys":[{"row":1}]})
        } else {
            json!({"range":range,"header":true,"keys":[{"column":"A"}]})
        };
        let before = cell(&mut s, "B2");
        assert!(s.execute("data.sort", p).is_err());
        assert_eq!(cell(&mut s, "B2"), before);
        assert_eq!(cell(&mut s, "A2")["value"], 2.0);
    }
}

#[test]
fn sorting_columns_keeps_a_vertical_array() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[[2,1],[{"formula":"=A1*21","array":"A2:A3"},5],[null,6]]})).unwrap();
    s.execute("data.sort", json!({"range":"A1:B3","orientation":"columns","header":false,"keys":[{"row":1}]})).unwrap();
    assert_eq!(cell(&mut s, "B2")["array"], "B2:B3");
    assert_eq!(cell(&mut s, "B3")["value"], 42.0);
}

#[test]
fn a_sort_does_not_move_an_array_into_a_table() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Order","Fee","Extra"],[3],[2],[1]]})).unwrap();
    s.execute("range.setValues", json!({"range":"B4","values":[[{"formula":"=A4*21","array":"B4:C4"}]]})).unwrap();
    s.execute("table.insert", json!({"range":"A1:C3","header":true,"name":"Fees"})).unwrap();
    let error = s.execute("data.sort", json!({"range":"A2:C4","header":false,"keys":[{"column":"A"}]})).unwrap_err().to_string();
    assert!(error.contains("aren't allowed in tables"), "{error}");
    assert_eq!(cell(&mut s, "B4")["array"], "B4:C4");
    assert_eq!(cell(&mut s, "C4")["value"], 21.0);
    assert_eq!(cell(&mut s, "A2")["value"], 3.0);
}

#[test]
fn a_sort_does_not_move_the_cell_of_an_array_into_a_table() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["","Fee","Extra"],[2,3,1]]})).unwrap();
    s.execute("table.insert", json!({"range":"B1:C3","header":true,"name":"Fees"})).unwrap();
    s.execute("range.setValues", json!({"range":"A3","values":[[{"formula":"=21","array":"A3:B3"}]]})).unwrap();
    assert_eq!(cell(&mut s, "B3")["value"], 21.0);
    let params = json!({"range":"A2:C3","orientation":"columns","header":false,"keys":[{"row":2}]});
    let error = s.execute("data.sort", params).unwrap_err().to_string();
    assert!(error.contains("aren't allowed in tables"), "{error}");
    assert_eq!(cell(&mut s, "A3")["array"], "A3:B3");
    assert_eq!(["A2", "B2", "C2", "B3"].map(|at| cell(&mut s, at)["value"].as_f64()), [2.0, 3.0, 1.0, 21.0].map(Some));
}
