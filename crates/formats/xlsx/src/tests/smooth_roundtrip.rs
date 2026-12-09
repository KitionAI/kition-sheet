//! Test that XLSX smooth line settings round-trip correctly.

use kition_office_core::chart::LegendPos;
use kition_sheet_model::{Anchor, Chart, Plot, Sheet, Workbook, stored};
use std::sync::Arc;

use crate::{read_xlsx, write_xlsx};

fn chart(id: u32, plot: Plot, at: u32, title: &str, series: stored::Series) -> Chart {
    let mut chart = stored::Chart {
        title: Some(title.into()),
        series: vec![series],
        legend: Some(LegendPos::Bottom),
        style: Some(2),
        ..stored::Chart::default()
    };
    plot.set(&mut chart);
    chart.value_axis_mut().major_gridlines = Some(stored::Line::default());
    Chart { id, anchor: Anchor { cell: kition_sheet_core::CellRef::new(at, 3), width: 480.0, height: 300.0, ..Anchor::default() }, chart }
}

#[test]
fn smooth_line_setting_round_trips() {
    let mut wb = Workbook::default();
    let mut s = Sheet::new("Data");
    let base_series = stored::Series {
        name: stored::SeriesName::Ref(stored::CellRef::new("Data!$A$1")),
        categories: Some(stored::CellRef::new("Data!$A$2:$A$5")),
        values: stored::NumberData::Ref(stored::CellRef::new("Data!$B$2:$B$5")),
        fill: Some(stored::Fill::Solid(stored::Color::rgb(stored::Rgb(0x44, 0x72, 0xC4)))),
        ..stored::Series::default()
    };
    s.charts.push(chart(1, Plot::Line, 0, "Straight Line", base_series.clone()));
    let mut smooth_series = base_series.clone();
    smooth_series.smooth = true;
    // A scatter chart's X values.
    smooth_series.x_values = smooth_series.categories.take().map(stored::NumberData::Ref);
    s.charts.push(chart(2, Plot::ScatterLines, 15, "Smooth Scatter", smooth_series));
    wb.sheets = vec![Arc::new(s)];
    let bytes = write_xlsx(&wb).unwrap();
    let (back, _rep) = read_xlsx(&bytes).unwrap();
    assert_eq!(back.sheets.len(), 1);
    let sh = &back.sheets[0];
    assert_eq!(sh.charts.len(), 2);
    assert!(!sh.charts[0].series[0].smooth, "straight line series should have smooth=false");
    assert!(sh.charts[1].series[0].smooth, "smooth scatter series should have smooth=true");
}
