//! `edit.autoFill` enters nothing outside its target.

use kition_sheet_core::CellRef;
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

fn set(s: &mut Session, cells: &[(&str, &str)]) {
    for (cell, input) in cells {
        run(s, "cell.set", json!({"cell": cell, "input": input}));
    }
}

fn sheet(s: &Session) -> &kition_sheet_model::Sheet {
    s.doc().unwrap().wb.active().unwrap()
}

fn inputs<const N: usize>(s: &Session, cells: [&str; N]) -> [String; N] {
    cells.map(|cell| sheet(s).input_text(CellRef::parse(cell).unwrap()))
}

#[test]
fn autofill_writes_inside_its_target_alone() {
    // One of the two columns of the source.
    let mut s = session();
    set(&mut s, &[("A1", "1"), ("B1", "2"), ("B2", "beside"), ("B3", "beside")]);
    run(&mut s, "edit.autoFill", json!({"source": "A1:B1", "target": "A1:A3"}));
    assert_eq!(inputs(&s, ["A2", "A3", "B2", "B3"]), ["1", "1", "beside", "beside"]);
    // One of the two rows.
    run(&mut s, "edit.autoFill", json!({"source": "A1:A2", "target": "B2:D3"}));
    assert_eq!(inputs(&s, ["B1", "C1", "B2", "C2", "D2", "B3", "C3"]), ["2", "", "1", "1", "1", "beside", ""]);
    // Away from the source, the series counts from it.
    set(&mut s, &[("F1", "1"), ("F2", "2")]);
    run(&mut s, "edit.autoFill", json!({"source": "F1:F2", "target": "F5:F6"}));
    assert_eq!(inputs(&s, ["F3", "F4", "F5", "F6"]), ["", "", "5", "6"]);
}

/// Guards what a fill did before it kept to its target, and does still.
#[test]
fn autofill_writes_nothing_where_the_target_goes_past_no_edge_of_the_source() {
    // The target is part of the source.
    let mut s = session();
    set(&mut s, &[("A1", "1"), ("A2", "2"), ("A3", "3")]);
    run(&mut s, "edit.autoFill", json!({"source": "A1:A3", "target": "A1:A2"}));
    assert_eq!(inputs(&s, ["A1", "A2", "A3", "A4"]), ["1", "2", "3", ""]);
    // With cells on both sides it is filled below.
    set(&mut s, &[("C3", "7")]);
    run(&mut s, "edit.autoFill", json!({"source": "C3", "target": "C1:C5", "mode": "extend"}));
    assert_eq!(inputs(&s, ["C1", "C2", "C3", "C4", "C5"]), ["", "", "7", "8", "9"]);
    // Upwards, it counts back.
    run(&mut s, "edit.autoFill", json!({"source": "C3", "target": "C1:C3", "mode": "extend"}));
    assert_eq!(inputs(&s, ["C1", "C2", "C3"]), ["5", "6", "7"]);
}

/// A merged area that shows a cell beside the target would hide what is entered in the target.
#[test]
fn an_autofill_under_a_merged_area_that_starts_beside_its_target_is_refused() {
    let mut s = session();
    set(&mut s, &[("A1", "1"), ("B1", "7")]);
    run(&mut s, "cell.merge", json!({"range": "A2:B2"}));
    let before = s.doc().unwrap().wb.clone();
    let error = s.execute("edit.autoFill", json!({"source": "A1:B1", "target": "B1:B2"})).unwrap_err().to_string();
    assert_eq!(error, "The merged cells A2:B2 would hide the value at B2. Unmerge them first or choose another destination.");
    assert_eq!(*s.doc().unwrap().wb, *before);
    run(&mut s, "cell.unmerge", json!({"range": "A2:B2"}));
    run(&mut s, "edit.autoFill", json!({"source": "A1:B1", "target": "B1:B2"}));
    assert_eq!(inputs(&s, ["A2", "B2"]), ["", "7"]);
}

/// A sheet with `cells`, protected, those of `unlocked` unlocked.
fn protected(cells: &[(&str, &str)], unlocked: &[&str]) -> Session {
    let mut s = session();
    set(&mut s, cells);
    for range in unlocked {
        run(&mut s, "cell.lock", json!({"range": range, "locked": false}));
    }
    run(&mut s, "sheet.protect", json!({}));
    s
}

/// The fill is refused with a message that says `why`, and leaves the workbook as it is.
fn refused(s: &mut Session, params: Json, why: &str) {
    let before = s.doc().unwrap().wb.clone();
    let error = s.execute("edit.autoFill", params.clone()).unwrap_err().to_string();
    assert!(error.contains(why), "{params}: {error}");
    assert_eq!(*s.doc().unwrap().wb, *before, "{params} changed the workbook");
}

const LOCKED: &str = "on a protected sheet";

/// On a protected sheet the locked cells that the source's columns lead over count as those of the target do: one
/// that the fill would change refuses it. Where none is, the fill enters nothing beside its target there either.
#[test]
fn an_autofill_on_a_protected_sheet_changes_nothing_for_a_locked_cell_in_its_way() {
    let beside = json!({"source": "A1:B1", "target": "A1:A3", "mode": "copy"});
    let mut s = protected(&[("A1", "7"), ("B1", "1"), ("B2", "2")], &["A2:A3"]);
    refused(&mut s, beside.clone(), LOCKED);
    // B2 and B3 hold what they would be given.
    let mut s = protected(&[("A1", "7"), ("B1", "1"), ("B2", "1"), ("B3", "1")], &["B1", "A2:A3"]);
    run(&mut s, "edit.autoFill", beside);
    assert_eq!(inputs(&s, ["A2", "A3", "B2", "B3"]), ["7", "7", "1", "1"]);
    for cell in ["B2", "B3"] {
        assert!(s.execute("cell.set", json!({"cell": cell, "input": "changed"})).is_err(), "{cell} is locked");
    }
    let mut s = protected(&[("A1", "1"), ("B1", "7")], &["A2:B2"]);
    run(&mut s, "edit.autoFill", json!({"source": "A1:B1", "target": "B1:B2"}));
    assert_eq!(inputs(&s, ["A2", "B2"]), ["", "7"]);
    // A2 is locked and shows for the merged area over B2, which is not.
    let mut s = protected(&[("A1", "1"), ("B1", "7")], &["B2"]);
    run(&mut s, "sheet.unprotect", json!({}));
    run(&mut s, "cell.merge", json!({"range": "A2:B2"}));
    run(&mut s, "sheet.protect", json!({}));
    refused(&mut s, json!({"source": "A1:B1", "target": "B1:B2"}), LOCKED);
    // In the target, one whose contents would change refuses the fill whole, and one that holds what it is given
    // keeps its lock.
    let mut s = protected(&[("A1", "7"), ("A2", "7"), ("A306", "held")], &["A1", "A3:A4"]);
    refused(&mut s, json!({"source": "A1", "target": "A1:A5", "mode": "copy"}), LOCKED);
    run(&mut s, "edit.autoFill", json!({"source": "A1", "target": "A1:A4", "mode": "copy"}));
    assert_eq!(inputs(&s, ["A2", "A3", "A4", "A5"]), ["7", "7", "7", ""]);
    assert!(s.execute("cell.set", json!({"cell": "A2", "input": "changed"})).is_err(), "A2 is locked");
    // A target with more cells than a fill takes is refused, however few it would write.
    refused(&mut s, json!({"source": "A1:A305", "target": "A1:XFD306", "mode": "formats"}), "range too large");
}

/// A hidden formula is not filled without the format that hides it.
#[test]
fn a_hidden_formula_is_filled_with_its_format_or_not_at_all() {
    let mut s = session();
    set(&mut s, &[("B1", "=123+456")]);
    run(&mut s, "format.set", json!({"range": "B1", "style": {"protection": {"locked": true, "hidden": true}}}));
    run(&mut s, "cell.lock", json!({"range": "B2:C2", "locked": false}));
    run(&mut s, "sheet.protect", json!({}));
    let why = "The formula in B1 is hidden, so it can't be filled without its format.";
    refused(&mut s, json!({"source": "B1", "target": "B1:B2", "mode": "values"}), why);
    refused(&mut s, json!({"source": "A1:B1", "target": "B1:B2", "mode": "values"}), why);
    run(&mut s, "edit.autoFill", json!({"source": "B1", "target": "B1:B2", "mode": "copy"}));
    let wb = &s.doc().unwrap().wb;
    assert!(wb.styles.get(sheet(&s).style_id(CellRef::parse("B2").unwrap())).protection.hidden);
    // Where nothing is protected there is nothing to hide.
    run(&mut s, "sheet.unprotect", json!({}));
    run(&mut s, "edit.autoFill", json!({"source": "B1", "target": "B1:C1", "mode": "values"}));
    assert_eq!(inputs(&s, ["B2", "C1"]), ["=123+456", "=123+456"]);
    // Nor is it with another locked cell in the way.
    let mut s = protected(&[("A1", "1"), ("B1", "=123+456")], &["B2"]);
    run(&mut s, "sheet.unprotect", json!({}));
    run(&mut s, "format.set", json!({"range": "B1", "style": {"protection": {"locked": true, "hidden": true}}}));
    run(&mut s, "sheet.protect", json!({}));
    refused(&mut s, json!({"source": "A1:B1", "target": "B1:B2", "mode": "values"}), LOCKED);
}
