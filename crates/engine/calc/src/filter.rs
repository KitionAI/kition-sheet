//! Filter membership shared by the editor and SUBTOTAL.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;

use kition_sheet_core::{CellRef, RangeRef, Value, date::DateTime};
use kition_sheet_model::{FilterCriterion, LineInfo, Sheet, Table, Workbook};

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
pub fn table_filter_range(t: &Table) -> Option<RangeRef> {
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

/// `*`/`?` wildcard match with `~` escapes.
pub fn wildcard(text: &str, pat: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    let mut p: Vec<(char, bool)> = Vec::new();
    let mut it = pat.chars();
    while let Some(c) = it.next() {
        if c == '~' {
            if let Some(n) = it.next() {
                p.push((n, true));
            }
        } else {
            p.push((c, false));
        }
    }
    let (mut ti, mut pi) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == ('?', false) || (p[pi].0 == t[ti] && p[pi] != ('*', false))) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == ('*', false) {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(sp) = star {
            pi = sp + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == ('*', false) {
        pi += 1;
    }
    pi == p.len()
}

fn custom_ok(v: &Value, text: &str, op: &str, crit: &str) -> bool {
    let num = kition_sheet_core::parse::parse_number_text(crit);
    let cmp = match (v.as_f64(), num) {
        (Some(a), Some(b)) => a.partial_cmp(&b),
        _ => Some(kition_sheet_core::compare_text(text, crit)),
    };
    let wild = || wildcard(&text.to_lowercase(), &crit.to_lowercase());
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
pub fn date_at(wb: &Workbook, sh: &Sheet, c: CellRef) -> Option<DateTime> {
    let serial = sh.value(c).as_f64().filter(|_| crate::display::is_date_cell(wb, sh, c))?;
    kition_sheet_core::date::datetime_from_serial(wb.date_system, serial)
}

/// The texts among the `values` of a criterion `dates` that a date in the column `col` of `r` shows and
/// another value there too, a date or none. The dates are ticked by themselves, so such a text is that
/// of what is no date.
pub fn told_apart(wb: &Workbook, sh: &Sheet, r: RangeRef, col: u32, criterion: &FilterCriterion) -> std::collections::HashSet<String> {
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

/// Whether the cell `c` meets a criterion told by its date: a cell of another kind has none. `apart`:
/// the texts that name no date ([`told_apart`]).
pub fn date_ok(wb: &Workbook, sh: &Sheet, c: CellRef, criterion: &FilterCriterion, apart: &std::collections::HashSet<String>, today: f64) -> bool {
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
pub fn filtered_rows(wb: &Workbook, sh: &Sheet, r: RangeRef, criteria: &[(u32, FilterCriterion)]) -> Vec<(u32, bool)> {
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

/// The sheet's filters that have criteria, each with its range.
fn filters_on(sh: &Sheet) -> impl Iterator<Item = (RangeRef, &Vec<(u32, FilterCriterion)>)> {
    let own = sh.autofilter.iter().map(|af| (af.range, &af.criteria));
    own.chain(sh.tables.iter().filter_map(|t| Some((table_filter_range(t)?, &t.criteria)))).filter(|(_, criteria)| !criteria.is_empty())
}

/// Takes the mark of a filtered row ([`LineInfo::filtered`]) from the rows of `sh` in view, which it says
/// nothing of. Returns whether there were any.
///
/// [`LineInfo::filtered`]: kition_sheet_model::LineInfo::filtered
pub fn unmark_shown(sh: &mut Arc<Sheet>) -> bool {
    let left = |line: &LineInfo| line.filtered && !line.hidden;
    let any = sh.rows.values().any(left);
    if any {
        Arc::make_mut(sh).rows.values_mut().filter(|line| left(line)).for_each(|line| line.filtered = false);
    }
    any
}

/// Marks the rows that the filters of a workbook hide ([`LineInfo::filtered`]), for one just read from a
/// file that holds the criteria and the hidden rows and not what hid them: a hidden row that fails was
/// filtered.
///
/// [`LineInfo::filtered`]: kition_sheet_model::LineInfo::filtered
pub fn mark_filtered(wb: &mut Workbook) {
    let hides = |sh: &Sheet| sh.rows.values().any(|line| line.hidden) && filters_on(sh).next().is_some();
    if !wb.sheets.iter().any(|sh| hides(sh)) {
        return;
    }
    let calculate = wb.sheets.iter().any(|sh| hides(sh) && lacks_results(sh));
    let totals = |sh: &Arc<Sheet>| sh.cells.iter().any(|(_, cell)| cell.formula.as_ref().is_some_and(|f| f.text.contains("SUBTOTAL")));
    let again = calculate && wb.sheets.iter().any(totals);
    let mut marked: BTreeSet<(usize, u32)> = BTreeSet::new();
    // A result may be a SUBTOTAL of rows a filter hid: calculated again with the marks found, until they are
    // the same ones. A formula that turns its own row over never gets there.
    for _ in 0..100 {
        let calculated = calculate.then(|| with_results(wb));
        let mut found = BTreeSet::new();
        for (i, sh) in wb.sheets.iter().enumerate().filter(|(_, sh)| hides(sh)) {
            let book = calculated.as_ref().unwrap_or(wb);
            let Some(read) = book.sheet(i) else { continue };
            let fails = filters_on(sh).flat_map(|(range, criteria)| filtered_rows(book, read, range, criteria));
            found.extend(fails.filter(|(row, fails)| *fails && sh.is_row_hidden(*row)).map(|(row, _)| (i, row)));
        }
        for (i, row) in found.symmetric_difference(&marked) {
            if let Some(line) = wb.sheet_mut(*i).and_then(|sheet| sheet.rows.get_mut(row)) {
                line.filtered = found.contains(&(*i, *row));
            }
        }
        if !again || found == marked {
            break;
        }
        marked = found;
    }
}

/// The columns that the filters of `sh` read, each with the rows below the header.
fn criteria_cells(sh: &Sheet) -> impl Iterator<Item = CellRef> + '_ {
    filters_on(sh).flat_map(|(range, criteria)| {
        let columns = criteria.iter().map(move |(off, _)| range.start.col + off);
        columns.flat_map(move |col| (range.start.row + 1..=range.end.row).map(move |row| CellRef::new(row, col)))
    })
}

/// Whether a filter of `sh` reads a cell whose result the file lacks: that of a formula, or one that a
/// formula above or to the left may fill (a reader leaves those out).
fn lacks_results(sh: &Sheet) -> bool {
    let formulas = || sh.cells.iter().filter(|(_, cell)| cell.formula.is_some()).map(|(at, _)| at);
    let first = formulas().map(|at| at.row).min().zip(formulas().map(|at| at.col).min());
    first.is_some_and(|(row, col)| criteria_cells(sh).any(|at| row <= at.row && col <= at.col && sh.value(at).is_empty()))
}

/// `wb` calculated, for its filters to read: what the file does hold of their cells is as it was.
fn with_results(wb: &Workbook) -> Workbook {
    let mut book = wb.clone();
    crate::Calc::new().recalc_all(&mut book);
    for (i, sh) in wb.sheets.iter().enumerate() {
        for (at, held) in criteria_cells(sh).filter_map(|at| Some((at, sh.cell(at).filter(|cell| !cell.value.is_empty())?))) {
            if let Some(cell) = book.sheet_mut(i).and_then(|sheet| sheet.cells.get_mut(at)).filter(|cell| cell.value != held.value) {
                cell.value = held.value.clone();
            }
        }
    }
    book
}
