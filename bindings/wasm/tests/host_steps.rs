//! A host's steps through the tools (`origin: "system"`) are in the form `sheet_commands` lists, as
//! an agent's are, on a closed workbook and on an open one (agent-interface R16), and the workbook
//! is summed up by what is in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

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
/// sheet, a comment and its reply, a stroke; and a copy, pasted.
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
        { "command": "comment.add", "as": "thread", "params": { "anchor": { "label": "Sheet1!B2" }, "body": "Is this right?" } },
        { "command": "comment.reply", "as": "reply", "params": { "id": "$thread", "body": "Yes" } },
        { "command": "comment.edit", "params": { "id": "$reply", "body": "Yes, checked" } },
        { "command": "drawing.ink", "as": "stroke", "params": { "sheet": "Sheet1", "strokes": [{ "points": [[300, 300], [340, 300]] }] } },
        { "command": "drawing.describe", "params": { "ids": ["$stroke"] } },
        { "command": "drawing.erase", "params": { "sheet": "Sheet1", "x": 320, "y": 300 } },
        { "command": "edit.copy", "params": { "range": "Sheet1!A1:B2" } },
        { "command": "edit.paste", "params": { "at": "Sheet1!G1" } },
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

/// A step of `origin`, `published` in the tools' form.
fn listed(doc: &mut SheetDocument, (origin, published): &(Origin, bool), command: &str, params: Value) -> Result<Value, String> {
    in_page(origin.kind, *published, || doc.execute_as(command, params, origin))
}

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

/// A call in the tools' form acts on the sheet it names, by a sheet, a place, a table or an object,
/// whichever is in view, and the view stays: a host's step, and an agent's in an open workbook and
/// in a closed one.
// regressions/issue-host-steps-refused
#[test]
fn a_call_acts_on_the_sheet_it_names() {
    for caller in [(Origin::system("sync"), true), (Origin::agent("agent:test"), false), (Origin::agent("agent:test"), true)] {
        let mut doc = workbook();
        let values = |north: i64| json!({ "range": "A1", "values": [["Region", "Sales"], ["North", north], ["South", north + 1]] });
        doc.execute("range.setValues", values(10)).unwrap();
        doc.execute("image.insert", json!({ "base64": PNG, "mime": "image/png", "at": "D1" })).unwrap();
        let media = doc.execute("drawing.describe", json!({})).unwrap()["objects"][0]["picture"]["media"].clone();
        doc.execute("sheet.insert", json!({ "name": "Data" })).unwrap();
        doc.execute("range.setValues", values(200)).unwrap();
        doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();

        let mut run = |command: &str, params: Value| {
            listed(&mut doc, &caller, command, params).unwrap_or_else(|error| panic!("{caller:?}: {command}: {error}"))
        };
        let table = run("table.insert", json!({ "range": "Data!A1:B3" }))["id"].clone();
        let chart = run("drawing.insert", json!({ "sheet": "sheet:2", "kind": "chart", "range": "A1:B3", "chart": { "kind": "column" } }));
        run("chart.set", json!({ "chart": chart["id"], "title": "Sales by region" }));
        let frame = json!({ "x": 100, "y": 200, "width": 40, "height": 30 });
        let picture = run("drawing.insert", json!({ "sheet": "sheet:2", "kind": "picture", "picture": { "media": media }, "frame": frame }));
        // Read before rows above it are hidden, which move it.
        let drawn = run("drawing.describe", json!({ "ids": [picture["id"]] }));
        let at = |key: &str| drawn["objects"][0]["frame"][key].as_f64().unwrap();
        assert!((at("x") - 100.0).abs() < 0.01 && (at("y") - 200.0).abs() < 0.01, "{caller:?}: {drawn}");
        let above = json!({ "kind": "custom", "operator": ">", "value": "200", "and": true });
        run("data.filterBy", json!({ "table": table, "column": "B", "criterion": above }));
        run("row.hide", json!({ "rows": "Data!8:9" }));
        let ink = run("drawing.ink", json!({ "sheet": "sheet:2", "strokes": [{ "points": [[300, 300], [340, 300]] }] }));

        let wb = common::view(&mut doc).unwrap();
        let sheet = |name: &str| &wb.sheets[wb.sheet_index(name).unwrap()];
        let (first, data) = (sheet("Sheet1"), sheet("Data"));
        assert_eq!((first.charts.len(), first.images.len(), first.shapes.len()), (0, 1, 0), "{caller:?}: the sheet in view is as it was");
        assert_eq!((data.charts.len(), data.images.len(), data.shapes.len()), (1, 1, 1), "{caller:?}");
        assert_eq!(data.charts[0].title.as_deref(), Some("Sales by region"), "{caller:?}");
        assert!(format!("{:?}", data.charts[0].series).contains("Data!"), "{caller:?}: {:?}", data.charts[0].series);
        assert_eq!(data.tables[0].criteria.len(), 1, "{caller:?}");
        let hidden = |sheet: &kition_sheet_engine::model::Sheet| [7, 8].map(|row| sheet.rows.get(&row).is_some_and(|line| line.hidden));
        assert_eq!((hidden(first), hidden(data)), ([false; 2], [true; 2]), "{caller:?}");

        let mut run = |command: &str, params: Value| {
            listed(&mut doc, &caller, command, params).unwrap_or_else(|error| panic!("{caller:?}: {command}: {error}"))
        };
        let gone = run("drawing.erase", json!({ "sheet": "sheet:2", "x": 320, "y": 300 }));
        run("data.filterBy", json!({ "table": table, "column": "B", "clear": true }));
        assert_eq!(gone, json!({ "erased": 1, "ids": ink["ids"] }), "{caller:?}");
        assert!(ink["ids"][0].as_str().is_some_and(|id| id.starts_with("drawing:")), "{caller:?}: {ink}");
        let wb = common::view(&mut doc).unwrap();
        let data = &wb.sheets[wb.sheet_index("Data").unwrap()];
        assert!(data.tables[0].criteria.is_empty() && data.shapes.is_empty(), "{caller:?}");
        assert_eq!(doc.execute("cell.get", json!({ "cell": "B2" })).unwrap()["value"], json!(10.0), "{caller:?}: the view stays");
    }
}

/// A host's step is checked as an agent's is: a misspelt or a mistyped parameter, a number for an
/// object, and a thread's id for a comment's are refused, and nothing changes.
// regressions/issue-host-steps-refused
#[test]
fn a_hosts_step_is_checked_as_an_agents_is() {
    let mut doc = workbook();
    doc.execute("drawing.insert", json!({ "geometry": { "preset": "rect" } })).unwrap();
    let host = (Origin::system("sync"), true);
    let thread =
        listed(&mut doc, &host, "comment.add", json!({ "anchor": { "label": "Sheet1!B2" }, "body": "Is this right?" })).unwrap()["id"].clone();
    listed(&mut doc, &host, "comment.reply", json!({ "id": thread, "body": "Yes" })).unwrap();
    let before = doc.revision();
    for (command, params, told) in [
        ("comment.edit", json!({ "id": thread, "body": "replacement" }), "is a thread's id"),
        ("format.set", json!({ "range": "A1", "stlye": { "font": { "bold": true } } }), "stlye"),
        ("sheet.insert", json!({ "name": ["Notes"] }), "name"),
        ("drawing.format", json!({ "ids": ["1"], "geometry": { "preset": "ellipse" } }), "a drawing object is named by its id"),
        ("conditionalFormat.manageRules", json!({ "sheet": 0, "moveDown": 0 }), "a sheet is named by its id"),
    ] {
        let Err(error) = listed(&mut doc, &host, command, params.clone()) else { panic!("{command} {params}: not refused") };
        assert!(error.contains(told), "{command} {params}: {error}");
    }
    assert_eq!(doc.revision(), before, "nothing changed");
}

/// The clipboard is the person's: a host's steps have one of their own, as an agent's have.
// regressions/issue-host-steps-refused
#[test]
fn a_hosts_copy_leaves_what_the_person_copied() {
    let mut doc = workbook();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["person's", "host's"]] })).unwrap();
    doc.execute("edit.copy", json!({ "range": "A1" })).unwrap();
    let copied = doc.inspect().unwrap()["copied"].clone();
    let host = (Origin::system("sync"), true);
    let error = listed(&mut doc, &host, "edit.paste", json!({ "at": "D1" })).unwrap_err();
    assert!(error.contains("this call copied nothing"), "{error}");
    listed(&mut doc, &host, "edit.copy", json!({ "range": "B1" })).unwrap();
    listed(&mut doc, &host, "edit.paste", json!({ "at": "D1" })).unwrap();
    assert_eq!(doc.inspect().unwrap()["copied"], copied, "the person's copy is still marked");
    doc.execute("edit.paste", json!({ "at": "E1" })).unwrap();
    let mut value = |cell: &str| doc.execute("cell.get", json!({ "cell": cell })).unwrap()["value"].clone();
    assert_eq!([value("D1"), value("E1")], [json!("host's"), json!("person's")]);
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
