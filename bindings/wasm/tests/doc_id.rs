//! A saved `.xlsx` carries no Kition identity (document-data A1): opened again without the KDM
//! state (in another workspace, say), it is a new KDM state of the same workbook.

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
fn a_saved_workbook_names_no_document_and_opens_elsewhere_as_a_new_one() {
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap_or_else(|error| panic!("create: {error}"));
    doc.execute("cell.set", json!({ "cell": "A1", "input": "kept" })).unwrap_or_else(|error| panic!("cell.set: {error}"));
    let id = doc_id(&mut doc);
    let saved = doc.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}"));
    assert!(!saved.windows(id.len()).any(|window| window == id.as_bytes()), "the file does not name the document");
    let mut opened = SheetDocument::open(NAME, &saved).unwrap_or_else(|error| panic!("open: {error}"));
    assert_ne!(doc_id(&mut opened), id, "opened from the file alone, a new KDM state");
    assert_eq!(opened.execute("cell.get", json!({ "cell": "A1" })).unwrap_or_else(|error| panic!("cell.get: {error}"))["value"], json!("kept"));
    // Saved again unchanged, the file is the same bytes.
    assert_eq!(opened.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}")), saved);
}
