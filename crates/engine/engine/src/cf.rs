//! Conditional formatting evaluation: what extra style, data bar, colour scale or icon a cell
//! gets.

use std::collections::HashMap;

use kition_sheet_core::{CellError, CellRef, RangeRef, Value, compare};
use kition_sheet_formula::adjust::{Axis, Edit, adjust, adjust_range, shift_relative};
use kition_sheet_formula::{Expr, RefKind, SheetSel};
use kition_sheet_model::*;

/// The conditional look of one cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CfLook {
    /// Differential style (only non-default parts apply).
    pub style: Option<Style>,
    /// Fill from a colour scale (RGB).
    pub scale_fill: Option<[u8; 3]>,
    /// Data bar: fraction 0..=1 of the cell width, colour, gradient.
    pub bar: Option<(f32, [u8; 3], bool)>,
    /// Icon: set name and index (0 = lowest).
    pub icon: Option<(String, usize)>,
    pub hide_value: bool,
}

/// Precomputed statistics per rule (min/max/percentiles/top-N thresholds/duplicates).
#[derive(Default)]
pub struct CfCache {
    stats: HashMap<usize, RuleStats>,
}

#[derive(Default, Clone)]
struct RuleStats {
    sorted: Vec<f64>,
    avg: f64,
    std: f64,
    counts: HashMap<String, usize>,
}

fn numbers_in(sh: &Sheet, ranges: &[RangeRef]) -> (Vec<f64>, HashMap<String, usize>) {
    let mut nums = Vec::new();
    let mut counts = HashMap::new();
    for r in ranges {
        let r = match sh.used_range().and_then(|u| r.intersection(&u)) {
            Some(x) => x,
            None => continue,
        };
        for c in r.iter().take(2_000_000) {
            let v = sh.value(c);
            if let Value::Number(n) = v {
                nums.push(n);
            }
            if !v.is_empty() {
                *counts.entry(v.display().to_lowercase()).or_insert(0) += 1;
            }
        }
    }
    nums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (nums, counts)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (p / 100.0).clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    let a = sorted.get(lo).copied().unwrap_or(0.0);
    let b = sorted.get(hi).copied().unwrap_or(a);
    a + (b - a) * (rank - lo as f64)
}

fn threshold(wb: &Workbook, sheet: usize, at: CellRef, st: &RuleStats, k: &CfValueKind) -> f64 {
    let min = st.sorted.first().copied().unwrap_or(0.0);
    let max = st.sorted.last().copied().unwrap_or(0.0);
    match k {
        CfValueKind::Min => min,
        CfValueKind::Max => max,
        CfValueKind::Number(n) => *n,
        CfValueKind::Percent(p) => min + (max - min) * p / 100.0,
        CfValueKind::Percentile(p) => percentile(&st.sorted, *p),
        CfValueKind::Formula(f) => kition_sheet_calc::evaluate(wb, sheet, at, f).to_number().unwrap_or(0.0),
    }
}

fn lerp(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f64 + (b[0] as f64 - a[0] as f64) * t).round() as u8,
        (a[1] as f64 + (b[1] as f64 - a[1] as f64) * t).round() as u8,
        (a[2] as f64 + (b[2] as f64 - a[2] as f64) * t).round() as u8,
    ]
}

/// Number of icons in a set name like `3TrafficLights1`, `5Quarters`.
pub fn icon_count(set: &str) -> usize {
    set.chars().next().and_then(|c| c.to_digit(10)).unwrap_or(3) as usize
}

impl CfCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Conditional look of `c`, or `None` when no rule applies.
    pub fn look(&mut self, wb: &Workbook, sheet: usize, c: CellRef) -> Option<CfLook> {
        let sh = wb.sheet(sheet)?;
        if sh.cond_formats.is_empty() {
            return None;
        }
        let mut out = CfLook::default();
        let mut any = false;
        let mut rules: Vec<(usize, &CondFormat)> =
            sh.cond_formats.iter().enumerate().filter(|(_, cf)| cf.ranges.iter().any(|r| r.contains(c))).collect();
        rules.sort_by_key(|(_, cf)| cf.priority);
        let v = sh.value(c);
        for (idx, cf) in rules {
            let first = cf.ranges.first().map(|r| r.start).unwrap_or(c);
            let st = self
                .stats
                .entry(idx)
                .or_insert_with(|| {
                    let (sorted, counts) = numbers_in(sh, &cf.ranges);
                    let n = sorted.len().max(1) as f64;
                    let avg = sorted.iter().sum::<f64>() / n;
                    let std = (sorted.iter().map(|x| (x - avg).powi(2)).sum::<f64>() / n).sqrt();
                    RuleStats { sorted, avg, std, counts }
                })
                .clone();
            let text = v.display();
            let matched_style: Option<&Style> = match &cf.rule {
                CfRule::CellIs { op, a, b, style } => {
                    let eval = |f: &str| kition_sheet_calc::evaluate(wb, sheet, c, &relative(f, first, c));
                    let av = eval(a);
                    let ok = match op {
                        CfOperator::Between | CfOperator::NotBetween => {
                            let bv = b.as_deref().map(eval).unwrap_or_default();
                            let (lo, hi) = if compare(&av, &bv) == std::cmp::Ordering::Greater { (bv, av) } else { (av, bv) };
                            let inside = compare(&v, &lo) != std::cmp::Ordering::Less && compare(&v, &hi) != std::cmp::Ordering::Greater;
                            if *op == CfOperator::Between { inside } else { !inside }
                        }
                        CfOperator::Equal => compare(&v, &av) == std::cmp::Ordering::Equal,
                        CfOperator::NotEqual => compare(&v, &av) != std::cmp::Ordering::Equal,
                        CfOperator::Greater => compare(&v, &av) == std::cmp::Ordering::Greater,
                        CfOperator::Less => compare(&v, &av) == std::cmp::Ordering::Less,
                        CfOperator::GreaterOrEqual => compare(&v, &av) != std::cmp::Ordering::Less,
                        CfOperator::LessOrEqual => compare(&v, &av) != std::cmp::Ordering::Greater,
                    };
                    (ok && !v.is_empty()).then_some(style.as_ref())
                }
                CfRule::Expression { formula, style } => {
                    kition_sheet_calc::evaluate(wb, sheet, c, &relative(formula, first, c)).to_bool().unwrap_or(false).then_some(style.as_ref())
                }
                CfRule::ContainsText { text: t, style } => text.to_lowercase().contains(&t.to_lowercase()).then_some(style.as_ref()),
                CfRule::NotContainsText { text: t, style } => (!text.to_lowercase().contains(&t.to_lowercase())).then_some(style.as_ref()),
                CfRule::BeginsWith { text: t, style } => text.to_lowercase().starts_with(&t.to_lowercase()).then_some(style.as_ref()),
                CfRule::EndsWith { text: t, style } => text.to_lowercase().ends_with(&t.to_lowercase()).then_some(style.as_ref()),
                CfRule::Blanks { style } => (v.is_empty() || text.trim().is_empty()).then_some(style.as_ref()),
                CfRule::NoBlanks { style } => (!v.is_empty()).then_some(style.as_ref()),
                CfRule::Errors { style } => v.is_error().then_some(style.as_ref()),
                CfRule::NoErrors { style } => (!v.is_error()).then_some(style.as_ref()),
                CfRule::Duplicate { style } => {
                    (!v.is_empty() && st.counts.get(&text.to_lowercase()).copied().unwrap_or(0) > 1).then_some(style.as_ref())
                }
                CfRule::Unique { style } => {
                    (!v.is_empty() && st.counts.get(&text.to_lowercase()).copied().unwrap_or(0) == 1).then_some(style.as_ref())
                }
                CfRule::Top10 { bottom, percent, count, style } => match v.as_f64() {
                    Some(n) if !st.sorted.is_empty() => {
                        let k = if *percent { ((st.sorted.len() as f64) * *count).floor().max(1.0) as usize } else { *count as usize };
                        let k = k.clamp(1, st.sorted.len());
                        let ok = if *bottom {
                            n <= st.sorted.get(k - 1).copied().unwrap_or(n)
                        } else {
                            n >= st.sorted.get(st.sorted.len() - k).copied().unwrap_or(n)
                        };
                        ok.then_some(style.as_ref())
                    }
                    _ => None,
                },
                CfRule::AboveAverage { below, equal, std_dev, style } => match v.as_f64() {
                    Some(n) => {
                        let thr = st.avg + if *below { -1.0 } else { 1.0 } * st.std * *std_dev as f64;
                        let ok = if *below { n < thr || (*equal && n == thr) } else { n > thr || (*equal && n == thr) };
                        ok.then_some(style.as_ref())
                    }
                    None => None,
                },
                CfRule::TimePeriod { period, style } => match v.as_f64() {
                    Some(n) => {
                        let today = kition_sheet_core::date::now_serial(wb.date_system).floor();
                        let d = n.floor();
                        let wd = kition_sheet_core::date::datetime_from_serial(wb.date_system, today).map(|x| x.weekday as f64).unwrap_or(0.0);
                        let week_start = today - wd;
                        let (ty, tm) =
                            kition_sheet_core::date::datetime_from_serial(wb.date_system, today).map(|x| (x.year, x.month)).unwrap_or((2026, 1));
                        let ym = kition_sheet_core::date::datetime_from_serial(wb.date_system, d).map(|x| (x.year, x.month));
                        let month_off = |k: i32| {
                            let m = tm as i32 + k;
                            let y = ty + (m - 1).div_euclid(12);
                            let m = (m - 1).rem_euclid(12) + 1;
                            ym == Some((y, m as u32))
                        };
                        let ok = match period.as_str() {
                            "yesterday" => d == today - 1.0,
                            "today" => d == today,
                            "tomorrow" => d == today + 1.0,
                            "last7Days" => d > today - 7.0 && d <= today,
                            "lastWeek" => d >= week_start - 7.0 && d < week_start,
                            "thisWeek" => d >= week_start && d < week_start + 7.0,
                            "nextWeek" => d >= week_start + 7.0 && d < week_start + 14.0,
                            "lastMonth" => month_off(-1),
                            "thisMonth" => month_off(0),
                            "nextMonth" => month_off(1),
                            _ => false,
                        };
                        ok.then_some(style.as_ref())
                    }
                    None => None,
                },
                CfRule::ColorScale { stops } => {
                    if let Some(n) = v.as_f64() {
                        let pts: Vec<(f64, [u8; 3])> = stops
                            .iter()
                            .map(|(k, col)| (threshold(wb, sheet, c, &st, k), col.resolve(&wb.theme).unwrap_or([255, 255, 255])))
                            .collect();
                        let rgb = match pts.as_slice() {
                            [(a, ca), (b, cb)] => lerp(*ca, *cb, if b > a { (n - a) / (b - a) } else { 0.0 }),
                            [(a, ca), (m, cm), (b, cb)] => {
                                if n <= *m {
                                    lerp(*ca, *cm, if m > a { (n - a) / (m - a) } else { 0.0 })
                                } else {
                                    lerp(*cm, *cb, if b > m { (n - m) / (b - m) } else { 1.0 })
                                }
                            }
                            _ => [255, 255, 255],
                        };
                        // A rule of higher priority that fills the cell wins over the scale.
                        let filled = out.style.as_ref().is_some_and(|st| st.fill.pattern != PatternType::None);
                        if out.scale_fill.is_none() && !filled {
                            out.scale_fill = Some(rgb);
                            any = true;
                        }
                    }
                    None
                }
                CfRule::DataBar { min, max, color, gradient, show_value } => {
                    if let Some(n) = v.as_f64() {
                        let lo = threshold(wb, sheet, c, &st, min);
                        let hi = threshold(wb, sheet, c, &st, max);
                        let lo = if lo > 0.0 { 0.0 } else { lo };
                        let frac = if hi > lo { ((n - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 1.0 };
                        if out.bar.is_none() {
                            out.bar = Some((
                                (frac as f32) * 0.9 + 0.1 * (frac > 0.0) as u8 as f32,
                                color.resolve(&wb.theme).unwrap_or([0x63, 0x8E, 0xC6]),
                                *gradient,
                            ));
                            out.hide_value |= !show_value;
                            any = true;
                        }
                    }
                    None
                }
                CfRule::IconSet { set, thresholds, reverse, show_value } => {
                    if let Some(n) = v.as_f64() {
                        let k = icon_count(set);
                        // One threshold per icon, the first the lowest icon's floor (as files
                        // store them); without them, the defaults: percent of the span from
                        // the lowest value to the highest (0, 33, 67 for three icons).
                        let cuts: Vec<f64> = if thresholds.len() == k {
                            thresholds.iter().skip(1).map(|t| threshold(wb, sheet, c, &st, t)).collect()
                        } else {
                            (1..k).map(|i| threshold(wb, sheet, c, &st, &CfValueKind::Percent((100.0 * i as f64 / k as f64).round()))).collect()
                        };
                        let mut idx = cuts.iter().filter(|cut| n >= **cut).count();
                        if *reverse {
                            idx = k - 1 - idx.min(k - 1);
                        }
                        if out.icon.is_none() {
                            out.icon = Some((set.clone(), idx.min(k - 1)));
                            out.hide_value |= !show_value;
                            any = true;
                        }
                    }
                    None
                }
            };
            if let Some(st) = matched_style {
                any = true;
                out.style = Some(match out.style.take() {
                    None => st.clone(),
                    // Formats of several rules combine; where they differ, the rule of higher
                    // priority (met first) wins.
                    Some(mut prev) => {
                        combine_under(&mut prev, st, out.scale_fill.is_some());
                        prev
                    }
                });
                if cf.stop_if_true {
                    break;
                }
            }
        }
        any.then_some(out)
    }
}

/// Adds to `top` (the format of a rule of higher priority) the parts `lower` sets that `top`
/// leaves alone; `scaled`: a colour scale of higher priority already fills the cell.
fn combine_under(top: &mut Style, lower: &Style, scaled: bool) {
    if top.fill.pattern == PatternType::None && !scaled {
        top.fill = lower.fill;
    }
    if top.font.color == Color::Auto {
        top.font.color = lower.font.color;
    }
    top.font.bold |= lower.font.bold;
    top.font.italic |= lower.font.italic;
    top.font.strike |= lower.font.strike;
    if top.font.underline == Underline::None {
        top.font.underline = lower.font.underline;
    }
    for (side, under) in [
        (&mut top.borders.left, lower.borders.left),
        (&mut top.borders.right, lower.borders.right),
        (&mut top.borders.top, lower.borders.top),
        (&mut top.borders.bottom, lower.borders.bottom),
    ] {
        if side.is_none() {
            *side = under;
        }
    }
}

/// A rule for some cells, a conditional format's or a data validation's. Its formulas are written for
/// the first cell of its ranges, and each other cell reads them shifted.
pub(crate) trait CellRule: Clone {
    fn cells(&mut self) -> &mut Vec<RangeRef>;
    fn formulas(&mut self) -> Vec<&mut String>;

    /// The same rule once more, as one of its own.
    fn another(&self) -> Self {
        self.clone()
    }

    /// The formulas as they are read; one that is not a formula reads nothing.
    fn parsed(&mut self) -> Vec<Expr> {
        self.formulas().iter().filter_map(|formula| kition_sheet_formula::parse(formula.trim_start_matches('=')).ok()).collect()
    }

    /// Writes the formulas, which are for `from`, for `to`.
    fn written_for(&mut self, from: CellRef, to: CellRef) {
        for formula in self.formulas() {
            *formula = relative(formula, from, to);
        }
    }

    /// Whether the formulas, which are for `from`, find all their cells on the sheet when they are
    /// written for `to`.
    fn reads_from(&mut self, from: CellRef, to: CellRef) -> bool {
        self.lost(from, to, None) <= self.lost(from, from, None)
    }

    /// How many of the cells that the formulas, which are for `from`, read are on no sheet when they are
    /// written for `to`, and once `change` is made.
    fn lost(&mut self, from: CellRef, to: CellRef, change: Option<&Change<'_>>) -> usize {
        self.formulas().iter().map(|formula| lost(formula, from, to, change)).sum()
    }

    /// The cell among those of `ranges` that stay, and the range it is in, for which the formulas, which
    /// are for `from`, lose less by `change` than `than`: the least that there is. A formula is one for
    /// all cells, and where the cell that it reads for one of them goes, it is written for one that still
    /// has its own.
    fn better(&mut self, ranges: &[RangeRef], from: CellRef, change: &Change<'_>, than: usize) -> Option<(CellRef, RangeRef)> {
        let stays = |cell: CellRef| !change.own() || adjust_range(RangeRef::cell(cell), change.edit).is_some();
        let least = self.lost(from, from, None);
        let gone = gone_until(change.edit);
        let formulas = self.parsed();
        // Where all cells read the same ones, none is better than another.
        if !formulas.iter().any(reads_beside) {
            return None;
        }
        let lines = after_the_gone(&formulas, from, change);
        let across = moved_apart(&formulas, from, change);
        let beside = |range: &RangeRef| {
            let (start, near) = (range.start, near(*range, from));
            let (rows, cols) = match gone {
                Some((Axis::Cols, _)) => ([&[start.row, near.row], &across[..]].concat(), [&[start.col, near.col], &lines[..]].concat()),
                _ => ([&[start.row, near.row], &lines[..]].concat(), [&[start.col, near.col], &across[..]].concat()),
            };
            let all = rows.iter().flat_map(|row| cols.iter().map(|col| CellRef::new(*row, *col)));
            all.filter(|cell| range.contains(*cell)).map(|cell| (cell, *range)).collect::<Vec<_>>()
        };
        let starts = ranges.iter().map(|range| (range.start, *range)).chain(ranges.iter().map(|range| (near(*range, from), *range)));
        let others = ranges.iter().flat_map(beside);
        let (mut lost, mut best) = (than, None);
        // The first cell of each range is tried, and of the others some.
        for (to, range) in starts.filter(|(to, _)| stays(*to)).chain(others.filter(|(to, _)| stays(*to)).take(MAX_BEGINS)) {
            let now = self.lost(from, to, Some(change));
            if now < lost {
                (lost, best) = (now, Some((to, range)));
            }
            if lost <= least {
                break;
            }
        }
        best
    }

    /// Takes the cells of `cuts` out of the rule; the others keep it, and it looks at them as before.
    fn cut_cells(&mut self, cuts: &[RangeRef]) {
        let before = self.cells().first().map(|range| range.start);
        for cut in cuts {
            *self.cells() = self.cells().iter().flat_map(|range| crate::cmd::data::subtract_range(*range, cut)).collect();
        }
        let left = self.cells().clone();
        let (Some(from), Some(first)) = (before, left.first()) else { return };
        // The first range from whose first cell nothing they read is off the sheet, else the cells of one
        // from the nearest cell on.
        let nearest = |range: &RangeRef| near(*range, from);
        let mut begin = left.iter().map(|range| range.start).chain(left.iter().map(nearest)).zip(left.iter().chain(&left));
        match begin.find(|(to, _)| self.reads_from(from, *to)) {
            Some((to, range)) => {
                self.written_for(from, to);
                *self.cells() = beginning_with(&left, *range, to);
            }
            None => self.written_for(from, first.start),
        }
    }

    /// The rule before `change`, in as many as it takes for one formula each: where cells go in or out,
    /// some columns (rows) of the rule move and others do not, and so do the cells that they read. The
    /// columns that read cells which go stay in the first one.
    fn apart(mut self, change: &Change<'_>) -> Vec<Self> {
        let (Edit::InsertCells { axis, .. } | Edit::DeleteCells { axis, .. }) = change.edit else { return vec![self] };
        let ranges = self.cells().clone();
        let (Some(from), formulas) = (ranges.first().map(|range| range.start), self.parsed()) else { return vec![self] };
        if !formulas.iter().any(reads_beside) {
            return vec![self];
        }
        let least = self.lost(from, from, None);
        let lines = after_the_gone(&formulas, from, change);
        let after = |range: RangeRef| if change.own() { adjust_range(range, change.edit) } else { Some(range) };
        // The first cell of a piece that loses nothing it reads, and the formulas for where it is then.
        let begins = |piece: RangeRef| {
            let own = if change.own() { first_left(piece, change.edit) } else { Some(piece.start) };
            let beside = lines.iter().map(|line| match axis {
                Axis::Rows => CellRef::new(*line, piece.start.col),
                Axis::Cols => CellRef::new(piece.start.row, *line),
            });
            own.into_iter().chain(beside).filter(|cell| piece.contains(*cell)).find_map(|cell| {
                let at = after(RangeRef::cell(cell))?.start;
                let now: Vec<Expr> =
                    formulas.iter().map(|formula| adjust(shifted(formula, from, cell), change.host, change.target, change.edit)).collect();
                (now.iter().map(lost_in).sum::<usize>() <= least).then_some((cell, at, now))
            })
        };
        let across = moved_apart(&formulas, from, change);
        // The pieces of each rule, those that lose what they read with the first.
        let mut kinds: Vec<(CellRef, Vec<Expr>)> = Vec::new();
        let mut rules: Vec<Vec<(RangeRef, CellRef)>> = vec![Vec::new()];
        for range in &ranges {
            let mut last = None;
            for piece in cut_at(*range, *axis, &across) {
                let found = begins(piece);
                let begin = found.as_ref().map_or(piece.start, |(cell, ..)| *cell);
                let kind = found.map_or(0, |(_, at, now)| {
                    let same =
                        |(first, formulas): &(CellRef, Vec<Expr>)| formulas.iter().zip(&now).all(|(one, now)| shifted(one, *first, at) == *now);
                    kinds.iter().position(same).unwrap_or_else(|| {
                        kinds.push((at, now));
                        kinds.len() - 1
                    })
                });
                if rules.len() <= kind {
                    rules.resize(kind + 1, Vec::new());
                }
                let Some(pieces) = rules.get_mut(kind) else { continue };
                match pieces.last_mut().filter(|_| last == Some(kind)) {
                    Some((one, _)) => one.end = piece.end,
                    None => pieces.push((piece, begin)),
                }
                last = Some(kind);
            }
        }
        if kinds.len() < 2 {
            return vec![self];
        }
        let mut apart = Vec::with_capacity(rules.len());
        for (place, pieces) in rules.into_iter().enumerate() {
            let cells: Vec<RangeRef> = pieces.iter().map(|(range, _)| *range).collect();
            let Some((range, begin)) = pieces.first() else { continue };
            let mut rule = if place == 0 { self.clone() } else { self.another() };
            // The first one goes on from the cell that the formulas are written for.
            let begin = if place == 0 { range.start } else { *begin };
            rule.written_for(from, begin);
            *rule.cells() = beginning_with(&cells, *range, begin);
            apart.push(rule);
        }
        apart
    }

    /// Takes the ranges to where their cells are after `edit` on their sheet, which is called `sheet`: a
    /// range of which only some columns (rows) move is several after it. The formulas are not yet
    /// adjusted to the edit; they are for the first cell, and where this one goes or loses what it reads,
    /// for another one.
    fn move_cells(&mut self, edit: &Edit, sheet: &str) {
        let ranges = std::mem::take(self.cells());
        let Some(from) = ranges.first().map(|range| range.start) else { return };
        let change = Change { host: sheet, target: sheet, edit };
        let beside = self.parsed().iter().any(reads_beside);
        // Each with the cell that is its first one after the edit.
        let pieces = ranges.iter().flat_map(|range| moving_together(*range, edit));
        let mut left: Vec<(RangeRef, CellRef)> =
            pieces.filter_map(|piece| Some((adjust_range(piece, edit)?, first_left(piece, edit).unwrap_or(piece.start)))).collect();
        let least = self.lost(from, from, None);
        let (mut lost, mut begin) = (usize::MAX, 0);
        for (place, (_, to)) in left.iter().enumerate().take(if beside { usize::MAX } else { 1 }) {
            let now = self.lost(from, *to, Some(&change));
            if now < lost {
                (lost, begin) = (now, place);
            }
            if lost <= least {
                break;
            }
        }
        if left.is_empty() {
            return;
        }
        if lost > least
            && let Some((to, range)) = self.better(&ranges, from, &change, lost)
        {
            self.written_for(from, to);
            *self.cells() = beginning_with(&ranges, range, to);
            // The first cell stays now, and there is none that loses less.
            return self.move_cells(edit, sheet);
        }
        if let Some(first) = left.get_mut(..=begin) {
            first.rotate_right(1);
        }
        if let Some((_, to)) = left.first() {
            self.written_for(from, *to);
        }
        *self.cells() = left.into_iter().map(|(range, _)| range).collect();
    }

    /// Writes the formulas for a cell that loses nothing it reads by `change` on another sheet, where the
    /// first one does.
    fn hold(&mut self, change: &Change<'_>) {
        let Some(from) = self.cells().first().map(|range| range.start) else { return };
        let lost = self.lost(from, from, Some(change));
        if lost <= self.lost(from, from, None) {
            return;
        }
        let ranges = self.cells().clone();
        if let Some((to, range)) = self.better(&ranges, from, change, lost) {
            self.written_for(from, to);
            *self.cells() = beginning_with(&ranges, range, to);
        }
    }
}

/// Takes the rules of a sheet through `change`, of which the formulas do not know yet. One that is
/// several after it is so in its place; one whose cells all go is no more.
pub(crate) fn take_through<R: CellRule>(rules: &mut Vec<R>, change: &Change<'_>) {
    for mut rule in std::mem::take(rules).into_iter().flat_map(|rule| rule.apart(change)) {
        if change.own() {
            rule.move_cells(change.edit, change.host);
            if rule.cells().is_empty() {
                continue;
            }
        } else {
            rule.hold(change);
        }
        rules.push(rule);
    }
}

/// How many cells beside the first ones of its ranges are tried to be a rule's first one.
const MAX_BEGINS: usize = 256;

/// An edit of the rows, columns or cells of the sheet `target`, for a rule on the sheet `host`.
pub(crate) struct Change<'a> {
    pub(crate) host: &'a str,
    pub(crate) target: &'a str,
    pub(crate) edit: &'a Edit,
}

impl Change<'_> {
    fn own(&self) -> bool {
        self.host.eq_ignore_ascii_case(self.target)
    }
}

/// How many cells the rule formula `text`, written for `from`, reads that are on no sheet when it is
/// written for `to`, and once `change` is made.
fn lost(text: &str, from: CellRef, to: CellRef, change: Option<&Change<'_>>) -> usize {
    let Ok(formula) = kition_sheet_formula::parse(text.trim_start_matches('=')) else { return 0 };
    let mut now = shifted(&formula, from, to);
    if let Some(change) = change {
        now = adjust(now, change.host, change.target, change.edit);
    }
    lost_in(&now)
}

/// How many cells `formula` reads that are on no sheet.
fn lost_in(formula: &Expr) -> usize {
    let mut lost = 0;
    formula.walk(&mut |part| lost += usize::from(matches!(part, Expr::Error(CellError::Ref))));
    lost
}

/// `formula`, written for `from`, as it is for `to`.
fn shifted(formula: &Expr, from: CellRef, to: CellRef) -> Expr {
    shift_relative(formula.clone(), i64::from(to.row) - i64::from(from.row), i64::from(to.col) - i64::from(from.col))
}

/// The first row (column) after those that `edit` deletes.
fn gone_until(edit: &Edit) -> Option<(Axis, u32)> {
    match edit {
        Edit::Delete { axis, at, count } => Some((*axis, at.saturating_add(*count))),
        Edit::DeleteCells { axis: Axis::Rows, range } => Some((Axis::Rows, range.end.row + 1)),
        Edit::DeleteCells { axis: Axis::Cols, range } => Some((Axis::Cols, range.end.col + 1)),
        _ => None,
    }
}

/// The rows (columns) that the cells named in `formula` have from where it stands, each end of a range
/// of its own; where `change` is given, of those alone that are on its sheet.
fn named_from_here(formula: &Expr, axis: Axis, change: Option<&Change<'_>>) -> Vec<u32> {
    let mut lines = Vec::new();
    formula.walk(&mut |part| {
        let Expr::Ref(read) = part else { return };
        let there = change.is_none_or(|change| match &read.sheet {
            SheetSel::Current => change.own(),
            SheetSel::Named(name) => name.eq_ignore_ascii_case(change.target),
            SheetSel::Span(..) => false,
        });
        let line = |cell: &kition_sheet_formula::Anchor| if axis == Axis::Rows { (cell.row, cell.row_abs) } else { (cell.col, cell.col_abs) };
        let ends = match (&read.kind, axis) {
            (RefKind::Cell(cell), _) => vec![line(cell)],
            (RefKind::Range(first, last), _) => vec![line(first), line(last)],
            (RefKind::Rows(first, fixed, last, set), Axis::Rows) | (RefKind::Cols(first, fixed, last, set), Axis::Cols) => {
                vec![(*first, *fixed), (*last, *set)]
            }
            _ => Vec::new(),
        };
        lines.extend(ends.into_iter().filter(|(_, fixed)| there && !fixed).map(|(line, _)| line));
    });
    lines
}

/// Whether `formula` reads other cells from another place.
fn reads_beside(formula: &Expr) -> bool {
    [Axis::Rows, Axis::Cols].into_iter().any(|axis| !named_from_here(formula, axis, None).is_empty())
}

/// The rows (columns) in which a cell stands when `formulas`, written for `from`, read there each of
/// `lines`, and `lines` themselves; in order.
fn reading(formulas: &[Expr], from: CellRef, axis: Axis, change: &Change<'_>, lines: &[u32]) -> Vec<u32> {
    let own = i64::from(if axis == Axis::Rows { from.row } else { from.col });
    let named: Vec<u32> = formulas.iter().flat_map(|formula| named_from_here(formula, axis, Some(change))).collect();
    let there = |line: u32| named.iter().filter_map(move |named| u32::try_from(i64::from(line) - i64::from(*named) + own).ok());
    let mut all: Vec<u32> = lines.iter().flat_map(|line| std::iter::once(*line).chain(there(*line))).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The first rows (columns) of a cell for which rule formulas, written for `from`, read what is after
/// those that `change` deletes: for each cell they name from where they stand, and for the cell itself.
fn after_the_gone(formulas: &[Expr], from: CellRef, change: &Change<'_>) -> Vec<u32> {
    let Some((axis, end)) = gone_until(change.edit) else { return Vec::new() };
    reading(formulas, from, axis, change, &[end])
}

/// Where `change` puts cells in or takes some out, the columns (rows) from which on the cells of a rule
/// move by it or no longer do, or those that its formulas, written for `from`, read.
fn moved_apart(formulas: &[Expr], from: CellRef, change: &Change<'_>) -> Vec<u32> {
    match change.edit {
        Edit::InsertCells { axis: Axis::Rows, range } | Edit::DeleteCells { axis: Axis::Rows, range } => {
            reading(formulas, from, Axis::Cols, change, &[range.start.col, range.end.col + 1])
        }
        Edit::InsertCells { axis: Axis::Cols, range } | Edit::DeleteCells { axis: Axis::Cols, range } => {
            reading(formulas, from, Axis::Rows, change, &[range.start.row, range.end.row + 1])
        }
        _ => Vec::new(),
    }
}

/// `range` in pieces beside each other, a new one from each of `lines` on, which are in order: the
/// columns for cells that move along `Axis::Rows`, else the rows.
fn cut_at(range: RangeRef, axis: Axis, lines: &[u32]) -> Vec<RangeRef> {
    let (first, last) = if axis == Axis::Rows { (range.start.col, range.end.col) } else { (range.start.row, range.end.row) };
    let begins: Vec<u32> = std::iter::once(first).chain(lines.iter().copied().filter(|line| *line > first && *line <= last)).collect();
    let ends = begins.iter().skip(1).map(|line| line - 1).chain(std::iter::once(last));
    let piece = |(begin, end): (&u32, u32)| match axis {
        Axis::Rows => RangeRef::new(CellRef::new(range.start.row, *begin), CellRef::new(range.end.row, end)),
        Axis::Cols => RangeRef::new(CellRef::new(*begin, range.start.col), CellRef::new(end, range.end.col)),
    };
    begins.iter().zip(ends).map(piece).collect()
}

/// The cells of `range` in pieces that each move as one by `edit`, the one with the first cell first:
/// cells put in or deleted move those below (beside) them in their own columns (rows) only.
fn moving_together(range: RangeRef, edit: &Edit) -> Vec<RangeRef> {
    let (Edit::InsertCells { axis, range: at } | Edit::DeleteCells { axis, range: at }) = edit else { return vec![range] };
    let (band, reached) = match axis {
        Axis::Rows => (RangeRef::cols(at.start.col, at.end.col), range.end.row >= at.start.row),
        Axis::Cols => (RangeRef::rows(at.start.row, at.end.row), range.end.col >= at.start.col),
    };
    let Some(moves) = range.intersection(&band).filter(|moves| reached && *moves != range) else { return vec![range] };
    let mut pieces = crate::cmd::data::subtract_range(range, &band);
    pieces.insert(if moves.start == range.start { 0 } else { pieces.len() }, moves);
    pieces
}

/// The cell of `range` nearest to `cell`.
fn near(range: RangeRef, cell: CellRef) -> CellRef {
    CellRef::new(cell.row.clamp(range.start.row, range.end.row), cell.col.clamp(range.start.col, range.end.col))
}

/// `ranges` with the cells of `range`, one of them, from `first` on before all others.
fn beginning_with(ranges: &[RangeRef], range: RangeRef, first: CellRef) -> Vec<RangeRef> {
    let begin = RangeRef::new(first, range.end);
    let others = ranges.iter().filter(|one| **one != range).copied();
    std::iter::once(begin).chain(crate::cmd::data::subtract_range(range, &begin)).chain(others).collect()
}

impl CellRule for CondFormat {
    /// What the file says of the rule goes with the one that keeps its place there.
    fn another(&self) -> Self {
        CondFormat { in_file: FileRule::default(), ..self.clone() }
    }

    fn cells(&mut self) -> &mut Vec<RangeRef> {
        &mut self.ranges
    }

    fn formulas(&mut self) -> Vec<&mut String> {
        match &mut self.rule {
            CfRule::CellIs { a, b, .. } => std::iter::once(a).chain(b).collect(),
            CfRule::Expression { formula, .. } => vec![formula],
            _ => Vec::new(),
        }
    }
}

impl CellRule for Validation {
    fn cells(&mut self) -> &mut Vec<RangeRef> {
        &mut self.ranges
    }

    fn formulas(&mut self) -> Vec<&mut String> {
        // Typed entries are a text, and no formula.
        if self.kind == ValidationKind::List && self.f1.trim_start().starts_with('"') {
            return Vec::new();
        }
        std::iter::once(&mut self.f1).chain(&mut self.f2).collect()
    }
}

/// The cell of `range`, as it is before `edit`, that is its first one after it; `None` where only cells
/// from outside the range come to its first line.
fn first_left(range: RangeRef, edit: &Edit) -> Option<CellRef> {
    let first = range.start;
    if adjust_range(RangeRef::cell(first), edit).is_some() {
        return Some(first);
    }
    let next = match edit {
        Edit::Delete { axis: Axis::Rows, at, count } => CellRef::new(at.saturating_add(*count), first.col),
        Edit::Delete { axis: Axis::Cols, at, count } => CellRef::new(first.row, at.saturating_add(*count)),
        Edit::DeleteCells { axis: Axis::Rows, range } => CellRef::new(range.end.row + 1, first.col),
        Edit::DeleteCells { axis: Axis::Cols, range } => CellRef::new(first.row, range.end.col + 1),
        _ => first,
    };
    range.contains(next).then_some(next)
}

/// Shifts a rule formula written for the top-left cell of the range to `c`.
pub(crate) fn relative(f: &str, first: CellRef, c: CellRef) -> String {
    if first == c {
        return f.to_string();
    }
    let Ok(written) = kition_sheet_formula::parse(f.trim_start_matches('=')) else { return f.to_string() };
    let now = shift_relative(written.clone(), c.row as i64 - first.row as i64, c.col as i64 - first.col as i64);
    // One that reads the same cells everywhere stays as it is written.
    if now == written { f.to_string() } else { kition_sheet_formula::print(&now) }
}
