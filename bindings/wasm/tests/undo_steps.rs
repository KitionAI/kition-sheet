//! What an undo leaves: nothing unsaved when the workbook is again what its file holds (engine
//! contract E4), whoever's step was taken back, and a host's change, which is no step of the person's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_sheet_engine::Origin;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// A workbook whose file has "One" in A1, opened as a host opens it, with nothing to undo.
fn workbook() -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": "One" })).unwrap();
    SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap()
}

fn write(doc: &mut SheetDocument, cell: &str, text: &str, by: &Origin) {
    doc.execute_as("range.setValues", json!({ "range": format!("Sheet1!{cell}"), "values": [[text]] }), by).unwrap();
}

fn value(doc: &mut SheetDocument, cell: &str) -> Value {
    doc.execute("cell.get", json!({ "cell": cell })).unwrap()["value"].clone()
}

fn undo(doc: &mut SheetDocument, scope: &str) {
    doc.execute("edit.undo", json!({ "scope": scope })).unwrap();
}

fn redo(doc: &mut SheetDocument, scope: &str) {
    doc.execute("edit.redo", json!({ "scope": scope })).unwrap();
}

fn save(doc: &mut SheetDocument) {
    doc.save(None).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());
}

fn people() -> (Origin, Origin, Origin) {
    (Origin::person("bo"), Origin::agent("ada"), Origin::system("workflow"))
}

// regressions/issue-failed-run-undo
#[test]
fn an_undo_back_to_the_save_leaves_nothing_unsaved_whoever_s_step_it_was() {
    let (person, agent, _) = people();
    let mut doc = workbook();
    assert!(!doc.dirty());
    // A cell that was empty: its row and column are made for it, and the undo leaves nothing of them.
    write(&mut doc, "C5", "Two", &agent);
    assert!(doc.dirty());
    undo(&mut doc, "agent");
    assert!(!doc.dirty(), "the workbook is what its file holds");
    redo(&mut doc, "agent");
    assert!(doc.dirty());
    save(&mut doc);

    // A step that is taken back, as a failed run is: the one before it is still the agent's to undo.
    write(&mut doc, "C5", "Three", &agent);
    undo(&mut doc, "agent");
    assert!(!doc.dirty());
    assert_eq!(value(&mut doc, "C5"), "Two");
    undo(&mut doc, "agent");
    assert_eq!(value(&mut doc, "C5"), Value::Null, "the step before the save");
    assert!(doc.dirty(), "the file holds what was undone");
    redo(&mut doc, "agent");
    assert!(!doc.dirty());

    // Among the person's own steps, on either side of the save.
    write(&mut doc, "A2", "By the person", &person);
    write(&mut doc, "C5", "Three", &agent);
    undo(&mut doc, "person");
    assert!(doc.dirty(), "the agent's step is not in the file");
    undo(&mut doc, "agent");
    assert!(!doc.dirty(), "neither step is left");
    redo(&mut doc, "person");
    assert!(doc.dirty());
    assert_eq!(value(&mut doc, "A2"), "By the person");
}

// regressions/issue-failed-run-undo
#[test]
fn a_save_that_failed_leaves_the_file_as_it_was() {
    let (person, ..) = people();
    let mut doc = workbook();
    let file = doc.save(None).unwrap();
    doc.mark_saved();
    write(&mut doc, "A1", "Mine", &person);
    doc.save(None).unwrap();
    assert!(doc.dirty(), "the bytes are not in the file yet");
    doc.save_dropped();
    assert!(doc.dirty());
    undo(&mut doc, "person");
    assert!(!doc.dirty(), "the file holds One");

    // A save nobody has answered for: the file may hold either workbook.
    write(&mut doc, "A1", "Mine", &person);
    doc.save(None).unwrap();
    undo(&mut doc, "person");
    assert_eq!(value(&mut doc, "A1"), "One");
    assert!(doc.dirty(), "the file may hold Mine");
    doc.mark_saved();
    assert!(doc.dirty(), "the file holds Mine");
    redo(&mut doc, "person");
    assert_eq!(value(&mut doc, "A1"), "Mine");
    assert!(!doc.dirty());

    // Another program writes the file, and it is read again: it does not hold what a failed save gave.
    let mut doc = SheetDocument::open("Book.xlsx", &file).unwrap();
    let mut other = SheetDocument::open("Book.xlsx", &file).unwrap();
    other.execute("cell.set", json!({ "cell": "A1", "input": "Theirs" })).unwrap();
    let fresh = SheetDocument::open("Book.xlsx", &other.save(None).unwrap()).unwrap();
    doc.version().unwrap();
    doc.save(None).unwrap();
    assert!(doc.reconcile_reread(&fresh).unwrap());
    doc.mark_saved();
    assert!(!doc.dirty(), "the workbook is the file read again");
    write(&mut doc, "A1", "Mine", &person);
    assert!(doc.dirty());
    undo(&mut doc, "person");
    assert_eq!(value(&mut doc, "A1"), "Theirs");
    assert!(!doc.dirty());
}

// regressions/issue-host-change-in-person-undo
#[test]
fn a_host_s_change_is_no_step_of_the_person_s() {
    let (person, _, host) = people();
    let mut doc = workbook();
    write(&mut doc, "B1", "From the workflow", &host);
    assert!(!doc.can_undo(), "the person has done nothing");
    undo(&mut doc, "person");
    assert_eq!(value(&mut doc, "B1"), "From the workflow");
    assert!(doc.dirty(), "the file lacks the host's change");

    write(&mut doc, "A1", "Mine", &person);
    write(&mut doc, "B1", "Again", &host);
    undo(&mut doc, "person");
    assert_eq!((value(&mut doc, "A1"), value(&mut doc, "B1")), (json!("One"), json!("Again")), "their own last step");
    assert!(!doc.can_undo());
    write(&mut doc, "B1", "Once more", &host);
    assert!(doc.can_redo(), "a host's change keeps what can be redone");
    redo(&mut doc, "person");
    assert_eq!((value(&mut doc, "A1"), value(&mut doc, "B1")), (json!("Mine"), json!("Once more")));
}
