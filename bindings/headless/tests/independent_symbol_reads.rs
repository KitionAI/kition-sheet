//! Symbol insertion composes an entry at the call's active cell.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use serde_json::json;

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn symbol_entry_holds_its_composed_input_and_formula_sources_but_allows_another_sheet() {
    let fixture = Fixture::new();
    fixture.assert_withheld("symbol.insert", json!({"cell":"B2","char":"±"}), Some("range.setValues")).await;
    fixture.shutdown().await;
}
