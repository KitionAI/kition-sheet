//! A thread about a range (kition-plan office-comments-1214, I3): `comment.list` anchors it on the
//! range, and `editor.commentPlaces` answers the range's area with its own cell's (`cell`), where
//! the editor puts its marker; rows inserted above move both.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn area(place: &Value, key: &str) -> [f64; 4] {
    ["x", "y", "width", "height"].map(|k| place[key][k].as_f64().unwrap_or_else(|| panic!("no {key} in {place}")))
}

/// The place of the workbook's own thread, by the anchor `comment.list` gives it.
fn place_of_thread(doc: &mut SheetDocument) -> Value {
    let thread = run(doc, "comment.list", json!({}))[0].clone();
    let label = thread["anchor"]["label"].clone();
    run(doc, "editor.commentPlaces", json!({ "anchors": [{ "label": label }] }))["places"][0].clone()
}

fn cell_area(doc: &mut SheetDocument, label: &str) -> [f64; 4] {
    area(&run(doc, "editor.commentPlaces", json!({ "anchors": [{ "label": label }] }))["places"][0], "area")
}

#[test]
fn a_range_threads_place_is_its_range_and_its_marker_is_on_its_cell() {
    let mut doc = SheetDocument::create("Ranges.xlsx", 0, 0).unwrap();
    run(&mut doc, "select.set", json!({ "range": "B3:D7", "active": "D7" }));
    run(&mut doc, "comment.add", json!({ "body": "About the block", "author": "Ann", "anchor": { "label": "Sheet1!B3:D7" } }));
    let place = place_of_thread(&mut doc);
    assert_eq!(place["range"], json!("B3:D7"), "{place}");
    let [x, y, ..] = cell_area(&mut doc, "Sheet1!B3");
    let [x1, y1, w1, h1] = cell_area(&mut doc, "Sheet1!D7");
    let [ax, ay, aw, ah] = area(&place, "area");
    assert!((ax - x).abs() < 1e-9 && (ay - y).abs() < 1e-9 && (ax + aw - (x1 + w1)).abs() < 1e-9 && (ay + ah - (y1 + h1)).abs() < 1e-9, "{place}");
    assert_eq!(area(&place, "cell"), [x1, y1, w1, h1], "the thread's own cell");
    // A row inserted above: the range and the cell move down.
    run(&mut doc, "row.insert", json!({ "rows": "1:1" }));
    let moved = place_of_thread(&mut doc);
    assert_eq!(moved["range"], json!("B4:D8"));
    assert_eq!(area(&moved, "cell"), cell_area(&mut doc, "Sheet1!D8"));
    // A thread about its cell alone has no `cell`.
    run(&mut doc, "comment.add", json!({ "cell": "H2", "body": "One cell", "author": "Ann" }));
    let one = run(&mut doc, "editor.commentPlaces", json!({ "anchors": [{ "label": "Sheet1!H2" }] }))["places"][0].clone();
    assert!(one.get("cell").is_none(), "{one}");
}
