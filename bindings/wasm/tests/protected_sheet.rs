//! What a person does on a protected sheet that the protection refuses is refused aloud and at once: the line between two
//! headings, the first key in a locked cell, Delete. Each used to do nothing, without a word; the dragged line stayed on
//! the sheet until the pointer moved, and what was typed went away at Enter.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolOverlay, ToolPointer, ToolResponse};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const HEADER_W: f64 = 46.0;
const HEADER_H: f64 = 21.0;
const COL: f64 = kition_sheet_engine::model::DEFAULT_COL_WIDTH as f64;
const ROW: f64 = kition_sheet_engine::model::DEFAULT_ROW_HEIGHT as f64;

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// A sheet with a name in A1 (locked, as cells are) and a number in B1, which may be changed; `may` is what the protection lets be done.
fn sheet(may: Value) -> SheetDocument {
    let mut doc = SheetDocument::create("Protected.xlsx", 0, 0).unwrap();
    run(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Name", 5]] }));
    run(&mut doc, "format.set", json!({ "range": "B1", "style": { "protection": { "locked": false, "hidden": false } } }));
    run(&mut doc, "select.set", json!({ "range": "A1" }));
    run(&mut doc, "sheet.protect", may);
    doc
}

fn pointer(doc: &mut SheetDocument, action: PointerAction, x: f64, y: f64) -> ToolResponse {
    doc.pointer(&ToolPointer { action, x, y, mods: ToolMods::default(), pressure: 1.0, zoom: 1.0, button: PointerButton::default(), clicks: 1 })
        .expect("a refusal is told to the person, not given to the canvas, which drops it")
}

/// Text typed in the grid.
fn typed(doc: &mut SheetDocument, text: &str) -> ToolResponse {
    KitTools::text(doc, text, 1.0).unwrap()
}

/// What the person was told since `before`, and the number of the last notice.
fn told(doc: &SheetDocument, before: u64) -> Option<String> {
    let notice = doc.inspect().unwrap()["notice"].clone();
    (notice["seq"].as_u64().unwrap_or(0) > before).then(|| notice["text"].as_str().unwrap_or_default().to_owned())
}

fn notices(doc: &SheetDocument) -> u64 {
    doc.inspect().unwrap()["notice"]["seq"].as_u64().unwrap_or(0)
}

/// Does `act` and answers what the person was told for it, which must be one notice about the protection.
fn refused(doc: &mut SheetDocument, what: &str, act: impl FnOnce(&mut SheetDocument)) {
    let before = notices(doc);
    act(doc);
    let words = told(doc, before).unwrap_or_else(|| panic!("{what}: nothing was said"));
    assert!(words.contains("protected sheet"), "{what}: {words}");
    assert_eq!(notices(doc), before + 1, "{what}: said once");
    assert_eq!(doc.inspect().unwrap()["editing"], json!(false), "{what}: no cell is being typed");
}

fn value(doc: &mut SheetDocument, cell: &str) -> Value {
    run(doc, "cell.get", json!({ "cell": cell }))["value"].clone()
}

/// Presses the line `from` and drops it at `to`; answers what shows after the release.
fn drag(doc: &mut SheetDocument, from: (f64, f64), to: (f64, f64)) -> ToolResponse {
    pointer(doc, PointerAction::Down, from.0, from.1);
    let during = pointer(doc, PointerAction::Drag, to.0, to.1);
    assert!(has_guide(&during), "a guide line shows while the line is dragged");
    pointer(doc, PointerAction::Up, to.0, to.1)
}

fn has_guide(response: &ToolResponse) -> bool {
    response.overlays.iter().any(|overlay| matches!(overlay, ToolOverlay::Path { dashed: true, .. }))
}

#[test]
fn a_line_dragged_on_a_protected_sheet_is_refused_aloud_and_its_guide_goes() {
    let mut doc = sheet(json!({}));
    let size = (doc.width(), doc.height());
    for (what, from, to) in [
        ("a column's edge", (HEADER_W + COL, HEADER_H / 2.0), (HEADER_W + COL + 60.0, HEADER_H / 2.0)),
        ("a row's edge", (HEADER_W / 2.0, HEADER_H + ROW), (HEADER_W / 2.0, HEADER_H + ROW + 40.0)),
    ] {
        refused(&mut doc, what, |doc| {
            let after = drag(doc, from, to);
            assert!(!has_guide(&after), "{what}: the guide line goes with the release");
        });
        refused(&mut doc, what, |doc| {
            pointer(doc, PointerAction::DoubleClick, from.0, from.1);
        });
    }
    assert_eq!((doc.width(), doc.height()), size);

    // What the protection lets be done is done, and says nothing.
    let mut doc = sheet(json!({ "formatColumns": true }));
    let (width, before) = (doc.width(), notices(&doc));
    drag(&mut doc, (HEADER_W + COL, HEADER_H / 2.0), (HEADER_W + COL + 60.0, HEADER_H / 2.0));
    assert_eq!((doc.width(), told(&doc, before)), (width + 60, None));
    refused(&mut doc, "a row's edge", |doc| {
        drag(doc, (HEADER_W / 2.0, HEADER_H + ROW), (HEADER_W / 2.0, HEADER_H + ROW + 40.0));
    });
}

#[test]
fn the_first_key_in_a_locked_cell_says_so() {
    let mut doc = sheet(json!({}));
    let a1 = (HEADER_W + COL / 2.0, HEADER_H + ROW / 2.0);
    refused(&mut doc, "a letter typed", |doc| {
        typed(doc, "x");
    });
    refused(&mut doc, "F2", |doc| {
        doc.key("F2", ToolMods::default(), 1.0).unwrap();
    });
    refused(&mut doc, "a double-click", |doc| {
        pointer(doc, PointerAction::DoubleClick, a1.0, a1.1);
    });
    refused(&mut doc, "typing in the formula bar", |doc| {
        run(doc, "editor.formula", json!({ "text": "Name 2" }));
    });
    refused(&mut doc, "a date typed for the person", |doc| {
        run(doc, "editor.insertText", json!({ "text": "2027/1/1" }));
    });
    // An input method: the first of a composition is refused, once for all of it and the text chosen.
    refused(&mut doc, "a composition", |doc| {
        for text in ["n", "ni", "nih"] {
            assert_eq!(run(doc, "editor.preedit", json!({ "text": text })), json!({ "editing": false }));
        }
        typed(doc, "hello");
    });
    refused(&mut doc, "a composition after it", |doc| {
        run(doc, "editor.preedit", json!({ "text": "n" }));
        run(doc, "editor.preedit", json!({ "text": "" }));
    });
    assert_eq!(value(&mut doc, "A1"), json!("Name"));

    // An unlocked cell of the sheet is typed in, without a word.
    run(&mut doc, "select.set", json!({ "range": "B1" }));
    let before = notices(&doc);
    typed(&mut doc, "7");
    doc.key("Enter", ToolMods::default(), 1.0).unwrap();
    assert_eq!((value(&mut doc, "B1").as_f64(), told(&doc, before)), (Some(7.0), None));
}

#[test]
fn delete_on_a_locked_cell_says_so() {
    let mut doc = sheet(json!({}));
    for key in ["Delete", "Backspace"] {
        refused(&mut doc, key, |doc| {
            doc.key(key, ToolMods::default(), 1.0).unwrap();
        });
    }
    assert_eq!(value(&mut doc, "A1"), json!("Name"));
    run(&mut doc, "select.set", json!({ "range": "B1" }));
    doc.key("Delete", ToolMods::default(), 1.0).unwrap();
    assert_eq!(value(&mut doc, "B1"), json!(null));
}

#[test]
fn a_menu_greys_what_the_protection_refuses_and_nothing_else() {
    let rows = ["row.setHeight", "row.autofitHeight", "row.hide", "row.show"];
    let columns = ["column.setWidth", "column.autofitWidth", "column.setDefaultWidth", "column.hide", "column.show"];
    let others = ["row.insert", "row.delete", "column.insert", "column.delete", "format.set", "edit.clearContents"];
    let off = |doc: &SheetDocument, id: &str| doc.disabled_commands().iter().any(|command| command == id);
    let all = || rows.iter().chain(&columns).chain(&others);

    let mut doc = sheet(json!({}));
    for id in all() {
        assert!(off(&doc, id), "{id} is refused on the protected sheet");
    }
    // B1 may be cleared, so the menu offers it there.
    run(&mut doc, "select.set", json!({ "range": "B1" }));
    assert!(!off(&doc, "edit.clearContents"));
    // An agent's list greys none of them, and a call that is refused is told why.
    assert!(doc.agent_commands().iter().filter(|command| all().any(|id| *id == command.id)).all(|command| command.enabled));
    assert!(doc.execute("row.hide", json!({ "rows": "2:2" })).unwrap_err().contains("protected sheet"));
    run(&mut doc, "sheet.unprotect", json!({}));
    for id in all() {
        assert!(!off(&doc, id), "{id} on a sheet without protection");
    }

    let mut doc = sheet(json!({ "formatRows": true, "insertColumns": true, "formatCells": true }));
    run(&mut doc, "select.set", json!({ "range": "1:1" }));
    for id in rows.iter().chain(&["column.insert", "format.set"]) {
        assert!(!off(&doc, id), "the protection lets {id}");
    }
    for id in columns.iter().chain(&["row.insert", "row.delete", "column.delete", "edit.clearContents"]) {
        assert!(off(&doc, id), "the protection keeps {id}");
    }
    // Another sheet has none.
    run(&mut doc, "sheet.insert", json!({ "name": "Free" }));
    assert!(!off(&doc, "column.hide"));
}
