//! Moving cells by dragging the selection's border: a move keeps what belongs to the cells and the formulas that refer to them
//! follow; Cmd/Ctrl copies; Shift makes room and closes up behind; whole rows and columns move as
//! lines; one undo step.

use kition_sheet_core::{CellRef, RangeRef, Value};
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

fn set(s: &mut Session, cell: &str, input: &str) {
    run(s, "cell.set", json!({"cell": cell, "input": input}));
}

fn text(s: &Session, cell: &str) -> String {
    let wb = &s.doc().unwrap().wb;
    match wb.active().unwrap().value(CellRef::parse(cell).unwrap()) {
        Value::Text(t) => t.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Empty => String::new(),
        other => format!("{other:?}"),
    }
}

fn formula(s: &Session, cell: &str) -> String {
    s.doc()
        .unwrap()
        .wb
        .active()
        .unwrap()
        .cell(CellRef::parse(cell).unwrap())
        .and_then(|c| c.formula.as_ref().map(|f| f.text.clone()))
        .unwrap_or_default()
}

fn sheet(s: &Session) -> &kition_sheet_engine::model::Sheet {
    s.doc().unwrap().wb.active().unwrap()
}

#[test]
fn a_move_takes_the_cells_and_formulas_follow_them() {
    let mut s = session();
    set(&mut s, "A1", "1");
    set(&mut s, "A2", "2");
    set(&mut s, "B1", "=A1+A2");
    set(&mut s, "C1", "=SUM(A1:A2)");
    run(&mut s, "format.bold", json!({"range": "A1"}));
    let answer = run(&mut s, "edit.moveCells", json!({"from": "A1:A2", "to": "D4"}));
    assert_eq!(answer["range"], json!("D4:D5"));
    assert_eq!((text(&s, "A1"), text(&s, "A2")), (String::new(), String::new()), "the place left is empty");
    assert_eq!((text(&s, "D4"), text(&s, "D5")), ("1".into(), "2".into()));
    assert_eq!(formula(&s, "B1"), "D4+D5", "a formula that read the cells follows them");
    assert_eq!(formula(&s, "C1"), "SUM(D4:D5)");
    assert_eq!(text(&s, "B1"), "3");
    let wb = &s.doc().unwrap().wb;
    let style = sheet(&s).cell(CellRef::parse("D4").unwrap()).unwrap().style;
    assert!(wb.styles.get(style).font.bold, "the formats go with the cells");
    assert_eq!(s.doc().unwrap().selection.a1(), "D4:D5", "the block lands selected");
    // One step undoes the whole move.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((text(&s, "A1"), text(&s, "D4"), formula(&s, "B1")), ("1".into(), String::new(), "A1+A2".into()));
}

#[test]
fn merged_areas_notes_validation_and_conditional_formats_go_with_the_block() {
    let mut s = session();
    set(&mut s, "A1", "合并");
    run(&mut s, "cell.merge", json!({"range": "A1:B1"}));
    run(&mut s, "comment.addNote", json!({"cell": "A2", "body": "备注"}));
    run(&mut s, "data.validation", json!({"range": "A2", "kind": "list", "value": "\"是,否\""}));
    run(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "B2", "rule": {"kind": "cellValue", "operator": "greaterThan", "value": "5", "preset": "lightRedFill"}}),
    );
    run(&mut s, "edit.moveCells", json!({"from": "A1:B2", "to": "C5"}));
    let sh = sheet(&s);
    assert!(sh.merges.contains(&RangeRef::parse("C5:D5").unwrap()), "{:?}", sh.merges);
    assert!(!sh.merges.contains(&RangeRef::parse("A1:B1").unwrap()), "the old merged area is gone");
    assert!(sh.comments.contains_key(&CellRef::parse("C6").unwrap()) && !sh.comments.contains_key(&CellRef::parse("A2").unwrap()));
    assert!(
        sh.validations.iter().any(|v| v.ranges.contains(&RangeRef::parse("C6").unwrap())),
        "{:?}",
        sh.validations.iter().map(|v| v.ranges.clone()).collect::<Vec<_>>()
    );
    assert!(sh.cond_formats.iter().any(|c| c.ranges.contains(&RangeRef::parse("D6").unwrap())));
}

#[test]
fn a_copy_leaves_the_block_and_pastes_it_again() {
    let mut s = session();
    set(&mut s, "A1", "x");
    set(&mut s, "A2", "=A1&\"y\"");
    run(&mut s, "edit.moveCells", json!({"from": "A1:A2", "to": "C1", "copy": true}));
    assert_eq!((text(&s, "A1"), text(&s, "C1")), ("x".into(), "x".into()));
    assert_eq!(formula(&s, "C2"), "C1&\"y\"", "a copied formula's relative references move");
    assert_eq!(formula(&s, "A2"), "A1&\"y\"");
}

#[test]
fn shift_makes_room_and_closes_up_behind() {
    let mut s = session();
    for (i, v) in ["a", "b", "c", "d", "e"].iter().enumerate() {
        set(&mut s, &format!("A{}", i + 1), v);
    }
    set(&mut s, "B1", "=A2");
    // a b c d e: b moves to between d and e.
    let answer = run(&mut s, "edit.moveCells", json!({"from": "A2", "to": "A5", "insert": "down"}));
    let column: Vec<String> = (1..=5).map(|r| text(&s, &format!("A{r}"))).collect();
    assert_eq!(column, ["a", "c", "d", "b", "e"]);
    assert_eq!(answer["range"], json!("A4"));
    assert_eq!(formula(&s, "B1"), "A4", "the reference follows b");
    // And back up: b goes in above c.
    run(&mut s, "edit.moveCells", json!({"from": "A4", "to": "A2", "insert": "down"}));
    let column: Vec<String> = (1..=5).map(|r| text(&s, &format!("A{r}"))).collect();
    assert_eq!(column, ["a", "b", "c", "d", "e"]);
    // Right: the cells in the row make room.
    set(&mut s, "D1", "q");
    run(&mut s, "edit.moveCells", json!({"from": "D1", "to": "A1", "insert": "right"}));
    assert_eq!((text(&s, "A1"), text(&s, "B1"), text(&s, "D1")), ("q".into(), "a".into(), String::new()));
}

#[test]
fn whole_rows_and_columns_move_as_lines() {
    let mut s = session();
    for r in 1..=4 {
        set(&mut s, &format!("A{r}"), &format!("r{r}"));
    }
    run(&mut s, "row.setHeight", json!({"rows": "2:2", "height": 30}));
    set(&mut s, "C1", "=A2");
    // Row 2 goes in under row 4.
    let answer = run(&mut s, "edit.moveCells", json!({"from": "2:2", "to": "A5", "insert": "down"}));
    assert_eq!(answer["range"], json!("4:4"));
    let column: Vec<String> = (1..=4).map(|r| text(&s, &format!("A{r}"))).collect();
    assert_eq!(column, ["r1", "r3", "r4", "r2"]);
    assert_eq!(sheet(&s).row_height(3), 40.0, "the row keeps its height");
    assert_eq!(formula(&s, "C1"), "A4");
    // A column dropped over another (no Shift) replaces it.
    set(&mut s, "E1", "e");
    run(&mut s, "edit.moveCells", json!({"from": "E:E", "to": "G1"}));
    assert_eq!((text(&s, "E1"), text(&s, "G1")), (String::new(), "e".into()));
    assert_eq!(s.doc().unwrap().selection.a1(), "G:G");
}

#[test]
fn a_move_refuses_what_it_cannot_do() {
    let mut s = session();
    set(&mut s, "A1", "1");
    assert!(s.execute("edit.moveCells", json!({"from": "A1"})).is_err(), "`to` is needed");
    assert!(s.execute("edit.moveCells", json!({"from": "A1:B2", "to": "XFD1"})).is_err(), "past the sheet's edge");
    assert!(s.execute("edit.moveCells", json!({"from": "A1", "to": "B1", "insert": "up"})).is_err());
    // Onto itself: nothing changes.
    run(&mut s, "edit.moveCells", json!({"from": "A1", "to": "A1"}));
    assert_eq!(text(&s, "A1"), "1");
}

#[test]
fn a_new_sheet_has_the_default_column_width_and_row_height() {
    let mut s = session();
    let sh = sheet(&s);
    assert_eq!((sh.default_col_width, sh.default_row_height), (69.0, 19.0), "51.75 pt by 14.25 pt");
    run(&mut s, "sheet.insert", json!({"name": "Two"}));
    let sh = sheet(&s);
    assert_eq!((sh.col_width(3), sh.row_height(3)), (69.0, 19.0));
    // Saved and opened again, the sizes stay.
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().wb, "Sizes.xlsx").unwrap();
    let (wb, _) = kition_sheet_engine::io::open_bytes("Sizes.xlsx", &bytes).unwrap();
    let sh = wb.sheet(0).unwrap();
    assert!(
        (sh.default_col_width - 69.0).abs() < 0.01 && (sh.default_row_height - 19.0).abs() < 0.01,
        "{} {}",
        sh.default_col_width,
        sh.default_row_height
    );
}

#[test]
fn merge_destination_keeps_the_source_and_rejects_hidden_values() {
    for (command, params) in [
        ("edit.moveCells", json!({"from":"C1","to":"B1"})),
        ("edit.moveCells", json!({"from":"C1","to":"B1","copy":true})),
        ("edit.paste", json!({"at":"B1"})),
        ("edit.paste", json!({"at":"A1","text":"Heading\tHidden"})),
        ("edit.paste", json!({"at":"B1","text":"=C1"})),
    ] {
        let mut s = session();
        set(&mut s, "A1", "Heading");
        set(&mut s, "C1", "Next");
        set(&mut s, "C2", "=C1");
        run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
        run(&mut s, "edit.cut", json!({"range":"C1"}));
        let error = s.execute(command, params).unwrap_err().to_string();
        assert!(error.contains("A1:B1"), "{command}: {error}");
        assert_eq!(["A1", "B1", "C1"].map(|c| text(&s, c)), ["Heading", "", "Next"]);
        assert_eq!(formula(&s, "C2"), "C1");
        assert_eq!(sheet(&s).merges, [RangeRef::parse("A1:B1").unwrap()]);
        // Retrying the cut in a free cell still works.
        run(&mut s, "edit.paste", json!({"at":"D1"}));
        assert_eq!([text(&s, "C1"), text(&s, "D1")], ["", "Next"]);
        assert_eq!(formula(&s, "C2"), "D1");
    }
}

#[test]
fn merge_destination_allows_anchor_blank_and_replacement_merge() {
    let mut s = session();
    run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
    run(&mut s, "range.setValues", json!({"range":"A1","values":[["Heading",null]]}));
    set(&mut s, "D1", "Another");
    run(&mut s, "edit.moveCells", json!({"from":"D1","to":"A1"}));
    assert_eq!(text(&s, "A1"), "Another");
    set(&mut s, "D2", "Moved");
    run(&mut s, "cell.merge", json!({"range":"D2:E2"}));
    run(&mut s, "edit.moveCells", json!({"from":"D2:E2","to":"B1"}));
    assert_eq!(sheet(&s).merges, [RangeRef::parse("B1:C1").unwrap()]);
    assert_eq!(text(&s, "B1"), "Moved");
}

#[test]
fn merge_destination_checks_the_actual_sheet_and_the_whole_block() {
    let mut s = session();
    set(&mut s, "A1", "Left");
    set(&mut s, "B1", "Right");
    run(&mut s, "sheet.insert", json!({"name":"Notes"}));
    set(&mut s, "D2", "Title");
    run(&mut s, "cell.merge", json!({"range":"D2:E2"}));
    run(&mut s, "sheet.activate", json!({"sheet":"Sheet1"}));
    run(&mut s, "edit.copy", json!({"range":"A1:B1"}));
    assert!(s.execute("edit.paste", json!({"at":"Notes!D2"})).is_err());
    let values = run(&mut s, "sheet.read", json!({"range":"Notes!D2:E2"}));
    assert_eq!(values["values"], json!([["Title", null]]));
    run(&mut s, "edit.paste", json!({"at":"D2"}));
    assert_eq!(["D2", "E2"].map(|c| text(&s, c)), ["Left", "Right"]);
}

#[test]
fn merge_destination_keeps_direct_writes_separate_from_clipboard_operations() {
    let mut s = session();
    set(&mut s, "A1", "Heading");
    run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
    // An existing workbook can already hold a value under a heading.
    set(&mut s, "B1", "120");
    assert_eq!(text(&s, "B1"), "120");
    run(&mut s, "range.setValues", json!({"range":"B1","values":[["120"]]}));
    assert_eq!(text(&s, "B1"), "120");
    // A second writer can change this cell directly. A move, even of an equal
    // value, must not silently clear its source or overwrite the covered cell.
    run(&mut s, "range.setValues", json!({"range":"B1","values":[[121]]}));
    set(&mut s, "C1", "121");
    assert!(s.execute("edit.moveCells", json!({"from":"C1","to":"B1"})).is_err());
    assert_eq!([text(&s, "B1"), text(&s, "C1")], ["121", "121"]);
    run(&mut s, "cell.unmerge", json!({"range":"A1:B1"}));
    assert_eq!(text(&s, "B1"), "121");
}

#[test]
fn merge_destination_preserves_a_merge_copied_from_another_workbook() {
    let mut source = session();
    set(&mut source, "A1", "Name");
    run(&mut source, "format.bold", json!({"range":"A1"}));
    run(&mut source, "cell.merge", json!({"range":"A1:B1"}));
    // Imported workbooks can retain another header under the merged heading.
    set(&mut source, "B1", "Quantity");
    set(&mut source, "D1", "TRUE");
    run(&mut source, "checkbox.insert", json!({"range":"D1"}));
    let copied = run(&mut source, "edit.copy", json!({"range":"A1:D2","html":true}));

    let mut dest = session();
    run(&mut dest, "select.set", json!({"range":"B3"}));
    dest.execute("edit.paste", json!({"html":copied["html"],"text":copied["text"]})).unwrap();
    assert_eq!(text(&dest, "B3"), "Name");
    assert_eq!(sheet(&dest).merges, [RangeRef::parse("B3:C3").unwrap()]);
    let wb = &dest.doc().unwrap().wb;
    assert!(wb.styles.get(sheet(&dest).style_id(CellRef::parse("B3").unwrap())).font.bold);
    let checkbox = CellRef::parse("E3").unwrap();
    assert!(kition_sheet_engine::cmd::extra::is_checkbox(wb, wb.active_sheet, checkbox));
    assert_eq!(sheet(&dest).value(checkbox), Value::Bool(true));
    run(&mut dest, "cell.unmerge", json!({"range":"B3:C3"}));
    assert_eq!(text(&dest, "C3"), "Quantity");
}

#[test]
fn merge_destination_still_checks_other_cells_when_a_merge_travels_with_the_copy() {
    let mut s = session();
    set(&mut s, "A1", "Name");
    run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
    set(&mut s, "B1", "Quantity");
    set(&mut s, "D1", "Total");
    set(&mut s, "C3", "Heading");
    run(&mut s, "cell.merge", json!({"range":"C3:D3"}));
    run(&mut s, "edit.copy", json!({"range":"A1:D1"}));
    let error = s.execute("edit.paste", json!({"at":"A3"})).unwrap_err().to_string();
    assert!(error.contains("C3:D3"), "{error}");
    assert_eq!([text(&s, "A3"), text(&s, "C3"), text(&s, "D3")], ["", "Heading", ""]);
    assert_eq!(sheet(&s).merges.len(), 2);
}

#[test]
fn merge_destination_lets_a_block_move_with_the_value_its_own_merge_covers() {
    // An imported workbook can hold a second label under a merged heading.
    let labelled = || {
        let mut s = session();
        set(&mut s, "A1", "Name");
        run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
        set(&mut s, "B1", "Quantity");
        s
    };
    for to in ["D1", "B1", "A5"] {
        let mut s = labelled();
        run(&mut s, "edit.moveCells", json!({"from":"A1:B1","to":to}));
        let start = CellRef::parse(to).unwrap();
        let end = CellRef::new(start.row, start.col + 1);
        assert_eq!(sheet(&s).merges, [RangeRef::new(start, end)], "{to}");
        assert_eq!([sheet(&s).value(start), sheet(&s).value(end)], [Value::text("Name"), Value::text("Quantity")], "{to}");
        assert_eq!(text(&s, "A1"), "", "{to}");
    }
    // Another merge there still refuses what it would hide, and the block stays whole.
    let mut s = labelled();
    set(&mut s, "D1", "Total");
    set(&mut s, "C3", "Heading");
    run(&mut s, "cell.merge", json!({"range":"C3:D3"}));
    let error = s.execute("edit.moveCells", json!({"from":"A1:D1","to":"A3"})).unwrap_err().to_string();
    assert!(error.contains("C3:D3"), "{error}");
    assert_eq!(["A1", "B1", "D1", "A3", "C3", "D3"].map(|c| text(&s, c)), ["Name", "Quantity", "Total", "", "Heading", ""]);
    assert_eq!(sheet(&s).merges, ["A1:B1", "C3:D3"].map(|r| RangeRef::parse(r).unwrap()));
}

/// A merge that a paste brings lands on every cell it covers, also on those that the paste does not write.
#[test]
fn brought_merge_does_not_hide_the_value_beside_a_skipped_blank() {
    for command in ["edit.copy", "edit.cut"] {
        let mut s = session();
        set(&mut s, "A1", "100");
        set(&mut s, "D1", "900");
        run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
        run(&mut s, command, json!({"range":"A1:B1"}));
        let error = s.execute("edit.pasteSpecial", json!({"at":"C1","what":"all","skipBlanks":true})).unwrap_err().to_string();
        assert!(error.contains("C1:D1 would hide the value at D1"), "{command}: {error}");
        assert_eq!(["A1", "C1", "D1"].map(|c| text(&s, c)), ["100", "", "900"], "{command}");
        assert_eq!(sheet(&s).merges, [RangeRef::parse("A1:B1").unwrap()], "{command}");
        // What was copied still goes where nothing is.
        run(&mut s, "edit.pasteSpecial", json!({"at":"C3","what":"all","skipBlanks":true}));
        assert_eq!(text(&s, "C3"), "100", "{command}");
        assert!(sheet(&s).merges.contains(&RangeRef::parse("C3:D3").unwrap()), "{command}");
    }
}

#[test]
fn brought_merge_does_not_hide_a_value_past_the_copied_cells() {
    let mut s = session();
    set(&mut s, "A1", "100");
    run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
    run(&mut s, "sheet.insert", json!({"name":"Sheet2"}));
    set(&mut s, "B5", "900");
    run(&mut s, "cell.merge", json!({"range":"A8:B8"}));
    // An imported workbook can hold a value under a merged area already.
    set(&mut s, "B8", "800");
    run(&mut s, "sheet.activate", json!({"sheet":"Sheet1"}));
    run(&mut s, "edit.copy", json!({"range":"1:1"}));
    run(&mut s, "sheet.activate", json!({"sheet":"Sheet2"}));
    let error = s.execute("edit.pasteSpecial", json!({"at":"A5","what":"formats"})).unwrap_err().to_string();
    assert!(error.contains("A5:B5 would hide the value at B5"), "{error}");
    assert_eq!(text(&s, "B5"), "900");
    assert_eq!(sheet(&s).merges, [RangeRef::parse("A8:B8").unwrap()]);
    run(&mut s, "edit.pasteSpecial", json!({"at":"A8","what":"formats"}));
    assert_eq!(text(&s, "B8"), "800", "covered before, and still there");
    assert_eq!(sheet(&s).merges, [RangeRef::parse("A8:B8").unwrap()]);
}

/// Among many areas each one is told from the others: over a value beside it none of them lands.
#[test]
fn brought_merges_are_each_looked_at_where_they_land() {
    let mut s = session();
    // Three areas, one of them two rows high beside another; copied, they land from row 11 on.
    for (cell, area) in [("A1", "A1:B2"), ("C1", "C1:D1"), ("C2", "C2:D2")] {
        set(&mut s, cell, "1");
        run(&mut s, "cell.merge", json!({"range":area}));
    }
    set(&mut s, "E11", "beside");
    run(&mut s, "edit.copy", json!({"range":"A1:D2"}));
    for (cell, area) in [("B12", "A11:B12"), ("D11", "C11:D11"), ("D12", "C12:D12")] {
        set(&mut s, cell, "900");
        let error = s.execute("edit.pasteSpecial", json!({"at":"A11","what":"all","skipBlanks":true})).unwrap_err().to_string();
        assert!(error.contains(&format!("{area} would hide the value at {cell}")), "{error}");
        assert_eq!((text(&s, cell), sheet(&s).merges.len()), ("900".to_string(), 3));
        run(&mut s, "edit.clearContents", json!({"range":cell}));
    }
    // The upper-left cell of an area shows what it holds.
    set(&mut s, "C12", "shown");
    run(&mut s, "edit.pasteSpecial", json!({"at":"A11","what":"formats"}));
    assert_eq!((["C12", "E11"].map(|c| text(&s, c)), sheet(&s).merges.len()), (["shown", "beside"].map(String::from), 6));
}

#[test]
fn merge_destination_takes_formats_over_a_value_it_covered_before() {
    let mut s = session();
    set(&mut s, "A1", "Name");
    run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
    set(&mut s, "B1", "Quantity");
    run(&mut s, "format.bold", json!({"range":"C1:D1"}));
    run(&mut s, "edit.copy", json!({"range":"C1:D1"}));
    run(&mut s, "edit.pasteSpecial", json!({"at":"A1","what":"formats"}));
    let wb = &s.doc().unwrap().wb;
    assert!(wb.styles.get(sheet(&s).style_id(CellRef::parse("A1").unwrap())).font.bold);
    assert_eq!(["A1", "B1"].map(|c| text(&s, c)), ["Name", "Quantity"]);
    assert_eq!(sheet(&s).merges, [RangeRef::parse("A1:B1").unwrap()]);
    // The formats of a merged area bring it along, and it would hide a value that shows now.
    set(&mut s, "A5", "Left");
    set(&mut s, "B5", "Right");
    run(&mut s, "edit.copy", json!({"range":"A1:B1"}));
    let error = s.execute("edit.pasteSpecial", json!({"at":"A5","what":"formats"})).unwrap_err().to_string();
    assert!(error.contains("A5:B5"), "{error}");
    assert_eq!(["A5", "B5"].map(|c| text(&s, c)), ["Left", "Right"]);
    assert_eq!(sheet(&s).merges, [RangeRef::parse("A1:B1").unwrap()]);
}

/// Merged cells that a paste brings are none there yet: the message asks for another destination alone. Those
/// that are there can be unmerged.
#[test]
fn a_refusal_over_merged_cells_says_what_can_be_done() {
    let mut s = session();
    set(&mut s, "A1", "100");
    set(&mut s, "D1", "900");
    run(&mut s, "cell.merge", json!({"range":"A1:B1"}));
    run(&mut s, "cell.merge", json!({"range":"C6:D6"}));
    set(&mut s, "A7", "1");
    set(&mut s, "B7", "2");
    run(&mut s, "edit.copy", json!({"range":"A1:B1"}));
    for params in [json!({"at":"C1","what":"all","skipBlanks":true}), json!({"at":"C1","what":"formats"})] {
        let error = s.execute("edit.pasteSpecial", params.clone()).unwrap_err().to_string();
        assert_eq!(error, "The merged cells C1:D1 would hide the value at D1. Choose another destination.", "{params}");
    }
    let error = s.execute("edit.moveCells", json!({"from":"A7:B7","to":"C6"})).unwrap_err().to_string();
    assert_eq!(error, "The merged cells C6:D6 would hide the value at D6. Unmerge them first or choose another destination.");
}
