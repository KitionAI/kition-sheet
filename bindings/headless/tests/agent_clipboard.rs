//! Copying and pasting through the kits' MCP server's tools: a call pastes what its own steps copied
//! or cut, and the next call starts with an empty clipboard.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const NAME: &str = "Copied.xlsx";

async fn call(kits: &KitManager, steps: Value) -> Result<Value, String> {
    let input = json!({ "path": NAME, "steps": steps });
    tools::call_as(kits, "sheet_run", &input, CallOptions::default(), "copying-agent")
        .await
        .unwrap()
        .map(|ran| ran.output)
        .map_err(|error| error.message)
}

async fn value(kits: &KitManager, cell: &str) -> Value {
    let read = call(kits, json!([{ "command": "cell.get", "params": { "cell": cell } }])).await.unwrap();
    read["completed"][0]["result"]["value"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_pastes_only_what_it_copied() {
    let workspace = tempfile::tempdir().unwrap();
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["one"], ["two"]] })).unwrap();
    std::fs::write(workspace.path().join(NAME), doc.save(None).unwrap()).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
    let steps = json!([
        { "command": "edit.copy", "params": { "range": "A1" } },
        { "command": "edit.paste", "params": { "at": "D4" } },
        { "command": "edit.cut", "params": { "range": "A2" } },
        { "command": "edit.paste", "params": { "at": "D5" } },
        { "command": "edit.copy", "params": { "range": "A1" } }
    ]);
    call(&kits, steps).await.unwrap();
    let error = call(&kits, json!([{ "command": "edit.paste", "params": { "at": "F1" } }])).await.unwrap_err();
    assert!(error.contains("edit.copy") && error.contains("same call"), "{error}");
    // A failed step takes the call's paste back with it.
    let steps = json!([
        { "command": "edit.cut", "params": { "range": "D4" } },
        { "command": "edit.paste", "params": { "at": "F1" } },
        { "command": "edit.paste", "params": { "at": "F2" } }
    ]);
    call(&kits, steps).await.unwrap_err();
    for (cell, expected) in [("A1", json!("one")), ("D4", json!("one")), ("A2", Value::Null), ("D5", json!("two")), ("F1", Value::Null)] {
        assert_eq!(value(&kits, cell).await, expected, "{cell}");
    }
    kits.shutdown().await;
}
