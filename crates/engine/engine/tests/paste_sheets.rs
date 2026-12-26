//! A paste goes to the sheet its cell names (`Archive!B7`), whichever sheet is in view; the sheet
//! in view and its selection stay. Moving cells stays on the sheet in view: another one is refused.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use kition_sheet_engine::cmd::edit::paste_areas;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// `Data` in view with 1, 2 in A1:A2 and C1 selected, and an empty `Archive`.
fn books() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.rename", json!({"name": "Data"}));
    run(&mut s, "sheet.insert", json!({"name": "Archive"}));
    run(&mut s, "sheet.activate", json!({"sheet": "Data"}));
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [[1], ["=A1+1"]]}));
    run(&mut s, "select.set", json!({"range": "C1"}));
    s
}

fn value(s: &Session, sheet: &str, cell: &str) -> Value {
    let wb = &s.doc().unwrap().wb;
    wb.sheet(wb.sheet_index(sheet).unwrap()).unwrap().value(CellRef::parse(cell).unwrap())
}

/// What the paste names is what is leased for it.
fn leased(s: &Session, params: &Json) -> Vec<String> {
    let wb = &s.doc().unwrap().wb;
    let areas = paste_areas(s, s.clipboard.as_ref(), params, true).unwrap();
    areas.iter().map(|(i, r)| format!("{}!{}", wb.sheet(*i).unwrap().name, r.a1())).collect()
}

fn in_view(s: &Session) -> (String, String) {
    let d = s.doc().unwrap();
    (d.wb.active().unwrap().name.clone(), d.selection.a1())
}

#[test]
fn text_and_tables_paste_on_the_sheet_named() {
    let html = "<table><tr><td>x</td><td>y</td></tr></table>";
    for params in [json!({"at": "Archive!B7", "text": "42\t43"}), json!({"at": "Archive!B7", "html": html, "text": "x\ty"})] {
        let mut s = books();
        assert_eq!(leased(&s, &params), ["Archive!B7:C7"], "{params}");
        run(&mut s, "edit.paste", params.clone());
        assert_eq!((value(&s, "Data", "B7"), value(&s, "Data", "C7")), (Value::Empty, Value::Empty), "{params}");
        assert!(!value(&s, "Archive", "B7").is_empty() && !value(&s, "Archive", "C7").is_empty(), "{params}");
        assert_eq!(in_view(&s), ("Data".to_owned(), "C1".to_owned()));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(value(&s, "Archive", "B7"), Value::Empty);
    }
}

#[test]
fn a_copy_and_a_cut_paste_on_the_sheet_named() {
    let mut s = books();
    run(&mut s, "edit.copy", json!({"range": "A1:A2"}));
    let at = json!({"at": "Archive!B7"});
    assert_eq!(leased(&s, &at), ["Archive!B7:B8"]);
    assert_eq!(run(&mut s, "edit.paste", at.clone()), json!({"pasted": "B7:B8"}));
    assert_eq!((value(&s, "Archive", "B7"), value(&s, "Archive", "B8")), (Value::Number(1.0), Value::Number(2.0)));
    assert_eq!((value(&s, "Data", "B7"), value(&s, "Data", "A1")), (Value::Empty, Value::Number(1.0)));
    assert_eq!(in_view(&s), ("Data".to_owned(), "C1".to_owned()));
    // The same with `sheet` beside the cell.
    run(&mut s, "edit.paste", json!({"sheet": "Archive", "at": "D7"}));
    assert_eq!((value(&s, "Archive", "D8"), value(&s, "Data", "D8")), (Value::Number(2.0), Value::Empty));
    // Values only.
    run(&mut s, "edit.pasteSpecial", json!({"at": "Archive!F7", "what": "values"}));
    assert_eq!((value(&s, "Archive", "F8"), value(&s, "Data", "F8")), (Value::Number(2.0), Value::Empty));

    let mut s = books();
    run(&mut s, "edit.cut", json!({"range": "A1:A2"}));
    assert_eq!(leased(&s, &at), ["Archive!B7:B8", "Data!A1:A2"]);
    run(&mut s, "edit.paste", at);
    assert_eq!((value(&s, "Archive", "B7"), value(&s, "Archive", "B8")), (Value::Number(1.0), Value::Number(2.0)));
    assert_eq!((value(&s, "Data", "A1"), value(&s, "Data", "B7")), (Value::Empty, Value::Empty));
}

#[test]
fn a_sheet_that_is_not_there_or_named_twice_is_refused() {
    for params in [
        json!({"at": "Nowhere!B7", "text": "42"}),
        json!({"sheet": "Data", "at": "Archive!B7", "text": "42"}),
        json!({"sheet": 0, "at": "Archive!B7", "text": "42"}),
    ] {
        let mut s = books();
        assert!(s.execute("edit.paste", params.clone()).is_err(), "{params}");
        assert!(paste_areas(&s, None, &params, true).is_err(), "{params}");
        assert_eq!((value(&s, "Data", "B7"), value(&s, "Archive", "B7")), (Value::Empty, Value::Empty), "{params}");
    }
    let mut s = books();
    run(&mut s, "edit.paste", json!({"sheet": "archive", "at": "Archive!B7", "text": "42"}));
    assert_eq!(value(&s, "Archive", "B7"), Value::Number(42.0));
}

/// However an address is written, the cell a paste is told is the cell it writes: a range gives its
/// upper-left cell, and only a call without `at` pastes at the selection.
#[test]
fn a_paste_writes_the_cell_its_address_reads_as() {
    for at in ["Archive!B7", "Archive!B7:B7", "Archive!B7 ", "Archive!$B$7", "Archive!C9:B7", "'Archive'! B7"] {
        let html = json!("<table><tr><td>42</td></tr></table>");
        for params in [json!({"at": at, "text": "42"}), json!({"at": at, "text": "42", "html": html}), json!({"at": at})] {
            let mut s = books();
            run(&mut s, "cell.set", json!({"cell": "Archive!C1", "input": "mine"}));
            run(&mut s, "cell.set", json!({"cell": "A1", "input": "42"}));
            run(&mut s, "edit.copy", json!({"range": "A1"}));
            assert_eq!(leased(&s, &params), ["Archive!B7"], "{params}");
            run(&mut s, "edit.paste", params.clone());
            assert_eq!(value(&s, "Archive", "B7"), Value::Number(42.0), "{params}");
            assert_eq!((value(&s, "Archive", "C1"), value(&s, "Data", "C1")), (Value::text("mine"), Value::Empty), "{params}");
        }
    }
    for at in ["Archive!", "Archive!B", "Archive!B7:", "Archive!B7,C9", "seven"] {
        let mut s = books();
        let before = s.doc().unwrap().wb.clone();
        let error = s.execute("edit.paste", json!({"at": at, "text": "42"})).unwrap_err().to_string();
        assert!(error.contains(&format!("got `{at}`")), "{error}");
        assert!(std::sync::Arc::ptr_eq(&before, &s.doc().unwrap().wb), "{at}");
    }
    let mut s = books();
    run(&mut s, "edit.paste", json!({"at": null, "text": "42"}));
    assert_eq!(value(&s, "Data", "C1"), Value::Number(42.0));
}

/// The same for the other places a call gives as a cell.
#[test]
fn a_cell_given_as_a_range_is_not_the_selected_one() {
    let mut s = books();
    run(&mut s, "cell.set", json!({"cell": "B7:B7", "input": "42"}));
    assert_eq!((value(&s, "Data", "B7"), value(&s, "Data", "C1")), (Value::Number(42.0), Value::Empty));
    run(&mut s, "sparkline.insert", json!({"range": "A1:A2", "location": "E2 ", "kind": "line"}));
    assert_eq!(s.doc().unwrap().wb.active().unwrap().sparklines.first().unwrap().cell, CellRef::parse("E2").unwrap());
}

#[test]
fn cells_are_not_moved_on_a_sheet_the_call_did_not_name() {
    for params in [json!({"from": "Archive!A1", "to": "B7"}), json!({"from": "A1", "to": "Archive!B7"})] {
        let mut s = books();
        assert!(s.execute("edit.moveCells", params.clone()).is_err(), "{params}");
        assert_eq!((value(&s, "Data", "A1"), value(&s, "Data", "B7")), (Value::Number(1.0), Value::Empty), "{params}");
    }
}
