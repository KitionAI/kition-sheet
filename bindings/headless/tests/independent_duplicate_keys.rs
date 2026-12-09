//! Table duplicate keys may name columns outside the table.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use serde_json::json;

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn table_duplicate_removal_holds_external_comparison_keys() {
    let fixture = Fixture::new();
    fixture.assert_withheld("table.removeDuplicates", json!({"table":"Sales"}), Some("data.removeDuplicates")).await;
    fixture.shutdown().await;
}
