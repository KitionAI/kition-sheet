//! Korean is drawn with real glyphs once the engine has the face the editor serves for it (Nanum
//! Gothic), on the grid, in a picture and in a PDF. Only what no other face has is drawn in it:
//! Chinese keeps Droid Sans Fallback, and arrows and stars keep the built-in symbol faces, which Nanum
//! Gothic has too. A test binary of its own: added fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_sheet_kit::{SheetDocument, add_font};
use serde_json::{Value, json};

fn font(file: &str) -> Vec<u8> {
    let dir = std::env::var_os("KITION_RESOURCES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-resources")));
    let path = dir.join("fonts").join(file);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error} (needs the kition-resources checkout)", path.display()))
}

fn book(text: &str) -> SheetDocument {
    let mut doc = SheetDocument::create("Words.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": text })).unwrap();
    doc
}

/// The cells `A1:B2` as `file.render` pictures them.
fn drawn(doc: &mut SheetDocument) -> Value {
    doc.execute("file.render", json!({ "target": { "range": "A1:B2" } })).unwrap()["png"].clone()
}

fn missing(doc: &SheetDocument) -> bool {
    doc.check().iter().any(|found| found.code == "sheet.missing-glyph")
}

fn pdf(doc: &mut SheetDocument) -> String {
    let answer = doc.execute("file.export", json!({ "format": "pdf" })).unwrap();
    let bytes = kition_sheet_engine::io::base64_decode(answer["data"].as_str().unwrap()).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn korean_is_drawn_once_its_font_is_in() {
    assert_eq!(add_font(&font("droid-sans-fallback/DroidSansFallbackFull.ttf")), 1);
    let (mut hangul, mut other) = (book("한국어"), book("나라말"));
    let mut kept: Vec<SheetDocument> = ["你好 Hello", "← ↑ → ★ ☆ ● ■", "─ │ ≤ ≥ ∞ √"].into_iter().map(book).collect();
    let before: Vec<Value> = kept.iter_mut().map(drawn).collect();
    assert_eq!(drawn(&mut hangul), drawn(&mut other), "no face has Hangul: every syllable is the same box");
    assert!(missing(&hangul), "the check reports what shows as boxes");
    // A box in a PDF is its syllable still, here U+D55C, in the map from glyphs to text.
    let boxes = pdf(&mut hangul);
    assert!(boxes.contains("<D55C>") && !boxes.contains("+NanumGothic "));

    assert_eq!(add_font(&font("nanum-gothic/NanumGothic-Regular.ttf")), 1);
    assert_ne!(drawn(&mut hangul), drawn(&mut other), "two Korean words draw their own glyphs");
    assert!(!missing(&hangul), "nothing is missing any more");
    let shown = pdf(&mut hangul);
    assert!(shown.contains("<D55C>") && shown.contains("+NanumGothic "), "the PDF embeds the glyphs");
    let after: Vec<Value> = kept.iter_mut().map(drawn).collect();
    assert_eq!(after, before, "Chinese and the symbols keep their faces");
}
