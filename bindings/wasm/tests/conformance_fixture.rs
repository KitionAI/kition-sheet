//! `conformance/basic.ksheet` is the kit's own save of `conformance/basic.xlsx`: the fixture `khp
//! check` opens in the kit's first format (KHP K19). `KITION_SHEET_BLESS=1 cargo test -p
//! kition-sheet-kit --test conformance_fixture` writes it again; without it the test checks that
//! the committed file reads back with the same values and formulas as the workbook it came from.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn conformance(name: &str) -> std::path::PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance")).join(name)
}

/// Every sheet's values and formulas, by name.
fn cells(doc: &mut SheetDocument) -> Vec<(String, Value)> {
    let sheets: Vec<String> =
        doc.inspect().unwrap()["workbook"]["sheets"].as_array().unwrap().iter().map(|sheet| sheet["name"].as_str().unwrap().to_owned()).collect();
    sheets
        .into_iter()
        .map(|name| (name.clone(), doc.execute("sheet.read", json!({ "sheet": name, "formulas": true })).unwrap()["values"].clone()))
        .collect()
}

#[test]
fn the_ksheet_fixture_is_the_kits_save_of_the_xlsx_one() {
    let mut xlsx = SheetDocument::open("basic.xlsx", &std::fs::read(conformance("basic.xlsx")).unwrap()).unwrap();
    if std::env::var_os("KITION_SHEET_BLESS").is_some() {
        std::fs::write(conformance("basic.ksheet"), xlsx.save(Some("basic.ksheet")).unwrap()).unwrap();
    }
    let mut ksheet = SheetDocument::open("basic.ksheet", &std::fs::read(conformance("basic.ksheet")).unwrap()).unwrap();
    assert_eq!(cells(&mut ksheet), cells(&mut xlsx));
}
