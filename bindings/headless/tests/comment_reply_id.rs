//! An agent never replaces a person's comment by naming its thread. `comment.reply` answers the
//! reply it wrote and `comment.add` the thread it started (on a cell that has one it is refused,
//! naming the thread and `comment.reply`), each as `{id}`: an agent that changes "the comment it just
//! wrote", by the answered id or by the step's `$name`, changes its own. `comment.edit` takes a comment's own id:
//! a thread's, which the engine takes for the thread's first comment, is refused with the thread's
//! comments and their writers, and the thread's cell and a comment's place in it are a person's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod common;

use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_engine::Origin;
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
    let added = answer(&fixture, "comment.add", json!({ "anchor": { "label": "Sheet1!B2" }, "body": "Is this right?" })).await;
    let id = threads(&fixture)[0]["id"].clone();
    assert!(id.as_str().is_some_and(|id| id.starts_with("thread:")), "{id}");
    assert_eq!(added, json!({ "id": id }), "the thread's id and nothing else");
    // The id is what comment.reply takes.
    answer(&fixture, "comment.reply", json!({ "id": id, "body": "Yes" })).await;
    assert_eq!(bodies(&fixture), ["Is this right?", "Yes"]);
    fixture.shutdown().await;
}

/// A cell holds one thread. An agent that names an occupied cell is told which thread is there and
/// how to answer in it, and with that answers in it: its text is never put into a thread it did not
/// name.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_comment_on_a_cell_with_a_thread_is_refused_and_told_the_thread() {
    let (fixture, thread) = asked();
    let before = fixture.bytes();
    let taken = json!({ "anchor": { "label": "Sheet1!B2" }, "body": "Checking" });
    let error = fixture.run(fixture.basis().await, "comment.add", taken).await.expect_err("the cell has a thread");
    let message = error["error"]["message"].as_str().unwrap_or_else(|| panic!("{error}"));
    assert!(message.contains(&thread) && message.contains("comment.reply"), "the thread there, and the command that answers in it: {message}");
    assert_eq!(fixture.bytes(), before, "a refused comment changes nothing");
    let replied = answer(&fixture, "comment.reply", json!({ "id": thread, "body": "Checking" })).await;
    let reply = threads(&fixture)[0]["comments"][1]["id"].clone();
    assert!(reply.as_str().is_some_and(|id| id.starts_with("comment:")), "{reply}");
    assert_eq!(replied, json!({ "id": reply }), "the reply's id, not its thread's");
    answer(&fixture, "comment.edit", json!({ "id": reply, "body": "Checked" })).await;
    assert_eq!(bodies(&fixture), [ASKED, "Checked"], "the person's comment is as they wrote it");
    // The same by the step's name.
    let basis = fixture.basis().await;
    let steps = json!([
        { "command": "comment.reply", "params": { "id": thread, "body": "One more" }, "as": "more" },
        { "command": "comment.edit", "params": { "id": "$more", "body": "One more thing" } },
    ]);
    fixture.call("run", json!({ "basis": basis, "steps": steps })).await.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(bodies(&fixture), [ASKED, "Checked", "One more thing"]);
    fixture.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_edits_a_comment_by_its_own_id_and_no_other_way() {
    let (fixture, thread) = asked();
    let replied = answer(&fixture, "comment.reply", json!({ "id": thread, "body": "Checking" })).await;
    let before = fixture.bytes();
    let comments = threads(&fixture)[0]["comments"].clone();
    assert_eq!(comments[0]["name"], json!("Ann"), "{comments}");
    let edited = json!({ "id": thread, "body": "Mine now" });
    let error = fixture.run(fixture.basis().await, "comment.edit", edited).await.expect_err("a thread's id is no comment's");
    let message = error["error"]["message"].as_str().unwrap_or_else(|| panic!("{error}"));
    assert!(message.contains(&thread), "{message}");
    assert!(message.contains(&format!("`{}` by Ann", comments[0]["id"].as_str().unwrap())), "the person's comment, as theirs: {message}");
    assert!(message.contains(&format!("`{}` by ", replied["id"].as_str().unwrap())), "the agent's reply: {message}");
    assert_eq!(fixture.bytes(), before, "a refused edit changes nothing");
    // Nor by the thread's cell, nor by a comment's place in it.
    let reply = replied["id"].clone();
    for (kept, params) in [
        ("`cell`", json!({ "cell": "Sheet1!B2", "body": "Mine now" })),
        ("`cell`", json!({ "id": reply, "cell": "Sheet1!B2", "body": "Mine now" })),
        ("`comment`", json!({ "id": thread, "comment": "0", "body": "Mine now" })),
        ("`comment`", json!({ "id": thread, "comment": reply, "body": "Mine now" })),
        ("`id`", json!({ "body": "Mine now" })),
    ] {
        let error = fixture.run(fixture.basis().await, "comment.edit", params.clone()).await.expect_err("only a comment's id names it");
        let message = error["error"]["message"].as_str().unwrap_or_else(|| panic!("{error}"));
        assert!(message.contains(kept) && message.contains("`id`"), "{params}: {message}");
        assert_eq!(fixture.bytes(), before, "{params}: a refused edit changes nothing");
    }
    assert_eq!(bodies(&fixture), [ASKED, "Checking"]);
    fixture.shutdown().await;
}

/// The agent's catalogue says what an agent's call answers and takes; a person's keeps its own
/// words, and a person's edit by the thread's id, or by its cell, is as it was.
#[test]
fn the_agents_catalogue_says_which_id_each_comment_command_answers_and_takes() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let agents = doc.agent_commands();
    let find = |id: &str| agents.iter().find(|command| command.id == id).unwrap_or_else(|| panic!("{id} is offered"));
    for (command, says) in [("comment.add", ["`thread:…`", "`comment:…`"]), ("comment.reply", ["`comment:…`", "reply's own id"])] {
        let description = &find(command).description;
        assert!(says.iter().all(|word| description.contains(word)), "{command}: {description}");
    }
    let id = find("comment.edit").schema.as_ref().unwrap()["id"]["description"].as_str().unwrap().to_owned();
    assert!(id.contains("`comment:…`") && id.contains("a thread's id is refused"), "{id}");
    let edit = find("comment.edit");
    let mut params: Vec<&str> = edit.schema.as_ref().unwrap().as_object().unwrap().keys().map(String::as_str).collect();
    params.sort_unstable();
    assert_eq!(params, ["body", "id", "mentions"]);
    assert!(["body", "id"].iter().all(|name| edit.schema.as_ref().unwrap()[*name]["required"] == json!(true)), "{:?}", edit.schema);
    assert!(edit.targets.is_none() && edit.reads.is_empty(), "it acts on the comment `id` names, not on the selection");
    // An id that names nothing is refused, saying where the comments' ids are.
    let unknown = doc.execute_as("comment.edit", json!({ "id": "thread:none", "body": "x" }), &Origin::agent("agent:test")).unwrap_err();
    assert!(unknown.contains("`thread:none`") && unknown.contains("comment.list"), "{unknown}");
    let added = doc.execute("comment.add", json!({ "cell": "B2", "body": ASKED })).unwrap();
    doc.execute("comment.edit", json!({ "id": added["id"], "body": "Is it?" })).unwrap();
    doc.execute("comment.edit", json!({ "cell": "B2", "comment": "0", "body": "Is it right?" })).unwrap();
    assert_eq!(doc.execute("comment.list", json!({})).unwrap()[0]["comments"][0]["body"], json!("Is it right?"));
}
