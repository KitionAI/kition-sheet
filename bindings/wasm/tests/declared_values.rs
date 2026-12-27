//! What `model.derived` answers of the values the object model declares: each for every object of its
//! type, `null` where the object has none (Kit Process Protocol `model.derived`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const SCHEMA: &str = include_str!("../../../crates/kdm/kdm-model/model/schema.json");

/// A table, a rule on other rows, a name, a chart, a shape, and a second sheet with nothing in it.
fn workbook() -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    for (command, params) in [
        ("range.setValues", json!({ "range": "A1:B3", "values": [["Region", "Sales"], ["North", 12], ["South", 8]] })),
        ("table.insert", json!({ "range": "A1:B3" })),
        ("cell.set", json!({ "cell": "D7", "input": "=SUM(B2:B3)" })),
        ("conditionalFormat.apply", json!({ "range": "D7:D9", "rule": { "kind": "iconSet", "set": "3Arrows" } })),
        ("name.define", json!({ "name": "Rate", "refersTo": "=Sheet1!$D$7" })),
        ("drawing.insert", json!({ "kind": "chart", "range": "A1:B3", "chart": { "kind": "column" } })),
        ("drawing.insert", json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 0, "y": 200, "width": 72, "height": 36 } })),
        ("sheet.insert", json!({ "name": "Notes" })),
    ] {
        doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
    }
    doc.version().unwrap();
    doc
}

/// The values declared, by the start of the ids of their type.
fn declared() -> BTreeMap<&'static str, Vec<String>> {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let of = |ty: &str| schema["types"][ty]["derived"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    BTreeMap::from([
        ("workbook", of("Workbook")),
        ("name:", of("Name")),
        ("sheet:", of("Sheet")),
        ("axis:", of("AxisFacts")),
        ("row:", of("Row")),
        ("column:", of("Column")),
        ("table:", of("Table")),
        ("drawing:", of("Shape")),
    ])
}

// regressions/issue-outside-derived-values
#[test]
fn a_declared_value_is_answered_for_every_object_of_its_type() {
    let doc = workbook();
    let answered = doc.derived(&[], &[]).unwrap();
    for (start, names) in declared() {
        let objects: Vec<_> = answered.iter().filter(|value| value.id.as_str().is_some_and(|id| id.starts_with(start))).collect();
        assert!(!objects.is_empty(), "{start}");
        for object in objects {
            for name in &names {
                assert!(object.values.contains_key(name), "{}: {name} is left out", object.id);
            }
        }
    }
    let lines = |start: &str, name: &str| -> Vec<(Value, Value)> {
        answered
            .iter()
            .filter(|value| value.id.as_str().is_some_and(|id| id.starts_with(start)))
            .map(|value| (value.id.clone(), value.values[name].clone()))
            .collect()
    };
    for (start, name, with) in [("row:", "conditionalAreas", 1), ("column:", "headerReferences", 2)] {
        let values = lines(start, name);
        assert_eq!(values.iter().filter(|(_, value)| !value.is_null()).count(), with, "{name}: {values:?}");
        // One line asked for alone, by the one value, is answered as among all.
        for (id, value) in &values {
            let alone = doc.derived(std::slice::from_ref(id), &[name.into()]).unwrap();
            assert_eq!(alone.iter().find(|answer| answer.id == *id).unwrap().values[name], *value, "{id} {name}");
        }
    }
}

/// What `contents` says of a row with a rule is the same whether it is asked for alone or with all.
// regressions/issue-outside-derived-values
#[test]
fn the_contents_of_the_lines_are_the_same_asked_for_alone() {
    let doc = workbook();
    let contents = |answered: Vec<kition_kit::DerivedValues>| {
        let all = answered.into_iter().find(|value| value.id == "axis:all").unwrap().values["contents"].clone();
        let lines = all["lines"].as_object().unwrap().clone();
        lines.into_iter().map(|(id, at)| (id, all["held"][usize::try_from(at.as_u64().unwrap()).unwrap()].clone())).collect::<BTreeMap<_, _>>()
    };
    let (alone, all) = (contents(doc.derived(&[json!("axis:all")], &["contents".into()]).unwrap()), contents(doc.derived(&[], &[]).unwrap()));
    assert!(!alone.is_empty());
    assert_eq!(alone, all);
}
