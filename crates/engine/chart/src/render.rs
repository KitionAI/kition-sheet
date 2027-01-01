//! Chart layout: title, legend, axes and every chart kind, drawn into [`Prim`]s.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};

use kition_office_core::chart::LegendPos;
use kition_sheet_model::stored::Axis;
use kition_sheet_model::{Chart, MainAxes, Plot, Theme};

use crate::axis::{Fmt, Scale, clean, fixed_scale, nice_scale, with_bounds};
use crate::resolve::{MAX_POINTS, MAX_SERIES, series_color};
use crate::{ChartData, HAlign, Measure, Prim, Rgba, SeriesData, VAlign};

pub(crate) const TEXT: Rgba = [0x59, 0x59, 0x59, 0xFF];
const DARK_TEXT: Rgba = [0x26, 0x26, 0x26, 0xFF];
const GRID: Rgba = [0xD9, 0xD9, 0xD9, 0xFF];
const AXIS: Rgba = [0xBF, 0xBF, 0xBF, 0xFF];
const WHITE: Rgba = [0xFF, 0xFF, 0xFF, 0xFF];
const STOCK: Rgba = [0x40, 0x40, 0x40, 0xFF];

/// A chart's automatic colours, the ones the file leaves to the app: the chart area behind it (and
/// the edges that part its marks, bars and slices), automatic text, gridlines, axis lines, and a
/// stock chart's ink. Series and point colours are the file's (or the theme's) and stay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChartPalette {
    pub background: Rgba,
    pub text: Rgba,
    pub grid: Rgba,
    pub axis: Rgba,
    pub stock: Rgba,
}

impl ChartPalette {
    /// The colours every chart has always had: on white, as the file and every picture of it.
    pub const LIGHT: ChartPalette = ChartPalette { background: WHITE, text: TEXT, grid: GRID, axis: AXIS, stock: STOCK };
    /// On the editor's dark grid (#1e1e1e): text at WCAG AA, gridlines and axes as visible as the
    /// light ones are.
    pub const DARK: ChartPalette = ChartPalette {
        background: [0x1E, 0x1E, 0x1E, 0xFF],
        text: [0xBF, 0xBF, 0xC4, 0xFF],
        grid: [0x3E, 0x3E, 0x42, 0xFF],
        axis: [0x6A, 0x6A, 0x70, 0xFF],
        stock: [0xC8, 0xC8, 0xCC, 0xFF],
    };
}
pub(crate) const UP: Rgba = [0x3E, 0x9B, 0x5F, 0xFF];
pub(crate) const DOWN: Rgba = [0xD6, 0x4F, 0x45, 0xFF];

const TITLE_SIZE: f32 = 14.0;
const LABEL_SIZE: f32 = 9.0;
const AXIS_TITLE_SIZE: f32 = 10.0;
/// Most categories drawn by category-axis charts.
const MAX_CATS: usize = 20_000;
/// Lines with more points than this are decimated (min/max per pixel column).
const MAX_LINE_PTS: usize = 2000;
/// Most markers per series (after de-duplicating by pixel).
const MAX_MARKERS: usize = 5000;
/// Data labels are skipped when a series has more points than this.
const MAX_LABELS: usize = 200;

#[derive(Clone, Copy, Debug)]
struct Bx {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Bx {
    fn right(&self) -> f32 {
        self.x + self.w
    }
    fn bottom(&self) -> f32 {
        self.y + self.h
    }
    fn ok(&self) -> bool {
        self.w.is_finite() && self.h.is_finite() && self.w > 4.0 && self.h > 4.0
    }
    fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
}

struct Ctx<'a> {
    out: Vec<Prim>,
    m: &'a dyn Measure,
    p: &'a ChartPalette,
}

impl Ctx<'_> {
    fn tw(&self, s: &str, size: f32) -> f32 {
        let w = self.m.text_width(s, size, false);
        if w.is_finite() { w.max(0.0) } else { 0.0 }
    }
    fn fit(&self, s: &str, size: f32, maxw: f32) -> String {
        if self.tw(s, size) <= maxw {
            return s.to_string();
        }
        let chars: Vec<char> = s.chars().collect();
        let mut n = chars.len().min(400);
        while n > 0 {
            n -= 1;
            let t: String = chars.iter().take(n).collect::<String>() + "…";
            if self.tw(&t, size) <= maxw {
                return if n == 0 { String::new() } else { t };
            }
        }
        String::new()
    }
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, x: f32, y: f32, s: &str, size: f32, color: Rgba, align: HAlign, valign: VAlign) {
        if s.is_empty() {
            return;
        }
        self.out.push(Prim::Text { x, y, text: s.to_string(), size, color, bold: false, align, valign, rotation: 0.0 });
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: Rgba, stroke: Option<(Rgba, f32)>) {
        self.out.push(Prim::Rect { x, y, w, h, fill: Some(fill), stroke, radius: 0.0 });
    }
    fn line(&mut self, pts: Vec<[f32; 2]>, color: Rgba, width: f32) {
        if pts.len() >= 2 {
            self.out.push(Prim::Line { pts, color, width, dash: false });
        }
    }
    fn hline(&mut self, x0: f32, x1: f32, y: f32, color: Rgba, width: f32) {
        self.line(vec![[x0, y], [x1, y]], color, width);
    }
    fn vline(&mut self, x: f32, y0: f32, y1: f32, color: Rgba, width: f32) {
        self.line(vec![[x, y0], [x, y1]], color, width);
    }
}

/// Text colour readable on `fill`.
fn on(fill: Rgba) -> Rgba {
    let l = 0.299 * fill[0] as f32 + 0.587 * fill[1] as f32 + 0.114 * fill[2] as f32;
    if l < 150.0 { WHITE } else { DARK_TEXT }
}

/// How a legend entry's swatch is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swatch {
    Box,
    Line,
    LineMarker,
    Marker,
}

/// The kind a series is drawn as (per-series kinds only apply to combo charts).
fn plot_kind(data: &ChartData, s: &SeriesData) -> Plot {
    if data.plot == Plot::Combo { if s.kind == Plot::Combo { Plot::Line } else { s.kind } } else { data.plot }
}

/// Where the chart's data labels sit, as DrawingML names it; `None`: the type's.
fn label_pos(chart: &Chart) -> Option<&'static str> {
    chart.labels.position.map(|p| p.name())
}

/// The X (category) axis as set; the type's automatic one when none is.
fn x_axis(chart: &Chart) -> Axis {
    chart.category_axis().cloned().unwrap_or_default()
}

/// The value axis as set; the type's automatic one when none is.
fn y_axis(chart: &Chart) -> Axis {
    chart.value_axis().cloned().unwrap_or_default()
}

/// Whether the value axis has major gridlines.
fn gridlines(chart: &Chart) -> bool {
    chart.value_axis().is_some_and(|a| a.major_gridlines.is_some())
}

/// Colour of point `j` for charts that colour by point (pie, doughnut, treemap, sunburst).
fn point_color(data: &ChartData, j: usize) -> Rgba {
    match (data.points.get(j), j, data.series.first()) {
        (Some(c), _, _) => *c,
        (None, 0, Some(s)) => s.color,
        _ => series_color(&Theme::default(), j),
    }
}

fn first_len(data: &ChartData) -> usize {
    data.series.first().map(|s| s.values.len()).unwrap_or(0)
}

fn cat_label(data: &ChartData, j: usize) -> String {
    data.categories.get(j).cloned().unwrap_or_else(|| (j + 1).to_string())
}

/// Legend entries (text, colour, swatch) `render` draws for this chart; empty when hidden.
pub fn legend_entries(chart: &Chart, data: &ChartData) -> Vec<(String, Rgba, Swatch)> {
    if chart.legend.is_none() {
        return vec![];
    }
    match data.plot {
        Plot::Pie | Plot::Doughnut | Plot::Treemap | Plot::Sunburst => {
            let n = first_len(data).min(MAX_CATS);
            (0..n).map(|j| (cat_label(data, j), point_color(data, j), Swatch::Box)).collect()
        }
        Plot::Histogram | Plot::Funnel | Plot::Stock => vec![],
        Plot::Waterfall => {
            if data.series.is_empty() {
                return vec![];
            }
            let total = data.series.first().map(|s| s.color).unwrap_or(TEXT);
            let mut entries = vec![("Increase".into(), UP, Swatch::Box), ("Decrease".into(), DOWN, Swatch::Box)];
            if data.series.first().is_some_and(|s| !s.totals.is_empty()) {
                entries.push(("Total".into(), total, Swatch::Box));
            }
            entries
        }
        _ => data
            .series
            .iter()
            .take(MAX_SERIES)
            .map(|s| {
                let sw = match plot_kind(data, s) {
                    Plot::Line | Plot::StackedLine | Plot::PercentLine | Plot::Radar | Plot::ScatterLines => Swatch::Line,
                    Plot::LineMarkers => Swatch::LineMarker,
                    Plot::Scatter | Plot::Bubble => Swatch::Marker,
                    _ => Swatch::Box,
                };
                (s.name.clone(), s.color, sw)
            })
            .collect(),
    }
}

fn sanitize_vals(v: &[Option<f64>]) -> Vec<Option<f64>> {
    v.iter().take(MAX_POINTS).map(|x| x.filter(|n| n.is_finite()).map(clean)).collect()
}

fn sanitize(d: &ChartData) -> ChartData {
    ChartData {
        plot: d.plot,
        points: d.points.iter().take(MAX_POINTS).copied().collect(),
        categories: d.categories.iter().take(MAX_POINTS).cloned().collect(),
        series: d
            .series
            .iter()
            .take(MAX_SERIES)
            .map(|s| SeriesData {
                name: s.name.clone(),
                values: sanitize_vals(&s.values),
                x: s.x.as_deref().map(sanitize_vals),
                sizes: s.sizes.as_deref().map(sanitize_vals),
                color: s.color,
                kind: s.kind,
                secondary: s.secondary,
                smooth: s.smooth,
                number_format: s.number_format.clone(),
                trendline: s.trendline.clone(),
                error_bars: s.error_bars.clone(),
                line_width: s.line_width,
                marker: s.marker.clone(),
                totals: s.totals.clone(),
            })
            .collect(),
    }
}

fn chart_title(chart: &Chart, data: &ChartData) -> Option<String> {
    match &chart.title {
        Some(t) => Some(t.trim().to_string()).filter(|t| !t.is_empty()),
        None if data.series.len() == 1 => data.series.first().map(|s| s.name.clone()).filter(|t| !t.is_empty()),
        None => None,
    }
}

/// Lays out and draws a chart into a `w`×`h` box at the origin. Empty for a degenerate box.
pub fn render(chart: &Chart, data: &ChartData, w: f32, h: f32, m: &dyn Measure) -> Vec<Prim> {
    render_in(chart, data, w, h, m, &ChartPalette::LIGHT)
}

/// [`render`] with the automatic colours of `palette` (the editor's dark scheme): the series'
/// colours are the same.
pub fn render_in(chart: &Chart, data: &ChartData, w: f32, h: f32, m: &dyn Measure, palette: &ChartPalette) -> Vec<Prim> {
    if !(w.is_finite() && h.is_finite()) || w < 1.0 || h < 1.0 || w > 1e7 || h > 1e7 {
        return vec![];
    }
    let data = sanitize(data);
    let mut ctx = Ctx { out: Vec::new(), m, p: palette };
    ctx.out.push(Prim::Rect { x: 0.0, y: 0.0, w, h, fill: Some(ctx.p.background), stroke: Some((ctx.p.grid, 1.0)), radius: 0.0 });
    let pad = (w.min(h) * 0.04).clamp(2.0, 10.0);
    let mut area = Bx { x: pad, y: pad, w: w - 2.0 * pad, h: h - 2.0 * pad };
    if let Some(t) = chart_title(chart, &data) {
        let size = TITLE_SIZE.min(h * 0.12).max(4.0);
        let t = ctx.fit(&t, size, area.w);
        ctx.text(w / 2.0, area.y, &t, size, ctx.p.text, HAlign::Center, VAlign::Top);
        let used = size * 1.3 + 4.0;
        area.y += used;
        area.h -= used;
    }
    let entries = legend_entries(chart, &data);
    if !entries.is_empty()
        && area.ok()
        && let Some(pos) = chart.legend
    {
        area = draw_legend(&mut ctx, &entries, pos, area);
    }
    if area.ok() && !data.series.is_empty() {
        draw_kind(&mut ctx, chart, &data, area);
    }
    finalize(ctx.out, w, h)
}

fn draw_kind(ctx: &mut Ctx, chart: &Chart, data: &ChartData, area: Bx) {
    use Plot::*;
    match data.plot {
        Pie => pie(ctx, chart, data, area, 0.0, false),
        Doughnut => pie(ctx, chart, data, area, 0.5, false),
        Sunburst => pie(ctx, chart, data, area, 0.2, true),
        Treemap => treemap(ctx, chart, data, area),
        Funnel => funnel(ctx, data, area),
        Radar => radar(ctx, chart, data, area),
        _ => {
            let area = axis_titles(ctx, chart, area);
            if !area.ok() {
                return;
            }
            match data.plot {
                Scatter | ScatterLines | Bubble => scatter(ctx, chart, data, area),
                Histogram => histogram(ctx, chart, data, area),
                Waterfall => waterfall(ctx, chart, data, area),
                BoxWhisker => box_whisker(ctx, data, area),
                Stock => stock(ctx, data, area),
                _ => cartesian(ctx, chart, data, area),
            }
        }
    }
}

fn axis_titles(ctx: &mut Ctx, chart: &Chart, mut area: Bx) -> Bx {
    let lh = AXIS_TITLE_SIZE * 1.4 + 2.0;
    if let Some(t) = chart.category_axis().and_then(|a| a.title.as_deref()).map(str::trim).filter(|t| !t.is_empty()) {
        let t = ctx.fit(t, AXIS_TITLE_SIZE, area.w);
        ctx.text(area.cx(), area.bottom(), &t, AXIS_TITLE_SIZE, ctx.p.text, HAlign::Center, VAlign::Bottom);
        area.h -= lh;
    }
    if let Some(t) = chart.value_axis().and_then(|a| a.title.as_deref()).map(str::trim).filter(|t| !t.is_empty()) {
        let t = ctx.fit(t, AXIS_TITLE_SIZE, area.h);
        if !t.is_empty() {
            ctx.out.push(Prim::Text {
                x: area.x,
                y: area.cy(),
                text: t,
                size: AXIS_TITLE_SIZE,
                color: ctx.p.text,
                bold: false,
                align: HAlign::Center,
                valign: VAlign::Top,
                rotation: -PI / 2.0,
            });
        }
        area.x += lh;
        area.w -= lh;
    }
    area
}

// ---------------------------------------------------------------- legend

fn swatch_w(sw: Swatch, s: f32) -> f32 {
    if sw == Swatch::Box { s } else { s * 2.0 }
}

fn draw_swatch(ctx: &mut Ctx, sw: Swatch, x: f32, yc: f32, s: f32, color: Rgba) {
    match sw {
        Swatch::Box => ctx.rect(x, yc - s / 2.0, s, s, color, None),
        Swatch::Line => ctx.hline(x, x + 2.0 * s, yc, color, 2.0),
        Swatch::LineMarker => {
            ctx.hline(x, x + 2.0 * s, yc, color, 2.0);
            ctx.out.push(Prim::Circle { cx: x + s, cy: yc, r: s * 0.35, fill: Some(color), stroke: None });
        }
        Swatch::Marker => ctx.out.push(Prim::Circle { cx: x + s, cy: yc, r: s * 0.4, fill: Some(color), stroke: None }),
    }
}

fn draw_legend(ctx: &mut Ctx, entries: &[(String, Rgba, Swatch)], pos: LegendPos, area: Bx) -> Bx {
    let size = LABEL_SIZE;
    let row_h = size * 1.6;
    let s = size * 0.8;
    let gap = 4.0;
    let spacing = size * 1.3;
    let item_w = |ctx: &Ctx, e: &(String, Rgba, Swatch)| swatch_w(e.2, s) + gap + ctx.tw(&e.0, size);
    // A legend at the top right is drawn on the right.
    let pos = if pos == LegendPos::TopRight { LegendPos::Right } else { pos };
    match pos {
        LegendPos::Top | LegendPos::Bottom => {
            let max_rows = ((area.h * 0.3 / row_h).floor() as usize).max(1);
            let mut rows: Vec<Vec<(usize, f32)>> = vec![vec![]];
            let mut cur = 0.0f32;
            for (i, e) in entries.iter().enumerate() {
                let iw = item_w(ctx, e).min(area.w);
                let need = if cur > 0.0 { spacing + iw } else { iw };
                if cur > 0.0 && cur + need > area.w {
                    if rows.len() >= max_rows {
                        break;
                    }
                    rows.push(vec![]);
                    cur = 0.0;
                }
                cur += if cur > 0.0 { spacing + iw } else { iw };
                if let Some(r) = rows.last_mut() {
                    r.push((i, iw));
                }
            }
            let lh = rows.len() as f32 * row_h;
            let y0 = if pos == LegendPos::Bottom { area.bottom() - lh } else { area.y };
            for (ri, row) in rows.iter().enumerate() {
                let total: f32 = row.iter().map(|(_, w)| w).sum::<f32>() + spacing * row.len().saturating_sub(1) as f32;
                let mut x = area.x + (area.w - total).max(0.0) / 2.0;
                let yc = y0 + ri as f32 * row_h + row_h / 2.0;
                for &(i, iw) in row {
                    if let Some(e) = entries.get(i) {
                        draw_swatch(ctx, e.2, x, yc, s, e.1);
                        let sx = swatch_w(e.2, s) + gap;
                        let t = ctx.fit(&e.0, size, (iw - sx).max(0.0) + 0.5);
                        ctx.text(x + sx, yc, &t, size, ctx.p.text, HAlign::Left, VAlign::Middle);
                    }
                    x += iw + spacing;
                }
            }
            let used = lh + 4.0;
            if pos == LegendPos::Bottom { Bx { h: area.h - used, ..area } } else { Bx { y: area.y + used, h: area.h - used, ..area } }
        }
        LegendPos::Left | LegendPos::Right | LegendPos::TopRight => {
            let colw = entries.iter().map(|e| item_w(ctx, e)).fold(0.0f32, f32::max).min(area.w * 0.35);
            let max_rows = ((area.h / row_h).floor() as usize).max(1);
            let n = entries.len().min(max_rows);
            let lh = n as f32 * row_h;
            let y0 = area.y + (area.h - lh).max(0.0) / 2.0;
            let x0 = if pos == LegendPos::Right { area.right() - colw } else { area.x };
            for (i, e) in entries.iter().take(n).enumerate() {
                let yc = y0 + i as f32 * row_h + row_h / 2.0;
                draw_swatch(ctx, e.2, x0, yc, s, e.1);
                let sx = swatch_w(e.2, s) + gap;
                let t = ctx.fit(&e.0, size, (colw - sx).max(0.0) + 0.5);
                ctx.text(x0 + sx, yc, &t, size, ctx.p.text, HAlign::Left, VAlign::Middle);
            }
            let used = colw + 8.0;
            if pos == LegendPos::Right { Bx { w: area.w - used, ..area } } else { Bx { x: area.x + used, w: area.w - used, ..area } }
        }
    }
}

// ---------------------------------------------------------------- axes frame

enum CatAxis<'a> {
    Labels(&'a [String]),
    Numeric(Scale, &'a Fmt),
}

struct ValAxis<'a> {
    scale: Scale,
    fmt: &'a Fmt,
    /// Its labels are not shown (its gridlines are).
    hidden: bool,
}

impl ValAxis<'_> {
    fn labels(&self) -> Vec<(f64, String)> {
        self.scale.ticks().into_iter().map(|v| (v, self.fmt.format(v, Some(self.scale.step)))).collect()
    }
}

/// Draws gridlines, axis labels and the category axis line; returns the plot rectangle. The values of
/// `y` run up the left, or along the bottom (`horizontal`); those of the secondary axis `y2` up the
/// right, or along the top (its flag).
fn frame(ctx: &mut Ctx, area: Bx, cat: CatAxis, y: &ValAxis, y2: Option<(&ValAxis, bool)>, horizontal: bool, grid: bool) -> Bx {
    let ls = LABEL_SIZE;
    let lh = ls * 1.4;
    let ylabels = y.labels();
    let maxw = |ctx: &Ctx, l: &[(f64, String)]| l.iter().map(|(_, t)| ctx.tw(t, ls)).fold(0.0f32, f32::max);
    if !horizontal {
        let left = if y.hidden { 4.0 } else { (maxw(ctx, &ylabels) + 6.0).min(area.w * 0.4) };
        let y2labels = y2.filter(|(a, _)| !a.hidden).map(|(a, _)| a.labels());
        let right = match (&y2labels, &cat) {
            (Some(l), _) => (maxw(ctx, l) + 6.0).min(area.w * 0.3),
            (None, CatAxis::Numeric(s, f)) => (ctx.tw(&f.format(s.max, Some(s.step)), ls) / 2.0).min(area.w * 0.2),
            _ => 4.0,
        };
        let plot = Bx { x: area.x + left, y: area.y + lh * 0.5, w: area.w - left - right, h: area.h - lh * 1.5 - 4.0 };
        if !plot.ok() {
            return plot;
        }
        for (v, t) in &ylabels {
            let yy = plot.bottom() - y.scale.frac(*v) * plot.h;
            if grid {
                ctx.hline(plot.x, plot.right(), yy, ctx.p.grid, 0.75);
            }
            if !y.hidden {
                ctx.text(plot.x - 4.0, yy, t, ls, ctx.p.text, HAlign::Right, VAlign::Middle);
            }
        }
        if let (Some((a, _)), Some(l)) = (y2, &y2labels) {
            for (v, t) in l {
                let yy = plot.bottom() - a.scale.frac(*v) * plot.h;
                ctx.text(plot.right() + 4.0, yy, t, ls, ctx.p.text, HAlign::Left, VAlign::Middle);
            }
        }
        let zero = if y.scale.min <= 0.0 && y.scale.max >= 0.0 { 0.0 } else { y.scale.min };
        let y0 = plot.bottom() - y.scale.frac(zero) * plot.h;
        ctx.hline(plot.x, plot.right(), y0, ctx.p.axis, 0.75);
        match cat {
            CatAxis::Labels(l) => {
                let n = l.len().max(1);
                let cw = plot.w / n as f32;
                let lw = l.iter().take(2000).map(|t| ctx.tw(t, ls)).fold(0.0f32, f32::max);
                let k = (((lw + 6.0) / cw.max(1e-3)).ceil() as usize).clamp(1, n);
                for (j, t) in l.iter().enumerate().step_by(k) {
                    let t = ctx.fit(t, ls, cw * k as f32 - 2.0);
                    ctx.text(plot.x + (j as f32 + 0.5) * cw, plot.bottom() + 3.0, &t, ls, ctx.p.text, HAlign::Center, VAlign::Top);
                }
            }
            CatAxis::Numeric(s, f) => {
                let ticks = s.ticks();
                let labels: Vec<String> = ticks.iter().map(|v| f.format(*v, Some(s.step))).collect();
                let lw = labels.iter().map(|t| ctx.tw(t, ls)).fold(0.0f32, f32::max);
                let slot = plot.w / ticks.len().max(1) as f32;
                let k = (((lw + 6.0) / slot.max(1e-3)).ceil() as usize).max(1);
                for (v, t) in ticks.iter().zip(&labels).step_by(k) {
                    let xx = plot.x + s.frac(*v) * plot.w;
                    ctx.text(xx, plot.bottom() + 3.0, t, ls, ctx.p.text, HAlign::Center, VAlign::Top);
                }
                if s.min <= 0.0 && s.max >= 0.0 {
                    let xx = plot.x + s.frac(0.0) * plot.w;
                    ctx.vline(xx, plot.y, plot.bottom(), ctx.p.axis, 0.75);
                }
            }
        }
        plot
    } else {
        let labels: Vec<String> = match cat {
            CatAxis::Labels(l) => l.to_vec(),
            CatAxis::Numeric(..) => vec![],
        };
        let lw = (labels.iter().take(2000).map(|t| ctx.tw(t, ls)).fold(0.0f32, f32::max) + 6.0).min(area.w * 0.35);
        let y2labels = y2.filter(|(a, _)| !a.hidden).map(|(a, top)| (a, top, a.labels()));
        let (top, beside) = match &y2labels {
            Some((_, true, _)) => (lh + 2.0, 0.0),
            Some((_, false, l)) => (2.0, (maxw(ctx, l) + 6.0).min(area.w * 0.3)),
            None => (2.0, 0.0),
        };
        let right = (ylabels.last().map(|(_, t)| ctx.tw(t, ls) / 2.0).unwrap_or(0.0).min(area.w * 0.2) + 2.0).max(beside);
        let plot = Bx { x: area.x + lw, y: area.y + top, w: area.w - lw - right, h: area.h - lh - 4.0 - top };
        if !plot.ok() {
            return plot;
        }
        let vw = maxw(ctx, &ylabels);
        let slot = plot.w / ylabels.len().max(1) as f32;
        let k = (((vw + 6.0) / slot.max(1e-3)).ceil() as usize).max(1);
        for (i, (v, t)) in ylabels.iter().enumerate() {
            let xx = plot.x + y.scale.frac(*v) * plot.w;
            if grid {
                ctx.vline(xx, plot.y, plot.bottom(), ctx.p.grid, 0.75);
            }
            if i % k == 0 && !y.hidden {
                ctx.text(xx, plot.bottom() + 3.0, t, ls, ctx.p.text, HAlign::Center, VAlign::Top);
            }
        }
        if let Some((a, top, l)) = &y2labels {
            let widest = (maxw(ctx, l) + 6.0) * l.len() as f32 / plot.w;
            for (v, t) in l.iter().step_by(if *top { (widest.ceil() as usize).max(1) } else { 1 }) {
                let at = a.scale.frac(*v);
                if *top {
                    ctx.text(plot.x + at * plot.w, plot.y - 3.0, t, ls, ctx.p.text, HAlign::Center, VAlign::Bottom);
                } else {
                    ctx.text(plot.right() + 4.0, plot.bottom() - at * plot.h, t, ls, ctx.p.text, HAlign::Left, VAlign::Middle);
                }
            }
        }
        let zero = if y.scale.min <= 0.0 && y.scale.max >= 0.0 { 0.0 } else { y.scale.min };
        let x0 = plot.x + y.scale.frac(zero) * plot.w;
        ctx.vline(x0, plot.y, plot.bottom(), ctx.p.axis, 0.75);
        let n = labels.len().max(1);
        let ch = plot.h / n as f32;
        let k = ((lh / ch.max(1e-3)).ceil() as usize).clamp(1, n);
        for (j, t) in labels.iter().enumerate().step_by(k) {
            let t = ctx.fit(t, ls, lw - 6.0);
            ctx.text(plot.x - 4.0, plot.bottom() - (j as f32 + 0.5) * ch, &t, ls, ctx.p.text, HAlign::Right, VAlign::Middle);
        }
        plot
    }
}

// ---------------------------------------------------------------- helpers

/// Reduces a long polyline to first/min/max/last per pixel column.
fn decimate(pts: Vec<[f32; 2]>, max: usize) -> Vec<[f32; 2]> {
    if pts.len() <= max {
        return pts;
    }
    let mut out = Vec::with_capacity(max * 2);
    let mut i = 0;
    while let Some(p) = pts.get(i) {
        let col = p[0].floor();
        let (start, mut mn, mut mx) = (i, i, i);
        let mut k = i + 1;
        while let Some(q) = pts.get(k) {
            if q[0].floor() != col {
                break;
            }
            if pts.get(mn).is_some_and(|m| q[1] < m[1]) {
                mn = k;
            }
            if pts.get(mx).is_some_and(|m| q[1] > m[1]) {
                mx = k;
            }
            k += 1;
        }
        let mut idx = [start, mn, mx, k - 1];
        idx.sort_unstable();
        let mut last = usize::MAX;
        for ix in idx {
            if ix != last
                && let Some(q) = pts.get(ix)
            {
                out.push(*q);
                last = ix;
            }
        }
        i = k;
    }
    if out.len() > max * 4 {
        let step = out.len() / (max * 2) + 1;
        let last = out.last().copied();
        let mut s: Vec<[f32; 2]> = out.into_iter().step_by(step).collect();
        if let Some(l) = last
            && s.last() != Some(&l)
        {
            s.push(l);
        }
        return s;
    }
    out
}

/// Draws a polyline split at gaps (`None`), decimated when long. With `smooth` (the plot box),
/// each run is interpolated with a Catmull-Rom spline so the line curves through the data points.
fn draw_runs(ctx: &mut Ctx, pts: &[Option<[f32; 2]>], color: Rgba, width: f32, smooth: Option<Bx>) {
    let mut run: Vec<[f32; 2]> = Vec::new();
    for p in pts.iter().chain(std::iter::once(&None)) {
        match p {
            Some(p) => run.push(*p),
            None => {
                if run.len() >= 2 {
                    let r = decimate(std::mem::take(&mut run), MAX_LINE_PTS);
                    let r = match smooth {
                        Some(plot) => smooth_run(r, plot),
                        None => r,
                    };
                    ctx.line(r, color, width);
                } else {
                    run.clear();
                }
            }
        }
    }
}

/// Catmull-Rom spline through `pts`: every segment gets the same number of sub-segments (up to
/// 100), chosen so the whole curve stays within `MAX_LINE_PTS * 2` points. Endpoints are
/// duplicated so the curve passes through the first and last points, and the curve is clamped
/// to the `plot` box (a spline overshoots its data near sharp turns).
fn smooth_run(pts: Vec<[f32; 2]>, plot: Bx) -> Vec<[f32; 2]> {
    let n = pts.len();
    if n < 3 {
        return pts;
    }
    let cap = MAX_LINE_PTS * 2;
    let steps = (cap / n).clamp(1, 100);
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(n.saturating_mul(steps).min(cap) + 1);
    let at = |i: isize| -> [f32; 2] {
        let j = i.clamp(0, n as isize - 1) as usize;
        pts.get(j).copied().unwrap_or([0.0, 0.0])
    };
    let (x0, x1) = (plot.x.min(plot.right()), plot.x.max(plot.right()));
    let (y0, y1) = (plot.y.min(plot.bottom()), plot.y.max(plot.bottom()));
    let clip = |p: [f32; 2]| [p[0].clamp(x0, x1), p[1].clamp(y0, y1)];
    for i in 0..n.saturating_sub(1) {
        let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            out.push(clip(catmull(p0, p1, p2, p3, t)));
        }
    }
    out.push(clip(at(n as isize - 1)));
    out
}

/// One Catmull-Rom point between `p1` and `p2` (uniform parameterisation), tangent-scaled by 0.5.
fn catmull(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let t2 = t * t;
    let t3 = t2 * t;
    let mut o = [0.0f32; 2];
    for k in 0..2 {
        let (a0, a1, a2, a3) = (p0[k], p1[k], p2[k], p3[k]);
        o[k] = 0.5 * ((2.0 * a1) + (-a0 + a2) * t + (2.0 * a0 - 5.0 * a1 + 4.0 * a2 - a3) * t2 + (-a0 + 3.0 * a1 - 3.0 * a2 + a3) * t3);
    }
    o
}

/// Markers at `pts`, `r` in radius, in the symbol `symbol` names (DrawingML `ST_MarkerStyle`;
/// `auto` and unknown names are circles, `none` draws nothing).
fn draw_markers(ctx: &mut Ctx, pts: impl Iterator<Item = [f32; 2]>, r: f32, color: Rgba, symbol: &str) {
    if symbol == "none" {
        return;
    }
    let mut seen = HashSet::new();
    let line = |ctx: &mut Ctx, a: [f32; 2], b: [f32; 2]| ctx.out.push(Prim::Line { pts: vec![a, b], color, width: 1.5, dash: false });
    for p in pts {
        if seen.len() >= MAX_MARKERS {
            break;
        }
        if !seen.insert(((p[0] * 0.5) as i32, (p[1] * 0.5) as i32)) {
            continue;
        }
        let [x, y] = p;
        let edge = Some((ctx.p.background, 0.75));
        match symbol {
            "square" => ctx.out.push(Prim::Rect { x: x - r, y: y - r, w: 2.0 * r, h: 2.0 * r, fill: Some(color), stroke: edge, radius: 0.0 }),
            "diamond" => ctx.out.push(Prim::Polygon {
                pts: vec![[x, y - r * 1.2], [x + r * 1.2, y], [x, y + r * 1.2], [x - r * 1.2, y]],
                fill: color,
                stroke: edge,
            }),
            "triangle" => ctx.out.push(Prim::Polygon {
                pts: vec![[x, y - r * 1.2], [x + r * 1.1, y + r * 0.8], [x - r * 1.1, y + r * 0.8]],
                fill: color,
                stroke: edge,
            }),
            "dot" => ctx.out.push(Prim::Circle { cx: x, cy: y, r: r * 0.5, fill: Some(color), stroke: None }),
            "dash" => ctx.out.push(Prim::Rect { x: x - r, y: y - r * 0.3, w: 2.0 * r, h: r * 0.6, fill: Some(color), stroke: None, radius: 0.0 }),
            "x" | "star" | "plus" => {
                if symbol != "plus" {
                    line(ctx, [x - r, y - r], [x + r, y + r]);
                    line(ctx, [x - r, y + r], [x + r, y - r]);
                }
                if symbol != "x" {
                    line(ctx, [x - r, y], [x + r, y]);
                    line(ctx, [x, y - r], [x, y + r]);
                }
            }
            _ => ctx.out.push(Prim::Circle { cx: x, cy: y, r, fill: Some(color), stroke: edge }),
        }
    }
}

/// A data label on a bar running from `base` to `end` (positions along the value axis), `across`
/// its middle the other way, placed as `place` says: past its end (`outsideEnd`, the default), inside
/// its end (`insideEnd`), in its middle (`center`), or inside its base (`insideBase`).
fn bar_label(ctx: &mut Ctx, place: &str, horizontal: bool, across: f32, (base, end): (f32, f32), text: &str, fill: Rgba) {
    // The way the bar grows on the page, and where the label starts and which way it runs.
    let grows = if end >= base { 1.0 } else { -1.0 };
    let (at, runs) = match place {
        "insideEnd" => (end - grows * 3.0, -grows),
        "insideBase" => (base + grows * 3.0, grows),
        "center" => ((base + end) / 2.0, 0.0),
        _ => (end + grows * 3.0, grows),
    };
    let color = if matches!(place, "insideEnd" | "insideBase" | "center") { on(fill) } else { ctx.p.text };
    if horizontal {
        let align = if runs > 0.0 {
            HAlign::Left
        } else if runs < 0.0 {
            HAlign::Right
        } else {
            HAlign::Center
        };
        ctx.text(at, across, text, LABEL_SIZE, color, align, VAlign::Middle);
    } else {
        let valign = if runs > 0.0 {
            VAlign::Top
        } else if runs < 0.0 {
            VAlign::Bottom
        } else {
            VAlign::Middle
        };
        ctx.text(across, at, text, LABEL_SIZE, color, HAlign::Center, valign);
    }
}

/// A data label at point `p` of a line or scatter series, where `position` puts it (above by
/// default).
fn point_label(ctx: &mut Ctx, p: [f32; 2], text: &str, position: Option<&str>) {
    let [x, y] = p;
    match position.unwrap_or("top") {
        "bottom" => ctx.text(x, y + 5.0, text, LABEL_SIZE, ctx.p.text, HAlign::Center, VAlign::Top),
        "left" => ctx.text(x - 6.0, y, text, LABEL_SIZE, ctx.p.text, HAlign::Right, VAlign::Middle),
        "right" => ctx.text(x + 6.0, y, text, LABEL_SIZE, ctx.p.text, HAlign::Left, VAlign::Middle),
        "center" => ctx.text(x, y, text, LABEL_SIZE, ctx.p.text, HAlign::Center, VAlign::Middle),
        _ => ctx.text(x, y - 5.0, text, LABEL_SIZE, ctx.p.text, HAlign::Center, VAlign::Bottom),
    }
}

fn value_range(it: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    it.fold(None, |acc, v| match acc {
        None => Some((v, v)),
        Some((a, b)) => Some((a.min(v), b.max(v))),
    })
}

// ---------------------------------------------------------------- cartesian (column/bar/line/area/combo)

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Fam {
    Col,
    ColStack,
    Col100,
    Line,
    LineStack,
    Line100,
    Area,
    AreaStack,
    Area100,
}

fn family(k: Plot) -> Fam {
    use Plot::*;
    match k {
        StackedColumn | StackedBar => Fam::ColStack,
        PercentColumn | PercentBar => Fam::Col100,
        Line | LineMarkers | Scatter | ScatterLines | Radar | Stock => Fam::Line,
        StackedLine => Fam::LineStack,
        PercentLine => Fam::Line100,
        Area => Fam::Area,
        StackedArea => Fam::AreaStack,
        PercentArea => Fam::Area100,
        _ => Fam::Col,
    }
}

fn is_col(f: Fam) -> bool {
    matches!(f, Fam::Col | Fam::ColStack | Fam::Col100)
}
fn is_line(f: Fam) -> bool {
    matches!(f, Fam::Line | Fam::LineStack | Fam::Line100)
}
fn is_area(f: Fam) -> bool {
    matches!(f, Fam::Area | Fam::AreaStack | Fam::Area100)
}
/// Stacked to 100%: its values are parts of their category's total.
fn is_percent(f: Fam) -> bool {
    matches!(f, Fam::Col100 | Fam::Line100 | Fam::Area100)
}

fn cartesian(ctx: &mut Ctx, chart: &Chart, data: &ChartData, area: Bx) {
    let ncat = data.categories.len().max(data.series.iter().map(|s| s.values.len()).max().unwrap_or(0)).min(MAX_CATS);
    if ncat == 0 {
        return;
    }
    let kinds: Vec<Plot> = data.series.iter().map(|s| plot_kind(data, s)).collect();
    let fams: Vec<Fam> = kinds.iter().map(|k| family(*k)).collect();
    let any_primary = data.series.iter().any(|s| !s.secondary);
    let sec: Vec<bool> = data.series.iter().map(|s| s.secondary && any_primary && !data.plot.is_bar()).collect();
    // Bars lie across the chart, their values along its bottom; so does what shares their axes.
    // Bars on the secondary axes lie across beside others that do.
    let lies = |axis: bool| kinds.iter().zip(&sec).any(|(k, s)| *s == axis && k.is_bar());
    let across = (lies(false), lies(false) && lies(true));
    let is_across = |i: usize| if sec.get(i).copied().unwrap_or(false) { across.1 } else { across.0 };
    // Points alone on a pair of axes stand at their X values; beside columns, lines or areas, at
    // their categories, as those do.
    let x_axis_of = |axis: bool| {
        let on = || data.series.iter().zip(&kinds).zip(&sec).filter(move |(_, s)| **s == axis).map(|(on, _)| on);
        let points = on().all(|(_, k)| matches!(k, Plot::Scatter | Plot::ScatterLines));
        points.then(|| x_scale(on().map(|(s, _)| s), (!axis).then(|| x_axis(chart)).as_ref())).flatten()
    };
    let (x1, x2) = (x_axis_of(false), x_axis_of(true));

    // Totals for 100% stacking, per axis and family, as they stack.
    let mut totals: HashMap<(bool, Fam), Vec<f64>> = HashMap::new();
    for ((s, fam), axis) in data.series.iter().zip(&fams).zip(&sec).filter(|((_, fam), _)| is_percent(**fam)) {
        let of = totals.entry((*axis, *fam)).or_insert_with(|| vec![0.0; ncat]);
        for (t, v) in of.iter_mut().zip(&s.values) {
            *t += v.unwrap_or(0.0).abs();
        }
    }
    // Stack accumulators keyed by (axis, family): positive and negative running sums.
    let mut stacks: Vec<((bool, Fam), Vec<f64>, Vec<f64>)> = Vec::new();
    let mut spans: Vec<Vec<Option<(f64, f64)>>> = Vec::with_capacity(data.series.len());
    for (i, s) in data.series.iter().enumerate() {
        let fam = fams.get(i).copied().unwrap_or(Fam::Col);
        let a = sec.get(i).copied().unwrap_or(false);
        let stacked = !matches!(fam, Fam::Col | Fam::Line | Fam::Area);
        let key = (a, fam);
        let of = totals.get(&key);
        let si = if stacked {
            match stacks.iter().position(|(k, _, _)| *k == key) {
                Some(p) => Some(p),
                None => {
                    stacks.push((key, vec![0.0; ncat], vec![0.0; ncat]));
                    Some(stacks.len() - 1)
                }
            }
        } else {
            None
        };
        let mut row = Vec::with_capacity(ncat);
        for j in 0..ncat {
            let v = s.values.get(j).copied().flatten().map(|v| match of.and_then(|t| t.get(j)) {
                Some(t) if *t > 0.0 => v / t,
                _ => v,
            });
            let span = match (si.and_then(|p| stacks.get_mut(p)), fam) {
                (Some((_, pos, neg)), Fam::ColStack | Fam::Col100) => v.and_then(|v| {
                    let acc = if v >= 0.0 { pos.get_mut(j) } else { neg.get_mut(j) }?;
                    let base = *acc;
                    *acc += v;
                    Some((base, *acc))
                }),
                (Some((_, pos, _)), _) => {
                    let v = v.unwrap_or(0.0);
                    pos.get_mut(j).map(|acc| {
                        let base = *acc;
                        *acc = clean(*acc + v);
                        (base, *acc)
                    })
                }
                (None, _) => v.map(|v| (0.0, v)),
            };
            row.push(span);
        }
        spans.push(row);
    }

    // Axis scales.
    let mut axes: Vec<(Scale, Fmt)> = Vec::new();
    for axis in [false, true] {
        let members: Vec<usize> = (0..data.series.len()).filter(|i| sec.get(*i).copied().unwrap_or(false) == axis).collect();
        if members.is_empty() {
            continue;
        }
        let force_zero = members.iter().any(|i| fams.get(*i).is_some_and(|f| !is_line(*f)));
        let all100 = members.iter().all(|i| fams.get(*i).is_some_and(|f| is_percent(*f)));
        let range = value_range(members.iter().flat_map(|i| {
            let line = fams.get(*i).is_some_and(|f| is_line(*f));
            spans.get(*i).into_iter().flatten().flatten().flat_map(move |(b, t)| if line { vec![*t] } else { vec![*b, *t] })
        }));
        let (lo, hi) = range.unwrap_or((0.0, 0.0));
        let (mut scale, mut fmt) = if all100 {
            (fixed_scale(if lo < -1e-9 { -1.0 } else { 0.0 }, if hi > 1e-9 || lo >= -1e-9 { 1.0 } else { 0.0 }, 0.2), Fmt::new("0%"))
        } else {
            let code = members.first().and_then(|i| data.series.get(*i)).map(|s| s.number_format.as_str()).unwrap_or("General");
            (nice_scale(lo, hi, force_zero), Fmt::new(code))
        };
        // The value axis as a person set it: the primary, or the secondary one on the right.
        let set = if axis { chart.secondary_axis().cloned() } else { Some(y_axis(chart)) };
        if let Some(a) = &set {
            scale = with_bounds(scale, a.min, a.max, a.major);
            if let Some(code) = &a.number_format {
                fmt = Fmt::new(code);
            }
        }
        axes.push((scale, fmt));
        if !axis && sec.iter().all(|s| !s) {
            break;
        }
    }
    let Some((s1, f1)) = axes.first() else { return };
    let y1 = ValAxis { scale: *s1, fmt: f1, hidden: y_axis(chart).hidden };
    let y2 = axes.get(1).map(|(s, f)| ValAxis { scale: *s, fmt: f, hidden: chart.secondary_axis().is_some_and(|a| a.hidden) });
    let labels: Vec<String> = if x_axis(chart).hidden { Vec::new() } else { (0..ncat).map(|j| cat_label(data, j)).collect() };
    let fx = Fmt::new(x_axis(chart).number_format.as_deref().unwrap_or("General"));
    let x = x1.filter(|_| !x_axis(chart).hidden).map_or(CatAxis::Labels(&labels), |scale| CatAxis::Numeric(scale, &fx));
    let plot = frame(ctx, area, x, &y1, y2.as_ref().map(|a| (a, across.1)), across.0, gridlines(chart));
    if !plot.ok() {
        return;
    }
    let x_of = |i: usize| if sec.get(i).copied().unwrap_or(false) { x2 } else { x1 };
    let scale_of = |i: usize| -> Scale { if sec.get(i).copied().unwrap_or(false) { y2.as_ref().map(|a| a.scale).unwrap_or(*s1) } else { *s1 } };
    // Along the categories and along the values, `across` the chart or up it.
    let cat_width = |across: bool| (if across { plot.h } else { plot.w }) / ncat as f32;
    let center = |j: usize, across: bool| {
        let at = (j as f32 + 0.5) * cat_width(across);
        if across { plot.bottom() - at } else { plot.x + at }
    };
    let xpos = |x: f64, sc: &Scale| plot.x + sc.frac(x) * plot.w;
    let vpos = |v: f64, sc: &Scale, across: bool| if across { plot.x + sc.frac(v) * plot.w } else { plot.bottom() - sc.frac(v) * plot.h };

    // Column slots: each clustered series gets one, each stack group shares one; those that lie
    // across share the height, the others the width.
    let (mut slots_up, mut slots_across): (Vec<(bool, Fam, usize)>, Vec<(bool, Fam, usize)>) = Default::default();
    let mut slot_of = vec![0usize; data.series.len()];
    for (i, f) in fams.iter().enumerate() {
        if !is_col(*f) {
            continue;
        }
        let a = sec.get(i).copied().unwrap_or(false);
        let key = if *f == Fam::Col { (a, *f, i) } else { (a, *f, usize::MAX) };
        let slots = if is_across(i) { &mut slots_across } else { &mut slots_up };
        let k = match slots.iter().position(|k| *k == key) {
            Some(p) => p,
            None => {
                slots.push(key);
                slots.len() - 1
            }
        };
        if let Some(s) = slot_of.get_mut(i) {
            *s = k;
        }
    }
    let slots = |across: bool| (if across { &slots_across } else { &slots_up }).len().max(1) as f32;
    let bar_width = |across: bool| cat_width(across) / (slots(across) + 1.5);
    let labels_on = chart.labels.value && ncat <= MAX_LABELS;

    // Areas first, then columns, then lines on top.
    for pass in 0..3 {
        for (i, s) in data.series.iter().enumerate() {
            let fam = fams.get(i).copied().unwrap_or(Fam::Col);
            let want = match pass {
                0 => is_area(fam),
                1 => is_col(fam),
                _ => is_line(fam),
            };
            if !want {
                continue;
            }
            let sc = scale_of(i);
            let h = is_across(i);
            let (cw, bw, nslots) = (cat_width(h), bar_width(h), slots(h));
            let at = |along: f32, v: f64| if h { [vpos(v, &sc, h), along] } else { [along, vpos(v, &sc, h)] };
            let fmt = Fmt::new(&s.number_format);
            let row = match spans.get(i) {
                Some(r) => r,
                None => continue,
            };
            match pass {
                0 => {
                    let mut top = Vec::with_capacity(ncat * 2);
                    let mut base = Vec::with_capacity(ncat);
                    for (j, sp) in row.iter().enumerate() {
                        let (b, t) = sp.unwrap_or((0.0, 0.0));
                        let c = center(j, h);
                        top.push(at(c, t));
                        base.push(at(c, b));
                        if ncat == 1 {
                            // A single point: give it some width.
                            top = vec![at(c - cw * 0.3, t), at(c + cw * 0.3, t)];
                            base = vec![at(c - cw * 0.3, b), at(c + cw * 0.3, b)];
                        }
                    }
                    let top = decimate(top, MAX_LINE_PTS * 2);
                    let base = decimate(base, MAX_LINE_PTS * 2);
                    let mut poly = top;
                    poly.extend(base.into_iter().rev());
                    if poly.len() >= 3 {
                        ctx.out.push(Prim::Polygon { pts: poly, fill: s.color, stroke: None });
                    }
                }
                1 => {
                    let k = slot_of.get(i).copied().unwrap_or(0) as f32;
                    for (j, sp) in row.iter().enumerate() {
                        let Some((b, t)) = sp else { continue };
                        let (pb, pt) = (vpos(*b, &sc, h), vpos(*t, &sc, h));
                        let c = center(j, h);
                        let lo = pb.min(pt);
                        let len = (pb - pt).abs();
                        if h {
                            let y = c + nslots * bw / 2.0 - (k + 1.0) * bw;
                            ctx.rect(lo, y, len, bw, s.color, None);
                        } else {
                            let x = c - nslots * bw / 2.0 + k * bw;
                            ctx.rect(x, lo, bw, len, s.color, None);
                        }
                        if labels_on && let Some(v) = s.values.get(j).copied().flatten() {
                            let across = if h { c + nslots * bw / 2.0 - (k + 0.5) * bw } else { c - nslots * bw / 2.0 + (k + 0.5) * bw };
                            // A stacked bar's label sits in its middle by default.
                            let place = label_pos(chart).unwrap_or(if fam != Fam::Col { "center" } else { "outsideEnd" });
                            bar_label(ctx, place, h, across, (pb, pt), &fmt.format(v, None), s.color);
                        }
                    }
                }
                _ => {
                    let along = |j: usize| x_of(i).map_or(Some(center(j, h)), |x| x_value(s, j).map(|v| xpos(v, &x)));
                    let pts: Vec<Option<[f32; 2]>> = row.iter().enumerate().map(|(j, sp)| along(j).zip(*sp).map(|(a, (_, t))| at(a, t))).collect();
                    let k = kinds.get(i).copied().unwrap_or(Plot::Line);
                    if s.line_width != Some(0.0) && k != Plot::Scatter {
                        draw_runs(ctx, &pts, s.color, s.line_width.unwrap_or(2.25), s.smooth.then_some(plot));
                    }
                    let symbol = s.marker.as_deref().unwrap_or(if matches!(k, Plot::LineMarkers | Plot::Scatter) { "circle" } else { "none" });
                    if cw >= 3.0 || k == Plot::Scatter {
                        draw_markers(ctx, pts.iter().flatten().copied(), 3.5, s.color, symbol);
                    }
                    if labels_on {
                        for (j, p) in pts.iter().enumerate() {
                            if let (Some(p), Some(v)) = (p, s.values.get(j).copied().flatten()) {
                                point_label(ctx, *p, &fmt.format(v, None), label_pos(chart));
                            }
                        }
                    }
                }
            }
        }
    }
    // Trendlines and error bars over unstacked series (KitDrawing 1.1 DR16b): along the
    // categories (numbered from 1), at each series' own bar or point.
    for (i, s) in data.series.iter().enumerate() {
        let fam = fams.get(i).copied().unwrap_or(Fam::Col);
        if !matches!(fam, Fam::Col | Fam::Line | Fam::Area) || (s.trendline.is_none() && s.error_bars.is_none()) {
            continue;
        }
        let sc = scale_of(i);
        let h = is_across(i);
        let (cw, bw, nslots) = (cat_width(h), bar_width(h), slots(h));
        let k = slot_of.get(i).copied().unwrap_or(0) as f32;
        let offset = if !is_col(fam) {
            0.0
        } else if h {
            nslots * bw / 2.0 - (k + 0.5) * bw
        } else {
            -nslots * bw / 2.0 + (k + 0.5) * bw
        };
        let step = if h { -cw } else { cw };
        let own_x = x_of(i);
        let along = |x: f64| own_x.map_or_else(|| center(0, h) + (x as f32 - 1.0) * step + offset, |scale| xpos(x, &scale));
        let at = |a: f32, v: f64| if h { [vpos(v, &sc, h), a] } else { [a, vpos(v, &sc, h)] };
        let x = |j: usize| if own_x.is_some() { x_value(s, j) } else { Some(j as f64 + 1.0) };
        let data_pts: Vec<(f64, f64)> = s.values.iter().take(ncat).enumerate().filter_map(|(j, v)| Some((x(j)?, (*v)?))).collect();
        let span = if h { (plot.y, plot.bottom()) } else { (plot.x, plot.right()) };
        trend_marks(ctx, s, &data_pts, &along, &at, (sc.min, sc.max), span);
    }
}

/// A series' trendline (fitted over `data`, its X along `along`) and error bars, through `at`
/// (a position along the categories and a value → a point); a trendline leaving the value
/// range `(lo, hi)`, or the plot's extent along the categories `span` (a forecast past the last
/// category), stops at its edge.
fn trend_marks(
    ctx: &mut Ctx,
    s: &SeriesData,
    data: &[(f64, f64)],
    along: &dyn Fn(f64) -> f32,
    at: &dyn Fn(f32, f64) -> [f32; 2],
    (lo, hi): (f64, f64),
    span: (f32, f32),
) {
    if let Some(t) = &s.trendline {
        let (first, last) = (span.0.min(span.1) - 0.5, span.0.max(span.1) + 0.5);
        // Sampled finely, so a straight line cut at the plot's edges still shows its inside.
        let line = kition_office_core::chart::trend::polyline(t, data, 48);
        let mut fine: Vec<(f64, f64)> = Vec::with_capacity(line.len() * 16);
        for pair in line.windows(2) {
            if let [(x0, y0), (x1, y1)] = pair {
                fine.extend((0..16).map(|k| {
                    let f = f64::from(k) / 16.0;
                    (x0 + (x1 - x0) * f, y0 + (y1 - y0) * f)
                }));
            }
        }
        fine.extend(line.last().copied());
        let pts: Vec<Option<[f32; 2]>> = fine
            .into_iter()
            .map(|(x, y)| {
                let a = along(x);
                (y >= lo && y <= hi && a >= first && a <= last).then(|| at(a, y))
            })
            .collect();
        draw_runs(ctx, &pts, s.color, 1.5, None);
    }
    if let Some(e) = &s.error_bars {
        const CAP: f32 = 3.0;
        let xs: Vec<f64> = data.iter().map(|p| p.0).collect();
        let values: Vec<Option<f64>> = data.iter().map(|p| Some(p.1)).collect();
        for (x, ends) in xs.iter().zip(kition_office_core::chart::trend::error_ends(e, &values)) {
            let Some((v0, v1)) = ends else { continue };
            let (v0, v1) = (v0.clamp(lo, hi), v1.clamp(lo, hi));
            let a = along(*x);
            for pts in [vec![at(a, v0), at(a, v1)], vec![at(a - CAP, v0), at(a + CAP, v0)], vec![at(a - CAP, v1), at(a + CAP, v1)]] {
                // Caps run across the bar: along the categories.
                ctx.out.push(Prim::Line { pts, color: [0x40, 0x40, 0x40, 0xFF], width: 0.75, dash: false });
            }
        }
    }
}

// ---------------------------------------------------------------- scatter & bubble

/// The X value of point `j` of a scatter or bubble series: its own, or its number from 1.
fn x_value(s: &SeriesData, j: usize) -> Option<f64> {
    match &s.x {
        Some(xs) => xs.get(j).copied().flatten(),
        None => Some((j + 1) as f64),
    }
}

/// The points of a scatter or bubble series, those without an X or a Y value left out.
fn points_of(s: &SeriesData) -> Vec<Option<(f64, f64)>> {
    s.values.iter().enumerate().map(|(j, y)| x_value(s, j).zip(*y)).collect()
}

/// The scale of the X axis of `series`, with its bounds and unit as `axis` sets them: it reaches as
/// far as a trendline forecasts, forward and backward. `None` without a point.
fn x_scale<'a>(series: impl Iterator<Item = &'a SeriesData> + Clone, axis: Option<&Axis>) -> Option<Scale> {
    let (lo, hi) = value_range(series.clone().flat_map(points_of).flatten().map(|p| p.0))?;
    let reach = |pick: fn(&kition_office_core::chart::Trendline) -> Option<f64>| {
        series.clone().filter_map(|s| s.trendline.as_ref().and_then(pick)).filter(|v| v.is_finite() && *v > 0.0).fold(0.0f64, f64::max).min(1e12)
    };
    let scale = nice_scale(lo - reach(|t| t.backward), hi + reach(|t| t.forward), false);
    Some(axis.map_or(scale, |a| with_bounds(scale, a.min, a.max, a.major)))
}

fn scatter(ctx: &mut Ctx, chart: &Chart, data: &ChartData, area: Bx) {
    let all: Vec<Vec<Option<(f64, f64)>>> = data.series.iter().map(points_of).collect();
    let Some((ylo, yhi)) = value_range(all.iter().flatten().flatten().map(|p| p.1)) else { return };
    let (xa, ya) = (&x_axis(chart), &y_axis(chart));
    let Some(xs) = x_scale(data.series.iter(), Some(xa)) else { return };
    let ys = with_bounds(nice_scale(ylo, yhi, false), ya.min, ya.max, ya.major);
    let fx = Fmt::new(xa.number_format.as_deref().unwrap_or("General"));
    let fy = Fmt::new(ya.number_format.as_deref().unwrap_or(data.series.first().map(|s| s.number_format.as_str()).unwrap_or("General")));
    let plot = frame(ctx, area, CatAxis::Numeric(xs, &fx), &ValAxis { scale: ys, fmt: &fy, hidden: ya.hidden }, None, false, gridlines(chart));
    if !plot.ok() {
        return;
    }
    let map = |(x, y): (f64, f64)| [plot.x + xs.frac(x) * plot.w, plot.bottom() - ys.frac(y) * plot.h];
    let bubble = data.plot == Plot::Bubble;
    let rmax = plot.w.min(plot.h) * 0.12;
    for (s, pts) in data.series.iter().zip(&all) {
        let px: Vec<Option<[f32; 2]>> = pts.iter().map(|p| p.map(map)).collect();
        if bubble {
            let sizes = s.sizes.as_deref().unwrap_or(&[]);
            let smax = sizes.iter().flatten().fold(0.0f64, |a, b| a.max(*b));
            let mut bubbles: Vec<([f32; 2], f64)> = px
                .iter()
                .enumerate()
                .filter_map(|(j, p)| {
                    let sz = if sizes.is_empty() { Some(1.0) } else { sizes.get(j).copied().flatten() };
                    match (p, sz) {
                        (Some(p), Some(sz)) if sz > 0.0 => Some((*p, sz)),
                        _ => None,
                    }
                })
                .take(MAX_MARKERS)
                .collect();
            bubbles.sort_by(|a, b| b.1.total_cmp(&a.1));
            let smax = if sizes.is_empty() { 1.0 } else { smax };
            let fill = [s.color[0], s.color[1], s.color[2], 0xC0];
            for (p, sz) in bubbles {
                let r = ((sz / smax).sqrt() as f32 * rmax).max(1.0);
                ctx.out.push(Prim::Circle { cx: p[0], cy: p[1], r, fill: Some(fill), stroke: Some((ctx.p.background, 0.75)) });
            }
        } else {
            let lines = data.plot == Plot::ScatterLines || s.kind == Plot::ScatterLines;
            if lines && s.line_width != Some(0.0) {
                draw_runs(ctx, &px, s.color, s.line_width.unwrap_or(2.0), s.smooth.then_some(plot));
            }
            if !lines || px.len() <= 500 {
                draw_markers(ctx, px.iter().flatten().copied(), 3.5, s.color, s.marker.as_deref().unwrap_or("circle"));
            }
        }
        if !bubble {
            let data_pts: Vec<(f64, f64)> = pts.iter().flatten().copied().collect();
            let along = |x: f64| plot.x + xs.frac(x) * plot.w;
            let at = |a: f32, v: f64| [a, plot.bottom() - ys.frac(v) * plot.h];
            trend_marks(ctx, s, &data_pts, &along, &at, (ys.min, ys.max), (plot.x, plot.right()));
        }
        if chart.labels.value && pts.len() <= MAX_LABELS {
            for (p, raw) in px.iter().zip(pts) {
                if let (Some(p), Some((_, y))) = (p, raw) {
                    point_label(ctx, *p, &fy.format(*y, None), label_pos(chart));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- histogram

fn histogram(ctx: &mut Ctx, chart: &Chart, data: &ChartData, area: Bx) {
    let Some(s) = data.series.first() else { return };
    let vals: Vec<f64> = s.values.iter().flatten().copied().collect();
    let Some((lo, hi)) = value_range(vals.iter().copied()) else { return };
    let n = vals.len();
    let span = hi - lo;
    let mut bins = ((n as f64).sqrt().ceil() as usize).clamp(1, 100);
    if !(span.is_finite() && span > 0.0) {
        bins = 1;
    }
    let width = if bins == 1 && span.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) { 1.0 } else { span / bins as f64 };
    let mut counts = vec![0usize; bins];
    for v in &vals {
        let b = if width > 0.0 { ((v - lo) / width).floor() } else { 0.0 };
        let b = if b.is_finite() && b > 0.0 { (b as usize).min(bins - 1) } else { 0 };
        if let Some(c) = counts.get_mut(b) {
            *c += 1;
        }
    }
    let f = Fmt::new(&s.number_format);
    let labels: Vec<String> = (0..bins)
        .map(|b| {
            let a = lo + b as f64 * width;
            let e = if b + 1 == bins { hi.max(a) } else { a + width };
            let open = if b == 0 { '[' } else { '(' };
            format!("{open}{}, {}]", f.format(a, Some(width / 10.0)), f.format(e, Some(width / 10.0)))
        })
        .collect();
    let maxc = counts.iter().copied().max().unwrap_or(0) as f64;
    let ys = nice_scale(0.0, maxc, true);
    let fc = Fmt::new("General");
    let plot = frame(ctx, area, CatAxis::Labels(&labels), &ValAxis { scale: ys, fmt: &fc, hidden: false }, None, false, gridlines(chart));
    if !plot.ok() {
        return;
    }
    let cw = plot.w / bins as f32;
    for (b, c) in counts.iter().enumerate() {
        let top = plot.bottom() - ys.frac(*c as f64) * plot.h;
        let x = plot.x + b as f32 * cw;
        ctx.rect(x, top, cw, plot.bottom() - top, s.color, Some((ctx.p.background, 0.75)));
        if chart.labels.value {
            ctx.text(x + cw / 2.0, top - 2.0, &c.to_string(), LABEL_SIZE, ctx.p.text, HAlign::Center, VAlign::Bottom);
        }
    }
}

// ---------------------------------------------------------------- waterfall

fn waterfall(ctx: &mut Ctx, chart: &Chart, data: &ChartData, area: Bx) {
    let Some(s) = data.series.first() else { return };
    let ncat = data.categories.len().max(s.values.len()).min(MAX_CATS);
    if ncat == 0 {
        return;
    }
    let labels: Vec<String> = (0..ncat).map(|j| cat_label(data, j)).collect();
    let vals: Vec<f64> = (0..ncat).map(|j| s.values.get(j).copied().flatten().unwrap_or(0.0)).collect();
    // Only the points set as totals are totals: they stand on the axis with their
    // own value, and the walk goes on from there.
    let mut bars = Vec::with_capacity(ncat);
    let mut cum = 0.0f64;
    for (j, v) in vals.iter().enumerate() {
        if s.totals.contains(&j) {
            bars.push((0.0, *v, 0u8));
            cum = *v;
        } else {
            let top = clean(cum + v);
            bars.push((cum, top, if *v >= 0.0 { 1 } else { 2 }));
            cum = top;
        }
    }
    let (lo, hi) = value_range(bars.iter().flat_map(|(b, t, _)| [*b, *t])).unwrap_or((0.0, 0.0));
    let ys = nice_scale(lo, hi, true);
    let f = Fmt::new(&s.number_format);
    let plot = frame(ctx, area, CatAxis::Labels(&labels), &ValAxis { scale: ys, fmt: &f, hidden: false }, None, false, gridlines(chart));
    if !plot.ok() {
        return;
    }
    let cw = plot.w / ncat as f32;
    let bw = cw / 1.5;
    let vy = |v: f64| plot.bottom() - ys.frac(v) * plot.h;
    for (j, (b, t, kind)) in bars.iter().enumerate() {
        let color = match kind {
            1 => UP,
            2 => DOWN,
            _ => s.color,
        };
        let x = plot.x + (j as f32 + 0.5) * cw - bw / 2.0;
        let (yb, yt) = (vy(*b), vy(*t));
        ctx.rect(x, yb.min(yt), bw, (yb - yt).abs().max(0.5), color, None);
        if j + 1 < bars.len() && ncat <= 500 {
            ctx.out.push(Prim::Line { pts: vec![[x + bw, yt], [x + cw, yt]], color: ctx.p.axis, width: 0.75, dash: true });
        }
        if chart.labels.value && ncat <= MAX_LABELS {
            let v = if *kind == 0 { *t } else { t - b };
            ctx.text(x + bw / 2.0, yb.min(yt) - 2.0, &f.format(v, None), LABEL_SIZE, ctx.p.text, HAlign::Center, VAlign::Bottom);
        }
    }
}

// ---------------------------------------------------------------- funnel

fn funnel(ctx: &mut Ctx, data: &ChartData, area: Bx) {
    let Some(s) = data.series.first() else { return };
    let n = data.categories.len().max(s.values.len()).min(MAX_CATS);
    if n == 0 {
        return;
    }
    let vals: Vec<f64> = (0..n).map(|j| s.values.get(j).copied().flatten().unwrap_or(0.0).abs()).collect();
    let max = vals.iter().copied().fold(0.0f64, f64::max);
    if max.is_nan() || max <= 0.0 {
        return;
    }
    let labels: Vec<String> = (0..n).map(|j| cat_label(data, j)).collect();
    let lw = (labels.iter().take(2000).map(|t| ctx.tw(t, LABEL_SIZE)).fold(0.0f32, f32::max) + 8.0).min(area.w * 0.35);
    let plot = Bx { x: area.x + lw, w: area.w - lw, ..area };
    if !plot.ok() {
        return;
    }
    let slot = plot.h / n as f32;
    let bh = slot * 0.85;
    let f = Fmt::new(&s.number_format);
    let show = slot >= LABEL_SIZE * 0.9;
    for (j, v) in vals.iter().enumerate() {
        let bw = (*v / max) as f32 * plot.w;
        let x = plot.x + (plot.w - bw) / 2.0;
        let y = plot.y + j as f32 * slot + (slot - bh) / 2.0;
        if bw > 0.0 {
            ctx.rect(x, y, bw, bh, s.color, None);
        }
        if show {
            let yc = y + bh / 2.0;
            let t = f.format(s.values.get(j).copied().flatten().unwrap_or(0.0), None);
            let color = if ctx.tw(&t, LABEL_SIZE) + 4.0 <= bw { on(s.color) } else { ctx.p.text };
            ctx.text(plot.cx(), yc, &t, LABEL_SIZE, color, HAlign::Center, VAlign::Middle);
            let l = ctx.fit(labels.get(j).map(String::as_str).unwrap_or(""), LABEL_SIZE, lw - 8.0);
            ctx.text(plot.x - 6.0, yc, &l, LABEL_SIZE, ctx.p.text, HAlign::Right, VAlign::Middle);
        }
    }
}

// ---------------------------------------------------------------- pie, doughnut, sunburst

fn pie(ctx: &mut Ctx, chart: &Chart, data: &ChartData, area: Bx, inner: f32, names: bool) {
    let Some(s) = data.series.first() else { return };
    let vals: Vec<f64> = s.values.iter().take(MAX_CATS).map(|v| v.map(f64::abs).unwrap_or(0.0)).collect();
    let total: f64 = vals.iter().sum();
    if !(total.is_finite() && total > 0.0) {
        return;
    }
    let (cx, cy) = (area.cx(), area.cy());
    let r = area.w.min(area.h) / 2.0 * 0.92;
    if r < 2.0 {
        return;
    }
    let ri = r * inner;
    let f = Fmt::new(&s.number_format);
    let mut a = 0.0f32;
    let mut labels = Vec::new();
    for (j, v) in vals.iter().enumerate() {
        let sweep = (*v / total) as f32 * TAU;
        if sweep > 1e-4 {
            let fill = point_color(data, j);
            ctx.out.push(Prim::Wedge {
                cx,
                cy,
                r_outer: r,
                r_inner: ri,
                a0: a,
                a1: (a + sweep).min(TAU),
                fill,
                stroke: Some((ctx.p.background, 1.5)),
            });
            if (chart.labels.value || names) && vals.len() <= MAX_LABELS {
                let t = if names { cat_label(data, j) } else { f.format(s.values.get(j).copied().flatten().unwrap_or(0.0), None) };
                let mid = a + sweep / 2.0;
                let rr = if ri > 0.0 { (r + ri) / 2.0 } else { r * 0.65 };
                let room = sweep * rr;
                if ctx.tw(&t, LABEL_SIZE) <= room.max(r - ri) && room >= LABEL_SIZE {
                    labels.push((cx + rr * mid.sin(), cy - rr * mid.cos(), t, on(fill)));
                }
            }
        }
        a += sweep;
    }
    for (x, y, t, c) in labels {
        ctx.text(x, y, &t, LABEL_SIZE, c, HAlign::Center, VAlign::Middle);
    }
}

// ---------------------------------------------------------------- treemap

fn worst(row: &[f64], side: f64) -> f64 {
    let s: f64 = row.iter().sum();
    if s <= 0.0 || side <= 0.0 {
        return f64::INFINITY;
    }
    let (mn, mx) = row.iter().fold((f64::INFINITY, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    let s2 = s * s;
    let w2 = side * side;
    (w2 * mx / s2).max(s2 / (w2 * mn))
}

/// Squarified treemap layout of (index, area) items, sorted descending, into `r`.
fn squarify(items: &[(usize, f64)], r: Bx) -> Vec<(usize, Bx)> {
    let total: f64 = items.iter().map(|i| i.1).sum();
    let area = (r.w as f64) * (r.h as f64);
    if !(total > 0.0 && area > 0.0) {
        return vec![];
    }
    let scale = area / total;
    let mut out = Vec::with_capacity(items.len());
    let mut rem = r;
    let mut row: Vec<(usize, f64)> = Vec::new();
    let mut i = 0;
    let layout = |row: &[(usize, f64)], rem: &mut Bx, out: &mut Vec<(usize, Bx)>| {
        let s: f64 = row.iter().map(|x| x.1).sum();
        if s <= 0.0 {
            return;
        }
        if rem.w >= rem.h {
            let cw = (s / rem.h.max(1e-6) as f64) as f32;
            let mut y = rem.y;
            for (j, a) in row {
                let h = (*a / cw.max(1e-6) as f64) as f32;
                out.push((*j, Bx { x: rem.x, y, w: cw, h }));
                y += h;
            }
            rem.x += cw;
            rem.w = (rem.w - cw).max(0.0);
        } else {
            let rh = (s / rem.w.max(1e-6) as f64) as f32;
            let mut x = rem.x;
            for (j, a) in row {
                let w = (*a / rh.max(1e-6) as f64) as f32;
                out.push((*j, Bx { x, y: rem.y, w, h: rh }));
                x += w;
            }
            rem.y += rh;
            rem.h = (rem.h - rh).max(0.0);
        }
    };
    while let Some(&(j, v)) = items.get(i) {
        let a = v * scale;
        let side = rem.w.min(rem.h) as f64;
        let cur: Vec<f64> = row.iter().map(|x| x.1).collect();
        let mut with = cur.clone();
        with.push(a);
        if row.is_empty() || worst(&with, side) <= worst(&cur, side) {
            row.push((j, a));
            i += 1;
        } else {
            layout(&row, &mut rem, &mut out);
            row.clear();
        }
    }
    if !row.is_empty() {
        layout(&row, &mut rem, &mut out);
    }
    out
}

fn treemap(ctx: &mut Ctx, chart: &Chart, data: &ChartData, area: Bx) {
    let Some(s) = data.series.first() else { return };
    let mut items: Vec<(usize, f64)> =
        s.values.iter().take(MAX_MARKERS).enumerate().filter_map(|(j, v)| v.filter(|v| *v > 0.0).map(|v| (j, v))).collect();
    items.sort_by(|a, b| b.1.total_cmp(&a.1));
    let f = Fmt::new(&s.number_format);
    for (j, b) in squarify(&items, area) {
        let fill = point_color(data, j);
        ctx.rect(b.x, b.y, b.w, b.h, fill, Some((ctx.p.background, 1.5)));
        if b.w > 24.0 && b.h > LABEL_SIZE * 1.6 {
            let name = ctx.fit(&cat_label(data, j), LABEL_SIZE, b.w - 8.0);
            ctx.text(b.x + 4.0, b.y + 4.0, &name, LABEL_SIZE, on(fill), HAlign::Left, VAlign::Top);
            if chart.labels.value && b.h > LABEL_SIZE * 3.2 {
                let v = items.iter().find(|x| x.0 == j).map(|x| x.1).unwrap_or(0.0);
                let t = ctx.fit(&f.format(v, None), LABEL_SIZE, b.w - 8.0);
                ctx.text(b.x + 4.0, b.y + 4.0 + LABEL_SIZE * 1.4, &t, LABEL_SIZE, on(fill), HAlign::Left, VAlign::Top);
            }
        }
    }
}

// ---------------------------------------------------------------- radar

fn radar(ctx: &mut Ctx, chart: &Chart, data: &ChartData, area: Bx) {
    let ncat = data.categories.len().max(data.series.iter().map(|s| s.values.len()).max().unwrap_or(0)).min(1000);
    if ncat == 0 {
        return;
    }
    let labels: Vec<String> = (0..ncat).map(|j| cat_label(data, j)).collect();
    let lw = labels.iter().map(|t| ctx.tw(t, LABEL_SIZE)).fold(0.0f32, f32::max).min(area.w * 0.2);
    let r = ((area.w - 2.0 * (lw + 8.0)).min(area.h - 2.0 * (LABEL_SIZE * 1.4 + 6.0)) / 2.0).max(0.0);
    if r < 5.0 {
        return;
    }
    let (cx, cy) = (area.cx(), area.cy());
    let (lo, hi) = value_range(data.series.iter().flat_map(|s| s.values.iter().flatten().copied())).unwrap_or((0.0, 0.0));
    let sc = nice_scale(lo, hi, true);
    let f = Fmt::new(data.series.first().map(|s| s.number_format.as_str()).unwrap_or("General"));
    let ang = |j: usize| j as f32 / ncat as f32 * TAU;
    let pt = |a: f32, rr: f32| [cx + rr * a.sin(), cy - rr * a.cos()];
    let ticks = sc.ticks();
    let spacing = r / ticks.len().saturating_sub(1).max(1) as f32;
    let every = ((LABEL_SIZE * 1.3 / spacing.max(1e-3)).ceil() as usize).max(1);
    for (ti, t) in ticks.into_iter().enumerate() {
        let rr = sc.frac(t) * r;
        if rr > 0.5 && gridlines(chart) {
            let mut ring: Vec<[f32; 2]> = (0..ncat).map(|j| pt(ang(j), rr)).collect();
            if ncat < 3 {
                ring = (0..=48).map(|k| pt(k as f32 / 48.0 * TAU, rr)).collect();
            } else if let Some(p) = ring.first().copied() {
                ring.push(p);
            }
            ctx.line(ring, ctx.p.grid, 0.75);
        }
        if ti % every == 0 {
            ctx.text(cx - 3.0, cy - rr, &f.format(t, Some(sc.step)), LABEL_SIZE * 0.9, ctx.p.text, HAlign::Right, VAlign::Middle);
        }
    }
    let step = ncat.div_ceil(72).max(1);
    for j in (0..ncat).step_by(step) {
        let a = ang(j);
        ctx.line(vec![[cx, cy], pt(a, r)], ctx.p.grid, 0.75);
        let p = pt(a, r + 6.0);
        let (sa, ca) = (a.sin(), a.cos());
        let align = if sa > 0.1 {
            HAlign::Left
        } else if sa < -0.1 {
            HAlign::Right
        } else {
            HAlign::Center
        };
        let valign = if ca > 0.1 {
            VAlign::Bottom
        } else if ca < -0.1 {
            VAlign::Top
        } else {
            VAlign::Middle
        };
        let t = ctx.fit(labels.get(j).map(String::as_str).unwrap_or(""), LABEL_SIZE, lw.max(20.0));
        ctx.text(p[0], p[1], &t, LABEL_SIZE, ctx.p.text, align, valign);
    }
    for s in &data.series {
        let mut pts: Vec<[f32; 2]> = (0..ncat).map(|j| pt(ang(j), sc.frac(s.values.get(j).copied().flatten().unwrap_or(sc.min)) * r)).collect();
        if let Some(p) = pts.first().copied() {
            pts.push(p);
        }
        ctx.line(pts, s.color, 2.0);
    }
}

// ---------------------------------------------------------------- box & whisker

fn quantile(sorted: &[f64], q: f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    let pos = q * (n - 1) as f64;
    let i = pos.floor() as usize;
    let frac = pos - i as f64;
    let a = sorted.get(i).copied().unwrap_or(0.0);
    let b = sorted.get(i + 1).copied().unwrap_or(a);
    a + (b - a) * frac
}

fn box_whisker(ctx: &mut Ctx, data: &ChartData, area: Bx) {
    let labels: Vec<String> = data.series.iter().map(|s| s.name.clone()).collect();
    let Some((lo, hi)) = value_range(data.series.iter().flat_map(|s| s.values.iter().flatten().copied())) else { return };
    let ys = nice_scale(lo, hi, false);
    let f = Fmt::new(data.series.first().map(|s| s.number_format.as_str()).unwrap_or("General"));
    let plot = frame(ctx, area, CatAxis::Labels(&labels), &ValAxis { scale: ys, fmt: &f, hidden: false }, None, false, true);
    if !plot.ok() {
        return;
    }
    let n = data.series.len().max(1);
    let cw = plot.w / n as f32;
    let bw = (cw * 0.4).min(80.0);
    let vy = |v: f64| plot.bottom() - ys.frac(v) * plot.h;
    for (i, s) in data.series.iter().enumerate() {
        let mut v: Vec<f64> = s.values.iter().flatten().copied().collect();
        if v.is_empty() {
            continue;
        }
        v.sort_by(f64::total_cmp);
        let (q1, med, q3) = (quantile(&v, 0.25), quantile(&v, 0.5), quantile(&v, 0.75));
        let iqr = q3 - q1;
        let (flo, fhi) = (q1 - 1.5 * iqr, q3 + 1.5 * iqr);
        let wlo = v.iter().copied().find(|x| *x >= flo).unwrap_or(q1);
        let whi = v.iter().rev().copied().find(|x| *x <= fhi).unwrap_or(q3);
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        let c = plot.x + (i as f32 + 0.5) * cw;
        ctx.vline(c, vy(whi), vy(q3), s.color, 1.25);
        ctx.vline(c, vy(q1), vy(wlo), s.color, 1.25);
        ctx.hline(c - bw / 4.0, c + bw / 4.0, vy(whi), s.color, 1.25);
        ctx.hline(c - bw / 4.0, c + bw / 4.0, vy(wlo), s.color, 1.25);
        let (yt, yb) = (vy(q3), vy(q1));
        ctx.rect(c - bw / 2.0, yt, bw, (yb - yt).max(0.5), s.color, None);
        ctx.hline(c - bw / 2.0, c + bw / 2.0, vy(med), WHITE, 1.5);
        let (mx, my, d) = (c, vy(mean), 3.0);
        ctx.line(vec![[mx - d, my - d], [mx + d, my + d]], WHITE, 1.25);
        ctx.line(vec![[mx - d, my + d], [mx + d, my - d]], WHITE, 1.25);
        for o in v.iter().filter(|x| **x < flo || **x > fhi).take(MAX_MARKERS) {
            ctx.out.push(Prim::Circle { cx: c, cy: vy(*o), r: 2.5, fill: None, stroke: Some((s.color, 1.0)) });
        }
    }
}

// ---------------------------------------------------------------- stock

fn stock(ctx: &mut Ctx, data: &ChartData, area: Bx) {
    let ncat = data.categories.len().max(data.series.iter().map(|s| s.values.len()).max().unwrap_or(0)).min(MAX_CATS);
    if ncat == 0 {
        return;
    }
    let labels: Vec<String> = (0..ncat).map(|j| cat_label(data, j)).collect();
    let Some((lo, hi)) = value_range(data.series.iter().flat_map(|s| s.values.iter().flatten().copied())) else { return };
    let ys = nice_scale(lo, hi, false);
    let f = Fmt::new(data.series.first().map(|s| s.number_format.as_str()).unwrap_or("General"));
    let plot = frame(ctx, area, CatAxis::Labels(&labels), &ValAxis { scale: ys, fmt: &f, hidden: false }, None, false, true);
    if !plot.ok() {
        return;
    }
    let ser = |k: usize| data.series.get(k);
    let (open, high, low, close) = match data.series.len() {
        0 => return,
        1 => (None, None, None, ser(0)),
        2 => (None, ser(0), ser(1), None),
        3 => (None, ser(0), ser(1), ser(2)),
        _ => (ser(0), ser(1), ser(2), ser(3)),
    };
    let get = |s: Option<&SeriesData>, j: usize| s.and_then(|s| s.values.get(j).copied().flatten());
    let cw = plot.w / ncat as f32;
    let tick = (cw * 0.25).max(1.0);
    let vy = |v: f64| plot.bottom() - ys.frac(v) * plot.h;
    for j in 0..ncat {
        let c = plot.x + (j as f32 + 0.5) * cw;
        if let (Some(h), Some(l)) = (get(high, j), get(low, j)) {
            ctx.vline(c, vy(h), vy(l), ctx.p.stock, 1.25);
        }
        match (get(open, j), get(close, j)) {
            (Some(o), Some(cl)) => {
                let (yo, yc) = (vy(o), vy(cl));
                let bw = (cw * 0.5).max(1.0);
                let fill = if cl >= o { ctx.p.background } else { ctx.p.stock };
                ctx.rect(c - bw / 2.0, yo.min(yc), bw, (yo - yc).abs().max(0.75), fill, Some((ctx.p.stock, 1.0)));
            }
            (None, Some(cl)) => {
                if high.is_some() {
                    ctx.hline(c, c + tick, vy(cl), ctx.p.stock, 1.25);
                } else {
                    ctx.out.push(Prim::Circle { cx: c, cy: vy(cl), r: 2.5, fill: Some(ctx.p.stock), stroke: None });
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- final safety pass

fn fin(v: f32) -> bool {
    v.is_finite()
}

fn clamp_stroke(s: Option<(Rgba, f32)>) -> Option<(Rgba, f32)> {
    s.filter(|(_, w)| fin(*w) && *w > 0.0).map(|(c, w)| (c, w.min(50.0)))
}

/// Drops non-finite primitives and clamps every coordinate into the `w`×`h` box.
pub(crate) fn finalize(prims: Vec<Prim>, w: f32, h: f32) -> Vec<Prim> {
    let cx = |v: f32| v.clamp(0.0, w);
    let cy = |v: f32| v.clamp(0.0, h);
    let pts_ok = |pts: &[[f32; 2]]| pts.iter().all(|p| fin(p[0]) && fin(p[1]));
    prims
        .into_iter()
        .filter_map(|p| match p {
            Prim::Rect { x, y, w: rw, h: rh, fill, stroke, radius } => {
                if !(fin(x) && fin(y) && fin(rw) && fin(rh)) {
                    return None;
                }
                let (x0, x1) = (cx(x.min(x + rw)), cx(x.max(x + rw)));
                let (y0, y1) = (cy(y.min(y + rh)), cy(y.max(y + rh)));
                if x1 - x0 <= 0.0 || y1 - y0 <= 0.0 {
                    return None;
                }
                let radius = if fin(radius) { radius.clamp(0.0, (x1 - x0).min(y1 - y0) / 2.0) } else { 0.0 };
                Some(Prim::Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0, fill, stroke: clamp_stroke(stroke), radius })
            }
            Prim::Line { pts, color, width, dash } => {
                if !pts_ok(&pts) || pts.len() < 2 || !fin(width) {
                    return None;
                }
                let pts = pts.into_iter().map(|p| [cx(p[0]), cy(p[1])]).collect();
                Some(Prim::Line { pts, color, width: width.clamp(0.1, 50.0), dash })
            }
            Prim::Path { contours, paint } => {
                let contours: Vec<Vec<[f32; 2]>> =
                    contours.into_iter().filter(|c| pts_ok(c)).map(|c| c.into_iter().map(|p| [cx(p[0]), cy(p[1])]).collect()).collect();
                (!contours.is_empty()).then_some(Prim::Path { contours, paint })
            }
            Prim::Polygon { pts, fill, stroke } => {
                if !pts_ok(&pts) || pts.len() < 3 {
                    return None;
                }
                let pts = pts.into_iter().map(|p| [cx(p[0]), cy(p[1])]).collect();
                Some(Prim::Polygon { pts, fill, stroke: clamp_stroke(stroke) })
            }
            Prim::Wedge { cx: x, cy: y, r_outer, r_inner, a0, a1, fill, stroke } => {
                if ![x, y, r_outer, r_inner, a0, a1].iter().all(|v| fin(*v)) {
                    return None;
                }
                let (x, y) = (cx(x), cy(y));
                let maxr = x.min(w - x).min(y).min(h - y);
                let ro = r_outer.min(maxr);
                if ro <= 0.0 {
                    return None;
                }
                Some(Prim::Wedge { cx: x, cy: y, r_outer: ro, r_inner: r_inner.clamp(0.0, ro), a0, a1, fill, stroke: clamp_stroke(stroke) })
            }
            Prim::Circle { cx: x, cy: y, r, fill, stroke } => {
                if !(fin(x) && fin(y) && fin(r)) {
                    return None;
                }
                let (x, y) = (cx(x), cy(y));
                let r = r.min(x.min(w - x).min(y).min(h - y));
                if r <= 0.0 {
                    return None;
                }
                Some(Prim::Circle { cx: x, cy: y, r, fill, stroke: clamp_stroke(stroke) })
            }
            Prim::Text { x, y, text, size, color, bold, align, valign, rotation } => {
                if !(fin(x) && fin(y) && fin(size) && fin(rotation)) || text.is_empty() {
                    return None;
                }
                Some(Prim::Text { x: cx(x), y: cy(y), text, size: size.clamp(1.0, 200.0), color, bold, align, valign, rotation })
            }
        })
        .collect()
}

#[cfg(test)]
mod smooth_tests {
    use super::*;

    #[test]
    fn long_runs_are_smoothed_uniformly_within_the_cap() {
        let plot = Bx { x: 0.0, y: 0.0, w: 3000.0, h: 100.0 };
        let pts: Vec<[f32; 2]> = (0..1500).map(|i| [i as f32 * 2.0, if i % 2 == 0 { 20.0 } else { 80.0 }]).collect();
        let out = smooth_run(pts, plot);
        assert!(out.len() <= MAX_LINE_PTS * 2 + 1, "{}", out.len());
        // Two sub-segments per segment all the way to the end, not 100 each and then a straight tail.
        assert_eq!(out.len(), 1499 * 2 + 1);
        assert_eq!(out.last().copied(), Some([2998.0, 80.0]));
    }

    #[test]
    fn spline_overshoot_is_clamped_to_the_plot() {
        let plot = Bx { x: 0.0, y: 10.0, w: 300.0, h: 100.0 };
        // A step right at the plot edges: Catmull-Rom overshoots past both.
        let pts = vec![[0.0, 110.0], [100.0, 110.0], [110.0, 10.0], [200.0, 10.0], [300.0, 10.0]];
        let out = smooth_run(pts, plot);
        assert!(out.len() > 5);
        assert!(out.iter().all(|p| (0.0..=300.0).contains(&p[0]) && (10.0..=110.0).contains(&p[1])));
    }
}
