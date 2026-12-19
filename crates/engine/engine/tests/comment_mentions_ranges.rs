//! Mentions and threads about a range (kition-plan office-comments-1214, section 12: I1, I3).
//!
//! A comment names the people it mentions: `comment.add`, `comment.reply` and `comment.edit` take
//! `mentions` (`{person, name, start, length}`, the range of `@Name` in the text in UTF-16 units),
//! refuse one whose text is not `@` and the name, and `comment.list` gives them back; they follow
//! the text through edits and the comment through sorting, cutting and copying, and the .xlsx holds
//! them as [MS-XLSX] mentions, a person known only from a mention with `providerId="PeoplePicker"`,
//! written by name only (no user id of the host).
//! A note mentions no one.
//!
//! A thread may be about a range of cells: anchored on one, it is on the active cell and about the
//! range, which `comment.list` names, any of its cells finds, rows and columns inserted and deleted
//! resize, a sort leaves as the thread's cell alone, and a cut of the whole range moves. The .xlsx
//! holds it in the thread's extension list; the KDM state as the range's lines.

use std::io::Read;

use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn at(a1: &str) -> CellRef {
    CellRef::parse(a1).unwrap()
}

/// `comment.list`'s thread on `cell` of Sheet1.
fn listed(s: &mut Session, cell: &str) -> Json {
    let id =
        kition_sheet_engine::cmd::insert::named_threads(&s.doc().unwrap().wb).into_iter().find(|t| (t.sheet, t.at) == (0, at(cell))).map(|t| t.id);
    let all = run(s, "comment.list", json!({}));
    all.as_array().unwrap().iter().find(|t| id.as_deref().is_some_and(|id| t["id"] == json!(id))).cloned().unwrap_or(Json::Null)
}

fn mention(person: &str, name: &str, start: u32, length: u32) -> Json {
    json!({"person": person, "name": name, "start": start, "length": length})
}

/// The workbook saved as .xlsx and opened again.
fn reopened(s: &Session) -> (Vec<u8>, kition_sheet_engine::model::Workbook) {
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().file_workbook(), "book.xlsx").unwrap();
    let (wb, _) = kition_sheet_engine::io::open_bytes("book.xlsx", &bytes).unwrap();
    (bytes, wb)
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap_or_else(|_| panic!("no {name}")).read_to_string(&mut out).unwrap();
    out
}

#[test]
fn a_comment_names_the_people_it_mentions_and_the_file_keeps_their_names() {
    let mut s = session();
    // "@Ann Lee" at 0..8; an emoji before "@Bo" counts two UTF-16 units.
    let body = "@Ann Lee please check 🙂 @Bo";
    run(
        &mut s,
        "comment.add",
        json!({"cell": "B2", "body": body, "author": "Cy", "mentions": [mention("ann@example.org", "Ann Lee", 0, 8), mention("user:bo", "Bo", 25, 3)]}),
    );
    run(&mut s, "comment.reply", json!({"cell": "B2", "body": "Thanks @Cy", "author": "Ann Lee", "mentions": [mention("user:cy", "Cy", 7, 3)]}));
    let thread = listed(&mut s, "B2");
    assert_eq!(thread["comments"][0]["mentions"], json!([mention("ann@example.org", "Ann Lee", 0, 8), mention("user:bo", "Bo", 25, 3)]));
    assert_eq!(thread["comments"][1]["mentions"], json!([mention("user:cy", "Cy", 7, 3)]));
    // Mentioned only, a person is one the people picker gave ([MS-XLSX] 2.3.7.1).
    let persons = &s.doc().unwrap().wb.persons;
    let ann = persons.iter().find(|p| p.user_id.as_deref() == Some("ann@example.org")).expect("Ann is a person");
    assert_eq!((ann.display_name.as_str(), ann.provider_id.as_deref()), ("Ann Lee", Some("PeoplePicker")));
    // Saved: standard mentions on the persons, by name only (no user id of the host, KitCommon
    // CM-C13); opened again, the same mentions.
    let (bytes, back) = reopened(&s);
    let threaded = part(&bytes, "xl/threadedComments/threadedComment1.xml");
    assert_eq!(threaded.matches("<mention ").count(), 3, "{threaded}");
    let ann_in_file = kition_sheet_engine::model::guid("mention/Ann Lee");
    assert!(threaded.contains(&format!("mentionpersonId=\"{ann_in_file}\"")) && threaded.contains("startIndex=\"25\" length=\"3\""), "{threaded}");
    let people = part(&bytes, "xl/persons/person.xml");
    assert!(people.contains("userId=\"Ann Lee\" providerId=\"PeoplePicker\""), "{people}");
    for user in ["ann@example.org", "user:bo", "user:cy"] {
        assert!(!people.contains(user) && !threaded.contains(user), "no user id in the file: {user}");
    }
    let c = back.sheets[0].comments.get(&at("B2")).unwrap();
    assert_eq!(c.info.mentions.len(), 2);
    assert_eq!(c.reply_info(0).mentions.len(), 1);
    // The same person mentioned again is the same person.
    run(
        &mut s,
        "comment.add",
        json!({"cell": "D4", "body": "@Ann Lee again", "author": "Cy", "mentions": [mention("ann@example.org", "Ann Lee", 0, 8)]}),
    );
    let ids: Vec<String> =
        s.doc().unwrap().wb.persons.iter().filter(|p| p.user_id.as_deref() == Some("ann@example.org")).map(|p| p.id.clone()).collect();
    assert_eq!(ids.len(), 1);
}

#[test]
fn a_mention_must_cover_at_and_the_name_and_a_note_mentions_no_one() {
    let mut s = session();
    for (mentions, why) in [
        (json!([mention("u", "Ann", 1, 4)]), "not at the @"),
        (json!([mention("u", "Ann", 0, 3)]), "too short"),
        (json!([mention("u", "Ann", 30, 4)]), "outside the text"),
        (json!([mention("u", "Ann", 0, 4), mention("v", "Ann", 2, 4)]), "overlapping"),
        (json!([{"person": "u", "start": 0, "length": 4}]), "no name"),
        (json!("Ann"), "not a list"),
    ] {
        let refused = s.execute("comment.add", json!({"cell": "B2", "body": "@Ann hi", "author": "Cy", "mentions": mentions}));
        assert!(refused.is_err(), "{why}");
    }
    assert!(listed(&mut s, "B2").is_null(), "nothing was written");
    let refused = s.execute("comment.addNote", json!({"cell": "C3", "body": "@Ann", "mentions": [mention("u", "Ann", 0, 4)]})).expect_err("a note");
    assert!(refused.to_string().contains("mentions no one"), "{refused}");
    // A note edited with mentions is refused too; without them it is edited.
    run(&mut s, "comment.addNote", json!({"cell": "C3", "body": "@Ann", "author": "Cy"}));
    assert!(s.execute("comment.edit", json!({"cell": "C3", "body": "@Ann", "mentions": [mention("u", "Ann", 0, 4)]})).is_err());
    run(&mut s, "comment.edit", json!({"cell": "C3", "body": "@Ann, edited"}));
    // A mention covers `@` and the name, letter case aside.
    run(&mut s, "comment.add", json!({"cell": "D4", "body": "@ann hi", "author": "Cy", "mentions": [mention("u", "Ann", 0, 4)]}));
    assert_eq!(listed(&mut s, "D4")["comments"][0]["mentions"][0]["start"], json!(0));
}

#[test]
fn an_edit_gives_the_mentions_again_and_they_follow_the_comment_through_sorts_cuts_and_copies() {
    let mut s = session();
    run(&mut s, "range.setValues", json!({"range": "A1:A3", "values": [[3], [1], [2]]}));
    run(
        &mut s,
        "comment.add",
        json!({"cell": "A1", "body": "Hi @Ann and @Bo", "author": "Cy", "mentions": [mention("a", "Ann", 3, 4), mention("b", "Bo", 12, 3)]}),
    );
    // An edit names the people its text mentions again (KitCommon CM-C13).
    run(
        &mut s,
        "comment.edit",
        json!({"cell": "A1", "body": "Hello, hi @Ann and @Bo", "mentions": [mention("a", "Ann", 10, 4), mention("b", "Bo", 19, 3)]}),
    );
    let starts = |s: &mut Session, cell: &str| -> Vec<u64> {
        listed(s, cell)["comments"][0]["mentions"]
            .as_array()
            .map(|all| all.iter().map(|m| m["start"].as_u64().unwrap()).collect())
            .unwrap_or_default()
    };
    assert_eq!(starts(&mut s, "A1"), [10, 19]);
    // One of them typed over: only the other is given.
    run(&mut s, "comment.edit", json!({"cell": "A1", "body": "Hello, hi Ann and @Bo", "mentions": [mention("b", "Bo", 18, 3)]}));
    assert_eq!(starts(&mut s, "A1"), [18]);
    // Sorted to the last row, cut and copied, the comment keeps them.
    run(&mut s, "data.sort", json!({"range": "A1:A3", "header": false, "keys": [{"column": "A", "order": "asc"}]}));
    assert_eq!(starts(&mut s, "A3"), [18]);
    run(&mut s, "edit.cut", json!({"range": "A3"}));
    run(&mut s, "select.set", json!({"range": "C3"}));
    run(&mut s, "edit.paste", json!({}));
    run(&mut s, "edit.copy", json!({"range": "C3"}));
    run(&mut s, "select.set", json!({"range": "E5"}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!((starts(&mut s, "C3"), starts(&mut s, "E5")), (vec![18], vec![18]));
    // `mentions: []` clears them, and so does an edit without them, the text unchanged too; given,
    // they replace them.
    run(&mut s, "comment.edit", json!({"cell": "C3", "body": "Hello, hi Ann and @Bo", "mentions": []}));
    assert!(listed(&mut s, "C3")["comments"][0].get("mentions").is_none());
    run(&mut s, "comment.edit", json!({"cell": "E5", "body": "Hello, hi Ann and @Bo"}));
    assert!(listed(&mut s, "E5")["comments"][0].get("mentions").is_none(), "an edit without `mentions` mentions no one");
    run(&mut s, "comment.edit", json!({"cell": "E5", "body": "@Bo", "mentions": [mention("b", "Bo", 0, 3)]}));
    assert_eq!(starts(&mut s, "E5"), [0]);
}

#[test]
fn a_thread_anchored_on_a_range_is_about_the_range_and_any_cell_of_it_finds_it() {
    let mut s = session();
    run(&mut s, "select.set", json!({"range": "B3:D7", "active": "D7"}));
    run(&mut s, "comment.add", json!({"body": "About the block", "author": "Ann", "anchor": {"page": "Sheet1", "label": "Sheet1!B3:D7"}}));
    let thread = listed(&mut s, "D7");
    assert!(thread["id"].as_str().is_some_and(|id| id.starts_with("thread:")), "{thread}");
    assert_eq!(thread["anchor"]["label"], json!("Sheet1!B3:D7"), "{thread}");
    // Any cell of the range finds the thread.
    run(&mut s, "comment.reply", json!({"cell": "C4", "body": "Seen from C4", "author": "Bo"}));
    assert_eq!(listed(&mut s, "D7")["comments"].as_array().unwrap().len(), 2);
    run(&mut s, "comment.resolve", json!({"cell": "Sheet1!B3"}));
    assert_eq!(listed(&mut s, "D7")["resolved"], json!(true));
    // Without an anchor, the selected range; a note is about its cell alone.
    run(&mut s, "select.set", json!({"range": "F2:G3", "active": "F2"}));
    run(&mut s, "comment.add", json!({"body": "On the selection", "author": "Ann"}));
    assert_eq!(listed(&mut s, "F2")["anchor"]["label"], json!("Sheet1!F2:G3"));
    run(&mut s, "comment.addNote", json!({"body": "A note", "author": "Ann", "anchor": {"label": "Sheet1!J2:K4"}}));
    assert_eq!(listed(&mut s, "J2")["anchor"]["label"], json!("Sheet1!J2"));
    // One thread a cell still: a new comment on the thread's cell is its reply.
    run(&mut s, "comment.add", json!({"cell": "D7", "body": "A reply", "author": "Cy"}));
    assert_eq!(listed(&mut s, "D7")["comments"].as_array().unwrap().len(), 3);
    // Saved, the range is in the thread's extension list; opened again, it is the range.
    let (bytes, back) = reopened(&s);
    let threaded = part(&bytes, "xl/threadedComments/threadedComment1.xml");
    assert!(threaded.contains("<extLst><x:ext uri=\"https://kition.ai/sheet/comment-range\"><k:range xmlns:k=\"https://kition.ai/sheet\" ref=\"B3:D7\"/></x:ext></extLst>"), "{threaded}");
    assert_eq!(back.sheets[0].comments.get(&at("D7")).unwrap().range, RangeRef::parse("B3:D7"));
    // The KDM state keeps it: a .ksheet opened again has the range.
    let ksheet = s.ksheet_bytes().unwrap();
    let mut again = Session::new();
    again.open_ksheet(&ksheet).unwrap();
    assert_eq!(again.doc().unwrap().wb.sheets[0].comments.get(&at("D7")).unwrap().range, RangeRef::parse("B3:D7"));
}

#[test]
fn a_threads_range_resizes_with_its_lines_stays_put_in_a_sort_and_moves_with_a_cut() {
    let mut s = session();
    run(&mut s, "range.setValues", json!({"range": "A1:A8", "values": [[8], [7], [6], [5], [4], [3], [2], [1]]}));
    run(&mut s, "select.set", json!({"range": "B3:D7", "active": "B3"}));
    run(&mut s, "comment.add", json!({"body": "Block", "author": "Ann", "anchor": {"label": "Sheet1!B3:D7"}}));
    let range = |s: &Session, cell: &str| s.doc().unwrap().wb.active().unwrap().comments.get(&at(cell)).and_then(|c| c.range).map(|r| r.a1());
    // Rows inserted inside widen it; above it, they move it; a deleted column narrows it.
    run(&mut s, "row.insert", json!({"rows": "5:6"}));
    assert_eq!(range(&s, "B3").as_deref(), Some("B3:D9"));
    run(&mut s, "row.insert", json!({"rows": "1:1"}));
    assert_eq!(range(&s, "B4").as_deref(), Some("B4:D10"));
    run(&mut s, "column.delete", json!({"cols": "C:C"}));
    assert_eq!(range(&s, "B4").as_deref(), Some("B4:C10"));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(range(&s, "B4").as_deref(), Some("B4:D10"), "undone");
    // Cut whole, it moves with its cells.
    run(&mut s, "edit.cut", json!({"range": "B4:D10"}));
    run(&mut s, "select.set", json!({"range": "F4"}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(range(&s, "F4").as_deref(), Some("F4:H10"));
    // Only part of it cut, the thread keeps its cell alone.
    run(&mut s, "edit.cut", json!({"range": "F4:F5"}));
    run(&mut s, "select.set", json!({"range": "J4"}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(range(&s, "J4"), None);
    // Sorted, a range's rows do not stay together: the thread keeps its cell alone.
    run(&mut s, "select.set", json!({"range": "B2:C3", "active": "B2"}));
    run(&mut s, "comment.add", json!({"body": "Sorted away", "author": "Ann"}));
    assert_eq!(range(&s, "B2").as_deref(), Some("B2:C3"));
    run(&mut s, "data.sort", json!({"range": "A1:C9", "header": false, "keys": [{"column": "A", "order": "asc"}]}));
    let ranges: Vec<Option<RangeRef>> =
        s.doc().unwrap().wb.active().unwrap().comments.values().filter(|c| c.text == "Sorted away").map(|c| c.range).collect();
    assert_eq!(ranges, [None]);
}

#[test]
fn any_cell_of_a_range_finds_its_thread_for_a_new_comment_and_a_visit() {
    let mut s = session();
    run(&mut s, "select.set", json!({"range": "B2:D4", "active": "B2"}));
    run(&mut s, "comment.add", json!({"body": "About the block", "author": "Ann", "anchor": {"label": "Sheet1!B2:D4"}}));
    // A new comment on a cell of the range is the thread's reply, as on the thread's own cell.
    run(&mut s, "select.set", json!({"range": "D4"}));
    let added = run(&mut s, "comment.add", json!({"body": "From D4", "author": "Bo"}));
    assert_eq!((added["id"].clone(), added["cell"].clone()), (listed(&mut s, "B2")["id"].clone(), json!("B2")), "{added}");
    let all = run(&mut s, "comment.list", json!({}));
    assert_eq!(all.as_array().map(Vec::len), Some(1), "no thread of its own on D4: {all}");
    assert_eq!(listed(&mut s, "B2")["comments"][1]["body"], json!("From D4"));
    // The same through an anchor on a cell of the range.
    run(&mut s, "comment.add", json!({"body": "From C3", "author": "Cy", "anchor": {"label": "Sheet1!C3"}}));
    assert_eq!(listed(&mut s, "B2")["comments"].as_array().map(Vec::len), Some(3));
    // Going to a cell of the range goes to the thread: its cell is selected.
    run(&mut s, "select.set", json!({"range": "A9"}));
    let went = run(&mut s, "comment.goto", json!({"cell": "Sheet1!C4"}));
    assert_eq!(went["cell"], json!("Sheet1!B2"));
    assert_eq!(s.doc().unwrap().selection.active, at("B2"));
    // A note stays on its own cell, and a cell outside the range has no thread.
    run(&mut s, "comment.addNote", json!({"cell": "C3", "body": "A note", "author": "Ann"}));
    assert_eq!(listed(&mut s, "C3")["note"], json!(true));
    assert!(s.execute("comment.goto", json!({"cell": "Sheet1!E5"})).is_err());
}

#[test]
fn going_to_a_range_thread_selects_its_range_with_its_cell_active() {
    let mut s = session();
    run(&mut s, "select.set", json!({"range": "B2:D4", "active": "B2"}));
    run(&mut s, "comment.add", json!({"body": "About the block", "author": "Ann", "anchor": {"label": "Sheet1!B2:D4"}}));
    run(&mut s, "comment.add", json!({"body": "One cell", "author": "Ann", "anchor": {"label": "Sheet1!F7"}}));
    // From a cell far away, from the panel or the next and previous comment: the place is the range.
    run(&mut s, "select.set", json!({"range": "A20"}));
    run(&mut s, "comment.goto", json!({"cell": "Sheet1!B2"}));
    let selection = s.doc().unwrap().selection.clone();
    assert_eq!((selection.active, selection.ranges.clone()), (at("B2"), vec![RangeRef::parse("B2:D4").unwrap()]));
    run(&mut s, "comment.next", json!({}));
    assert_eq!(s.doc().unwrap().selection.ranges, vec![RangeRef::cell(at("F7"))], "a thread on one cell selects the cell");
    run(&mut s, "comment.previous", json!({}));
    let selection = s.doc().unwrap().selection.clone();
    assert_eq!((selection.active, selection.ranges), (at("B2"), vec![RangeRef::parse("B2:D4").unwrap()]));
}

#[test]
fn comment_list_gives_when_each_comment_was_written() {
    let mut s = session();
    run(&mut s, "comment.add", json!({"cell": "B2", "body": "First", "author": "Ann"}));
    run(&mut s, "comment.reply", json!({"cell": "B2", "body": "Second", "author": "Bo"}));
    run(&mut s, "comment.addNote", json!({"cell": "C3", "body": "A note", "author": "Cy"}));
    let written = |c: &Json| c["created"].as_str().map(str::to_owned);
    let thread = listed(&mut s, "B2");
    let times: Vec<Option<String>> = thread["comments"].as_array().unwrap().iter().map(written).collect();
    assert!(times.iter().all(|t| t.as_deref().is_some_and(|t| t.len() == 20 && t.ends_with('Z'))), "{thread}");
    // A note's time is not kept.
    assert_eq!(written(&listed(&mut s, "C3")["comments"][0]), None);
    // Saved and opened again, the times are the file's.
    let (_, back) = reopened(&s);
    let c = back.sheets[0].comments.get(&at("B2")).unwrap();
    assert_eq!(Some(c.info.created.clone()), times[0]);
}
