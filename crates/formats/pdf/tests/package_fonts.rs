//! What the package's fonts are said to have before their files are read is what the PDF writer
//! finds in the files, so the font of a character is the same whichever file came first.
//!
//! Case: `regressions/issue-package-fonts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use kition_sheet_pdf::{PACKAGE, TrueType};

fn read(file: &str) -> Vec<u8> {
    let dir = std::env::var_os("KITION_RESOURCES_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../kition-resources")));
    std::fs::read(dir.join("fonts").join(file)).unwrap_or_else(|error| panic!("{file}, of the kition-resources checkout: {error}"))
}

#[test]
fn a_font_has_the_characters_it_is_said_to_have() {
    for font in PACKAGE {
        let file = TrueType::parse(read(font.file)).unwrap_or_else(|| panic!("{} has TrueType outlines", font.file));
        let other: Vec<char> = (' '..=char::MAX).filter(|c| font.covers(*c) != file.glyph(*c).is_some()).collect();
        assert!(other.is_empty(), "{}: {other:?}", font.file);
    }
}
