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
            let sizes = |frame: &Value| (frame["width"].as_f64().unwrap(), frame["height"].as_f64().unwrap());
            assert_eq!(sizes(stored), sizes(frame), "{object}: {read}");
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
