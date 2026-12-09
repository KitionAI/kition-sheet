//! Independently rewritten files, derived from blind view rows.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod common;

use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn active_only_property_holds_the_sheet_the_handler_actually_writes() {
    for (command, params, changed) in [("view.gridlines", json!({}), json!({"showGridlines":false}))] {
        for related in [true, false] {
            let f = Fixture::new();
            let basis = f.basis().await;
            let mut change = changed.clone();
            if !related {
                f.colleague(&[
                    ("sheet.activate", json!({"sheet":"Sheet2"})),
                    (command, change.take()),
                    ("sheet.activate", json!({"sheet":"Sheet1"})),
                ]);
            } else {
                f.colleague(&[(command, change)]);
            }
            let before = f.bytes();
            let result = f.run(basis, command, params.clone()).await;
            if related {
                let error = result.expect_err(command);
                assert!(error.to_string().contains("conflict"), "{command}: {error}");
                assert_eq!(f.bytes(), before);
            } else {
                result.unwrap_or_else(|e| panic!("{command} unrelated: {e}"));
            }
            f.shutdown().await;
        }
    }
    // A sheet's page settings are page.pageSetup's; the editor's single settings are not offered to agents.
    let f = Fixture::new();
    f.assert_withheld("page.orientation", json!({"orientation":"landscape"}), Some("page.pageSetup")).await;
    f.assert_withheld("page.headerFooter", json!({"header":"agent"}), Some("page.pageSetup")).await;
    f.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test(flavor = "multi_thread")]
async fn qualified_print_area_holds_the_sheet_selected_by_agent_dispatch() {
    let fixture = Fixture::new();
    fixture.assert_withheld("page.printArea", json!({"range":"Sheet2!C3:D4"}), Some("page.pageSetup")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test(flavor = "multi_thread")]
async fn view_coordinate_parsing_holds_only_the_positions_the_handler_uses() {
    let fixture = Fixture::new();
    fixture.assert_withheld("view.freezeRows", json!({"cell":"D8:E9"}), Some("view.freezePanes")).await;
    fixture.assert_withheld("page.printTitles", json!({"rows":"Sheet2!3:4"}), Some("page.pageSetup")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test(flavor = "multi_thread")]
async fn zero_scroll_freeze_origin_does_not_read_leading_line_geometry() {
    let fixture = Fixture::new();
    fixture.assert_withheld("view.freezeRows", json!({"cell":"A5"}), Some("view.freezePanes")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test(flavor = "multi_thread")]
async fn default_freeze_origin_refuses_a_changed_persisted_origin() {
    let fixture = Fixture::new();
    fixture.assert_withheld("view.freezeRows", json!({"cell":"A6"}), Some("view.freezePanes")).await;
    fixture.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn positional_view_writes_refuse_shifted_addresses_and_allow_other_cells() {
    for (command, params) in [("view.freezePanes", json!({"cell":"C5"}))] {
        for related in [true, false] {
            let f = Fixture::new();
            let basis = f.basis().await;
            if related {
                f.colleague(&[("row.insert", json!({"rows":"2:2"}))]);
            } else {
                f.colleague(&[("cell.set", json!({"cell":"Z20","input":"unrelated"}))]);
            }
            let before = f.bytes();
            let result = f.run(basis, command, params.clone()).await;
            if related {
                let error = result.expect_err(command);
                assert!(error.to_string().contains("conflict"), "{command}: {error}");
                assert_eq!(f.bytes(), before);
            } else {
                result.unwrap_or_else(|e| panic!("{command} unrelated: {e}"));
            }
            f.shutdown().await;
        }
    }
    let f = Fixture::new();
    f.assert_withheld("view.freezeRows", json!({"cell":"C5"}), Some("view.freezePanes")).await;
    f.assert_withheld("page.printArea", json!({"range":"C3:D4"}), Some("page.pageSetup")).await;
    f.assert_withheld("page.printTitles", json!({"rows":"3:4"}), Some("page.pageSetup")).await;
    f.assert_withheld("page.breaks", json!({"cell":"C5"}), Some("page.pageSetup")).await;
    f.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn view_addresses_refuse_a_new_line_at_the_address() {
    for rows in [true, false] {
        let f = Fixture::new();
        let basis = f.basis().await;
        let (insert, key, at, command) =
            if rows { ("row.insert", "rows", "5:5", "view.freezePanes") } else { ("column.insert", "cols", "C:C", "view.freezePanes") };
        f.colleague(&[(insert, json!({(key):at}))]);
        let before = f.bytes();
        let error = f.run(basis, command, json!({"cell":"C5"})).await.expect_err("the address now names a newly inserted line");
        assert!(error.to_string().contains("conflict"), "{error}");
        assert_eq!(f.bytes(), before);
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn view_addresses_allow_a_new_line_after_the_address() {
    for rows in [true, false] {
        let f = Fixture::new();
        let basis = f.basis().await;
        let (insert, key, at, command, freeze) = if rows {
            ("row.insert", "rows", "6:6", "view.freezePanes", json!([4, 2]))
        } else {
            ("column.insert", "cols", "D:D", "view.freezePanes", json!([4, 2]))
        };
        f.colleague(&[(insert, json!({(key):at}))]);
        f.run(basis, command, json!({"cell":"C5"})).await.unwrap_or_else(|error| panic!("the line after the address must not conflict: {error}"));
        let saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
        assert_eq!(saved.inspect().unwrap()["freeze"], freeze);
        f.shutdown().await;
    }
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn fit_width_holds_fit_settings_without_holding_preserved_scale() {
    let fixture = Fixture::new();
    fixture.assert_withheld("page.scaleToFit", json!({"width":2}), Some("page.pageSetup")).await;
    fixture.shutdown().await;
}
