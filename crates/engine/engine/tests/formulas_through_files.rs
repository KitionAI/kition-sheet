//! Every formula of the tables of the calculation crate, saved in a file and opened again: it is the same
//! formula, the file holds its value, and working the opened workbook out gives that value once more.

use std::path::Path;

use kition_sheet_calc::{Calc, argument_error};
use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::io::{open_bytes, save_bytes};
use kition_sheet_engine::{DocState, Session};
use kition_sheet_formula::{Expr, SheetSel, UnOp, parse, print};
use kition_sheet_model::{Cell, DefinedName, Formula, Sheet, Workbook};

/// The formulas stand in this column, with room below each for its array.
const COLUMN: u32 = 60;
const FIRST: u32 = 200;
const APART: u32 = 12;

/// The cells of the tables' fixture.
fn fixture(tables: &Path) -> Workbook {
    let mut wb = Workbook::new();
    wb.sheets[0] = Sheet::new("Sheet1").into();
    wb.sheets.push(Sheet::new("Sheet2").into());
    for line in std::fs::read_to_string(tables.join("fixture.tsv")).unwrap().lines() {
        let parts: Vec<&str> = line.trim_start_matches('@').splitn(3, '\t').collect();
        let [target, kind, value] = parts[..] else { panic!("{line}") };
        if kind == "name" {
            let formula = value.trim_start_matches('=').to_string();
            wb.names.push(DefinedName { name: target.into(), scope: None, formula, comment: String::new(), hidden: false });
            continue;
        }
        let (sheet, at) = target.split_once('!').unwrap();
        let cell = match kind {
            "n" => Cell::value(Value::Number(value.parse().unwrap())),
            "b" => Cell::value(Value::Bool(value.eq_ignore_ascii_case("TRUE"))),
            "s" => Cell::value(Value::from(value)),
            _ => Cell::formula(Formula::new(value)),
        };
        let index = wb.sheet_index(sheet).unwrap();
        wb.sheet_mut(index).unwrap().cells.set(CellRef::parse(at).unwrap(), cell);
    }
    wb
}

/// The formulas of the tables that a cell takes, but those whose value is of the moment or the place.
fn formulas(tables: &Path) -> Vec<String> {
    let mut all = Vec::new();
    for folder in ["functions", "language"] {
        let mut files: Vec<_> = std::fs::read_dir(tables.join(folder)).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        for file in files {
            let text = std::fs::read_to_string(file).unwrap();
            let cases = text.lines().filter_map(|line| line.strip_prefix('=')?.split('\t').next());
            all.extend(
                cases
                    .filter(|f| {
                        let changes = ["RAND", "NOW(", "TODAY(", "CELL(", "INFO("].iter().any(|name| f.contains(name));
                        // A sheet's name is written as the sheet has it.
                        !changes && !f.contains("sheet1!") && parse(f).is_ok_and(|expr| argument_error(&expr).is_none())
                    })
                    .map(String::from),
            );
        }
    }
    all
}

fn place(i: usize) -> CellRef {
    CellRef::new(FIRST + i as u32 * APART, COLUMN)
}

/// What a cell shows; numbers at the 15 digits files keep.
fn shown(value: &Value) -> String {
    match value {
        Value::Number(n) if *n == 0.0 => "0".into(),
        Value::Number(n) => format!("{n:.13e}"),
        Value::Empty => String::new(),
        other => format!("{other:?}"),
    }
}

/// The formula in the cell of each case, and what the cell and those its array may lie on show.
fn read(wb: &Workbook, count: usize) -> Vec<(String, Vec<String>)> {
    let sheet = wb.sheet(0).unwrap();
    let cells = |i: usize| (0..3).flat_map(move |r| (0..3).map(move |c| CellRef::new(place(i).row + r, COLUMN + c)));
    let formula = |i: usize| sheet.cell(place(i)).and_then(|cell| cell.formula.as_ref()).map_or(String::new(), |f| f.text.to_string());
    (0..count).map(|i| (formula(i), cells(i).map(|at| shown(&sheet.value(at))).collect())).collect()
}

/// A formula as files have it: `@` before one cell changes nothing, and they leave it out.
fn in_a_file(formula: &str) -> String {
    let Ok(e) = parse(formula) else { return formula.into() };
    print(&e.map(&mut |x| match x {
        Expr::Unary(UnOp::At, x) if matches!(&*x, Expr::Ref(r) if r.range().is_single() && !matches!(r.sheet, SheetSel::Span(..))) => *x,
        x => x,
    }))
}

fn compare(what: &str, formulas: &[String], before: &[(String, Vec<String>)], after: &[(String, Vec<String>)]) {
    let mut wrong = Vec::new();
    for ((typed, before), after) in formulas.iter().zip(before).zip(after) {
        if before != after {
            wrong.push(format!("={typed}\n    was {before:?}\n    is  {after:?}"));
        }
    }
    assert!(wrong.is_empty(), "{what}: {} of {} formulas differ:\n{}", wrong.len(), formulas.len(), wrong[..wrong.len().min(40)].join("\n"));
}

#[test]
fn a_formula_saved_and_opened_is_the_same_and_has_the_same_value() {
    let tables = Path::new(env!("CARGO_MANIFEST_DIR")).join("../calc/tests/data");
    let formulas = formulas(&tables);
    assert!(formulas.len() > 15_000, "{}", formulas.len());
    let mut wb = fixture(&tables);
    for (i, formula) in formulas.iter().enumerate() {
        wb.sheet_mut(0).unwrap().cells.set(place(i), Cell::formula(Formula::new(formula)));
    }
    Calc::new().recalc_all(&mut wb);
    let before = read(&wb, formulas.len());
    let filed: Vec<_> = before.iter().map(|(formula, values)| (in_a_file(formula), values.clone())).collect();

    // The file holds the first value of an array, the rest of which the calculation lays out, and has no
    // word for the two errors that newer programs alone show.
    let held = |cells: &[(String, Vec<String>)]| -> Vec<(String, Vec<String>)> {
        let word = |value: &String| value.replace("(Calc)", "(Value)").replace("(Spill)", "(Value)");
        cells.iter().map(|(formula, values)| (formula.clone(), vec![word(&values[0])])).collect()
    };
    let (mut opened, _) = open_bytes("formulas.xlsx", &save_bytes(&wb, "formulas.xlsx").unwrap()).unwrap();
    compare(".xlsx opened", &formulas, &held(&filed), &held(&read(&opened, formulas.len())));
    Calc::new().recalc_all(&mut opened);
    compare(".xlsx opened and worked out", &formulas, &filed, &read(&opened, formulas.len()));

    // A `.ksheet` holds the formulas, and is worked out as it is opened.
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Formulas".into()));
    let bytes = s.ksheet_bytes().unwrap();
    let mut s = Session::new();
    s.open_ksheet(&bytes).unwrap();
    compare(".ksheet opened", &formulas, &before, &read(&s.doc().unwrap().wb, formulas.len()));
}
