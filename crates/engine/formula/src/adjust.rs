//! Reference adjustment: copying formulas, inserting/deleting rows and columns, moving cells,
//! renaming and deleting sheets.

use kition_sheet_core::{CellError, CellRef, MAX_COLS, MAX_ROWS, RangeRef};

use crate::ast::*;

/// Copy/fill: relative parts move by `(dr, dc)`. References pushed off the sheet become `#REF!`.
pub fn shift_relative(e: Expr, dr: i64, dc: i64) -> Expr {
    e.map(&mut |x| match x {
        Expr::Ref(r) => match shift_ref(&r, dr, dc) {
            Some(r) => Expr::Ref(r),
            None => Expr::Error(CellError::Ref),
        },
        other => other,
    })
}

fn shift_anchor(a: &Anchor, dr: i64, dc: i64) -> Option<Anchor> {
    let row = if a.row_abs { a.row as i64 } else { a.row as i64 + dr };
    let col = if a.col_abs { a.col as i64 } else { a.col as i64 + dc };
    let (row, col) = clamp_anchor(row, col)?;
    Some(Anchor { row, col, ..*a })
}

fn shift_line(v: u32, abs: bool, d: i64, max: u32) -> Option<u32> {
    if abs {
        return Some(v);
    }
    let n = v as i64 + d;
    if (0..max as i64).contains(&n) { Some(n as u32) } else { None }
}

fn shift_ref(r: &Reference, dr: i64, dc: i64) -> Option<Reference> {
    let kind = match &r.kind {
        RefKind::Cell(a) => RefKind::Cell(shift_anchor(a, dr, dc)?),
        RefKind::Range(a, b) => {
            let (a, b) = (shift_anchor(a, dr, dc)?, shift_anchor(b, dr, dc)?);
            let ((r0, r0_abs), (r1, r1_abs)) = in_order((a.row, a.row_abs), (b.row, b.row_abs));
            let ((c0, c0_abs), (c1, c1_abs)) = in_order((a.col, a.col_abs), (b.col, b.col_abs));
            RefKind::Range(
                Anchor { row: r0, row_abs: r0_abs, col: c0, col_abs: c0_abs },
                Anchor { row: r1, row_abs: r1_abs, col: c1, col_abs: c1_abs },
            )
        }
        RefKind::Rows(r0, a0, r1, a1) => {
            let ((r0, a0), (r1, a1)) = in_order((shift_line(*r0, *a0, dr, MAX_ROWS)?, *a0), (shift_line(*r1, *a1, dr, MAX_ROWS)?, *a1));
            RefKind::Rows(r0, a0, r1, a1)
        }
        RefKind::Cols(c0, a0, c1, a1) => {
            let ((c0, a0), (c1, a1)) = in_order((shift_line(*c0, *a0, dc, MAX_COLS)?, *a0), (shift_line(*c1, *a1, dc, MAX_COLS)?, *a1));
            RefKind::Cols(c0, a0, c1, a1)
        }
    };
    Some(Reference { sheet: r.sheet.clone(), kind })
}

/// The first line of a range and the last, each with its `$`: one that is fixed and one that is not may
/// pass each other (`A$2:A2` copied to the row above is `A1:A$2`).
fn in_order(a: (u32, bool), b: (u32, bool)) -> ((u32, bool), (u32, bool)) {
    if a.0 > b.0 { (b, a) } else { (a, b) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Rows,
    Cols,
}

/// A structural edit on one sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Insert `count` rows/cols before index `at`.
    Insert { axis: Axis, at: u32, count: u32 },
    /// Delete `count` rows/cols starting at `at`.
    Delete { axis: Axis, at: u32, count: u32 },
    /// Cut-paste of a block: references into `from` now point into the block at `to` (top-left).
    Move { from: RangeRef, to_row: u32, to_col: u32 },
    /// Insert Cells shifting down (`Rows`) or right (`Cols`): the cells of `range` and those
    /// below (right of) it move by its height (width), within its columns (rows) only.
    InsertCells { axis: Axis, range: RangeRef },
    /// Delete Cells shifting up (`Rows`) or left (`Cols`): `range` goes and the cells below
    /// (right of) it move back by its height (width), within its columns (rows) only.
    DeleteCells { axis: Axis, range: RangeRef },
    /// Cut-paste to another sheet; fully contained references follow the destination sheet too.
    MoveToSheet { from: RangeRef, to_sheet: String, to_row: u32, to_col: u32 },
}

/// What became of a sheet since a formula was written.
#[derive(Clone, Copy, Debug)]
pub struct Became<'a> {
    /// Its name then.
    pub was: &'a str,
    /// Its name now; `None` where it is gone.
    pub now: Option<&'a str>,
    /// What went into its rows and columns and out of them, one after the other; `None` where that is
    /// not known.
    pub edits: Option<&'a [Edit]>,
}

impl Became<'_> {
    /// Whether it is as it was, as far as is known.
    pub fn same(&self) -> bool {
        self.now == Some(self.was) && self.edits.is_none_or(<[Edit]>::is_empty)
    }
}

/// The formula `e` of the sheet that was called `host`, as it is written now to read the same cells.
/// `book`: what became of the sheets, in the order they had.
pub fn follow(e: Expr, host: &str, book: &[Became<'_>]) -> Expr {
    let mut order: Vec<String> = book.iter().map(|sheet| sheet.was.to_owned()).collect();
    let mut now = e;
    for sheet in book {
        now = sheet.edits.unwrap_or_default().iter().fold(now, |now, edit| adjust(now, host, sheet.was, edit));
        if sheet.now.is_none() {
            now = delete_sheet(now, sheet.was, &order);
            order.retain(|one| one != sheet.was);
        }
    }
    // Two sheets may have each the name that was the other's: all leave their old ones first.
    let renamed = book.iter().filter_map(|sheet| Some((sheet.was, sheet.now.filter(|now| *now != sheet.was)?)));
    let renamed: Vec<(&str, &str, String)> = renamed.enumerate().map(|(n, (was, is))| (was, is, format!("\u{1}{n}"))).collect();
    now = renamed.iter().fold(now, |now, (was, _, aside)| rename_sheet(now, was, aside));
    renamed.iter().fold(now, |now, (_, is, aside)| rename_sheet(now, aside, is))
}

/// Adjusts a formula living on sheet `host` after `edit` on sheet `target`.
pub fn adjust(e: Expr, host: &str, target: &str, edit: &Edit) -> Expr {
    e.map(&mut |x| match x {
        Expr::Ref(r) => {
            let on_target = match &r.sheet {
                SheetSel::Current => host.eq_ignore_ascii_case(target),
                SheetSel::Named(n) => n.eq_ignore_ascii_case(target),
                SheetSel::Span(..) => false,
            };
            if !on_target {
                return Expr::Ref(r);
            }
            match adjust_ref(&r, edit) {
                Some(r) => Expr::Ref(r),
                None => Expr::Error(CellError::Ref),
            }
        }
        other => other,
    })
}

/// Where the cells of a range are after `edit` on their sheet; `None` when they are gone.
pub fn adjust_range(range: RangeRef, edit: &Edit) -> Option<RangeRef> {
    let anchor = |cell: CellRef| Anchor { row: cell.row, col: cell.col, row_abs: false, col_abs: false };
    let kind = RefKind::Range(anchor(range.start), anchor(range.end));
    adjust_ref(&Reference { sheet: SheetSel::Current, kind }, edit).map(|now| now.range())
}

/// New position of an index after an insert (`None` never) or delete (`None` = deleted).
fn map_index(v: u32, at: u32, count: u32, insert: bool, max: u32) -> Option<u32> {
    if insert {
        if v >= at {
            let n = v as u64 + count as u64;
            if n >= max as u64 { None } else { Some(n as u32) }
        } else {
            Some(v)
        }
    } else if v < at {
        Some(v)
    } else if v >= at.saturating_add(count) {
        Some(v - count)
    } else {
        None
    }
}

/// Adjusts a span `[lo, hi]` (inclusive) on one axis.
fn map_span(lo: u32, hi: u32, at: u32, count: u32, insert: bool, max: u32) -> Option<(u32, u32)> {
    if insert {
        let lo2 = if lo >= at { lo as u64 + count as u64 } else { lo as u64 };
        let hi2 = if hi >= at { hi as u64 + count as u64 } else { hi as u64 };
        // Whole-sheet spans (e.g. A:A) stay whole.
        let hi2 = hi2.min(max as u64 - 1);
        if lo2 > hi2 {
            return None;
        }
        Some((lo2 as u32, hi2 as u32))
    } else {
        let end = at.saturating_add(count); // exclusive
        if lo >= at && hi < end {
            return None; // fully deleted
        }
        let lo2 = if lo < at {
            lo
        } else if lo >= end {
            lo - count
        } else {
            at
        };
        let hi2 = if hi < at {
            hi
        } else if hi >= end {
            hi - count
        } else {
            at.saturating_sub(1)
        };
        Some((lo2, hi2.max(lo2)))
    }
}

fn adjust_ref(r: &Reference, edit: &Edit) -> Option<Reference> {
    match edit {
        Edit::Insert { axis, at, count } | Edit::Delete { axis, at, count } => {
            let insert = matches!(edit, Edit::Insert { .. });
            let kind = match (&r.kind, axis) {
                (RefKind::Cell(a), Axis::Rows) => RefKind::Cell(Anchor { row: map_index(a.row, *at, *count, insert, MAX_ROWS)?, ..*a }),
                (RefKind::Cell(a), Axis::Cols) => RefKind::Cell(Anchor { col: map_index(a.col, *at, *count, insert, MAX_COLS)?, ..*a }),
                (RefKind::Range(a, b), Axis::Rows) => {
                    let (lo, hi) = map_span(a.row.min(b.row), a.row.max(b.row), *at, *count, insert, MAX_ROWS)?;
                    RefKind::Range(Anchor { row: lo, ..*a }, Anchor { row: hi, ..*b })
                }
                (RefKind::Range(a, b), Axis::Cols) => {
                    let (lo, hi) = map_span(a.col.min(b.col), a.col.max(b.col), *at, *count, insert, MAX_COLS)?;
                    RefKind::Range(Anchor { col: lo, ..*a }, Anchor { col: hi, ..*b })
                }
                (RefKind::Rows(r0, a0, r1, a1), Axis::Rows) => {
                    let (lo, hi) = map_span(*r0.min(r1), *r0.max(r1), *at, *count, insert, MAX_ROWS)?;
                    RefKind::Rows(lo, *a0, hi, *a1)
                }
                (RefKind::Cols(c0, a0, c1, a1), Axis::Cols) => {
                    let (lo, hi) = map_span(*c0.min(c1), *c0.max(c1), *at, *count, insert, MAX_COLS)?;
                    RefKind::Cols(lo, *a0, hi, *a1)
                }
                (k, _) => k.clone(),
            };
            Some(Reference { sheet: r.sheet.clone(), kind })
        }
        Edit::InsertCells { axis, range } | Edit::DeleteCells { axis, range } => {
            // Like inserting/deleting lines, for references that lie within the shifted
            // columns (rows); references reaching outside them stay as they are.
            let span = r.range();
            let (inside, at, count) = match axis {
                Axis::Rows => (range.start.col <= span.start.col && span.end.col <= range.end.col, range.start.row, range.height()),
                Axis::Cols => (range.start.row <= span.start.row && span.end.row <= range.end.row, range.start.col, range.width()),
            };
            if !inside {
                return Some(r.clone());
            }
            let axis = *axis;
            let lines = if matches!(edit, Edit::InsertCells { .. }) { Edit::Insert { axis, at, count } } else { Edit::Delete { axis, at, count } };
            adjust_ref(r, &lines)
        }
        Edit::Move { from, to_row, to_col } => {
            let dr = *to_row as i64 - from.start.row as i64;
            let dc = *to_col as i64 - from.start.col as i64;
            let range = r.range();
            if !from.contains_range(&range) {
                return Some(r.clone());
            }
            let mv = |a: &Anchor| -> Option<Anchor> {
                let (row, col) = clamp_anchor(a.row as i64 + dr, a.col as i64 + dc)?;
                Some(Anchor { row, col, ..*a })
            };
            let kind = match &r.kind {
                RefKind::Cell(a) => RefKind::Cell(mv(a)?),
                RefKind::Range(a, b) => RefKind::Range(mv(a)?, mv(b)?),
                k => k.clone(),
            };
            Some(Reference { sheet: r.sheet.clone(), kind })
        }
        Edit::MoveToSheet { from, to_sheet, to_row, to_col } => {
            if !from.contains_range(&r.range()) {
                return Some(r.clone());
            }
            let mut moved = adjust_ref(r, &Edit::Move { from: *from, to_row: *to_row, to_col: *to_col })?;
            // Whole-row/column references have no anchors, but their indices must move too.
            moved.kind = match &r.kind {
                RefKind::Rows(a, aa, b, ba) => {
                    let dr = *to_row as i64 - from.start.row as i64;
                    RefKind::Rows(shift_line(*a, false, dr, MAX_ROWS)?, *aa, shift_line(*b, false, dr, MAX_ROWS)?, *ba)
                }
                RefKind::Cols(a, aa, b, ba) => {
                    let dc = *to_col as i64 - from.start.col as i64;
                    RefKind::Cols(shift_line(*a, false, dc, MAX_COLS)?, *aa, shift_line(*b, false, dc, MAX_COLS)?, *ba)
                }
                _ => moved.kind,
            };
            moved.sheet = SheetSel::Named(to_sheet.clone());
            Some(moved)
        }
    }
}

/// Renames sheet references `old` → `new`.
pub fn rename_sheet(e: Expr, old: &str, new: &str) -> Expr {
    e.map(&mut |x| match x {
        Expr::Ref(mut r) => {
            match &mut r.sheet {
                SheetSel::Named(n) if n.eq_ignore_ascii_case(old) => *n = new.to_string(),
                SheetSel::Span(a, b) => {
                    if a.eq_ignore_ascii_case(old) {
                        *a = new.to_string();
                    }
                    if b.eq_ignore_ascii_case(old) {
                        *b = new.to_string();
                    }
                }
                _ => {}
            }
            Expr::Ref(r)
        }
        // Sheet-qualified defined name `Old!MyName` (or `'Old Sheet'!MyName`) is stored as one string.
        Expr::Name(n) => match qualified_by(&n, old) {
            Some(rest) => Expr::Name(format!("{}{rest}", crate::printer::quote_sheet(new))),
            None => Expr::Name(n),
        },
        other => other,
    })
}

/// The sheet a sheet-qualified defined name (`Sheet1!Rate`, `'Q1 Sales'!Rate`, stored as one
/// string) names, when it is `sheet`: the rest of the name (`!Rate`).
fn qualified_by<'a>(name: &'a str, sheet: &str) -> Option<&'a str> {
    [sheet.to_string(), crate::printer::quote_sheet(sheet)].iter().find_map(|head| {
        let (start, rest) = name.split_at_checked(head.len())?;
        (start.eq_ignore_ascii_case(head) && rest.starts_with('!')).then_some(rest)
    })
}

/// A table of a sheet that is copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedTable {
    pub name: String,
    /// What the copy's is called.
    pub copy: String,
    /// A defined name of the sheet is called so too: alone, without columns, it is that name.
    pub hidden: bool,
}

/// A formula of a sheet's copy: references naming the copied sheet `source` (cells, ranges, and
/// sheet-qualified names) name the copy, and those to the sheet's tables, with columns
/// (`Sales[Cost]`) or without (`ROWS(Sales)`, `ROWS(Sheet1!Sales)`), name the copy's `tables`.
/// References to other sheets, 3-D spans and the names a formula gives to values of its own stay as
/// they are.
pub fn copy_sheet_refs(e: Expr, source: &str, copy: &str, tables: &[CopiedTable]) -> Expr {
    let of = |name: &str| tables.iter().find(|table| table.name.eq_ignore_ascii_case(name));
    let copied = |name: &str| of(name).filter(|table| !table.hidden).map(|table| table.copy.clone());
    let mut named = false;
    e.walk(&mut |x| named |= matches!(x, Expr::Name(n) if copied(n).is_some()));
    let e = if named { crate::given::rename_each(&e, &copied).unwrap_or(e) } else { e };
    e.map(&mut |x| match x {
        Expr::Ref(mut r) => {
            if let SheetSel::Named(n) = &mut r.sheet
                && n.eq_ignore_ascii_case(source)
            {
                *n = copy.to_string();
            }
            Expr::Ref(r)
        }
        Expr::Name(n) => match qualified_by(&n, source) {
            Some(rest) => {
                let rest = rest.strip_prefix('!').unwrap_or(rest);
                Expr::Name(format!("{}!{}", crate::printer::quote_sheet(copy), copied(rest).as_deref().unwrap_or(rest)))
            }
            None => Expr::Name(n),
        },
        Expr::Struct(mut s) => {
            if let Some(table) = of(&s.table) {
                s.table.clone_from(&table.copy);
            }
            Expr::Struct(s)
        }
        other => other,
    })
}

/// References to a deleted sheet become `#REF!`. `order` lists the sheet names (before the deletion) in tab order:
/// a 3-D span that loses an end sheet shrinks to the neighbouring surviving sheet. A
/// name qualified by the deleted sheet (`Sheet3!Rate`) is `#REF!` too.
pub fn delete_sheet(e: Expr, name: &str, order: &[String]) -> Expr {
    let pos = |n: &str| order.iter().position(|o| o.eq_ignore_ascii_case(n));
    e.map(&mut |x| match x {
        Expr::Ref(r) if r.sheet_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) => Expr::Error(CellError::Ref),
        Expr::Name(n) if qualified_by(&n, name).is_some() => Expr::Error(CellError::Ref),
        Expr::Ref(mut r) => {
            if let SheetSel::Span(a, b) = &r.sheet
                && (a.eq_ignore_ascii_case(name) || b.eq_ignore_ascii_case(name))
            {
                let (Some(ia), Some(ib)) = (pos(a), pos(b)) else { return Expr::Ref(r) };
                if ia == ib {
                    return Expr::Error(CellError::Ref);
                }
                // The deleted end moves one sheet towards the other end; the span keeps its direction.
                let inward = |from: usize, to: usize| order.get(if from < to { from + 1 } else { from.saturating_sub(1) });
                let (na, nb) = if a.eq_ignore_ascii_case(name) { (inward(ia, ib), order.get(ib)) } else { (order.get(ia), inward(ib, ia)) };
                let (Some(na), Some(nb)) = (na, nb) else { return Expr::Error(CellError::Ref) };
                r.sheet = if na.eq_ignore_ascii_case(nb) { SheetSel::Named(na.clone()) } else { SheetSel::Span(na.clone(), nb.clone()) };
            }
            Expr::Ref(r)
        }
        other => other,
    })
}
