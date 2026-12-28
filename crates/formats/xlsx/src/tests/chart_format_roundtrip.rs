//! A chart's axes (bounds, major unit, number format, hidden), data label position, and its
//! series' line widths and markers are read, written and read back.

use kition_office_core::chart::{ChartKind, LegendPos};
use kition_sheet_model::{Anchor, Chart, Plot, Sheet, Workbook, stored};
use std::sync::Arc;

use crate::{read_xlsx, write_xlsx};

fn chart(kind: Plot, series: Vec<stored::Series>) -> Chart {
    let mut chart = stored::Chart {
        series,
        legend: Some(LegendPos::Bottom),
        labels: stored::DataLabels { value: true, position: Some(stored::LabelPos::Top), ..Default::default() },
        style: Some(2),
        ..stored::Chart::default()
    };
    kind.set(&mut chart);
    let x = chart.category_axis_mut();
    (x.number_format, x.hidden) = (Some("mmm".into()), true);
    let y = chart.value_axis_mut();
    (y.min, y.max, y.major, y.number_format, y.hidden) = (Some(-10.0), Some(250.0), Some(50.0), Some("0.0%".into()), false);
    y.major_gridlines = Some(stored::Line::default());
    Chart { id: 1, anchor: Anchor { cell: kition_sheet_core::CellRef::new(0, 3), width: 480.0, height: 300.0, ..Anchor::default() }, chart }
}

/// An axis's bounds, major unit, number format and visibility.
type Scale = (Option<f64>, Option<f64>, Option<f64>, Option<String>, bool);

fn scale(a: Option<&stored::Axis>) -> Scale {
    a.map(|a| (a.min, a.max, a.major, a.number_format.clone(), a.hidden)).unwrap_or_default()
}

fn round_trip(c: Chart) -> (Chart, String) {
    let mut wb = Workbook::default();
    let mut s = Sheet::new("Data");
    s.charts.push(c);
    wb.sheets = vec![Arc::new(s)];
    let bytes = write_xlsx(&wb).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("xl/charts/chart1.xml").unwrap(), &mut xml).unwrap();
    let (back, _) = read_xlsx(&bytes).unwrap();
    (back.sheets[0].charts[0].clone(), xml)
}

fn series(marker: Option<&str>, width: Option<f64>) -> stored::Series {
    stored::Series {
        name: stored::SeriesName::Ref(stored::CellRef::new("Data!$B$1")),
        categories: Some(stored::CellRef::new("Data!$A$2:$A$5")),
        values: stored::NumberData::Ref(stored::CellRef::new("Data!$B$2:$B$5")),
        fill: Some(stored::Fill::Solid(stored::Color::rgb(stored::Rgb(0x44, 0x72, 0xC4)))),
        stroke: stored::Line { width, ..stored::Line::default() },
        marker: marker.map(str::to_string),
        ..Default::default()
    }
}

#[test]
fn axes_label_positions_widths_and_markers_round_trip() {
    let (back, _) = round_trip(chart(Plot::Line, vec![series(Some("diamond"), Some(3.5)), series(Some("none"), None)]));
    assert_eq!(scale(back.value_axis()), (Some(-10.0), Some(250.0), Some(50.0), Some("0.0%".into()), false));
    // A category axis keeps its format and visibility (it has no bounds).
    assert_eq!(scale(back.category_axis()), (None, None, None, Some("mmm".into()), true));
    assert_eq!(back.labels.position.map(stored::LabelPos::name), Some("top"));
    assert_eq!((back.series[0].marker.as_deref(), back.series[0].stroke.width), (Some("diamond"), Some(3.5)));
    // A line chart's series have no marker by default; one without a width is written with the
    // one it is drawn with (2.25 points). One series with a marker leaves it a line chart.
    assert_eq!((back.series[1].marker.as_deref(), back.series[1].stroke.width), (None, Some(2.25)));
    assert_eq!(back.kind, ChartKind::Line);
}

#[test]
fn a_line_with_markers_keeps_its_type_beside_a_series_without() {
    let (back, _) = round_trip(chart(Plot::LineMarkers, vec![series(None, None), series(Some("none"), None)]));
    // The series without markers of its own makes it a line chart whose other series has them.
    assert_eq!((back.kind.clone(), back.series[0].marker.as_deref(), back.series[1].marker.as_deref()), (ChartKind::Line, Some("auto"), None));
    let (back, _) = round_trip(chart(Plot::LineMarkers, vec![series(None, None), series(Some("star"), None)]));
    assert_eq!((back.kind.clone(), back.series[0].marker.as_deref(), back.series[1].marker.as_deref()), (ChartKind::LineMarkers, None, Some("star")));
}

#[test]
fn a_line_whose_every_series_has_its_own_marker_stays_a_line() {
    const NOTE: &str = "https://kition.ai/sheet/chart-plain-lines";
    // A plain line: the group shows markers, its series say `none`; no note.
    let (back, xml) = round_trip(chart(Plot::Line, vec![series(None, None), series(None, None)]));
    assert!(xml.contains("<c:marker val=\"1\"/>") && xml.contains("<c:symbol val=\"none\"/>") && !xml.contains(NOTE), "{xml}");
    assert_eq!((back.kind.clone(), back.series[0].marker.as_deref()), (ChartKind::Line, None));
    // A line with markers: no note.
    let (back, xml) = round_trip(chart(Plot::LineMarkers, vec![series(None, None), series(None, None)]));
    assert!(xml.contains("<c:marker val=\"1\"/>") && !xml.contains("<c:symbol val=\"none\"/>") && !xml.contains(NOTE), "{xml}");
    assert_eq!(back.kind, ChartKind::LineMarkers);
    // One series with a marker of its own: the file says so as every reader reads it, and the
    // kit's note keeps it a line.
    let (back, xml) = round_trip(chart(Plot::Line, vec![series(Some("square"), None)]));
    assert!(xml.contains("<c:marker val=\"1\"/>") && xml.contains("<c:symbol val=\"square\"/>") && xml.contains(NOTE), "{xml}");
    assert_eq!((back.kind.clone(), back.series[0].marker.as_deref()), (ChartKind::Line, Some("square")));
    // A line on the secondary axis leaves the primary group one series with a marker.
    let mut second = series(None, None);
    second.kind = Some(ChartKind::Line);
    second.secondary = true;
    let (back, xml) = round_trip(chart(Plot::Line, vec![series(Some("square"), None), second]));
    assert!(xml.contains("<c:symbol val=\"square\"/>") && xml.contains(NOTE), "{xml}");
    assert_eq!(
        (back.kind.clone(), back.series[0].kind.clone(), back.series[0].marker.as_deref(), back.series[1].kind.clone(), back.series[1].secondary),
        (ChartKind::Line, Some(ChartKind::Line), Some("square"), Some(ChartKind::Line), true)
    );
    // The note sits beside the chart's cells.
    let mut sourced = chart(Plot::Line, vec![series(Some("square"), None)]);
    sourced.chart.source = Some(stored::CellRef::new("Data!$A$1:$B$5"));
    let (back, xml) = round_trip(sourced);
    assert!(xml.contains("chart-source") && xml.contains(NOTE), "{xml}");
    assert_eq!((back.kind.clone(), back.source.as_ref().map(|s| s.formula.as_str())), (ChartKind::Line, Some("Data!$A$1:$B$5")));
}

#[test]
fn a_label_position_the_type_does_not_take_is_not_written() {
    // `t` is a line's position: a column chart naming it does not open in readers.
    let (back, xml) = round_trip(chart(Plot::Column, vec![series(None, Some(1.0))]));
    assert!(!xml.contains("dLblPos"), "{xml}");
    assert_eq!(back.labels.position, None);
    // A column's own position is.
    let mut c = chart(Plot::Column, vec![series(None, None)]);
    c.labels.position = Some(stored::LabelPos::InsideEnd);
    assert_eq!(round_trip(c).0.labels.position.map(stored::LabelPos::name), Some("insideEnd"));
    // Bars take an outline width; they have no marker.
    let (back, xml) = round_trip(chart(Plot::Column, vec![series(Some("square"), Some(2.0))]));
    assert_eq!((back.series[0].stroke.width, back.series[0].marker.as_deref()), (Some(2.0), None));
    assert!(!xml.contains("<c:marker>"), "{xml}");
}

/// A percentage is a ratio in a chart (0.05) and a percent in the chart part (5).
#[test]
fn a_percentage_of_error_bars_is_a_ratio_in_the_chart_and_a_percent_in_the_file() {
    let bars = |kind: &str, value: Option<f64>| {
        let error_bars = Some(stored::ErrorBars { kind: kind.into(), value, ..Default::default() });
        let (back, xml) = round_trip(chart(Plot::Line, vec![stored::Series { error_bars, ..series(None, None) }]));
        let amount = xml.split("<c:errBars>").nth(1).and_then(|x| x.split("<c:val val=\"").nth(1)).and_then(|x| x.split('"').next());
        (amount.unwrap().to_string(), back.series[0].error_bars.as_ref().unwrap().value)
    };
    assert_eq!(bars("percentage", Some(0.05)), ("5".into(), Some(0.05)));
    assert_eq!(bars("percentage", Some(0.125)), ("12.5".into(), Some(0.125)));
    assert_eq!(bars("percentage", None), ("5".into(), Some(0.05)));
    assert_eq!(bars("fixedValue", Some(0.05)), ("0.05".into(), Some(0.05)));
    assert_eq!(bars("standardDeviation", Some(2.0)), ("2".into(), Some(2.0)));
}
