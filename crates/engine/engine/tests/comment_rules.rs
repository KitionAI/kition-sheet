//! Notes and threaded comments follow the rules of the format (ISO/IEC 29500-1 18.7 comments,
//! [MS-XLSX] threaded comments): a cell holds a note or a thread, a note has no replies, and a
//! cell's note or thread goes with the cell when sorting or cutting moves it, and is copied with it.

use kition_sheet_core::CellRef;
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn at(a1: &str) -> CellRef {
    CellRef::parse(a1).unwrap()
}

/// The note or thread text on `cell` of the active sheet, with its replies after it.
fn comment(s: &Session, cell: &str) -> Option<Vec<String>> {
    let c = s.doc().unwrap().wb.active().unwrap().comments.get(&at(cell))?.clone();
    Some(std::iter::once(c.text).chain(c.replies.into_iter().map(|(_, text)| text)).collect())
}

#[test]
fn a_note_takes_no_reply_and_keeps_its_text_when_saved() {
    let mut s = session();
    run(&mut s, "comment.addNote", json!({"cell": "B2", "body": "Check the total", "author": "Ann"}));
    let refused = s.execute("comment.reply", json!({"cell": "B2", "body": "Done", "author": "Bo"})).expect_err("a note has no replies");
    assert!(refused.to_string().contains("convert the note"), "{refused}");
    let refused = s.execute("comment.add", json!({"cell": "B2", "body": "Done", "author": "Bo"})).expect_err("a note takes no comment");
    assert!(refused.to_string().contains("convert the note"), "{refused}");
    assert_eq!(comment(&s, "B2"), Some(vec!["Check the total".to_owned()]));
    // Saved and opened again, the note is as it was: nothing was written that the file loses.
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap();
    let (back, _) = kition_sheet_engine::io::open_bytes("book.xlsx", &bytes).unwrap();
    let note = back.sheets[0].comments.get(&at("B2")).expect("the note");
    assert_eq!((note.text.as_str(), note.threaded, note.replies.len()), ("Check the total", false, 0));
}

#[test]
fn sorting_takes_each_cells_note_and_thread_with_it() {
    let mut s = session();
    run(&mut s, "range.setValues", json!({"range": "A1:B4", "values": [["Item", "Amount"], ["Pear", 3], ["Apple", 1], ["Fig", 2]]}));
    run(&mut s, "comment.addNote", json!({"cell": "A2", "body": "pear note"}));
    run(&mut s, "comment.add", json!({"cell": "B3", "body": "apple amount", "author": "Ann"}));
    run(&mut s, "comment.reply", json!({"cell": "B3", "body": "checked", "author": "Bo"}));
    run(&mut s, "comment.addNote", json!({"cell": "D3", "body": "beside the data"}));
    run(&mut s, "data.sort", json!({"range": "A1:B4", "header": true, "keys": [{"column": "B", "order": "asc"}]}));
    // Apple (1), Fig (2), Pear (3).
    assert_eq!(comment(&s, "B2"), Some(vec!["apple amount".to_owned(), "checked".to_owned()]), "the thread went with Apple's amount");
    assert_eq!(comment(&s, "A4"), Some(vec!["pear note".to_owned()]), "the note went with Pear");
    assert_eq!((comment(&s, "A2"), comment(&s, "B3")), (None, None), "nothing stays behind");
    assert_eq!(comment(&s, "D3"), Some(vec!["beside the data".to_owned()]), "a note outside the sorted range stays");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((comment(&s, "A2").is_some(), comment(&s, "B3").is_some(), comment(&s, "B2")), (true, true, None), "undone, they are back");
}

#[test]
fn cutting_moves_a_note_or_thread_and_copying_copies_it() {
    let mut s = session();
    run(&mut s, "cell.set", json!({"cell": "A1", "input": "x"}));
    run(&mut s, "comment.add", json!({"cell": "A1", "body": "moved thread", "author": "Ann"}));
    run(&mut s, "comment.addNote", json!({"cell": "C1", "body": "overwritten note"}));
    run(&mut s, "edit.cut", json!({"range": "A1"}));
    run(&mut s, "select.set", json!({"range": "C1"}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(comment(&s, "A1"), None, "cut, the cell left takes its thread with it");
    assert_eq!(comment(&s, "C1"), Some(vec!["moved thread".to_owned()]), "the moved cell replaces what was there");
    run(&mut s, "edit.copy", json!({"range": "C1"}));
    run(&mut s, "select.set", json!({"range": "E5"}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(
        (comment(&s, "C1"), comment(&s, "E5")),
        (Some(vec!["moved thread".to_owned()]), Some(vec!["moved thread".to_owned()])),
        "copied, both have it"
    );
}
