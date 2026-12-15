//! A copied sheet is a sheet of its own in the saved file too: its object id is not its source's,
//! so the .xlsx opens again with both sheets, whether the source was made here or read from a file
//! whose identity part named its rows, columns and cells.

use kition_sheet_core::Value;
use kition_sheet_engine::Session;
use kition_sheet_engine::io::{open_bytes, save_bytes};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn save(s: &Session) -> Vec<u8> {
    save_bytes(&s.doc().unwrap().file_workbook(), "book.xlsx").unwrap()
}

/// The sheets of the reopened file, with the value of B2 on each.
fn reopened(bytes: &[u8]) -> Vec<(String, Value)> {
    let (wb, _) = open_bytes("book.xlsx", bytes).unwrap_or_else(|e| panic!("the saved copy opens again: {e}"));
    let b2 = kition_sheet_core::CellRef::parse("B2").unwrap();
    wb.sheets.iter().map(|sheet| (sheet.name.clone(), sheet.value(b2))).collect()
}

fn copy_first_sheet(s: &mut Session) {
    run(s, "sheet.move", json!({"sheet": 0, "to": 1, "copy": true}));
    run(s, "sheet.rename", json!({"sheet": 1, "name": "Budget copy"}));
}

#[test]
fn a_copy_of_a_new_sheet_saves_a_file_that_opens_again() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({"range": "A1:B2", "values": [["Item", "Amount"], ["Rent", 1200]]}));
    copy_first_sheet(&mut s);
    assert_eq!(reopened(&save(&s)), [("Sheet1".to_owned(), Value::Number(1200.0)), ("Budget copy".to_owned(), Value::Number(1200.0))]);
}

#[test]
fn a_copy_of_a_sheet_read_from_a_file_saves_a_file_that_opens_again() {
    let mut first = Session::new();
    first.new_workbook();
    run(&mut first, "range.setValues", json!({"range": "A1:B2", "values": [["Item", "Amount"], ["Rent", 1200]]}));
    let file = save(&first);
    let mut s = Session::new();
    run(&mut s, "file.open", json!({"name": "book.xlsx", "base64": kition_sheet_engine::io::base64_encode(&file)}));
    copy_first_sheet(&mut s);
    let bytes = save(&s);
    assert_eq!(reopened(&bytes), [("Sheet1".to_owned(), Value::Number(1200.0)), ("Budget copy".to_owned(), Value::Number(1200.0))]);
    // Opened and copied again, it still saves a file that opens.
    let mut again = Session::new();
    run(&mut again, "file.open", json!({"name": "book.xlsx", "base64": kition_sheet_engine::io::base64_encode(&bytes)}));
    run(&mut again, "sheet.move", json!({"sheet": 1, "to": 2, "copy": true}));
    assert_eq!(reopened(&save(&again)).len(), 3);
}
