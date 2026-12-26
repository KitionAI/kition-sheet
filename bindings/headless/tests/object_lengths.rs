//! Where a drawing object is and how large it is are points everywhere an agent sees them: the
//! parameters of the drawing commands, `drawing.describe`, `sheet_query` and the file. The number
//! read is the number written, and a frame given back as it was read changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Read;
use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

struct Workspace {
    kits: KitManager,
    dir: tempfile::TempDir,
}

impl Workspace {
    fn new(book: &[u8]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Book.xlsx"), book).unwrap();
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
        Self { kits, dir }
    }

    async fn call(&self, tool: &str, mut input: Value) -> Value {
        input["path"] = json!("Book.xlsx");
        match tools::call_as(&self.kits, tool, &input, CallOptions::default(), "lengths").await.unwrap() {
            Ok(output) => output.output,
            Err(error) => panic!("{tool} {input}: {}", error.structured()),
        }
    }

    /// One step: what it answered, and the run's receipt.
    async fn step(&self, command: &str, params: Value) -> (Value, Value) {
        let ran = self.call("sheet_run", json!({ "steps": [{ "command": command, "params": params }] })).await;
        (ran["completed"][0]["result"].clone(), ran["changes"].clone())
    }

    /// Every object of the sheet as `drawing.describe` reads it.
    async fn objects(&self) -> Vec<Value> {
        self.step("drawing.describe", json!({})).await.0["objects"].as_array().unwrap().clone()
    }
}

/// A shape, a chart, a picture and a group (a box and a level line under it), some at whole
/// numbers of points, some not.
fn book() -> Vec<u8> {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["Item", "Cost"], ["Rent", 12], ["Food", 4], ["Fuel", 8]] })).unwrap();
    let shape = |frame: Value, preset: &str| json!({ "kind": "shape", "geometry": { "preset": preset }, "frame": frame });
    doc.execute("drawing.insert", shape(json!({ "x": 12, "y": 8, "width": 96, "height": 30 }), "rect")).unwrap();
    doc.execute("drawing.insert", shape(json!({ "x": 33.3, "y": 71.7, "width": 75.4, "height": 41.9 }), "ellipse")).unwrap();
    doc.execute("drawing.insert", json!({ "kind": "chart", "range": "A1:B4", "frame": { "x": 200, "y": 40, "width": 300, "height": 180 } })).unwrap();
    doc.execute("image.insert", json!({ "base64": PNG, "mime": "image/png", "at": "K3", "width": 72, "height": 54 })).unwrap();
    let boxed = doc.execute("drawing.insert", shape(json!({ "x": 40, "y": 300, "width": 80.1, "height": 36.6 }), "rect")).unwrap()["id"].clone();
    let line = doc.execute("drawing.insert", shape(json!({ "x": 40, "y": 360, "width": 120, "height": 0 }), "line")).unwrap()["id"].clone();
    doc.execute("drawing.group", json!({ "ids": [boxed, line] })).unwrap();
    doc.save(None).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frame_read_and_given_back_changes_nothing() {
    let ws = Workspace::new(&book());
    let objects = ws.objects().await;
    let kinds: Vec<&str> = objects.iter().map(|object| object["kind"].as_str().unwrap()).collect();
    for kind in ["shape", "chart", "picture", "group"] {
        assert!(kinds.contains(&kind), "a {kind} among {kinds:?}");
    }
    for object in &objects {
        let (id, frame) = (&object["id"], &object["frame"]);
        // The object model says the same size, and it goes back alone too.
        if object["kind"] != "group" {
            let read = ws.call("sheet_query", json!({ "objects": [id], "fields": ["frame"] })).await;
            let stored = &read["objects"][0]["fields"]["frame"];
            for key in ["width", "height"] {
                let (stored, answered) = (stored[key].as_f64().unwrap(), frame[key].as_f64().unwrap());
                assert!((stored - answered).abs() < 0.0001, "{key} of {object}: {read}");
            }
            let size = json!({ "width": stored["width"], "height": stored["height"] });
            let (_, changes) = ws.step("drawing.transform", json!({ "ids": [id], "frame": size })).await;
            assert_eq!(changes, json!({ "created": [], "changed": [], "moved": [], "deleted": [] }), "{object}");
        }
        let (answer, changes) = ws.step("drawing.transform", json!({ "ids": [id], "frame": frame })).await;
        assert_eq!(changes, json!({ "created": [], "changed": [], "moved": [], "deleted": [] }), "{object}: {answer}");
    }
    assert_eq!(ws.objects().await, objects, "every object reads as before");
    ws.kits.shutdown().await;
}

/// A group 12,072.01 points wide goes back as it was read too: its far member is not carried along by
/// the last digit of a size kept in single precision.
#[tokio::test(flavor = "multi_thread")]
async fn a_wide_groups_frame_given_back_changes_nothing() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let ids = [0.0, 12_000.01].map(|x| {
        let frame = json!({ "x": x, "y": 30, "width": 72, "height": 24 });
        doc.execute("drawing.insert", json!({ "geometry": { "preset": "rect" }, "frame": frame })).unwrap()["id"].clone()
    });
    doc.execute("drawing.group", json!({ "ids": ids })).unwrap();
    let ws = Workspace::new(&doc.save(None).unwrap());
    let objects = ws.objects().await;
    let group = objects.iter().find(|object| object["kind"] == "group").unwrap();
    assert_eq!(group["frame"], json!({ "x": 0.0, "y": 30.0, "width": 12_072.01, "height": 24.0 }));
    let (answer, changes) = ws.step("drawing.transform", json!({ "ids": [group["id"]], "frame": group["frame"] })).await;
    assert_eq!(changes, json!({ "created": [], "changed": [], "moved": [], "deleted": [] }), "{answer}");
    assert_eq!(ws.objects().await, objects);
    ws.kits.shutdown().await;
}

/// The limit of a frame is 158,400 points as they are given and read: an object 120,000 points down a
/// sheet goes back where it was read, and the refusal of one too far says the unit it means.
#[test]
fn a_frames_limit_is_in_points() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let shape = |y: f64| json!({ "geometry": { "preset": "rect" }, "frame": { "x": 24, "y": y, "width": 96, "height": 30 } });
    let id = doc.execute("drawing.insert", shape(120_000.0)).unwrap()["id"].clone();
    let mut frame = doc.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0]["frame"].clone();
    assert_eq!(frame["y"], 120_000.0);
    frame["x"] = json!(48);
    let moved = doc.execute("drawing.transform", json!({ "ids": [id], "frame": frame })).unwrap();
    assert_eq!((&moved["frames"][0]["x"], &moved["frames"][0]["y"]), (&json!(48.0), &json!(120_000.0)));
    for (command, params) in [
        ("drawing.insert", shape(158_401.0)),
        ("drawing.transform", json!({ "ids": [id], "dy": 38_401 })),
        ("drawing.transform", json!({ "ids": [id], "frame": { "y": 158_401 } })),
    ] {
        let error = doc.execute(command, params.clone()).unwrap_err();
        assert!(error.contains("±158400 pt"), "{command} {params}: {error}");
    }
}

/// A stroke goes through every point it is given, far down a sheet too, the pen as hard as it pressed
/// there: read back, done again after an undo, and opened from the file.
#[test]
fn a_stroke_keeps_its_points_and_the_pens_pressure() {
    let points = json!([[10.0, 118_799.0, 0.2], [20.0, 118_801.0, 0.9], [30.0, 118_799.0, 0.5]]);
    let read = |doc: &mut SheetDocument| doc.execute("drawing.describe", json!({})).unwrap()["objects"][0]["ink"][0]["points"].clone();
    let mut doc = SheetDocument::create("Ink.ksheet", 0, 0).unwrap();
    doc.execute("drawing.ink", json!({ "strokes": [{ "points": points }] })).unwrap();
    assert_eq!(read(&mut doc), points);
    doc.execute("edit.undo", json!({})).unwrap();
    assert_eq!(doc.execute("drawing.describe", json!({})).unwrap()["objects"], json!([]));
    doc.execute("edit.redo", json!({})).unwrap();
    assert_eq!(read(&mut doc), points);
    let file = doc.save(Some("Ink.ksheet")).unwrap();
    assert_eq!(read(&mut SheetDocument::open("Ink.ksheet", &file).unwrap()), points);
}

/// A point that is no place on a sheet is named, not left out: the line would go another way.
#[test]
fn a_point_that_is_no_place_is_refused_by_name() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    for points in [json!([[10, 10], [20, 158_401], [30, 10]]), json!([[10, 10], ["20", 10]]), json!([[10, 10], [20]])] {
        let error = doc.execute("drawing.ink", json!({ "strokes": [{ "points": [[1, 1], [2, 2]] }, { "points": points }] })).unwrap_err();
        assert!(error.contains("`strokes[1].points[1]` is no place on a sheet") && error.contains("±158400"), "{points}: {error}");
    }
    assert_eq!(doc.execute("drawing.describe", json!({})).unwrap()["objects"], json!([]), "nothing is drawn");
    let error = doc.execute("drawing.erase", json!({ "path": [[1, 1], [null, 2]] })).unwrap_err();
    assert!(error.contains("`path[1]` is no place on a sheet"), "{error}");
}

/// What is asked for is what is read, to the file's unit (1/12,700 of a point).
#[tokio::test(flavor = "multi_thread")]
async fn a_frame_reads_as_it_was_given() {
    let ws = Workspace::new(&book());
    let given = json!({ "x": 24, "y": 9, "width": 96, "height": 30 });
    for object in ws.objects().await {
        let (answer, changes) = ws.step("drawing.transform", json!({ "ids": [object["id"]], "frame": given })).await;
        assert_ne!(changes, json!({ "created": [], "changed": [], "moved": [], "deleted": [] }), "{object}");
        let (read, _) = ws.step("drawing.describe", json!({ "ids": [object["id"]] })).await;
        let frame = &read["objects"][0]["frame"];
        for key in ["x", "y", "width", "height"] {
            let (asked, is) = (given[key].as_f64().unwrap(), frame[key].as_f64().unwrap());
            assert!((asked - is).abs() < 0.0005, "{key} of {}: asked for {asked}, reads {is}: {answer}", object["kind"]);
        }
    }
    ws.kits.shutdown().await;
}

/// In the file a point is 12,700 of its units: 96 x 30 points are 1,219,200 x 381,000.
#[tokio::test(flavor = "multi_thread")]
async fn a_frame_in_points_is_that_long_in_the_file() {
    let ws = Workspace::new(&SheetDocument::create("Book.xlsx", 0, 0).unwrap().save(None).unwrap());
    let shape = json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 48, "y": 60, "width": 96, "height": 30 } });
    ws.step("drawing.insert", shape).await;
    let mut file = zip::ZipArchive::new(std::fs::File::open(ws.dir.path().join("Book.xlsx")).unwrap()).unwrap();
    let mut drawing = String::new();
    file.by_name("xl/drawings/drawing1.xml").unwrap().read_to_string(&mut drawing).unwrap();
    assert!(drawing.contains(r#"<a:off x="609600" y="762000"/><a:ext cx="1219200" cy="381000"/>"#), "{drawing}");
    ws.kits.shutdown().await;
}
