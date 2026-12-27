//! Deletion holds the thread it names, never what the person selected.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod common;

use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// The id of the thread on `cell` (`Sheet1!B2`), as comment.list gives it.
fn thread(fixture: &Fixture, cell: &str) -> Value {
    let threads = SheetDocument::open("Book.xlsx", &fixture.bytes()).unwrap().execute("comment.list", json!({})).unwrap();
    let found = threads.as_array().into_iter().flatten().find(|thread| thread["anchor"]["label"] == cell);
    found.unwrap_or_else(|| panic!("no thread on {cell}: {threads}"))["id"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_comment_holds_the_supplied_cell_instead_of_the_selection() {
    let mut failures = Vec::new();
    for sheet in ["Sheet1", "Sheet2"] {
        for related in [true, false] {
            let fixture = Fixture::new();
            fixture.colleague(&[
                ("comment.add", json!({"cell":format!("{sheet}!A1"),"body":"selected thread","author":"Owner"})),
                ("comment.add", json!({"cell":format!("{sheet}!B2"),"body":"other thread","author":"Owner"})),
            ]);
            fixture.colleague(&[("select.set", json!({"range":"Sheet1!A1"}))]);
            let basis = fixture.basis().await;
            let changed = format!("{sheet}!{}", if related { "B2" } else { "A1" });
            fixture.colleague(&[("comment.reply", json!({"cell":changed,"body":"colleague reply","author":"Colleague"}))]);
            let before = fixture.bytes();
            let supplied = format!("{sheet}!B2");
            let answer = fixture.run(basis, "comment.delete", json!({"id":thread(&fixture, &supplied)})).await;
            if related {
                if answer.as_ref().is_err_and(|error| error["error"]["code"] == "conflict") {
                    assert_eq!(fixture.bytes(), before, "refusal must preserve the colleague's reply");
                } else {
                    failures.push(format!("named {supplied} thread changed while selection remains A1: {answer:?}"));
                }
            } else if let Err(error) = answer {
                failures.push(format!("selected {sheet}!A1 thread is unrelated to named {supplied}: {error}"));
            } else {
                assert_ne!(fixture.bytes(), before, "allowed deletion must remove the named thread");
            }
            fixture.shutdown().await;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
