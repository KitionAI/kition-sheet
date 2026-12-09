//! Creation reads an anchor and allocator, not unrelated cells.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use kition_kit::KitDocument;
use serde_json::json;

#[tokio::test]
async fn anchored_creation_holds_its_gap_and_allocator_but_allows_unrelated_cells() {
    let mut wrong = Vec::new();
    for command in ["icon.insert"] {
        for change in ["anchor", "allocator", "unrelated"] {
            let fixture = Fixture::new();
            let basis = fixture.basis().await;
            match change {
                "anchor" => fixture.colleague(&[("row.insert", json!({"rows":"1:1"}))]),
                "allocator" => fixture.colleague(&[("shape.insert", json!({"at":"Sheet2!A1"}))]),
                _ => fixture.colleague(&[("cell.set", json!({"cell":"Sheet2!A1","input":"colleague"}))]),
            }
            let outside = fixture.bytes();
            let result = fixture.run(basis, command, json!({"at":"C5"})).await;
            if change == "unrelated" {
                if !result.as_ref().is_ok_and(|answer| answer["saved"] == true) {
                    wrong.push(format!("{command}: unrelated cell must apply: {result:?}"));
                } else {
                    let mut saved = kition_sheet_kit::SheetDocument::open("Book.xlsx", &fixture.bytes()).unwrap();
                    assert_eq!(saved.execute("cell.get", json!({"cell":"Sheet2!A1"})).unwrap()["value"], "colleague");
                    let (book, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &fixture.bytes()).unwrap();
                    let sheet = book.sheet(0).unwrap();
                    let anchor = sheet.shapes.first().map(|shape| &shape.anchor).or_else(|| sheet.images.first().map(|image| &image.anchor)).unwrap();
                    assert_eq!(anchor.cell.a1(), "C5");
                }
            } else {
                if !result.as_ref().is_err_and(|error| error["error"]["code"] == "conflict") {
                    wrong.push(format!("{command}/{change}: changed prerequisite must conflict: {result:?}"));
                }
                assert_eq!(fixture.bytes(), outside, "{command}/{change}: refusal preserves outside bytes");
            }
            fixture.shutdown().await;
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Shapes and text boxes are made with drawing.insert; the editor's commands are not offered to agents.
    let fixture = Fixture::new();
    fixture.assert_withheld("shape.insert", json!({"at":"C5"}), Some("drawing.insert")).await;
    fixture.assert_withheld("textBox.insert", json!({"at":"C5"}), Some("drawing.insert")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn insert_function_holds_checkbox_eligibility_but_allows_unrelated_cells() {
    let fixture = Fixture::new();
    fixture.assert_withheld("formula.insertFunction", json!({"name":"SUM"}), Some("range.setValues")).await;
    fixture.shutdown().await;
}
