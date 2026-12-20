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
