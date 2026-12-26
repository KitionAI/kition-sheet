//! A workbook the kit saved opens again, whatever was inserted, deleted or copied in it before. The
//! file keeps ids of the rows, columns and tables: never of more lines than a sheet has, and none
//! for two tables.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// The workbook with `commands` run in it, saved and opened again.
fn opened_again(commands: &[(&str, Value)]) -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    for (command, params) in commands {
        doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"));
    }
    let bytes = doc.save(None).unwrap();
    SheetDocument::open("Book.xlsx", &bytes).unwrap_or_else(|error| panic!("{commands:?}: {error}"))
}

fn value(doc: &mut SheetDocument, cell: &str) -> Value {
    doc.execute("sheet.read", json!({ "range": cell })).unwrap()["values"][0][0].clone()
}

#[test]
fn a_column_inserted_where_every_column_is_in_use() {
    let rent = ("range.setValues", json!({"range": "B2", "values": [["Rent"]]}));
    let column = ("column.insert", json!({"cols": "B:B"}));
    let wide = ("column.setWidth", json!({"cols": "A:XFD", "width": 60}));
    let bold = ("format.set", json!({"range": "A:XFD", "style": {"font": {"bold": true}}}));
    let last = ("column.setWidth", json!({"cols": "XFD", "width": 60}));
    for all in [wide, bold, last] {
        let mut doc = opened_again(&[rent.clone(), all.clone(), column.clone()]);
        assert_eq!(value(&mut doc, "C2"), json!("Rent"), "{all:?}");
        // One deleted before, and it is edited and saved once more.
        let first = ("column.insert", json!({"cols": "A:A"}));
        let mut doc = opened_again(&[rent.clone(), all, ("column.delete", json!({"cols": "A:A"})), first.clone(), first.clone()]);
        assert_eq!(value(&mut doc, "C2"), json!("Rent"));
        doc.execute(first.0, first.1).unwrap();
        let mut again = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        assert_eq!(value(&mut again, "D2"), json!("Rent"));
    }
}

#[test]
fn a_copy_of_a_sheet_with_a_pivot_table() {
    let mut doc = opened_again(&[
        ("range.setValues", json!({"range": "A1:B3", "values": [["Item", "Amount"], ["Rent", 3], ["Food", 4]]})),
        ("pivot.insert", json!({"source": "A1:B3", "destination": "D1", "rows": ["Item"], "values": ["Amount"]})),
        ("sheet.move", json!({"sheet": 0, "to": 1, "copy": true})),
    ]);
    let sheets = doc.execute("file.inspect", json!({})).unwrap()["sheets"].as_array().unwrap().len();
    assert_eq!(sheets, 2);
    let pivots = doc.execute("pivot.list", json!({})).unwrap();
    assert!(!pivots.as_array().unwrap().is_empty(), "{pivots}");
}

#[test]
fn a_workbook_of_many_cells() {
    let part = |from: u32| {
        let rows: Vec<Vec<u32>> = (from..from + 3_000).map(|row| (0..10).map(|column| row + column).collect()).collect();
        ("range.setValues", json!({"range": format!("A{from}"), "values": rows}))
    };
    let mut doc = opened_again(&[part(1), part(3_001), part(6_001), part(9_001)]);
    assert_eq!(value(&mut doc, "J12000"), json!(12_009.0));
    // And once more, with a cell changed.
    doc.execute("range.setValues", json!({"range": "A1", "values": [["Rent"]]})).unwrap();
    let mut again = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    assert_eq!((value(&mut again, "A1"), value(&mut again, "J12000")), (json!("Rent"), json!(12_009.0)));
}

#[test]
fn a_formula_keeps_the_names_it_gives() {
    let formula = "=LET(n,2,f,LAMBDA(x,x*n),f(3))";
    let mut doc = opened_again(&[("range.setValues", json!({"range": "B1", "values": [[formula]]}))]);
    let written =
        |doc: &mut SheetDocument, cell: &str| doc.execute("sheet.read", json!({"range": cell, "formulas": true})).unwrap()["values"][0][0].clone();
    let first = written(&mut doc, "B1");
    assert!(first.as_str().is_some_and(|text| !text.contains("_xl")), "{first}");
    // A row above moves it, so it is written anew each time.
    for row in 2..5 {
        doc.execute("row.insert", json!({"rows": "1:1"})).unwrap();
        doc = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        assert_eq!(written(&mut doc, &format!("B{row}")), first);
        assert_eq!(value(&mut doc, &format!("B{row}")), json!(6.0));
    }
}
