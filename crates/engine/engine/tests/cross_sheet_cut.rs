use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_engine::cmd::edit::paste_areas;
use kition_sheet_engine::io::{open_bytes, save_bytes};
use kition_sheet_engine::{DocState, Session};
use kition_sheet_model::{Cell, Formula, Workbook};
use serde_json::{Value as Json, json};

fn workbook() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

fn run(s: &mut Session, command: &str, params: Json) {
    s.execute(command, params).unwrap();
}

fn set(s: &mut Session, cell: &str, input: &str) {
    run(s, "cell.set", json!({"cell": cell, "input": input}));
}

fn activate(s: &mut Session, sheet: &str) {
    run(s, "sheet.activate", json!({"sheet": sheet}));
}

fn value(s: &Session, sheet: &str, cell: &str) -> Value {
    let wb = &s.doc().unwrap().wb;
    wb.sheet(wb.sheet_index(sheet).unwrap()).unwrap().value(CellRef::parse(cell).unwrap())
}

fn formula(s: &Session, sheet: &str, cell: &str) -> String {
    let wb = &s.doc().unwrap().wb;
    wb.sheet(wb.sheet_index(sheet).unwrap()).unwrap().cell(CellRef::parse(cell).unwrap()).unwrap().formula.as_ref().unwrap().text.clone()
}

fn cut_to(s: &mut Session, source: &str, range: &str, destination: &str, at: &str) {
    activate(s, source);
    run(s, "edit.cut", json!({"range": range}));
    activate(s, destination);
    run(s, "edit.paste", json!({"at": at}));
}

#[test]
fn cross_sheet_cut_preserves_total_through_undo_redo_and_xlsx() {
    let mut s = workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [[10], [20]]}));
    set(&mut s, "B1", "=SUM(A1:A2)");
    run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
    cut_to(&mut s, "Sheet1", "A1:A2", "Sheet2", "C3");

    let assert_moved = |s: &Session| {
        assert_eq!(value(s, "Sheet1", "A1"), Value::Empty);
        assert_eq!(value(s, "Sheet1", "A2"), Value::Empty);
        assert_eq!(value(s, "Sheet2", "C3"), Value::Number(10.0));
        assert_eq!(value(s, "Sheet2", "C4"), Value::Number(20.0));
        assert_eq!(value(s, "Sheet1", "B1"), Value::Number(30.0));
        assert_eq!(formula(s, "Sheet1", "B1"), "SUM(Sheet2!C3:C4)");
    };
    assert_moved(&s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(value(&s, "Sheet1", "A1"), Value::Number(10.0));
    assert_eq!(value(&s, "Sheet1", "A2"), Value::Number(20.0));
    assert_eq!(value(&s, "Sheet2", "C3"), Value::Empty);
    assert_eq!(value(&s, "Sheet2", "C4"), Value::Empty);
    assert_eq!(value(&s, "Sheet1", "B1"), Value::Number(30.0));
    assert_eq!(formula(&s, "Sheet1", "B1"), "SUM(A1:A2)");
    run(&mut s, "edit.redo", json!({}));
    assert_moved(&s);

    let saved = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    run(&mut s, "file.open", json!({"name": "moved.xlsx", "base64": saved["base64"]}));
    assert_moved(&s);
}

#[test]
fn references_on_all_sheets_follow_cut_but_destination_local_refs_do_not() {
    let mut s = workbook();
    run(&mut s, "sheet.rename", json!({"name": "Source Data"}));
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [[10], [20]]}));
    set(&mut s, "B1", "=SUM($A$1:$A$2)");
    run(&mut s, "name.define", json!({"name": "MovedData", "refersTo": "='Source Data'!$A$1:$A$2"}));
    run(&mut s, "sheet.insert", json!({"name": "Target's Data"}));
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [[100], [200]]}));
    set(&mut s, "B1", "=SUM('Source Data'!$A$1:$A$2)");
    set(&mut s, "B2", "=SUM(A1:A2)");
    run(&mut s, "sheet.insert", json!({"name": "Summary"}));
    set(&mut s, "A1", "='Source Data'!$A$1+'Source Data'!A$2");
    set(&mut s, "A2", "=SUM(MovedData)");
    cut_to(&mut s, "Source Data", "A1:A2", "Target's Data", "C3");

    for (sheet, cell) in [("Source Data", "B1"), ("Target's Data", "B1"), ("Summary", "A1"), ("Summary", "A2")] {
        assert_eq!(value(&s, sheet, cell), Value::Number(30.0), "{sheet}!{cell}");
    }
    assert_eq!(formula(&s, "Source Data", "B1"), "SUM('Target''s Data'!$C$3:$C$4)");
    assert_eq!(formula(&s, "Summary", "A1"), "'Target''s Data'!$C$3+'Target''s Data'!C$4");
    assert_eq!(value(&s, "Target's Data", "B2"), Value::Number(300.0));
    assert_eq!(formula(&s, "Target's Data", "B2"), "SUM(A1:A2)");

    // Recalculation must keep tracking the destination after the move, not just retain a cache.
    activate(&mut s, "Target's Data");
    set(&mut s, "C3", "40");
    for (sheet, cell) in [("Source Data", "B1"), ("Target's Data", "B1"), ("Summary", "A1"), ("Summary", "A2")] {
        assert_eq!(value(&s, sheet, cell), Value::Number(60.0), "{sheet}!{cell}");
    }
}

#[test]
fn moved_formulas_keep_external_source_refs_and_move_internal_refs_once() {
    let mut s = workbook();
    run(&mut s, "sheet.rename", json!({"name": "Source Data"}));
    set(&mut s, "A1", "10");
    set(&mut s, "D1", "7");
    set(&mut s, "A2", "=$A$1+$D$1+'Source Data'!A1");
    set(&mut s, "A3", "=A2*2");
    run(&mut s, "sheet.insert", json!({"name": "Destination"}));
    set(&mut s, "D1", "1000");
    // Overlapping coordinates on different sheets catch accidental double adjustment.
    cut_to(&mut s, "Source Data", "A1:A3", "Destination", "A2");

    assert_eq!(value(&s, "Destination", "A2"), Value::Number(10.0));
    assert_eq!(value(&s, "Destination", "A3"), Value::Number(27.0));
    assert_eq!(value(&s, "Destination", "A4"), Value::Number(54.0));
    assert_eq!(value(&s, "Source Data", "D1"), Value::Number(7.0));
    assert!(formula(&s, "Destination", "A3").contains("'Source Data'!$D$1"));
    for cell in ["A1", "A2", "A3"] {
        assert_eq!(value(&s, "Source Data", cell), Value::Empty);
    }
    activate(&mut s, "Source Data");
    set(&mut s, "D1", "8");
    assert_eq!(value(&s, "Destination", "A3"), Value::Number(28.0));
    assert_eq!(value(&s, "Destination", "A4"), Value::Number(56.0));
}

#[test]
fn same_sheet_overlapping_cut_still_updates_references_once() {
    let mut s = workbook();
    run(&mut s, "range.setValues", json!({"range": "A1", "values": [[10], [20]]}));
    set(&mut s, "B1", "=SUM(A1:A2)");
    set(&mut s, "A3", "=A1+A2");
    run(&mut s, "edit.cut", json!({"range": "A1:A3"}));
    run(&mut s, "edit.paste", json!({"at": "A2"}));
    assert_eq!(value(&s, "Sheet1", "A1"), Value::Empty);
    assert_eq!(value(&s, "Sheet1", "A2"), Value::Number(10.0));
    assert_eq!(value(&s, "Sheet1", "A3"), Value::Number(20.0));
    assert_eq!(value(&s, "Sheet1", "A4"), Value::Number(30.0));
    assert_eq!(value(&s, "Sheet1", "B1"), Value::Number(30.0));
    assert_eq!(formula(&s, "Sheet1", "A4"), "A2+A3");
    assert_eq!(formula(&s, "Sheet1", "B1"), "SUM(A2:A3)");
}

const OTHER_SHEET: &str =
    "The sheet these cells came from has another name or place now, was deleted, or can't be told from the others. Cut or copy the cells again.";

/// The paste is refused with `OTHER_SHEET`, and leaves the workbook as it is.
fn not_there(s: &mut Session, command: &str, params: Json) {
    let before = s.doc().unwrap().wb.clone();
    assert_eq!(s.execute(command, params.clone()).unwrap_err().to_string(), OTHER_SHEET, "{command} {params}");
    assert_eq!(*s.doc().unwrap().wb, *before, "{command} {params} changed the workbook");
}

/// A cut is of its sheet: one made in its place later, under its name, is another.
#[test]
fn a_cut_whose_sheet_is_gone_is_refused_until_it_is_back() {
    // In a workbook that was edited, and in one opened from a file and cut before its first edit.
    for opened in [false, true] {
        let mut s = workbook();
        run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
        set(&mut s, "A1", "5");
        if opened {
            let saved = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
            run(&mut s, "file.open", json!({"name": "two.xlsx", "base64": saved["base64"]}));
        }
        activate(&mut s, "Sheet2");
        run(&mut s, "edit.cut", json!({"range": "A1"}));
        run(&mut s, "sheet.delete", json!({"sheet": "Sheet2"}));
        run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
        assert_eq!(s.doc().unwrap().wb.sheet_index("Sheet2"), Some(1), "where the cut sheet was");
        set(&mut s, "A1", "9");
        not_there(&mut s, "edit.paste", json!({"at": "A4"}));
        not_there(&mut s, "edit.pasteSpecial", json!({"at": "A4", "link": true}));
        assert_eq!((value(&s, "Sheet2", "A1"), value(&s, "Sheet2", "A4")), (Value::Number(9.0), Value::Empty), "{opened}");
        for _ in ["the 9", "the new sheet", "the deleted sheet"] {
            run(&mut s, "edit.undo", json!({}));
        }
        assert_eq!(value(&s, "Sheet2", "A1"), Value::Number(5.0), "{opened}");
        activate(&mut s, "Sheet1");
        run(&mut s, "edit.paste", json!({"at": "A4"}));
        assert_eq!((value(&s, "Sheet1", "A4"), value(&s, "Sheet2", "A1")), (Value::Number(5.0), Value::Empty), "{opened}");
    }
}

/// With its sheet in another place, a cut takes nothing from the one that stands in the old place now, and
/// moves nothing until its sheet is back there.
#[test]
fn a_cut_whose_sheet_has_moved_is_refused_and_nothing_changes() {
    for (cut_on, change) in [("Sheet1", ("sheet.move", json!({"sheet": "Other", "to": 0}))), ("Other", ("sheet.delete", json!({"sheet": "Sheet1"})))]
    {
        let mut s = workbook();
        run(&mut s, "sheet.insert", json!({"name": "Other"}));
        activate(&mut s, cut_on);
        set(&mut s, "A1", "1");
        set(&mut s, "B1", "5");
        run(&mut s, "edit.cut", json!({"range": "A1:B1"}));
        run(&mut s, change.0, change.1);
        activate(&mut s, cut_on);
        not_there(&mut s, "edit.paste", json!({"at": "A4"}));
        not_there(&mut s, "edit.pasteSpecial", json!({"at": "A4", "what": "all", "skipBlanks": true}));
        run(&mut s, "edit.undo", json!({}));
        activate(&mut s, cut_on);
        run(&mut s, "edit.paste", json!({"at": "A4"}));
        let cells = ["A1", "B1", "A4", "B4"].map(|cell| value(&s, cut_on, cell));
        assert_eq!(cells, [Value::Empty, Value::Empty, Value::Number(1.0), Value::Number(5.0)], "{cut_on}: back in its place");
    }
    // Onto a locked cell that holds the same value.
    let mut s = workbook();
    run(&mut s, "sheet.insert", json!({"name": "Other"}));
    set(&mut s, "B1", "5");
    set(&mut s, "B4", "5");
    run(&mut s, "cell.lock", json!({"range": "B1", "locked": false}));
    run(&mut s, "sheet.protect", json!({}));
    run(&mut s, "edit.cut", json!({"range": "B1"}));
    run(&mut s, "sheet.delete", json!({"sheet": "Sheet1"}));
    not_there(&mut s, "edit.paste", json!({"at": "B4"}));
    assert!(s.execute("cell.set", json!({"cell": "B4", "input": "6"})).is_err(), "B4 is locked");
}

/// What a moved formula reads, and what reads the moved cells, goes by the sheet's name: with another one the cut is
/// refused, wherever it is pasted, until the sheet has the old name back.
#[test]
fn a_cut_whose_sheet_was_renamed_is_refused_until_it_has_its_name_back() {
    let mut s = workbook();
    set(&mut s, "C1", "7");
    set(&mut s, "A1", "=C1");
    set(&mut s, "B4", "=A1+2");
    run(&mut s, "sheet.insert", json!({"name": "Other"}));
    activate(&mut s, "Sheet1");
    run(&mut s, "edit.cut", json!({"range": "A1:B1"}));
    run(&mut s, "sheet.rename", json!({"sheet": "Sheet1", "name": "Data"}));
    not_there(&mut s, "edit.paste", json!({"at": "A4"}));
    // Under the old name there is another sheet, whose C1 the formula would read.
    activate(&mut s, "Other");
    run(&mut s, "sheet.insert", json!({"name": "Sheet1"}));
    set(&mut s, "C1", "99");
    activate(&mut s, "Other");
    not_there(&mut s, "edit.paste", json!({"at": "A4"}));
    not_there(&mut s, "edit.pasteSpecial", json!({"at": "A4", "what": "all", "skipBlanks": true}));
    assert_eq!((value(&s, "Data", "A1"), value(&s, "Other", "A4")), (Value::Number(7.0), Value::Empty));

    run(&mut s, "sheet.delete", json!({"sheet": "Sheet1"}));
    run(&mut s, "sheet.rename", json!({"sheet": "Data", "name": "Sheet1"}));
    activate(&mut s, "Other");
    run(&mut s, "edit.paste", json!({"at": "A4"}));
    assert_eq!((formula(&s, "Other", "A4"), value(&s, "Other", "A4")), ("Sheet1!C1".to_string(), Value::Number(7.0)));
    assert_eq!((formula(&s, "Sheet1", "B4"), value(&s, "Sheet1", "B4")), ("Other!A4+2".to_string(), Value::Number(9.0)));
}

/// A link reads the cells that were copied, or cut, or it is refused: not those of a sheet that stands in the place
/// of theirs, or has its name.
#[test]
fn a_link_to_cells_whose_sheet_was_renamed_moved_or_replaced_is_refused() {
    let renamed = ("sheet.rename", json!({"sheet": "Sheet1", "name": "Data"}));
    let moved = ("sheet.move", json!({"sheet": "Other", "to": 0}));
    for take in ["edit.copy", "edit.cut"] {
        for changes in [vec![renamed.clone()], vec![moved.clone()], vec![renamed.clone(), moved.clone()]] {
            let mut s = workbook();
            set(&mut s, "A1", "5");
            run(&mut s, "sheet.insert", json!({"name": "Other"}));
            set(&mut s, "A1", "9");
            activate(&mut s, "Sheet1");
            run(&mut s, take, json!({"range": "A1"}));
            for (command, params) in &changes {
                run(&mut s, command, params.clone());
            }
            activate(&mut s, "Other");
            for link in [json!({"at": "A4", "link": true}), json!({"at": "A1", "what": "formulas", "link": true})] {
                not_there(&mut s, "edit.pasteSpecial", link);
            }
            // A plain paste of copied cells needs their sheet for nothing.
            if take == "edit.copy" {
                run(&mut s, "edit.paste", json!({"at": "A4"}));
                assert_eq!(value(&s, "Other", "A4"), Value::Number(5.0), "{changes:?}");
            }
            for _ in 0..changes.len() + usize::from(take == "edit.copy") {
                run(&mut s, "edit.undo", json!({}));
            }
            activate(&mut s, "Other");
            run(&mut s, "edit.pasteSpecial", json!({"at": "A4", "link": true}));
            assert_eq!((formula(&s, "Other", "A4"), value(&s, "Other", "A4")), ("Sheet1!A1".to_string(), Value::Number(5.0)), "{take} {changes:?}");
        }
    }
}

/// A workbook of Sheet1 and Sheet2 whose sheets nothing tells apart: its file has an identity that is none.
fn without_identities() -> Session {
    let mut s = workbook();
    run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
    let mut file: Json = serde_json::from_slice(&save_bytes(&s.doc().unwrap().wb, "two.scjson").unwrap()).unwrap();
    file["sheets"][0]["identities"]["cells"] = json!({"!": {"object": "cell", "by": null, "key": null}});
    let wb = open_bytes("two.scjson", &serde_json::to_vec(&file).unwrap()).unwrap().0;
    s.add_document(DocState::new(wb, None, "two".into()));
    set(&mut s, "B1", "1");
    assert!(s.kdm().is_none(), "no KDM state holds the workbook");
    activate(&mut s, "Sheet2");
    s
}

/// There a cut is good for the next change alone: after any other one it is refused, also with the same sheet
/// still there.
#[test]
fn a_cut_whose_sheet_cannot_be_told_from_the_others_is_refused() {
    let mut s = without_identities();
    set(&mut s, "A1", "5");
    run(&mut s, "edit.cut", json!({"range": "A1"}));
    run(&mut s, "sheet.delete", json!({"sheet": "Sheet2"}));
    run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
    set(&mut s, "A1", "9");
    not_there(&mut s, "edit.paste", json!({"at": "A4"}));
    not_there(&mut s, "edit.pasteSpecial", json!({"at": "A4", "link": true}));
    assert_eq!((value(&s, "Sheet2", "A1"), value(&s, "Sheet2", "A4")), (Value::Number(9.0), Value::Empty));

    run(&mut s, "edit.cut", json!({"range": "A1"}));
    run(&mut s, "edit.paste", json!({"at": "A4"}));
    assert_eq!((value(&s, "Sheet2", "A1"), value(&s, "Sheet2", "A4")), (Value::Empty, Value::Number(9.0)));
}

/// Undo and redo put another workbook there as a whole, so they end a cut like any other change.
#[test]
fn a_cut_whose_sheet_an_undo_or_a_redo_replaced_is_refused() {
    let mut s = without_identities();
    set(&mut s, "A1", "9");
    run(&mut s, "sheet.delete", json!({"sheet": "Sheet2"}));
    run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
    set(&mut s, "A1", "5");
    for (command, there) in [("edit.undo", 9.0), ("edit.redo", 5.0)] {
        activate(&mut s, "Sheet2");
        run(&mut s, "edit.cut", json!({"range": "A1"}));
        for _ in ["the 5", "the new sheet", "the deleted sheet"] {
            run(&mut s, command, json!({}));
        }
        activate(&mut s, "Sheet2");
        not_there(&mut s, "edit.paste", json!({"at": "A4"}));
        not_there(&mut s, "edit.pasteSpecial", json!({"at": "A4", "link": true}));
        assert_eq!((value(&s, "Sheet2", "A1"), value(&s, "Sheet2", "A4")), (Value::Number(there), Value::Empty), "{command}");
    }
    // Cut now, it is pasted.
    run(&mut s, "edit.cut", json!({"range": "A1"}));
    run(&mut s, "edit.paste", json!({"at": "A4"}));
    assert_eq!((value(&s, "Sheet2", "A1"), value(&s, "Sheet2", "A4")), (Value::Empty, Value::Number(5.0)));
}

/// A 1 x 1 picture.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// A file can bring a formula that can't be read. Moved, only its last result would be left of it.
#[test]
fn a_cut_formula_that_cannot_be_read_refuses_the_paste() {
    let mut wb = Workbook::new();
    let cells = wb.sheet_mut(0).unwrap();
    cells.set_cell(CellRef::new(0, 0), Cell::value(Value::Number(1.0)));
    cells.set_cell(CellRef::new(0, 1), Cell::formula(Formula::new("1+*2")));
    let file = save_bytes(&wb, "unread.xlsx").unwrap();
    let mut s = Session::new();
    s.add_document(DocState::new(open_bytes("unread.xlsx", &file).unwrap().0, None, "unread".into()));
    assert_eq!(formula(&s, "Sheet1", "B1"), "1+*2");
    let refused = |s: &mut Session, command: &str, params: Json, at: &str| {
        let before = s.doc().unwrap().wb.clone();
        let error = s.execute(command, params.clone()).unwrap_err().to_string();
        assert_eq!(error, format!("The formula in {at} can't be read, so it can't be moved. Correct it, or move the other cells alone."), "{params}");
        assert_eq!(*s.doc().unwrap().wb, *before, "{command} {params} changed the workbook");
    };
    run(&mut s, "edit.cut", json!({"range": "A1:B1"}));
    refused(&mut s, "edit.paste", json!({"at": "A4"}), "B1");
    refused(&mut s, "edit.moveCells", json!({"from": "A1:B1", "to": "A4"}), "B1");
    run(&mut s, "sheet.insert", json!({"name": "Other"}));
    refused(&mut s, "edit.paste", json!({"at": "A4"}), "Sheet1!B1");
    // The other cells alone are moved, and so is it once it is one that can be read.
    activate(&mut s, "Sheet1");
    run(&mut s, "edit.moveCells", json!({"from": "A1", "to": "A4"}));
    set(&mut s, "B1", "=1+2");
    run(&mut s, "edit.moveCells", json!({"from": "B1", "to": "B4"}));
    assert_eq!(["A4", "B4"].map(|cell| value(&s, "Sheet1", cell)), [1.0, 3.0].map(Value::Number));
}

/// The formats of a part of a text are not in its value: a move takes them along.
#[test]
fn a_moved_text_keeps_the_formats_of_its_parts() {
    let parts = json!([{"text": "to", "font": {"bold": true}}, {"text": "tal"}]);
    let runs = |s: &Session, cell: &str| {
        let sheet = s.doc().unwrap().wb.active().unwrap();
        sheet.cell(CellRef::parse(cell).unwrap()).and_then(Cell::runs).cloned()
    };
    for (command, params) in [("edit.paste", json!({"at": "A4"})), ("edit.moveCells", json!({"from": "A1", "to": "A4"}))] {
        let mut s = workbook();
        run(&mut s, "cell.set", json!({"cell": "A1", "input": "total", "runs": parts}));
        let before = runs(&s, "A1");
        assert_eq!(before.as_ref().map(|text| text.runs.len()), Some(2));
        run(&mut s, "edit.cut", json!({"range": "A1"}));
        run(&mut s, command, params);
        assert_eq!((runs(&s, "A1"), runs(&s, "A4")), (None, before), "{command}");
    }
}

/// Where a protected sheet does not let cells be formatted, a locked text keeps the formats of its parts: another one
/// moved to its place is refused, though it reads the same.
#[test]
fn a_locked_text_keeps_the_formats_of_its_parts() {
    let parts = json!([{"text": "to", "font": {"bold": true}}, {"text": "tal"}]);
    for allowed in [false, true] {
        let mut s = workbook();
        set(&mut s, "A1", "total");
        set(&mut s, "B1", "7");
        run(&mut s, "sheet.insert", json!({"name": "Other"}));
        run(&mut s, "cell.set", json!({"cell": "A4", "input": "total", "runs": parts}));
        run(&mut s, "cell.lock", json!({"range": "B4", "locked": false}));
        run(&mut s, "sheet.protect", json!({"formatCells": allowed}));
        activate(&mut s, "Sheet1");
        run(&mut s, "edit.cut", json!({"range": "A1:B1"}));
        activate(&mut s, "Other");
        let before = s.doc().unwrap().wb.clone();
        let pasted = s.execute("edit.paste", json!({"at": "A4"}));
        if allowed {
            pasted.unwrap();
            let sheet = s.doc().unwrap().wb.active().unwrap();
            assert!(sheet.cell(CellRef::parse("A4").unwrap()).unwrap().runs().is_none());
            assert_eq!(["A4", "B4"].map(|cell| value(&s, "Other", cell)), [Value::Text("total".into()), Value::Number(7.0)]);
        } else {
            let error = pasted.unwrap_err().to_string();
            assert!(error.contains("on a protected sheet"), "{error}");
            assert_eq!(*s.doc().unwrap().wb, *before);
            // Entered plain among others, the same text stays as it is. With other formats it is refused.
            run(&mut s, "range.setValues", json!({"range": "A4", "values": [["total", 8]]}));
            let sheet = s.doc().unwrap().wb.active().unwrap();
            let text = CellRef::parse("A4").unwrap();
            assert!(sheet.cell(text).unwrap().runs().is_some() && sheet.cell(text) == before.active().unwrap().cell(text));
            assert_eq!(value(&s, "Other", "B4"), Value::Number(8.0));
            let other = json!({"runs": [{"text": "total", "font": {"italic": true}}]});
            assert!(s.execute("range.setValues", json!({"range": "A4", "values": [[other]]})).is_err());
        }
    }
}

/// An operation leaves a text that is there, and has no result with a picture: a cut value would go from its cell and
/// be nowhere.
#[test]
fn an_operation_that_has_no_place_for_a_cut_value_refuses_the_paste() {
    let refused = |s: &mut Session, params: Json, cell: &str, at: &str| {
        let before = s.doc().unwrap().wb.clone();
        let error = s.execute("edit.pasteSpecial", params.clone()).unwrap_err().to_string();
        let says = format!("The value at {cell} would be lost: the operation can't combine it with what {at} holds.");
        assert_eq!(error, format!("{says} Choose another destination, or paste without the operation."), "{params}");
        assert_eq!(*s.doc().unwrap().wb, *before, "{params} changed the workbook");
    };
    let add = json!({"at": "A4", "what": "all", "operation": "add"});
    let mut s = workbook();
    for (cell, input) in [("A1", "1"), ("B1", "5"), ("B4", "abc")] {
        set(&mut s, cell, input);
    }
    run(&mut s, "edit.cut", json!({"range": "A1:B1"}));
    refused(&mut s, json!({"at": "A4", "what": "all", "skipBlanks": true, "operation": "add"}), "B1", "B4");
    refused(&mut s, add.clone(), "B1", "B4");
    run(&mut s, "edit.pasteSpecial", json!({"at": "A4", "what": "all"}));
    let cells = ["A1", "B1", "A4", "B4"].map(|cell| value(&s, "Sheet1", cell));
    assert_eq!(cells, [Value::Empty, Value::Empty, Value::Number(1.0), Value::Number(5.0)]);
    // A picture where the number goes, and a number where the picture goes.
    for (pictured, number) in [("A4", "A1"), ("A1", "A4")] {
        let mut s = workbook();
        set(&mut s, number, "5");
        run(&mut s, "image.insert", json!({"placement": "cell", "at": pictured, "base64": PNG, "altText": "Dot"}));
        run(&mut s, "edit.cut", json!({"range": "A1"}));
        refused(&mut s, add.clone(), "A1", "A4");
    }

    // What the operation does take in is moved: into a number, into a formula, and a text in the place of a number.
    for (cut, there, result) in [("5", "3", "8"), ("5", "=1+1", "=(1+1)+5"), ("abc", "3", "abc")] {
        let mut s = workbook();
        set(&mut s, "A1", cut);
        set(&mut s, "A4", there);
        run(&mut s, "edit.cut", json!({"range": "A1"}));
        run(&mut s, "edit.pasteSpecial", add.clone());
        let input = |cell: &str| s.doc().unwrap().wb.active().unwrap().input_text(CellRef::parse(cell).unwrap());
        assert_eq!(["A1", "A4"].map(input), ["", result], "{cut} onto {there}");
    }
    // Repeated down a selection, it is enough that the value lands in one of its cells.
    let mut s = workbook();
    for (cell, input) in [("A1", "5"), ("C1", "1"), ("C2", "abc")] {
        set(&mut s, cell, input);
    }
    run(&mut s, "edit.cut", json!({"range": "A1"}));
    run(&mut s, "select.set", json!({"range": "C1:C2"}));
    run(&mut s, "edit.pasteSpecial", json!({"what": "all", "operation": "add"}));
    let cells = ["A1", "C1", "C2"].map(|cell| value(&s, "Sheet1", cell));
    assert_eq!(cells, [Value::Empty, Value::Number(6.0), Value::Text("abc".into())]);
}

/// So it is with those wholly past the last value: over a value that they would hide none lands. The one that they show
/// stays.
#[test]
fn a_whole_row_brings_no_merged_area_past_its_values_over_one_that_it_would_hide() {
    for take in ["edit.copy", "edit.cut"] {
        for (key, on) in [("skipBlanks", json!(true)), ("operation", json!("add")), ("link", json!(true))] {
            let mut s = workbook();
            set(&mut s, "A1", "1");
            run(&mut s, "cell.merge", json!({"range": "D1:E1"}));
            run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
            set(&mut s, "D5", "kept");
            set(&mut s, "E5", "under");
            activate(&mut s, "Sheet1");
            run(&mut s, take, json!({"range": "1:1"}));
            activate(&mut s, "Sheet2");
            let mut params = json!({"at": "A5", "what": "all"});
            params[key] = on;
            let before = s.doc().unwrap().wb.clone();
            let error = s.execute("edit.pasteSpecial", params.clone()).unwrap_err().to_string();
            assert_eq!(error, "The merged cells D5:E5 would hide the value at E5. Choose another destination.", "{take} {params}");
            assert_eq!(*s.doc().unwrap().wb, *before, "{take} {params} changed the workbook");
            run(&mut s, "edit.clearContents", json!({"range": "E5"}));
            run(&mut s, "edit.pasteSpecial", params.clone());
            let cells = ["A5", "D5"].map(|cell| value(&s, "Sheet2", cell));
            assert_eq!(cells, [Value::Number(1.0), Value::Text("kept".into())], "{take} {params}");
            assert_eq!(s.doc().unwrap().wb.active().unwrap().merges, [RangeRef::parse("D5:E5").unwrap()], "{take} {params}");
        }
    }
}

/// The results that a formula lays out are in no cell of their own. Merged areas over one of them would leave none of
/// them, also on a protected sheet, whose locked formula nobody can enter again.
#[test]
fn a_whole_row_brings_no_merged_area_over_the_results_of_a_formula() {
    let sheets = |cell: &str, input: &str| {
        let mut s = workbook();
        set(&mut s, "A1", "1");
        run(&mut s, "cell.merge", json!({"range": "D1:E1"}));
        run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
        set(&mut s, cell, input);
        s
    };
    let paste = |s: &mut Session, take: &str, more: &Json| {
        activate(s, "Sheet1");
        run(s, take, json!({"range": "1:1"}));
        activate(s, "Sheet2");
        let mut params = more.clone();
        params["at"] = json!("A5");
        s.execute("edit.pasteSpecial", params).map(drop).map_err(|error| error.to_string())
    };
    let refused = |s: &mut Session, take: &str, more: &Json, at: &str| {
        let before = s.doc().unwrap().wb.clone();
        let error = format!("The merged cells D5:E5 would hide the value at {at}. Choose another destination.");
        assert_eq!(paste(s, take, more), Err(error), "{take} {more}");
        assert_eq!(s.doc().unwrap().wb.sheets, before.sheets, "{take} {more} changed the workbook");
    };
    let (skip, add) = (json!({"skipBlanks": true}), json!({"operation": "add"}));
    let (link, formats) = (json!({"link": true}), json!({"what": "formats"}));
    for take in ["edit.copy", "edit.cut"] {
        for (protected, ways) in [(true, vec![&skip, &add, &link]), (false, vec![&skip, &add, &link, &formats])] {
            let mut s = sheets("E4", "=SEQUENCE(2,1,899)");
            set(&mut s, "D5", "kept");
            if protected {
                run(&mut s, "cell.lock", json!({"range": "A5", "locked": false}));
                run(&mut s, "sheet.protect", json!({}));
            }
            for more in ways {
                refused(&mut s, take, more, "E5");
                let cells = ["A5", "D5", "E4", "E5"].map(|cell| value(&s, "Sheet2", cell));
                assert_eq!(cells, [Value::Empty, Value::Text("kept".into()), Value::Number(899.0), Value::Number(900.0)]);
            }
        }
        // A formula that the paste adds to or gives a format lays them out still. The first cell of the area counts too.
        for more in [&add, &formats] {
            refused(&mut sheets("A5", "=SEQUENCE(1,5)"), take, more, "D5");
        }
        // One that the paste takes the place of has none, and one with a value entered among them shows none anyway.
        let blocked = Value::Error(kition_sheet_core::CellError::Spill);
        for (cell, input, left) in [("A5", "=SEQUENCE(1,5)", Value::Number(1.0)), ("A4", "=SEQUENCE(2,5)", blocked)] {
            for more in [&skip, &link] {
                let mut s = sheets(cell, input);
                assert_eq!(value(&s, "Sheet2", "D5"), Value::Number(if cell == "A5" { 4.0 } else { 9.0 }));
                paste(&mut s, take, more).unwrap();
                assert_eq!(
                    ["A5", cell, "D5"].map(|cell| value(&s, "Sheet2", cell)),
                    [Value::Number(1.0), left.clone(), Value::Empty],
                    "{take} {more}"
                );
                assert_eq!(s.doc().unwrap().wb.active().unwrap().merges, [RangeRef::parse("D5:E5").unwrap()], "{take} {more}");
            }
        }
    }
}

/// A whole row brings merged areas that go on past its last value. Over a value that the paste would leave there it
/// lands none, and nothing is taken or cleared before that is known.
#[test]
fn a_whole_row_brings_no_merged_area_over_a_value_that_the_paste_leaves() {
    for take in ["edit.copy", "edit.cut"] {
        let mut s = workbook();
        set(&mut s, "A1", "1");
        run(&mut s, "cell.merge", json!({"range": "A1:B1"}));
        run(&mut s, "sheet.insert", json!({"name": "Sheet2"}));
        set(&mut s, "B5", "900");
        activate(&mut s, "Sheet1");
        run(&mut s, take, json!({"range": "1:1"}));
        activate(&mut s, "Sheet2");
        for (key, on) in [("skipBlanks", json!(true)), ("operation", json!("add")), ("link", json!(true))] {
            let mut params = json!({"at": "A5", "what": "all"});
            params[key] = on;
            let before = s.doc().unwrap().wb.clone();
            let error = s.execute("edit.pasteSpecial", params.clone()).unwrap_err().to_string();
            assert!(error.starts_with("The merged cells A5:B5 would hide the value at B5."), "{take} {params}: {error}");
            assert_eq!(*s.doc().unwrap().wb, *before, "{take} {params} changed the workbook");
        }
        // Where nothing is, it lands; and a paste of the row with its blanks takes the place of what is there.
        let at = if take == "edit.copy" { "A5" } else { "A7" };
        run(&mut s, "edit.pasteSpecial", json!({"at": at, "what": "all", "skipBlanks": take == "edit.cut"}));
        let left = if take == "edit.copy" { Value::Empty } else { Value::Number(900.0) };
        assert_eq!((value(&s, "Sheet2", at), value(&s, "Sheet2", "B5")), (Value::Number(1.0), left), "{take}");
        assert_eq!(s.doc().unwrap().wb.active().unwrap().merges.len(), 1, "{take}");
    }
}

const CHANGED: &str = "The cut cells have changed since they were cut. Cut them again.";

/// The paste is refused because the cut cells are not what was cut any more, and nothing changes.
fn changed(s: &mut Session, params: Json) {
    let before = s.doc().unwrap().wb.clone();
    let error = s.execute("edit.pasteSpecial", params.clone()).unwrap_err().to_string();
    assert_eq!(error, CHANGED, "{params}");
    assert_eq!(*s.doc().unwrap().wb, *before, "{params} changed the workbook");
}

/// Whatever was entered in the cut cells since, no paste moves them, and once it is undone the same cut is pasted.
#[test]
fn a_changed_cut_is_refused_whatever_was_entered() {
    let set_to = |cell: &str, input: &str| ("cell.set", json!({"cell": cell, "input": input}));
    let changes = [
        ("A1:C1", set_to("A1", "2")),
        ("A1:C1", set_to("B1", "=A1+2")),
        ("A1:C1", set_to("C1", "5")),
        ("A1:C1", ("edit.clearContents", json!({"range": "A1"}))),
        ("A1:C1", ("comment.addNote", json!({"cell": "C1", "body": "Check"}))),
        ("A1:C1", ("link.insert", json!({"cell": "A1", "target": "https://example.com"}))),
        ("A1:C1", ("cell.merge", json!({"range": "C1:C2"}))),
        ("A1:C1", ("image.insert", json!({"placement": "cell", "at": "C1", "base64": PNG, "altText": "Dot"}))),
        // Of whole rows and columns all counts, past the last value too.
        ("1:1", set_to("H1", "5")),
        ("1:1", ("cell.merge", json!({"range": "H1:I1"}))),
        ("A:A", set_to("A90", "5")),
        ("A:A", ("comment.addNote", json!({"cell": "A90", "body": "Check"}))),
    ];
    for (range, (command, params)) in changes {
        let mut s = workbook();
        for (cell, input) in [("A1", "1"), ("B1", "=A1+1"), ("D5", "900")] {
            set(&mut s, cell, input);
        }
        run(&mut s, "edit.cut", json!({"range": range}));
        run(&mut s, command, params.clone());
        let at = if range == "A:A" { "F1" } else { "A7" };
        for more in [json!({}), json!({"skipBlanks": true}), json!({"operation": "add"}), json!({"transpose": true})] {
            let mut paste = json!({"at": at, "what": "all"});
            paste.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            changed(&mut s, paste);
        }
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.paste", json!({"at": at}));
        let cells = ["A1", at, "D5"].map(|cell| value(&s, "Sheet1", cell));
        assert_eq!(cells, [Value::Empty, Value::Number(1.0), Value::Number(900.0)], "{range}: {command} {params}, undone");
    }
}

/// What the cut cells show and how they look is not entered in them: the cut stays good.
#[test]
fn no_changed_cut_is_one_with_other_results_or_formats() {
    let mut s = workbook();
    for (cell, input) in [("A2", "5"), ("C2", "=F9*2"), ("B4", "9"), ("F9", "1")] {
        set(&mut s, cell, input);
    }
    run(&mut s, "edit.cut", json!({"range": "A2:C2"}));
    set(&mut s, "F9", "4");
    // Its second result comes to stand in B2, a blank of the cut cells.
    set(&mut s, "B1", "=SEQUENCE(2)");
    run(&mut s, "format.set", json!({"range": "A2:B2", "style": {"font": {"bold": true}}}));
    run(&mut s, "edit.pasteSpecial", json!({"at": "A4", "what": "all", "skipBlanks": true}));
    assert_eq!(["A2", "B2", "C2"].map(|cell| value(&s, "Sheet1", cell)), [Value::Empty, Value::Number(2.0), Value::Empty]);
    assert_eq!(["A4", "B4", "C4"].map(|cell| value(&s, "Sheet1", cell)), [5.0, 9.0, 8.0].map(Value::Number));
    assert_eq!(formula(&s, "Sheet1", "C4"), "F9*2");
}

/// Every cut cell is looked at, however many there are.
#[test]
fn a_changed_cut_of_many_cells_is_refused() {
    let mut s = workbook();
    let rows = 25_000;
    run(&mut s, "range.setValues", json!({"range": "A1", "values": (1..=rows).map(|n| json!([n])).collect::<Vec<_>>()}));
    run(&mut s, "edit.cut", json!({"range": format!("A1:A{rows}")}));
    set(&mut s, &format!("A{rows}"), "7");
    changed(&mut s, json!({"at": "C1", "what": "all"}));
}

/// Moved as they are by now, the cells would take the place of other values, or a formula would read those. Each of
/// them stays as it is.
#[test]
fn a_changed_cut_leaves_what_it_would_have_reached() {
    let sheet = |cells: &[(&str, &str)]| {
        let mut s = workbook();
        for (cell, input) in cells {
            set(&mut s, cell, input);
        }
        s
    };
    let skip = json!({"at": "A4", "what": "all", "skipBlanks": true});
    // D1 would read the value at C4.
    let mut s = sheet(&[("A1", "1"), ("B1", "=SEQUENCE(1,2)"), ("D1", "=SUM(A1:C1)"), ("C4", "900")]);
    for range in ["A1:B1", "A4:B4", "D1"] {
        run(&mut s, "cell.lock", json!({"range": range, "locked": false}));
    }
    run(&mut s, "sheet.protect", json!({}));
    run(&mut s, "edit.cut", json!({"range": "A1:C1"}));
    run(&mut s, "edit.clearContents", json!({"range": "B1"}));
    changed(&mut s, skip.clone());
    assert_eq!((formula(&s, "Sheet1", "D1"), value(&s, "Sheet1", "D1")), ("SUM(A1:C1)".into(), Value::Number(1.0)));

    // The value at D4 lies past where the cut cells of a row go.
    let mut s = sheet(&[("A1", "1"), ("B1", "2")]);
    run(&mut s, "edit.cut", json!({"range": "1:1"}));
    set(&mut s, "C1", "5");
    set(&mut s, "D4", "900");
    run(&mut s, "select.set", json!({"range": "A4:I4"}));
    changed(&mut s, json!({"what": "all"}));
    // D2 would read the value at B4, with the row turned, and with its blanks skipped.
    let mut s = sheet(&[("A1", "1"), ("B4", "900"), ("D2", "=B1+1")]);
    run(&mut s, "edit.cut", json!({"range": "1:1"}));
    set(&mut s, "B1", "5");
    changed(&mut s, json!({"at": "A4", "what": "all", "transpose": true}));
    assert_eq!((formula(&s, "Sheet1", "D2"), value(&s, "Sheet1", "D2")), ("B1+1".into(), Value::Number(6.0)));
    let mut s = sheet(&[("A1", "1"), ("B4", "900"), ("D2", "=SUM(B1:C1)")]);
    run(&mut s, "edit.cut", json!({"range": "1:1"}));
    set(&mut s, "C1", "5");
    changed(&mut s, skip);
    assert_eq!((formula(&s, "Sheet1", "D2"), value(&s, "Sheet1", "D2")), ("SUM(B1:C1)".into(), Value::Number(5.0)));
}

/// A cut picture that gave way to another one or to nothing goes as its cell is by now, in a plain paste. With blanks
/// skipped, an operation or the block turned, the cut is refused, and so it is wherever a value took its place.
#[test]
fn a_changed_cut_picture_moves_in_a_plain_paste_alone() {
    let picture = |s: &mut Session, name: &str| {
        run(s, "image.insert", json!({"placement": "cell", "at": "B1", "base64": PNG, "altText": name}));
    };
    let cut = |locked: bool| {
        let mut s = workbook();
        for (cell, input) in [("A1", "1"), ("B4", "900"), ("D1", "=B1+1")] {
            set(&mut s, cell, input);
        }
        picture(&mut s, "Dot");
        if locked {
            for range in ["A1:B1", "A4", "D1"] {
                run(&mut s, "cell.lock", json!({"range": range, "locked": false}));
            }
            run(&mut s, "sheet.protect", json!({}));
        }
        run(&mut s, "edit.cut", json!({"range": "A1:B1"}));
        s
    };
    let others = [json!({"skipBlanks": true}), json!({"operation": "add"}), json!({"transpose": true})];
    let others = others.map(|mut more| {
        more["at"] = json!("A4");
        more
    });
    // Taken out. Moved with its blank left behind, D1 would read the 900.
    for locked in [false, true] {
        let mut s = cut(locked);
        run(&mut s, "edit.clearContents", json!({"range": "B1"}));
        for params in &others {
            changed(&mut s, params.clone());
            let asked = paste_areas(&s, s.clipboard.as_ref(), params, false).unwrap();
            assert_eq!(asked.iter().map(|(sheet, area)| (*sheet, area.a1())).collect::<Vec<_>>(), [(0, "A4".to_string())], "{params}");
        }
        assert_eq!((formula(&s, "Sheet1", "D1"), value(&s, "Sheet1", "D1")), ("B1+1".into(), Value::Number(1.0)));
        assert_eq!(value(&s, "Sheet1", "B4"), Value::Number(900.0));
        if locked {
            assert!(s.execute("edit.paste", json!({"at": "A4"})).is_err(), "B4 is locked");
            assert_eq!(value(&s, "Sheet1", "B4"), Value::Number(900.0));
            continue;
        }
        run(&mut s, "edit.paste", json!({"at": "A4"}));
        assert_eq!(["A1", "A4", "B4"].map(|cell| value(&s, "Sheet1", cell)), [Value::Empty, Value::Number(1.0), Value::Empty]);
        assert_eq!((formula(&s, "Sheet1", "D1"), value(&s, "Sheet1", "D1")), ("B4+1".into(), Value::Number(1.0)));
    }
    // Replaced by another one.
    let mut s = cut(false);
    picture(&mut s, "Ring");
    for params in &others {
        changed(&mut s, params.clone());
    }
    run(&mut s, "edit.pasteSpecial", json!({"at": "A4", "what": "all"}));
    let pictures = &s.doc().unwrap().wb.active().unwrap().cell_pictures;
    let named: Vec<_> = pictures.iter().map(|(at, picture)| (at.a1(), picture.alt.clone())).collect();
    assert_eq!(named, [("B4".to_string(), "Ring".to_string())]);
    // Replaced by a value, also by the error that a formula reads from a picture.
    for entered in ["#VALUE!", "5", "=1+1"] {
        let mut s = cut(false);
        run(&mut s, "edit.clearContents", json!({"range": "B4"}));
        set(&mut s, "B1", entered);
        for params in others.iter().cloned().chain([json!({"at": "A4"})]) {
            changed(&mut s, params);
        }
        let input = |cell: &str| s.doc().unwrap().wb.active().unwrap().input_text(CellRef::parse(cell).unwrap());
        assert_eq!(["A1", "B1", "A4", "B4"].map(input), ["1", entered, "", ""]);
        assert_eq!(formula(&s, "Sheet1", "D1"), "B1+1");
    }
}
