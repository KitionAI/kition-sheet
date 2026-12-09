//! Checkbox toggles and direct ink strokes read local primitive inputs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod common;

use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn checkbox_toggle_holds_its_literal_input_and_allows_other_plain_cells() {
    let fixture = Fixture::new();
    fixture.assert_withheld("cell.toggleCheckbox", json!({"cell":"C2"}), Some("range.setValues")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn checkbox_toggle_holds_the_explicit_cells_merge_anchor() {
    let fixture = Fixture::new();
    fixture.assert_withheld("cell.toggleCheckbox", json!({"cell":"C2"}), Some("range.setValues")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn checkbox_toggle_refuses_a_boolean_created_in_an_observed_empty_inherited_checkbox() {
    let fixture = Fixture::new();
    fixture.assert_withheld("cell.toggleCheckbox", json!({"cell":"A20"}), Some("range.setValues")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn direct_ink_holds_anchor_geometry_and_id_allocation_but_keeps_unrelated_changes() {
    let fixture = Fixture::new();
    fixture.assert_withheld("ink.stroke", json!({"points":[[10,10],[40,40]]}), Some("drawing.ink")).await;
    fixture.shutdown().await;
}

#[test]
fn primitive_defaults_follow_the_restored_editor_state_in_the_direct_binding() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("checkbox.insert", json!({"range":"B2:C2"})).unwrap();
    for cell in ["B2", "C2"] {
        doc.execute("cell.set", json!({"cell":cell,"input":"TRUE"})).unwrap();
    }
    doc.execute("select.set", json!({"range":"B2:C2"})).unwrap();
    doc.execute("ink.highlighter", json!({"color":{"rgb":"#336699"},"width":7})).unwrap();
    let personal = doc.editor_state();
    doc.execute("select.set", json!({"range":"D10"})).unwrap();
    doc.execute("ink.pen", json!({"color":{"rgb":"#123456"},"width":2})).unwrap();
    doc.restore_editor_state(&personal).unwrap();
    assert_eq!(doc.editor_state(), personal, "the kit restores selection and current pen without relying on cross-call state");

    let toggle = doc.execute("cell.toggleCheckbox", json!({})).unwrap();
    assert_eq!(toggle["toggled"], 2);
    doc.execute("ink.stroke", json!({"points":[[160,120],[240,160]]})).unwrap();
    let (saved, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    let sheet = saved.sheet(0).unwrap();
    for cell in ["B2", "C2"] {
        assert_eq!(sheet.value(kition_sheet_engine::core::CellRef::parse(cell).unwrap()).display(), "FALSE");
    }
    let shape = sheet.shapes.last().unwrap();
    assert_eq!(serde_json::to_value(&shape.ink[0].color).unwrap(), json!({"rgb": "#336699"}));
    assert_eq!(kition_sheet_engine::cmd::draw::ink_width(shape), 7.0);
    assert_eq!(kition_sheet_engine::cmd::draw::ink_tool(shape), "highlighter");
}
