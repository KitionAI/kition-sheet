//! A workbook in manual calculation keeps the results its file holds until the person asks for new
//! ones: opening it, an edit that moves cells, an undo and another person's change leave them,
//! also those of functions this engine does not know.

use kition_sheet_core::{CellError, CellRef, Value};
use kition_sheet_engine::{DocState, MemoryBlobs, Session, Version};
use kition_sheet_model::{CalcMode, Cell, DefinedName, Formula, Sheet, Workbook};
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

/// A formula with the result a file holds for it; without one, a formula not calculated yet.
fn formula(text: &str, result: Option<f64>) -> Cell {
    let mut cell = result.map_or_else(Cell::default, |number| Cell::value(Value::Number(number)));
    cell.formula = Some(Formula::new(text).into());
    cell
}

/// A document of `cells`, in manual calculation.
fn held(cells: &[(&str, &str, Option<f64>)]) -> Session {
    let mut wb = workbook(false);
    for &(cell, text, result) in cells {
        wb.sheet_mut(0).unwrap().set_cell(at(cell), formula(text, result));
    }
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Pay".into()));
    s
}

#[test]
fn a_calculated_formula_reads_the_results_that_are_held() {
    let mut s = held(&[("D1", "2+3", Some(9.0)), ("E1", "D1*2", None), ("F1", "E1+D1", None)]);
    let is = |s: &Session, cells: [&str; 3], what: &str| {
        let wb = &s.doc().unwrap().wb;
        assert_eq!(cells.map(|cell| number(wb, cell)), [Some(9.0), Some(18.0), Some(27.0)], "{what}");
    };
    is(&s, ["D1", "E1", "F1"], "opened: the 9 the file shows, and what follows from it");
    run(&mut s, "row.insert", json!({ "rows": "1:1" }));
    is(&s, ["D2", "E2", "F2"], "a row inserted above");
    run(&mut s, "cell.set", json!({ "cell": "G2", "input": "=D2+1" }));
    assert_eq!(number(&s.doc().unwrap().wb, "G2"), Some(10.0));
}

#[test]
fn what_reads_an_array_keeps_its_result_when_the_array_is_entered_or_moved() {
    let mut s = held(&[("E1", "SUM(D1:D3)", Some(100.0))]);
    run(&mut s, "cell.set", json!({ "cell": "D1", "input": "=SEQUENCE(3)" }));
    let wb = &s.doc().unwrap().wb;
    assert_eq!((number(wb, "D3"), number(wb, "E1")), (Some(3.0), Some(100.0)), "entered");
    run(&mut s, "row.insert", json!({ "rows": "1:1" }));
    let wb = &s.doc().unwrap().wb;
    assert_eq!((number(wb, "D4"), number(wb, "E2")), (Some(3.0), Some(100.0)), "moved");
    run(&mut s, "formula.calculateNow", json!({}));
    assert_eq!(number(&s.doc().unwrap().wb, "E2"), Some(6.0), "asked for");
}

#[test]
fn a_formula_whose_name_is_deleted_says_so() {
    let mut s = held(&[("D1", "rate*2", Some(7.0)), ("D2", "twice", Some(8.0)), ("D3", "other", Some(9.0))]);
    for (name, refers) in [("rate", "=$A$1"), ("twice", "=rate*2"), ("other", "=$A$1")] {
        run(&mut s, "name.define", json!({ "name": name, "refersTo": refers }));
    }
    let shows = |s: &Session| ["D1", "D2", "D3"].map(|cell| s.doc().unwrap().wb.sheet(0).unwrap().value(at(cell)));
    let before = [7.0, 8.0, 9.0].map(Value::Number);
    assert_eq!(shows(&s), before, "names defined");
    run(&mut s, "name.delete", json!({ "name": "rate" }));
    let gone = Value::Error(CellError::Name);
    assert_eq!(shows(&s), [gone.clone(), gone, Value::Number(9.0)], "the name, and one defined by it");
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "the others keep their results");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(shows(&s), before, "undone");
}

/// A formula has a value of its own that is called so.
#[test]
fn a_deleted_name_is_not_one_the_formula_gives() {
    let mut s = held(&[
        ("D1", "LET(rate,2,IFERROR(MYBONUS($A$1),0)*rate)", Some(250.0)),
        ("D2", "LET(rate,rate,rate)", Some(3.0)),
        ("D3", "LET(rate,INDIRECT(\"rate\"),rate*2)", Some(10.0)),
    ]);
    run(&mut s, "name.define", json!({ "name": "rate", "refersTo": "=$A$1" }));
    run(&mut s, "name.delete", json!({ "name": "rate" }));
    let shows = ["D1", "D2", "D3"].map(|cell| s.doc().unwrap().wb.sheet(0).unwrap().value(at(cell)));
    assert_eq!(shows, [Value::Number(250.0), Value::Error(CellError::Name), Value::Error(CellError::Ref)]);
}

/// A value of the formula's own that is no LAMBDA leaves INDIRECT the function it is, also when a name
/// of the workbook gives that value.
#[test]
fn a_name_in_a_text_is_read_beside_a_value_called_indirect() {
    let mut s = held(&[
        ("D1", "LET(indirect,Rate,INDIRECT(\"Fee\"))", Some(7.0)),
        ("D2", "LET(indirect,Twice(2),INDIRECT(\"Fee\"))", Some(8.0)),
        ("D3", "LET(indirect,Twice,INDIRECT(\"Fee\"))", Some(9.0)),
        ("D4", "LET(indirect,Factory(2),INDIRECT(\"Fee\"))", Some(10.0)),
    ]);
    for (name, refers) in [("Rate", "=$A$1"), ("Fee", "=$A$1"), ("Twice", "=LAMBDA(x,LEN(x)*2)"), ("Factory", "=LAMBDA(x,LAMBDA(y,LEN(y)*x))")] {
        run(&mut s, "name.define", json!({ "name": name, "refersTo": refers }));
    }
    run(&mut s, "name.delete", json!({ "name": "Fee" }));
    let shows = ["D1", "D2", "D3", "D4"].map(|cell| shows(&s, 0, cell));
    let gone = Value::Error(CellError::Ref);
    assert_eq!(shows, [gone.clone(), gone, Value::Number(9.0), Value::Number(10.0)]);
}

/// Two sheets with a name `Rate` each, and a `Double` on the first that reads the first's.
fn two_sheets(cells: &[(&str, &str, f64)]) -> Session {
    let mut wb = workbook(false);
    wb.sheets.push(Sheet::new("Other").into());
    wb.number_sheets();
    let name =
        |name: &str, scope, formula: &str| DefinedName { name: name.into(), scope, formula: formula.into(), comment: String::new(), hidden: false };
    wb.names =
        vec![name("Rate", Some(0), "Sheet1!$A$1"), name("Double", Some(0), "Rate*2"), name("Rate", Some(1), "Sheet1!$A$1"), name("Spare", None, "1")];
    for &(cell, text, result) in cells {
        wb.sheet_mut(1).unwrap().set_cell(at(cell), formula(text, Some(result)));
    }
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Pay".into()));
    s
}

fn shows(s: &Session, sheet: usize, cell: &str) -> Value {
    s.doc().unwrap().wb.sheet(sheet).unwrap().value(at(cell))
}

#[test]
fn a_name_of_one_sheet_is_not_the_one_of_another() {
    let mut s = two_sheets(&[("D1", "Sheet1!Double+Rate", 7.0), ("D2", "INDIRECT(\"Rate\")", 8.0), ("D3", "Sheet1!Double", 9.0)]);
    let before = [7.0, 8.0, 9.0].map(Value::Number);
    assert_eq!(["D1", "D2", "D3"].map(|cell| shows(&s, 1, cell)), before, "opened");
    run(&mut s, "name.delete", json!({ "name": "Rate", "scope": "Other" }));
    let left: Vec<Option<usize>> = s.doc().unwrap().wb.names.iter().filter(|name| name.name == "Rate").map(|name| name.scope).collect();
    assert_eq!(left, [Some(0)], "the first sheet's stays");
    // The formula reads the first sheet's before it reads the one that is gone.
    assert_eq!(shows(&s, 1, "D1"), Value::Error(CellError::Name));
    assert_eq!(shows(&s, 1, "D2"), Value::Error(CellError::Ref), "the name in a text");
    assert_eq!(shows(&s, 1, "D3"), Value::Number(9.0), "one that reads only the first sheet's");
}

#[test]
fn a_formula_keeps_its_result_when_the_name_it_says_was_never_there() {
    let mut s =
        held(&[("D1", "IFERROR(INDIRECT(\"Rate\"),A1)", Some(30.0)), ("D2", "LET(indirect,LAMBDA(x,LEN(x)),indirect(\"gone\"))", Some(40.0))]);
    run(&mut s, "sheet.insert", json!({ "name": "Other" }));
    run(&mut s, "name.define", json!({ "name": "Rate", "refersTo": "=Other!$A$1", "scope": "Other" }));
    run(&mut s, "name.define", json!({ "name": "gone", "refersTo": "=Sheet1!$A$1" }));
    // One that has nothing to do with them is made and deleted, and the one the text says is deleted.
    run(&mut s, "name.define", json!({ "name": "spare", "refersTo": "=Sheet1!$A$1" }));
    run(&mut s, "name.delete", json!({ "name": "spare" }));
    run(&mut s, "name.delete", json!({ "name": "gone" }));
    assert_eq!(["D1", "D2"].map(|cell| shows(&s, 0, cell)), [30.0, 40.0].map(Value::Number));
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

/// Another person's rows, columns and sheet names move what the formulas read; the formulas are the
/// ones that were calculated.
#[test]
fn results_stay_where_another_person_moves_what_the_formulas_read() {
    let mut wb = workbook(false);
    wb.sheets.push(Sheet::new("Rates").into());
    wb.number_sheets();
    for (cell, text, result) in [("D1", "SUM(A1:A9)", 50.0), ("D2", "Rates!$B$2+SUM(Rates!A1:A2)", 9.0), ("D3", "SUM(A:A)", 60.0)] {
        wb.sheet_mut(0).unwrap().set_cell(at(cell), formula(text, Some(result)));
    }
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Pay".into()));
    let mut other = Session::new();
    let snapshot = s.snapshot().unwrap();
    other.open_snapshot(&snapshot, s.blobs_since(&Version::empty()).unwrap()).unwrap();
    let held = [125.0, 7.0, 50.0, 9.0, 60.0].map(Some);
    let mut after = |command: &str, params: Json, cells: [&str; 5]| {
        run(&mut other, command, params.clone());
        send(&mut other, &mut s);
        let wb = &s.doc().unwrap().wb;
        assert_eq!(cells.map(|cell| number(wb, cell)), held, "{command} {params}");
        let formulas = cells.map(|cell| wb.sheet(0).unwrap().cell(at(cell)).unwrap().formula.as_ref().unwrap().text.clone());
        formulas.join(" ")
    };
    let now = after("row.insert", json!({ "rows": "Sheet1!1:2" }), ["B3", "B4", "D3", "D4", "D5"]);
    assert!(now.contains("MYBONUS(A3)") && now.contains("SUM(A3:A11)"), "{now}");
    let now = after("column.insert", json!({ "cols": "Sheet1!A:A" }), ["C3", "C4", "E3", "E4", "E5"]);
    assert!(now.contains("$B$3*2") && now.contains("SUM(B:B)"), "{now}");
    let now = after("row.insert", json!({ "rows": "Rates!1:1" }), ["C3", "C4", "E3", "E4", "E5"]);
    assert!(now.contains("Rates!$B$3+SUM(Rates!A2:A3)"), "{now}");
    let now = after("sheet.rename", json!({ "sheet": "Rates", "name": "Next Year" }), ["C3", "C4", "E3", "E4", "E5"]);
    assert!(now.contains("'Next Year'!$B$3"), "{now}");
    // The last row that one of them adds up.
    let now = after("row.delete", json!({ "rows": "Sheet1!11:11" }), ["C3", "C4", "E3", "E4", "E5"]);
    assert!(now.contains("SUM(B3:B10)"), "{now}");
}

/// A formula that lost its cell says `#REF!`; so may a text of one that did not.
#[test]
fn a_text_that_reads_like_a_lost_cell_is_none() {
    let mut s =
        held(&[("D1", "IF(MYBONUS($A$1)=\"#REF!\",0,1)", Some(50.0)), ("D2", "SUM(E1:E2)", Some(60.0)), ("D3", "IFERROR(E1,\"#REF!\")", Some(70.0))]);
    let shows = |s: &Session, cells: [&str; 3]| cells.map(|cell| number(&s.doc().unwrap().wb, cell));
    let stay = [50.0, 60.0, 70.0].map(Some);
    assert_eq!(shows(&s, ["D1", "D2", "D3"]), stay, "opened");
    run(&mut s, "row.insert", json!({ "rows": "1:1" }));
    assert_eq!(shows(&s, ["D2", "D3", "D4"]), stay, "a row inserted above");
    run(&mut s, "column.delete", json!({ "cols": "E:E" }));
    let value = |cell: &str| s.doc().unwrap().wb.sheet(0).unwrap().value(at(cell));
    assert_eq!(shows(&s, ["D2", "D3", "D4"])[0], Some(50.0), "it read another column");
    assert_eq!((value("D3"), value("D4")), (Value::Error(CellError::Ref), Value::Text("#REF!".into())), "their column is gone");
}

/// The entry of a `.ksheet` for these results.
fn entry(bytes: &[u8]) -> Option<Json> {
    let parts = kition_sheet_ksheet::read(bytes).unwrap();
    parts.extra.iter().find(|(name, _)| name == "results.json").map(|(_, entry)| serde_json::from_slice(entry).unwrap())
}

#[test]
fn a_ksheet_keeps_its_results() {
    let bytes = opened(&file(false)).ksheet_bytes().unwrap();
    assert_eq!(entry(&bytes).unwrap()["sheets"], json!({ "Sheet1": { "B1": 125.0, "B2": 7.0 } }));
    // Opened as a file, as a document and beside its KDM state; saved unchanged it is the same file.
    let read = kdm_model::ksheet::decode(&bytes).unwrap();
    assert_eq!((number(&read, "B1"), number(&read, "B2")), (HELD[0], HELD[1]), "read");
    let mut s = Session::new();
    s.open_ksheet(&bytes).unwrap();
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "opened");
    assert_eq!(s.ksheet_bytes().unwrap(), bytes, "saved unchanged");
    let snapshot = s.snapshot().unwrap();
    let mut beside = Session::new();
    beside.open_with_kdm_state("Pay.ksheet", &bytes, &snapshot, MemoryBlobs::default()).unwrap();
    assert_eq!(results(&beside, ["B1", "B2"]), HELD, "beside its KDM state");
    // Through an edit that moves them, and a save.
    run(&mut s, "row.insert", json!({ "rows": "1:1" }));
    let saved = s.ksheet_bytes().unwrap();
    let mut s = Session::new();
    s.open_ksheet(&saved).unwrap();
    assert_eq!(results(&s, ["B2", "B3"]), HELD, "a row inserted above, saved and opened");
    run(&mut s, "formula.calculateNow", json!({}));
    assert_eq!(results(&s, ["B2", "B3"]), [Some(0.0), Some(10.0)], "asked for");
    let mut again = Session::new();
    again.open_ksheet(&s.ksheet_bytes().unwrap()).unwrap();
    assert_eq!(results(&again, ["B2", "B3"]), [Some(0.0), Some(10.0)], "the new results saved");
}

#[test]
fn a_ksheet_holds_results_in_manual_calculation_alone() {
    assert_eq!(entry(&opened(&file(true)).ksheet_bytes().unwrap()), None, "a file that asks to be calculated");
    let mut s = opened(&file(false));
    run(&mut s, "formula.calculationOptions", json!({ "mode": "automatic" }));
    let bytes = s.ksheet_bytes().unwrap();
    assert_eq!(entry(&bytes), None, "calculated by itself");
    let mut s = Session::new();
    s.open_ksheet(&bytes).unwrap();
    assert_eq!(results(&s, ["B1", "B2"]), [Some(0.0), Some(10.0)]);
}

/// A formula pasted over itself is calculated, as one typed in is, and undoing the paste gives back its result.
#[test]
fn a_result_comes_back_when_a_formula_pasted_over_itself_is_undone() {
    let mut s = opened(&file(false));
    let calculated = [Some(0.0), Some(7.0)];
    run(&mut s, "edit.copy", json!({ "range": "B1" }));
    run(&mut s, "edit.paste", json!({ "at": "B1" }));
    assert_eq!(results(&s, ["B1", "B2"]), calculated);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(results(&s, ["B1", "B2"]), HELD, "undone");
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(results(&s, ["B1", "B2"]), calculated, "redone");
    run(&mut s, "edit.undo", json!({}));
    let saved = kition_sheet_xlsx::write_xlsx(&s.doc().unwrap().wb).unwrap();
    assert_eq!(number(&kition_sheet_xlsx::read_xlsx(&saved).unwrap().0, "B1"), HELD[0], "saved");
}

/// Undone to where they were, the entries show the results they had there, whatever was calculated since.
#[test]
fn each_undone_step_shows_the_results_from_before_it() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "cell.set", json!({ "cell": "A1", "input": "5" }));
    run(&mut s, "cell.set", json!({ "cell": "B1", "input": "=A1*2" }));
    run(&mut s, "formula.calculationOptions", json!({ "mode": "manual" }));
    run(&mut s, "cell.set", json!({ "cell": "A1", "input": "1" }));
    run(&mut s, "formula.calculateNow", json!({}));
    run(&mut s, "cell.set", json!({ "cell": "A1", "input": "5" }));
    assert_eq!(results(&s, ["A1", "B1"]), [Some(5.0), Some(2.0)]);
    run(&mut s, "edit.copy", json!({ "range": "B1" }));
    run(&mut s, "edit.paste", json!({ "at": "B1" }));
    assert_eq!(results(&s, ["A1", "B1"]), [Some(5.0), Some(10.0)]);
    for before in [[5.0, 2.0], [1.0, 2.0], [5.0, 10.0]] {
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(results(&s, ["A1", "B1"]), before.map(Some));
    }
}
