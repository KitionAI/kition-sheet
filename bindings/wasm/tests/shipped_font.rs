//! A character the cell's face lacks is drawn in a face the kit brings, never in one the host lent
//! for other text (engine contract E9b): a workbook looks the same whatever was open before it. A
//! test binary of its own: fonts are the process's.
//!
//! Case: `regressions/issue-shipped-font`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kit::fonts::FontFile;
use kition_sheet_kit::{SheetDocument, fonts_from_package};
use serde_json::{Value, json};

fn font(file: &str) -> Vec<u8> {
    let dir = std::env::var_os("KITION_RESOURCES_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-resources")));
    std::fs::read(dir.join("fonts").join(file)).expect("needs the kition-resources checkout")
}

fn book(text: &str, family: &str) -> SheetDocument {
    let mut doc = SheetDocument::create("Words.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": text })).unwrap();
    doc.execute("format.fontName", json!({ "range": "A1", "fontFamily": family })).unwrap();
    doc
}

/// The cells `A1:B2` as `file.render` pictures them.
fn drawn(doc: &mut SheetDocument) -> Value {
    doc.execute("file.render", json!({ "target": { "range": "A1:B2" } })).unwrap()["png"].clone()
}

fn reported(doc: &SheetDocument, code: &str) -> bool {
    doc.check().iter().any(|found| found.code == code)
}

#[test]
fn a_missing_character_is_drawn_in_the_shipped_face_not_a_lent_one() {
    let (mut calibri, mut other) = (book("合计", "Calibri"), book("标题", "Calibri"));
    let boxes = drawn(&mut calibri);
    assert_eq!(boxes, drawn(&mut other), "no face has them: every character is the same box");

    let file = FontFile { bytes: font("ma-shan-zheng/MaShanZheng-Regular.ttf"), indices: vec![] };
    assert_eq!(SheetDocument::add_fonts(vec![file]), 1);
    assert_eq!(drawn(&mut calibri), boxes, "a face lent for other text does not draw it");
    assert!(reported(&calibri, "sheet.missing-glyph"), "and the check says so");
    let mut named = book("合计", "Ma Shan Zheng");
    let lent = drawn(&mut named);
    assert!(lent != boxes && !reported(&named, "sheet.missing-glyph"), "the text that names the face is drawn in it");

    fonts_from_package();
    let droid = "droid-sans-fallback/DroidSansFallbackFull.ttf";
    assert!(!SheetDocument::add_package_resource("fonts/no-font/NoFont.ttf", font(droid)), "the kit brings no such file");
    assert!(SheetDocument::add_package_resource(&format!("fonts/{droid}"), font(droid)));
    let shipped = drawn(&mut calibri);
    assert!(shipped != boxes && shipped != lent && shipped != drawn(&mut other), "drawn in the kit's face");
    assert!(!reported(&calibri, "sheet.missing-glyph"));
    assert!(!reported(&calibri, "sheet.font-substituted"), "Calibri has its stand-in");
    assert_eq!(drawn(&mut named), lent, "a lent face keeps the text that names it");
}
