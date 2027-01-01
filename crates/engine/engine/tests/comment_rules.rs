//! Notes and threaded comments follow the rules of the format (ISO/IEC 29500-1 18.7 comments,
//! [MS-XLSX] threaded comments): a cell holds a note or a thread, a note has no replies, and a
//! cell's note or thread goes with the cell when sorting or cutting moves it, and is copied with it.

use kition_sheet_core::CellRef;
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

/// The note or thread text on `cell` of the active sheet, with its replies after it.
fn comment(s: &Session, cell: &str) -> Option<Vec<String>> {
    let c = s.doc().unwrap().wb.active().unwrap().comments.get(&at(cell))?.clone();
    Some(std::iter::once(c.text).chain(c.replies.into_iter().map(|(_, text)| text)).collect())
}

#[test]
fn a_note_takes_no_reply_and_keeps_its_text_when_saved() {
    let mut s = session();
    run(&mut s, "comment.addNote", json!({"cell": "B2", "body": "Check the total", "author": "Ann"}));
    let refused = s.execute("comment.reply", json!({"cell": "B2", "body": "Done", "author": "Bo"})).expect_err("a note has no replies");
    assert!(refused.to_string().contains("convert the note"), "{refused}");
    let refused = s.execute("comment.add", json!({"cell": "B2", "body": "Done", "author": "Bo"})).expect_err("a note takes no comment");
    assert!(refused.to_string().contains("convert the note"), "{refused}");
    assert_eq!(comment(&s, "B2"), Some(vec!["Check the total".to_owned()]));
    // Saved and opened again, the note is as it was: nothing was written that the file loses.
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap();
    let (back, _) = kition_sheet_engine::io::open_bytes("book.xlsx", &bytes).unwrap();
    let note = back.sheets[0].comments.get(&at("B2")).expect("the note");
    assert_eq!((note.text.as_str(), note.threaded, note.replies.len()), ("Check the total", false, 0));
}

#[test]
fn sorting_takes_each_cells_note_and_thread_with_it() {
    let mut s = session();
    run(&mut s, "range.setValues", json!({"range": "A1:B4", "values": [["Item", "Amount"], ["Pear", 3], ["Apple", 1], ["Fig", 2]]}));
    run(&mut s, "comment.addNote", json!({"cell": "A2", "body": "pear note"}));
    run(&mut s, "comment.add", json!({"cell": "B3", "body": "apple amount", "author": "Ann"}));
    run(&mut s, "comment.reply", json!({"cell": "B3", "body": "checked", "author": "Bo"}));
    run(&mut s, "comment.addNote", json!({"cell": "D3", "body": "beside the data"}));
    run(&mut s, "data.sort", json!({"range": "A1:B4", "header": true, "keys": [{"column": "B", "order": "asc"}]}));
    // Apple (1), Fig (2), Pear (3).
    assert_eq!(comment(&s, "B2"), Some(vec!["apple amount".to_owned(), "checked".to_owned()]), "the thread went with Apple's amount");
    assert_eq!(comment(&s, "A4"), Some(vec!["pear note".to_owned()]), "the note went with Pear");
    assert_eq!((comment(&s, "A2"), comment(&s, "B3")), (None, None), "nothing stays behind");
    assert_eq!(comment(&s, "D3"), Some(vec!["beside the data".to_owned()]), "a note outside the sorted range stays");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((comment(&s, "A2").is_some(), comment(&s, "B3").is_some(), comment(&s, "B2")), (true, true, None), "undone, they are back");
}

#[test]
fn cutting_moves_a_note_or_thread_and_copying_copies_it() {
    let mut s = session();
    run(&mut s, "cell.set", json!({"cell": "A1", "input": "x"}));
    run(&mut s, "comment.add", json!({"cell": "A1", "body": "moved thread", "author": "Ann"}));
    run(&mut s, "comment.addNote", json!({"cell": "C1", "body": "overwritten note"}));
    run(&mut s, "edit.cut", json!({"range": "A1"}));
    run(&mut s, "select.set", json!({"range": "C1"}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(comment(&s, "A1"), None, "cut, the cell left takes its thread with it");
    assert_eq!(comment(&s, "C1"), Some(vec!["moved thread".to_owned()]), "the moved cell replaces what was there");
    run(&mut s, "edit.copy", json!({"range": "C1"}));
    run(&mut s, "select.set", json!({"range": "E5"}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(
        (comment(&s, "C1"), comment(&s, "E5")),
        (Some(vec!["moved thread".to_owned()]), Some(vec!["moved thread".to_owned()])),
        "copied, both have it"
    );
}

/// The `id`s of the threaded comments the saved workbook holds, with their cells, in order.
fn saved_ids(s: &Session) -> Vec<(String, String)> {
    use std::io::Read;
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().wb, "book.xlsx").unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("xl/threadedComments/threadedComment1.xml").unwrap().read_to_string(&mut xml).unwrap();
    let attr = |element: &str, name: &str| element.split(&format!(" {name}=\"")).nth(1).and_then(|rest| rest.split('"').next()).map(str::to_owned);
    xml.split("<threadedComment")
        .skip(1)
        .map(|element| {
            assert!(attr(element, "dT").is_some_and(|t| t.len() >= 19), "a comment written here is dated: {element}");
            (attr(element, "ref").unwrap(), attr(element, "id").unwrap())
        })
        .collect()
}

#[test]
fn a_comment_keeps_its_id_through_edits_moves_and_saves_and_a_copy_gets_its_own() {
    let mut s = session();
    run(&mut s, "range.setValues", json!({"range": "A1:A3", "values": [[3], [1], [2]]}));
    run(&mut s, "comment.add", json!({"cell": "A1", "body": "three", "author": "Ann"}));
    run(&mut s, "comment.reply", json!({"cell": "A1", "body": "first reply", "author": "Bo"}));
    run(&mut s, "comment.reply", json!({"cell": "A1", "body": "second reply", "author": "Ann"}));
    let ids = saved_ids(&s);
    assert_eq!(ids.len(), 3);
    assert!(ids.iter().all(|(cell, id)| cell == "A1" && id.starts_with('{') && id.len() == 38), "{ids:?}");
    // The first reply deleted, the second keeps its id.
    run(&mut s, "comment.delete", json!({"cell": "Sheet1!A1", "comment": "1"}));
    assert_eq!(saved_ids(&s), [ids[0].clone(), ids[2].clone()]);
    // Sorted to the last row, the thread keeps its ids.
    run(&mut s, "data.sort", json!({"range": "A1:A3", "header": false, "keys": [{"column": "A", "order": "asc"}]}));
    let moved: Vec<(String, String)> = [&ids[0], &ids[2]].iter().map(|(_, id)| ("A3".to_owned(), id.clone())).collect();
    assert_eq!(saved_ids(&s), moved);
    // Copied, the copy's comments get ids of their own.
    run(&mut s, "edit.copy", json!({"range": "A3"}));
    run(&mut s, "select.set", json!({"range": "C3"}));
    run(&mut s, "edit.paste", json!({}));
    let all = saved_ids(&s);
    assert_eq!(all.len(), 4, "{all:?}");
    let mut unique: Vec<&String> = all.iter().map(|(_, id)| id).collect();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 4, "each id once: {all:?}");
}

#[test]
fn a_comment_on_a_selected_range_goes_on_its_active_cell() {
    let mut s = session();
    run(&mut s, "select.set", json!({"range": "B3:D7", "active": "D7"}));
    run(&mut s, "comment.add", json!({"body": "on the range", "anchor": {"page": "Sheet1", "label": "Sheet1!B3:D7"}}));
    assert_eq!((comment(&s, "D7"), comment(&s, "B3")), (Some(vec!["on the range".to_owned()]), None), "a comment is on one cell, the active one");
    // A range the selection is not on: its first cell.
    run(&mut s, "comment.addNote", json!({"body": "elsewhere", "anchor": {"label": "Sheet1!F2:G4"}}));
    assert_eq!(comment(&s, "F2"), Some(vec!["elsewhere".to_owned()]));
}

#[test]
fn notes_convert_to_threads_that_take_replies() {
    let mut s = session();
    run(&mut s, "comment.addNote", json!({"cell": "B2", "body": "first note", "author": "Cy"}));
    run(&mut s, "comment.addNote", json!({"cell": "C3", "body": "second note", "author": "Di"}));
    run(&mut s, "comment.addNote", json!({"cell": "E9", "body": "outside", "author": "Cy"}));
    let answer = run(&mut s, "comment.convertNotes", json!({"range": "B2:C3"}));
    assert_eq!(answer["converted"], json!(2));
    let sheet = |s: &Session| s.doc().unwrap().wb.active().unwrap().comments.clone();
    let comments = sheet(&s);
    let b2 = &comments[&at("B2")];
    assert!(b2.threaded && !b2.resolved && b2.replies.is_empty(), "{b2:?}");
    assert_eq!((b2.author.as_str(), b2.text.as_str()), ("Cy", "first note"), "the note's writer and text");
    assert!(!b2.info.id.is_empty() && !b2.info.created.is_empty(), "a new id and its time: {:?}", b2.info);
    assert!(!comments[&at("E9")].threaded, "a note outside the range stays a note");
    // Converted, it takes a reply.
    run(&mut s, "comment.reply", json!({"cell": "B2", "body": "now a thread", "author": "Bo"}));
    assert_eq!(comment(&s, "B2"), Some(vec!["first note".to_owned(), "now a thread".to_owned()]));
    // Without a range, every note on the sheet; one undo takes it back.
    assert_eq!(run(&mut s, "comment.convertNotes", json!({}))["converted"], json!(1));
    assert!(sheet(&s).values().all(|c| c.threaded));
    run(&mut s, "edit.undo", json!({}));
    assert!(!sheet(&s)[&at("E9")].threaded);
}

#[test]
fn a_thread_takes_no_note_and_keeps_its_replies() {
    let mut s = session();
    run(&mut s, "comment.add", json!({"cell": "B2", "body": "Is this right?", "author": "Ann"}));
    run(&mut s, "comment.reply", json!({"cell": "B2", "body": "Yes", "author": "Bo"}));
    let refused = s.execute("comment.addNote", json!({"cell": "B2", "body": "A note", "author": "Cy"})).expect_err("a thread takes no note");
    assert!(refused.to_string().contains("has a comment"), "{refused}");
    assert_eq!(comment(&s, "B2"), Some(vec!["Is this right?".to_owned(), "Yes".to_owned()]), "the thread and its reply stay");
    // Deleted first, the cell takes a note.
    run(&mut s, "comment.delete", json!({"cell": "B2"}));
    run(&mut s, "comment.addNote", json!({"cell": "B2", "body": "A note", "author": "Cy"}));
    assert_eq!(comment(&s, "B2"), Some(vec!["A note".to_owned()]));
}

#[test]
fn show_all_notes_is_the_persons_view_and_a_listed_note_says_whether_it_shows() {
    let mut s = session();
    run(&mut s, "comment.addNote", json!({"cell": "B2", "body": "hidden note"}));
    run(&mut s, "comment.addNote", json!({"cell": "C3", "body": "shown note"}));
    run(&mut s, "comment.showNote", json!({"cell": "C3"}));
    let listed = run(&mut s, "comment.list", json!({}));
    let shown: Vec<(String, bool)> =
        listed.as_array().unwrap().iter().map(|t| (t["anchor"]["label"].as_str().unwrap().to_owned(), t["shown"] == json!(true))).collect();
    assert_eq!(shown, [("Sheet1!B2".to_owned(), false), ("Sheet1!C3".to_owned(), true)]);
    let before = s.doc().unwrap().wb.active().unwrap().comments.clone();
    assert_eq!(run(&mut s, "view.notes", json!({}))["value"], json!(true));
    assert_eq!(run(&mut s, "view.notes", json!({"value": true}))["value"], json!(true));
    assert_eq!(s.doc().unwrap().wb.active().unwrap().comments, before, "the workbook is not changed");
    assert_eq!(run(&mut s, "view.notes", json!({}))["value"], json!(false));
}

/// The comment of `cell` as comment.list gives it: each comment's `(author, name, body)`.
fn listed(s: &mut Session, cell: &str) -> Vec<(String, String, String)> {
    let all = run(s, "comment.list", json!({}));
    let thread = all.as_array().unwrap().iter().find(|t| t["anchor"]["label"] == json!(format!("Sheet1!{cell}"))).cloned().unwrap_or_default();
    let field = |c: &Json, key: &str| c[key].as_str().unwrap_or_default().to_owned();
    thread["comments"]
        .as_array()
        .map(|all| all.iter().map(|c| (field(c, "author"), field(c, "name"), field(c, "body"))).collect())
        .unwrap_or_default()
}

#[test]
fn people_write_as_themselves_edit_their_own_text_and_commenters_delete_only_their_own() {
    use kition_sheet_engine::Origin;
    let mut s = session();
    // A note from the file is its writer's by name.
    run(&mut s, "comment.addNote", json!({"cell": "D4", "body": "file note", "author": "Cy"}));
    // Ann, an editor: she writes as herself, whatever the call names (D5).
    s.set_comment_identity("user:ann", "Ann");
    run(&mut s, "comment.add", json!({"cell": "B2", "body": "Ann asks", "author": "user:mallory", "name": "Mallory"}));
    assert_eq!(listed(&mut s, "B2"), [("user:ann".to_owned(), "Ann".to_owned(), "Ann asks".to_owned())]);
    // Bo, an editor: he replies as himself, may not change Ann's text, may resolve her thread.
    s.set_comment_identity("user:bo", "Bo");
    run(&mut s, "comment.reply", json!({"cell": "B2", "body": "Bo answers"}));
    let refused = s.execute("comment.edit", json!({"cell": "B2", "comment": "0", "body": "changed"})).expect_err("Ann's text is hers");
    assert!(refused.to_string().contains("Only its author"), "{refused}");
    run(&mut s, "comment.edit", json!({"cell": "B2", "comment": "1", "body": "Bo answers, edited"}));
    run(&mut s, "comment.resolve", json!({"cell": "B2"}));
    run(&mut s, "comment.resolve", json!({"cell": "B2", "resolved": false}));
    // An agent writes under its own name, and Ann's text is not its to change either.
    let refused = s
        .execute_as("comment.edit", json!({"cell": "B2", "comment": "0", "body": "Ann asks, tidied"}), &Origin::agent("agent:helper"))
        .expect_err("Ann's text is hers");
    assert!(refused.to_string().contains("only its author") && refused.to_string().contains("comment.reply"), "{refused}");
    s.execute_as("comment.reply", json!({"cell": "B2", "body": "agent note", "name": "Helper"}), &Origin::agent("agent:helper")).unwrap();
    let names: Vec<String> = listed(&mut s, "B2").into_iter().map(|(_, name, _)| name).collect();
    assert_eq!(names, ["Ann", "Bo", "Helper"]);
    // Cy edits the note the file says Cy wrote.
    s.set_comment_identity("user:cy", "Cy");
    run(&mut s, "comment.edit", json!({"cell": "D4", "body": "file note, edited"}));
    // Bo, a commenter: he resolves and reopens anyone's thread (KitCommon CM-C12), deletes and
    // moves only his own comments and threads; nothing in bulk.
    s.set_comment_identity("user:bo", "Bo");
    s.set_comment_only(true);
    run(&mut s, "comment.resolve", json!({"cell": "B2"}));
    assert!(s.doc().unwrap().wb.active().unwrap().comments[&at("B2")].resolved, "Bo resolves Ann's thread");
    run(&mut s, "comment.resolve", json!({"cell": "B2", "resolved": false}));
    assert!(!s.doc().unwrap().wb.active().unwrap().comments[&at("B2")].resolved, "and reopens it");
    let b2 = run(&mut s, "comment.goto", json!({"cell": "Sheet1!B2"}))["id"].clone();
    for (command, params) in [
        ("comment.delete", json!({"id": b2})),
        ("comment.move", json!({"cell": "B2", "anchor": {"label": "Sheet1!F9"}})),
        ("comment.delete", json!({"cell": "Sheet1!B2", "comment": "2"})),
    ] {
        assert!(s.execute(command, params.clone()).is_err(), "{command} {params}: not his");
    }
    for (command, params) in [("comment.delete", json!({"range": "A1:Z9"})), ("edit.clearAll", json!({"range": "A1:Z9"}))] {
        let refused = s.execute(command, params.clone()).expect_err("an editor's");
        assert!(refused.to_string().contains("Only an editor"), "{command}: {refused}");
    }
    run(&mut s, "comment.delete", json!({"cell": "Sheet1!B2", "comment": "1"}));
    run(&mut s, "comment.add", json!({"cell": "C3", "body": "Bo's own"}));
    run(&mut s, "comment.resolve", json!({"cell": "C3"}));
    let c3 = run(&mut s, "comment.goto", json!({"cell": "Sheet1!C3"}))["id"].clone();
    run(&mut s, "comment.delete", json!({"id": c3}));
    assert_eq!(listed(&mut s, "B2").len(), 2, "Ann's thread keeps her comment and the agent's");
    assert!(listed(&mut s, "C3").is_empty());
}

#[test]
fn a_session_that_knows_no_one_checks_nothing() {
    let mut s = session();
    run(&mut s, "comment.add", json!({"cell": "B2", "body": "Ann asks", "author": "Ann"}));
    run(&mut s, "comment.reply", json!({"cell": "B2", "body": "Bo answers", "author": "Bo"}));
    run(&mut s, "comment.edit", json!({"cell": "B2", "comment": "0", "body": "anyone edits"}));
    run(&mut s, "comment.delete", json!({"range": "A1:C3"}));
    assert!(listed(&mut s, "B2").is_empty());
}

/// One who may only comment deletes or moves a thread only when every comment in it is theirs
/// (KitCommon CM-C12): their own first comment is not enough when someone else replied. That comment
/// alone they may delete: the reply stays in the thread. Once the reply is gone, the thread is theirs.
#[test]
fn a_commenter_deletes_or_moves_a_thread_only_when_every_comment_in_it_is_theirs() {
    let mut s = session();
    s.set_comment_identity("user:bo", "Bo");
    run(&mut s, "comment.add", json!({"cell": "B2", "body": "Bo asks"}));
    s.set_comment_identity("user:ann", "Ann");
    run(&mut s, "comment.reply", json!({"cell": "B2", "body": "Ann answers"}));
    s.set_comment_identity("user:bo", "Bo");
    s.set_comment_only(true);
    let all = run(&mut s, "comment.list", json!({}));
    let (thread, first) = (all[0]["id"].clone(), all[0]["comments"][0]["id"].clone());
    assert!(thread.as_str().is_some_and(|id| id.starts_with("thread:")) && first.as_str().is_some_and(|id| id.starts_with("comment:")), "{all}");
    for (command, params) in [("comment.delete", json!({"id": thread})), ("comment.move", json!({"id": thread, "anchor": {"label": "Sheet1!F9"}}))] {
        let refused = s.execute(command, params.clone()).expect_err("Ann replied in it");
        assert!(refused.to_string().contains("Only its author"), "{command} {params}: {refused}");
    }
    assert_eq!(listed(&mut s, "B2").len(), 2, "the thread stays whole");
    // Bo's first comment alone: Ann's reply stays, in the thread it was written in.
    run(&mut s, "comment.delete", json!({"id": first}));
    assert_eq!(listed(&mut s, "B2"), [("user:ann".to_owned(), "Ann".to_owned(), "Ann answers".to_owned())]);
    assert_eq!(run(&mut s, "comment.list", json!({}))[0]["id"], thread, "the thread is the same");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(listed(&mut s, "B2").len(), 2);
    // An editor deletes Ann's reply; the thread is then all Bo's.
    s.set_comment_only(false);
    run(&mut s, "comment.delete", json!({"cell": "Sheet1!B2", "comment": "1"}));
    s.set_comment_only(true);
    let moved = run(&mut s, "comment.move", json!({"id": thread, "anchor": {"label": "Sheet1!F9"}}));
    assert_eq!((moved["id"].clone(), moved["cell"].clone()), (thread.clone(), json!("Sheet1!F9")), "a moved thread keeps its id");
    run(&mut s, "comment.delete", json!({"id": thread}));
    assert!(listed(&mut s, "F9").is_empty());
}

/// A step the kit editor runs for its person (an agent origin labelled `ai/run`,
/// `kition_kit::comments::RUN_LABEL`) names no agent: its comment carries the name of the person
/// the session serves, never "ai/run"; any other agent keeps its own name, and a name the call
/// gives wins (document-data-1218 R6, `kition_kit::comments::Caller::serving`).
#[test]
fn a_step_run_for_the_person_writes_with_the_persons_name() {
    use kition_sheet_engine::Origin;
    let mut s = session();
    s.set_comment_identity("user:ann", "");
    s.set_comment_name("Ann Lee");
    let run_for_ann = Origin::agent("person:local").with_label(kdm_model::kition_kit::comments::RUN_LABEL);
    s.execute_as("comment.add", json!({"cell": "B2", "body": "From the page"}), &run_for_ann).unwrap();
    s.execute_as("comment.reply", json!({"cell": "B2", "body": "From an agent"}), &Origin::agent("person:local").with_label("claude-code-x3k9"))
        .unwrap();
    s.execute_as("comment.reply", json!({"cell": "B2", "body": "Named", "name": "Helper"}), &run_for_ann).unwrap();
    let names: Vec<String> = listed(&mut s, "B2").into_iter().map(|(_, name, _)| name).collect();
    assert_eq!(names, ["Ann Lee", "claude-code-x3k9", "Helper"]);
}

#[test]
fn dragging_over_a_thread_moves_it_once() {
    let mut s = session();
    run(&mut s, "comment.add", json!({"cell": "A1", "body": "first", "author": "Ann"}));
    run(&mut s, "comment.reply", json!({"cell": "A1", "body": "reply", "author": "Bo"}));
    run(&mut s, "comment.addNote", json!({"cell": "A2", "body": "second"}));
    run(&mut s, "edit.moveCells", json!({"from": "A1:A2", "to": "A2"}));
    assert_eq!(comment(&s, "A1"), None);
    assert_eq!(comment(&s, "A2"), Some(vec!["first".to_owned(), "reply".to_owned()]));
    assert_eq!(comment(&s, "A3"), Some(vec!["second".to_owned()]));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(comment(&s, "A1"), Some(vec!["first".to_owned(), "reply".to_owned()]));
    assert_eq!(comment(&s, "A2"), Some(vec!["second".to_owned()]));
    assert_eq!(comment(&s, "A3"), None);
}

/// The workbook without the ids its objects have in the KDM state, which an undo leaves to that.
fn bare(s: &Session) -> kition_sheet_model::Workbook {
    let mut wb = (*s.doc().unwrap().wb).clone();
    wb.identities = Default::default();
    for sheet in &mut wb.sheets {
        std::sync::Arc::make_mut(sheet).identities = Default::default();
    }
    wb
}

/// Whole rows and columns that are cut go with all that is on their cells, also past the last value: notes,
/// threads with the cells they are about, and links (`regressions/issue-cut-lines-take-their-notes`).
#[test]
fn whole_lines_that_are_cut_take_the_notes_past_the_values_along() {
    let links = |s: &Session, sheet: usize| -> Vec<(String, String)> {
        s.doc().unwrap().wb.sheets[sheet].hyperlinks.iter().map(|(at, link)| (at.a1(), link.target.clone())).collect()
    };
    let notes = |s: &Session, sheet: usize| -> Vec<(String, String, Option<String>)> {
        s.doc().unwrap().wb.sheets[sheet].comments.iter().map(|(at, c)| (at.a1(), c.text.clone(), c.range.map(|r| r.a1()))).collect()
    };
    for (lines, values, note, thread, about, link, to, lands) in [
        ("1:2", "A1:B2", "F1", "H2", "H2:J2", "L1", "A4", ["F4", "H5", "H5:J5", "L4"]),
        ("A:B", "A1:B2", "A6", "B8", "B8:B9", "B12", "D1", ["D6", "E8", "E8:E9", "E12"]),
    ] {
        for elsewhere in [false, true] {
            let mut s = session();
            run(&mut s, "range.setValues", json!({"range": values, "values": [[1, 2], [3, 4]]}));
            run(&mut s, "comment.addNote", json!({"cell": note, "body": "past the values"}));
            run(&mut s, "comment.add", json!({"body": "about these", "author": "Ann", "anchor": {"label": format!("Sheet1!{about}")}}));
            run(&mut s, "link.insert", json!({"cell": link, "target": "https://example.org/guide", "text": "Guide"}));
            // The link alone, on a cell without a value or a format.
            run(&mut s, "edit.clearContents", json!({"range": link}));
            run(&mut s, "edit.clearFormats", json!({"range": link}));
            assert_eq!(s.doc().unwrap().wb.sheets[0].used_range().unwrap().a1(), values);
            run(&mut s, "comment.addNote", json!({"cell": "M20", "body": "stays"}));
            assert!(comment(&s, thread).is_some() && links(&s, 0).len() == 1, "{lines}");
            let sheet = usize::from(elsewhere);
            if elsewhere {
                run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
            }
            // The one where the note lands gives way, as where a single cell lands.
            run(&mut s, "comment.addNote", json!({"cell": lands[0], "body": "gives way"}));
            run(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));
            let before = bare(&s).sheets;
            run(&mut s, "edit.cut", json!({"range": lines}));
            run(&mut s, "sheet.activate", json!({"sheet": if elsewhere { "Sheet2" } else { "Sheet1" }}));
            run(&mut s, "edit.paste", json!({"at": to}));
            let mut moved: Vec<_> = notes(&s, 0);
            if elsewhere {
                assert_eq!(moved, [("M20".into(), "stays".into(), None)], "{lines}: nothing stays behind");
                moved = notes(&s, sheet);
            }
            for one in [(lands[0], "past the values", None), (lands[1], "about these", Some(lands[2].to_owned()))] {
                assert!(moved.contains(&(one.0.into(), one.1.into(), one.2.clone())), "{lines} to {to}: {moved:?}");
            }
            assert_eq!(moved.len(), if elsewhere { 2 } else { 3 }, "{lines}: {moved:?}");
            assert_eq!(links(&s, sheet), [(lands[3].to_owned(), "https://example.org/guide".to_owned())], "{lines}");
            run(&mut s, "edit.undo", json!({}));
            assert!(bare(&s).sheets == before, "{lines}, undone");
        }
    }
}

/// Turned, a note lands where its cell would; and where it would land past the edge of the sheet nothing is moved.
#[test]
fn notes_past_the_values_land_turned_and_never_off_the_sheet() {
    let start = |lines: &str, note: &str| {
        let mut s = session();
        run(&mut s, "cell.set", json!({"cell": "A1", "input": "1"}));
        run(&mut s, "comment.addNote", json!({"cell": note, "body": "past the values"}));
        run(&mut s, "edit.cut", json!({"range": lines}));
        s
    };
    for (lines, note, lands) in [("1:1", "F1", "C9"), ("A:A", "A6", "H4")] {
        let mut s = start(lines, note);
        run(&mut s, "edit.pasteSpecial", json!({"at": "C4", "what": "all", "transpose": true}));
        assert_eq!((comment(&s, note), comment(&s, lands)), (None, Some(vec!["past the values".to_owned()])), "{lines}");
    }
    for (lines, note, at, transpose) in
        [("1:1", "F1", "XFA4", false), ("A:A", "A6", "C1048574", false), ("1:1", "F1", "C1048574", true), ("A:A", "A20000", "C4", true)]
    {
        let mut s = start(lines, note);
        let before = s.doc().unwrap().wb.clone();
        let refused = s.execute("edit.pasteSpecial", json!({"at": at, "what": "all", "transpose": transpose})).unwrap_err().to_string();
        assert!(refused.contains("past the edge of the sheet"), "{lines} to {at}: {refused}");
        assert!(s.doc().unwrap().wb == before, "{lines} to {at}");
    }
}

/// Whoever asks where a paste writes is told of these cells too: where the notes were, and where they land.
#[test]
fn a_paste_names_the_cells_of_notes_past_the_values() {
    use kition_sheet_engine::cmd::edit::paste_areas;
    let mut s = session();
    run(&mut s, "cell.set", json!({"cell": "A1", "input": "1"}));
    run(&mut s, "comment.addNote", json!({"cell": "F1", "body": "past the values"}));
    let asked = |s: &Session| -> Vec<String> {
        paste_areas(s, s.clipboard.as_ref(), &json!({"at": "A4"}), true).unwrap().into_iter().map(|(_, area)| area.a1()).collect()
    };
    run(&mut s, "edit.cut", json!({"range": "1:1"}));
    assert_eq!(asked(&s), ["A4", "A1", "F4", "F1"]);
    // A copy of the row is one of its values.
    run(&mut s, "edit.copy", json!({"range": "1:1"}));
    assert_eq!(asked(&s), ["A4"]);
}
