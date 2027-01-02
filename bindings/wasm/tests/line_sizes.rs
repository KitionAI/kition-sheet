//! Column Width and Row Height show the size the selected lines have, wherever they are on the sheet. They used to read it
//! from a list of the first thousand rows with a height of their own: a row after those showed the usual height, and OK
//! gave it that.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn size(doc: &mut SheetDocument, selection: &str, rows: bool) -> Value {
    run(doc, "select.set", json!({ "range": selection }));
    run(doc, "editor.lineSize", json!({ "rows": rows }))["size"].clone()
}

#[test]
fn the_size_the_selected_columns_share() {
    let mut doc = SheetDocument::create("Widths.xlsx", 0, 0).unwrap();
    let usual = size(&mut doc, "F1:H9", false);
    assert!(usual.as_f64().is_some_and(|width| width > 20.0), "{usual}");
    run(&mut doc, "column.setWidth", json!({ "cols": "B:C", "width": 60 }));
    run(&mut doc, "column.setWidth", json!({ "cols": "E", "width": 90 }));
    assert_eq!(size(&mut doc, "B2", false), json!(60.0));
    assert_eq!(size(&mut doc, "B:C", false), json!(60.0));
    assert_eq!(size(&mut doc, "B:D", false), Value::Null, "D has the usual width");
    assert_eq!(size(&mut doc, "B:E", false), Value::Null);
    assert_eq!(size(&mut doc, "E1,E5", false), json!(90.0), "the same column twice");
    assert_eq!(size(&mut doc, "B2:C4,C9", false), json!(60.0));
    assert_eq!(size(&mut doc, "3:4", false), Value::Null, "whole rows are every column");
}

#[test]
fn the_height_of_a_row_after_a_thousand_others() {
    let mut doc = SheetDocument::create("Heights.xlsx", 0, 0).unwrap();
    run(&mut doc, "row.setHeight", json!({ "rows": "1:1500", "height": 30 }));
    run(&mut doc, "row.setHeight", json!({ "rows": "1400", "height": 42 }));
    assert_eq!(size(&mut doc, "C1400", true), json!(42.0));
    assert_eq!(size(&mut doc, "1200:1300", true), json!(30.0));
    assert_eq!(size(&mut doc, "1399:1400", true), Value::Null);
}
