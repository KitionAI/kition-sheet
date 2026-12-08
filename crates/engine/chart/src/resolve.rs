//! Pulls chart data (names, categories, values, formats, colours) out of a workbook.

use kition_sheet_calc::evaluate;
use kition_sheet_core::{CellRef, RangeRef, Value, number_to_text};
use kition_sheet_model::stored::{BarType, Cells, Fill, NumberData, SeriesName};
use kition_sheet_model::{Chart, Plot, Theme, Workbook, chart_words, style::apply_tint};
use kition_sheet_numfmt::{NumberFormat, format_value};

use crate::{ChartData, Rgba, SeriesData, paint_rgba};

/// Cap on points per series (keeps whole-column references from exploding).
pub(crate) const MAX_POINTS: usize = 100_000;
/// Cap on series per chart.
pub(crate) const MAX_SERIES: usize = 255;

/// Tints used for series beyond the six theme accents: lighter, darker, lighter still…
const CYCLE_TINTS: [f64; 6] = [0.0, 0.4, -0.25, 0.6, -0.5, 0.2];

/// Colour of the `i`-th series: theme accents 1–6, then tinted variations of them.
pub fn series_color(theme: &Theme, i: usize) -> Rgba {
    let accent = i % 6;
    let cycle = (i / 6) % CYCLE_TINTS.len();
    let base = theme.colors.get(4 + accent).copied().unwrap_or(0x156082);
    let rgb = [(base >> 16) as u8, (base >> 8) as u8, base as u8];
    let tint = CYCLE_TINTS.get(cycle).copied().unwrap_or(0.0);
    let [r, g, b] = apply_tint(rgb, tint);
    [r, g, b, 0xFF]
}

/// The first `n` series colours for `theme`.
pub fn default_palette(theme: &Theme, n: usize) -> Vec<Rgba> {
    (0..n.min(4096)).map(|i| series_color(theme, i)).collect()
}

/// Splits `Sheet!A1:B2` / `'My Sheet'!$A$1` / `A1:B2` into a sheet index and range.
fn parse_ref(wb: &Workbook, sheet: usize, formula: &str) -> Option<(usize, RangeRef)> {
    let f = formula.trim().trim_start_matches('=').trim();
    let (sh, addr) = match f.rfind('!') {
        Some(i) => {
            let name = f.get(..i)?.trim();
            let name = name.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')).map(|n| n.replace("''", "'")).unwrap_or_else(|| name.to_string());
            (wb.sheet_index(&name)?, f.get(i + 1..)?)
        }
        None => (sheet, f),
    };
    let r = RangeRef::parse(addr)?;
    Some((sh, r))
}

/// Evaluates a series formula to a flat list of values (row-major), capped.
fn eval_list(wb: &Workbook, sheet: usize, formula: &str) -> Vec<Value> {
    let f = formula.trim();
    if f.is_empty() {
        return vec![];
    }
    match evaluate(wb, sheet, CellRef::default(), f) {
        Value::Array(a) => a.iter().take(MAX_POINTS).cloned().collect(),
        v => vec![v],
    }
}

fn to_num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) if n.is_finite() => Some(*n),
        _ => None,
    }
}

fn nums(wb: &Workbook, sheet: usize, formula: &str) -> Vec<Option<f64>> {
    eval_list(wb, sheet, formula).iter().map(to_num).collect()
}

/// Number format code of the first cell of a reference ("General" when not a reference).
fn ref_format(wb: &Workbook, sheet: usize, formula: &str) -> String {
    parse_ref(wb, sheet, formula)
        .and_then(|(sh, r)| wb.sheet(sh).map(|s| wb.styles.get(s.style_id(r.start)).num_fmt.0.to_string()))
        .unwrap_or_else(|| "General".into())
}

fn value_text(v: &Value) -> String {
    match v {
        Value::Empty => String::new(),
        Value::Number(n) => number_to_text(*n),
        Value::Text(t) => t.to_string(),
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        Value::Error(e) => e.as_str().into(),
        Value::Array(a) => a.get(0, 0).map(value_text).unwrap_or_default(),
    }
}

/// Category labels, formatted with each source cell's number format (dates, currency…).
fn category_texts(wb: &Workbook, sheet: usize, formula: &str) -> Vec<String> {
    let vals = eval_list(wb, sheet, formula);
    let cells: Option<(usize, RangeRef)> = parse_ref(wb, sheet, formula);
    let src = cells.and_then(|(sh, r)| wb.sheet(sh).map(|s| (s, r)));
    vals.iter()
        .enumerate()
        .map(|(i, v)| {
            if let (Some((s, r)), Value::Number(_)) = (src, v) {
                let w = r.width().max(1) as usize;
                let at = r.start.offset((i / w) as i64, (i % w) as i64);
                if let Some(c) = at {
                    let code = &wb.styles.get(s.style_id(c)).num_fmt.0;
                    if !code.eq_ignore_ascii_case("general") {
                        return format_value(v, &NumberFormat::parse(code), wb.date_system).text;
                    }
                }
            }
            value_text(v)
        })
        .collect()
}

/// A series name: a reference's cells' texts (the first eight not empty, joined by spaces), or
/// the text itself.
fn series_name(wb: &Workbook, sheet: usize, name: &SeriesName) -> String {
    match name {
        SeriesName::Text(t) => t.clone(),
        SeriesName::Ref(r) => {
            let vals = eval_list(wb, sheet, &r.formula);
            let parts: Vec<String> = vals.iter().map(value_text).filter(|s| !s.is_empty()).take(8).collect();
            parts.join(" ")
        }
    }
}

/// A series' numbers: inline, or what its reference holds.
fn numbers(wb: &Workbook, sheet: usize, d: &NumberData) -> Vec<Option<f64>> {
    match d {
        NumberData::Values(v) => v.iter().take(MAX_POINTS).copied().collect(),
        NumberData::Ref(r) => nums(wb, sheet, &r.formula),
    }
}

/// The workbook's cells as a chart reads its references (`stored::Cells`): numbers as the cells
/// hold them, texts with each cell's number format (dates, currency…).
pub struct WorkbookCells<'a> {
    pub wb: &'a Workbook,
    /// The sheet a reference without a sheet name is on.
    pub sheet: usize,
}

impl Cells for WorkbookCells<'_> {
    fn numbers(&mut self, formula: &str) -> Vec<Option<f64>> {
        nums(self.wb, self.sheet, formula)
    }
    fn texts(&mut self, formula: &str) -> Vec<String> {
        category_texts(self.wb, self.sheet, formula)
    }
}

/// Evaluates a chart's series formulas: names, values, categories (default "1", "2", …), X
/// values (scatter/bubble), bubble sizes, number formats and colours (explicit, else the
/// default palette derived from the workbook theme accents).
pub fn resolve(wb: &Workbook, sheet: usize, chart: &Chart) -> ChartData {
    let plot = Plot::of(chart);
    let numeric_x = plot.is_xy();
    let mut series = Vec::new();
    let mut categories: Option<Vec<String>> = (!chart.categories.is_empty()).then(|| chart.categories.iter().take(MAX_POINTS).cloned().collect());
    for (i, s) in chart.series.iter().take(MAX_SERIES).enumerate() {
        let values = numbers(wb, sheet, &s.values);
        let name = Some(series_name(wb, sheet, &s.name)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Series{}", i + 1));
        let color = match &s.fill {
            Some(Fill::Solid(c)) => paint_rgba(c, &wb.theme),
            _ => None,
        }
        .map(|[r, g, b, _]| [r, g, b, 0xFF])
        .unwrap_or_else(|| series_color(&wb.theme, i));
        let kind = Plot::of_series(chart, s);
        // X values (a series given only categories takes them as its X values).
        let x_values = s.x_values.clone().or_else(|| s.categories.clone().map(NumberData::Ref));
        let x = match (&x_values, numeric_x || kind.is_xy()) {
            // X values with text in them (labels) are ignored: the points are numbered 1..n.
            (Some(NumberData::Ref(r)), true) => {
                Some(eval_list(wb, sheet, &r.formula)).filter(|xs| !xs.iter().any(Value::is_text)).map(|xs| xs.iter().map(to_num).collect())
            }
            (Some(NumberData::Values(v)), true) => Some(v.iter().take(MAX_POINTS).copied().collect()),
            _ => None,
        };
        // The categories are the first series' that has them (a scatter chart's: its X values).
        if categories.is_none()
            && let Some(f) = s.categories.as_ref().map(|r| r.formula.as_str()).or(match &s.x_values {
                Some(NumberData::Ref(r)) => Some(r.formula.as_str()),
                _ => None,
            })
        {
            let c = category_texts(wb, sheet, f);
            if !c.is_empty() {
                categories = Some(c);
            }
        }
        let sizes = s.sizes.as_ref().map(|d| numbers(wb, sheet, d));
        series.push(SeriesData {
            name,
            values,
            x,
            sizes,
            color,
            kind,
            secondary: s.secondary,
            smooth: s.smooth,
            number_format: match &s.values {
                NumberData::Ref(r) => ref_format(wb, sheet, &r.formula),
                NumberData::Values(_) => "General".into(),
            },
            trendline: s
                .trendline
                .as_ref()
                .and_then(|t| {
                    // The shared drawing takes the trendline's code; the stored word names it.
                    Some(kition_office_core::chart::Trendline {
                        kind: chart_words::trendline_code(&t.kind)?.to_string(),
                        order: t.order,
                        period: t.period,
                        forward: t.forward,
                        backward: t.backward,
                    })
                })
                .filter(|t| t.check().is_ok()),
            error_bars: s
                .error_bars
                .as_ref()
                .filter(|e| e.bar_type == BarType::Both && e.kind != chart_words::CUSTOM_ERROR_BARS)
                .and_then(|e| Some(kition_office_core::chart::ErrorBars { kind: chart_words::error_bars_code(&e.kind)?.to_string(), value: e.value }))
                .filter(|e| e.check().is_ok()),
            line_width: s.stroke.width.filter(|w| w.is_finite() && *w >= 0.0).map(|w| w.min(100.0) as f32),
            marker: s.marker.clone(),
            totals: s.totals.clone(),
        });
    }
    let n = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let categories = categories.unwrap_or_else(|| (1..=n).map(|i| i.to_string()).collect());
    // Slices take the first series' points' own colours, else the first one its series' colour
    // and the others the workbook theme's accents in turn.
    let points = if matches!(plot, Plot::Pie | Plot::Doughnut | Plot::Treemap | Plot::Sunburst) {
        let first = series.first().map(|s| s.values.len()).unwrap_or(0).min(MAX_POINTS);
        let own = chart.series.first().map(|s| s.points.as_slice()).unwrap_or(&[]);
        (0..first)
            .map(|j| {
                let own = own.iter().find(|p| p.index == j).and_then(|p| match &p.fill {
                    Some(Fill::Solid(c)) => paint_rgba(c, &wb.theme),
                    _ => None,
                });
                match own {
                    Some([r, g, b, _]) => [r, g, b, 0xFF],
                    None if j == 0 => series.first().map(|s| s.color).unwrap_or_else(|| series_color(&wb.theme, 0)),
                    None => series_color(&wb.theme, j),
                }
            })
            .collect()
    } else {
        vec![]
    };
    ChartData { plot, categories, series, points }
}
