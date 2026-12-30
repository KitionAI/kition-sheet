//! Drawing coordinates read the sizes behind row/column identities.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

#[tokio::test]
async fn drawing_coordinates_hold_axis_sizes_without_holding_another_sheets_cells() {
    let mut wrong = Vec::new();
    for (command, params) in [
        ("drawing.connect", json!({"from":"drawing:1","to":"drawing:2"})),
        ("drawing.transform", json!({"ids": ["drawing:1"],"dx":20})),
        ("drawing.format", json!({"ids": ["drawing:1"],"fill":{"color":{"rgb":"#123456"}}})),
        ("drawing.text", json!({"ids": ["drawing:1"],"text":{"paragraphs":[{"runs":[{"text":"updated"}]}]}})),
    ] {
        for (size_command, initial, changed) in [
            ("column.setWidth", json!({"cols":"A:A","width":15}), json!({"cols":"A:A","width":22.5})),
            ("row.setHeight", json!({"rows":"1:1","height":18}), json!({"rows":"1:1","height":25.5})),
        ] {
            for related in [true, false] {
                let fixture = Fixture::new();
                fixture.colleague(&[
                    (size_command, initial.clone()),
                    ("drawing.insert", json!({"kind":"shape","frame":{"x":220,"y":100,"width":80,"height":40}})),
                    ("drawing.insert", json!({"kind":"shape","frame":{"x":380,"y":160,"width":80,"height":40}})),
                ]);
                if matches!(command, "drawing.transform" | "drawing.format" | "drawing.text") {
                    fixture.colleague(&[("drawing.connect", json!({"from":"drawing:1","to":"drawing:2"}))]);
                }
                let basis = fixture.basis().await;
                if related {
                    fixture.colleague(&[(size_command, changed.clone())]);
                } else {
                    fixture.colleague(&[("cell.set", json!({"sheet":"Sheet2","cell":"A1","input":"unrelated"}))]);
                }
                let bytes = fixture.bytes();
                let result = fixture.run(basis, command, params.clone()).await;
                if related {
                    if result.as_ref().err().map(|error| &error["error"]["code"]) != Some(&json!("conflict")) {
                        wrong.push(format!("{command}/{size_command}: changed axis size must conflict: {result:?}"));
                    }
                    if fixture.bytes() != bytes {
                        wrong.push(format!("{command}/{size_command}: stale coordinates were followed by a write"));
                    }
                } else if result.as_ref().ok().map(|output| &output["saved"]) != Some(&json!(true)) {
                    wrong.push(format!("{command}/{size_command}: unrelated sheet cells must apply: {result:?}"));
                }
                fixture.shutdown().await;
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let fixture = Fixture::new();
    fixture.assert_withheld("arrange.align", json!({"ids":["drawing:1","drawing:2"],"horizontal":"left"}), Some("drawing.transform")).await;
    fixture.assert_withheld("arrange.group", json!({"ids":["drawing:1","drawing:2"]}), Some("drawing.group")).await;
    fixture.shutdown().await;
}

/// Runs `call` after another writer's `change` of the file that `setup` makes: `lands` is the place it then
/// has to give the drawing, none when the change is of a size the place is measured over, and the call stops.
async fn after_a_change(
    setup: &[(&str, serde_json::Value)],
    call: (&str, serde_json::Value),
    change: (&str, serde_json::Value),
    lands: Option<[f64; 2]>,
) {
    let fixture = Fixture::new();
    fixture.colleague(&[("row.setHeight", json!({"rows":"1:12","height":15})), ("column.setWidth", json!({"cols":"A:H","width":48}))]);
    fixture.colleague(setup);
    let basis = fixture.basis().await;
    fixture.colleague(std::slice::from_ref(&change));
    let bytes = fixture.bytes();
    let result = fixture.run(basis, call.0, call.1.clone()).await;
    match lands {
        None => {
            assert_eq!(result.as_ref().err().map(|error| &error["error"]["code"]), Some(&json!("conflict")), "{call:?} after {change:?}: {result:?}");
            assert_eq!(fixture.bytes(), bytes, "{call:?} after {change:?}");
        }
        Some(place) => {
            assert_eq!(result.as_ref().ok().map(|output| &output["saved"]), Some(&json!(true)), "{call:?} after {change:?}: {result:?}");
            let mut saved = SheetDocument::open("Book.xlsx", &fixture.bytes()).unwrap();
            let read = saved.execute("drawing.describe", json!({"ids":["1"]})).unwrap();
            let frame = &read["objects"][0]["frame"];
            for (field, expected) in ["x", "y"].iter().zip(place) {
                assert!((frame[*field].as_f64().unwrap() - expected).abs() < 0.1, "{call:?} after {change:?}: {frame}");
            }
        }
    }
    fixture.shutdown().await;
}

#[tokio::test]
async fn a_shape_beside_a_connector_holds_the_rows_and_columns_they_are_in() {
    let shape = |x: u32, y: u32| ("drawing.insert", json!({"kind":"shape","frame":{"x":x,"y":y,"width":40,"height":10}}));
    let connected = [shape(10, 5), shape(150, 50), ("drawing.connect", json!({"from":"drawing:1","to":"drawing:2"}))];
    let call = ("drawing.transform", json!({"ids":["drawing:1"],"dx":5}));
    after_a_change(&connected, call.clone(), ("row.setHeight", json!({"rows":"3:3","height":60})), None).await;
    after_a_change(&connected, call.clone(), ("row.setHeight", json!({"rows":"40:40","height":60})), Some([15.0, 5.0])).await;
    after_a_change(&connected, call, ("column.setWidth", json!({"cols":"H:H","width":96})), Some([15.0, 5.0])).await;
}
