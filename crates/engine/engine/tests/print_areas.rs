//! A print area of several blocks, as a file may have one: all of them stay with the sheet, move with
//! its cells and are saved, until another area is set.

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
