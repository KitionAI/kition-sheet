//! Opening and saving files: XLSX, XLSB and ODS data import, CSV/TSV, JSON (debug), HTML export.

use std::fmt::Write as _;

use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_model::{Sheet, Workbook};
pub use kition_sheet_xlsx::{ReadReport, keeps_pivot};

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
    let kind = FileKind::from_path(name);
    if bytes.is_empty() {
        return Err(EngineError::Other(format!("'{name}' is empty (0 bytes): there is no workbook in it.")));
    }
    // Kition Sheet's own file: the workbook its KDM content holds. A session opening it to edit
    // opens the content as its KDM state ([`crate::Session::open_ksheet`]), keeping its ids.
    if is_ksheet(name, bytes) {
        let wb = kdm_model::ksheet::decode(bytes).map_err(|e| EngineError::Other(format!("'{name}': {e}")))?;
        return Ok((wb, ReadReport::default()));
    }
    if let Some(what) = not_a_spreadsheet(bytes) {
        return Err(EngineError::Other(format!("'{name}' is {what}, not a spreadsheet.")));
    }
    let sniffed = kition_sheet_xlsx::sniff(bytes);
    if sniffed == kition_sheet_xlsx::Format::Encrypted {
        return Err(EngineError::Other(format!(
            "'{name}' is password-protected. Kition Sheet can't open encrypted workbooks yet; remove the password in the app that set it and try again."
        )));
    }
    if sniffed == kition_sheet_xlsx::Format::LegacyBinary {
        return Err(EngineError::Other(format!(
            "'{name}' is not a spreadsheet: it is an Office binary file without a workbook (a Word or PowerPoint 97-2003 file, say)."
        )));
    }
    if sniffed == kition_sheet_xlsx::Format::Xls {
        let (mut wb, report) = kition_sheet_xlsx::read_xls(bytes).map_err(|e| {
            EngineError::Other(format!(
                "'{name}' is an Excel 97-2003 (.xls) workbook that can't be read ({e}). Open it in a spreadsheet app that reads .xls and save it as .xlsx."
            ))
        })?;
        crate::cmd::fit_opened_rows(&mut wb);
        return Ok((wb, report));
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
        let (wb, report) = read(bytes).map_err(|e| EngineError::Other(format!("We can't import '{name}': {e}")))?;
        return Ok((wb, report));
    }
    if sniffed == kition_sheet_xlsx::Format::Xlsx || kind == Some(FileKind::Xlsx) {
        let (mut wb, report) =
            kition_sheet_xlsx::read_xlsx(bytes).map_err(|e| EngineError::Other(format!("'{name}' is damaged and can't be opened: {e}")))?;
        crate::cmd::fit_opened_rows(&mut wb);
        return Ok((wb, report));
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
            return Ok((wb, ReadReport::default()));
        }
    }
    match kind {
        Some(FileKind::Json) => {
            let mut wb: Workbook = serde_json::from_slice(bytes).map_err(|e| EngineError::Other(format!("not a Kition Sheet JSON workbook: {e}")))?;
            wb.styles.rebuild_index();
            if wb.sheets.is_empty() {
                wb = Workbook::new();
            }
            Ok((wb, ReadReport::default()))
        }
        Some(FileKind::Tsv) => {
            let opts = kition_sheet_xlsx::CsvOptions { delimiter: b'\t', ..Default::default() };
            let mut wb = kition_sheet_xlsx::read_csv(bytes, &opts).map_err(|e| EngineError::Other(e.to_string()))?;
            rename_first_sheet(&mut wb, name);
            Ok((wb, ReadReport::default()))
        }
        _ => {
            let opts = kition_sheet_xlsx::CsvOptions { delimiter: 0, ..Default::default() };
            let mut wb = kition_sheet_xlsx::read_csv(bytes, &opts).map_err(|e| EngineError::Other(e.to_string()))?;
            rename_first_sheet(&mut wb, name);
            Ok((wb, ReadReport::default()))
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
    fits_in_text(sh, 1)?;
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

/// Most bytes a sheet's empty cells may take as text (the editor's engine has 4 GB in all).
const MAX_EMPTY_TEXT: u64 = 256 * 1024 * 1024;

/// Refuses to write as text (CSV, a web page) a sheet whose cells lie so far apart that the empty
/// ones between them, `cell` bytes each, would take more than there is memory for.
fn fits_in_text(sh: &Sheet, cell: u64) -> Result<()> {
    let Some(r) = sh.used_range() else { return Ok(()) };
    if r.count().saturating_mul(cell) <= MAX_EMPTY_TEXT {
        return Ok(());
    }
    Err(EngineError::Other(format!(
        "The sheet \"{}\" reaches from {} to {}: too large to write as text, where every empty cell between takes room too. Clear the cells far from the rest, or save it as .xlsx.",
        sh.name,
        r.start.a1(),
        r.end.a1()
    )))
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

/// Encodes a workbook in the format chosen by `path`'s extension.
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
        FileKind::Html => {
            wb.sheet(sheet).map_or(Ok(()), |sh| fits_in_text(sh, "<td></td>".len() as u64))?;
            Ok(to_html(wb, sheet).into_bytes())
        }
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
    let mut out = ClipboardHtml(String::new());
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
    Some(out.0)
}

/// Enforce the budget while escaping, before HTML expansion can allocate a large string.
struct ClipboardHtml(String);

impl std::fmt::Write for ClipboardHtml {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        if s.len() > CLIPBOARD_HTML_MAX_BYTES.saturating_sub(self.0.len()) {
            return Err(std::fmt::Error);
        }
        self.0.push_str(s);
        Ok(())
    }
}

/// A sheet as a standalone HTML table (Save as Web Page).
pub fn to_html(wb: &Workbook, sheet: usize) -> String {
    let Some(sh) = wb.sheet(sheet) else { return String::new() };
    let mut out = String::new();
    let _ = write!(
        out,
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>table{{border-collapse:collapse;font-family:Calibri,Carlito,Arial,sans-serif;font-size:11pt}}td{{border:1px solid #d4d4d4;padding:2px 4px;white-space:nowrap}}</style></head><body><table>",
        esc(&sh.name)
    );
    if let Some(r) = sh.used_range() {
        for row in r.start.row..=r.end.row.min(r.start.row + 100_000) {
            if sh.is_row_hidden(row) {
                continue;
            }
            out.push_str("<tr>");
            for col in r.start.col..=r.end.col {
                let c = CellRef::new(row, col);
                if sh.merges.iter().any(|m| m.contains(c) && m.start != c) {
                    continue;
                }
                let css = html_cell_css(wb, sh, c);
                let span = sh
                    .merges
                    .iter()
                    .find(|m| m.start == c)
                    .map(|m| format!(" rowspan=\"{}\" colspan=\"{}\"", m.height(), m.width()))
                    .unwrap_or_default();
                let _ = write!(out, "<td style=\"{css}\"{span}>{}</td>", esc(&crate::display::cell_text(wb, sh, c)));
            }
            out.push_str("</tr>");
        }
    }
    out.push_str("</table></body></html>");
    out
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
