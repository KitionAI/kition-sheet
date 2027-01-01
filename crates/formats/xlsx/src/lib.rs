//! Kition Sheet file formats: XLSX (transitional and strict) and CSV import/export, plus XLSB and ODS data import.
//!
//! Written from the public specification (ECMA-376 / ISO/IEC 29500). All entry
//! points work on byte slices (no file system access), so the crate builds for WebAssembly.
//!
//! Reading is lenient: unsupported or broken optional parts are skipped and reported in
//! [`ReadReport::warnings`]; only a missing/invalid package or workbook part is an error. Hostile
//! input is bounded: decompressed parts are capped at 512 MB (1 GB per package), cells outside
//! the format's grid are dropped and XML nesting is limited.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod array_formula;
mod cfb;
mod chart;
mod chartex;
mod controls;
mod converted;
mod csv;
mod dml;
mod docid;
mod drawing;
mod fmla;
mod grammar;
mod identities;
mod kept;
mod names;
mod normalize;
mod notes;
mod numbers;
mod ods;
mod over;
mod package;
mod pivot;
mod plain;
mod read;
mod rich;
mod richdata;
mod sheet_read;
mod sheet_write;
mod styles;
mod tables;
mod theme;
mod threaded;
mod write;
mod xls;
mod xlsb;
mod xml;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};

use kition_sheet_core::{CellRef, DateSystem, Value};
use kition_sheet_model::Workbook;

pub use controls::{control_mode, map_control_formulas, place_control};
pub use converted::{Conversion, Converted, Place, converted, may_convert};
pub use csv::{decode_text, read_csv, write_csv};
/// A stored office colour as its DrawingML colour element (`a:srgbClr`, `a:schemeClr`…).
pub use dml::color_xml as dml_color_xml;
pub use drawing::{DEFAULT_SHAPE_STYLE, ShapeText, ShapeTextPara, ShapeTextRun, TextPlace, shape_text};
pub use fmla::text_to_file as formula_file_text;
pub use kept::{KeptPlace, SheetChange, follow_cells, map_places, names_cells};
pub use names::Names;
pub use normalize::normalize_file_units;
pub use ods::read_ods;
pub use over::{keep_alike, unchanged, write_from, write_over};
pub use pivot::keeps_pivot;
pub use sheet_write::gridline_color;
pub use xls::read_xls;
pub use xlsb::read_xlsb;

/// Errors from reading or writing files.
#[derive(Debug, thiserror::Error)]
pub enum IoError {
    #[error("the file is not a valid zip package: {0}")]
    Zip(String),
    #[error("the file contains invalid XML: {0}")]
    Xml(String),
    #[error("the file is not a valid spreadsheet: {0}")]
    Format(String),
    #[error("the file is too large: {0}")]
    TooLarge(String),
}

/// What a lenient read skipped or repaired, and what it keeps without showing it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadReport {
    pub warnings: Vec<String>,
    /// Those of `warnings` nobody needs to act on: the file keeps what they tell of, or loses
    /// something that changes no cell and no page (custom views, phonetic guides, the last sort).
    pub notes: Vec<String>,
    /// The results that the file holds in the cells a formula fills beside its own, each with the name of its
    /// sheet: the workbook has them when it is calculated.
    pub spilled: Vec<(String, CellRef, Value)>,
    /// Each thing they tell of that the file may still have after a save ([`ReadReport::outcomes_in`]),
    /// with how often it was met.
    met: HashMap<Met, usize>,
    /// The number of the sheet that is being read; 0 for the workbook.
    pub(crate) sheet: u32,
}

/// One thing a file has and the workbook has not.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Met {
    /// How it is told ([`ReadReport::warnings`]).
    told: String,
    /// On which sheet it is.
    sheet: u32,
    /// Which of the sheet's it is, wherever it stands there, for a kind of which a sheet may have several.
    which: Option<(Several, String)>,
}

/// What a sheet may have several of that the workbook has not, each of which stays itself where its cells
/// move, although it is told of with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Several {
    ConditionalFormat,
    FilterCondition,
    Link,
    Sparklines,
    Extension,
}

impl Met {
    /// What it is known by in another file: which it is, or how it is told.
    fn known_by(&self) -> (u32, Option<(Several, &str)>, &str) {
        match &self.which {
            Some((of, which)) => (self.sheet, Some((*of, which)), ""),
            None => (self.sheet, None, without_sheet(&self.told)),
        }
    }
}

/// What became of the things that a warning tells of, in a file written over the one they were met in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<'a> {
    /// The warning.
    pub told: &'a String,
    /// How many of them the new file has no more.
    pub lost: usize,
    /// How many it still has.
    pub kept: usize,
}

/// A warning without the name of the sheet it begins with, which may be another one by the time.
fn without_sheet(warning: &str) -> &str {
    warning.strip_prefix("sheet \"").and_then(|rest| rest.rsplit_once('"')).map_or(warning, |(_, told)| told)
}

/// Most losses, and most notes, a report holds.
const MOST: usize = 1000;

impl ReadReport {
    pub(crate) fn warn(&mut self, msg: impl Into<String>) {
        self.lacks(msg.into(), None);
    }

    /// A warning of one of `several` things: `which` of the sheet's it is, as the file has it.
    pub(crate) fn skipped(&mut self, msg: impl Into<String>, several: Several, which: impl Into<String>) {
        self.lacks(msg.into(), Some((several, which.into())));
    }

    fn lacks(&mut self, m: String, which: Option<(Several, String)>) {
        *self.met.entry(Met { told: m.clone(), sheet: self.sheet, which }).or_default() += 1;
        // Counted apart from the notes, which never push a loss out.
        if self.warnings.len().saturating_sub(self.notes.len()) < MOST && !self.warnings.contains(&m) {
            self.warnings.push(m);
        }
    }

    pub(crate) fn note(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        if self.notes.len() < MOST && !self.warnings.contains(&m) {
            self.warnings.push(m.clone());
            self.notes.push(m);
        }
    }

    /// A note of something that a save keeps where it can.
    pub(crate) fn unshown(&mut self, msg: impl Into<String>) {
        self.keeps(msg.into(), None);
    }

    /// A note of one of `several` such things: `which` of the sheet's it is, as the file has it.
    pub(crate) fn unshown_of(&mut self, msg: impl Into<String>, several: Several, which: impl Into<String>) {
        self.keeps(msg.into(), Some((several, which.into())));
    }

    fn keeps(&mut self, m: String, which: Option<(Several, String)>) {
        *self.met.entry(Met { told: m.clone(), sheet: self.sheet, which }).or_default() += 1;
        self.note(m);
    }

    /// Those of `warnings` that tell of something lost that may be needed: it is not in the workbook,
    /// and a save may leave it out of the file.
    pub fn losses(&self) -> impl Iterator<Item = &String> {
        self.warnings.iter().filter(|warning| !self.notes.contains(warning))
    }

    /// What became of the things each of `warnings` tells of in a file written over the one this is of:
    /// `now` is the report of reading that file. Each thing is looked for by itself, so another one that
    /// is told alike does not stand for it. What a save does not lose is none of either.
    pub fn outcomes_in(&self, now: &ReadReport) -> Vec<Outcome<'_>> {
        // How often the new file has each, by how it is told there.
        let mut there: HashMap<_, BTreeMap<&str, usize>> = HashMap::new();
        for (one, times) in &now.met {
            *there.entry(one.known_by()).or_default().entry(without_sheet(&one.told)).or_default() += times;
        }
        let mut missing: Vec<(&Met, usize)> = self.met.iter().map(|(one, times)| (one, *times)).collect();
        missing.sort_unstable();
        // Of several that nothing tells apart but their cells, those where they were stand for themselves.
        for where_it_was in [true, false] {
            for (one, missing) in &mut missing {
                let Some(there) = there.get_mut(&one.known_by()) else { continue };
                for (_, times) in there.iter_mut().filter(|(told, _)| !where_it_was || **told == without_sheet(&one.told)) {
                    let found = (*times).min(*missing);
                    *times -= found;
                    *missing -= found;
                }
            }
        }
        let mut of: HashMap<&str, (usize, usize)> = HashMap::new();
        for (one, missing) in missing {
            let (lost, kept) = of.entry(&one.told).or_default();
            // What nothing tells apart is one thing, however often it was met.
            let times = if one.which.is_some() { self.met.get(one).copied().unwrap_or_default() } else { 1 };
            let missing = missing.min(times);
            *lost += missing;
            *kept += times - missing;
        }
        let outcome = |told| {
            let (lost, kept) = of.get(String::as_str(told)).copied().unwrap_or_default();
            Outcome { told, lost, kept }
        };
        self.warnings.iter().map(outcome).collect()
    }
}

/// Reads an `.xlsx` / `.xlsm` package.
pub fn read_xlsx(bytes: &[u8]) -> Result<(Workbook, ReadReport), IoError> {
    read_xlsx_named(bytes).map(|(wb, report, _)| (wb, report))
}

/// The same, and what the file calls its parts: with it the workbook is written over the file
/// ([`write_over`]).
pub fn read_xlsx_named(bytes: &[u8]) -> Result<(Workbook, ReadReport, Names), IoError> {
    read::read_xlsx(bytes)
}

/// Writes a workbook as an `.xlsx` package.
pub fn write_xlsx(wb: &Workbook) -> Result<Vec<u8>, IoError> {
    write::write_xlsx(wb)
}

/// Writes a workbook as a macro-enabled workbook (`.xlsm`), with the VBA project it keeps.
pub fn write_xlsm(wb: &Workbook) -> Result<Vec<u8>, IoError> {
    write::write_xlsm(wb)
}

/// Writes a workbook as an Excel template (`.xltx`).
pub fn write_xltx(wb: &Workbook) -> Result<Vec<u8>, IoError> {
    write::write_xltx(wb)
}

/// CSV import options.
#[derive(Clone, Debug, PartialEq)]
pub struct CsvOptions {
    /// Field separator; `0` auto-detects comma, semicolon or tab.
    pub delimiter: u8,
    pub quote: u8,
    pub date_system: DateSystem,
    /// Interpret fields like typed input (numbers, dates, booleans…); otherwise keep text.
    pub parse_values: bool,
}

impl Default for CsvOptions {
    fn default() -> Self {
        CsvOptions { delimiter: b',', quote: b'"', date_system: DateSystem::D1900, parse_values: true }
    }
}

/// A file format guessed from content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Xlsx,
    Xlsb,
    Ods,
    Csv,
    /// A password-protected (encrypted) workbook: a compound file with an `EncryptedPackage`.
    Encrypted,
    /// An Excel 97-2003 workbook: a compound file with a `Workbook` (or Excel 5/95 `Book`) stream.
    Xls,
    /// Another compound (CFB/OLE2) file: an Excel 97-2003 `.xls` or other legacy Office binary.
    LegacyBinary,
    Unknown,
}

/// A file's column width when it names none (no `defaultColWidth` or `baseColWidth`): 64 pixels,
/// 8.43 characters at 96 dpi. A new Kition Sheet sheet is 69 pixels instead, and
/// says so in the files it writes.
pub(crate) const FILE_DEFAULT_COL_PX: f32 = 64.0;
/// A file's row height when it names none and its styles give no font to size rows by: 20 pixels.
pub(crate) const FILE_DEFAULT_ROW_PX: f32 = 20.0;

/// Guesses the format from content: ODS mimetype, XLSB package content types, other ZIP packages as XLSX, text as CSV.
pub fn sniff(bytes: &[u8]) -> Format {
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") || bytes.starts_with(b"PK\x07\x08") {
        return if ods::has_mimetype(bytes) {
            Format::Ods
        } else if xlsb::is_xlsb(bytes) {
            Format::Xlsb
        } else {
            Format::Xlsx
        };
    }
    // CFB/OLE2 compound file: a password-protected workbook when it holds an encryption
    // stream, otherwise a legacy binary (.xls, .doc…).
    if bytes.starts_with(&cfb::SIGNATURE) {
        return if cfb::is_encrypted(bytes) {
            Format::Encrypted
        } else if xls::is_xls(bytes) {
            Format::Xls
        } else {
            Format::LegacyBinary
        };
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) || bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Format::Csv;
    }
    if bytes.is_empty() {
        return Format::Unknown;
    }
    let head = bytes.get(..bytes.len().min(4096)).unwrap_or(bytes);
    // Binary files (old .xls, images…) contain NULs and many control characters.
    let control = head.iter().filter(|&&b| b < 0x09 || (0x0E..0x20).contains(&b) || b == 0x7F).count();
    if head.contains(&0) || control * 20 > head.len() {
        return Format::Unknown;
    }
    Format::Csv
}
