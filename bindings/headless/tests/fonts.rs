//! The fonts `kition-sheet` draws with are files the kit's lock lists, beside the executable or in the
//! machine's folder for all kits: the executable holds none of them but the small faces its engine
//! starts with (`assets/fonts/`).
//!
//! Case: `regressions/issue-shipped-font`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::Path;

#[test]
fn the_executable_holds_no_font_the_kit_brings() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_kition-sheet")).unwrap();
    let files = kition_resources::RepositoryFiles::of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    for path in files.paths() {
        let font = files.read(path).unwrap();
        // A stretch from its middle, where outlines are: no other file has the same.
        let part = &font[font.len() / 2..font.len() / 2 + 64];
        assert!(!program.windows(part.len()).any(|window| window == part), "{path} is compiled in");
    }
}
