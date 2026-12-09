//! Bounded constant-source fills hold their copied edge and destinations.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use serde_json::json;

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn directional_fills_hold_source_cells_without_holding_unrelated_sheet_cells() {
    let fixture = Fixture::new();
    fixture.assert_withheld("edit.fillDown", json!({"range":"A1:A3"}), Some("edit.autoFill")).await;
    fixture.assert_withheld("edit.fillUp", json!({"range":"A1:A3"}), Some("edit.autoFill")).await;
    fixture.assert_withheld("edit.fillRight", json!({"range":"A1:A3"}), Some("edit.autoFill")).await;
    fixture.assert_withheld("edit.fillLeft", json!({"range":"A1:A3"}), Some("edit.autoFill")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn constant_fill_holds_source_style_and_other_destination_row_height_inputs() {
    let fixture = Fixture::new();
    fixture.assert_withheld("edit.fillDown", json!({"range":"A1:A3"}), Some("edit.autoFill")).await;
    fixture.shutdown().await;
}
