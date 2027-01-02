//! Where drawing objects are after a command that moves or sizes them: a chart that is moved keeps its
//! size, an object that starts in a hidden row or column stays there, a chart has one smallest size,
//! and `drawing.transform` answers in the order it was asked.

use std::sync::Arc;

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFklEQVR4nGP4z8DAwMDAxMDAwMDAAAANHQEDasKb6QAAAABJRU5ErkJggg==";

/// A workbook with some cells, whose columns are 48 points wide and whose rows 15 high.
fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let sheet = Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap();
    (sheet.default_col_width, sheet.default_row_height) = (64.0, 20.0);
    s.execute("range.setValues", json!({ "range": "A1:B3", "values": [["Item", "Cost"], ["Rent", 12], ["Food", 4]] })).unwrap();
    s
}

/// A chart, a picture and a shape, each at the cell `at`, 72 by 54 points.
fn placed(s: &mut Session, at: &str) -> [(&'static str, u64); 3] {
    let size = |mut params: Json| {
        (params["at"], params["width"], params["height"]) = (json!(at), json!(72), json!(54));
        params
    };
    let made = |s: &mut Session, command: &str, params: Json| s.execute(command, size(params)).unwrap()["id"].as_u64().unwrap();
    [
        ("chart", made(s, "chart.insert", json!({ "range": "A1:B3", "kind": "column" }))),
        ("image", made(s, "image.insert", json!({ "base64": PNG, "mime": "image/png" }))),
        ("shape", made(s, "shape.insert", json!({ "kind": "rectangle" }))),
    ]
}

fn frame(s: &mut Session, id: u64) -> [f64; 4] {
    let read = s.execute("drawing.describe", json!({ "ids": [id] })).unwrap();
    ["x", "y", "width", "height"].map(|key| read["objects"][0]["frame"][key].as_f64().unwrap())
}

/// A chart, a picture and a shape are each inserted with the placement they are given, and with none
/// that there is not.
#[test]
fn an_object_is_inserted_with_the_placement_it_is_given() {
    let mut s = session();
    let picture = placed(&mut s, "D2")[1].1;
    let media = s.execute("drawing.describe", json!({ "ids": [picture] })).unwrap()["objects"][0]["picture"]["media"].clone();
    let frame_at = json!({ "x": 100, "y": 60, "width": 96, "height": 72 });
    for given in [
        json!({ "kind": "chart", "range": "A1:B3" }),
        json!({ "kind": "picture", "picture": { "media": media } }),
        json!({ "kind": "shape", "geometry": { "preset": "rect" } }),
    ] {
        let insert = |s: &mut Session, mode: Json| {
            let mut params = given.clone();
            (params["frame"], params["placement"]) = (frame_at.clone(), json!({ "kind": "cell", "mode": mode }));
            s.execute("drawing.insert", params)
        };
        for (mode, y) in [("moveAndSize", 75.0), ("moveOnly", 75.0), ("absolute", 60.0)] {
            let id: u64 = insert(&mut s, json!(mode)).unwrap()["id"].as_str().unwrap().parse().unwrap();
            let read = s.execute("drawing.describe", json!({ "ids": [id] })).unwrap();
            assert_eq!(read["objects"][0]["placement"]["mode"], json!(mode), "{given}");
            s.execute("row.insert", json!({ "rows": "1:1" })).unwrap();
            assert_eq!(frame(&mut s, id)[1], y, "{given} {mode} after a row above it");
            s.execute("edit.undo", json!({})).unwrap();
        }
        let count = |s: &Session| {
            let sheet = s.doc().unwrap().wb.sheet(0).unwrap();
            sheet.charts.len() + sheet.images.len() + sheet.shapes.len()
        };
        let before = count(&s);
        for mode in [json!("fixed"), json!(3)] {
            let refused = insert(&mut s, mode.clone()).unwrap_err().to_string();
            assert!(refused.contains("moveAndSize, moveOnly or absolute"), "{given} {mode}: {refused}");
        }
        assert_eq!(count(&s), before, "{given}: nothing is inserted");
    }
}

/// The same workbook, saved as an Excel workbook and opened again.
fn reopened(s: &mut Session) -> Session {
    let file = s.execute("file.saveBytes", json!({ "format": "xlsx" })).unwrap()["base64"].clone();
    let mut back = Session::new();
    back.execute("file.open", json!({ "name": "Back.xlsx", "base64": file })).unwrap();
    back
}

/// An offset to the left of a cell or above it is the place it says: the file has no such offset, and
/// the object came back at the cell's edge, 60 points wide.
#[test]
fn an_object_moved_by_an_offset_keeps_its_size() {
    let mut s = session();
    let objects = placed(&mut s, "B2");
    for (kind, id) in objects {
        assert_eq!(frame(&mut s, id), [48.0, 15.0, 72.0, 54.0], "{kind}");
        s.execute("object.move", json!({ "kind": kind, "id": id, "dx": -12, "dy": -6 })).unwrap();
        assert_eq!(frame(&mut s, id), [36.0, 9.0, 72.0, 54.0], "{kind}");
    }
    s.execute("chart.set", json!({ "chart": objects[0].1, "at": "C3", "dx": 60, "dy": 20 })).unwrap();
    assert_eq!(frame(&mut s, objects[0].1), [156.0, 50.0, 72.0, 54.0], "past the cell's other edges");

    let mut back = reopened(&mut s);
    let read = back.execute("drawing.describe", json!({})).unwrap();
    let frames: Vec<Json> = read["objects"].as_array().unwrap().iter().map(|object| object["frame"].clone()).collect();
    let near = |x: f64, y: f64| {
        let is = |frame: &Json, key: &str, value: f64| (frame[key].as_f64().unwrap() - value).abs() < 0.01;
        frames.iter().any(|frame| is(frame, "x", x) && is(frame, "y", y) && is(frame, "width", 72.0) && is(frame, "height", 54.0))
    };
    assert!(near(36.0, 9.0) && near(156.0, 50.0), "{frames:?}");
    // Nothing is left of the sheet.
    s.execute("object.move", json!({ "kind": "shape", "id": objects[2].1, "at": "A1", "dx": -12, "dy": 3 })).unwrap();
    assert_eq!(frame(&mut s, objects[2].1), [0.0, 3.0, 72.0, 54.0]);
}

/// What changes only the width of an object that starts in a hidden column, or its place down the
/// sheet, leaves it in that column; it went to the next one that was shown.
#[test]
fn an_object_that_starts_in_a_hidden_column_or_row_stays_there() {
    for (hide, show, lines, cell, change) in [
        ("column.hide", "column.show", json!({ "cols": "B" }), "B1", json!({ "width": 90, "y": 30 })),
        ("row.hide", "row.show", json!({ "rows": "2" }), "A2", json!({ "height": 90, "x": 30 })),
    ] {
        let mut s = session();
        let objects = placed(&mut s, cell);
        let before = objects.map(|(_, id)| frame(&mut s, id));
        s.execute(hide, lines.clone()).unwrap();
        for (_, id) in objects {
            s.execute("drawing.transform", json!({ "ids": [id.to_string()], "frame": change })).unwrap();
        }
        s.execute(show, lines).unwrap();
        for ((kind, id), [x, y, width, height]) in objects.into_iter().zip(before) {
            let expected = if hide == "column.hide" { [x, 30.0, 90.0, height] } else { [30.0, y, width, 90.0] };
            assert_eq!(frame(&mut s, id), expected, "{kind} after {hide}");
        }
    }
    // Put at a cell with an offset of nothing, it is in that cell, hidden or not: it went to the next
    // one that was shown.
    for (hide, show, lines) in [("column.hide", "column.show", json!({ "cols": "B" })), ("row.hide", "row.show", json!({ "rows": "2" }))] {
        let mut s = session();
        let objects = placed(&mut s, "D5");
        s.execute(hide, lines.clone()).unwrap();
        for (kind, id) in objects {
            s.execute("object.move", json!({ "kind": kind, "id": id, "at": "B2", "dx": 0, "dy": 0 })).unwrap();
        }
        s.execute(show, lines).unwrap();
        for (kind, id) in objects {
            let sheet = s.doc().unwrap().wb.active().unwrap();
            let (x, y) = (sheet.col_left(1) * 0.75, sheet.row_top(1) * 0.75);
            let at = frame(&mut s, id);
            assert_eq!([at[0], at[1]], [x, y], "{kind} after {hide}");
        }
    }
    // Lined up along their tops, two shapes stay in their columns.
    let mut s = session();
    let shapes = ["B1", "D4"].map(|at| s.execute("shape.insert", json!({ "kind": "rectangle", "at": at })).unwrap()["id"].as_u64().unwrap());
    s.execute("column.hide", json!({ "cols": "B" })).unwrap();
    s.execute("arrange.align", json!({ "ids": shapes, "vertical": "top" })).unwrap();
    s.execute("column.show", json!({ "cols": "B" })).unwrap();
    assert_eq!(shapes.map(|id| frame(&mut s, id)).map(|[x, y, ..]| [x, y]), [[48.0, 0.0], [144.0, 0.0]]);
}

/// A chart is given 20 to 10,000 points by every command, and one that a file has smaller keeps its
/// size until another is given. Moving it made it 15 points wide, and so did asking for less.
#[test]
fn a_chart_has_one_smallest_size() {
    let mut s = session();
    let chart = placed(&mut s, "B2")[0].1;
    let id = chart.to_string();
    let small = json!({ "ids": [id], "frame": { "width": 12 } });
    for (command, params) in [
        ("chart.set", json!({ "chart": chart, "width": 12 })),
        ("object.move", json!({ "kind": "chart", "id": chart, "width": 12 })),
        ("chart.insert", json!({ "range": "A1:B3", "kind": "column", "width": 12 })),
        ("drawing.insert", json!({ "kind": "chart", "range": "A1:B3", "frame": { "x": 0, "y": 0, "width": 12, "height": 90 } })),
        ("drawing.transform", small.clone()),
        ("drawing.transform", json!({ "ids": [id], "frame": { "height": 10_001 } })),
    ] {
        let error = s.execute(command, params).unwrap_err().to_string();
        assert!(error.contains("is points from 20 to 10000"), "{command}: {error}");
    }
    assert_eq!(frame(&mut s, chart), [48.0, 15.0, 72.0, 54.0]);
    assert_eq!(s.doc().unwrap().wb.sheet(0).unwrap().charts.len(), 1, "none is inserted");
    s.execute("drawing.transform", json!({ "ids": [id], "frame": { "width": 20 } })).unwrap();

    Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap().charts[0].anchor.width = 16.0;
    s.execute("drawing.transform", json!({ "ids": [id], "dx": 5 })).unwrap();
    assert_eq!(frame(&mut s, chart), [53.0, 15.0, 12.0, 54.0], "moved, it is as wide as it was");
    s.execute("drawing.transform", json!({ "ids": [id], "frame": { "height": 90 } })).unwrap();
    assert_eq!(frame(&mut s, chart), [53.0, 15.0, 12.0, 90.0]);
    s.execute("drawing.transform", small).unwrap();
}

/// The frames are those of `ids`, in their order: a group's is the group's, a connector's where it
/// went with the shape it is glued to. Shapes came first, then pictures, then charts, a group as its
/// members, and a connector where it had been.
#[test]
fn a_transform_answers_in_the_order_asked() {
    let mut s = session();
    let [(_, chart), (_, picture), (_, shape)] = placed(&mut s, "B2");
    let made = |s: &mut Session, x: f64| {
        let frame = json!({ "x": x, "y": 300, "width": 40, "height": 30 });
        s.execute("drawing.insert", json!({ "geometry": { "preset": "rect" }, "frame": frame })).unwrap()["id"].as_str().unwrap().to_string()
    };
    let (a, b, end) = (made(&mut s, 100.0), made(&mut s, 200.0), made(&mut s, 400.0));
    let group = s.execute("drawing.group", json!({ "ids": [a, b] })).unwrap()["id"].as_str().unwrap().to_string();
    let line = s.execute("drawing.connect", json!({ "from": shape.to_string(), "to": end })).unwrap()["id"].as_str().unwrap().to_string();
    let ids = [chart.to_string(), line, group, picture.to_string(), shape.to_string(), end];
    let answer = s.execute("drawing.transform", json!({ "ids": ids, "dx": 6, "dy": 3 })).unwrap();
    let read = |s: &mut Session, id: &String| s.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0]["frame"].clone();
    let expected: Vec<Json> = ids.iter().map(|id| read(&mut s, id)).collect();
    assert_eq!(answer["frames"], json!(expected));
    assert_eq!(answer["frames"][2]["width"], json!(140.0), "the group as one");
}

/// The eraser takes a stroke where the stroke is drawn: half its width and the eraser's radius from
/// its line, all in points. The width was counted as pixels, three quarters of it.
#[test]
fn the_eraser_reaches_a_stroke_where_it_is_drawn() {
    let mut s = session();
    s.execute("drawing.ink", json!({ "strokes": [{ "points": [[100, 100], [200, 100]], "width": 12 }] })).unwrap();
    let along = |y: f64| json!({ "path": [[140, y], [160, y]], "radius": 3 });
    assert_eq!(s.execute("drawing.erase", along(109.2)).unwrap()["erased"], 0);
    assert_eq!(s.execute("drawing.erase", along(108.8)).unwrap()["erased"], 1);
}

/// An object that is as asked already is no step to undo: a window's OK sends all that it shows.
/// Case: `regressions/issue-no-step-without-a-change`.
#[test]
fn what_is_so_already_is_no_step_to_undo() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "A1:B3", "values": [["Region", "Sales"], ["North", 3], ["South", 4]]})).unwrap();
    s.execute("chart.insert", json!({"kind": "line", "range": "A1:B3"})).unwrap();
    s.execute("shape.insert", json!({"kind": "rectangle", "at": "F2"})).unwrap();
    let objects = s.execute("drawing.describe", json!({})).unwrap()["objects"].as_array().unwrap().clone();
    let id = |kind: &str| objects.iter().find(|object| (object["kind"] == "chart") == (kind == "chart")).unwrap()["id"].clone();
    let steps = |s: &Session| s.doc().unwrap().undo.len();
    let red = json!({"color": {"rgb": "#C00000"}});
    for (command, as_it_is, other) in [
        (
            "drawing.chart",
            json!({"ids": [id("chart")], "seriesFormat": [{"index": 0, "smooth": false}]}),
            json!({"ids": [id("chart")], "title": "Sales by region"}),
        ),
        ("drawing.format", json!({"ids": [id("shape")], "fill": red}), json!({"ids": [id("shape")], "fill": {"none": true}})),
    ] {
        s.execute(command, as_it_is.clone()).unwrap();
        let once = steps(&s);
        let answer = s.execute(command, as_it_is).unwrap();
        assert_eq!((steps(&s), answer["frames"].as_array().unwrap().len()), (once, 1), "{command}: nothing changed");
        s.execute(command, other).unwrap();
        assert_eq!(steps(&s), once + 1, "{command}");
    }
}

/// What runs as one step is taken back by one undo, and nothing of it is left when it fails.
#[test]
fn commands_of_one_step_are_undone_together() {
    let mut s = session();
    let steps = |s: &Session| s.doc().unwrap().undo.len();
    let shapes = |s: &Session| s.doc().unwrap().wb.sheet(0).unwrap().shapes.len();
    let before = steps(&s);
    let line = json!({ "geometry": { "preset": "line" }, "frame": { "x": 10, "y": 10, "width": 50, "height": 0 } });
    let failed = s.one_step("Insert", |s| {
        let id = s.execute("drawing.insert", line.clone())?["id"].clone();
        s.execute("drawing.reconnect", json!({ "ids": [id], "end": "end", "to": "999", "site": 0 }))
    });
    assert!(failed.is_err());
    assert_eq!((steps(&s), shapes(&s)), (before, 0));
    s.one_step("Insert", |s| s.execute("drawing.insert", line.clone()).and_then(|_| s.execute("drawing.insert", line.clone()))).unwrap();
    assert_eq!((steps(&s), shapes(&s)), (before + 1, 2));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!((steps(&s), shapes(&s)), (before, 0));
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(shapes(&s), 2);
}
