//! Thai, Hindi, and the signs no face compiled in has are drawn on the grid and in a PDF with the kit's faces for
//! them, which are asked for by a workbook with such text alone. A test binary of its own, in one test: added
//! fonts are the process's.
//!
//! Case: `regressions/issue-thai-hindi-and-more-signs`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_sheet_kit::{SheetDocument, add_font, fonts_from_package};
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

/// Two texts of each kind that no face compiled in has, a character of the first as the PDF maps it, and the
/// font that draws them with its file.
const TEXTS: [(&str, &str, &str, &str, &str); 5] = [
    ("\u{e17}\u{e35}\u{e48}", "\u{e19}\u{e49}\u{e33}", "<0E17>", "+NotoSansThaiRegular ", "noto-sans-thai/NotoSansThai-Variable.ttf"),
    (
        "\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}",
        "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}",
        "<0939>",
        "+NotoSansDevanagariRegular ",
        "noto-sans-devanagari/NotoSansDevanagari-Variable.ttf",
    ),
    ("\u{2726} \u{2717}", "\u{2727} \u{2718}", "<2726>", "+NotoSansSymbols2Regular ", "noto-sans-symbols-2/NotoSansSymbols2-Regular.ttf"),
    ("\u{278a} \u{269d}", "\u{278b} \u{2670}", "<278A>", "+NotoSansSymbolsRegular ", "noto-sans-symbols/NotoSansSymbols-Variable.ttf"),
    ("\u{1d465} \u{2a7d}", "\u{1d466} \u{2a7e}", "<D835DC65>", "+NotoSansMathRegular ", "noto-sans-math/NotoSansMath-Regular.ttf"),
];

/// Signs and emoji the faces compiled in have.
const KEPT: [&str; 3] = ["\u{4f60}\u{597d} Hello", "\u{2190} \u{2605} \u{25cf} \u{27a4}", "\u{2714} \u{2699} \u{2764} \u{2705} \u{1f680}"];

#[test]
fn thai_hindi_and_signs_are_drawn_with_the_fonts_only_they_ask_for() {
    assert_eq!(add_font(&font("droid-sans-fallback/DroidSansFallbackFull.ttf")), 1);
    for (text, _, shown, font, _) in TEXTS {
        assert!(missing(text), "{text}: the check reports what shows as boxes");
        let pdf = pdf(text);
        assert!(pdf.contains(shown) && !pdf.contains(font), "{text}: a box is the character in the PDF's text all the same");
    }
    let before = KEPT.map(drawn);

    for (.., file) in TEXTS {
        assert!(add_font(&font(file)) > 0, "{file}");
    }
    for (text, other, shown, font, _) in TEXTS {
        assert!(!missing(text) && !missing(other), "{text}: nothing is missing any more");
        assert_ne!(drawn(text), drawn(other), "{text}: its own glyphs");
        let pdf = pdf(text);
        assert!(pdf.contains(shown) && pdf.contains(font), "{text}: the PDF embeds the glyphs");
    }
    assert_eq!(KEPT.map(drawn), before, "the signs drawn already keep their faces");
    assert!(KEPT.iter().all(|text| !pdf(text).contains("+NotoSans")), "in a PDF too");
    assert!(!missing("Total \u{e23}\u{e27}\u{e21} 12") && missing("\u{1f916}"), "an emoji is no sign of these fonts");

    // Hindi's vowel I stands left of its letter: typed there, with nothing between, it is drawn the same.
    assert_eq!(drawn("\u{915}\u{93f}"), drawn("\u{93f}\u{200b}\u{915}"));

    // Each file is asked for by a text that needs it, and by no other.
    fonts_from_package();
    let wanted = |text: &str| {
        let files = book(text).package_resources();
        files.into_iter().filter(|file| TEXTS.iter().any(|text| file.ends_with(text.4))).collect::<Vec<_>>()
    };
    assert!(wanted("Total 12").is_empty());
    for text in KEPT {
        assert!(wanted(text).is_empty(), "{text}");
    }
    for (at, (text, .., file)) in TEXTS.into_iter().enumerate() {
        let files = wanted(text);
        assert!(files.len() == at + 1 && files.iter().any(|path| path.ends_with(file)), "{text}: {files:?}");
    }
}
