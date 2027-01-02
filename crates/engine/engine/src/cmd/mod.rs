//! The command registry. An id names the object a command acts on and then the action
//! (`format.bold`, `chart.insert`, `row.delete`, `cell.set`, `select.set`), never a ribbon tab:
//! where the ribbon shows a command is its `menu` path.

pub mod chart_spec;
pub mod data;
pub mod draw;
pub mod drawing;
pub mod edit;
pub mod extra;
pub mod file;
pub mod format;
pub mod formulas;
pub mod ink;
pub mod insert;
pub mod inspect;
pub mod lengths;
pub mod pivot;
pub mod print;
pub mod review;
pub mod sheet;
pub mod spelling;
pub mod view;
pub mod whatif;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use kition_sheet_calc::Key;
use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_model::{Cell, CellPicture, LineInfo, Sheet, StyleId, StyleTable, Workbook};
use serde::Serialize;
use serde_json::Value as Json;

use crate::{DocState, EngineError, Result, Selection, Session};

pub type Run = fn(&mut Session, &Json) -> Result<Json>;
/// Whether a command can run, and why not: where the call acts, on the cells it names, else on the
/// selection. A button asks without a call (`null`).
pub type Enabled = fn(&Session, &Json) -> std::result::Result<(), String>;

pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// Ribbon/menu placement, e.g. `["Home", "Font"]`. Empty = not in menus.
    pub menu: &'static [&'static str],
    pub shortcut: Option<&'static str>,
    pub params: &'static str,
    pub enabled: Enabled,
    pub run: Run,
    pub journal: bool,
    pub undoable: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub menu: Vec<&'static str>,
    pub shortcut: Option<&'static str>,
    pub params: &'static str,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<String>,
}

impl CommandSpec {
    pub fn info(&self, s: &Session) -> CommandInfo {
        let e = (self.enabled)(s, &Json::Null);
        CommandInfo {
            id: self.id,
            label: self.label,
            menu: self.menu.to_vec(),
            shortcut: self.shortcut,
            params: self.params,
            enabled: e.is_ok(),
            disabled_reason: e.err(),
        }
    }
}

pub fn always(_: &Session, _: &Json) -> std::result::Result<(), String> {
    Ok(())
}
pub fn has_doc(s: &Session, _: &Json) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no workbook open".into())
}
/// A command that writes comments: refused on a workbook opened from a plain-text file (`.csv`,
/// `.tsv`), which has no place for them (owner 2026-12-18).
pub fn can_comment(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    if s.comment_view {
        return Err("The workbook is open for viewing only: comments can't be written.".into());
    }
    match s.active().and_then(|d| d.plain_text) {
        Some(format) => Err(format!("The {format} format doesn't support comments. Save the workbook as .xlsx to comment.")),
        None => Ok(()),
    }
}
pub fn can_undo(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    if s.active().is_some_and(|d| match d.kdm() {
        Some(kdm) if kdm.is_live() => kdm.can_undo_in(s.undo_scope()),
        _ => !d.undo.is_empty(),
    }) {
        Ok(())
    } else {
        Err("nothing to undo".into())
    }
}
pub fn can_redo(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    if s.active().is_some_and(|d| match d.kdm() {
        Some(kdm) if kdm.is_live() => kdm.can_redo_in(s.undo_scope()),
        _ => !d.redo.is_empty(),
    }) {
        Ok(())
    } else {
        Err("nothing to redo".into())
    }
}
pub fn has_clipboard(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    if s.clipboard.is_some() { Ok(()) } else { Err("the clipboard is empty".into()) }
}

macro_rules! cmd {
    ($id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, journal: true, undoable: true }
    };
    (query $id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, journal: false, undoable: false }
    };
    (noundo $id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, journal: true, undoable: false }
    };
}
pub(crate) use cmd;

pub fn command_specs() -> &'static [CommandSpec] {
    static SPECS: std::sync::OnceLock<Vec<CommandSpec>> = std::sync::OnceLock::new();
    SPECS.get_or_init(|| {
        let mut v = Vec::new();
        v.extend(file::specs());
        v.extend(edit::specs());
        v.extend(format::specs());
        v.extend(sheet::specs());
        v.extend(insert::specs());
        v.extend(data::specs());
        v.extend(formulas::specs());
        v.extend(review::specs());
        v.extend(view::specs());
        v.extend(inspect::specs());
        v.extend(extra::specs());
        v.extend(draw::specs());
        v.extend(ink::specs());
        v.extend(drawing::specs());
        v.extend(spelling::specs());
        v.extend(pivot::specs());
        v.extend(whatif::specs());
        v.extend(print::specs());
        v
    })
}

pub fn find_command(id: &str) -> Option<&'static CommandSpec> {
    command_specs().iter().find(|c| c.id == id)
}

// ---------------------------------------------------------------- param helpers

pub(crate) fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

pub(crate) fn object_id_exhausted() -> EngineError {
    EngineError::Other("The workbook's object ID space is exhausted.".into())
}

pub(crate) fn next_object_id(wb: &Workbook) -> Result<u32> {
    wb.next_object_id().ok_or_else(object_id_exhausted)
}
/// A parameter that is one of a fixed set of words: absent (or null) is `default`; a word not in
/// the set, or a value that is not a string, is refused with the words it takes.
pub(crate) fn word_param<T: Copy>(cmd: &str, p: &Json, key: &str, words: &[(&str, T)], default: T) -> Result<T> {
    let list = || {
        let names: Vec<&str> = words.iter().map(|(name, _)| *name).collect();
        match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
            _ => names.join(""),
        }
    };
    match p.get(key) {
        None | Some(Json::Null) => Ok(default),
        Some(Json::String(word)) => words
            .iter()
            .find(|(name, _)| name == word)
            .map(|(_, value)| *value)
            .ok_or_else(|| bad(cmd, format!("unknown {key} `{word}`: `{key}` is {}", list()))),
        Some(other) => Err(bad(cmd, format!("`{key}` is a word, one of {}; got {other}", list()))),
    }
}

/// An object id parameter: a number, or the same number as a string (as drawing.* answers ids);
/// absent is `None`; anything else is refused with the form.
pub(crate) fn id_param(cmd: &str, p: &Json, key: &str) -> Result<Option<u32>> {
    match p.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` is an object's id as the command that made it answers it, such as 3, got {v}"))),
    }
}

/// A parameter that is a boolean: absent or null is `None`; any other value is refused, naming the
/// parameter, what was given and the form, never read as absent.
pub(crate) fn given_bool(cmd: &str, p: &Json, key: &str) -> Result<Option<bool>> {
    match p.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Bool(on)) => Ok(Some(*on)),
        Some(other) => Err(bad(cmd, format!("`{key}` is true or false, got {other}"))),
    }
}

/// A parameter that is a number: absent or null is `None`; any other value is refused.
pub(crate) fn given_f64(cmd: &str, p: &Json, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(n)) => n.as_f64().map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is a number, got {n}"))),
        Some(other) => Err(bad(cmd, format!("`{key}` is a number, such as 12, got {other}"))),
    }
}

/// A parameter that is text: absent is `None` and null is `Some(None)` (none, where a command
/// clears with null); any other value is refused.
pub(crate) fn given_text<'a>(cmd: &str, p: &'a Json, key: &str) -> Result<Option<Option<&'a str>>> {
    match p.get(key) {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(Json::String(text)) => Ok(Some(Some(text))),
        Some(other) => Err(bad(cmd, format!("`{key}` is text (a string), or null for none, got {other}"))),
    }
}

/// A text parameter that is empty when it is left out (or null). Any other value is refused: a
/// number given for a text is said, never read as nothing.
pub(crate) fn text_or_empty<'a>(cmd: &str, p: &'a Json, key: &str) -> Result<&'a str> {
    Ok(given_text(cmd, p, key)?.flatten().unwrap_or(""))
}

pub(crate) fn str_param<'a>(p: &'a Json, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Json::as_str)
}
pub(crate) fn f64_param(p: &Json, key: &str) -> Option<f64> {
    p.get(key).and_then(Json::as_f64)
}
pub(crate) fn bool_param(p: &Json, key: &str) -> Option<bool> {
    p.get(key).and_then(Json::as_bool)
}
pub(crate) fn u32_param(p: &Json, key: &str) -> Option<u32> {
    p.get(key).and_then(Json::as_u64).map(|v| v.min(u32::MAX as u64) as u32)
}

/// An object's anchor mode from its `mode` parameter (`moveAndSize`, `moveOnly` or `absolute`, as
/// the object reads back); `None` when it is left out, refused when it is another value.
pub(crate) fn anchor_mode_param(cmd: &str, p: &Json) -> Result<Option<kition_sheet_model::AnchorMode>> {
    match p.get("mode") {
        None | Some(Json::Null) => Ok(None),
        Some(v) => {
            v.as_str().and_then(parse_anchor_mode).map(Some).ok_or_else(|| bad(cmd, format!("`mode` is moveAndSize, moveOnly or absolute, got {v}")))
        }
    }
}

pub(crate) fn parse_anchor_mode(s: &str) -> Option<kition_sheet_model::AnchorMode> {
    match s {
        "moveAndSize" => Some(kition_sheet_model::AnchorMode::MoveAndSize),
        "moveOnly" => Some(kition_sheet_model::AnchorMode::MoveOnly),
        "absolute" => Some(kition_sheet_model::AnchorMode::Absolute),
        _ => None,
    }
}

/// The wire name of an anchor mode (matches the `mode` param of [`anchor_mode_param`]).
pub(crate) fn anchor_mode_name(m: kition_sheet_model::AnchorMode) -> &'static str {
    match m {
        kition_sheet_model::AnchorMode::MoveAndSize => "moveAndSize",
        kition_sheet_model::AnchorMode::MoveOnly => "moveOnly",
        kition_sheet_model::AnchorMode::Absolute => "absolute",
    }
}
pub(crate) fn ok() -> Result<Json> {
    Ok(Json::Null)
}

/// A range parameter (`"A1:B2"`, `"Sheet2!A1"`, `"B:B"`), defaulting to the current selection's
/// areas. `range` may be a defined name: a reference in the sheet's reference grammar, as a formula
/// writes it, naming the cells of its definition.
pub fn target_ranges(s: &Session, p: &Json) -> Result<Vec<RangeRef>> {
    if let Some(named) = defined_range(s, p)? {
        return Ok(vec![named.range]);
    }
    if let Some(r) = str_param(p, "range").or_else(|| str_param(p, "cell")) {
        let (_, parts) = areas("range", r)?;
        let area = |part: &str| RangeRef::parse(part).ok_or_else(|| bad("range", format!("not a range or a defined name: `{part}`")));
        return parts.into_iter().map(area).collect();
    }
    Ok(s.doc()?.selection.ranges.clone())
}

/// The `range` parameter when it is a defined name rather than A1 references (`Rate`,
/// `Data!Rate` for a name scoped to Data): the cells its definition names, seen from the sheet
/// the call names. `None` for A1 references, and for text no name in scope has.
pub fn defined_range(s: &Session, p: &Json) -> Result<Option<formulas::NamedRange>> {
    let Some(text) = str_param(p, "range") else { return Ok(None) };
    let (_, parts) = areas("range", text)?;
    let &[body] = parts.as_slice() else { return Ok(None) };
    if RangeRef::parse(body).is_some() {
        return Ok(None);
    }
    let context = context_sheet(s, p)?;
    let wb = &s.doc()?.wb;
    if wb.name(body, context).is_none() {
        return Ok(None);
    }
    formulas::named_range(wb, context, body, "range").map(Some)
}

pub(crate) fn target_range(s: &Session, p: &Json) -> Result<RangeRef> {
    Ok(target_ranges(s, p)?.first().copied().unwrap_or_default())
}

/// The sheet a call names (`sheet`, or a `Sheet!` before the cells, rows or columns it acts on), else
/// the active one; a `range` that is a defined name, the sheet of the cells it names.
pub fn sheet_named(s: &Session, p: &Json) -> Result<usize> {
    target_sheet(s, p)
}

/// [`sheet_named`], for the commands here.
pub(crate) fn target_sheet(s: &Session, p: &Json) -> Result<usize> {
    if let Some(named) = defined_range(s, p)? {
        return Ok(named.sheet);
    }
    context_sheet(s, p)
}

/// The sheet a call names, else the active one.
fn context_sheet(s: &Session, p: &Json) -> Result<usize> {
    let d = s.doc()?;
    Ok(call_sheet(d, p)?.unwrap_or(d.wb.active_sheet))
}

/// The parameters that are the place a command acts on: cells, whole rows, whole columns. Each may
/// name its sheet (`Data!B3:D9`, `Data!2:5`), and then the command acts on that sheet.
const PLACES: [&str; 4] = ["range", "cell", "rows", "cols"];

/// The sheet a call names, with `sheet` or before the `!` of a place it acts on ([`PLACES`]); `None`
/// when it names none. Two of them that name two sheets are refused, so a call never acts on another
/// sheet than one it names.
pub(crate) fn call_sheet(d: &DocState, p: &Json) -> Result<Option<usize>> {
    let mut named = sheet_param(d, p)?.map(|index| ("sheet", index));
    for key in PLACES {
        let Some(name) = place_sheet(p, key)? else { continue };
        let index = d.wb.sheet_index(&name).ok_or_else(|| bad(key, format!("no sheet named `{name}`")))?;
        match named {
            Some((other, first)) if first != index => return Err(bad(key, format!("`{other}` and `{key}` name different sheets"))),
            Some(_) => {}
            None => named = Some((key, index)),
        }
    }
    Ok(named.map(|(_, index)| index))
}

/// The sheet the `sheet` parameter names, by its name or its index from 0.
fn sheet_param(d: &DocState, p: &Json) -> Result<Option<usize>> {
    match p.get("sheet") {
        Some(Json::Number(n)) => match n.as_u64().and_then(|i| usize::try_from(i).ok()).filter(|i| *i < d.wb.sheets.len()) {
            Some(index) => Ok(Some(index)),
            None => Err(bad("sheet", "no such sheet")),
        },
        Some(Json::String(name)) => d.wb.sheet_index(name).map(Some).ok_or_else(|| bad("sheet", format!("no sheet named `{name}`"))),
        _ => Ok(None),
    }
}

/// The name the place `key` gives its sheet. `rows` and `cols` are places when they are lines
/// (`Data!2:5`, `Data!B`): in a pivot table they are fields.
fn place_sheet(p: &Json, key: &str) -> Result<Option<String>> {
    let Some(text) = str_param(p, key) else { return Ok(None) };
    let (name, parts) = areas(key, text)?;
    let line = |part: &&str| RangeRef::parse(part.trim()).is_some() || RangeRef::parse(&format!("{0}:{0}", part.trim())).is_some();
    Ok(name.filter(|_| !matches!(key, "rows" | "cols") || parts.iter().all(line)))
}

/// The first and the last line that `text` names for `key`, a command's `rows` or `cols`, after the sheet
/// they are on: whole lines (`3:5`, `Data!B:D`), one line (`3`, `B`), or cells, for the lines they are
/// in. Whole lines of the other kind are refused: a column is in every row, so taking its rows would take
/// the sheet; and so are several runs, of which one would be taken.
pub(crate) fn lines_named(key: &str, text: &str, rows: bool) -> Result<(u32, u32)> {
    let example = if rows { "rows such as \"3:5\" or \"3\"" } else { "columns such as \"B:D\" or \"B\"" };
    let (_, parts) = areas(key, text)?;
    let named = match parts.as_slice() {
        &[part] => {
            let part = part.trim();
            // `A:XFD` and `1:1048576` are the same cells: what is written tells the lines apart. And
            // `B1:B1048576` is all of a column as `B:B` is, however it is written.
            let other = |c: char| if rows { c.is_ascii_alphabetic() } else { c.is_ascii_digit() };
            let written = part.chars().filter(|c| !matches!(c, '$' | ':')).all(other);
            let whole = |r: &RangeRef| if rows { r.is_full_cols() && !r.is_full_rows() } else { r.is_full_rows() && !r.is_full_cols() };
            RangeRef::parse(part).or_else(|| RangeRef::parse(&format!("{part}:{part}"))).filter(|r| !written && !whole(r))
        }
        _ => None,
    };
    match named {
        Some(r) if rows => Ok((r.start.row, r.end.row)),
        Some(r) => Ok((r.start.col, r.end.col)),
        None => Err(bad(key, format!("`{key}` is {example}, got `{text}`"))),
    }
}

/// Refuses the place `key` when it names another sheet than `sheet`, the one the call acts on: such
/// a place (where a split column goes, a print area) has no sheet of its own.
pub(crate) fn on_call_sheet(s: &Session, p: &Json, key: &str, sheet: usize) -> Result<()> {
    let Some((Some(name), _)) = str_param(p, key).map(split_sheet) else { return Ok(()) };
    let wb = &s.doc()?.wb;
    match wb.sheet_index(&name) {
        None => Err(bad(key, format!("no sheet named `{name}`"))),
        Some(index) if index == sheet => Ok(()),
        Some(_) => {
            let own = wb.sheet(sheet).map(|sh| sh.name.as_str()).unwrap_or_default();
            Err(bad(key, format!("`{key}` is a place on the sheet the call acts on, `{own}`, not on `{name}`")))
        }
    }
}

/// The commands that work on the sheet in view and take a place on it. One whose place (or `sheet`)
/// names another sheet does its work there, with that sheet's selection, and the view is put back
/// ([`Session::execute`]); every other command finds its sheet with [`target_sheet`].
const IN_VIEW: [&str; 19] = [
    "data.sortAscending",
    "data.sortDescending",
    "data.sort",
    "data.filter",
    "data.filterBy",
    "data.clearFilter",
    "data.filterValues",
    "data.removeDuplicates",
    "data.validate",
    "data.hideDetail",
    "data.showDetail",
    "formula.autoSum",
    "formula.tracePrecedents",
    "formula.traceDependents",
    "formula.evaluateFormula",
    "formula.evaluate",
    "table.resize",
    "table.removeDuplicates",
    "spelling.change",
];

/// The sheet a command of the sheet in view ([`IN_VIEW`]) is to work on instead: the one its call
/// names, with a place or a table, when that is not in view. A `range` that is a defined name is
/// read here, where the call is made, and is its cells from here on: on the sheet the command goes
/// to, the same name may be another's.
pub(crate) fn elsewhere(s: &Session, id: &str, p: &mut Json) -> Result<Option<usize>> {
    let Some(d) = s.active().filter(|_| IN_VIEW.contains(&id)) else { return Ok(None) };
    let mut named = call_sheet(d, p)?;
    if let Some(cells) = defined_range(s, p)? {
        named = Some(cells.sheet);
        p["range"] = Json::from(cells.range.a1());
        p["sheet"] = Json::from(cells.sheet);
    }
    if let Some((table, _)) = str_param(p, "table").and_then(|name| d.wb.table(name)) {
        if named.is_some_and(|sheet| sheet != table) {
            return Err(bad("table", "`table` is on another sheet than the cells the call names"));
        }
        named = Some(table);
    }
    Ok(named.filter(|sheet| *sheet != d.wb.active_sheet))
}

/// The sheet a maker puts its object on: the one `sheet` names, else the one the cell parameter
/// `key` names (`Sheet2!B3`), else the active sheet. Other places (a chart's data) do not choose it.
/// The two naming different sheets is refused.
pub(crate) fn sheet_of(s: &Session, p: &Json, key: &str) -> Result<usize> {
    let d = s.doc()?;
    let place = match str_param(p, key).map(split_sheet) {
        Some((Some(name), _)) => Some(d.wb.sheet_index(&name).ok_or_else(|| bad(key, format!("no sheet named `{name}`")))?),
        _ => None,
    };
    let Some(sheet) = sheet_param(d, p)? else { return Ok(place.unwrap_or(d.wb.active_sheet)) };
    if place.is_some_and(|place| place != sheet) {
        return Err(bad(key, format!("`{key}` and `sheet` name different sheets")));
    }
    Ok(sheet)
}

/// `'My Sheet'!A1` → (`Some("My Sheet")`, `A1`), for one area; [`areas`] reads several.
pub fn split_sheet(r: &str) -> (Option<String>, &str) {
    let Some((name, body)) = r.rsplit_once('!') else { return (None, r) };
    let quoted = name.strip_prefix('\'').and_then(|name| name.strip_suffix('\''));
    (Some(quoted.unwrap_or(name).replace("''", "'")), body)
}

/// The areas `text`, the place `key`, names (`B2:C9`, `Data!A1:B5,D1:E5`) after their sheet, and that
/// sheet. A comma or a `!` in a quoted sheet's name is of the name. The sheet stands before the
/// first area and is every area's, so one that names another is refused.
pub(crate) fn areas<'a>(key: &str, text: &'a str) -> Result<(Option<String>, Vec<&'a str>)> {
    // A quoted name begins its area; a doubled quote in it is one of its characters.
    let (mut parts, mut begin, mut quoted) = (Vec::new(), 0, false);
    for (at, c) in text.char_indices() {
        match c {
            '\'' if quoted || text[begin..at].trim().is_empty() || text[..at].ends_with('\'') => quoted = !quoted,
            ',' if !quoted => {
                parts.push(&text[begin..at]);
                begin = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[begin..]);
    let (mut sheet, mut bodies) = (None, Vec::with_capacity(parts.len()));
    for (index, part) in parts.into_iter().enumerate() {
        let (name, body) = split_sheet(if index == 0 { part } else { part.trim_start() });
        match (&sheet, name) {
            (_, name) if index == 0 => sheet = name,
            (_, None) => {}
            (Some(first), Some(name)) if name.eq_ignore_ascii_case(first) => {}
            _ => return Err(bad(key, format!("`{text}` names cells of two sheets: a call acts on one, named before its first cells"))),
        }
        bodies.push(body);
    }
    Ok((sheet, bodies))
}

/// The cell an address names, its sheet aside: the one reading of a cell parameter, for the check of
/// a call, the facts it holds and its run. A range (`B7:C9`) names its upper-left cell.
pub fn cell_in(address: &str) -> Option<CellRef> {
    RangeRef::parse(split_sheet(address).1).map(|range| range.start)
}

/// The cell `key` names; `None` when the call does not give it ([`Session::execute`] refuses one
/// that names no cell).
pub(crate) fn cell_param(p: &Json, key: &str) -> Option<CellRef> {
    str_param(p, key).and_then(cell_in)
}

/// The cell `key` names, a place beside the one the call acts on, and its sheet: `sheet`, the call's,
/// unless the place names another. `None` when the call does not give it; what names no cell is refused.
pub(crate) fn beside(s: &Session, p: &Json, key: &str, sheet: usize) -> Result<Option<(usize, CellRef)>> {
    let Some(given) = p.get(key).filter(|given| !given.is_null()) else { return Ok(None) };
    let sheet = match given.as_str().map(split_sheet) {
        Some((Some(name), _)) => s.doc()?.wb.sheet_index(&name).ok_or_else(|| bad(key, format!("no sheet named `{name}`")))?,
        _ => sheet,
    };
    let cell = given.as_str().and_then(cell_in).ok_or_else(|| bad(key, format!("`{key}` is a cell such as B3, got {given}")))?;
    Ok(Some((sheet, cell)))
}

/// Applies an edit to a copy of the active workbook, then recalculates and commits it.
/// `changed` collects cells whose content changed; set `structural` for row/column/sheet edits
/// (full recalc).
pub struct Ctx<'a> {
    pub wb: Workbook,
    pub changed: Vec<Key>,
    pub structural: bool,
    /// Rows went out of view or came into it: a workbook that calculates automatically calculates anew, as a
    /// subtotal can leave out hidden rows. With manual calculation nothing is calculated for it.
    pub rows_turned: bool,
    pub sel: &'a mut Selection,
    /// Rows whose automatic height should be recomputed (sheet, row).
    pub fit_rows: Vec<(usize, u32)>,
    /// The command applied sheet protection itself (row/column inserts and deletes the
    /// protection allows), so cells it shifts aren't refused as edits of locked cells.
    pub protection_checked: bool,
    /// The command sets the format of the cells it names, their lock with it: on a protected sheet that lets its
    /// cells be formatted it can unlock them. What any other edit puts on a cell leaves its lock ([`keep_locks`]).
    pub sets_locks: bool,
    /// The edit enters nothing: it inserts, deletes, moves, copies or renames rows, columns,
    /// cells or sheets. References are rewritten, and may grow longer, but what the workbook
    /// already holds must not refuse it, so Excel's limits are not checked.
    pub moves_only: bool,
    /// Structural edits this edit made (Kition), handed to [`DocState`]'s log when it commits.
    pub structure: Vec<kition_sheet_model::StructuralEdit>,
    /// Entries typed or pasted (not filled or set by an agent's bulk write): a table they land
    /// right under or right of grows to take them (`tables::auto_expand`).
    pub expand_tables: bool,
    /// The generic name of table columns with empty headers (`Prefs::column_prefix`).
    pub column_prefix: String,
}

impl Ctx<'_> {
    /// Records a structural edit on sheet `sheet` (Kition): call it where the cells, the sheet's
    /// features and the workbook's formulas are shifted for an insert, delete or move.
    pub fn log_structure(&mut self, sheet: usize, edit: &kition_sheet_formula::adjust::Edit) {
        self.structure.push(kition_sheet_model::StructuralEdit::new(sheet, edit.clone()));
    }
}

pub(crate) fn edit<R>(s: &mut Session, f: impl FnOnce(&mut Ctx) -> Result<R>) -> Result<R> {
    let expand = std::mem::take(&mut s.expand_tables);
    let prefix = s.prefs.column_prefix.clone();
    let d = s.doc_mut()?;
    let before = d.wb.clone();
    commit(d, |cx| {
        cx.expand_tables = expand;
        cx.column_prefix = prefix;
        let r = f(cx)?;
        if cx.expand_tables {
            crate::tables::auto_expand(cx, &before);
        }
        crate::tables::sync_headers(cx);
        data::settle_filtered(cx, &before);
        // Connectors follow shapes that any edit moved (a drag, rows inserted or resized above
        // them), in the same change: on the sheets this edit changed that have connectors.
        for i in 0..cx.wb.sheets.len() {
            let changed = before.sheets.get(i).is_none_or(|old| !std::sync::Arc::ptr_eq(old, &cx.wb.sheets[i]));
            if changed
                && cx.wb.sheets[i].shapes.iter().any(|sh| sh.connection.is_some())
                && let Some(sheet) = cx.wb.sheet_mut(i)
            {
                crate::cmd::drawing::reroute_connectors(sheet);
            }
        }
        Ok(r)
    })
}

/// Runs the edits of a command that makes several, all or none of them: when one is refused, the
/// workbook, the selection, the log of structural edits and the clipboard are as they were before the
/// first. `f` runs no commands through [`Session::execute`], which writes each to the KDM state.
pub(crate) fn all_or_none<R>(s: &mut Session, f: impl FnOnce(&mut Session) -> Result<R>) -> Result<R> {
    let d = s.doc()?;
    let (wb, selection, logged) = (d.wb.clone(), d.selection.clone(), d.structural_edits().len());
    let clipboard = s.clipboard.clone();
    let done = f(s);
    if done.is_err() {
        s.clipboard = clipboard;
        let d = s.doc_mut()?;
        if !std::sync::Arc::ptr_eq(&d.wb, &wb) {
            d.wb = wb;
            d.calc.rebuild(&d.wb);
        }
        d.selection = selection;
        d.structure.truncate(logged);
    }
    done
}

pub(crate) fn commit<R>(d: &mut DocState, f: impl FnOnce(&mut Ctx) -> Result<R>) -> Result<R> {
    // `KITION_SHEET_PROFILE` timing. Read the clock only when profiling, and never on wasm: there
    // `Instant::now` traps (`RuntimeError: unreachable`), which broke every edit in the web app.
    #[allow(clippy::disallowed_methods)]
    let t0 = if cfg!(target_arch = "wasm32") { None } else { std::env::var_os("KITION_SHEET_PROFILE").map(|_| std::time::Instant::now()) };
    let mut sel = d.selection.clone();
    let mut ctx = Ctx {
        wb: (*d.wb).clone(),
        changed: Vec::new(),
        structural: false,
        rows_turned: false,
        sel: &mut sel,
        fit_rows: Vec::new(),
        protection_checked: false,
        sets_locks: false,
        moves_only: false,
        structure: Vec::new(),
        expand_tables: false,
        column_prefix: "Column".into(),
    };
    let r = f(&mut ctx)?;
    let Ctx { mut wb, changed, structural, rows_turned, mut fit_rows, protection_checked, sets_locks, moves_only, structure, .. } = ctx;
    // A sheet the edit added (inserted, copied, made by a feature) gets its id.
    wb.number_sheets();
    // A threaded comment the edit made without an id (a copy) gets one: comments are named by it.
    wb.number_comments();
    if d.wb.protected_structure && wb.protected_structure {
        check_structure(&d.wb, &wb)?;
    }
    if !protection_checked {
        check_protection(&d.wb, &mut wb, sets_locks, structural)?;
    }
    if !moves_only {
        crate::limits::check_edit(&d.wb, &wb, &changed)?;
    }
    if changed.len() <= 200_000 {
        fit_rows.extend(changed.iter().map(|(s, c)| (*s, c.row)));
    }
    if let Some(t0) = t0 {
        eprintln!("commit: edit {:?}, {} changed", t0.elapsed(), changed.len());
    }
    if structural || (rows_turned && wb.calc.mode != kition_sheet_model::CalcMode::Manual) {
        d.calc.recalc_rearranged(&mut wb, &d.wb, &changed);
    } else if !changed.is_empty() {
        d.calc.cells_changed(&mut wb, &changed);
    }
    if let Some(t0) = t0 {
        eprintln!("commit: + recalc {:?}", t0.elapsed());
    }
    fit_rows.extend(rows_to_fit(&d.wb, &wb, &structure));
    fit_heights(&mut wb, fit_rows);
    if let Some(t0) = t0 {
        eprintln!("commit: + rows {:?}", t0.elapsed());
    }
    d.wb = std::sync::Arc::new(wb);
    d.selection = sel;
    d.structure.extend(structure);
    Ok(r)
}

/// The message for an edit of which sheets a workbook with a protected structure has.
pub const PROTECTED_STRUCTURE: &str = "The workbook is protected and cannot be changed.";

/// Refuses an edit that changed the sheets of a workbook whose structure is protected, whichever command made it:
/// one added, deleted, moved, renamed, hidden or shown (ECMA-376 part 1, 18.2.29, `lockStructure`). What is on a
/// sheet, and the colour of its tab, are not the structure.
fn check_structure(old: &Workbook, new: &Workbook) -> Result<()> {
    let sheets = |wb: &Workbook| wb.sheets.iter().map(|sheet| (sheet.sheet_id, sheet.visibility, sheet.name.clone())).collect::<Vec<_>>();
    if sheets(old) == sheets(new) { Ok(()) } else { Err(EngineError::Other(PROTECTED_STRUCTURE.into())) }
}

/// The message for an edit of a locked cell on a protected sheet.
pub const PROTECTED: &str = "The cell or chart you're trying to change is on a protected sheet.";

/// Whether `cell` of `sheet` is locked and the sheet protected: nothing may be entered in it.
pub fn is_locked(wb: &Workbook, sheet: &Sheet, cell: CellRef) -> bool {
    sheet.is_protected() && wb.styles.get(sheet.style_id(cell)).protection.locked
}

/// Whether the protection of the sheet shown refuses `id` on the selection whatever it is given, so an editor
/// shows it grey. A command that the protection refuses for some cells only stays to be tried: it says why.
pub fn refused_by_protection(s: &Session, id: &str) -> bool {
    let Ok(doc) = s.doc() else { return false };
    let Some(sheet) = doc.wb.sheet(doc.wb.active_sheet) else { return false };
    let Some(may) = &sheet.protection else { return false };
    match id {
        "row.insert" => !may.insert_rows,
        "column.insert" => !may.insert_columns,
        "row.delete" => !may.delete_rows,
        "column.delete" => !may.delete_columns,
        "row.setHeight" | "row.autofitHeight" | "row.hide" | "row.show" => !may.format_rows,
        "column.setWidth" | "column.autofitWidth" | "column.setDefaultWidth" | "column.hide" | "column.show" => !may.format_columns,
        "format.set" => !may.format_cells,
        "edit.clearContents" => {
            let ranges = &doc.selection.ranges;
            let left_out = data::left_out(&doc.wb, doc.wb.active_sheet, ranges);
            let empty = |cell: &Cell| cell.value.is_empty() && cell.formula.is_none();
            let held = |at: CellRef, cell: &Cell| !empty(cell) && !left_out.contains(&at.row) && doc.wb.styles.get(cell.style).protection.locked;
            ranges.iter().any(|range| sheet.cells.iter_range(*range).any(|(at, cell)| held(at, cell)))
        }
        _ => false,
    }
}

/// Refuses an edit that changed what a locked cell on a protected sheet holds (its value, formula or
/// picture), whichever command made it, and keeps the locks of the cells it left as they were, unless the
/// command `sets_locks`. Where the protection does not let cells be formatted, a locked text keeps the formats of
/// its parts too when the same is entered plain, and an edit that gives it others, or moves another cell there
/// (`structural`), is refused. Sheets are matched by name, so moving, renaming or deleting a sheet isn't an edit
/// of its cells.
fn check_protection(old: &Workbook, new: &mut Workbook, sets_locks: bool, structural: bool) -> Result<()> {
    for sh in &old.sheets {
        if !sh.is_protected() {
            continue;
        }
        let Some(index) = new.sheet_index(&sh.name) else { continue };
        let Some(after) = new.sheets.get(index) else { continue };
        if Arc::ptr_eq(sh, after) || !after.is_protected() {
            continue;
        }
        let locked = |c: CellRef| old.styles.get(sh.style_id(c)).protection.locked;
        let changed = sh.cells.diff(&after.cells);
        let formatted = sh.protection.as_ref().is_some_and(|protection| protection.format_cells);
        let parts = |sheet: &Sheet, c: CellRef| sheet.cell(c).and_then(Cell::runs).cloned();
        let other_parts = |c: CellRef| !formatted && parts(sh, c) != parts(after, c);
        let content = changed.iter().any(|&c| {
            let refused = !same_content(sh.cell(c), after.cell(c)) || other_parts(c) && (structural || parts(after, c).is_some());
            refused && locked(c)
        });
        // Two cells with a picture hold the same value whatever the pictures are.
        let mut pictured = sh.cell_pictures.keys().chain(after.cell_pictures.keys()).copied();
        if content || pictured.any(|c| !CellPicture::same(sh.cell_pictures.get(&c), after.cell_pictures.get(&c)) && locked(c)) {
            return Err(EngineError::Other(PROTECTED.into()));
        }
        let plain: Vec<CellRef> = changed.iter().copied().filter(|&c| other_parts(c) && locked(c)).collect();
        if let Some(after) = new.sheets.get_mut(index).filter(|_| !plain.is_empty()).map(Arc::make_mut) {
            for c in plain {
                if let Some(cell) = after.cells.get_mut(c) {
                    cell.rich = sh.cell(c).and_then(|cell| cell.rich.clone());
                }
            }
        }
        if !sets_locks {
            keep_locks(old, sh, new, index, &changed)?;
        }
    }
    Ok(())
}

/// Leaves a cell of `was`, a protected sheet, locked, and its formula hidden, where an edit gave it a format
/// without that and no other content: the format was pasted, filled, moved or painted there, or what it had was
/// taken away. The rest of the new format stays. So with a row or a column that takes a format which unlocks its
/// cells. Where the format of its own that locked them goes and none comes, the edit is refused. `changed`: the
/// cells that are not the same in the sheet at `index` of `new`.
fn keep_locks(old: &Workbook, was: &Sheet, new: &mut Workbook, index: usize, changed: &[CellRef]) -> Result<()> {
    let Workbook { sheets, styles, .. } = new;
    let Some(now) = sheets.get_mut(index) else { return Ok(()) };
    let locked = |table: &StyleTable, style: Option<StyleId>| table.get(style.unwrap_or_default()).protection.locked;
    let format = |lines: &BTreeMap<u32, LineInfo>, at: u32| lines.get(&at).and_then(|info| info.style);
    // `before`: the settings the line had; one without any has none again when nothing else was given it.
    let put = |lines: &mut BTreeMap<u32, LineInfo>, before: Option<&LineInfo>, at: u32, style: Option<StyleId>| {
        let info = lines.entry(at).or_default();
        info.style = style;
        if before.is_none() && *info == LineInfo::default() {
            lines.remove(&at);
        }
    };
    // Whether some of a sheet's columns, and whether all of them, leave their blank cells unlocked.
    let open = |table: &StyleTable, sheet: &Sheet| {
        let open = sheet.cols.values().filter(|info| !locked(table, info.style)).count();
        let (rest, all) = (!locked(table, None), kition_sheet_core::MAX_COLS as usize);
        if rest { (open > 0 || sheet.cols.len() < all, open == sheet.cols.len()) } else { (open > 0, open >= all) }
    };
    // The rows or columns that have a format of their own before the edit or after it.
    let formatted = |a: &BTreeMap<u32, LineInfo>, b: &BTreeMap<u32, LineInfo>| -> BTreeSet<u32> {
        if a == b { BTreeSet::new() } else { a.iter().chain(b).filter(|(_, info)| info.style.is_some()).map(|(at, _)| *at).collect() }
    };
    let lock = |table: &mut StyleTable, style: StyleId| table.derive(style, |style| style.protection.locked = true);
    let gone = || Err(EngineError::Other(PROTECTED.into()));
    for col in formatted(&was.cols, &now.cols) {
        let (had, given) = (format(&was.cols, col), format(&now.cols, col));
        if !locked(&old.styles, had) || locked(styles, given) {
            continue;
        }
        let Some(given) = given else { return gone() };
        let style = Some(lock(styles, given)).filter(|style| had.is_some() || *style != StyleId::DEFAULT);
        put(&mut Arc::make_mut(now).cols, was.cols.get(&col), col, style);
    }
    // A row without a format of its own shows its columns'.
    let (before, after) = (open(&old.styles, was), open(styles, now));
    let plain = was.cols.values().chain(now.cols.values()).all(|info| info.style.is_none());
    for row in formatted(&was.rows, &now.rows) {
        let (had, given) = (format(&was.rows, row), format(&now.rows, row));
        let was_open = if had.is_some() { !locked(&old.styles, had) } else { before.1 };
        let still = if given.is_some() { locked(styles, given) } else { !after.0 };
        if was_open || still {
            continue;
        }
        let style = match given {
            None if had.is_some() => return gone(),
            None => continue,
            // Some of its cells were unlocked and some were not: they stay so without a format for all of them.
            Some(_) if had.is_none() && before.0 => None,
            Some(given) => Some(lock(styles, given)).filter(|style| had.is_some() || !plain || *style != StyleId::DEFAULT),
        };
        put(&mut Arc::make_mut(now).rows, was.rows.get(&row), row, style);
    }
    let mut made = HashMap::new();
    for &at in changed {
        let (before, after) = (old.styles.get(was.style_id(at)).protection, styles.get(now.style_id(at)).protection);
        let mut stays = after;
        stays.locked |= before.locked;
        stays.hidden |= before.hidden;
        if stays == after || !same_content(was.cell(at), now.cell(at)) {
            continue;
        }
        let given = now.style_id(at);
        let style = *made.entry((given, stays.locked, stays.hidden)).or_insert_with(|| styles.derive(given, |style| style.protection = stays));
        let sheet = Arc::make_mut(now);
        sheet.set_style(at, style);
        // A blank cell in the plain format is none: its row's or its column's shows. Then it keeps its own.
        if styles.get(sheet.style_id(at)).protection != stays {
            sheet.set_style(at, was.style_id(at));
        }
    }
    Ok(())
}

/// Two cells hold the same value or formula (formats aside).
pub(crate) fn same_content(a: Option<&kition_sheet_model::Cell>, b: Option<&kition_sheet_model::Cell>) -> bool {
    let empty = |c: Option<&kition_sheet_model::Cell>| c.is_none_or(|c| c.formula.is_none() && c.value.is_empty());
    match (a, b) {
        (Some(a), Some(b)) => match (&a.formula, &b.formula) {
            (Some(x), Some(y)) => x.text == y.text && x.array == y.array,
            (None, None) => a.value == b.value,
            _ => false,
        },
        _ => empty(a) && empty(b),
    }
}

/// The rows whose content takes another height after an edit that took `old` to `new`, beside those
/// whose cells the edit wrote: a row without a height that a person gave it (`customHeight` in a
/// file) is as high as its content needs, in an open workbook as in one opened again
/// ([`fit_opened_rows`]). That changes with the width of the column its wrapped text is in, with
/// what is merged, with the text of a formula in it, and when cells move in or out of it.
fn rows_to_fit(old: &Workbook, new: &Workbook, structure: &[kition_sheet_model::StructuralEdit]) -> Vec<(usize, u32)> {
    use std::collections::HashSet;

    use kition_sheet_formula::adjust::{Axis, Edit};
    let normal = |wb: &Workbook| wb.styles.get(StyleId::DEFAULT).font.size;
    let mut rows = Vec::new();
    for (si, after) in new.sheets.iter().enumerate() {
        // A new workbook's sheets have no id before its first edit.
        let same = |i: usize| old.sheets.get(i).filter(|before| before.sheet_id == after.sheet_id || before.sheet_id == 0);
        let Some(before) = old.sheet_by_id(after.sheet_id).or(Some(si)).and_then(same) else { continue };
        if std::sync::Arc::ptr_eq(before, after) {
            continue;
        }
        let edits = || structure.iter().filter(move |e| e.sheet == si).map(|e| &e.edit);
        let all = before.default_row_height != after.default_row_height || normal(old) != normal(new);
        let wraps = |cell: &kition_sheet_model::Cell| new.styles.get(cell.style).align.wrap;
        if all || !same_widths(before, after) {
            let cells = after.cells.iter().filter(|(at, cell)| all || wraps(cell) && own_width(before, at.col) != own_width(after, at.col));
            rows.extend(cells.map(|(at, _)| (si, at.row)));
        }
        let lines = |cell: Option<&kition_sheet_model::Cell>| {
            cell.is_some_and(|cell| wraps(cell) || cell.value.as_text().is_some_and(|text| text.contains('\n')) || cell.style != StyleId::DEFAULT)
        };
        // Whole rows that move keep the height they have. A formula in one may say another text, and
        // the text of a merge that lost its other rows sizes the row that is left.
        if edits().any(|edit| matches!(edit, Edit::Insert { axis: Axis::Rows, .. } | Edit::Delete { axis: Axis::Rows, .. })) {
            let split = before.merges.len() != after.merges.len();
            let cells = after.cells.iter().filter(|(_, cell)| if split { lines(Some(cell)) } else { wraps(cell) && cell.formula.is_some() });
            rows.extend(cells.map(|(at, _)| (si, at.row)));
        } else {
            let changed = before.cells.diff(&after.cells).into_iter().filter(|at| lines(before.cells.get(*at)) || lines(after.cells.get(*at)));
            rows.extend(changed.map(|at| (si, at.row)));
            if before.merges != after.merges {
                let (had, has): (HashSet<RangeRef>, HashSet<RangeRef>) =
                    (before.merges.iter().copied().collect(), after.merges.iter().copied().collect());
                rows.extend(
                    had.symmetric_difference(&has)
                        .flat_map(|merge| merge.start.row..=merge.end.row.min(merge.start.row + 100_000))
                        .map(|row| (si, row)),
                );
            }
        }
    }
    rows
}

/// The width of a column in pixels, also of one that is hidden: hiding a column leaves the rows as
/// high as they are.
fn own_width(sheet: &kition_sheet_model::Sheet, col: u32) -> f32 {
    sheet.cols.get(&col).and_then(|info| info.size).unwrap_or(sheet.default_col_width)
}

fn same_widths(a: &kition_sheet_model::Sheet, b: &kition_sheet_model::Sheet) -> bool {
    let sizes =
        |sheet: &kition_sheet_model::Sheet| -> Vec<(u32, f32)> { sheet.cols.iter().filter_map(|(col, info)| Some((*col, info.size?))).collect() };
    a.default_col_width == b.default_col_width && sizes(a) == sizes(b)
}

/// The rows of `wb` as high as its results need, which were calculated from what `old` shows.
pub(crate) fn fit_results(old: &Workbook, wb: &mut Workbook) {
    let rows = rows_to_fit(old, wb, &[]);
    fit_heights(wb, rows);
}

/// Recomputes the automatic heights of `rows` (sheet, row), each once.
fn fit_heights(wb: &mut Workbook, mut rows: Vec<(usize, u32)>) {
    rows.sort_unstable();
    rows.dedup();
    for rows in rows.chunk_by(|a, b| a.0 == b.0) {
        let (Some(&(si, first)), Some(&(_, last))) = (rows.first(), rows.last()) else { continue };
        // The merged areas, once a cell of these rows asks for the one over it, and each of them once.
        let mut merges = None;
        let mut merged = |sheet: &Sheet, at: CellRef| {
            let met = |m: &&RangeRef| !m.is_single() && m.start.row <= last && m.end.row >= first;
            merges.get_or_insert_with(|| edit::MergedOver::new(sheet.merges.iter().filter(met))).at(at).is_some()
        };
        for (_, row) in rows {
            auto_row_height(wb, si, *row, &mut merged);
        }
    }
}

/// Recomputes an automatic row height from its content: one line of a font larger than
/// the default is the row height for that size (`units::default_row_height_pt`),
/// and wrapped or multi-line text is its lines at the line pitch, rounded up to a whole point.
/// Rows with a user-set height keep it; cells in merged areas (`merged`, asked cell by cell) don't size rows.
fn auto_row_height(wb: &mut Workbook, si: usize, row: u32, merged: &mut impl FnMut(&Sheet, CellRef) -> bool) {
    use kition_sheet_model::units;
    let Some(sh) = wb.sheet(si) else { return };
    if sh.rows.get(&row).is_some_and(|i| i.custom) {
        return;
    }
    let default = sh.default_row_height;
    let normal = wb.styles.get(StyleId::DEFAULT).font.size;
    // Fast path: rows of default-size, unwrapped, single-line content keep the default height.
    let plain = sh.cells.row(row, 0, kition_sheet_core::MAX_COLS - 1).all(|(_, cell)| {
        let st = wb.styles.get(cell.style);
        st.font.size <= normal && !st.align.wrap && !cell.value.as_text().is_some_and(|t| t.contains('\n'))
    });
    if plain {
        if sh.rows.get(&row).is_some_and(|i| i.size.is_some())
            && let Some(shm) = wb.sheet_mut(si)
            && let Some(e) = shm.rows.get_mut(&row)
        {
            {
                e.size = None;
                if *e == kition_sheet_model::LineInfo::default() {
                    shm.rows.remove(&row);
                }
            }
        }
        return;
    }
    // One line: the default height for the default size or smaller, else the height for the size.
    let one_line = |size: f32| if size <= normal { default } else { default.max((units::default_row_height_pt(size) * units::PX_PER_PT) as f32) };
    let mut need: f32 = default;
    for (c, cell) in sh.cells.row(row, 0, kition_sheet_core::MAX_COLS - 1) {
        let at = CellRef::new(row, c);
        if merged(sh, at) {
            continue;
        }
        let st = wb.styles.get(cell.style);
        let size = st.font.size;
        let mut lines = 1usize;
        if !cell.value.is_empty() || cell.formula.is_some() {
            let text = crate::display::cell_text(wb, sh, at);
            lines = if st.align.wrap {
                let width = own_width(sh, c);
                // Nothing is laid out in a column without a width.
                if width <= 0.0 {
                    continue;
                }
                let width = (width - crate::text_layout::CELL_PADDING_PX).max(1.0);
                crate::text_layout::wrap_lines(&text, &st.font, width).len()
            } else {
                text.lines().count().max(1)
            };
        } else if size <= normal {
            continue;
        }
        let h = if lines > 1 { (units::wrapped_height_pt(size, lines) * units::PX_PER_PT) as f32 } else { one_line(size) };
        need = need.max(h.min(546.0));
    }
    let Some(shm) = wb.sheet_mut(si) else { return };
    let e = shm.rows.entry(row).or_default();
    e.size = if (need - default).abs() < 0.5 { None } else { Some(need) };
    if *e == kition_sheet_model::LineInfo::default() {
        shm.rows.remove(&row);
    }
}

/// Sizes every row of an opened workbook that has no height of its own (no `customHeight`) when
/// it opens: their stored heights are only what the last application
/// worked out.
pub fn fit_opened_rows(wb: &mut Workbook) {
    for si in 0..wb.sheets.len() {
        let Some(sh) = wb.sheet(si) else { continue };
        let mut rows: Vec<u32> = sh.rows.iter().filter(|(_, i)| !i.custom && i.size.is_some()).map(|(r, _)| *r).collect();
        if let Some(used) = sh.cells.used_range() {
            // Bounded: a sheet of a million rows is fitted where it has content.
            for (c, _) in sh.cells.iter_range(used).take(2_000_000) {
                rows.push(c.row);
            }
        }
        fit_heights(wb, rows.into_iter().map(|row| (si, row)).collect());
    }
}

impl Ctx<'_> {
    pub fn sheet_index(&self) -> usize {
        self.wb.active_sheet
    }
    pub fn sheet_mut(&mut self, i: usize) -> Result<&mut kition_sheet_model::Sheet> {
        self.wb.sheet_mut(i).ok_or_else(|| EngineError::Other("no such sheet".into()))
    }
    pub fn touch(&mut self, sheet: usize, c: CellRef) {
        self.changed.push((sheet, c));
    }
}
