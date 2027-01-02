//! `style.add` answers the style's id, which `style.apply` takes as its name: a style the workbook defines goes by its
//! id alone with an agent, and the name it gave was all the answer held. A standard style redefined goes by its name.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod common;

use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// An agent's one step: what its command answers.
async fn answer(fixture: &Fixture, command: &str, params: Value) -> Value {
    let basis = fixture.basis().await;
    let ran = fixture.run(basis, command, params).await.unwrap_or_else(|error| panic!("{command}: {error}"));
    ran["completed"][0]["result"].clone()
}

/// Whether `cell` of the saved workbook is bold.
fn bold(fixture: &Fixture, cell: &str) -> bool {
    let mut doc = SheetDocument::open("Book.xlsx", &fixture.bytes()).unwrap();
    doc.execute("cell.get", json!({ "cell": cell })).unwrap()["style"]["font"]["bold"] == json!(true)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_style_is_applied_by_the_id_it_answers() {
    let fixture = Fixture::new();
    answer(&fixture, "format.set", json!({ "range": "Sheet1!A1", "style": { "font": { "bold": true } } })).await;
    let added = answer(&fixture, "style.add", json!({ "name": "Entry", "fromCell": "Sheet1!A1" })).await;
    let id = added["id"].as_str().unwrap_or_else(|| panic!("the style answers its id: {added}")).to_owned();
    assert!(id.starts_with("style:cell:"), "{added}");
    assert!(!bold(&fixture, "Sheet1!B2"));
    answer(&fixture, "style.apply", json!({ "name": id, "range": "Sheet1!B2" })).await;
    assert!(bold(&fixture, "Sheet1!B2"), "the style's look is on the cell");
    // Defined again, in any case, it is the same style.
    let again = answer(&fixture, "style.add", json!({ "name": "ENTRY", "fromCell": "Sheet1!A2" })).await;
    assert_eq!(again["id"], json!(id), "{again}");
    fixture.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_standard_style_defined_again_goes_by_its_name() {
    let fixture = Fixture::new();
    answer(&fixture, "format.set", json!({ "range": "Sheet1!A1", "style": { "font": { "bold": true } } })).await;
    let added = answer(&fixture, "style.add", json!({ "name": "Good", "fromCell": "Sheet1!A1" })).await;
    assert_eq!(added.get("id"), None, "{added}");
    answer(&fixture, "style.apply", json!({ "name": "Good", "range": "Sheet1!B2" })).await;
    assert!(bold(&fixture, "Sheet1!B2"));
    fixture.shutdown().await;
}
