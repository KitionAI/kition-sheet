//! A chart of several series is made a pie or a doughnut of the one the caller names.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_sheet_engine::Session;
use kition_sheet_engine::model::ChartKind;
use serde_json::{Value, json};

fn run(session: &mut Session, command: &str, params: Value) -> Value {
    session.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn book(values: Value) -> Session {
    let mut session = Session::new();
    session.new_workbook();
    run(&mut session, "range.setValues", json!({ "range": "A1", "values": values }));
    session
}

#[test]
fn a_chart_of_several_series_becomes_a_pie_of_the_one_given() {
    let mut s = book(json!([["Region", "Q1", "Q2"], ["North", 10, 4], ["South", 20, 6]]));
    run(&mut s, "chart.insert", json!({ "kind": "column", "range": "A1:C3" }));
    let chart = |s: &mut Session| run(s, "drawing.describe", json!({}))["objects"][0].clone();
    let id = chart(&mut s)["id"].clone();
    let first = json!({ "name": "Q1", "values": [10, 20] });
    for kind in ["pie", "doughnut"] {
        run(&mut s, "drawing.chart", json!({ "ids": [id], "kind": kind, "series": [first] }));
        let made = chart(&mut s)["chart"].clone();
        assert_eq!((&made["kind"], made["series"].as_array().unwrap().len()), (&json!(kind), 1));
        assert_eq!(made["series"][0]["values"], json!([10.0, 20.0]), "it still shows the cells");
        run(&mut s, "cell.set", json!({ "cell": "B2", "input": "11" }));
        assert_eq!(chart(&mut s)["chart"]["series"][0]["values"], json!([11.0, 20.0]), "and follows them");
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(chart(&mut s)["chart"]["series"].as_array().unwrap().len(), 2, "one step takes it back, with both series");
    }
    // Any one of them, not only the first.
    run(&mut s, "drawing.chart", json!({ "ids": [id], "kind": "pie", "series": [{ "name": "Q2", "values": [4, 6] }] }));
    let made = chart(&mut s)["chart"].clone();
    assert_eq!((&made["series"][0]["name"], &made["series"][0]["values"]), (&json!("Q2"), &json!([4.0, 6.0])));
    run(&mut s, "edit.undo", json!({}));
    // Other values than the cells', or another name, are refused as before, and so is a pie of them all.
    for series in [json!([{ "name": "Q1", "values": [1, 2] }]), json!([{ "name": "Q2", "values": [10, 20] }])] {
        let refused = s.execute("drawing.chart", json!({ "ids": [id], "kind": "pie", "series": series })).unwrap_err();
        assert!(refused.to_string().contains("chart.series"), "{refused}");
    }
    let refused = s.execute("drawing.chart", json!({ "ids": [id], "kind": "pie" })).unwrap_err();
    assert!(refused.to_string().contains("one series"), "{refused}");
    let refused = s.execute("drawing.chart", json!({ "ids": [id], "kind": "line", "series": [first] })).unwrap_err();
    assert!(refused.to_string().contains("chart.series"), "only a pie has one: {refused}");
}

#[test]
fn a_ring_given_alone_does_not_take_the_others_away() {
    let mut s = book(json!([["Region", "Q1", "Q2"], ["North", 10, 4], ["South", 20, 6]]));
    run(&mut s, "chart.insert", json!({ "kind": "column", "range": "A1:C3" }));
    // A doughnut of two rings, as a file can have it.
    std::sync::Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap().charts[0].kind = ChartKind::Doughnut;
    let chart = |s: &mut Session| run(s, "drawing.describe", json!({}))["objects"][0].clone();
    let before = chart(&mut s);
    assert_eq!((&before["chart"]["kind"], before["chart"]["series"].as_array().unwrap().len()), (&json!("doughnut"), 2));
    let ring = json!({ "name": "Q1", "values": [10, 20], "color": { "rgb": "#FF0000" } });
    for params in [json!({ "ids": [before["id"]], "series": [ring] }), json!({ "ids": [before["id"]], "kind": "doughnut", "series": [ring] })] {
        let refused = s.execute("drawing.chart", params).unwrap_err();
        assert!(refused.to_string().contains("chart.series"), "{refused}");
        assert_eq!(chart(&mut s), before, "both rings stay");
    }
    // Made a pie, it shows the one given.
    run(&mut s, "drawing.chart", json!({ "ids": [before["id"]], "kind": "pie", "series": [{ "name": "Q2", "values": [4, 6] }] }));
    assert_eq!(chart(&mut s)["chart"]["series"][0]["values"], json!([4.0, 6.0]));
}
