//! What a sheet prints follows its cells: a print area of several blocks, as a file may have one, stays
//! until another is set, and page breaks and repeated rows and columns move with their lines.

use kition_sheet_core::RangeRef;
use kition_sheet_engine::{DocState, Session};
use kition_sheet_model::{Sheet, Workbook};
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
