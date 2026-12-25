//! Remove Duplicates moves the rows it keeps up: a cell's note, thread and link go with the cell.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use kition_sheet_engine::Session;
use kition_sheet_engine::core::{CellRef, RangeRef};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// A list whose row 3 repeats row 2, with a note on each item, one beside the list, and a link on
/// the last item.
fn list() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [["Item", "Price"], ["Pen", 2], ["Pen", 2], ["Ink", 5], ["Pad", 4]]}));
    for (cell, body) in [("A2", "pen"), ("A3", "pen again"), ("A4", "ink"), ("F4", "beside the list")] {
        run(&mut s, "comment.addNote", json!({"cell": cell, "body": body, "author": "Example"}));
    }
    run(&mut s, "link.insert", json!({"cell": "A3", "target": "https://example.com/again"}));
    run(&mut s, "link.insert", json!({"cell": "A5", "target": "https://example.com/pad"}));
    s
}

fn remove(s: &mut Session) {
    let answer = run(s, "data.removeDuplicates", json!({"range": "A1:B5", "header": true, "columns": ["A"]}));
    assert_eq!((answer["removed"].clone(), answer["remaining"].clone()), (json!(1), json!(3)));
}

/// The notes: each one's cell and its content as JSON.
fn notes(s: &Session) -> Vec<(String, String)> {
    let sheet = s.doc().unwrap().wb.active().unwrap();
    sheet.comments.iter().map(|(cell, note)| (cell.a1(), serde_json::to_string(note).unwrap())).collect()
}

fn links(s: &Session) -> Vec<(String, String)> {
    let sheet = s.doc().unwrap().wb.active().unwrap();
    sheet.hyperlinks.iter().map(|(cell, link)| (cell.a1(), link.target.clone())).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

#[test]
fn notes_and_links_go_with_their_cells() {
    let mut s = list();
    let (notes_before, links_before) = (notes(&s), links(&s));
    remove(&mut s);
    let after = notes(&s);
    assert_eq!(after.iter().map(|(cell, _)| cell.as_str()).collect::<Vec<_>>(), ["A2", "A3", "F4"]);
    for ((_, note), body) in after.iter().zip(["\"pen\"", "\"ink\"", "\"beside the list\""]) {
        assert!(note.contains(body), "{body}: {note}");
    }
    assert_eq!(links(&s), pairs(&[("A4", "https://example.com/pad")]));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((notes(&s), links(&s)), (notes_before, links_before));
}

#[test]
fn a_thread_about_rows_that_moved_keeps_its_cell_alone() {
    let mut s = list();
    let range = |a: &str| RangeRef::parse(a).unwrap();
    {
        let workbook = std::sync::Arc::make_mut(&mut s.doc_mut().unwrap().wb);
        let sheet = workbook.sheet_mut(workbook.active_sheet).unwrap();
        sheet.comments.get_mut(&CellRef::parse("A2").unwrap()).unwrap().range = Some(range("A2:B2"));
        sheet.comments.get_mut(&CellRef::parse("A4").unwrap()).unwrap().range = Some(range("A4:B5"));
    }
    remove(&mut s);
    let sheet = s.doc().unwrap().wb.active().unwrap();
    let ink = &sheet.comments[&CellRef::parse("A3").unwrap()];
    assert!(serde_json::to_string(ink).unwrap().contains("\"ink\""), "{ink:?}");
    let about = |cell: &str| sheet.comments[&CellRef::parse(cell).unwrap()].range;
    assert_eq!((about("A2"), about("A3")), (Some(range("A2:B2")), None));
}
