//! Data tab: sort, filter, remove duplicates, text to columns, data validation, outline.

use std::cmp::Ordering;
use std::sync::Arc;

use kition_sheet_core::date::DateTime;
use kition_sheet_core::{CellRef, RangeRef, Value, sort_compare};
use kition_sheet_formula::{Expr, RefKind, SheetSel};
use kition_sheet_model::*;
use serde_json::{Value as Json, json};

use super::*;
use crate::cf::CellRule;
use crate::selection::current_region;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!("data.sortAscending", "Sort A to Z", ["Data", "Sort & Filter"], None, "{range?, column?: \"B\"}", has_doc, |s, p| quick_sort(
            s, p, true
        )),
        cmd!("data.sortDescending", "Sort Z to A", ["Data", "Sort & Filter"], None, "{range?, column?}", has_doc, |s, p| quick_sort(s, p, false)),
        cmd!(
            "data.sort",
            "Sort…",
            ["Data", "Sort & Filter"],
            None,
            "{range?, header?: bool, keys: [{column: \"B\", row?: 2 (instead of column, with orientation columns), order: asc|desc, by?: values|cellColor|fontColor, customList?: [..]}], orientation?: rows|columns, matchCase?} → {sorted: range, changed?: false when the cells were in this order already}",
            has_doc,
            sort
        ),
        cmd!(
            "data.filter",
            "Filter",
            ["Data", "Sort & Filter"],
            Some("Cmd+Shift+L"),
            "{range?} toggles AutoFilter on the current region",
            has_doc,
            toggle_filter
        ),
        cmd!(
            "data.filterBy",
            "Filter Column",
            [],
            None,
            "{column: \"B\" (or 0-based offset), cell?: \"B3\" (a filter's header cell: which filter, the sheet's or a table's, and the column), table?: name (a table's own filter), values?: [..], blanks?: bool, custom?: {operator: \"=\"|\"<>\"|\">\"|\">=\"|\"<\"|\"<=\"|beginsWith|endsWith|contains|notContains, value: \"10\", secondOperator?, secondValue?, and?}, criterion?: the criterion as data.filterValues reads it, top?: {count?: how many values (default 10), or with percent their share as a ratio 0 to 1 (default 0.1), bottom?, percent?}, aboveAverage?: bool, clear?: bool}",
            has_doc,
            filter_by
        ),
        cmd!(
            "data.clearFilter",
            "Clear",
            ["Data", "Sort & Filter"],
            None,
            "{cell?: \"B3\" | table?: name (a table's filter; default the sheet's, or the active cell's table when the sheet has none)}",
            has_doc,
            clear_filter
        ),
        cmd!(
            query "data.filterValues",
            "Filter Values",
            [],
            None,
            "{cell?: \"B3\" (a filter's header cell; default the active cell)} → {range, table, column, header, kind: text|number|date, values: [{text, count, checked}], blanks: {count, checked}|null, unlisted?: rows whose values are past the 10,000 listed, criterion, filtered: [columns]}: what a filter button's list shows",
            has_doc,
            filter_values_cmd
        ),
        cmd!("data.reapply", "Reapply", ["Data", "Sort & Filter"], None, "{sheet?}", has_doc, reapply),
        cmd!(
            "data.removeDuplicates",
            "Remove Duplicates",
            ["Data", "Data Tools"],
            None,
            "{range?, columns?: [\"A\",\"C\"], header?: bool}",
            has_doc,
            remove_duplicates
        ),
        cmd!(
            "data.textToColumns",
            "Text to Columns",
            ["Data", "Data Tools"],
            None,
            "{range?: str (an A1 range of one column; default the selection), delimiters?: [\",\", \"\t\", \" \", \";\"] (each one character; tab is \"\t\"), other?: str (one more delimiter character, e.g. \"|\"), fixedWidths?: [int] (column widths in characters, instead of delimiters), treatConsecutive?: bool, textQualifier?: str (one character that quotes a field; default the double quote), destination?: \"B1\" (the top-left cell of the result; default the range start)}",
            has_doc,
            text_to_columns
        ),
        cmd!(
            "data.validation",
            "Data Validation…",
            ["Data", "Data Tools"],
            None,
            "{range?, kind: any|whole|decimal|list|date|time|textLength|custom, operator?: between|notBetween|equal|notEqual|greaterThan|lessThan|greaterThanOrEqual|lessThanOrEqual, value, secondValue?, ignoreBlank?, dropdown?, showInput?: bool (default true), inputTitle?, inputMessage?, showError?: bool (default true), errorStyle?: stop|warning|information, errorTitle?, errorMessage?, clear?: bool} → {index, range}",
            has_doc,
            validation
        ),
        cmd!(query "data.validate", "Check Value Against Validation", [], None, "{cell?, input} → {ok, message?}", has_doc, validate_cmd),
        cmd!(noundo "data.circleInvalid", "Circle Invalid Data", ["Data", "Data Tools", "Data Validation"], None, "{} → invalid cells", has_doc, circle_invalid),
        cmd!(
            "data.group",
            "Group",
            ["Data", "Outline"],
            Some("Cmd+Shift+K"),
            "{rows?: \"2:5\" | cols?: \"B:C\", sheet?} → {id: \"Sheet1!2:5\", rows | cols}",
            has_doc,
            |s, p| group(s, p, true)
        ),
        cmd!("data.ungroup", "Ungroup", ["Data", "Outline"], Some("Cmd+Shift+J"), "{rows? | cols?, sheet?}", has_doc, |s, p| group(s, p, false)),
        cmd!("data.hideDetail", "Hide Detail", ["Data", "Outline"], None, "{rows? | cols?}", has_doc, |s, p| detail(s, p, true)),
        cmd!("data.showDetail", "Show Detail", ["Data", "Outline"], None, "{rows? | cols?}", has_doc, |s, p| detail(s, p, false)),
        cmd!(
            "data.subtotal",
            "Subtotal",
            ["Data", "Outline"],
            None,
            "{range?, sheet?: name or index (default the active sheet, or the sheet `range` names; another sheet needs `range`), groupBy: \"A\", function?: sum|count|average|max|min|product, columns: [\"C\"], header?: true}",
            has_doc,
            subtotal
        ),
    ]
}

fn col_param(v: Option<&Json>, base: u32) -> Option<u32> {
    match v? {
        Json::String(s) => kition_sheet_core::letters_to_col(s.trim_start_matches('$')),
        Json::Number(n) => n.as_u64().and_then(|o| u32::try_from(o).ok()).and_then(|o| base.checked_add(o)),
        _ => None,
    }
}

/// The range a data command works on: the selection when it's a block, else the current
/// region (trimmed to the used range for whole columns).
pub fn data_range(s: &Session, p: &Json) -> Result<RangeRef> {
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    if p.get("range").is_some() {
        return target_range(s, p);
    }
    if let Some(t) = sh.table_at(d.selection.active) {
        return Ok(t.data_range().map(|dr| RangeRef::new(t.range.start, dr.end)).unwrap_or(t.range));
    }
    let sel = d.selection.current();
    if !sel.is_single() {
        // An empty sheet has no data to work on: just the active cell.
        let Some(used) = sh.used_range() else { return Ok(RangeRef::cell(d.selection.active)) };
        return Ok(sel.intersection(&used).unwrap_or(sel));
    }
    Ok(current_region(sh, d.selection.active))
}

/// The header guess: the first row is text over a column of numbers, or is bold.
fn guess_header(wb: &Workbook, sh: &Sheet, r: RangeRef) -> bool {
    if let Some(t) = sh.table_at(r.start) {
        return t.header_row;
    }
    if r.height() < 2 {
        return false;
    }
    let mut votes = 0i32;
    for c in r.start.col..=r.end.col {
        let a = sh.value(CellRef::new(r.start.row, c));
        let b = sh.value(CellRef::new(r.start.row + 1, c));
        if a.is_text() && !b.is_text() && !b.is_empty() {
            votes += 1;
        }
        if wb.styles.get(sh.style_id(CellRef::new(r.start.row, c))).font.bold
            != wb.styles.get(sh.style_id(CellRef::new(r.start.row + 1, c))).font.bold
        {
            votes += 1;
        }
        if a.is_text() && b.is_text() {
            votes -= 0;
        }
    }
    votes > 0
}

#[derive(Clone)]
struct SortKey {
    /// The column whose cells the rows are sorted by, or the row whose cells the columns are.
    line: u32,
    desc: bool,
    by: String,
    list: Option<Vec<String>>,
}

/// One of `data.sort`'s keys: a column by its letter, or a row by its number when the columns are
/// sorted. It may be outside the range.
fn key_param(k: &Json, by_cols: bool) -> Result<SortKey> {
    let example = if by_cols { r#"{"row": 2, "order": "desc"}"# } else { r#"{"column": "B", "order": "desc"}"# };
    if let Some(other) = k.as_object().and_then(|k| k.keys().find(|name| !["column", "row", "order", "by", "customList"].contains(&name.as_str()))) {
        let line = if by_cols { "row" } else { "column" };
        return Err(bad(
            "data.sort",
            format!(
                r#"a sort key has no `{other}`: it has `{line}`, `order` ("asc", or "desc" for descending), `by` and `customList`, such as {example}"#
            ),
        ));
    }
    let given = |name: &str| k.get(name).filter(|v| !v.is_null());
    let line = match (given("column"), given("row")) {
        (Some(Json::String(column)), None) if !by_cols => kition_sheet_core::letters_to_col(column.trim_start_matches('$')),
        (None, Some(row)) if by_cols => {
            row.as_u64().and_then(|row| u32::try_from(row).ok()).and_then(|row| row.checked_sub(1)).filter(|row| *row < kition_sheet_core::MAX_ROWS)
        }
        _ => None,
    };
    let line = line.ok_or_else(|| {
        let form = if by_cols {
            format!(r#"with `orientation: "columns"` a sort key names a row by its number from 1 to 1048576, such as {example}"#)
        } else {
            format!(r#"a sort key names a column by its letter, such as {example} (to sort columns by a row, give `orientation: "columns"`)"#)
        };
        bad("data.sort", format!("{form}, got {k}"))
    })?;
    Ok(SortKey {
        line,
        desc: word_param("data.sort", k, "order", &[("asc", false), ("desc", true)], false)?,
        by: word_param("data.sort", k, "by", &[("values", "values"), ("cellColor", "cellColor"), ("fontColor", "fontColor")], "values")?.to_string(),
        list: k.get("customList").and_then(Json::as_array).map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()),
    })
}

fn quick_sort(s: &mut Session, p: &Json, asc: bool) -> Result<Json> {
    let r = data_range(s, p)?;
    let col = match p.get("column") {
        None | Some(Json::Null) => s.doc()?.selection.active.col.clamp(r.start.col, r.end.col),
        Some(given) => col_param(Some(given), r.start.col).filter(|col| (r.start.col..=r.end.col).contains(col)).ok_or_else(|| {
            bad(
                if asc { "data.sortAscending" } else { "data.sortDescending" },
                format!("`column` is a column of {} by its letter (\"B\") or its offset from 0, got {given}", r.a1()),
            )
        })?,
    };
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    let body = sort_body(&d.wb, sh, r, None, false);
    do_sort(s, body, vec![SortKey { line: col, desc: !asc, by: "values".into(), list: None }], false, false)
}

fn sort(s: &mut Session, p: &Json) -> Result<Json> {
    let r = data_range(s, p)?;
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    let header = bool_param(p, "header").unwrap_or_else(|| guess_header(&d.wb, sh, r));
    let by_cols = word_param("data.sort", p, "orientation", &[("rows", false), ("columns", true)], false)?;
    let case = bool_param(p, "matchCase").unwrap_or(false);
    let keys: Vec<SortKey> = match p.get("keys") {
        None | Some(Json::Null) => Vec::new(),
        Some(Json::Array(keys)) => keys.iter().map(|k| key_param(k, by_cols)).collect::<Result<_>>()?,
        Some(other) => {
            return Err(bad("data.sort", format!(r#"`keys` is a list of sort keys, such as [{{"column": "B", "order": "desc"}}], got {other}"#)));
        }
    };
    if keys.is_empty() {
        s.ui_requests.push(crate::UiRequest::Dialog("sort".into(), json!({"range": r.a1(), "header": header})));
        return ok();
    }
    if keys.len() > 64 {
        return Err(bad("data.sort", "too many sort levels (64 max)"));
    }
    let body = sort_body(&d.wb, sh, r, Some(header), by_cols);
    do_sort(s, body, keys, by_cols, case)
}

/// The cells a sort can move, excluding the header along the sorted axis.
pub fn sort_body(wb: &Workbook, sh: &Sheet, r: RangeRef, header: Option<bool>, by_cols: bool) -> RangeRef {
    let header = header.unwrap_or_else(|| guess_header(wb, sh, r));
    if by_cols {
        if header && r.width() > 1 { RangeRef::new(CellRef::new(r.start.row, r.start.col + 1), r.end) } else { r }
    } else if header && r.height() > 1 {
        RangeRef::new(CellRef::new(r.start.row + 1, r.start.col), r.end)
    } else {
        r
    }
}

/// The refusal of a command that found no data in the cells it was given: the data is on another
/// sheet or in other cells, so it names those it looked at.
fn nothing_to(act: &str, sh: &Sheet, r: RangeRef, why: &str) -> EngineError {
    let place = format!("{}!{}", crate::formula::printer::quote_sheet(&sh.name), r.a1());
    bad("", format!("there is nothing to {act}: {place} {why}. Give the cells of the data with their sheet, such as \"Data!A1:C9\""))
}

/// The cells of the range where something is read ([`Sheet::value`]): those with a value or a formula of
/// their own, a zero too and a format alone not, and those a formula in another cell fills with its results.
fn filled(sh: &Sheet, r: RangeRef) -> impl Iterator<Item = CellRef> + '_ {
    let own = sh.cells.iter_range(r).filter(|(_, cell)| cell.formula.is_some() || !cell.value.is_empty()).map(|(at, _)| at);
    let results = sh.spill.range(r.start..=r.end).filter(move |(at, value)| r.contains(**at) && !value.is_empty()).map(|(at, _)| *at);
    own.chain(results)
}

/// Whether something is read in a cell of the range ([`filled`]).
fn has_data(sh: &Sheet, r: RangeRef) -> bool {
    filled(sh, r).next().is_some()
}

/// Whether a sort of `body` has anything to move: a cell with a value, a formula or only a format, a note,
/// a link, a picture, an object that follows its cells (`sorted_anchor`), and what a person gave the rows
/// themselves. The results of a formula in another cell are not moved, nor is an object pinned to its place.
fn has_to_move(sh: &Sheet, body: RangeRef, by_cols: bool) -> bool {
    let mut carried = sh.comments.keys().chain(sh.hyperlinks.keys()).chain(sh.cell_pictures.keys());
    let mut anchors = sh.images.iter().map(|o| o.anchor).chain(sh.charts.iter().map(|o| o.anchor)).chain(sh.shapes.iter().map(|o| o.anchor));
    sh.cells.iter_range(body).next().is_some()
        || carried.any(|at| body.contains(*at))
        || anchors.any(|anchor| anchor.mode != AnchorMode::Absolute && body.contains(anchor.cell))
        || !by_cols && sh.rows.range(body.start.row..=body.end.row).any(|(_, info)| info.custom || info.style.is_some() || info.outline > 0)
}

/// Refuses a sort with nothing to move ([`has_to_move`]), whatever it goes by, and one by values with a key
/// that has nothing in it in the lines to sort. The data is on another sheet or in another column then,
/// so the refusal says which cells were looked at. A colour is no value: a cell without one has a colour.
fn has_values(sh: &Sheet, body: RangeRef, keys: &[SortKey], by_cols: bool) -> Result<()> {
    if !has_to_move(sh, body, by_cols) {
        let why = if has_data(sh, body) { "holds only the results of a formula in another cell, which stay where it puts them" } else { "is empty" };
        return Err(nothing_to("sort", sh, body, why));
    }
    let cells = |k: &SortKey| {
        if by_cols {
            RangeRef::new(CellRef::new(k.line, body.start.col), CellRef::new(k.line, body.end.col))
        } else {
            RangeRef::new(CellRef::new(body.start.row, k.line), CellRef::new(body.end.row, k.line))
        }
    };
    let Some(empty) = keys.iter().find(|k| k.by == "values" && !has_data(sh, cells(k))) else { return Ok(()) };
    let letters = kition_sheet_core::col_to_letters;
    let (key, lines) = if by_cols {
        (format!("row {}", empty.line + 1), format!("columns {} to {}", letters(body.start.col), letters(body.end.col)))
    } else {
        (format!("column {}", letters(empty.line)), format!("rows {} to {}", body.start.row + 1, body.end.row + 1))
    };
    let line = if by_cols { "row" } else { "column" };
    Err(bad(
        "",
        format!("{key} is empty in {lines} of sheet `{}`, so there is nothing to sort by: a sort key is a {line} with values there", sh.name),
    ))
}

/// Sorts `body` by `keys`, one edit; an order that is there already is none, and says so.
fn do_sort(s: &mut Session, body: RangeRef, keys: Vec<SortKey>, by_cols: bool, case: bool) -> Result<Json> {
    if body.count() > 20_000_000 {
        return Err(bad("data.sort", "range too large"));
    }
    let wb = &s.doc()?.wb;
    let sheet = wb.active_sheet;
    let sh = wb.active().ok_or(EngineError::NoDocument)?;
    if sh.merges.iter().any(|m| m.intersects(&body) && !m.is_single()) {
        return Err(EngineError::Other("To do this, all the merged cells need to be the same size.".into()));
    }
    has_values(sh, body, &keys, by_cols)?;
    let line = |i: u32, k: u32| if by_cols { CellRef::new(k, body.start.col + i) } else { CellRef::new(body.start.row + i, k) };
    let order = {
        let n = if by_cols { body.width() } else { body.height() };
        let key_val = |i: u32, k: &SortKey| -> (Value, u32) {
            let c = line(i, k.line);
            let v = sh.value(c);
            let color = match k.by.as_str() {
                "cellColor" => {
                    wb.styles.get(sh.style_id(c)).fill.fg.resolve(&wb.theme).map(|[r, g, b]| u32::from_be_bytes([0, r, g, b])).unwrap_or(u32::MAX)
                }
                "fontColor" => {
                    wb.styles.get(sh.style_id(c)).font.color.resolve(&wb.theme).map(|[r, g, b]| u32::from_be_bytes([0, r, g, b])).unwrap_or(u32::MAX)
                }
                _ => 0,
            };
            (v, color)
        };
        let mut order: Vec<u32> = (0..n).collect();
        let keyed: Vec<Vec<(Value, u32)>> = (0..n).map(|i| keys.iter().map(|k| key_val(i, k)).collect()).collect();
        order.sort_by(|&a, &b| {
            for (ki, k) in keys.iter().enumerate() {
                let (va, ca) = &keyed[a as usize][ki];
                let (vb, cb) = &keyed[b as usize][ki];
                let o = if k.by != "values" {
                    ca.cmp(cb)
                } else if let Some(list) = &k.list {
                    let pos = |v: &Value| v.as_text().and_then(|t| list.iter().position(|x| x.eq_ignore_ascii_case(t))).unwrap_or(usize::MAX);
                    pos(va).cmp(&pos(vb))
                } else if case && va.is_text() && vb.is_text() {
                    va.as_text().unwrap_or("").cmp(vb.as_text().unwrap_or(""))
                } else {
                    sort_compare(va, vb)
                };
                // Blanks always sort last, whatever the order; by a colour, a cell without a value is no blank.
                let blank = k.by == "values" && (va.is_empty() || vb.is_empty());
                let o = if k.desc && !blank { o.reverse() } else { o };
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        });
        order
    };
    if order.iter().enumerate().all(|(i, &o)| i as u32 == o) {
        return Ok(json!({"sorted": body.a1(), "changed": false}));
    }
    edit(s, |cx| {
        let Some(sh) = cx.wb.sheet(sheet) else { return Ok(Json::Null) };
        // Floating objects anchored inside the sorted body travel with their lines, unless they
        // are pinned absolutely ("Don't move or size with cells", `editAs="absolute"`). Reordering
        // is the inverse of `order`: `dst_of[src] = dst`.
        let dst_of: Vec<u32> = {
            let mut v = vec![0u32; order.len()];
            for (dst_i, &src_i) in order.iter().enumerate() {
                if let Some(slot) = v.get_mut(src_i as usize) {
                    *slot = dst_i as u32;
                }
            }
            v
        };
        // An array moves as a rectangle. Its lines must keep their order and spacing,
        // and a sort cutting through it must leave every intersecting line in place.
        let index = |at: CellRef| if by_cols { at.col - body.start.col } else { at.row - body.start.row };
        // Neither a part of an array nor the cell it is entered in may come to be in a table by a sort.
        let in_table = |r: RangeRef| sh.tables.iter().any(|t| t.range.intersects(&r));
        for array in sh.cells.iter().filter_map(|(_, cell)| cell.formula.as_ref()?.array) {
            let Some(part) = array.intersection(&body) else { continue };
            let mut delta = None;
            for src in index(part.start)..=index(part.end) {
                let Some(&dst) = dst_of.get(src as usize) else { continue };
                let shift = i64::from(dst) - i64::from(src);
                if (array != part && shift != 0) || delta.is_some_and(|first| first != shift) {
                    return Err(EngineError::Other("You can't change part of an array.".into()));
                }
                delta = Some(shift);
            }
            // Nor does it go into a table, which takes none (`table.insert`).
            let shift = delta.unwrap_or(0);
            let (rows, cols) = if by_cols { (0, shift) } else { (shift, 0) };
            let lands = RangeRef::new(array.start.offset_clamped(rows, cols), array.end.offset_clamped(rows, cols));
            let enters = |was: RangeRef, now: RangeRef| !in_table(was) && in_table(now);
            if shift != 0 && !array.is_single() && (enters(array, lands) || enters(RangeRef::cell(array.start), RangeRef::cell(lands.start))) {
                return Err(EngineError::Other("Multi-cell array formulas aren't allowed in tables.".into()));
            }
        }
        // Move whole lines (cells with formulas adjusted for relative references). As Excel, a
        // reference that names a sheet, the sorted one too, stays as written.
        let lanes: Vec<u32> = if by_cols { (body.start.row..=body.end.row).collect() } else { (body.start.col..=body.end.col).collect() };
        let mut moved: Vec<(CellRef, Option<Cell>)> = Vec::with_capacity(body.count() as usize);
        let mut pictures = Vec::new();
        // A cell's note or thread and its link go with the cell.
        let mut comments = Vec::new();
        let mut links = Vec::new();
        for (dst_i, &src_i) in order.iter().enumerate() {
            for &k in &lanes {
                let src = line(src_i, k);
                let dst = line(dst_i as u32, k);
                let mut cell = sh.cell(src).cloned();
                if let Some(c) = cell.as_mut()
                    && let Some(f) = &c.formula
                {
                    let (dr, dc) = (dst.row as i64 - src.row as i64, dst.col as i64 - src.col as i64);
                    let moved = f.expr().map_or_else(
                        || Formula::clone(f),
                        |e| {
                            let shifted = e.map(&mut |x| match x {
                                kition_sheet_formula::Expr::Ref(r) if r.sheet == kition_sheet_formula::SheetSel::Current => {
                                    kition_sheet_formula::adjust::shift_relative(kition_sheet_formula::Expr::Ref(r), dr, dc)
                                }
                                other => other,
                            });
                            Formula::from_expr(shifted)
                        },
                    );
                    let array = f.array.map(|a| RangeRef::new(dst, a.end.offset_clamped(dr, dc)));
                    c.formula = Some(Arc::new(Formula { array, ..moved }));
                }
                if let Some(picture) = sh.cell_pictures.get(&src) {
                    pictures.push((dst, picture.clone()));
                }
                if let Some(comment) = sh.comments.get(&src) {
                    // A range's rows do not stay together in a sort: a thread about one keeps its
                    // cell alone.
                    let mut comment = comment.clone();
                    comment.range = None;
                    comments.push((dst, comment));
                }
                if let Some(link) = sh.hyperlinks.get(&src) {
                    links.push((dst, link.clone()));
                }
                moved.push((dst, cell));
            }
        }
        // Row heights travel with rows.
        let heights: Vec<Option<LineInfo>> =
            if by_cols { vec![] } else { order.iter().map(|&i| sh.rows.get(&(body.start.row + i)).copied()).collect() };
        let objs: Vec<Anchor> =
            sh.images.iter().map(|o| o.anchor).chain(sh.charts.iter().map(|o| o.anchor)).chain(sh.shapes.iter().map(|o| o.anchor)).collect();
        let shm = cx.sheet_mut(sheet)?;
        for (c, cell) in &moved {
            match cell {
                Some(x) => shm.set_cell(*c, x.clone()),
                None => {
                    shm.remove_cell(*c);
                }
            }
        }
        shm.cell_pictures.extend(pictures);
        shm.comments.retain(|c, _| !body.contains(*c));
        shm.comments.extend(comments);
        shm.hyperlinks.retain(|c, _| !body.contains(*c));
        shm.hyperlinks.extend(links);
        for (i, h) in heights.into_iter().enumerate() {
            let row = body.start.row + i as u32;
            match h {
                Some(info) => {
                    shm.rows.insert(row, LineInfo { hidden: shm.rows.get(&row).is_some_and(|x| x.hidden), ..info });
                }
                None => {
                    if let Some(e) = shm.rows.get_mut(&row) {
                        e.size = None;
                    }
                }
            }
        }
        // Re-anchor the floating objects. `objs` was collected as images ++ charts ++ shapes, so the
        // same index maps straight onto each vec.
        // Only objects anchored inside the sorted block move: within its lines on the sort axis
        // and within its span on the other axis (a picture beside the block stays put).
        let b0 = if by_cols { body.start.col } else { body.start.row };
        let (o0, o1) = if by_cols { (body.start.row, body.end.row) } else { (body.start.col, body.end.col) };
        let ni = shm.images.len();
        let nch = shm.charts.len();
        for (i, a) in objs.into_iter().enumerate() {
            let other = if by_cols { a.cell.row } else { a.cell.col };
            if other < o0 || other > o1 {
                continue;
            }
            let na = sorted_anchor(a, by_cols, b0, &dst_of);
            if na != a {
                if i < ni {
                    if let Some(o) = shm.images.get_mut(i) {
                        o.anchor = na;
                    }
                } else if i < ni + nch {
                    if let Some(o) = shm.charts.get_mut(i - ni) {
                        o.anchor = na;
                    }
                } else if let Some(o) = shm.shapes.get_mut(i - ni - nch) {
                    o.anchor = na;
                }
            }
        }
        for (c, _) in moved {
            cx.changed.push((sheet, c));
        }
        // A filter shows the rows its criteria let through, wherever the sort put them.
        reapply_criteria(&mut cx.wb, sheet);
        cx.structural = true;
        Ok(Json::Null)
    })?;
    // The formulas that moved have their results only now, and a filter shows rows by what they
    // answer: it runs again when it reads other values than it did above.
    let state = s.doc()?;
    if state.wb.sheet(sheet).is_some_and(|sh| criteria_stale(&state.wb, sh)) {
        edit(s, |cx| {
            reapply_criteria(&mut cx.wb, sheet);
            cx.structural = true;
            Ok(())
        })?;
    }
    Ok(json!({"sorted": body.a1()}))
}

/// Re-anchors one floating object for a sort: its anchor cell goes where the sort puts its line
/// (`dst_of`, for the lines from `b0` on), and it keeps its size. The lines it reaches over go each to
/// their own place, so there is no extent of cells left to fit it to, whether it sizes with cells or not.
/// One pinned to its place ("Don't move or size with cells") stays.
fn sorted_anchor(a: Anchor, by_cols: bool, b0: u32, dst_of: &[u32]) -> Anchor {
    let line = if by_cols { a.cell.col } else { a.cell.row };
    let Some(&dst) = line.checked_sub(b0).and_then(|i| dst_of.get(i as usize)).filter(|_| a.mode != AnchorMode::Absolute) else { return a };
    let cell = if by_cols { CellRef::new(a.cell.row, b0 + dst) } else { CellRef::new(b0 + dst, a.cell.col) };
    Anchor { cell, ..a }
}

// ---------------------------------------------------------------- filter

fn toggle_filter(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = s.doc()?.wb.active_sheet;
    let has = s.doc()?.wb.sheet(sheet).is_some_and(|sh| sh.autofilter.is_some());
    // The table the cells named are in; the person's own only when none are.
    let at = if p.get("range").is_some() { target_range(s, p)?.start } else { s.doc()?.selection.active };
    let in_table = s.doc()?.wb.sheet(sheet).and_then(|sh| sh.table_at(at)).map(|t| t.name.clone());
    if let Some(name) = in_table {
        return edit(s, |cx| {
            let sh = cx.sheet_mut(sheet)?;
            if let Some(t) = sh.tables.iter_mut().find(|t| t.name == name) {
                t.filter_button = !t.filter_button;
            }
            Ok(Json::Null)
        });
    }
    if has {
        return edit(s, |cx| {
            let sh = cx.sheet_mut(sheet)?;
            if let Some(filter) = sh.autofilter.take()
                && !filter.criteria.is_empty()
            {
                for (&row, info) in &mut sh.rows {
                    if filter.range.start.row < row && row <= filter.range.end.row {
                        info.hidden = false;
                    }
                }
            }
            cx.structural = true;
            Ok(json!({"filter": false}))
        });
    }
    let r = data_range(s, p)?;
    edit(s, |cx| {
        cx.sheet_mut(sheet)?.autofilter = Some(AutoFilter { range: r, criteria: vec![], extra: vec![] });
        Ok(json!({"filter": true, "range": r.a1()}))
    })
}

/// A filter on the sheet: its own AutoFilter, or a table's header buttons. `range` runs from the
/// header row down to the last row filtered (a table's totals row excluded).
#[derive(Clone, Debug)]
pub struct FilterScope {
    pub range: RangeRef,
    pub criteria: Vec<(u32, FilterCriterion)>,
    /// The table's name, for a table's filter.
    pub table: Option<String>,
}

/// What a table's header buttons filter: its header row down to its last data row; `None` without
/// a header row or buttons.
pub(crate) fn table_filter_range(t: &Table) -> Option<RangeRef> {
    let end = if t.totals_row { t.range.end.row.saturating_sub(1).max(t.range.start.row) } else { t.range.end.row };
    (t.header_row && t.filter_button).then(|| RangeRef::new(t.range.start, CellRef::new(end, t.range.end.col)))
}

/// The sheet's filters: its AutoFilter, then each table with a header row and filter buttons.
pub fn filter_scopes(sh: &Sheet) -> Vec<FilterScope> {
    let mut out: Vec<FilterScope> =
        sh.autofilter.iter().map(|af| FilterScope { range: af.range, criteria: af.criteria.clone(), table: None }).collect();
    for t in &sh.tables {
        if let Some(range) = table_filter_range(t) {
            out.push(FilterScope { range, criteria: t.criteria.clone(), table: Some(t.name.clone()) });
        }
    }
    out
}

/// The filter whose header row holds `cell` (a filter button's cell), else the one around it.
pub fn filter_scope_at(sh: &Sheet, cell: CellRef) -> Option<FilterScope> {
    let scopes = filter_scopes(sh);
    let header = |f: &FilterScope| f.range.start.row == cell.row && (f.range.start.col..=f.range.end.col).contains(&cell.col);
    scopes.iter().find(|f| header(f)).or_else(|| scopes.iter().find(|f| f.range.contains(cell))).cloned()
}

/// The filter a call names: `table`, else the one whose header holds `cell`, else the sheet's
/// AutoFilter, else the table around the active cell.
pub fn named_scope(s: &Session, p: &Json) -> Result<Option<FilterScope>> {
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    if let Some(name) = str_param(p, "table") {
        let found = filter_scopes(sh).into_iter().find(|f| f.table.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(name)));
        return found.map(Some).ok_or_else(|| bad("data.filterBy", format!("no table `{name}` with filter buttons")));
    }
    if let Some(cell) = cell_param(p, "cell") {
        return Ok(filter_scope_at(sh, cell));
    }
    if let Some(af) = &sh.autofilter {
        return Ok(Some(FilterScope { range: af.range, criteria: af.criteria.clone(), table: None }));
    }
    Ok(sh.table_at(d.selection.active).and_then(|t| filter_scope_at(sh, t.range.start)))
}

fn filter_by(s: &mut Session, p: &Json) -> Result<Json> {
    let unnamed = || bad("data.filterBy", "give `column` (its letters, such as \"B\"), or `cell`, a cell of its header");
    if p.get("column").is_none_or(Json::is_null) && p.get("cell").is_none_or(Json::is_null) {
        return Err(unnamed());
    }
    let sheet = s.doc()?.wb.active_sheet;
    let scope = match named_scope(s, p)? {
        Some(scope) => scope,
        None => {
            toggle_filter(s, &json!({}))?;
            let sh = s.doc()?.wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
            let af = sh.autofilter.clone().ok_or_else(|| EngineError::Other("no filter".into()))?;
            FilterScope { range: af.range, criteria: af.criteria, table: None }
        }
    };
    let col = col_param(p.get("column"), scope.range.start.col).or_else(|| cell_param(p, "cell").map(|c| c.col)).ok_or_else(unnamed)?;
    if col < scope.range.start.col || col > scope.range.end.col {
        return Err(bad("data.filterBy", "column outside the filter range"));
    }
    let off = col - scope.range.start.col;
    let crit = if bool_param(p, "clear").unwrap_or(false) {
        None
    } else if let Some(c) = p.get("criterion") {
        // The criterion as `data.filterValues` reads it, written back unchanged.
        let criterion: FilterCriterion = serde_json::from_value(c.clone()).map_err(|e| {
            bad("data.filterBy", format!("`criterion` is a column's criterion as data.filterValues reads it ({{\"kind\": \"top\", \"count\": 10, \"bottom\": false, \"percent\": false}}; kind is one of values, custom, top, average, fillColor, fontColor, dates, timePeriod): {e}"))
        })?;
        match &criterion {
            FilterCriterion::Top10 { count, percent, .. } => {
                top_count(Some(&json!(count)), *percent)?;
            }
            FilterCriterion::Custom { a, b, .. } => {
                for (op, _) in std::iter::once(a).chain(b) {
                    if !CUSTOM_OPERATORS.contains(&op.as_str()) {
                        return Err(bad("data.filterBy", format!("unknown custom operator `{op}`: it is one of {}", CUSTOM_OPERATORS.join(", "))));
                    }
                }
            }
            _ => {}
        }
        Some(criterion)
    } else if let Some(vals) = p.get("values").and_then(Json::as_array) {
        Some(FilterCriterion::Values {
            values: vals.iter().map(super::edit::json_to_input).collect(),
            blanks: bool_param(p, "blanks").unwrap_or(false),
        })
    } else if let Some(c) = p.get("custom") {
        const CUSTOM: [&str; 5] = ["operator", "value", "secondOperator", "secondValue", "and"];
        if let Some(key) = c.as_object().and_then(|m| m.keys().find(|k| !CUSTOM.contains(&k.as_str()))) {
            return Err(bad("data.filterBy", format!("`custom` has no `{key}`: its members are {}", CUSTOM.join(", "))));
        }
        for key in ["operator", "secondOperator"] {
            if let Some(op) = c.get(key)
                && !op.as_str().is_some_and(|op| CUSTOM_OPERATORS.contains(&op))
            {
                return Err(bad("data.filterBy", format!("unknown custom {key} {op}: it is one of {}", CUSTOM_OPERATORS.join(", "))));
            }
        }
        let a =
            (c.get("operator").and_then(Json::as_str).unwrap_or("=").to_string(), c.get("value").map(super::edit::json_to_input).unwrap_or_default());
        let b = c
            .get("secondOperator")
            .and_then(Json::as_str)
            .map(|o| (o.to_string(), c.get("secondValue").map(super::edit::json_to_input).unwrap_or_default()));
        Some(FilterCriterion::Custom { a, b, and: c.get("and").and_then(Json::as_bool).unwrap_or(true) })
    } else if let Some(t) = p.get("top") {
        const TOP: [&str; 3] = ["count", "bottom", "percent"];
        if let Some(key) = t.as_object().and_then(|m| m.keys().find(|k| !TOP.contains(&k.as_str()))) {
            return Err(bad("data.filterBy", format!("`top` has no `{key}`: its members are {}", TOP.join(", "))));
        }
        let percent = t.get("percent").and_then(Json::as_bool).unwrap_or(false);
        Some(FilterCriterion::Top10 {
            bottom: t.get("bottom").and_then(Json::as_bool).unwrap_or(false),
            percent,
            count: top_count(t.get("count"), percent)?,
        })
    } else {
        bool_param(p, "aboveAverage").map(FilterCriterion::AboveAverage)
    };
    let table = scope.table.clone();
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        let criteria = match &table {
            Some(name) => sh.tables.iter_mut().find(|t| &t.name == name).map(|t| &mut t.criteria),
            None => sh.autofilter.as_mut().map(|a| &mut a.criteria),
        };
        if let Some(criteria) = criteria {
            criteria.retain(|(o, _)| *o != off);
            if let Some(c) = crit.clone() {
                criteria.push((off, c));
                criteria.sort_by_key(|(o, _)| *o);
            }
        }
        match &table {
            Some(name) => apply_table_filter(&mut cx.wb, sheet, name),
            None => apply_filter(&mut cx.wb, sheet),
        }
        cx.structural = true;
        Ok(Json::Null)
    })?;
    let hidden = s.doc()?.wb.sheet(sheet).map(|sh| sh.rows.values().filter(|r| r.hidden).count()).unwrap_or(0);
    Ok(json!({"hiddenRows": hidden}))
}

/// Does a value pass a custom comparison (`>`, `=*abc*`, `<>x`…)?
/// A top filter's `count`: how many values, or with `percent` their share as a ratio, 0 to 1.
fn top_count(given: Option<&Json>, percent: bool) -> Result<f64> {
    let Some(v) = given.filter(|v| !v.is_null()) else { return Ok(if percent { 0.1 } else { 10.0 }) };
    match v.as_f64() {
        Some(n) if percent && (0.0..=1.0).contains(&n) => Ok(n),
        Some(n) if !percent && n >= 0.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX) => Ok(n),
        _ if percent => {
            Err(bad("data.filterBy", format!("a top filter's `count` with `percent: true` is a ratio from 0 to 1 (0.1 for the top 10%), got {v}")))
        }
        _ => Err(bad("data.filterBy", format!("a top filter's `count` is a whole number of values (10 for the top 10), got {v}"))),
    }
}

/// The comparisons a custom filter takes.
const CUSTOM_OPERATORS: [&str; 10] = ["=", "<>", ">", ">=", "<", "<=", "beginsWith", "endsWith", "contains", "notContains"];

fn custom_ok(v: &Value, text: &str, op: &str, crit: &str) -> bool {
    let num = kition_sheet_core::parse::parse_number_text(crit);
    let cmp = match (v.as_f64(), num) {
        (Some(a), Some(b)) => a.partial_cmp(&b),
        _ => Some(kition_sheet_core::compare_text(text, crit)),
    };
    let wild = || super::edit::wildcard(&text.to_lowercase(), &crit.to_lowercase());
    match op {
        "=" => {
            if crit.contains(['*', '?']) {
                wild()
            } else {
                cmp == Some(Ordering::Equal)
            }
        }
        "<>" => {
            if crit.contains(['*', '?']) {
                !wild()
            } else {
                cmp != Some(Ordering::Equal)
            }
        }
        ">" => cmp == Some(Ordering::Greater),
        "<" => cmp == Some(Ordering::Less),
        ">=" => matches!(cmp, Some(Ordering::Greater | Ordering::Equal)),
        "<=" => matches!(cmp, Some(Ordering::Less | Ordering::Equal)),
        "beginsWith" => text.to_lowercase().starts_with(&crit.to_lowercase()),
        "endsWith" => text.to_lowercase().ends_with(&crit.to_lowercase()),
        "contains" => text.to_lowercase().contains(&crit.to_lowercase()),
        "notContains" => !text.to_lowercase().contains(&crit.to_lowercase()),
        _ => true,
    }
}

/// When the cell `c` is, where it holds a date.
fn date_at(wb: &Workbook, sh: &Sheet, c: CellRef) -> Option<DateTime> {
    let serial = sh.value(c).as_f64().filter(|_| crate::display::is_date_cell(wb, sh, c))?;
    kition_sheet_core::date::datetime_from_serial(wb.date_system, serial)
}

/// The texts among the `values` of a criterion `dates` that a date in the column `col` of `r` shows and
/// another value there too, a date or none. The dates are ticked by themselves, so such a text is that
/// of what is no date.
fn told_apart(wb: &Workbook, sh: &Sheet, r: RangeRef, col: u32, criterion: &FilterCriterion) -> std::collections::HashSet<String> {
    let mut apart = std::collections::HashSet::new();
    let FilterCriterion::Dates { values, .. } = criterion else { return apart };
    // What is first seen to show each text: the date, or `None` for what is none.
    let mut first: std::collections::HashMap<String, Option<Option<DateTime>>> = values.iter().map(|x| (x.to_ascii_lowercase(), None)).collect();
    if first.is_empty() {
        return apart;
    }
    for c in (r.start.row + 1..=r.end.row).map(|row| CellRef::new(row, col)).filter(|c| !sh.value(*c).is_empty()) {
        let text = crate::display::cell_text(wb, sh, c).to_ascii_lowercase();
        let Some(first) = first.get_mut(&text) else { continue };
        let at = date_at(wb, sh, c);
        if *first.get_or_insert(at) != at {
            apart.insert(text);
        }
    }
    apart
}

/// Whether the filter on the column with the header cell `at` shows a text and not the dates that look
/// like it.
pub fn tells_text_from_dates(wb: &Workbook, sheet: usize, at: CellRef) -> bool {
    let Some(sh) = wb.sheet(sheet) else { return false };
    let Some(scope) = filter_scope_at(sh, at) else { return false };
    let criterion = scope.criteria.iter().find(|(off, _)| scope.range.start.col.checked_add(*off) == Some(at.col));
    criterion.is_some_and(|(_, criterion)| !told_apart(wb, sh, scope.range, at.col, criterion).is_empty())
}

/// Whether the cell `c` meets a criterion told by its date: a cell of another kind has none. `apart`:
/// the texts that name no date ([`told_apart`]).
fn date_ok(wb: &Workbook, sh: &Sheet, c: CellRef, criterion: &FilterCriterion, apart: &std::collections::HashSet<String>, today: f64) -> bool {
    let v = sh.value(c);
    match criterion {
        FilterCriterion::Dates { blanks, .. } if v.is_empty() => *blanks,
        FilterCriterion::Dates { dates, values, .. } => {
            let at = date_at(wb, sh, c);
            let text = crate::display::cell_text(wb, sh, c);
            let named = at.is_none() || !apart.contains(&text.to_ascii_lowercase());
            at.is_some_and(|at| dates.iter().any(|span| span.holds(&at))) || (named && values.iter().any(|x| x.eq_ignore_ascii_case(&text)))
        }
        FilterCriterion::TimePeriod(period) => v.as_f64().is_some_and(|serial| period.holds(wb.date_system, serial, today)),
        _ => true,
    }
}

/// Which rows of a filter's range fail its criteria: (row, hidden) for every row below its header.
fn filtered_rows(wb: &Workbook, sh: &Sheet, r: RangeRef, criteria: &[(u32, FilterCriterion)]) -> Vec<(u32, bool)> {
    let mut hide = Vec::new();
    let today = kition_sheet_core::date::now_serial(wb.date_system);
    // Per column, the number a top or an average is told by.
    let mut bounds: std::collections::HashMap<u32, f64> = std::collections::HashMap::new();
    let mut apart: std::collections::HashMap<u32, std::collections::HashSet<String>> = std::collections::HashMap::new();
    for (off, c) in criteria {
        apart.insert(*off, told_apart(wb, sh, r, r.start.col + off, c));
        let numbers = || -> Vec<f64> {
            let col = r.start.col + off;
            (r.start.row + 1..=r.end.row).filter_map(|row| sh.value(CellRef::new(row, col)).as_f64()).collect()
        };
        let bound = match c {
            FilterCriterion::Top10 { bottom, percent, count } => {
                let mut sorted = numbers();
                sorted.sort_by(|a, b| if *bottom { a.partial_cmp(b) } else { b.partial_cmp(a) }.unwrap_or(Ordering::Equal));
                let k = if *percent { ((sorted.len() as f64) * *count).ceil() as usize } else { *count as usize };
                sorted.get(k.clamp(1, sorted.len().max(1)) - 1).copied()
            }
            FilterCriterion::AboveAverage(_) => Some(numbers()).filter(|n| !n.is_empty()).map(|n| n.iter().sum::<f64>() / n.len() as f64),
            _ => None,
        };
        bounds.extend(bound.map(|bound| (*off, bound)));
    }
    for row in r.start.row + 1..=r.end.row {
        let mut visible = true;
        for (off, crit) in criteria {
            let c = CellRef::new(row, r.start.col + off);
            let v = sh.value(c);
            let text = crate::display::cell_text(wb, sh, c);
            let ok = match crit {
                FilterCriterion::Values { values, blanks } => {
                    if v.is_empty() {
                        *blanks
                    } else {
                        values.iter().any(|x| x.eq_ignore_ascii_case(&text) || x.eq_ignore_ascii_case(&v.display()))
                    }
                }
                FilterCriterion::Dates { .. } | FilterCriterion::TimePeriod(_) => {
                    apart.get(off).is_some_and(|apart| date_ok(wb, sh, c, crit, apart, today))
                }
                FilterCriterion::Custom { a, b, and } => {
                    let x = custom_ok(&v, &text, &a.0, &a.1);
                    match b {
                        Some(b) => {
                            let y = custom_ok(&v, &text, &b.0, &b.1);
                            if *and { x && y } else { x || y }
                        }
                        None => x,
                    }
                }
                FilterCriterion::Top10 { bottom, .. } => {
                    v.as_f64().zip(bounds.get(off)).is_some_and(|(n, last)| if *bottom { n <= *last } else { n >= *last })
                }
                FilterCriterion::AboveAverage(above) => {
                    v.as_f64().zip(bounds.get(off)).is_some_and(|(n, avg)| if *above { n > *avg } else { n < *avg })
                }
                FilterCriterion::FillColor(col) => wb.styles.get(sh.style_id(c)).fill.fg == *col,
                FilterCriterion::FontColor(col) => wb.styles.get(sh.style_id(c)).font.color == *col,
            };
            if !ok {
                visible = false;
                break;
            }
        }
        hide.push((row, !visible));
    }
    hide
}

/// The rows a filter leaves out among those of `named`, which formatting, pasting formats and deleting
/// rows leave alone: the hidden ones that fail its criteria. One that meets them was hidden by hand and
/// is the command's as any other; under the sheet's own filter, where its value may have changed since
/// the filter ran, only when every row named is hidden.
pub(crate) fn left_out(wb: &Workbook, sheet: usize, named: &[RangeRef]) -> std::collections::HashSet<u32> {
    let mut out = std::collections::HashSet::new();
    let Some(sh) = wb.sheet(sheet) else { return out };
    let is_named = |row: u32| named.iter().any(|r| r.start.row <= row && row <= r.end.row);
    let hidden: std::collections::HashSet<u32> = sh.rows.iter().filter(|(row, info)| info.hidden && is_named(**row)).map(|(row, _)| *row).collect();
    if hidden.is_empty() {
        return out;
    }
    let in_view = named.iter().any(|r| (r.start.row..=r.end.row).any(|row| !hidden.contains(&row)));
    for scope in filter_scopes(sh).into_iter().filter(|scope| !scope.criteria.is_empty()) {
        if !hidden.iter().any(|row| scope.range.start.row < *row && *row <= scope.range.end.row) {
            continue;
        }
        let own = scope.table.is_none();
        let rows = filtered_rows(wb, sh, scope.range, &scope.criteria).into_iter();
        out.extend(rows.filter(|(row, fails)| hidden.contains(row) && (*fails || (own && in_view))).map(|(row, _)| row));
    }
    out
}

/// Hides the rows of a filter's range that fail its criteria and shows the others.
fn apply_scope(wb: &mut Workbook, sheet: usize, scope: &FilterScope) {
    let Some(sh) = wb.sheet(sheet) else { return };
    let hide = filtered_rows(wb, sh, scope.range, &scope.criteria);
    let Some(shm) = wb.sheet_mut(sheet) else { return };
    for (row, h) in hide {
        if h {
            shm.rows.entry(row).or_default().hidden = true;
        } else if let Some(e) = shm.rows.get_mut(&row) {
            e.hidden = false;
        }
    }
}

/// Hides rows of the autofilter range that fail any criterion, and applies the tables' filters
/// that have criteria.
pub(crate) fn apply_filter(wb: &mut Workbook, sheet: usize) {
    let Some(sh) = wb.sheet(sheet) else { return };
    for scope in filter_scopes(sh) {
        if scope.table.is_none() || !scope.criteria.is_empty() {
            apply_scope(wb, sheet, &scope);
        }
    }
}

/// Applies the filters that have criteria again (after the cells under them changed: a sort).
pub(crate) fn reapply_criteria(wb: &mut Workbook, sheet: usize) {
    let Some(sh) = wb.sheet(sheet) else { return };
    for scope in filter_scopes(sh).into_iter().filter(|f| !f.criteria.is_empty()) {
        apply_scope(wb, sheet, &scope);
    }
}

/// A deleted column may take the entire filter with it. Check its rows while we still
/// have the old values, and leave rows hidden by another filter alone.
pub(crate) fn show_unfiltered(wb: &mut Workbook, sheet: usize, before: &Workbook) {
    let (Some(old), Some(sh)) = (before.sheet(sheet), wb.sheet(sheet)) else { return };
    let now = filter_scopes(sh);
    let mut show = std::collections::HashSet::new();
    for was in filter_scopes(old).into_iter().filter(|f| !f.criteria.is_empty()) {
        if let Some(scope) = now.iter().find(|f| f.table == was.table) {
            if scope.criteria.len() < was.criteria.len() {
                apply_scope(wb, sheet, scope);
            }
            continue;
        }
        for (row, fails) in filtered_rows(before, old, was.range, &was.criteria) {
            if fails && old.is_row_hidden(row) {
                show.insert(row);
            }
        }
    }
    if show.is_empty() {
        return;
    }
    let Some(sh) = wb.sheet(sheet) else { return };
    for scope in now.iter().filter(|f| !f.criteria.is_empty()) {
        for (row, fails) in filtered_rows(wb, sh, scope.range, &scope.criteria) {
            if fails {
                show.remove(&row);
            }
        }
    }
    if let Some(sh) = wb.sheet_mut(sheet) {
        for row in show {
            if let Some(info) = sh.rows.get_mut(&row) {
                info.hidden = false;
            }
        }
    }
}

/// Whether a filter with criteria would show or hide other rows than it does, were it to run now.
fn criteria_stale(wb: &Workbook, sh: &Sheet) -> bool {
    let hidden = |row: &u32| sh.rows.get(row).is_some_and(|info| info.hidden);
    let mut scopes = filter_scopes(sh).into_iter().filter(|f| !f.criteria.is_empty());
    scopes.any(|f| filtered_rows(wb, sh, f.range, &f.criteria).iter().any(|(row, hide)| *hide != hidden(row)))
}

/// Applies one table's filter (its rows all show again when it has no criteria).
fn apply_table_filter(wb: &mut Workbook, sheet: usize, name: &str) {
    let Some(sh) = wb.sheet(sheet) else { return };
    if let Some(scope) = filter_scopes(sh).into_iter().find(|f| f.table.as_deref() == Some(name)) {
        apply_scope(wb, sheet, &scope);
    }
}

fn clear_filter(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = s.doc()?.wb.active_sheet;
    // A table's filter when the call names it or the active cell is in a filtered table and the
    // sheet has no filter of its own; else the sheet's.
    let table = match named_scope(s, p)? {
        Some(FilterScope { table: Some(name), .. })
            if p.get("table").is_some() || p.get("cell").is_some() || s.doc()?.wb.sheet(sheet).is_some_and(|sh| sh.autofilter.is_none()) =>
        {
            Some(name)
        }
        _ => None,
    };
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        match &table {
            Some(name) => {
                if let Some(t) = sh.tables.iter_mut().find(|t| &t.name == name) {
                    t.criteria.clear();
                }
                apply_table_filter(&mut cx.wb, sheet, name);
            }
            None => {
                if let Some(a) = sh.autofilter.as_mut() {
                    a.criteria.clear();
                }
                apply_filter(&mut cx.wb, sheet);
            }
        }
        cx.structural = true;
        Ok(Json::Null)
    })
}

/// Applies the filter of the sheet `sheet` names (default the active one) again.
fn reapply(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    edit(s, |cx| {
        apply_filter(&mut cx.wb, sheet);
        cx.structural = true;
        Ok(Json::Null)
    })
}

/// Most distinct values a filter's list offers (10,000).
const FILTER_VALUES_MAX: usize = 10_000;

/// `data.filterValues`: what a filter button's list shows for its column.
fn filter_values_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    let cell = cell_param(p, "cell").unwrap_or(d.selection.active);
    let Some(scope) = filter_scope_at(sh, cell) else { return Err(EngineError::Other("There's no filter here.".into())) };
    let col = cell.col.clamp(scope.range.start.col, scope.range.end.col);
    Ok(column_values(&d.wb, sh, &scope, col))
}

/// One value of a filter's list.
struct Listed {
    text: String,
    count: u32,
    checked: bool,
    /// When it is, for a date.
    at: Option<DateTime>,
}

/// The list as it is answered. A date that shows the same text as another value (12/01 of two years,
/// or a text 12/01) is told apart by its `date`, written as the criterion `dates` takes it.
fn listed(values: Vec<Listed>) -> Vec<Json> {
    // How many values show a text, and whether one of them is a date with a time of day.
    let mut same: std::collections::HashMap<String, (u32, bool)> = std::collections::HashMap::new();
    for value in &values {
        let told = same.entry(value.text.to_ascii_lowercase()).or_default();
        told.0 += 1;
        told.1 |= value.at.as_ref().is_some_and(|at| (at.hour, at.minute, at.second) != (0, 0, 0));
    }
    let date = |value: &Listed| {
        let (at, (shown, timed)) = (value.at.as_ref()?, same.get(&value.text.to_ascii_lowercase())?);
        let (year, time) = (u32::try_from(at.year).ok()?, [at.hour, at.minute, at.second]);
        let parts: Vec<u32> = [year, at.month, at.day].into_iter().chain(time.into_iter().filter(|_| *timed)).collect();
        DateSpan::new(&parts).filter(|_| *shown > 1).map(|span| span.to_string())
    };
    let mut out: Vec<(&Listed, u32, bool, Option<String>)> = Vec::with_capacity(values.len());
    for value in &values {
        let date = date(value);
        match out.last_mut() {
            // Two moments of one second are one entry.
            Some((last, count, checked, before)) if date.is_some() && *before == date && last.text == value.text => {
                *count += value.count;
                *checked |= value.checked;
            }
            _ => out.push((value, value.count, value.checked, date)),
        }
    }
    let entry = |(value, count, checked, date): (&Listed, u32, bool, Option<String>)| {
        let mut entry = json!({ "text": value.text, "count": count, "checked": checked });
        if let (Some(entry), Some(date)) = (entry.as_object_mut(), date) {
            entry.insert("date".to_owned(), json!(date));
        }
        entry
    };
    out.into_iter().map(entry).collect()
}

/// The distinct values of a filter's column, in sort order, with how many rows hold each and
/// whether its criterion lets them show; the blanks apart; how many rows hold values past
/// [`FILTER_VALUES_MAX`]; and the column's criterion.
pub fn column_values(wb: &Workbook, sh: &Sheet, scope: &FilterScope, col: u32) -> Json {
    let off = col - scope.range.start.col;
    let selected: Option<&FilterCriterion> = scope.criteria.iter().find(|(o, _)| *o == off).map(|(_, c)| c);
    let mut seen: std::collections::BTreeMap<(u8, i64, String), Listed> = std::collections::BTreeMap::new();
    let today = kition_sheet_core::date::now_serial(wb.date_system);
    let apart = selected.map(|criterion| told_apart(wb, sh, scope.range, col, criterion)).unwrap_or_default();
    let shows = |text: &str, at: CellRef| match selected {
        Some(FilterCriterion::Values { values, .. }) => values.iter().any(|x| x.eq_ignore_ascii_case(text)),
        Some(criterion) => date_ok(wb, sh, at, criterion, &apart, today),
        None => true,
    };
    let (mut blanks, mut numbers, mut texts, mut dates, mut unlisted) = (0u32, 0u32, 0u32, 0u32, 0u32);
    for row in scope.range.start.row + 1..=scope.range.end.row {
        let c = CellRef::new(row, col);
        let v = sh.value(c);
        if v.is_empty() {
            blanks += 1;
            continue;
        }
        let mut at = None;
        if v.is_number() {
            numbers += 1;
            if crate::display::is_date_cell(wb, sh, c) {
                dates += 1;
                at = date_at(wb, sh, c);
            }
        } else {
            texts += 1;
        }
        let text = crate::display::cell_text(wb, sh, c);
        let key = sort_key(&v);
        let key = (key.0, key.1, format!("{}\u{0}{text}", key.2));
        if seen.len() >= FILTER_VALUES_MAX && !seen.contains_key(&key) {
            unlisted += 1;
            continue;
        }
        let shown = shows(&text, c);
        let value = seen.entry(key).or_insert_with(|| Listed { text, count: 0, checked: false, at });
        value.count += 1;
        value.checked |= shown;
    }
    let values = listed(seen.into_values().collect());
    let blanks = (blanks > 0).then(|| {
        let checked = match selected {
            Some(FilterCriterion::Values { blanks, .. } | FilterCriterion::Dates { blanks, .. }) => *blanks,
            Some(FilterCriterion::TimePeriod(_)) => false,
            _ => true,
        };
        json!({ "count": blanks, "checked": checked })
    });
    let kind = if dates > 0 && dates * 2 >= numbers + texts {
        "date"
    } else if numbers > texts {
        "number"
    } else {
        "text"
    };
    // The criterion as the sheet stores it (`kind`: values, custom, top, average, fillColor,
    // fontColor, dates, timePeriod).
    let criterion = selected.map(|c| json!(c));
    let header = sh.value(CellRef::new(scope.range.start.row, col));
    let mut answer = json!({
        "range": scope.range.a1(),
        "table": scope.table,
        "column": kition_sheet_core::col_to_letters(col),
        "header": header.display(),
        "kind": kind,
        "values": values,
        "blanks": blanks,
        "criterion": criterion,
        "filtered": scope.criteria.iter().map(|(o, _)| kition_sheet_core::col_to_letters(scope.range.start.col + o)).collect::<Vec<_>>(),
    });
    if unlisted > 0 {
        answer["unlisted"] = json!(unlisted);
    }
    answer
}

/// Distinct display values of a filter column (for the dropdown list).
pub fn filter_values(wb: &Workbook, sheet: usize, col: u32) -> Vec<(String, bool)> {
    let Some(sh) = wb.sheet(sheet) else { return vec![] };
    let Some(scope) = filter_scopes(sh).into_iter().find(|f| (f.range.start.col..=f.range.end.col).contains(&col)) else { return vec![] };
    let answer = column_values(wb, sh, &scope, col);
    let mut out: Vec<(String, bool)> = answer["values"]
        .as_array()
        .map(|values| values.iter().map(|v| (v["text"].as_str().unwrap_or_default().to_owned(), v["checked"].as_bool().unwrap_or(true))).collect())
        .unwrap_or_default();
    if let Some(blanks) = answer["blanks"].as_object() {
        out.push(("(Blanks)".into(), blanks.get("checked").and_then(Json::as_bool).unwrap_or(true)));
    }
    out
}

fn sort_key(v: &Value) -> (u8, i64, String) {
    match v {
        Value::Number(n) => (0, (n * 1e6) as i64, String::new()),
        Value::Text(t) => (1, 0, t.to_lowercase()),
        Value::Bool(b) => (2, *b as i64, String::new()),
        Value::Empty => (9, 0, String::new()),
        _ => (3, 0, v.display()),
    }
}

// ---------------------------------------------------------------- tools

/// The columns Remove Duplicates compares `rows` of `r` by: every column of the range, or the ones
/// `columns` names. An entry that names no column is refused, and so is one beside the range with
/// nothing in it (a header's name such as `Age` reads as letters): compared by nothing, every row
/// but the first would go.
fn compared_columns(sh: &Sheet, r: RangeRef, rows: std::ops::RangeInclusive<u32>, p: &Json) -> Result<Vec<u32>> {
    let refuse =
        |why: String| bad("data.removeDuplicates", format!("`columns` {why}: give letters such as \"A\", or leave it out to compare whole rows"));
    let Some(given) = p.get("columns").filter(|c| !c.is_null()) else { return Ok((r.start.col..=r.end.col).collect()) };
    let given = given.as_array().filter(|a| !a.is_empty()).ok_or_else(|| refuse("names no column".into()))?;
    given
        .iter()
        .map(|c| {
            let named = match c {
                Json::Number(n) => {
                    n.as_u64().and_then(|o| u32::try_from(o).ok()?.checked_add(r.start.col)).filter(|col| *col < kition_sheet_core::MAX_COLS)
                }
                c => col_param(Some(c), r.start.col),
            };
            let col = named.ok_or_else(|| refuse(format!("holds {c}, which is no column")))?;
            let beside = col < r.start.col || col > r.end.col;
            if beside && rows.clone().all(|row| sh.value(CellRef::new(row, col)).is_empty()) {
                let letters = kition_sheet_core::col_to_letters(col);
                return Err(refuse(format!("holds {c}, and column {letters} is beside {} and empty", r.a1())));
            }
            Ok(col)
        })
        .collect()
}

/// The rows of `body` left when its duplicates go, in order: they close up from its first row, which
/// always stays.
struct RowsLeft {
    body: RangeRef,
    rows: Vec<u32>,
}

impl RowsLeft {
    /// Where the row at `row` of the body goes; for one that goes away, where the one left above it is.
    fn place(&self, row: u32) -> u32 {
        self.body.start.row + (self.rows.partition_point(|left| *left <= row) as u32).saturating_sub(1)
    }

    /// Where the first row left from `row` on goes.
    fn place_from(&self, row: u32) -> u32 {
        self.body.start.row + self.rows.partition_point(|left| *left < row) as u32
    }

    /// How far up the row at `row` goes; `None` for one that goes away.
    fn up(&self, row: u32) -> Option<u32> {
        self.rows.binary_search(&row).ok().map(|at| row - self.body.start.row - at as u32)
    }

    /// Whether the cells of an array formula stay, go away or move all together.
    fn keeps_whole(&self, array: RangeRef) -> bool {
        let Some(part) = array.intersection(&self.body) else { return true };
        let up = self.up(part.start.row);
        (part.start.row..=part.end.row).all(|row| self.up(row) == up) && (part == array || up == Some(0))
    }

    /// `e`, a formula of the sheet `sheet`: its relative references to cells of the body follow them.
    /// Every other one (`F1`, `Prices!A1:B100`, `$B$2`) stays as it is.
    fn follow(&self, e: Expr, sheet: &str) -> Expr {
        let moves = |a: &kition_sheet_formula::Anchor| !a.row_abs && (self.body.start.row..=self.body.end.row).contains(&a.row);
        let across = |col: u32| (self.body.start.col..=self.body.end.col).contains(&col);
        e.map(&mut |x| match x {
            Expr::Ref(mut r) => {
                let here = match &r.sheet {
                    SheetSel::Current => true,
                    SheetSel::Named(name) => name.eq_ignore_ascii_case(sheet),
                    SheetSel::Span(..) => false,
                };
                match &mut r.kind {
                    RefKind::Cell(a) if here && across(a.col) && moves(a) => a.row = self.place(a.row),
                    RefKind::Range(a, b) if here && across(a.col) && across(b.col) => {
                        let (top, end) = if a.row <= b.row { (a, b) } else { (b, a) };
                        if moves(end) {
                            end.row = self.place(end.row);
                        }
                        if moves(top) {
                            top.row = self.place_from(top.row).min(end.row);
                        }
                    }
                    _ => {}
                }
                Expr::Ref(r)
            }
            other => other,
        })
    }
}

/// The picture in the cell `at` as rows are told apart by it, whether its bytes are here or not.
pub(crate) fn picture_apart(sh: &Sheet, at: CellRef) -> Option<String> {
    sh.cell_pictures.get(&at).map(|picture| picture.media())
}

fn remove_duplicates(s: &mut Session, p: &Json) -> Result<Json> {
    let r = data_range(s, p)?;
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    // Rows and columns past the data are blank: only the part with data is compared (whole
    // columns compared a million blank rows and reported them as removed duplicates).
    let r = sh.used_range().and_then(|u| r.intersection(&u)).unwrap_or(RangeRef::cell(r.start));
    let header = bool_param(p, "header").unwrap_or_else(|| guess_header(&d.wb, sh, r));
    let start = r.start.row + header as u32;
    let cols = compared_columns(sh, r, start..=r.end.row, p)?;
    let sheet = d.wb.active_sheet;
    if start > r.end.row {
        return Ok(json!({"removed": 0, "remaining": 0}));
    }
    let mut removed = 0;
    edit(s, |cx| {
        let Some(sh) = cx.wb.sheet(sheet) else { return Ok(()) };
        let mut seen = std::collections::HashSet::new();
        let body = RangeRef::new(CellRef::new(start, r.start.col), r.end);
        let mut left = RowsLeft { body, rows: Vec::new() };
        for row in start..=r.end.row {
            let key: Vec<_> =
                cols.iter().map(|c| CellRef::new(row, *c)).map(|at| (sh.value(at).display().to_lowercase(), picture_apart(sh, at))).collect();
            if seen.insert(key) {
                left.rows.push(row);
            } else {
                removed += 1;
            }
        }
        if sh.cells.iter().any(|(_, cell)| cell.formula.as_ref().and_then(|f| f.array).is_some_and(|array| !left.keeps_whole(array))) {
            return Err(EngineError::Other("You can't change part of an array.".into()));
        }
        // A comment thread of a row that goes stays in the workbook, as with a deleted row.
        let mut gone: Vec<RangeRef> = Vec::new();
        for row in (start..=r.end.row).filter(|row| left.rows.binary_search(row).is_err()) {
            match gone.last_mut() {
                Some(block) if block.end.row + 1 == row => block.end.row = row,
                _ => gone.push(RangeRef::new(CellRef::new(row, r.start.col), CellRef::new(row, r.end.col))),
            }
        }
        super::insert::lose_threads(&mut cx.wb, sheet, &gone);
        let Some(sh) = cx.wb.sheet(sheet) else { return Ok(()) };
        // The rows left move up whole: a formula follows the cells of its row and the rows around it,
        // an array formula fills the cells it filled, and a cell's picture, note and link go with it.
        let mut cells = Vec::new();
        let (mut pictures, mut comments, mut links) = (Vec::new(), Vec::new(), Vec::new());
        for (to, &row) in (start..).zip(&left.rows) {
            for col in r.start.col..=r.end.col {
                let (from, dest) = (CellRef::new(row, col), CellRef::new(to, col));
                if let Some(mut cell) = sh.cell(from).cloned() {
                    if let Some(f) = cell.formula.take_if(|_| to != row) {
                        let array = f.array.map(|a| RangeRef::new(dest, CellRef::new(to + (a.end.row - a.start.row), a.end.col)));
                        let moved = f.expr().map_or_else(|| Formula::clone(&f), |e| Formula::from_expr(left.follow(e, &sh.name)));
                        cell.formula = Some(Arc::new(Formula { array, ..moved }));
                    }
                    cells.push((dest, cell));
                }
                pictures.extend(sh.cell_pictures.get(&from).map(|p| (dest, p.clone())));
                links.extend(sh.hyperlinks.get(&from).map(|l| (dest, l.clone())));
                comments.extend(sh.comments.get(&from).map(|c| {
                    // The rows of a thread's range may part: it keeps its cell alone.
                    let range = c.range.filter(|_| to == row);
                    (dest, Comment { range, ..c.clone() })
                }));
            }
        }
        let shm = cx.sheet_mut(sheet)?;
        for c in body.iter() {
            shm.remove_cell(c);
        }
        shm.hyperlinks.retain(|c, _| !body.contains(*c));
        shm.comments.retain(|c, _| !body.contains(*c));
        for (c, cell) in cells {
            shm.set_cell(c, cell);
        }
        shm.cell_pictures.extend(pictures);
        shm.hyperlinks.extend(links);
        shm.comments.extend(comments);
        for c in body.iter() {
            cx.changed.push((sheet, c));
        }
        Ok(())
    })?;
    let remaining = (r.end.row + 1 - start) as usize - removed;
    Ok(json!({"removed": removed, "remaining": remaining}))
}

fn text_to_columns(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "data.textToColumns";
    let r = target_range(s, p)?;
    let sheet = target_sheet(s, p)?;
    let one = |key: &str, given: &Json| {
        let mut chars = given.as_str().unwrap_or_default().chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(c),
            _ => Err(bad(CMD, format!("`{key}` takes one character, such as \",\", got {given}"))),
        }
    };
    let given = |key: &str| p.get(key).filter(|given| !given.is_null());
    let list = |key: &str| match given(key) {
        None => Ok(None),
        Some(Json::Array(items)) => Ok(Some(items)),
        Some(other) => Err(bad(CMD, format!("`{key}` is a list, got {other}"))),
    };
    let mut delims: Vec<char> = match list("delimiters")? {
        Some(items) => items.iter().map(|item| one("delimiters", item)).collect::<Result<_>>()?,
        None => vec!['\t'],
    };
    if let Some(other) = given("other") {
        delims.push(one("other", other)?);
    }
    // Where each width ends, counted from the start of the text.
    let fixed: Option<Vec<usize>> = match list("fixedWidths")? {
        Some(items) => {
            let mut end = 0usize;
            let mut ends = Vec::new();
            for item in items {
                let width = item.as_u64().and_then(|width| usize::try_from(width).ok()).filter(|width| *width > 0);
                let width =
                    width.ok_or_else(|| bad(CMD, format!("`fixedWidths` are widths in characters, each a whole number from 1, got {item}")))?;
                end = end.saturating_add(width);
                ends.push(end);
            }
            Some(ends)
        }
        None => None,
    };
    if fixed.as_ref().map_or(delims.is_empty(), Vec::is_empty) {
        return Err(bad(CMD, "give one of `delimiters` or of `fixedWidths` at least"));
    }
    let consecutive = bool_param(p, "treatConsecutive").unwrap_or(false);
    let quote = given("textQualifier").map(|quote| one("textQualifier", quote)).transpose()?.unwrap_or('"');
    let (to, dest) = beside(s, p, "destination", sheet)?.unwrap_or((sheet, r.start));
    edit(s, |cx| {
        let Some(sh) = cx.wb.sheet(sheet) else { return Ok(()) };
        let mut out: Vec<(CellRef, String)> = Vec::new();
        for (i, row) in (r.start.row..=r.end.row).enumerate() {
            let text = sh.value(CellRef::new(row, r.start.col)).display();
            let parts: Vec<String> = match &fixed {
                Some(w) => {
                    let chars: Vec<char> = text.chars().collect();
                    let mut cuts = vec![0];
                    cuts.extend(w.iter().copied().filter(|x| *x < chars.len()));
                    cuts.push(chars.len());
                    cuts.windows(2)
                        .map(|p| chars.get(p[0]..p[1]).map(|s| s.iter().collect::<String>().trim().to_string()).unwrap_or_default())
                        .collect()
                }
                None => split_delimited(&text, &delims, consecutive, quote),
            };
            for (j, part) in parts.into_iter().enumerate() {
                let at =
                    dest.offset(i as i64, j as i64).ok_or_else(|| bad(CMD, format!("the result does not fit on the sheet from {}", dest.a1())))?;
                out.push((at, part));
            }
        }
        for (c, t) in out {
            // A piece that is no formula stays as the text it was.
            let cell = super::edit::input_or_text(&t, to, c, &mut cx.wb);
            let shm = cx.sheet_mut(to)?;
            match cell {
                Some(x) => shm.set_cell(c, x),
                None => {
                    shm.remove_cell(c);
                }
            }
            cx.changed.push((to, c));
        }
        Ok(())
    })?;
    ok()
}

fn split_delimited(text: &str, delims: &[char], consecutive: bool, quote: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut field_start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == quote && (in_q || field_start) {
            // Opening quotes start a field even if the quoted value is empty.
            field_start = false;
            if in_q && chars.peek() == Some(&quote) {
                cur.push(quote);
                chars.next();
            } else {
                in_q = !in_q;
            }
            continue;
        }
        if !in_q && delims.contains(&c) {
            if consecutive && field_start && !out.is_empty() {
                continue;
            }
            out.push(std::mem::take(&mut cur));
            field_start = true;
            continue;
        }
        field_start = false;
        cur.push(c);
    }
    out.push(cur);
    out
}

// ---------------------------------------------------------------- validation

/// A comparison operator, as rules and validations store and read it (`greaterThan`,
/// `lessThanOrEqual`, …); anything else is refused with the list.
pub(crate) fn operator_param(command: &str, given: Option<&str>, default: CfOperator) -> Result<CfOperator> {
    Ok(match given {
        None => default,
        Some("between") => CfOperator::Between,
        Some("notBetween") => CfOperator::NotBetween,
        Some("equal") => CfOperator::Equal,
        Some("notEqual") => CfOperator::NotEqual,
        Some("greaterThan") => CfOperator::Greater,
        Some("lessThan") => CfOperator::Less,
        Some("greaterThanOrEqual") => CfOperator::GreaterOrEqual,
        Some("lessThanOrEqual") => CfOperator::LessOrEqual,
        Some(other) => {
            return Err(bad(
                command,
                format!(
                    "unknown operator `{other}`: use between, notBetween, equal, notEqual, greaterThan, lessThan, greaterThanOrEqual or lessThanOrEqual"
                ),
            ));
        }
    })
}

/// `r` minus `cut`, as up to four non-overlapping rectangles.
pub(crate) fn subtract_range(r: RangeRef, cut: &RangeRef) -> Vec<RangeRef> {
    let Some(i) = r.intersection(cut) else { return vec![r] };
    let mut out = Vec::new();
    if i.start.row > r.start.row {
        out.push(RangeRef::new(r.start, CellRef::new(i.start.row - 1, r.end.col)));
    }
    if i.end.row < r.end.row {
        out.push(RangeRef::new(CellRef::new(i.end.row + 1, r.start.col), r.end));
    }
    if i.start.col > r.start.col {
        out.push(RangeRef::new(CellRef::new(i.start.row, r.start.col), CellRef::new(i.end.row, i.start.col - 1)));
    }
    if i.end.col < r.end.col {
        out.push(RangeRef::new(CellRef::new(i.start.row, i.end.col + 1), CellRef::new(i.end.row, r.end.col)));
    }
    out
}

/// Removes the cells of `cuts` from every validation; the others keep their rule as it was.
fn remove_validation_cells(validations: &mut Vec<Validation>, cuts: &[RangeRef]) {
    for dv in validations.iter_mut() {
        dv.cut_cells(cuts);
    }
    validations.retain(|d| !d.ranges.is_empty());
}

/// A bound of a validation rule (`value`, `secondValue`) as the rule keeps it: a number as its
/// digits (0 and "0" are one rule), a text without a formula's `=`; `None` when it is left out or
/// blank. Any other value is refused.
fn bound_param(p: &Json, key: &str) -> Result<Option<String>> {
    match p.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(n)) => Ok(Some(match n.as_f64() {
            Some(v) if n.is_f64() => v.to_string(),
            _ => n.to_string(),
        })),
        Some(Json::String(text)) => Ok(Some(text.trim().to_string()).filter(|text| !text.is_empty())),
        Some(other) => Err(bad("data.validation", format!("`{key}` is a number, a text or a =formula, got {other}"))),
    }
}

/// Whether a list's source is a reference, a defined name (also one of another sheet,
/// `Lists!Options`) or a table's, which may be given without `=`.
fn names_cells(wb: &Workbook, sheet: usize, source: &str) -> bool {
    match kition_sheet_formula::parse(source) {
        Ok(Expr::Ref(_)) => true,
        Ok(Expr::Name(name)) => match super::split_sheet(&name) {
            (Some(scope), bare) => wb.sheet_index(&scope).is_some_and(|scope| wb.name(bare, scope).is_some()),
            (None, bare) => wb.name(bare, sheet).is_some() || wb.table(bare).is_some(),
        },
        _ => false,
    }
}

/// A list rule's source (`f1`) as `data.validation` takes it and the dialog shows it: typed
/// entries without the quotes the rule keeps them in, and a formula that does more than name
/// cells with its `=`. What this answers, given back, makes the same rule.
pub fn list_source_as_typed(wb: &Workbook, sheet: usize, f1: &str) -> String {
    match kition_sheet_formula::parse(f1) {
        Ok(Expr::Text(entries)) if !f1.starts_with('=') => {
            // Entries that would be taken for something else keep their quotes.
            let bare =
                !entries.starts_with('=') && !names_cells(wb, sheet, &entries) && !matches!(kition_sheet_formula::parse(&entries), Ok(Expr::Text(_)));
            if bare { entries.to_string() } else { f1.to_string() }
        }
        Ok(_) if !f1.starts_with('=') && !names_cells(wb, sheet, f1) => format!("={f1}"),
        _ => f1.to_string(),
    }
}

/// The bound `key` of a rule of `kind` (`word`), checked: refused when it is missing, and when it is
/// neither a value of the rule's kind nor a formula, so a rule never holds a bound no input meets.
fn validation_bound(wb: &Workbook, sheet: usize, at: CellRef, (word, kind): (&str, ValidationKind), p: &Json, key: &str) -> Result<String> {
    const CMD: &str = "data.validation";
    let takes = match kind {
        ValidationKind::List => "the entries (\"Yes,No\") or the cells that hold them (\"=Lists!$A$1:$A$5\")",
        ValidationKind::Custom => "a formula that is true for what the cell takes (\"=B2>0\")",
        ValidationKind::Date => "a date (\"2026-01-31\") or a formula (\"=TODAY()\")",
        ValidationKind::Time => "a time (\"9:30\") or a formula (\"=B1\")",
        _ => "a number (100) or a formula (\"=B1\")",
    };
    let Some(given) = bound_param(p, key)? else {
        return Err(bad(CMD, format!("missing `{key}`: a rule of kind {word} needs {takes}")));
    };
    let unread = || bad(CMD, format!("`{key}` is {takes} for a rule of kind {word}, got `{given}`"));
    let body = given.trim_start_matches('=').to_string();
    let formula = given.starts_with('=');
    // A list's entries are text, whatever a formula would make of them; cells that hold them may
    // be named without the `=`.
    if kind == ValidationKind::List && !formula {
        if names_cells(wb, sheet, &body) {
            return Ok(body);
        }
        let entries = match kition_sheet_formula::parse(&body) {
            Ok(Expr::Text(quoted)) => quoted.to_string(),
            _ => body,
        };
        return Ok(Validation::quoted_list(&entries));
    }
    // A date or a time is read as a cell reads one that is typed, and kept as its number: as a
    // formula, 2026-01-31 is a subtraction.
    if matches!(kind, ValidationKind::Date | ValidationKind::Time)
        && !formula
        && let Some(number) = kition_sheet_core::parse::parse_input(&body, wb.date_system).value.as_f64()
    {
        return Ok(number.to_string());
    }
    let expr = kition_sheet_formula::parse(&body).map_err(|_| unread())?;
    if let Some(reason) = kition_sheet_calc::argument_count_error(&expr) {
        return Err(bad(CMD, format!("`{key}`: {reason}")));
    }
    if matches!(kind, ValidationKind::List | ValidationKind::Custom) {
        return Ok(body);
    }
    // A bound that reads no cell and calls nothing is a constant: it has to be a number. (A word
    // that is no defined name is one: it would only ever answer an error.)
    let mut live = false;
    expr.walk(&mut |part| {
        live |= match part {
            Expr::Ref(_) | Expr::Struct(_) | Expr::Call(..) | Expr::Invoke(..) => true,
            Expr::Name(name) => wb.name(name, sheet).is_some(),
            _ => false,
        };
    });
    if !live && kition_sheet_calc::evaluate(wb, sheet, at, &body).to_number().is_err() {
        return Err(unread());
    }
    Ok(body)
}

fn validation(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "data.validation";
    let ranges = target_ranges(s, p)?;
    let sheet = target_sheet(s, p)?;
    if bool_param(p, "clear").unwrap_or(false) {
        return edit(s, |cx| {
            let sh = cx.sheet_mut(sheet)?;
            remove_validation_cells(&mut sh.validations, &ranges);
            Ok(Json::Null)
        });
    }
    let Some(word) = given_text(CMD, p, "kind")?.flatten() else {
        s.ui_requests.push(crate::UiRequest::Dialog("dataValidation".into(), json!({})));
        return ok();
    };
    let kind = match word {
        "whole" => ValidationKind::Whole,
        "decimal" => ValidationKind::Decimal,
        "list" => ValidationKind::List,
        "date" => ValidationKind::Date,
        "time" => ValidationKind::Time,
        "textLength" => ValidationKind::TextLength,
        "custom" => ValidationKind::Custom,
        "any" => ValidationKind::Any,
        other => {
            return Err(bad(
                CMD,
                format!("unknown validation kind `{other}`: `kind` is any, whole, decimal, list, date, time, textLength or custom"),
            ));
        }
    };
    let op = operator_param(CMD, given_text(CMD, p, "operator")?.flatten(), CfOperator::Between)?;
    // The bounds the rule compares with: a rule that lacks one refuses every input.
    let compares = !matches!(kind, ValidationKind::Any | ValidationKind::List | ValidationKind::Custom);
    let wb = &s.doc()?.wb;
    let at = ranges.first().map(|r| r.start).unwrap_or_default();
    let f1 = match kind {
        ValidationKind::Any => bound_param(p, "value")?.unwrap_or_default().trim_start_matches('=').to_string(),
        _ => validation_bound(wb, sheet, at, (word, kind), p, "value")?,
    };
    let f2 = if compares && matches!(op, CfOperator::Between | CfOperator::NotBetween) {
        Some(validation_bound(wb, sheet, at, (word, kind), p, "secondValue")?)
    } else {
        bound_param(p, "secondValue")?.map(|text| text.trim_start_matches('=').to_string())
    };
    // The file has the second bound also where the rule does not compare with it.
    if let Some(reason) = f2.as_deref().and_then(|f2| kition_sheet_calc::argument_count_error(&kition_sheet_formula::parse(f2).ok()?)) {
        return Err(bad(CMD, format!("`secondValue`: {reason}")));
    }
    let dv = Validation {
        ranges: ranges.clone(),
        kind,
        op,
        f1,
        f2,
        allow_blank: given_bool(CMD, p, "ignoreBlank")?.unwrap_or(true),
        in_cell_dropdown: given_bool(CMD, p, "dropdown")?.unwrap_or(true),
        input_title: text_or_empty(CMD, p, "inputTitle")?.into(),
        input_message: text_or_empty(CMD, p, "inputMessage")?.into(),
        show_input: given_bool(CMD, p, "showInput")?.unwrap_or(true),
        error_title: text_or_empty(CMD, p, "errorTitle")?.into(),
        error_message: text_or_empty(CMD, p, "errorMessage")?.into(),
        error_style: match given_text(CMD, p, "errorStyle")?.flatten() {
            None | Some("stop") => ErrorStyle::Stop,
            Some("warning") => ErrorStyle::Warning,
            Some("information") => ErrorStyle::Information,
            Some(other) => {
                return Err(bad(CMD, format!("unknown errorStyle `{other}`: `errorStyle` is stop, warning or information")));
            }
        },
        show_error: given_bool(CMD, p, "showError")?.unwrap_or(true),
    };
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        remove_validation_cells(&mut sh.validations, &ranges);
        sh.validations.push(dv.clone());
        // A validation is known by its cells, as `range` and the active cell's readout name them.
        let index = sh.validations.len() - 1;
        Ok(json!({"index": index, "range": ranges.iter().map(RangeRef::a1).collect::<Vec<_>>().join(",")}))
    })
}

/// A formula of the rule `dv` as its cell `at` reads it.
fn validation_formula(dv: &Validation, formula: &str, at: CellRef) -> String {
    let first = dv.ranges.first().map_or(at, |range| range.start);
    crate::cf::relative(formula, first, at)
}

/// The rule `dv` with its formulas written for the cell `at`, as `data.validation` takes them for a range
/// that begins there.
pub fn validation_written_for(dv: &Validation, at: CellRef) -> Validation {
    let f1 = validation_formula(dv, &dv.f1, at);
    Validation { f1, f2: dv.f2.as_ref().map(|f2| validation_formula(dv, f2, at)), ..dv.clone() }
}

/// The entries that a list validation offers in its cell `at` (literal or from a range).
pub fn list_items(wb: &Workbook, sheet: usize, dv: &Validation, at: CellRef) -> Vec<String> {
    let f = dv.f1.trim();
    let cells = |e| matches!(e, Expr::Ref(_) | Expr::Name(_) | Expr::Call(..));
    if f.starts_with('"') || (!f.contains('!') && !kition_sheet_formula::parse(f).is_ok_and(cells)) {
        // In a quoted list a quote is written twice.
        let entries = match f.strip_prefix('"').and_then(|f| f.strip_suffix('"')) {
            Some(quoted) => quoted.replace("\"\"", "\""),
            None => f.to_string(),
        };
        return entries.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    }
    match kition_sheet_calc::evaluate(wb, sheet, at, &validation_formula(dv, f, at)) {
        Value::Array(a) => a.data.iter().filter(|v| !v.is_empty()).map(Value::display).collect(),
        v if !v.is_empty() && !v.is_error() => vec![v.display()],
        _ => vec![],
    }
}

/// Checks typed input against the validation of a cell. `Ok(None)` = valid.
pub fn check_validation(wb: &Workbook, sheet: usize, at: CellRef, input: &str) -> Option<(Validation, String)> {
    let sh = wb.sheet(sheet)?;
    let dv = sh.validations.iter().find(|d| d.ranges.iter().any(|r| r.contains(at)))?;
    if dv.kind == ValidationKind::Any || !dv.show_error {
        return None;
    }
    if input.is_empty() && dv.allow_blank {
        return None;
    }
    let v = kition_sheet_core::parse::parse_input(input, wb.date_system).value;
    let evaluate = |f: &str| kition_sheet_calc::evaluate(wb, sheet, at, &validation_formula(dv, f, at));
    let num = |f: &str| evaluate(f).to_number().ok();
    let ok = match dv.kind {
        ValidationKind::List => list_items(wb, sheet, dv, at).iter().any(|x| x.eq_ignore_ascii_case(input)),
        ValidationKind::Custom => evaluate(&dv.f1).to_bool().unwrap_or(false),
        ValidationKind::TextLength => {
            let n = input.chars().count() as f64;
            compare_op(dv.op, n, num(&dv.f1), dv.f2.as_deref().and_then(num))
        }
        _ => match v.as_f64() {
            Some(n) => {
                if dv.kind == ValidationKind::Whole && n.fract() != 0.0 {
                    false
                } else {
                    compare_op(dv.op, n, num(&dv.f1), dv.f2.as_deref().and_then(num))
                }
            }
            None => false,
        },
    };
    if ok {
        return None;
    }
    let msg = if dv.error_message.is_empty() {
        "This value doesn't match the data validation restrictions defined for this cell.".to_string()
    } else {
        dv.error_message.clone()
    };
    Some((dv.clone(), msg))
}

fn compare_op(op: CfOperator, n: f64, a: Option<f64>, b: Option<f64>) -> bool {
    let Some(a) = a else { return false };
    match op {
        CfOperator::Between => b.is_some_and(|b| n >= a.min(b) && n <= a.max(b)),
        CfOperator::NotBetween => b.is_some_and(|b| n < a.min(b) || n > a.max(b)),
        CfOperator::Equal => n == a,
        CfOperator::NotEqual => n != a,
        CfOperator::Greater => n > a,
        CfOperator::Less => n < a,
        CfOperator::GreaterOrEqual => n >= a,
        CfOperator::LessOrEqual => n <= a,
    }
}

fn validate_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    let d = s.doc()?;
    let at = cell_param(p, "cell").unwrap_or(d.selection.active);
    let input = text_or_empty("data.validate", p, "input")?;
    match check_validation(&d.wb, d.wb.active_sheet, at, input) {
        None => Ok(json!({"ok": true})),
        Some((dv, msg)) => Ok(json!({"ok": false, "message": msg, "title": dv.error_title, "style": dv.error_style})),
    }
}

fn circle_invalid(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc()?;
    let sheet = d.wb.active_sheet;
    let Some(sh) = d.wb.sheet(sheet) else { return Err(EngineError::NoDocument) };
    let mut bad_cells = Vec::new();
    for dv in &sh.validations {
        for r in &dv.ranges {
            let r = sh.used_range().and_then(|u| r.intersection(&u));
            let Some(r) = r else { continue };
            for c in r.iter().take(100_000) {
                let text = sh.input_text(c);
                if !text.is_empty() && check_validation(&d.wb, sheet, c, &text).is_some() {
                    bad_cells.push(c.a1());
                }
            }
        }
    }
    Ok(json!({"invalid": bad_cells}))
}

// ---------------------------------------------------------------- outline

pub fn outline_lines(s: &Session, p: &Json) -> Result<(bool, u32, u32)> {
    // One row or column may be given alone (`"3"`, `"B"`), as `row.insert` takes it, and either with
    // its sheet (`"Data!3:5"`, as a group's id is).
    let span = |key: &str| str_param(p, key).map(|t| split_sheet(t).1).map(|t| if t.contains(':') { t.to_string() } else { format!("{t}:{t}") });
    for (key, example) in [("rows", "\"3:5\" or \"3\""), ("cols", "\"B:D\" or \"B\"")] {
        let lines = |r: &RangeRef| if key == "rows" { r.is_full_rows() } else { r.is_full_cols() };
        if let Some(v) = p.get(key)
            && !(str_param(p, key).is_some_and(|text| super::lines_named(key, text, key == "rows").is_ok())
                && span(key).as_deref().and_then(RangeRef::parse).is_some_and(|r| lines(&r)))
        {
            return Err(bad("data.group", format!("`{key}` is {example}, got {v}")));
        }
    }
    if let Some(r) = span("rows").as_deref().and_then(RangeRef::parse) {
        return Ok((true, r.start.row, r.end.row));
    }
    if let Some(r) = span("cols").as_deref().and_then(RangeRef::parse) {
        return Ok((false, r.start.col, r.end.col));
    }
    let r = s.doc()?.selection.current();
    if r.is_full_cols() && !r.is_full_rows() { Ok((false, r.start.col, r.end.col)) } else { Ok((true, r.start.row, r.end.row)) }
}

fn group(s: &mut Session, p: &Json, on: bool) -> Result<Json> {
    let (rows, a, b) = outline_lines(s, p)?;
    let si = target_sheet(s, p)?;
    edit(s, |cx| {
        let name = cx.wb.sheet(si).map(|sh| crate::formula::printer::quote_sheet(&sh.name)).unwrap_or_default();
        let sh = cx.sheet_mut(si)?;
        let map = if rows { &mut sh.rows } else { &mut sh.cols };
        let mut shown = false;
        for i in a..=b.min(a + 1_048_575) {
            let e = map.entry(i).or_default();
            e.outline = if on { (e.outline + 1).min(7) } else { e.outline.saturating_sub(1) };
            // One whose own height (or width) is 0 would not come into view: marked as hidden, it stays so.
            if !on && e.outline == 0 && e.size != Some(0.0) {
                shown |= rows && e.hidden;
                e.hidden = false;
            }
        }
        cx.rows_turned |= shown;
        // A group is known by its lines.
        let lines = if rows { format!("{}:{}", a + 1, b + 1) } else { RangeRef::cols(a, b).a1() };
        Ok(json!({"id": format!("{name}!{lines}"), if rows { "rows" } else { "cols" }: lines}))
    })
}

/// The lines Hide Detail and Show Detail of lines `a..=b` reach: those named, and on from the first and
/// from the last of them to the end of the group that one is in, a group as deep as the deepest line
/// named. `None` when no line named is in a group.
pub fn detail_lines(lines: &std::collections::BTreeMap<u32, LineInfo>, a: u32, b: u32) -> Option<(u32, u32)> {
    let depth = |line: u32| lines.get(&line).map_or(0, |info| info.outline);
    let level = (a..=b).map(depth).max().filter(|level| *level > 0)?;
    let (mut lo, mut hi) = (a, b);
    while lo > 0 && depth(lo) >= level && depth(lo - 1) >= level {
        lo -= 1;
    }
    while depth(hi) >= level && depth(hi + 1) >= level {
        hi += 1;
    }
    Some((lo, hi))
}

fn detail(s: &mut Session, p: &Json, hide: bool) -> Result<Json> {
    let (rows, a, b) = outline_lines(s, p)?;
    let sh = s.doc()?.wb.active().ok_or(EngineError::NoDocument)?;
    let Some((lo, hi)) = detail_lines(if rows { &sh.rows } else { &sh.cols }, a, b) else {
        let lines = if rows { format!("rows {}:{}", a + 1, b + 1) } else { format!("columns {}", RangeRef::cols(a, b).a1()) };
        return Err(bad("", format!("{lines} of sheet `{}` are in no group: name lines of a group, or make one with data.group", sh.name)));
    };
    edit(s, |cx| {
        let si = cx.sheet_index();
        let sh = cx.sheet_mut(si)?;
        let map = if rows { &mut sh.rows } else { &mut sh.cols };
        // Lines beside the group that were named with it stay as they are.
        for i in lo..=hi {
            if let Some(e) = map.get_mut(&i).filter(|e| e.outline > 0) {
                e.hidden = hide;
            }
        }
        cx.structural = true;
        Ok(Json::Null)
    })
}

/// The columns of a subtotal of `r`: the one its groups are by, and those it totals. Left out, they are
/// the range's first and its last. What is no column of the range is refused, and so is a total in the
/// group's own column, where the total row's name goes.
fn subtotal_columns(p: &Json, r: RangeRef) -> Result<(u32, Vec<u32>)> {
    let letters = kition_sheet_core::col_to_letters;
    let column = |v: &Json| {
        let named = v.as_str().and_then(|column| kition_sheet_core::letters_to_col(column.trim_start_matches('$')));
        named.filter(|col| (r.start.col..=r.end.col).contains(col))
    };
    let group = match p.get("groupBy") {
        None | Some(Json::Null) => r.start.col,
        Some(given) => column(given).ok_or_else(|| {
            let first = letters(r.start.col);
            bad("data.subtotal", format!("`groupBy` is a column of {} by its letter, such as \"{first}\", got {given}", r.a1()))
        })?,
    };
    let totals = match p.get("columns") {
        None | Some(Json::Null) => vec![r.end.col],
        Some(given) => {
            let named = given.as_array().filter(|a| !a.is_empty()).and_then(|a| a.iter().map(column).collect::<Option<Vec<u32>>>());
            named.ok_or_else(|| {
                let last = letters(r.end.col);
                bad("data.subtotal", format!("`columns` is a list of columns of {} by their letters, such as [\"{last}\"], got {given}", r.a1()))
            })?
        }
    };
    if totals.contains(&group) {
        let same = letters(group);
        return Err(bad(
            "data.subtotal",
            format!("`columns` totals column {same}, which `groupBy` groups by: a total row has the name of its group there, so give another column"),
        ));
    }
    Ok((group, totals))
}

fn subtotal(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    // The selection and the tables around it are the active sheet's: another sheet's data is named.
    if sheet != s.doc()?.wb.active_sheet && p.get("range").is_none() {
        return Err(bad("data.subtotal", "`sheet` names a sheet other than the active one: give its data as `range` too (\"A1:D20\")"));
    }
    let r = data_range(s, p)?;
    // The rows of data: those under the header, or all of them.
    let first = r.start.row + u32::from(given_bool("data.subtotal", p, "header")?.unwrap_or(true));
    let sh = s.doc()?.wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
    if first > r.end.row && has_data(sh, r) {
        return Err(nothing_to("subtotal", sh, r, "is a header with no rows under it"));
    }
    let rows = RangeRef::new(CellRef::new(first.min(r.end.row), r.start.col), r.end);
    // The list ends with its last row that holds something: the rows below, to the end of the range, are
    // no part of it.
    let Some(end) = filled(sh, rows).map(|at| at.row).max() else {
        return Err(nothing_to("subtotal", sh, rows, "is empty"));
    };
    let (group_col, cols) = subtotal_columns(p, r)?;
    let func = word_param(
        "data.subtotal",
        p,
        "function",
        &[("sum", "sum"), ("count", "count"), ("average", "average"), ("max", "max"), ("min", "min"), ("product", "product")],
        "sum",
    )?;
    let code = match func {
        "count" => 3,
        "average" => 1,
        "max" => 4,
        "min" => 5,
        "product" => 6,
        _ => 9,
    };
    let label = match func {
        "count" => "Count",
        "average" => "Average",
        "max" => "Max",
        "min" => "Min",
        "product" => "Product",
        _ => "Total",
    };
    // Group boundaries.
    let mut groups: Vec<(u32, u32, String)> = Vec::new();
    let mut start = first;
    for row in first..=end + 1 {
        let cur = sh.value(CellRef::new(row, group_col)).display();
        let prev = sh.value(CellRef::new(start, group_col)).display();
        if row > end || cur != prev {
            groups.push((start, row - 1, prev));
            start = row;
        }
    }
    // A total row is labelled after its group: one past what a cell holds is refused before any
    // row is inserted.
    for (_, _, name) in &groups {
        crate::limits::check_cell_text(&format!("{name} {label}"))?;
    }
    // The rows the totals go in above, from the top; the grand total goes in above the last of them too.
    let above: Vec<u32> = groups.iter().map(|(_, last, _)| last + 1).collect();
    // A formula that fills cells of the list keeps filling the cells next to it, so a row between them would
    // take a result from its row of data, and a total there would be in the formula's way.
    let parted = sh.spill_ranges.iter().find(|(_, held)| {
        let next = above.get(above.partition_point(|at| *at <= held.start.row));
        held.start.col <= r.end.col && held.end.col >= r.start.col && next.is_some_and(|at| *at <= held.end.row)
    });
    if let Some((at, held)) = parted {
        let (at, held) = (at.a1(), held.a1());
        return Err(bad(
            "",
            format!(
                "the formula in {at} of sheet `{}` fills {held} with its results, and a total row would come between them: nothing was inserted. Write the results there as values, or give a range without them",
                sh.name
            ),
        ));
    }
    // Every total takes a row of its own, all of them or none.
    let rows_axis = kition_sheet_formula::adjust::Axis::Rows;
    let added = groups.len() as u64 + 1;
    let last_used = super::sheet::last_moved(sh, rows_axis, above.first().copied().unwrap_or(end), sh.used_range()).map_or(end, |last| last.max(end));
    let room = u64::from(kition_sheet_core::MAX_ROWS - 1 - last_used);
    if added > room {
        return Err(bad(
            "",
            format!(
                "the totals take {added} more rows, and sheet `{}` has room for {room} under its last row in use, row {}: nothing was inserted",
                sh.name,
                last_used + 1
            ),
        ));
    }
    let formula = |from: u32, to: u32, col: u32| format!("SUBTOTAL({code},{})", RangeRef::new(CellRef::new(from, col), CellRef::new(to, col)).a1());
    let inserted = groups.len() as u32;
    super::all_or_none(s, |s| {
        // Bottom-up, so indices stay valid.
        for (g0, g1, name) in groups.iter().rev() {
            let row = g1 + 1;
            total_row(s, sheet, row, (group_col, format!("{name} {label}")), &cols, |col| formula(*g0, *g1, col))?;
            let whole = RangeRef::new(CellRef::new(row, r.start.col), CellRef::new(row, r.end.col)).a1();
            super::format::apply_style(s, &json!({"range": whole, "sheet": sheet}), |st| st.font.bold = true)?;
            group(s, &json!({"rows": format!("{}:{}", g0 + 1, g1 + 1), "sheet": sheet}), true)?;
        }
        let last = end + inserted + 1;
        total_row(s, sheet, last, (group_col, format!("Grand {label}")), &cols, |col| formula(first, last - 1, col))
    })?;
    Ok(json!({"groups": inserted}))
}

/// Inserts row `row` and writes a subtotal's totals in it: their name in its column, as the text it is, and
/// in each of `cols` the formula `total` answers. A total is a formula whatever the cell, its row or its
/// column is formatted as: where that is text, it gets a number format, so it stays one when entered again.
fn total_row(s: &mut Session, sheet: usize, row: u32, name: (u32, String), cols: &[u32], total: impl Fn(u32) -> String) -> Result<()> {
    let line = json!({"rows": format!("{0}:{0}", row + 1), "sheet": sheet});
    super::sheet::insert_lines(s, &line, kition_sheet_formula::adjust::Axis::Rows)?;
    // Right under the table the list is in, the row becomes the table's, as an entry there does. A table
    // beside the list is another's.
    let from = cols.iter().copied().fold(name.0, u32::min);
    s.expand_tables = s.doc()?.wb.sheet(sheet).is_some_and(|sh| sh.table_at(CellRef::new(row.saturating_sub(1), from)).is_some());
    edit(s, |cx| {
        let style = |cx: &mut Ctx, at: CellRef| {
            let style = cx.wb.sheet(sheet).map(|sh| sh.style_id(at)).unwrap_or_default();
            cx.wb.styles.with_checkbox(style, false)
        };
        let at = CellRef::new(row, name.0);
        let mut entries = vec![(at, Cell { value: Value::text(name.1), style: style(cx, at), ..Cell::default() })];
        for &col in cols {
            let at = CellRef::new(row, col);
            let mut own = style(cx, at);
            if cx.wb.styles.get(own).num_fmt.as_str() == "@" {
                own = cx.wb.styles.derive(own, |st| st.num_fmt = NumFmt::default());
            }
            let total = kition_sheet_formula::parse(&total(col)).map_err(|error| EngineError::Other(error.to_string()))?;
            entries.push((at, Cell { style: own, ..Cell::formula(Formula::from_expr(total)) }));
        }
        for (at, cell) in entries {
            cx.sheet_mut(sheet)?.set_cell(at, cell);
            cx.touch(sheet, at);
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_sort_key_row_is_a_parameter_error() {
        let mut session = Session::new();
        session.new_workbook();
        session.execute("range.setValues", json!({"range":"A1","values":[[3,2,1],[6,5,4]]})).unwrap();
        let before = session.doc().unwrap().wb.clone();
        let error = session.execute("data.sort", json!({"range":"A1:C2","header":false,"orientation":"columns","keys":[{"row":0}]}));
        assert!(matches!(error, Err(EngineError::BadParams { .. })), "invalid row must return a parameter error: {error:?}");
        assert!(std::sync::Arc::ptr_eq(&before, &session.doc().unwrap().wb));
    }

    #[test]
    fn partial_validation_edits_keep_the_rest_of_the_old_rule() {
        let mut s = Session::new();
        s.new_workbook();
        let rule = |range: &str, lo: &str, hi: &str| json!({"range": range, "kind": "whole", "operator": "between", "value": lo, "secondValue": hi});
        let ok = |s: &mut Session, cell: &str, input: &str| {
            s.execute("data.validate", json!({"cell": cell, "input": input})).unwrap()["ok"] == json!(true)
        };
        s.execute("data.validation", rule("B1:B3", "1", "10")).unwrap();
        s.execute("data.validation", json!({"range": "B2", "clear": true})).unwrap();
        assert!(ok(&mut s, "B2", "999"));
        assert!(!ok(&mut s, "B1", "999"));
        assert!(!ok(&mut s, "B3", "999"));
        s.execute("data.validation", rule("B2:B4", "100", "200")).unwrap();
        for cell in ["B2", "B3", "B4"] {
            assert!(ok(&mut s, cell, "150"), "{cell}");
            assert!(!ok(&mut s, cell, "5"), "{cell}");
        }
        assert!(ok(&mut s, "B1", "5"));
        assert!(!ok(&mut s, "B1", "150"));
    }

    /// A top filter's share is a ratio: it shows that share of the rows, `data.filterValues`
    /// reads it back as written, the read criterion goes back to `data.filterBy` unchanged, and a
    /// percent written as 1 to 100 is refused with the ratio's spelling.
    #[test]
    fn a_top_filters_share_is_a_ratio_that_reads_back_and_writes_back_unchanged() {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({"range": "A1", "values": [["n"], [1], [2], [3], [4], [5], [6], [7], [8]]})).unwrap();
        s.execute("data.filter", json!({"range": "A1:A9"})).unwrap();
        s.execute("data.filterBy", json!({"column": "A", "top": {"count": 0.25, "percent": true}})).unwrap();
        let read = |s: &mut Session| s.execute("data.filterValues", json!({"cell": "A1"})).unwrap()["criterion"].clone();
        let criterion = read(&mut s);
        assert_eq!(criterion, json!({"kind": "top", "bottom": false, "percent": true, "count": 0.25}));
        // The top quarter of eight rows is the two highest: 7 and 8 (rows 8 and 9) show.
        let shown = |s: &Session| {
            let sh = s.doc().unwrap().wb.sheet(0).unwrap().clone();
            (1..9u32).filter(|row| !sh.is_row_hidden(*row)).collect::<Vec<_>>()
        };
        assert_eq!(shown(&s), vec![7, 8]);
        s.execute("data.filterBy", json!({"column": "A", "clear": true})).unwrap();
        assert_eq!(shown(&s).len(), 8);
        s.execute("data.filterBy", json!({"column": "A", "criterion": criterion})).unwrap();
        assert_eq!(read(&mut s), criterion);
        assert_eq!(shown(&s), vec![7, 8]);
        // A count is a whole number, read back as an integer.
        s.execute("data.filterBy", json!({"column": "A", "top": {"count": 3, "bottom": true}})).unwrap();
        assert_eq!(read(&mut s), json!({"kind": "top", "bottom": true, "percent": false, "count": 3}));
        assert_eq!(shown(&s), vec![1, 2, 3]);
        let refused = s.execute("data.filterBy", json!({"column": "A", "top": {"count": 25, "percent": true}})).unwrap_err().to_string();
        assert!(refused.contains("`count`") && refused.contains("ratio from 0 to 1") && refused.contains("25"), "{refused}");
        let refused = s.execute("data.filterBy", json!({"column": "A", "top": {"count": 2.5}})).unwrap_err().to_string();
        assert!(refused.contains("whole number"), "{refused}");
        let refused = s
            .execute("data.filterBy", json!({"column": "A", "criterion": {"kind": "top", "bottom": false, "percent": true, "count": 25}}))
            .unwrap_err()
            .to_string();
        assert!(refused.contains("ratio from 0 to 1"), "{refused}");
        let refused = s.execute("data.filterBy", json!({"column": "A", "criterion": {"kind": "best"}})).unwrap_err().to_string();
        assert!(refused.contains("values, custom, top, average, fillColor, fontColor"), "{refused}");
    }

    #[test]
    fn split() {
        assert_eq!(split_delimited("a,b,,c", &[','], false, '"'), ["a", "b", "", "c"]);
        assert_eq!(split_delimited("a,b,,c", &[','], true, '"'), ["a", "b", "c"]);
        assert_eq!(split_delimited("\"x,y\",z", &[','], false, '"'), ["x,y", "z"]);
    }
}
