//! Sheet charts and the shared chart description (`KitDrawing 1.1`, `kition_office_core::chart`).
//!
//! A sheet's chart shows its cells: it is described with the values its series' ranges hold now,
//! and a change of its type, titles, legend, labels, gridlines or series colours is written back to
//! it. Its categories and values are the cells', so a change to them is refused (DR16): the cells
//! are edited, or the chart given other ranges (Select Data).

use kition_office_core::Xfrm;
use kition_office_core::chart::{ChartKind as Kind, ChartSpec, Grouping};
use kition_office_core::model::{self as dm, DrawingObject};
use kition_office_core::ops::DrawingError;
use kition_sheet_chart::WorkbookCells;
use kition_sheet_core::CellRef;
use kition_sheet_model::{Anchor, Chart, MainAxes, Plot, Sheet, Workbook};
use kition_sheet_model::{chart_words, stored};
use serde_json::json;

/// The plot of a shared type and grouping the description edits (not one named by its element).
pub(crate) fn type_of(k: &Kind, grouping: Grouping) -> Option<Plot> {
    (!matches!(k, Kind::Other(_))).then(|| Plot::of_kind(k, grouping, None))
}

/// `chart.insert`'s `type` and `subtype` for a shared type and grouping: the editor's subtype
/// `stacked` is the grouping `stacked`, `stacked100` is `percentStacked`. A grouping the type does
/// not stack by (a percent-stacked line or area) has none.
pub fn insert_type(k: &Kind, grouping: Grouping) -> Option<(&'static str, &'static str)> {
    Some(match (k, grouping) {
        (Kind::Column, Grouping::Clustered) => ("column", "clustered"),
        (Kind::Column, Grouping::Stacked) => ("column", "stacked"),
        (Kind::Column, Grouping::PercentStacked) => ("column", "stacked100"),
        (Kind::Bar, Grouping::Clustered) => ("bar", "clustered"),
        (Kind::Bar, Grouping::Stacked) => ("bar", "stacked"),
        (Kind::Bar, Grouping::PercentStacked) => ("bar", "stacked100"),
        (Kind::Line, Grouping::Clustered) => ("line", ""),
        (Kind::LineMarkers, Grouping::Clustered) => ("line", "markers"),
        (Kind::Line, Grouping::Stacked) => ("line", "stacked"),
        (Kind::Area, Grouping::Clustered) => ("area", ""),
        (Kind::Area, Grouping::Stacked) => ("area", "stacked"),
        (Kind::Pie, _) => ("pie", ""),
        (Kind::Doughnut, _) => ("doughnut", ""),
        (Kind::Scatter, _) => ("scatter", ""),
        (Kind::Radar, _) => ("radar", ""),
        _ => return None,
    })
}

fn number_text(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { v.to_string() }
}

/// Chart `c` of sheet `si`, described with what its references hold now (`stored::Chart::resolved`
/// over the workbook's cells, then the shared description), with its series named and its
/// categories as it is drawn: a series without a name is "Series n", a chart without categories
/// numbers its points, and a scatter chart's categories are its first series' X values.
pub fn spec_of(wb: &Workbook, si: usize, c: &Chart) -> ChartSpec {
    let mut r = c.chart.resolved(&mut WorkbookCells { wb, sheet: si });
    let data = kition_sheet_chart::resolve(wb, si, c);
    let mut categories = data.categories.clone();
    if Plot::of_kind(&c.kind, c.grouping, None) == Plot::Scatter
        && let Some(x) = data.series.first().and_then(|s| s.x.as_ref())
    {
        categories = x.iter().map(|v| v.map(number_text).unwrap_or_default()).collect();
    }
    let n = categories.len().max(data.series.iter().map(|s| s.values.len()).max().unwrap_or(0));
    categories.extend((categories.len()..n).map(|i| (i + 1).to_string()));
    r.categories = categories;
    for (s, d) in r.series.iter_mut().zip(&data.series) {
        s.name = stored::SeriesName::Text(d.name.clone());
        if let stored::NumberData::Values(v) = &mut s.values {
            v.clone_from(&d.values);
            v.resize(n, None);
        }
    }
    let mut spec = ChartSpec::try_from(&r).unwrap_or_default();
    // Error bars with amounts per point are not described (as the shared description leaves out).
    for (s, stored) in spec.series.iter_mut().zip(&r.series) {
        if stored.error_bars.as_ref().is_some_and(|e| e.kind == chart_words::CUSTOM_ERROR_BARS) {
            s.error_bars = None;
        }
    }
    // A series is described with a type of its own only where it differs from the chart's.
    for s in &mut spec.series {
        if s.kind.as_ref() == Some(&spec.kind) {
            s.kind = None;
        }
    }
    spec
}

/// Where a type's data labels may sit (and the positions a file can store for it).
fn label_positions(kind: &Kind, grouping: Grouping) -> &'static [&'static str] {
    match (kind, grouping) {
        (Kind::Pie, _) => &["bestFit", "center", "insideEnd", "outsideEnd"],
        (Kind::Column | Kind::Bar, Grouping::Clustered) => &["center", "insideBase", "insideEnd", "outsideEnd"],
        (Kind::Column | Kind::Bar, _) => &["center", "insideBase", "insideEnd"],
        (Kind::Line | Kind::LineMarkers | Kind::Scatter, _) => &["center", "left", "right", "top", "bottom"],
        _ => &[],
    }
}

/// Chart `c` of sheet `si`, described: its frame in sheet points from its cell anchor.
pub fn to_drawing(wb: &Workbook, si: usize, sheet: &Sheet, c: &Chart) -> DrawingObject {
    let a = &c.anchor;
    let frame = Xfrm::new(
        sheet.col_left(a.cell.col) + f64::from(a.dx),
        sheet.row_top(a.cell.row) + f64::from(a.dy),
        f64::from(a.width.max(0.0)),
        f64::from(a.height.max(0.0)),
    );
    let mut placement = dm::Placement { kind: dm::PlacementKind::Cell, ..Default::default() };
    placement.extra.insert("mode".into(), json!(super::drawing::mode_name(a.mode)));
    placement.extra.insert("cell".into(), json!(a.cell.to_string()));
    DrawingObject { id: c.id.to_string(), kind: dm::ObjectKind::Chart, frame, placement, chart: Some(spec_of(wb, si, c)), ..Default::default() }
}

/// Writes what differs between `before` and `after` into chart `c`.
pub fn write_back(sheet: &Sheet, c: &mut Chart, before: &DrawingObject, after: &DrawingObject) -> Result<(), DrawingError> {
    if (after.frame.rotation, after.frame.flip_h, after.frame.flip_v) != (before.frame.rotation, before.frame.flip_h, before.frame.flip_v) {
        return Err(DrawingError::unsupported("frame.rotation", "a chart does not turn"));
    }
    for (property, changed) in [
        ("fill", after.fill != before.fill),
        ("stroke", after.stroke != before.stroke),
        ("geometry", after.geometry != before.geometry),
        ("text", after.text != before.text),
    ] {
        if changed {
            return Err(DrawingError::unsupported(property, "a chart's look is changed with drawing.chart"));
        }
    }
    if after.frame != before.frame {
        let f = &after.frame;
        kition_office_core::ops::check_frame(f)?;
        let (x, y) = (f.x.max(0.0), f.y.max(0.0));
        let cell = CellRef::new(sheet.row_at(y), sheet.col_at(x));
        c.anchor = Anchor {
            cell,
            dx: (x - sheet.col_left(cell.col)) as f32,
            dy: (y - sheet.row_top(cell.row)) as f32,
            width: (f.width as f32).clamp(20.0, 10_000.0),
            height: (f.height as f32).clamp(20.0, 10_000.0),
            ..c.anchor
        };
    }
    if after.placement != before.placement
        && let Some(mode) = after.placement.extra.get("mode").and_then(serde_json::Value::as_str)
    {
        c.anchor.mode = super::drawing::anchor_mode(mode).ok_or_else(|| DrawingError::invalid("mode is moveAndSize, moveOnly or absolute"))?;
    }
    let (Some(was), Some(now)) = (&before.chart, &after.chart) else { return Ok(()) };
    if now == was {
        return Ok(());
    }
    if now.categories != was.categories {
        return Err(DrawingError::unsupported("chart.categories", "a chart shows the sheet's cells: edit the cells, or give it other ranges"));
    }
    if now.series.len() != was.series.len() || now.series.iter().zip(&was.series).any(|(a, b)| a.name != b.name || a.values != b.values) {
        return Err(DrawingError::unsupported("chart.series", "a chart shows the sheet's cells: edit the cells, or give it other ranges"));
    }
    let retyped = now.kind != was.kind || now.grouping != was.grouping;
    if retyped {
        if matches!(was.kind, Kind::Other(_)) {
            return Err(DrawingError::unsupported("chart.kind", "this chart keeps its type"));
        }
        if now.grouping != Grouping::Clustered && insert_type(&now.kind, now.grouping).is_none() {
            return Err(DrawingError::unsupported("chart.grouping", format!("a {} chart is not {}", kind_name(&now.kind), now.grouping.name())));
        }
        let k = type_of(&now.kind, now.grouping).ok_or_else(|| DrawingError::unsupported("chart.kind", "this type is not one a chart changes to"))?;
        if now.kind.is_pie() && c.series.len() > 1 {
            return Err(DrawingError::invalid("a pie or doughnut chart shows one series: give it one range"));
        }
        k.set(c);
        // As Insert › Chart sets them up for the type: a pie has no axes.
        if now.kind.is_pie() {
            c.axes.clear();
        }
    }
    // Axes: a category axis has no bounds (a scatter chart's X axis has).
    if (now.x_axis != was.x_axis || now.y_axis != was.y_axis) && !now.kind.is_pie() {
        c.make_main_axes();
    }
    if now.x_axis != was.x_axis {
        let x = &now.x_axis;
        if now.kind != Kind::Scatter && (x.min.is_some() || x.max.is_some() || x.major.is_some()) {
            return Err(DrawingError::unsupported("chart.axes", "a category axis has no bounds or unit: set its number format or hide it"));
        }
        if !now.kind.is_pie() {
            set_axis(c.category_axis_mut(), x);
        }
    }
    if now.y_axis != was.y_axis && !now.kind.is_pie() {
        set_axis(c.value_axis_mut(), &now.y_axis);
    }
    if now.labels.position != was.labels.position || retyped {
        match now.labels.position.as_deref() {
            Some(p) if !label_positions(&now.kind, now.grouping).contains(&p) => {
                if now.labels.position != was.labels.position {
                    return Err(DrawingError::invalid(format!(
                        "this chart type's data labels do not sit at `{p}`: `labels.position` is one of {}",
                        label_positions(&now.kind, now.grouping).join(", ")
                    )));
                }
                // A new type that does not take the position goes back to its own.
                c.labels.position = None;
            }
            p => c.labels.position = p.and_then(stored::LabelPos::parse),
        }
    }
    // A series' own type: a combination (each series keeps its type), or one type again.
    if retyped || now.series.iter().zip(&was.series).any(|(a, b)| a.kind != b.kind || a.grouping != b.grouping) {
        let own = |s: &kition_office_core::chart::SeriesSpec| s.kind.clone().unwrap_or_else(|| now.kind.clone());
        let combo = now.series.iter().any(|s| own(s) != now.kind);
        if combo {
            let mut kinds = Vec::with_capacity(now.series.len());
            for s in &now.series {
                let k = own(s);
                if k.is_pie() || k == Kind::Radar {
                    return Err(DrawingError::unsupported("chart.series.kind", "a combination mixes column, bar, line, area and scatter series"));
                }
                let grouping = s.grouping.unwrap_or_default();
                type_of(&k, grouping).ok_or_else(|| DrawingError::unsupported("chart.series.kind", "this type is not one a series changes to"))?;
                kinds.push((k, grouping));
            }
            type_of(&now.kind, now.grouping).ok_or_else(|| DrawingError::unsupported("chart.kind", "this type is not one a chart changes to"))?;
            for (s, (k, grouping)) in c.series.iter_mut().zip(kinds) {
                s.kind = Some(k);
                s.grouping = Some(grouping).filter(|g| !g.is_clustered());
            }
        } else {
            for s in &mut c.series {
                s.kind = None;
                s.grouping = None;
            }
        }
    }
    for (s, (a, b)) in c.chart.series.iter_mut().zip(now.series.iter().zip(&was.series)) {
        s.smooth = a.smooth;
        if a.line_width != b.line_width {
            s.stroke.width = a.line_width;
        }
        if a.marker != b.marker {
            s.marker.clone_from(&a.marker);
        }
        if a.secondary != b.secondary {
            s.secondary = a.secondary;
        }
        if a.trendline != b.trendline {
            // The described members change; the trendline's own name, line and intercept stay.
            s.trendline = a
                .trendline
                .as_ref()
                .map(|t| stored_word(&t.kind, &chart_words::TRENDLINE_KINDS, "trendline.kind"))
                .transpose()?
                .zip(a.trendline.as_ref())
                .map(|(kind, t)| stored::Trendline {
                    kind,
                    order: t.order,
                    period: t.period,
                    forward: t.forward,
                    backward: t.backward,
                    ..s.trendline.clone().unwrap_or_default()
                });
        }
        if a.error_bars != b.error_bars {
            // Both ways along the values by the amount described; their pen stays.
            let line = s.error_bars.as_ref().map(|e| e.stroke.clone()).unwrap_or_default();
            s.error_bars = a
                .error_bars
                .as_ref()
                .map(|e| stored_word(&e.kind, &chart_words::ERROR_BAR_KINDS, "errorBars.kind"))
                .transpose()?
                .zip(a.error_bars.as_ref())
                .map(|(kind, e)| stored::ErrorBars { kind, value: e.value, stroke: line, ..Default::default() });
        }
        if a.points != b.points {
            // The points with a colour of their own, as described; a point's other looks stay, and a
            // point without a colour of its own is left as it is.
            let mut points: Vec<stored::DataPoint> = s.points.iter().filter(|p| !matches!(p.fill, Some(stored::Fill::Solid(_)))).cloned().collect();
            for point in &a.points {
                let color = stored::stored_colour(&point.fill.color).map_err(|e| DrawingError::invalid(format!("points.fill.color: {}", e.0)))?;
                let mut made = s.points.iter().find(|p| p.index == point.index).cloned().unwrap_or_default();
                made.index = point.index;
                made.fill = Some(stored::Fill::Solid(color));
                points.retain(|p| p.index != point.index);
                points.push(made);
            }
            points.sort_by_key(|p| p.index);
            s.points = points;
        }
        if a.color != b.color {
            s.fill = a
                .color
                .as_ref()
                .map(|c| stored::stored_colour(c).map(stored::Fill::Solid).map_err(|e| DrawingError::invalid(format!("color: {}", e.0))))
                .transpose()?;
        }
    }
    // The secondary value axis (4): there while a series is secondary, with its scale, number
    // format, title and gridlines; back on the primary axis, the series takes it with it.
    if (now.has_secondary(), &now.secondary_axis) != (was.has_secondary(), &was.secondary_axis) && !now.kind.is_pie() {
        if now.has_secondary() {
            set_axis(c.secondary_axis_mut(), &now.secondary_axis);
        } else {
            c.drop_secondary_axis();
        }
    }
    // The chart's text: its size, colour, font and weight.
    if now.text != was.text {
        let t = &now.text;
        c.text.props.font_size = t.font_size;
        c.text.props.fill = t
            .color
            .as_ref()
            .map(|k| stored::stored_colour(k).map(stored::Fill::Solid).map_err(|e| DrawingError::invalid(format!("text.color: {}", e.0))))
            .transpose()?;
        c.text.props.font_family.clone_from(&t.font_family);
        c.text.props.bold = t.bold;
    }
    c.title.clone_from(&now.title);
    c.legend = now.legend;
    c.labels.value = now.labels.value;
    c.labels.format.number_format.clone_from(&now.labels.number_format);
    Ok(())
}

/// Writes a described main axis into the stored one: its bounds, unit, number format, visibility,
/// title and gridlines (an axis that had gridlines keeps their pen).
fn set_axis(axis: &mut stored::Axis, a: &kition_office_core::chart::AxisSpec) {
    (axis.min, axis.max, axis.major, axis.hidden) = (a.min, a.max, a.major, a.hidden);
    axis.number_format.clone_from(&a.number_format);
    axis.title.clone_from(&a.title);
    if !a.gridlines {
        axis.major_gridlines = None;
    } else if axis.major_gridlines.is_none() {
        axis.major_gridlines = Some(stored::Line::default());
    }
}

/// A shared type's name as a description writes it (`column`).
fn kind_name(k: &Kind) -> String {
    serde_json::to_value(k).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// The stored word of a kind the described chart holds, one of `list`'s words.
fn stored_word(kind: &str, list: &[(&'static str, &'static str)], member: &str) -> Result<String, DrawingError> {
    list.iter()
        .find(|(word, _)| *word == kind)
        .map(|(word, _)| (*word).to_string())
        .ok_or_else(|| DrawingError::unsupported(member, format!("`{kind}`")))
}
