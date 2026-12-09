//! Object helpers hold their stored inputs without freezing unrelated cells.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use kition_kit::KitDocument;
use serde_json::{Value, json};

#[tokio::test]
async fn custom_view_save_holds_the_zoom_value_it_records() {
    let fixture = Fixture::new();
    let basis = fixture.basis().await;
    fixture.colleague_rewrite(|workbook| workbook.sheet_mut(0).unwrap().zoom = 150);
    let before = fixture.bytes();
    let (workbook, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &before).unwrap();
    assert_eq!(workbook.sheet(0).unwrap().zoom, 150, "fixture must save the outside zoom change");
    let result = fixture.run(basis, "view.customViews", json!({"save":"Work"})).await;
    if result.is_ok() {
        let (saved, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &fixture.bytes()).unwrap();
        eprintln!("custom view after outside zoom change: {:?}", saved.names.iter().find(|name| name.name == "_sc_custom_views"));
    }
    assert_eq!(result.as_ref().err().and_then(|error| error["error"]["code"].as_str()), Some("conflict"), "{result:?}");
    assert_eq!(fixture.bytes(), before);
    fixture.shutdown().await;
}

#[tokio::test]
async fn ink_conversion_holds_the_chosen_stroke_and_last_ink_default() {
    let mut wrong = Vec::new();
    for explicit in [true, false] {
        for change in ["points", "lastInk", "unrelated"] {
            if explicit && change == "lastInk" {
                continue;
            }
            let fixture = Fixture::new();
            fixture.colleague(&[
                ("ink.stroke", json!({"points":[[20,20],[60,60]],"color":{"rgb":"#123456"}})),
                ("shape.insert", json!({"kind":"rectangle","at":"C3"})),
            ]);
            let basis = fixture.basis().await;
            match change {
                "points" => fixture.colleague_rewrite(|workbook| {
                    // Its points (points from its corner): a closed box instead of a stroke.
                    let shape = workbook.sheet_mut(0).unwrap().shapes.first_mut().unwrap();
                    shape.ink[0].points = vec![[0.0, 0.0, 0.5], [30.0, 0.0, 0.5], [30.0, 30.0, 0.5], [0.0, 30.0, 0.5], [0.0, 0.0, 0.5]];
                }),
                "lastInk" => fixture.colleague(&[("ink.stroke", json!({"points":[[100,100],[140,140]]}))]),
                _ => fixture.colleague(&[("cell.set", json!({"sheet":"Sheet2","cell":"A1","input":"unrelated"}))]),
            }
            let before = fixture.bytes();
            let result = fixture.run(basis, "ink.toShape", if explicit { json!({"id":"drawing:1"}) } else { json!({}) }).await;
            if change == "unrelated" {
                if result.is_err() {
                    wrong.push(format!("explicit={explicit}: unrelated cell must allow ink conversion: {result:?}"));
                } else {
                    let (workbook, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &fixture.bytes()).unwrap();
                    assert_ne!(workbook.sheet(0).unwrap().shapes[0].kind, kition_sheet_engine::model::ShapeKind::Ink);
                    assert_eq!(workbook.sheet(1).unwrap().value(kition_sheet_engine::core::CellRef::default()).display(), "unrelated");
                }
            } else {
                if result.as_ref().err().and_then(|error| error["error"]["code"].as_str()) != Some("conflict") {
                    wrong.push(format!("explicit={explicit}, {change}: changed conversion input must conflict: {result:?}"));
                }
                assert_eq!(fixture.bytes(), before);
            }
            fixture.shutdown().await;
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn drawing_transform_holds_the_kind_that_selects_its_supported_operations() {
    let mut wrong = Vec::new();
    for related in [true, false] {
        let fixture = Fixture::new();
        fixture
            .colleague(&[("drawing.insert", json!({"kind":"shape","geometry":{"preset":"rect"},"frame":{"x":100,"y":100,"width":80,"height":40}}))]);
        let basis = fixture.basis().await;
        if related {
            fixture.colleague_rewrite(|workbook| {
                let shape = workbook.sheet_mut(0).unwrap().shapes.first_mut().unwrap();
                shape.kind = kition_sheet_engine::model::ShapeKind::Ink;
                shape.ink = vec![kition_sheet_engine::model::InkStroke {
                    width: 2.0,
                    points: vec![[0.0, 0.0, 0.5], [60.0, 30.0, 0.5]],
                    ..Default::default()
                }];
            });
            let (workbook, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &fixture.bytes()).unwrap();
            assert_eq!(
                workbook.sheet(0).unwrap().shapes[0].kind,
                kition_sheet_engine::model::ShapeKind::Ink,
                "fixture must preserve the outside kind change"
            );
        } else {
            fixture.colleague(&[("cell.set", json!({"sheet":"Sheet2","cell":"A1","input":"unrelated"}))]);
        }
        let bytes = fixture.bytes();
        let result = fixture.run(basis, "drawing.transform", json!({"id":"drawing:1","rotateBy":90})).await;
        if related {
            if result.as_ref().err().and_then(|error| error["error"]["code"].as_str()) != Some("conflict") {
                wrong.push(format!("changed kind must conflict before dispatching its new transform behavior: {result:?}"));
            }
            if fixture.bytes() != bytes {
                wrong.push("changed-kind transform changed the outside writer's file".into());
            }
        } else {
            assert_eq!(
                result.as_ref().ok().and_then(|value| value["saved"].as_bool()),
                Some(true),
                "unrelated cell must allow the valid shape rotation: {result:?}"
            );
        }
        fixture.shutdown().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn object_helper_holds_follow_their_stored_name_theme_or_pane_inputs() {
    let mut wrong = Vec::new();
    let rows: [(&str, Value, Vec<(&str, Value)>, Option<(&str, Value)>); 5] = [
        ("script.record", json!({}), vec![], None),
        ("theme.effects", json!({"name":"Simple"}), vec![], None),
        (
            "formula.watchWindow",
            json!({"add":"A3"}),
            vec![("formula.watchWindow", json!({"add":"A2"}))],
            Some(("formula.watchWindow", json!({"add":"A4"}))),
        ),
        (
            "view.customViews",
            json!({"save":"Work"}),
            vec![("view.customViews", json!({"save":"Existing"}))],
            Some(("view.customViews", json!({"save":"Another"}))),
        ),
        (
            "view.customViews",
            json!({"show":"Existing"}),
            vec![("view.customViews", json!({"save":"Existing"}))],
            Some(("view.customViews", json!({"delete":"Existing"}))),
        ),
    ];
    for (command, params, setup, related_call) in rows {
        for related in [true, false] {
            if related && related_call.is_none() {
                continue;
            }
            let fixture = Fixture::new();
            fixture.colleague(&setup);
            let basis = fixture.basis().await;
            if related {
                let (command, params) = related_call.as_ref().unwrap();
                fixture.colleague(&[(*command, params.clone())]);
            } else {
                fixture.colleague(&[("cell.set", json!({"sheet":"Sheet2","cell":"A1","input":"unrelated"}))]);
            }
            let bytes = fixture.bytes();
            let result = fixture.run(basis, command, params.clone()).await;
            if related {
                if result.as_ref().err().and_then(|error| error["error"]["code"].as_str()) != Some("conflict") {
                    wrong.push(format!("{command} {params}: changed input must conflict: {result:?}"));
                }
                assert_eq!(fixture.bytes(), bytes, "{command}: a conflict must preserve the outside writer's file");
            } else if result.is_err() {
                wrong.push(format!("{command} {params}: unrelated cell must apply: {result:?}"));
            } else {
                let mut after = kition_sheet_kit::SheetDocument::open("Book.xlsx", &fixture.bytes()).unwrap();
                assert_eq!(after.execute("cell.get", json!({"sheet":"Sheet2","cell":"A1"})).unwrap()["value"], "unrelated");
            }
            fixture.shutdown().await;
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let fixture = Fixture::new();
    fixture.assert_withheld("formula.useInFormula", json!({"name":"Revenue"}), Some("range.setValues")).await;
    fixture.assert_withheld("theme.colors", json!({"name":"Meadow"}), Some("theme.set")).await;
    fixture.assert_withheld("view.split", json!({}), Some("view.freezePanes")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn theme_colors_keeps_the_outside_writers_fonts() {
    let fixture = Fixture::new();
    fixture.assert_withheld("theme.colors", json!({"name":"Meadow"}), Some("theme.set")).await;
    fixture.shutdown().await;
}
