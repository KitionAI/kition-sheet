//! The buttons that arrange selected objects are grey until the right objects are selected, and an object is selected by
//! its id. Front, back, rotate and align used to be offered with nothing selected and then failed for a missing value.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolPointer};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// A new object's id, as the editor names it.
fn insert(doc: &mut SheetDocument, command: &str, params: Value) -> String {
    let made = run(doc, command, params);
    let id = &made["id"];
    id.as_str().map_or_else(|| id.to_string(), str::to_owned)
}

const COMMANDS: [&str; 5] = ["arrange.bringForward", "arrange.sendBackward", "arrange.rotate", "arrange.align", "arrange.group"];

/// Clicks the objects at these points, each after the first with Shift, as a person selects several.
fn click(doc: &mut SheetDocument, points: &[(f64, f64)]) {
    for (index, (x, y)) in points.iter().copied().enumerate() {
        for action in [PointerAction::Down, PointerAction::Up] {
            let mods = ToolMods { shift: index > 0, ..ToolMods::default() };
            doc.pointer(&ToolPointer { action, x, y, mods, pressure: 1.0, zoom: 1.0, button: PointerButton::default(), clicks: 1 }).unwrap();
        }
    }
}

/// The middle of an object on the sheet, whose headings are 46 by 21 pixels.
fn middle(doc: &mut SheetDocument, id: &str) -> (f64, f64) {
    let pixel = 96.0 / 72.0;
    let object = run(doc, "drawing.describe", json!({ "ids": [id] }))["objects"][0].clone();
    let frame = &object["frame"];
    let side = |key: &str| frame[key].as_f64().unwrap_or_else(|| panic!("{key}: {object}"));
    ((side("x") + side("width") / 2.0) * pixel + 46.0, (side("y") + side("height") / 2.0) * pixel + 21.0)
}

/// Which of the commands the editor offers.
fn offered(doc: &SheetDocument) -> Vec<&'static str> {
    let off = doc.disabled_commands();
    COMMANDS.into_iter().filter(|id| !off.iter().any(|command| command == id)).collect()
}

#[test]
fn arranging_is_offered_for_the_objects_it_can_arrange() {
    let mut doc = SheetDocument::create("Objects.xlsx", 0, 0).unwrap();
    run(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Item", "Count"], ["Pens", 4], ["Ink", 2]] }));
    let square = insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "D2" }));
    let circle = insert(&mut doc, "shape.insert", json!({ "kind": "ellipse", "at": "D12" }));
    let chart = insert(&mut doc, "chart.insert", json!({ "range": "A1:B3", "kind": "column", "at": "H2" }));
    run(&mut doc, "select.set", json!({ "range": "A1" }));
    assert_eq!(offered(&doc), [""; 0], "a cell is selected, and no object");

    for (ids, commands) in [
        (vec![&square], vec!["arrange.bringForward", "arrange.sendBackward", "arrange.rotate"]),
        (vec![&square, &circle], COMMANDS.to_vec()),
        // A chart is not turned, and lines up with other charts only.
        (vec![&chart], vec!["arrange.bringForward", "arrange.sendBackward"]),
        (vec![&square, &chart], vec!["arrange.bringForward", "arrange.sendBackward", "arrange.group"]),
    ] {
        let points: Vec<_> = ids.iter().map(|id| middle(&mut doc, id)).collect();
        click(&mut doc, &points);
        assert_eq!(doc.inspect().unwrap()["shapes"], json!(ids));
        assert_eq!(offered(&doc), commands, "{ids:?}");
    }
    // An agent names its objects, so nothing has to be selected for it, nor is a command grey in its list.
    run(&mut doc, "select.set", json!({ "range": "A1" }));
    assert!(doc.agent_commands().iter().filter(|command| COMMANDS.contains(&command.id.as_str())).all(|command| command.enabled));
    run(&mut doc, "arrange.rotate", json!({ "id": square, "flip": "horizontal" }));
}

#[test]
fn an_object_under_another_is_selected_by_its_id() {
    let mut doc = SheetDocument::create("Objects.xlsx", 0, 0).unwrap();
    let under = insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "B2" }));
    insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "B2" }));
    let answer = run(&mut doc, "select.gridPoints", json!({ "id": under }));
    assert_eq!(answer["drawing"].to_string(), under);
    assert_eq!(doc.inspect().unwrap()["shapes"], json!([under]));

    let refused = doc.execute("select.gridPoints", json!({ "id": "999" })).unwrap_err();
    assert!(refused.contains("no drawing object"), "{refused}");
    run(&mut doc, "sheet.insert", json!({ "name": "Other" }));
    assert!(doc.execute("select.gridPoints", json!({ "id": under })).is_err(), "it is on another sheet");
}
