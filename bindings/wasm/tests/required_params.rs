//! What an agent's call has to give is marked `required` in the agent's catalogue: a command that
//! reports a missing parameter lists it so, a command that would open a dialog for a person tells
//! an agent what it lacks, and a call without a required parameter is refused before it runs.
//! `required_samples.json` holds one call that runs for every command with a required parameter.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};

use kition_kit::KitDocument;
use kition_sheet_engine::Origin;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn book() -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let rows = [["Region", "Product"], ["North", "Pen"], ["South", "Ink"], ["North", "Ink"], ["South", "Pen"], ["North", "Pen"]];
    doc.execute("range.setValues", json!({ "range": "A1", "values": rows })).unwrap();
    doc.execute("range.setValues", json!({ "range": "C1", "values": [["Sales"], [10], [20], [30], [40], [50]] })).unwrap();
    doc
}

fn agent() -> Origin {
    Origin::agent("agent:test")
}

/// The parameters the agent's catalogue marks required, by command.
fn required() -> BTreeMap<String, BTreeSet<String>> {
    book()
        .agent_commands()
        .into_iter()
        .map(|command| {
            let schema = command.schema.unwrap_or_default();
            let marked = schema.as_object().into_iter().flatten().filter(|(_, node)| node["required"] == json!(true));
            (command.id, marked.map(|(name, _)| name.clone()).collect())
        })
        .collect()
}

/// The parameters an error says are missing: "missing `x`", "`x` is required".
fn missing(error: &str) -> Vec<String> {
    // The gate's words, without the errors it lists again beside them for the host.
    let error = kition_kit::schema::parse_refusal(error).map_or(error, |(text, _)| text);
    let after = error.split("missing `").skip(1).filter_map(|rest| rest.split('`').next());
    let before = error.split("` is required").collect::<Vec<_>>();
    let before = before.iter().take(before.len().saturating_sub(1)).filter_map(|text| text.rsplit('`').next());
    after.chain(before).map(str::to_owned).collect()
}

#[test]
fn a_command_run_without_parameters_lacks_only_ones_it_marks_required() {
    let mut wrong = Vec::new();
    for (command, marked) in required() {
        match book().execute_as(&command, json!({}), &agent()) {
            Ok(_) if marked.is_empty() => {}
            Ok(answer) => wrong.push(format!("{command} ran without {marked:?}: {answer}")),
            Err(error) => {
                let lacks = missing(&error);
                if let Some(unmarked) = lacks.iter().find(|name| !marked.contains(*name)) {
                    wrong.push(format!("{command} needs `{unmarked}`, which its schema shows as optional: {error}"));
                }
                if marked.iter().any(|name| !lacks.contains(name)) {
                    wrong.push(format!("{command} marks {marked:?} and says it lacks {lacks:?}: {error}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn each_required_parameter_is_needed_and_a_call_that_gives_them_runs() {
    let samples: Vec<Value> = serde_json::from_str(include_str!("required_samples.json")).unwrap();
    let required: BTreeMap<_, _> = required().into_iter().filter(|(_, marked)| !marked.is_empty()).collect();
    let sampled: BTreeSet<&str> = samples.iter().filter_map(|sample| sample["command"].as_str()).collect();
    let needing: BTreeSet<&str> = required.keys().map(String::as_str).collect();
    assert_eq!(sampled, needing, "one sample for each command with a required parameter");
    for sample in &samples {
        let command = sample["command"].as_str().unwrap();
        let mut doc = book();
        let mut made = Value::Null;
        for step in sample["setup"].as_array().into_iter().flatten() {
            made = doc.execute(step[0].as_str().unwrap(), step[1].clone()).unwrap_or_else(|error| panic!("{command}, set up by {step}: {error}"));
        }
        // `$made`: the id of what the last step of the setup made.
        let mut given = sample["params"].clone();
        if given["id"] == json!("$made") {
            assert!(made["id"].is_string(), "{command}: the setup answers an id: {made}");
            given["id"] = made["id"].take();
        }
        let before = doc.inspect().unwrap();
        for name in &required[command] {
            let mut params = given.clone();
            assert!(params.as_object_mut().unwrap().remove(name).is_some(), "{command}: the sample gives `{name}`");
            let error = doc.execute_as(command, params, &agent()).expect_err(&format!("{command} without `{name}`"));
            assert_eq!(missing(&error), std::slice::from_ref(name), "{command}: {error}");
        }
        assert_eq!(doc.inspect().unwrap(), before, "{command}: a refused call changes nothing");
        // Three samples cannot run here: one writes a file, two name a style or a comment by an id
        // made in the setup (`comment_reply_id.rs` of the headless kit edits the comment).
        if sample["refusedOnly"] != json!(true) {
            doc.execute_as(command, given.clone(), &agent()).unwrap_or_else(|error| panic!("{command} {given}: {error}"));
        }
    }
}

/// What a command needs one way or another is not one required parameter: the refusal names the
/// ways. Without them a person's call opens the dialog.
#[test]
fn a_call_that_would_open_a_dialog_says_what_it_lacks() {
    for (command, params, says) in [
        ("data.validation", json!({ "range": "C2:C6" }), ["`kind`", "`clear: true`"]),
        ("page.background", json!({}), ["`path`", "`clear: true`"]),
        ("data.fromTextCsv", json!({}), ["`path`", "`text`"]),
        ("data.sort", json!({ "range": "A1:C6", "keys": [] }), ["`keys`", "column"]),
        ("data.filterBy", json!({}), ["`column`", "`cell`"]),
        ("spelling.change", json!({ "word": "Nort", "to": "North" }), ["`cell`", "`all: true`"]),
        ("drawing.erase", json!({}), ["`path`", "`x`"]),
    ] {
        let mut doc = book();
        let before = doc.inspect().unwrap();
        let error = doc.execute_as(command, params.clone(), &agent()).expect_err(command);
        for word in says {
            assert!(error.contains(word), "{command} {params} names {word}: {error}");
        }
        assert_eq!(doc.inspect().unwrap(), before, "{command}: no dialog, no change");
    }
    let mut doc = book();
    doc.execute("data.validation", json!({ "range": "C2:C6" })).unwrap();
    assert_eq!(doc.inspect().unwrap()["dialog"]["name"], json!("dataValidation"), "a person's call opens the dialog");
}

/// `format.set` with nothing to set is refused and says what it takes; it used to answer an agent
/// that it was done. A person's call opens Format Cells.
#[test]
fn an_agents_format_set_with_nothing_to_set_says_what_to_give() {
    for params in [json!({}), json!({ "range": "A1:C1" })] {
        let mut doc = book();
        let before = doc.inspect().unwrap();
        let error = doc.execute_as("format.set", params.clone(), &agent()).expect_err("nothing to set");
        for word in ["format.set", "`style`", "`style.borders`", "cell.merge"] {
            assert!(error.contains(word), "{params} names {word}: {error}");
        }
        assert_eq!(doc.inspect().unwrap(), before, "no dialog, no change");
        doc.execute("format.set", params).unwrap();
        assert_eq!(doc.inspect().unwrap()["dialog"]["name"], json!("formatCells"), "a person's call opens the dialog");
    }
    let mut doc = book();
    doc.execute_as("format.set", json!({ "range": "A1:C1", "style": { "font": { "bold": true } } }), &agent()).unwrap();
    assert_eq!(doc.execute("cell.get", json!({ "cell": "C1" })).unwrap()["style"]["font"]["bold"], json!(true));
}

/// A sort without keys is by the range's first column, ascending, as the description says; it used
/// to answer an agent that it was done and sort nothing.
#[test]
fn an_agents_sort_without_keys_is_by_the_first_column() {
    let mut doc = book();
    doc.execute_as("data.sort", json!({ "range": "B1:C6", "header": true }), &agent()).unwrap();
    let mut column = |letter: &str| -> Vec<Value> {
        (2..=6).map(|row| doc.execute("cell.get", json!({ "cell": format!("{letter}{row}") })).unwrap()["input"].clone()).collect()
    };
    assert_eq!(column("B"), ["Ink", "Ink", "Pen", "Pen", "Pen"].map(Value::from));
    assert_eq!(column("C"), ["20", "30", "10", "40", "50"].map(Value::from), "rows stay together, equal ones in their order");
}

/// The eraser's path is a list of points, which the schema says: an agent's path was refused as no
/// text, whichever way it was given.
#[test]
fn an_agent_erases_ink_along_a_path() {
    let mut doc = book();
    doc.execute("drawing.ink", json!({ "strokes": [{ "points": [[10, 10], [40, 40]] }] })).unwrap();
    doc.execute_as("drawing.erase", json!({ "path": [[10, 10], [40, 40]] }), &agent()).unwrap();
    assert_eq!(doc.inspect().unwrap()["workbook"]["sheets"][0]["drawings"].as_array().map_or(0, Vec::len), 0);
}
