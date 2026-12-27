//! The `.ksheet` file, Kition Sheet's own format (kit-data sheet.md Q1, Q8): the Kition document
//! file of KitModel M25 to M27, read and written by kition-sdk's `kition-container` for this
//! kit's format ([`SHEET`]). A ZIP of a stored `mimetype` (`application/vnd.kition.sheet+zip`)
//! first, `meta.json` ([`Meta`]) and `content.json` (the `kit.sheet` model's KDM content, its
//! state and nothing else: no formula results, no picture bytes, no history, no view state);
//! other entries with safe names are kept byte for byte ([`Container::extra`]). `kdm-model` writes
//! one itself, the results of a workbook in manual calculation.
//!
//! The reader refuses, opening nothing and never panicking, by name: `not-a-sheet` (no
//! `mimetype` first entry naming the sheet's media type, or a `meta.json` naming another format),
//! `damaged` (a missing part, an unsafe or duplicate entry name, encryption, ZIP64, a limit
//! broken) and `newer-version` (a newer `formatVersion`). This crate knows bytes only: what
//! `content.json` holds is `kdm-model`'s business.

pub use kition_container::{Container, ContainerError, FORMAT_VERSION, Format, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_META_RATIO, MAX_TOTAL_BYTES, Meta};

/// The `.ksheet` file's media type (its stored `mimetype` entry).
pub const MIME: &str = "application/vnd.kition.sheet+zip";
/// `meta.json`'s `format`.
pub const FORMAT: &str = "kition.sheet";

/// Kition Sheet's file format.
pub const SHEET: Format =
    Format { media_type: MIME, name: FORMAT, kit: "kit.sheet", product: "Kition Sheet", not_ours: "not-a-sheet", too_new: "newer-version" };

/// Whether `bytes` start like a `.ksheet` file (a ZIP whose first entry is the stored
/// `mimetype`), without unzipping.
pub fn is_container(bytes: &[u8]) -> bool {
    SHEET.is_container(bytes)
}

/// The parts of a `.ksheet` file.
pub fn read(bytes: &[u8]) -> Result<Container, ContainerError> {
    SHEET.read(bytes)
}

/// The bytes of a `.ksheet` file holding `container` (its `meta.json` naming this format).
pub fn write(container: &Container) -> Result<Vec<u8>, ContainerError> {
    SHEET.write(container)
}

#[cfg(test)]
mod tests;
