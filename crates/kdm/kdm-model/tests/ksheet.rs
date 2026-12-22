//! The `.ksheet` file holds the workbook's state and no history (kit-data sheet.md Q8): the
//! record of row and column moves a shared KDM state keeps (`axisChanges`, `axisHistory`) and the
//! rows and columns deleted that nothing names are left out; a deleted line a reference still
//! ends on (a print area, a range) stays, as that reference resolves through it. The document, its
//! sheets and its cells keep their ids, and the same state writes the same bytes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::{SharedBlobs, new_kdm_state, rich};
use kdm_model::{SheetModel, ksheet};
use kition_kit::kdm::{ActorId, KdmState, Origin};
use kition_kit::session::KitModel;
use serde_json::{Value, json};

#[test]
fn a_ksheet_leaves_the_move_record_and_deleted_lines_out_and_keeps_the_ids() {
    let blobs = SharedBlobs::default();
    let (mut kdm_state, _) = new_kdm_state(&rich(), &blobs);
    let root = kdm_state.root_id().unwrap();
    let sheet = kdm_state.list(&root, "sheets").unwrap()[0].clone();
    let rows = kdm_state.list(&sheet, "rows").unwrap();
    // The last row is where the print area ends; a row added after it is named by nothing.
    let named = rows.last().unwrap().clone();
    let mut doomed = None;
    // A move record and deleted rows, as a shared workbook's KDM state holds them.
    kdm_state
        .transact(&Origin::system("test"), |tx| {
            let row = tx.create("Row", Default::default())?;
            tx.list_insert(&sheet, "rows", rows.len(), &row)?;
            tx.set(&row, "gone", json!(true))?;
            tx.set(&named, "gone", json!(true))?;
            doomed = Some(row);
            let change = tx.create("AxisChange", Default::default())?;
            tx.set(&change, "change", json!({ "id": change.as_str(), "axis": "rows", "count": 1, "kind": "delete", "spans": [] }))?;
            tx.list_insert(&sheet, "axisChanges", 0, &change)?;
            tx.set(&sheet, "axisHistory", json!([{ "id": change.as_str() }]))
        })
        .unwrap();
    let doomed = doomed.unwrap();
    let bytes = ksheet::encode(&kdm_state).unwrap();
    assert_eq!(ksheet::encode(&kdm_state).unwrap(), bytes, "the same state writes the same bytes");
    let file = ksheet::open(&bytes, ActorId::random()).unwrap();
    assert_eq!(file.doc_id(), kdm_state.doc_id());
    assert_eq!(file.list(&root, "sheets").unwrap(), kdm_state.list(&root, "sheets").unwrap());
    assert!(file.list(&sheet, "axisChanges").unwrap().is_empty());
    assert_eq!(file.get(&sheet, "axisHistory").unwrap_or(Value::Null), Value::Null);
    assert_eq!(file.list(&sheet, "rows").unwrap(), rows, "the deleted row nothing names is left out, the others keep their ids");
    assert!(!file.exists(&doomed));
    assert_eq!(file.get(&named, "gone").unwrap(), json!(true), "a deleted row the print area ends on stays");
    // Opened, it is the same workbook.
    let read = |kdm_state: &KdmState| kdm_model::normalize(&kdm_model::read_document(kdm_state, &blobs).unwrap().0);
    assert_eq!(read(&file), read(&kdm_state));
    // The schema it is of is the kit's.
    assert_eq!(file.schema().schema_version, SheetModel::schema().schema_version);
}

/// Entries this build does not know are written back after the content, in the order read, for the
/// same document only (KitModel M25).
#[test]
fn unknown_entries_are_written_back_for_the_same_document_only() {
    let blobs = SharedBlobs::default();
    let (kdm_state, _) = new_kdm_state(&rich(), &blobs);
    let mut parts = kition_sheet_ksheet::read(&ksheet::encode(&kdm_state).unwrap()).unwrap();
    parts.extra = vec![("later/z.json".into(), b"{\"kept\":true}".to_vec()), ("a.bin".into(), vec![0, 159, 146, 150])];
    let bytes = kition_sheet_ksheet::write(&parts).unwrap();
    let base = ksheet::open_file(&bytes).unwrap().base;
    let file = ksheet::open(&bytes, ActorId::random()).unwrap();
    assert_eq!(ksheet::save_file(&file, Some(&base)).unwrap(), bytes, "an unchanged document saves to the same bytes");
    let (other, _) = new_kdm_state(&rich(), &blobs);
    assert_ne!(other.doc_id().to_string(), base.doc_id());
    let saved = ksheet::save_file(&other, Some(&base)).unwrap();
    assert!(kition_sheet_ksheet::read(&saved).unwrap().extra.is_empty(), "another document takes none");
}

/// A file holds content, never a host's snapshot (data model C10): one whose `content.json` has a
/// `version` is refused as damaged, also when it names an object it does not hold, which only a
/// snapshot may (C13). The same state as content opens.
#[test]
fn a_file_holding_a_hosts_snapshot_is_refused() {
    let blobs = SharedBlobs::default();
    let (kdm_state, _) = new_kdm_state(&rich(), &blobs);
    let bytes = ksheet::encode(&kdm_state).unwrap();
    ksheet::open(&bytes, ActorId::random()).unwrap();
    let mut parts = kition_sheet_ksheet::read(&bytes).unwrap();
    parts.content = kdm_state.snapshot().unwrap();
    let whole = kition_sheet_ksheet::write(&parts).unwrap();
    let mut dangling: Value = serde_json::from_slice(&parts.content).unwrap();
    let root = kdm_state.root_id().unwrap().to_string();
    dangling["objects"][&root]["sheets"].as_array_mut().unwrap().push(json!("0000000000000000000gone"));
    parts.content = serde_json::to_vec(&dangling).unwrap();
    for file in [whole, kition_sheet_ksheet::write(&parts).unwrap()] {
        for refused in [ksheet::open(&file, ActorId::random()).err(), ksheet::open_file(&file).err(), ksheet::decode(&file).err()] {
            let said = refused.expect("a snapshot is no file").to_string();
            assert!(said.contains("damaged") && said.contains("version"), "{said}");
        }
    }
}
