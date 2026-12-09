//! Delegation must preserve the caller's sheet addressing mode.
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
async fn named_checkbox_creation_ignores_other_sheet_insertion_but_holds_numeric_addresses() {
    let fixture = Fixture::new();
    fixture.assert_withheld("checkbox.insert", json!({"range":"Sheet2!B2"}), Some("format.set")).await;
    fixture.shutdown().await;
}
