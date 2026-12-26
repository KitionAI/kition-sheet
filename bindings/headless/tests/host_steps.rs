//! A host's own write (`origin: "system"`) into a closed workbook: `sheet_run` takes and answers the
//! ids `sheet_commands` lists, as an agent's run does. `sheet_inspect` sums a workbook up by what is in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, SystemOrigin};
use kition_kits::{KitDefinition, KitManager};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// A workspace with a new workbook, `Book.xlsx`, and the kit's program.
fn workspace() -> (KitManager, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Book.xlsx"), SheetDocument::create("Book.xlsx", 0, 0).unwrap().save(None).unwrap()).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
    (kits, dir)
}

async fn call(kits: &KitManager, tool: &str, input: Value, options: CallOptions) -> Value {
    match tools::call_as(kits, tool, &input, options, "host-steps").await.unwrap() {
        Ok(output) => output.output,
        Err(error) => panic!("{tool} {input}: {}", error.structured()),
    }
}

/// What each step answered, for an agent and for a host, on the same workbook.
// regressions/issue-host-steps-refused
#[tokio::test(flavor = "multi_thread")]
async fn a_hosts_run_on_a_closed_workbook_answers_as_an_agents_does() {
    let steps = json!([
        { "command": "range.setValues", "params": { "range": "A1", "values": [["Region", "Q1"], ["North", 1200], ["South", 800]] } },
        { "command": "drawing.insert", "as": "chart", "params": { "kind": "chart", "range": "A1:B3", "chart": { "kind": "column" }, "frame": { "x": 300, "y": 10, "width": 360, "height": 220 } } },
        { "command": "drawing.chart", "params": { "ids": ["$chart"], "title": "Sales" } },
        { "command": "sheet.insert", "params": { "name": "Notes" } },
        { "command": "table.insert", "params": { "range": "Sheet1!A1:B3" } },
    ]);
    let mut answers = Vec::new();
    for system in [None, Some(SystemOrigin::new("sync").unwrap())] {
        let (kits, _dir) = workspace();
        let options = CallOptions { system, ..CallOptions::default() };
        let ran = call(&kits, "sheet_run", json!({ "path": "Book.xlsx", "steps": steps }), options).await;
        answers.push(ran["completed"].as_array().unwrap().iter().map(|step| step["result"].clone()).collect::<Vec<Value>>());
        kits.shutdown().await;
    }
    assert_eq!(answers[0], answers[1], "an agent's answers, and a host's");
    assert_eq!(answers[1][1], json!({ "id": "drawing:1" }));
}

// regressions/issue-summary-is-a-size
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_workbook_is_summed_up_by_what_is_in_it() {
    let (kits, _dir) = workspace();
    let options = CallOptions::default();
    let read = call(&kits, "sheet_inspect", json!({ "path": "Book.xlsx" }), options).await;
    assert!(read.to_string().contains(r#""summary":"empty""#), "{read}");
    let steps = json!([
        { "command": "range.setValues", "params": { "range": "A1", "values": [["Region", "Q1"], ["North", 1200], ["South", 800]] } },
        { "command": "sheet.insert", "params": { "name": "Notes" } },
    ]);
    call(&kits, "sheet_run", json!({ "path": "Book.xlsx", "steps": steps }), options).await;
    let read = call(&kits, "sheet_inspect", json!({ "path": "Book.xlsx" }), options).await;
    assert!(read.to_string().contains(r#""summary":"2 sheets, 6 filled cells""#), "{read}");
    kits.shutdown().await;
}
