//! A text filter saved as `.xlsx` is the same filter there: the file says "begins with" by a wildcard.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_sheet_engine::{DocState, Session, io::save_bytes};
use serde_json::json;

const TEXTS: [&str; 6] = ["Paid", "Pending", "Unpaid", "50%*", "a?b", "~x"];

fn in_view(s: &Session) -> Vec<&'static str> {
    let sheet = &s.doc().unwrap().wb.sheets[0];
    (1u32..).zip(TEXTS).filter(|(row, _)| !sheet.is_row_hidden(*row)).map(|(_, text)| text).collect()
}

#[test]
fn a_text_filter_is_the_same_after_it_is_opened_again() {
    for (operator, value, want) in [
        ("beginsWith", "P", vec!["Paid", "Pending"]),
        ("endsWith", "paid", vec!["Paid", "Unpaid"]),
        ("contains", "n", vec!["Pending", "Unpaid"]),
        ("notContains", "a", vec!["Pending", "50%*", "~x"]),
        ("contains", "*", vec!["50%*"]),
        ("contains", "?", vec!["a?b"]),
        ("beginsWith", "~", vec!["~x"]),
    ] {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({"range":"A1","values":[["State"]]})).unwrap();
        s.execute("range.setValues", json!({"range":"A2","values":TEXTS.map(|text| [text])})).unwrap();
        s.execute("data.filter", json!({"range":"A1:A7"})).unwrap();
        s.execute("data.filterBy", json!({"column":"A","custom":{"operator":operator,"value":value}})).unwrap();
        assert_eq!(in_view(&s), want, "{operator} {value}");
        let mut r = Session::new();
        let bytes = save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap();
        r.add_document(DocState::of_file("book.xlsx", &bytes, "Book".into()).unwrap());
        assert_eq!(in_view(&r), want, "{operator} {value}, opened again");
        r.execute("data.reapply", json!({})).unwrap();
        assert_eq!(in_view(&r), want, "{operator} {value}, applied again");
    }
}
