//! Stale object reads are exercised through an actual second file writer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use serde_json::json;

fn assert_guard(result: Result<serde_json::Value, serde_json::Value>, related: bool) {
    if related {
        assert_eq!(result.as_ref().err().map(|error| &error["error"]["code"]), Some(&json!("conflict")), "{result:?}");
    } else {
        assert!(result.is_ok(), "{result:?}");
    }
}

fn shapes() -> Vec<(&'static str, serde_json::Value)> {
    vec![
        ("drawing.insert", json!({"kind":"shape","geometry":{"preset":"rect"},"frame":{"x":10,"y":10,"width":80,"height":40}})),
        ("drawing.insert", json!({"kind":"shape","geometry":{"preset":"rect"},"frame":{"x":180,"y":20,"width":80,"height":40}})),
    ]
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn an_omitted_shape_id_is_refused_naming_id() {
    let fixture = Fixture::new();
    fixture.assert_withheld("chart.shapeOutline", json!({"kind":"shape","color":{"rgb":"#ABCDEF"}}), Some("drawing.format")).await;
    fixture.assert_withheld("chart.shapeFill", json!({"kind":"shape","color":{"rgb":"#ABCDEF"}}), Some("drawing.chart")).await;
    fixture.shutdown().await;
}

#[tokio::test]
async fn reconnect_holds_the_geometry_that_gives_the_target_site() {
    for related in [true, false] {
        let fixture = Fixture::new();
        fixture.colleague(&shapes());
        fixture
            .colleague(&[("drawing.insert", json!({"kind":"shape","geometry":{"preset":"rect"},"frame":{"x":300,"y":30,"width":80,"height":40}}))]);
        fixture.colleague(&[("drawing.connect", json!({"from":"drawing:1","to":"drawing:2"}))]);
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("drawing.format", json!({"id":"drawing:3","geometry":{"preset":"triangle"}}))]);
        } else {
            fixture.colleague(&[("cell.set", json!({"cell":"A1","input":"unrelated"}))]);
        }
        let result = fixture.run(basis, "drawing.reconnect", json!({"id":"drawing:4","end":"end","to":"drawing:3","site":0})).await;
        assert_guard(result, related);
        fixture.shutdown().await;
    }
}

#[tokio::test]
async fn hidden_script_metadata_does_not_hold_unrelated_cell_values() {
    for (command, params) in [("script.new", json!({"name":"Work","commands":[]})), ("script.delete", json!({"name":"Existing"}))] {
        for related in [true, false] {
            let fixture = Fixture::new();
            fixture.colleague(&[("script.new", json!({"name":"Existing","commands":[]}))]);
            let basis = fixture.basis().await;
            if related {
                fixture.colleague(&[("script.new", json!({"name":"Colleague","commands":[]}))]);
            } else {
                fixture.colleague(&[("cell.set", json!({"cell":"A1","input":"unrelated"}))]);
            }
            let result = fixture.run(basis, command, params.clone()).await;
            assert_guard(result, related);
            fixture.shutdown().await;
        }
    }
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn theme_font_defaults_hold_the_theme_without_holding_cells() {
    let fixture = Fixture::new();
    fixture.assert_withheld("theme.fonts", json!({"major":"Kition Serif"}), Some("theme.set")).await;
    fixture.shutdown().await;
}

#[tokio::test]
async fn ink_creation_holds_coordinate_geometry_without_holding_cells() {
    for related in [true, false] {
        let fixture = Fixture::new();
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("column.setWidth", json!({"cols":"A:A","width":22.5}))]);
        } else {
            fixture.colleague(&[("cell.set", json!({"cell":"A1","input":"unrelated"}))]);
        }
        let result = fixture
            .run(basis, "drawing.ink", json!({"strokes":[{"points":[[100,100],[140,100]],"color":{"rgb":"#123456"},"width":2,"tool":"pen"}]}))
            .await;
        assert_guard(result, related);
        fixture.shutdown().await;
    }
}

#[tokio::test]
async fn ink_creation_holds_protection_without_holding_another_sheets_cells() {
    let mut wrong = Vec::new();
    for related in [true, false] {
        let fixture = Fixture::new();
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("sheet.protect", json!({}))]);
        } else {
            fixture.colleague(&[("cell.set", json!({"sheet":"Sheet2","cell":"A1","input":"unrelated"}))]);
        }
        let bytes = fixture.bytes();
        let result = fixture
            .run(basis, "drawing.ink", json!({"strokes":[{"points":[[100,100],[140,100]],"color":{"rgb":"#123456"},"width":2,"tool":"pen"}]}))
            .await;
        if related {
            if result.as_ref().err().and_then(|error| error["error"]["code"].as_str()) != Some("conflict") {
                wrong.push(format!("changed protection must conflict before execution: {result:?}"));
            }
            assert_eq!(fixture.bytes(), bytes, "a refused ink write must leave the outside writer's file intact");
        } else if result.as_ref().ok().and_then(|value| value["saved"].as_bool()) != Some(true) {
            wrong.push(format!("unrelated Sheet2 cells must allow ink creation: {result:?}"));
        }
        fixture.shutdown().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn checkbox_creation_holds_destination_without_holding_another_sheet() {
    let fixture = Fixture::new();
    fixture.assert_withheld("checkbox.insert", json!({"range":"B2:B4"}), Some("format.set")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn an_explicit_shape_id_holds_neither_the_stacking_order_nor_another_shapes_fill() {
    let fixture = Fixture::new();
    fixture.assert_withheld("chart.shapeOutline", json!({"kind":"shape","id":"drawing:1","color":{"rgb":"#ABCDEF"}}), Some("drawing.format")).await;
    fixture.shutdown().await;
}

#[tokio::test]
async fn ink_creation_holds_group_ids_used_by_global_id_allocation() {
    for related in [true, false] {
        let fixture = Fixture::new();
        fixture.colleague(&shapes());
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("drawing.group", json!({"ids":["drawing:1","drawing:2"]}))]);
        } else {
            fixture.colleague(&[("drawing.format", json!({"id":"drawing:1","fill":{"color":{"rgb":"#123456"}}}))]);
        }
        let bytes = fixture.bytes();
        let result = fixture
            .run(basis, "drawing.ink", json!({"strokes":[{"points":[[100,100],[140,100]],"color":{"rgb":"#123456"},"width":2,"tool":"pen"}]}))
            .await;
        assert_guard(result, related);
        if related {
            assert_eq!(fixture.bytes(), bytes, "a guard refusal must leave the outside writer's file intact");
        }
        fixture.shutdown().await;
    }
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn shape_fill_holds_shape_identity_without_holding_the_shapes_text() {
    let fixture = Fixture::new();
    fixture.assert_withheld("chart.shapeFill", json!({"kind":"shape","id":"drawing:1","color":{"rgb":"#ABCDEF"}}), Some("drawing.chart")).await;
    fixture.shutdown().await;
}
