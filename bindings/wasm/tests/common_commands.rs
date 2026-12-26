//! The common commands of KitCommon 1.0 (section 3) as this kit answers them: `file.export` takes
//! `pages` (sheets by position) and `cells`, and refuses a parameter its format does not take;
//! `file.saveCopy` answers the workbook as .xlsx; `file.properties` reads facts and metadata
//! without changing the workbook and changes the metadata only with `set`; `edit.find` answers
//! the matches and the one shown, a new search from the active cell, the same one on, `backward`
//! the one before, and Find Options' `within`; `edit.replace` replaces the active cell's match (all
//! with `all`); the zoom commands; and a comment thread on a cell, anchored by its reference, through
//! its whole life: add, list, reply, edit, resolve, goto, next, move and delete.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn book() -> SheetDocument {
    let mut doc = SheetDocument::create("Common.xlsx", 64, 36).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["Region", "Sales"], ["North", 12], ["South", 30]] })).unwrap();
    doc.execute("sheet.insert", json!({ "name": "Second" })).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": "Second" })).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": "second north" })).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();
    doc
}

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn text(answer: &Value) -> String {
    String::from_utf8(kition_sheet_engine::io::base64_decode(answer["data"].as_str().unwrap()).unwrap()).unwrap()
}

#[test]
fn export_takes_pages_and_cells_and_refuses_what_its_format_does_not_take() {
    let mut doc = book();
    assert_eq!(run(&mut doc, "file.export", json!({ "format": "pdf", "pages": "1-2" }))["pages"], 2);
    assert_eq!(run(&mut doc, "file.export", json!({ "format": "pdf" }))["pages"], 1, "the active sheet without pages");
    assert!(text(&run(&mut doc, "file.export", json!({ "format": "csv", "pages": "2" }))).starts_with("second north"));
    assert!(doc.execute("file.export", json!({ "format": "csv", "pages": "1-2" })).is_err(), "CSV holds one sheet");
    assert!(doc.execute("file.export", json!({ "format": "csv", "fitToPage": true })).is_err(), "fitToPage is PDF's");
    assert!(doc.execute("file.export", json!({ "format": "pdf", "bom": true })).is_err(), "bom is CSV's");
    assert!(doc.execute("file.export", json!({ "format": "xltx", "pages": "1" })).is_err(), "a template is the whole workbook");
    let workbook = run(&mut doc, "file.export", json!({ "format": "xlsx" }));
    assert_eq!((workbook["extension"].as_str(), workbook["format"].as_str()), (Some("xlsx"), Some("xlsx")));
    assert!(doc.execute("file.export", json!({ "format": "xlsx", "pages": "1" })).is_err(), "an Excel workbook is the whole workbook");
    let picture = run(&mut doc, "file.export", json!({ "format": "png", "cells": "A1:B2" }));
    assert_eq!(picture["range"], "A1:B2");
    let copy = run(&mut doc, "file.saveCopy", json!({}));
    assert_eq!((copy["extension"].as_str(), copy["format"].as_str()), (Some("xlsx"), Some("xlsx")));
    let bytes = kition_sheet_engine::io::base64_decode(copy["data"].as_str().unwrap()).unwrap();
    let reopened = SheetDocument::open("Copy.xlsx", &bytes).unwrap();
    assert_eq!(reopened.inspect().unwrap()["sheets"].as_array().map(Vec::len), Some(2));
}

#[test]
fn properties_read_without_changing_and_set_only_with_set() {
    let mut doc = book();
    let revision = doc.revision();
    let read = run(&mut doc, "file.properties", json!({}));
    assert!(read["facts"].as_array().unwrap().iter().any(|fact| fact["key"] == "sheets" && fact["value"] == "2"), "{read}");
    assert_eq!(read["metadata"]["title"], "");
    assert_eq!(doc.revision(), revision, "reading the properties changes nothing");
    let set = run(&mut doc, "file.properties", json!({ "set": { "title": "Budget", "author": "Ann" } }));
    assert_eq!((set["metadata"]["title"].as_str(), set["metadata"]["author"].as_str()), (Some("Budget"), Some("Ann")));
    assert!(doc.execute("file.properties", json!({ "set": { "color": "red" } })).is_err(), "only the metadata the dialog shows");
}

#[test]
fn find_answers_the_matches_and_the_one_shown() {
    let mut doc = book();
    run(&mut doc, "select.set", json!({ "range": "A1" }));
    let first = run(&mut doc, "edit.find", json!({ "text": "north", "matchCase": false, "wholeWord": false }));
    assert_eq!((first["cell"].as_str(), first["count"].as_u64(), first["current"].as_u64()), (Some("A2"), Some(1), Some(1)));
    run(&mut doc, "edit.findOptions", json!({ "within": "workbook" }));
    let on = run(&mut doc, "edit.find", json!({ "text": "north" }));
    assert_eq!(on["count"], 2, "Find Options' within: workbook");
    assert_eq!((on["sheet"].as_u64(), on["cell"].as_str()), (Some(1), Some("A1")), "Find goes on past the match shown, to the next sheet's");
    let back = run(&mut doc, "edit.find", json!({ "text": "north", "backward": true }));
    assert_eq!((back["sheet"].as_u64(), back["cell"].as_str()), (Some(0), Some("A2")));
    run(&mut doc, "edit.findOptions", json!({ "within": "sheet" }));
    let none = run(&mut doc, "edit.find", json!({ "text": "nowhere" }));
    assert_eq!((none["count"].as_u64(), none["current"].as_u64()), (Some(0), Some(0)), "no match is an answer, not an error");
    let word = run(&mut doc, "edit.find", json!({ "text": "nor", "wholeWord": true }));
    assert_eq!(word["count"], 0, "Whole Word: `nor` is no word of `North`");
    run(&mut doc, "select.set", json!({ "range": "A1" }));
    let one = run(&mut doc, "edit.replace", json!({ "text": "South", "replacement": "East" }));
    assert_eq!(one["replaced"], 0, "Replace takes the active cell's match only (A1 holds none) and finds the next");
    let found = run(&mut doc, "edit.replace", json!({ "text": "South", "replacement": "East" }));
    assert_eq!(found["replaced"], 1);
    assert_eq!(run(&mut doc, "cell.get", json!({ "cell": "A3" }))["value"], "East");
}

#[test]
fn replace_uses_the_shared_bars_workbook_options() {
    let mut doc = book();
    run(&mut doc, "cell.set", json!({ "cell": "Second!A2", "input": "North" }));
    run(&mut doc, "select.set", json!({ "sheet": "Sheet1", "range": "A2" }));
    let params = json!({
        "text": "North", "replacement": "East", "within": "workbook", "lookIn": "values",
        "wholeCell": true, "byColumns": true, "matchCase": true, "wholeWord": false
    });
    let one = run(&mut doc, "edit.replace", params);
    assert_eq!(one["replaced"], 1, "only the active sheet's cell is replaced");
    assert_eq!((one["sheet"].as_u64(), one["cell"].as_str()), (Some(1), Some("A2")));
    assert_eq!(run(&mut doc, "cell.get", json!({ "cell": "Second!A2" }))["value"], "North");
}

#[test]
fn zoom_commands_step_by_tens() {
    let mut doc = book();
    run(&mut doc, "view.zoom", json!({ "zoom": 1.25 }));
    assert_eq!(run(&mut doc, "view.zoomIn", json!({}))["zoom"], 1.3);
    assert_eq!(run(&mut doc, "view.zoomOut", json!({}))["zoom"], 1.2);
    assert_eq!(run(&mut doc, "view.zoomToActual", json!({}))["zoom"], 1.0);
    assert_eq!(run(&mut doc, "view.zoomToFit", json!({}))["zoom"], 1.0);
}

#[test]
fn a_thread_on_a_cell_through_its_whole_life() {
    let mut doc = book();
    run(&mut doc, "select.set", json!({ "range": "B2" }));
    let added = run(&mut doc, "comment.add", json!({ "body": "Check this", "author": "user:ann", "name": "Ann" }));
    let id = added["id"].as_str().unwrap().to_owned();
    assert!(id.starts_with("thread:") && added["cell"] == "B2", "a thread's id, and its cell: {added}");
    let listed = run(&mut doc, "comment.list", json!({}));
    let thread = &listed[0];
    assert_eq!(thread["id"], id.as_str(), "comment.list names it alike");
    assert_eq!(
        (thread["anchor"]["page"].as_str(), thread["anchor"]["label"].as_str(), thread["anchor"]["quote"].as_str()),
        (Some("Sheet1"), Some("Sheet1!B2"), Some("12"))
    );
    assert_eq!(
        (thread["comments"][0]["author"].as_str(), thread["comments"][0]["body"].as_str()),
        (Some("Ann"), Some("Check this")),
        "the host's display name is the author"
    );
    let reply = run(&mut doc, "comment.reply", json!({ "id": id, "body": "Done", "author": "user:bo", "name": "Bo" }));
    assert!(reply["comment"].as_str().is_some_and(|c| c.starts_with("comment:")), "{reply}");
    run(&mut doc, "comment.edit", json!({ "id": reply["comment"], "body": "Done, checked" }));
    run(&mut doc, "comment.resolve", json!({ "id": id }));
    let thread = run(&mut doc, "comment.list", json!({}))[0].clone();
    assert_eq!((thread["resolved"].as_bool(), thread["comments"][1]["body"].as_str()), (Some(true), Some("Done, checked")));
    assert_eq!(run(&mut doc, "comment.list", json!({ "resolved": false })).as_array().map(Vec::len), Some(0));
    // An anchor names a cell on another sheet; goto, next and previous select threads' cells.
    let other = run(&mut doc, "comment.add", json!({ "body": "There", "anchor": { "page": "Second", "label": "A1" } }));
    assert_eq!(other["cell"], "A1");
    run(&mut doc, "select.set", json!({ "range": "A1" }));
    let next = run(&mut doc, "comment.next", json!({}));
    assert_eq!((next["id"].as_str(), next["cell"].as_str()), (Some(id.as_str()), Some("Sheet1!B2")));
    assert_eq!(run(&mut doc, "comment.next", json!({ "id": id }))["id"], other["id"]);
    assert_eq!(run(&mut doc, "comment.goto", json!({ "id": id }))["cell"], "Sheet1!B2");
    assert_eq!(doc.inspect().unwrap()["sheet"], "Sheet1");
    // Moved to another cell, the thread keeps its comments; deleted, it is gone.
    let moved = run(&mut doc, "comment.move", json!({ "id": id, "anchor": { "label": "Sheet1!C3" } }));
    assert_eq!((moved["id"].as_str(), moved["cell"].as_str()), (Some(id.as_str()), Some("Sheet1!C3")), "a moved thread keeps its id");
    assert!(doc.execute("comment.move", json!({ "id": id, "anchor": { "label": "Second!A1" } })).is_err(), "a cell holds one thread");
    run(&mut doc, "comment.delete", json!({ "id": reply["comment"] }));
    assert_eq!(run(&mut doc, "comment.list", json!({}))[0]["comments"].as_array().map(Vec::len), Some(1), "one reply deleted");
    run(&mut doc, "comment.delete", json!({ "id": id }));
    assert_eq!(run(&mut doc, "comment.list", json!({})).as_array().map(Vec::len), Some(1), "the thread deleted");
    assert_eq!(run(&mut doc, "view.comments", json!({ "value": true }))["value"], true);
}
