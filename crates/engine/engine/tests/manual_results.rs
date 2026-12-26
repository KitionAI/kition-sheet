//! A workbook in manual calculation keeps the results its file holds until the person asks for new
//! ones: opening it, an edit that moves cells, an undo and another person's change leave them,
//! also those of functions this engine does not know.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::{DocState, MemoryBlobs, Session, Version};
use kition_sheet_model::{CalcMode, Cell, Formula, Workbook};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn at(cell: &str) -> CellRef {
    CellRef::parse(cell).unwrap()
}

/// A1 holds 5, B1 the 125 another application's own function gave for it, B2 a stale 7.
fn workbook(full: bool) -> Workbook {
    let mut wb = Workbook::new();
    wb.calc.mode = CalcMode::Manual;
    wb.calc.full_calc_on_load = full;
    let sheet = wb.sheet_mut(0).unwrap();
    sheet.set_cell(at("A1"), Cell::value(Value::Number(5.0)));
    for (cell, formula, result) in [("B1", "IFERROR(MYBONUS(A1),0)", 125.0), ("B2", "$A$1*2", 7.0)] {
        let mut held = Cell::value(Value::Number(result));
        held.formula = Some(Formula::new(formula).into());
        sheet.set_cell(at(cell), held);
    }
    wb
}

/// The workbook as a file, which asks for a full calculation as it opens when `full` is set.
fn file(full: bool) -> Vec<u8> {
    let bytes = kition_sheet_xlsx::write_xlsx(&workbook(full)).unwrap();
    assert_eq!(kition_sheet_xlsx::read_xlsx(&bytes).unwrap().0.calc.full_calc_on_load, full);
    bytes
}

fn opened(bytes: &[u8]) -> Session {
    let (wb, _) = kition_sheet_xlsx::read_xlsx(bytes).unwrap();
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Pay".into()));
    s
}

fn number(wb: &Workbook, cell: &str) -> Option<f64> {
    wb.sheet(0).unwrap().value(at(cell)).as_f64()
}

fn results(s: &Session, cells: [&str; 2]) -> [Option<f64>; 2] {
    cells.map(|cell| number(&s.doc().unwrap().wb, cell))
}

const HELD: [Option<f64>; 2] = [Some(125.0), Some(7.0)];

#[test]
fn a_file_keeps_its_results_through_edits_and_a_save() {
    let mut s = opened(&file(false));
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "opened");
    run(&mut s, "cell.set", json!({ "cell": "D1", "input": "note" }));
    run(&mut s, "row.insert", json!({ "rows": "1:1" }));
    assert_eq!(results(&s, ["B2", "B3"]), HELD, "a row inserted above");
    let saved = kition_sheet_xlsx::write_xlsx(&s.doc().unwrap().wb).unwrap();
    let (back, _) = kition_sheet_xlsx::read_xlsx(&saved).unwrap();
    assert_eq!((number(&back, "B2"), number(&back, "B3")), (HELD[0], HELD[1]), "saved");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "undone");
}

#[test]
fn results_are_calculated_when_asked_for() {
    let mut s = opened(&file(false));
    run(&mut s, "formula.calculateNow", json!({}));
    assert_eq!(results(&s, ["B1", "B2"]), [Some(0.0), Some(10.0)]);
    // A formula typed in is calculated itself; one that lost its cell says so.
    run(&mut s, "cell.set", json!({ "cell": "C1", "input": "=A1+1" }));
    assert_eq!(number(&s.doc().unwrap().wb, "C1"), Some(6.0));
    let mut s = opened(&file(false));
    run(&mut s, "column.delete", json!({ "cols": "A:A" }));
    assert!(s.doc().unwrap().wb.sheet(0).unwrap().value(at("A2")).is_error(), "the cell it read is gone");
    // A file that asks to be calculated is.
    assert_eq!(results(&opened(&file(true)), ["B1", "B2"]), [Some(0.0), Some(10.0)]);
}

#[test]
fn a_formula_without_a_result_is_calculated_alone() {
    let mut wb = workbook(false);
    wb.sheet_mut(0).unwrap().set_cell(at("B3"), Cell::formula(Formula::new("$A$1*3")));
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Pay".into()));
    assert_eq!(number(&s.doc().unwrap().wb, "B3"), Some(15.0));
    assert_eq!(results(&s, ["B1", "B2"]), HELD);
}

/// Sends `from`'s changes that `to` lacks.
fn send(from: &mut Session, to: &mut Session) {
    let since = to.version().unwrap();
    to.add_blobs(&from.blobs_since(&since).unwrap()).unwrap();
    let bytes = from.export_changes(&since).unwrap();
    to.import_changes(&bytes).unwrap();
}

#[test]
fn a_file_that_asks_for_a_calculation_gets_it_beside_its_kdm_state() {
    let bytes = file(true);
    let snapshot = opened(&bytes).snapshot().unwrap();
    let mut s = Session::new();
    s.open_with_kdm_state("Pay.xlsx", &bytes, &snapshot, MemoryBlobs::default()).unwrap();
    assert_eq!(results(&s, ["B1", "B2"]), [Some(0.0), Some(10.0)]);
}

#[test]
fn a_shared_workbook_keeps_its_results() {
    let bytes = file(false);
    let snapshot = opened(&bytes).snapshot().unwrap();
    let mut s = Session::new();
    s.open_with_kdm_state("Pay.xlsx", &bytes, &snapshot, MemoryBlobs::default()).unwrap();
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "opened beside its KDM state");
    let mut other = Session::new();
    let blobs = s.blobs_since(&Version::empty()).unwrap();
    other.open_snapshot(&s.snapshot().unwrap(), blobs).unwrap();
    // Another person types in a cell, then inserts a row below the formulas.
    run(&mut other, "cell.set", json!({ "cell": "D1", "input": "seen" }));
    send(&mut other, &mut s);
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "another person typed");
    run(&mut other, "row.insert", json!({ "rows": "3:3" }));
    send(&mut other, &mut s);
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "another person inserted a row");
    run(&mut s, "cell.set", json!({ "cell": "D2", "input": "mine" }));
    run(&mut s, "row.insert", json!({ "rows": "1:1" }));
    assert_eq!(results(&s, ["B2", "B3"]), HELD, "a row inserted above");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "undone");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "undone again");
}
