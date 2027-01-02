//! Worksheets and structure: insert/delete rows, columns and cells; sheet tabs.

use std::sync::Arc;

use kition_sheet_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};
use kition_sheet_formula::adjust::{Axis, CopiedTable, Edit, adjust_range as map_range};
use kition_sheet_model::{Anchor, AnchorMode, CfRule, CfValueKind, FilterCriterion, Sheet, StyleId, Visibility};
use serde_json::{Value as Json, json};

use super::*;
use crate::cf::{Change, take_through};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "row.insert",
            "Insert Sheet Rows",
            ["Home", "Cells", "Insert"],
            Some("Ctrl+Shift+="),
            "{rows?: \"3:5\", count?, below?: bool}",
            has_doc,
            |s, p| insert_lines(s, p, Axis::Rows)
        ),
        cmd!(
            "column.insert",
            "Insert Sheet Columns",
            ["Home", "Cells", "Insert"],
            None,
            "{cols?: \"B:C\", count?, right?: bool}",
            has_doc,
            |s, p| insert_lines(s, p, Axis::Cols)
        ),
        cmd!("row.delete", "Delete Sheet Rows", ["Home", "Cells", "Delete"], Some("Cmd+-"), "{rows?}", has_doc, |s, p| delete_lines(
            s,
            p,
            Axis::Rows
        )),
        cmd!("column.delete", "Delete Sheet Columns", ["Home", "Cells", "Delete"], None, "{cols?}", has_doc, |s, p| delete_lines(s, p, Axis::Cols)),
        cmd!("cell.insert", "Insert Cells…", ["Home", "Cells", "Insert"], None, "{range?, shift: right|down|row|column}", has_doc, insert_cells),
        cmd!("cell.delete", "Delete Cells…", ["Home", "Cells", "Delete"], None, "{range?, shift: left|up|row|column}", has_doc, delete_cells),
        cmd!("sheet.insert", "Insert Sheet", ["Home", "Cells", "Insert"], Some("Shift+F11"), "{name?, before?: index}", has_doc, insert_sheet),
        cmd!("sheet.delete", "Delete Sheet", ["Home", "Cells", "Delete"], None, "{sheet?}", has_doc, delete_sheet),
        cmd!("sheet.rename", "Rename Sheet", ["Home", "Cells", "Format"], None, "{sheet?, name}", has_doc, rename_sheet),
        cmd!(
            "sheet.move",
            "Move or Copy Sheet…",
            ["Home", "Cells", "Format"],
            None,
            "{sheet?, to: index, copy?: bool} → {index} (a copy: {id, index, name})",
            has_doc,
            move_sheet
        ),
        cmd!(
            "sheet.tabColor",
            "Tab Color",
            ["Home", "Cells", "Format"],
            None,
            "{sheet?, color: {rgb?: hex, theme?: string, mods?: json, auto?: bool}} (color: a colour object such as {\"rgb\": \"#FF0000\"}; null or {\"auto\": true} for none)",
            has_doc,
            tab_color
        ),
        cmd!("sheet.hide", "Hide Sheet", ["Home", "Cells", "Format", "Hide & Unhide"], None, "{sheet?}", has_doc, hide_sheet),
        cmd!(
            "sheet.unhide",
            "Unhide Sheet…",
            ["Home", "Cells", "Format", "Hide & Unhide"],
            None,
            "{sheet, activate?: bool (default true)}",
            has_doc,
            unhide_sheet
        ),
        cmd!(noundo "sheet.activate", "Activate Sheet", [], None, "{sheet: index | name}", has_doc, activate),
        cmd!(noundo "sheet.next", "Next Sheet", [], Some("Ctrl+PageDown"), "{}", has_doc, |s, _| step_sheet(s, 1)),
        cmd!(noundo "sheet.previous", "Previous Sheet", [], Some("Ctrl+PageUp"), "{}", has_doc, |s, _| step_sheet(s, -1)),
    ]
}

/// Most lines one menu insert adds (the count box takes up to 1000 rows and 100 columns).
pub const MAX_INSERT_ROWS: u32 = 1000;
pub const MAX_INSERT_COLS: u32 = 100;

/// The blocks of lines an insert or delete works on, each `(first line, count)`, from the bottom
/// (right) up so that each edit leaves the lines of the next one where they were.
///
/// A `rows`/`cols`/`range` param names one block (`"3:5"`, `"B"`); without one, every area of the
/// selection is a block (rows/columns it covers, overlapping areas joined). `count` replaces each
/// block's own size; `below` (rows) or `right` (columns) inserts after the block instead of before.
/// With the whole sheet selected there are no rows or columns to insert or delete beside it.
pub fn line_blocks(s: &Session, p: &Json, axis: Axis, insert: bool) -> Result<Vec<(u32, u32)>> {
    let rows = axis == Axis::Rows;
    let key = if rows { "rows" } else { "cols" };
    let given = |key: &str| p.get(key).filter(|given| !given.is_null());
    // What is given and is no such lines is refused: without it the command would take the selection.
    let mut spans: Vec<(u32, u32)> = match given(key).map(|lines| (key, lines)).or_else(|| given("range").map(|range| ("range", range))) {
        Some((key, Json::String(text))) => vec![lines_named(key, text, rows)?],
        Some((key, other)) => {
            return Err(bad(
                key,
                format!("`{key}` is {} as a string, got {other}", if rows { "rows such as \"3:5\"" } else { "columns such as \"B:D\"" }),
            ));
        }
        None => {
            let other = if rows { "cols" } else { "rows" };
            if given(other).is_some() {
                return Err(bad(other, format!("this command takes `{key}`, not `{other}`")));
            }
            let ranges = &s.doc()?.selection.ranges;
            if ranges.iter().any(|r| r.is_full_rows() && r.is_full_cols()) {
                return Err(EngineError::Other("This can't be done with the whole sheet selected.".into()));
            }
            ranges.iter().map(|r| if rows { (r.start.row, r.end.row) } else { (r.start.col, r.end.col) }).collect()
        }
    };
    let limit = if rows { MAX_ROWS } else { MAX_COLS };
    let after = bool_param(p, if rows { "below" } else { "right" }).unwrap_or(false);
    let count = u32_param(p, "count");
    if count == Some(0) || (count.is_none() && given("count").is_some()) {
        return Err(bad("count", "`count` is a whole number of lines, 1 at least"));
    }
    // Join the areas' lines into runs.
    spans.sort_unstable();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for (a, b) in spans {
        match runs.last_mut() {
            Some(last) if a <= last.1.saturating_add(1) && !insert => last.1 = last.1.max(b),
            Some(last) if insert && a <= last.1 => last.1 = last.1.max(b),
            _ => runs.push((a, b)),
        }
    }
    let mut blocks: Vec<(u32, u32)> = runs
        .into_iter()
        .map(|(a, b)| {
            let n = count.unwrap_or(b - a + 1);
            if insert && after { (b.saturating_add(1), n) } else { (a, n) }
        })
        .filter(|&(at, _)| at < limit)
        .collect();
    if blocks.is_empty() {
        return Err(bad(key, "no rows or columns to change there"));
    }
    blocks.sort_unstable_by_key(|b| std::cmp::Reverse(b.0));
    Ok(blocks)
}

/// Bottom-right line of an anchor (the `to` marker of a two-cell anchor) and the offset of that
/// corner inside it, in points. Measured against `sh`'s current geometry.
fn anchor_corner(sh: &Sheet, a: &Anchor) -> (u32, u32, f32, f32) {
    let x2 = sh.col_left(a.cell.col) + a.dx as f64 + a.width.max(0.0) as f64;
    let y2 = sh.row_top(a.cell.row) + a.dy as f64 + a.height.max(0.0) as f64;
    let tc = sh.col_at(x2);
    let tr = sh.row_at(y2);
    (tc, tr, (x2 - sh.col_left(tc)) as f32, (y2 - sh.row_top(tr)) as f32)
}

/// The rows and columns the size of a picture anchored at `a` is measured on: `all` of them, hidden or not, when it is sized
/// with its cells.
fn picture_lines<'a>(sh: &'a Sheet, all: &'a Sheet, a: &Anchor) -> &'a Sheet {
    if a.mode == AnchorMode::MoveAndSize { all } else { sh }
}

/// Repositions one floating object's anchor for a structural insert/delete, honouring its
/// [`AnchorMode`]: absolute objects ("Don't move or size with cells") stay put; "move but don't
/// size" follows its cell and keeps its size; "move and size" is re-fitted to the lines it lands
/// on. `corner` is the pre-edit bottom-right line/offset (from [`anchor_corner`]); a line deleted
/// out from under an edge collapses that edge onto `at`. `sh` is the post-edit grid, used to
/// measure the re-fitted size.
fn shift_anchor(sh: &Sheet, a: Anchor, corner: (u32, u32, f32, f32), axis: Axis, at: u32, map_line: &impl Fn(u32) -> Option<u32>) -> Anchor {
    if a.mode == AnchorMode::Absolute {
        return a;
    }
    let main = if axis == Axis::Rows { a.cell.row } else { a.cell.col };
    // A deleted anchor line collapses onto the line that takes its place.
    let nmain = map_line(main).unwrap_or(at);
    let (nr, nc) = if axis == Axis::Rows { (nmain, a.cell.col) } else { (a.cell.row, nmain) };
    if a.mode == AnchorMode::MoveOnly {
        return Anchor { cell: CellRef::new(nr, nc), ..a };
    }
    // Move and size: re-fit to the lines the object lands on. A far edge whose line was deleted
    // collapses onto the near cell, shrinking the object.
    let (tc, tr, tdx, tdy) = corner;
    let far = if axis == Axis::Rows { tr } else { tc };
    let nfar = map_line(far).unwrap_or(nmain);
    let (nbr, nbc) = if axis == Axis::Rows { (nfar, tc) } else { (tr, nfar) };
    let x1 = sh.col_left(nc) + a.dx as f64;
    let y1 = sh.row_top(nr) + a.dy as f64;
    let xn = sh.col_left(nbc) + tdx as f64;
    let yn = sh.row_top(nbr) + tdy as f64;
    Anchor { cell: CellRef::new(nr, nc), dx: a.dx, dy: a.dy, width: (xn - x1).max(0.0) as f32, height: (yn - y1).max(0.0) as f32, ..a }
}

/// Where a form control begins and ends along `axis`: the lines its corners are in, and how far into them.
fn control_span(control: &kition_sheet_model::FormControl, axis: Axis) -> [(u32, f32); 2] {
    [control.from, control.to].map(|(cell, dx, dy)| if axis == Axis::Rows { (cell.row, dy) } else { (cell.col, dx) })
}

/// Where a line of `axis` starts, from the start of the sheet.
fn line_start(sh: &Sheet, axis: Axis, line: u32) -> f64 {
    if axis == Axis::Rows { sh.row_top(line) } else { sh.col_left(line) }
}

/// How each form control goes with the lines of `axis` that come or go, as `map_line` has them, and how
/// long it is along `axis` where it keeps its size and the lines under it change. Measured against
/// `sh`'s current geometry, for [`shift_controls`].
fn control_sizes(sh: &Sheet, axis: Axis, map_line: &impl Fn(u32) -> Option<u32>) -> Vec<(AnchorMode, Option<f64>)> {
    let by = |line: u32| map_line(line).map(|now| i64::from(now) - i64::from(line));
    let one = |control: &kition_sheet_model::FormControl| {
        let [(first, into), (last, past)] = control_span(control, axis);
        let mode = kition_sheet_xlsx::control_mode(control);
        let changes = mode == AnchorMode::MoveOnly && (by(first).is_none() || by(first) != by(last));
        (mode, changes.then(|| line_start(sh, axis, last) + f64::from(past) - line_start(sh, axis, first) - f64::from(into)))
    };
    sh.form_controls.iter().map(one).collect()
}

/// Takes the form controls of a sheet with the cells their corners are in, as other objects go
/// ([`shift_anchor`]); a corner whose line is deleted is at the start of the one that takes its place.
fn shift_controls(sh: &mut Sheet, sizes: Vec<(AnchorMode, Option<f64>)>, axis: Axis, at: u32, map_line: &impl Fn(u32) -> Option<u32>) {
    let limit = if axis == Axis::Rows { MAX_ROWS } else { MAX_COLS };
    let corner = |(line, into): (u32, f32)| map_line(line).map_or((at, 0.0), |line| (line.min(limit - 1), into));
    let mut controls = std::mem::take(&mut sh.form_controls);
    for (control, (mode, size)) in controls.iter_mut().zip(sizes) {
        if mode == AnchorMode::Absolute {
            continue;
        }
        let [near, mut far] = control_span(control, axis).map(corner);
        if let Some(size) = size {
            let end = line_start(sh, axis, near.0) + f64::from(near.1) + size;
            let line = if axis == Axis::Rows { sh.row_at(end) } else { sh.col_at(end) };
            far = (line, (end - line_start(sh, axis, line)) as f32);
        }
        let mut corners = [control.from, control.to];
        for ((cell, dx, dy), (line, into)) in corners.iter_mut().zip([near, far]) {
            match axis {
                Axis::Rows => (cell.row, *dy) = (line, into),
                Axis::Cols => (cell.col, *dx) = (line, into),
            }
        }
        let [from, to] = corners;
        if (from, to) != (control.from, control.to) {
            kition_sheet_xlsx::place_control(control, from, to);
        }
    }
    sh.form_controls = controls;
}

/// Refusal of a change that would leave part of a PivotTable's report behind.
const SPLITS_REPORT: &str = "This change would split a PivotTable report. Insert, delete or move cells outside the report, or take the whole report.";

/// Refusal of a change that would push something past the last row or column.
pub(super) const PUSHES_OFF: &str = "To prevent possible loss of data, Excel cannot shift nonblank cells off of the worksheet.";

/// Whether cells inserted by `e` would push something off the sheet: a value, a formula, a picture, a note, a
/// link, a sparkline, merged cells or a table.
fn pushes_off(sh: &Sheet, e: &Edit) -> bool {
    let Edit::InsertCells { axis, range: r } = e else { return false };
    let end = CellRef::new(MAX_ROWS - 1, MAX_COLS - 1);
    // The cells that have no room left.
    let lost = match axis {
        Axis::Rows => RangeRef::new(CellRef::new(r.start.row.max(MAX_ROWS - r.height()), r.start.col), CellRef::new(end.row, r.end.col)),
        Axis::Cols => RangeRef::new(CellRef::new(r.start.row, r.start.col.max(MAX_COLS - r.width())), CellRef::new(r.end.row, end.col)),
    };
    let beside = sh.comments.keys().chain(sh.hyperlinks.keys()).chain(sh.sparklines.iter().map(|sp| &sp.cell));
    sh.last_row_in(lost, None).is_some()
        || beside.into_iter().any(|c| lost.contains(*c))
        || sh.merges.iter().chain(sh.tables.iter().map(|t| &t.range)).any(|area| area.intersects(&lost))
}

/// Whether the cells that `e` inserts or deletes go through all rows of `r`, so that whole columns of it come or
/// go: where, and how many.
fn columns_changed(e: &Edit, r: &RangeRef) -> Option<(u32, u32, bool)> {
    let (range, insert) = match e {
        Edit::InsertCells { axis: Axis::Cols, range } => (range, true),
        Edit::DeleteCells { axis: Axis::Cols, range } => (range, false),
        _ => return None,
    };
    (range.start.row <= r.start.row && range.end.row >= r.end.row).then_some((range.start.col, range.width(), insert))
}

/// The columns of a table after `count` columns of the sheet came in at `at`, or went there.
fn change_columns(t: &mut kition_sheet_model::Table, at: u32, count: u32, insert: bool) {
    let first = t.range.start.col;
    if insert && at > first && at <= t.range.end.col {
        // Columns inserted inside a table become new table columns.
        for k in 0..count {
            let name = format!("Column{}", t.columns.len() + 1);
            let to = ((at - first + k) as usize).min(t.columns.len());
            t.columns.insert(to, kition_sheet_model::TableColumn { name, totals: Default::default(), totals_label: None, formula: None });
        }
    }
    if !insert {
        let (from, to) = (at.max(first), (at + count).min(t.range.end.col + 1));
        if to > from && (to - first) as usize <= t.columns.len() {
            t.columns.drain((from - first) as usize..(to - first) as usize);
        }
    }
}

/// The criteria of a filter over `from` that now is over `to`, after `count` columns came in at `at`, or went
/// there: each stays with its column, and goes with one that is deleted.
fn follow_columns(criteria: &mut Vec<(u32, FilterCriterion)>, (from, to): (RangeRef, RangeRef), (at, count, insert): (u32, u32, bool)) {
    criteria.retain_mut(|(offset, _)| {
        let was = from.start.col + *offset;
        let column = match (insert, was >= at) {
            (_, false) => was,
            (true, true) => was + count,
            (false, true) if was >= at + count => was - count,
            _ => return false,
        };
        *offset = column.saturating_sub(to.start.col);
        true
    });
}

/// Whether cells inserted or deleted by `e` move some of the rows (columns) of `r` and leave others.
fn splits(e: &Edit, r: &RangeRef) -> bool {
    let (Edit::InsertCells { axis, range } | Edit::DeleteCells { axis, range }) = e else { return false };
    match axis {
        Axis::Rows => r.end.row >= range.start.row && crosses((range.start.col, range.end.col), (r.start.col, r.end.col)),
        Axis::Cols => r.end.col >= range.start.col && crosses((range.start.row, range.end.row), (r.start.row, r.end.row)),
    }
}

/// Whether cells inserted or deleted by `e` take the header of a table at `r` apart, or away from its rows.
/// Cells put in among the rows move what is in them alone.
fn splits_header(e: &Edit, r: &RangeRef) -> bool {
    let (Edit::InsertCells { axis, range } | Edit::DeleteCells { axis, range }) = e else { return false };
    let reaches = match axis {
        Axis::Rows => range.start.row <= r.start.row,
        Axis::Cols => range.start.row <= r.start.row && range.end.row >= r.start.row,
    };
    reaches && splits(e, r)
}

/// Whether the lines `from..=to` are some of `first..=last` and not all of them.
fn crosses((from, to): (u32, u32), (first, last): (u32, u32)) -> bool {
    from <= last && to >= first && (from > first || to < last)
}

/// Where a pivot's report at `r` goes when the cells of its sheet move by `e`: `None` when all of
/// it is deleted, refused when part of it would move or go without the rest.
fn moved_report(r: RangeRef, e: &Edit) -> Result<Option<RangeRef>> {
    // An area as (first, last) along `axis` and across it.
    let spans = |r: RangeRef, axis: Axis| match axis {
        Axis::Rows => ((r.start.row, r.end.row), (r.start.col, r.end.col)),
        Axis::Cols => ((r.start.col, r.end.col), (r.start.row, r.end.row)),
    };
    let split = || Err(EngineError::Other(SPLITS_REPORT.into()));
    // The lines `first..=last` along `axis`, in the lines `across` it (whole rows and columns: all),
    // come or go; what is past them moves by their number.
    let shifted = |axis: Axis, (first, last): (u32, u32), across: Option<(u32, u32)>, insert: bool| {
        let ((a, b), (c, d)) = spans(r, axis);
        if first > b || across.is_some_and(|(from, to)| from > d || to < c) {
            return Ok(Some(r));
        }
        if across.is_some_and(|(from, to)| from > c || to < d) {
            return split();
        }
        let by = i64::from(last - first) + 1;
        let by = match insert {
            true if first <= a => by,
            false if last < a => -by,
            false if first <= a && last >= b => return Ok(None),
            _ => return split(),
        };
        let (dr, dc) = if axis == Axis::Rows { (by, 0) } else { (0, by) };
        match (r.start.offset(dr, dc), r.end.offset(dr, dc)) {
            (Some(start), Some(end)) => Ok(Some(RangeRef::new(start, end))),
            _ => split(),
        }
    };
    match e {
        Edit::Insert { axis, at, count } => shifted(*axis, (*at, at.saturating_add(count.saturating_sub(1))), None, true),
        Edit::Delete { axis, at, count } => shifted(*axis, (*at, at.saturating_add(count.saturating_sub(1))), None, false),
        Edit::InsertCells { axis, range } | Edit::DeleteCells { axis, range } => {
            let (along, across) = spans(*range, *axis);
            shifted(*axis, along, Some(across), matches!(e, Edit::InsertCells { .. }))
        }
        Edit::Move { from, .. } if !from.intersects(&r) => Ok(Some(r)),
        Edit::Move { from, .. } if !from.contains_range(&r) => split(),
        Edit::Move { from, to_row, to_col } => {
            let (dr, dc) = (i64::from(*to_row) - i64::from(from.start.row), i64::from(*to_col) - i64::from(from.start.col));
            Ok(r.start.offset(dr, dc).zip(r.end.offset(dr, dc)).map(|(start, end)| RangeRef::new(start, end)))
        }
        Edit::MoveToSheet { .. } => Ok(Some(r)),
    }
}

/// Moves the sheet's PivotTables with their reports: a pivot whose whole report is deleted goes
/// with it, and a change that would split a report is refused.
fn shift_pivots(sh: &mut Sheet, e: &Edit) -> Result<()> {
    let mut kept = Vec::with_capacity(sh.pivots.len());
    for mut pt in std::mem::take(&mut sh.pivots) {
        let report = pt.last_range.unwrap_or(RangeRef::cell(pt.anchor));
        let Some(to) = moved_report(report, e)? else { continue };
        let (dr, dc) = (i64::from(to.start.row) - i64::from(report.start.row), i64::from(to.start.col) - i64::from(report.start.col));
        pt.anchor = pt.anchor.offset(dr, dc).unwrap_or(to.start);
        pt.last_range = pt.last_range.map(|_| to);
        kept.push(pt);
    }
    sh.pivots = kept;
    Ok(())
}

/// Shifts everything that has a position on the sheet for an insert/delete.
fn shift_sheet_features(sh: &mut Sheet, axis: Axis, at: u32, count: u32, insert: bool) -> Result<()> {
    let map_line = |v: u32| -> Option<u32> {
        if insert {
            if v >= at { v.checked_add(count) } else { Some(v) }
        } else if v < at {
            Some(v)
        } else if v >= at + count {
            Some(v - count)
        } else {
            None
        }
    };
    let e = if insert { Edit::Insert { axis, at, count } } else { Edit::Delete { axis, at, count } };
    shift_pivots(sh, &e)?;
    let map_range = |r: RangeRef| map_range(r, &e);
    let map_cell = |c: CellRef| -> Option<CellRef> {
        match axis {
            Axis::Rows => map_line(c.row).map(|r| CellRef::new(r, c.col)),
            Axis::Cols => map_line(c.col).map(|x| CellRef::new(c.row, x)),
        }
    };
    // Floating objects: snapshot their bottom-right corners against the pre-shift geometry, so a
    // re-fit after the shift measures against the grid the object actually lands on.
    let all = sh.all_shown();
    let obj_corners: Vec<(u32, u32, f32, f32)> = sh
        .charts
        .iter()
        .map(|o| anchor_corner(sh, &o.anchor))
        .chain(sh.images.iter().map(|o| anchor_corner(picture_lines(sh, &all, &o.anchor), &o.anchor)))
        .chain(sh.shapes.iter().map(|o| anchor_corner(sh, &o.anchor)))
        .chain(sh.diagrams.iter().map(|o| anchor_corner(sh, &o.anchor)))
        .collect();
    let control_sizes = control_sizes(sh, axis, &map_line);
    // Line info.
    let lines = if axis == Axis::Rows { &mut sh.rows } else { &mut sh.cols };
    let old = std::mem::take(lines);
    for (k, v) in old {
        if let Some(n) = map_line(k)
            && n < if axis == Axis::Rows { MAX_ROWS } else { MAX_COLS }
        {
            lines.insert(n, v);
        }
    }
    sh.merges = sh.merges.iter().filter_map(|m| map_range(*m)).filter(|m| !m.is_single()).collect();
    let name = sh.name.clone();
    let change = Change { host: &name, target: &name, edit: &e };
    take_through(&mut sh.cond_formats, &change);
    take_through(&mut sh.validations, &change);
    let follow = |criteria: &mut Vec<(u32, FilterCriterion)>, from: RangeRef, to: RangeRef| {
        if axis == Axis::Cols {
            follow_columns(criteria, (from, to), (at, count, insert));
        }
    };
    for t in sh.tables.iter_mut() {
        if let Some(r) = map_range(t.range) {
            follow(&mut t.criteria, t.range, r);
            if axis == Axis::Cols {
                change_columns(t, at, count, insert);
            }
            t.range = r;
        } else {
            t.range = RangeRef::default();
        }
    }
    sh.tables.retain(|t| t.range != RangeRef::default() && !t.columns.is_empty());
    if let Some(af) = sh.autofilter.as_mut() {
        match map_range(af.range) {
            Some(r) => {
                follow(&mut af.criteria, af.range, r);
                af.range = r;
            }
            None => sh.autofilter = None,
        }
    }
    sh.cell_pictures =
        std::mem::take(&mut sh.cell_pictures).into_iter().filter_map(|(c, v)| map_cell(c).filter(CellRef::is_valid).map(|c| (c, v))).collect();
    // A thread about a range: the range moves and resizes with its lines, as long as it still
    // holds the thread's cell.
    sh.comments = std::mem::take(&mut sh.comments)
        .into_iter()
        .filter_map(|(c, mut v)| {
            let c = map_cell(c)?;
            v.range = v.range.and_then(map_range).filter(|r| r.contains(c) && !r.is_single());
            Some((c, v))
        })
        .collect();
    sh.hyperlinks = std::mem::take(&mut sh.hyperlinks).into_iter().filter_map(|(c, v)| map_cell(c).map(|c| (c, v))).collect();
    // Floating objects follow their anchor lines per their [`AnchorMode`]. Corners were snapshotted
    // as charts ++ images ++ shapes, matching the three slices below. New anchors are computed
    // against the post-shift grid first (the re-fit needs its sizes), then written back.
    let all = sh.all_shown();
    let anchored =
        |ui: usize, on: &Sheet, a: Anchor| -> Anchor { obj_corners.get(ui).map_or(a, |&corner| shift_anchor(on, a, corner, axis, at, &map_line)) };
    let new_charts: Vec<Anchor> = sh.charts.iter().enumerate().map(|(i, o)| anchored(i, sh, o.anchor)).collect();
    let on_images = sh.images.iter().map(|o| (picture_lines(sh, &all, &o.anchor), o.anchor));
    let new_images: Vec<Anchor> = on_images.enumerate().map(|(i, (on, a))| anchored(new_charts.len() + i, on, a)).collect();
    let base = new_charts.len() + new_images.len();
    let new_shapes: Vec<Anchor> = sh.shapes.iter().enumerate().map(|(i, o)| anchored(base + i, sh, o.anchor)).collect();
    let base = base + new_shapes.len();
    let new_diagrams: Vec<Anchor> = sh.diagrams.iter().enumerate().map(|(i, o)| anchored(base + i, sh, o.anchor)).collect();
    for (o, a) in sh.charts.iter_mut().zip(new_charts) {
        o.anchor = a;
    }
    for (o, a) in sh.images.iter_mut().zip(new_images) {
        o.anchor = a;
    }
    for (o, a) in sh.shapes.iter_mut().zip(new_shapes) {
        o.anchor = a;
    }
    for (o, a) in sh.diagrams.iter_mut().zip(new_diagrams) {
        o.anchor = a;
    }
    shift_controls(sh, control_sizes, axis, at, &map_line);
    for sp in sh.sparklines.iter_mut() {
        if let Some(c) = map_cell(sp.cell) {
            sp.cell = c;
        }
    }
    let areas: Vec<RangeRef> = sh.print.print_areas().into_iter().filter_map(map_range).collect();
    sh.print.set_print_areas(areas);
    // A manual page break stands before its line and goes with it; the lines that every page repeats
    // are a range of them.
    let (breaks, titles) = match axis {
        Axis::Rows => (&mut sh.print.row_breaks, &mut sh.print.title_rows),
        Axis::Cols => (&mut sh.print.col_breaks, &mut sh.print.title_cols),
    };
    let lines = if axis == Axis::Rows { MAX_ROWS } else { MAX_COLS };
    *breaks = breaks.iter().filter_map(|line| map_line(*line)).filter(|line| (1..lines).contains(line)).collect();
    *titles = titles.and_then(|(first, last)| match axis {
        Axis::Rows => map_range(RangeRef::rows(first, last)).map(|now| (now.start.row, now.end.row)),
        Axis::Cols => map_range(RangeRef::cols(first, last)).map(|now| (now.start.col, now.end.col)),
    });
    // Frozen panes: lines inserted inside the frozen part freeze with it; deleting
    // frozen lines shrinks it, but never to nothing (the freeze stays on its first line).
    if let Some((rows, cols)) = sh.freeze {
        let frozen = if axis == Axis::Rows { rows } else { cols };
        let next = if frozen == 0 || at >= frozen {
            frozen
        } else if insert {
            frozen.saturating_add(count).min(if axis == Axis::Rows { MAX_ROWS - 1 } else { MAX_COLS - 1 })
        } else {
            (frozen - (frozen.min(at.saturating_add(count)) - at)).max(1)
        };
        sh.freeze = Some(if axis == Axis::Rows { (next, cols) } else { (rows, next) });
    }
    Ok(())
}

/// Gives lines `at..at + count` (just inserted) their formats: inserted above (left)
/// they take the line before's, inserted below (right) the line after's; nothing on the first
/// line. Cell formats, the line's own format and the size a person gave it; not its values, merges, validation, links
/// or hidden state. Outline levels follow the group the lines land in (the lower of their
/// neighbours'); conditional formats covering the line before grow over the new lines.
/// New lines take the format of the line beside them but not its checkboxes (a checkbox is
/// content: new rows and columns are blank).
fn unbox_inserted(cx: &mut Ctx<'_>, sheet: usize, axis: Axis, at: u32, count: u32) -> Result<()> {
    let limit = if axis == Axis::Rows { MAX_ROWS } else { MAX_COLS };
    let last = at.saturating_add(count).min(limit).saturating_sub(1);
    let block = if axis == Axis::Rows { RangeRef::rows(at, last) } else { RangeRef::cols(at, last) };
    let Some(sh) = cx.wb.sheet(sheet) else { return Ok(()) };
    let styles = &cx.wb.styles;
    let cells: Vec<(CellRef, StyleId)> =
        sh.cells.iter_range(block).filter(|(_, c)| styles.get(c.style).checkbox).map(|(r, c)| (r, c.style)).collect();
    let infos = if axis == Axis::Rows { &sh.rows } else { &sh.cols };
    let lines: Vec<(u32, StyleId)> =
        infos.range(at..=last).filter_map(|(l, i)| i.style.filter(|st| styles.get(*st).checkbox).map(|st| (*l, st))).collect();
    for (c, st) in cells {
        let st = cx.wb.styles.with_checkbox(st, false);
        cx.sheet_mut(sheet)?.set_style(c, st);
    }
    for (l, st) in lines {
        let st = cx.wb.styles.with_checkbox(st, false);
        let sh = cx.sheet_mut(sheet)?;
        let infos = if axis == Axis::Rows { &mut sh.rows } else { &mut sh.cols };
        if let Some(info) = infos.get_mut(&l) {
            info.style = Some(st);
        }
    }
    Ok(())
}

fn format_inserted(sh: &mut Sheet, axis: Axis, at: u32, count: u32, from_after: bool) {
    let limit = if axis == Axis::Rows { MAX_ROWS } else { MAX_COLS };
    let end = at.saturating_add(count).min(limit);
    let source = if from_after { Some(end).filter(|&l| l < limit) } else { at.checked_sub(1) };
    let infos = if axis == Axis::Rows { &sh.rows } else { &sh.cols };
    let level = |l: Option<u32>| l.and_then(|l| infos.get(&l)).map_or(0, |i| i.outline);
    let outline = level(at.checked_sub(1)).min(level(Some(end)));
    let base = source.and_then(|l| infos.get(&l)).copied();
    if base.is_some() || outline > 0 {
        let mut info = kition_sheet_model::LineInfo { hidden: false, filtered: false, outline, collapsed: false, ..base.unwrap_or_default() };
        // A height that a row has of its content is not one an empty row beside it has: only a height
        // that a person gave is taken over.
        if axis == Axis::Rows && !info.custom {
            info.size = None;
        }
        let map = if axis == Axis::Rows { &mut sh.rows } else { &mut sh.cols };
        if info != kition_sheet_model::LineInfo::default() {
            map.extend((at..end).map(|i| (i, info)));
        }
    }
    if let Some(src) = source {
        let block = if axis == Axis::Rows { RangeRef::rows(src, src) } else { RangeRef::cols(src, src) };
        let styled: Vec<(u32, kition_sheet_model::StyleId)> = sh
            .cells
            .iter_range(block)
            .filter(|(_, c)| c.style != kition_sheet_model::StyleId::DEFAULT)
            .map(|(r, c)| (if axis == Axis::Rows { r.col } else { r.row }, c.style))
            .collect();
        // A line formatted across thousands of cells inserted a thousand times stays bounded.
        if (styled.len() as u64).saturating_mul((end - at) as u64) <= 2_000_000 {
            for i in at..end {
                for &(cross, style) in &styled {
                    let c = if axis == Axis::Rows { CellRef::new(i, cross) } else { CellRef::new(cross, i) };
                    sh.cells.set(c, kition_sheet_model::Cell { value: kition_sheet_core::Value::Empty, formula: None, style, rich: None });
                }
            }
        }
    }
    if let Some(before) = at.checked_sub(1) {
        for cf in sh.cond_formats.iter_mut() {
            for r in cf.ranges.iter_mut() {
                match axis {
                    Axis::Rows if r.end.row == before => r.end.row = end - 1,
                    Axis::Cols if r.end.col == before => r.end.col = end - 1,
                    _ => {}
                }
            }
        }
    }
}

/// Rewrites every formula reference for a structural edit on `target`: the cells' formulas,
/// defined names, and the formulas beside the cells on every sheet (chart series, conditional
/// formats, validations, sparklines, pivot table sources, tables' calculated columns).
fn rewrite(wb: &mut kition_sheet_model::Workbook, target: &str, e: &Edit) {
    super::edit::rewrite_all_formulas(wb, target, e);
    for si in 0..wb.sheets.len() {
        let host = wb.sheets.get(si).map(|s| s.name.clone()).unwrap_or_default();
        let Some(sh) = wb.sheet_mut(si) else { continue };
        if !host.eq_ignore_ascii_case(target) {
            let change = Change { host: &host, target, edit: e };
            take_through(&mut sh.cond_formats, &change);
            take_through(&mut sh.validations, &change);
        }
        adjust_feature_formulas(sh, |x| kition_sheet_formula::adjust::adjust(x, &host, target, e));
        adjust_links(sh, |x| kition_sheet_formula::adjust::adjust(x, &host, target, e));
    }
    follow_kept(wb, target, e);
}

/// Takes a structural edit on `target` into what the sheets keep of their file without showing it
/// (the ranges people may edit, scenarios, ignored errors…): the cells it names follow.
pub(super) fn follow_kept(wb: &mut kition_sheet_model::Workbook, target: &str, e: &Edit) {
    for si in 0..wb.sheets.len() {
        let Some(own) = wb.sheet(si).filter(|sh| kition_sheet_xlsx::names_cells(&sh.kept)).map(|sh| sh.name.eq_ignore_ascii_case(target)) else {
            continue;
        };
        if let Some(sh) = wb.sheet_mut(si) {
            kition_sheet_xlsx::follow_cells(&mut sh.kept, own, target, &kition_sheet_xlsx::SheetChange::Cells(&|r| moved_cells(r, e)));
        }
    }
}

/// Where the cells of `r` are after `e`: in several ranges when only some of them moved.
fn moved_cells(r: RangeRef, e: &Edit) -> Vec<RangeRef> {
    let subtract = super::data::subtract_range;
    let whole = |r: RangeRef| map_range(r, e);
    match e {
        Edit::Insert { .. } | Edit::Delete { .. } => whole(r).into_iter().collect(),
        // Only the cells beside the range, in its columns (rows), move.
        Edit::InsertCells { axis, range } | Edit::DeleteCells { axis, range } => {
            let band = match axis {
                Axis::Rows => RangeRef::cols(range.start.col, range.end.col),
                Axis::Cols => RangeRef::rows(range.start.row, range.end.row),
            };
            let mut out = subtract(r, &band);
            out.extend(r.intersection(&band).and_then(whole));
            out
        }
        // The cells moved are where they went, and no longer what was there.
        Edit::Move { from, to_row, to_col } => {
            let to = CellRef::new(*to_row, *to_col);
            let there = RangeRef::new(to, to.offset_clamped(i64::from(from.height()) - 1, i64::from(from.width()) - 1));
            let mut out: Vec<RangeRef> = subtract(r, from).into_iter().flat_map(|rest| subtract(rest, &there)).collect();
            out.extend(r.intersection(from).and_then(whole));
            out
        }
        Edit::MoveToSheet { from, .. } => subtract(r, from),
    }
}

/// Maps the places in the workbook a sheet's links go to (`Sheet2!A1`, or behind a `#`) with
/// `map`, so a link follows the rows and columns its target moves with.
fn adjust_links(sh: &mut Sheet, map: impl Fn(kition_sheet_formula::Expr) -> kition_sheet_formula::Expr) {
    for link in sh.hyperlinks.values_mut() {
        if link.is_external() {
            continue;
        }
        let (hash, place) = match link.target.strip_prefix('#') {
            Some(place) => ("#", place),
            None => ("", link.target.as_str()),
        };
        if let Some(text) = mapped_refs(place, &map) {
            link.target = format!("{hash}{text}");
        }
    }
}

/// Inserting or deleting cells moves the copied block away from the stored source range, so it
/// cancels copy/cut mode for this workbook (a later paste would take the wrong cells).
pub(super) fn cancel_copy_mode(s: &mut Session) {
    let uid = s.doc().map(|d| d.uid).ok();
    if s.clipboard.as_ref().is_some_and(|c| Some(c.doc_uid) == uid) {
        s.clipboard = None;
    }
}

/// The last line of `axis` that something is on which lines inserted at `at` move along: of `used` (the
/// sheet's [`used_range`](Sheet::used_range)), and of what goes with its cell: a comment, a link, a
/// sparkline, and an object or a form control that follows the cells.
pub(super) fn last_moved(sh: &Sheet, axis: Axis, at: u32, used: Option<RangeRef>) -> Option<u32> {
    let line = |c: CellRef| if axis == Axis::Rows { c.row } else { c.col };
    let cells = sh.comments.keys().chain(sh.hyperlinks.keys()).copied().chain(sh.sparklines.iter().map(|sp| sp.cell));
    let all = sh.all_shown();
    let pictures = sh.images.iter().map(|o| (picture_lines(sh, &all, &o.anchor), &o.anchor));
    let others = sh.charts.iter().map(|o| &o.anchor).chain(sh.shapes.iter().map(|o| &o.anchor)).chain(sh.diagrams.iter().map(|o| &o.anchor));
    let objects = others.map(|a| (sh, a)).chain(pictures).filter_map(|(on, a)| {
        let (col, row, ..) = anchor_corner(on, a);
        let moves = a.mode == AnchorMode::MoveAndSize || a.mode == AnchorMode::MoveOnly && line(a.cell) >= at;
        moves.then_some(CellRef::new(row, col))
    });
    let controls = sh.form_controls.iter().filter(|control| kition_sheet_xlsx::control_mode(control) != AnchorMode::Absolute);
    let last = used.map(|used| used.end).into_iter().chain(cells).chain(objects).chain(controls.map(|control| control.to.0));
    last.map(line).filter(|last| *last >= at).max()
}

pub(super) fn insert_lines(s: &mut Session, p: &Json, axis: Axis) -> Result<Json> {
    let blocks = line_blocks(s, p, axis, true)?;
    let sheet = target_sheet(s, p)?;
    let limit = if axis == Axis::Rows { MAX_ROWS } else { MAX_COLS };
    let used = s.doc()?.wb.sheet(sheet).and_then(|sh| sh.used_range());
    for &(at, count) in &blocks {
        check_lines_protection(s, p, axis, at, count, true)?;
        // Refuse to push data off the sheet.
        if let Some(last) = s.doc()?.wb.sheet(sheet).and_then(|sh| last_moved(sh, axis, at, used))
            && last as u64 + count as u64 >= limit as u64
        {
            return Err(EngineError::Other(PUSHES_OFF.into()));
        }
        if at as u64 + count as u64 > limit as u64 {
            return Err(bad(if axis == Axis::Rows { "rows" } else { "cols" }, "the sheet has no room for that many lines"));
        }
    }
    let from_after = bool_param(p, if axis == Axis::Rows { "below" } else { "right" }).unwrap_or(false);
    let explicit = p.get(if axis == Axis::Rows { "rows" } else { "cols" }).is_some() || p.get("range").is_some();
    let out = edit(s, |cx| {
        let name = cx.wb.sheet(sheet).map(|s| s.name.clone()).unwrap_or_default();
        cx.protection_checked = true;
        cx.moves_only = true;
        for &(at, count) in &blocks {
            {
                let sh = cx.sheet_mut(sheet)?;
                match axis {
                    Axis::Rows => sh.cells.shift_rows(at, count as i64),
                    Axis::Cols => sh.cells.shift_cols(at, count as i64),
                }
                shift_sheet_features(sh, axis, at, count, true)?;
                format_inserted(sh, axis, at, count, from_after);
            }
            unbox_inserted(cx, sheet, axis, at, count)?;
            if axis == Axis::Rows && count <= 100_000 {
                cx.fit_rows.extend((at..at.saturating_add(count).min(limit)).map(|row| (sheet, row)));
            }
            let e = Edit::Insert { axis, at, count };
            rewrite(&mut cx.wb, &name, &e);
            cx.log_structure(sheet, &e);
        }
        // The new lines are selected, across the columns (rows) the selection had.
        if let [(at, count)] = blocks.as_slice()
            && !explicit
            && cx.wb.active_sheet == sheet
        {
            let r = cx.sel.current();
            let last = at.saturating_add(count - 1).min(limit - 1);
            let n = match axis {
                Axis::Rows => RangeRef::new(CellRef::new(*at, r.start.col), CellRef::new(last, r.end.col)),
                Axis::Cols => RangeRef::new(CellRef::new(r.start.row, *at), CellRef::new(r.end.row, last)),
            };
            *cx.sel = crate::Selection::range(n);
        }
        cx.structural = true;
        Ok(Json::Null)
    })?;
    cancel_copy_mode(s);
    Ok(out)
}

/// The lines of `at..at + count` a delete takes, as runs from the bottom: all but the rows of
/// `left_out`, which a filter hides (the sheet's or a table's).
fn deleted_runs(axis: Axis, at: u32, count: u32, left_out: &std::collections::HashSet<u32>) -> Vec<(u32, u32)> {
    let end = at.saturating_add(count).min(if axis == Axis::Rows { MAX_ROWS } else { MAX_COLS });
    let kept = |l: u32| left_out.contains(&l);
    let mut runs: Vec<(u32, u32)> = Vec::new();
    if !(at..end).any(kept) {
        return vec![(at, end - at)];
    }
    for l in at..end {
        if kept(l) {
            continue;
        }
        match runs.last_mut() {
            Some((a, n)) if *a + *n == l => *n += 1,
            _ => runs.push((l, 1)),
        }
    }
    runs.reverse();
    runs
}

pub(super) fn delete_lines(s: &mut Session, p: &Json, axis: Axis) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let blocks = line_blocks(s, p, axis, false)?;
    let runs: Vec<(u32, u32)> = {
        let wb = &s.doc()?.wb;
        let left_out = match axis {
            Axis::Rows => {
                let named: Vec<RangeRef> =
                    blocks.iter().map(|&(at, count)| RangeRef::rows(at, at.saturating_add(count - 1).min(MAX_ROWS - 1))).collect();
                super::data::left_out(wb, sheet, &named)
            }
            Axis::Cols => Default::default(),
        };
        blocks.iter().flat_map(|&(at, count)| deleted_runs(axis, at, count, &left_out)).collect()
    };
    // Every row named is one a filter leaves out: nothing changes, and no step is made of it.
    if runs.is_empty() {
        return Ok(Json::Null);
    }
    for &(at, count) in &runs {
        check_lines_protection(s, p, axis, at, count, false)?;
    }
    let before = s.doc()?.wb.clone();
    let out = edit(s, |cx| {
        let name = cx.wb.sheet(sheet).map(|s| s.name.clone()).unwrap_or_default();
        cx.protection_checked = true;
        cx.moves_only = true;
        for &(at, count) in &runs {
            let block = match axis {
                Axis::Rows => RangeRef::rows(at, (at + count - 1).min(MAX_ROWS - 1)),
                Axis::Cols => RangeRef::cols(at, (at + count - 1).min(MAX_COLS - 1)),
            };
            super::insert::lose_threads(&mut cx.wb, sheet, &[block]);
            {
                let sh = cx.sheet_mut(sheet)?;
                sh.take_cells(block);
                match axis {
                    Axis::Rows => sh.cells.shift_rows(at + count, -(count as i64)),
                    Axis::Cols => sh.cells.shift_cols(at + count, -(count as i64)),
                }
                shift_sheet_features(sh, axis, at, count, false)?;
            }
            let e = Edit::Delete { axis, at, count };
            rewrite(&mut cx.wb, &name, &e);
            cx.log_structure(sheet, &e);
        }
        if axis == Axis::Cols {
            super::data::show_unfiltered(&mut cx.wb, sheet, &before);
        }
        cx.structural = true;
        Ok(Json::Null)
    })?;
    cancel_copy_mode(s);
    Ok(out)
}

pub(super) fn insert_cells(s: &mut Session, p: &Json) -> Result<Json> {
    let shift = word_param("cell.insert", p, "shift", &[("right", "right"), ("down", "down"), ("row", "row"), ("column", "column")], "down")?;
    let r = target_range(s, p)?;
    let sheet = target_sheet(s, p)?;
    match shift {
        "row" => return insert_lines(s, &json!({"sheet":sheet,"rows": format!("{}:{}", r.start.row + 1, r.end.row + 1)}), Axis::Rows),
        "column" => return insert_lines(s, &json!({"sheet":sheet,"cols": RangeRef::cols(r.start.col, r.end.col).a1()}), Axis::Cols),
        _ => {}
    }
    edit(s, |cx| {
        cx.moves_only = true;
        put_cells_in(cx, sheet, if shift == "right" { Axis::Cols } else { Axis::Rows }, r)
    })?;
    cancel_copy_mode(s);
    Ok(Json::Null)
}

/// Puts blank cells in at `r`: what is there and after it in its rows (`Axis::Cols`) or its columns (`Axis::Rows`)
/// moves on, with all that is on the cells and all that names them.
pub(super) fn put_cells_in(cx: &mut Ctx, sheet: usize, axis: Axis, r: RangeRef) -> Result<()> {
    let e = Edit::InsertCells { axis, range: r };
    let sh = cx.sheet_mut(sheet)?;
    if pushes_off(sh, &e) {
        return Err(EngineError::Other(PUSHES_OFF.into()));
    }
    match axis {
        Axis::Cols => sh.cells.shift_cols_in_rows(r.start.row, r.end.row, r.start.col, r.width() as i64),
        Axis::Rows => sh.cells.shift_rows_in_cols(r.start.col, r.end.col, r.start.row, r.height() as i64),
    }
    shift_cell_features(sh, &e)?;
    let name = cx.wb.sheet(sheet).map(|s| s.name.clone()).unwrap_or_default();
    rewrite(&mut cx.wb, &name, &e);
    cx.log_structure(sheet, &e);
    cx.structural = true;
    Ok(())
}

pub(super) fn delete_cells(s: &mut Session, p: &Json) -> Result<Json> {
    let shift = word_param("cell.delete", p, "shift", &[("left", "left"), ("up", "up"), ("row", "row"), ("column", "column")], "up")?;
    let r = target_range(s, p)?;
    let sheet = target_sheet(s, p)?;
    match shift {
        "row" => return delete_lines(s, &json!({"sheet":sheet,"rows": format!("{}:{}", r.start.row + 1, r.end.row + 1)}), Axis::Rows),
        "column" => return delete_lines(s, &json!({"sheet":sheet,"cols": RangeRef::cols(r.start.col, r.end.col).a1()}), Axis::Cols),
        _ => {}
    }
    let e = Edit::DeleteCells { axis: if shift == "left" { Axis::Cols } else { Axis::Rows }, range: r };
    let left = shift == "left";
    let out = edit(s, |cx| {
        cx.moves_only = true;
        let name = cx.wb.sheet(sheet).map(|s| s.name.clone()).unwrap_or_default();
        super::insert::lose_threads(&mut cx.wb, sheet, &[r]);
        {
            let sh = cx.sheet_mut(sheet)?;
            sh.take_cells(r);
            if left {
                sh.cells.shift_cols_in_rows(r.start.row, r.end.row, r.end.col + 1, -(r.width() as i64));
            } else {
                sh.cells.shift_rows_in_cols(r.start.col, r.end.col, r.end.row + 1, -(r.height() as i64));
            }
            shift_cell_features(sh, &e)?;
        }
        // References into the deleted cells become #REF!; the rest move.
        rewrite(&mut cx.wb, &name, &e);
        cx.log_structure(sheet, &e);
        cx.structural = true;
        Ok(Json::Null)
    })?;
    cancel_copy_mode(s);
    Ok(out)
}

fn insert_sheet(s: &mut Session, p: &Json) -> Result<Json> {
    if s.doc()?.wb.protected_structure {
        return Err(EngineError::Other(super::PROTECTED_STRUCTURE.into()));
    }
    let name = match str_param(p, "name") {
        Some(n) => n.to_string(),
        None => s.doc()?.wb.next_sheet_name(),
    };
    s.doc()?.wb.check_sheet_name(&name, None).map_err(EngineError::Other)?;
    let d = s.doc_mut()?;
    let before = p.get("before").and_then(Json::as_u64).map(|v| v as usize);
    // The sheet that was in view remembers its selection for when it shows again.
    let shown = d.wb.active_sheet;
    if d.sheet_selections.len() < d.wb.sheets.len() {
        d.sheet_selections.resize(d.wb.sheets.len(), crate::Selection::default());
    }
    if let Some(slot) = d.sheet_selections.get_mut(shown) {
        *slot = d.selection.clone();
    }
    let idx = edit_doc(d, |cx| {
        // A new sheet goes before the active sheet; the "+" button appends after it.
        let at = before.unwrap_or(cx.wb.active_sheet + 1).min(cx.wb.sheets.len());
        cx.wb.sheets.insert(at, Arc::new(Sheet::new(name.clone())));
        // Names scoped to later sheets shift.
        for n in cx.wb.names.iter_mut() {
            if let Some(sc) = n.scope.as_mut()
                && *sc >= at
            {
                *sc += 1;
            }
        }
        cx.wb.active_sheet = at;
        *cx.sel = crate::Selection::default();
        cx.structural = true;
        Ok(at)
    })?;
    d.sheet_selections.insert(idx.min(d.sheet_selections.len()), crate::Selection::default());
    let id = d.wb.sheet(idx).map(|sheet| sheet.sheet_id);
    Ok(json!({"id": id, "index": idx, "name": name}))
}

fn edit_doc<R>(d: &mut crate::DocState, f: impl FnOnce(&mut Ctx) -> Result<R>) -> Result<R> {
    super::commit(d, f)
}

/// Sheet protection for inserting or deleting rows/columns: the protection must allow it, and
/// deleted lines must not hold locked cells.
fn check_lines_protection(s: &Session, p: &Json, axis: Axis, at: u32, count: u32, insert: bool) -> Result<()> {
    let sheet = target_sheet(s, p)?;
    let wb = &s.doc()?.wb;
    let Some(sh) = wb.sheet(sheet) else { return Ok(()) };
    let Some(pr) = &sh.protection else { return Ok(()) };
    let allowed = match (axis, insert) {
        (Axis::Rows, true) => pr.insert_rows,
        (Axis::Rows, false) => pr.delete_rows,
        (Axis::Cols, true) => pr.insert_columns,
        (Axis::Cols, false) => pr.delete_columns,
    };
    let locked = |st: kition_sheet_model::StyleId| wb.styles.get(st).protection.locked;
    let refuse = || EngineError::Other(PROTECTED.into());
    if !allowed {
        return Err(refuse());
    }
    if insert {
        return Ok(());
    }
    let end = at.saturating_add(count - 1).min(if axis == Axis::Rows { MAX_ROWS - 1 } else { MAX_COLS - 1 });
    let infos = if axis == Axis::Rows { &sh.rows } else { &sh.cols };
    if (at..=end).any(|i| locked(infos.get(&i).and_then(|x| x.style).unwrap_or_default())) {
        return Err(refuse());
    }
    let block = if axis == Axis::Rows { RangeRef::rows(at, end) } else { RangeRef::cols(at, end) };
    if sh.cells.iter_range(block).any(|(_, cell)| locked(cell.style)) {
        return Err(refuse());
    }
    Ok(())
}

fn delete_sheet(s: &mut Session, p: &Json) -> Result<Json> {
    let i = target_sheet(s, p)?;
    let d = s.doc()?;
    if d.wb.protected_structure {
        return Err(EngineError::Other(super::PROTECTED_STRUCTURE.into()));
    }
    // The last visible sheet stays; a hidden sheet can go as long as a visible one is left.
    let visible = |sh: &Arc<Sheet>| sh.visibility == Visibility::Visible;
    if d.wb.sheets.get(i).is_some_and(visible) && d.wb.sheets.iter().filter(|sh| visible(sh)).count() <= 1 {
        return Err(EngineError::Other("A workbook must contain at least one visible worksheet.".into()));
    }
    let name = d.wb.sheet(i).map(|s| s.name.clone()).unwrap_or_default();
    let order: Vec<String> = d.wb.sheets.iter().map(|s| s.name.clone()).collect();
    let was_active = d.wb.active_sheet == i;
    let d = s.doc_mut()?;
    edit_doc(d, |cx| {
        cx.moves_only = true;
        super::insert::lose_threads(&mut cx.wb, i, &[RangeRef::new(CellRef::new(0, 0), CellRef::new(MAX_ROWS - 1, MAX_COLS - 1))]);
        cx.wb.sheets.remove(i);
        for si in 0..cx.wb.sheets.len() {
            let keys: Vec<(CellRef, Arc<kition_sheet_model::Formula>)> =
                cx.wb.sheets.get(si).map(|s| s.cells.iter().filter_map(|(c, x)| x.formula.clone().map(|f| (c, f))).collect()).unwrap_or_default();
            let Some(sh) = cx.wb.sheet_mut(si) else { continue };
            for (c, f) in keys {
                if let Some(e) = f.expr() {
                    let ne = kition_sheet_formula::adjust::delete_sheet(e.clone(), &name, &order);
                    if ne != e
                        && let Some(cell) = sh.cells.get_mut(c)
                    {
                        cell.formula = Some(rewritten(&f, ne));
                    }
                }
            }
        }
        // Charts, conditional formats, validations, sparklines, pivot tables and tables' calculated
        // columns that refer to the sheet turn #REF! like the cells' formulas.
        for si in 0..cx.wb.sheets.len() {
            if let Some(sh) = cx.wb.sheet_mut(si) {
                adjust_feature_formulas(sh, |e| kition_sheet_formula::adjust::delete_sheet(e, &name, &order));
                kition_sheet_xlsx::follow_cells(&mut sh.kept, false, &name, &kition_sheet_xlsx::SheetChange::Deleted);
            }
        }
        cx.wb.names.retain(|n| n.scope != Some(i));
        for n in cx.wb.names.iter_mut() {
            if let Some(sc) = n.scope.as_mut()
                && *sc > i
            {
                *sc -= 1;
            }
            // Names referring to the sheet become #REF!.
            if let Ok(e) = kition_sheet_formula::parse(&n.formula) {
                let ne = kition_sheet_formula::adjust::delete_sheet(e.clone(), &name, &order);
                if ne != e {
                    n.formula = kition_sheet_formula::print(&ne);
                }
            }
        }
        if cx.wb.active_sheet > i {
            cx.wb.active_sheet -= 1;
        } else if was_active {
            // The deleted sheet was in view: the next visible sheet on its right shows, else the
            // nearest on its left.
            let shows = |j: &usize| cx.wb.sheet(*j).is_some_and(|sh| sh.visibility == Visibility::Visible);
            let next = (i..cx.wb.sheets.len()).find(shows).or_else(|| (0..i).rev().find(shows)).unwrap_or(0);
            cx.wb.active_sheet = next;
        }
        cx.structural = true;
        Ok(())
    })?;
    if i < d.sheet_selections.len() {
        d.sheet_selections.remove(i);
    }
    if was_active {
        // The sheet now in view comes back with the selection it remembers.
        d.selection = d.sheet_selections.get(d.wb.active_sheet).cloned().unwrap_or_default();
    }
    ok()
}

fn rename_sheet(s: &mut Session, p: &Json) -> Result<Json> {
    let i = target_sheet(s, p)?;
    let Some(name) = str_param(p, "name").map(|n| n.trim().to_string()) else { return Err(bad("sheet.rename", "missing `name`")) };
    s.doc()?.wb.check_sheet_name(&name, Some(i)).map_err(EngineError::Other)?;
    if s.doc()?.wb.sheet(i).is_some_and(|sh| sh.name == name) {
        return ok();
    }
    edit(s, |cx| {
        cx.moves_only = true;
        let old = cx.wb.sheet(i).map(|s| s.name.clone()).unwrap_or_default();
        cx.sheet_mut(i)?.name = name.clone();
        for si in 0..cx.wb.sheets.len() {
            let keys: Vec<(CellRef, Arc<kition_sheet_model::Formula>)> =
                cx.wb.sheets.get(si).map(|s| s.cells.iter().filter_map(|(c, x)| x.formula.clone().map(|f| (c, f))).collect()).unwrap_or_default();
            let Some(sh) = cx.wb.sheet_mut(si) else { continue };
            for (c, f) in keys {
                if let Some(e) = f.expr() {
                    let ne = kition_sheet_formula::adjust::rename_sheet(e, &old, &name);
                    let text = kition_sheet_formula::print(&ne);
                    if text != f.text
                        && let Some(cell) = sh.cells.get_mut(c)
                    {
                        cell.formula = Some(rewritten(&f, ne));
                    }
                }
            }
            rename_sheet_features(sh, &old, &name);
        }
        for n in cx.wb.names.iter_mut() {
            if let Some(text) = renamed_refs(&n.formula, &old, &name) {
                n.formula = text;
            }
        }
        cx.structural = true;
        Ok(Json::Null)
    })
}

/// `text` (a formula, with or without its `=`, or a reference) with its references to sheet `old`
/// naming `new`; `None` when it refers to no such sheet or is no formula, so text that does not
/// change keeps its own spelling.
fn renamed_refs(text: &str, old: &str, new: &str) -> Option<String> {
    mapped_refs(text, |e| kition_sheet_formula::adjust::rename_sheet(e, old, new))
}

/// `text` (a formula, with or without its `=`, or a reference) mapped by `f`; `None` when it is
/// no formula or `f` leaves it as it was, so text that does not change keeps its own spelling.
fn mapped_refs(text: &str, f: impl Fn(kition_sheet_formula::Expr) -> kition_sheet_formula::Expr) -> Option<String> {
    let (eq, body) = match text.strip_prefix('=') {
        Some(body) => ("=", body),
        None => ("", text),
    };
    let e = kition_sheet_formula::parse(body).ok()?;
    let ne = f(e.clone());
    (ne != e).then(|| format!("{eq}{}", kition_sheet_formula::print(&ne)))
}

/// Maps the references of the formula `text` with `f`, as [`mapped_refs`] does.
pub(crate) fn map_formula_text(text: &mut String, f: impl Fn(kition_sheet_formula::Expr) -> kition_sheet_formula::Expr) {
    if let Some(mapped) = mapped_refs(text, f) {
        *text = mapped;
    }
}

/// Every formula a sheet keeps beside its cells: chart series, conditional format (its limits too) and
/// validation formulas, sparkline and pivot table sources, its tables' calculated columns and totals
/// formulas, and the cells its form controls are linked to.
pub fn for_each_feature_formula(sh: &mut Sheet, mut f: impl FnMut(&mut String)) {
    for ch in sh.charts.iter_mut() {
        for t in ch.series_refs_mut() {
            f(t);
        }
    }
    for cf in sh.cond_formats.iter_mut() {
        let mut limit = |limit: &mut CfValueKind| {
            if let CfValueKind::Formula(formula) = limit {
                f(formula);
            }
        };
        match &mut cf.rule {
            CfRule::CellIs { a, b, .. } => {
                f(a);
                if let Some(b) = b.as_mut() {
                    f(b);
                }
            }
            CfRule::Expression { formula, .. } => f(formula),
            CfRule::ColorScale { stops } => stops.iter_mut().for_each(|(value, _)| limit(value)),
            CfRule::DataBar { min, max, .. } => [min, max].into_iter().for_each(limit),
            CfRule::IconSet { thresholds, .. } => thresholds.iter_mut().for_each(limit),
            _ => {}
        }
    }
    for dv in sh.validations.iter_mut() {
        f(&mut dv.f1);
        if let Some(f2) = dv.f2.as_mut() {
            f(f2);
        }
    }
    for sp in sh.sparklines.iter_mut() {
        f(&mut sp.source);
    }
    for pt in sh.pivots.iter_mut() {
        f(&mut pt.source);
    }
    for control in sh.form_controls.iter_mut() {
        kition_sheet_xlsx::map_control_formulas(control, &mut f);
    }
    for t in sh.tables.iter_mut() {
        for c in t.columns.iter_mut() {
            if let Some(x) = c.formula.as_mut() {
                f(x);
            }
            // A totals label is a formula only when it starts with `=`.
            if let Some(x) = c.totals_label.as_mut().filter(|x| x.starts_with('=')) {
                f(x);
            }
        }
    }
}

/// Maps the references of every formula a sheet keeps beside its cells (see
/// [`for_each_feature_formula`]) with `map`.
pub(crate) fn adjust_feature_formulas(sh: &mut Sheet, map: impl Fn(kition_sheet_formula::Expr) -> kition_sheet_formula::Expr) {
    for_each_feature_formula(sh, |t| map_formula_text(t, &map));
}

/// What else on a sheet names sheets in formulas or references, after sheet `old` became `new`:
/// the formulas beside its cells, links to places in the workbook, and what it keeps of its file.
fn rename_sheet_features(sh: &mut Sheet, old: &str, new: &str) {
    adjust_feature_formulas(sh, |e| kition_sheet_formula::adjust::rename_sheet(e, old, new));
    adjust_links(sh, |e| kition_sheet_formula::adjust::rename_sheet(e, old, new));
    kition_sheet_xlsx::follow_cells(&mut sh.kept, false, old, &kition_sheet_xlsx::SheetChange::Renamed(new));
}

/// Where each sheet goes when the sheet at `from` moves to `to` (the others close up behind it
/// and open before it).
fn moved_index(x: usize, from: usize, to: usize) -> usize {
    match x {
        x if x == from => to,
        x if from < x && x <= to => x - 1,
        x if to <= x && x < from => x + 1,
        x => x,
    }
}

/// `f` with the expression `e` (its text printed from it), still an array formula if it was one.
fn rewritten(f: &kition_sheet_model::Formula, e: kition_sheet_formula::Expr) -> Arc<kition_sheet_model::Formula> {
    Arc::new(kition_sheet_model::Formula { array: f.array, ..kition_sheet_model::Formula::from_expr(e) })
}

/// The name given to a copy of sheet `base`: `base(2)`, or the next number free. A copy of a copy
/// counts on from the original's name (`Sheet1(2)` → `Sheet1(3)`, and `Sheet1 (2)` the same way),
/// and a long name is cut so the copy's keeps to 31 characters.
fn copy_name(wb: &kition_sheet_model::Workbook, base: &str) -> Result<String> {
    let stem = match base.strip_suffix(')').and_then(|b| b.rsplit_once('(')) {
        Some((head, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && !head.trim_end().is_empty() => head.trim_end(),
        _ => base,
    };
    for k in 2..100_000u32 {
        let tail = format!("({k})");
        let head: String = stem.chars().take(31usize.saturating_sub(tail.len())).collect();
        let name = format!("{}{tail}", head.trim_end());
        if wb.sheet_index(&name).is_none() {
            return Ok(name);
        }
    }
    Err(EngineError::Other("Too many copies of this sheet.".into()))
}

/// A name for the copy of table `name`: its name without the number it ends in, numbered from 2
/// (`Table1` → `Table2`, `Sales` → `Sales2`), free among the workbook's tables and names and `taken`.
fn table_copy_name(wb: &kition_sheet_model::Workbook, name: &str, taken: &[String]) -> String {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let stem = if stem.is_empty() { name } else { stem };
    let free = |n: &str| {
        wb.table(n).is_none() && !wb.names.iter().any(|d| d.name.eq_ignore_ascii_case(n)) && !taken.iter().any(|t| t.eq_ignore_ascii_case(n))
    };
    // `AB2` is a cell: the copy of `AB` is `AB_2`.
    let numbered = |k: u32| Some(format!("{stem}{k}")).filter(|name| is_table_name(name)).unwrap_or_else(|| format!("{stem}_{k}"));
    (2..100_000u32).map(numbered).find(|n| free(n)).unwrap_or_else(|| format!("{name}_{}", taken.len() + 2))
}

/// Whether a table may be called `name`: not as a cell is, nor with a space or a digit first.
pub(super) fn is_table_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(' ') && !name.starts_with(|c: char| c.is_ascii_digit()) && CellRef::parse(name).is_none()
}

/// The names that formulas of `src` (its cells', what it keeps beside them, the workbook's names)
/// give to values of their own: a copy of one of its tables called so would be taken for the value.
fn names_given(wb: &kition_sheet_model::Workbook, src: &Sheet) -> Vec<String> {
    let given = std::cell::RefCell::new(Vec::new());
    let note = |e: kition_sheet_formula::Expr| {
        given.borrow_mut().extend(kition_sheet_formula::given::own(&e));
        e
    };
    for (_, cell) in src.cells.iter() {
        if let Some(e) = cell.formula.as_ref().and_then(|f| f.expr_arc()) {
            given.borrow_mut().extend(kition_sheet_formula::given::own(&e));
        }
    }
    for_each_feature_formula(&mut src.clone(), |text| map_formula_text(text, note));
    for defined in &wb.names {
        mapped_refs(&defined.formula, note);
    }
    given.into_inner()
}

/// The tables of `src`, a sheet of `wb`, and what its copy `copy` calls them.
fn copied_tables(wb: &kition_sheet_model::Workbook, src: &Sheet, copy: &Sheet) -> Vec<CopiedTable> {
    let named = |name: &str| wb.sheet_index(&src.name).is_some_and(|at| wb.name(name, at).is_some());
    let one = |(table, copied): (&kition_sheet_model::Table, &kition_sheet_model::Table)| CopiedTable {
        name: table.name.clone(),
        copy: copied.name.clone(),
        hidden: named(&table.name),
    };
    src.tables.iter().zip(&copy.tables).map(one).collect()
}

/// A copy of `src` named `name`: what refers to the sheet itself (its
/// formulas, conditional formats, validations, charts, sparklines, links) refers to the copy, and
/// references to other sheets stay; its tables get names of their own, which all of these follow,
/// and its tables, pivot tables, charts, pictures and shapes ids of their own.
fn sheet_copy(wb: &kition_sheet_model::Workbook, src: &Sheet, name: &str) -> Result<Sheet> {
    let mut sh = src.clone();
    let base = src.name.clone();
    sh.name = name.to_string();
    // A copy is a sheet of its own: the workbook numbers it (`Workbook::number_sheets`), and it
    // has no object ids yet, as a new sheet has none: its source's (the sheet's, its rows',
    // columns' and cells') stay its source's, or a saved file would name them twice.
    sh.sheet_id = 0;
    sh.identities = Default::default();
    let mut next = wb.next_object_id();
    let mut id = || -> Result<u32> {
        let this = next.ok_or_else(object_id_exhausted)?;
        next = this.checked_add(1);
        Ok(this)
    };
    let mut taken = if sh.tables.is_empty() { Vec::new() } else { names_given(wb, src) };
    for t in sh.tables.iter_mut() {
        t.id = id()?;
        t.name = table_copy_name(wb, &t.name, &taken);
        taken.push(t.name.clone());
    }
    let tables = copied_tables(wb, src, &sh);
    let refs = |e| kition_sheet_formula::adjust::copy_sheet_refs(e, &base, name, &tables);
    for c in sh.charts.iter_mut() {
        c.id = id()?;
    }
    // Its notes and threads are copies, with ids of their own.
    sh.comments = sh.comments.iter().map(|(at, c)| (*at, c.copied())).collect();
    for im in sh.images.iter_mut() {
        im.id = id()?;
    }
    for d in sh.diagrams.iter_mut() {
        d.id = id()?;
    }
    // A group's key is shared by its members: each key gets one new key.
    let mut keys = std::collections::HashMap::new();
    let mut shape_ids = std::collections::HashMap::new();
    for shape in sh.shapes.iter_mut() {
        let copied = id()?;
        shape_ids.insert(shape.id, copied);
        shape.id = copied;
        for key in shape.groups.iter_mut() {
            let copied = match keys.get(key) {
                Some(copied) => *copied,
                None => {
                    let copied = id()?;
                    keys.insert(*key, copied);
                    copied
                }
            };
            *key = copied;
        }
    }
    for shape in sh.shapes.iter_mut() {
        if let Some(connection) = &mut shape.connection {
            for endpoint in [&mut connection.start, &mut connection.end].into_iter().flatten() {
                if let Some(copied) = shape_ids.get(&endpoint.id) {
                    endpoint.id = *copied;
                }
            }
        }
    }
    // The ids of drawings are counted without the pivot tables'.
    for (table, more) in sh.pivots.iter_mut().zip(0u32..) {
        let first = super::pivot::next_pivot_id(wb)?.checked_add(more).ok_or_else(object_id_exhausted)?;
        table.id = first.max(id()?);
    }
    let formulas: Vec<(CellRef, Arc<kition_sheet_model::Formula>)> = sh.cells.iter().filter_map(|(c, x)| x.formula.clone().map(|f| (c, f))).collect();
    for (c, f) in formulas {
        let Some(e) = f.expr() else { continue };
        let ne = refs(e.clone());
        if ne != e
            && let Some(cell) = sh.cells.get_mut(c)
        {
            cell.formula = Some(rewritten(&f, ne));
        }
    }
    adjust_feature_formulas(&mut sh, refs);
    adjust_links(&mut sh, refs);
    kition_sheet_xlsx::follow_cells(&mut sh.kept, false, &base, &kition_sheet_xlsx::SheetChange::Renamed(name));
    Ok(sh)
}

/// Moves a sheet to position `to` (counted after it leaves its place), or copies it there. The
/// active sheet stays the one it was (a moved sheet is not activated: dragging another sheet's tab
/// leaves the sheet in view), and each sheet's remembered selection goes with its sheet. A copy
/// (named `Sheet1(2)`) becomes the active sheet, at A1.
fn move_sheet(s: &mut Session, p: &Json) -> Result<Json> {
    let i = target_sheet(s, p)?;
    let copy = bool_param(p, "copy").unwrap_or(false);
    let to = p.get("to").and_then(Json::as_u64).map(|v| v as usize).ok_or_else(|| bad("sheet.move", "missing `to`"))?;
    let n = s.doc()?.wb.sheets.len();
    if s.doc()?.wb.protected_structure {
        return Err(EngineError::Other(super::PROTECTED_STRUCTURE.into()));
    }
    if !copy && to.min(n.saturating_sub(1)) == i {
        return Ok(json!({"index": i}));
    }
    let active_before = s.doc()?.wb.active_sheet;
    let mut copied = None;
    let at = edit(s, |cx| {
        cx.moves_only = true;
        let Some(src) = cx.wb.sheets.get(i).cloned() else { return Err(bad("sheet.move", "no such sheet")) };
        if copy {
            let base = src.name.clone();
            let name = copy_name(&cx.wb, &base)?;
            let sh = sheet_copy(&cx.wb, &src, &name)?;
            copied = Some(name.clone());
            let at = to.min(n);
            // The copy gets its own copies of the sheet's names, referring to the copy and its tables.
            let tables = copied_tables(&cx.wb, &src, &sh);
            let refs = |e| kition_sheet_formula::adjust::copy_sheet_refs(e, &base, &name, &tables);
            let copies: Vec<kition_sheet_model::DefinedName> = cx
                .wb
                .names
                .iter()
                .filter(|nm| nm.scope == Some(i))
                .map(|nm| {
                    let formula = mapped_refs(&nm.formula, refs).unwrap_or_else(|| nm.formula.clone());
                    kition_sheet_model::DefinedName { scope: Some(at), formula, ..nm.clone() }
                })
                .collect();
            for nm in cx.wb.names.iter_mut() {
                if let Some(sc) = nm.scope.as_mut()
                    && *sc >= at
                {
                    *sc += 1;
                }
            }
            cx.wb.names.extend(copies);
            cx.wb.sheets.insert(at, Arc::new(sh));
            cx.wb.active_sheet = at;
            cx.structural = true;
            Ok(at)
        } else {
            let sh = cx.wb.sheets.remove(i);
            let at = to.min(n - 1);
            cx.wb.sheets.insert(at, sh);
            cx.wb.active_sheet = moved_index(cx.wb.active_sheet, i, at);
            // Sheet-level names follow their sheet.
            for nm in cx.wb.names.iter_mut() {
                if let Some(sc) = nm.scope.as_mut() {
                    *sc = moved_index(*sc, i, at);
                }
            }
            cx.structural = true;
            Ok(at)
        }
    })?;
    let d = s.doc_mut()?;
    if d.sheet_selections.len() < n {
        d.sheet_selections.resize(n, crate::Selection::default());
    }
    if copy {
        // The copy opens at A1, as a new sheet does; the sheet that was active remembers its own.
        if let Some(slot) = d.sheet_selections.get_mut(active_before) {
            *slot = d.selection.clone();
        }
        d.sheet_selections.insert(at.min(d.sheet_selections.len()), crate::Selection::default());
        d.selection = crate::Selection::default();
    } else if i < d.sheet_selections.len() {
        let memory = d.sheet_selections.remove(i);
        d.sheet_selections.insert(at.min(d.sheet_selections.len()), memory);
    }
    Ok(match copied {
        Some(name) => json!({"id": d.wb.sheet(at).map(|sheet| sheet.sheet_id), "index": at, "name": name}),
        None => json!({"index": at}),
    })
}

fn tab_color(s: &mut Session, p: &Json) -> Result<Json> {
    let i = target_sheet(s, p)?;
    // No colour (absent, null or {"auto": true}) clears it; one that does not read is refused.
    let c = match p.get("color") {
        None | Some(Json::Null) => None,
        Some(v) => Some(super::format::cell_colour("sheet.tabColor", "color", v)?),
    };
    edit(s, |cx| {
        cx.sheet_mut(i)?.tab_color = c.filter(|c| *c != kition_sheet_model::Color::Auto);
        Ok(Json::Null)
    })
}

/// Hides a sheet. Hiding the active sheet activates the next visible sheet on its right, else
/// the nearest on its left.
fn hide_sheet(s: &mut Session, p: &Json) -> Result<Json> {
    let i = target_sheet(s, p)?;
    if s.doc()?.wb.sheets.iter().filter(|s| s.visibility == Visibility::Visible).count() <= 1 {
        return Err(EngineError::Other("A workbook must contain at least one visible worksheet.".into()));
    }
    let before = s.doc()?.wb.active_sheet;
    edit(s, |cx| {
        cx.sheet_mut(i)?.visibility = Visibility::Hidden;
        if cx.wb.active_sheet == i {
            let visible = |j: &usize| cx.wb.sheet(*j).is_some_and(|s| s.visibility == Visibility::Visible);
            let next = (i + 1..cx.wb.sheets.len()).find(visible).or_else(|| (0..i).rev().find(visible)).unwrap_or(0);
            cx.wb.active_sheet = next;
        }
        Ok(Json::Null)
    })?;
    follow_active_sheet(s.doc_mut()?, before);
    ok()
}

fn unhide_sheet(s: &mut Session, p: &Json) -> Result<Json> {
    if p.get("sheet").is_none() {
        let hidden: Vec<String> = s.doc()?.wb.sheets.iter().filter(|s| s.visibility != Visibility::Visible).map(|s| s.name.clone()).collect();
        if hidden.is_empty() {
            return Err(EngineError::Other("No sheets are hidden.".into()));
        }
        s.ui_requests.push(crate::UiRequest::Dialog("unhideSheet".into(), json!({"sheets": hidden})));
        return ok();
    }
    let i = target_sheet(s, p)?;
    // The sheet shows; the sheet list's Unhide (`activate: false`) leaves the sheet in view.
    let activate = bool_param(p, "activate").unwrap_or(true);
    let before = s.doc()?.wb.active_sheet;
    edit(s, |cx| {
        cx.sheet_mut(i)?.visibility = Visibility::Visible;
        if activate {
            cx.wb.active_sheet = i;
        }
        Ok(Json::Null)
    })?;
    follow_active_sheet(s.doc_mut()?, before);
    ok()
}

/// After an edit changed the active sheet from `before`: `before` remembers the selection, and the
/// selection becomes the one the newly active sheet remembers.
fn follow_active_sheet(d: &mut crate::DocState, before: usize) {
    let after = d.wb.active_sheet;
    if after == before {
        return;
    }
    if d.sheet_selections.len() < d.wb.sheets.len() {
        d.sheet_selections.resize(d.wb.sheets.len(), crate::Selection::default());
    }
    if let Some(slot) = d.sheet_selections.get_mut(before) {
        *slot = d.selection.clone();
    }
    d.selection = d.sheet_selections.get(after).cloned().unwrap_or_default();
}

fn activate(s: &mut Session, p: &Json) -> Result<Json> {
    let i = target_sheet(s, p)?;
    let d = s.doc_mut()?;
    d.wb_switch_sheet(i);
    Ok(json!({"sheet": i, "name": d.wb.active().map(|s| s.name.clone())}))
}

fn step_sheet(s: &mut Session, dir: i64) -> Result<Json> {
    let d = s.doc()?;
    let n = d.wb.sheets.len() as i64;
    let mut i = d.wb.active_sheet as i64;
    for _ in 0..n {
        i = (i + dir).clamp(0, n - 1);
        if d.wb.sheet(i as usize).is_some_and(|s| s.visibility == Visibility::Visible) {
            break;
        }
    }
    s.doc_mut()?.wb_switch_sheet(i as usize);
    ok()
}

/// Shifts what Insert/Delete Cells moves along with the cells: merged areas, conditional
/// format, validation, table, filter and print-area ranges, notes, links, sparklines and pivots.
pub(crate) fn shift_cell_features(sh: &mut Sheet, e: &Edit) -> Result<()> {
    if let Some(part) = sh.merges.iter().find(|m| splits(e, m)) {
        return Err(EngineError::Other(format!(
            "Only a part of the merged cells {} would move. Unmerge them first, or insert or delete whole rows or columns.",
            part.a1()
        )));
    }
    if let Some(part) = sh.tables.iter().find(|t| t.header_row && splits_header(e, &t.range)) {
        return Err(EngineError::Other(format!(
            "Only a part of the header of the table {} would move. Insert or delete whole rows or columns instead.",
            part.name
        )));
    }
    if let Edit::InsertCells { .. } | Edit::DeleteCells { .. } = e {
        // Among the rows of a table only what is in them moves, and nothing may come in there that no table holds.
        let moved = |r: &RangeRef| map_range(*r, e).filter(|to| to != r);
        for (i, t) in sh.tables.iter().enumerate() {
            let Some(stays) = map_range(t.range, e) else { continue };
            let meets = |r: &RangeRef| moved(r).is_some_and(|to| to.intersects(&stays) && !r.intersects(&t.range));
            if let Some(m) = sh.merges.iter().find(|m| meets(m)) {
                return Err(EngineError::Other(format!(
                    "The merged cells {} would move into the table {}. Unmerge them first, or insert or delete whole rows or columns.",
                    m.a1(),
                    t.name
                )));
            }
            if let Some((_, other)) = sh.tables.iter().enumerate().find(|(k, other)| *k != i && meets(&other.range)) {
                return Err(EngineError::Other(format!(
                    "The table {} would move into the table {}. Insert or delete whole rows or columns instead.",
                    other.name, t.name
                )));
            }
        }
    }
    shift_pivots(sh, e)?;
    let map_cell = |c: CellRef| map_range(RangeRef::cell(c), e).map(|r| r.start);
    sh.merges = sh.merges.iter().filter_map(|m| map_range(*m, e)).filter(|m| !m.is_single()).collect();
    let name = sh.name.clone();
    let change = Change { host: &name, target: &name, edit: e };
    take_through(&mut sh.cond_formats, &change);
    take_through(&mut sh.validations, &change);
    for t in sh.tables.iter_mut() {
        let now = map_range(t.range, e).unwrap_or_default();
        if let Some(change) = columns_changed(e, &t.range) {
            follow_columns(&mut t.criteria, (t.range, now), change);
            change_columns(t, change.0, change.1, change.2);
        }
        t.range = now;
    }
    sh.tables.retain(|t| t.range != RangeRef::default() && !t.columns.is_empty());
    if let Some(af) = sh.autofilter.as_mut() {
        match map_range(af.range, e) {
            Some(r) => {
                if let Some(change) = columns_changed(e, &af.range) {
                    follow_columns(&mut af.criteria, (af.range, r), change);
                }
                af.range = r;
            }
            None => sh.autofilter = None,
        }
    }
    sh.cell_pictures =
        std::mem::take(&mut sh.cell_pictures).into_iter().filter_map(|(c, v)| map_cell(c).filter(CellRef::is_valid).map(|c| (c, v))).collect();
    sh.comments = std::mem::take(&mut sh.comments)
        .into_iter()
        .filter_map(|(c, mut v)| {
            let c = map_cell(c)?;
            v.range = v.range.and_then(|r| map_range(r, e)).filter(|r| r.contains(c) && !r.is_single());
            Some((c, v))
        })
        .collect();
    sh.hyperlinks = std::mem::take(&mut sh.hyperlinks).into_iter().filter_map(|(c, v)| map_cell(c).map(|c| (c, v))).collect();
    for sp in sh.sparklines.iter_mut() {
        if let Some(c) = map_cell(sp.cell) {
            sp.cell = c;
        }
    }
    let areas: Vec<RangeRef> = sh.print.print_areas().into_iter().filter_map(|area| map_range(area, e)).collect();
    sh.print.set_print_areas(areas);
    Ok(())
}
