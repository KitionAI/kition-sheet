//! `file.export` as the kit answers it: a file that holds one sheet says which one (`sheet`), and a
//! `note` says that the sheet is empty while others hold data, so an export of the sheet the
//! workbook opens on is not taken for the workbook's.

use std::cell::RefCell;
use std::collections::HashMap;

use kition_sheet_engine::cmd::print;
use kition_sheet_engine::core::{CellRef, MAX_COLS, RangeRef, Value};
use kition_sheet_engine::model::{Sheet, Workbook};
use serde_json::{Value as Json, json};

use crate::draw::Rect;
use crate::scheme::Palette;
use crate::{ICON_ROOM, SheetDocument, agent, check, engine_error, ids, shown_style, view};

/// The most sheets a note names.
const SHEETS_NAMED: usize = 5;

/// The sheet a picture shows: the one its cells name (`Notes!A1:B2`), else the one `sheet` or
/// `pages` names, else the active one.
pub(crate) fn picture_sheet(wb: &Workbook, params: &Json) -> Result<usize, String> {
    let chosen = kition_sheet_engine::cmd::file::one_sheet(wb, params).map_err(engine_error)?;
    let Some((name, _)) = text(params, "cells").and_then(|cells| cells.rsplit_once('!')) else { return Ok(chosen) };
    let name = name.trim_matches('\'').replace("''", "'");
    let named = wb.sheet_index(&name).ok_or_else(|| format!("the workbook has no sheet named `{name}`"))?;
    if text(params, "sheet").is_some() && named != chosen {
        return Err(format!(
            "file.export: `cells` are the sheet `{name}`'s and `sheet` names another: give the cells without a sheet, or no `sheet`"
        ));
    }
    Ok(named)
}

/// A text parameter that says something.
fn text<'a>(params: &'a Json, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Json::as_str).map(str::trim).filter(|text| !text.is_empty())
}

/// Whether a file of `format` made of `sheet` holds anything: its values, and as a PDF or a
/// picture its drawing objects.
fn holds_something(sheet: &Sheet, format: &str) -> bool {
    !sheet.spill_ranges.is_empty()
        || sheet.cells.iter().any(|(_, cell)| cell.formula.is_some() || !matches!(cell.value, Value::Empty))
        || matches!(format, "pdf" | "png") && !(sheet.charts.is_empty() && sheet.images.is_empty() && sheet.shapes.is_empty())
}

/// `name` (`sheet:2`), as a note names a sheet.
fn named(sheet: &Sheet) -> String {
    format!("`{}` ({})", sheet.name, ids::sheet_tool_id(sheet))
}

/// What an export of the one sheet at `index` says beside its file: the sheet, and a note when it
/// is empty and others are not.
fn said(wb: &Workbook, index: usize, format: &str) -> Option<(String, Option<String>)> {
    let sheet = wb.sheet(index)?;
    let id = ids::sheet_tool_id(sheet);
    if holds_something(sheet, format) {
        return Some((id, None));
    }
    let others: Vec<&Sheet> = (0..wb.sheets.len()).filter_map(|n| wb.sheet(n)).filter(|other| holds_something(other, format)).collect();
    let Some(first) = others.first() else { return Some((id, None)) };
    let mut names: Vec<String> = others.iter().take(SHEETS_NAMED).map(|other| named(other)).collect();
    if others.len() > SHEETS_NAMED {
        names.push(format!("{} more", others.len() - SHEETS_NAMED));
    }
    let note = format!(
        "{} is empty, and it is the sheet this file holds. The sheets that hold data: {}. Give `sheet` to export one of them, such as \"{}\".",
        named(sheet),
        names.join(", "),
        ids::sheet_tool_id(first)
    );
    Some((id, Some(note)))
}

/// The white margin round a picture, in pixels at scale 1.
pub(crate) const MARGIN: f64 = 20.0;

/// The cells a sheet prints: its print area, else all that is on it.
pub(crate) fn printed(sheet: &Sheet) -> RangeRef {
    print::print_range(sheet).unwrap_or(RangeRef::cell(CellRef::new(0, 0)))
}

/// The width and height in pixels of a picture of `range` at `scale`. One larger than 400 megapixels
/// is refused rather than allocated.
pub(crate) fn picture_size(sheet: &Sheet, range: RangeRef, scale: f64) -> Result<(u32, u32), String> {
    let (x0, y0, x1, y1) = SheetDocument::cell_rect(sheet, range);
    let [w, h] = [x1 - x0, y1 - y0].map(|side| ((side + 2.0 * MARGIN) * scale).ceil().max(1.0));
    if w * h > 400_000_000.0 {
        return Err("The sheet is too large to export as one picture; export a smaller range.".into());
    }
    Ok((w as u32, h as u32))
}

impl SheetDocument {
    /// The cells a picture of sheet `si` shows where it prints `printed`: a print area as it is, where
    /// text is cut at the edge; else those with the columns text runs on into, as the grid draws it.
    pub(crate) fn with_running_text(&self, wb: &Workbook, si: usize, sheet: &Sheet, printed: RangeRef) -> RangeRef {
        let mut range = printed;
        if sheet.print.print_area.is_some() {
            return range;
        }
        let empty = |c: CellRef| sheet.value_ref(c).is_none_or(Value::is_empty) && sheet.merge_at(c).is_none();
        let mut conditional = kition_sheet_engine::cf::CfCache::new();
        let palette = &Palette::LIGHT;
        // The same few columns in every row.
        let edges = RefCell::new(HashMap::new());
        let col_x = |col: u32| *edges.borrow_mut().entry(col).or_insert_with(|| Self::col_x(sheet, col));
        for cell in print::row_ends(sheet, range) {
            // A number stays in its cell.
            if matches!(sheet.value_ref(cell), Some(Value::Number(_)))
                || sheet.merge_at(cell).is_some()
                || view::row_h(sheet, cell.row) == 0.0
                || view::col_w(sheet, cell.col) == 0.0
            {
                continue;
            }
            let (style, look) = shown_style(wb, si, sheet, cell, &mut conditional);
            if look.as_ref().is_some_and(|look| look.hide_value) {
                continue;
            }
            let icon = if look.is_some_and(|look| look.icon.is_some()) { ICON_ROOM } else { 0.0 };
            let rect = Rect { x0: col_x(cell.col) + icon, y0: 0.0, x1: col_x(cell.col + 1), y1: 0.0 };
            let colours = (palette.auto_text(None), palette);
            let [from, to] = self.paint_text(None, wb, sheet, cell, &style, rect, 1.0, colours, (0, MAX_COLS - 1), &empty, &col_x);
            range.start.col = range.start.col.min(from);
            range.end.col = range.end.col.max(to);
        }
        range
    }

    /// `file.export`: the engine's files and the renderer's picture. A tool's export of one sheet
    /// names it by `sheet`, the id the reads give, never by its position (`pages`, which a PDF of
    /// several sheets takes).
    pub(crate) fn export(&mut self, params: Json) -> Result<Json, String> {
        let format = text(&params, "format").unwrap_or_default().to_ascii_lowercase();
        let holds_one = matches!(format.as_str(), "csv" | "html" | "png");
        if holds_one && text(&params, "pages").is_some() && (self.in_listed_form("file.export", &params) || agent::agents_only()) {
            return Err(format!(
                "file.export: `pages` names sheets by position, for a PDF of several: a .{format} file holds one sheet, named by its id in `sheet`, such as \"sheet:2\", as sheet_inspect (`workbook.sheets[].id`) lists it"
            ));
        }
        let (answer, converted) = kition_sheet_engine::io::converted(|| self.run_command("file.export", params.clone()));
        let mut answer = answer?;
        if holds_one || format == "pdf" && text(&params, "pages").is_none() {
            let wb = &self.doc_state()?.wb;
            let index = if format == "png" {
                picture_sheet(wb, &params)?
            } else {
                kition_sheet_engine::cmd::file::one_sheet(wb, &params).map_err(engine_error)?
            };
            if let Some((sheet, note)) = said(wb, index, &format) {
                answer["sheet"] = json!(sheet);
                if let Some(note) = note {
                    answer["note"] = json!(note);
                }
            }
        }
        // The whole workbook in an Excel file: what of it is not there.
        if matches!(format.as_str(), "xlsx" | "xltx") {
            let state = self.doc_state()?;
            let left_out = check::left_out(&state.wb, &state.read, &converted, &format);
            if let Some(note) = left_out.note() {
                answer["note"] = json!(note);
            }
            // The export dialog and the File menu write the file and show no note.
            if let Some(notice) = left_out.notice().filter(|_| !self.through_tools() && !agent::agents_only()) {
                self.notify(&notice);
            }
        }
        Ok(answer)
    }
}
