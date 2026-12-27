//! What a sheet prints follows its cells: a print area of several blocks, as a file may have one, stays
//! until another is set, and page breaks and repeated rows and columns move with their lines.

use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_engine::{DocState, Session};
use kition_sheet_model::{Cell, DefinedName, Sheet, Workbook};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn areas(wb: &Workbook) -> Vec<String> {
    wb.sheet(0).unwrap().print.print_areas().iter().map(RangeRef::a1).collect()
}

fn session() -> Session {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    // A comma stands between the blocks, and in the names of these two sheets.
    sheet.name = "Q1, Q2".into();
    sheet.print.set_print_areas(["A1:B9", "D1:E9", "D20:E29"].map(|area| RangeRef::parse(area).unwrap()));
    sheet.print.title_rows = Some((0, 1));
    wb.sheets.push(Sheet::new("Q3, Q4").into());
    let (read, _) = kition_sheet_xlsx::read_xlsx(&kition_sheet_xlsx::write_xlsx(&wb).unwrap()).unwrap();
    assert_eq!(areas(&read), ["A1:B9", "D1:E9", "D20:E29"]);
    assert_eq!(read.sheet(0).unwrap().print.title_rows, Some((0, 1)));
    let mut s = Session::new();
    s.add_document(DocState::new(read, None, "Plan".into()));
    s
}

#[test]
fn every_block_of_a_print_area_moves_with_the_cells_and_is_saved() {
    let mut s = session();
    run(&mut s, "row.insert", json!({ "rows": "10:11" }));
    run(&mut s, "column.delete", json!({ "cols": "A:B" }));
    let kept = ["B1:C9", "B22:C31"];
    let wb = &s.doc().unwrap().wb;
    assert_eq!(areas(wb), kept, "the first went with its columns");
    let (read, _) = kition_sheet_xlsx::read_xlsx(&kition_sheet_xlsx::write_xlsx(wb).unwrap()).unwrap();
    assert_eq!(areas(&read), kept, "an .xlsx");
    let mut again = Session::new();
    let bytes = s.ksheet_bytes().unwrap();
    again.open_ksheet(&bytes).unwrap();
    assert_eq!(areas(&again.doc().unwrap().wb), kept, "a .ksheet");
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(areas(&s.doc().unwrap().wb), ["A1:B9", "D1:E9", "D20:E29"]);
}

#[test]
fn another_print_area_takes_the_place_of_all_blocks() {
    let mut s = session();
    let read = run(&mut s, "page.pageSetup", json!({ "printArea": "A1:B9", "header": "Totals" }));
    assert_eq!(areas(&s.doc().unwrap().wb).len(), 3, "the area as it was read: {read}");
    assert_eq!((&read["printArea"], &read["otherPrintAreas"]), (&json!("A1:B9"), &json!(["D1:E9", "D20:E29"])), "the blocks that stay are told");
    let read = run(&mut s, "page.pageSetup", json!({ "printArea": "A1:B12" }));
    assert!(read.get("otherPrintAreas").is_none(), "{read}");
    assert_eq!(areas(&s.doc().unwrap().wb), ["A1:B12"]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "page.printArea", json!({ "range": "A1:B9" }));
    assert_eq!(areas(&s.doc().unwrap().wb), ["A1:B9"], "set to these cells alone");
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "page.printArea", json!({ "clear": true }));
    assert!(areas(&s.doc().unwrap().wb).is_empty());
}

/// The ranges of the pages that are printed.
fn printed(s: &mut Session) -> Vec<String> {
    let pages = run(s, "file.printPreview", json!({}));
    pages["pageList"].as_array().unwrap().iter().map(|page| page["range"].as_str().unwrap().to_owned()).collect()
}

/// A print area that a formula gives goes as far as the cells it counts, and reads them wherever they
/// are; the pieces of the formula are no blocks.
#[test]
fn a_print_area_given_by_a_formula_prints_the_cells_that_it_gives() {
    let mut wb = Workbook::new();
    for row in 0..4 {
        for col in 0..5 {
            wb.sheet_mut(0).unwrap().set_cell(CellRef::new(row, col), Cell::value(Value::Number(f64::from(row))));
        }
    }
    let formula = "OFFSET(Sheet1!$A$1,0,0,COUNTA(Sheet1!$A:$A),2)";
    let name = DefinedName { name: DefinedName::PRINT_AREA.into(), scope: Some(0), formula: formula.into(), comment: String::new(), hidden: true };
    wb.names.push(name);
    let (read, _) = kition_sheet_xlsx::read_xlsx(&kition_sheet_xlsx::write_xlsx(&wb).unwrap()).unwrap();
    let mut s = Session::new();
    s.add_document(DocState::new(read, None, "Plan".into()));
    assert_eq!(printed(&mut s), ["A1:B4"]);
    run(&mut s, "cell.set", json!({ "cell": "A5", "input": "9" }));
    assert_eq!(printed(&mut s), ["A1:B5"], "one more is counted");
    run(&mut s, "column.insert", json!({ "cols": "A:A" }));
    run(&mut s, "sheet.rename", json!({ "name": "Q1 Sales" }));
    assert_eq!(printed(&mut s), ["B1:C5"], "its cells moved");
    let given = |s: &Session| s.doc().unwrap().wb.names.iter().map(|name| name.formula.clone()).collect::<Vec<_>>();
    assert_eq!(given(&s), ["OFFSET('Q1 Sales'!$B$1,0,0,COUNTA('Q1 Sales'!$B:$B),2)"]);
    let mut again = Session::new();
    again.open_ksheet(&s.ksheet_bytes().unwrap()).unwrap();
    assert_eq!(printed(&mut again), ["B1:C5"], "a .ksheet");
    // Told, and given back as it was read, it is the formula's still.
    let read = run(&mut s, "page.pageSetup", json!({ "printArea": "B1:C5", "header": "Totals" }));
    assert_eq!((&read["printArea"], given(&s).len()), (&json!("B1:C5"), 1), "{read}");
    // Another one, and none, take its place.
    run(&mut s, "page.pageSetup", json!({ "printArea": "B1:C2" }));
    assert_eq!((printed(&mut s), given(&s).len()), (vec!["B1:C2".to_owned()], 0));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(printed(&mut s), ["B1:C5"], "undone");
    run(&mut s, "page.printArea", json!({ "clear": true }));
    assert_eq!((printed(&mut s), given(&s).len()), (vec!["B1:F5".to_owned()], 0), "cleared");
}

/// A workbook with numbers in A1:E4 of its one sheet, which prints as the hidden name `name` says; from
/// an .xlsx.
fn given_by(name: &str, formula: &str) -> Session {
    let mut wb = Workbook::new();
    for row in 0..4 {
        for col in 0..5 {
            wb.sheet_mut(0).unwrap().set_cell(CellRef::new(row, col), Cell::value(Value::Number(f64::from(row))));
        }
    }
    wb.names.push(DefinedName { name: name.into(), scope: Some(0), formula: formula.into(), comment: String::new(), hidden: true });
    let (read, _) = kition_sheet_xlsx::read_xlsx(&kition_sheet_xlsx::write_xlsx(&wb).unwrap()).unwrap();
    let mut s = Session::new();
    s.add_document(DocState::new(read, None, "Plan".into()));
    s
}

fn formulas(s: &Session) -> Vec<String> {
    s.doc().unwrap().wb.names.iter().map(|name| name.formula.clone()).collect()
}

#[test]
fn every_block_of_a_print_area_prints_on_pages_of_its_own() {
    let mut s = session();
    assert_eq!(printed(&mut s), ["A1:B9", "D1:E9", "D20:E29"]);
    let pdf = run(&mut s, "file.export", json!({ "format": "pdf" }));
    assert_eq!(pdf["pages"], 3, "a PDF");
    let one = run(&mut s, "file.printPreview", json!({ "cells": "D1:D2" }));
    assert_eq!((&one["pages"], &one["pageList"][0]["range"]), (&json!(1), &json!("D1:D2")), "cells asked for");
    run(&mut s, "page.pageSetup", json!({ "printArea": "A1:B12" }));
    assert_eq!(printed(&mut s), ["A1:B12"]);
}

/// Blocks beside a formula print with what it gives, and follow the name of their sheet as it does.
#[test]
fn a_print_area_of_blocks_and_a_formula_prints_them_all() {
    let mut s = given_by(DefinedName::PRINT_AREA, "(Sheet1!$A$1:$B$2,OFFSET(Sheet1!$D$1,0,0,COUNTA(Sheet1!$D:$D),1))");
    assert_eq!(printed(&mut s), ["A1:B2", "D1:D4"]);
    run(&mut s, "sheet.rename", json!({ "name": "Q1 Sales" }));
    run(&mut s, "row.insert", json!({ "rows": "1:1" }));
    assert_eq!(formulas(&s), ["('Q1 Sales'!$A$2:$B$3,OFFSET('Q1 Sales'!$D$2,0,0,COUNTA('Q1 Sales'!$D:$D),1))"]);
    assert_eq!(printed(&mut s), ["A2:B3", "D2:D5"]);
    let read = run(&mut s, "page.pageSetup", json!({ "printArea": "A2:B3", "header": "Totals" }));
    assert_eq!((&read["printArea"], &read["otherPrintAreas"], formulas(&s).len()), (&json!("A2:B3"), &json!(["D2:D5"]), 1), "{read}");
    // The formula gives no cells now: the blocks are left.
    run(&mut s, "edit.clearContents", json!({ "range": "D2:D5" }));
    assert_eq!(printed(&mut s), ["A2:B3"]);
}

/// A formula that gives no cells now is still the print area, until that is cleared.
#[test]
fn a_print_area_is_cleared_whatever_its_formula_gives() {
    let formula = "OFFSET(Sheet1!$A$1,0,0,COUNTA(Sheet1!$G:$G),2)";
    for clear in [("page.pageSetup", json!({ "printArea": "" })), ("page.printArea", json!({ "clear": true }))] {
        let mut s = given_by(DefinedName::PRINT_AREA, formula);
        assert_eq!(printed(&mut s), ["A1:E4"], "it gives none");
        run(&mut s, "page.pageSetup", json!({ "header": "Totals" }));
        assert_eq!(formulas(&s), [formula], "something else is set");
        run(&mut s, clear.0, clear.1.clone());
        assert!(formulas(&s).is_empty(), "{} {}", clear.0, clear.1);
        run(&mut s, "cell.set", json!({ "cell": "G1", "input": "1" }));
        assert_eq!(printed(&mut s), ["A1:G4"], "{} {}", clear.0, clear.1);
    }
}

/// Repeated rows and columns that a formula gives are those it gives now, and are the formula's until
/// others are set.
#[test]
fn repeated_lines_given_by_a_formula_are_those_it_gives() {
    let formula = "(Sheet1!$A:$A,OFFSET(Sheet1!$1:$1,0,0,COUNTA(Sheet1!$G:$G)+1))";
    let mut s = given_by(DefinedName::PRINT_TITLES, formula);
    let lines = |read: &Json| (read["titleRows"].clone(), read["titleColumns"].clone());
    let (rows, column) = (|last: u32| json!({ "first": 1, "last": last }), json!({ "first": "A", "last": "A" }));
    run(&mut s, "cell.set", json!({ "cell": "B300", "input": "1" }));
    let read = run(&mut s, "page.pageSetup", json!({}));
    assert_eq!(lines(&read), (rows(1), column.clone()), "{read}");
    run(&mut s, "cell.set", json!({ "cell": "G1", "input": "1" }));
    let read = run(&mut s, "page.pageSetup", json!({ "titleRows": rows(2), "titleColumns": column.clone() }));
    assert_eq!((lines(&read), formulas(&s)), ((rows(2), column.clone()), vec![formula.to_owned()]), "given back as read: {read}");
    let pages = printed(&mut s);
    let read = run(&mut s, "page.pageSetup", json!({ "titleRows": rows(3) }));
    assert_eq!((lines(&read), formulas(&s).len()), ((rows(3), column), 0), "others: {read}");
    run(&mut s, "page.pageSetup", json!({ "titleRows": rows(2) }));
    assert_eq!(printed(&mut s), pages, "the same rows, set");
    run(&mut s, "page.printTitles", json!({}));
    assert_ne!(printed(&mut s), pages, "none repeat");
}

/// One side of the lines that a formula repeats is set or cleared: it goes on giving the other one.
#[test]
fn a_formula_goes_on_giving_the_repeated_lines_that_are_not_set() {
    let offset = "OFFSET(Sheet1!$1:$1,0,0,COUNTA(Sheet1!$G:$G)+1)";
    let (rows, columns) = (|last: u32| json!({ "first": 1, "last": last }), |last: &str| json!({ "first": "A", "last": last }));
    let lines = |read: &Json| (read["titleRows"].clone(), read["titleColumns"].clone());
    let one_more = |s: &mut Session| {
        run(s, "cell.set", json!({ "cell": "G1", "input": "1" }));
        run(s, "page.pageSetup", json!({}))
    };
    for (given, set, formula, read) in [
        (format!("(Sheet1!$A:$A,{offset})"), Json::Null, offset.to_owned(), Json::Null),
        (format!("(Sheet1!$A:$A,{offset})"), columns("B"), format!("({offset},Sheet1!$A:$B)"), columns("B")),
        (offset.to_owned(), columns("B"), format!("({offset},Sheet1!$A:$B)"), columns("B")),
    ] {
        let mut s = given_by(DefinedName::PRINT_TITLES, &given);
        let now = run(&mut s, "page.pageSetup", json!({ "titleColumns": set }));
        assert_eq!((lines(&now), formulas(&s)), ((rows(1), read.clone()), vec![formula.clone()]), "{given}, {set}");
        assert_eq!(lines(&one_more(&mut s)), (rows(2), read.clone()), "{given}, {set}");
        let bytes = kition_sheet_xlsx::write_xlsx(&s.doc().unwrap().wb).unwrap();
        let mut saved = Session::new();
        saved.add_document(DocState::new(kition_sheet_xlsx::read_xlsx(&bytes).unwrap().0, None, "Plan".into()));
        assert_eq!(lines(&run(&mut saved, "page.pageSetup", json!({}))), (rows(2), read), "{given}, {set}: an .xlsx");
    }
    // Which side it gives cannot be told now: whoever sets one says both.
    let given = "OFFSET(Sheet1!$1:$1,0,0,COUNTA(Sheet1!$G:$G))";
    let mut s = given_by(DefinedName::PRINT_TITLES, given);
    let refused = s.execute("page.pageSetup", json!({ "titleColumns": columns("A") })).unwrap_err().to_string();
    assert!(refused.contains("titleRows") && refused.contains(given), "{refused}");
    assert_eq!(formulas(&s), [given]);
    let read = run(&mut s, "page.pageSetup", json!({ "titleRows": null, "titleColumns": columns("A") }));
    assert_eq!((lines(&read), formulas(&s).len()), ((Json::Null, columns("A")), 0));
}

/// Breaks and repeated lines of the first sheet, all as numbers from 1.
fn print_lines(s: &Session) -> (Vec<u32>, Vec<u32>, Option<(u32, u32)>, Option<(u32, u32)>) {
    let print = &s.doc().unwrap().wb.sheet(0).unwrap().print;
    let numbers = |lines: &[u32]| lines.iter().map(|line| line + 1).collect();
    let span = |lines: Option<(u32, u32)>| lines.map(|(first, last)| (first + 1, last + 1));
    (numbers(&print.row_breaks), numbers(&print.col_breaks), span(print.title_rows), span(print.title_cols))
}

/// A break stands before its row or column, and the repeated ones are a range: both go where their
/// lines go.
#[test]
fn page_breaks_and_repeated_lines_move_with_their_rows_and_columns() {
    let setup = json!({
        "rowBreaks": [11, 21],
        "columnBreaks": ["D", "H"],
        "titleRows": { "first": 2, "last": 3 },
        "titleColumns": { "first": "B", "last": "C" },
    });
    let same = (vec![11, 21], vec![4, 8], Some((2, 3)), Some((2, 3)));
    for (command, params, now) in [
        ("row.insert", json!({ "rows": "1:2" }), (vec![13, 23], vec![4, 8], Some((4, 5)), Some((2, 3)))),
        // Between the repeated rows, before the second break's row, and below all.
        ("row.insert", json!({ "rows": "3:3" }), (vec![12, 22], vec![4, 8], Some((2, 4)), Some((2, 3)))),
        ("row.insert", json!({ "rows": "21:21" }), (vec![11, 22], vec![4, 8], Some((2, 3)), Some((2, 3)))),
        ("row.insert", json!({ "rows": "40:44" }), same.clone()),
        ("row.delete", json!({ "rows": "3:5" }), (vec![8, 18], vec![4, 8], Some((2, 2)), Some((2, 3)))),
        // A break goes with its row, and the repeated rows with theirs; none stands before the first.
        ("row.delete", json!({ "rows": "11:11" }), (vec![20], vec![4, 8], Some((2, 3)), Some((2, 3)))),
        ("row.delete", json!({ "rows": "1:10" }), (vec![11], vec![4, 8], None, Some((2, 3)))),
        ("column.insert", json!({ "cols": "A:A" }), (vec![11, 21], vec![5, 9], Some((2, 3)), Some((3, 4)))),
        ("column.delete", json!({ "cols": "C:D" }), (vec![11, 21], vec![6], Some((2, 3)), Some((2, 2)))),
    ] {
        let mut s = Session::new();
        s.new_workbook();
        run(&mut s, "page.pageSetup", setup.clone());
        assert_eq!(print_lines(&s), same, "as set");
        run(&mut s, command, params.clone());
        assert_eq!(print_lines(&s), now, "{command} {params}");
        let bytes = kition_sheet_xlsx::write_xlsx(&s.doc().unwrap().wb).unwrap();
        let mut saved = Session::new();
        saved.add_document(DocState::new(kition_sheet_xlsx::read_xlsx(&bytes).unwrap().0, None, "Plan".into()));
        assert_eq!(print_lines(&saved), now, "{command} {params}, an .xlsx");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(print_lines(&s), same, "{command} {params} undone");
    }
}
