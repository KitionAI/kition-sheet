//! Text to Columns recognises a qualifier at a field boundary, not inside plain text.
use kition_sheet_engine::Session;
use serde_json::{Value, json};

fn split(text: &str, quote: &str, consecutive: bool) -> (Session, Vec<Value>) {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.set", json!({"cell":"A1","input":text})).unwrap();
    s.execute("data.textToColumns", json!({"range":"A1","delimiters":[","],"textQualifier":quote,"treatConsecutive":consecutive})).unwrap();
    let cells = ["A1", "B1", "C1"].map(|cell| s.execute("cell.get", json!({"cell":cell})).unwrap()["value"].clone());
    (s, cells.to_vec())
}

#[test]
fn a_quote_in_a_product_name_is_not_a_field_boundary() {
    for (text, quote, first, second) in [
        (r#"12" monitor,Blue"#, "\"", r#"12" monitor"#, "Blue"),
        (r#"10" x 12",Box"#, "\"", r#"10" x 12""#, "Box"),
        ("O'Brien,Lee", "'", "O'Brien", "Lee"),
        (r#""A,B","C""D""#, "\"", "A,B", "C\"D"),
    ] {
        let (mut s, cells) = split(text, quote, false);
        assert_eq!(cells, [json!(first), json!(second), Value::Null]);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.execute("cell.get", json!({"cell":"A1"})).unwrap()["value"], text);
    }
}

#[test]
fn an_explicitly_empty_field_separates_two_delimiters() {
    assert_eq!(split(r#"Z,"",B"#, "\"", true).1, [json!("Z"), Value::Null, json!("B")]);
    assert_eq!(split("Z,,B", "\"", true).1, [json!("Z"), json!("B"), Value::Null]);
    assert_eq!(split("Z,'',B", "'", true).1, [json!("Z"), Value::Null, json!("B")]);
}
