//! Each hold reduction pairs an allowed change with a necessary refusal.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
// The native headless fixture deliberately backdates an outside file's mtime.
#[allow(clippy::disallowed_methods)]
mod common;
use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn conflict(result: Result<Value, Value>, before: &[u8], f: &Fixture) {
    let error = result.expect_err("necessary change must refuse");
    assert_eq!(error["error"]["code"], "conflict", "{error}");
    assert!(error.to_string().contains("changed"), "{error}");
    assert_eq!(f.bytes(), before, "refusal must not write");
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn identity_painter_pickup_ignores_deleted_unrelated_objects_but_holds_source_style() {
    let fixture = Fixture::new();
    fixture.assert_withheld("edit.formatPainter", json!({"apply":"C3"}), Some("format.set")).await;
    fixture.shutdown().await;
}

#[tokio::test]
async fn position_anchor_mode_ignores_geometry_but_holds_the_assigned_mode() {
    let mut failures = Vec::new();
    for necessary in [false, true] {
        let f = Fixture::new();
        f.colleague(&[("drawing.insert", json!({"kind":"shape","frame":{"x":20,"y":20,"width":80,"height":40}}))]);
        let basis = f.basis().await;
        f.colleague(&[if necessary {
            ("object.setAnchorMode", json!({"kind":"shape","id":"drawing:1","mode":"moveOnly"}))
        } else {
            ("object.move", json!({"kind":"shape","id":"drawing:1","at":"D8","width":97.5}))
        }]);
        let before = f.bytes();
        let result = f.run(basis, "object.setAnchorMode", json!({"kind":"shape","id":"drawing:1","mode":"absolute"})).await;
        if necessary {
            conflict(result, &before, &f);
        } else if let Err(error) = result {
            failures.push(format!("unrelated geometry refused mode assignment: {error}"));
        } else {
            let (wb, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &f.bytes()).unwrap();
            let anchor = wb.sheets[0].shapes[0].anchor;
            assert_eq!(anchor.cell.a1(), "D8");
            assert_eq!(anchor.width, 130.0);
            assert_eq!(anchor.mode, kition_sheet_engine::model::AnchorMode::Absolute);
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn stored_formula_sources_ignore_formatting_but_hold_values_and_cell_format_queries() {
    let mut failures = Vec::new();
    for (formula, command, params, necessary) in [
        ("=B2*2", "format.numberFormat", json!({"range":"B2","code":"0.00"}), false),
        ("=B2*2", "range.setValues", json!({"range":"B2","values":[["99"]]}), true),
        ("=CELL(\"format\",B2)", "format.numberFormat", json!({"range":"B2","code":"0.00"}), true),
        ("=CELL(\"protect\",B2)", "cell.lock", json!({"range":"B2","locked":false}), true),
    ] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.colleague(&[(command, params)]);
        let before = f.bytes();
        let result = f.run(basis, "range.setValues", json!({"range":"G7","values":[[formula]]})).await;
        if necessary {
            conflict(result, &before, &f);
        } else if let Err(error) = result {
            failures.push(format!("unrelated source formatting refused formula: {error}"));
        } else {
            let mut saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
            assert_eq!(saved.execute("cell.get", json!({"cell":"G7"})).unwrap()["value"], 4.0);
            let (wb, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &f.bytes()).unwrap();
            let at = kition_sheet_engine::core::CellRef::parse("B2").unwrap();
            assert_eq!(wb.styles.get(wb.sheets[0].style_id(at)).num_fmt.as_str(), "0.00");
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
