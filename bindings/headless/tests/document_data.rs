//! The document data kept beside a workbook (document-data standard section 5) through the real
//! `kition-sheet` process with a workspace, as `kition mcp` runs it: saving a workbook whose data
//! has no entry yet keeps its comments part with the headless document's KDM state
//! (`model.state`), and the next session brings the part in (`model.reconcileComments`) and keeps
//! the thread. Before, neither method was served and a headless save kept no part.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kit::KitDocument;
use kition_kits::{Caller, KitDefinition, KitManager};
use kition_sheet_kit::SheetDocument;
use serde_json::{Map, Value, json};

const FILE: &str = "Book.xlsx";

fn kits(dir: &Path) -> KitManager {
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    KitManager::new(Some(dir.to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))])
}

/// The files named `name` under `dir`.
fn found(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(found(&path, name));
        } else if path.file_name().is_some_and(|file| file == name) {
            out.push(path);
        }
    }
    out
}

async fn bodies(kits: &KitManager) -> Vec<String> {
    let view = kits.open(Caller::User, FILE).await.unwrap();
    let listed = kits.execute(Caller::User, view.kit_id, &view.document_id, "comment.list", Map::new()).await.unwrap().result.unwrap();
    let threads = listed.get("threads").unwrap_or(&listed).as_array().cloned().unwrap_or_default();
    threads
        .iter()
        .flat_map(|thread| thread["comments"].as_array().cloned().unwrap_or_default())
        .filter_map(|comment| comment["body"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_headless_save_keeps_the_comments_part_and_the_next_session_brings_it_in() {
    let temp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(temp.path()).unwrap();
    std::fs::write(dir.join(FILE), SheetDocument::create(FILE, 0, 0).unwrap().save(None).unwrap()).unwrap();

    let first = kits(&dir);
    let view = first.open(Caller::User, FILE).await.unwrap();
    let thread = json!({"anchor": {"label": "Sheet1!B2"}, "body": "Check the total", "author": "Ann"});
    first.execute(Caller::User, view.kit_id, &view.document_id, "comment.add", thread.as_object().cloned().unwrap()).await.unwrap();
    first.save(Caller::User, view.kit_id, &view.document_id).await.unwrap();
    first.shutdown().await;
    let parts = found(&dir.join(".kition"), "comments.json");
    assert_eq!(parts.len(), 1, "the save keeps the comments part beside the workbook: {parts:?}");
    let part: Value = serde_json::from_slice(&std::fs::read(&parts[0]).unwrap()).unwrap();
    assert_eq!(part["role"], "mirror", "an .xlsx holds its comments: {part}");
    assert_eq!(part["threads"][0]["comments"][0]["body"], "Check the total", "{part}");
    assert_eq!(found(&dir.join(".kition"), "state.bin").len(), 1, "with the headless document's KDM state");

    let second = kits(&dir);
    assert_eq!(bodies(&second).await, ["Check the total"], "the stored part is brought in, the thread kept");
    second.shutdown().await;
}
