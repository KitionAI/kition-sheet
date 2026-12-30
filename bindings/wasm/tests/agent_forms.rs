//! An agent's step in the page's editor reaches the kit without kition-headless's gate: the kit
//! refuses a value that is not of the form its parameter schema declares, before anything runs, in
//! the gate's words (the parameter, what was given, the form), instead of the command reading it as
//! absent (strict-1216).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_engine::Origin;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

#[test]
fn an_agents_value_in_another_form_is_refused_before_it_runs() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1:B3", "values": [["x", "y"], ["a", 1], ["b", 2]] })).unwrap();
    let agent = Origin::agent("agent:test");
    let before = doc.inspect().unwrap();
    // The engine would read a string height as left out ("missing `height`").
    let error = doc.execute_as("row.setHeight", json!({ "rows": "2:3", "height": "20" }), &agent).unwrap_err();
    assert!(error.contains("`height`") && error.contains("expected") && error.contains("got a string"), "{error}");
    let error = doc.execute_as("column.setWidth", json!({ "cols": "B", "width": "30" }), &agent).unwrap_err();
    assert!(error.contains("`width`") && error.contains("got a string"), "{error}");
    assert_eq!(doc.inspect().unwrap(), before, "a refused step changed the workbook");
    // The declared forms run.
    doc.execute_as("row.setHeight", json!({ "rows": "2:3", "height": 20 }), &agent).unwrap();
    // A row span is text, as row.delete reads it.
    doc.execute_as("row.delete", json!({ "rows": "3:3" }), &agent).unwrap();
}

/// What an agent's `drawing.insert` of a table is told by its first refusal, whether it gives the kind,
/// the table or both: a table on a sheet is cells, and the commands that make one.
#[test]
fn an_agent_that_draws_a_table_is_told_the_command_that_makes_one() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let agent = Origin::agent("agent:test");
    let before = doc.inspect().unwrap();
    let frame = json!({ "x": 20, "y": 20, "width": 200, "height": 100 });
    let table = json!({ "cells": [["Region", "Sales"], ["North", "12"]] });
    for (params, named) in [
        (json!({ "kind": "table" }), "`kind`"),
        (json!({ "kind": "table", "frame": frame }), "`kind`"),
        (json!({ "table": table }), "`table`"),
        (json!({ "kind": "table", "table": table, "frame": frame }), "`table`"),
    ] {
        let error = doc.execute_as("drawing.insert", params, &agent).unwrap_err();
        assert!([named, "range.setValues", "table.insert {range}", "made of cells"].iter().all(|words| error.contains(words)), "{error}");
    }
    assert_eq!(doc.inspect().unwrap(), before, "a refused step changed the workbook");
}
