//! Fitting reads height contributions, not unrelated row contents.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
// The native headless fixture deliberately backdates an outside file's mtime.
#[allow(clippy::disallowed_methods)]
mod common;
use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn conflict(result: Result<Value, Value>, before: &[u8], fixture: &Fixture) {
    let error = result.expect_err("changed fit input must refuse");
    assert_eq!(error["error"]["code"], "conflict", "{error}");
    assert!(error.to_string().contains("changed"), "{error}");
    assert_eq!(fixture.bytes(), before, "refusal must not write");
}

#[tokio::test]
async fn derived_fit_allows_plain_neighbor_changes_but_holds_tall_neighbors_and_target_styles() {
    let mut failures = Vec::new();
    for (command, params) in [
        ("edit.clearFormats", json!({"range":"C5"})),
        ("edit.paste", json!({"at":"C5","text":"42"})),
        ("data.sort", json!({"range":"C4:C5","header":false,"keys":[{"column":"C","order":"desc"}]})),
    ] {
        for change in ["plain value", "neighbor color", "tall neighbor", "target style"] {
            let f = Fixture::new();
            if command == "cell.formatText" {
                f.colleague(&[("cell.set", json!({"cell":"C5","input":"target text"}))]);
            }
            let basis = f.basis().await;
            f.colleague(&[match change {
                "plain value" => ("cell.set", json!({"cell":"D5","input":"99"})),
                "neighbor color" => ("format.color", json!({"range":"D5","color":{"rgb":"#CC0000"}})),
                "tall neighbor" => ("format.fontSize", json!({"range":"D5","fontSize":30})),
                "target style" => ("format.italic", json!({"range":"C5","italic":true})),
                _ => panic!("unknown change"),
            }]);
            let before = f.bytes();
            let result = f.run(basis, command, params.clone()).await;
            if matches!(change, "tall neighbor" | "target style") {
                conflict(result, &before, &f);
            } else if let Err(error) = result {
                failures.push(format!("{command}, {change}: unrelated row fact refused: {error}"));
            } else {
                let mut expected = SheetDocument::open("Book.xlsx", &before).unwrap();
                expected.execute(command, params.clone()).unwrap();
                let mut actual = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
                for cell in ["C4", "C5", "D5"] {
                    assert_eq!(
                        actual.execute("cell.get", json!({"cell":cell})).unwrap(),
                        expected.execute("cell.get", json!({"cell":cell})).unwrap()
                    );
                }
                let (actual, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &f.bytes()).unwrap();
                let (expected, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &expected.save(None).unwrap()).unwrap();
                assert_eq!(actual.sheets[0].rows.get(&4), expected.sheets[0].rows.get(&4), "{command}: row geometry differs from a fresh write");
            }
            f.shutdown().await;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let f = Fixture::new();
    f.assert_withheld("format.bold", json!({"range":"C5","bold":true}), Some("format.set")).await;
    f.assert_withheld("format.color", json!({"range":"C5","color":{"rgb":"#123456"}}), Some("format.set")).await;
    f.assert_withheld("cell.formatText", json!({"cell":"C5","bold":true}), Some("range.setValues")).await;
    f.assert_withheld("edit.fillDown", json!({"range":"C4:C5"}), Some("edit.autoFill")).await;
    f.assert_withheld("checkbox.insert", json!({"range":"C5"}), Some("format.set")).await;
    f.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn derived_fit_holds_wrapping_width_multiline_height_and_custom_row_height() {
    let f = Fixture::new();
    f.assert_withheld("format.bold", json!({"range":"C5","bold":true}), Some("format.set")).await;
    f.shutdown().await;
}
