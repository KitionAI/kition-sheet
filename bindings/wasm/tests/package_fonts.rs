//! The editor has the kit's fonts as files (engine contract E9c): a workbook asks for the files its
//! text needs before it is painted, and is then drawn and exported as by an engine that had every
//! file. A test binary of its own, in one test: the faces are the process's.
//!
//! Case: `regressions/issue-package-fonts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_sheet_engine::pdf::PACKAGE;
use kition_sheet_kit::{SheetDocument, add_font, fonts_from_package};
use serde_json::{Value, json};

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for SheetDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn give_font(file: &str, bytes: Vec<u8>) -> bool {
    SheetDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

/// A file the kit brings, `<group>/<file>`, of the kition-resources checkout.
fn read(file: &str) -> Vec<u8> {
    let dir = std::env::var_os("KITION_RESOURCES_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-resources")));
    std::fs::read(dir.join("fonts").join(file)).unwrap_or_else(|error| panic!("{file}, of the kition-resources checkout: {error}"))
}

/// A workbook of one text, `format` being what `format.set` takes.
fn book(text: &str, format: Value) -> SheetDocument {
    let mut doc = SheetDocument::create("Words.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": text })).unwrap();
    doc.execute("format.set", json!({ "range": "A1", "style": format })).unwrap();
    doc
}

/// The cells `A1:C2` as `file.render` pictures them, and the PDF's content.
fn drawn(doc: &mut SheetDocument) -> (Value, Value) {
    let picture = doc.execute("file.render", json!({ "target": { "range": "A1:C2" } })).unwrap()["png"].clone();
    (picture, doc.execute("file.export", json!({ "format": "pdf" })).unwrap()["data"].clone())
}

/// Texts, their format, and the files each needs: for the grid and for the PDF.
fn samples() -> Vec<(&'static str, Value, &'static [&'static str])> {
    let font = |family: &str| json!({ "font": { "fontFamily": family } });
    vec![
        ("Quarterly plan", font("Calibri"), &["carlito/Carlito-Regular.ttf"]),
        ("Quarterly plan", json!({ "font": { "fontFamily": "Calibri", "bold": true } }), &["carlito/Carlito-Bold.ttf"]),
        ("Quarterly plan", json!({ "font": { "fontFamily": "Arial", "bold": true } }), &["arimo/Arimo-Variable.ttf"]),
        ("Quarterly plan", json!({ "font": { "fontFamily": "Times New Roman", "italic": true } }), &["tinos/Tinos-Italic.ttf"]),
        ("合计 Total", font("Calibri"), &["droid-sans-fallback/DroidSansFallbackFull.ttf", "carlito/Carlito-Regular.ttf"]),
        ("合计 Total", font("楷体"), &["droid-sans-fallback/DroidSansFallbackFull.ttf", "ma-shan-zheng/MaShanZheng-Regular.ttf"]),
        ("한국어", font("Calibri"), &["carlito/Carlito-Regular.ttf", "nanum-gothic/NanumGothic-Regular.ttf"]),
        // The PDF sets what the standard fonts lack in the first face that has it.
        ("Łódź", font("Arial"), &["carlito/Carlito-Regular.ttf", "arimo/Arimo-Variable.ttf"]),
    ]
}

#[test]
fn a_workbook_asks_for_the_files_its_text_needs_and_is_drawn_as_with_every_file() {
    for font in PACKAGE {
        assert!(add_font(&read(font.file)) > 0, "{}", font.file);
    }
    let every: Vec<_> = samples().into_iter().map(|(text, format, _)| drawn(&mut book(text, format))).collect();

    fonts_from_package();
    let mut plain = SheetDocument::create("Words.xlsx", 0, 0).unwrap();
    assert!(plain.fonts_wanted().is_empty(), "an empty workbook needs no file");
    drawn(&mut plain);

    let mut here: Vec<String> = Vec::new();
    for ((text, format, files), every) in samples().into_iter().zip(&every) {
        let mut doc = book(text, format.clone());
        assert!(!doc.check().iter().any(|found| found.code == "sheet.missing-glyph"), "{text}: a file on its way is not a missing font");
        let needed: Vec<&str> = files.iter().copied().filter(|file| !here.iter().any(|known| known == file)).collect();
        assert_eq!(doc.fonts_wanted(), needed, "{text} {format}: before it is painted");
        for file in needed {
            assert!(give_font(file, read(file)), "{file}");
            assert!(!give_font(file, read(file)), "{file} is here already");
            here.push(file.to_owned());
        }
        assert!(doc.fonts_wanted().is_empty(), "{text} {format}");
        assert!(drawn(&mut doc) == *every, "{text} {format}: as with every file");
        assert!(doc.fonts_wanted().is_empty(), "{text} {format}: painting it needs no other");
    }

    // A text typed later asks for its file, on whichever sheet it is.
    let mut doc = book("Quarterly plan", json!({ "font": { "fontFamily": "Calibri" } }));
    doc.fonts_wanted();
    doc.execute("sheet.insert", json!({})).unwrap();
    doc.execute("cell.set", json!({ "cell": "B2", "input": "Total" })).unwrap();
    doc.execute("format.fontName", json!({ "range": "B2", "fontFamily": "Courier New" })).unwrap();
    doc.font_families();
    assert_eq!(doc.fonts_wanted(), ["cousine/Cousine-Regular.ttf"]);

    // One that cannot be read is not asked for again: the built-in face draws its text.
    assert!(!give_font("cousine/Cousine-Regular.ttf", Vec::new()));
    assert!(doc.fonts_wanted().is_empty());
    let found = doc.check();
    assert!(found.iter().any(|found| found.code == "sheet.font-substituted"), "and the check says so: {found:?}");
}
