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

#[tokio::test]
async fn an_omitted_shape_id_is_refused_naming_id() {
    // A shape command's object comes from its `id`: without one (and with no shape selected) it is
    // refused, naming `id`, and nothing is written; no "last shape" stands in for it.
    for command in ["chart.shapeOutline", "chart.shapeFill"] {
        for change in
            [("arrange.bringForward", json!({"kind":"shape","id":1,"toFront":true})), ("cell.set", json!({"cell":"A1","input":"unrelated"}))]
        {
            let fixture = Fixture::new();
            fixture.colleague(&shapes());
            let basis = fixture.basis().await;
            fixture.colleague(&[change]);
            let bytes = fixture.bytes();
            let result = fixture.run(basis, command, json!({"kind":"shape","color":{"rgb":"#ABCDEF"}})).await;
            let message = result.as_ref().err().and_then(|error| error["error"]["message"].as_str()).unwrap_or_default().to_owned();
            assert!(message.contains("`id`"), "{command}: {result:?}");
            assert_eq!(fixture.bytes(), bytes, "a refusal leaves the file as it was");
            fixture.shutdown().await;
        }
    }
}

#[tokio::test]
async fn reconnect_holds_the_geometry_that_gives_the_target_site() {
    for related in [true, false] {
        let fixture = Fixture::new();
        fixture.colleague(&shapes());
        fixture
            .colleague(&[("drawing.insert", json!({"kind":"shape","geometry":{"preset":"rect"},"frame":{"x":300,"y":30,"width":80,"height":40}}))]);
        fixture.colleague(&[("drawing.connect", json!({"from":1,"to":2}))]);
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("drawing.format", json!({"id":3,"geometry":{"preset":"triangle"}}))]);
        } else {
            fixture.colleague(&[("cell.set", json!({"cell":"A1","input":"unrelated"}))]);
        }
        let result = fixture.run(basis, "drawing.reconnect", json!({"id":4,"end":"end","to":3,"site":0})).await;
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

#[tokio::test]
async fn theme_font_defaults_hold_the_theme_without_holding_cells() {
    for related in [true, false] {
        let fixture = Fixture::new();
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("theme.fonts", json!({"major":"Kition Serif","minor":"Kition Sans"}))]);
        } else {
            fixture.colleague(&[("cell.set", json!({"cell":"A1","input":"unrelated"}))]);
        }
        let result = fixture.run(basis, "theme.fonts", json!({"major":"Kition Mono"})).await;
        assert_guard(result, related);
        fixture.shutdown().await;
    }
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

#[tokio::test]
async fn checkbox_creation_holds_destination_without_holding_another_sheet() {
    for related in [true, false] {
        let fixture = Fixture::new();
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("cell.set", json!({"cell":"B2","input":"TRUE"}))]);
        } else {
            fixture.colleague(&[("cell.set", json!({"sheet":"Sheet2","cell":"A1","input":"unrelated"}))]);
        }
        let result = fixture.run(basis, "checkbox.insert", json!({"range":"B2"})).await;
        assert_guard(result, related);
        fixture.shutdown().await;
    }
}

#[tokio::test]
async fn an_explicit_shape_id_holds_neither_the_stacking_order_nor_another_shapes_fill() {
    // The shape is named by `id`, so moving another shape in the stack or filling it does not
    // touch what the command read.
    for related in [true, false] {
        let fixture = Fixture::new();
        fixture.colleague(&shapes());
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("arrange.bringForward", json!({"kind":"shape","id":1,"toFront":true}))]);
        } else {
            fixture.colleague(&[("drawing.format", json!({"id":1,"fill":{"color":{"rgb":"#123456"}}}))]);
        }
        let result = fixture.run(basis, "chart.shapeOutline", json!({"id":2,"color":{"rgb":"#ABCDEF"}})).await;
        assert_guard(result, false);
        fixture.shutdown().await;
    }
}

#[tokio::test]
async fn ink_creation_holds_group_ids_used_by_global_id_allocation() {
    for related in [true, false] {
        let fixture = Fixture::new();
        fixture.colleague(&shapes());
        let basis = fixture.basis().await;
        if related {
            fixture.colleague(&[("drawing.group", json!({"ids":["1","2"]}))]);
        } else {
            fixture.colleague(&[("drawing.format", json!({"id":1,"fill":{"color":{"rgb":"#123456"}}}))]);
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

#[tokio::test]
async fn shape_fill_holds_shape_identity_without_holding_the_shapes_text() {
    for explicit in [true, false] {
        for related in [true, false] {
            let fixture = Fixture::new();
            fixture.colleague(&shapes());
            let basis = fixture.basis().await;
            if related {
                fixture.colleague(&[("object.delete", json!({"id":2}))]);
            } else {
                fixture.colleague(&[("drawing.text", json!({"id":2,"text":"unrelated"}))]);
            }
            let mut params = json!({"kind":"shape","color":{"rgb":"#ABCDEF"}});
            if explicit {
                params["id"] = json!(2);
            }
            let result = fixture.run(basis, "chart.shapeFill", params).await;
            if explicit {
                assert_guard(result, related);
            } else {
                // Without `id` no shape is named: refused, naming `id`.
                assert!(result.as_ref().err().and_then(|error| error["error"]["message"].as_str()).is_some_and(|m| m.contains("`id`")), "{result:?}");
            }
            fixture.shutdown().await;
        }
    }
}
