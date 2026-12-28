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

/// The block lands on cells of its own: each link goes one row down with its cell, once.
#[test]
fn a_drag_over_its_own_cells_moves_each_link_once() {
    let mut s = linked();
    run(&mut s, "edit.moveCells", json!({"from": "A1:A2", "to": "A2"}));
    assert_eq!(links(&s, "Sheet1"), ["A2 https://example.com/pen", "A3 https://example.com/ink"]);
    let text = |cell: &str| s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(cell).unwrap()).to_text().unwrap();
    assert_eq!(["A1", "A2", "A3"].map(text), ["", "Pen", "Ink"]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.moveCells", json!({"from": "A1:A2", "to": "A2", "copy": true}));
    assert_eq!(links(&s, "Sheet1"), ["A1 https://example.com/pen", "A2 https://example.com/pen", "A3 https://example.com/ink"]);
}

/// Both cells of the area get the text of the one that was cut, and its link.
#[test]
fn a_cut_that_fills_an_area_gives_each_cell_the_link() {
    let mut s = linked();
    run(&mut s, "edit.cut", json!({"range": "A1"}));
    run(&mut s, "select.set", json!({"range": "C1:C2"}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(links(&s, "Sheet1"), ["C1 https://example.com/pen", "A2 https://example.com/ink", "C2 https://example.com/pen"]);
}

/// A cut takes the cells away, so one that would land past the last row is refused and all stays.
#[test]
fn a_cut_past_the_edge_is_refused_and_loses_nothing() {
    let mut s = linked();
    run(&mut s, "edit.cut", json!({"range": "A1:A2"}));
    let error = s.execute("edit.paste", json!({"at": "C1048576"})).unwrap_err().to_string();
    assert_eq!(error, "The cells can't be moved past the edge of the sheet.");
    assert_eq!(links(&s, "Sheet1"), ["A1 https://example.com/pen", "A2 https://example.com/ink"]);
    run(&mut s, "edit.paste", json!({"at": "C1048575"}));
    assert_eq!(links(&s, "Sheet1"), ["C1048575 https://example.com/pen", "C1048576 https://example.com/ink"]);
}

/// Paste Link writes a formula that reads the cell: the address the cell links to is not the
/// formula's.
#[test]
fn paste_link_makes_no_copy_of_the_hyperlink() {
    let mut s = linked();
    run(&mut s, "edit.copy", json!({"range": "A1"}));
    run(&mut s, "edit.pasteSpecial", json!({"at": "C1", "link": true}));
    assert_eq!(run(&mut s, "cell.get", json!({"cell": "C1"}))["formula"], json!("=A1"));
    assert_eq!(links(&s, "Sheet1"), ["A1 https://example.com/pen", "A2 https://example.com/ink"]);
}

#[test]
fn paste_link_after_a_cut_keeps_the_source() {
    let mut s = linked();
    run(&mut s, "edit.cut", json!({"range": "A1:A2"}));
    assert!(s.execute("edit.pasteSpecial", json!({"at": "A2", "link": true})).is_err());
    assert!(s.execute("edit.pasteSpecial", json!({"at": "A2", "what": "formulas", "link": true})).is_err());
    run(&mut s, "edit.pasteSpecial", json!({"at": "C1", "link": true}));
    assert_eq!(links(&s, "Sheet1"), ["A1 https://example.com/pen", "A2 https://example.com/ink"]);
    assert_eq!(run(&mut s, "cell.get", json!({"cell": "C1"}))["formula"], "=A1");
    let text = |cell: &str| s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(cell).unwrap()).to_text().unwrap();
    assert_eq!(["A1", "A2", "C1", "C2"].map(text), ["Pen", "Ink", "Pen", "Ink"]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(links(&s, "Sheet1").len(), 2);
}

#[test]
fn paste_link_removes_the_old_destination_link() {
    let mut s = linked();
    let before = links(&s, "Sheet1");
    run(&mut s, "edit.copy", json!({"range": "A3:A4"}));
    run(&mut s, "edit.pasteSpecial", json!({"at": "A1", "link": true, "skipBlanks": true}));
    assert_eq!(run(&mut s, "cell.get", json!({"cell": "A1"}))["formula"], "=A3");
    assert_eq!(links(&s, "Sheet1"), ["A2 https://example.com/ink"]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(links(&s, "Sheet1"), before);
}
