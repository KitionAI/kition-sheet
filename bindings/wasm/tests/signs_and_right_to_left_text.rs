//! Numbers in signs, Arabic and Hebrew are drawn on the grid and in a PDF once the engine has the kit's
//! faces for them, right-to-left words in their order with Arabic letters joined. A test binary of its own:
//! added fonts are the process's.
//!
//! Case: `regressions/issue-signs-and-right-to-left-text`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_sheet_kit::{SheetDocument, add_font};
use serde_json::{Value, json};

/// A font file the kit brings, `<group>/<file>`, of the kition-resources checkout.
fn font(file: &str) -> Vec<u8> {
    let dir = std::env::var_os("KITION_RESOURCES_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-resources")));
    std::fs::read(dir.join("fonts").join(file)).unwrap_or_else(|error| panic!("{file}, of the kition-resources checkout: {error}"))
}

fn book(text: &str) -> SheetDocument {
    let mut doc = SheetDocument::create("Words.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": text })).unwrap();
    doc
}

/// The cells `A1:B2` as `file.render` pictures them.
fn drawn(text: &str) -> Value {
    book(text).execute("file.render", json!({ "target": { "range": "A1:B2" } })).unwrap()["png"].clone()
}

fn missing(text: &str) -> bool {
    book(text).check().iter().any(|found| found.code == "sheet.missing-glyph")
}

fn pdf(text: &str) -> String {
    let answer = book(text).execute("file.export", json!({ "format": "pdf" })).unwrap();
    let bytes = kition_sheet_engine::io::base64_decode(answer["data"].as_str().unwrap()).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Two texts of each kind that no face compiled in has, and a character of the first as the PDF maps it.
const TEXTS: [(&str, &str, &str); 3] = [
    ("\u{2161} \u{2475} \u{2489}", "\u{2164} \u{2478} \u{248c}", "<2161>"),
    ("\u{633}\u{644}\u{627}\u{645}", "\u{643}\u{62a}\u{628}\u{62a}", "<06440627>"),
    ("\u{5e9}\u{5dc}\u{5d5}\u{5dd}", "\u{5d3}\u{5d1}\u{5e8}\u{5d9}", "<05E9>"),
];

#[test]
fn signs_arabic_and_hebrew_are_drawn_once_their_fonts_are_in() {
    assert_eq!(add_font(&font("droid-sans-fallback/DroidSansFallbackFull.ttf")), 1);
    for (text, _, shown) in TEXTS {
        assert!(missing(text), "{text}: the check reports what shows as boxes");
        assert!(!pdf(text).contains(shown), "{text}");
    }
    let kept = ["\u{4f60}\u{597d} Hello", "\u{2190} \u{2605} \u{25cf} \u{27a4}", "\u{3231}"];
    let before = kept.map(drawn);

    for file in ["biz-udpgothic/BIZUDPGothic-Regular.ttf", "noto-sans-arabic/NotoSansArabic-Variable.ttf", "arimo/Arimo-Variable.ttf"] {
        assert!(add_font(&font(file)) > 0, "{file}");
    }
    for (text, other, shown) in TEXTS {
        assert!(!missing(text) && !missing(other), "{text}: nothing is missing any more");
        assert_ne!(drawn(text), drawn(other), "{text}: its own glyphs");
        assert!(pdf(text).contains(shown), "{text}: the PDF embeds the glyphs");
    }
    assert_eq!(kept.map(drawn), before, "Chinese and the signs drawn already keep their faces");

    // The letters of a word join, and it starts at the right: neither is so with a space between them.
    let [(arabic, ..), (_, _, _)] = [TEXTS[1], TEXTS[0]];
    let apart: String = arabic.chars().flat_map(|c| [c, '\u{200c}']).collect();
    assert_ne!(drawn(arabic), drawn(&apart), "letters kept from joining have other forms");
    let backwards: String = "\u{202d}".chars().chain(TEXTS[2].0.chars().rev()).collect();
    assert_eq!(drawn(TEXTS[2].0), drawn(&backwards), "a Hebrew word is its letters from right to left");
}
