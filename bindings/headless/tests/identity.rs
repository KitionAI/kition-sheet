//! `file.identity` and `file.fork` (Kit Process Protocol section 5.6, KitModel M7a)
//! through the real `kition-sheet` process: a `.ksheet` holds the workbook's KDM state (its content);
//! an `.xlsx` is written from the workbook and embeds no KDM state. Its `xl/kition/identities.json` part keeps object ids for the next open, but no
//! document id and no history, so the file carries no document id and opening it makes a new
//! KDM state each time. A host learns that without parsing the file, and a fork of a workbook is the
//! same bytes, with no id.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kit_host::{HeadlessKit, LaunchOptions};
use kition_sheet_kit::SheetDocument;
use serde_json::json;

const LIMIT: Duration = Duration::from_secs(30);

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kition-sheet-identity-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

async fn launch(dir: &Path) -> HeadlessKit {
    let mut options = LaunchOptions::new(env!("CARGO_BIN_EXE_kition-sheet"));
    options.workspace = Some(dir.to_path_buf());
    HeadlessKit::launch(options).await.unwrap()
}

/// A workbook the kit saved: a label, a number and a formula.
fn workbook() -> Vec<u8> {
    let mut doc = SheetDocument::create("Budget.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": "Rent" })).unwrap();
    doc.execute("cell.set", json!({ "cell": "B1", "input": "1200" })).unwrap();
    doc.execute("cell.set", json!({ "cell": "C1", "input": "=B1*2" })).unwrap();
    doc.save(Some("Budget.xlsx")).unwrap()
}

/// That workbook as another program writes it: re-encoded from the workbook.
fn foreign_workbook() -> Vec<u8> {
    let wb = kition_sheet_kit::kdm_model::decode("Budget.xlsx", &workbook()).unwrap();
    let bytes = kition_sheet_kit::kdm_model::encode("Budget.xlsx", &wb).unwrap();
    assert!(!holds_doc_id(&bytes), "no Kition document id");
    bytes
}

/// Whether a package holds a Kition document id anywhere (a `<docId>` part).
fn holds_doc_id(package: &[u8]) -> bool {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    (0..zip.len()).any(|i| {
        let mut bytes = Vec::new();
        zip.by_index(i).unwrap().read_to_end(&mut bytes).unwrap();
        bytes.windows(b"<docId>".len()).any(|window| window == b"<docId>")
    })
}

/// An `.xlsx` Kition saved carries no Kition identity (document-data A1): it and a byte copy name
/// no document, and its fork is the same bytes with no id, that opens as the same workbook.
#[tokio::test]
async fn an_xlsx_names_no_document_and_forks_as_the_same_bytes() {
    let dir = workspace("xlsx");
    let bytes = workbook();
    assert!(!holds_doc_id(&bytes), "a saved workbook names no document");
    std::fs::write(dir.join("Budget.xlsx"), &bytes).unwrap();
    std::fs::copy(dir.join("Budget.xlsx"), dir.join("Copy.xlsx")).unwrap();
    let kit = launch(&dir).await;
    for path in ["Budget.xlsx", "Copy.xlsx"] {
        assert_eq!(kit.identity(path, LIMIT).await.unwrap().doc_id, None, "{path}");
    }
    let fork = kit.fork("Budget.xlsx", "Fork.xlsx", LIMIT).await.unwrap();
    assert_eq!(fork.doc_id, None, "the fork names no document");
    let forked = std::fs::read(dir.join("Fork.xlsx")).unwrap();
    assert_eq!(forked, bytes, "the fork is the same bytes");
    assert_eq!(std::fs::read(dir.join("Budget.xlsx")).unwrap(), bytes, "the source is unchanged");
    let mut opened = SheetDocument::open("Fork.xlsx", &forked).unwrap();
    assert_eq!(opened.execute("cell.get", json!({ "cell": "C1" })).unwrap()["value"], json!(2400.0));
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_workbook_file_embeds_no_kdm_state_so_it_carries_no_identity_and_forks_unchanged() {
    let dir = workspace("plain");
    let bytes = foreign_workbook();
    std::fs::write(dir.join("Budget.xlsx"), &bytes).unwrap();
    let kit = launch(&dir).await;
    assert!(kit.serves("file.identity"), "{}", kit.capabilities());

    // A workbook, a byte copy of it and an empty file (made for the kit before it saved one)
    // carry no identity: the file holds the workbook, not its KDM state.
    std::fs::copy(dir.join("Budget.xlsx"), dir.join("Copy.xlsx")).unwrap();
    std::fs::write(dir.join("New.xlsx"), b"").unwrap();
    for path in ["Budget.xlsx", "Copy.xlsx", "New.xlsx"] {
        assert_eq!(kit.identity(path, LIMIT).await.unwrap().doc_id, None, "{path}");
    }

    // A fork is the same bytes, with no id, and leaves the source as it was.
    let fork = kit.fork("Budget.xlsx", "Fork.xlsx", LIMIT).await.unwrap();
    assert_eq!(fork.doc_id, None);
    assert_eq!(fork.name, "Fork.xlsx");
    assert!(!fork.version.is_empty());
    assert_eq!(std::fs::read(dir.join("Fork.xlsx")).unwrap(), bytes, "a file without a KDM state forks unchanged");
    assert_eq!(std::fs::read(dir.join("Budget.xlsx")).unwrap(), bytes, "the source is unchanged");
    let mut opened = SheetDocument::open("Fork.xlsx", &std::fs::read(dir.join("Fork.xlsx")).unwrap()).unwrap();
    assert_eq!(opened.execute("cell.get", json!({ "cell": "C1" })).unwrap()["value"], json!(2400.0));
    let empty = kit.fork("New.xlsx", "NewCopy.xlsx", LIMIT).await.unwrap();
    assert_eq!(empty.doc_id, None);
    assert_eq!(std::fs::read(dir.join("NewCopy.xlsx")).unwrap(), b"");

    // A fork never replaces a file.
    std::fs::write(dir.join("Taken.xlsx"), b"someone else's file").unwrap();
    let taken = kit.fork("Budget.xlsx", "Taken.xlsx", LIMIT).await.unwrap_err();
    assert_eq!(taken.reason(), Some("file_conflict"), "{taken}");
    assert_eq!(std::fs::read(dir.join("Taken.xlsx")).unwrap(), b"someone else's file", "the existing file is kept");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}

/// A `.ksheet` holds its workbook's content (kit-data sheet.md Q1): it, and a byte copy, are that
/// document; a fork is a copy under a new id, and leaves the source as it was.
#[tokio::test]
async fn a_ksheet_file_is_its_document_and_forks_under_a_new_id() {
    let dir = workspace("ksheet");
    let mut doc = SheetDocument::create("Budget.ksheet", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": "Rent" })).unwrap();
    doc.execute("cell.set", json!({ "cell": "B1", "input": "1200" })).unwrap();
    let bytes = doc.save(Some("Budget.ksheet")).unwrap();
    let id = kition_sheet_ksheet_id(&bytes);
    std::fs::write(dir.join("Budget.ksheet"), &bytes).unwrap();
    std::fs::copy(dir.join("Budget.ksheet"), dir.join("Copy.ksheet")).unwrap();
    let kit = launch(&dir).await;
    for path in ["Budget.ksheet", "Copy.ksheet"] {
        assert_eq!(kit.identity(path, LIMIT).await.unwrap().doc_id.map(|id| id.to_string()), Some(id.clone()), "{path}");
    }
    let fork = kit.fork("Budget.ksheet", "Fork.ksheet", LIMIT).await.unwrap();
    let fork_id = fork.doc_id.map(|id| id.to_string()).expect("the fork has an id");
    assert_ne!(fork_id, id);
    let forked = std::fs::read(dir.join("Fork.ksheet")).unwrap();
    assert_eq!(kition_sheet_ksheet_id(&forked), fork_id);
    let mut opened = SheetDocument::open("Fork.ksheet", &forked).unwrap();
    assert_eq!(opened.execute("cell.get", json!({ "cell": "B1" })).unwrap()["value"], json!(1200.0));
    assert_eq!(std::fs::read(dir.join("Budget.ksheet")).unwrap(), bytes, "the source is unchanged");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}

/// The document a `.ksheet` holds.
fn kition_sheet_ksheet_id(bytes: &[u8]) -> String {
    kition_sheet_kit::embedded_kdm_state(bytes)
        .unwrap()
        .map(|content| {
            let schema = <kition_sheet_kit::kdm_model::SheetModel as kition_kit::session::KitModel>::schema();
            kition_kit::kdm::KdmState::load(schema, &content, kition_kit::kdm::ActorId::random()).unwrap().doc_id().to_string()
        })
        .expect("a .ksheet holds a KDM state")
}

/// Entries of a `.ksheet` the kit does not know (KitModel M25) come through an agent's edit by the
/// real process, and a fork, a copy of the file under a new id, keeps everything else as it was.
#[tokio::test(flavor = "multi_thread")]
async fn entries_a_ksheet_holds_besides_its_content_survive_an_agents_edit_and_a_fork() {
    let dir = workspace("entries");
    let mut doc = SheetDocument::create("Kept.ksheet", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": "Rent" })).unwrap();
    let mut parts = kition_sheet_ksheet::read(&doc.save(Some("Kept.ksheet")).unwrap()).unwrap();
    parts.extra.push(("later/notes.json".into(), b"{\"kept\":true}".to_vec()));
    std::fs::write(dir.join("Kept.ksheet"), kition_sheet_ksheet::write(&parts).unwrap()).unwrap();

    let definition = kition_kits::KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = kition_kits::KitManager::new(Some(dir.clone()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
    let input = json!({ "path": "Kept.ksheet", "steps": [{ "command": "range.setValues", "params": { "range": "A2", "values": [["Food"]] } }] });
    kition_kits::tools::call_as(&kits, "sheet_run", &input, Default::default(), "entries-agent").await.unwrap().unwrap();
    kits.shutdown().await;
    let edited = std::fs::read(dir.join("Kept.ksheet")).unwrap();
    let mut opened = SheetDocument::open("Kept.ksheet", &edited).unwrap();
    assert_eq!(opened.execute("cell.get", json!({ "cell": "A2" })).unwrap()["value"], json!("Food"), "the edit is in the file");
    assert_eq!(kition_sheet_ksheet::read(&edited).unwrap().extra, parts.extra, "with the entry as it was");

    let kit = launch(&dir).await;
    let fork = kit.fork("Kept.ksheet", "Fork.ksheet", LIMIT).await.unwrap();
    let forked = kition_sheet_ksheet::read(&std::fs::read(dir.join("Fork.ksheet")).unwrap()).unwrap();
    assert_eq!(Some(forked.meta.doc_id.clone()), fork.doc_id.map(|id| id.to_string()));
    assert_eq!(forked.extra, parts.extra, "a fork replaces the KDM state alone");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}
