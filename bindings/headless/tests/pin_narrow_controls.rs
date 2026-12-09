//! External table keys retain their own coordinate footprint.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
// The native headless fixture deliberately backdates an outside file's mtime.
#[allow(clippy::disallowed_methods)]
mod common;

use common::Fixture;
use serde_json::json;

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn external_duplicate_keys_hold_letter_and_relative_numeric_columns_without_shifting() {
    let fixture = Fixture::new();
    fixture.assert_withheld("table.removeDuplicates", json!({"table":"Sales","columns":["B"]}), Some("data.removeDuplicates")).await;
    fixture.shutdown().await;
}
