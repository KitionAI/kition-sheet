//! The buttons that arrange selected objects are grey until objects are selected that they can arrange, and then arrange
//! them: a button that is offered does what it says. Front, back, rotate and align used to be offered with nothing
//! selected, or with a picture or a group, and then failed. An object is selected by its id; a shape in a group is
//! selected with its group, as by a click, and a selected object that is gone takes the keys meant for it with it.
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

/// A picture of one pixel.
const PICTURE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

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

/// Selects the objects by clicks.
fn select(doc: &mut SheetDocument, ids: &[&String]) {
    let points: Vec<_> = ids.iter().map(|id| middle(doc, id)).collect();
    click(doc, &points);
    assert_eq!(doc.inspect().unwrap()["shapes"], json!(ids));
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
    let picture = insert(&mut doc, "image.insert", json!({ "base64": PICTURE, "at": "D22", "width": 60, "height": 45 }));
    let line = insert(&mut doc, "ink.stroke", json!({ "points": [[20, 500], [120, 560], [180, 520]] }));
    run(&mut doc, "select.set", json!({ "range": "A1" }));
    assert_eq!(offered(&doc), [""; 0], "a cell is selected, and no object");

    const ORDER: [&str; 2] = ["arrange.bringForward", "arrange.sendBackward"];
    for (ids, more) in [
        (vec![&square], vec!["arrange.rotate"]),
        (vec![&square, &circle], vec!["arrange.rotate", "arrange.align", "arrange.group"]),
        // A chart, a picture and a pen's stroke are not turned; they line up with their own kind, and a group holds shapes.
        (vec![&chart], vec![]),
        (vec![&picture], vec![]),
        (vec![&line], vec![]),
        (vec![&square, &chart], vec![]),
        (vec![&square, &picture], vec![]),
    ] {
        select(&mut doc, &ids);
        assert_eq!(offered(&doc), [&ORDER[..], &more[..]].concat(), "{ids:?}");
        // One that is offered is done.
        for command in offered(&doc).into_iter().filter(|command| *command != "arrange.align" && *command != "arrange.group") {
            run(&mut doc, command, json!({}));
        }
        assert_eq!(doc.inspect().unwrap()["shapes"], json!(ids), "they stay selected");
    }
    // A group moves as one, and is not turned.
    select(&mut doc, &[&square, &circle]);
    run(&mut doc, "arrange.group", json!({}));
    let group = doc.inspect().unwrap()["shape"].as_str().unwrap().to_owned();
    assert!(![&square, &circle].contains(&&group));
    assert_eq!(offered(&doc), ORDER);

    // An agent names its objects, so nothing has to be selected for it, nor is a command grey in its list.
    run(&mut doc, "select.set", json!({ "range": "A1" }));
    assert!(doc.agent_commands().iter().filter(|command| COMMANDS.contains(&command.id.as_str())).all(|command| command.enabled));
    run(&mut doc, "arrange.rotate", json!({ "id": line, "flip": "horizontal" }));
}

/// The ids of the sheet's objects of one kind, from back to front.
fn order(doc: &mut SheetDocument, kind: &str) -> Vec<String> {
    let pane = run(doc, "arrange.selectionPane", json!({}));
    pane.as_array().unwrap().iter().filter(|object| object["kind"] == kind).map(|object| object["id"].to_string()).collect()
}

#[test]
fn a_picture_and_a_group_are_brought_forward_and_sent_backward() {
    let mut doc = SheetDocument::create("Order.xlsx", 0, 0).unwrap();
    let pictures: Vec<String> =
        ["B2", "B8", "B14"].map(|at| insert(&mut doc, "image.insert", json!({ "base64": PICTURE, "at": at, "width": 60, "height": 45 }))).to_vec();
    let [first, second, third] = [&pictures[0], &pictures[1], &pictures[2]];
    select(&mut doc, &[first]);
    run(&mut doc, "arrange.bringForward", json!({}));
    assert_eq!(order(&mut doc, "image").iter().collect::<Vec<_>>(), [second, first, third]);
    run(&mut doc, "arrange.sendBackward", json!({}));
    assert_eq!(order(&mut doc, "image").iter().collect::<Vec<_>>(), [first, second, third]);

    let shapes: Vec<String> =
        ["F2", "F8", "F14", "F20"].map(|at| insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": at }))).to_vec();
    let group = run(&mut doc, "drawing.group", json!({ "ids": [shapes[0], shapes[1]] }))["id"].as_str().unwrap().to_owned();
    select(&mut doc, &[&group]);
    run(&mut doc, "arrange.bringForward", json!({}));
    assert_eq!(
        order(&mut doc, "shape").iter().collect::<Vec<_>>(),
        [&shapes[2], &shapes[0], &shapes[1], &shapes[3]],
        "over the next shape, its own together"
    );
    run(&mut doc, "arrange.sendBackward", json!({}));
    assert_eq!(order(&mut doc, "shape"), shapes);
    // A shape passes a group as one.
    select(&mut doc, &[&shapes[2]]);
    run(&mut doc, "arrange.sendBackward", json!({}));
    assert_eq!(order(&mut doc, "shape").iter().collect::<Vec<_>>(), [&shapes[2], &shapes[0], &shapes[1], &shapes[3]]);
    // An agent orders a shape among those of its group by its id.
    run(&mut doc, "drawing.arrange", json!({ "ids": [shapes[0]], "order": "front" }));
    assert_eq!(order(&mut doc, "shape").last(), Some(&shapes[0]));
}

#[test]
fn objects_on_a_protected_sheet_are_not_arranged() {
    let mut doc = SheetDocument::create("Protected.xlsx", 0, 0).unwrap();
    let shapes: Vec<String> = ["B2", "D8"].map(|at| insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": at }))).to_vec();
    select(&mut doc, &[&shapes[0], &shapes[1]]);
    run(&mut doc, "sheet.protect", json!({}));
    assert_eq!(offered(&doc), [""; 0]);
    let before = run(&mut doc, "drawing.describe", json!({}));
    let [first, second]: [u32; 2] = [shapes[0].parse().unwrap(), shapes[1].parse().unwrap()];
    for (command, params) in [
        ("arrange.align", json!({ "kind": "shape", "ids": [first, second], "horizontal": "left" })),
        ("arrange.group", json!({ "kind": "shape", "ids": [first, second] })),
        ("arrange.bringForward", json!({ "kind": "shape", "id": first })),
        ("arrange.sendBackward", json!({ "kind": "shape", "id": second })),
        ("arrange.rotate", json!({ "kind": "shape", "id": first })),
        ("drawing.transform", json!({ "ids": [shapes[0]], "dx": 9 })),
    ] {
        let refused = doc.execute(command, params).unwrap_err();
        assert!(refused.contains("protected sheet"), "{command}: {refused}");
    }
    assert_eq!(run(&mut doc, "drawing.describe", json!({})), before);
}

/// The cell under a group of two, chosen in the Selection Pane by one of them.
#[test]
fn a_shape_in_a_group_is_selected_with_it_and_delete_never_reaches_the_cell() {
    let mut doc = SheetDocument::create("Group.xlsx", 0, 0).unwrap();
    run(&mut doc, "cell.set", json!({ "cell": "B2", "input": "7" }));
    let shapes: Vec<String> = ["B2", "B2"].map(|at| insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": at }))).to_vec();
    let group = run(&mut doc, "drawing.group", json!({ "ids": shapes }))["id"].as_str().unwrap().to_owned();
    // The pane lists the group, and says which shapes are in it.
    let pane = run(&mut doc, "arrange.selectionPane", json!({}));
    let listed: Vec<(String, Value)> = pane.as_array().unwrap().iter().map(|object| (object["id"].to_string(), object["group"].clone())).collect();
    let id: Value = serde_json::from_str(&group).unwrap();
    assert_eq!(listed, [(group.clone(), Value::Null), (shapes[0].clone(), id.clone()), (shapes[1].clone(), id)]);

    run(&mut doc, "select.set", json!({ "range": "B2" }));
    run(&mut doc, "select.gridPoints", json!({ "id": shapes[0] }));
    assert_eq!(doc.inspect().unwrap()["shapes"], json!([group]));
    KitTools::key(&mut doc, "Delete", ToolMods::default(), 1.0).unwrap();
    assert_eq!(run(&mut doc, "cell.get", json!({ "cell": "B2" }))["value"], json!(7.0), "the cell under it keeps its number");
    assert_eq!(run(&mut doc, "arrange.selectionPane", json!({})), json!([]), "the group is deleted");
    assert_eq!(doc.inspect().unwrap()["shapes"], json!([]));
}

fn press(doc: &mut SheetDocument, key: &str) {
    KitTools::key(doc, key, ToolMods::default(), 1.0).unwrap();
}

/// What the cell `B2` holds.
fn held(doc: &mut SheetDocument) -> Value {
    run(doc, "cell.get", json!({ "cell": "B2" }))["value"].clone()
}

/// How many notices the person was shown, and the last one.
fn told(doc: &SheetDocument) -> (u64, String) {
    let notice = doc.inspect().unwrap()["notice"].clone();
    (notice["seq"].as_u64().unwrap_or(0), notice["text"].as_str().unwrap_or_default().to_owned())
}

/// Two shapes chosen with Shift over a cell with 7: a key does to both what it does to one, in one undo step, and the
/// next Delete, pressed because it seemed to have left one, is not for the cell.
#[test]
fn a_key_is_for_every_selected_object_and_never_for_the_cell_under_them() {
    let mut doc = SheetDocument::create("Several.xlsx", 0, 0).unwrap();
    run(&mut doc, "cell.set", json!({ "cell": "B2", "input": "7" }));
    run(&mut doc, "select.set", json!({ "range": "B2" }));
    let ids: Vec<String> = ["E2", "E12", "E22"].map(|at| insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": at }))).to_vec();
    let [first, second, third] = [0, 1, 2].map(|at| middle(&mut doc, &ids[at]));
    click(&mut doc, &[first, second]);
    press(&mut doc, "ArrowDown");
    let moved = [0, 1, 2].map(|at| middle(&mut doc, &ids[at]).1);
    assert!(moved[0] > first.1 && (moved[1] - second.1 - (moved[0] - first.1)).abs() < 0.01, "both move: {moved:?}");
    assert!((moved[2] - third.1).abs() < 0.01, "the other stays");

    let left = |doc: &mut SheetDocument| run(doc, "arrange.selectionPane", json!({})).as_array().unwrap().len();
    press(&mut doc, "Delete");
    assert_eq!((left(&mut doc), doc.inspect().unwrap()["shapes"].clone()), (1, json!([])), "both are deleted");
    let before = told(&doc).0;
    for key in ["Delete", "Backspace"] {
        press(&mut doc, key);
        assert_eq!(held(&mut doc), json!(7.0), "{key}");
    }
    let sentence = "No object is selected now. To clear cells, click them first.";
    assert_eq!(told(&doc), (before + 2, sentence.to_owned()));
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!((left(&mut doc), held(&mut doc)), (3, json!(7.0)), "one step brings both back");
    press(&mut doc, "Delete");
    assert_eq!((left(&mut doc), held(&mut doc), told(&doc)), (3, json!(7.0), (before + 3, sentence.to_owned())), "back, and not selected");

    // The cells take the keys again once one is used for them, and typing at once.
    click(&mut doc, &[third]);
    press(&mut doc, "Delete");
    press(&mut doc, "ArrowUp");
    press(&mut doc, "ArrowDown");
    press(&mut doc, "Delete");
    assert_eq!(held(&mut doc), Value::Null);
    click(&mut doc, &[first]);
    press(&mut doc, "Delete");
    KitTools::text(&mut doc, "9", 1.0).unwrap();
    press(&mut doc, "Enter");
    assert_eq!(held(&mut doc), json!(9.0));
}

/// One of two selected objects deleted by someone else: Delete deletes the one there is.
#[test]
fn a_selected_object_that_is_gone_does_not_keep_the_others() {
    let mut doc = SheetDocument::create("Several.xlsx", 0, 0).unwrap();
    let ids: Vec<String> = ["E2", "E12"].map(|at| insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": at }))).to_vec();
    let [first, second] = [0, 1].map(|at| middle(&mut doc, &ids[at]));
    click(&mut doc, &[first, second]);
    deleted_by_another(&mut doc, &ids[1]);
    press(&mut doc, "Delete");
    assert_eq!(run(&mut doc, "arrange.selectionPane", json!({})), json!([]));
}

/// The first of several selected objects deleted, by another editor or an agent in this one: the others stay selected, at
/// once, and Delete deletes them and nothing else.
#[test]
fn the_others_stay_selected_when_the_first_is_deleted_by_someone_else() {
    for by_agent in [false, true] {
        let mut doc = SheetDocument::create("Several.xlsx", 0, 0).unwrap();
        run(&mut doc, "cell.set", json!({ "cell": "B2", "input": "7" }));
        run(&mut doc, "select.set", json!({ "range": "B2" }));
        let ids: Vec<String> = ["E2", "E12", "E22"].map(|at| insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": at }))).to_vec();
        let middles = [0, 1, 2].map(|at| middle(&mut doc, &ids[at]));
        click(&mut doc, &middles);
        assert_eq!(doc.inspect().unwrap()["shapes"], json!(ids));
        if by_agent {
            deleted_by_an_agent(&mut doc, &ids[0]);
        } else {
            deleted_by_another(&mut doc, &ids[0]);
        }
        assert_eq!(doc.inspect().unwrap()["shapes"], json!(ids[1..]), "by an agent: {by_agent}");
        press(&mut doc, "Delete");
        assert_eq!(run(&mut doc, "arrange.selectionPane", json!({})), json!([]), "by an agent: {by_agent}");
        press(&mut doc, "Delete");
        assert_eq!(held(&mut doc), json!(7.0), "by an agent: {by_agent}");
    }
}

/// An object deleted over `B2`, by this person or by someone else, and then `B2` used, which is selected all the time: the
/// keys are for the cells again, whatever way it was used. What is pressed before that is for no cell.
#[test]
fn a_cell_used_after_an_object_went_takes_the_keys_again() {
    type Way = (&'static str, fn(&mut SheetDocument));
    fn escape_from_typing(doc: &mut SheetDocument) {
        assert_eq!(doc.inspect().unwrap()["editing"], json!(true));
        press(doc, "Escape");
    }
    let ways: [Way; 11] = [
        ("text in the formula bar, then its tick", |doc| {
            run(doc, "editor.formula", json!({ "text": "9", "start": 1, "end": 1 }));
            run(doc, "editor.formula", json!({ "text": "9", "enter": "stay" }));
        }),
        ("the formula bar's tick, which brings the text", |doc| {
            run(doc, "editor.formula", json!({ "text": "9", "enter": "stay" }));
        }),
        ("paste", |doc| {
            run(doc, "edit.paste", json!({ "text": "9" }));
        }),
        ("paste special", |doc| {
            run(doc, "edit.copy", json!({}));
            run(doc, "edit.pasteSpecial", json!({ "what": "values" }));
        }),
        ("the Name Box or Go To", |doc| {
            run(doc, "edit.goTo", json!({ "reference": "B2" }));
        }),
        ("find", |doc| {
            assert_eq!(run(doc, "edit.find", json!({ "text": "7" }))["cell"], json!("B2"));
        }),
        ("select", |doc| {
            run(doc, "select.set", json!({ "range": "B2" }));
        }),
        ("a right click", |doc| {
            assert_eq!(run(doc, "editor.contextMenu", json!({ "x": 160, "y": 52 })), json!({ "target": "cell" }));
        }),
        ("a value from the cell's list", |doc| {
            run(doc, "cell.set", json!({ "cell": "B2", "input": "9" }));
        }),
        ("F2", |doc| {
            press(doc, "F2");
            escape_from_typing(doc);
        }),
        ("a double click", |doc| {
            let at = |action, clicks| ToolPointer {
                action,
                x: 160.0,
                y: 52.0,
                mods: ToolMods::default(),
                pressure: 1.0,
                zoom: 1.0,
                button: PointerButton::default(),
                clicks,
            };
            for (action, clicks) in [(PointerAction::Down, 1), (PointerAction::Up, 1), (PointerAction::DoubleClick, 2)] {
                doc.pointer(&at(action, clicks)).unwrap();
            }
            escape_from_typing(doc);
        }),
    ];
    let mut refused = Vec::new();
    for by_another in [false, true] {
        for (way, used) in &ways {
            let case = format!("{way}, deleted by another: {by_another}");
            let mut doc = over_b2(by_another);
            for key in ["Delete", "Delete"] {
                press(&mut doc, key);
                assert_eq!(held(&mut doc), json!(7.0), "{case}: {key} before it");
            }
            used(&mut doc);
            assert_eq!(doc.inspect().unwrap()["active"], json!("B2"), "{case}");
            press(&mut doc, "Delete");
            let cleared = held(&mut doc);
            KitTools::text(&mut doc, "8", 1.0).unwrap();
            press(&mut doc, "Enter");
            if (cleared, held(&mut doc)) != (Value::Null, json!(8.0)) {
                refused.push(case);
            }
        }
    }
    assert!(refused.is_empty(), "the keys are not for the cell after {refused:#?}");
}

/// A word from an input method is typed in the cell after a shape was deleted, and the next Delete is for the next cell.
#[test]
fn a_word_from_an_input_method_after_a_deleted_object_is_a_cell_used() {
    let mut doc = over_b2(false);
    for composed in ["t", "to", "total"] {
        run(&mut doc, "editor.preedit", json!({ "text": composed }));
    }
    KitTools::text(&mut doc, "total", 1.0).unwrap();
    press(&mut doc, "Enter");
    assert_eq!((held(&mut doc), &doc.inspect().unwrap()["active"]), (json!("total"), &json!("B3")));
    press(&mut doc, "Delete");
    assert_eq!(run(&mut doc, "cell.get", json!({ "cell": "B3" }))["value"], Value::Null);
}

/// What asks without using a cell, and undo, leave it as it is: Delete is for no cell.
#[test]
fn what_uses_no_cell_leaves_the_keys_from_it() {
    for by_another in [false, true] {
        let mut doc = over_b2(by_another);
        press(&mut doc, "Delete");
        for (command, params) in [
            ("editor.formula", json!({ "peek": true })),
            ("editor.preedit", json!({ "text": "" })),
            ("cell.get", json!({ "cell": "B2" })),
            ("select.stats", json!({})),
            ("edit.find", json!({ "text": "7", "all": true })),
            ("editor.contextMenu", json!({ "x": -50, "y": -50 })),
            ("edit.undo", json!({})),
        ] {
            let _ = doc.execute(command, params);
            press(&mut doc, "Delete");
            assert_eq!(held(&mut doc), json!(7.0), "after {command}, deleted by another: {by_another}");
        }
    }
}

/// `B2` holds 7, `B3` holds 5, `B2` is selected, and the shape that was selected over it is deleted.
fn over_b2(by_another: bool) -> SheetDocument {
    let mut doc = SheetDocument::create("Used.xlsx", 0, 0).unwrap();
    run(&mut doc, "range.setValues", json!({ "range": "B2", "values": [[7], [5]] }));
    run(&mut doc, "select.set", json!({ "range": "B2" }));
    let shape = insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "E2" }));
    run(&mut doc, "select.gridPoints", json!({ "id": shape }));
    if by_another {
        deleted_by_another(&mut doc, &shape);
    } else {
        press(&mut doc, "Delete");
    }
    assert_eq!(run(&mut doc, "arrange.selectionPane", json!({})), json!([]));
    doc
}

/// An agent in this editor deletes the object `id`, as the editor runs its commands: in a state of their own, and the
/// person's put back after them.
fn deleted_by_an_agent(doc: &mut SheetDocument, id: &str) {
    let state = doc.editor_state();
    doc.execute_as("drawing.delete", json!({ "ids": [format!("drawing:{id}")] }), &kition_sheet_engine::Origin::agent("ada")).unwrap();
    doc.restore_editor_state(&state).unwrap();
}

/// Someone else deletes the object `id`, and this editor takes their change in.
fn deleted_by_another(doc: &mut SheetDocument, id: &str) {
    let mut other = SheetDocument::open_with_kdm_state("Gone.xlsx", &[], &doc.snapshot().unwrap(), &doc.blobs().unwrap()).unwrap();
    run(&mut other, "drawing.delete", json!({ "ids": [id] }));
    let changes = other.export_changes(&doc.version().unwrap()).unwrap();
    doc.import_changes(&changes).unwrap();
}

/// A word typed at an object that someone else deleted goes to no cell, by key or from an input method, whether the
/// object was selected or typed in, and whether another editor or an agent in this one deleted it. The person is told.
#[test]
fn nothing_typed_at_an_object_that_is_gone_goes_to_a_cell() {
    for typing in [false, true] {
        for by_agent in [false, true] {
            let case = format!("typing {typing}, by an agent {by_agent}");
            let mut doc = SheetDocument::create("Gone.xlsx", 0, 0).unwrap();
            run(&mut doc, "cell.set", json!({ "cell": "B2", "input": "7" }));
            run(&mut doc, "select.set", json!({ "range": "B2" }));
            let shape = insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "B2" }));
            run(&mut doc, "select.gridPoints", json!({ "id": shape }));
            if typing {
                KitTools::text(&mut doc, "Su", 1.0).unwrap();
            }
            if by_agent {
                deleted_by_an_agent(&mut doc, &shape);
            } else {
                deleted_by_another(&mut doc, &shape);
            }
            let before = told(&doc).0;
            for letter in ["T", "o", "t", "a", "l"] {
                run(&mut doc, "editor.preedit", json!({ "text": letter }));
                assert_eq!(doc.inspect().unwrap()["editing"], json!(false), "{case}: {letter} composed");
                run(&mut doc, "editor.preedit", json!({ "text": "" }));
                KitTools::text(&mut doc, letter, 1.0).unwrap();
            }
            press(&mut doc, "Backspace");
            press(&mut doc, "Delete");
            let shown = doc.inspect().unwrap();
            assert_eq!((&shown["editing"], &shown["active"], held(&mut doc)), (&json!(false), &json!("B2"), json!(7.0)), "{case}");
            assert_eq!(
                told(&doc),
                (before + 7, "The object you had selected isn't there any more. To type in a cell, click the cell first.".to_owned()),
                "{case}"
            );
            // A cell clicked takes the keys again, and so does one gone to by its name.
            if typing {
                click(&mut doc, &[(160.0, 52.0)]);
            } else {
                run(&mut doc, "edit.goTo", json!({ "reference": "B3" }));
                run(&mut doc, "edit.goTo", json!({ "reference": "B2" }));
            }
            KitTools::text(&mut doc, "8", 1.0).unwrap();
            press(&mut doc, "Enter");
            assert_eq!(held(&mut doc), json!(8.0), "{case}");
        }
    }
}

/// An object another editor deleted: what is pressed next was for it, and does nothing to the cell under it.
#[test]
fn a_key_for_an_object_that_is_gone_does_nothing_to_the_cell() {
    for press in ["Delete", "x", "ArrowDown"] {
        let mut doc = SheetDocument::create("Gone.xlsx", 0, 0).unwrap();
        run(&mut doc, "cell.set", json!({ "cell": "B2", "input": "7" }));
        let shape = insert(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "B2" }));
        run(&mut doc, "select.set", json!({ "range": "B2" }));
        let mut other = SheetDocument::open_with_kdm_state("Gone.xlsx", &[], &doc.snapshot().unwrap(), &doc.blobs().unwrap()).unwrap();
        run(&mut other, "drawing.delete", json!({ "ids": [shape] }));
        run(&mut doc, "select.gridPoints", json!({ "id": shape }));
        let since = doc.version().unwrap();
        let changes = other.export_changes(&since).unwrap();
        doc.import_changes(&changes).unwrap();
        if press.len() == 1 {
            KitTools::text(&mut doc, press, 1.0).unwrap()
        } else {
            KitTools::key(&mut doc, press, ToolMods::default(), 1.0).unwrap()
        };
        let shown = doc.inspect().unwrap();
        assert_eq!((&shown["editing"], &shown["active"], &shown["shapes"]), (&json!(false), &json!("B2"), &json!([])), "{press}");
        assert_eq!(run(&mut doc, "cell.get", json!({ "cell": "B2" }))["value"], json!(7.0), "{press}");
        // The next one is not the cell's either, until the cell is clicked.
        KitTools::key(&mut doc, "Delete", ToolMods::default(), 1.0).unwrap();
        assert_eq!(run(&mut doc, "cell.get", json!({ "cell": "B2" }))["value"], json!(7.0), "{press}");
        click(&mut doc, &[(160.0, 52.0)]);
        KitTools::key(&mut doc, "Delete", ToolMods::default(), 1.0).unwrap();
        assert_eq!(run(&mut doc, "cell.get", json!({ "cell": "B2" }))["value"], Value::Null, "{press}");
    }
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

/// What the editor asks after every step (what is selected, which buttons are grey) does not go through the bytes of a
/// selected picture: with one of 20 MB that took longer than the step.
#[test]
#[allow(clippy::disallowed_methods)] // a native test: the clock is read off wasm
fn a_large_selected_picture_does_not_slow_every_step() {
    use kition_sheet_engine::io::{base64_decode, base64_encode};
    let mut bytes = base64_decode(PICTURE).unwrap();
    bytes.resize(20 << 20, 7);
    let mut doc = SheetDocument::create("Large.xlsx", 0, 0).unwrap();
    let id = insert(&mut doc, "image.insert", json!({ "base64": base64_encode(&bytes), "at": "B2", "width": 60, "height": 45 }));
    run(&mut doc, "select.gridPoints", json!({ "id": id }));
    assert_eq!(doc.inspect().unwrap()["shapes"], json!([id]));
    assert!(!offered(&doc).contains(&"arrange.rotate"), "a picture is not turned");

    // Once through the bytes, as describing the picture goes.
    let begun = std::time::Instant::now();
    run(&mut doc, "drawing.describe", json!({ "ids": [id] }));
    let once = begun.elapsed();
    let begun = std::time::Instant::now();
    for _ in 0..5 {
        doc.inspect().unwrap();
        doc.disabled_commands();
    }
    assert!(begun.elapsed() < once, "five steps took {:?}, the bytes once {once:?}", begun.elapsed());
}
