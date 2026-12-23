//! `file.export` as the kit answers it: a file that holds one sheet says which one (`sheet`), and a
//! `note` says that the sheet is empty while others hold data, so an export of the sheet the
//! workbook opens on is not taken for the workbook's.

use kition_sheet_engine::core::Value;
use kition_sheet_engine::model::{Sheet, Workbook};
use serde_json::{Value as Json, json};

use crate::{SheetDocument, agent, engine_error, ids};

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

impl SheetDocument {
    /// `file.export`: the engine's files and the renderer's picture. A tool's export of one sheet
    /// names it by `sheet`, the id the reads give, never by its position (`pages`, which a PDF of
    /// several sheets takes).
    pub(crate) fn export(&mut self, params: Json) -> Result<Json, String> {
        let format = text(&params, "format").unwrap_or_default().to_ascii_lowercase();
        let holds_one = matches!(format.as_str(), "csv" | "html" | "png");
        if holds_one && text(&params, "pages").is_some() && (self.by_agent() || agent::agents_only()) {
            return Err(format!(
                "file.export: `pages` names sheets by position, for a PDF of several: a .{format} file holds one sheet, named by its id in `sheet`, such as \"sheet:2\", as sheet_inspect (`workbook.sheets[].id`) lists it"
            ));
        }
        let mut answer = self.run_command("file.export", params.clone())?;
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
        Ok(answer)
    }
}
