//! Cut and paste, and copy and paste, take a cell's link with it, as they take its note.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use kition_sheet_engine::Session;
use kition_sheet_engine::core::CellRef;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn linked() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [["Pen"], ["Ink"], ["Pad"]]}));
    run(&mut s, "link.insert", json!({"cell": "A1", "target": "https://example.com/pen"}));
    run(&mut s, "link.insert", json!({"cell": "A2", "target": "https://example.com/ink"}));
    s
}

/// The links of `sheet`, as `cell target`.
fn links(s: &Session, sheet: &str) -> Vec<String> {
    let wb = &s.doc().unwrap().wb;
    let sheet = wb.sheet(wb.sheet_index(sheet).unwrap()).unwrap();
    sheet.hyperlinks.iter().map(|(cell, link): (&CellRef, _)| format!("{} {}", cell.a1(), link.target)).collect()
}

#[test]
fn a_cut_takes_the_links_along() {
    let mut s = linked();
    run(&mut s, "edit.cut", json!({"range": "A1:A1"}));
    run(&mut s, "edit.paste", json!({"at": "C5"}));
    assert_eq!(links(&s, "Sheet1"), ["A2 https://example.com/ink", "C5 https://example.com/pen"]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(links(&s, "Sheet1"), ["A1 https://example.com/pen", "A2 https://example.com/ink"]);
}

#[test]
fn a_cut_to_another_sheet_takes_the_links_along() {
    let mut s = linked();
    run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
    run(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));
    run(&mut s, "edit.cut", json!({"range": "A1:A2"}));
    run(&mut s, "sheet.activate", json!({"sheet": "Sheet2"}));
    run(&mut s, "edit.paste", json!({"at": "B2"}));
    assert!(links(&s, "Sheet1").is_empty());
    assert_eq!(links(&s, "Sheet2"), ["B2 https://example.com/pen", "B3 https://example.com/ink"]);
}

#[test]
fn a_copy_takes_a_copy_of_the_link_and_values_take_none() {
    let mut s = linked();
    run(&mut s, "edit.copy", json!({"range": "A1:A1"}));
    run(&mut s, "edit.paste", json!({"at": "C1"}));
    run(&mut s, "edit.pasteSpecial", json!({"at": "D1", "what": "values"}));
    assert_eq!(links(&s, "Sheet1"), ["A1 https://example.com/pen", "C1 https://example.com/pen", "A2 https://example.com/ink"]);
}

#[test]
fn a_cut_that_skips_blanks_keeps_the_link_of_an_empty_cell() {
    let mut s = linked();
    run(&mut s, "edit.clearContents", json!({"range": "A1:A1"}));
    assert_eq!(links(&s, "Sheet1").len(), 2, "Clear Contents leaves the link");
    run(&mut s, "edit.cut", json!({"range": "A1:A2"}));
    run(&mut s, "edit.pasteSpecial", json!({"at": "C1", "skipBlanks": true}));
    assert_eq!(links(&s, "Sheet1"), ["C1 https://example.com/pen", "C2 https://example.com/ink"]);
}
