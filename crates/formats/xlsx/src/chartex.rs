//! The chartex chart types (histogram, box & whisker, waterfall, funnel, treemap, sunburst),
//! which files keep as `cx:chartSpace` "chartex" parts (`xl/charts/chartExN.xml`) rather than
//! DrawingML chart parts.

use std::fmt::Write as _;

use kition_office_core::chart::LegendPos;
use kition_sheet_core::RangeRef;
use kition_sheet_formula::{Expr, SheetSel};
use kition_sheet_model::stored::{self, CellRef, Fill, NumberData, SeriesName};
use kition_sheet_model::{Anchor, Chart, Plot, Workbook};

use crate::dml::{color_xml, read_color};
use crate::xml::{El, esc, esc_attr};

pub const CT_CHARTEX: &str = "application/vnd.ms-office.chartex+xml";
pub const REL_CHARTEX: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";
pub const CT_STYLE: &str = "application/vnd.ms-office.chartstyle+xml";
pub const CT_COLORS: &str = "application/vnd.ms-office.chartcolorstyle+xml";
pub const REL_STYLE: &str = "http://schemas.microsoft.com/office/2011/relationships/chartStyle";
pub const REL_COLORS: &str = "http://schemas.microsoft.com/office/2011/relationships/chartColorStyle";

/// Kinds written as chartex parts.
pub fn is_chartex(k: Plot) -> bool {
    matches!(k, Plot::Histogram | Plot::BoxWhisker | Plot::Waterfall | Plot::Funnel | Plot::Treemap | Plot::Sunburst)
}

/// The `mc:Choice` requirement for a kind's drawing frame: (prefix, namespace). Funnel charts
/// came in a later revision of the format.
pub fn requires(k: Plot) -> (&'static str, &'static str) {
    match k {
        Plot::Funnel => ("cx2", "http://schemas.microsoft.com/office/drawing/2015/10/21/chartex"),
        _ => ("cx1", "http://schemas.microsoft.com/office/drawing/2015/9/8/chartex"),
    }
}

// ---------------------------------------------------------------- reading

fn kind_of(layout: &str) -> Option<Plot> {
    Some(match layout {
        "clusteredColumn" | "paretoLine" => Plot::Histogram,
        "boxWhisker" => Plot::BoxWhisker,
        "waterfall" => Plot::Waterfall,
        "funnel" => Plot::Funnel,
        "treemap" => Plot::Treemap,
        "sunburst" => Plot::Sunburst,
        _ => return None,
    })
}

fn formula(dim: &El) -> Option<String> {
    let f = dim.child("f")?;
    let t = f.text.trim();
    Some(crate::fmla::from_file(t.strip_prefix('=').unwrap_or(t)))
}

/// A series' name: a reference, or its text.
fn name(tx: &El) -> Option<SeriesName> {
    if let Some(f) = tx.path(&["txData", "f"]) {
        let t = f.text.trim();
        return Some(SeriesName::Ref(CellRef::new(t.strip_prefix('=').unwrap_or(t))));
    }
    text(tx).map(SeriesName::Text)
}

fn text(tx: &El) -> Option<String> {
    if let Some(d) = tx.child("txData") {
        if let Some(f) = d.child("f") {
            let t = f.text.trim();
            return Some(t.strip_prefix('=').unwrap_or(t).to_string());
        }
        return d.child("v").map(|v| v.text.clone());
    }
    let rich = tx.child("rich")?;
    let paras: Vec<String> = rich.kids("p").map(|p| p.kids("r").filter_map(|r| r.child("t")).map(|t| t.text.as_str()).collect()).collect();
    let s = paras.join("\n");
    if s.is_empty() { None } else { Some(s) }
}

pub fn read_chartex(root: &El) -> Option<Chart> {
    let chart = root.child("chart")?;
    let plot = chart.child("plotArea")?;
    let region = plot.child("plotAreaRegion")?;
    // Data by id: (categories, values).
    let data: Vec<(String, Option<String>, Option<String>)> = root
        .child("chartData")
        .map(|cd| {
            cd.kids("data")
                .map(|d| {
                    let id = d.attr("id").unwrap_or("").to_string();
                    let cat = d.kids("strDim").chain(d.kids("numDim")).find(|x| matches!(x.attr("type"), Some("cat" | "x"))).and_then(formula);
                    let val = d.kids("numDim").find(|x| matches!(x.attr("type"), Some("val" | "size" | "y"))).and_then(formula);
                    (id, cat, val)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut kind = None;
    let mut series = vec![];
    let mut data_labels = false;
    for s in region.kids("series") {
        let layout = s.attr("layoutId").unwrap_or("");
        // A Pareto line belongs to its histogram.
        if layout == "paretoLine" {
            continue;
        }
        let k = kind_of(layout)?;
        kind.get_or_insert(k);
        let id = s.child_val("dataId").unwrap_or("");
        let (cat, val) = data.iter().find(|(i, _, _)| i == id).map(|(_, c, v)| (c.clone(), v.clone())).unwrap_or_default();
        data_labels |= s.path(&["dataLabels", "visibility"]).is_some_and(|v| v.flag("value", false));
        // A waterfall's points set as totals, which its (first) series holds.
        let totals = if k == Plot::Waterfall && series.is_empty() {
            s.path(&["layoutPr", "subtotals"])
                .map(|t| t.kids("idx").filter_map(|i| i.attr("val")).filter_map(|v| v.parse::<usize>().ok()).take(10_000).collect())
                .unwrap_or_default()
        } else {
            vec![]
        };
        let accent = stored::Color::theme(kition_sheet_model::style::THEME_SLOTS[4 + series.len() % 6]);
        series.push(stored::Series {
            name: s.child("tx").and_then(name).unwrap_or_default(),
            categories: cat.map(|c| CellRef::new(&c)),
            values: val.map(|v| NumberData::Ref(CellRef::new(&v))).unwrap_or_default(),
            // The default colour (the series' theme accent, which the writer spells out) isn't kept.
            fill: s.path(&["spPr", "solidFill"]).and_then(read_color).filter(|c| *c != accent).map(Fill::Solid),
            totals,
            ..stored::Series::default()
        });
    }
    // The category axis (the file's 0) and the value axis (its 1), stored as the main axes 1 and 2.
    let axis = |file_id: &str, id: u32, kind: stored::AxisKind, position: stored::AxisPos| {
        plot.kids("axis").find(|a| a.attr("id") == Some(file_id)).map(|a| stored::Axis {
            id,
            kind,
            position,
            cross_axis: 3 - id,
            title: a.path(&["title", "tx"]).and_then(text),
            major_gridlines: a.child("majorGridlines").map(|_| stored::Line::default()),
            ..stored::Axis::default()
        })
    };
    let axes = [axis("0", 1, stored::AxisKind::Category, stored::AxisPos::Bottom), axis("1", 2, stored::AxisKind::Value, stored::AxisPos::Left)];
    let mut out = stored::Chart {
        title: chart.path(&["title", "tx"]).and_then(text),
        series,
        legend: chart.child("legend").map(|l| LegendPos::from_ooxml(l.attr("pos").unwrap_or("r"))),
        labels: stored::DataLabels { value: data_labels, ..Default::default() },
        axes: axes.into_iter().flatten().collect(),
        ..stored::Chart::default()
    };
    kind?.set(&mut out);
    Some(Chart { id: 0, anchor: Anchor::default(), chart: out })
}

// ---------------------------------------------------------------- writing

/// Prefix of the hidden defined names chartex formulas go through: a chartex part refers to
/// its data by names (`_xlchart.v1.0`), which the workbook defines, not by references.
pub const NAME_PREFIX: &str = "_xlchart.v1.";

/// `<cx:f>` for a reference: a new hidden workbook name for it (collected in `names`, written
/// with the workbook's defined names). A reference along a row says so; otherwise each column
/// is one level.
fn f_xml(wb: &Workbook, si: usize, f: &str, names: &mut Vec<String>) -> String {
    let row = ref_range(wb, si, f).is_some_and(|(_, r)| r.height() == 1 && r.width() > 1);
    names.push(f.to_string());
    format!("<cx:f{}>{NAME_PREFIX}{}</cx:f>", if row { " dir=\"row\"" } else { "" }, names.len() - 1)
}

/// A reference's sheet and range (for the row/column direction).
fn ref_range(wb: &Workbook, si: usize, f: &str) -> Option<(usize, RangeRef)> {
    let Ok(Expr::Ref(r)) = kition_sheet_formula::parse(f) else { return None };
    let sheet = match &r.sheet {
        SheetSel::Current => si,
        SheetSel::Named(n) => wb.sheet_index(n)?,
        SheetSel::Span(..) => return None,
    };
    Some((sheet, r.range()))
}

fn tx_xml(name: &SeriesName, wb: &Workbook, si: usize, names: &mut Vec<String>) -> String {
    match name {
        SeriesName::Ref(r) => {
            let t = &r.formula;
            let v = crate::chart::ref_values(wb, si, t).and_then(|v| v.into_iter().next()).map(|v| v.display()).unwrap_or_default();
            format!("<cx:tx><cx:txData>{}<cx:v>{}</cx:v></cx:txData></cx:tx>", f_xml(wb, si, t, names), esc(&v))
        }
        SeriesName::Text(t) => format!("<cx:tx><cx:txData><cx:v>{}</cx:v></cx:txData></cx:tx>", esc(t)),
    }
}

/// A series' values' reference (inline values have none).
fn values_ref(s: &stored::Series) -> &str {
    match &s.values {
        NumberData::Ref(r) => &r.formula,
        NumberData::Values(_) => "",
    }
}

/// The chart style part a chartex part comes with: every element at its plain default.
pub fn style_xml() -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cs:chartStyle xmlns:cs=\"http://schemas.microsoft.com/office/drawing/2012/chartStyle\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" id=\"201\">",
    );
    for e in [
        "axisTitle",
        "categoryAxis",
        "chartArea",
        "dataLabel",
        "dataLabelCallout",
        "dataPoint",
        "dataPoint3D",
        "dataPointLine",
        "dataPointMarker",
        "dataPointMarkerLayout",
        "dataPointWireframe",
        "dataTable",
        "downBar",
        "dropLine",
        "errorBar",
        "floor",
        "gridlineMajor",
        "gridlineMinor",
        "hiLoLine",
        "leaderLine",
        "legend",
        "plotArea",
        "plotArea3D",
        "seriesAxis",
        "seriesLine",
        "title",
        "trendline",
        "trendlineLabel",
        "upBar",
        "valueAxis",
        "wall",
    ] {
        if e == "dataPointMarkerLayout" {
            s.push_str("<cs:dataPointMarkerLayout symbol=\"circle\" size=\"5\"/>");
        } else {
            let _ = write!(
                s,
                "<cs:{e}><cs:lnRef idx=\"0\"/><cs:fillRef idx=\"0\"/><cs:effectRef idx=\"0\"/><cs:fontRef idx=\"minor\"><a:schemeClr val=\"tx1\"/></cs:fontRef></cs:{e}>"
            );
        }
    }
    s.push_str("</cs:chartStyle>");
    s
}

/// The colour style part a chartex part comes with: the theme accents in turn.
pub fn colors_xml() -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cs:colorStyle xmlns:cs=\"http://schemas.microsoft.com/office/drawing/2012/chartStyle\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" meth=\"cycle\" id=\"10\">",
    );
    for i in 1..=6 {
        let _ = write!(s, "<a:schemeClr val=\"accent{i}\"/>");
    }
    s.push_str("<cs:variation/></cs:colorStyle>");
    s
}

/// A solid fill (and outline, for line-drawn parts like whiskers) as `cx:spPr`.
fn fill_xml(color: &str, line: bool) -> String {
    let ln = if line { format!("<a:ln w=\"9525\"><a:solidFill>{color}</a:solidFill></a:ln>") } else { String::new() };
    format!("<cx:spPr><a:solidFill>{color}</a:solidFill>{ln}</cx:spPr>")
}

/// Light grey for gridlines and the chart border: the text colour at a quarter strength.
const GREY: &str = "<a:schemeClr val=\"tx1\"><a:lumMod val=\"25000\"/><a:lumOff val=\"75000\"/></a:schemeClr>";

fn accent(i: usize) -> String {
    format!("<a:schemeClr val=\"accent{}\"/>", i % 6 + 1)
}

/// Chartex part XML for a model chart on sheet `si`. The references it uses are appended to
/// `names` (see [`NAME_PREFIX`]).
pub fn write_chartex(wb: &Workbook, si: usize, ch: &Chart, names: &mut Vec<String>) -> String {
    let plot = Plot::of(ch);
    let hierarchy = matches!(plot, Plot::Treemap | Plot::Sunburst);
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cx:chartSpace xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:cx=\"http://schemas.microsoft.com/office/drawing/2014/chartex\"><cx:chartData>",
    );
    for (i, ser) in ch.series.iter().enumerate() {
        let _ = write!(s, "<cx:data id=\"{i}\">");
        if let Some(c) = ser.categories.as_ref().filter(|_| plot != Plot::Histogram) {
            let _ = write!(s, "<cx:strDim type=\"cat\">{}</cx:strDim>", f_xml(wb, si, &c.formula, names));
        }
        let _ = write!(s, "<cx:numDim type=\"{}\">{}</cx:numDim>", if hierarchy { "size" } else { "val" }, f_xml(wb, si, values_ref(ser), names));
        s.push_str("</cx:data>");
    }
    s.push_str("</cx:chartData><cx:chart>");
    if let Some(t) = ch.title.as_deref().filter(|t| !t.is_empty()) {
        let _ = write!(s, "<cx:title pos=\"t\" align=\"ctr\" overlay=\"0\"><cx:tx><cx:txData><cx:v>{}</cx:v></cx:txData></cx:tx></cx:title>", esc(t));
    }
    s.push_str("<cx:plotArea><cx:plotAreaRegion>");
    let layout = match plot {
        Plot::BoxWhisker => "boxWhisker",
        Plot::Waterfall => "waterfall",
        Plot::Funnel => "funnel",
        Plot::Treemap => "treemap",
        Plot::Sunburst => "sunburst",
        _ => "clusteredColumn",
    };
    for (i, ser) in ch.series.iter().enumerate() {
        let _ = write!(s, "<cx:series layoutId=\"{layout}\" uniqueId=\"{{00000000-0000-0000-0000-{:08X}{i:04X}}}\">", ch.id);
        if !matches!(&ser.name, SeriesName::Text(t) if t.is_empty()) {
            s.push_str(&tx_xml(&ser.name, wb, si, names));
        }
        // Fills are written out: they don't come from the style part. Waterfall decreases and
        // treemap/sunburst boxes get their own colours.
        let own = match &ser.fill {
            Some(Fill::Solid(c)) => color_xml(c),
            _ => None,
        };
        let color = own.clone().unwrap_or_else(|| accent(i));
        s.push_str(&fill_xml(&color, plot == Plot::BoxWhisker));
        let points = || crate::chart::ref_values(wb, si, values_ref(ser)).unwrap_or_default().into_iter().take(10_000).enumerate();
        match plot {
            Plot::Waterfall => {
                for (j, v) in points() {
                    if v.as_f64().is_some_and(|n| n < 0.0) {
                        let _ = write!(s, "<cx:dataPt idx=\"{j}\">{}</cx:dataPt>", fill_xml(&accent(i + 1), false));
                    }
                }
            }
            Plot::Treemap | Plot::Sunburst if own.is_none() => {
                for (j, _) in points() {
                    let _ = write!(s, "<cx:dataPt idx=\"{j}\">{}</cx:dataPt>", fill_xml(&accent(j), false));
                }
            }
            _ => {}
        }
        if ch.labels.value {
            s.push_str("<cx:dataLabels><cx:visibility seriesName=\"0\" categoryName=\"0\" value=\"1\"/></cx:dataLabels>");
        }
        let _ = write!(s, "<cx:dataId val=\"{i}\"/>");
        match plot {
            Plot::Histogram => s.push_str("<cx:layoutPr><cx:binning intervalClosed=\"r\"/></cx:layoutPr>"),
            Plot::BoxWhisker => s.push_str(
                "<cx:layoutPr><cx:visibility meanLine=\"0\" meanMarker=\"1\" nonoutliers=\"0\" outliers=\"1\"/><cx:statistics quartileMethod=\"exclusive\"/></cx:layoutPr>",
            ),
            Plot::Treemap => s.push_str("<cx:layoutPr><cx:parentLabelLayout val=\"overlapping\"/></cx:layoutPr>"),
            Plot::Waterfall if i == 0 && !ser.totals.is_empty() => {
                s.push_str("<cx:layoutPr><cx:subtotals>");
                for t in ser.totals.iter().take(10_000) {
                    let _ = write!(s, "<cx:idx val=\"{t}\"/>");
                }
                s.push_str("</cx:subtotals></cx:layoutPr>");
            }
            _ => {}
        }
        s.push_str("</cx:series>");
    }
    s.push_str("</cx:plotAreaRegion>");
    let gap = match plot {
        Plot::Histogram => Some("0"),
        Plot::BoxWhisker => Some("1"),
        Plot::Waterfall => Some("0.5"),
        Plot::Funnel => Some("0.06"),
        _ => None,
    };
    let title = |t: Option<&str>| {
        t.filter(|t| !t.is_empty())
            .map(|t| format!("<cx:title><cx:tx><cx:txData><cx:v>{}</cx:v></cx:txData></cx:tx></cx:title>", esc(t)))
            .unwrap_or_default()
    };
    if let Some(gap) = gap {
        let _ = write!(
            s,
            "<cx:axis id=\"0\"><cx:catScaling gapWidth=\"{}\"/>{}<cx:tickLabels/></cx:axis>",
            esc_attr(gap),
            title(ch.category_axis().and_then(|a| a.title.as_deref()))
        );
        if plot != Plot::Funnel {
            let _ = write!(
                s,
                "<cx:axis id=\"1\"><cx:valScaling/>{}{}<cx:tickLabels/></cx:axis>",
                title(ch.value_axis().and_then(|a| a.title.as_deref())),
                if ch.value_axis().is_some_and(|a| a.major_gridlines.is_some()) {
                    format!("<cx:majorGridlines><cx:spPr><a:ln w=\"9525\"><a:solidFill>{GREY}</a:solidFill></a:ln></cx:spPr></cx:majorGridlines>")
                } else {
                    String::new()
                }
            );
        }
    }
    s.push_str("</cx:plotArea>");
    // A chartex legend sits on a side (`ST_SidePos`): one at the top right is on the right.
    if let Some(p) = ch.legend.map(|p| if p == LegendPos::TopRight { "r" } else { p.ooxml() }) {
        let _ = write!(s, "<cx:legend pos=\"{p}\" align=\"ctr\" overlay=\"0\"/>");
    }
    // A white chart area with a light border, like other charts.
    let _ = write!(
        s,
        "</cx:chart><cx:spPr><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:ln w=\"9525\"><a:solidFill>{GREY}</a:solidFill></a:ln></cx:spPr></cx:chartSpace>"
    );
    s
}
