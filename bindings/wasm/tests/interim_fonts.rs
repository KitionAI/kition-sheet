//! A workbook is readable before the kit's fonts came: the page draws its characters with a font of its
//! system (engine contract E9c). A PDF of it is never set in those. A test binary of its own, in one test: the
//! faces are the process's.
//!
//! Case: `regressions/issue-text-before-its-fonts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_sheet_kit::{SheetDocument, fonts_from_package};
use serde_json::{Value, json};

const ARIMO: &str = "fonts/arimo/Arimo-Variable.ttf";
const CARLITO: &str = "fonts/carlito/Carlito-Regular.ttf";
const DROID: &str = "fonts/droid-sans-fallback/DroidSansFallbackFull.ttf";

/// A file the kit brings, of the kition-resources checkout.
fn read(path: &str) -> Vec<u8> {
    let dir = std::env::var_os("KITION_RESOURCES_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-resources")));
    std::fs::read(dir.join(path)).unwrap_or_else(|error| panic!("{path}, of the kition-resources checkout: {error}"))
}

fn book() -> SheetDocument {
    let mut doc = SheetDocument::create("Text.xlsx", 0, 0).unwrap();
    for (cell, input, style) in [
        ("A1", "Abcde \u{4e00}\u{4e8c}", json!({ "font": { "fontFamily": "Calibri" } })),
        ("A2", "Fghi", json!({ "font": { "fontFamily": "Arial", "bold": true } })),
        ("A3", "128", json!({ "font": { "fontFamily": "Arial" } })),
    ] {
        doc.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
        doc.execute("format.set", json!({ "range": cell, "style": style })).unwrap();
    }
    doc
}

fn grid(doc: &SheetDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 1.0, 600, 200).unwrap()
}

fn pdf(doc: &mut SheetDocument) -> Value {
    doc.execute("file.export", json!({ "format": "pdf" })).unwrap()["data"].clone()
}

/// The characters as the page draws them: each a box half an em wide.
fn drawn(characters: &str) -> Vec<i32> {
    characters.chars().flat_map(|c| [i32::try_from(u32::from(c)).unwrap(), 1024, 1, 4, 0, 0, 0, 1400, 900, 1400, 900, 0]).collect()
}

#[test]
fn a_workbook_shows_its_text_before_its_fonts_came() {
    fonts_from_package();
    let mut doc = book();
    let wanted = doc.package_resources();
    assert_eq!(wanted, [DROID, CARLITO, ARIMO]);

    // All that is shown is asked for before it is painted once: letters, digits and Chinese.
    let texts = doc.interim_text();
    let asked =
        |path: &str, weight: u16| texts.iter().find(|text| (text.path.as_str(), text.weight) == (path, weight)).map_or("", |text| &text.characters);
    let has = |path: &str, weight: u16, characters: &str| characters.chars().all(|c| asked(path, weight).contains(c));
    assert!(has(CARLITO, 400, "Abcde") && has(ARIMO, 700, "Fghi") && has(ARIMO, 400, "128") && has(DROID, 400, "\u{4e00}\u{4e8c}"), "{texts:?}");
    assert!(!asked(CARLITO, 400).contains('\u{4e00}'), "a font is asked for its own characters");

    let (blank, exported) = (grid(&doc), pdf(&mut doc));
    for text in &texts {
        assert!(SheetDocument::add_interim_glyphs(&text.path, text.weight, &drawn(&text.characters)));
        assert!(!SheetDocument::add_interim_glyphs("instruments/piano.opus", 400, &drawn("A")));
    }
    assert!(doc.interim_text().is_empty(), "nothing the grid paints is missing");
    assert!(grid(&doc) != blank, "the text is there");
    assert!(doc.interim_text().is_empty(), "nor once it was painted");
    assert_eq!(pdf(&mut doc), exported, "a PDF is not set in what the page drew");
    assert_eq!(doc.package_resources(), wanted, "its fonts are still wanted");

    // The fonts themselves draw it as if nothing had stood in for them.
    let came = |doc: &SheetDocument| {
        for path in doc.package_resources() {
            assert!(SheetDocument::add_package_resource(&path, read(&path)), "{path}");
        }
        assert!(!SheetDocument::add_interim_glyphs(CARLITO, 400, &drawn("Z")), "too late");
        grid(doc)
    };
    let after = came(&doc);
    drop(doc);
    fonts_from_package();
    assert!(came(&book()) == after);
}
