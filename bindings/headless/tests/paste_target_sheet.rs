//! A paste holds what is on the sheet its cell names, whichever sheet the workbook opens on.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
// The native headless fixture deliberately backdates an outside file's mtime.
#[allow(clippy::disallowed_methods)]
mod common;
use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

fn on_sheet2(bytes: &[u8], cell: &str) -> serde_json::Value {
    let mut doc = SheetDocument::open("Book.xlsx", bytes).unwrap();
    doc.execute("cell.get", json!({"cell": format!("Sheet2!{cell}")})).unwrap()["value"].clone()
}

#[tokio::test]
async fn a_paste_holds_the_cells_of_the_sheet_it_names() {
    for (change, params, refused) in [
        ("range.setValues", json!({"range":"Sheet2!B7","values":[["99"]]}), true),
        ("sheet.rename", json!({"sheet":"Sheet2","name":"Later"}), true),
        ("range.setValues", json!({"range":"Sheet1!B7","values":[["99"]]}), false),
    ] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.colleague(&[(change, params.clone())]);
        let before = f.bytes();
        let ran = f.run(basis, "edit.paste", json!({"at":"Sheet2!B7","text":"42"})).await;
        if refused {
            assert!(ran.is_err(), "{change} {params}: {ran:?}");
            assert_eq!(f.bytes(), before);
        } else {
            ran.unwrap_or_else(|e| panic!("{change} {params}: {e}"));
            assert_eq!(on_sheet2(&f.bytes(), "B7"), json!(42.0));
        }
        f.shutdown().await;
    }
}
