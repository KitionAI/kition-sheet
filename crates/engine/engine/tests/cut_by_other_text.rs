//! A cut is completed by its own paste only: the same text put on the clipboard by another
//! application is pasted as that text, and the cut cells stay.

use kition_sheet_core::CellRef;
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn input(s: &Session, cell: &str) -> String {
    s.doc().unwrap().wb.active().unwrap().input_text(CellRef::parse(cell).unwrap())
}

/// `=1+1` in A1, cut; what the cut put on the clipboard.
fn cut() -> (Session, Json) {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "cell.set", json!({ "cell": "A1", "input": "=1+1" }));
    let copied = run(&mut s, "edit.cut", json!({ "range": "A1", "html": true }));
    assert_eq!(copied["text"], json!("2\n"), "the cell shows 2");
    (s, copied)
}

#[test]
fn the_same_text_from_elsewhere_leaves_the_cut_cells() {
    // Another workbook's copy of the same text, a web page, and a text editor.
    let mut other = Session::new();
    other.new_workbook();
    run(&mut other, "cell.set", json!({ "cell": "B4", "input": "2" }));
    let others = run(&mut other, "edit.copy", json!({ "range": "B4", "html": true }));
    for html in [others["html"].clone(), json!("<table><tr><td>2</td></tr></table>"), json!("<p>2</p>"), json!("")] {
        let (mut s, _) = cut();
        run(&mut s, "edit.paste", json!({ "at": "C1", "text": "2", "html": html }));
        assert_eq!((input(&s, "A1"), input(&s, "C1")), ("=1+1".into(), "2".into()), "{html}");
    }
}

#[test]
fn a_cut_is_completed_by_its_own_paste() {
    let (mut s, copied) = cut();
    run(&mut s, "edit.paste", json!({ "at": "C1", "text": "2", "html": copied["html"] }));
    assert_eq!((input(&s, "A1"), input(&s, "C1")), (String::new(), "=1+1".into()));
    // A clipboard that wrote the page over again, with its own quotes.
    let html = copied["html"].as_str().unwrap().replace('"', "'");
    let (mut s, _) = cut();
    run(&mut s, "edit.paste", json!({ "at": "C1", "text": "2", "html": html }));
    assert_eq!((input(&s, "A1"), input(&s, "C1")), (String::new(), "=1+1".into()));
    let mut other = Session::new();
    other.new_workbook();
    run(&mut other, "edit.paste", json!({ "at": "C1", "text": "2", "html": html }));
    assert_eq!(input(&other, "C1"), "=1+1", "another workbook takes the formula too");
    // A host that has the text alone.
    let (mut s, _) = cut();
    run(&mut s, "edit.paste", json!({ "at": "C1", "text": "2" }));
    assert_eq!((input(&s, "A1"), input(&s, "C1")), (String::new(), "=1+1".into()));
}
