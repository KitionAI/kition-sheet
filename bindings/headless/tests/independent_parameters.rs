//! Similarly named parameters have different object-resolution roles.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use serde_json::json;

#[tokio::test]
async fn drawing_frames_accept_the_objects_used_by_the_engine() {
    for command in ["drawing.insert", "drawing.transform"] {
        let fixture = Fixture::new();
        fixture.colleague(&[("drawing.insert", json!({"kind":"shape","frame":{"x":10,"y":20,"width":80,"height":40}}))]);
        let basis = fixture.basis().await;
        let mut params = json!({"frame":{"x":120,"y":80,"width":100,"height":60}});
        if command == "drawing.transform" {
            params["ids"] = json!(["drawing:1"]);
        } else {
            params["kind"] = json!("shape");
        }
        let answer = fixture.run(basis, command, params).await;
        assert!(answer.as_ref().is_ok_and(|value| value["saved"] == true), "{command} frame object: {answer:?}");
        fixture.shutdown().await;
    }
}

/// CSV is imported by `data.fromTextCsv` (its text, or a file in the workspace the host lends,
/// one way per thing 2026-12-09); `data.getData` is the editor's, refused naming it, and the file
/// is as it was.
#[tokio::test]
async fn file_import_commands_keep_their_disabled_result_and_do_not_write() {
    for name in ["Imported", "Sheet2"] {
        let fixture = Fixture::new();
        let basis = fixture.basis().await;
        let answer = fixture.run(basis, "data.fromTextCsv", json!({"sheet":name,"text":"Name,Value\nOne,1"})).await;
        assert!(answer.as_ref().is_ok_and(|value| value["saved"] == true), "data.fromTextCsv {name}: {answer:?}");
        fixture.shutdown().await;
        let fixture = Fixture::new();
        fixture.assert_withheld("data.getData", json!({"sheet":name,"text":"[{\"Name\":\"One\",\"Value\":1}]"}), Some("data.fromTextCsv")).await;
        fixture.shutdown().await;
    }
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn arrange_group_ids_follow_kind_for_chart_and_image_anchors() {
    let fixture = Fixture::new();
    fixture.assert_withheld("arrange.group", json!({"kind":"chart","ids":["drawing:1","drawing:2"]}), Some("drawing.group")).await;
    fixture.shutdown().await;
}
