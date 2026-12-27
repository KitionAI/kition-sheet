//! What `model.derived` answers of the values the object model declares: each for every object of its
//! type, `null` where the object has none (Kit Process Protocol `model.derived`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::io::{Read, Write};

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

// regressions/issue-outside-derived-values
#[test]
fn deleted_lines_still_answer_each_declared_value() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1:B2", "values": [["one", 1], ["two", 2]] })).unwrap();
    doc.version().unwrap();
    doc.execute("row.delete", json!({ "rows": "1:1" })).unwrap();
    doc.execute("column.delete", json!({ "cols": "A:A" })).unwrap();
    doc.version().unwrap();

    let all = doc.derived(&[], &[]).unwrap();
    let order = &all.iter().find(|v| v.id == "sheet:1").unwrap().values["axisOrder"];
    for (field, prefix) in [("rows", "row:"), ("columns", "column:")] {
        let (id, _) = order[field].as_object().unwrap().iter().find(|(_, anchor)| anchor["gone"] == true).unwrap();
        let line = all.iter().find(|v| v.id == id.as_str()).unwrap();
        for name in &declared()[prefix] {
            assert_eq!(line.values.get(name), Some(&Value::Null), "{id} {name}");
            let alone = doc.derived(std::slice::from_ref(&line.id), std::slice::from_ref(name)).unwrap();
            assert_eq!(alone.iter().find(|v| v.id == line.id).unwrap().values.get(name), Some(&Value::Null), "{id} {name}");
        }
    }
}

/// `package` with `from` in one of its parts replaced by `to`.
fn edited(package: &[u8], part: &str, from: &str, to: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if entry.name() == part {
            let text = String::from_utf8(data).unwrap();
            assert!(text.contains(from), "{text}");
            data = text.replace(from, to).into_bytes();
        }
        out.start_file(entry.name(), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// A file may call a table's column otherwise than its header cell says. What a change of the header
/// stands on is answered there as well, and goes by the formulas that name the column.
// regressions/issue-outside-derived-values
#[test]
fn a_header_that_is_not_its_columns_name_is_answered_for() {
    let file = edited(&workbook().save(Some("Book.xlsx")).unwrap(), "xl/tables/table1.xml", "name=\"Region\"", "name=\"Units\"");
    let mut doc = SheetDocument::open("Book.xlsx", &file).unwrap();
    doc.version().unwrap();
    let of_workbook = |doc: &SheetDocument, ids: &[Value], names: &[String]| {
        doc.derived(ids, names).unwrap().into_iter().find(|value| value.id == "workbook").unwrap().values
    };
    let all = of_workbook(&doc, &[], &[]);
    for name in &declared()["workbook"] {
        assert!(all.contains_key(name), "{name} is left out");
    }
    assert!(all["headerSync"].is_string(), "{}", all["headerSync"]);
    assert_ne!(all["headerSync"], of_workbook(&workbook(), &[], &[])["headerSync"], "another header than its column's name");
    let alone = |doc: &SheetDocument| of_workbook(doc, &[json!("workbook")], &["headerSync".into()])["headerSync"].clone();
    assert_eq!(alone(&doc), all["headerSync"]);
    doc.execute("cell.set", json!({ "cell": "F1", "input": "=COUNTA(Table1[Sales])" })).unwrap();
    assert_eq!(alone(&doc), all["headerSync"], "a formula of another column");
    doc.execute("cell.set", json!({ "cell": "F2", "input": "=COUNTA(Table1[Units])" })).unwrap();
    assert_ne!(alone(&doc), all["headerSync"], "a formula of the column");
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
