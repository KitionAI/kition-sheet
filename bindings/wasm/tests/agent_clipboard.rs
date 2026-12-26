//! The clipboard is the person's (agent-interface standard R5): an agent's call has one of its own,
//! empty when the call starts and gone when it ends, and never reads, changes or moves what the
//! person copied or cut, also when a step fails. The calls here run as kition-sdk's editor runs them:
//! each step in the agent's editor state, the person's put back after it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// One call of an agent, step by step; the first failure ends it, its steps before undone.
fn call(doc: &mut SheetDocument, steps: &[(&str, Value)]) -> Result<Vec<Value>, String> {
    let agent = Origin::agent("agent:test");
    let (mut state, mut done, mut changed) = (Value::Null, Vec::new(), 0);
    let mut step = |doc: &mut SheetDocument, command: &str, params: &Value| {
        let person = doc.editor_state();
        if !state.is_null() {
            doc.restore_editor_state(&state).unwrap();
        }
        let answer = doc.execute_as(command, params.clone(), &agent);
        if answer.is_ok() {
            state = doc.editor_state();
        }
        doc.restore_editor_state(&person).unwrap();
        assert_eq!(doc.editor_state(), person, "the person's state is back");
        answer
    };
    for (command, params) in steps {
        let before = doc.revision();
        match step(doc, command, params) {
            Ok(answer) => done.push(answer),
            Err(error) => {
                for _ in 0..changed {
                    step(doc, "edit.undo", &json!({ "scope": "agent" })).unwrap();
                }
                return Err(error);
            }
        }
        changed += usize::from(doc.revision() != before);
    }
    Ok(done)
}

fn value(doc: &mut SheetDocument, cell: &str) -> Value {
    doc.execute("cell.get", json!({ "cell": cell })).unwrap()["value"].clone()
}

/// A workbook with `cut` in A1, `other` in A3, and A1 cut by the person, not pasted yet.
fn with_a_cut() -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["cut"], [null], ["other"]] })).unwrap();
    doc.execute("edit.cut", json!({ "range": "A1" })).unwrap();
    doc
}

fn copied(doc: &SheetDocument) -> Value {
    doc.inspect().unwrap()["copied"].clone()
}

/// The person's cut is still pending, and pastes.
fn the_cut_still_pastes(doc: &mut SheetDocument) {
    assert_eq!((copied(doc)["range"].clone(), value(doc, "A1")), (json!("A1"), json!("cut")));
    doc.execute("edit.paste", json!({ "at": "F1" })).unwrap();
    assert_eq!((value(doc, "A1"), value(doc, "F1")), (Value::Null, json!("cut")));
}

#[test]
fn an_agents_paste_does_not_move_what_the_person_cut() {
    let mut doc = with_a_cut();
    let revision = doc.revision();
    let error = call(&mut doc, &[("edit.paste", json!({ "at": "D4" }))]).unwrap_err();
    for word in ["edit.copy", "same call", "range.setValues"] {
        assert!(error.contains(word), "{error:?} names {word}");
    }
    assert_eq!((value(&mut doc, "D4"), doc.revision()), (Value::Null, revision), "nothing pasted");
    // Text the call gives is written as text, also when the person cut the same.
    call(&mut doc, &[("edit.paste", json!({ "at": "D5", "text": "cut" }))]).unwrap();
    assert_eq!(value(&mut doc, "D5"), json!("cut"));
    let error = call(&mut doc, &[("edit.clearClipboard", json!({}))]).unwrap_err();
    assert!(error.contains("edit.copy"), "{error}");
    the_cut_still_pastes(&mut doc);
}

#[test]
fn a_call_pastes_what_it_copied_and_the_next_call_starts_empty() {
    let mut doc = with_a_cut();
    let copy = ("edit.copy", json!({ "range": "A3" }));
    let steps = [
        copy.clone(),
        ("range.setValues", json!({ "range": "C1", "values": [[1]] })),
        ("edit.paste", json!({ "at": "D3" })),
        ("edit.paste", json!({ "at": "D4" })),
        ("edit.cut", json!({ "range": "D4" })),
        ("edit.paste", json!({ "at": "E4" })),
    ];
    call(&mut doc, &steps).unwrap();
    assert_eq!(["A3", "D3", "D4", "E4"].map(|cell| value(&mut doc, cell)), [json!("other"), json!("other"), Value::Null, json!("other")]);
    // A cut pastes once.
    let error =
        call(&mut doc, &[("edit.cut", json!({ "range": "E4" })), ("edit.paste", json!({ "at": "E5" })), ("edit.paste", json!({ "at": "E6" }))]);
    assert!(error.is_err());
    assert_eq!([value(&mut doc, "E4"), value(&mut doc, "E5")], [json!("other"), Value::Null], "rolled back");
    call(&mut doc, &[copy]).unwrap();
    let error = call(&mut doc, &[("edit.paste", json!({ "at": "H1" }))]).unwrap_err();
    assert!(error.contains("copied nothing"), "{error}");
    the_cut_still_pastes(&mut doc);
}

#[test]
fn a_failed_call_leaves_the_persons_clipboard() {
    let mut doc = with_a_cut();
    let steps = [
        ("edit.copy", json!({ "range": "A3" })),
        ("edit.paste", json!({ "at": "D3" })),
        ("range.setValues", json!({ "range": "not a range", "values": [[1]] })),
    ];
    call(&mut doc, &steps).unwrap_err();
    assert_eq!(value(&mut doc, "D3"), Value::Null, "rolled back");
    the_cut_still_pastes(&mut doc);
}

/// An agent's edit that moves cells leaves the person's cut pending, and pasting it then moves no
/// other cells: a cut whose cells changed ended.
#[test]
fn a_cut_whose_cells_an_agent_moved_pastes_nothing() {
    for (paste, params) in [("edit.paste", json!({ "at": "F1", "text": "cut" })), ("edit.pasteSpecial", json!({ "at": "F1", "what": "all" }))] {
        let mut doc = with_a_cut();
        call(&mut doc, &[("row.insert", json!({ "rows": "1:1" })), ("range.setValues", json!({ "range": "A1", "values": [["new"]] }))]).unwrap();
        let _ = doc.execute(paste, params);
        assert_eq!(["A1", "A2", "F1"].map(|cell| value(&mut doc, cell)), [json!("new"), json!("cut"), Value::Null], "{paste}");
    }
}

/// The copy a call's steps are planned on has that call's clipboard, not the person's.
#[test]
fn a_planned_call_has_its_own_clipboard() {
    let mut doc = with_a_cut();
    doc.version().unwrap();
    let agent = Origin::agent("agent:test");
    let person = doc.editor_state();
    let mut plan = doc.fork_for_premises().unwrap();
    plan.execute_as("edit.paste", json!({ "at": "D4" }), &agent).unwrap_err();
    doc.execute_as("edit.copy", json!({ "range": "A3" }), &agent).unwrap();
    let mut plan = doc.fork_for_premises().unwrap();
    plan.execute_as("edit.paste", json!({ "at": "D4" }), &agent).unwrap();
    assert_eq!(value(&mut plan, "D4"), json!("other"));
    doc.restore_editor_state(&person).unwrap();
    the_cut_still_pastes(&mut doc);
}

/// On a draft the editor runs an agent's steps without its editor state: a copy still pastes.
#[test]
fn a_draft_pastes_what_its_steps_copied() {
    let mut draft = SheetDocument::create("Draft.xlsx", 0, 0).unwrap();
    let agent = Origin::agent("agent:test");
    let mut run = |command: &str, params: Value| draft.execute_as(command, params, &agent).unwrap();
    run("range.setValues", json!({ "range": "A1", "values": [["drafted"]] }));
    run("edit.copy", json!({ "range": "A1" }));
    run("edit.paste", json!({ "at": "B2" }));
    assert_eq!(value(&mut draft, "B2"), json!("drafted"));
}

/// A paste goes to the sheet its cell names, with the person's sheet, selection and cut as they were.
#[test]
fn an_agent_pastes_on_the_sheet_it_names() {
    let mut doc = with_a_cut();
    doc.execute("sheet.insert", json!({ "name": "Archive" })).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": 0 })).unwrap();
    let on = |doc: &mut SheetDocument, cell: &str| doc.execute("cell.get", json!({ "cell": cell })).unwrap()["value"].clone();
    let first = doc.inspect().unwrap()["workbook"]["sheets"][0]["name"].as_str().unwrap().to_owned();
    call(&mut doc, &[("edit.paste", json!({ "at": "Archive!B7", "text": "42" }))]).unwrap();
    assert_eq!((on(&mut doc, "Archive!B7"), on(&mut doc, "B7")), (json!(42.0), Value::Null));
    call(&mut doc, &[("edit.copy", json!({ "range": "A3" })), ("edit.paste", json!({ "at": "Archive!C7" }))]).unwrap();
    call(&mut doc, &[("edit.cut", json!({ "range": "Archive!C7" })), ("edit.paste", json!({ "at": format!("{first}!D7") }))]).unwrap();
    assert_eq!((on(&mut doc, "Archive!C7"), on(&mut doc, "D7")), (Value::Null, json!("other")));
    // Straight to the document, as one call: the person's view stays.
    let before = doc.editor_state();
    doc.execute_as("edit.paste", json!({ "at": "Archive!E7", "text": "1" }), &Origin::agent("agent:test")).unwrap();
    assert_eq!(doc.editor_state(), before);
    the_cut_still_pastes(&mut doc);
}

/// However the address of a paste is written, the facts the call holds are those of the cell it writes.
#[test]
fn an_address_reads_the_same_for_the_facts_and_the_write() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("sheet.insert", json!({ "name": "Archive" })).unwrap();
    doc.execute("cell.set", json!({ "cell": "Archive!F1", "input": "mine" })).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": 0 })).unwrap();
    doc.execute("select.set", json!({ "range": "F1" })).unwrap();
    doc.version().unwrap();
    let facts = |doc: &mut SheetDocument, at: &str| {
        let under = doc.under("edit.paste", &json!({ "at": at, "text": "43" })).unwrap();
        assert!(under.is_some());
        serde_json::to_value(under).unwrap()
    };
    for (at, cell) in [("Archive!B9:B9", "Archive!B9"), ("Archive!B11 ", "Archive!B11"), ("Archive!C14:B13", "Archive!B13")] {
        assert_eq!(facts(&mut doc, at), facts(&mut doc, cell), "{at}");
        call(&mut doc, &[("edit.paste", json!({ "at": at, "text": "43" }))]).unwrap();
        assert_eq!((value(&mut doc, cell), value(&mut doc, "Archive!F1")), (json!(43.0), json!("mine")), "{at}");
    }
}
