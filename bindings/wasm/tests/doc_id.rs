//! A saved `.xlsx` names the KDM document it is a copy of (kit-data sheet.md Q5): opened again
//! without the KDM state (in another workspace, say), it is the same document.

use kdm_model::SheetModel;
use kition_kit::KitDocument;
use kition_kit::kdm::{ActorId, KdmState};
use kition_kit::session::KitModel;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

const NAME: &str = "Carried.xlsx";

fn doc_id(doc: &mut SheetDocument) -> String {
    doc.version().unwrap_or_else(|error| panic!("version: {error}"));
    let snapshot = doc.snapshot().unwrap_or_else(|error| panic!("snapshot: {error}"));
    KdmState::load(SheetModel::schema(), &snapshot, ActorId::random()).unwrap_or_else(|error| panic!("load: {error}")).doc_id().to_string()
}

#[test]
fn a_saved_workbook_opens_elsewhere_as_the_same_document() {
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap_or_else(|error| panic!("create: {error}"));
    doc.execute("cell.set", json!({ "cell": "A1", "input": "kept" })).unwrap_or_else(|error| panic!("cell.set: {error}"));
    let id = doc_id(&mut doc);
    let saved = doc.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}"));
    let mut opened = SheetDocument::open(NAME, &saved).unwrap_or_else(|error| panic!("open: {error}"));
    assert_eq!(doc_id(&mut opened), id);
    // Saved again unchanged, the file is the same bytes and names the same document.
    assert_eq!(opened.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}")), saved);
    // A new workbook is another document.
    let mut other = SheetDocument::create("Other.xlsx", 0, 0).unwrap_or_else(|error| panic!("create: {error}"));
    assert_ne!(doc_id(&mut other), id);
}
