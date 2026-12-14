//! The editor enables this policy at open. Workbook bytes, history and other sessions do not carry it.
use kition_sheet_engine::{DocState, Session, io};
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
}
