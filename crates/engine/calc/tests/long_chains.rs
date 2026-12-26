//! Formulas that read each other through many thousand cells, in any order, get their values: the
//! length of a chain costs time, not stack, and only a chain that comes back to itself is circular.

use std::collections::BTreeSet;

use kition_sheet_calc::Calc;
use kition_sheet_core::{CellRef, Value};
use kition_sheet_model::{Cell, Formula, Sheet, Workbook};

/// More cells than any fixed limit of nested evaluations could cover.
const LONG: u32 = 30_000;

fn at(row: u32, col: u32) -> CellRef {
    CellRef::new(row, col)
}

fn formula(wb: &mut Workbook, sheet: usize, cell: CellRef, text: &str) {
    wb.sheet_mut(sheet).unwrap().cells.set(cell, Cell::formula(Formula::new(text)));
}

fn number(wb: &mut Workbook, sheet: usize, cell: CellRef, value: f64) {
    wb.sheet_mut(sheet).unwrap().cells.set(cell, Cell::value(Value::Number(value)));
}

fn value(wb: &Workbook, sheet: usize, cell: CellRef) -> Value {
    wb.sheet(sheet).unwrap().value(cell)
}

/// Runs `work` on a thread with the stack a WebAssembly module has (1 MB).
fn on_a_small_stack(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(1 << 20).spawn(work).unwrap().join().unwrap();
}

/// A first sheet that reads the end of a running balance on the second one.
#[test]
fn a_summary_before_a_long_running_balance() {
    on_a_small_stack(|| {
        let mut wb = Workbook::new();
        wb.sheets.push(std::sync::Arc::new(Sheet::new("Ledger")));
        formula(&mut wb, 0, at(0, 0), &format!("=Ledger!D{LONG}"));
        formula(&mut wb, 1, at(0, 3), "=B1");
        for row in 0..LONG {
            number(&mut wb, 1, at(row, 1), 1.0);
            if row > 0 {
                formula(&mut wb, 1, at(row, 3), &format!("=D{}+B{}", row, row + 1));
            }
        }
        let mut calc = Calc::new();
        calc.recalc_all(&mut wb);
        assert_eq!(value(&wb, 0, at(0, 0)), Value::Number(f64::from(LONG)));
        assert_eq!(value(&wb, 1, at(LONG / 2, 3)), Value::Number(f64::from(LONG / 2 + 1)));
        assert!(wb.sheets.iter().all(|sheet| sheet.circular.is_empty()));
        // An edit that reaches the whole chain.
        number(&mut wb, 1, at(0, 1), 11.0);
        calc.cells_changed(&mut wb, &[(1, at(0, 1))]);
        assert_eq!(value(&wb, 0, at(0, 0)), Value::Number(f64::from(LONG + 10)));
        assert!(wb.sheets.iter().all(|sheet| sheet.circular.is_empty()));
    });
}

/// Each cell reads the one below it: the first cell met needs all the others.
#[test]
fn a_column_that_reads_upwards() {
    on_a_small_stack(|| {
        let mut wb = Workbook::new();
        for row in 0..LONG {
            formula(&mut wb, 0, at(row, 0), &format!("=IF(TRUE,SUM(A{}:B{}),0)+1", row + 2, row + 2));
        }
        let mut calc = Calc::new();
        calc.recalc_all(&mut wb);
        for row in [0, 1, LONG / 2, LONG - 1] {
            assert_eq!(value(&wb, 0, at(row, 0)), Value::Number(f64::from(LONG - row)), "row {row}");
        }
        assert!(wb.sheets[0].circular.is_empty());
    });
}

/// A first sheet that adds up the last column of a long table, whose every row is a chain of its own.
#[test]
fn a_total_of_many_chains() {
    on_a_small_stack(|| {
        let (rows, cols) = (2_000u32, 70u32);
        let mut wb = Workbook::new();
        wb.sheets.push(std::sync::Arc::new(Sheet::new("Months")));
        formula(&mut wb, 0, at(0, 0), &format!("=SUM(Months!{0}1:{0}{rows})", kition_sheet_core::col_to_letters(cols)));
        for row in 0..rows {
            number(&mut wb, 1, at(row, 0), 1.0);
            for col in 1..=cols {
                formula(&mut wb, 1, at(row, col), &format!("=SUM({0}{1}:{0}{1})+1", kition_sheet_core::col_to_letters(col - 1), row + 1));
            }
        }
        let mut calc = Calc::new();
        calc.recalc_all(&mut wb);
        assert_eq!(value(&wb, 0, at(0, 0)), Value::Number(f64::from(rows * (cols + 1))));
        assert!(wb.sheets.iter().all(|sheet| sheet.circular.is_empty()));
    });
}

/// Every cell reads two cells after it: the same values as worked out from the last to the first.
#[test]
fn a_tangle_of_references_gives_what_working_backwards_gives() {
    on_a_small_stack(|| {
        let rows = 20_000u32;
        let mut wb = Workbook::new();
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = |below: u32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % u64::from(below)) as u32
        };
        let mut expected = vec![0u64; rows as usize];
        for row in (0..rows).rev() {
            let left = rows - 1 - row;
            if left < 2 {
                number(&mut wb, 0, at(row, 0), f64::from(row % 5));
                expected[row as usize] = u64::from(row % 5);
                continue;
            }
            // One near, so the chain is long, and one anywhere after.
            let (near, far) = (row + 1 + next(2), row + 1 + next(left));
            formula(&mut wb, 0, at(row, 0), &format!("=MOD(A{}+2*A{}+1,1009)", near + 1, far + 1));
            expected[row as usize] = (expected[near as usize] + 2 * expected[far as usize] + 1) % 1009;
        }
        let mut calc = Calc::new();
        calc.recalc_all(&mut wb);
        assert!(wb.sheets[0].circular.is_empty());
        for row in 0..rows {
            assert_eq!(value(&wb, 0, at(row, 0)), Value::Number(expected[row as usize] as f64), "row {row}");
        }
    });
}

/// A chain that does come back to itself is circular in every cell of it, and in no other.
#[test]
fn a_long_circle_is_circular_and_its_neighbours_are_not() {
    on_a_small_stack(|| {
        let around = 5_000u32;
        let mut wb = Workbook::new();
        for row in 0..around {
            formula(&mut wb, 0, at(row, 0), &format!("=A{}+1", (row + 1) % around + 1));
        }
        for row in 0..around {
            formula(&mut wb, 0, at(row, 2), &format!("=C{}+1", row + 2));
        }
        let mut calc = Calc::new();
        calc.recalc_all(&mut wb);
        let circular: BTreeSet<CellRef> = wb.sheets[0].circular.iter().copied().collect();
        assert_eq!(circular, (0..around).map(|row| at(row, 0)).collect());
        assert_eq!(value(&wb, 0, at(0, 0)), Value::Number(0.0));
        assert_eq!(value(&wb, 0, at(0, 2)), Value::Number(f64::from(around)));
    });
}

/// With iterative calculation a long circle goes round as often as the workbook allows.
#[test]
fn a_long_circle_iterates() {
    on_a_small_stack(|| {
        let around = 1_000u32;
        let mut wb = Workbook::new();
        wb.calc.iterative = true;
        wb.calc.max_iterations = 3;
        wb.calc.max_change = 0.0;
        for row in 0..around {
            formula(&mut wb, 0, at(row, 0), &format!("=A{}+1", (row + 1) % around + 1));
        }
        let mut calc = Calc::new();
        calc.recalc_all(&mut wb);
        assert_eq!(value(&wb, 0, at(0, 0)), Value::Number(f64::from(3 * around)));
        assert!(wb.sheets[0].circular.is_empty());
    });
}

/// `=B1+B1+…` nests no deeper for having more terms.
#[test]
fn a_formula_of_many_terms_is_worked_out() {
    on_a_small_stack(|| {
        let mut wb = Workbook::new();
        number(&mut wb, 0, at(0, 1), 2.0);
        let terms = 2_000;
        formula(&mut wb, 0, at(0, 0), &format!("={}", vec!["B1"; terms].join("+")));
        formula(&mut wb, 0, at(1, 0), &format!("=LEN({})", vec!["B1"; terms].join("&")));
        formula(&mut wb, 0, at(2, 0), &format!("=1{}", "-B1*1".repeat(terms)));
        let mut calc = Calc::new();
        calc.recalc_all(&mut wb);
        assert_eq!(value(&wb, 0, at(0, 0)), Value::Number(2.0 * terms as f64));
        assert_eq!(value(&wb, 0, at(1, 0)), Value::Number(terms as f64));
        assert_eq!(value(&wb, 0, at(2, 0)), Value::Number(1.0 - 2.0 * terms as f64));
    });
}

/// A formula that reads a cell at the head of a chain and has something else to read should that cell
/// not do: the chain has a value, so the other cells are not read, and a cell among them that reads
/// the formula back is in no circle. `caught` is the formula in A1, the chain is A2 and below.
fn another_way_out(caught: &str, expected: f64) {
    let caught = caught.to_string();
    on_a_small_stack(move || {
        for length in [10u32, 79, 500, 5_000] {
            let mut wb = Workbook::new();
            formula(&mut wb, 0, at(0, 0), &caught);
            for row in 1..length {
                formula(&mut wb, 0, at(row, 0), &format!("=A{}", row + 2));
            }
            number(&mut wb, 0, at(length, 0), 7.0);
            formula(&mut wb, 0, at(0, 1), "=A1");
            formula(&mut wb, 0, at(4, 3), "=A1*2");
            let mut calc = Calc::new();
            calc.recalc_all(&mut wb);
            let told = format!("{caught} over {length} cells");
            assert_eq!(value(&wb, 0, at(0, 0)), Value::Number(expected), "{told}");
            assert_eq!(value(&wb, 0, at(0, 1)), Value::Number(expected), "{told}");
            assert_eq!(value(&wb, 0, at(4, 3)), Value::Number(2.0 * expected), "{told}");
            assert!(calc.circular.is_empty() && wb.sheets[0].circular.is_empty(), "{told}");
        }
    });
}

#[test]
fn a_cell_waited_for_is_no_error_to_catch() {
    another_way_out("=IFERROR(A2,B1:B2+0)", 7.0);
    another_way_out("=IFERROR(A2,SUM(D1:D100))", 7.0);
    another_way_out("=IF(ISERROR(A2),SUM(D1:D100),A2)", 7.0);
    another_way_out("=IF(ISNUMBER(A2),A2,SUM(D1:D100))", 7.0);
    another_way_out("=IFNA(IFERROR(A2,NA()),SUM(D1:D100))", 7.0);
}

/// Functions that leave errors out of what they add up or count.
#[test]
fn a_cell_waited_for_is_not_left_out_of_a_range() {
    another_way_out("=IF(COUNT(A2:A3)=2,A2,SUM(D1:D100))", 7.0);
    another_way_out("=IF(AGGREGATE(9,6,A2:A3)=14,A2,SUM(D1:D100))", 7.0);
    another_way_out("=IF(COUNTIF(A2:A3,7)=2,A2,SUM(D1:D100))", 7.0);
    another_way_out("=IF(SUMPRODUCT(--ISNUMBER(A2:A3))=2,A2,SUM(D1:D100))", 7.0);
    another_way_out("=IF(REDUCE(0,A2:A3,LAMBDA(sum,cell,IFERROR(sum+cell,0)))=14,A2,SUM(D1:D100))", 7.0);
}
