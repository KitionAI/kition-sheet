//! A cell's comment is a `CommentThread` (KitModel M23, kit-data sheet.md Q3): anchored to the
//! cell by its sheet, row and column objects, its first `Comment` the comment and the rest its
//! replies, each with its writer's name and an empty principal when the engine wrote it; `kind`
//! says note or thread. Nothing in the sheet points at it. Rows inserted above move it with its
//! cell (its address and label follow), and a thread another writer made through the object model
//! reads as that cell's comment. A thread whose cell is deleted stays the same object, its anchor what
//! the cell was.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::{SharedBlobs, assert_kdm_state_clean, at, delete_rows, edit, first, insert_rows, peer, rich, sync};
use kition_kit::kdm::Origin;
use kition_sheet_model::{Comment, CommentInfo, LostThread};
use serde_json::json;

/// A thread the engine made: it has its own id (a GUID), which names its objects wherever its cell
/// moves (a comment a file gave no id is named by its place, `comment_key`).
fn thread() -> Comment {
    Comment {
        info: CommentInfo { id: "{5A1D7C00-0000-4000-8000-0000000000A1}".into(), ..Default::default() },
        author: "Ann".into(),
        text: "Check".into(),
        replies: vec![("Bo".into(), "Done".into())],
        threaded: true,
        resolved: true,
        hidden: true,
        ..Default::default()
    }
}

#[test]
fn a_comment_is_a_thread_anchored_to_its_cell_and_moves_with_it() {
    let blobs = SharedBlobs::default();
    let mut a = first(&rich(), &blobs);
    edit(&mut a, &blobs, |wb| {
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.comments.clear();
        sheet.comments.insert(at("C5"), thread());
        vec![]
    });
    let kdm_state = a.kdm_state();
    let sheet = kdm_state.list(&kdm_state.root_id().unwrap(), "sheets").unwrap()[0].clone();
    assert!(kdm_state.map_entries(&sheet, "comments").is_err(), "the sheet holds no comments");
    let threads = kdm_state.objects_of_type("CommentThread");
    assert_eq!(threads.len(), 1);
    let id = &threads[0];
    let anchor = kdm_state.get(id, "anchor").unwrap();
    let ids = a.model().ids().sheets[0].clone();
    assert_eq!(
        anchor,
        json!({ "ids": [ids.object.as_str(), ids.rows[4].as_str(), ids.cols[2].as_str()], "page": ids.object.as_str(), "label": "C5" })
    );
    assert_eq!(kdm_state.get(id, "kind").unwrap(), json!("thread"));
    assert_eq!(kdm_state.get(id, "resolved").unwrap(), json!(true));
    let comments = kdm_state.list(id, "comments").unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(kdm_state.get(&comments[0], "author").unwrap(), json!(""), "the engine wrote it: no principal");
    assert_eq!(kdm_state.get(&comments[0], "name").unwrap(), json!("Ann"));
    assert_eq!(kdm_state.text(&comments[1], "body").unwrap(), "Done");

    // Two rows inserted above: the thread is the same object, on C7.
    edit(&mut a, &blobs, |wb| vec![insert_rows(wb, 0, 1, 2)]);
    assert_eq!(a.model().workbook.sheets[0].comments.get(&at("C7")), Some(&thread()));
    assert_eq!(a.kdm_state().objects_of_type("CommentThread"), threads);
    assert_eq!(a.kdm_state().get(id, "anchor").unwrap()["label"], json!("C7"));
    assert_eq!(a.kdm_state().get(id, "address").unwrap(), json!(format!("{}!C7", a.model().workbook.sheets[0].sheet_id)));
    assert_kdm_state_clean(a.kdm_state());

    // Deleted from the view: the thread and its comments go.
    edit(&mut a, &blobs, |wb| {
        wb.sheet_mut(0).unwrap().comments.clear();
        vec![]
    });
    assert!(a.kdm_state().objects_of_type("CommentThread").is_empty());
    assert!(a.kdm_state().objects_of_type("Comment").is_empty());
}

#[test]
fn a_thread_made_through_the_object_model_reads_as_the_cells_comment() {
    let blobs = SharedBlobs::default();
    let mut a = first(&rich(), &blobs);
    let ids = a.model().ids().sheets[0].clone();
    a.record(&Origin::system("test"), |tx| {
        let comment = tx.create(
            "Comment",
            [("author".to_owned(), json!("principal-7")), ("created".to_owned(), json!("2026-12-03T00:00:00Z"))].into_iter().collect(),
        )?;
        tx.text_insert(&comment, "body", 0, "From an agent")?;
        let anchor = json!({ "ids": [ids.object.as_str(), ids.rows[1].as_str(), ids.cols[3].as_str()], "page": ids.object.as_str() });
        let thread = tx.create("CommentThread", [("anchor".to_owned(), anchor)].into_iter().collect())?;
        tx.list_insert(&thread, "comments", 0, &comment)?;
        Ok(())
    })
    .unwrap();
    let mut b = peer(&a, 2, &blobs);
    sync(&mut a, &mut b);
    // A comment made with only a principal shows that.
    let expected = Comment {
        author: "principal-7".into(),
        text: "From an agent".into(),
        replies: vec![],
        threaded: true,
        resolved: false,
        hidden: true,
        ..Default::default()
    };
    assert_eq!(b.model().workbook.sheets[0].comments.get(&at("D2")), Some(&expected));
    let (read, _) = kdm_model::read_document(a.kdm_state(), &blobs).unwrap();
    assert_eq!(read.sheets[0].comments.get(&at("D2")), Some(&expected));
}

/// A collaborator deleting a comment changes only its thread: the peer's view loses it too.
#[test]
fn a_comment_a_collaborator_deletes_goes_from_the_view() {
    let blobs = SharedBlobs::default();
    let mut a = first(&rich(), &blobs);
    let mut b = peer(&a, 2, &blobs);
    edit(&mut a, &blobs, |wb| {
        wb.sheet_mut(0).unwrap().comments.insert(at("F9"), thread());
        vec![]
    });
    sync(&mut a, &mut b);
    assert_eq!(b.model().workbook.sheets[0].comments.get(&at("F9")), Some(&thread()));
    edit(&mut b, &blobs, |wb| {
        wb.sheet_mut(0).unwrap().comments.remove(&at("F9"));
        vec![]
    });
    sync(&mut b, &mut a);
    assert_eq!(a.model().workbook.sheets[0].comments.get(&at("F9")), None);
}

/// What a file says of a comment beyond its writer and text goes through the KDM state and to a
/// peer: each comment's id, person, time and mentions, a note's runs (with its writer's name
/// line) and its box, and the workbook's persons.
#[test]
fn what_the_file_says_of_a_comment_reaches_the_peer() {
    use kition_sheet_model::{CommentInfo, Mention, NoteShape, Person, RichText, RunFont, TextRun};
    let blobs = SharedBlobs::default();
    let mut a = first(&rich(), &blobs);
    let mut b = peer(&a, 2, &blobs);
    let info = |id: &str, when: &str| CommentInfo {
        id: id.into(),
        person: format!("person-{id}"),
        created: when.into(),
        mentions: vec![],
        principal: format!("user:{id}"),
    };
    let mut thread = thread();
    thread.info = info("{A}", "2026-03-04T05:06:07.89");
    thread.reply_info = vec![CommentInfo {
        mentions: vec![Mention { person: "person-{A}".into(), id: "{M}".into(), start: 0, length: 4 }],
        ..info("{B}", "2026-03-04T06:00:00Z")
    }];
    let bold = RunFont { bold: Some(true), ..RunFont::default() };
    let note = Comment {
        author: "Cy".into(),
        text: "Count them".into(),
        hidden: false,
        info: CommentInfo { id: "{N}".into(), ..CommentInfo::default() },
        rich: Some(RichText { runs: vec![TextRun::new("Cy:", bold), TextRun::new("\nCount them", RunFont::default())] }),
        shape: Some(NoteShape {
            anchor: [2, 10, -1, 4, 5, 20, 5, 6],
            style: "position:absolute;width:150pt;height:80pt".into(),
            fill: "#e2efda".into(),
            stroke: String::new(),
        }),
        ..Comment::default()
    };
    let persons =
        vec![Person { display_name: "Ann".into(), id: "person-{A}".into(), user_id: Some("ann@example.org".into()), provider_id: Some("AD".into()) }];
    edit(&mut a, &blobs, |wb| {
        wb.persons = persons.clone();
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.comments.clear();
        sheet.comments.insert(at("C5"), thread.clone());
        sheet.comments.insert(at("E2"), note.clone());
        vec![]
    });
    sync(&mut a, &mut b);
    let seen = &b.model().workbook;
    assert_eq!(seen.sheets[0].comments.get(&at("C5")), Some(&thread));
    assert_eq!(seen.sheets[0].comments.get(&at("E2")), Some(&note));
    assert_eq!(seen.persons, persons);
    let (read, _) = kdm_model::read_document(a.kdm_state(), &blobs).unwrap();
    assert_eq!(read.sheets[0].comments.get(&at("E2")), Some(&note));
    assert_kdm_state_clean(a.kdm_state());
}

/// Row `at` of the first sheet deleted, the threads on it told of in `lost` as the engine tells of them.
fn delete_row(wb: &mut kition_sheet_model::Workbook, at: u32, lost: Vec<LostThread>) -> Vec<kdm_model::StructuralEdit> {
    for thread in &lost {
        let ids: Vec<String> = thread.comment.ids().collect();
        wb.sheet_mut(0).unwrap().comments.retain(|_, comment| !comment.ids().any(|id| ids.contains(&id)));
    }
    wb.lost_threads.extend(lost);
    vec![delete_rows(wb, 0, at, 1)]
}

fn lost(comment: Comment) -> LostThread {
    LostThread { label: "Data!C5".into(), quote: "7".into(), comment }
}

/// A thread whose row is deleted is the same object, on no cell: a peer reads it so, an undo puts it
/// back, and only deleting it takes it out.
#[test]
fn a_thread_without_a_cell_is_the_same_object_with_what_its_cell_was() {
    let blobs = SharedBlobs::default();
    let mut a = first(&rich(), &blobs);
    edit(&mut a, &blobs, |wb| {
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.comments.clear();
        sheet.comments.insert(at("C5"), thread());
        vec![]
    });
    let mut b = peer(&a, 2, &blobs);
    let held = a.kdm_state().objects_of_type("CommentThread");
    edit(&mut a, &blobs, |wb| delete_row(wb, 4, vec![lost(thread())]));
    let kdm_state = a.kdm_state();
    assert_eq!(kdm_state.objects_of_type("CommentThread"), held, "the same thread");
    assert_eq!(kdm_state.get(&held[0], "anchor").unwrap(), json!({ "label": "Data!C5", "quote": "7" }));
    assert_eq!(kdm_state.get(&held[0], "address").unwrap(), json!(null));
    assert_kdm_state_clean(kdm_state);
    sync(&mut a, &mut b);
    assert_eq!(b.model().workbook.lost_threads, [lost(thread())]);
    let (read, _) = kdm_model::read_document(a.kdm_state(), &blobs).unwrap();
    assert_eq!(read.lost_threads, [lost(thread())]);
    assert!(read.sheets[0].comments.is_empty());
    edit(&mut b, &blobs, |wb| {
        wb.lost_threads.clear();
        vec![]
    });
    sync(&mut a, &mut b);
    assert!(a.model().workbook.lost_threads.is_empty());
    assert!(a.kdm_state().objects_of_type("CommentThread").is_empty() && a.kdm_state().objects_of_type("Comment").is_empty());
}

/// One deletes the row while another answers the thread on it, or starts one there: both threads stay.
#[test]
fn what_another_writes_on_a_row_that_is_deleted_stays() {
    let blobs = SharedBlobs::default();
    let mut a = first(&rich(), &blobs);
    edit(&mut a, &blobs, |wb| {
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.comments.clear();
        sheet.comments.insert(at("C5"), thread());
        vec![]
    });
    let mut b = peer(&a, 2, &blobs);
    edit(&mut a, &blobs, |wb| delete_row(wb, 4, vec![lost(thread())]));
    let started =
        Comment { info: CommentInfo { id: "{5A1D7C00-0000-4000-8000-0000000000B2}".into(), ..Default::default() }, replies: vec![], ..thread() };
    edit(&mut b, &blobs, |wb| {
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.comments.get_mut(&at("C5")).unwrap().push_reply("Cy".into(), "Not yet".into(), CommentInfo::default());
        sheet.comments.insert(at("D5"), started.clone());
        vec![]
    });
    sync(&mut a, &mut b);
    for session in [&a, &b] {
        let wb = &session.model().workbook;
        assert!(wb.sheets[0].comments.is_empty(), "{:?}", wb.sheets[0].comments);
        let threads: Vec<(&str, usize)> = wb.lost_threads.iter().map(|lost| (lost.label.as_str(), lost.comment.replies.len())).collect();
        assert_eq!(threads.iter().filter(|thread| **thread == ("Data!C5", 2)).count(), 1, "the answer is in its thread: {threads:?}");
        assert_eq!(threads.iter().filter(|thread| **thread == ("Data!D5", 0)).count(), 1, "the new thread is there: {threads:?}");
        assert_kdm_state_clean(session.kdm_state());
    }
}
