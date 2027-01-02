//! Select Data changes the cells a chart shows and nothing else of it: its series keep their typed names, looks, types, axes
//! and trendlines, a scatter chart its X values. `file.inspect` tells the cells and the direction a chart has now.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use kition_sheet_engine::{DocState, Session};
use kition_sheet_model::{Chart, ChartKind, stored};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// A chart of the cells `range`, of a table in A1:E5 (regions, and four months' figures beside them) that has the same
/// figures again in rows from A10, each with the looks `looks` gives it, as a file may hold them.
fn charted(kind: &str, range: &str, looks: impl FnOnce(&mut Chart)) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let rows = json!([
        ["Region", "May", "June", "July", "August"],
        ["North", 3, 5, 7, 9],
        ["South", 4, 6, 8, 1],
        ["East", 5, 7, 9, 2],
        ["West", 6, 8, 1, 3]
    ]);
    run(&mut s, "range.setValues", json!({"range": "A1:E5", "values": rows}));
    run(&mut s, "chart.insert", json!({"kind": kind, "range": range, "at": "G2"}));
    let mut wb = (*s.doc().unwrap().wb).clone();
    looks(&mut wb.sheet_mut(0).unwrap().charts[0]);
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Book".into()));
    s
}

/// Looks of its own for each of the first two series.
fn two_looks(chart: &mut Chart) {
    chart.source = None;
    chart.series[0].name = stored::SeriesName::Text("Spring".into());
    chart.series[0].trendline = Some(stored::Trendline { kind: "linear".into(), ..Default::default() });
    chart.series[1].kind = Some(ChartKind::Line);
    chart.series[1].secondary = true;
    chart.series[1].marker = Some("diamond".into());
}

fn chart(s: &Session) -> Chart {
    s.doc().unwrap().wb.active().unwrap().charts[0].clone()
}

/// What `file.inspect` tells of the chart: its cells, and whether each series is a row of them.
fn told(s: &mut Session) -> Json {
    let chart = run(s, "file.inspect", json!({}))["sheets"][0]["charts"][0].clone();
    json!([chart["source"], chart["byRows"]])
}

/// Each series' references: its name, labels (X values) and values.
fn refs(chart: &Chart) -> Vec<String> {
    let data = |data: &Option<stored::NumberData>| match data {
        Some(stored::NumberData::Ref(r)) => r.formula.clone(),
        _ => "-".into(),
    };
    chart
        .series
        .iter()
        .map(|s| {
            let name = match &s.name {
                stored::SeriesName::Ref(r) => r.formula.clone(),
                stored::SeriesName::Text(text) => format!("{text:?}"),
            };
            let labels = s.categories.as_ref().map_or_else(|| data(&s.x_values), |r| r.formula.clone());
            format!("{name} {labels} {}", data(&Some(s.values.clone()))).replace("Sheet1!", "")
        })
        .collect()
}

/// A series without its data: what Select Data keeps.
fn look(series: &stored::Series) -> stored::Series {
    stored::Series { name: Default::default(), values: Default::default(), categories: None, x_values: None, sizes: None, ..series.clone() }
}

#[test]
fn a_longer_range_makes_every_series_longer() {
    let mut s = charted("column", "A1:C3", two_looks);
    let was = chart(&s);
    assert_eq!(told(&mut s), json!(["Sheet1!A1:C3", false]));
    run(&mut s, "chart.selectData", json!({"range": "Sheet1!A1:C5", "byRows": false}));
    let now = chart(&s);
    assert_eq!(refs(&now), ["\"Spring\" $A$2:$A$5 $B$2:$B$5", "$C$1 $A$2:$A$5 $C$2:$C$5"]);
    assert_eq!(now.series.iter().map(look).collect::<Vec<_>>(), was.series.iter().map(look).collect::<Vec<_>>());
    assert_eq!(told(&mut s), json!(["Sheet1!A1:C5", false]));
}

#[test]
fn other_columns_take_the_looks_in_order() {
    let mut s = charted("column", "A1:C5", two_looks);
    let was = chart(&s);
    run(&mut s, "chart.selectData", json!({"range": "Sheet1!A1:E5", "byRows": false}));
    let now = chart(&s);
    assert_eq!(refs(&now), ["\"Spring\" $A$2:$A$5 $B$2:$B$5", "$C$1 $A$2:$A$5 $C$2:$C$5", "$D$1 $A$2:$A$5 $D$2:$D$5", "$E$1 $A$2:$A$5 $E$2:$E$5"]);
    assert_eq!(now.series[..2].iter().map(look).collect::<Vec<_>>(), was.series.iter().map(look).collect::<Vec<_>>());
    assert_eq!(look(&now.series[2]), stored::Series::default(), "one that was not there has the chart's own look");
}

#[test]
fn columns_apart_stay_the_ones_shown() {
    // Labels in A and figures in D alone, as a file may have them: A to D is its block.
    let mut s = charted("column", "A1:D3", |chart| {
        chart.source = None;
        chart.series.drain(..2);
    });
    assert_eq!(told(&mut s), json!(["Sheet1!A1:D3", false]));
    run(&mut s, "chart.selectData", json!({"range": "Sheet1!A1:D5", "byRows": false}));
    assert_eq!(refs(&chart(&s)), ["$D$1 $A$2:$A$5 $D$2:$D$5"]);
}

#[test]
fn a_scatter_chart_keeps_its_x_values() {
    for (range, expected) in [("Sheet1!B2:C5", ["\"\" $B$2:$B$5 $C$2:$C$5"]), ("Sheet1!C2:D5", ["\"\" $C$2:$C$5 $D$2:$D$5"])] {
        let mut s = charted("scatter", "B2:C3", |_| {});
        assert_eq!(refs(&chart(&s)), ["\"\" $B$2:$B$3 $C$2:$C$3"]);
        run(&mut s, "chart.selectData", json!({"range": range}));
        let now = chart(&s);
        assert_eq!(refs(&now), expected);
        assert!(now.series[0].x_values.is_some() && now.series[0].categories.is_none());
    }
}

#[test]
fn a_chart_by_rows_says_so_and_stays_so() {
    let mut s = charted("column", "A1:C4", |_| {});
    run(&mut s, "chart.switchRowColumn", json!({}));
    assert_eq!(told(&mut s), json!(["Sheet1!A1:C4", true]));
    run(&mut s, "chart.selectData", json!({"range": "Sheet1!A1:D4", "byRows": true}));
    assert_eq!(refs(&chart(&s)), ["$A$2 $B$1:$D$1 $B$2:$D$2", "$A$3 $B$1:$D$1 $B$3:$D$3", "$A$4 $B$1:$D$1 $B$4:$D$4"]);
}

#[test]
fn the_workbook_tells_the_cells_of_a_chart_from_a_file() {
    for (values, expected) in [
        (vec!["Plotted!$B$2:$B$3", "Plotted!$C$2:$C$3"], json!("Plotted!B2:C3")),
        (vec!["'Q1 Sales'!A1:A4"], json!("'Q1 Sales'!A1:A4")),
        (vec![], Json::Null),
        (vec!["One!B2:B3", "Two!B2:B3"], Json::Null),
    ] {
        let mut s = charted("column", "A1:C3", |chart| {
            chart.source = None;
            let series = |formula: &str| stored::Series { values: stored::NumberData::Ref(stored::CellRef::new(formula)), ..Default::default() };
            chart.series = values.iter().map(|formula| series(formula)).collect();
        });
        assert_eq!(told(&mut s)[0], expected);
    }
}
