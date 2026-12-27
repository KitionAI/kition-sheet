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
    assert!(doc.dirty(), "the bytes given before may yet be written over what was read");
    write(&mut doc, "A1", "Mine", &person);
    assert!(doc.dirty());
    undo(&mut doc, "person");
    assert_eq!(value(&mut doc, "A1"), "Theirs");
    assert!(doc.dirty());
    // The bytes that were given before that reached the file after all.
    doc.mark_saved();
    assert!(doc.dirty(), "the file holds One");
    save(&mut doc);
}

// regressions/issue-failed-run-undo
#[test]
fn a_failed_save_says_nothing_of_the_one_before_it() {
    let (person, ..) = people();
    let mut doc = workbook();
    write(&mut doc, "A1", "Mine", &person);
    doc.save(None).unwrap();
    // The host says nothing of that save; the next one, of the same words, fails.
    doc.save(None).unwrap();
    doc.save_dropped();
    undo(&mut doc, "person");
    assert_eq!(value(&mut doc, "A1"), "One");
    assert!(doc.dirty(), "the file may hold Mine");
    redo(&mut doc, "person");
    undo(&mut doc, "person");
    assert!(doc.dirty(), "whatever is taken back since");
    save(&mut doc);
    redo(&mut doc, "person");
    undo(&mut doc, "person");
    assert!(!doc.dirty(), "a save that is marked settles it");
}

// regressions/issue-failed-run-undo
#[test]
fn a_save_that_fails_after_an_undo_to_the_file_leaves_nothing_unsaved() {
    let (person, ..) = people();
    let mut doc = workbook();
    write(&mut doc, "A1", "Mine", &person);
    doc.save(None).unwrap();
    undo(&mut doc, "person");
    assert!(doc.dirty(), "Mine may be written yet");
    doc.save_dropped();
    assert!(!doc.dirty(), "the file holds One still");
    // Changed after the undo, it is not what the file holds.
    write(&mut doc, "A1", "Mine", &person);
    doc.save(None).unwrap();
    undo(&mut doc, "person");
    write(&mut doc, "A1", "Again", &person);
    doc.save_dropped();
    assert!(doc.dirty());
}

/// Bytes that a save gave and nobody answered for may be written over a file that was read again since:
/// then the workbook is not known to be what its file holds, whatever is taken back.
// regressions/issue-late-save-after-reread
#[test]
fn a_save_not_answered_for_may_come_after_the_file_was_read_again() {
    let book = |text: &str| {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        doc.execute("cell.set", json!({ "cell": "A1", "input": text })).unwrap();
        doc.save(None).unwrap()
    };
    // The very file that was there, or one written anew each time, whose objects have other ids.
    let files = ["One", "Theirs"].map(|text| (text, book(text)));
    saves_not_answered_for(&|text| SheetDocument::open("Book.xlsx", &files.iter().find(|(said, _)| *said == text).unwrap().1).unwrap());
    saves_not_answered_for(&|text| SheetDocument::open("Book.xlsx", &book(text)).unwrap());
}

/// `with` opens a file that holds these words.
fn saves_not_answered_for(with: &dyn Fn(&str) -> SheetDocument) {
    let (person, ..) = people();
    let read_again = |doc: &mut SheetDocument, text: &str| {
        doc.version().unwrap();
        assert!(doc.reconcile_reread(&with(text)).unwrap());
        assert_eq!(value(doc, "A1"), text);
    };
    let edit_and_undo = |doc: &mut SheetDocument| {
        write(doc, "A2", "More", &person);
        assert!(doc.dirty());
        undo(doc, "person");
    };
    // The file held One while Mine was written; it was read before that reached it.
    let mut doc = with("One");
    write(&mut doc, "A1", "Mine", &person);
    doc.save(None).unwrap();
    undo(&mut doc, "person");
    read_again(&mut doc, "One");
    assert!(doc.dirty(), "Mine may be written yet");
    edit_and_undo(&mut doc);
    assert!(doc.dirty());
    // Another save, which fails, says nothing of the first; one that is in the file does.
    doc.save(None).unwrap();
    doc.save_dropped();
    assert!(doc.dirty());
    save(&mut doc);
    edit_and_undo(&mut doc);
    assert!(!doc.dirty());
    // The first save failed: the file is what was read.
    write(&mut doc, "A1", "Mine", &person);
    doc.save(None).unwrap();
    read_again(&mut doc, "Theirs");
    assert!(doc.dirty());
    doc.save_dropped();
    assert!(!doc.dirty());
    edit_and_undo(&mut doc);
    assert!(!doc.dirty());

    // Another save followed the one of Mine before the file was read again.
    let mut doc = with("One");
    write(&mut doc, "A1", "Mine", &person);
    doc.save(None).unwrap();
    undo(&mut doc, "person");
    doc.save(None).unwrap();
    read_again(&mut doc, "One");
    doc.save_dropped();
    assert!(doc.dirty(), "Mine may be written yet");
    save(&mut doc);

    // What the file holds was given twice: that says nothing while the file is that one.
    let mut doc = with("One");
    doc.save(None).unwrap();
    doc.save(None).unwrap();
    edit_and_undo(&mut doc);
    assert!(!doc.dirty(), "whatever is written, it is One");
    doc.save_dropped();
    read_again(&mut doc, "One");
    assert!(!doc.dirty(), "it is the same file");
    read_again(&mut doc, "Theirs");
    assert!(doc.dirty(), "One may be written over it yet");
    save(&mut doc);
    edit_and_undo(&mut doc);
    assert!(!doc.dirty());
}

/// `file` with `new` for `old` in its first sheet.
fn with_sheet(file: &[u8], old: &str, new: &str) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut from = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let mut to = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for at in 0..from.len() {
        let mut part = from.by_index(at).unwrap();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).unwrap();
        if part.name() == "xl/worksheets/sheet1.xml" {
            let text = String::from_utf8(bytes).unwrap();
            assert_eq!(text.matches(old).count(), 1, "{text}");
            bytes = text.replace(old, new).into_bytes();
        }
        to.start_file(part.name(), zip::write::SimpleFileOptions::default()).unwrap();
        to.write_all(&bytes).unwrap();
    }
    to.finish().unwrap().into_inner()
}

/// The file read again shows the workbook that a save under way gave, and keeps another rule that Sheet
/// does not show: once that save has written over it, the file lacks the rule until the next one.
// regressions/issue-late-save-after-reread
#[test]
fn a_late_save_over_what_only_the_file_keeps_leaves_it_unsaved() {
    let (person, ..) = people();
    let rule = concat!(
        r#"<extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main">"#,
        r#"<x14:conditionalFormattings xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:conditionalFormatting>"#,
        r#"<x14:cfRule type="expression" priority="6" id="{0000000A-0000-4000-8000-000000000003}"><xm:f>B1&gt;10</xm:f></x14:cfRule>"#,
        r#"<xm:sqref>B1:B3</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#
    );
    let first = workbook();
    let file = with_sheet(&first.save(None).unwrap(), "</worksheet>", rule);
    for theirs in [false, true] {
        let mut doc = SheetDocument::open("Book.xlsx", &file).unwrap();
        doc.version().unwrap();
        write(&mut doc, "A1", "Mine", &person);
        let given = doc.save(None).unwrap();
        let now = if theirs { with_sheet(&given, "B1&gt;10", "B1&gt;20") } else { given };
        assert!(doc.reconcile_reread(&SheetDocument::open("Book.xlsx", &now).unwrap()).unwrap());
        assert_eq!(value(&mut doc, "A1"), "Mine");
        doc.mark_saved();
        assert_eq!(doc.dirty(), theirs, "the file has the rule of the save");
        let next = doc.save(None).unwrap();
        doc.mark_saved();
        assert!(!doc.dirty());
        with_sheet(&next, if theirs { "B1&gt;20" } else { "B1&gt;10" }, "");
    }
}

// regressions/issue-failed-run-undo
#[test]
fn a_step_back_to_words_typed_again_is_the_file() {
    let (person, ..) = people();
    let mut doc = workbook();
    for text in ["Two", "One", "Three"] {
        write(&mut doc, "A1", text, &person);
    }
    undo(&mut doc, "person");
    assert_eq!(value(&mut doc, "A1"), "One");
    assert!(!doc.dirty(), "typed, not undone, and what the file holds");
    doc.execute("edit.undo", json!({ "scope": "person", "steps": 2 })).unwrap();
    assert!(!doc.dirty(), "the first One");
    doc.execute("edit.redo", json!({ "scope": "person", "steps": 3 })).unwrap();
    assert_eq!(value(&mut doc, "A1"), "Three");
    assert!(doc.dirty());
}

/// In manual calculation the file keeps the results: calculated while a save is written, they are not
/// those of its bytes.
// regressions/issue-failed-run-undo
#[test]
fn results_calculated_while_a_save_is_written_are_unsaved() {
    for name in ["Book.xlsx", "Book.ksheet"] {
        let (person, ..) = people();
        let mut doc = SheetDocument::create(name, 0, 0).unwrap();
        doc.execute("cell.set", json!({ "cell": "A1", "input": "3" })).unwrap();
        doc.execute("cell.set", json!({ "cell": "B1", "input": "=A1*2" })).unwrap();
        doc.execute("formula.calculationOptions", json!({ "mode": "manual" })).unwrap();
        doc.execute("cell.set", json!({ "cell": "A1", "input": "5" })).unwrap();
        assert_eq!(value(&mut doc, "B1"), 6.0, "{name}: held");
        doc.save(None).unwrap();
        doc.execute("formula.calculateNow", json!({})).unwrap();
        assert_eq!(value(&mut doc, "B1"), 10.0, "{name}");
        doc.mark_saved();
        assert!(doc.dirty(), "{name}: the file shows 6");
        save(&mut doc);
        // Back at the same words, the result is still the one the file has.
        write(&mut doc, "C1", "Note", &person);
        undo(&mut doc, "person");
        assert_eq!((value(&mut doc, "B1"), doc.dirty()), (json!(10.0), false), "{name}");
    }
}

// regressions/issue-host-change-in-person-undo
#[test]
fn a_host_s_change_is_no_step_of_the_person_s() {
    let (person, _, host) = people();
    let mut doc = workbook();
    write(&mut doc, "B1", "From the workflow", &host);
    assert!(!doc.can_undo(), "the person has done nothing");
    assert!(doc.execute("edit.undo", json!({ "scope": "person" })).is_err(), "so there is nothing to undo");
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
