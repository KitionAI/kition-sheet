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

/// A step acts on the sheet it names, whichever the workbook opens on, and is checked as listed: for
/// an agent and for a host.
// regressions/issue-host-steps-refused
#[tokio::test(flavor = "multi_thread")]
async fn a_run_on_a_closed_workbook_acts_on_the_sheet_it_names() {
    let above = json!({ "kind": "custom", "operator": ">", "value": "900", "and": true });
    let steps = json!([
        { "command": "range.setValues", "params": { "range": "A1", "values": [["Region", "Q1"], ["North", 1200], ["South", 800]] } },
        { "command": "table.insert", "as": "table", "params": { "range": "Sheet1!A1:B3" } },
        { "command": "comment.add", "params": { "anchor": { "label": "Sheet1!B2" }, "body": "Is this right?" } },
        { "command": "sheet.insert", "params": { "name": "Notes" } },
        { "command": "drawing.insert", "as": "chart", "params": { "sheet": "sheet:1", "kind": "chart", "range": "A1:B3", "chart": { "kind": "column" } } },
        { "command": "chart.set", "params": { "chart": "$chart", "title": "Sales by region" } },
        { "command": "data.filterBy", "params": { "table": "$table", "column": "B", "criterion": above } },
        { "command": "row.hide", "params": { "rows": "Sheet1!8:9" } },
        { "command": "drawing.ink", "as": "ink", "params": { "sheet": "sheet:1", "strokes": [{ "points": [[300, 300], [340, 300]] }] } },
        { "command": "drawing.describe", "params": { "ids": ["$ink"] } },
    ]);
    for system in [None, Some(SystemOrigin::new("sync").unwrap())] {
        let (kits, dir) = workspace();
        let options = CallOptions { system, ..CallOptions::default() };
        let ran = call(&kits, "sheet_run", json!({ "path": "Book.xlsx", "steps": steps }), options).await;
        let answers: Vec<&Value> = ran["completed"].as_array().unwrap().iter().map(|step| &step["result"]).collect();
        let drawn = &answers[9]["objects"][0];
        assert_eq!((&answers[8]["ids"], &drawn["kind"]), (&json!([drawn["id"]]), &json!("ink")), "{system:?}");
        assert!(drawn["id"].as_str().is_some_and(|id| id.starts_with("drawing:")), "{system:?}: {drawn}");

        let edit = json!([{ "command": "comment.edit", "params": { "id": answers[2]["id"], "body": "replacement" } }]);
        let refused = tools::call_as(&kits, "sheet_run", &json!({ "path": "Book.xlsx", "steps": edit }), options, "host-steps").await.unwrap();
        let told = refused.map(|ran| ran.output.to_string()).unwrap_or_else(|error| error.structured().to_string());
        assert!(told.contains("is a thread's id"), "{system:?}: {told}");
        kits.shutdown().await;

        let bytes = std::fs::read(dir.path().join("Book.xlsx")).unwrap();
        let (wb, _) = kition_sheet_engine::io::open_reported("Book.xlsx", &bytes).unwrap();
        let named = |name: &str| &wb.sheets[wb.sheet_index(name).unwrap()];
        let (sheet, notes) = (named("Sheet1"), named("Notes"));
        assert_eq!((sheet.charts.len(), sheet.shapes.len(), sheet.comments.len()), (1, 1, 1), "{system:?}");
        assert!(notes.charts.is_empty() && notes.shapes.is_empty() && notes.autofilter.is_none(), "{system:?}");
        assert_eq!(sheet.charts[0].title.as_deref(), Some("Sales by region"), "{system:?}");
        assert_eq!(sheet.tables[0].criteria.len(), 1, "{system:?}");
        let hidden = |sheet: &kition_sheet_engine::model::Sheet| [7, 8].map(|row| sheet.rows.get(&row).is_some_and(|line| line.hidden));
        assert_eq!((hidden(sheet), hidden(notes)), ([true; 2], [false; 2]), "{system:?}");
    }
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
