//! Where a pivot table goes: any cell of any sheet, or a new sheet. The parameter's example was its
//! only allowed cell for an agent, so no command's schema may list a cell reference as a choice.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_engine::Origin;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// A workbook with sales on Sheet1 (A1:C4) and an empty sheet `透视分析`.
fn workbook() -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let values = json!([["Region", "Item", "Qty"], ["N", "a", 1], ["S", "b", 2], ["N", "b", 3]]);
    doc.execute("range.setValues", json!({ "range": "A1:C4", "values": values })).unwrap();
    doc.execute("sheet.insert", json!({ "name": "透视分析" })).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();
    doc
}

fn pivot(destination: Option<&str>) -> Value {
    let mut params = json!({ "source": "Sheet1!$A$1:$C$4", "rows": ["Region"], "values": ["Qty"] });
    if let Some(destination) = destination {
        params["destination"] = json!(destination);
    }
    params
}

#[test]
fn an_agent_puts_a_pivot_table_at_any_cell_of_any_sheet() {
    let agent = Origin::agent("agent:test");
    for (destination, sheet, at) in [
        ("Sheet1!H3", "Sheet1", "H3"),
        ("Sheet1!J5", "Sheet1", "J5"),
        ("J5", "Sheet1", "J5"),
        ("透视分析!A3", "透视分析", "A3"),
        ("'透视分析'!B2", "透视分析", "B2"),
    ] {
        let mut doc = workbook();
        let made = doc.execute_as("pivot.insert", pivot(Some(destination)), &agent).unwrap_or_else(|error| panic!("{destination}: {error}"));
        assert_eq!((made["sheet"].as_str(), made["at"].as_str()), (Some(sheet), Some(at)), "{destination}: {made}");
        let first = doc.execute("cell.get", json!({ "sheet": sheet, "cell": at })).unwrap();
        assert!(first["text"].as_str().is_some_and(|text| !text.is_empty()), "{destination}: the report starts there: {first}");
    }
}

#[test]
fn a_new_sheet_is_the_default_and_a_place_that_is_none_is_refused() {
    let agent = Origin::agent("agent:test");
    for destination in [None, Some("new")] {
        let mut doc = workbook();
        let made = doc.execute_as("pivot.insert", pivot(destination), &agent).unwrap();
        let sheet = made["sheet"].as_str().unwrap();
        assert!(sheet != "Sheet1" && sheet != "透视分析", "{destination:?}: {made}");
        assert_eq!(made["at"], "A3", "{destination:?}");
    }
    let mut doc = workbook();
    let before = doc.inspect().unwrap();
    let error = doc.execute_as("pivot.insert", pivot(Some("Nope!A1")), &agent).unwrap_err();
    assert!(error.contains("no sheet named `Nope`"), "{error}");
    let error = doc.execute_as("pivot.insert", pivot(Some("Sheet1!somewhere")), &agent).unwrap_err();
    assert!(error.contains("not a cell: `Sheet1!somewhere`"), "{error}");
    assert_eq!(doc.inspect().unwrap(), before, "a refused step changed the workbook");
}

/// Whether `option` is a cell, a range, or a span of rows or columns in A1 notation, with a sheet or
/// without one: an example of a place, never one of a parameter's choices.
fn reference(option: &str) -> bool {
    let cell = |part: &str| {
        let part = part.replace('$', "");
        let row = part.trim_start_matches(|c: char| c.is_ascii_uppercase());
        (part.len() - row.len() <= 3 && !part.is_empty() && row.chars().all(|c| c.is_ascii_digit()))
            .then_some((part.len() > row.len(), !row.is_empty()))
    };
    let body = option.rsplit_once('!').map_or(option, |(_, body)| body);
    match body.split_once(':') {
        Some((from, to)) => cell(from).is_some() && cell(from) == cell(to),
        None => cell(body) == Some((true, true)),
    }
}

/// The options of every enumeration in `node` that are references, each with where it stands.
fn references(node: &Value, at: &str, found: &mut Vec<String>) {
    match node {
        Value::Object(members) => {
            for (name, member) in members {
                match member.as_array().filter(|_| name == "enum") {
                    Some(options) => found.extend(options.iter().filter_map(Value::as_str).filter(|o| reference(o)).map(|o| format!("{at}: {o}"))),
                    None => references(member, &format!("{at}.{name}"), found),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| references(item, at, found)),
        _ => {}
    }
}

#[test]
fn no_command_lists_an_example_reference_as_a_choice() {
    for example in ["Sheet1!H3", "$H$3", "B2:D10", "Data!2:5", "B:D"] {
        assert!(reference(example), "{example}");
    }
    for choice in ["new", "a4", "3Arrows", "rows", "S", "100"] {
        assert!(!reference(choice), "{choice}");
    }
    let mut found = Vec::new();
    for command in workbook().commands() {
        references(command.schema.as_ref().unwrap_or(&Value::Null), &command.id, &mut found);
    }
    assert!(found.is_empty(), "an example became the only allowed value; write the parameter as `str (…)`:\n{}", found.join("\n"));
}
