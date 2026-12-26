//! A host's steps through the tools (`origin: "system"`) are in the form `sheet_commands` lists, as
//! an agent's are, on a closed workbook and on an open one (agent-interface R16), and the workbook
//! is summed up by what is in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::dispatch::in_page;
use kition_kit::kdm::OriginKind;
use kition_kit::testing::check_host_steps;
use kition_sheet_engine::Origin;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn workbook() -> SheetDocument {
    SheetDocument::create("Sales.xlsx", 0, 0).unwrap()
}

fn step(doc: &mut SheetDocument, step: &Value, origin: &Origin) -> Result<Value, String> {
    doc.execute_as(step["command"].as_str().unwrap(), step["params"].clone(), origin)
}

/// Whether `answer` names the object it made by its number, as the editor knows it.
fn numbered(answer: &Value) -> bool {
    answer["id"].as_str().is_some_and(|id| id.parse::<u32>().is_ok())
}

/// The steps of the guide's first `sheet_run`, then what its answers name: the chart, a table, a
/// sheet, a comment and its reply.
fn steps() -> Value {
    json!([
        { "command": "range.setValues", "params": { "range": "A1", "values": [["Region", "Q1", "Q2", "Total"],
            ["North", 1200, 1350, "=B2+C2"], ["South", 800, 950, "=B3+C3"], ["East", 600, 700, "=B4+C4"]] } },
        { "command": "format.set", "params": { "range": "A1:D1", "style": { "font": { "bold": true, "color": { "rgb": "#FFFFFF" } }, "fill": { "color": { "rgb": "#1F4E78" } } } } },
        { "command": "format.set", "params": { "range": "B2:D4", "style": { "numberFormat": "#,##0" } } },
        { "command": "drawing.insert", "as": "chart", "params": { "kind": "chart", "range": "A1:C4",
            "chart": { "kind": "column", "title": "Sales by region" }, "frame": { "x": 300, "y": 10, "width": 360, "height": 220 } } },
        { "command": "drawing.chart", "params": { "ids": ["$chart"], "title": "Sales" } },
        { "command": "drawing.describe", "params": { "ids": ["$chart"] } },
        { "command": "table.insert", "as": "table", "params": { "range": "A1:D4" } },
        { "command": "table.rename", "params": { "table": "$table", "name": "Sales" } },
        { "command": "sheet.insert", "as": "notes", "params": { "name": "Notes" } },
        { "command": "sheet.rename", "params": { "sheet": "$notes", "name": "Remarks" } },
        { "command": "comment.add", "as": "thread", "params": { "cell": "Sheet1!B2", "body": "Is this right?" } },
        { "command": "comment.reply", "as": "reply", "params": { "id": "$thread", "body": "Yes" } },
        { "command": "comment.edit", "params": { "id": "$reply", "body": "Yes, checked" } },
    ])
}

// regressions/issue-host-steps-refused
#[test]
fn a_hosts_steps_run_as_an_agents_do() {
    let mut doc = check_host_steps(&steps(), workbook, step).unwrap();
    let host = Origin::system("sync");
    let shape = json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 0, "y": 0, "width": 72, "height": 36 } });
    let made = in_page(host.kind, true, || doc.execute_as("drawing.insert", shape.clone(), &host)).unwrap();
    assert!(made["id"].as_str().is_some_and(|id| id.starts_with("drawing:")), "{made}");
    // The editor's own call, of the host or of the person, keeps the editor's form.
    let asked = in_page(host.kind, false, || doc.execute_as("drawing.insert", shape.clone(), &host)).unwrap();
    assert!(numbered(&asked), "{asked}");
    let drawn = doc.execute("drawing.insert", shape).unwrap();
    assert!(numbered(&drawn), "{drawn}");
}

/// A step that names an object of another sheet than the one in view changes that object, and the
/// view stays: for a host, and for an agent in an open workbook.
// regressions/issue-host-steps-refused
#[test]
fn a_step_that_names_an_object_of_another_sheet_leaves_the_view() {
    for origin in [Origin::system("sync"), Origin::agent("agent:test")] {
        let mut doc = workbook();
        let shape = json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 0, "y": 0, "width": 72, "height": 36 } });
        doc.execute("drawing.insert", shape).unwrap();
        doc.execute("sheet.insert", json!({ "name": "Notes" })).unwrap();
        doc.execute("cell.set", json!({ "cell": "A1", "input": "in view" })).unwrap();
        let format = json!({ "ids": ["drawing:1"], "geometry": { "preset": "ellipse" } });
        // The page says of a host's step alone that it is in the tools' form: an agent's always is.
        let published = origin.kind == OriginKind::System;
        in_page(origin.kind, published, || doc.execute_as("drawing.format", format, &origin)).unwrap_or_else(|error| panic!("{origin:?}: {error}"));
        assert_eq!(doc.execute("cell.get", json!({ "cell": "A1" })).unwrap()["value"], "in view", "{origin:?}");
        doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();
        let read = doc.execute("drawing.describe", json!({})).unwrap();
        assert_eq!(read["objects"][0]["geometry"]["preset"], "ellipse", "{origin:?}: {read}");
    }
}

/// No dialog opens for a host's step that lacks a value: it is told what to give, as an agent is.
// regressions/issue-host-steps-refused
#[test]
fn a_hosts_step_that_lacks_a_value_says_what_to_give() {
    let mut doc = workbook();
    let host = Origin::system("sync");
    let error = in_page(host.kind, true, || doc.execute_as("format.set", json!({ "range": "A1" }), &host)).unwrap_err();
    assert!(error.contains("`style`"), "{error}");
}

// regressions/issue-summary-is-a-size
#[test]
fn a_workbook_is_summed_up_by_what_is_in_it() {
    let mut doc = workbook();
    assert_eq!(doc.summary(), "empty");
    doc.execute("format.set", json!({ "range": "A1:B9", "style": { "font": { "bold": true } } })).unwrap();
    assert_eq!(doc.summary(), "empty", "formatted cells hold nothing");
    doc.execute("cell.set", json!({ "cell": "A1", "input": "Rent" })).unwrap();
    assert_eq!(doc.summary(), "1 sheet, 1 filled cell");
    doc.execute("range.setValues", json!({ "range": "B1", "values": [[12, "=B1*2"]] })).unwrap();
    doc.execute("sheet.insert", json!({ "name": "Notes" })).unwrap();
    assert_eq!(doc.summary(), "2 sheets, 3 filled cells");
    let mut drawn = workbook();
    drawn
        .execute(
            "drawing.insert",
            json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 0, "y": 0, "width": 72, "height": 36 } }),
        )
        .unwrap();
    assert_eq!(drawn.summary(), "1 sheet, 0 filled cells");
}
