//! A thread whose cells are deleted stays (KitCommon CM-C4): `comment.list` gives it `orphaned`, its
//! anchor what its cell was called and showed; it is answered, resolved, moved to another cell and
//! deleted by its id. One about a range of which cells are left goes to the first of them, and a
//! note goes with its cell. A comment that opened its thread is deleted alone while others are left.
//! An agent and a host write under ids of their own, and an agent answers a cell's thread by its id.

use kition_sheet_core::CellRef;
use kition_sheet_engine::{Origin, Session};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn at(a1: &str) -> CellRef {
    CellRef::parse(a1).unwrap()
}

/// A workbook whose B4 of `Sheet1` shows 42, with Ann's thread on it that Bo answered.
fn asked() -> (Session, Json) {
    let mut s = Session::new();
    s.new_workbook();
    run(
        &mut s,
        "range.setValues",
        json!({"range": "A1:C6", "values": [
            ["Region", "Sales", "Note"], ["North", 10, "a"], ["South", 20, "b"], ["East", 42, "c"], ["West", 40, "d"], ["Total", 112, "e"]
        ]}),
    );
    let thread = run(&mut s, "comment.add", json!({"cell": "B4", "body": "Is this right?", "author": "Ann"}))["id"].clone();
    run(&mut s, "comment.reply", json!({"id": thread, "body": "Yes", "author": "Bo"}));
    (s, thread)
}

fn threads(s: &mut Session) -> Vec<Json> {
    run(s, "comment.list", json!({})).as_array().cloned().unwrap()
}

fn bodies(thread: &Json) -> Vec<&str> {
    thread["comments"].as_array().unwrap().iter().map(|comment| comment["body"].as_str().unwrap()).collect()
}

#[test]
fn a_thread_stays_when_its_cell_is_deleted_and_an_undo_puts_it_back() {
    let delete: [(&str, Json); 5] = [
        ("row.delete", json!({"rows": "4:4"})),
        ("column.delete", json!({"cols": "B:B"})),
        ("cell.delete", json!({"range": "B4", "shift": "up"})),
        ("cell.delete", json!({"range": "B4", "shift": "left"})),
        ("sheet.delete", json!({"sheet": "Sheet1"})),
    ];
    for (command, params) in delete {
        let (mut s, thread) = asked();
        run(&mut s, "sheet.insert", json!({"name": "Notes"}));
        run(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));
        run(&mut s, "comment.addNote", json!({"cell": "Notes!A1", "body": "A note"}));
        let before = threads(&mut s);
        run(&mut s, command, params.clone());
        let after = threads(&mut s);
        let lost = after.iter().find(|listed| listed["id"] == thread).unwrap_or_else(|| panic!("{command} {params}: the thread went: {after:?}"));
        assert_eq!(lost["orphaned"], json!(true), "{command} {params}");
        assert_eq!(lost["anchor"], json!({"page": "Sheet1", "label": "Sheet1!B4", "quote": "42"}), "{command} {params}");
        assert_eq!(lost["comments"], before.iter().find(|listed| listed["id"] == thread).unwrap()["comments"], "{command} {params}");
        assert!(after.iter().filter(|listed| listed["id"] != thread).all(|listed| listed.get("orphaned").is_none()), "{command} {params}: {after:?}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(threads(&mut s), before, "{command} {params}, undone");
        run(&mut s, "edit.redo", json!({}));
        assert_eq!(threads(&mut s), after, "{command} {params}, redone");
    }
}

#[test]
fn a_thread_stays_when_its_row_repeats_another_and_a_note_goes_with_its_cell() {
    let (mut s, thread) = asked();
    run(&mut s, "range.setValues", json!({"range": "A3:C4", "values": [["South", 20, "b"], ["South", 20, "b"]]}));
    run(&mut s, "comment.addNote", json!({"cell": "A4", "body": "A note"}));
    run(&mut s, "data.removeDuplicates", json!({"range": "A1:C6", "header": true}));
    let after = threads(&mut s);
    assert_eq!(after.len(), 1, "the note went with its cell: {after:?}");
    assert_eq!((&after[0]["id"], &after[0]["orphaned"], &after[0]["anchor"]["quote"]), (&thread, &json!(true), &json!("20")), "{after:?}");
}

#[test]
fn a_thread_without_a_cell_is_answered_resolved_moved_and_deleted_by_its_id() {
    let (mut s, thread) = asked();
    run(&mut s, "row.delete", json!({"rows": "4:4"}));
    run(&mut s, "comment.reply", json!({"id": thread, "body": "It was East's", "author": "Ann"}));
    run(&mut s, "comment.resolve", json!({"id": thread}));
    let lost = threads(&mut s).remove(0);
    assert_eq!((bodies(&lost), &lost["resolved"], &lost["orphaned"]), (vec!["Is this right?", "Yes", "It was East's"], &json!(true), &json!(true)));
    // Nothing to select, and nothing on the cell that has its place now.
    assert_eq!(run(&mut s, "comment.goto", json!({"id": thread})), json!({"id": thread}));
    assert!(s.execute("comment.goto", json!({"cell": "Sheet1!B4"})).is_err());
    let moved = run(&mut s, "comment.move", json!({"id": thread, "anchor": {"label": "Sheet1!A2"}}));
    assert_eq!(moved, json!({"id": thread, "cell": "Sheet1!A2"}), "it keeps its id");
    let listed = threads(&mut s).remove(0);
    assert_eq!(listed["anchor"], json!({"page": "Sheet1", "label": "Sheet1!A2", "quote": "North"}));
    assert!(listed.get("orphaned").is_none(), "{listed}");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(threads(&mut s)[0]["orphaned"], json!(true));
    run(&mut s, "comment.delete", json!({"id": thread}));
    assert!(threads(&mut s).is_empty());
}

#[test]
fn a_thread_about_a_range_goes_to_the_first_of_its_cells_that_are_left() {
    for (command, params, label, cell) in [
        // Its first row, and its first column.
        ("row.delete", json!({"rows": "3:3"}), "Sheet1!B3:C5", "B3"),
        ("column.delete", json!({"cols": "B:B"}), "Sheet1!B3:B6", "B3"),
    ] {
        let (mut s, first) = asked();
        run(&mut s, "comment.delete", json!({"id": first}));
        let thread = run(&mut s, "comment.add", json!({"body": "The block", "author": "Ann", "anchor": {"label": "Sheet1!B3:C6"}}))["id"].clone();
        assert!(s.doc().unwrap().wb.sheets[0].comments.contains_key(&at("B3")));
        run(&mut s, command, params.clone());
        let listed = threads(&mut s).remove(0);
        assert_eq!((&listed["id"], &listed["anchor"]["label"]), (&thread, &json!(label)), "{command}: {listed}");
        assert!(listed.get("orphaned").is_none(), "{command}: {listed}");
        assert!(s.doc().unwrap().wb.sheets[0].comments.contains_key(&at(cell)), "{command}");
    }
}

#[test]
fn the_comment_that_opened_a_thread_is_deleted_alone_while_others_are_left() {
    let (mut s, thread) = asked();
    let comments = threads(&mut s)[0]["comments"].clone();
    run(&mut s, "comment.delete", json!({"id": comments[0]["id"]}));
    let listed = threads(&mut s).remove(0);
    assert_eq!((&listed["id"], &listed["comments"]), (&thread, &json!([comments[1]])), "the answer stays, in the same thread");
    // A thread of its own once saved: the file's first comment is the answer.
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().file_workbook(), "book.xlsx").unwrap();
    let (back, _) = kition_sheet_engine::io::open_bytes("book.xlsx", &bytes).unwrap();
    let held = back.sheets[0].comments.get(&at("B4")).unwrap();
    assert_eq!((held.author.as_str(), held.text.as_str(), held.replies.len()), ("Bo", "Yes", 0));
    // Its last comment takes the thread with it, and an undo brings back all of it.
    run(&mut s, "comment.delete", json!({"id": comments[1]["id"]}));
    assert!(threads(&mut s).is_empty());
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((&threads(&mut s)[0]["id"], &threads(&mut s)[0]["comments"]), (&thread, &comments));
}

/// A `.ksheet` holds a thread without a cell; an `.xlsx` has no place for one, and the KDM state
/// beside it keeps it.
#[test]
fn a_thread_without_a_cell_is_there_when_the_workbook_opens_again() {
    let (mut s, thread) = asked();
    run(&mut s, "row.delete", json!({"rows": "4:4"}));
    let lost = threads(&mut s);
    let mut again = Session::new();
    again.open_ksheet(&s.ksheet_bytes().unwrap()).unwrap();
    assert_eq!(threads(&mut again), lost);

    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().file_workbook(), "Book.xlsx").unwrap();
    let (alone, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &bytes).unwrap();
    assert!(alone.lost_threads.is_empty() && alone.sheets[0].comments.is_empty(), "the file has no place for it");
    let mut beside = Session::new();
    beside.open_with_kdm_state("Book.xlsx", &bytes, &s.snapshot().unwrap(), s.blobs().unwrap()).unwrap();
    let kept = threads(&mut beside);
    assert_eq!((&kept[0]["id"], &kept[0]["orphaned"], bodies(&kept[0])), (&thread, &json!(true), vec!["Is this right?", "Yes"]), "{kept:?}");
}

#[test]
fn an_agent_and_a_host_write_under_ids_of_their_own_and_an_agent_answers_by_id() {
    let (mut s, thread) = asked();
    let agent = Origin::agent("person:local").with_label("helper");
    let refused = s.execute_as("comment.add", json!({"anchor": {"label": "Sheet1!B4"}, "body": "Mine"}), &agent).expect_err("the cell has a thread");
    let refused = refused.to_string();
    assert!(refused.contains(thread.as_str().unwrap()) && refused.contains("comment.reply"), "{refused}");
    let reply = s.execute_as("comment.reply", json!({"id": thread, "body": "Checked"}), &agent).unwrap()["comment"].clone();
    s.execute_as("comment.reply", json!({"id": thread, "body": "Synced"}), &Origin::system("sync")).unwrap();
    let comments = threads(&mut s)[0]["comments"].clone();
    assert_eq!((&comments[2]["id"], &comments[2]["author"]), (&reply, &json!("agent:local")), "{comments}");
    assert_ne!(comments[3]["author"], json!("person:local"), "a host is not the person: {comments}");
    // It changes its own words only.
    let ann = json!({"id": comments[0]["id"], "body": "Not mine"});
    let refused = s.execute_as("comment.edit", ann, &agent).expect_err("Ann's words are hers").to_string();
    assert!(refused.contains("only its author") && refused.contains("comment.reply"), "{refused}");
    s.execute_as("comment.edit", json!({"id": reply, "body": "Checked twice"}), &agent).unwrap();
    // What it does not name is not where the person is.
    run(&mut s, "select.set", json!({"range": "C2"}));
    let sum = s.execute_as("comment.add", json!({"anchor": {"label": "Sheet1!B6"}, "body": "The sum"}), &agent).unwrap();
    assert_eq!(sum["cell"], json!("B6"), "{sum}");
    // The list's `author` finds a thread by any of its comments.
    let by = |s: &mut Session, author: &str| run(s, "comment.list", json!({"author": author})).as_array().map(Vec::len);
    assert_eq!((by(&mut s, "agent:local"), by(&mut s, "Ann"), by(&mut s, "nobody")), (Some(2), Some(1), Some(0)));
    // An undo of the agent's takes back its own words only.
    s.execute_as("edit.undo", json!({}), &agent).unwrap();
    assert_eq!(threads(&mut s).len(), 1);
}

/// What `s`'s workbook holds when it is opened again, from its own file and from its KDM state.
fn opened_again(s: &mut Session) -> Vec<Json> {
    let mut file = Session::new();
    file.open_ksheet(&s.ksheet_bytes().unwrap()).unwrap();
    let held = threads(&mut file);
    let mut stored = Session::new();
    stored.open_snapshot(&s.snapshot().unwrap(), s.blobs().unwrap()).unwrap();
    assert_eq!(threads(&mut stored), held, "the file holds what the KDM state holds");
    held
}

/// Runs `command`, undoes it and redoes it: the workbook opens again with the threads it shows, each
/// time. Answers the threads after the command.
fn there_and_back(s: &mut Session, command: &str, params: &Json) -> Vec<Json> {
    let before = threads(s);
    assert_eq!(opened_again(s), before, "{command} {params}, before");
    run(s, command, params.clone());
    let after = threads(s);
    assert_eq!(opened_again(s), after, "{command} {params}");
    run(s, "edit.undo", json!({}));
    assert_eq!((threads(s), opened_again(s)), (before.clone(), before), "{command} {params}, undone");
    run(s, "edit.redo", json!({}));
    assert_eq!((threads(s), opened_again(s)), (after.clone(), after.clone()), "{command} {params}, redone");
    after
}

/// The cells of a thread are deleted and the thread below or beside it moves there: both stay, each
/// with its answers and its id.
#[test]
fn a_thread_that_moves_to_the_cell_of_one_without_a_cell_leaves_it() {
    for (beside, params) in [
        ("B5", json!({"range": "B4", "shift": "up"})),
        ("C4", json!({"range": "B4", "shift": "left"})),
        ("B5", json!({"range": "B4", "shift": "row"})),
    ] {
        let (mut s, thread) = asked();
        let other = run(&mut s, "comment.add", json!({"cell": beside, "body": "And this?", "author": "Bo"}))["id"].clone();
        run(&mut s, "comment.reply", json!({"id": other, "body": "It is", "author": "Ann"}));
        let after = there_and_back(&mut s, "cell.delete", &params);
        assert_eq!(after.len(), 2, "{params}: {after:?}");
        let of = |id: &Json| after.iter().find(|listed| listed["id"] == *id).unwrap_or_else(|| panic!("{params}: {id} went: {after:?}"));
        let (lost, moved) = (of(&thread), of(&other));
        assert_eq!((bodies(lost), &lost["orphaned"]), (vec!["Is this right?", "Yes"], &json!(true)), "{params}");
        assert_eq!((bodies(moved), &moved["anchor"]["label"]), (vec!["And this?", "It is"], &json!("Sheet1!B4")), "{params}");
        assert!(moved.get("orphaned").is_none(), "{params}: {moved}");
    }
}

/// Rows that repeat another go, one after the other: a thread about them is on the cell of the first
/// row that is left, wherever that moves, and one of which no cell is left is without one.
#[test]
fn a_thread_about_rows_that_repeat_goes_to_the_row_that_is_left() {
    let (mut s, first) = asked();
    run(&mut s, "comment.delete", json!({"id": first}));
    run(&mut s, "sheet.insert", json!({"name": "List"}));
    run(&mut s, "range.setValues", json!({"range": "List!A1:B4", "values": [["X", 1], ["X", 1], ["X", 1], ["Y", 2]]}));
    let about = |s: &mut Session, range: &str, body: &str| {
        let thread = run(s, "comment.add", json!({"body": body, "author": "Ann", "anchor": {"label": format!("List!{range}")}}))["id"].clone();
        run(s, "comment.reply", json!({"id": thread, "body": "Yes", "author": "Bo"}));
        thread
    };
    let some = about(&mut s, "A2:A4", "These?");
    let none = about(&mut s, "B2:B3", "And these?");
    let after = there_and_back(&mut s, "data.removeDuplicates", &json!({"range": "List!A1:B4", "header": false}));
    assert_eq!(after.len(), 2, "{after:?}");
    let of = |id: &Json| after.iter().find(|listed| listed["id"] == *id).unwrap_or_else(|| panic!("{id} went: {after:?}"));
    let (kept, lost) = (of(&some), of(&none));
    assert_eq!((bodies(kept), &kept["anchor"]["label"], &kept["anchor"]["quote"]), (vec!["These?", "Yes"], &json!("List!A2"), &json!("Y")), "{kept}");
    assert!(kept.get("orphaned").is_none(), "{kept}");
    assert_eq!(
        (bodies(lost), &lost["anchor"]["label"], &lost["orphaned"]),
        (vec!["And these?", "Yes"], &json!("List!B2:B3"), &json!(true)),
        "{lost}"
    );
}

/// A thread moved to a sheet after its own and to one before it keeps its id and its answers when the
/// workbook opens again.
#[test]
fn a_thread_that_moves_to_another_sheet_keeps_its_answers() {
    let (mut s, thread) = asked();
    run(&mut s, "sheet.insert", json!({"name": "Notes"}));
    let there = there_and_back(&mut s, "comment.move", &json!({"id": thread, "anchor": {"label": "Notes!C2"}}));
    assert_eq!((&there[0]["id"], &there[0]["anchor"]["label"], bodies(&there[0])), (&thread, &json!("Notes!C2"), vec!["Is this right?", "Yes"]));
    let back = there_and_back(&mut s, "comment.move", &json!({"id": thread, "anchor": {"label": "Sheet1!A2"}}));
    assert_eq!((&back[0]["id"], &back[0]["anchor"]["label"], bodies(&back[0])), (&thread, &json!("Sheet1!A2"), vec!["Is this right?", "Yes"]));
    assert_eq!((there.len(), back.len()), (1, 1));
}
