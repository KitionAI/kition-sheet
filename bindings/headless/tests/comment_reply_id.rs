//! What an agent's comment commands answer: `comment.add` the thread it started and
//! `comment.reply` the reply it wrote, each as `{id}`. An agent that changes "the comment it just
//! wrote", by the answered id or by the step's `$name`, changes its own reply and never the
//! person's comment that started the thread.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod common;

use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const ASKED: &str = "Is this total right?";

/// The workbook with a person's comment on B2, and the id of its thread.
fn asked() -> (Fixture, String) {
    let fixture = Fixture::new();
    fixture.colleague(&[("comment.add", json!({ "cell": "Sheet1!B2", "body": ASKED, "author": "Ann" }))]);
    let thread = threads(&fixture)[0]["id"].as_str().unwrap().to_owned();
    (fixture, thread)
}

/// The saved workbook's threads, read as a person.
fn threads(fixture: &Fixture) -> Value {
    SheetDocument::open("Book.xlsx", &fixture.bytes()).unwrap().execute("comment.list", json!({})).unwrap()
}

/// The texts of the saved workbook's one thread, in order.
fn bodies(fixture: &Fixture) -> Vec<String> {
    let threads = threads(fixture);
    assert_eq!(threads.as_array().map(Vec::len), Some(1), "{threads}");
    threads[0]["comments"].as_array().unwrap().iter().map(|comment| comment["body"].as_str().unwrap().to_owned()).collect()
}

/// An agent's one step: what its command answers.
async fn answer(fixture: &Fixture, command: &str, params: Value) -> Value {
    let basis = fixture.basis().await;
    let ran = fixture.run(basis, command, params).await.unwrap_or_else(|error| panic!("{command}: {error}"));
    ran["completed"][0]["result"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_edits_its_reply_by_the_id_the_reply_answers() {
    let (fixture, thread) = asked();
    let replied = answer(&fixture, "comment.reply", json!({ "id": thread, "body": "Checking" })).await;
    let id = replied["id"].as_str().unwrap_or_else(|| panic!("the reply answers its id: {replied}")).to_owned();
    assert_eq!(replied, json!({ "id": id }), "the reply's id and nothing else");
    assert!(id.starts_with("comment:"), "{replied}");
    assert_eq!(threads(&fixture)[0]["comments"][1]["id"], json!(id), "comment.list names the reply alike");
    answer(&fixture, "comment.edit", json!({ "id": id, "body": "Yes, it is the sum of the rows above" })).await;
    assert_eq!(bodies(&fixture), [ASKED, "Yes, it is the sum of the rows above"], "the person's comment is as they wrote it");
    fixture.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_edits_its_reply_by_the_name_of_the_step() {
    let (fixture, thread) = asked();
    let basis = fixture.basis().await;
    let steps = json!([
        { "command": "comment.reply", "params": { "id": thread, "body": "Checking" }, "as": "answer" },
        { "command": "comment.edit", "params": { "id": "$answer", "body": "Yes, checked" } },
    ]);
    fixture.call("run", json!({ "basis": basis, "steps": steps })).await.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(bodies(&fixture), [ASKED, "Yes, checked"], "the person's comment is as they wrote it");
    fixture.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_new_thread_answers_its_id_alone() {
    let fixture = Fixture::new();
    let added = answer(&fixture, "comment.add", json!({ "cell": "Sheet1!B2", "body": "Is this right?" })).await;
    let id = threads(&fixture)[0]["id"].clone();
    assert!(id.as_str().is_some_and(|id| id.starts_with("thread:")), "{id}");
    assert_eq!(added, json!({ "id": id }), "the thread's id and nothing else");
    // The id is what comment.reply takes.
    answer(&fixture, "comment.reply", json!({ "id": id, "body": "Yes" })).await;
    assert_eq!(bodies(&fixture), ["Is this right?", "Yes"]);
    fixture.shutdown().await;
}
