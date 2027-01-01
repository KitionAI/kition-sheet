//! DrawingML charts (`xl/charts/chartN.xml`): reading the common 2-D/3-D chart groups into the
//! shared stored chart (`kition_sheet_model::stored::Chart`, its data as references into the
//! workbook), and writing a sheet's charts (with cached series values) from scratch.

use std::fmt::Write as _;

use kition_office_core::chart::{ChartKind, Grouping, LegendPos};
use kition_sheet_core::Value;
use kition_sheet_formula::{Expr, SheetSel};
use kition_sheet_model::chart_words;
use kition_sheet_model::stored::{
    self, AxisKind, AxisPos, BarType, CellRef, DataPoint, ErrorBars, Fill, LabelPos, NumberData, SeriesName, Trendline,
};
use kition_sheet_model::{Anchor, Chart, MainAxes, Plot, Workbook, follows_chart, overlap_grouping};

use crate::dml::{color_xml, read_color, read_line};
use crate::xml::{El, esc, esc_attr, num};

// ---------------------------------------------------------------- reading

fn group_kind(g: &El) -> Option<Plot> {
    let grouping = g.child_val("grouping").unwrap_or("standard");
    let stacked = grouping == "stacked";
    let pct = grouping == "percentStacked";
    Some(match g.name.as_str() {
        "barChart" | "bar3DChart" => {
            let bar = g.child_val("barDir") == Some("bar");
            match (bar, stacked, pct) {
                (false, true, _) => Plot::StackedColumn,
                (false, _, true) => Plot::PercentColumn,
                (false, _, _) => Plot::Column,
                (true, true, _) => Plot::StackedBar,
                (true, _, true) => Plot::PercentBar,
                (true, _, _) => Plot::Bar,
            }
        }
        "lineChart" | "line3DChart" => {
            if stacked {
                Plot::StackedLine
            } else if pct {
                Plot::PercentLine
            } else {
                let group_markers = g.child_val("marker").is_none_or(|v| v == "1" || v == "true");
                // A line chart's series have no markers; one with a marker of its own stays a line
                // chart while any other has none.
                let any_none = g.kids("ser").any(|s| s.path(&["marker", "symbol"]).and_then(|m| m.attr("val")) == Some("none"));
                if !group_markers || any_none { Plot::Line } else { Plot::LineMarkers }
            }
        }
        "pieChart" | "pie3DChart" | "ofPieChart" => Plot::Pie,
        "doughnutChart" => Plot::Doughnut,
        "areaChart" | "area3DChart" => {
            if stacked {
                Plot::StackedArea
            } else if pct {
                Plot::PercentArea
            } else {
                Plot::Area
            }
        }
        "scatterChart" => {
            let no_lines = g.kids("ser").all(|s| s.path(&["spPr", "ln"]).is_some_and(|l| l.child("noFill").is_some()));
            if g.child_val("scatterStyle") == Some("marker") || (no_lines && g.kids("ser").next().is_some()) {
                Plot::Scatter
            } else {
                Plot::ScatterLines
            }
        }
        "bubbleChart" => Plot::Bubble,
        "radarChart" => Plot::Radar,
        "stockChart" => Plot::Stock,
        _ => return None,
    })
}

/// A reference's formula as the file writes it, without its `=`.
fn formula(f: &El) -> String {
    let t = f.text.trim();
    t.strip_prefix('=').unwrap_or(t).to_string()
}

/// A data source's reference (`c:numRef`, `c:strRef`, `c:multiLvlStrRef`).
fn data_ref(e: &El) -> Option<CellRef> {
    ["numRef", "strRef", "multiLvlStrRef"].iter().find_map(|k| e.child(k).and_then(|r| r.child("f"))).map(|f| CellRef { formula: formula(f) })
}

/// A literal's points (`c:numLit`, `c:strLit`) by index, `ptCount` long.
fn literal_points(l: &El) -> Vec<Option<String>> {
    let count = l.child_val("ptCount").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let mut out: Vec<Option<String>> = Vec::new();
    for (i, p) in l.kids("pt").enumerate().take(MAX_CACHE as usize) {
        let Some(v) = p.child("v") else { continue };
        let idx = p.attr("idx").and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < MAX_CACHE as usize).unwrap_or(i);
        if out.len() <= idx {
            out.resize(idx + 1, None);
        }
        if let Some(slot) = out.get_mut(idx) {
            *slot = Some(v.text.clone());
        }
    }
    if out.len() < count.min(MAX_CACHE as usize) {
        out.resize(count.min(MAX_CACHE as usize), None);
    }
    out
}

/// Numbers (`c:val`, `c:yVal`, `c:xVal`, `c:bubbleSize`, `c:plus`, `c:minus`): a reference, or
/// inline values from a `c:numLit`.
fn number_data(e: Option<&El>) -> Option<NumberData> {
    let e = e?;
    if let Some(r) = data_ref(e) {
        return Some(NumberData::Ref(r));
    }
    let l = e.child("numLit")?;
    Some(NumberData::Values(literal_points(l).into_iter().map(|v| v.and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())).collect()))
}

/// Texts of a `c:strLit` or `c:numLit` (categories given inline).
fn literal_texts(e: &El) -> Option<Vec<String>> {
    let l = e.child("strLit").or_else(|| e.child("numLit"))?;
    Some(literal_points(l).into_iter().map(Option::unwrap_or_default).collect())
}

fn number_attr(e: Option<&El>) -> Option<f64> {
    e.and_then(|e| e.attr("val")).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())
}

fn read_trendline(t: &El) -> Trendline {
    let num = |k: &str| number_attr(t.child(k));
    Trendline {
        kind: t.child("trendlineType").and_then(|e| e.attr("val")).and_then(chart_words::trendline_word).unwrap_or("linear").to_string(),
        order: num("order").map(|v| v as u32),
        period: num("period").map(|v| v as u32),
        forward: num("forward").filter(|v| *v > 0.0),
        backward: num("backward").filter(|v| *v > 0.0),
        intercept: num("intercept"),
        name: t.child("name").map(|n| n.text.clone()),
        stroke: t.path(&["spPr", "ln"]).map(|l| read_line(l).0).unwrap_or_default(),
    }
}

fn read_error_bars(e: &El) -> ErrorBars {
    let kind = e.child("errValType").and_then(|v| v.attr("val")).and_then(chart_words::error_bars_word).unwrap_or("fixedValue");
    ErrorBars {
        kind: kind.to_string(),
        value: number_attr(e.child("val")).map(|v| kition_office_core::chart::error_amount_from_ooxml(kind, v)),
        bar_type: match e.child_val("errBarType") {
            Some("plus") => BarType::Plus,
            Some("minus") => BarType::Minus,
            _ => BarType::Both,
        },
        no_end_cap: e.child_val("noEndCap").is_some_and(|v| v == "1" || v == "true"),
        stroke: e.path(&["spPr", "ln"]).map(|l| read_line(l).0).unwrap_or_default(),
        plus: number_data(e.child("plus")),
        minus: number_data(e.child("minus")),
    }
}

/// A solid paint's colour inside `e`, as a series' or a point's one colour.
fn solid(e: Option<&El>) -> Option<Fill> {
    e.and_then(read_color).filter(|c| !c.is_auto()).map(Fill::Solid)
}

/// A series, and the categories it gives inline (a `c:strLit`), which the chart holds.
fn read_series(s: &El) -> (stored::Series, Option<Vec<String>>) {
    let name = s.child("tx").and_then(|tx| {
        if let Some(f) = tx.path(&["strRef", "f"]) {
            Some(SeriesName::Ref(CellRef { formula: formula(f) }))
        } else {
            tx.child("v").map(|v| SeriesName::Text(v.text.clone()))
        }
    });
    let sp = s.child("spPr");
    let fill = solid(sp.and_then(|p| p.child("solidFill")))
        .or_else(|| solid(sp.and_then(|p| p.path(&["ln", "solidFill"]))))
        .or_else(|| solid(s.path(&["marker", "spPr", "solidFill"])));
    let (categories, inline) = match s.child("cat") {
        Some(c) => (data_ref(c), literal_texts(c)),
        None => (None, None),
    };
    // A scatter or bubble series' X values; text given inline names its points.
    let (x_values, inline) = match s.child("xVal") {
        Some(x) if x.child("strLit").is_some() => (None, inline.or_else(|| literal_texts(x))),
        x => (number_data(x), inline),
    };
    let mut trendlines = s.kids("trendline").take(16).map(read_trendline);
    let trendline = trendlines.next();
    let mut error_bars = None;
    let mut x_error_bars = None;
    for e in s.kids("errBars") {
        let slot = if e.child_val("errDir") == Some("x") { &mut x_error_bars } else { &mut error_bars };
        if slot.is_none() {
            *slot = Some(read_error_bars(e));
        }
    }
    let mut points: Vec<DataPoint> = Vec::new();
    for pt in s.kids("dPt") {
        let Some(index) = pt.child_val("idx").and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < 10_000) else { continue };
        let Some(fill) = solid(pt.path(&["spPr", "solidFill"])) else { continue };
        if !points.iter().any(|p| p.index == index) {
            points.push(DataPoint { index, fill: Some(fill), ..DataPoint::default() });
        }
    }
    let series = stored::Series {
        name: name.unwrap_or_default(),
        values: number_data(s.child("val").or_else(|| s.child("yVal"))).unwrap_or_default(),
        categories,
        x_values,
        sizes: number_data(s.child("bubbleSize")),
        fill,
        stroke: stored::Line {
            width: sp
                .and_then(|p| p.child("ln"))
                .and_then(|l| l.attr("w"))
                .and_then(|w| w.trim().parse::<f64>().ok())
                .filter(|w| w.is_finite() && *w >= 0.0)
                .map(|w| (w / 12_700.0).min(1584.0)),
            ..stored::Line::default()
        },
        smooth: s.child("smooth").and_then(|e| e.attr("val")).and_then(|v| v.parse::<u8>().ok()).is_some_and(|v| v != 0),
        trendline,
        more_trendlines: trendlines.collect(),
        error_bars,
        x_error_bars,
        marker: s.path(&["marker", "symbol"]).and_then(|m| m.attr("val")).filter(|v| MARKERS.contains(v)).map(str::to_string),
        points,
        ..stored::Series::default()
    };
    (series, inline)
}

fn rich_title(t: &El) -> Option<String> {
    let tx = t.child("tx")?;
    if let Some(rich) = tx.child("rich") {
        let paras: Vec<String> =
            rich.kids("p").map(|p| p.kids("r").filter_map(|r| r.child("t")).map(|t| t.text.as_str()).collect::<String>()).collect();
        let s = paras.join("\n");
        return if s.is_empty() { None } else { Some(s) };
    }
    if let Some(sr) = tx.child("strRef") {
        if let Some(v) = sr.path(&["strCache", "pt", "v"]) {
            return Some(v.text.clone());
        }
        return sr.child("f").map(|f| f.text.trim().to_string());
    }
    None
}

fn axis_ids(g: &El) -> Vec<String> {
    g.kids("axId").filter_map(|a| a.attr("val")).map(str::to_string).collect()
}

/// A percentage the file writes (`gapWidth`, `overlap`, `holeSize`) as a fraction, left out when
/// it is the one the writer writes.
fn percent(g: Option<&El>, name: &str, written: Option<f64>) -> Option<f64> {
    let v = number_attr(g?.child(name))?;
    (Some(v) != written).then_some(v / 100.0)
}

pub fn read_chart(root: &El) -> Option<Chart> {
    let chart = root.child("chart")?;
    let plot = chart.child("plotArea")?;
    let note = |uri: &str, name: &str| root.child("extLst").and_then(|l| l.kids("ext").find(|e| e.attr("uri") == Some(uri))?.child(name));
    let plain_note = note(PLAIN_LINES_URI, "plainLines");
    let listed: Option<Vec<&str>> = plain_note.and_then(|n| n.attr("series")).map(|v| v.split_whitespace().collect());
    let plain_lines = plain_note.is_some() && listed.is_none();
    let groups: Vec<(&El, Plot)> =
        plot.children.iter().filter_map(|g| group_kind(g).map(|k| (g, if plain_lines && k == Plot::LineMarkers { Plot::Line } else { k }))).collect();
    // A series has its group's type; one of a line group, the type the kit's note says.
    let own_kind = |s: &El, group: Plot| match &listed {
        Some(plain) if matches!(group, Plot::Line | Plot::LineMarkers) => {
            if s.child_val("order").is_some_and(|order| plain.contains(&order)) {
                Plot::Line
            } else {
                Plot::LineMarkers
            }
        }
        _ => group,
    };
    let first = *groups.first()?;
    let first_kind = first.0.kids("ser").next().map_or(first.1, |s| own_kind(s, first.1));
    let combination = groups.len() > 1 || first.0.kids("ser").any(|s| own_kind(s, first.1) != first_kind);
    let first_axes = groups.iter().map(|(g, _)| axis_ids(g)).find(|ids| !ids.is_empty()).unwrap_or_default();
    let mut out = stored::Chart::default();
    first_kind.set(&mut out);
    if combination {
        // A combination's own type is the kit's note, else its first series'.
        let note = note(CHART_KIND_URI, "chartKind");
        if let Some(kind) = note.and_then(|n| n.attr("val")).and_then(ChartKind::parse) {
            out.kind = kind;
            out.grouping = Grouping::from_ooxml(note.and_then(|n| n.attr("grouping")).unwrap_or_default());
        }
        out.scatter_style = groups.iter().find_map(|(_, k)| k.scatter_style()).map(str::to_string);
    }
    let mut orders = Vec::new();
    for (g, k) in &groups {
        for s in g.kids("ser") {
            let (mut ser, inline) = read_series(s);
            let k = own_kind(s, *k);
            // A marker is the series' own where it is not its type's.
            let default = match k {
                Plot::Line | Plot::StackedLine | Plot::PercentLine | Plot::ScatterLines => "none",
                _ => "auto",
            };
            if ser.marker.as_deref() == Some(default) {
                ser.marker = None;
            }
            // In a combination every series has a type of its own.
            if combination {
                let (kind, grouping) = k.kind();
                ser.kind = Some(kind);
                ser.grouping = Some(grouping).filter(|g| !g.is_clustered());
                let axes = axis_ids(g);
                ser.secondary = !axes.is_empty() && axes != first_axes;
            }
            if out.categories.is_empty()
                && let Some(c) = inline
            {
                out.categories = c;
            }
            out.series.push(ser);
            orders.push(s.child_val("order").and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(u32::MAX));
        }
    }
    // The series as the chart numbers them, whichever group holds each.
    if groups.len() > 1 {
        let mut numbered: Vec<_> = orders.into_iter().zip(std::mem::take(&mut out.series)).collect();
        numbered.sort_by_key(|(order, _)| *order);
        out.series = numbered.into_iter().map(|(_, s)| s).collect();
    }
    let show_val = |e: &El| e.child("dLbls").and_then(|d| d.child_val("showVal")).is_some_and(|v| v == "1" || v == "true");
    let val_axes: Vec<&El> = plot.kids("valAx").collect();
    let cat_ax = plot.child("catAx").or_else(|| plot.child("dateAx"));
    let (x_ax, y_ax) = if first_kind.is_xy() {
        let x = val_axes.iter().find(|a| matches!(a.child_val("axPos"), Some("b") | Some("t"))).copied();
        let y = val_axes.iter().find(|a| matches!(a.child_val("axPos"), Some("l") | Some("r"))).copied();
        (x, y)
    } else {
        (cat_ax, val_axes.first().copied())
    };
    let group = |names: &[&str]| groups.iter().map(|(g, _)| *g).find(|g| names.contains(&g.name.as_str()));
    // The bars whose gap and overlap the chart has (`overlap_grouping`): those on the main axes first.
    let is_bars = |g: &&El| matches!(g.name.as_str(), "barChart" | "bar3DChart");
    let on_main = |g: &&El| matches!(axis_ids(g), ids if ids.is_empty() || ids == first_axes);
    let bars = groups.iter().map(|(g, _)| *g).filter(is_bars).find(on_main).or_else(|| group(&["barChart", "bar3DChart"]));
    let stacked = bars.and_then(|b| b.child_val("grouping")).is_some_and(|g| g == "stacked" || g == "percentStacked");
    let pie = group(&["pieChart", "pie3DChart", "ofPieChart", "doughnutChart"]);
    // A title taken off stays an empty one: without any, a chart of one series shows that series' name.
    let removed = chart.child("title").is_none() && chart.child_val("autoTitleDeleted").is_some_and(|v| v == "1" || v == "true");
    out.title = if removed { Some(String::new()) } else { chart.child("title").and_then(rich_title) };
    out.legend = chart.child("legend").map(|l| LegendPos::from_ooxml(l.child_val("legendPos").unwrap_or("r")));
    out.labels.value = groups.iter().any(|(g, _)| show_val(g) || g.kids("ser").any(show_val));
    out.labels.position = groups
        .iter()
        .flat_map(|(g, _)| std::iter::once(*g).chain(g.kids("ser")))
        .find_map(|e| e.path(&["dLbls", "dLblPos"]).and_then(|p| p.attr("val")))
        .and_then(LabelPos::from_ooxml);
    out.labels.format.number_format =
        groups.iter().flat_map(|(g, _)| std::iter::once(*g).chain(g.kids("ser"))).find_map(|e| own_number_format(e.path(&["dLbls", "numFmt"])));
    out.style = root.child_val("style").and_then(|v| v.parse().ok());
    // The two main axes, the X axis 1 and the value axis 2, each crossing the other.
    if x_ax.is_some() || y_ax.is_some() {
        let xy = first_kind.is_xy();
        let bar = matches!(first_kind, Plot::Bar | Plot::StackedBar | Plot::PercentBar);
        let x_kind = if xy {
            AxisKind::Value
        } else if x_ax.is_some_and(|a| a.name == "dateAx") {
            AxisKind::Date
        } else {
            AxisKind::Category
        };
        let (x_side, y_side) = if bar { (AxisPos::Left, AxisPos::Bottom) } else { (AxisPos::Bottom, AxisPos::Left) };
        out.axes = vec![axis_of(x_ax, 1, x_kind, x_side, 2), axis_of(y_ax, 2, AxisKind::Value, y_side, 1)];
        // The secondary value axis (on the right, 4): the value axis of the secondary series' group,
        // which names it after its category or X axis.
        if out.series.iter().any(|s| s.secondary) {
            let secondary = groups
                .iter()
                .map(|(g, _)| axis_ids(g))
                .find(|ids| !ids.is_empty() && *ids != first_axes)
                .and_then(|ids| ids.iter().rev().find_map(|id| val_axes.iter().copied().find(|a| a.child_val("axId") == Some(id))));
            let made = kition_sheet_model::new_secondary_axis();
            out.axes.push(stored::Axis { crosses: made.crosses, ..axis_of(secondary, made.id, made.kind, made.position, made.cross_axis) });
        }
    }
    // The chart's text (`c:txPr`): its size, colour, Latin font and weight, as described.
    if let Some(d) = root.path(&["txPr", "p", "pPr", "defRPr"]) {
        let r = crate::dml::read_rpr(d);
        out.text.props = stored::RunProps { font_size: r.font_size, fill: r.fill, font_family: r.font_family, bold: r.bold, ..Default::default() };
    }
    out.gap_width = percent(bars, "gapWidth", Some(150.0));
    out.overlap = percent(bars, "overlap", stacked.then_some(100.0));
    out.hole_size = percent(group(&["doughnutChart"]), "holeSize", Some(50.0));
    out.first_slice_angle = number_attr(pie.and_then(|p| p.child("firstSliceAng"))).filter(|a| (0.0..=360.0).contains(a)).unwrap_or(0.0);
    let source = root.child("extLst").and_then(|l| l.kids("ext").find_map(|e| e.child("source")));
    out.source = source.and_then(|s| s.attr("range")).map(CellRef::new);
    out.by_rows = source.and_then(|s| s.attr("byRows")) == Some("1");
    Some(Chart { id: 0, anchor: Anchor::default(), chart: out })
}

/// The kit's own note of its plain lines (`line`, not `lineMarkers`). A line group says
/// `<c:marker val="1"/>` and a plain line's series say `<c:symbol val="none"/>`: by that convention a
/// group reads as plain lines when a series of it says so, else as lines with markers. Where a series
/// is not what its group reads as, the note is written: `series` lists the plain lines by number and
/// the others have markers; without `series` they are all plain. Files without it are read by the
/// convention.
const PLAIN_LINES_URI: &str = "https://kition.ai/sheet/chart-plain-lines";

/// The kit's own note of a combination's type (`val`, `grouping`), the one the series without a type
/// of their own follow. Written only where it is not the first series' in the file, which a file
/// without the note is read by.
const CHART_KIND_URI: &str = "https://kition.ai/sheet/chart-kind";

/// The note of the plain lines of `groups` ([`PLAIN_LINES_URI`]), where a series needs it.
/// A chart of lines with markers alone, one of them without, reads as the convention says.
fn plain_lines_note(groups: &[Group<'_>], combination: bool) -> Option<String> {
    let mut plain = Vec::new();
    let (mut marked, mut misread) = (false, false);
    for group in groups {
        let lines = group.series.iter().filter_map(|(i, s, g)| match g {
            G::Line { grouping: "standard", markers } => Some((i, s.marker.as_deref().filter(|m| MARKERS.contains(m)), *markers)),
            _ => None,
        });
        let reads_plain = lines.clone().any(|(_, marker, markers)| marker.map_or(!markers, |m| m == "none"));
        for (i, _, markers) in lines {
            marked |= markers;
            misread |= markers == reads_plain && (combination || !markers);
            if !markers {
                plain.push(i.to_string());
            }
        }
    }
    let series = if marked { format!(" series=\"{}\"", plain.join(" ")) } else { String::new() };
    misread.then(|| format!("<c:ext uri=\"{PLAIN_LINES_URI}\"><k:plainLines xmlns:k=\"https://kition.ai/sheet\" val=\"1\"{series}/></c:ext>"))
}

/// Marker symbols (DrawingML `ST_MarkerStyle`).
const MARKERS: [&str; 11] = ["none", "auto", "circle", "dash", "diamond", "dot", "plus", "square", "star", "triangle", "x"];

/// The number format an axis or a chart's data labels have of their own (`c:numFmt`), not the cells'.
fn own_number_format(f: Option<&El>) -> Option<String> {
    f.filter(|f| f.attr("sourceLinked").is_some_and(|v| v == "0" || v == "false"))
        .and_then(|f| f.attr("formatCode"))
        .filter(|c| !c.is_empty() && *c != "General")
        .map(str::to_string)
}

/// A main axis as the file sets it (`a`; none: the type's automatic one): bounds, major unit, its
/// own number format, whether it is deleted, its title and gridlines.
fn axis_of(a: Option<&El>, id: u32, kind: AxisKind, position: AxisPos, cross_axis: u32) -> stored::Axis {
    let mut axis = stored::Axis { id, kind, position, cross_axis, ..Default::default() };
    let Some(a) = a else { return axis };
    axis.title = a.child("title").and_then(rich_title);
    axis.major_gridlines = a.child("majorGridlines").map(|_| stored::Line::default());
    stored::Axis {
        min: number_attr(a.path(&["scaling", "min"])),
        max: number_attr(a.path(&["scaling", "max"])),
        major: number_attr(a.child("majorUnit")).filter(|v| *v > 0.0),
        number_format: own_number_format(a.child("numFmt")),
        hidden: a.child_val("delete").is_some_and(|v| v == "1" || v == "true"),
        ..axis
    }
}

// ---------------------------------------------------------------- writing

#[derive(Clone, Copy, PartialEq)]
enum G {
    Bar { bar: bool, grouping: &'static str },
    Line { grouping: &'static str, markers: bool },
    Pie,
    Doughnut,
    Area { grouping: &'static str },
    Scatter { lines: bool },
    Bubble,
    Radar,
    Stock,
}

fn group_for(k: Plot) -> G {
    match k {
        Plot::StackedColumn => G::Bar { bar: false, grouping: "stacked" },
        Plot::PercentColumn => G::Bar { bar: false, grouping: "percentStacked" },
        Plot::Bar => G::Bar { bar: true, grouping: "clustered" },
        Plot::StackedBar => G::Bar { bar: true, grouping: "stacked" },
        Plot::PercentBar => G::Bar { bar: true, grouping: "percentStacked" },
        Plot::Line => G::Line { grouping: "standard", markers: false },
        Plot::LineMarkers => G::Line { grouping: "standard", markers: true },
        Plot::StackedLine => G::Line { grouping: "stacked", markers: false },
        Plot::PercentLine => G::Line { grouping: "percentStacked", markers: false },
        Plot::Pie => G::Pie,
        Plot::Doughnut => G::Doughnut,
        Plot::Area => G::Area { grouping: "standard" },
        Plot::StackedArea => G::Area { grouping: "stacked" },
        Plot::PercentArea => G::Area { grouping: "percentStacked" },
        Plot::Scatter => G::Scatter { lines: false },
        Plot::ScatterLines => G::Scatter { lines: true },
        Plot::Bubble => G::Bubble,
        Plot::Radar => G::Radar,
        Plot::Stock => G::Stock,
        // Combo charts start from clustered columns; chartex kinds have their own part.
        _ => G::Bar { bar: false, grouping: "clustered" },
    }
}

/// A chart group of the file (`c:barChart`, `c:lineChart`…): the series of one type on one pair of
/// axes, each with its number in the chart and the type it is written as.
struct Group<'a> {
    secondary: bool,
    plot: Plot,
    series: Vec<(usize, &'a stored::Series, G)>,
}

impl Group<'_> {
    fn g(&self) -> G {
        match group_for(self.plot) {
            // A stock chart has 3 or 4 series (high-low-close, open-high-low-close).
            G::Stock if !(3..=4).contains(&self.series.len()) => G::Line { grouping: "standard", markers: false },
            g => g,
        }
    }
}

/// The chart's groups, those of the main axes first: one, or a combination's, by type and axes. On
/// each pair of axes areas come first, then columns or bars, then lines and points, as they lie over
/// one another. Lines with and without markers are one group, as a file has them.
fn chart_groups(ch: &stored::Chart) -> Vec<Group<'_>> {
    let plot = Plot::of(ch);
    if plot != Plot::Combo {
        let mut whole = Group { secondary: false, plot, series: vec![] };
        whole.series = ch.series.iter().enumerate().map(|(i, s)| (i, s, group_for(plot))).collect();
        let g = whole.g();
        whole.series.iter_mut().for_each(|s| s.2 = g);
        return vec![whole];
    }
    let plain = |p: Plot| if p == Plot::LineMarkers { Plot::Line } else { p };
    // Without a series on the main axes, the others have them.
    let main = ch.series.iter().any(|s| !s.secondary);
    let mut groups: Vec<Group<'_>> = Vec::new();
    for (i, s) in ch.series.iter().enumerate() {
        let (secondary, plot) = (s.secondary && main, Plot::of_series(ch, s));
        let own = (i, s, group_for(plot));
        match groups.iter_mut().find(|g| g.secondary == secondary && plain(g.plot) == plain(plot)) {
            Some(group) => {
                if plot == Plot::Line {
                    group.plot = plot;
                }
                group.series.push(own);
            }
            None => groups.push(Group { secondary, plot, series: vec![own] }),
        }
    }
    groups.sort_by_key(|group| {
        let layer = match group_for(group.plot) {
            G::Area { .. } => 0,
            G::Bar { .. } => 1,
            G::Line { .. } => 2,
            _ => 3,
        };
        (group.secondary, layer)
    });
    for group in &mut groups {
        let g = group.g();
        if group.plot == Plot::Stock {
            group.series.iter_mut().for_each(|s| s.2 = g);
        }
    }
    groups
}

const MAX_CACHE: u64 = 100_000;

/// Values of a same-workbook reference (`Sheet1!$B$2:$B$9`), row-major.
pub(crate) fn ref_values(wb: &Workbook, sheet_idx: usize, f: &str) -> Option<Vec<Value>> {
    let e = kition_sheet_formula::parse(f).ok()?;
    let Expr::Ref(r) = e else { return None };
    let si = match &r.sheet {
        SheetSel::Current => sheet_idx,
        SheetSel::Named(n) => wb.sheet_index(n)?,
        SheetSel::Span(..) => return None,
    };
    let sheet = wb.sheet(si)?;
    let mut range = r.range();
    // Whole columns/rows: limit to the used range.
    if let Some(u) = sheet.used_range() {
        range = range.intersection(&u)?;
    }
    if range.count() > MAX_CACHE {
        return None;
    }
    Some(range.iter().map(|c| sheet.value(c)).collect())
}

/// Numbers as `c:{tag}`: a reference with its cached values, or inline values.
fn number_xml(tag: &str, d: &NumberData, wb: &Workbook, si: usize) -> String {
    match d {
        NumberData::Ref(r) => num_data(tag, Some(&r.formula), wb, si),
        NumberData::Values(v) if v.is_empty() => format!("<c:{tag}><c:numLit><c:ptCount val=\"0\"/></c:numLit></c:{tag}>"),
        NumberData::Values(v) => {
            let mut s = format!("<c:{tag}><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>", v.len());
            for (i, n) in v.iter().enumerate().take(MAX_CACHE as usize) {
                if let Some(n) = n {
                    let _ = write!(s, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", num(*n));
                }
            }
            let _ = write!(s, "</c:numLit></c:{tag}>");
            s
        }
    }
}

/// Texts given inline as `c:{tag}` (a `c:strLit`).
fn text_literal(tag: &str, texts: &[String]) -> String {
    let mut s = format!("<c:{tag}><c:strLit><c:ptCount val=\"{}\"/>", texts.len());
    for (i, v) in texts.iter().enumerate().take(MAX_CACHE as usize) {
        let _ = write!(s, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", esc(v));
    }
    let _ = write!(s, "</c:strLit></c:{tag}>");
    s
}

fn num_data(tag: &str, f: Option<&str>, wb: &Workbook, si: usize) -> String {
    let f = f.unwrap_or("").trim();
    if f.is_empty() {
        return format!("<c:{tag}><c:numLit><c:ptCount val=\"0\"/></c:numLit></c:{tag}>");
    }
    let mut s = format!("<c:{tag}><c:numRef><c:f>{}</c:f>", esc(&crate::fmla::text_to_file(f, &kition_sheet_formula::given::unknown)));
    if let Some(vals) = ref_values(wb, si, f) {
        let _ = write!(s, "<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>", vals.len());
        for (i, v) in vals.iter().enumerate() {
            if let Value::Number(n) = v {
                let _ = write!(s, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", num(*n));
            }
        }
        s.push_str("</c:numCache>");
    }
    let _ = write!(s, "</c:numRef></c:{tag}>");
    s
}

fn str_data(tag: &str, f: &str, wb: &Workbook, si: usize) -> String {
    let f = f.trim();
    let mut s = format!("<c:{tag}><c:strRef><c:f>{}</c:f>", esc(&crate::fmla::text_to_file(f, &kition_sheet_formula::given::unknown)));
    if let Some(vals) = ref_values(wb, si, f) {
        let _ = write!(s, "<c:strCache><c:ptCount val=\"{}\"/>", vals.len());
        for (i, v) in vals.iter().enumerate() {
            if !v.is_empty() {
                let _ = write!(s, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", esc(&v.display()));
            }
        }
        s.push_str("</c:strCache>");
    }
    let _ = write!(s, "</c:strRef></c:{tag}>");
    s
}

/// A paint's one colour as a colour element (`None`: not one colour, or automatic).
fn solid_xml(f: Option<&Fill>) -> Option<String> {
    match f {
        Some(Fill::Solid(c)) => color_xml(c),
        _ => None,
    }
}

fn trendline_xml(x: &mut String, t: &Trendline) {
    x.push_str("<c:trendline>");
    if let Some(n) = &t.name {
        let _ = write!(x, "<c:name>{}</c:name>", esc(n));
    }
    if !t.stroke.is_empty() {
        let _ = write!(x, "<c:spPr>{}</c:spPr>", crate::dml::line_xml(&t.stroke, None));
    }
    let _ = write!(x, "<c:trendlineType val=\"{}\"/>", chart_words::trendline_code(&t.kind).unwrap_or("linear"));
    if t.kind == "polynomial" {
        let _ = write!(x, "<c:order val=\"{}\"/>", t.order.unwrap_or(2).clamp(2, 6));
    }
    if t.kind == "movingAverage" {
        let _ = write!(x, "<c:period val=\"{}\"/>", t.period.unwrap_or(2).clamp(2, 255));
    } else {
        if let Some(f) = t.forward.filter(|v| v.is_finite() && *v > 0.0) {
            let _ = write!(x, "<c:forward val=\"{f}\"/>");
        }
        if let Some(b) = t.backward.filter(|v| v.is_finite() && *v > 0.0) {
            let _ = write!(x, "<c:backward val=\"{b}\"/>");
        }
    }
    if let Some(i) = t.intercept.filter(|v| v.is_finite()) {
        let _ = write!(x, "<c:intercept val=\"{i}\"/>");
    }
    x.push_str("<c:dispRSqr val=\"0\"/><c:dispEq val=\"0\"/></c:trendline>");
}

fn error_bars_xml(x: &mut String, e: &ErrorBars, dir: Option<&str>, wb: &Workbook, si: usize) {
    x.push_str("<c:errBars>");
    if let Some(d) = dir {
        let _ = write!(x, "<c:errDir val=\"{d}\"/>");
    }
    let bar_type = match e.bar_type {
        BarType::Both => "both",
        BarType::Plus => "plus",
        BarType::Minus => "minus",
    };
    let code = chart_words::error_bars_code(&e.kind).unwrap_or("fixedVal");
    let _ = write!(x, "<c:errBarType val=\"{bar_type}\"/><c:errValType val=\"{code}\"/><c:noEndCap val=\"{}\"/>", u8::from(e.no_end_cap));
    if code == "cust" {
        for (tag, d) in [("plus", &e.plus), ("minus", &e.minus)] {
            if let Some(d) = d {
                x.push_str(&number_xml(tag, d, wb, si));
            }
        }
    } else if code != "stdErr" {
        let v = kition_office_core::chart::error_amount_ooxml(&e.kind, e.value);
        let _ = write!(x, "<c:val val=\"{v}\"/>");
    }
    if !e.stroke.is_empty() {
        let _ = write!(x, "<c:spPr>{}</c:spPr>", crate::dml::line_xml(&e.stroke, None));
    }
    x.push_str("</c:errBars>");
}

fn series_xml(s: &stored::Series, idx: usize, g: G, ch: &Chart, wb: &Workbook, si: usize) -> String {
    let mut x = format!("<c:ser><c:idx val=\"{idx}\"/><c:order val=\"{idx}\"/>");
    match &s.name {
        SeriesName::Ref(r) => x.push_str(&str_data("tx", &r.formula, wb, si)),
        SeriesName::Text(t) if !t.is_empty() => {
            let _ = write!(x, "<c:tx><c:v>{}</c:v></c:tx>", esc(t));
        }
        SeriesName::Text(_) => {}
    }
    let color = solid_xml(s.fill.as_ref());
    let points = g == (G::Scatter { lines: false });
    let line_like = matches!(g, G::Line { .. } | G::Radar | G::Scatter { lines: true });
    let width = s.stroke.width.filter(|w| w.is_finite() && *w >= 0.0).map(|w| (w.min(1584.0) * 12_700.0).round() as i64);
    match (&color, line_like) {
        _ if points => x.push_str("<c:spPr><a:ln w=\"19050\"><a:noFill/></a:ln></c:spPr>"),
        (Some(c), true) => {
            let _ = write!(x, "<c:spPr><a:ln w=\"{}\" cap=\"rnd\"><a:solidFill>{c}</a:solidFill><a:round/></a:ln></c:spPr>", width.unwrap_or(28575));
        }
        (None, true) if width.is_some() => {
            let _ = write!(x, "<c:spPr><a:ln w=\"{}\" cap=\"rnd\"><a:round/></a:ln></c:spPr>", width.unwrap_or(28575));
        }
        (Some(c), false) => {
            let outline = width.map(|w| format!("<a:ln w=\"{w}\"/>")).unwrap_or_default();
            let _ = write!(x, "<c:spPr><a:solidFill>{c}</a:solidFill>{outline}</c:spPr>");
        }
        (None, false) if width.is_some() && g != G::Stock => {
            let _ = write!(x, "<c:spPr><a:ln w=\"{}\"/></c:spPr>", width.unwrap_or(0));
        }
        (None, _) if g == G::Stock => x.push_str("<c:spPr><a:ln w=\"19050\"><a:noFill/></a:ln></c:spPr>"),
        _ => {}
    }
    let marked = matches!(g, G::Line { .. } | G::Scatter { .. } | G::Radar);
    // The marker the series says; points alone hold their colour in theirs.
    let own = s.marker.as_deref().filter(|m| marked && MARKERS.contains(m));
    match (g, own.or((points && color.is_some()).then_some("circle"))) {
        (_, Some(m)) => {
            let _ = write!(x, "<c:marker><c:symbol val=\"{m}\"/>");
            if m != "none" {
                x.push_str("<c:size val=\"5\"/>");
            }
            if let Some(c) = color.as_ref().filter(|_| m != "none" || points) {
                let _ = write!(x, "<c:spPr><a:solidFill>{c}</a:solidFill></c:spPr>");
            }
            x.push_str("</c:marker>");
        }
        (G::Bar { .. } | G::Bubble, _) => x.push_str("<c:invertIfNegative val=\"0\"/>"),
        (G::Line { markers: false, .. } | G::Scatter { lines: true } | G::Stock, _) => x.push_str("<c:marker><c:symbol val=\"none\"/></c:marker>"),
        // Stated, so a series without markers beside it does not make it a line chart's.
        (G::Line { markers: true, .. }, _) => x.push_str("<c:marker><c:symbol val=\"auto\"/></c:marker>"),
        _ => {}
    }
    // Points with their own colour.
    for p in s.points.iter().take(10_000) {
        if let Some(c) = solid_xml(p.fill.as_ref()) {
            let _ = write!(x, "<c:dPt><c:idx val=\"{}\"/><c:bubble3D val=\"0\"/><c:spPr><a:solidFill>{c}</a:solidFill></c:spPr></c:dPt>", p.index);
        }
    }
    // Trendlines and error bars, where the chart type takes them.
    if matches!(g, G::Bar { .. } | G::Line { .. } | G::Area { .. } | G::Scatter { .. }) {
        let word = |v: &str| v.chars().all(|c| c.is_ascii_alphanumeric());
        for t in s.trendline.iter().chain(&s.more_trendlines).filter(|t| word(&t.kind)) {
            trendline_xml(&mut x, t);
        }
        let scatter = matches!(g, G::Scatter { .. });
        if let Some(e) = s.error_bars.as_ref().filter(|e| word(&e.kind)) {
            error_bars_xml(&mut x, e, scatter.then_some("y"), wb, si);
        }
        if let Some(e) = s.x_error_bars.as_ref().filter(|e| scatter && word(&e.kind)) {
            error_bars_xml(&mut x, e, Some("x"), wb, si);
        }
    }
    match g {
        G::Scatter { .. } | G::Bubble => {
            match (&s.x_values, &s.categories) {
                (Some(d), _) => x.push_str(&number_xml("xVal", d, wb, si)),
                (None, Some(r)) => x.push_str(&num_data("xVal", Some(&r.formula), wb, si)),
                (None, None) if !ch.categories.is_empty() => x.push_str(&text_literal("xVal", &ch.categories)),
                _ => {}
            }
            x.push_str(&number_xml("yVal", &s.values, wb, si));
            if g == G::Bubble {
                x.push_str(&number_xml("bubbleSize", s.sizes.as_ref().unwrap_or(&s.values), wb, si));
                x.push_str("<c:bubble3D val=\"0\"/>");
            } else {
                let _ = write!(x, "<c:smooth val=\"{}\"/>", s.smooth as u8);
            }
        }
        _ => {
            match &s.categories {
                Some(r) => x.push_str(&str_data("cat", &r.formula, wb, si)),
                None if !ch.categories.is_empty() => x.push_str(&text_literal("cat", &ch.categories)),
                None => {}
            }
            x.push_str(&number_xml("val", &s.values, wb, si));
            if matches!(g, G::Line { .. }) {
                let _ = write!(x, "<c:smooth val=\"{}\"/>", s.smooth as u8);
            }
        }
    }
    x.push_str("</c:ser>");
    x
}

fn dlbls(show: bool, position: Option<&str>, number_format: Option<&str>) -> String {
    let format = number_format.map(|code| format!("<c:numFmt formatCode=\"{}\" sourceLinked=\"0\"/>", esc_attr(code))).unwrap_or_default();
    let pos = position.map(|p| format!("<c:dLblPos val=\"{p}\"/>")).unwrap_or_default();
    format!(
        "<c:dLbls>{format}{pos}<c:showLegendKey val=\"0\"/><c:showVal val=\"{}\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/></c:dLbls>",
        show as u8
    )
}

/// The data label positions a chart group takes (a file naming another does not open in other spreadsheet apps).
fn positions_for(g: G) -> &'static [&'static str] {
    match g {
        G::Bar { grouping: "clustered", .. } => &["outEnd", "inEnd", "ctr", "inBase"],
        G::Bar { .. } => &["inEnd", "ctr", "inBase"],
        G::Line { .. } | G::Scatter { .. } => &["t", "b", "l", "r", "ctr"],
        G::Pie => &["bestFit", "outEnd", "inEnd", "ctr"],
        G::Bubble => &["t", "b", "l", "r", "ctr"],
        G::Doughnut | G::Area { .. } | G::Radar | G::Stock => &[],
    }
}

/// A fraction as the whole percentage the file writes.
fn pct(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

fn group_xml(group: &Group<'_>, ch: &Chart, wb: &Workbook, si: usize) -> String {
    let g = group.g();
    let axes = if group.secondary { (3, 4) } else { (1, 2) };
    let sers: String = group.series.iter().map(|(i, s, own)| series_xml(s, *i, *own, ch, wb, si)).collect();
    let position = ch.labels.position.map(LabelPos::ooxml);
    let dl = dlbls(ch.labels.value, position.filter(|p| ch.labels.value && positions_for(g).contains(p)), ch.labels.format.number_format.as_deref());
    let ax = format!("<c:axId val=\"{}\"/><c:axId val=\"{}\"/>", axes.0, axes.1);
    let first_slice = if (0.0..=360.0).contains(&ch.first_slice_angle) { ch.first_slice_angle.round() as i64 } else { 0 };
    match g {
        G::Bar { bar, grouping } => {
            // The chart's overlap is for one grouping; columns of another beside them have their own.
            let given = ch.overlap.filter(|v| v.is_finite() && overlap_grouping(ch) == Some(Grouping::from_ooxml(grouping)));
            let overlap = match given {
                Some(v) => format!("<c:overlap val=\"{}\"/>", pct(v).clamp(-100, 100)),
                None if grouping == "clustered" => String::new(),
                None => "<c:overlap val=\"100\"/>".into(),
            };
            let gap = ch.gap_width.filter(|v| v.is_finite()).map_or(150, |v| pct(v).clamp(0, 500));
            format!(
                "<c:barChart><c:barDir val=\"{}\"/><c:grouping val=\"{grouping}\"/><c:varyColors val=\"0\"/>{sers}{dl}<c:gapWidth val=\"{gap}\"/>{overlap}{ax}</c:barChart>",
                if bar { "bar" } else { "col" }
            )
        }
        G::Line { grouping, .. } => {
            format!("<c:lineChart><c:grouping val=\"{grouping}\"/><c:varyColors val=\"0\"/>{sers}{dl}<c:marker val=\"1\"/>{ax}</c:lineChart>")
        }
        G::Pie => format!("<c:pieChart><c:varyColors val=\"1\"/>{sers}{dl}<c:firstSliceAng val=\"{first_slice}\"/></c:pieChart>"),
        G::Doughnut => {
            let hole = ch.hole_size.filter(|v| v.is_finite()).map_or(50, |v| pct(v).clamp(10, 90));
            format!(
                "<c:doughnutChart><c:varyColors val=\"1\"/>{sers}{dl}<c:firstSliceAng val=\"{first_slice}\"/><c:holeSize val=\"{hole}\"/></c:doughnutChart>"
            )
        }
        G::Area { grouping } => format!("<c:areaChart><c:grouping val=\"{grouping}\"/><c:varyColors val=\"0\"/>{sers}{dl}{ax}</c:areaChart>"),
        G::Scatter { .. } => format!("<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>{sers}{dl}{ax}</c:scatterChart>"),
        G::Bubble => {
            format!("<c:bubbleChart><c:varyColors val=\"0\"/>{sers}{dl}<c:bubbleScale val=\"100\"/><c:showNegBubbles val=\"0\"/>{ax}</c:bubbleChart>")
        }
        G::Radar => format!("<c:radarChart><c:radarStyle val=\"marker\"/><c:varyColors val=\"0\"/>{sers}{dl}{ax}</c:radarChart>"),
        G::Stock => format!("<c:stockChart>{sers}{dl}<c:hiLowLines/>{ax}</c:stockChart>"),
    }
}

fn title_xml(t: &str) -> String {
    let mut s = String::from("<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/>");
    for line in t.split('\n') {
        let _ = write!(s, "<a:p><a:pPr><a:defRPr/></a:pPr><a:r><a:t>{}</a:t></a:r></a:p>", esc(line));
    }
    s.push_str("</c:rich></c:tx><c:overlay val=\"0\"/></c:title>");
    s
}

struct Ax<'a> {
    cat: bool,
    id: u32,
    cross: u32,
    pos: &'a str,
    delete: bool,
    crosses_max: bool,
    /// Its scale, labels, title and gridlines as set (bounds and major unit only on a value axis).
    axis: Option<&'a stored::Axis>,
}

fn axis_xml(a: &Ax<'_>) -> String {
    let spec = a.axis.cloned().unwrap_or_default();
    let finite = |v: Option<f64>| v.filter(|v| v.is_finite());
    let mut bounds = String::new();
    if !a.cat {
        if let Some(v) = finite(spec.max) {
            let _ = write!(bounds, "<c:max val=\"{v}\"/>");
        }
        if let Some(v) = finite(spec.min) {
            let _ = write!(bounds, "<c:min val=\"{v}\"/>");
        }
    }
    let mut s = format!(
        "<c:{0}><c:axId val=\"{1}\"/><c:scaling><c:orientation val=\"minMax\"/>{bounds}</c:scaling><c:delete val=\"{2}\"/><c:axPos val=\"{3}\"/>",
        if a.cat { "catAx" } else { "valAx" },
        a.id,
        (a.delete || spec.hidden) as u8,
        a.pos
    );
    if spec.major_gridlines.is_some() {
        s.push_str("<c:majorGridlines/>");
    }
    if let Some(t) = &spec.title {
        s.push_str(&title_xml(t));
    }
    match spec.number_format.as_deref() {
        Some(code) => {
            let _ = write!(s, "<c:numFmt formatCode=\"{}\" sourceLinked=\"0\"/>", esc_attr(code));
        }
        None => s.push_str("<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>"),
    }
    let _ = write!(
        s,
        "<c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"{}\"/><c:crosses val=\"{}\"/>",
        a.cross,
        if a.crosses_max { "max" } else { "autoZero" }
    );
    if a.cat {
        s.push_str("<c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>");
    } else {
        s.push_str("<c:crossBetween val=\"between\"/>");
        if let Some(v) = finite(spec.major).filter(|v| *v > 0.0) {
            let _ = write!(s, "<c:majorUnit val=\"{v}\"/>");
        }
        s.push_str("</c:valAx>");
    }
    s
}

/// Chart part XML for a sheet chart on sheet `si`.
pub fn write_chart(wb: &Workbook, si: usize, ch: &Chart) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:roundedCorners val=\"0\"/>",
    );
    if let Some(style) = ch.style.filter(|v| (1..=48).contains(v)) {
        let _ = write!(s, "<c:style val=\"{style}\"/>");
    }
    s.push_str("<c:chart>");
    match &ch.title {
        Some(t) if !t.is_empty() => {
            s.push_str(&title_xml(t));
            s.push_str("<c:autoTitleDeleted val=\"0\"/>");
        }
        Some(_) => s.push_str("<c:autoTitleDeleted val=\"1\"/>"),
        // None of its own: a chart of one series shows that series' name.
        None => s.push_str("<c:autoTitleDeleted val=\"0\"/>"),
    }
    s.push_str("<c:plotArea><c:layout/>");
    let groups = chart_groups(ch);
    for group in &groups {
        s.push_str(&group_xml(group, ch, wb, si));
    }
    let plain_lines = plain_lines_note(&groups, Plot::of(ch) == Plot::Combo);
    // The type the series without one of their own follow, where the first series has another.
    let first = groups.first().and_then(|group| group.series.first()).map(|(_, s, _)| Plot::of_series(ch, s).kind());
    let followed = ch.series.iter().find(|s| follows_chart(ch, s)).map(|s| Plot::of_series(ch, s).kind());
    let chart_kind = followed.filter(|kind| first.as_ref() != Some(kind));
    // Each pair of axes its groups are drawn on (a pie or doughnut has none): bars lie across, and
    // points alone have an X axis of values.
    for secondary in [false, true] {
        let on: Vec<Plot> = groups.iter().map(|g| (g.secondary, g.plot)).filter(|(s, p)| *s == secondary && !p.is_pie()).map(|(_, p)| p).collect();
        if on.is_empty() {
            continue;
        }
        let categories = !on.iter().all(|p| p.is_xy());
        let bars = on.iter().any(|p| p.is_bar());
        let (x_pos, y_pos) = match (bars, secondary) {
            (false, false) => ("b", "l"),
            (false, true) => ("b", "r"),
            (true, false) => ("l", "b"),
            (true, true) => ("l", "t"),
        };
        let (x, y) = if secondary { (3, 4) } else { (1, 2) };
        let (x_axis, y_axis) = if secondary { (None, ch.secondary_axis()) } else { (ch.category_axis(), ch.value_axis()) };
        s.push_str(&axis_xml(&Ax { cat: categories, id: x, cross: y, pos: x_pos, delete: secondary, crosses_max: false, axis: x_axis }));
        s.push_str(&axis_xml(&Ax { cat: false, id: y, cross: x, pos: y_pos, delete: false, crosses_max: secondary, axis: y_axis }));
    }
    s.push_str("</c:plotArea>");
    if let Some(p) = ch.legend {
        let _ = write!(s, "<c:legend><c:legendPos val=\"{}\"/><c:overlay val=\"0\"/></c:legend>", p.ooxml());
    }
    s.push_str("<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart>");
    // The chart's text: its size, colour, font and weight.
    if ch.text.props != stored::RunProps::default() {
        let _ = write!(
            s,
            "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr>{}</a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>",
            crate::dml::rpr_xml("a:defRPr", &ch.text.props)
        );
    }
    if ch.source.is_some() || plain_lines.is_some() || chart_kind.is_some() {
        s.push_str("<c:extLst>");
        if let Some(source) = &ch.source {
            let _ = write!(
                s,
                "<c:ext uri=\"https://kition.ai/sheet/chart-source\"><k:source xmlns:k=\"https://kition.ai/sheet\" range=\"{}\" byRows=\"{}\"/></c:ext>",
                esc_attr(&source.formula),
                u8::from(ch.by_rows)
            );
        }
        if let Some(note) = &plain_lines {
            s.push_str(note);
        }
        if let Some((kind, grouping)) = chart_kind
            && let Ok(serde_json::Value::String(kind)) = serde_json::to_value(kind)
        {
            let _ = write!(
                s,
                "<c:ext uri=\"{CHART_KIND_URI}\"><k:chartKind xmlns:k=\"https://kition.ai/sheet\" val=\"{kind}\" grouping=\"{}\"/></c:ext>",
                grouping.name()
            );
        }
        s.push_str("</c:extLst>");
    }
    s.push_str("</c:chartSpace>");
    s
}
