//! Fill: copy, AutoFill series (numbers, dates, weekdays, months, text with numbers, custom
//! lists), Series dialog and smart fill.

use std::sync::Arc;

use kition_sheet_core::date::{MONTHS, WEEKDAYS, datetime_from_serial, days_in_month, serial_from_ymd};
use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_model::{Cell, CellPicture, Formula};

use crate::cmd::edit::{MergedOver, would_hide};
use crate::cmd::{Ctx, PROTECTED, same_content};
use crate::display::formula_hidden;
use crate::{EngineError, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillMode {
    Series,
    /// A series in which a single number counts on too (5, 6, 7), as the fill handle does;
    /// otherwise as `Series`.
    Extend,
    Copy,
    Formats,
    ValuesOnly,
}

/// Built-in custom lists.
fn lists() -> Vec<Vec<String>> {
    let short_days: Vec<String> = WEEKDAYS.iter().map(|d| d.get(..3).unwrap_or(d).to_string()).collect();
    let short_months: Vec<String> = MONTHS.iter().map(|m| m.get(..3).unwrap_or(m).to_string()).collect();
    vec![
        short_days,
        WEEKDAYS.iter().map(|s| s.to_string()).collect(),
        short_months,
        MONTHS.iter().map(|s| s.to_string()).collect(),
        vec!["Q1".into(), "Q2".into(), "Q3".into(), "Q4".into()],
        // The Chinese lists a Chinese spreadsheet fills by (its built-in ones).
        chinese(&["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"]),
        chinese(&["周日", "周一", "周二", "周三", "周四", "周五", "周六"]),
        chinese(&["一月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "十一月", "十二月"]),
        chinese(&["第一季", "第二季", "第三季", "第四季"]),
        chinese(&["第一季度", "第二季度", "第三季度", "第四季度"]),
        chinese(&["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"]),
        chinese(&["子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥"]),
    ]
}

fn chinese(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_string()).collect()
}

/// Fills `target` (which contains `src` at one edge) from the pattern in `src`.
pub fn fill(cx: &mut Ctx, sheet: usize, src: RangeRef, target: RangeRef, mode: FillMode) -> Result<()> {
    let custom = cx.wb.custom_lists.clone();
    let Some(sh) = cx.wb.sheet(sheet) else { return Ok(()) };
    // Direction: down/up if target extends rows, else right/left.
    let vertical = target.height() != src.height() || target.width() == src.width();
    let forward = if vertical {
        target.end.row > src.end.row || target.start.row == src.start.row
    } else {
        target.end.col > src.end.col || target.start.col == src.start.col
    };
    let lanes: Vec<u32> = if vertical { (src.start.col..=src.end.col).collect() } else { (src.start.row..=src.end.row).collect() };
    let src_len = if vertical { src.height() } else { src.width() };
    // A fill of the formats alone gives a locked cell one only where the sheet's protection lets cells be formatted.
    let held = sh.protection.as_ref().is_some_and(|protection| !protection.format_cells);
    let protected = || EngineError::Other(PROTECTED.into());
    let locked = |at: CellRef| cx.wb.styles.get(sh.style_id(at)).protection.locked;
    // The source's columns (or rows) as far as the target, and the merged areas that show a cell of them which the
    // target leaves out: what is entered under one would not be seen.
    let all = src.union(&target);
    let strip = if vertical {
        RangeRef::new(CellRef::new(all.start.row, src.start.col), CellRef::new(all.end.row, src.end.col))
    } else {
        RangeRef::new(CellRef::new(src.start.row, all.start.col), CellRef::new(src.end.row, all.end.col))
    };
    let left_out = |m: &&RangeRef| m.intersects(&target) && strip.contains(m.start) && !target.contains(m.start) && !src.contains(m.start);
    let covers: Vec<RangeRef> = sh.merges.iter().filter(left_out).copied().collect();
    let mut writes: Vec<(CellRef, Option<Cell>)> = Vec::new();
    let mut pictures = Vec::new();
    for lane in lanes {
        let src_cells: Vec<(CellRef, Option<Cell>)> = (0..src_len)
            .map(|i| {
                let c = if vertical { CellRef::new(src.start.row + i, lane) } else { CellRef::new(lane, src.start.col + i) };
                (c, sh.cell(c).cloned())
            })
            .collect();
        let targets: Vec<CellRef> = if vertical {
            let rows: Vec<u32> =
                if forward { (src.end.row + 1..=target.end.row).collect() } else { (target.start.row..src.start.row).rev().collect() };
            rows.into_iter().map(|r| CellRef::new(r, lane)).collect()
        } else {
            let cols: Vec<u32> =
                if forward { (src.end.col + 1..=target.end.col).collect() } else { (target.start.col..src.start.col).rev().collect() };
            cols.into_iter().map(|c| CellRef::new(lane, c)).collect()
        };
        let pattern = if matches!(mode, FillMode::Series | FillMode::Extend) {
            Pattern::detect(
                &src_cells,
                &custom,
                cx.wb.date_system,
                cx.wb.styles.get(src_cells.first().and_then(|c| c.1.as_ref()).map(|c| c.style).unwrap_or_default()).num_fmt.as_str(),
                mode == FillMode::Extend,
            )
        } else {
            Pattern::Copy
        };
        for (k, t) in targets.iter().enumerate() {
            // What lies beside the target in the source's columns (or rows), or between the two, is left alone. On a
            // protected sheet a locked cell there that the pattern would change refuses the fill.
            let beside = !target.contains(*t);
            if beside && (mode == FillMode::Formats || !sh.is_protected() || !locked(*t)) {
                continue;
            }
            let step = k as i64 + 1;
            let idx = k % src_cells.len().max(1);
            let (sc, scell) = src_cells.get(if forward { idx } else { src_cells.len() - 1 - idx }).cloned().unwrap_or((src.start, None));
            let mut cell = scell.clone().unwrap_or_default();
            match mode {
                FillMode::Formats => {
                    if held && locked(*t) {
                        return Err(protected());
                    }
                    let mut existing = sh.cell(*t).cloned().unwrap_or_default();
                    existing.style = cell.style;
                    writes.push((*t, Some(existing)));
                    continue;
                }
                FillMode::ValuesOnly | FillMode::Series | FillMode::Extend | FillMode::Copy => {
                    // Without its format a hidden formula would show where it lands.
                    if mode == FillMode::ValuesOnly && cell.formula.is_some() && !beside && formula_hidden(&cx.wb, sh, sc) {
                        return Err(EngineError::Other(format!("The formula in {} is hidden, so it can't be filled without its format.", sc.a1())));
                    }
                    let style = if mode == FillMode::ValuesOnly { sh.cell(*t).map(|c| c.style).unwrap_or_default() } else { cell.style };
                    if let Some(f) = &cell.formula {
                        if let Some(e) = f.expr() {
                            let shifted = kition_sheet_formula::adjust::shift_relative(e, t.row as i64 - sc.row as i64, t.col as i64 - sc.col as i64);
                            cell.formula = Some(Arc::new(Formula::from_expr(shifted)));
                            cell.value = Value::Empty;
                        }
                    } else if let Some(v) = pattern.value(step, forward, src_cells.len()) {
                        cell.value = v;
                    }
                    cell.style = style;
                }
            }
            let picture = sh.cell_pictures.get(&sc);
            if beside {
                if !same_content(sh.cell(*t), Some(&cell)) || !CellPicture::same(sh.cell_pictures.get(t), picture) {
                    return Err(protected());
                }
                continue;
            }
            if let Some(picture) = picture {
                pictures.push((*t, picture.clone()));
            }
            writes.push((*t, if cell.is_blank() { None } else { Some(cell) }));
        }
    }
    if mode != FillMode::Formats && !covers.is_empty() {
        let enters = |cell: &Option<Cell>| cell.as_ref().is_some_and(|cell| cell.formula.is_some() || !cell.value.is_empty());
        let mut entered: Vec<CellRef> = writes.iter().filter(|(_, cell)| enters(cell)).map(|(at, _)| *at).collect();
        entered.sort_unstable();
        let mut over = MergedOver::new(covers.iter());
        if let Some((merged, at)) = entered.into_iter().find_map(|at| Some((over.at(at)?, at))) {
            return Err(would_hide(&merged, at, false));
        }
    }
    let sh = cx.sheet_mut(sheet)?;
    for (c, cell) in &writes {
        match cell {
            Some(x) if mode == FillMode::Formats => sh.cells.set(*c, x.clone()),
            Some(x) => sh.set_cell(*c, x.clone()),
            None => {
                sh.remove_cell(*c);
            }
        }
    }
    sh.cell_pictures.extend(pictures);
    for (c, _) in writes {
        cx.touch(sheet, c);
    }
    Ok(())
}

#[derive(Clone, Debug)]
enum Pattern {
    Copy,
    /// Linear numeric series: last value and step.
    Linear {
        last: f64,
        first: f64,
        step: f64,
    },
    /// Text with a trailing (or leading) number: `Item 1`, `Q1`.
    TextNum {
        prefix: String,
        suffix: String,
        last: i64,
        first: i64,
        step: i64,
        width: usize,
    },
    /// A position in a list (days, months, custom).
    List {
        list: Vec<String>,
        last: usize,
        first: usize,
        step: i64,
        upper: bool,
        lower: bool,
    },
    /// Dates stepping by months (same day each month) or years.
    Months {
        last: f64,
        first: f64,
        months: i64,
        system: kition_sheet_core::DateSystem,
    },
}

impl Pattern {
    fn detect(cells: &[(CellRef, Option<Cell>)], custom: &[Vec<String>], sys: kition_sheet_core::DateSystem, fmt: &str, extend: bool) -> Pattern {
        let vals: Vec<Value> = cells.iter().map(|(_, c)| c.as_ref().map(|c| c.value.clone()).unwrap_or_default()).collect();
        if cells.iter().any(|(_, c)| c.as_ref().is_some_and(|c| c.formula.is_some())) {
            return Pattern::Copy;
        }
        // Numbers.
        if !vals.is_empty() && vals.iter().all(|v| v.is_number()) {
            let nums: Vec<f64> = vals.iter().filter_map(Value::as_f64).collect();
            let first = nums.first().copied().unwrap_or(0.0);
            let last = nums.last().copied().unwrap_or(0.0);
            let is_date = fmt.contains('d') || fmt.contains('y') || (fmt.contains('m') && !fmt.contains('h'));
            if nums.len() == 1 {
                // A single number copies (counts on when extending); a single date increments by a day.
                return if is_date || extend { Pattern::Linear { last, first, step: 1.0 } } else { Pattern::Copy };
            }
            // Dates that differ by whole months.
            if is_date && nums.len() >= 2 {
                let d0 = datetime_from_serial(sys, first);
                let d1 = datetime_from_serial(sys, nums.get(1).copied().unwrap_or(first));
                if let (Some(a), Some(b)) = (d0, d1)
                    && a.day == b.day
                    && (a.month != b.month || a.year != b.year)
                {
                    let months = (b.year as i64 - a.year as i64) * 12 + b.month as i64 - a.month as i64;
                    return Pattern::Months { last, first, months, system: sys };
                }
            }
            // Least-squares step for 2+ values (a linear trend).
            let n = nums.len() as f64;
            let mean_x = (n - 1.0) / 2.0;
            let mean_y = nums.iter().sum::<f64>() / n;
            let mut num = 0.0;
            let mut den = 0.0;
            for (i, y) in nums.iter().enumerate() {
                num += (i as f64 - mean_x) * (y - mean_y);
                den += (i as f64 - mean_x).powi(2);
            }
            let step = if den == 0.0 { 0.0 } else { num / den };
            let fitted_last = mean_y + step * (n - 1.0 - mean_x);
            let fitted_first = mean_y - step * mean_x;
            return Pattern::Linear { last: fitted_last, first: fitted_first, step };
        }
        // Text.
        if !vals.is_empty() && vals.iter().all(|v| v.is_text()) {
            let texts: Vec<String> = vals.iter().filter_map(|v| v.as_text().map(str::to_string)).collect();
            let all_lists: Vec<Vec<String>> = custom.iter().cloned().chain(lists()).collect();
            for list in &all_lists {
                let idx: Vec<Option<usize>> = texts.iter().map(|t| list.iter().position(|l| l.eq_ignore_ascii_case(t))).collect();
                if idx.iter().all(Option::is_some) {
                    let idx: Vec<usize> = idx.into_iter().flatten().collect();
                    let first = idx.first().copied().unwrap_or(0);
                    let last = idx.last().copied().unwrap_or(0);
                    let step = if idx.len() >= 2 { idx[1] as i64 - idx[0] as i64 } else { 1 };
                    let t0 = texts.first().cloned().unwrap_or_default();
                    let upper = t0.chars().all(|c| !c.is_lowercase()) && t0.chars().any(char::is_alphabetic) && t0.len() > 1;
                    let lower = t0.chars().all(|c| !c.is_uppercase());
                    return Pattern::List { list: list.clone(), last, first, step, upper, lower };
                }
            }
            // Text with a number at the end (or start).
            let split: Vec<Option<(String, i64, String, usize)>> = texts.iter().map(|t| split_num(t)).collect();
            if split.iter().all(Option::is_some) {
                let parts: Vec<(String, i64, String, usize)> = split.into_iter().flatten().collect();
                if parts.iter().all(|p| p.0 == parts[0].0 && p.2 == parts[0].2) {
                    let first = parts.first().map(|p| p.1).unwrap_or(0);
                    let last = parts.last().map(|p| p.1).unwrap_or(0);
                    let step = if parts.len() >= 2 { parts[1].1 - parts[0].1 } else { 1 };
                    return Pattern::TextNum { prefix: parts[0].0.clone(), suffix: parts[0].2.clone(), last, first, step, width: parts[0].3 };
                }
            }
        }
        Pattern::Copy
    }

    /// The value `k` steps beyond the source (forward) or before it (backward).
    fn value(&self, k: i64, forward: bool, _len: usize) -> Option<Value> {
        let sign = if forward { 1 } else { -1 };
        match self {
            Pattern::Copy => None,
            Pattern::Linear { last, first, step } => {
                let base = if forward { *last } else { *first };
                Some(Value::number(round15(base + step * (k * sign) as f64)))
            }
            Pattern::TextNum { prefix, suffix, last, first, step, width } => {
                let base = if forward { *last } else { *first };
                let n = base + step * k * sign;
                let n = n.abs();
                Some(Value::text(format!("{prefix}{n:0width$}{suffix}", width = *width)))
            }
            Pattern::List { list, last, first, step, upper, lower } => {
                let len = list.len() as i64;
                if len == 0 {
                    return None;
                }
                let base = if forward { *last } else { *first } as i64;
                let i = (base + step * k * sign).rem_euclid(len) as usize;
                let s = list.get(i)?.clone();
                Some(Value::text(if *upper {
                    s.to_uppercase()
                } else if *lower && !s.chars().next().is_some_and(char::is_uppercase) {
                    s.to_lowercase()
                } else {
                    s
                }))
            }
            Pattern::Months { last, first, months, system } => {
                let base = if forward { *last } else { *first };
                let s = add_months_clamped(*system, base, months.checked_mul(k * sign)?)?;
                Some(Value::number(s))
            }
        }
    }
}

/// `serial` shifted by `months` calendar months, keeping the day of month but clamping it to the
/// target month's last day (Jan 31 + 1 month = Feb 28/29). Always measured from the original date,
/// so a series does not drift: Jan 31, Feb 28, Mar 31, Apr 30.
fn add_months_clamped(sys: kition_sheet_core::DateSystem, serial: f64, months: i64) -> Option<f64> {
    let d = datetime_from_serial(sys, serial)?;
    let total = (d.year as i64).checked_mul(12)?.checked_add(d.month as i64 - 1)?.checked_add(months)?;
    // No sheet has a date before 1900; `serial_from_ymd` takes such a year, as DATE does, for one after it.
    let year = Some(total.div_euclid(12)).filter(|year| *year >= 1900)?;
    let month = total.rem_euclid(12) + 1;
    let last = days_in_month(i32::try_from(year).ok()?, month as u32);
    serial_from_ymd(sys, year, month, (d.day as i64).min(last as i64))
}

/// `serial` and `step` weekdays more (fewer, below 0); `None` past the first or the last date there is.
fn add_weekdays(sys: kition_sheet_core::DateSystem, serial: f64, step: f64) -> Option<f64> {
    let left = step.abs().floor();
    // Whole weeks at once, less one: the days of the last are counted one by one.
    let weeks = ((left - 1.0) / 5.0).floor().max(0.0);
    let mut day = serial + step.signum() * 7.0 * weeks;
    datetime_from_serial(sys, day)?;
    let mut left = left - 5.0 * weeks;
    while left > 0.0 {
        day += step.signum();
        if !matches!(datetime_from_serial(sys, day)?.weekday, 0 | 6) {
            left -= 1.0;
        }
    }
    Some(day)
}

fn round15(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let mag = x.abs().log10().floor() as i32;
    let p = 10f64.powi(14 - mag);
    if !p.is_finite() || p == 0.0 { x } else { (x * p).round() / p }
}

/// `Item 007` → ("Item ", 7, "", 3); `3rd` style leading numbers → ("", 3, "rd", 1).
fn split_num(t: &str) -> Option<(String, i64, String, usize)> {
    let chars: Vec<char> = t.chars().collect();
    let end = chars.iter().rposition(|c| c.is_ascii_digit())?;
    let mut start = end;
    while start > 0 && chars.get(start - 1).is_some_and(|c| c.is_ascii_digit()) {
        start -= 1;
    }
    let digits: String = chars.get(start..=end)?.iter().collect();
    let n: i64 = digits.parse().ok()?;
    let prefix: String = chars.get(..start)?.iter().collect();
    let suffix: String = chars.get(end + 1..)?.iter().collect();
    let width = if digits.starts_with('0') && digits.len() > 1 { digits.len() } else { 1 };
    Some((prefix, n, suffix, width))
}

const PAST_DATES: &str = "The series goes past the first or the last date there is. Give a smaller step or fewer cells.";
const STEP_BELOW_ONE: &str = "A step below 1 stays at the same weekday, month or year. Give a whole number, such as 1.";

/// Home › Fill › Series.
pub fn series(cx: &mut Ctx, sheet: usize, r: RangeRef, rows: bool, kind: &str, step: f64, stop: Option<f64>, unit: &str) -> Result<()> {
    let sys = cx.wb.date_system;
    let Some(sh) = cx.wb.sheet(sheet) else { return Ok(()) };
    let lanes: Vec<u32> = if rows { (r.start.row..=r.end.row).collect() } else { (r.start.col..=r.end.col).collect() };
    let len = if rows { r.width() } else { r.height() };
    let mut writes = Vec::new();
    for lane in lanes {
        let first_cell = if rows { CellRef::new(lane, r.start.col) } else { CellRef::new(r.start.row, lane) };
        let Some(start) = sh.value(first_cell).as_f64() else { continue };
        let style = sh.style_id(first_cell);
        // From a number that is no date, the step is added as in a linear series.
        let dated = kind == "date" && datetime_from_serial(sys, start).is_some();
        // These count whole ones: what is left of a smaller step is none, the same date in every cell.
        if dated && unit != "day" && step != 0.0 && step.abs() < 1.0 {
            return Err(EngineError::Other(STEP_BELOW_ONE.into()));
        }
        let mut v = start;
        for i in 1..len {
            v = match kind {
                "growth" => v * step,
                "date" if dated => {
                    let months = |each: i64| (step as i64).checked_mul(each)?.checked_mul(i64::from(i));
                    let next = match unit {
                        "month" => months(1).and_then(|m| add_months_clamped(sys, start, m)),
                        "year" => months(12).and_then(|m| add_months_clamped(sys, start, m)),
                        "weekday" => add_weekdays(sys, v, step),
                        _ => Some(v + step).filter(|n| datetime_from_serial(sys, *n).is_some()),
                    };
                    match next {
                        Some(next) => next,
                        // Its last date is before the stop value, which is a date.
                        None if stop.is_some_and(|s| datetime_from_serial(sys, s).is_some()) => break,
                        None => return Err(EngineError::Other(PAST_DATES.into())),
                    }
                }
                _ => v + step,
            };
            if let Some(s) = stop
                && ((step >= 0.0 && v > s) || (step < 0.0 && v < s))
            {
                break;
            }
            let c = if rows { CellRef::new(lane, r.start.col + i) } else { CellRef::new(r.start.row + i, lane) };
            writes.push((c, Cell { value: Value::number(round15(v)), formula: None, style, rich: None }));
        }
    }
    let sh = cx.sheet_mut(sheet)?;
    for (c, cell) in &writes {
        sh.set_cell(*c, cell.clone());
    }
    for (c, _) in writes {
        cx.touch(sheet, c);
    }
    Ok(())
}

/// Rows examined and filled in the output column of a smart fill.
pub fn smart_fill_rows(sh: &kition_sheet_model::Sheet, at: CellRef) -> (u32, u32) {
    let src_col = at.col.saturating_sub(1);
    let mut top = at.row;
    while top > 0 && !sh.value(CellRef::new(top - 1, src_col)).is_empty() {
        top -= 1;
    }
    let mut bottom = at.row;
    while bottom + 1 < kition_sheet_core::MAX_ROWS && !sh.value(CellRef::new(bottom + 1, src_col)).is_empty() && bottom - top < 1_000_000 {
        bottom += 1;
    }
    (top, bottom)
}

/// Smart fill: learns a transformation from the examples typed in the column of `at` (rows
/// above it with values) from the column(s) to the left, and fills the remaining rows.
/// Supported transformations: a token (word) of the source by index, concatenations of tokens
/// with literal separators, upper/lower/proper case, and fixed-position substrings.
pub fn smart_fill(cx: &mut Ctx, sheet: usize, at: CellRef) -> Result<usize> {
    let Some(sh) = cx.wb.sheet(sheet) else { return Ok(0) };
    if at.col == 0 {
        return Ok(0);
    }
    let src_col = at.col - 1;
    // Rows of the data region in the source column.
    let (top, bottom) = smart_fill_rows(sh, at);
    // Only fill blanks below an example. Rows above it can contain headings.
    let mut examples = Vec::new();
    let mut todo = Vec::new();
    for r in top..=bottom {
        let src = sh.value(CellRef::new(r, src_col)).display();
        let dst = sh.value(CellRef::new(r, at.col));
        if dst.is_empty() {
            if !examples.is_empty() {
                todo.push((r, src));
            }
        } else {
            examples.push((src, dst.display()));
        }
    }
    if examples.is_empty() {
        return Ok(0);
    }
    let Some(program) = learn(&examples) else { return Ok(0) };
    let mut n = 0;
    let style = sh.style_id(CellRef::new(top, at.col));
    let mut writes = Vec::new();
    for (r, src) in todo {
        if let Some(out) = program.apply(&src) {
            writes.push((CellRef::new(r, at.col), out));
            n += 1;
        }
    }
    let sh = cx.sheet_mut(sheet)?;
    for (c, out) in &writes {
        sh.set_cell(*c, Cell { value: Value::text(out.as_str()), formula: None, style, rich: None });
    }
    for (c, _) in writes {
        cx.touch(sheet, c);
    }
    Ok(n)
}

#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Lit(String),
    /// Token index (negative from the end) with a case transform.
    Tok(i32, Case),
    /// First character of a token.
    Initial(i32, Case),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Same,
    Upper,
    Lower,
    Proper,
}

#[derive(Clone, Debug)]
struct Program(Vec<Piece>);

fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|t| !t.is_empty()).map(str::to_string).collect()
}

fn apply_case(s: &str, c: Case) -> String {
    match c {
        Case::Same => s.to_string(),
        Case::Upper => s.to_uppercase(),
        Case::Lower => s.to_lowercase(),
        Case::Proper => {
            let mut out = String::new();
            for (i, ch) in s.chars().enumerate() {
                if i == 0 {
                    out.extend(ch.to_uppercase());
                } else {
                    out.extend(ch.to_lowercase());
                }
            }
            out
        }
    }
}

impl Program {
    fn apply(&self, src: &str) -> Option<String> {
        let toks = tokens(src);
        let get = |i: i32| -> Option<&String> {
            if i >= 0 { toks.get(i as usize) } else { toks.len().checked_sub(i.unsigned_abs() as usize).and_then(|j| toks.get(j)) }
        };
        let mut out = String::new();
        for p in &self.0 {
            match p {
                Piece::Lit(l) => out.push_str(l),
                Piece::Tok(i, c) => out.push_str(&apply_case(get(*i)?, *c)),
                Piece::Initial(i, c) => out.push_str(&apply_case(&get(*i)?.chars().next()?.to_string(), *c)),
            }
        }
        Some(out)
    }
}

/// Finds a program consistent with every example.
fn learn(examples: &[(String, String)]) -> Option<Program> {
    let (src, dst) = examples.first()?;
    let candidates = synthesize(src, dst);
    candidates.into_iter().find(|p| examples.iter().all(|(s, d)| p.apply(s).as_deref() == Some(d.as_str())))
}

/// Candidate programs for one example, by greedy segmentation of the output into token matches
/// and literals (tries several index conventions).
fn synthesize(src: &str, dst: &str) -> Vec<Program> {
    let toks = tokens(src);
    let n = toks.len() as i32;
    let mut out = Vec::new();
    for prefer_neg in [false, true] {
        let mut pieces = Vec::new();
        let mut rest = dst;
        let mut guard = 0;
        while !rest.is_empty() && guard < 64 {
            guard += 1;
            // Longest token (with any case) that prefixes `rest`.
            let mut best: Option<(usize, Piece)> = None;
            for (i, t) in toks.iter().enumerate() {
                let idx = if prefer_neg { i as i32 - n } else { i as i32 };
                for c in [Case::Same, Case::Upper, Case::Lower, Case::Proper] {
                    let cand = apply_case(t, c);
                    if !cand.is_empty() && rest.starts_with(&cand) && best.as_ref().is_none_or(|(l, _)| cand.len() > *l) {
                        best = Some((cand.len(), Piece::Tok(idx, c)));
                    }
                }
            }
            if best.as_ref().is_none_or(|(l, _)| *l <= 1) {
                // Initial letters (e.g. "J. Smith").
                for (i, t) in toks.iter().enumerate() {
                    let idx = if prefer_neg { i as i32 - n } else { i as i32 };
                    if let Some(ch) = t.chars().next() {
                        for c in [Case::Same, Case::Upper, Case::Lower] {
                            let cand = apply_case(&ch.to_string(), c);
                            if rest.starts_with(&cand) && best.is_none() {
                                best = Some((cand.len(), Piece::Initial(idx, c)));
                            }
                        }
                    }
                }
            }
            match best {
                Some((len, piece)) => {
                    pieces.push(piece);
                    rest = rest.get(len..).unwrap_or("");
                }
                None => {
                    let ch = rest.chars().next().unwrap_or(' ');
                    match pieces.last_mut() {
                        Some(Piece::Lit(l)) => l.push(ch),
                        _ => pieces.push(Piece::Lit(ch.to_string())),
                    }
                    rest = rest.get(ch.len_utf8()..).unwrap_or("");
                }
            }
        }
        out.push(Program(pieces));
    }
    out
}

#[cfg(test)]
mod tests {
    use kition_sheet_model::Workbook;

    use super::*;
    use crate::cmd::commit;
    use crate::cmd::edit::LOOKED;

    /// How often `edit` looks at a merged area.
    fn looks(edit: impl FnOnce()) -> usize {
        let before = LOOKED.get();
        edit();
        LOOKED.get() - before
    }

    fn cells(name: &str) -> RangeRef {
        RangeRef::parse(name).unwrap()
    }

    /// With a merged area beside the target in every row, each cell that is filled is looked up among them by its row:
    /// going through all of them for each would take the rows times the rows. The example `perf` has the large sample.
    #[test]
    fn a_fill_looks_the_merged_areas_beside_its_target_up_by_row() {
        const ROWS: usize = 500;
        let mut wb = Workbook::new();
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.set_cell(cells("C1").start, Cell::value(Value::Number(1.0)));
        sheet.merges = (2..=ROWS + 1).map(|row| cells(&format!("A{row}:B{row}"))).collect();
        let mut d = crate::DocState::new(wb, None, "Merged".into());
        let (source, target) = (cells("A1:C1"), cells("B1:C501"));
        let looks = looks(|| commit(&mut d, |cx| fill(cx, 0, source, target, FillMode::Copy)).unwrap());
        // Each area when its row is reached and when it is left, and each filled cell once.
        assert!((ROWS..=3 * ROWS).contains(&looks), "{looks}");
        for row in [2, 250, 501] {
            let shown = ["A", "B", "C"].map(|col| d.wb.sheet(0).unwrap().value(cells(&format!("{col}{row}")).start));
            assert_eq!(shown, [Value::Empty, Value::Empty, Value::Number(1.0)], "{row}");
        }
        // With a value for the merged cells the fill is refused, for the first of them.
        let mut wb = (*d.wb).clone();
        wb.sheet_mut(0).unwrap().set_cell(cells("B1").start, Cell::value(Value::Number(2.0)));
        d.wb = Arc::new(wb);
        let refused = commit(&mut d, |cx| fill(cx, 0, source, target, FillMode::Copy)).unwrap_err().to_string();
        assert!(refused.starts_with("The merged cells A2:B2 would hide the value at B2."), "{refused}");
    }

    /// The rows that a fill makes as high as what it enters look at each of the merged areas that go down over them
    /// once, not in every row. The example `perf` has the large sample.
    #[test]
    fn a_fill_fits_its_rows_with_one_look_at_each_merged_area_that_goes_down_over_them() {
        const ROWS: usize = 200;
        const AREAS: usize = 64;
        let mut wb = Workbook::new();
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.set_cell(cells("A1").start, Cell::value(Value::Text("two\nlines".into())));
        // From C on, each a column wide. The first cell of one holds a text of three lines, which sizes no row.
        let area = |col: u32| RangeRef::new(CellRef::new(1, col), CellRef::new(ROWS as u32, col));
        sheet.merges = (2..2 + AREAS as u32).map(area).collect();
        sheet.set_cell(cells("C2").start, Cell::value(Value::Text("one\ntwo\nthree".into())));
        let mut d = crate::DocState::new(wb, None, "Merged".into());
        let looks = looks(|| commit(&mut d, |cx| fill(cx, 0, cells("A1:B1"), cells("A1:A201"), FillMode::Copy)).unwrap());
        // C2 is asked for beside the filled cells.
        assert!((ROWS..=ROWS + 1 + AREAS).contains(&looks), "{looks}");
        let sheet = d.wb.sheet(0).unwrap();
        assert!(sheet.row_height(2) > sheet.default_row_height, "two lines");
        for row in [1, 200] {
            assert_eq!(sheet.row_height(row), sheet.row_height(2), "row {row}");
        }
    }

    /// The one that is found is over the cell, and one is found wherever there is one, also where a damaged file has
    /// areas over each other.
    #[test]
    fn a_merged_area_is_found_over_every_cell_that_has_one() {
        let sheets: [&[&str]; 5] = [
            &["A1:B2", "C1:C5", "D3:F3", "A3:B9", "H1:H1"],
            &["B2:D4", "C3:F8", "A5:H5", "C1:C9"],
            &["A1:H1", "B1:C3", "E1:F9", "A2:H2", "D2:G4"],
            &["C1:F9", "A3:H4", "D5:D6", "A1:B9"],
            &["A1:D6", "B2:C3", "C2:F4", "E3:H9", "A6:H7"],
        ];
        for names in sheets {
            let merges: Vec<RangeRef> = names.iter().map(|name| cells(name)).collect();
            // With every cell asked for, and with those of every third row alone.
            for step in [1, 3] {
                let mut over = MergedOver::new(merges.iter());
                for at in cells("A1:I10").iter().filter(|at| at.row % step == 0) {
                    let found = over.at(at);
                    assert_eq!(found.is_some(), merges.iter().any(|m| m.contains(at)), "{names:?} {}", at.a1());
                    assert!(found.is_none_or(|m| m.contains(at) && merges.contains(&m)), "{names:?} {}", at.a1());
                }
            }
        }
    }

    #[test]
    fn smart_fill_programs() {
        let p = learn(&[("John Smith".into(), "Smith, John".into())]).unwrap();
        assert_eq!(p.apply("Ada Lovelace").as_deref(), Some("Lovelace, Ada"));
        let p = learn(&[("jane doe".into(), "JD".into())]).unwrap();
        assert_eq!(p.apply("alan turing").as_deref(), Some("AT"));
        let p = learn(&[("alice@example.com".into(), "alice".into())]).unwrap();
        assert_eq!(p.apply("bob@example.com").as_deref(), Some("bob"));
    }

    #[test]
    fn split_numbers() {
        assert_eq!(split_num("Item 7"), Some(("Item ".into(), 7, "".into(), 1)));
        assert_eq!(split_num("Q003x"), Some(("Q".into(), 3, "x".into(), 3)));
        assert_eq!(split_num("abc"), None);
    }
}
