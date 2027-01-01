//! A combination chart is one chart wherever it is read: in the open workbook, in its saved file and
//! in the workbook opened again. Its type and grouping are those of the series without a type of
//! their own; a series given one keeps it. What one chart cannot hold is refused.

use kition_sheet_chart::{Measure, Prim, render, resolve};
use kition_sheet_engine::{DocState, Session};
use serde_json::{Value as Json, json};
use std::io::Read;

/// A chart of three series over three categories, `kind` and the formats given.
fn combination(kind: &str, formats: Json) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let values = json!([["Day", "North", "South", "Share"], ["Mon", 1, 4, 0.1], ["Tue", 2, 3, 0.2], ["Wed", 3, 2, 0.3]]);
    s.execute("range.setValues", json!({ "range": "A1", "values": values })).unwrap();
    s.execute("drawing.insert", json!({ "kind": "chart", "range": "A1:D4", "chart": { "kind": kind } })).unwrap();
    s.execute("drawing.chart", json!({ "ids": ["1"], "seriesFormat": formats })).unwrap();
    s
}

fn change(s: &mut Session, members: Json) -> Result<Json, String> {
    let mut params = members;
    params["ids"] = json!(["1"]);
    s.execute("drawing.chart", params).map_err(|e| e.to_string())
}

/// The chart as `drawing.describe` reads it, without its data.
fn described(s: &mut Session) -> Json {
    let mut chart = s.execute("drawing.describe", json!({ "ids": ["1"] })).unwrap()["objects"][0]["chart"].clone();
    for series in chart["series"].as_array_mut().unwrap() {
        let series = series.as_object_mut().unwrap();
        series.retain(|k, _| ["name", "kind", "grouping", "secondary", "marker"].contains(&k.as_str()));
    }
    chart
}

/// The chart's part in the saved file, and the workbook opened again.
fn saved(s: &mut Session) -> (String, Session) {
    let b64 = s.execute("file.saveBytes", json!({ "format": "xlsx" })).unwrap()["base64"].as_str().unwrap().to_string();
    let bytes = kition_sheet_xlsx::write_xlsx(&s.doc().unwrap().wb).unwrap();
    let mut xml = String::new();
    zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap().by_name("xl/charts/chart1.xml").unwrap().read_to_string(&mut xml).unwrap();
    let mut back = Session::new();
    back.execute("file.open", json!({ "name": "k.xlsx", "base64": b64 })).unwrap();
    (xml, back)
}

/// The groups the file holds: each group's element, direction, grouping, axes and series.
fn groups(xml: &str) -> Vec<String> {
    let plot = xml.split("<c:plotArea>").nth(1).unwrap();
    let val = |x: &str, tag: &str| x.split(&format!("<c:{tag} val=\"")).skip(1).map(|v| v.split('"').next().unwrap().to_string()).collect::<Vec<_>>();
    let mut out = Vec::new();
    for name in ["areaChart", "barChart", "lineChart", "scatterChart"] {
        for group in plot.split(&format!("<c:{name}>")).skip(1) {
            let group = group.split(&format!("</c:{name}>")).next().unwrap();
            let words = [val(group, "barDir"), val(group, "grouping"), val(group, "axId"), val(group, "order")];
            let words = words.iter().filter(|w| !w.is_empty()).map(|w| w.join(","));
            out.push(std::iter::once(name.to_string()).chain(words).collect::<Vec<_>>().join(" "));
        }
    }
    out
}

/// Every axis the file holds: its element, id and side.
fn axes(xml: &str) -> Vec<String> {
    let of = |x: &str, tag: &str| x.split(&format!("<c:{tag} val=\"")).nth(1).unwrap().split('"').next().unwrap().to_string();
    let mut out = Vec::new();
    for name in ["catAx", "valAx"] {
        out.extend(xml.split(&format!("<c:{name}>")).skip(1).map(|a| format!("{name} {} {}", of(a, "axId"), of(a, "axPos"))));
    }
    out.sort_by_key(|a| a.split(' ').nth(1).map(str::to_string));
    out
}

/// A change to a combination is in the document, in the file and in the file opened again.
fn kept(kind: &str, formats: Json, members: Json, chart: Json, series: [Json; 3], file: &[&str]) {
    let mut s = combination(kind, formats);
    let what = format!("{kind} {members}");
    change(&mut s, members).unwrap_or_else(|e| panic!("{what}: {e}"));
    let now = described(&mut s);
    for (member, value) in chart.as_object().unwrap() {
        assert_eq!(now.get(member).unwrap_or(&Json::Null), value, "{what}: {member}");
    }
    let names = ["North", "South", "Share"];
    for (i, want) in series.iter().enumerate() {
        let mut want = want.clone();
        want["name"] = json!(names[i]);
        assert_eq!(now["series"][i], want, "{what}: series {i}");
    }
    let (xml, mut back) = saved(&mut s);
    assert_eq!(groups(&xml), file, "{what}");
    assert_eq!(described(&mut back), now, "{what}: opened again");
    // The next change finds the same chart: what follows the chart follows it after opening too.
    change(&mut s, json!({ "title": "T", "grouping": "clustered" })).unwrap();
    change(&mut back, json!({ "title": "T", "grouping": "clustered" })).unwrap();
    assert_eq!(described(&mut back), described(&mut s), "{what}: changed again");
}

#[test]
fn a_change_of_type_or_grouping_is_kept_in_the_file() {
    let share = || json!([{ "index": 2, "kind": "line", "secondary": true }]);
    let own = json!({ "kind": "line", "secondary": true });
    let follows = || json!({});
    let case = |members: Json, chart: Json, file: &[&str]| kept("column", share(), members, chart, [follows(), follows(), own.clone()], file);
    let line = "lineChart standard 3,4 2";
    case(json!({ "grouping": "stacked" }), json!({ "kind": "column", "grouping": "stacked" }), &["barChart col stacked 1,2 0,1", line]);
    case(
        json!({ "grouping": "percentStacked" }),
        json!({ "kind": "column", "grouping": "percentStacked" }),
        &["barChart col percentStacked 1,2 0,1", line],
    );
    case(json!({ "kind": "bar" }), json!({ "kind": "bar", "grouping": null }), &["barChart bar clustered 1,2 0,1", line]);
    case(json!({ "kind": "bar", "grouping": "stacked" }), json!({ "kind": "bar", "grouping": "stacked" }), &["barChart bar stacked 1,2 0,1", line]);
    case(json!({ "kind": "area" }), json!({ "kind": "area", "grouping": null }), &["areaChart standard 1,2 0,1", line]);
    case(json!({ "kind": "area", "grouping": "stacked" }), json!({ "kind": "area", "grouping": "stacked" }), &["areaChart stacked 1,2 0,1", line]);
    case(json!({ "title": "Sales" }), json!({ "kind": "column", "title": "Sales" }), &["barChart col clustered 1,2 0,1", line]);
}

#[test]
fn every_series_keeps_its_type_grouping_and_axis() {
    // One type on both axes, a type of its own on each, and a series' own grouping.
    let case = |kind: &str, formats: Json, series: [Json; 3], file: &[&str]| {
        kept(kind, formats, json!({ "title": "Sales" }), json!({ "kind": kind }), series, file);
    };
    case(
        "bar",
        json!([{ "index": 2, "secondary": true }]),
        [json!({}), json!({}), json!({ "secondary": true })],
        &["barChart bar clustered 1,2 0,1", "barChart bar clustered 3,4 2"],
    );
    case(
        "column",
        json!([{ "index": 2, "kind": "column", "grouping": "stacked", "secondary": true }]),
        [json!({}), json!({}), json!({ "kind": "column", "grouping": "stacked", "secondary": true })],
        &["barChart col clustered 1,2 0,1", "barChart col stacked 3,4 2"],
    );
    case(
        "column",
        json!([{ "index": 1, "kind": "line" }, { "index": 2, "kind": "area", "secondary": true }]),
        [json!({}), json!({ "kind": "line" }), json!({ "kind": "area", "secondary": true })],
        &["areaChart standard 3,4 2", "barChart col clustered 1,2 0", "lineChart standard 1,2 1"],
    );
    case(
        "column",
        json!([{ "index": 1, "kind": "scatter" }, { "index": 2, "kind": "line", "secondary": true }]),
        [json!({}), json!({ "kind": "scatter" }), json!({ "kind": "line", "secondary": true })],
        &["barChart col clustered 1,2 0", "lineChart standard 3,4 2", "scatterChart 1,2 1"],
    );
    // The chart's own type is one the file writes after another's, and its series stay in order.
    case(
        "line",
        json!([{ "index": 1, "kind": "column" }]),
        [json!({}), json!({ "kind": "column" }), json!({})],
        &["barChart col clustered 1,2 1", "lineChart standard 1,2 0,2"],
    );
}

#[test]
fn each_pair_of_axes_is_on_the_side_its_series_need() {
    let share = |kind: &str| json!([{ "index": 2, "kind": kind, "secondary": true }]);
    let (xml, _) = saved(&mut combination("column", share("line")));
    assert_eq!(axes(&xml), ["catAx 1 b", "valAx 2 l", "catAx 3 b", "valAx 4 r"]);
    let (xml, _) = saved(&mut combination("bar", share("line")));
    assert_eq!(axes(&xml), ["catAx 1 l", "valAx 2 b", "catAx 3 b", "valAx 4 r"]);
    let (xml, _) = saved(&mut combination("bar", json!([{ "index": 2, "secondary": true }])));
    assert_eq!(axes(&xml), ["catAx 1 l", "valAx 2 b", "catAx 3 l", "valAx 4 t"]);
    // The scale of the secondary axis comes back with it.
    let mut s = combination("bar", share("line"));
    change(&mut s, json!({ "axes": [{ "id": 4, "min": 0, "max": 2, "title": "Share" }] })).unwrap();
    let (_, mut back) = saved(&mut s);
    assert_eq!(described(&mut back)["axes"], described(&mut s)["axes"]);
    assert_eq!((&described(&mut back)["axes"][2]["max"], &described(&mut back)["axes"][2]["title"]), (&json!(2.0), &json!("Share")));
}

#[test]
fn what_one_chart_cannot_hold_is_refused_and_changes_nothing() {
    let refused = |s: &mut Session, members: Json, says: &str| {
        let before = described(s);
        let e = change(s, members.clone()).expect_err(&members.to_string());
        assert!(e.contains(says), "{members}: {e}");
        assert_eq!(described(s), before, "{members}");
    };
    // Bars and lines on the same axes.
    let mut s = combination("column", json!([{ "index": 2, "kind": "line" }]));
    refused(&mut s, json!({ "kind": "bar" }), "`secondary: true`");
    change(&mut s, json!({ "kind": "bar", "seriesFormat": [{ "index": 2, "secondary": true }] })).unwrap();
    // Columns of two groupings on the same axes, a grouping the type has not, every series secondary.
    let mut s = combination("column", json!([{ "index": 2, "kind": "line", "secondary": true }]));
    refused(&mut s, json!({ "seriesFormat": [{ "index": 1, "kind": "column", "grouping": "stacked" }] }), "one `grouping`");
    refused(&mut s, json!({ "seriesFormat": [{ "index": 2, "kind": "scatter", "grouping": "stacked" }] }), "a scatter series is not stacked");
    refused(&mut s, json!({ "seriesFormat": [{ "index": 0, "secondary": true }, { "index": 1, "secondary": true }] }), "leave one on the main axes");
    // No series left to take the chart's type.
    let all = json!([{ "index": 0, "kind": "area" }, { "index": 1, "kind": "area" }]);
    refused(&mut s, json!({ "kind": "bar", "seriesFormat": all }), "a kind of its own");
    // A new combination of bars and lines on the same axes.
    let e = s.execute("chart.insert", json!({ "range": "A1:C4", "kind": "combo", "seriesKinds": ["bar", "line"] })).unwrap_err().to_string();
    assert!(e.contains("lie across"), "{e}");
    s.execute("chart.insert", json!({ "range": "A1:C4", "kind": "combo", "seriesKinds": ["bar", "line"], "secondary": [1] })).unwrap();
}

#[test]
fn a_chart_has_the_type_of_one_of_its_series() {
    // Every series given a type of its own: the chart takes its first series' type, in the file too.
    let all = json!([{ "index": 0, "kind": "line" }, { "index": 1, "kind": "area" }, { "index": 2, "kind": "line" }]);
    let mut s = combination("column", all);
    let now = described(&mut s);
    assert_eq!((&now["kind"], now["series"][0].get("kind"), &now["series"][1]["kind"]), (&json!("line"), None, &json!("area")));
    let (_, mut back) = saved(&mut s);
    assert_eq!(described(&mut back), now);
}

struct Approx;

impl Measure for Approx {
    fn text_width(&self, text: &str, size: f32, _bold: bool) -> f32 {
        text.chars().count() as f32 * size * 0.5
    }
}

#[test]
fn bars_of_a_combination_are_drawn_across_it() {
    let bars = |s: &Session| -> Vec<(f32, f32)> {
        let wb = &s.doc().unwrap().wb;
        let chart = &wb.sheets[0].charts[0];
        let data = resolve(wb, 0, chart);
        let color = data.series[0].color;
        render(chart, &data, 480.0, 300.0, &Approx)
            .iter()
            .filter_map(|p| match p {
                Prim::Rect { w, h, fill, .. } if *fill == Some(color) && *w > 12.0 => Some((*w, *h)),
                _ => None,
            })
            .collect()
    };
    let mut s = combination("column", json!([{ "index": 2, "kind": "line", "secondary": true }]));
    // Columns: one width, each its own height. Bars: one height, each its own width.
    let columns = bars(&s);
    assert!(columns.len() == 3 && columns.iter().all(|b| (b.0 - columns[0].0).abs() < 0.01) && columns[2].1 > columns[0].1, "{columns:?}");
    change(&mut s, json!({ "kind": "bar" })).unwrap();
    let across = bars(&s);
    assert!(across.len() == 3 && across.iter().all(|b| (b.1 - across[0].1).abs() < 0.01) && across[2].0 > across[0].0, "{across:?}");
}

/// The workbook with its chart changed in what no command sets, as another version stored it.
fn placed(s: &Session, set: impl FnOnce(&mut kition_sheet_model::stored::Chart)) -> Session {
    let mut wb = (*s.doc().unwrap().wb).clone();
    set(&mut wb.sheet_mut(0).unwrap().charts[0].chart);
    let mut out = Session::new();
    out.add_document(DocState::new(wb, None, "k".into()));
    out
}

/// The same, opened from its `.xlsx` file.
fn filed(s: &Session, set: impl FnOnce(&mut kition_sheet_model::stored::Chart)) -> Session {
    saved(&mut placed(s, set)).1
}

fn chart_of(s: &Session) -> &kition_sheet_model::stored::Chart {
    &s.doc().unwrap().wb.sheets[0].charts[0].chart
}

/// The values of `tag` in the file's part, in order.
fn all(xml: &str, tag: &str) -> Vec<String> {
    xml.split(&format!("<c:{tag} val=\"")).skip(1).map(|v| v.split('"').next().unwrap().to_string()).collect()
}

#[test]
fn points_with_a_colour_have_one_marker_in_the_file() {
    let markers = |xml: &str| -> Vec<String> {
        let marker =
            |ser: &str| ser.split("<c:marker>").skip(1).map(|m| m.split("</c:marker>").next().unwrap().to_string()).collect::<Vec<_>>().join(" and ");
        xml.split("<c:ser>").skip(1).map(marker).collect()
    };
    let points = |symbol: &str| {
        format!("<c:symbol val=\"{symbol}\"/><c:size val=\"5\"/><c:spPr><a:solidFill><a:srgbClr val=\"C00000\"/></a:solidFill></c:spPr>")
    };
    let red = json!({ "rgb": "#C00000" });
    for (kind, formats, want) in [
        ("column", json!([{ "index": 1, "kind": "scatter", "color": red, "marker": "diamond" }]), points("diamond")),
        ("column", json!([{ "index": 1, "kind": "scatter", "color": red }]), points("circle")),
        ("scatter", json!([{ "index": 1, "color": red, "marker": "diamond" }]), points("diamond")),
        ("scatter", json!([{ "index": 1, "color": red }]), points("circle")),
    ] {
        let mut s = combination(kind, formats.clone());
        let (xml, back) = saved(&mut s);
        assert_eq!(markers(&xml).iter().filter(|m| m.contains("C00000")).collect::<Vec<_>>(), [&want], "{kind} {formats}");
        assert_eq!(chart_of(&back).series[1].fill, chart_of(&s).series[1].fill, "{kind} {formats}");
    }
}

#[test]
fn the_overlap_of_columns_goes_with_their_grouping() {
    let open = |formats: Json| filed(&combination("column", formats), |chart| chart.overlap = Some(-0.27));
    // A file nobody changed keeps its own; so does one changed elsewhere.
    let mut s = open(json!([]));
    assert_eq!(all(&saved(&mut s).0, "overlap"), ["-27"]);
    change(&mut s, json!({ "title": "Sales" })).unwrap();
    assert_eq!(all(&saved(&mut s).0, "overlap"), ["-27"]);
    // Stacked, by either command, the segments stand on one another.
    change(&mut s, json!({ "grouping": "stacked" })).unwrap();
    assert_eq!(all(&saved(&mut s).0, "overlap"), ["100"]);
    let mut s = open(json!([]));
    s.execute("chart.changeType", json!({ "kind": "bar", "subtype": "stacked" })).unwrap();
    assert_eq!(all(&saved(&mut s).0, "overlap"), ["100"]);
    // Stacked columns on the other axes have their own, whichever of the two the overlap is for.
    let mut s = open(json!([{ "index": 2, "kind": "column", "grouping": "stacked", "secondary": true }]));
    let (xml, mut back) = saved(&mut s);
    assert_eq!(all(&xml, "overlap"), ["-27", "100"]);
    assert_eq!(all(&saved(&mut back).0, "overlap"), ["-27", "100"]);
    change(&mut s, json!({ "grouping": "stacked", "seriesFormat": [{ "index": 2, "grouping": "clustered" }] })).unwrap();
    assert_eq!(all(&saved(&mut s).0, "overlap"), ["100"]);
}

#[test]
fn points_joined_by_lines_stay_joined_when_the_others_change() {
    let mut s = combination("column", json!([]));
    s.execute("chart.changeType", json!({ "kind": "scatter", "subtype": "lines" })).unwrap();
    let style = chart_of(&s).scatter_style.clone();
    assert!(style.is_some());
    change(&mut s, json!({ "kind": "column", "seriesFormat": [{ "index": 2, "kind": "scatter" }] })).unwrap();
    for members in [
        json!({ "kind": "area" }),
        json!({ "grouping": "stacked" }),
        json!({ "seriesFormat": [{ "index": 0, "kind": "line" }, { "index": 1, "kind": "line" }] }),
    ] {
        change(&mut s, members.clone()).unwrap();
        assert_eq!(chart_of(&s).scatter_style, style, "{members}");
        assert_eq!(chart_of(&saved(&mut s).1).scatter_style, style, "{members}");
    }
    // With its last points gone, so is how they were drawn.
    change(&mut s, json!({ "seriesFormat": [{ "index": 2, "kind": "line" }] })).unwrap();
    assert_eq!(chart_of(&s).scatter_style, None);
}

#[test]
fn a_series_given_the_charts_kind_follows_the_chart() {
    let mut s = combination("column", json!([{ "index": 2, "kind": "line", "secondary": true }]));
    change(&mut s, json!({ "grouping": "stacked" })).unwrap();
    let now = described(&mut s);
    change(&mut s, json!({ "seriesFormat": [{ "index": 0, "kind": "column" }] })).unwrap();
    assert_eq!(described(&mut s), now);
    // A line given it back: a column of the stack again.
    change(&mut s, json!({ "seriesFormat": [{ "index": 2, "kind": "column", "secondary": false }] })).unwrap();
    assert_eq!(described(&mut s)["series"][2], json!({ "name": "Share" }));
    // Another grouping on the same axes is not one chart, and the refusal says both ways out.
    let other = json!({ "seriesFormat": [{ "index": 0, "kind": "column", "grouping": "clustered" }] });
    let e = change(&mut s, other).unwrap_err();
    assert!(e.contains("`grouping: \"stacked\"`") && e.contains("`kind: null, grouping: null`"), "{e}");
    change(&mut s, json!({ "seriesFormat": [{ "index": 0, "kind": null, "grouping": null }] })).unwrap();
}

#[test]
fn a_chart_made_a_combination_is_one_chart() {
    // The series' own types stay, and the chart has the type of one of them.
    let mut s = combination("line", json!([{ "index": 0, "kind": "column", "grouping": "stacked" }]));
    s.execute("chart.changeType", json!({ "kind": "combo" })).unwrap();
    let now = described(&mut s);
    assert_eq!((&now["kind"], &now["grouping"], now["series"][0].get("kind")), (&json!("column"), &json!("stacked"), None));
    assert_eq!((&now["series"][1]["kind"], &now["series"][2]["kind"]), (&json!("line"), &json!("line")));
    assert_eq!(described(&mut saved(&mut s).1), now);
    // Columns of two groupings on the same axes: refused, with the command that changes a series.
    // (A chart whose other series have no type of their own, which the combination gives them.)
    let mut s = placed(&combination("area", json!([{ "index": 1, "kind": "column", "grouping": "stacked" }])), |chart| {
        for series in [0, 2] {
            chart.series[series].kind = None;
        }
    });
    let before = described(&mut s);
    for command in ["chart.changeType", "chart.set"] {
        let e = s.execute(command, json!({ "kind": "combo" })).unwrap_err().to_string();
        assert!(e.contains("one `grouping`") && e.contains("drawing.chart"), "{e}");
        assert_eq!(described(&mut s), before);
    }
}

#[test]
fn lines_with_and_without_markers_stay_what_they_are() {
    let line = || json!({ "kind": "line" });
    let marked = || json!({ "kind": "lineMarkers" });
    let title = || json!({ "title": "Sales" });
    kept(
        "column",
        json!([{ "index": 1, "kind": "line" }, { "index": 2, "kind": "lineMarkers" }]),
        title(),
        json!({ "kind": "column" }),
        [json!({}), line(), marked()],
        &["barChart col clustered 1,2 0", "lineChart standard 1,2 1,2"],
    );
    // All of them on one pair of axes, with markers of their own or none, whichever is the chart's.
    let all = &["lineChart standard 1,2 0,1,2"];
    kept("line", json!([{ "index": 1, "kind": "lineMarkers" }]), title(), json!({ "kind": "line" }), [json!({}), marked(), json!({})], all);
    kept("lineMarkers", json!([{ "index": 0, "kind": "line" }]), title(), json!({ "kind": "lineMarkers" }), [line(), json!({}), json!({})], all);
    kept(
        "line",
        json!([{ "index": 0, "marker": "star" }, { "index": 1, "kind": "lineMarkers", "marker": "diamond" }, { "index": 2, "marker": "square" }]),
        title(),
        json!({ "kind": "line" }),
        [json!({ "marker": "star" }), json!({ "kind": "lineMarkers", "marker": "diamond" }), json!({ "marker": "square" })],
        all,
    );
}

#[test]
fn a_new_combination_is_refused_in_the_words_it_takes() {
    let mut s = combination("column", json!([]));
    for (params, says) in [
        (json!({ "seriesKinds": ["bar", "line"] }), "`seriesKinds`"),
        (json!({ "seriesKinds": ["column", "line"], "secondary": [0, 1] }), "leave one of them out of `secondary`"),
    ] {
        let mut given = params;
        given["range"] = json!("A1:C4");
        given["kind"] = json!("combo");
        let e = s.execute("chart.insert", given.clone()).unwrap_err().to_string();
        assert!(e.contains(says) && !e.contains("secondary: true"), "{given}: {e}");
    }
}

#[test]
fn a_series_changes_axes_beside_a_type_no_series_changes_to() {
    // Columns beside a stock chart's lines, as a file brings them.
    let mut s = Session::new();
    s.new_workbook();
    let values = json!([
        ["Day", "Volume", "High", "Low", "Close"],
        ["Mon", 100, 4, 1, 2],
        ["Tue", 200, 5, 2, 3],
        ["Wed", 150, 6, 3, 4],
        ["Thu", 120, 5, 3, 4]
    ]);
    s.execute("range.setValues", json!({ "range": "A1", "values": values })).unwrap();
    s.execute("drawing.insert", json!({ "kind": "chart", "range": "A1:E5", "chart": { "kind": "column" } })).unwrap();
    let mut s = filed(&s, |chart| {
        for series in chart.series.iter_mut().skip(1) {
            series.kind = Some(kition_office_core::chart::ChartKind::Other("stockChart".into()));
        }
    });
    change(&mut s, json!({ "seriesFormat": [{ "index": 0, "secondary": true }] })).unwrap();
    let kinds: Vec<Json> = described(&mut saved(&mut s).1)["series"].as_array().unwrap().iter().map(|x| x["secondary"].clone()).collect();
    assert_eq!(kinds, [json!(true), Json::Null, Json::Null, Json::Null]);
    let e = change(&mut s, json!({ "seriesFormat": [{ "index": 0, "kind": "area" }] })).unwrap_err();
    assert!(e.contains("not one a series changes to"), "{e}");
}

#[test]
fn points_on_axes_of_their_own_stand_at_their_x_values() {
    let mut s = Session::new();
    s.new_workbook();
    let values = json!([["", "North", "South"], [1, 1, 30], [2, 2, 20], [10, 3, 10]]);
    s.execute("range.setValues", json!({ "range": "A1", "values": values })).unwrap();
    s.execute("drawing.insert", json!({ "kind": "chart", "range": "A1:C4", "chart": { "kind": "scatter" } })).unwrap();
    let at = |s: &Session, series: usize| -> Vec<f32> {
        let wb = &s.doc().unwrap().wb;
        let chart = &wb.sheets[0].charts[0];
        let data = resolve(wb, 0, chart);
        let color = data.series[series].color;
        let marks = render(chart, &data, 480.0, 300.0, &Approx);
        // The legend's mark is another's shape or stands beside the three.
        let marks = marks.iter().filter_map(|p| match p {
            Prim::Circle { cx, fill, r, .. } if *fill == Some(color) && (*r - 3.5).abs() < 0.01 => Some(*cx),
            _ => None,
        });
        marks.take(3).collect()
    };
    let spaced = |xs: &[f32], wide: f32| (xs.len() == 3) && ((xs[2] - xs[1]) / (xs[1] - xs[0]) - wide).abs() < 0.05;
    // On the main and on the secondary axes, each by its X values.
    change(&mut s, json!({ "seriesFormat": [{ "index": 1, "secondary": true }] })).unwrap();
    for series in [0, 1] {
        assert!(spaced(&at(&s, series), 8.0), "{series}: {:?}", at(&s, series));
    }
    // Beside columns with other axes too; on the columns' axes, at their categories.
    change(&mut s, json!({ "kind": "column", "seriesFormat": [{ "index": 1, "kind": "scatter" }] })).unwrap();
    assert!(spaced(&at(&s, 1), 8.0), "{:?}", at(&s, 1));
    change(&mut s, json!({ "seriesFormat": [{ "index": 1, "secondary": false }] })).unwrap();
    assert!(spaced(&at(&s, 1), 1.0), "{:?}", at(&s, 1));
}

/// The workbook with its chart's part changed by `write`, as another program's file has it, opened.
fn from_file(s: &Session, write: impl Fn(&str) -> String) -> Session {
    use std::io::Write;
    let mut parts = zip::ZipArchive::new(std::io::Cursor::new(kition_sheet_xlsx::write_xlsx(&s.doc().unwrap().wb).unwrap())).unwrap();
    let mut file = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..parts.len() {
        let mut part = parts.by_index(i).unwrap();
        let (name, mut bytes) = (part.name().to_string(), Vec::new());
        part.read_to_end(&mut bytes).unwrap();
        if name == "xl/charts/chart1.xml" {
            let was = String::from_utf8(bytes).unwrap();
            let now = write(&was);
            assert_ne!(now, was);
            bytes = now.into_bytes();
        }
        file.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        file.write_all(&bytes).unwrap();
    }
    let bytes = file.finish().unwrap().into_inner();
    let (wb, _) = kition_sheet_engine::io::open_bytes("k.xlsx", &bytes).unwrap();
    let mut out = Session::new();
    out.add_document(DocState::new(wb, None, "k.xlsx".into()));
    out
}

/// How high the series of the chart stand at each category, from the top of the plot down: of a line its
/// points, of an area its upper edge; and the texts the chart shows.
fn drawn(s: &Session) -> (Vec<Vec<f32>>, Vec<String>) {
    let wb = &s.doc().unwrap().wb;
    let chart = &wb.sheets[0].charts[0];
    let data = resolve(wb, 0, chart);
    let marks = render(chart, &data, 480.0, 300.0, &Approx);
    let heights = |color: [u8; 4]| {
        marks
            .iter()
            .find_map(|p| match p {
                Prim::Line { pts, color: own, .. } if *own == color && pts.len() == 3 => Some(pts.iter().map(|p| p[1]).collect()),
                Prim::Polygon { pts, fill, .. } if *fill == color && pts.len() == 6 => Some(pts.iter().take(3).map(|p| p[1]).collect()),
                _ => None,
            })
            .unwrap_or_default()
    };
    let texts = marks.iter().filter_map(|p| if let Prim::Text { text, .. } = p { Some(text.clone()) } else { None }).collect();
    (data.series.iter().map(|series| heights(series.color)).collect(), texts)
}

/// Lines and areas stacked to 100% (`regressions/issue-percent-stacked-lines`).
#[test]
fn lines_and_areas_stacked_to_100_percent_are_read_drawn_and_saved_so() {
    for (kind, element) in [("line", "lineChart"), ("area", "areaChart")] {
        let stacked = combination(kind, json!([]));
        let percent = |xml: &str| xml.replace("<c:grouping val=\"standard\"/>", "<c:grouping val=\"percentStacked\"/>");
        let mut s = from_file(&stacked, percent);
        let now = described(&mut s);
        assert_eq!((&now["kind"], &now["grouping"]), (&json!(kind), &json!("percentStacked")));
        // North, South and Share are 1, 4, 0.1 on Monday, 2, 3, 0.2 on Tuesday, 3, 2, 0.3 on Wednesday: each
        // stands on the one before, in parts of the day's total.
        let (heights, texts) = drawn(&s);
        let [north, south, share] = &heights[..] else { panic!("{heights:?}") };
        let top = share[0];
        assert!(share.iter().all(|y| (y - top).abs() < 0.01), "{kind}: all of it is 100%: {share:?}");
        let parts = |sums: [f32; 3], ys: &[f32]| -> Vec<f32> { ys.iter().zip(sums).map(|(y, part)| (y - top) / (1.0 - part)).collect() };
        let plot = parts([1.0 / 5.1, 2.0 / 5.2, 3.0 / 5.3], north);
        let under = parts([5.0 / 5.1, 5.0 / 5.2, 5.0 / 5.3], south);
        assert!(plot[0] > 100.0 && plot.iter().chain(&under).all(|height| (height - plot[0]).abs() < 0.5), "{kind}: {plot:?} {under:?}");
        for label in ["0%", "20%", "100%"] {
            assert!(texts.iter().any(|t| t == label), "{kind}: {label} on the axis: {texts:?}");
        }
        // Changed and saved it is what it was, and opened again too.
        change(&mut s, json!({ "title": "Shares" })).unwrap();
        let (xml, mut back) = saved(&mut s);
        assert_eq!(groups(&xml), [format!("{element} percentStacked 1,2 0,1,2")]);
        assert_eq!(described(&mut back), described(&mut s), "{kind}");
        change(&mut back, json!({ "legend": "top" })).unwrap();
        assert_eq!(groups(&saved(&mut back).0), [format!("{element} percentStacked 1,2 0,1,2")]);
    }
}

#[test]
fn a_combination_keeps_its_lines_and_areas_stacked_to_100_percent() {
    for (kind, other, element) in [("line", "area", "lineChart"), ("area", "line", "areaChart")] {
        for secondary in [false, true] {
            let own = json!([{ "index": 1, "kind": kind, "secondary": secondary }, { "index": 2, "kind": kind, "secondary": secondary }]);
            let mut s = from_file(&combination("column", own), |xml| {
                let (before, group) = xml.split_once(&format!("<c:{element}><c:grouping val=\"standard\"/>")).unwrap();
                format!("{before}<c:{element}><c:grouping val=\"percentStacked\"/>{group}")
            });
            let now = described(&mut s);
            for series in [1, 2] {
                let found = (&now["series"][series]["kind"], &now["series"][series]["grouping"]);
                assert_eq!(found, (&json!(kind), &json!("percentStacked")), "{now}");
            }
            let (heights, _) = drawn(&s);
            assert!(heights[2].len() == 3 && heights[2].iter().all(|y| (y - heights[2][0]).abs() < 0.01), "{kind}: {heights:?}");
            let group = format!("{element} percentStacked {} 1,2", if secondary { "3,4" } else { "1,2" });
            change(&mut s, json!({ "title": "Shares" })).unwrap();
            let (xml, mut back) = saved(&mut s);
            assert!(groups(&xml).contains(&group), "{:?}", groups(&xml));
            assert_eq!(described(&mut back), described(&mut s), "{kind}");
            // Another series may change its kind beside them.
            change(&mut back, json!({ "seriesFormat": [{ "index": 0, "kind": other }] })).unwrap();
            assert!(groups(&saved(&mut back).0).contains(&group), "{:?}", groups(&saved(&mut back).0));
        }
    }
}

#[test]
fn a_chart_is_made_of_lines_or_areas_stacked_to_100_percent() {
    let percent = |s: &mut Session, kind: &str, by: &str| {
        let now = described(s);
        assert_eq!((&now["kind"], &now["grouping"]), (&json!(kind), &json!("percentStacked")), "{by}");
        let (xml, mut back) = saved(s);
        assert_eq!(groups(&xml), [format!("{kind}Chart percentStacked 1,2 0,1,2")], "{by}");
        assert_eq!(described(&mut back), now, "{by}");
    };
    for kind in ["line", "area"] {
        let mut s = combination("column", json!([]));
        change(&mut s, json!({ "kind": kind, "grouping": "percentStacked" })).unwrap();
        percent(&mut s, kind, "drawing.chart");
        let mut s = combination(kind, json!([]));
        change(&mut s, json!({ "grouping": "percentStacked" })).unwrap();
        percent(&mut s, kind, "drawing.chart of its grouping alone");
        let mut s = combination("column", json!([]));
        s.execute("chart.changeType", json!({ "kind": kind, "subtype": "stacked100" })).unwrap();
        percent(&mut s, kind, "chart.changeType");
        for (by, params) in [
            ("drawing.insert", json!({ "kind": "chart", "range": "A1:D4", "chart": { "kind": kind, "grouping": "percentStacked" } })),
            ("chart.insert", json!({ "range": "A1:D4", "kind": kind, "subtype": "stacked100" })),
        ] {
            let mut s = Session::new();
            s.new_workbook();
            let values = json!([["Day", "North", "South", "Share"], ["Mon", 1, 4, 0.1], ["Tue", 2, 3, 0.2], ["Wed", 3, 2, 0.3]]);
            s.execute("range.setValues", json!({ "range": "A1", "values": values })).unwrap();
            s.execute(by, params).unwrap();
            percent(&mut s, kind, by);
        }
    }
    // The lines that follow the chart go with it, beside columns of their own.
    let mut s = combination("line", json!([{ "index": 0, "kind": "column", "secondary": true }]));
    change(&mut s, json!({ "grouping": "percentStacked" })).unwrap();
    assert!(groups(&saved(&mut s).0).contains(&"lineChart percentStacked 1,2 1,2".to_string()), "{:?}", groups(&saved(&mut s).0));
    // Areas beside the chart's own type.
    let mut s = combination("column", json!([]));
    let areas: Vec<Json> = [1, 2].iter().map(|i| json!({ "index": i, "kind": "area", "grouping": "percentStacked" })).collect();
    change(&mut s, json!({ "seriesFormat": areas })).unwrap();
    assert!(groups(&saved(&mut s).0).contains(&"areaChart percentStacked 1,2 1,2".to_string()), "{:?}", groups(&saved(&mut s).0));
}

#[test]
fn one_line_of_a_combination_is_stacked_to_100_percent() {
    for (secondary, axes) in [(true, "3,4"), (false, "1,2")] {
        let own = |grouping: Option<&str>| {
            let mut line = json!({ "kind": "line" });
            if secondary {
                line["secondary"] = json!(true);
            }
            if let Some(grouping) = grouping {
                line["grouping"] = json!(grouping);
            }
            line
        };
        let mut line = own(None);
        line["index"] = json!(2);
        kept(
            "column",
            json!([line]),
            json!({ "seriesFormat": [{ "index": 2, "grouping": "percentStacked" }] }),
            json!({ "kind": "column" }),
            [json!({}), json!({}), own(Some("percentStacked"))],
            &["barChart col clustered 1,2 0,1", &format!("lineChart percentStacked {axes} 2")],
        );
    }
}
