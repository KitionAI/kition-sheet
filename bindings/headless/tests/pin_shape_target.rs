//! A conditional shape target never writes the fallback shape.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod common;

use common::Fixture;
use serde_json::json;

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test(flavor = "multi_thread")]
async fn shape_fill_on_changes_the_named_shape_or_refuses_without_writing() {
    let fixture = Fixture::new();
    fixture.assert_withheld("chart.shapeFill", json!({"kind":"shape","id":"drawing:1","color":{"rgb":"#ABCDEF"}}), Some("drawing.chart")).await;
    fixture.shutdown().await;
}
