//! The editor enables this policy at open. Workbook bytes, history and other sessions do not carry it.
use kition_sheet_engine::{DocState, Origin, Session, io};
use serde_json::{Value, json};

fn workbook() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.set", json!({"cell":"B4", "input":"42"})).unwrap();
    s.execute("comment.add", json!({"cell":"B4", "body":"Original", "author":"Owner"})).unwrap();
    s.execute("comment.addNote", json!({"cell":"C5", "body":"Keep this note", "author":"Owner"})).unwrap();
    reopen(&s)
}

fn reopen(s: &Session) -> Session {
    let bytes = io::save_bytes(&s.doc().unwrap().wb, "test.xlsx").unwrap();
    let (wb, _) = io::open_bytes("test.xlsx", &bytes).unwrap();
    let mut next = Session::new();
    next.add_document(DocState::new(wb, None, "test".into()));
    next
}

fn threads(s: &mut Session) -> Value {
    s.execute("comment.list", json!({})).unwrap()
}

#[test]
fn protected_file_comments_survive_paste_clear_undo_redo_and_save() {
    let mut s = workbook();
    s.protect_file_comments();
    let original = threads(&mut s);
    assert_eq!(original.as_array().unwrap().len(), 2);
    for cmd in ["add", "addNote", "edit", "reply", "move", "resolve", "delete", "showNote"] {
        let error = s.execute(&format!("comment.{cmd}"), json!({"cell":"B4", "body":"Changed"})).unwrap_err();
        assert!(error.to_string().contains("read-only"), "{cmd}: {error}");
    }
    s.execute("edit.copy", json!({"range":"B4"})).unwrap();
    assert!(s.execute("edit.pasteSpecial", json!({"at":"E6", "what":"comments"})).is_err());
    s.execute("edit.paste", json!({"at":"C5"})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell":"C5"})).unwrap()["value"], 42.0);
    s.execute("edit.pasteSpecial", json!({"at":"E6", "what":"all"})).unwrap();
    s.execute("edit.clearAll", json!({"range":"B4:C5"})).unwrap();
    for command in ["edit.undo", "edit.redo"] {
        s.execute(command, json!({})).unwrap();
        let current = threads(&mut s);
        assert_eq!(current.as_array().unwrap().len(), 2);
        for i in 0..2 {
            assert_eq!(current[i]["comments"], original[i]["comments"]);
        }
    }
    s.execute("sheet.move", json!({"to":1, "copy":true})).unwrap();
    let mut saved = reopen(&s);
    let current = threads(&mut saved);
    assert_eq!(current.as_array().unwrap().len(), 2);
    for i in 0..2 {
        assert_eq!(current[i]["id"], original[i]["id"]);
        assert_eq!(current[i]["comments"], original[i]["comments"]);
    }
    // Reopening normally retains the workbook's original editing behavior.
    saved.execute("edit.copy", json!({"sheet":"Sheet1", "range":"B4"})).unwrap();
    saved.execute("edit.pasteSpecial", json!({"at":"E6", "what":"comments"})).unwrap();
    assert_eq!(threads(&mut saved).as_array().unwrap().len(), 3);
    saved.execute("edit.clearAll", json!({"range":"E6"})).unwrap();
    assert_eq!(threads(&mut saved).as_array().unwrap().len(), 2);
}

#[test]
fn protected_threads_follow_their_cells_when_rows_move() {
    let mut s = workbook();
    s.protect_file_comments();
    s.execute("row.insert", json!({"rows":"1:1"})).unwrap();
    assert_eq!(threads(&mut s)[0]["id"], "Sheet1!B5");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(threads(&mut s)[0]["id"], "Sheet1!B4");
    s.execute("sheet.insert", json!({"name":"Other"})).unwrap();
    let version = s.version().unwrap();
    for (id, args) in [
        ("row.delete", json!({"sheet":"Sheet1", "rows":"4:4"})),
        ("cell.delete", json!({"sheet":"Sheet1", "range":"C5"})),
        ("sheet.delete", json!({"sheet":"Sheet1"})),
    ] {
        assert!(s.execute(id, args).unwrap_err().to_string().contains("read-only"), "{id}");
        assert_eq!(s.version().unwrap(), version);
    }
}

#[test]
fn protected_threads_move_with_dragged_cells_but_cannot_overwrite_a_note() {
    let mut s = workbook();
    s.protect_file_comments();
    let original = threads(&mut s);
    let version = s.version().unwrap();
    let error = s.execute("edit.moveCells", json!({"from":"B4", "to":"C5"})).unwrap_err();
    assert!(error.to_string().contains("read-only"));
    assert_eq!(s.version().unwrap(), version);
    assert_eq!(threads(&mut s), original);
    s.execute("edit.moveCells", json!({"from":"B4", "to":"C4"})).unwrap();
    let moved = threads(&mut s);
    assert_eq!(moved[0]["id"], "Sheet1!C4");
    assert_eq!(moved[0]["comments"], original[0]["comments"]);
    assert_eq!(moved[1], original[1]);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(threads(&mut s), original);
}

#[test]
fn protected_history_keeps_reordering_sheets_with_comments() {
    let mut s = workbook();
    s.execute("sheet.insert", json!({"name":"Other"})).unwrap();
    s.execute("comment.add", json!({"cell":"B4", "body":"Other thread"})).unwrap();
    let original = threads(&mut s);
    s.execute("sheet.move", json!({"sheet":"Other", "to":0})).unwrap();
    s.protect_file_comments();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.sheet_index("Other"), Some(1));
    assert_eq!(threads(&mut s), original);
    assert!(s.execute("edit.undo", json!({})).is_err());
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.sheet_index("Other"), Some(0));
}

#[test]
fn enabling_protection_keeps_cell_history_but_cannot_undo_or_redo_old_comments() {
    let mut s = workbook();
    s.execute("comment.edit", json!({"cell":"B4", "body":"Keep"})).unwrap();
    s.execute("cell.set", json!({"cell":"A1", "input":"1"})).unwrap();
    s.execute("comment.delete", json!({"cell":"B4"})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    s.protect_file_comments();
    assert!(s.execute("edit.redo", json!({})).is_err());
    s.execute("edit.undo", json!({"steps":10})).unwrap();
    assert_eq!(threads(&mut s)[0]["comments"][0]["body"], "Keep");
    assert!(s.execute("edit.undo", json!({})).is_err());
    s.protect_file_comments();
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell":"A1"})).unwrap()["value"], 1.0);
}

#[test]
fn protection_starts_a_new_live_history_for_each_scope() {
    use kdm_model::kition_kit::kdm::live_port::LiveRequest;
    let mut s = workbook();
    LiveRequest::Start(0).through(|key| s.import_changes(key).map_err(|e| e.to_string()), str::to_owned).unwrap();
    s.execute("comment.edit", json!({"cell":"B4", "body":"Keep"})).unwrap();
    s.execute("comment.delete", json!({"cell":"B4"})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    let agent = Origin::agent("reviewer");
    s.execute_as("comment.resolve", json!({"cell":"B4"}), &agent).unwrap();
    s.protect_file_comments();
    let protected = threads(&mut s);
    for id in ["edit.undo", "edit.redo"] {
        assert!(s.execute(id, json!({})).is_err());
        assert!(s.execute_as(id, json!({}), &agent).is_err());
    }
    s.execute("cell.set", json!({"cell":"A1","input":"3"})).unwrap();
    s.execute("edit.undo", json!({"steps":5})).unwrap();
    assert_eq!(threads(&mut s), protected);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell":"A1"})).unwrap()["value"], 3.0);
}

#[test]
fn protection_rejects_local_comment_changes_but_keeps_cell_drafts_restores_and_sync() {
    let mut s = workbook();
    let version = s.version().unwrap();
    let snapshot = s.snapshot().unwrap();
    let mut draft = Session::new();
    draft.open_snapshot(&snapshot, s.blobs().unwrap()).unwrap();
    let origin = Origin::person("reviewer");
    s.protect_file_comments();
    draft.execute("cell.set", json!({"cell":"A1", "input":"21"})).unwrap();
    draft.execute("row.insert", json!({"rows":"2:2"})).unwrap();
    s.merge_changes(&draft.export_changes(&version).unwrap(), &origin).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell":"A1"})).unwrap()["value"], 21.0);
    assert_eq!(threads(&mut s)[0]["id"], "Sheet1!B5");
    s.restore_state(&snapshot, &origin).unwrap();
    assert_eq!(threads(&mut s)[0]["id"], "Sheet1!B4");
    let before = s.version().unwrap();
    draft.open_snapshot(&s.snapshot().unwrap(), s.blobs().unwrap()).unwrap();
    draft.execute("comment.delete", json!({"cell":"B4"})).unwrap();
    let changes = draft.export_changes(&before).unwrap();
    assert!(s.merge_changes(&changes, &origin).unwrap_err().to_string().contains("read-only"));
    assert!(s.restore_state(&draft.snapshot().unwrap(), &origin).unwrap_err().to_string().contains("read-only"));
    assert_eq!(s.version().unwrap(), before);
    assert_eq!(threads(&mut s).as_array().unwrap().len(), 2);
    s.import_changes(&changes).unwrap();
    assert_eq!(threads(&mut s).as_array().unwrap().len(), 1);
}
