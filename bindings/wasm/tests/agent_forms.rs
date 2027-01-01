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
/// the table, its cells or several of them: a table on a sheet is cells, and the commands that make one.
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
        // The cells beside the kind, a parameter the command does not have.
        (json!({ "kind": "table", "cells": table["cells"] }), "no parameter `cells`"),
        (json!({ "kind": "table", "cells": table["cells"], "frame": frame }), "no parameter `cells`"),
        (json!({ "kind": "table", "rows": 2 }), "no parameter `rows`"),
    ] {
        let error = doc.execute_as("drawing.insert", params, &agent).unwrap_err();
        assert!([named, "range.setValues", "table.insert {range}", "made of cells"].iter().all(|words| error.contains(words)), "{error}");
    }
    assert_eq!(doc.inspect().unwrap(), before, "a refused step changed the workbook");
}

/// An agent's sort by a column's number is told the letter to give, and one without keys still sorts by
/// the first column, or by the first row when it sorts columns; again, it says nothing changed.
#[test]
fn an_agents_sort_names_its_column_by_letter_or_leaves_the_keys_out() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "B2:C4", "values": [["b", 1], ["a", 3], ["c", 2]] })).unwrap();
    let agent = Origin::agent("agent:test");
    let before = doc.inspect().unwrap();
    for column in [json!(0), json!(1), json!(2)] {
        let params = json!({ "range": "B2:C4", "header": false, "keys": [{ "column": column, "order": "desc" }] });
        let error = doc.execute_as("data.sort", params, &agent).unwrap_err();
        assert!(error.contains("`keys[0].column`") && error.contains("letter") && error.contains("got a number"), "{error}");
    }
    assert_eq!(doc.inspect().unwrap(), before, "a refused step changed the workbook");
    let mut first = |orientation: &str| {
        let params = json!({ "range": "B2:C4", "header": false, "orientation": orientation });
        let answer = doc.execute_as("data.sort", params, &agent).unwrap();
        (answer, ["B2", "C2", "B3"].map(|cell| doc.execute("cell.get", json!({ "cell": cell })).unwrap()["input"].clone()))
    };
    assert_eq!(first("rows"), (json!({ "sorted": "B2:C4" }), [json!("a"), json!("3"), json!("b")]));
    assert_eq!(first("rows").0, json!({ "sorted": "B2:C4", "changed": false }));
    assert_eq!(first("columns"), (json!({ "sorted": "B2:C4" }), [json!("3"), json!("a"), json!("1")]));
    // The first column of the cells named, on a sheet that is not in view too.
    doc.execute("sheet.insert", json!({ "name": "Data" })).unwrap();
    doc.execute("range.setValues", json!({ "range": "Data!D5:E6", "values": [["z", 1], ["y", 2]] })).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();
    let answer = doc.execute_as("data.sort", json!({ "range": "Data!D5:E6", "header": false }), &agent).unwrap();
    assert_eq!(answer, json!({ "sorted": "D5:E6" }));
    assert_eq!(doc.execute("cell.get", json!({ "cell": "Data!D5" })).unwrap()["input"], json!("y"));
    // No word stands for the keys.
    let error = doc.execute_as("data.sort", json!({ "range": "B2:C4", "keys": "first" }), &agent).unwrap_err();
    assert!(error.contains("`keys`"), "{error}");
}

/// An agent's sort key with a member it does not have is refused by the name of the member, before
/// anything runs: `desc` beside the column would otherwise sort upwards and say it had sorted.
#[test]
fn an_agents_sort_key_with_a_member_it_does_not_have_is_refused() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1:A3", "values": [[1], [2], [3]] })).unwrap();
    let agent = Origin::agent("agent:test");
    let before = doc.inspect().unwrap();
    for member in ["desc", "direction"] {
        let params = json!({ "range": "A1:A3", "header": false, "keys": [{ "column": "A", member: "desc" }] });
        let error = doc.execute_as("data.sort", params, &agent).unwrap_err();
        assert!(error.contains(&format!("`keys[0].{member}`")) && error.contains("order"), "{error}");
    }
    assert_eq!(doc.inspect().unwrap(), before, "a refused step changed the workbook");
    let params = json!({ "range": "A1:A3", "header": false, "keys": [{ "column": "A", "order": "desc" }] });
    doc.execute_as("data.sort", params, &agent).unwrap();
    assert_eq!(doc.execute("cell.get", json!({ "cell": "A1" })).unwrap()["input"], json!("3"));
}

/// Find All of a text no cell holds: an agent reads that no cell matches, as without `all`; the
/// person's Find All is told in words.
#[test]
fn an_agent_that_finds_nothing_reads_that_no_cell_matches() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1:B2", "values": [["North", 1], ["South", 2]] })).unwrap();
    let agent = Origin::agent("agent:test");
    for within in ["sheet", "workbook"] {
        let nowhere = json!({ "text": "nowhere", "all": true, "within": within });
        assert_eq!(doc.execute_as("edit.find", nowhere.clone(), &agent).unwrap(), json!({ "count": 0, "results": [] }), "{within}");
        assert_eq!(doc.execute("edit.find", nowhere).unwrap_err(), "We couldn't find what you were looking for: nowhere", "{within}");
    }
    let found = doc.execute_as("edit.find", json!({ "text": "North", "all": true }), &agent).unwrap();
    assert_eq!((&found["count"], &found["results"][0]["cell"]), (&json!(1), &json!("A1")));
    // A search that cannot run is still refused.
    assert!(doc.execute_as("edit.find", json!({ "text": "", "all": true }), &agent).is_err());
}
