//! Remove Duplicates moves the rows it keeps up: their formulas move with them.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn formula(s: &Session, a: &str) -> String {
    let sh = s.doc().unwrap().wb.active().unwrap();
    sh.cell(CellRef::parse(a).unwrap()).and_then(|c| c.formula.as_ref()).map(|f| f.text.clone()).unwrap_or_default()
}

fn value(s: &Session, a: &str) -> Value {
    s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(a).unwrap())
}

/// Keys in A (rows 3 and 5 repeat row 2's), numbers in B and H; C, D and E compute from their own
/// row, D naming sheets and E reading H, which is outside the range.
fn workbook() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.insert", json!({"name": "Other"}));
    run(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));
    for (i, key) in ["a", "A", "b", "a", "c", "d"].iter().enumerate() {
        let (r, n) = (i + 2, i + 1);
        run(
            &mut s,
            "range.setValues",
            json!({"range": format!("A{r}"), "values": [[
                key, n, format!("=B{r}*10"), format!("=Sheet1!B{r}+Other!A{r}"), format!("=B{r}*H{r}+$B$6")
            ]]}),
        );
        run(&mut s, "cell.set", json!({"cell": format!("H{r}"), "input": n.to_string()}));
        run(&mut s, "cell.set", json!({"sheet": "Other", "cell": format!("A{r}"), "input": (r * 100).to_string()}));
    }
    run(&mut s, "cell.set", json!({"cell": "J1", "input": "=B4"}));
    s
}

/// As Excel: a relative reference without a sheet name moves up with its formula (also one that
/// reads outside the range); `$` parts, references that name a sheet (this one too) and formulas
/// outside the range stay as written.
#[test]
fn the_formulas_of_rows_that_move_up_move_with_them() {
    let mut s = workbook();
    let answer = run(&mut s, "data.removeDuplicates", json!({"range": "A1:E7", "columns": ["A"], "header": true}));
    assert_eq!(answer, json!({"removed": 2, "remaining": 4}));
    let of = |cells: [&str; 4], s: &Session| cells.map(|a| formula(s, a));
    assert_eq!(of(["C2", "C3", "C4", "C5"], &s), ["B2*10", "B3*10", "B4*10", "B5*10"]);
    assert_eq!(of(["D2", "D3", "D4", "D5"], &s), ["Sheet1!B2+Other!A2", "Sheet1!B4+Other!A4", "Sheet1!B6+Other!A6", "Sheet1!B7+Other!A7"]);
    assert_eq!(of(["E2", "E3", "E4", "E5"], &s), ["B2*H2+$B$6", "B3*H3+$B$6", "B4*H4+$B$6", "B5*H5+$B$6"]);
    assert_eq!(["C2", "C3", "C4", "C5"].map(|a| value(&s, a)), [10.0, 30.0, 50.0, 60.0].map(Value::Number));
    assert_eq!(formula(&s, "J1"), "B4");

    run(&mut s, "edit.undo", json!({}));
    assert_eq!(of(["C3", "C4", "C5", "C7"], &s), ["B3*10", "B4*10", "B5*10", "B7*10"]);
}

/// Keys in A, row 3 repeats row 2's: the rows below move up by one.
fn keys() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let values = json!([["k", "n"], ["a", 1], ["a", 2], ["b", 3], ["c", 4]]);
    run(&mut s, "range.setValues", json!({"range": "A1", "values": values}));
    s
}

fn array(s: &mut Session, cell: &str) -> Json {
    run(s, "cell.get", json!({"cell": cell}))["array"].clone()
}

/// An array formula of one cell moves with its row, its range too: a file that keeps the old range
/// is one Excel cannot open.
#[test]
fn a_one_cell_array_formula_moves_with_its_range() {
    let mut s = keys();
    run(&mut s, "range.setValues", json!({"range": "C4", "values": [[{"formula": "=SUM(B4:B4*2)", "array": "C4"}]]}));
    run(&mut s, "data.removeDuplicates", json!({"range": "A1:C5", "columns": ["A"], "header": true}));
    assert_eq!((formula(&s, "C3").as_str(), array(&mut s, "C3")), ("SUM(B3:B3*2)", json!("C3")));
    assert_eq!(value(&s, "C3"), Value::Number(6.0));
}

/// As Excel, an array formula over several cells that reaches into the data rows refuses the
/// command; one in the header row alone, or beside the range, does not.
#[test]
fn an_array_formula_over_several_cells_refuses_remove_duplicates() {
    let dedupe = json!({"range": "A1:C5", "columns": ["A"], "header": true});
    for over in ["C4:C5", "C2:C3", "C1:C2"] {
        let mut s = keys();
        let at = &over[..2];
        run(&mut s, "range.setValues", json!({"range": at, "values": [[{"formula": "=B1:B2*2", "array": over}]]}));
        let err = s.execute("data.removeDuplicates", dedupe.clone()).unwrap_err().to_string();
        assert_eq!(err, "You can't change part of an array.", "{over}");
        assert_eq!((value(&s, "A3"), array(&mut s, at)), (Value::Text("a".into()), json!(over)));
    }
    for (at, over) in [("C1", "C1:D1"), ("D4", "D4:D5")] {
        let mut s = keys();
        run(&mut s, "range.setValues", json!({"range": at, "values": [[{"formula": "=B1:B2*2", "array": over}]]}));
        assert_eq!(run(&mut s, "data.removeDuplicates", dedupe.clone()), json!({"removed": 1, "remaining": 3}), "{over}");
    }
}
