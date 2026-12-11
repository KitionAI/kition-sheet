//! The editor's workbook lifecycle (`file.new`, `file.close`), a person's commands since an agent's
//! workbooks are made by the sheet_create tool and opened and closed by the server (decision batch
//! 1, section 9): a new workbook opens beside the one open, which keeps what it holds and is not
//! saved; a forced close answers `closed` and leaves no workbook open once the last one is closed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

#[test]
fn a_new_workbook_opens_beside_the_open_one_which_keeps_what_it_holds() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "B2", "values": [["kept"]] })).unwrap();
    let saved = doc.save(Some("Book.xlsx")).unwrap();
    let made = doc.execute("file.new", json!({})).unwrap();
    assert!(made["index"].as_u64().is_some_and(|index| index >= 1), "{made}");
    assert_eq!(doc.execute("cell.get", json!({ "cell": "B2" })).unwrap()["value"], serde_json::Value::Null, "the new workbook is empty");
    // Closing the new one shows the old one again, as it was.
    assert_eq!(doc.execute("file.close", json!({ "force": true })).unwrap(), json!({ "closed": true }));
    assert_eq!(doc.execute("cell.get", json!({ "cell": "B2" })).unwrap()["value"], "kept");
    assert_eq!(doc.save(Some("Book.xlsx")).unwrap(), saved, "the old workbook holds what it held");
}

#[test]
fn a_forced_close_answers_closed_and_leaves_no_workbook_open() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["unsaved"]] })).unwrap();
    assert_eq!(doc.execute("file.close", json!({ "force": true })).unwrap(), json!({ "closed": true }));
    assert_eq!(doc.inspect().unwrap_err(), "no workbook open");
}
