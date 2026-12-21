//! The `.ksheet` file, Kition Sheet's own format (kit-data sheet.md Q1, Q8): its content is the
//! workbook's KDM state content, so opened it is the same document with the same ids; it holds no
//! formula results (calculated again on open) and no rows or columns deleted (the record of row
//! and column moves: `crates/kdm/kdm-model/tests/ksheet.rs`); the same state saves to the same bytes; and a workbook goes `.xlsx` → `.ksheet` →
//! `.xlsx` keeping its cells.

use kdm_model::SheetModel;
use kition_kit::KitDocument;
use kition_kit::kdm::{ActorId, KdmState};
use kition_kit::session::KitModel;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const NAME: &str = "Budget.ksheet";

fn run(doc: &mut SheetDocument, id: &str, params: Value) -> Value {
    doc.execute(id, params).unwrap_or_else(|error| panic!("{id}: {error}"))
}

fn value(doc: &mut SheetDocument, cell: &str) -> Value {
    run(doc, "cell.get", json!({ "cell": cell }))["value"].clone()
}

fn kdm_state_of(doc: &mut SheetDocument) -> KdmState {
    doc.version().unwrap_or_else(|error| panic!("version: {error}"));
    let snapshot = doc.snapshot().unwrap_or_else(|error| panic!("snapshot: {error}"));
    KdmState::load(SheetModel::schema(), &snapshot, ActorId::random()).unwrap_or_else(|error| panic!("load: {error}"))
}

/// A workbook with a label, numbers, a formula, and a row inserted and one deleted.
fn budget() -> SheetDocument {
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap_or_else(|error| panic!("create: {error}"));
    // The KDM state first, so it records every edit (a shared workbook's).
    doc.version().unwrap_or_else(|error| panic!("version: {error}"));
    run(&mut doc, "cell.set", json!({ "cell": "A1", "input": "Rent" }));
    run(&mut doc, "cell.set", json!({ "cell": "B1", "input": "1200" }));
    run(&mut doc, "cell.set", json!({ "cell": "B2", "input": "300" }));
    run(&mut doc, "cell.set", json!({ "cell": "C1", "input": "=SUM(B1:B2)" }));
    run(&mut doc, "row.insert", json!({ "rows": "2:2" }));
    run(&mut doc, "cell.set", json!({ "cell": "A2", "input": "gone" }));
    run(&mut doc, "row.delete", json!({ "rows": "2:2" }));
    doc
}

#[test]
fn a_ksheet_opens_as_the_same_document_with_its_values_calculated() {
    let mut doc = budget();
    let original = kdm_state_of(&mut doc);
    let bytes = doc.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}"));
    assert!(kition_sheet_ksheet::is_container(&bytes));
    let parts = kition_sheet_ksheet::read(&bytes).unwrap_or_else(|error| panic!("read: {error}"));
    assert_eq!(parts.meta.kit, "kit.sheet");
    assert_eq!(parts.meta.doc_id, original.doc_id().to_string());

    let mut opened = SheetDocument::open(NAME, &bytes).unwrap_or_else(|error| panic!("open: {error}"));
    assert_eq!(value(&mut opened, "A1"), json!("Rent"));
    assert_eq!(value(&mut opened, "C1"), json!(1500.0), "the formula is calculated again on open");
    assert_eq!(value(&mut opened, "B2"), json!(300.0), "the deleted row is gone");
    let reopened = kdm_state_of(&mut opened);
    assert_eq!(reopened.doc_id(), original.doc_id(), "the same document");
    let sheets =
        |kdm_state: &KdmState| kdm_state.list(&kdm_state.root_id().unwrap_or_else(|| panic!("root")), "sheets").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(sheets(&reopened), sheets(&original), "the same object ids");
    let cells = |kdm_state: &KdmState| kdm_state.map_entries(&sheets(kdm_state)[0], "cells").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(cells(&reopened), cells(&original));
    // Saved again unchanged: the same bytes.
    assert_eq!(opened.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}")), bytes);
}

#[test]
fn a_ksheet_holds_no_formula_results_and_no_deleted_rows() {
    let mut doc = budget();
    let live = kdm_state_of(&mut doc);
    let sheet = live.list(&live.root_id().unwrap_or_else(|| panic!("root")), "sheets").unwrap_or_else(|e| panic!("{e}"))[0].clone();
    assert!(
        live.list(&sheet, "rows").unwrap_or_default().iter().any(|line| live.get(line, "gone").ok() == Some(json!(true))),
        "and keeps the deleted row"
    );
    let bytes = doc.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}"));
    let content = kition_sheet_ksheet::read(&bytes).unwrap_or_else(|error| panic!("read: {error}")).content;
    let text = String::from_utf8_lossy(&content);
    assert!(!text.contains("1500"), "no formula result");
    let file = KdmState::load(SheetModel::schema(), &content, ActorId::random()).unwrap_or_else(|error| panic!("load: {error}"));
    for field in ["rows", "columns"] {
        for line in file.list(&sheet, field).unwrap_or_default() {
            assert_ne!(file.get(&line, "gone").ok(), Some(json!(true)), "no deleted {field}");
        }
    }
}

#[test]
fn a_workbook_goes_xlsx_to_ksheet_to_xlsx_keeping_its_cells() {
    let mut doc = budget();
    let xlsx = doc.save(Some("Budget.xlsx")).unwrap_or_else(|error| panic!("save: {error}"));
    let mut from_xlsx = SheetDocument::open("Budget.xlsx", &xlsx).unwrap_or_else(|error| panic!("open: {error}"));
    let ksheet = from_xlsx.bytes_as(NAME).unwrap_or_else(|error| panic!("bytes_as: {error}"));
    let mut from_ksheet = SheetDocument::open(NAME, &ksheet).unwrap_or_else(|error| panic!("open: {error}"));
    let again = from_ksheet.save(Some("Again.xlsx")).unwrap_or_else(|error| panic!("save: {error}"));
    let mut back = SheetDocument::open("Again.xlsx", &again).unwrap_or_else(|error| panic!("open: {error}"));
    for (cell, expected) in [("A1", json!("Rent")), ("B1", json!(1200.0)), ("B2", json!(300.0)), ("C1", json!(1500.0))] {
        assert_eq!(value(&mut back, cell), expected, "{cell}");
    }
    assert_eq!(run(&mut back, "cell.get", json!({ "cell": "C1" }))["formula"], run(&mut doc, "cell.get", json!({ "cell": "C1" }))["formula"]);
    // An .xlsx carries no Kition identity (5364899d): opened, it is a document of its own.
    assert_ne!(kdm_state_of(&mut back).doc_id(), kdm_state_of(&mut from_ksheet).doc_id(), "the .xlsx names no document");
}

#[test]
fn bytes_that_are_not_a_ksheet_are_refused_by_name() {
    for (bytes, reason) in [(&b"not a zip"[..], "not-a-sheet"), (&b"PK\x03\x04broken"[..], "not-a-sheet")] {
        let error = SheetDocument::open(NAME, bytes).err().unwrap_or_else(|| panic!("opened"));
        assert!(error.contains(reason), "{error}");
    }
    let no_document = kition_sheet_ksheet::write(&kition_sheet_ksheet::Container {
        meta: kition_sheet_ksheet::Meta { doc_id: "d".into(), ..Default::default() },
        content: b"{}".to_vec(),
        extra: Vec::new(),
    })
    .unwrap_or_else(|error| panic!("write: {error}"));
    let error = SheetDocument::open(NAME, &no_document).err().unwrap_or_else(|| panic!("opened"));
    assert!(error.contains("damaged") || error.contains("not-a-sheet"), "{error}");
}

/// `bytes` with two entries this build does not know after its content.
fn with_entries(bytes: &[u8]) -> Vec<u8> {
    let mut parts = kition_sheet_ksheet::read(bytes).unwrap_or_else(|error| panic!("read: {error}"));
    parts.extra = kept_entries();
    kition_sheet_ksheet::write(&parts).unwrap_or_else(|error| panic!("write: {error}"))
}

fn kept_entries() -> Vec<(String, Vec<u8>)> {
    vec![("later/z.json".into(), b"{\"kept\":true}".to_vec()), ("a.bin".into(), vec![0, 159, 146, 150])]
}

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    kition_sheet_ksheet::read(bytes).unwrap_or_else(|error| panic!("read: {error}")).extra
}

/// Entries of a `.ksheet` this build does not know are kept byte for byte and written back in the
/// order read (KitModel M25), however the workbook was opened: from the file alone, or with the KDM
/// state the host stored for it, as the editor does, whether the file changed since or not.
#[test]
fn entries_the_kit_does_not_know_survive_an_edit_and_a_save() {
    let mut doc = budget();
    let bytes = with_entries(&doc.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}")));
    let (snapshot, blobs) = (doc.snapshot().unwrap_or_else(|e| panic!("{e}")), doc.blobs().unwrap_or_else(|e| panic!("{e}")));
    run(&mut doc, "cell.set", json!({ "cell": "A1", "input": "Changed since" }));
    let newer = doc.snapshot().unwrap_or_else(|e| panic!("{e}"));
    let opened = [
        ("alone", SheetDocument::open(NAME, &bytes)),
        ("with its KDM state", SheetDocument::open_with_kdm_state(NAME, &bytes, &snapshot, &blobs)),
        ("unchanged since", SheetDocument::open_with_kdm_state_keeping(NAME, &bytes, &snapshot, &blobs, true)),
        ("changed since", SheetDocument::open_with_kdm_state(NAME, &bytes, &newer, &blobs)),
    ];
    for (how, opened) in opened {
        let mut opened = opened.unwrap_or_else(|error| panic!("{how}: {error}"));
        let unchanged = opened.save(Some(NAME)).unwrap_or_else(|error| panic!("{how}: {error}"));
        assert_eq!(entries(&unchanged), kept_entries(), "{how}: saved unchanged");
        run(&mut opened, "cell.set", json!({ "cell": "A4", "input": "more" }));
        let saved = opened.save(Some(NAME)).unwrap_or_else(|error| panic!("{how}: {error}"));
        assert_eq!(entries(&saved), kept_entries(), "{how}: saved after an edit");
        let beside = opened.bytes_as("Copy.ksheet").unwrap_or_else(|error| panic!("{how}: {error}"));
        assert_eq!(entries(&beside), kept_entries(), "{how}: a copy written beside it");
        run(&mut opened, "view.newWindow", json!({}));
        let window = opened.save(Some(NAME)).unwrap_or_else(|error| panic!("{how}: {error}"));
        assert_eq!(entries(&window), kept_entries(), "{how}: saved from another window on it");
    }
}

/// The entries are their document's: a stored KDM state of another document does not take them (the
/// file opens as its own document, with them), nor does a new workbook.
#[test]
fn entries_the_kit_does_not_know_stay_with_their_document() {
    let mut doc = budget();
    let file = with_entries(&doc.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}")));
    let id = kdm_state_of(&mut doc).doc_id().to_string();
    // The same content under another id: only the id tells the two documents apart.
    let fork = SheetDocument::fork_file(&file, "ksheet").unwrap_or_else(|error| panic!("fork: {error}"));
    let mut other = SheetDocument::open(NAME, &fork).unwrap_or_else(|error| panic!("open: {error}"));
    let stored = other.snapshot().unwrap_or_else(|e| panic!("{e}"));
    assert_ne!(kdm_state_of(&mut other).doc_id().to_string(), id);
    let mut opened = SheetDocument::open_with_kdm_state(NAME, &file, &stored, &[]).unwrap_or_else(|error| panic!("open: {error}"));
    assert_eq!(kdm_state_of(&mut opened).doc_id().to_string(), id, "the file is its own document");
    assert_eq!(entries(&opened.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}"))), kept_entries());

    let new = SheetDocument::create("New.ksheet", 0, 0).unwrap_or_else(|error| panic!("create: {error}"));
    assert!(entries(&new.save(Some("New.ksheet")).unwrap_or_else(|error| panic!("save: {error}"))).is_empty());
}
