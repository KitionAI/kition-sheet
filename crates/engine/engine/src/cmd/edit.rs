//! Cell entry, selection, undo/redo, clipboard, clear, fill, find & replace.

pub(crate) use kition_sheet_calc::filter::wildcard;
use kition_sheet_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef, Value};
use kition_sheet_model::{Cell, Comment, Formula, StyleId};
use serde_json::{Value as Json, json};

use super::*;
use crate::selection::{current_region, jump};
use crate::{Clipboard, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "cell.set",
            "Enter Cell",
            [],
            None,
            "{cell?: \"B2\", name?: \"static single-cell defined name, instead of cell\", input: \"text, number or =formula\", sheet?, array?: bool, runs?: [{text, font}] (a text's rich text runs, as cell.get answers them), expand?: bool (an entry right under or right of a table makes it larger; default true, false for what Insert put in: a function, a symbol), widen?: bool (as typing does: a column of the default width widens so the date or number entered shows in full instead of #### or scientific notation; default false)}",
            has_doc,
            cell_set
        ),
        cmd!(
            "cell.formatText",
            "Format Characters",
            [],
            None,
            "{cell?: \"B2\", sheet?, start?: 0, end?: (characters, end exclusive; the whole text by default), bold?, italic?, strikethrough?: none|single, underline?: true|\"double\"|\"none\", verticalPosition?: baseline|superscript|subscript, fontSize?, fontFamily?, color?: {rgb?: hex, theme?: string, mods?: json, auto?: bool}, toggle?: bold|italic|underline|strikethrough|superscript|subscript} → {cell, start, end, runs}: formats part of a text cell's characters (rich text)",
            has_doc,
            cell_format_text
        ),
        cmd!(
            "range.setValues",
            "Set Values",
            [],
            None,
            "{range?: \"A1\", values: [[...]] (rows of numbers/strings/bools/null; strings starting with = are formulas; a rich text is {runs: [{text, font}]} as cell.get reads it; an array formula is {formula: \"=…\", array: \"C1:C3\"}, the cells it fills from its own, as cell.get reads it)}",
            has_doc,
            range_set_values
        ),
        cmd!(
            "range.fill",
            "Fill Range With Input",
            [],
            Some("Cmd+Enter"),
            "{range?, input}: enters the same input in every cell of the range (default: the selection); a formula is written for the range's first cell (for the active cell when the selection is filled, like Cmd+Enter) and its relative references move per cell",
            has_doc,
            range_fill
        ),
        cmd!(noundo "select.set", "Select", [], None, "{range: \"A1:B2,D4\" | cell, active?: \"A1\", sheet?}", has_doc, selection_set),
        cmd!(noundo "select.move", "Move Selection", [], None, "{dr, dc, extend?: bool, jump?: bool (Ctrl+arrow), page?: bool, to?: rowStart|sheetStart|lastCell (Home, Ctrl+Home, Ctrl+End: instead of dr and dc)}", has_doc, selection_move),
        cmd!(noundo "select.next", "Next Cell in Selection", [], None, "{forward?: true, byRow?: false} (Enter/Tab inside a selection)", has_doc, selection_next),
        cmd!(noundo "edit.selectAll", "Select All", ["Edit"], Some("Cmd+A"), "{} (current region first, then the whole sheet)", has_doc, select_all),
        cmd!(noundo "select.currentRegion", "Select Current Region", [], Some("Ctrl+Shift+8"), "{}", has_doc, select_region),
        cmd!(noundo "select.row", "Select Entire Row", [], Some("Shift+Space"), "{}", has_doc, select_row),
        cmd!(noundo "select.column", "Select Entire Column", [], Some("Ctrl+Space"), "{}", has_doc, select_col),
        cmd!(noundo "edit.goTo", "Go To…", ["Home", "Editing", "Find & Select"], Some("Ctrl+G"), "{reference: \"B5\" | \"Sheet2!A1:C3\" | name}", has_doc, go_to),
        cmd!(noundo "edit.goToSpecial", "Go To Special…", ["Home", "Editing", "Find & Select"], None, "{kind: blanks|constants|formulas|comments|lastCell|currentRegion|visible|conditionalFormats|dataValidation|errors|numbers|text}", has_doc, go_to_special),
        cmd!(noundo "edit.undo", "Undo", ["Edit"], Some("Cmd+Z"), r#"{steps?: 1, scope?: "person"|"agent"}"#, can_undo, undo),
        cmd!(noundo "edit.redo", "Redo", ["Edit"], Some("Cmd+Y"), r#"{steps?: 1, scope?: "person"|"agent"}"#, can_redo, redo),
        cmd!(noundo "edit.copy", "Copy", ["Home", "Clipboard"], Some("Cmd+C"), "{range?, html?: bool} → {range, text, html?} (html: a styled HTML table, only when requested and small enough)", has_doc, copy),
        cmd!(noundo "edit.cut", "Cut", ["Home", "Clipboard"], Some("Cmd+X"), "{range?, html?: bool} → {range, text, html?} (html: a styled HTML table, only when requested and small enough)", has_doc, cut),
        cmd!(
            "edit.paste",
            "Paste",
            ["Home", "Clipboard"],
            Some("Cmd+V"),
            "{at?: \"C3\", text?: \"tab-separated text from the system clipboard\", html?: \"the HTML beside it, whose first table (merged cells, line breaks in a cell, formatting, column widths) is pasted instead\"}",
            has_doc,
            paste
        ),
        cmd!(
            "edit.pasteSpecial",
            "Paste Special…",
            ["Home", "Clipboard"],
            Some("Ctrl+Cmd+V"),
            "{what: all|formulas|values|formats|comments|validation|allExceptBorders|columnWidths|formulasAndNumberFormats|valuesAndNumberFormats, operation?: none|add|subtract|multiply|divide, skipBlanks?, transpose?, link?}",
            has_clipboard,
            paste_special
        ),
        cmd!(noundo "edit.clearClipboard", "Cancel Copy", [], Some("Escape"), "{}", has_doc, clear_clipboard),
        cmd!("edit.clearAll", "Clear All", ["Home", "Editing", "Clear"], None, "{range?}", has_doc, |s, p| clear(s, p, "all")),
        cmd!("edit.clearFormats", "Clear Formats", ["Home", "Editing", "Clear"], None, "{range?}", has_doc, |s, p| clear(s, p, "formats")),
        cmd!("edit.clearContents", "Clear Contents", ["Home", "Editing", "Clear"], Some("Delete"), "{range?}", has_doc, |s, p| clear(
            s, p, "contents"
        )),
        cmd!("edit.clearHyperlinks", "Clear Hyperlinks", ["Home", "Editing", "Clear"], None, "{range?}", has_doc, |s, p| clear(s, p, "hyperlinks")),
        cmd!("edit.fillDown", "Fill Down", ["Home", "Editing", "Fill"], Some("Cmd+D"), "{range?}", has_doc, |s, p| fill_dir(s, p, 1, 0)),
        cmd!("edit.fillRight", "Fill Right", ["Home", "Editing", "Fill"], Some("Cmd+R"), "{range?}", has_doc, |s, p| fill_dir(s, p, 0, 1)),
        cmd!("edit.fillUp", "Fill Up", ["Home", "Editing", "Fill"], None, "{range?}", has_doc, |s, p| fill_dir(s, p, -1, 0)),
        cmd!("edit.fillLeft", "Fill Left", ["Home", "Editing", "Fill"], None, "{range?}", has_doc, |s, p| fill_dir(s, p, 0, -1)),
        cmd!(
            "edit.autoFill",
            "AutoFill",
            [],
            None,
            "{source: \"A1:A2\", target: \"A1:A10\", mode?: series|extend|copy|formats|values}: the fill-handle drag; extend also counts a single number on",
            has_doc,
            auto_fill
        ),
        cmd!(
            "edit.fillSeries",
            "Series…",
            ["Home", "Editing", "Fill"],
            None,
            "{range?, direction?: columns|rows, kind?: linear|growth|date|autofill, step?: 1, stop?, dateUnit?: day|weekday|month|year}",
            has_doc,
            fill_series
        ),
        cmd!("edit.smartFill", "Smart fill", ["Home", "Editing", "Fill"], None, "{range?}", has_doc, smart_fill),
        cmd!(noundo "edit.find", "Find…", ["Home", "Editing", "Find & Select"], None, "{text, matchCase?, wholeWord?, wholeCell?, lookIn?: formulas|values, byColumns?, all?: bool, within?: sheet|workbook, backward?: bool} → {count, current, cell, sheet, value}", has_doc, find),
        cmd!(
            "edit.replace",
            "Replace…",
            ["Home", "Editing", "Find & Select"],
            None,
            "{text, replacement, matchCase?, wholeWord?, wholeCell?, lookIn?: formulas|values, byColumns?: bool, all?: bool, within?: sheet|workbook} → {replaced, count, current}",
            has_doc,
            replace
        ),
        cmd!(noundo "edit.findOptions", "Find Options…", ["Home", "Editing", "Find & Select"], None, "{within?: sheet|workbook, lookIn?: formulas|values, byColumns?: bool, wholeCell?: bool} → the options Find and Replace use when a call leaves them out", has_doc, find_options),
        cmd!(
            "edit.formatPainter",
            "Format Painter",
            ["Home", "Clipboard"],
            None,
            "{sticky?: bool, apply?: \"C3:D4\", cancel?: bool} → {active, sticky}: picks up the selection's formats (sticky: until cancelled, as a double-click on the button does); called again without `sticky` it puts them down, as a second click on the button does; {apply} paints them on a range (whole rows or columns too) on the active sheet; {cancel} puts them down",
            has_doc,
            format_painter
        ),
        cmd!(noundo "edit.beginEdit", "Edit Cell", [], Some("F2"), "{}", has_doc, begin_edit),
        cmd!(
            "edit.moveCells",
            "Move Cells",
            [],
            None,
            "{from?: \"B2:C4\" (default: the selection; whole rows \"3:4\" or columns \"C:D\" move as rows or columns), to: \"E5\" (the block's new top-left cell; a row or a column for whole lines), copy?: bool (a copy, as a drag with Cmd/Ctrl held), insert?: \"down\"|\"right\" (the cells at `to` make room, as a drag with Shift held: down moves them down, right moves them right; whole rows and columns always make room as rows or columns)} → {range}: a drag of the selection's border: the cells move with their values, formulas, formats, merged areas, notes, links, conditional formats, validation and tables, and formulas anywhere that refer to them follow",
            has_doc,
            move_cells
        ),
    ]
}

// ---------------------------------------------------------------- entry

/// What typing `input` into a cell produces (constant or formula, plus an automatic number
/// format). Inherits the destination's cell, row or column style, including its number
/// format, before parsing. Errors when the formula can't be parsed.
pub fn input_to_cell(input: &str, sheet: usize, at: CellRef, wb: &mut kition_sheet_model::Workbook) -> Result<Option<Cell>> {
    let mut style = wb.sheet(sheet).map(|sh| sh.style_id(at)).unwrap_or_default();
    // A checkbox cell takes TRUE or FALSE in any case (Find and Replace, an agent, a paste) and
    // stays a checkbox; anything else replaces the checkbox.
    if wb.styles.get(style).checkbox {
        for (word, b) in [("true", true), ("false", false)] {
            if input.trim().eq_ignore_ascii_case(word) {
                return Ok(Some(Cell { value: Value::Bool(b), formula: None, style, rich: None }));
            }
        }
        style = wb.styles.with_checkbox(style, false);
    }
    if input.is_empty() {
        let c = Cell { value: Value::Empty, formula: None, style, rich: None };
        return Ok(if c.is_blank() { None } else { Some(c) });
    }
    let fmt_is_text = wb.styles.get(style).num_fmt.as_str() == "@";
    if fmt_is_text {
        return Ok(Some(Cell { value: Value::text(input), formula: None, style, rich: None }));
    }
    let is_formula = input.starts_with('=')
        || (input.len() > 1
            && (input.starts_with('+') || input.starts_with('-'))
            && kition_sheet_core::parse::parse_number_text(input).is_none()
            && input.chars().nth(1).is_some_and(|c| c.is_ascii_alphabetic() || c == '('));
    if is_formula {
        let body = input.strip_prefix('=').unwrap_or(input);
        // Missing parentheses are closed for you.
        let mut text = body.to_string();
        let mut parsed = kition_sheet_formula::parse(&text);
        // When closing parentheses does not help, the reason is the formula's own (`=1+`: its end),
        // not that of the last parenthesis tried.
        let mut reason = None;
        for _ in 0..8 {
            if parsed.is_ok() {
                break;
            }
            if reason.is_none() {
                reason = parsed.as_ref().err().map(ToString::to_string);
            }
            text.push(')');
            parsed = kition_sheet_formula::parse(&text);
        }
        let refused = |reason: String| EngineError::Other(format!("There's a problem with this formula: {reason}"));
        let expr = parsed.map_err(|e| refused(reason.unwrap_or_else(|| e.to_string())))?;
        // Excel cannot open a workbook that holds a wrong argument count.
        if let Some(reason) = kition_sheet_calc::argument_error(&expr) {
            return Err(refused(reason));
        }
        let expr = wb.name_call_case(expr);
        let mut cell = Cell::formula(Formula::from_expr(expr));
        cell.style = style;
        // Formulas whose result is a date/time get a format from functions like TODAY().
        if wb.styles.get(style).num_fmt.as_str() == "General" {
            let f = cell.formula.as_ref().map(|f| f.text.to_ascii_uppercase()).unwrap_or_default();
            let auto = if f.starts_with("TODAY(")
                || f.starts_with("DATE(")
                || f.starts_with("EDATE(")
                || f.starts_with("EOMONTH(")
                || f.starts_with("WORKDAY(")
            {
                Some("m/d/yyyy")
            } else if f.starts_with("NOW(") {
                Some("m/d/yyyy h:mm")
            } else if f.starts_with("TIME(") {
                Some("h:mm AM/PM")
            } else {
                None
            };
            if let Some(code) = auto {
                cell.style = wb.styles.derive(style, |s| s.num_fmt = kition_sheet_model::NumFmt::new(code));
            }
        }
        return Ok(Some(cell));
    }
    let parsed = kition_sheet_core::parse::parse_input(input, wb.date_system);
    if let Some(code) = parsed.format {
        let cur = wb.styles.get(style).num_fmt.as_str().to_string();
        if cur == "General" {
            style = wb.styles.derive(style, |s| s.num_fmt = kition_sheet_model::NumFmt::new(code));
        }
    }
    // Wrap text automatically when the input has line breaks (Alt+Enter).
    if input.contains('\n') && !wb.styles.get(style).align.wrap {
        style = wb.styles.derive(style, |s| s.align.wrap = true);
    }
    Ok(Some(Cell { value: parsed.value, formula: None, style, rich: None }))
}

/// [`input_to_cell`], and a formula it refuses as the text it is, in the cell's own style: for what
/// is entered in many cells at once.
pub(crate) fn input_or_text(input: &str, sheet: usize, at: CellRef, wb: &mut kition_sheet_model::Workbook) -> Option<Cell> {
    input_to_cell(input, sheet, at, wb).unwrap_or_else(|_| {
        let mut style = wb.sheet(sheet).map(|sheet| sheet.style_id(at)).unwrap_or_default();
        if wb.styles.get(style).checkbox {
            style = wb.styles.with_checkbox(style, false);
        }
        Some(Cell { value: Value::text(input), formula: None, style, rich: None })
    })
}

/// `new` (what an edit of a cell's text makes) with the runs of the rich text cell it replaces
/// (`old`): the characters the edit keeps keep their run, and typed ones take the run at the caret
/// ([`RichText::retext`](kition_sheet_model::RichText::retext)).
/// Refuses a change to a locked cell on a protected sheet.
fn check_unlocked(s: &Session, sheet: usize, at: CellRef) -> Result<()> {
    let d = s.doc()?;
    match d.wb.sheet(sheet) {
        Some(sh) if super::is_locked(&d.wb, sh, at) => Err(EngineError::Other(super::PROTECTED.into())),
        _ => Ok(()),
    }
}

/// A new text cell with the runs an editor gave for it (ignored unless they spell its text).
fn with_runs(new: Option<Cell>, runs: &[kition_sheet_model::TextRun]) -> Option<Cell> {
    let mut new = new?;
    if let (None, Value::Text(text)) = (&new.formula, &new.value) {
        new.rich = kition_sheet_model::RichText::new(runs.iter().cloned()).filter(|r| r.spells(text)).map(std::sync::Arc::new);
    }
    Some(new)
}

/// Formats characters of a text cell: `cell.formatText` (see [`crate::text_format`]).
fn cell_format_text(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let at = match cell_param(p, "cell") {
        Some(c) => c,
        None => s.doc()?.selection.active,
    };
    check_unlocked(s, sheet, at)?;
    let (text, runs, base) = {
        let d = s.doc()?;
        let sh = d.wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
        let cell = sh.cells.get(at).filter(|c| c.formula.is_none());
        let Some((Value::Text(text), cell)) = cell.map(|c| (&c.value, c)) else {
            return Err(EngineError::Other("Only the characters of a text cell can be formatted.".into()));
        };
        (text.to_string(), cell.runs().cloned(), d.wb.styles.get(cell.style).font.clone())
    };
    let len = text.chars().count();
    let index = |key: &str, default: usize| p.get(key).and_then(Json::as_u64).map_or(default, |v| usize::try_from(v).unwrap_or(usize::MAX).min(len));
    let (start, end) = (index("start", 0), index("end", len));
    if start >= end {
        return Err(bad("cell.formatText", "no characters are selected (`start` must be before `end`)"));
    }
    let new = crate::text_format::format_runs(runs.as_ref(), &text, &base, start, end, p)?;
    edit(s, |cx| {
        if let Some(cell) = cx.sheet_mut(sheet)?.cells.get_mut(at) {
            cell.rich = new.clone().map(std::sync::Arc::new);
        }
        cx.touch(sheet, at);
        Ok(Json::Null)
    })?;
    Ok(json!({"cell": at.a1(), "start": start, "end": end, "runs": new.map(|r| r.runs)}))
}

pub(crate) fn keep_runs(old: Option<&Cell>, new: Option<Cell>) -> Option<Cell> {
    let mut new = new?;
    if let (Some(rich), None, Value::Text(text)) = (old.and_then(Cell::runs), &new.formula, &new.value) {
        new.rich = rich.retext(text).map(std::sync::Arc::new);
    }
    Some(new)
}

fn cell_set(s: &mut Session, p: &Json) -> Result<Json> {
    let context = target_sheet(s, p)?;
    let array = bool_param(p, "array").unwrap_or(false);
    let (sheet, at) = if let Some(name) = str_param(p, "name") {
        if p.get("cell").is_some() || array {
            return Err(bad("cell.set", "`name` cannot be combined with `cell` or array entry"));
        }
        let resolved = super::formulas::named_cell(&s.doc()?.wb, context, name)?;
        (resolved.sheet, resolved.at)
    } else {
        let at = if array { s.doc()?.selection.current().start } else { cell_param(p, "cell").unwrap_or(s.doc()?.selection.active) };
        (context, at)
    };
    let input =
        str_param(p, "input").or_else(|| str_param(p, "value")).map(str::to_string).or_else(|| p.get("value").map(json_to_input)).unwrap_or_default();
    let runs = match p.get("runs") {
        None | Some(Json::Null) => None,
        Some(v) => Some(serde_json::from_value::<Vec<kition_sheet_model::TextRun>>(v.clone()).map_err(|e| bad("cell.set", format!("`runs`: {e}")))?),
    };
    if array {
        let range = s.doc()?.selection.current();
        if range.count() > 1_000_000 {
            return Err(bad("cell.set", "array entry exceeds 1000000 cells"));
        }
        for destination in range.iter() {
            check_unlocked(s, sheet, destination)?;
        }
    } else {
        check_unlocked(s, sheet, at)?;
    }
    s.expand_tables = bool_param(p, "expand").unwrap_or(true);
    let widen = bool_param(p, "widen").unwrap_or(false) && !array;
    edit(s, |cx| {
        if array {
            // Legacy Ctrl+Shift+Enter array formula over the selection.
            let range = cx.sel.current();
            let mut cell = input_to_cell(&input, sheet, range.start, &mut cx.wb)?.unwrap_or_default();
            if let Some(f) = cell.formula.as_mut() {
                std::sync::Arc::make_mut(f).array = Some(range);
            }
            let sh = cx.sheet_mut(sheet)?;
            // The array takes the whole range: other cells in it lose their contents.
            for c in range.iter().skip(1).take(1_000_000) {
                if let Some(old) = sh.cells.get(c).filter(|x| !x.value.is_empty() || x.formula.is_some()) {
                    let style = old.style;
                    sh.set_cell(c, Cell { style, ..Cell::default() });
                }
            }
            sh.set_cell(range.start, cell);
            cx.touch(sheet, range.start);
            return Ok(Json::Null);
        }
        let cell = input_to_cell(&input, sheet, at, &mut cx.wb)?;
        let sh = cx.sheet_mut(sheet)?;
        let cell = match &runs {
            Some(runs) => with_runs(cell, runs),
            None => keep_runs(sh.cells.get(at), cell),
        };
        match cell {
            Some(c) => sh.set_cell(at, c),
            None => {
                sh.remove_cell(at);
            }
        }
        cx.touch(sheet, at);
        // Typed, a date or a number too wide for its column widens the column in the same step.
        if widen && let Some(width) = cx.wb.sheet(sheet).and_then(|sh| entry_width(&cx.wb, sh, at)) {
            cx.sheet_mut(sheet)?.cols.entry(at.col).or_default().size = Some(width);
        }
        Ok(Json::Null)
    })?;
    let v = s.doc()?.wb.sheet(sheet).map(|sh| sh.value(at)).unwrap_or_default();
    Ok(json!({"cell": at.a1(), "value": v.display()}))
}

/// The width (pixels) a column of the default width takes so the number just entered at `at`
/// shows in full, as typing a date does and the whole part of a General number of
/// up to 11 digits does; `None` when it already fits, when the cell holds text or a formula, when
/// the column's width was set (by a person or the file), or when the cell is merged, turned,
/// wrapped or shrunk to fit. Measured as the grid draws a number: the text and the cell's padding.
fn entry_width(wb: &kition_sheet_model::Workbook, sheet: &kition_sheet_model::Sheet, at: CellRef) -> Option<f32> {
    let cell = sheet.cell(at)?;
    if cell.formula.is_some() || sheet.show_formulas {
        return None;
    }
    let Value::Number(n) = cell.value else { return None };
    if sheet.cols.get(&at.col).is_some_and(|line| line.size.is_some() || line.hidden) || sheet.merge_at(at).is_some_and(|m| !m.is_single()) {
        return None;
    }
    let style = wb.styles.get(sheet.style_id(at));
    if style.align.rotation != 0 || style.align.wrap || style.align.shrink {
        return None;
    }
    let text = if style.num_fmt.as_str() == "General" {
        // General shows fewer decimals in a narrow column; only the whole part widens it, and
        // more than 11 digits stay in scientific notation at the column's width.
        if !n.is_finite() || n.abs() >= 1e11 {
            return None;
        }
        kition_sheet_numfmt::format_general_fit(n.trunc(), 11)?
    } else {
        crate::display::format(&cell.value, style.num_fmt.as_str(), wb).text
    };
    // The grid's padding (2.5 px a side) and a pixel, and a little room for the face drawn.
    let needed = (crate::metrics::text_width(&text, &style.font) + f32::from(style.align.indent) * 9.0 + 9.0).ceil();
    (needed > sheet.col_width(at.col)).then_some(needed.min(1785.0))
}

pub(crate) fn json_to_input(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::Bool(b) => {
            if *b {
                "TRUE".into()
            } else {
                "FALSE".into()
            }
        }
        Json::Number(n) => n.to_string(),
        Json::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn value_row(row: &Json) -> &[Json] {
    row.as_array().map_or_else(|| std::slice::from_ref(row), Vec::as_slice)
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// A General cell would lose the spelling of these identifiers. An explicit exponent
/// sign or decimal point still requests scientific notation. Each value is told by itself:
/// what a string becomes does not depend on the values written beside it.
pub(super) fn looks_like_code(text: &str) -> bool {
    let s = text.trim();
    if let Some((left, right)) = s.split_once(['E', 'e']) {
        return digits(left) && digits(right);
    }
    (s.len() > 15 || (s.len() > 1 && s.starts_with('0'))) && digits(s)
}

fn range_set_values(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let ranges = target_ranges(s, p)?;
    let given = str_param(p, "range").or_else(|| str_param(p, "cell")).is_some();
    if given && ranges.len() > 1 {
        return Err(bad("range.setValues", "`values` are for one range: name it alone, and call again for another"));
    }
    let range = ranges.first().copied().unwrap_or_default();
    let start = range.start;
    let Some(rows) = p.get("values").and_then(Json::as_array) else { return Err(bad("range.setValues", "missing `values` (array of rows)")) };
    if rows.len() > MAX_ROWS as usize {
        return Err(bad("range.setValues", "too many rows"));
    }
    // The values take the cells from the first on. A range of several cells named is the most they may
    // take, and none is left out at the edge of the sheet.
    let (height, width) = (rows.len(), rows.iter().map(|row| value_row(row).len()).max().unwrap_or(0));
    let named = given && !range.is_single();
    if named && (height > range.height() as usize || width > range.width() as usize) {
        return Err(bad(
            "range.setValues",
            format!(
                "`values` are {height} rows of up to {width} cells, more than {} has: name a range of their size, or its first cell alone",
                range.a1()
            ),
        ));
    }
    if height > 0 && width > 0 && start.offset(height as i64 - 1, width as i64 - 1).is_none() {
        return Err(bad("range.setValues", format!("{height} rows of up to {width} values do not fit on the sheet from {}", start.a1())));
    }
    let mut count = 0;
    edit(s, |cx| {
        for (ri, row) in rows.iter().enumerate() {
            for (ci, v) in value_row(row).iter().enumerate() {
                let Some(at) = start.offset(ri as i64, ci as i64) else { continue };
                let input = json_to_input(v);
                let cell = match v {
                    Json::Number(n) => Some(Cell {
                        value: Value::number(n.as_f64().unwrap_or(0.0)),
                        formula: None,
                        style: cx.wb.sheet(sheet).map(|sh| sh.style_id(at)).unwrap_or_default(),

                        rich: None,
                    }),
                    Json::Bool(b) => Some(Cell {
                        value: Value::Bool(*b),
                        formula: None,
                        style: cx.wb.sheet(sheet).map(|sh| sh.style_id(at)).unwrap_or_default(),
                        rich: None,
                    }),
                    Json::Object(o) => {
                        let style = cx.wb.sheet(sheet).map(|sh| sh.style_id(at)).unwrap_or_default();
                        match value_object(o, at)? {
                            Entry::Rich(runs) => {
                                let text: String = runs.iter().map(|r| r.text.as_str()).collect();
                                let plain = Cell { value: Value::Text(text.into()), formula: None, style, rich: None };
                                with_runs(Some(plain), &runs)
                            }
                            Entry::Array(formula, range) => {
                                let mut cell = input_to_cell(&formula, sheet, at, &mut cx.wb)?.unwrap_or_default();
                                if let Some(f) = cell.formula.as_mut() {
                                    std::sync::Arc::make_mut(f).array = Some(range);
                                }
                                let sh = cx.sheet_mut(sheet)?;
                                // The array takes its whole range: the other cells lose their contents.
                                let mut cleared = Vec::new();
                                for c in range.iter().skip(1).take(1_000_000) {
                                    if let Some(old) = sh.cells.get(c).filter(|x| !x.value.is_empty() || x.formula.is_some()) {
                                        let style = old.style;
                                        sh.set_cell(c, Cell { style, ..Cell::default() });
                                        cleared.push(c);
                                    }
                                }
                                for c in cleared {
                                    cx.touch(sheet, c);
                                }
                                Some(cell)
                            }
                        }
                    }
                    Json::String(text) if looks_like_code(text) => {
                        let style = cx.wb.sheet(sheet).map(|sh| sh.style_id(at)).unwrap_or_default();
                        let format = cx.wb.styles.get(style);
                        if !format.checkbox && format.num_fmt.as_str() == "General" {
                            Some(Cell { value: Value::text(text.as_str()), formula: None, style, rich: None })
                        } else {
                            input_to_cell(text, sheet, at, &mut cx.wb)?
                        }
                    }
                    _ => input_to_cell(&input, sheet, at, &mut cx.wb)?,
                };
                let sh = cx.sheet_mut(sheet)?;
                match cell {
                    Some(c) => sh.set_cell(at, c),
                    None => {
                        sh.remove_cell(at);
                    }
                }
                cx.touch(sheet, at);
                count += 1;
            }
        }
        Ok(())
    })?;
    Ok(json!({"cells": count}))
}

/// What a value object of `range.setValues` writes: a rich text, or an array formula.
enum Entry {
    Rich(Vec<kition_sheet_model::TextRun>),
    Array(String, RangeRef),
}

/// A value object of `range.setValues` at `at`: `{runs}` (a rich text, as `cell.get` reads it) or
/// `{formula, array}` (an array formula over the cells `array` names, starting at its own). A
/// plain formula is the string `=…`, never an object.
fn value_object(o: &serde_json::Map<String, Json>, at: CellRef) -> Result<Entry> {
    const FORMS: &str = "a value is a number, a string (`=` starts a formula), true, false, null, {runs: [{text, font}]} for a rich text, or {formula: \"=…\", array: \"C1:C3\"} for an array formula";
    let keys: Vec<&str> = o.keys().map(String::as_str).collect();
    match keys.as_slice() {
        ["runs"] => {
            let runs = serde_json::from_value::<Vec<kition_sheet_model::TextRun>>(o["runs"].clone())
                .map_err(|e| bad("range.setValues", format!("`runs`: {e}; each run is {{text, font}} as cell.get reads it")))?;
            if runs.iter().map(|r| r.text.chars().count()).sum::<usize>() > 32_767 {
                return Err(bad("range.setValues", "a cell holds at most 32767 characters"));
            }
            // A cell is written one way: a plain one as its plain value, never as runs.
            let text: String = runs.iter().map(|r| r.text.as_str()).collect();
            if text.is_empty() {
                return Err(bad("range.setValues", "{runs} with no text is an empty cell: write null"));
            }
            if runs.iter().all(|r| r.font.is_empty()) {
                return Err(bad("range.setValues", format!("{{runs}} whose runs have no font is a plain text: write the string {}", json!(text))));
            }
            Ok(Entry::Rich(runs))
        }
        ["array", "formula"] | ["formula", "array"] => {
            let formula = o["formula"]
                .as_str()
                .filter(|f| f.starts_with('='))
                .ok_or_else(|| bad("range.setValues", "`formula` is a formula starting with `=`"))?;
            let range = o["array"]
                .as_str()
                .and_then(RangeRef::parse)
                .ok_or_else(|| bad("range.setValues", "`array` is the cells the array formula fills, in A1 (\"C1:C3\")"))?;
            if range.start != at {
                return Err(bad("range.setValues", format!("the array {} starts where its formula is written, at {}", range.a1(), at.a1())));
            }
            if range.count() > 1_000_000 {
                return Err(bad("range.setValues", "an array formula fills at most 1000000 cells"));
            }
            Ok(Entry::Array(formula.to_string(), range))
        }
        ["formula"] => Err(bad("range.setValues", "a formula is the string \"=…\"; {formula, array} is an array formula")),
        _ => Err(bad("range.setValues", FORMS)),
    }
}

fn range_fill(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let ranges = target_ranges(s, p)?;
    let input = text_or_empty("range.fill", p, "input")?.to_string();
    // The input is written for the range's first cell when a range is given, else (Ctrl+Enter)
    // for the active cell; relative references move from there.
    let given = p.get("range").is_some() || p.get("cell").is_some();
    let origin = match ranges.first() {
        Some(r) if given => r.start,
        _ => s.doc()?.selection.active,
    };
    edit(s, |cx| {
        let base = input_to_cell(&input, sheet, origin, &mut cx.wb)?;
        for r in &ranges {
            if r.count() > 2_000_000 {
                return Err(bad("range.fill", "range too large"));
            }
            for at in r.iter() {
                let mut cell = base.clone().unwrap_or_default();
                if let Some(f) = &cell.formula
                    && let Some(e) = f.expr()
                {
                    let shifted =
                        kition_sheet_formula::adjust::shift_relative(e, at.row as i64 - origin.row as i64, at.col as i64 - origin.col as i64);
                    cell.formula = Some(std::sync::Arc::new(Formula::from_expr(shifted)));
                }
                cell.style = cx.wb.sheet(sheet).and_then(|sh| sh.cell(at)).map(|c| c.style).unwrap_or(cell.style);
                cx.sheet_mut(sheet)?.set_cell(at, cell);
                cx.touch(sheet, at);
            }
        }
        Ok(Json::Null)
    })
}

// ---------------------------------------------------------------- selection

fn selection_set(s: &mut Session, p: &Json) -> Result<Json> {
    if let Some(given) = p.get("active").filter(|given| !given.is_null() && !given.is_string()) {
        return Err(bad("select.set", format!("`active` is a cell such as B3, got {given}")));
    }
    if p.get("sheet").is_some() {
        let i = target_sheet(s, p)?;
        s.doc_mut()?.wb_switch_sheet(i);
    } else if let Some(r) = str_param(p, "range").or_else(|| str_param(p, "cell"))
        && let (Some(_), _) = split_sheet(r)
    {
        let i = target_sheet(s, p)?;
        s.doc_mut()?.wb_switch_sheet(i);
    }
    let ranges = target_ranges(s, p)?;
    let d = s.doc_mut()?;
    let active = cell_param(p, "active").or_else(|| ranges.last().map(|r| r.start)).unwrap_or_default();
    let mut sel = crate::Selection { active, anchor: ranges.last().map(|r| r.start).unwrap_or(active), ranges };
    if let Some(sh) = d.wb.active() {
        sel.expand_merges(sh);
    }
    d.selection = sel;
    Ok(json!({"selection": d.selection.a1(), "active": d.selection.active.a1()}))
}

impl crate::DocState {
    /// Switches the active sheet, remembering each sheet's selection.
    pub fn wb_switch_sheet(&mut self, i: usize) {
        if i >= self.wb.sheets.len() || i == self.wb.active_sheet {
            return;
        }
        let cur = self.wb.active_sheet;
        if self.sheet_selections.len() < self.wb.sheets.len() {
            self.sheet_selections.resize(self.wb.sheets.len(), crate::Selection::default());
        }
        if let Some(slot) = self.sheet_selections.get_mut(cur) {
            *slot = self.selection.clone();
        }
        // The active sheet is view state: change it without making the workbook dirty, and
        // without recording it in the KDM state (the KDM state holds no active sheet): neither makes
        // a KDM state (a viewer's first switch would read as an edit) nor records a step, which
        // settles every cell's position and took a second on a sheet of 200,000 cells.
        let in_sync = std::sync::Arc::ptr_eq(&self.link.synced, &self.wb);
        self.beside_the_file(|wb| wb.active_sheet = i);
        if in_sync {
            self.link.synced = self.wb.clone();
        }
        self.selection = self.sheet_selections.get(i).cloned().unwrap_or_default();
    }
}

fn selection_move(s: &mut Session, p: &Json) -> Result<Json> {
    let dr = p.get("dr").and_then(Json::as_i64).unwrap_or(0);
    let dc = p.get("dc").and_then(Json::as_i64).unwrap_or(0);
    let extend = bool_param(p, "extend").unwrap_or(false);
    let jmp = bool_param(p, "jump").unwrap_or(false);
    let place = match str_param(p, "to") {
        Some(name) => Some(crate::selection::Place::parse(name).ok_or_else(|| bad("select.move", "`to` is rowStart, sheetStart or lastCell"))?),
        None => None,
    };
    let arrow = place.is_none() && !jmp;
    let d = s.doc_mut()?;
    let Some(sheet) = d.wb.active() else { return Err(EngineError::NoDocument) };
    let sel = &mut d.selection;
    // A merged area entered by an arrow keeps the cell it was entered at as its anchor (below);
    // extending from it starts from the area's corner, as before.
    if extend && sheet.merge_at(sel.active).is_some_and(|m| sel.ranges == [m]) {
        sel.anchor = sel.active;
    }
    // Extension moves the far corner, not the active cell.
    let from = if extend {
        let r = sel.current();
        let far_row = if sel.anchor.row == r.start.row { r.end.row } else { r.start.row };
        let far_col = if sel.anchor.col == r.start.col { r.end.col } else { r.start.col };
        CellRef::new(far_row, far_col)
    } else {
        sel.active
    };
    // Skip hidden rows/columns and step over merged areas.
    let mut to = if let Some(place) = place {
        crate::Selection::place(sheet, from, place)
    } else if jmp {
        jump(sheet, from, dr.signum(), dc.signum())
    } else {
        let mut t = from.offset_clamped(dr, dc);
        let mut guard = 0;
        while (sheet.is_row_hidden(t.row) || sheet.is_col_hidden(t.col)) && guard < 100_000 {
            let n = t.offset_clamped(dr.signum(), dc.signum());
            if n == t {
                break;
            }
            t = n;
            guard += 1;
        }
        if !extend && let Some(m) = sheet.merge_at(from) {
            // Leaving a merged cell moves from its edge, along the row or column the arrows came
            // in by (right twice from C24 past D23:E24 lands on F24, not F23).
            let entry = if m.contains(sel.anchor) { sel.anchor } else { from };
            if dr > 0 {
                t = CellRef::new((m.end.row + dr as u32).min(MAX_ROWS - 1), entry.col);
            } else if dc > 0 {
                t = CellRef::new(entry.row, (m.end.col + dc as u32).min(MAX_COLS - 1));
            } else if dr < 0 {
                t = CellRef::new(t.row, entry.col);
            } else if dc < 0 {
                t = CellRef::new(entry.row, t.col);
            }
        }
        t
    };
    let landed = to;
    if let Some(m) = sheet.merge_at(to)
        && !extend
    {
        to = m.start;
    }
    if extend {
        sel.extend_to(to);
        sel.expand_merges(sheet);
    } else {
        *sel = crate::Selection::at(to);
        if let Some(m) = sheet.merge_at(to) {
            sel.ranges = vec![m];
            // The cell the move landed on inside the area, for the next move out of it.
            if arrow {
                sel.anchor = landed;
            }
        }
    }
    Ok(json!({"selection": sel.a1(), "active": sel.active.a1()}))
}

fn selection_next(s: &mut Session, p: &Json) -> Result<Json> {
    let fwd = bool_param(p, "forward").unwrap_or(true);
    let by_row = bool_param(p, "byRow").unwrap_or(false);
    let d = s.doc_mut()?;
    let sheet = d.wb.active();
    d.selection.cycle(sheet, fwd, by_row);
    Ok(json!({"active": d.selection.active.a1()}))
}

fn select_all(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc_mut()?;
    let Some(sheet) = d.wb.active() else { return Err(EngineError::NoDocument) };
    let region = current_region(sheet, d.selection.active);
    let all = RangeRef::all();
    let r = if region.is_single() || d.selection.current() == region { all } else { region };
    let active = d.selection.active;
    d.selection = crate::Selection { active, anchor: r.start, ranges: vec![r] };
    Ok(json!({"selection": d.selection.a1()}))
}

fn select_region(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc_mut()?;
    let Some(sheet) = d.wb.active() else { return Err(EngineError::NoDocument) };
    let r = current_region(sheet, d.selection.active);
    let active = d.selection.active;
    d.selection = crate::Selection { active, anchor: r.start, ranges: vec![r] };
    Ok(json!({"selection": d.selection.a1()}))
}

fn select_row(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc_mut()?;
    let r = d.selection.current();
    let active = d.selection.active;
    d.selection = crate::Selection { active, anchor: CellRef::new(r.start.row, 0), ranges: vec![RangeRef::rows(r.start.row, r.end.row)] };
    Ok(json!({"selection": d.selection.a1()}))
}

fn select_col(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc_mut()?;
    let r = d.selection.current();
    let active = d.selection.active;
    d.selection = crate::Selection { active, anchor: CellRef::new(0, r.start.col), ranges: vec![RangeRef::cols(r.start.col, r.end.col)] };
    Ok(json!({"selection": d.selection.a1()}))
}

fn go_to(s: &mut Session, p: &Json) -> Result<Json> {
    let Some(reference) = str_param(p, "reference").or_else(|| str_param(p, "range")) else { return Err(bad("edit.goTo", "missing `reference`")) };
    // A defined name or table?
    let d = s.doc()?;
    let (of, bare) = split_sheet(reference);
    let resolved = if RangeRef::parse(bare).is_none() {
        // `Other!Rates` is the name as the sheet `Other` reads it.
        let sheet = of.map_or(Some(d.wb.active_sheet), |of| d.wb.sheet_index(&of));
        if let Some(n) = sheet.and_then(|sheet| d.wb.name(bare, sheet)) {
            n.formula.clone()
        } else if let Some((si, ti)) = d.wb.table(reference) {
            // A table's name stands for its data, without the header and totals rows.
            let t = d.wb.sheet(si).and_then(|sh| sh.tables.get(ti)).map(|t| t.data_range().unwrap_or(t.range).a1()).unwrap_or_default();
            format!("'{}'!{}", d.wb.sheet(si).map(|s| s.name.clone()).unwrap_or_default(), t)
        } else {
            return Err(EngineError::Other("Reference isn't valid.".into()));
        }
    } else {
        reference.to_string()
    };
    let resolved = resolved.replace('$', "");
    selection_set(s, &json!({"range": resolved}))
}

fn go_to_special(s: &mut Session, p: &Json) -> Result<Json> {
    let kind = str_param(p, "kind").unwrap_or("blanks");
    let d = s.doc()?;
    let Some(sheet) = d.wb.active() else { return Err(EngineError::NoDocument) };
    // Within what is selected, each of its areas; from one cell, on the whole sheet.
    let scope = if d.selection.is_single_cell() {
        vec![sheet.used_range().unwrap_or(RangeRef::cell(d.selection.active))]
    } else {
        d.selection.ranges.clone()
    };
    if kind == "lastCell" {
        let c = sheet.used_range().map(|r| r.end).unwrap_or_default();
        return selection_set(s, &json!({"cell": c.a1()}));
    }
    if kind == "currentRegion" {
        return select_region(s, &json!({}));
    }
    let mut hits: Vec<CellRef> = Vec::new();
    if scope.iter().map(RangeRef::count).sum::<u64>() > 4_000_000 {
        return Err(bad("edit.goToSpecial", "range too large"));
    }
    for c in scope.iter().flat_map(RangeRef::iter) {
        let cell = sheet.cell(c);
        let v = sheet.value(c);
        let ok = match kind {
            "blanks" => v.is_empty(),
            "constants" => cell.is_some_and(|x| x.formula.is_none() && !x.value.is_empty()),
            "formulas" => cell.is_some_and(|x| x.formula.is_some()),
            "comments" => sheet.comments.contains_key(&c),
            "errors" => v.is_error(),
            "numbers" => v.is_number(),
            "text" => v.is_text(),
            "visible" => !sheet.is_row_hidden(c.row) && !sheet.is_col_hidden(c.col),
            "conditionalFormats" => sheet.cond_formats.iter().any(|cf| cf.ranges.iter().any(|r| r.contains(c))),
            "dataValidation" => sheet.validations.iter().any(|dv| dv.ranges.iter().any(|r| r.contains(c))),
            _ => {
                return Err(bad(
                    "edit.goToSpecial",
                    format!(
                        "unknown kind `{kind}`: `kind` is blanks, constants, formulas, comments, lastCell, currentRegion, visible, conditionalFormats, dataValidation, errors, numbers or text"
                    ),
                ));
            }
        };
        if ok {
            hits.push(c);
        }
    }
    // A cell in two of the areas is one.
    if scope.len() > 1 {
        let mut seen = std::collections::HashSet::new();
        hits.retain(|c| seen.insert(*c));
    }
    if hits.is_empty() {
        return Err(EngineError::Other("No cells were found.".into()));
    }
    let ranges = coalesce(&hits);
    let d = s.doc_mut()?;
    d.selection = crate::Selection { active: hits[0], anchor: hits[0], ranges };
    Ok(json!({"selection": d.selection.a1(), "count": hits.len()}))
}

/// Merges cells into vertical runs per column (a compact multi-area selection).
fn coalesce(cells: &[CellRef]) -> Vec<RangeRef> {
    let mut sorted = cells.to_vec();
    sorted.sort_by_key(|c| (c.col, c.row));
    let mut out: Vec<RangeRef> = Vec::new();
    for c in sorted {
        if let Some(last) = out.last_mut()
            && last.start.col == c.col
            && last.end.col == c.col
            && last.end.row + 1 == c.row
        {
            last.end.row = c.row;
            continue;
        }
        out.push(RangeRef::cell(c));
    }
    if out.len() > 2000 {
        out.truncate(2000);
    }
    out
}

// ---------------------------------------------------------------- history

fn undo(s: &mut Session, p: &Json) -> Result<Json> {
    step_history(s, p, false)
}

fn redo(s: &mut Session, p: &Json) -> Result<Json> {
    step_history(s, p, true)
}

/// Undo or redo `steps` steps of one undo scope (Kition: on a workbook with a KDM state, the KDM state
/// steps back, or forward, the transactions the steps took and the workbook becomes its result,
/// which keeps every collaborator's edit since; `crate::kdm_bridge`). The scope is the one `scope`
/// names, else that of who runs the command (engine rule E14a, KitModel M12a); a step under the
/// other scope's later ones is taken back through the KDM state, keeping those. A workbook undone
/// back to its saved content is clean again.
fn step_history(s: &mut Session, p: &Json, redo: bool) -> Result<Json> {
    if s.capturing() {
        // The running command's own step is not on the history yet: undoing below it would take
        // the KDM state's wrong steps.
        return Err(EngineError::Other("Undo and Redo can't run inside another command.".into()));
    }
    let steps = u32_param(p, "steps").unwrap_or(1).max(1);
    let origin = s.origin();
    let scope = kdm_model::kition_kit::session::history_scope(p, &origin).map_err(|e| EngineError::Other(e.to_string()))?;
    let d = s.doc_mut()?;
    d.sync_kdm(&origin, false);
    let mut made = false;
    if d.kdm().is_some_and(|kdm| kdm.is_live()) {
        for _ in 0..steps {
            if !d.step_live(!redo, scope)? {
                break;
            }
            made = true;
        }
        if made {
            d.stepped();
        }
        return Ok(if redo { json!({"redone": "Redo"}) } else { json!({"undone": "Undo"}) });
    }
    let mut label = String::new();
    for _ in 0..steps {
        let Some(step) = step_once(d, redo, scope) else { break };
        (label, made) = (step, true);
    }
    // Several steps are compared with the file once.
    if made {
        d.stepped();
    }
    d.calc.rebuild(&d.wb);
    d.revision += 1;
    Ok(if redo { json!({"redone": label}) } else { json!({"undone": label}) })
}

/// One step of `scope`: the history's own snapshot when it is on top, else the KDM state's. `None`
/// when there is none to take.
fn step_once(d: &mut crate::DocState, redo: bool, scope: crate::UndoScope) -> Option<String> {
    let from = if redo { &d.redo } else { &d.undo };
    let i = from.iter().rposition(|u| u.scope == scope)?;
    if i + 1 < from.len() {
        // The other scope has steps after this one: only the KDM state can take this one back and
        // keep theirs.
        let steps = from.get(i)?.steps;
        let before = d.wb.clone();
        let (made, beyond) = d.replay_kdm(steps, !redo, scope)?;
        let e = if redo { d.redo.remove(i) } else { d.undo.remove(i) };
        let cur = crate::HistoryEntry { label: e.label.clone(), wb: before, selection: d.selection.clone(), steps: made, scope };
        if redo {
            d.undo.push(cur);
            crate::kdm_bridge::absorb(&mut d.redo, scope, beyond);
        } else {
            d.redo.push(cur);
            crate::kdm_bridge::absorb(&mut d.undo, scope, beyond);
        }
        d.trim_kdm();
        return Some(e.label);
    }
    let (from, to) = if redo { (&mut d.redo, &mut d.undo) } else { (&mut d.undo, &mut d.redo) };
    let e = from.pop()?;
    to.push(crate::HistoryEntry { label: e.label.clone(), wb: d.wb.clone(), selection: d.selection.clone(), steps: e.steps, scope });
    d.wb = e.wb;
    d.selection = e.selection;
    d.step_kdm(e.steps, !redo, scope);
    Some(e.label)
}

// ---------------------------------------------------------------- clipboard

fn copy_impl(s: &mut Session, p: &Json, cut: bool) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let ranges = target_ranges(s, p)?;
    if ranges.len() > 1 {
        return Err(EngineError::Other("This action won't work on multiple selections.".into()));
    }
    let range = ranges.first().copied().unwrap_or_default();
    let d = s.doc()?;
    let Some(sh) = d.wb.sheet(sheet) else { return Err(EngineError::NoDocument) };
    let whole = range;
    let range = if range.is_full_cols() || range.is_full_rows() {
        let used = sh.used_range().unwrap_or(RangeRef::cell(range.start));
        range.intersection(&used.union(&RangeRef::cell(range.start))).unwrap_or(range)
    } else {
        range
    };
    let text = crate::display::range_text(&d.wb, sheet, range);
    // The HTML rendering is for the host clipboard (UI); it can reach 4 MB, so agents and
    // scripts get it only when they ask for it.
    let html = if p.get("html").and_then(Json::as_bool) == Some(true) {
        // Kition Sheet's own copy of the cells rides along, for another workbook's paste.
        crate::io::range_html(&d.wb, sheet, range, &text)
            .map(|html| html.replacen("<table ", &format!("<table {CLIP_ATTR}=\"{}\" ", clip_mark(&d.wb, sheet, range, whole)), 1))
    } else {
        None
    };
    let clip = Clipboard { wb: d.wb.clone(), sheet, mark: d.mark_sheet(sheet), range, whole, cut, doc_uid: d.uid, text: text.clone() };
    s.clipboard = Some(clip);
    let mut result = json!({"range": range.a1(), "text": text});
    if let Some(html) = html {
        result["html"] = Json::String(html);
    }
    Ok(result)
}

/// The attribute of the clipboard's HTML table that carries Kition Sheet's own copy of the cells.
const CLIP_ATTR: &str = "data-kition-sheet";
/// Most bytes that copy may take (encoded); larger copies keep only the HTML.
const CLIP_PAYLOAD_MAX: usize = 4 * 1024 * 1024;

/// The attribute's value: that copy; empty when it is too large.
fn clip_mark(wb: &Workbook, sheet: usize, range: RangeRef, whole: RangeRef) -> String {
    clip_payload(wb, sheet, range, whole).unwrap_or_default()
}

/// Whether an `edit.paste` of `p` gives what was put on the clipboard elsewhere: its text is not the
/// copied text, or its HTML is not the table the copy wrote, whatever the text. A host gives an
/// empty HTML when its clipboard held that table and holds the text alone now.
fn from_elsewhere(copied: Option<&Clipboard>, p: &Json) -> bool {
    let (Some(clip), Some(text)) = (copied, str_param(p, "text")) else { return true };
    clip.text.trim_end_matches(['\r', '\n']) != text.trim_end_matches(['\r', '\n'])
        || str_param(p, "html").is_some_and(|html| {
            crate::html_table::attribute(html, CLIP_ATTR).is_none_or(|mark| mark != clip_mark(&clip.wb, clip.sheet, clip.range, clip.whole))
        })
}

/// Whether an `edit.paste` of `p` gives what `clip` put on the system clipboard.
pub fn gives(clip: &Clipboard, p: &Json) -> bool {
    !from_elsewhere(Some(clip), p)
}

/// The copied cells as a workbook of their own (values, formulas, pictures, formats, checkboxes, merges,
/// notes, links, column widths and row heights, in their places), as base64 JSON: pasting it into
/// another workbook gives what pasting within one does, which the HTML table cannot carry.
fn clip_payload(wb: &Workbook, sheet: usize, range: RangeRef, whole: RangeRef) -> Option<String> {
    let src = wb.sheet(sheet)?;
    if range.count() > 100_000 {
        return None;
    }
    let mut out = Workbook::new();
    out.theme = wb.theme.clone();
    out.date_system = wb.date_system;
    let mut sh = kition_sheet_model::Sheet::new(src.name.clone());
    let mut styles = std::collections::HashMap::new();
    for (c, cell) in src.cells.iter_range(range) {
        let style = *styles.entry(cell.style).or_insert_with(|| out.styles.intern(wb.styles.get(cell.style).clone()));
        let mut copy = cell.clone();
        copy.style = style;
        sh.cells.set(c, copy);
    }
    sh.merges = src.merges.iter().filter(|m| whole.contains_range(m)).copied().collect();
    sh.comments = src.comments.iter().filter(|(c, _)| range.contains(**c)).map(|(c, v)| (*c, v.clone())).collect();
    sh.hyperlinks = src.hyperlinks.iter().filter(|(c, _)| range.contains(**c)).map(|(c, v)| (*c, v.clone())).collect();
    // Their bytes are written in base64 twice. Too large, the other cells go without them.
    let pictures: std::collections::BTreeMap<_, _> =
        src.cell_pictures.iter().filter(|(c, _)| range.contains(**c)).map(|(c, v)| (*c, v.clone())).collect();
    let within = |bytes: usize, picture: &std::sync::Arc<kition_sheet_model::CellPicture>| {
        bytes.checked_add(picture.data.len()).filter(|bytes| *bytes <= CLIP_PAYLOAD_MAX / 16 * 9)
    };
    let fit = pictures.values().try_fold(0, within).is_some();
    sh.cols = src.cols.range(range.start.col..=range.end.col).map(|(k, v)| (*k, kition_sheet_model::LineInfo { style: None, ..*v })).collect();
    sh.rows = src.rows.range(range.start.row..=range.end.row).map(|(k, v)| (*k, kition_sheet_model::LineInfo { style: None, ..*v })).collect();
    sh.default_col_width = src.default_col_width;
    sh.default_row_height = src.default_row_height;
    let mut encoded = |sh: kition_sheet_model::Sheet, left_out: Json| {
        out.sheets = vec![std::sync::Arc::new(sh)];
        let json = serde_json::json!({ "range": range.a1(), "whole": whole.a1(), "workbook": out, "picturesLeftOut": left_out });
        Some(crate::io::base64_encode(&serde_json::to_vec(&json).ok()?)).filter(|encoded| encoded.len() <= CLIP_PAYLOAD_MAX)
    };
    sh.cell_pictures = pictures;
    fit.then(|| encoded(sh.clone(), Json::Null)).flatten().or_else(|| {
        // Which they are still tells this copy from one of other pictures ([`from_elsewhere`]).
        let left_out = without_pictures(&mut sh);
        let which: String = left_out.iter().map(|(cell, picture)| format!("{} {} {:?}\n", cell.a1(), picture.media(), picture.alt)).collect();
        encoded(sh, json!({ "count": left_out.len(), "which": kdm_model::kition_kit::session::sha256_hex(which.as_bytes()) }))
    })
}

/// The copy Kition Sheet put in the clipboard's HTML ([`clip_payload`]), as a clipboard to paste, and how
/// many pictures it went without.
fn clip_from_html(html: &str, text: &str) -> Option<(Clipboard, usize)> {
    let bytes = crate::io::base64_decode(&crate::html_table::attribute(html, CLIP_ATTR)?)?;
    let value: Json = serde_json::from_slice(&bytes).ok()?;
    let range = RangeRef::parse(value.get("range")?.as_str()?)?;
    let whole = value.get("whole").and_then(Json::as_str).and_then(RangeRef::parse).unwrap_or(range);
    let mut wb: Workbook = serde_json::from_value(value.get("workbook")?.clone()).ok()?;
    wb.styles.rebuild_index();
    // The picture is another page's to give: one that is none is left out.
    let sheet = wb.sheet_mut(0)?;
    sheet.cell_pictures.retain(|_, picture| match &picture.awaited {
        Some(reference) if picture.data.is_empty() => reference.is_valid(),
        _ => super::insert::validate_cell_picture(&picture.data).is_ok_and(|mime| mime == picture.mime),
    });
    // Another workbook's copy: never a move, whatever the source did.
    let left_out = value.pointer("/picturesLeftOut/count").and_then(Json::as_u64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
    let clip = Clipboard {
        wb: std::sync::Arc::new(wb),
        sheet: 0,
        mark: Default::default(),
        range,
        whole,
        cut: false,
        doc_uid: u64::MAX,
        text: text.to_owned(),
    };
    Some((clip, left_out))
}

/// Takes the pictures out of the cells of `sheet`, and what the cells show for them: which they were.
fn without_pictures(sheet: &mut kition_sheet_model::Sheet) -> std::collections::BTreeMap<CellRef, std::sync::Arc<kition_sheet_model::CellPicture>> {
    let pictures = std::mem::take(&mut sheet.cell_pictures);
    for cell in pictures.keys().filter(|cell| sheet.cell(**cell).is_some_and(|cell| cell.formula.is_none())).collect::<Vec<_>>() {
        sheet.set_value(*cell, Value::Empty);
    }
    pictures
}

fn copy(s: &mut Session, p: &Json) -> Result<Json> {
    copy_impl(s, p, false)
}
fn cut(s: &mut Session, p: &Json) -> Result<Json> {
    copy_impl(s, p, true)
}
fn clear_clipboard(s: &mut Session, _: &Json) -> Result<Json> {
    s.clipboard = None;
    s.format_painter = None;
    ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    All,
    Formulas,
    Values,
    Formats,
    Comments,
    Validation,
    AllExceptBorders,
    ColumnWidths,
    FormulasAndNumberFormats,
    ValuesAndNumberFormats,
}

/// What a paste of `clipboard` (the caller's) writes, used before requesting a grid lease.
pub fn paste_areas(s: &Session, clipboard: Option<&Clipboard>, p: &Json, normal: bool) -> Result<Vec<(usize, RangeRef)>> {
    paste_reach(s, clipboard, p, normal).map(|(areas, _)| areas)
}

/// [`paste_areas`], and where on the first of their sheets the paste takes merged areas apart: one that
/// lies there in part goes whole. A width set with the cells reaches past them and takes none apart.
pub fn paste_reach(s: &Session, clipboard: Option<&Clipboard>, p: &Json, normal: bool) -> Result<(Vec<(usize, RangeRef)>, Vec<RangeRef>)> {
    let state = s.doc()?;
    let sel = state.selection.current();
    let given = cell_param(p, "at");
    let at = given.unwrap_or(sel.start);
    let area = |h: u32, w: u32| RangeRef::new(at, at.offset_clamped(i64::from(h.saturating_sub(1)), i64::from(w.saturating_sub(1))));
    let text = str_param(p, "text");
    let dest_sheet = sheet_of(s, p, "at")?;
    let external = normal && from_elsewhere(clipboard, p);
    let html = str_param(p, "html").filter(|_| external);
    let embedded = html.and_then(|html| clip_from_html(html, text.unwrap_or_default())).map(|(clip, _)| clip);
    if external && embedded.is_none() {
        if let Some(table) = html.and_then(crate::html_table::parse).filter(|t| !t.cells.is_empty()) {
            let dest = area(table.rows, table.cols);
            let reached = if table.widths.iter().any(Option::is_some) { RangeRef::cols(dest.start.col, dest.end.col) } else { dest };
            return Ok((vec![(dest_sheet, reached)], vec![dest]));
        }
        if let Some(text) = text {
            let rows = parse_tsv(text);
            let cols = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
            return Ok((vec![(dest_sheet, area(rows.len() as u32, cols))], vec![]));
        }
    }
    let clip = embedded.as_ref().or(clipboard).ok_or_else(|| bad("edit.paste", "nothing to paste"))?;
    let src = clip.range;
    let transpose = !normal && bool_param(p, "transpose").unwrap_or(false);
    let (h, w) = if transpose { (src.width(), src.height()) } else { (src.height(), src.width()) };
    let what = if normal { "all" } else { str_param(p, "what").unwrap_or("all") };
    let brings = matches!(what, "all" | "formats") && !transpose;
    let moves = clip.cut && clip.doc_uid == state.uid && what == "all" && (normal || !bool_param(p, "link").unwrap_or(false));
    // Refused, the paste writes nothing. It is asked for the cell that it names, as no answer stands for the whole sheet.
    if moves && !unchanged(clip, state, None, normal || is_plain(p)) {
        return Ok((vec![(dest_sheet, RangeRef::cell(at))], Vec::new()));
    }
    let brought = if brings { brought_merges(clip) } else { Vec::new() };
    let repeats = if given.is_none() { tiles(clip, sel, h, w, &brought) } else { (1, 1) };
    let dest = area(repeats.0 * h, repeats.1 * w);
    let dest = if what == "columnWidths" { RangeRef::cols(dest.start.col, dest.end.col) } else { dest };
    let mut ranges = vec![(dest_sheet, dest)];
    if moves {
        ranges.push((clip.sheet, src));
    }
    // Those of whole rows and columns can lie past the last value: they are written there too.
    let merges = tiled_merges(&brought, src.start, at, repeats, (h, w));
    ranges.extend(merges.iter().filter(|m| !dest.contains_range(m)).map(|m| (dest_sheet, *m)));
    if moves {
        ranges.extend(brought.iter().filter(|m| !src.contains_range(m)).map(|m| (clip.sheet, *m)));
        // So can their notes and links.
        for cell in clip.wb.sheet(clip.sheet).map(|sheet| past_the_values(clip, sheet)).unwrap_or_default() {
            ranges.extend(landing(src.start, at, transpose, cell).map(|to| (dest_sheet, RangeRef::cell(to))));
            ranges.push((clip.sheet, RangeRef::cell(cell)));
        }
    }
    Ok((ranges, merges))
}

fn paste(s: &mut Session, p: &Json) -> Result<Json> {
    // Entries pasted right under or right of a table make it larger, as typed ones do.
    let r = paste_entries(s, p);
    s.expand_tables = false;
    r
}

fn paste_entries(s: &mut Session, p: &Json) -> Result<Json> {
    s.expand_tables = true;
    let special = |p: &Json| {
        let mut all = json!({"what": "all"});
        for key in ["sheet", "at"] {
            if let Some(given) = p.get(key) {
                all[key] = given.clone();
            }
        }
        all
    };
    // The system clipboard's when it is not our copy; its HTML table first, which keeps what the
    // tab-separated text loses.
    let text = str_param(p, "text");
    if from_elsewhere(s.clipboard.as_ref(), p) {
        // Another Kition Sheet workbook's copy: pasted as a copy within one is.
        if let Some((mut clip, mut left_out)) = str_param(p, "html").and_then(|html| clip_from_html(html, text.unwrap_or_default())) {
            if s.no_assets
                && let Some(sheet) = std::sync::Arc::make_mut(&mut clip.wb).sheet_mut(clip.sheet)
            {
                left_out += without_pictures(sheet).len();
            }
            s.clipboard = Some(clip);
            let mut answer = paste_special(s, &special(p))?;
            if left_out > 0 {
                answer["picturesLeftOut"] = json!(left_out);
            }
            return Ok(answer);
        }
        if let Some(table) = str_param(p, "html").and_then(crate::html_table::parse).filter(|t| !t.cells.is_empty()) {
            return paste_table(s, p, &table);
        }
        if let Some(text) = text {
            return paste_text(s, p, text);
        }
    }
    if s.clipboard.is_none() {
        return Err(EngineError::Other("Nothing to paste.".into()));
    }
    paste_special(s, &special(p))
}

/// Selects what a paste filled, when its sheet is the one in view.
fn select_pasted(cx: &mut Ctx<'_>, sheet: usize, area: RangeRef) {
    if cx.wb.active_sheet == sheet {
        *cx.sel = crate::Selection { active: area.start, anchor: area.start, ranges: vec![area] };
    }
}

/// Check the remaining destination merges before adding any carried by a full copy and
/// committing the edit. Only check pasted cells, as a paste can skip blanks and a text
/// paste can have ragged rows. A formula may not have a calculated value yet. `covering`: the
/// merges that covered their values already, those a moved block brought with it or, where only
/// formats are pasted, those there before.
fn check_merged_paste(cx: &Ctx<'_>, index: usize, area: RangeRef, covering: &[RangeRef]) -> Result<()> {
    let sheet = cx.wb.sheet(index).ok_or(EngineError::NoDocument)?;
    let covered = |at: CellRef| covering.iter().any(|merged| merged.contains(at) && at != merged.start);
    for merged in &sheet.merges {
        let Some(part) = merged.intersection(&area) else { continue };
        for (at, cell) in sheet.cells.iter_range(part) {
            if at == merged.start || (cell.formula.is_none() && cell.value.is_empty()) || !cx.changed.contains(&(index, at)) || covered(at) {
                continue;
            }
            return Err(would_hide(merged, at, false));
        }
    }
    Ok(())
}

/// `brought`: the merged cells come with the paste, so there are none to unmerge yet.
pub(crate) fn would_hide(merged: &RangeRef, at: CellRef, brought: bool) -> EngineError {
    let instead = if brought { "Choose another destination." } else { "Unmerge them first or choose another destination." };
    EngineError::Other(format!("The merged cells {} would hide the value at {}. {instead}", merged.a1(), at.a1()))
}

/// Refuses merged areas that a paste brings (`landed`) over a value or a formula that a cell holds and the
/// paste leaves there, under a blank that it skips or past the last copied cell, and over a result that a formula
/// lays out there. What one of the merged areas there before the paste (`were`) covered already stays covered. Areas
/// in `landed` that overlap each other, as a damaged file can have them, are not all looked under.
fn hides_no_more(sheet: &kition_sheet_model::Sheet, landed: &[RangeRef], were: Option<&kition_sheet_model::Sheet>) -> Result<()> {
    let Some(reach) = landed.iter().copied().reduce(|a, b| a.union(&b)) else { return Ok(()) };
    let merges = were.map_or(&[][..], |were| &were.merges);
    let look = |cells: &mut dyn Iterator<Item = CellRef>, first: bool| {
        let mut over = MergedOver::new(landed.iter());
        let mut before = MergedOver::new(merges.iter().filter(|m| m.intersects(&reach)));
        for at in cells {
            if let Some(merged) = over.at(at).filter(|m| first || at != m.start)
                && before.at(at).is_none_or(|m| at == m.start)
                // A damaged file can have areas that overlap, of which the lookup names one.
                && !merges.iter().any(|m| m.contains(at) && at != m.start)
            {
                return Err(would_hide(&merged, at, true));
            }
        }
        Ok(())
    };
    look(&mut sheet.cells.iter_range(reach).filter(|(_, cell)| holds(cell)).map(|(at, _)| at), false)?;
    let results = were.map(|were| still_laid_out(were, sheet, reach)).unwrap_or_default();
    // With one merged cell among them a formula shows none of its results, so the first cell counts too.
    if results.is_empty() { Ok(()) } else { look(&mut results.into_iter(), true) }
}

fn holds(cell: &Cell) -> bool {
    cell.formula.is_some() || !cell.value.is_empty()
}

/// The cells within `reach`, row by row, over which the formulas of `were` lay out several results and those of `now`
/// would too: the formula is there still, also with an operation added to it, and nothing was entered in its way.
fn still_laid_out(were: &kition_sheet_model::Sheet, now: &kition_sheet_model::Sheet, reach: RangeRef) -> Vec<CellRef> {
    let text = |sheet: &kition_sheet_model::Sheet, at| sheet.cell(at).and_then(|cell| cell.formula.as_ref()).map(|formula| formula.text.clone());
    let mut cells = Vec::new();
    for (&at, area) in &were.spill_ranges {
        let Some(part) = area.intersection(&reach) else { continue };
        let stays = matches!((text(were, at), text(now, at)), (Some(old), Some(new)) if new == old || new.starts_with(&format!("({old})")));
        if stays && !now.cells.iter_range(*area).any(|(c, cell)| c != at && holds(cell)) {
            cells.extend(part.iter());
        }
    }
    cells.sort_unstable();
    cells
}

/// Merged areas, asked for one over a cell, with the cells coming row by row.
pub(crate) struct MergedOver {
    /// Those that start further down, the next one last.
    waiting: Vec<RangeRef>,
    /// Columns that one of those reached is over, by the first of them, with the last. Where several are, as a
    /// damaged file can have them, it is the one that goes down furthest.
    open: std::collections::BTreeMap<u32, (u32, RangeRef)>,
}

impl MergedOver {
    pub(crate) fn new<'a>(merges: impl Iterator<Item = &'a RangeRef>) -> Self {
        let mut waiting: Vec<RangeRef> = merges.copied().collect();
        waiting.sort_unstable_by_key(|m| std::cmp::Reverse(m.start.row));
        Self { waiting, open: Default::default() }
    }

    pub(crate) fn at(&mut self, at: CellRef) -> Option<RangeRef> {
        while let Some(m) = self.waiting.pop_if(|m| m.start.row <= at.row) {
            self.reach(m, at.row);
        }
        looked();
        let (_, &(last, m)) = self.open.range(..=at.col).next_back()?;
        (at.col <= last && at.row <= m.end.row).then_some(m)
    }

    /// Puts `m` over its columns, but for those that another goes down further over than `m`. Those that end above
    /// `row` go.
    fn reach(&mut self, m: RangeRef, row: u32) {
        looked();
        let first = self.open.range(..=m.start.col).next_back().map_or(m.start.col, |(first, _)| *first);
        let met: Vec<(u32, u32, RangeRef)> = self.open.range(first..=m.end.col).map(|(first, (last, over))| (*first, *last, *over)).collect();
        let mut from = m.start.col;
        for (first, last, over) in met.into_iter().filter(|(_, last, _)| *last >= m.start.col) {
            looked();
            if over.end.row >= row && over.end.row >= m.end.row {
                if from < first {
                    self.open.insert(from, (first - 1, m));
                }
                from = last + 1;
                continue;
            }
            self.open.remove(&first);
            if over.end.row >= row {
                if first < m.start.col {
                    self.open.insert(first, (m.start.col - 1, over));
                }
                if last > m.end.col {
                    self.open.insert(m.end.col + 1, (last, over));
                }
            }
        }
        if from <= m.end.col {
            self.open.insert(from, (m.end.col, m));
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How often a [`MergedOver`] looked at a merged area.
    pub(crate) static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn looked() {
    #[cfg(test)]
    LOOKED.set(LOOKED.get() + 1);
}

fn paste_text(s: &mut Session, p: &Json, text: &str) -> Result<Json> {
    let sheet = sheet_of(s, p, "at")?;
    let at = cell_param(p, "at").unwrap_or(s.doc()?.selection.current().start);
    let rows: Vec<Vec<String>> = parse_tsv(text);
    let h = rows.len();
    let w = rows.iter().map(Vec::len).max().unwrap_or(0);
    edit(s, |cx| {
        for (ri, row) in rows.iter().enumerate() {
            for (ci, v) in row.iter().enumerate() {
                let Some(c) = at.offset(ri as i64, ci as i64) else { continue };
                let cell = input_or_text(v, sheet, c, &mut cx.wb);
                let sh = cx.sheet_mut(sheet)?;
                match cell {
                    Some(cell) => sh.set_cell(c, cell),
                    None => {
                        sh.remove_cell(c);
                    }
                }
                cx.touch(sheet, c);
            }
        }
        if h > 0 && w > 0 {
            let area = RangeRef::new(at, at.offset_clamped(h as i64 - 1, w as i64 - 1));
            check_merged_paste(cx, sheet, area, &[])?;
            select_pasted(cx, sheet, area);
        }
        Ok(())
    })?;
    Ok(json!({"rows": h, "cols": w}))
}

/// An HTML table at the active cell (or `at`): its cells with their formatting, its merged cells,
/// and the column widths it declares. The cells a merge covers take its formatting, so its
/// borders go round the whole merge.
fn paste_table(s: &mut Session, p: &Json, table: &crate::html_table::HtmlTable) -> Result<Json> {
    let sheet = sheet_of(s, p, "at")?;
    let at = cell_param(p, "at").unwrap_or(s.doc()?.selection.current().start);
    let area = RangeRef::new(at, at.offset_clamped(table.rows.saturating_sub(1) as i64, table.cols.saturating_sub(1) as i64));
    edit(s, |cx| {
        cx.sheet_mut(sheet)?.merges.retain(|m| !m.intersects(&area));
        for html in &table.cells {
            let Some(c) = at.offset(html.row as i64, html.col as i64) else { continue };
            let style = cx.wb.styles.derive(StyleId::DEFAULT, |st| apply_look(st, &html.look));
            let span = RangeRef::new(c, c.offset_clamped(html.rows.saturating_sub(1) as i64, html.cols.saturating_sub(1) as i64));
            let sh = cx.sheet_mut(sheet)?;
            if !span.is_single() {
                sh.merges.push(span);
            }
            let blank = Cell { value: Value::Empty, formula: None, style, rich: None };
            let mut covered = Vec::new();
            for row in span.start.row..=span.end.row {
                for col in span.start.col..=span.end.col {
                    let cell = CellRef::new(row, col);
                    if blank.is_blank() {
                        sh.remove_cell(cell);
                    } else {
                        sh.set_cell(cell, blank.clone());
                    }
                    covered.push((sheet, cell));
                }
            }
            cx.changed.extend(covered);
            if html.text.is_empty() {
                continue;
            }
            let cell = input_to_cell(&html.text, sheet, c, &mut cx.wb)
                .unwrap_or_else(|_| Some(Cell { value: Value::text(html.text.as_str()), formula: None, style, rich: None }));
            if let Some(cell) = cell {
                cx.sheet_mut(sheet)?.set_cell(c, cell);
            }
        }
        let sh = cx.sheet_mut(sheet)?;
        // The cells are what is pasted. Where a protected sheet keeps its columns as they are, the
        // widths the table came with stay out.
        let widths = if format::keeps_lines(sh, false) { &[][..] } else { &table.widths[..] };
        for (i, width) in widths.iter().enumerate() {
            if let (Some(width), Some(col)) = (width, at.col.checked_add(i as u32).filter(|c| *c < MAX_COLS)) {
                let line = sh.cols.entry(col).or_default();
                line.size = Some(width.clamp(1.0, 1800.0).round());
                line.hidden = false;
            }
        }
        select_pasted(cx, sheet, area);
        Ok(())
    })?;
    Ok(json!({"rows": table.rows, "cols": table.cols, "merges": table.cells.iter().filter(|c| c.rows > 1 || c.cols > 1).count()}))
}

/// A pasted HTML cell's formatting over the workbook's default style.
fn apply_look(st: &mut kition_sheet_model::Style, look: &crate::html_table::Look) {
    use kition_sheet_model::{Fill, Underline};
    if let Some(bold) = look.bold {
        st.font.bold = bold;
    }
    if let Some(italic) = look.italic {
        st.font.italic = italic;
    }
    if let Some(underline) = look.underline {
        st.font.underline = if underline { Underline::Single } else { Underline::None };
    }
    if let Some(strike) = look.strike {
        st.font.strike = strike;
    }
    if let Some(color) = look.color {
        st.font.color = color;
    }
    if let Some(size) = look.size {
        st.font.size = size;
    }
    if let Some(font) = &look.font {
        st.font.set_name(font.clone());
    }
    if let Some(fill) = look.fill {
        st.fill = Fill::solid(fill);
    }
    if let Some(h) = look.h {
        st.align.h = h;
    }
    if let Some(v) = look.v {
        st.align.v = v;
    }
    if let Some(wrap) = look.wrap {
        st.align.wrap = wrap;
    }
    let [left, right, top, bottom] = look.borders;
    for (line, side) in [(left, &mut st.borders.left), (right, &mut st.borders.right), (top, &mut st.borders.top), (bottom, &mut st.borders.bottom)] {
        if let Some(line) = line {
            *side = line;
        }
    }
}

/// Tab-separated text, quoted where a value holds a tab, a newline or a quote.
pub fn parse_tsv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    let mut at_start = true;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if at_start => {
                quoted = true;
                at_start = false;
            }
            '\t' => {
                row.push(std::mem::take(&mut field));
                at_start = true;
            }
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                at_start = true;
            }
            _ => {
                field.push(c);
                at_start = false;
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn paste_special(s: &mut Session, p: &Json) -> Result<Json> {
    paste_with(s, p, true, &[])
}

/// The cell `at`, with the name of its `sheet` if that is given.
fn on_sheet(sheet: Option<&kition_sheet_model::Sheet>, at: CellRef) -> String {
    format!("{}{}", sheet.map(|sheet| format!("{}!", kition_sheet_formula::quote_sheet(&sheet.name))).unwrap_or_default(), at.a1())
}

/// The message for a paste of cut cells, or of a link, that [`stands`] refuses.
const OTHER_SHEET: &str =
    "The sheet these cells came from has another name or place now, was deleted, or can't be told from the others. Cut or copy the cells again.";

/// Whether the sheet that `clip` came from, one of `d`'s, is the same one still, under its name and in its place.
fn stands(d: &crate::DocState, clip: &Clipboard) -> bool {
    let name = |wb: &Workbook| wb.sheet(clip.sheet).map(|sheet| sheet.name.clone());
    d.marked_sheet(&clip.mark) == Some(clip.sheet) && name(&d.wb) == name(&clip.wb)
}

/// The message for a paste of cut cells that hold something else by now ([`unchanged`]).
const CHANGED: &str = "The cut cells have changed since they were cut. Cut them again.";

/// Whether `edit.pasteSpecial` with `p` does what `edit.paste` does: no blanks skipped, no operation, not turned.
fn is_plain(p: &Json) -> bool {
    let on = |key| bool_param(p, key).unwrap_or(false);
    !on("skipBlanks") && !on("transpose") && str_param(p, "operation").unwrap_or("none") == "none"
}

/// Whether the cells that `clip` took from `now` still hold what they held then: values, formulas, links and pictures.
/// Cut cells hold their notes and merged areas too, and whole rows and columns that were cut all that is in them.
///
/// The editor, which marks them as long as they do, compares them as they show, formats and results included, and no
/// more than `shown` of them, as it asks again and again. Before cut cells are moved, `None` compares what was entered in
/// every one of them. With `plain`, a cell whose picture gave way to another one or to nothing is no other cell: a plain
/// paste moves it as it is.
pub fn unchanged(clip: &Clipboard, now: &crate::DocState, shown: Option<usize>, plain: bool) -> bool {
    use kition_sheet_model::CellPicture;
    fn within<T>(all: &std::collections::BTreeMap<CellRef, T>, area: RangeRef) -> impl Iterator<Item = (CellRef, &T)> {
        all.range(area.start..=area.end).map(|(at, one)| (*at, one)).filter(move |(at, _)| area.contains(*at))
    }
    let (Some(old), Some(new)) = (clip.wb.sheets.get(clip.sheet), now.wb.sheets.get(clip.sheet)) else { return false };
    if std::sync::Arc::ptr_eq(old, new) {
        return true;
    }
    let area = if clip.cut { clip.whole } else { clip.range };
    if old.name != new.name || !within(&old.hyperlinks, area).eq(within(&new.hyperlinks, area)) {
        return false;
    }
    if clip.cut {
        let said = |(at, note): (CellRef, &Comment)| (at, note.author.clone(), note.text.clone(), note.replies.clone());
        let merged = |sheet: &kition_sheet_model::Sheet| {
            let mut all: Vec<RangeRef> = sheet.merges.iter().filter(|m| m.intersects(&area)).copied().collect();
            all.sort_unstable_by_key(|m| (m.start, m.end));
            all
        };
        if !within(&old.comments, area).map(said).eq(within(&new.comments, area).map(said)) || merged(old) != merged(new) {
            return false;
        }
    }
    // Every cell with a picture holds the same value, whatever the picture is, and it can be entered without one too.
    let (mut had, mut has) = (within(&old.cell_pictures, area), within(&new.cell_pictures, area));
    let pictures = if plain {
        has.all(|(at, _)| old.cell_pictures.contains_key(&at))
            && had.all(|(at, _)| new.cell_pictures.contains_key(&at) || !new.cell(at).is_some_and(holds))
    } else {
        // A picture that was copied before its bytes came is still that picture.
        let same = |(at, was)| has.next().is_some_and(|(place, is)| at == place && CellPicture::same(Some(&now.arrived(was)), Some(is)));
        had.all(same) && has.next().is_none()
    };
    if !pictures {
        return false;
    }
    let compared = |(at, cell): &(CellRef, &Cell)| shown.is_some() || holds(cell) && !(plain && old.cell_pictures.contains_key(at));
    let same = |was: &Cell, is: &Cell| if shown.is_some() { was == is } else { same_content(Some(was), Some(is)) };
    let (mut held, mut holding) = (old.cells.iter_range(area).filter(compared), new.cells.iter_range(area).filter(compared));
    let mut left = shown.unwrap_or(usize::MAX);
    loop {
        match (held.next(), holding.next()) {
            (None, None) => return true,
            (Some(_), _) if left == 0 => return true,
            (Some((at, was)), Some((place, is))) if at == place && same(was, is) => left -= 1,
            _ => return false,
        }
    }
}

/// Without `take_along` the block's comments, links and merged areas stay as they are: a drag has
/// moved them already.
fn paste_with(s: &mut Session, p: &Json, take_along: bool, came: &[RangeRef]) -> Result<Json> {
    let Some(clip) = s.clipboard.clone() else { return Err(EngineError::Other("Nothing to paste.".into())) };
    let what = match str_param(p, "what").unwrap_or("all") {
        "all" => What::All,
        "formulas" => What::Formulas,
        "values" => What::Values,
        "formats" => What::Formats,
        "comments" => What::Comments,
        "validation" => What::Validation,
        "allExceptBorders" => What::AllExceptBorders,
        "columnWidths" => What::ColumnWidths,
        "formulasAndNumberFormats" => What::FormulasAndNumberFormats,
        "valuesAndNumberFormats" => What::ValuesAndNumberFormats,
        other => {
            return Err(bad(
                "edit.pasteSpecial",
                format!(
                    "unknown what `{other}`: `what` is all, formulas, values, formats, comments, validation, allExceptBorders, columnWidths, formulasAndNumberFormats or valuesAndNumberFormats"
                ),
            ));
        }
    };
    // Pasted comments replace the ones there: an editor's (D4).
    if s.comment_only && matches!(what, What::All | What::Comments) {
        return Err(EngineError::Other(super::insert::BULK_CLEAR.into()));
    }
    let op = word_param(
        "edit.pasteSpecial",
        p,
        "operation",
        &[("none", "none"), ("add", "add"), ("subtract", "subtract"), ("multiply", "multiply"), ("divide", "divide")],
        "none",
    )?
    .to_string();
    let skip_blanks = bool_param(p, "skipBlanks").unwrap_or(false);
    let transpose = bool_param(p, "transpose").unwrap_or(false);
    let link = bool_param(p, "link").unwrap_or(false);
    let dest_sheet = sheet_of(s, p, "at")?;
    let sel = s.doc()?.selection.current();
    let at = cell_param(p, "at").unwrap_or(sel.start);
    let src = clip.range;
    let (h, w) = if transpose { (src.width(), src.height()) } else { (src.height(), src.width()) };
    let with_merges = take_along && matches!(what, What::All | What::Formats) && !transpose;
    if what == What::ColumnWidths && s.doc()?.wb.sheet(dest_sheet).is_some_and(|sheet| format::keeps_lines(sheet, false)) {
        return Err(EngineError::Other(super::PROTECTED.into()));
    }
    // Tile the copy over a larger destination that is a multiple of its size.
    let same_doc = s.doc()?.uid == clip.doc_uid;
    let links = link && !matches!(what, What::Comments | What::ColumnWidths);
    let cut = clip.cut && same_doc && (what == What::All || links);
    // Cut cells move from the sheet they were cut on, and references to them go by its name; a link names the sheet
    // of the cells it reads. Neither takes another sheet for it.
    if (cut || links && same_doc) && !stands(s.doc()?, &clip) {
        return Err(EngineError::Other(OTHER_SHEET.into()));
    }
    // What was entered since would go along unseen, or stay where the paste does not look. A drag has taken the cells just now.
    if cut && !link && take_along && !unchanged(&clip, s.doc()?, None, is_plain(p)) {
        return Err(EngineError::Other(CHANGED.into()));
    }
    let brought = if with_merges { brought_merges(&clip) } else { Vec::new() };
    let (tiles_r, tiles_c) = if cell_param(p, "at").is_none() { tiles(&clip, sel, h, w, &brought) } else { (1, 1) };
    let area = RangeRef::new(at, at.offset_clamped((tiles_r * h) as i64 - 1, (tiles_c * w) as i64 - 1));
    if cut && link && dest_sheet == clip.sheet && area.intersects(&src) {
        return Err(EngineError::Other("Paste Link needs a destination outside the cut cells.".into()));
    }
    let cut_move = cut && !link;
    // Of whole rows and columns that were cut, what is on their cells past the last value goes too.
    let taken = if take_along { clip.whole } else { src };
    let there = s.doc()?.wb.clone();
    let covering = match s.doc()?.wb.sheet(dest_sheet) {
        Some(sheet) if what == What::Formats => sheet.merges.clone(),
        _ => came.to_vec(),
    };
    let src_wb = clip.wb.clone();
    let Some(src_sheet) = src_wb.sheet(clip.sheet) else { return Err(EngineError::Other("The copied sheet no longer exists.".into())) };
    let src_sheet_name = src_sheet.name.clone();
    // Bytes the host gave after the copy are here now, or in the workbook copied from. One picture in
    // many cells stays one.
    let states = [Some(s.doc()?), s.docs.iter().find(|state| state.uid == clip.doc_uid)];
    let mut arrived = std::collections::HashMap::new();
    let mut here = |picture: &std::sync::Arc<kition_sheet_model::CellPicture>| {
        let Some(reference) = picture.awaited.as_ref().filter(|_| picture.data.is_empty()) else { return picture.clone() };
        let which = (reference.asset.clone(), picture.mime.clone(), picture.alt.clone());
        let come = || states.iter().flatten().map(|state| state.arrived(picture)).find(|picture| !picture.data.is_empty());
        arrived.entry(which).or_insert_with(|| come().unwrap_or_else(|| picture.clone())).clone()
    };
    let copied_pictures: std::collections::BTreeMap<_, _> =
        src_sheet.cell_pictures.iter().filter(|(c, _)| src.contains(**c)).map(|(c, picture)| (*c, here(picture))).collect();
    // A cut takes the cells away, so all of them must land.
    if cut_move && let Some(sheet) = s.doc()?.wb.sheet(clip.sheet) {
        let lost = |c: &CellRef| taken.contains(*c) && landing(src.start, at, transpose, *c).is_none();
        let lost_area =
            |m: &RangeRef| at.offset(i64::from(m.end.row) - i64::from(src.start.row), i64::from(m.end.col) - i64::from(src.start.col)).is_none();
        if sheet.cells.iter_range(src).any(|(c, cell)| (cell.formula.is_some() || !cell.value.is_empty()) && lost(&c))
            || sheet.cell_pictures.keys().any(lost)
            || sheet.comments.keys().any(lost)
            || sheet.hyperlinks.keys().any(lost)
            || brought.iter().any(lost_area)
        {
            return Err(EngineError::Other("The cells can't be moved past the edge of the sheet.".into()));
        }
        // A file can bring a formula that can't be read. Its references can't be moved, and its last result alone is not it.
        let unread = |cell: &Cell| cell.formula.as_ref().is_some_and(|formula| formula.expr_arc().is_none());
        if let Some((at, _)) = sheet.cells.iter_range(src).find(|(_, cell)| unread(cell)) {
            let at = on_sheet((dest_sheet != clip.sheet).then_some(sheet), at);
            return Err(EngineError::Other(format!(
                "The formula in {at} can't be read, so it can't be moved. Correct it, or move the other cells alone."
            )));
        }
    }
    edit(s, |cx| {
        cx.moves_only = cut_move && op == "none";
        // Styles from another workbook must be re-interned.
        let mut style_map = std::collections::HashMap::new();
        let mut map_style = |id: StyleId, wb: &mut kition_sheet_model::Workbook| -> StyleId {
            if same_doc {
                return id;
            }
            *style_map.entry(id).or_insert_with(|| wb.styles.intern(src_wb.styles.get(id).clone()))
        };
        let mut moved_formulas = Vec::new();
        let mut moved_pictures = std::collections::BTreeMap::new();
        let mut moved_comments = std::collections::BTreeMap::new();
        let mut moved_links = std::collections::BTreeMap::new();
        // The cut cells that an operation left out, with where it did, and those that landed. The latter are kept only
        // where an operation meets several copies of a cell: of a cell left out, another one can have landed.
        let mut landed_from = std::collections::HashSet::new();
        let mut left_for = std::collections::BTreeMap::new();
        if cut_move {
            // Remove the source first (contents, formats, notes or threads, and links), and fix
            // references to it.
            let source = cx.sheet_mut(clip.sheet)?;
            moved_pictures = source.cell_pictures.iter().filter(|(c, _)| src.contains(**c)).map(|(c, p)| (*c, p.clone())).collect();
            if take_along {
                let kept = std::mem::take(&mut source.comments);
                (moved_comments, source.comments) = kept.into_iter().partition(|(c, _)| taken.contains(*c));
                let kept = std::mem::take(&mut source.hyperlinks);
                (moved_links, source.hyperlinks) = kept.into_iter().partition(|(c, _)| taken.contains(*c));
                if !transpose {
                    source.merges.retain(|m| !clip.whole.contains_range(m));
                }
            }
            moved_formulas = source.take_cells(src);
            for (c, _) in &moved_formulas {
                cx.touch(clip.sheet, *c);
            }
        }
        // A thread about a range lands with it as far as its cell moved, when the whole range went
        // and was not turned; otherwise it keeps only its cell.
        let land = |cm: Comment, sc: CellRef, dest: CellRef| {
            let whole = !transpose && cm.range.is_some_and(|r| taken.contains_range(&r));
            cm.moved(i64::from(dest.row) - i64::from(sc.row), i64::from(dest.col) - i64::from(sc.col), whole)
        };
        for tr in 0..tiles_r {
            for tc in 0..tiles_c {
                for r in 0..src.height() {
                    for c in 0..src.width() {
                        let sc = CellRef::new(src.start.row + r, src.start.col + c);
                        let (dr, dc) = if transpose { (c, r) } else { (r, c) };
                        let Some(dest) = at.offset((tr * h + dr) as i64, (tc * w + dc) as i64) else { continue };
                        let src_cell = if cut_move {
                            moved_formulas.iter().find(|(k, _)| *k == sc).map(|(_, v)| v.clone())
                        } else {
                            src_sheet.cell(sc).cloned()
                        };
                        let src_val = src_sheet.value(sc);
                        let src_picture = if cut_move { moved_pictures.get(&sc).cloned() } else { copied_pictures.get(&sc).cloned() };
                        if skip_blanks
                            && src_picture.is_none()
                            && src_val.is_empty()
                            && src_cell.as_ref().is_none_or(|x| x.formula.is_none())
                            && !moved_comments.contains_key(&sc)
                            && !moved_links.contains_key(&sc)
                        {
                            continue;
                        }
                        let old = cx.wb.sheet(dest_sheet).and_then(|sh| sh.cell(dest)).cloned().unwrap_or_default();
                        let old_picture = cx.wb.sheet(dest_sheet).and_then(|sh| sh.cell_pictures.get(&dest)).cloned();
                        let mut new_picture = old_picture.clone();
                        let mut new = old.clone();
                        // The operation enters neither the source's value nor a result of it.
                        let mut keeps_old = false;
                        let shift = |cell: &Cell| -> Option<std::sync::Arc<Formula>> {
                            let f = cell.formula.as_ref()?;
                            let e = f.expr()?;
                            if cut_move {
                                // A moved formula still reads cells on its original sheet. Qualify
                                // those references before the workbook-wide move adjustment below.
                                let e = if dest_sheet != clip.sheet {
                                    e.map(&mut |x| match x {
                                        kition_sheet_formula::Expr::Ref(mut r) if r.sheet == kition_sheet_formula::SheetSel::Current => {
                                            r.sheet = kition_sheet_formula::SheetSel::Named(src_sheet_name.clone());
                                            kition_sheet_formula::Expr::Ref(r)
                                        }
                                        other => other,
                                    })
                                } else {
                                    e
                                };
                                let mut moved = Formula::from_expr(e);
                                moved.array = f.array;
                                return Some(std::sync::Arc::new(moved));
                            }
                            let moved =
                                kition_sheet_formula::adjust::shift_relative(e, dest.row as i64 - sc.row as i64, dest.col as i64 - sc.col as i64);
                            Some(std::sync::Arc::new(Formula::from_expr(moved)))
                        };
                        if link {
                            let sheet_prefix = if dest_sheet == clip.sheet && same_doc {
                                String::new()
                            } else {
                                format!("{}!", kition_sheet_formula::quote_sheet(&src_sheet_name))
                            };
                            new.formula = Some(std::sync::Arc::new(Formula::new(&format!("={sheet_prefix}{}", sc.a1()))));
                            new.value = Value::Empty;
                            new_picture = None;
                            if !matches!(what, What::Comments | What::ColumnWidths) {
                                cx.sheet_mut(dest_sheet)?.hyperlinks.remove(&dest);
                            }
                        } else {
                            let sc_cell = src_cell.clone().unwrap_or_default();
                            match what {
                                What::All | What::AllExceptBorders => {
                                    new_picture = src_picture.clone();
                                    new.formula = shift(&sc_cell);
                                    new.value = if new.formula.is_some() { Value::Empty } else { sc_cell.value.clone() };
                                    let st = map_style(sc_cell.style, &mut cx.wb);
                                    new.style = if what == What::AllExceptBorders {
                                        let borders = cx.wb.styles.get(old.style).borders;
                                        cx.wb.styles.derive(st, |s| s.borders = borders)
                                    } else {
                                        st
                                    };
                                }
                                What::Formulas | What::FormulasAndNumberFormats => {
                                    new_picture = src_picture.clone();
                                    new.formula = shift(&sc_cell);
                                    new.value = if new.formula.is_some() { Value::Empty } else { sc_cell.value.clone() };
                                    if what == What::FormulasAndNumberFormats {
                                        let nf = src_wb.styles.get(sc_cell.style).num_fmt.clone();
                                        new.style = cx.wb.styles.derive(old.style, |s| s.num_fmt = nf);
                                    }
                                }
                                What::Values | What::ValuesAndNumberFormats => {
                                    new_picture = src_picture.clone();
                                    new.formula = None;
                                    new.value = src_val.clone();
                                    if what == What::ValuesAndNumberFormats {
                                        let nf = src_wb.styles.get(sc_cell.style).num_fmt.clone();
                                        new.style = cx.wb.styles.derive(old.style, |s| s.num_fmt = nf);
                                    }
                                }
                                // Formats only: a checkbox stays the target's (it is content).
                                What::Formats => {
                                    let st = map_style(sc_cell.style, &mut cx.wb);
                                    new.style = cx.wb.styles.keep_checkbox(old.style, st);
                                }
                                What::Comments | What::Validation | What::ColumnWidths => {}
                            }
                            // Operations combine numbers with what is already there.
                            if op != "none"
                                && matches!(what, What::All | What::Values | What::ValuesAndNumberFormats | What::Formulas)
                                && new.formula.is_none()
                            {
                                if old_picture.is_some() || new_picture.is_some() {
                                    new_picture = None;
                                    new.value = Value::Error(kition_sheet_core::CellError::Value);
                                    keeps_old = true;
                                }
                                let a = old.value.clone();
                                let b = new.value.clone();
                                // Numbers stored as text take part (multiplying by 1 turns them into
                                // numbers); other text and errors stay as they are.
                                if let (Ok(x), Ok(y)) = (a.to_number(), b.to_number())
                                    && (a.is_number() || a.is_empty() || a.is_text())
                                    && (b.is_number() || b.is_empty())
                                {
                                    new.value = match op.as_str() {
                                        "add" => Value::number(x + y),
                                        "subtract" => Value::number(x - y),
                                        "multiply" => Value::number(x * y),
                                        "divide" => {
                                            if y == 0.0 {
                                                Value::Error(kition_sheet_core::CellError::Div0)
                                            } else {
                                                Value::number(x / y)
                                            }
                                        }
                                        _ => b.clone(),
                                    };
                                } else if (a.is_text() || a.is_error()) && (b.is_number() || b.is_empty()) {
                                    new.value = a;
                                    keeps_old = true;
                                }
                                // A formula already there is kept and combined with the pasted number.
                                if let Some(f) = &old.formula
                                    && let Ok(y) = b.to_number()
                                    && (b.is_number() || b.is_empty())
                                    && let Some(sym) = match op.as_str() {
                                        "add" => Some('+'),
                                        "subtract" => Some('-'),
                                        "multiply" => Some('*'),
                                        "divide" => Some('/'),
                                        _ => None,
                                    }
                                {
                                    let text = format!("=({}){sym}{}", f.text, kition_sheet_core::number_to_text(y));
                                    new.formula = Some(std::sync::Arc::new(Formula::new(&text)));
                                    new.value = Value::Empty;
                                    keeps_old = false;
                                }
                            }
                        }
                        if cut_move && keeps_old {
                            if src_picture.is_some() || src_cell.as_ref().is_some_and(holds) {
                                left_for.entry(sc).or_insert(dest);
                            }
                        } else if cut_move {
                            // Moved, a text keeps the formats of its parts.
                            new.rich = src_cell.as_ref().and_then(|cell| cell.rich.clone());
                            if op != "none" && (tiles_r, tiles_c) != (1, 1) {
                                landed_from.insert(sc);
                            }
                        }
                        match what {
                            What::Comments => {
                                if let Some(cm) = src_sheet.comments.get(&sc).map(Comment::copied) {
                                    cx.sheet_mut(dest_sheet)?.comments.insert(dest, land(cm, sc, dest));
                                }
                            }
                            What::ColumnWidths => {
                                // A hidden column is one without a width. The format and the
                                // outline level of the column that takes it stay its own.
                                if let Some(info) = src_sheet.cols.get(&sc.col).copied() {
                                    let column = cx.sheet_mut(dest_sheet)?.cols.entry(dest.col).or_default();
                                    column.size = info.size;
                                    column.hidden = info.hidden;
                                }
                            }
                            // Moved, a cell takes its note or thread and its link with it (they
                            // replace the ones where it lands); copied, it takes a copy.
                            What::All if cut_move => {
                                let sh = cx.sheet_mut(dest_sheet)?;
                                if let Some(cm) = moved_comments.remove(&sc) {
                                    sh.comments.insert(dest, land(cm, sc, dest));
                                }
                                if let Some(target) = moved_links.get(&sc) {
                                    sh.hyperlinks.insert(dest, target.clone());
                                }
                                sh.set_cell(dest, new);
                            }
                            What::All => {
                                if let Some(cm) = src_sheet.comments.get(&sc).map(Comment::copied) {
                                    cx.sheet_mut(dest_sheet)?.comments.insert(dest, land(cm, sc, dest));
                                }
                                // A formula that reads the copied cell has no link of its own.
                                if let Some(target) = src_sheet.hyperlinks.get(&sc).filter(|_| take_along && !link).cloned() {
                                    cx.sheet_mut(dest_sheet)?.hyperlinks.insert(dest, target);
                                }
                                cx.sheet_mut(dest_sheet)?.set_cell(dest, new);
                            }
                            _ => cx.sheet_mut(dest_sheet)?.set_cell(dest, new),
                        }
                        if let Some(picture) = new_picture {
                            cx.sheet_mut(dest_sheet)?.cell_pictures.insert(dest, picture);
                        }
                        cx.touch(dest_sheet, dest);
                    }
                }
            }
        }
        // What was past the last value of whole rows and columns lands beside the cells pasted.
        if cut_move {
            let past = |c: &CellRef| landing(src.start, at, transpose, *c).filter(|_| !src.contains(*c));
            let sh = cx.sheet_mut(dest_sheet)?;
            sh.comments.extend(moved_comments.into_iter().filter_map(|(c, cm)| past(&c).map(|dest| (dest, land(cm, c, dest)))));
            sh.hyperlinks.extend(moved_links.into_iter().filter_map(|(c, link)| Some((past(&c)?, link))));
        }
        // The cells that were cut are empty now: all that they held must have landed.
        if let Some((from, kept)) = left_for.iter().find(|(from, _)| !landed_from.contains(*from)) {
            let from = on_sheet(there.sheet(clip.sheet).filter(|_| dest_sheet != clip.sheet), *from);
            return Err(EngineError::Other(format!(
                "The value at {from} would be lost: the operation can't combine it with what {} holds. Choose another destination, or paste without the operation.",
                kept.a1()
            )));
        }
        // Merged areas inside the copied block travel with it.
        let mut carried = Vec::new();
        if with_merges {
            let landed = tiled_merges(&brought, src.start, at, (tiles_r, tiles_c), (h, w));
            // A complete copy preserves the source merge, including any covered values
            // in an imported workbook. A formats-only paste or calculation can hide new data.
            let complete = what == What::All && !link && !skip_blanks && op == "none";
            let sh = cx.sheet_mut(dest_sheet)?;
            if !complete {
                hides_no_more(sh, &landed, there.sheet(dest_sheet))?;
            }
            sh.merges.retain(|x| !landed.iter().any(|m| x.intersects(m)));
            if complete {
                for m in &landed {
                    clear_under(cx, dest_sheet, *m, area)?;
                }
                carried = landed;
            } else {
                sh.merges.extend(landed);
            }
        }
        if !matches!(what, What::Comments | What::Validation | What::ColumnWidths) {
            check_merged_paste(cx, dest_sheet, area, &covering)?;
        }
        if !carried.is_empty() {
            cx.sheet_mut(dest_sheet)?.merges.extend(carried);
        }
        if cut_move {
            // References elsewhere to the moved block now point to its new place.
            let dest_name = cx.wb.sheet(dest_sheet).map(|s| s.name.clone()).unwrap_or_default();
            let e = if dest_sheet == clip.sheet {
                kition_sheet_formula::adjust::Edit::Move { from: src, to_row: at.row, to_col: at.col }
            } else {
                kition_sheet_formula::adjust::Edit::MoveToSheet { from: src, to_sheet: dest_name, to_row: at.row, to_col: at.col }
            };
            rewrite_all_formulas(&mut cx.wb, &src_sheet_name, &e);
            super::sheet::follow_kept(&mut cx.wb, &src_sheet_name, &e);
            cx.log_structure(clip.sheet, &e);
            cx.structural = true;
        }
        select_pasted(cx, dest_sheet, area);
        Ok(())
    })?;
    if cut {
        s.clipboard = None;
    }
    Ok(json!({"pasted": area.a1()}))
}

/// Clears the values under a pasted merged area `merged` that lie outside the pasted cells `area`:
/// a merged area shows its upper-left value alone, and the copy has none for it.
fn clear_under(cx: &mut Ctx, sheet: usize, merged: RangeRef, area: RangeRef) -> Result<()> {
    let sh = cx.sheet_mut(sheet)?;
    let under: Vec<CellRef> = sh.cells.iter_range(merged).map(|(c, _)| c).filter(|c| !area.contains(*c)).collect();
    for c in under {
        let mut cell = cx.sheet_mut(sheet)?.cell(c).cloned().unwrap_or_default();
        cell.value = kition_sheet_core::Value::Empty;
        cell.formula = None;
        cell.rich = None;
        cell.style = cx.wb.styles.with_checkbox(cell.style, false);
        let sh = cx.sheet_mut(sheet)?;
        sh.cell_pictures.remove(&c);
        sh.set_cell(c, cell);
        cx.touch(sheet, c);
    }
    Ok(())
}

/// Applies a reference adjustment to every cell formula and defined name in the workbook.
pub(crate) fn rewrite_all_formulas(wb: &mut kition_sheet_model::Workbook, target: &str, e: &kition_sheet_formula::adjust::Edit) {
    for si in 0..wb.sheets.len() {
        let host = wb.sheets.get(si).map(|s| s.name.clone()).unwrap_or_default();
        let keys: Vec<(CellRef, std::sync::Arc<Formula>)> =
            wb.sheets.get(si).map(|s| s.cells.iter().filter_map(|(c, cell)| cell.formula.clone().map(|f| (c, f))).collect()).unwrap_or_default();
        if keys.is_empty() {
            continue;
        }
        let Some(sheet) = wb.sheet_mut(si) else { continue };
        for (c, f) in keys {
            let Some(expr) = f.expr() else { continue };
            let new = kition_sheet_formula::adjust::adjust(expr, &host, target, e);
            let text = kition_sheet_formula::print(&new);
            if text != f.text
                && let Some(cell) = sheet.cells.get_mut(c)
            {
                let mut nf = Formula::from_expr(new);
                nf.array = f.array;
                cell.formula = Some(std::sync::Arc::new(nf));
            }
        }
    }
    for n in wb.names.iter_mut() {
        if let Ok(expr) = kition_sheet_formula::parse(&n.formula) {
            // Names are workbook-level: unqualified refs don't occur; qualified ones adjust.
            let new = kition_sheet_formula::adjust::adjust(expr, "\u{0}", target, e);
            n.formula = kition_sheet_formula::print(&new);
        }
    }
}

// ---------------------------------------------------------------- clear

fn clear(s: &mut Session, p: &Json, what: &str) -> Result<Json> {
    // Clearing comments with the cells is an editor's (D4).
    if s.comment_only && matches!(what, "all" | "comments") {
        return Err(EngineError::Other(super::insert::BULK_CLEAR.into()));
    }
    let sheet = target_sheet(s, p)?;
    let ranges = target_ranges(s, p)?;
    // Rows a filter hides are left as they are; rows hidden by hand are cleared.
    let left_out = super::data::left_out(&s.doc()?.wb, sheet, &ranges);
    if super::data::all_left_out(&left_out, &ranges) {
        return Ok(Json::Null);
    }
    // Goes through the rows of `r` or those left out, whichever are fewer.
    let leaves = |r: &RangeRef| match (r.height() as usize) < left_out.len() {
        true => (r.start.row..=r.end.row).any(|row| left_out.contains(&row)),
        false => left_out.iter().any(|row| r.start.row <= *row && *row <= r.end.row),
    };
    edit(s, |cx| {
        // A whole table cleared of its formats loses its style, cleared of everything it goes
        // (Clear All); part of a table keeps the table's look, and one with rows left out stays.
        if matches!(what, "all" | "formats") {
            let sh = cx.sheet_mut(sheet)?;
            let whole = |t: &kition_sheet_model::Table| ranges.iter().any(|r| r.contains_range(&t.range));
            if what == "all" {
                let goes = |t: &kition_sheet_model::Table| whole(t) && !leaves(&t.range);
                if sh.tables.iter().any(goes) {
                    sh.tables.retain(|t| !goes(t));
                    cx.structural = true;
                }
            } else {
                for t in sh.tables.iter_mut().filter(|t| whole(t)) {
                    t.style.clear();
                }
            }
        }
        for r in &ranges {
            let sh = cx.sheet_mut(sheet)?;
            if matches!(what, "all" | "comments") {
                sh.comments.retain(|c, _| !r.contains(*c) || left_out.contains(&c.row));
            }
            if matches!(what, "all" | "hyperlinks") {
                sh.hyperlinks.retain(|c, _| !r.contains(*c) || left_out.contains(&c.row));
            }
            if matches!(what, "all" | "formats") {
                sh.merges.retain(|m| !r.contains_range(m) || leaves(m));
            }
            if matches!(what, "comments" | "hyperlinks") {
                continue;
            }
            let r = match cx.wb.sheet(sheet).and_then(|sh| sh.used_range()) {
                Some(u) => match r.intersection(&u) {
                    Some(x) => x,
                    None => continue,
                },
                None => continue,
            };
            let cells: Vec<(CellRef, Cell)> = cx
                .wb
                .sheet(sheet)
                .map(|sh| sh.cells.iter_range(r).filter(|(c, _)| !left_out.contains(&c.row)).map(|(c, x)| (c, x.clone())).collect())
                .unwrap_or_default();
            // A checkbox is the cell's content: Clear Contents takes it, Clear Formats leaves it.
            let mut kept = std::collections::HashMap::new();
            for (_, cell) in &cells {
                if !kept.contains_key(&cell.style) && cx.wb.styles.get(cell.style).checkbox {
                    let new = match what {
                        "contents" => cx.wb.styles.with_checkbox(cell.style, false),
                        _ => cx.wb.styles.with_checkbox(StyleId::DEFAULT, true),
                    };
                    kept.insert(cell.style, new);
                }
            }
            let sh = cx.sheet_mut(sheet)?;
            for (c, mut cell) in cells {
                match what {
                    "all" => {
                        sh.remove_cell(c);
                    }
                    "contents" => {
                        cell.value = Value::Empty;
                        cell.formula = None;
                        cell.style = kept.get(&cell.style).copied().unwrap_or(cell.style);
                        sh.set_cell(c, cell);
                    }
                    "formats" => {
                        cell.style = kept.get(&cell.style).copied().unwrap_or(StyleId::DEFAULT);
                        sh.cells.set(c, cell);
                    }
                    _ => {}
                }
            }
            for c in r.iter().take(1_000_000).filter(|c| !left_out.contains(&c.row)) {
                cx.changed.push((sheet, c));
            }
        }
        Ok(Json::Null)
    })
}

// ---------------------------------------------------------------- fill

fn fill_dir(s: &mut Session, p: &Json, dr: i64, dc: i64) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let mut r = target_range(s, p)?;
    // With one row (or column) selected, the one beside it is copied into it: Fill Down takes the row above, Fill Up the
    // one below. At the sheet's edge there is none.
    let one_line = if dr == 0 { r.width() == 1 } else { r.height() == 1 };
    if one_line {
        let edge = match (dr, dc) {
            (1, _) if r.start.row == 0 => Some("above row 1"),
            (-1, _) if r.end.row + 1 >= MAX_ROWS => Some("below the last row"),
            (_, 1) if r.start.col == 0 => Some("before column A"),
            (_, -1) if r.end.col + 1 >= MAX_COLS => Some("after the last column"),
            _ => None,
        };
        if let Some(edge) = edge {
            return Err(EngineError::Other(format!("Nothing was filled: there are no cells {edge} to take from.")));
        }
        match (dr, dc) {
            (1, _) => r.start.row -= 1,
            (-1, _) => r.end.row += 1,
            (_, 1) => r.start.col -= 1,
            _ => r.end.col += 1,
        }
    }
    // Whole rows or columns fill only where the sheet has content (nothing on an empty sheet), and one of them as far as
    // the two have any.
    if r.is_full_cols() || r.is_full_rows() {
        match s.doc()?.wb.sheet(sheet).and_then(|sh| sh.used_range()).and_then(|u| r.intersection(&u)) {
            Some(u) if one_line && dr != 0 => (r.start.col, r.end.col) = (u.start.col, u.end.col),
            Some(u) if one_line => (r.start.row, r.end.row) = (u.start.row, u.end.row),
            Some(u) => r = u,
            None => return Ok(Json::Null),
        }
    }
    if r.count() > 5_000_000 {
        return Err(bad("edit.fill", "range too large"));
    }
    let src = if dr == 1 {
        RangeRef::new(r.start, CellRef::new(r.start.row, r.end.col))
    } else if dr == -1 {
        RangeRef::new(CellRef::new(r.end.row, r.start.col), r.end)
    } else if dc == 1 {
        RangeRef::new(r.start, CellRef::new(r.end.row, r.start.col))
    } else {
        RangeRef::new(CellRef::new(r.start.row, r.end.col), r.end)
    };
    edit(s, |cx| {
        crate::fill::fill(cx, sheet, src, r, crate::fill::FillMode::Copy)?;
        Ok(Json::Null)
    })
}

fn auto_fill(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    // The cells alone: the sheet is the one the call acts on, and a range that is not read as one is
    // refused, never replaced by the selection.
    let cells = |key: &str| match p.get(key).filter(|given| !given.is_null()) {
        None => Ok(None),
        Some(given) => given.as_str().and_then(RangeRef::parse).map(Some).ok_or_else(|| {
            bad("edit.autoFill", format!("`{key}` is {given}: give the cells alone, such as \"D3:D9\"; they are on the sheet the step's `at` names"))
        }),
    };
    let src = cells("source")?.map_or_else(|| target_range(s, p), Ok)?;
    let Some(target) = cells("target")? else { return Err(bad("edit.autoFill", "missing `target`")) };
    use crate::fill::FillMode;
    let mode = word_param(
        "edit.autoFill",
        p,
        "mode",
        &[
            ("series", FillMode::Series),
            ("extend", FillMode::Extend),
            ("copy", FillMode::Copy),
            ("formats", FillMode::Formats),
            ("values", FillMode::ValuesOnly),
        ],
        FillMode::Series,
    )?;
    if target.count() > 5_000_000 || src.count() > 5_000_000 {
        return Err(bad("edit.autoFill", "range too large"));
    }
    edit(s, |cx| {
        crate::fill::fill(cx, sheet, src, target, mode)?;
        *cx.sel = crate::Selection { active: src.start, anchor: src.start, ranges: vec![target.union(&src)] };
        Ok(Json::Null)
    })
}

fn fill_series(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let r = target_range(s, p)?;
    let rows =
        word_param("edit.fillSeries", p, "direction", &[("rows", Some(true)), ("columns", Some(false))], None)?.unwrap_or(r.width() > r.height());
    let kind = str_param(p, "kind").unwrap_or("linear").to_string();
    if !matches!(kind.as_str(), "linear" | "growth" | "date" | "autofill") {
        return Err(bad("edit.fillSeries", format!("unknown series kind `{kind}`: `kind` is linear, growth, date or autofill")));
    }
    let step = f64_param(p, "step").unwrap_or(1.0);
    let stop = f64_param(p, "stop");
    let unit = word_param("edit.fillSeries", p, "dateUnit", &[("day", "day"), ("weekday", "weekday"), ("month", "month"), ("year", "year")], "day")?
        .to_string();
    edit(s, |cx| {
        crate::fill::series(cx, sheet, r, rows, &kind, step, stop, &unit)?;
        Ok(Json::Null)
    })
}

fn smart_fill(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let r = target_range(s, p)?;
    let n = edit(s, |cx| crate::fill::smart_fill(cx, sheet, r.start))?;
    if n == 0 {
        return Err(EngineError::Other(
            "We looked at all the data next to your selection and didn't see a pattern for filling in values for you.".into(),
        ));
    }
    Ok(json!({"filled": n}))
}

// ---------------------------------------------------------------- find & replace

pub fn matches(hay: &str, what: &str, case: bool, whole: bool) -> bool {
    let (h, w) = if case { (hay.to_string(), what.to_string()) } else { (hay.to_lowercase(), what.to_lowercase()) };
    let has_wild = w.contains(['*', '?']);
    if has_wild {
        let pat = if whole { w } else { format!("*{w}*") };
        return wildcard(&h, &pat);
    }
    if whole { h == w } else { h.contains(&w) }
}

/// Whether a character is part of a word (Whole Word: a match has none of them on either side).
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Non-overlapping literal matches, in byte offsets of the original cell. Lowercase text can
/// grow and shrink in the same string, so even equal total byte lengths cannot be relied on.
fn literal_matches(hay: &str, what: &str, case: bool, word: bool) -> Vec<(usize, usize)> {
    let (h, w) = if case { (hay.to_string(), what.to_string()) } else { (hay.to_lowercase(), what.to_lowercase()) };
    let mut out = Vec::new();
    if w.is_empty() {
        return out;
    }
    if !h.contains(&w) {
        return out;
    }
    let mut offsets = Vec::new();
    if !case && !hay.is_ascii() {
        let mut lower = 0;
        for (original, ch) in hay.char_indices() {
            offsets.push((lower, original));
            lower += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        }
        offsets.push((lower, hay.len()));
    }
    let original = |pos| {
        if offsets.is_empty() { Some(pos) } else { offsets.binary_search_by_key(&pos, |&(lower, _)| lower).ok().map(|i| offsets[i].1) }
    };
    let mut from = 0;
    while let Some(pos) = h.get(from..).and_then(|rest| rest.find(&w)) {
        let (a, b) = (from + pos, from + pos + w.len());
        if let (Some(start), Some(end)) = (original(a), original(b))
            && (!word
                || (!hay.get(..start).and_then(|t| t.chars().next_back()).is_some_and(word_char)
                    && !hay.get(end..).and_then(|t| t.chars().next()).is_some_and(word_char)))
        {
            out.push((start, end));
            from = b;
        } else {
            // A rejected candidate can overlap the next whole word.
            from = a + w.chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// How a Find or Replace call matches a cell's text: its words, and the options it gives or the
/// session's (Find Options).
#[derive(Clone, PartialEq)]
struct FindQuery {
    text: String,
    case: bool,
    word: bool,
    cell: bool,
    values: bool,
    by_cols: bool,
    workbook: bool,
}

impl FindQuery {
    fn of(s: &Session, p: &Json, cmd: &str) -> Result<FindQuery> {
        let text = text_or_empty(cmd, p, "text")?.to_string();
        if text.is_empty() {
            return Err(bad(cmd, "missing `text`"));
        }
        let kept = s.last_find.as_ref().and_then(|last| last.get("options")).cloned().unwrap_or(Json::Null);
        let flag = |key: &str| bool_param(p, key).or_else(|| bool_param(&kept, key)).unwrap_or(false);
        let named = |key: &str, value: &str| str_param(p, key).or_else(|| str_param(&kept, key)) == Some(value);
        Ok(FindQuery {
            text,
            case: bool_param(p, "matchCase").unwrap_or(false),
            word: bool_param(p, "wholeWord").unwrap_or(false),
            cell: flag("wholeCell"),
            values: named("lookIn", "values"),
            by_cols: flag("byColumns"),
            workbook: named("within", "workbook"),
        })
    }

    fn hit(&self, text: &str) -> bool {
        if !self.cell && !self.text.contains(['*', '?']) && (self.word || (!self.case && !text.is_ascii())) {
            return !literal_matches(text, &self.text, self.case, self.word).is_empty();
        }
        matches(text, &self.text, self.case, self.cell)
    }

    /// `text` with every match replaced by `with`.
    fn replaced(&self, text: &str, with: &str) -> String {
        if self.cell {
            return with.to_string();
        }
        if self.word && !self.text.contains(['*', '?']) {
            return replace_spans(text, with, literal_matches(text, &self.text, self.case, true));
        }
        if self.case { text.replace(&self.text, with) } else { replace_ci(text, &self.text, with) }
    }

    fn key(&self) -> Json {
        json!([self.text, self.case, self.word, self.cell, self.values, self.by_cols, self.workbook])
    }

    /// Every cell that matches, in search order (by rows, or by columns), sheet by sheet.
    fn hits(&self, d: &crate::DocState) -> Vec<(usize, CellRef, String)> {
        let sheets: Vec<usize> = if self.workbook { (0..d.wb.sheets.len()).collect() } else { vec![d.wb.active_sheet] };
        let mut hits = Vec::new();
        for si in sheets {
            let Some(sh) = d.wb.sheet(si) else { continue };
            let mut cells: Vec<(CellRef, String)> = sh
                .cells
                .iter()
                .filter_map(|(c, cell)| {
                    let text = if self.values || cell.formula.is_none() || crate::display::formula_hidden(&d.wb, sh, c) {
                        crate::display::cell_text(&d.wb, sh, c)
                    } else {
                        cell.input_text()
                    };
                    self.hit(&text).then_some((c, text))
                })
                .collect();
            if self.by_cols {
                cells.sort_by_key(|(c, _)| (c.col, c.row));
            }
            hits.extend(cells.into_iter().map(|(c, t)| (si, c, t)));
        }
        hits
    }

    fn order(&self, si: usize, c: CellRef) -> (usize, u32, u32) {
        if self.by_cols { (si, c.col, c.row) } else { (si, c.row, c.col) }
    }
}

/// `edit.find`: the next cell that matches after the active cell, round to the first; `backward`
/// the one before it, round to the last. A search starts at the active cell itself unless the
/// active cell is the match the last one showed: typing the text finds the first match from there,
/// and Find Next (its match still the active cell) goes on to the next. Answers how many cells match and which of them is shown
/// (`count`, `current`, from 1; none: `count` 0); `all` lists them instead.
fn find(s: &mut Session, p: &Json) -> Result<Json> {
    let q = FindQuery::of(s, p, "edit.find")?;
    let options = s.last_find.as_ref().and_then(|last| last.get("options")).cloned();
    let last = s.last_find.as_ref().and_then(|last| Some((last.get("key")?.clone(), last.get("hit")?.clone())));
    let d = s.doc()?;
    let hits = q.hits(d);
    let all = bool_param(p, "all").unwrap_or(false);
    if all {
        if hits.is_empty() {
            return Err(EngineError::NothingFound(format!("We couldn't find what you were looking for: {}", q.text)));
        }
        let list: Vec<Json> =
            hits.iter().map(|(si, c, t)| json!({"sheet": d.wb.sheet(*si).map(|s| s.name.clone()), "cell": c.a1(), "value": t})).collect();
        return Ok(json!({"count": list.len(), "results": list}));
    }
    let cur = (d.wb.active_sheet, d.selection.active);
    let here = q.order(cur.0, cur.1);
    // Find goes on past the match it showed last while that is the active cell, whatever the options
    // now (Enter, Shift+Enter, Find Next after Find Previous); a longer text typed after it is the
    // same search narrowed, which may still match the active cell.
    let narrowed = |key: &Json| key.get(0).and_then(Json::as_str).is_some_and(|before| q.text.len() > before.len() && q.text.starts_with(before));
    let again = last.is_some_and(|(key, hit)| !narrowed(&key) && hit == json!([cur.0, cur.1.row, cur.1.col]));
    let next = if bool_param(p, "backward").unwrap_or(false) {
        hits.iter().rposition(|(si, c, _)| q.order(*si, *c) < here).or_else(|| hits.len().checked_sub(1))
    } else if again {
        hits.iter().position(|(si, c, _)| q.order(*si, *c) > here).or_else(|| (!hits.is_empty()).then_some(0))
    } else {
        hits.iter().position(|(si, c, _)| q.order(*si, *c) >= here).or_else(|| (!hits.is_empty()).then_some(0))
    };
    let count = hits.len();
    let found = next.and_then(|i| hits.get(i).cloned().map(|hit| (i, hit)));
    let mut kept = json!({"key": q.key()});
    if let Some(options) = options {
        kept["options"] = options;
    }
    let Some((index, (si, c, t))) = found else {
        s.last_find = Some(kept);
        return Ok(json!({"count": 0, "current": 0}));
    };
    kept["hit"] = json!([si, c.row, c.col]);
    s.last_find = Some(kept);
    let dd = s.doc_mut()?;
    dd.wb_switch_sheet(si);
    dd.selection = crate::Selection::at(c);
    Ok(json!({"cell": c.a1(), "sheet": si, "value": t, "count": count, "current": index + 1}))
}

/// `edit.replace`: with `all`, every match in one undo step; else the active cell's match, and
/// then the next match is found (as Find Next does), so pressing Replace again goes on. Answers
/// how many cells changed (`replaced`), and the matches left (`count`, `current`).
fn replace(s: &mut Session, p: &Json) -> Result<Json> {
    let q = FindQuery::of(s, p, "edit.replace")?;
    let with = text_or_empty("edit.replace", p, "replacement")?.to_string();
    let all = bool_param(p, "all").unwrap_or(false);
    let active = s.doc()?.selection.active;
    // The matches, worked out first: with none (nothing matches, or Replace's active cell does
    // not), the workbook and the undo history stay as they were.
    let d = s.doc()?;
    let sheets: Vec<usize> = if all && q.workbook { (0..d.wb.sheets.len()).collect() } else { vec![d.wb.active_sheet] };
    let mut planned: Vec<(usize, CellRef, String)> = Vec::new();
    for si in sheets {
        let Some(sh) = d.wb.sheet(si) else { continue };
        for (c, _) in sh.cells.iter() {
            if !all && c != active {
                continue;
            }
            let text = sh.input_text(c);
            if !q.hit(&text) {
                continue;
            }
            planned.push((si, c, q.replaced(&text, &with)));
        }
    }
    let n = if planned.is_empty() {
        0
    } else {
        edit(s, |cx| {
            let mut n = 0;
            for (si, c, new) in planned {
                let cell = input_or_text(&new, si, c, &mut cx.wb);
                let sh = cx.sheet_mut(si)?;
                let cell = keep_runs(sh.cells.get(c), cell);
                match cell {
                    Some(cell) => sh.set_cell(c, cell),
                    None => {
                        sh.remove_cell(c);
                    }
                }
                cx.touch(si, c);
                n += 1;
            }
            Ok(n)
        })?
    };
    let mut out = if all {
        let left = q.hits(s.doc()?).len();
        json!({"count": left, "current": 0, "all": true})
    } else {
        // Replace goes on to the next match, as Find Next does.
        let mut find = p.clone();
        if let Some(map) = find.as_object_mut() {
            map.remove("replacement");
            map.remove("all");
        }
        find_from(s, &find)?
    };
    out["replaced"] = json!(n);
    Ok(out)
}

/// Find Next for Replace: a new search from the cell after the active one.
fn find_from(s: &mut Session, p: &Json) -> Result<Json> {
    let q = FindQuery::of(s, p, "edit.replace")?;
    let d = s.doc()?;
    let at = (d.wb.active_sheet, d.selection.active);
    // The search is the last one with its match at the active cell: Find goes on past it.
    let options = s.last_find.as_ref().and_then(|last| last.get("options")).cloned();
    let mut kept = json!({"key": q.key(), "hit": [at.0, at.1.row, at.1.col]});
    if let Some(options) = options {
        kept["options"] = options;
    }
    s.last_find = Some(kept);
    find(s, p)
}

/// `edit.findOptions`: where Find and Replace look and how they match when a call does not say
/// (Within, Search, Look in, Match entire cell contents); answers the options now.
fn find_options(s: &mut Session, p: &Json) -> Result<Json> {
    let mut options = s.last_find.as_ref().and_then(|last| last.get("options")).cloned().unwrap_or_else(|| json!({}));
    for (key, allowed) in [("within", &["sheet", "workbook"][..]), ("lookIn", &["formulas", "values"][..])] {
        if let Some(value) = p.get(key) {
            let text = value
                .as_str()
                .filter(|text| allowed.contains(text))
                .ok_or_else(|| bad("edit.findOptions", format!("`{key}` is {}", allowed.join(" or "))))?;
            options[key] = json!(text);
        }
    }
    for key in ["byColumns", "wholeCell"] {
        if let Some(value) = p.get(key) {
            options[key] = json!(value.as_bool().ok_or_else(|| bad("edit.findOptions", format!("`{key}` is true or false")))?);
        }
    }
    let mut last = s.last_find.clone().unwrap_or_else(|| json!({}));
    last["options"] = options.clone();
    s.last_find = Some(last);
    Ok(json!({
        "within": str_param(&options, "within").unwrap_or("sheet"),
        "lookIn": str_param(&options, "lookIn").unwrap_or("formulas"),
        "byColumns": bool_param(&options, "byColumns").unwrap_or(false),
        "wholeCell": bool_param(&options, "wholeCell").unwrap_or(false),
    }))
}

fn replace_ci(text: &str, what: &str, with: &str) -> String {
    replace_spans(text, with, literal_matches(text, what, false, false))
}

fn replace_spans(text: &str, with: &str, spans: Vec<(usize, usize)>) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (start, end) in spans {
        out.push_str(&text[at..start]);
        out.push_str(with);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

// ---------------------------------------------------------------- format painter

fn painter_state(s: &Session) -> Json {
    json!({"active": s.format_painter.is_some(), "sticky": s.format_painter.as_ref().is_some_and(|p| p.3)})
}

/// The format painter (Home › Clipboard): picks up the formats of the selection (its cell styles
/// and the merged areas in it), and paints them on the range clicked or dragged over: a single
/// cell takes the source's size, a larger range repeats the source over it, a
/// smaller one takes its part. Values, formulas, comments, links, conditional formats, validation,
/// row heights and column widths stay as they are. Once (a click on the button) the painter is put
/// down after one paint; sticky (a double-click) it stays up until cancelled.
fn format_painter(s: &mut Session, p: &Json) -> Result<Json> {
    if bool_param(p, "cancel") == Some(true) {
        s.format_painter = None;
        return Ok(painter_state(s));
    }
    if let Some(apply) = p.get("apply") {
        let dest = apply.as_str().and_then(RangeRef::parse).ok_or_else(|| bad("edit.formatPainter", "`apply` is a range such as \"C3:D4\""))?;
        let Some((wb, sheet, src, sticky)) = s.format_painter.clone() else { return Err(EngineError::Other("Pick up a format first.".into())) };
        paint_formats(s, &wb, sheet, src, dest)?;
        if !sticky {
            s.format_painter = None;
        }
        return Ok(painter_state(s));
    }
    let sticky = bool_param(p, "sticky");
    // A second click on the button puts the painter down.
    if s.format_painter.is_some() && sticky.is_none() {
        s.format_painter = None;
        return Ok(painter_state(s));
    }
    let d = s.doc()?;
    let mut src = d.selection.current();
    // A merged area is picked up whole.
    if let Some(sh) = d.wb.active() {
        loop {
            let grown = sh.merges.iter().filter(|m| m.intersects(&src)).fold(src, |r, m| r.union(m));
            if grown == src {
                break;
            }
            src = grown;
        }
    }
    s.format_painter = Some((d.wb.clone(), d.wb.active_sheet, src, sticky.unwrap_or(false)));
    Ok(painter_state(s))
}

/// The most cells one paint restyles cell by cell.
const PAINT_CELLS: u64 = 2_000_000;

fn paint_formats(s: &mut Session, wb: &std::sync::Arc<kition_sheet_model::Workbook>, sheet: usize, src: RangeRef, dest: RangeRef) -> Result<()> {
    let dest_sheet = s.doc()?.wb.active_sheet;
    if s.doc()?.wb.sheet(dest_sheet).is_some_and(|sh| sh.protection.as_ref().is_some_and(|pr| !pr.format_cells)) {
        return Err(EngineError::Other("The cell or chart you're trying to change is on a protected sheet.".into()));
    }
    let same = std::sync::Arc::ptr_eq(wb, &s.doc()?.wb) || s.doc()?.wb.styles == wb.styles;
    let Some(src_sheet) = wb.sheet(sheet).cloned() else { return Err(EngineError::Other("The sheet the format was picked up on is gone.".into())) };
    let (h, w) = (src.height().max(1), src.width().max(1));
    let lines = dest.is_full_rows() || dest.is_full_cols();
    // A single cell (or the merged area clicked) takes the source's size.
    let dest = if lines {
        dest
    } else {
        let merged = s.doc()?.wb.sheet(dest_sheet).and_then(|sh| sh.merge_at(dest.start)).filter(|m| *m == dest);
        if dest.is_single() || merged.is_some() { RangeRef::new(dest.start, dest.start.offset_clamped(h as i64 - 1, w as i64 - 1)) } else { dest }
    };
    if !lines && dest.count() > PAINT_CELLS {
        return Err(bad("edit.formatPainter", "the range is too large to paint cell by cell"));
    }
    let source_of = move |c: CellRef| {
        CellRef::new(src.start.row + (c.row.saturating_sub(dest.start.row)) % h, src.start.col + (c.col.saturating_sub(dest.start.col)) % w)
    };
    let left_out = super::data::left_out(&s.doc()?.wb, dest_sheet, &[dest]);
    edit(s, |cx| {
        let mut styles: std::collections::HashMap<StyleId, StyleId> = std::collections::HashMap::new();
        let mut map = |cx: &mut Ctx<'_>, st: StyleId| -> StyleId {
            if same {
                return st;
            }
            *styles.entry(st).or_insert_with(|| cx.wb.styles.intern(wb.styles.get(st).clone()))
        };
        let restyle = |cx: &mut Ctx<'_>, c: CellRef, new: StyleId| -> Result<()> {
            let old = cx.wb.sheet(dest_sheet).map(|sh| sh.style_id(c)).unwrap_or_default();
            // A checkbox is the cell's content: the painter neither brings one nor takes one away.
            let new = cx.wb.styles.keep_checkbox(old, new);
            if old != new {
                crate::cmd::format::restyle_runs(cx, dest_sheet, c, old, new)?;
                cx.sheet_mut(dest_sheet)?.set_style(c, new);
                cx.touch(dest_sheet, c);
            }
            Ok(())
        };
        if lines {
            // Whole rows or columns: the lines' own format, and the cells already in them.
            let rows = dest.is_full_rows() && !dest.is_full_cols();
            let (first, last) = if rows { (dest.start.row, dest.end.row) } else { (dest.start.col, dest.end.col) };
            for line in first..=last {
                let from = if rows { CellRef::new(line, src.start.col) } else { CellRef::new(src.start.row, line) };
                let src_cell = if rows {
                    CellRef::new(src.start.row + (line - first) % h, from.col)
                } else {
                    CellRef::new(from.row, src.start.col + (line - first) % w)
                };
                let st = map(cx, src_sheet.style_id(src_cell));
                let st = cx.wb.styles.with_checkbox(st, false);
                let sh = cx.sheet_mut(dest_sheet)?;
                let infos = if rows { &mut sh.rows } else { &mut sh.cols };
                infos.entry(line).or_default().style = Some(st);
            }
            let cells: Vec<CellRef> = cx.wb.sheet(dest_sheet).map(|sh| sh.cells.iter_range(dest).map(|(c, _)| c).collect()).unwrap_or_default();
            for c in cells {
                let st = map(cx, src_sheet.style_id(source_of(c)));
                restyle(cx, c, st)?;
            }
        } else {
            // Merged areas in the way come apart; the source's merged areas are repeated.
            let sh = cx.sheet_mut(dest_sheet)?;
            sh.merges.retain(|m| !m.intersects(&dest));
            for c in dest.iter() {
                if left_out.contains(&c.row) {
                    continue;
                }
                // A cell of a table gives the look its table style shows: its fill,
                // colours and borders are painted as the target's own format.
                let from = source_of(c);
                let st = match src_sheet.table_at(from) {
                    Some(t) => cx.wb.styles.intern(crate::tables::table_cell_style(wb, sheet, t, from)),
                    None => map(cx, src_sheet.style_id(from)),
                };
                restyle(cx, c, st)?;
            }
            let mut merges = Vec::new();
            for m in src_sheet.merges.iter().filter(|m| src.contains(m.start) && src.contains(m.end)) {
                let (dr, dc) = (m.start.row - src.start.row, m.start.col - src.start.col);
                let mut row = dest.start.row;
                while row <= dest.end.row {
                    let mut col = dest.start.col;
                    while col <= dest.end.col {
                        let start = CellRef::new(row + dr, col + dc);
                        let end = start.offset_clamped(i64::from(m.height()) - 1, i64::from(m.width()) - 1);
                        let placed = RangeRef::new(start, end);
                        if dest.contains(placed.start) && dest.contains(placed.end) {
                            merges.push(placed);
                        }
                        col = col.saturating_add(w);
                        if col == u32::MAX {
                            break;
                        }
                    }
                    row = row.saturating_add(h);
                    if row == u32::MAX {
                        break;
                    }
                }
            }
            cx.sheet_mut(dest_sheet)?.merges.extend(merges);
            if dest.height() <= 100_000 {
                cx.fit_rows.extend((dest.start.row..=dest.end.row).map(|row| (dest_sheet, row)));
            }
        }
        cx.structural = true;
        *cx.sel = crate::Selection::range(dest);
        Ok(())
    })
}

/// Most cells a drag moves at once (whole rows and columns count their used cells only).
const MOVE_MAX_CELLS: u64 = 4_000_000;

/// A drag of the selection's border, as one step: a move is a cut and a paste at
/// `to` (formulas elsewhere follow the cells), with the block's merged areas, notes, links,
/// conditional formats, validation and tables moved along; `copy` pastes a copy instead; `insert`
/// first makes room at `to` (Insert Cut Cells): the cells there move down or right, and the cells
/// left behind close up. Whole rows and columns keep their heights and widths.
fn move_cells(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "edit.moveCells";
    let sheet = s.doc()?.wb.active_sheet;
    if target_sheet(s, p)? != sheet || sheet_of(s, p, "from")? != sheet || sheet_of(s, p, "to")? != sheet {
        return Err(bad(CMD, "cells move on the active sheet"));
    }
    let from = match str_param(p, "from") {
        Some(text) => RangeRef::parse(split_sheet(text).1).ok_or_else(|| bad(CMD, format!("not a range: `{text}`")))?,
        None => {
            let d = s.doc()?;
            if d.selection.ranges.len() > 1 {
                return Err(EngineError::Other("This action won't work on multiple selections.".into()));
            }
            d.selection.current()
        }
    };
    let rows = from.is_full_rows() && !from.is_full_cols();
    let cols = from.is_full_cols() && !from.is_full_rows();
    if from.is_full_rows() && from.is_full_cols() {
        return Err(bad(CMD, "the whole sheet can't be moved"));
    }
    let to = str_param(p, "to").ok_or_else(|| bad(CMD, "missing `to`"))?;
    let to = super::cell_in(to).ok_or_else(|| bad(CMD, format!("not a cell: `{to}`")))?;
    let to = if rows {
        CellRef::new(to.row, 0)
    } else if cols {
        CellRef::new(0, to.col)
    } else {
        to
    };
    let copy = bool_param(p, "copy").unwrap_or(false);
    let insert = match str_param(p, "insert") {
        None => None,
        Some("down") => Some(kition_sheet_formula::adjust::Axis::Rows),
        Some("right") => Some(kition_sheet_formula::adjust::Axis::Cols),
        Some(other) => return Err(bad(CMD, format!("`insert` is down or right, not `{other}`"))),
    };
    // Whole lines make room as lines.
    let insert = match insert {
        Some(_) if rows => Some(kition_sheet_formula::adjust::Axis::Rows),
        Some(_) if cols => Some(kition_sheet_formula::adjust::Axis::Cols),
        other => other,
    };
    let (h, w) = (from.height(), from.width());
    if to.offset(i64::from(h) - 1, i64::from(w) - 1).is_none() {
        return Err(EngineError::Other("The cells can't be moved past the edge of the sheet.".into()));
    }
    let used = s.doc()?.wb.sheet(sheet).and_then(|sh| sh.used_range());
    let cells = if rows || cols { used.and_then(|u| u.intersection(&from)).map_or(0, |r| r.count()) } else { from.count() };
    if cells > MOVE_MAX_CELLS {
        return Err(EngineError::Other("The selection is too large to move.".into()));
    }
    // Nothing moves onto itself.
    if to == from.start && insert.is_none() {
        return Ok(json!({"range": from.a1()}));
    }
    let landed = super::all_or_none(s, |s| match insert {
        None => {
            move_block(s, sheet, from, to, copy, rows, cols)?;
            Ok(RangeRef::new(to, to.offset_clamped(i64::from(h) - 1, i64::from(w) - 1)))
        }
        Some(axis) => insert_block(s, sheet, from, to, copy, axis, rows, cols),
    })?;
    // The block lands selected; a drag ends copy mode.
    let range = if rows {
        RangeRef::rows(landed.start.row, landed.end.row)
    } else if cols {
        RangeRef::cols(landed.start.col, landed.end.col)
    } else {
        landed
    };
    s.clipboard = None;
    if let Ok(d) = s.doc_mut() {
        d.selection = crate::Selection { active: range.start, anchor: range.start, ranges: vec![range] };
    }
    Ok(json!({"range": range.a1()}))
}

/// How often a copy of `h` by `w` cells is repeated down and to the right over the selection `sel`,
/// when that is a multiple of its size. It is not repeated the way in which a merged area that it brings
/// (`brought`) goes on past the last copied value: the next cells would lie under it.
fn tiles(clip: &Clipboard, sel: RangeRef, h: u32, w: u32, brought: &[RangeRef]) -> (u32, u32) {
    if sel.is_full_cols() || sel.is_full_rows() || sel.count() > 4_000_000 || !sel.height().is_multiple_of(h) || !sel.width().is_multiple_of(w) {
        return (1, 1);
    }
    let down = if brought.iter().any(|m| m.end.row > clip.range.end.row) { 1 } else { sel.height() / h };
    let right = if brought.iter().any(|m| m.end.col > clip.range.end.col) { 1 } else { sel.width() / w };
    (down, right)
}

/// The merged areas that a paste of `clip` brings: those of its cells, and of whole rows and columns also those past
/// the last value.
fn brought_merges(clip: &Clipboard) -> Vec<RangeRef> {
    let merges = clip.wb.sheet(clip.sheet).map_or(&[][..], |sheet| &sheet.merges);
    merges.iter().filter(|m| clip.whole.contains_range(m)).copied().collect()
}

/// The cells past the last value of the whole rows or columns that `clip` took from `sheet` which have a note, a
/// thread or a link: cut, they move with the others.
fn past_the_values(clip: &Clipboard, sheet: &kition_sheet_model::Sheet) -> std::collections::BTreeSet<CellRef> {
    let past = |c: &CellRef| clip.whole.contains(*c) && !clip.range.contains(*c);
    sheet.comments.keys().chain(sheet.hyperlinks.keys()).copied().filter(past).collect()
}

/// Where `cell` lands when the cell at `from` is pasted at `to`, turned with `transpose`; `None` past the edge of
/// the sheet.
fn landing(from: CellRef, to: CellRef, transpose: bool, cell: CellRef) -> Option<CellRef> {
    let (rows, cols) = (i64::from(cell.row) - i64::from(from.row), i64::from(cell.col) - i64::from(from.col));
    if transpose { to.offset(cols, rows) } else { to.offset(rows, cols) }
}

/// The most merged areas one paste repeats; past it only the first repeat has them.
const MAX_REPEATED_MERGES: usize = 50_000;

/// Where merged areas of cells copied from `from` land in every repeat (`tiles` down and to the right,
/// each `size` rows and columns) of a paste at `to`.
fn tiled_merges(merges: &[RangeRef], from: CellRef, to: CellRef, tiles: (u32, u32), size: (u32, u32)) -> Vec<RangeRef> {
    let count = (tiles.0 as usize).saturating_mul(tiles.1 as usize).saturating_mul(merges.len());
    let tiles = if count > MAX_REPEATED_MERGES { (1, 1) } else { tiles };
    let mut all = Vec::new();
    for down in 0..tiles.0 {
        for right in 0..tiles.1 {
            let rows = i64::from(to.row) - i64::from(from.row) + i64::from(down * size.0);
            let cols = i64::from(to.col) - i64::from(from.col) + i64::from(right * size.1);
            all.extend(merges.iter().filter_map(|m| Some(RangeRef::new(m.start.offset(rows, cols)?, m.end.offset(rows, cols)?))));
        }
    }
    all
}

/// Where the merged areas wholly inside `from` land when its top-left goes to `to`.
pub fn landed_merges(sh: &kition_sheet_model::Sheet, from: RangeRef, to: CellRef) -> Vec<RangeRef> {
    let (rows, cols) = (i64::from(to.row) - i64::from(from.start.row), i64::from(to.col) - i64::from(from.start.col));
    let lands = |m: &RangeRef| Some(RangeRef::new(m.start.offset(rows, cols)?, m.end.offset(rows, cols)?));
    sh.merges.iter().filter(|m| from.contains_range(m)).filter_map(lands).collect()
}

/// The merged areas that go when `from` is moved or copied to `to`, as they are before it: those that
/// an area which comes along lands on, once `insert` (`down`, `right`) has made room there.
pub fn replaced_merges(sh: &kition_sheet_model::Sheet, from: RangeRef, to: CellRef, copy: bool, insert: Option<&str>) -> Vec<RangeRef> {
    use kition_sheet_formula::adjust::{Axis, Edit, adjust_range};
    let (h, w) = (from.height(), from.width());
    let room = RangeRef::new(to, to.offset_clamped(i64::from(h) - 1, i64::from(w) - 1));
    let made = insert.map(|insert| {
        if from.is_full_rows() {
            Edit::Insert { axis: Axis::Rows, at: to.row, count: h }
        } else if from.is_full_cols() {
            Edit::Insert { axis: Axis::Cols, at: to.col, count: w }
        } else {
            Edit::InsertCells { axis: if insert == "right" { Axis::Cols } else { Axis::Rows }, range: room }
        }
    });
    let after = |r: RangeRef| made.as_ref().map_or(Some(r), |edit| adjust_range(r, edit));
    // A block that the new cells push along is taken from where it went; one they open stays.
    let source = after(from).filter(|r| (r.height(), r.width()) == (h, w)).unwrap_or(from);
    let now: Vec<(RangeRef, RangeRef)> = sh.merges.iter().filter_map(|m| Some((*m, after(*m)?))).collect();
    let (rows, cols) = (i64::from(to.row) - i64::from(source.start.row), i64::from(to.col) - i64::from(source.start.col));
    let lands = |m: &RangeRef| Some(RangeRef::new(m.start.offset(rows, cols)?, m.end.offset(rows, cols)?));
    let landed: Vec<RangeRef> = now.iter().filter(|(_, m)| source.contains_range(m)).filter_map(|(_, m)| lands(m)).collect();
    let goes = |m: &RangeRef| (copy || !source.contains_range(m)) && landed.iter().any(|new| new.intersects(m));
    now.iter().filter(|(_, m)| goes(m)).map(|(before, _)| *before).collect()
}

/// Moves (or copies) `from` so its top-left is at `to`, overwriting what is there.
fn move_block(s: &mut Session, sheet: usize, from: RangeRef, to: CellRef, copy: bool, rows: bool, cols: bool) -> Result<()> {
    let delta = (i64::from(to.row) - i64::from(from.start.row), i64::from(to.col) - i64::from(from.start.col));
    let lines: Vec<(u32, Option<kition_sheet_model::LineInfo>)> = {
        let sh = s.doc()?.wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
        if rows {
            (from.start.row..=from.end.row).map(|r| (r, sh.rows.get(&r).copied())).collect()
        } else if cols {
            (from.start.col..=from.end.col).map(|c| (c, sh.cols.get(&c).copied())).collect()
        } else {
            vec![]
        }
    };
    let mut came = Vec::new();
    if !copy {
        // What belongs to the block's cells goes with it: merged areas, notes, links, conditional
        // formats, validation, tables (the ranges wholly inside it).
        let e = kition_sheet_formula::adjust::Edit::Move { from, to_row: to.row, to_col: to.col };
        edit(s, |cx| {
            let sh = cx.sheet_mut(sheet)?;
            // A merged area that comes along takes the place of those it lands on, as a paste's does.
            let landed = landed_merges(sh, from, to);
            sh.merges.retain(|m| from.contains_range(m) || !landed.iter().any(|new| new.intersects(m)));
            // A picture in a cell is what the cell holds: the paste below moves it with the value.
            let pictures = sh.cell_pictures.clone();
            super::sheet::shift_cell_features(sh, &e)?;
            sh.cell_pictures = pictures;
            came = landed;
            Ok(())
        })?;
    }
    let saved = s.clipboard.take();
    let pasted =
        copy_impl(s, &json!({ "range": from.a1() }), !copy).and_then(|_| paste_with(s, &json!({ "what": "all", "at": to.a1() }), copy, &came));
    s.clipboard = saved;
    pasted?;
    // Whole rows and columns take their heights (widths) and formats with them.
    if rows || cols {
        edit(s, |cx| {
            let sh = cx.sheet_mut(sheet)?;
            let filters = super::data::filter_scopes(sh);
            let map = if rows { &mut sh.rows } else { &mut sh.cols };
            let shift = if rows { delta.0 } else { delta.1 };
            if !copy {
                for (line, _) in &lines {
                    map.remove(line);
                }
            }
            for (line, info) in &lines {
                let Some(dest) = u32::try_from(i64::from(*line) + shift).ok() else { continue };
                match info {
                    Some(info) => {
                        // A copy beside every filter that hides rows was hidden by none.
                        let hides = |filter: &super::data::FilterScope| !filter.criteria.is_empty();
                        let in_filter = filters.iter().any(|filter| hides(filter) && filter.range.start.row < dest && dest <= filter.range.end.row);
                        let filtered = info.filtered && (!copy || in_filter);
                        map.insert(dest, kition_sheet_model::LineInfo { filtered, ..*info });
                    }
                    None => {
                        map.remove(&dest);
                    }
                }
            }
            cx.structural = true;
            Ok(())
        })?;
    }
    Ok(())
}

/// Shift-drag (Insert Cut Cells): makes room at `to` along `axis`, moves (or copies) the block
/// there, and for a move closes up the place it left. Answers where the block landed.
#[allow(clippy::too_many_arguments)]
fn insert_block(
    s: &mut Session,
    sheet: usize,
    from: RangeRef,
    to: CellRef,
    copy: bool,
    axis: kition_sheet_formula::adjust::Axis,
    rows: bool,
    cols: bool,
) -> Result<RangeRef> {
    use kition_sheet_formula::adjust::Axis;
    let (h, w) = (from.height(), from.width());
    let down = axis == Axis::Rows;
    // The room made at `to`: the block's size, in the destination's columns (rows).
    let room = RangeRef::new(to, to.offset_clamped(i64::from(h) - 1, i64::from(w) - 1));
    // Cells in the room's band at or past `to` move by the block's size; the source too when it
    // lies there. A source only partly in the band would be split.
    let (band_a, band_b, src_a, src_b) = if down {
        (room.start.col, room.end.col, from.start.col, from.end.col)
    } else {
        (room.start.row, room.end.row, from.start.row, from.end.row)
    };
    let in_band = rows || cols || (src_a >= band_a && src_b <= band_b);
    let overlaps = src_b >= band_a && src_a <= band_b;
    let past = if down { from.start.row >= to.row } else { from.start.col >= to.col };
    if !rows && !cols && overlaps && !in_band && (past || !copy) {
        return Err(EngineError::Other("That command cannot be used on overlapping selections.".into()));
    }
    // Dropping the block where it already is changes nothing.
    let aligned = if down { room.start.col == from.start.col } else { room.start.row == from.start.row };
    let (line, first, last) = if down { (to.row, from.start.row, from.end.row) } else { (to.col, from.start.col, from.end.col) };
    if !copy && in_band && aligned && line >= first && line <= last.saturating_add(1) {
        return Ok(from);
    }
    if rows {
        super::sheet::insert_lines(s, &json!({ "rows": format!("{}:{}", to.row + 1, to.row + h) }), Axis::Rows)?;
    } else if cols {
        super::sheet::insert_lines(s, &json!({ "cols": RangeRef::cols(to.col, to.col + w - 1).a1() }), Axis::Cols)?;
    } else {
        super::sheet::insert_cells(s, &json!({ "range": room.a1(), "shift": if down { "down" } else { "right" } }))?;
    }
    let moved = if in_band && past {
        let (dr, dc) = if down { (i64::from(h), 0) } else { (0, i64::from(w)) };
        match (from.start.offset(dr, dc), from.end.offset(dr, dc)) {
            (Some(a), Some(b)) => RangeRef::new(a, b),
            _ => return Err(EngineError::Other("The cells can't be moved past the edge of the sheet.".into())),
        }
    } else {
        from
    };
    let (moved, room) = if rows {
        (RangeRef::rows(moved.start.row, moved.end.row), RangeRef::rows(room.start.row, room.end.row))
    } else if cols {
        (RangeRef::cols(moved.start.col, moved.end.col), RangeRef::cols(room.start.col, room.end.col))
    } else {
        (moved, room)
    };
    move_block(s, sheet, moved, room.start, copy, rows, cols)?;
    if copy {
        return Ok(room);
    }
    // The place the block left closes up.
    if rows {
        super::sheet::delete_lines(s, &json!({ "rows": format!("{}:{}", moved.start.row + 1, moved.end.row + 1) }), Axis::Rows)?;
    } else if cols {
        super::sheet::delete_lines(s, &json!({ "cols": RangeRef::cols(moved.start.col, moved.end.col).a1() }), Axis::Cols)?;
    } else {
        super::sheet::delete_cells(s, &json!({ "range": moved.a1(), "shift": if down { "up" } else { "left" } }))?;
    }
    // The room shifts back when the closed-up place was before it in the band.
    let before = in_band && if down { moved.end.row < room.start.row } else { moved.end.col < room.start.col };
    Ok(if before {
        let (dr, dc) = if down { (-i64::from(h), 0) } else { (0, -i64::from(w)) };
        RangeRef::new(room.start.offset_clamped(dr, dc), room.end.offset_clamped(dr, dc))
    } else {
        room
    })
}

fn begin_edit(s: &mut Session, _: &Json) -> Result<Json> {
    s.ui_requests.push(crate::UiRequest::EditCell(None));
    ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_array_entry() {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({"range": "B2", "values": [[1], [2]]})).unwrap();
        s.execute("cell.set", json!({"cell": "C4", "input": "old"})).unwrap();
        s.execute("select.set", json!({"range": "C2:C4"})).unwrap();
        s.execute("cell.set", json!({"cell": "C2", "input": "=B2:B3*2", "array": true})).unwrap();
        let get = |s: &mut Session, a: &str| s.execute("cell.get", json!({"cell": a})).unwrap();
        assert_eq!(get(&mut s, "C3")["value"], json!(4.0));
        // Past the result the range shows #N/A; the old content of the range is replaced.
        assert_eq!(get(&mut s, "C4")["text"], "#N/A");
        let bar = s.doc().unwrap().wb.active().unwrap().cell(CellRef::parse("C2").unwrap()).map(|c| c.bar_text());
        assert_eq!(bar.as_deref(), Some("{=B2:B3*2}"));
    }

    #[test]
    fn wildcards() {
        assert!(wildcard("hello", "h*o"));
        assert!(wildcard("hello", "h?llo"));
        assert!(!wildcard("hello", "h?lo"));
        assert!(wildcard("a*b", "a~*b"));
        assert!(!wildcard("axb", "a~*b"));
        assert!(wildcard("", "*"));
    }

    #[test]
    fn tsv() {
        assert_eq!(parse_tsv("a\tb\n1\t2\n"), vec![vec!["a", "b"], vec!["1", "2"]]);
        assert_eq!(parse_tsv("\"x\ty\"\tz"), vec![vec!["x\ty", "z"]]);
        assert_eq!(parse_tsv("\"he said \"\"hi\"\"\""), vec![vec!["he said \"hi\""]]);
    }

    #[test]
    fn paste_special_operations_keep_text_errors_and_formulas() {
        let mut s = Session::new();
        s.new_workbook();
        s.execute(
            "range.setValues",
            json!({"range": "A1", "values": [["'123", "Total", "=NA()", "=B3*2", 5], [1, null, null, null, null], [null, 4, null, null, null]]}),
        )
        .unwrap();
        let get = |s: &mut Session, a: &str| s.execute("cell.get", json!({"cell": a})).unwrap();
        assert_eq!(get(&mut s, "A1")["value"], "123");
        s.execute("edit.copy", json!({"range": "A2"})).unwrap();
        s.execute("select.set", json!({"range": "A1:E1"})).unwrap();
        s.execute("edit.pasteSpecial", json!({"what": "values", "operation": "multiply"})).unwrap();
        assert_eq!(get(&mut s, "A1")["value"], json!(123.0));
        assert_eq!(get(&mut s, "B1")["value"], "Total");
        assert_eq!(get(&mut s, "C1")["value"]["error"], "#N/A");
        assert_eq!(get(&mut s, "D1")["formula"], "=(B3*2)*1");
        assert_eq!(get(&mut s, "D1")["value"], json!(8.0));
        assert_eq!(get(&mut s, "E1")["value"], json!(5.0));
    }

    /// Typing a date into a column of the default width widens it,
    /// in the same undo step as the entry; a set width, text, a long number and an entry without
    /// `widen` (an agent's, a paste) leave the column as it is.
    #[test]
    fn a_typed_date_widens_its_column_in_the_same_step() {
        let mut s = Session::new();
        s.new_workbook();
        let width = |s: &Session, col: u32| s.doc().unwrap().wb.active().unwrap().col_width(col);
        let default = width(&s, 0);
        s.execute("cell.set", json!({"cell": "A1", "input": "2026-11-27", "widen": true})).unwrap();
        assert!(width(&s, 0) > default, "the date's column widened: {}", width(&s, 0));
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(width(&s, 0), default, "one undo takes the value and the width back");
        assert_eq!(s.execute("cell.get", json!({"cell": "A1"})).unwrap()["value"], Json::Null);
        s.execute("cell.set", json!({"cell": "B1", "input": "2026-11-27"})).unwrap();
        assert_eq!(width(&s, 1), default, "without widen the column stays");
        s.execute("cell.set", json!({"cell": "C1", "input": "12345678901", "widen": true})).unwrap();
        assert!(width(&s, 2) > default, "11 digits widen");
        s.execute("cell.set", json!({"cell": "D1", "input": "123456789012", "widen": true})).unwrap();
        assert_eq!(width(&s, 3), default, "12 digits stay in scientific notation");
        s.execute("cell.set", json!({"cell": "E1", "input": "1234.56789", "widen": true})).unwrap();
        assert_eq!(width(&s, 4), default, "decimals are shown fewer, not widened");
        s.execute("cell.set", json!({"cell": "F1", "input": "a long piece of text", "widen": true})).unwrap();
        assert_eq!(width(&s, 5), default, "text overflows instead");
        s.execute("column.setWidth", json!({"cols": "G", "width": 30})).unwrap();
        let set = width(&s, 6);
        s.execute("cell.set", json!({"cell": "G1", "input": "2026-11-27", "widen": true})).unwrap();
        assert_eq!(width(&s, 6), set, "a width that was set stays");
        s.execute("cell.set", json!({"cell": "H1", "input": "5", "widen": true})).unwrap();
        assert_eq!(width(&s, 7), default, "what fits changes nothing");
    }

    /// A range with its sheet was "missing", and a source that is no range became the selection.
    #[test]
    fn auto_fill_refuses_a_range_it_does_not_read() {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("cell.set", json!({"cell": "A1", "input": "=B1*2"})).unwrap();
        for (key, params) in
            [("target", json!({"source": "A1", "target": "Sheet1!A1:A3"})), ("source", json!({"source": "A one", "target": "A1:A3"}))]
        {
            let error = s.execute("edit.autoFill", params).unwrap_err().to_string();
            assert!(error.contains(&format!("`{key}` is")) && error.contains("the cells alone"), "{error}");
        }
        s.execute("edit.autoFill", json!({"source": "A1", "target": "A1:A3", "mode": "copy"})).unwrap();
        let wb = &s.doc().unwrap().wb;
        assert_eq!(wb.sheets[0].cell(CellRef::new(2, 0)).unwrap().formula.as_ref().unwrap().text, "B3*2");
    }

    /// Home, Cmd+Home and Cmd+End, Shift extending.
    #[test]
    fn select_move_goes_to_the_row_start_the_first_and_the_last_cell() {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({"range": "B2", "values": [[1, 2], [3, 4]]})).unwrap();
        s.execute("cell.set", json!({"cell": "J61", "input": "x"})).unwrap();
        s.execute("select.set", json!({"range": "G7"})).unwrap();
        let moved = |s: &mut Session, p: Json| s.execute("select.move", p).unwrap();
        assert_eq!(moved(&mut s, json!({"to": "rowStart"}))["selection"], "A7");
        assert_eq!(moved(&mut s, json!({"to": "lastCell"}))["selection"], "J61");
        assert_eq!(moved(&mut s, json!({"to": "sheetStart"}))["selection"], "A1");
        s.execute("select.set", json!({"range": "G7"})).unwrap();
        assert_eq!(moved(&mut s, json!({"to": "rowStart", "extend": true}))["selection"], "A7:G7");
        s.execute("select.set", json!({"range": "B3"})).unwrap();
        let r = moved(&mut s, json!({"to": "lastCell", "extend": true}));
        assert_eq!((r["selection"].as_str(), r["active"].as_str()), (Some("B3:J61"), Some("B3")));
        assert_eq!(moved(&mut s, json!({"to": "sheetStart", "extend": true}))["selection"], "A1:B3");
        assert!(s.execute("select.move", json!({"to": "end"})).is_err());
    }

    /// `range.setValues` writes a rich text and an array formula in the form `cell.get` reads them,
    /// and refuses a formula given as an object without its array, and any other object.
    #[test]
    fn set_values_takes_rich_text_and_array_formulas_as_cell_get_reads_them() {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("range.setValues", json!({"range": "A1", "values": [[1, 2], [3, 4], [5, 6]]})).unwrap();
        let runs = json!([{"text": "Q3 "}, {"text": "up", "font": {"bold": true, "color": {"rgb": "#C00000"}}}]);
        s.execute("range.setValues", json!({"range": "C1", "values": [[{"runs": runs}], [{"formula": "=A1:A3*B1:B3", "array": "C2:C4"}]]})).unwrap();
        let get = |s: &mut Session, a: &str| s.execute("cell.get", json!({"cell": a})).unwrap();
        let rich = get(&mut s, "C1");
        assert_eq!((rich["value"].clone(), rich["runs"][1]["font"]["bold"].clone()), (json!("Q3 up"), json!(true)), "{rich}");
        let array = get(&mut s, "C2");
        assert_eq!((array["formula"].as_str(), array["array"].as_str()), (Some("=A1:A3*B1:B3"), Some("C2:C4")), "{array}");
        assert_eq!(get(&mut s, "C4")["value"], json!(30.0));
        // What cell.get read goes back unchanged.
        s.execute("range.setValues", json!({"range": "E1", "values": [[{"runs": rich["runs"]}]]})).unwrap();
        assert_eq!(get(&mut s, "E1")["runs"], rich["runs"]);
        for (value, says) in [
            (json!({"formula": "=A1"}), "a formula is the string"),
            (json!({"formula": "=A1:A3", "array": "D2:D4"}), "starts where its formula is written"),
            (json!({"text": "x"}), "{runs: [{text, font}]}"),
        ] {
            let e = s.execute("range.setValues", json!({"range": "D1", "values": [[value]]})).unwrap_err().to_string();
            assert!(e.contains(says), "{value}: {e}");
        }
    }

    #[test]
    fn replace_case_insensitive() {
        assert_eq!(replace_ci("Apple apple APPLE", "apple", "pear"), "pear pear pear");
    }
}
