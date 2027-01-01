//! Opening and saving files: XLSX, XLSB and ODS data import, CSV/TSV, JSON (debug), HTML export.

use std::fmt::Write as _;

use kition_office_core::encryption::{self, EncryptionError};
use kition_sheet_calc::filter::{mark_filtered, unmark_shown};
use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_model::{Sheet, Workbook};
use kition_sheet_xlsx::Names;
pub use kition_sheet_xlsx::{Conversion, Converted, Outcome, Place, ReadReport, converted, keeps_pivot, may_convert};

use crate::{EngineError, Result};

/// File formats Kition Sheet reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Xlsx,
    /// Excel 97-2003 (read only).
    Xls,
    Xlsb,
    Ods,
    Csv,
    Tsv,
    Json,
    Html,
}

impl FileKind {
    pub fn from_path(path: &str) -> Option<FileKind> {
        let ext = std::path::Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "xlsx" | "xlsm" | "xltx" | "xltm" => FileKind::Xlsx,
            "xls" | "xlt" => FileKind::Xls,
            "xlsb" => FileKind::Xlsb,
            "ods" => FileKind::Ods,
            "csv" => FileKind::Csv,
            "tsv" | "tab" | "txt" => FileKind::Tsv,
            "json" | "scjson" => FileKind::Json,
            "html" | "htm" => FileKind::Html,
            _ => return None,
        })
    }
}

/// [`open_reported`] with its warnings alone.
pub fn open_bytes(name: &str, bytes: &[u8]) -> Result<(Workbook, Vec<String>)> {
    open_reported(name, bytes).map(|(wb, report)| (wb, report.warnings))
}

/// Parses a file's bytes into a workbook, with what the file held that the workbook does not.
/// `name` picks the format by extension when the bytes don't say.
pub fn open_reported(name: &str, bytes: &[u8]) -> Result<(Workbook, ReadReport)> {
    open_named(name, bytes).map(|(wb, report, _)| (wb, report))
}

/// The workbook file inside one that opens only with a password, which is `password`; `None` for a file
/// anybody opens.
pub fn unlocked(name: &str, bytes: &[u8], password: Option<&str>) -> Result<Option<Vec<u8>>> {
    if !is_encrypted(bytes) {
        return Ok(None);
    }
    encryption::decrypt(bytes, password).map(Some).map_err(|error| match error {
        EncryptionError::PasswordRequired => EngineError::PasswordRequired(name.into()),
        EncryptionError::WrongPassword => EngineError::WrongPassword(name.into()),
        damaged => EngineError::Other(format!("'{name}' is password-protected and can't be read: {damaged}.")),
    })
}

/// Whether the file opens only with a password (an Excel file encrypted as Office does it).
pub fn is_encrypted(bytes: &[u8]) -> bool {
    kition_sheet_xlsx::sniff(bytes) == kition_sheet_xlsx::Format::Encrypted
}

/// `bytes`, the workbook `d` as the file `name`, as that file holds them: encrypted when the workbook
/// opens only with a password. A file of a format that has no place for one is refused, as everybody
/// could read it.
pub fn locked(d: &crate::DocState, name: &str, bytes: Vec<u8>) -> Result<Vec<u8>> {
    let Some(password) = &d.password else { return Ok(bytes) };
    keeps_password(d, name)?;
    encryption::encrypt(&bytes, password.as_str()).map_err(|error| EngineError::Other(format!("'{name}' was not saved: {error}.")))
}

/// Refuses the file `name` of a workbook that opens only with a password when its format has no place for
/// one ([`locked`]).
pub fn keeps_password(d: &crate::DocState, name: &str) -> Result<()> {
    if d.password.is_none() || excel_format(name).is_some() {
        return Ok(());
    }
    let extension = std::path::Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    Err(EngineError::Other(format!(
        "This workbook opens only with its password, and a .{extension} file has no place for one. Save it as an Excel workbook (.xlsx)."
    )))
}

/// [`open_reported`], with what an Excel file calls its parts, for a save over it ([`crate::opened`]).
pub fn open_named(name: &str, bytes: &[u8]) -> Result<(Workbook, ReadReport, Option<Names>)> {
    let kind = FileKind::from_path(name);
    if bytes.is_empty() {
        return Err(EngineError::Other(format!("'{name}' is empty (0 bytes): there is no workbook in it.")));
    }
    // Kition Sheet's own file: the workbook its KDM content holds. A session opening it to edit
    // opens the content as its KDM state ([`crate::Session::open_ksheet`]), keeping its ids.
    if is_ksheet(name, bytes) {
        let wb = kdm_model::ksheet::decode(bytes).map_err(|e| EngineError::Other(format!("'{name}': {e}")))?;
        return Ok((wb, ReadReport::default(), None));
    }
    if let Some(what) = not_a_spreadsheet(bytes) {
        return Err(EngineError::Other(format!("'{name}' is {what}, not a spreadsheet.")));
    }
    let sniffed = kition_sheet_xlsx::sniff(bytes);
    if sniffed == kition_sheet_xlsx::Format::Encrypted {
        return Err(EngineError::PasswordRequired(name.into()));
    }
    if sniffed == kition_sheet_xlsx::Format::LegacyBinary {
        return Err(EngineError::Other(format!(
            "'{name}' is not a spreadsheet: it is an Office binary file without a workbook (a Word or PowerPoint 97-2003 file, say)."
        )));
    }
    if sniffed == kition_sheet_xlsx::Format::Xls {
        let (mut wb, mut report) = kition_sheet_xlsx::read_xls(bytes).map_err(|e| {
            EngineError::Other(format!(
                "'{name}' is an Excel 97-2003 (.xls) workbook that can't be read ({e}). Open it in a spreadsheet app that reads .xls and save it as .xlsx."
            ))
        })?;
        crate::cmd::fit_opened_rows(&mut wb);
        mark_filtered(&mut wb, std::mem::take(&mut report.spilled));
        return Ok((wb, report, None));
    }
    // Content wins over the extension: an ODS or XLSB package is imported as what it is,
    // whatever it is called; the extension only decides when the bytes don't say.
    let import = match sniffed {
        kition_sheet_xlsx::Format::Ods => Some(FileKind::Ods),
        kition_sheet_xlsx::Format::Xlsb => Some(FileKind::Xlsb),
        _ => kind.filter(|k| matches!(k, FileKind::Ods | FileKind::Xlsb)),
    };
    if let Some(import) = import {
        let read = if import == FileKind::Ods { kition_sheet_xlsx::read_ods } else { kition_sheet_xlsx::read_xlsb };
        let (mut wb, mut report) = read(bytes).map_err(|e| EngineError::Other(format!("We can't import '{name}': {e}")))?;
        mark_filtered(&mut wb, std::mem::take(&mut report.spilled));
        return Ok((wb, report, None));
    }
    if sniffed == kition_sheet_xlsx::Format::Xlsx || kind == Some(FileKind::Xlsx) {
        let (mut wb, mut report, names) =
            kition_sheet_xlsx::read_xlsx_named(bytes).map_err(|e| EngineError::Other(format!("'{name}' is damaged and can't be opened: {e}")))?;
        crate::cmd::fit_opened_rows(&mut wb);
        mark_filtered(&mut wb, std::mem::take(&mut report.spilled));
        return Ok((wb, report, Some(names)));
    }
    // Many systems export "Excel" files that are web pages or text named .xls: a page's first
    // table is imported as a pasted one is (text, merges, formatting).
    if kind == Some(FileKind::Xls) {
        let head = bytes.get(..65_536).unwrap_or(bytes);
        if head.windows(6).any(|tag| tag.eq_ignore_ascii_case(b"<table")) {
            let text = kition_sheet_xlsx::decode_text(bytes);
            let mut s = crate::Session::new();
            s.new_workbook();
            s.execute("edit.paste", serde_json::json!({ "html": text, "at": "A1" }))
                .map_err(|e| EngineError::Other(format!("We can't open '{name}': {e}")))?;
            let mut wb = s.doc()?.wb.as_ref().clone();
            rename_first_sheet(&mut wb, name);
            return Ok((wb, ReadReport::default(), None));
        }
    }
    match kind {
        Some(FileKind::Json) => {
            let mut wb: Workbook = serde_json::from_slice(bytes).map_err(|e| EngineError::Other(format!("not a Kition Sheet JSON workbook: {e}")))?;
            wb.styles.rebuild_index();
            if wb.sheets.is_empty() {
                wb = Workbook::new();
            }
            wb.sheets.iter_mut().for_each(|sheet| _ = unmark_shown(sheet));
            Ok((wb, ReadReport::default(), None))
        }
        Some(FileKind::Tsv) => {
            let opts = kition_sheet_xlsx::CsvOptions { delimiter: b'\t', ..Default::default() };
            let mut wb = kition_sheet_xlsx::read_csv(bytes, &opts).map_err(|e| EngineError::Other(e.to_string()))?;
            rename_first_sheet(&mut wb, name);
            Ok((wb, ReadReport::default(), None))
        }
        _ => {
            let opts = kition_sheet_xlsx::CsvOptions { delimiter: 0, ..Default::default() };
            let mut wb = kition_sheet_xlsx::read_csv(bytes, &opts).map_err(|e| EngineError::Other(e.to_string()))?;
            rename_first_sheet(&mut wb, name);
            Ok((wb, ReadReport::default(), None))
        }
    }
}

/// What a file is when its first bytes say it is something other than a spreadsheet (a picture,
/// a PDF, a Word or PowerPoint document).
fn not_a_spreadsheet(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF") {
        return Some("a PDF document");
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some("a PNG picture");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("a JPEG picture");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("a GIF picture");
    }
    if bytes.starts_with(b"PK\x03\x04") {
        let head = &bytes[..bytes.len().min(64 * 1024)];
        let has = |name: &[u8]| head.windows(name.len()).any(|w| w == name);
        if !has(b"xl/") && !has(b"content.xml") && !has(b"[Content_Types].xml") {
            return None;
        }
        if has(b"word/document.xml") && !has(b"xl/") {
            return Some("a Word document");
        }
        if has(b"ppt/presentation.xml") && !has(b"xl/") {
            return Some("a PowerPoint presentation");
        }
    }
    None
}

/// A CSV opens as a sheet named after the file.
fn rename_first_sheet(wb: &mut Workbook, path: &str) {
    let stem = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Sheet1");
    let clean: String = stem.chars().filter(|c| !matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']')).take(31).collect();
    let clean = clean.trim_matches('\'').to_string();
    if !clean.is_empty()
        && let Some(sh) = wb.sheet_mut(0)
    {
        sh.name = clean;
    }
}

/// A sheet as CSV (or tab-separated text) of what its cells show: dates,
/// percentages and thousands separators as displayed, quoted where they hold the separator.
fn displayed_csv(wb: &Workbook, sh: &Sheet, delim: char) -> Result<Vec<u8>> {
    let Some(r) = sh.used_range() else { return Ok(Vec::new()) };
    // Every cell takes a separator, the empty ones too.
    if r.count() > MAX_EMPTY_TEXT {
        return Err(too_large_for_text(sh));
    }
    let mut out = String::new();
    for row in r.start.row..=r.end.row {
        for col in r.start.col..=r.end.col {
            if col > r.start.col {
                out.push(delim);
            }
            let text = crate::display::cell_text(wb, sh, CellRef::new(row, col));
            if text.contains(delim) || text.contains('"') || text.contains('\n') || text.contains('\r') {
                out.push('"');
                out.push_str(&text.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(&text);
            }
        }
        out.push_str("\r\n");
    }
    Ok(out.into_bytes())
}

/// Most bytes a sheet's empty cells may take as CSV (the editor's engine has 4 GB in all).
const MAX_EMPTY_TEXT: u64 = 256 * 1024 * 1024;
/// Most bytes of a sheet as a web page.
const MAX_PAGE: usize = 512 * 1024 * 1024;

/// Why a sheet whose cells lie so far apart that the empty ones between them would take more than
/// there is memory for is not written as text (CSV, a web page).
fn too_large_for_text(sh: &Sheet) -> EngineError {
    let r = sh.used_range().unwrap_or_default();
    EngineError::Other(format!(
        "The sheet \"{}\" reaches from {} to {}: too large to write as text, where every empty cell between takes room too. Clear the cells far from the rest, or save it as .xlsx.",
        sh.name,
        r.start.a1(),
        r.end.a1()
    ))
}

/// Whether `path` names an Excel template (`.xltx`, `.xltm`).
pub fn is_template(path: &str) -> bool {
    std::path::Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("xltx") || e.eq_ignore_ascii_case("xltm"))
}

/// Whether `path` names a macro-enabled workbook (`.xlsm`): it is written with its VBA project.
pub fn is_macro_enabled(path: &str) -> bool {
    std::path::Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("xlsm"))
}

/// Whether [`open_bytes`] reads comments from the file `name` (`bytes`): Kition Sheet's own file,
/// an Excel workbook (`.xlsx` and its kin, `.xls`) and the JSON workbook. The others (CSV, TSV, a
/// page, and ODS and XLSB, imported for their data) give none. A plain-text file ([`plain_text`])
/// takes no comment at all; for the others the stored comments are the workbook's whatever such a
/// file says (data model 7.3, [`crate::Session::open_with_kdm_state_keeping`]).
pub fn reads_comments(name: &str, bytes: &[u8]) -> bool {
    if is_ksheet(name, bytes) {
        return true;
    }
    let kind = FileKind::from_path(name);
    let sniffed = kition_sheet_xlsx::sniff(bytes);
    if sniffed == kition_sheet_xlsx::Format::Xls {
        return true;
    }
    if matches!(sniffed, kition_sheet_xlsx::Format::Ods | kition_sheet_xlsx::Format::Xlsb) || matches!(kind, Some(FileKind::Ods | FileKind::Xlsb)) {
        return false;
    }
    sniffed == kition_sheet_xlsx::Format::Xlsx || matches!(kind, Some(FileKind::Xlsx | FileKind::Json))
}

/// The plain-text format the file `name` (`bytes`) is read as, `"CSV"` or `"TSV"`, when it is one:
/// such a file has no place for comments, so a workbook opened from it takes none (owner
/// 2026-12-18: the comment commands are refused, `comment.list` is empty). `None` for a file whose
/// bytes are a workbook package or Kition Sheet's own file, whatever it is called.
pub fn plain_text(name: &str, bytes: &[u8]) -> Option<&'static str> {
    if is_ksheet(name, bytes) || !matches!(kition_sheet_xlsx::sniff(bytes), kition_sheet_xlsx::Format::Csv | kition_sheet_xlsx::Format::Unknown) {
        return None;
    }
    match FileKind::from_path(name)? {
        FileKind::Csv => Some("CSV"),
        FileKind::Tsv => Some("TSV"),
        _ => None,
    }
}

/// Whether the file `name` with `bytes` is a `.ksheet` (by its extension or its first entry).
pub fn is_ksheet(name: &str, bytes: &[u8]) -> bool {
    std::path::Path::new(name).extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("ksheet"))
        || kdm_model::ksheet::is_ksheet(bytes)
}

/// Whether a file named `name` carries the workbook's pictures and kept parts itself (Excel's
/// formats, the default); a `.ksheet` names them, and a `.csv` or a web page has none.
pub fn carries_assets(name: Option<&str>) -> bool {
    let Some(name) = name else { return true };
    !is_ksheet(name, &[]) && matches!(FileKind::from_path(name), None | Some(FileKind::Xlsx | FileKind::Json))
}

/// The format of the Excel file `path` names by its extension (an `.xlsx` where that names none);
/// `None` for a file of another kind.
pub fn excel_format(path: &str) -> Option<&'static str> {
    if is_ksheet(path, &[]) || FileKind::from_path(path).is_some_and(|kind| kind != FileKind::Xlsx) {
        return None;
    }
    let extension = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or_default();
    Some(["xlsm", "xltx", "xltm"].into_iter().find(|format| extension.eq_ignore_ascii_case(format)).unwrap_or("xlsx"))
}

/// The open workbook `d` as the file `path` names by its extension: an Excel file over the one it
/// was read from ([`crate::opened`]), any other as a file of its own; with the ids its objects have
/// now ([`crate::file_ids`]).
pub fn file_bytes(d: &crate::DocState, path: &str) -> Result<Vec<u8>> {
    written(d, &d.opened, path)
}

/// The same for a copy, which goes elsewhere: what the workbook is saved over stays its own file,
/// also when a save of it is under way and the host says next that it reached the file.
pub fn copy_bytes(d: &crate::DocState, path: &str) -> Result<Vec<u8>> {
    written(d, &d.opened.clone(), path)
}

fn written(d: &crate::DocState, opened: &crate::opened::Opened, path: &str) -> Result<Vec<u8>> {
    use crate::file_ids::with_ids;
    match opened.write(d, path, Some(with_ids))? {
        Some(bytes) => Ok(bytes),
        None => save_bytes(&with_ids(&d.wb, d.kdm())?, path),
    }
}

/// Encodes a workbook in the format chosen by `path`'s extension, as a file of its own; an open
/// workbook is saved over the file it was read from ([`file_bytes`]).
pub fn save_bytes(wb: &Workbook, path: &str) -> Result<Vec<u8>> {
    let sheet = wb.active_sheet;
    if is_ksheet(path, &[]) {
        return Err(EngineError::Other("a .ksheet file is written from the workbook's KDM state (Session::ksheet_bytes)".into()));
    }
    match FileKind::from_path(path).unwrap_or(FileKind::Xlsx) {
        FileKind::Xlsx if is_template(path) => kition_sheet_xlsx::write_xltx(wb).map_err(|e| EngineError::Other(e.to_string())),
        FileKind::Xlsx if is_macro_enabled(path) => kition_sheet_xlsx::write_xlsm(wb).map_err(|e| EngineError::Other(e.to_string())),
        FileKind::Xlsx => kition_sheet_xlsx::write_xlsx(wb).map_err(|e| EngineError::Other(e.to_string())),
        FileKind::Xlsb => Err(EngineError::Other("XLSB is supported for data import only. Save as .xlsx or another supported export format.".into())),
        FileKind::Xls => Err(EngineError::Other(
            "Excel 97-2003 (.xls) workbooks are opened but not saved. Save as .xlsx or another supported export format.".into(),
        )),
        FileKind::Ods => Err(EngineError::Other("ODS is supported for data import only. Save as .xlsx or another supported export format.".into())),
        FileKind::Csv => wb.sheet(sheet).map(|sh| displayed_csv(wb, sh, ',')).unwrap_or_else(|| Ok(Vec::new())),
        FileKind::Tsv => wb.sheet(sheet).map(|sh| displayed_csv(wb, sh, '\t')).unwrap_or_else(|| Ok(Vec::new())),
        FileKind::Json => serde_json::to_vec_pretty(wb).map_err(|e| EngineError::Other(e.to_string())),
        FileKind::Html => Ok(to_html(wb, sheet)?.into_bytes()),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn html_cell_css(wb: &Workbook, sh: &Sheet, c: CellRef) -> String {
    let st = wb.styles.get(sh.style_id(c));
    let mut css = String::new();
    if st.font.bold {
        css.push_str("font-weight:bold;");
    }
    if st.font.italic {
        css.push_str("font-style:italic;");
    }
    if let Some(h) = st.font.color.hex(&wb.theme) {
        let _ = write!(css, "color:{h};");
    }
    if st.fill.pattern != kition_sheet_model::PatternType::None
        && let Some(h) = st.fill.fg.hex(&wb.theme)
    {
        let _ = write!(css, "background:{h};");
    }
    let v = sh.value(c);
    let align = match st.align.h {
        kition_sheet_model::HAlign::Center => "center",
        kition_sheet_model::HAlign::Right => "right",
        kition_sheet_model::HAlign::Left => "left",
        _ if v.is_number() => "right",
        _ => "left",
    };
    let _ = write!(css, "text-align:{align};");
    css
}

const CLIPBOARD_HTML_MAX_BYTES: usize = 4 * 1024 * 1024;
const CLIPBOARD_HTML_MAX_CELLS: u64 = 10_000;

/// An HTML fragment for the same range as `plain_text`, previously produced by
/// `display::range_text`. Large copies keep plain text only; never return a partial table.
pub(crate) fn range_html(wb: &Workbook, sheet: usize, r: RangeRef, plain_text: &str) -> Option<String> {
    let r = crate::display::clipboard_range(r);
    if r.count() > CLIPBOARD_HTML_MAX_CELLS || plain_text.len() > CLIPBOARD_HTML_MAX_BYTES {
        return None;
    }
    let sh = wb.sheet(sheet)?;
    let mut out = Bounded { text: String::new(), most: CLIPBOARD_HTML_MAX_BYTES };
    out.write_str("<table style=\"border-collapse:collapse;font-family:Calibri,Carlito,Arial,sans-serif;font-size:11pt\">").ok()?;
    for row in r.start.row..=r.end.row {
        if sh.is_row_hidden(row) {
            continue;
        }
        out.write_str("<tr>").ok()?;
        for col in r.start.col..=r.end.col {
            let c = CellRef::new(row, col);
            let span = if let Some(merged) = sh.merges.iter().find(|m| m.contains(c)).and_then(|m| m.intersection(&r)) {
                let first_row = (merged.start.row..=merged.end.row).find(|&row| !sh.is_row_hidden(row))?;
                if c != CellRef::new(first_row, merged.start.col) {
                    continue;
                }
                let rows = (first_row..=merged.end.row).filter(|&row| !sh.is_row_hidden(row)).count();
                format!(" rowspan=\"{rows}\" colspan=\"{}\"", merged.width())
            } else {
                String::new()
            };
            let css = html_cell_css(wb, sh, c);
            write!(out, "<td style=\"border:1px solid #d4d4d4;padding:2px 4px;white-space:pre-wrap;{css}\"{span}>").ok()?;
            // Use the visible selected cell, even when the merge's original anchor
            // is outside the range or hidden. This matches the plain-text copy.
            let text = crate::display::cell_text(wb, sh, c);
            let mut chars = text.chars().peekable();
            while let Some(ch) = chars.next() {
                match ch {
                    '&' => out.write_str("&amp;"),
                    '<' => out.write_str("&lt;"),
                    '>' => out.write_str("&gt;"),
                    '"' => out.write_str("&quot;"),
                    '\r' => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        out.write_str("<br>")
                    }
                    '\n' => out.write_str("<br>"),
                    _ => out.write_char(ch),
                }
                .ok()?;
            }
            out.write_str("</td>").ok()?;
        }
        out.write_str("</tr>").ok()?;
    }
    out.write_str("</table>").ok()?;
    Some(out.text)
}

/// Text of `most` bytes: what would make it longer is refused as it is written, before the memory
/// for it is asked for.
struct Bounded {
    text: String,
    most: usize,
}

impl std::fmt::Write for Bounded {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        if s.len() > self.most.saturating_sub(self.text.len()) {
            return Err(std::fmt::Error);
        }
        self.text.push_str(s);
        Ok(())
    }
}

/// The rows a web page has: those in view among the first 100,001.
fn page_rows(sh: &Sheet, r: RangeRef) -> impl Iterator<Item = u32> + '_ {
    (r.start.row..=r.end.row.min(r.start.row + 100_000)).filter(move |&row| !sh.is_row_hidden(row))
}

/// How many cells a web page has: those of its rows, a merged area being one.
fn page_cells(sh: &Sheet) -> u64 {
    let Some(r) = sh.used_range() else { return 0 };
    let rows: Vec<u32> = page_rows(sh, r).collect();
    let merged = sh.merges.iter().filter_map(|m| m.intersection(&r)).map(|m| {
        let height = rows.partition_point(|&row| row <= m.end.row) - rows.partition_point(|&row| row < m.start.row);
        (height as u64 * u64::from(m.width())).saturating_sub(1)
    });
    (rows.len() as u64 * u64::from(r.width())).saturating_sub(merged.sum())
}

/// A sheet as a standalone HTML table (Save as Web Page).
pub fn to_html(wb: &Workbook, sheet: usize) -> Result<String> {
    let Some(sh) = wb.sheet(sheet) else { return Ok(String::new()) };
    // Told before it is written, by what the emptiest cell takes.
    const EMPTY_CELL: &str = "<td style=\"text-align:left;\"></td>";
    let mut out = Bounded { text: String::new(), most: MAX_PAGE };
    if page_cells(sh).saturating_mul(EMPTY_CELL.len() as u64) > MAX_PAGE as u64 || write_page(&mut out, wb, sh).is_err() {
        return Err(too_large_for_text(sh));
    }
    Ok(out.text)
}

fn write_page(out: &mut Bounded, wb: &Workbook, sh: &Sheet) -> std::fmt::Result {
    write!(
        out,
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>table{{border-collapse:collapse;font-family:Calibri,Carlito,Arial,sans-serif;font-size:11pt}}td{{border:1px solid #d4d4d4;padding:2px 4px;white-space:nowrap}}</style></head><body><table>",
        esc(&sh.name)
    )?;
    if let Some(r) = sh.used_range() {
        for row in page_rows(sh, r) {
            out.write_str("<tr>")?;
            let mut col = r.start.col;
            while col <= r.end.col {
                let c = CellRef::new(row, col);
                let merged = sh.merges.iter().find(|m| m.contains(c));
                // Past the cell, or the whole width of the merged area.
                col = merged.map_or(col, |m| m.end.col) + 1;
                if merged.is_some_and(|m| m.start != c) {
                    continue;
                }
                let css = html_cell_css(wb, sh, c);
                let span = merged.map(|m| format!(" rowspan=\"{}\" colspan=\"{}\"", m.height(), m.width())).unwrap_or_default();
                write!(out, "<td style=\"{css}\"{span}>{}</td>", esc(&crate::display::cell_text(wb, sh, c)))?;
            }
            out.write_str("</tr>")?;
        }
    }
    out.write_str("</table></body></html>")
}

/// Reads a file from disk; commands read through [`crate::Session::read_path`], which a hosted
/// session answers through its host instead.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_file(path: &str) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    if meta.len() > 2 * 1024 * 1024 * 1024 {
        return Err(EngineError::Other("files larger than 2 GB aren't supported".into()));
    }
    std::fs::read(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn read_file(path: &str) -> Result<Vec<u8>> {
    Err(EngineError::Other(format!("{path}: no file system in the browser")))
}

/// Writes a file to disk; commands write through [`crate::Session::write_path`], which a hosted
/// session refuses.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_file(path: &str, bytes: &[u8]) -> Result<()> {
    // Write to a temporary file, then rename: a crash never leaves a half-written workbook.
    let tmp = format!("{path}.sctmp");
    std::fs::write(&tmp, bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    std::fs::rename(&tmp, path).map_err(|e| EngineError::Other(format!("{path}: {e}")))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn write_file(path: &str, _bytes: &[u8]) -> Result<()> {
    Err(EngineError::Other(format!("{path}: no file system in the browser")))
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk.first().copied().unwrap_or(0), chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.split_once(',').filter(|(h, _)| h.starts_with("data:")).map(|(_, b)| b).unwrap_or(s);
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        let v = B64.iter().position(|&x| x == c)? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Pixel size of a PNG or JPEG from its header.
pub fn image_size(data: &[u8]) -> Option<(u32, u32)> {
    if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        let w = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
        let h = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
        return Some((w, h));
    }
    if data.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < data.len() {
            if *data.get(i)? != 0xFF {
                i += 1;
                continue;
            }
            let marker = *data.get(i + 1)?;
            let len = u16::from_be_bytes([*data.get(i + 2)?, *data.get(i + 3)?]) as usize;
            if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                let h = u16::from_be_bytes([*data.get(i + 5)?, *data.get(i + 6)?]) as u32;
                let w = u16::from_be_bytes([*data.get(i + 7)?, *data.get(i + 8)?]) as u32;
                return Some((w, h));
            }
            i += 2 + len;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_stops_at_its_limit() {
        let mut wb = Workbook::new();
        let sheet = wb.sheet_mut(0).unwrap();
        for row in 0..100 {
            sheet.set_cell(CellRef::new(row, 0), kition_sheet_model::Cell::value(kition_sheet_core::Value::text("<b>&".repeat(20))));
        }
        let whole = to_html(&wb, 0).unwrap();
        for most in [0, 1000, whole.len() - 1] {
            let mut out = Bounded { text: String::new(), most };
            assert!(write_page(&mut out, &wb, wb.sheet(0).unwrap()).is_err() && out.text.len() <= most, "{most}");
        }
        let mut out = Bounded { text: String::new(), most: whole.len() };
        assert!(write_page(&mut out, &wb, wb.sheet(0).unwrap()).is_ok());
        assert_eq!(out.text, whole);
    }

    /// A minimal compound (CFB/OLE2) file — FAT in sector 0, directory in sector 1 — holding a
    /// root entry and the given stream names.
    fn cfb(streams: &[&str]) -> Vec<u8> {
        let mut b = vec![0u8; 512 * 3];
        let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
        put(0, &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
        put(30, &9u16.to_le_bytes());
        put(44, &1u32.to_le_bytes());
        put(48, &1u32.to_le_bytes());
        put(68, &0xFFFF_FFFEu32.to_le_bytes());
        for i in 1..109 {
            put(76 + i * 4, &0xFFFF_FFFFu32.to_le_bytes());
        }
        put(512, &0xFFFF_FFFDu32.to_le_bytes());
        put(516, &0xFFFF_FFFEu32.to_le_bytes());
        for (k, name) in std::iter::once("Root Entry").chain(streams.iter().copied()).enumerate() {
            let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            put(1024 + k * 128, &units);
            put(1024 + k * 128 + 64, &(units.len() as u16 + 2).to_le_bytes());
        }
        b
    }

    #[test]
    fn encrypted_workbook_is_reported_not_misread() {
        let err = open_bytes("secret.xlsx", &cfb(&["EncryptionInfo", "EncryptedPackage"])).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("password-protected"), "got: {msg}");
        assert!(!msg.contains("zip"), "must not surface the zip error: {msg}");
    }

    #[test]
    fn legacy_xls_is_not_called_encrypted() {
        let err = open_bytes("old.xls", &cfb(&["Workbook", "\u{5}SummaryInformation"])).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("97-2003") && msg.contains(".xlsx"), "got: {msg}");
        assert!(!msg.contains("password"), "got: {msg}");
    }
}
