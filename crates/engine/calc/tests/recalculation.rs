//! After an edit the cells hold what a full calculation gives, where that is easy to get wrong: circular
//! references, whole columns, and arrays that grow, meet and make way.

use kition_sheet_calc::Calc;
use kition_sheet_core::{CellError, CellRef, MAX_ROWS, Value};
use kition_sheet_model::{Cell, Formula, Workbook};

struct Book {
    wb: Workbook,
    calc: Calc,
}

impl Book {
    /// A workbook with these cells, typed in this order.
    fn of(cells: &[(&str, &str)]) -> Self {
        let mut book = Book { wb: Workbook::new(), calc: Calc::new() };
        for (at, input) in cells {
            book.set(at, input);
        }
        book
    }
    /// Types into a cell; nothing clears it. The cells must be as a full calculation leaves them.
    fn set(&mut self, at: &str, input: &str) {
        let cell = CellRef::parse(at).unwrap();
        let sheet = self.wb.sheet_mut(0).unwrap();
        if input.is_empty() {
            sheet.cells.remove(cell);
        } else if let Some(text) = input.strip_prefix('=') {
            sheet.cells.set(cell, Cell::formula(Formula::new(text)));
        } else {
            sheet.cells.set(cell, Cell::value(input.parse().map_or_else(|_| Value::from(input), Value::Number)));
        }
        self.calc.cells_changed(&mut self.wb, &[(0, cell)]);
        let mut full = self.wb.clone();
        Calc::new().recalc_all(&mut full);
        assert_eq!(everything(&self.wb), everything(&full), "after {at} {input}");
    }
    fn value(&self, at: &str) -> Value {
        self.wb.sheet(0).unwrap().value(CellRef::parse(at).unwrap())
    }
    fn number(&self, at: &str) -> f64 {
        match self.value(at) {
            Value::Number(n) => n,
            other => panic!("{at} holds {other:?}"),
        }
    }
    fn circular(&self) -> String {
        let mut cells: Vec<String> = self.wb.sheet(0).unwrap().circular.iter().map(ToString::to_string).collect();
        cells.sort();
        cells.join(" ")
    }
}

fn everything(wb: &Workbook) -> String {
    let sheet = wb.sheet(0).unwrap();
    let cells: Vec<_> = sheet.cells.iter().map(|(at, cell)| format!("{at} {:?}", cell.value)).collect();
    let mut circular: Vec<_> = sheet.circular.iter().map(ToString::to_string).collect();
    circular.sort();
    let mut spilled: Vec<_> = sheet.spill.iter().map(|(at, v)| format!("{at} {v:?}")).collect();
    spilled.sort();
    format!("{cells:#?} {spilled:#?} in circles: {circular:?}")
}

const SPILL: Value = Value::Error(CellError::Spill);

/// A whole column goes to the end of an array in it, also when that is nearer than it was.
#[test]
fn whole_columns_follow_an_array_that_gets_shorter() {
    for reader in [
        "=A:A*2",
        "=SORT(A:A,,-1)",
        "=AVERAGE(IF(A:A=\"\",0,A:A))",
        "=SUM(ROW(A:B))",
        "=ROWS(A:A&\"\")",
        "=ROWS(INDIRECT(\"A:A\")&\"\")",
        "=SUM(A1:A20000+1)",
    ] {
        let mut book = Book::of(&[("D1", "5"), ("A1", "=SEQUENCE(D1)"), ("G1", reader), ("H1", "=COUNT(G1:G20)")]);
        for size in ["2", "4", "1", "3", "x", "2"] {
            book.set("D1", size);
        }
    }
}

/// The formulas that lead back to one another are circular and show 0; those that only read them are
/// worked out with that 0, whichever was typed first.
#[test]
fn a_formula_that_reads_a_circle_is_not_in_it() {
    let cells = [("A1", "=B1+1"), ("B1", "=C1+1"), ("C1", "=A1+1"), ("D1", "=A1+5"), ("E1", "=D1*2"), ("F1", "=F1")];
    for from in 0..cells.len() {
        let mut order = cells.to_vec();
        order.rotate_left(from);
        let mut book = Book::of(&order);
        assert_eq!(book.circular(), "A1 B1 C1 F1", "typed from {from}");
        assert_eq!((book.number("A1"), book.number("D1"), book.number("E1")), (0.0, 5.0, 10.0));
        // A circle taken apart gives values again.
        book.set("C1", "1");
        assert_eq!(book.circular(), "F1");
        assert_eq!((book.number("A1"), book.number("D1"), book.number("E1")), (3.0, 8.0, 16.0));
    }
}

/// No error of its own reaches a cell or an array from a circle.
#[test]
fn a_circle_read_by_a_range_and_an_array_is_zero_there() {
    let book = Book::of(&[("A1", "=A2"), ("A2", "=A1"), ("A3", "4"), ("C1", "=SUM(A1:A3)"), ("E1", "=A1:A3*2")]);
    assert_eq!(book.number("C1"), 4.0);
    assert_eq!((book.number("E1"), book.number("E2"), book.number("E3")), (0.0, 0.0, 8.0));
    assert_eq!(book.circular(), "A1 A2");
}

/// An array formula entered in a range fills it with what whole columns and rows hold there, the blank cells below
/// the last value too.
#[test]
fn an_array_formula_in_a_range_reads_whole_columns_as_far_as_it_goes() {
    let filled = |formula: &str, range: &str| {
        let (mut wb, range) = (Workbook::new(), kition_sheet_core::RangeRef::parse(range).unwrap());
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.cells.set(CellRef::new(0, 0), Cell::value(Value::Number(5.0)));
        sheet.cells.set(range.start, Cell::formula(Formula { array: Some(range), ..Formula::new(formula) }));
        Calc::new().recalc_all(&mut wb);
        let shown = |at: CellRef| match wb.sheet(0).unwrap().value(at) {
            Value::Number(n) => n.to_string(),
            Value::Error(e) => e.code().to_string(),
            Value::Text(t) => t.to_string(),
            other => format!("{other:?}"),
        };
        range.iter().map(shown).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(filled("A:A+1", "C1:C4"), "6 1 1 1");
    assert_eq!(filled("ROW(A:A)", "C1:C4"), "1 2 3 4");
    assert_eq!(filled("IF(A:A=\"\",\"-\",A:A)", "C1:D3"), "5 5 - - - -");
    assert_eq!(filled("TRANSPOSE(A:A)", "C1:F1"), "5 0 0 0");
    assert_eq!(filled("1:1*2", "A3:D3"), "10 0 0 0");
    assert_eq!(filled("FILTER(A:A,A:A<>\"\")", "C1:C2"), "5 5");
}

/// Only the edges of what is in a whole sheet are looked for.
#[test]
fn the_blank_rows_and_columns_around_a_whole_sheet_are_left_out() {
    let formulas = [
        ("A1", "=ROWS(TRIMRANGE(B2:XFD1048576))", 1_048_574.0),
        ("A2", "=COLUMNS(TRIMRANGE(B2:XFD1048576))", 16_381.0),
        ("A3", "=MIN(ROW(TRIMRANGE(B2:XFD1048576)))", 3.0),
        ("A4", "=MIN(COLUMN(TRIMRANGE(B2:XFD1048576)))", 4.0),
        ("A5", "=ROWS(TRIMRANGE(B2:XFD1048576,2))", 1_048_575.0),
        ("A6", "=COLUMNS(TRIMRANGE(B2:XFD1048576,3,0))", 16_383.0),
    ];
    let cells: Vec<(&str, &str)> = [("D1048576", "1"), ("XFD3", "2")].into_iter().chain(formulas.iter().map(|(at, text, _)| (*at, *text))).collect();
    let book = Book::of(&cells);
    for (at, text, expected) in formulas {
        assert_eq!(book.number(at), expected, "{text}");
    }
}

/// The blank cells of whole columns are counted to the last row, and again when a cell is filled.
#[test]
fn blanks_of_whole_columns_are_counted_to_the_end() {
    let mut book = Book::of(&[("A1", "1"), ("A2", "x"), ("H1", "=COUNTBLANK(A:B)"), ("H2", "=COUNTIF(A:A,\"\")"), ("H3", "=COUNTIF(A:A,\"<>x\")")]);
    let rows = 1_048_576.0;
    assert_eq!((book.number("H1"), book.number("H2"), book.number("H3")), (2.0 * rows - 2.0, rows - 2.0, rows - 1.0));
    book.set("A5000", "x");
    assert_eq!((book.number("H1"), book.number("H2"), book.number("H3")), (2.0 * rows - 3.0, rows - 3.0, rows - 2.0));
    book.set("A1", "");
    assert_eq!((book.number("H1"), book.number("H2"), book.number("H3")), (2.0 * rows - 2.0, rows - 2.0, rows - 2.0));
}

/// Whole columns and long ranges in one formula are read to the same row, wherever each of them ends.
#[test]
fn long_references_in_one_formula_are_as_long_as_one_another() {
    let mut book = Book::of(&[
        ("A1", "2"),
        ("A2", "3"),
        ("B1", "10"),
        ("H1", "=SUMPRODUCT(A:A*B:B)"),
        ("H2", "=SUM((A1:A50000=3)*ROW(A1:A50000))"),
        ("H3", "=SUM(IF(A1:A60000=\"\",0,C1:C60000))"),
    ]);
    assert_eq!((book.number("H1"), book.number("H2"), book.number("H3")), (20.0, 2.0, 0.0));
    book.set("B2", "100");
    book.set("C2", "7");
    book.set("B900", "5");
    assert_eq!((book.number("H1"), book.number("H2"), book.number("H3")), (320.0, 2.0, 7.0));
}

/// The array of a whole column fits only from the first row, and does not grow at each edit.
#[test]
fn an_array_of_a_whole_column_fits_only_from_its_first_row() {
    let mut book = Book::of(&[("A1", "1"), ("A2", "2"), ("C1", "=A:A*2"), ("E2", "=A:A*2"), ("G1", "=9:9"), ("G5", "=SUM(A:A*2)")]);
    assert_eq!((book.number("C1"), book.number("C2")), (2.0, 4.0));
    assert_eq!((book.value("E2"), book.value("G1")), (SPILL, SPILL));
    assert_eq!(book.number("G5"), 6.0);
    book.set("A3", "3");
    book.set("A4", "4");
    assert_eq!(book.number("C4"), 8.0);
    assert_eq!(book.value("E2"), SPILL);
}

/// Where two arrays would meet, the one whose formula stands first by rows is laid out, whichever was
/// typed first, and the other one when the first makes way.
#[test]
fn where_two_arrays_meet_the_first_by_rows_is_laid_out() {
    let cells = [("B1", "=SEQUENCE(4)"), ("A3", "=SEQUENCE(1,3)"), ("E1", "=A3"), ("F1", "=IFERROR(A3,\"none\")")];
    for from in 0..cells.len() {
        let mut order = cells.to_vec();
        order.rotate_left(from);
        let mut book = Book::of(&order);
        assert_eq!((book.number("B3"), book.value("A3")), (3.0, SPILL), "typed from {from}");
        assert_eq!((book.value("E1"), book.value("F1")), (SPILL, Value::from("none")));
        book.set("B1", "=SEQUENCE(2)");
        assert_eq!((book.number("A3"), book.number("B3"), book.number("C3")), (1.0, 2.0, 3.0));
        assert_eq!((book.number("E1"), book.number("F1")), (1.0, 1.0));
        book.set("B1", "");
        assert_eq!((book.value("B1"), book.number("B3")), (Value::Empty, 2.0));
        book.set("B1", "=SEQUENCE(3)");
        assert_eq!((book.number("B3"), book.value("A3"), book.value("C3")), (3.0, SPILL, Value::Empty));
    }
}

/// A formula that reads the cells an array reaches is worked out after the array, and again when the array
/// gets longer or shorter.
#[test]
fn what_reads_the_cells_of_an_array_follows_its_size() {
    let mut book = Book::of(&[("A1", "=SUM(C1:C9)"), ("A2", "=C4&\"\""), ("A3", "=COUNT(C1#)"), ("C1", "=SEQUENCE(E1)"), ("E1", "2")]);
    for (size, sum, fourth) in [("5", 15.0, "4"), ("3", 6.0, ""), ("9", 45.0, "4"), ("1", 1.0, "")] {
        book.set("E1", size);
        assert_eq!((book.number("A1"), book.value("A2")), (sum, Value::from(fourth)), "{size} long");
        if size != "1" {
            assert_eq!(book.number("A3"), size.parse::<f64>().unwrap());
        }
    }
}

/// An array laid over cells that its own formula reads is a circular reference.
#[test]
fn an_array_over_the_cells_it_reads_is_circular() {
    let mut book = Book::of(&[("A1", "3"), ("B1", "=SEQUENCE(3)+SUM(B2:B3)"), ("D1", "=B1+1")]);
    assert_eq!(book.circular(), "B1");
    assert_eq!((book.number("B1"), book.value("B2"), book.number("D1")), (0.0, Value::Empty, 1.0));
    book.set("B1", "=SEQUENCE(3)+SUM(A1:A3)");
    assert_eq!(book.circular(), "");
    assert_eq!((book.number("B3"), book.number("D1")), (6.0, 5.0));
}

/// The first blank cell after those of a long column is found, and only that one.
#[test]
fn the_first_blank_of_a_long_column_is_found() {
    let mut cells: Vec<(String, String)> = (1..=10).map(|r| (format!("A{r}"), r.to_string())).collect();
    cells.extend((1..=50).map(|r| (format!("C{r}"), "x".to_string())));
    let formulas = [
        ("H1", "=MATCH(TRUE,A:A=\"\",0)", 11.0),
        ("H2", "=XMATCH(TRUE,A1:A20000=\"\")", 11.0),
        ("H3", "=XLOOKUP(TRUE,A:A=\"\",ROW(A:A))", 11.0),
        ("H4", "=MATCH(TRUE,INDEX(ISBLANK(A:A),0),0)", 11.0),
        ("H5", "=MIN(IF(A:A=\"\",ROW(A:A)))", 11.0),
        ("H6", "=ROWS(UNIQUE(A:A))", 11.0),
        ("H7", "=MATCH(TRUE,C:C=\"\",0)", 51.0),
        ("H8", "=MATCH(TRUE,1:1=\"\",0)", 2.0),
        ("H9", "=MATCH(TRUE,INDIRECT(\"C:C\")=\"\",0)", 51.0),
    ];
    cells.extend(formulas.iter().map(|(at, text, _)| (at.to_string(), text.to_string())));
    let cells: Vec<(&str, &str)> = cells.iter().map(|(at, text)| (at.as_str(), text.as_str())).collect();
    let mut book = Book::of(&cells);
    for (at, text, expected) in formulas {
        assert_eq!(book.number(at), expected, "{text}");
    }
    book.set("A11", "11");
    book.set("A4", "");
    assert_eq!((book.number("H1"), book.number("H5"), book.number("H3")), (4.0, 4.0, 4.0));
}

/// ROW and COLUMN of a long range are of all of it, and what stands beside them is read as far.
#[test]
fn rows_of_a_long_range_are_all_of_them() {
    let book = Book::of(&[
        ("A1", "1"),
        ("H1", "=SUM(ROW(A1:A20000))"),
        ("H2", "=SUMPRODUCT(--(MOD(ROW(A1:A20000),2)=0))"),
        ("H3", "=INDEX(ROW(A1:A20000),20000)"),
        ("H4", "=SUMPRODUCT((A1:A20000=\"\")*(ROW(A1:A20000)>19990))"),
        ("H5", "=SUM(ROW(INDIRECT(\"A1:A20000\")))"),
        ("H6", "=SUM(ROW(INDIRECT(\"1:20000\")))"),
    ]);
    let all = 200_010_000.0;
    assert_eq!([1, 2, 3, 4, 5, 6].map(|r| book.number(&format!("H{r}"))), [all, 10_000.0, 20_000.0, 10.0, all, all]);
}

/// Only an array over cells whose values the formula reads is circular: not one that asks where they are, or
/// that does not come to them.
#[test]
fn an_array_over_cells_whose_places_it_asks_for_is_not_circular() {
    let book = Book::of(&[
        ("A1", "=ROW(A1:A5)"),
        ("A8", "=ROW(A8:A12)-ROW(A8)+1"),
        ("C3", "=COLUMN(C3:E3)"),
        ("H1", "=SEQUENCE(ROWS(H1:H5))"),
        ("J1", "=IF(TRUE,SEQUENCE(3),J2:J3)"),
        ("L1", "=SEQUENCE(3)+COUNT(@L2:L3)"),
        ("N1", "=ROW(N:N)"),
        ("P9", "1"),
        ("O1", "=ROW(O:P)"),
    ]);
    assert_eq!(book.circular(), "");
    assert_eq!(["A5", "A12", "E3", "H5", "J3"].map(|at| book.number(at)), [5.0, 5.0, 5.0, 5.0, 3.0]);
    // As far as there is something beside their own arrays.
    assert_eq!((book.number("N1"), book.value("N2")), (1.0, Value::Empty));
    assert_eq!((book.number("O9"), book.value("O10")), (9.0, Value::Empty));
}

/// Where the array that stands first by rows is made by the other one, it does not take its place: that would
/// take away what it comes from.
#[test]
fn an_array_does_not_take_the_place_of_the_one_it_depends_on() {
    let cells = [("D7", "=SEQUENCE(1,2)"), ("E6", "=SEQUENCE(D7+1)"), ("G1", "=SUM(D7:E7)")];
    for from in 0..cells.len() {
        let mut order = cells.to_vec();
        order.rotate_left(from);
        let mut book = Book::of(&order);
        assert_eq!((book.number("D7"), book.number("E7"), book.value("E6")), (1.0, 2.0, SPILL), "typed from {from}");
        book.set("E6", "5");
        assert_eq!((book.number("E7"), book.number("G1")), (2.0, 3.0));
        book.set("E6", "=SEQUENCE(2)");
        assert_eq!((book.value("D7"), book.number("E7")), (SPILL, 2.0));
        book.set("E6", "=SEQUENCE(D7+1)");
        assert_eq!((book.number("E7"), book.value("E6")), (2.0, SPILL));
    }
}

/// Two arrays whose sizes come from each other's cells: where they end up apart they are laid out so, and where
/// each stays over a cell that the other reads they are a circle.
#[test]
fn arrays_that_read_one_anothers_cells_settle_or_are_circular() {
    let apart = [("B6", "=SEQUENCE(1+MOD(E6,4),2)"), ("E4", "=SEQUENCE(1+MOD(2+C6,4),2)")];
    let joined = [("A1", "=SEQUENCE(3,2)+D3"), ("D1", "=SEQUENCE(3)+A2"), ("F1", "=SUM(A1:D3)")];
    for turned in [false, true] {
        let order = |cells: &[(&'static str, &'static str)]| {
            let mut order = cells.to_vec();
            if turned {
                order.reverse();
            }
            order
        };
        let book = Book::of(&order(&apart));
        assert_eq!(book.circular(), "");
        assert_eq!((book.number("C6"), book.number("F4"), book.value("E6")), (2.0, 2.0, Value::Empty));
        let mut book = Book::of(&order(&joined));
        assert_eq!((book.circular().as_str(), book.number("F1")), ("A1 D1", 0.0));
        book.set("D1", "=SEQUENCE(3)");
        assert_eq!((book.circular().as_str(), book.number("A1"), book.number("B3")), ("", 4.0, 9.0));
    }
}

/// Which of several arrays are in a circle depends on all of them. It is the same whichever formula is
/// typed last, also for the formulas that reach into the circle with INDIRECT.
#[test]
fn circles_of_arrays_do_not_depend_on_the_order_of_typing() {
    let books: [&[(&str, &str)]; 3] = [
        &[
            ("B1", "=MATCH(TRUE,C10:E12=\"\",0)"),
            ("E4", "=UNIQUE(F16:F17)"),
            ("H5", "=B1:B5*0"),
            ("D8", "=IF($C$3:$C$5>7.5,SUMIF(D1:E4,\">6\",B15:C18)*INDEX(A1:B5,2,1),$F1*D$1)"),
            ("G8", "=B13:C17*10"),
            ("E15", "=TRANSPOSE(H6:I7)"),
            ("A4", "=UNIQUE(G5:G8)"),
        ],
        &[
            ("N4", "=IFERROR(MATCH(TRUE,C6:D9=\"\",0),0)"),
            ("K7", "=N4:N6*1.5"),
            ("L12", "=K8*8"),
            ("M12", "=K8*8"),
            ("D7", "=D8:E12*11"),
            ("E8", "=INDIRECT(\"B13\")"),
            ("E12", "=FILTER(K10:L13,K10:L13>1,0)"),
            ("A13", "=SORT(D10:E14)"),
            ("E14", "=INDIRECT(\"B14\")"),
        ],
        &[
            ("B2", "=G12:H15*4"),
            ("D3", "=VLOOKUP($E$4,H10:I14,1,TRUE)+MATCH(8,E8:F12,0)"),
            ("E3", "=C10:C11*-19"),
            ("B8", "=C$2&INDIRECT(\"K4\")"),
            ("C8", "=D3"),
            ("C11", "=SUBTOTAL(109,F10:F14)"),
            ("F13", "=MATCH(TRUE,B7:B8=\"\",0)"),
            ("F14", "=SUM(OFFSET(C6,2,0,1,1))"),
            ("G14", "=$A$2*F1=5=SUBTOTAL(9,$4:$4)"),
        ],
    ];
    for cells in books {
        let mut ends = std::collections::BTreeSet::new();
        for from in 0..cells.len() {
            let mut typed = cells.to_vec();
            typed.rotate_left(from);
            ends.insert(everything(&Book::of(&typed).wb));
            typed.reverse();
            ends.insert(everything(&Book::of(&typed).wb));
        }
        assert_eq!(ends.len(), 1, "{ends:#?}");
    }
}

/// An array that gets longer is read by formulas that had nothing to do with it before. They count from the
/// start, as in a full calculation: here B1 is laid out first and leaves C1 in a circle.
#[test]
fn formulas_that_an_array_grows_into_count_from_the_start() {
    let mut book = Book::of(&[
        ("D1", "2"),
        ("A1", "=SEQUENCE(D1)"),
        ("B1", "=IF(AND(A3=3,ISBLANK(C2)),SEQUENCE(2),0)"),
        ("C1", "=IF(AND(D1=3,ISBLANK(B2)),SEQUENCE(2),C1)"),
    ]);
    assert_eq!((book.circular().as_str(), book.number("B1")), ("C1", 0.0));
    book.set("D1", "3");
    assert_eq!((book.circular().as_str(), book.number("B1"), book.number("B2"), book.number("C1")), ("C1", 1.0, 2.0, 0.0));
    book.set("D1", "2");
    assert_eq!((book.circular().as_str(), book.number("B1"), book.value("B2")), ("C1", 0.0, Value::Empty));
}

/// A formula that only reads a circle of arrays is worked out with what the cells then hold, also one that was in
/// the circle while some of them were laid out.
#[test]
fn a_formula_that_reads_a_circle_of_arrays_is_not_in_it() {
    let cells = [
        ("N4", "=IFERROR(MATCH(TRUE,C6:D9=\"\",0),0)"),
        ("K7", "=N4:N6*1.5"),
        ("L12", "=K8*8"),
        ("M12", "=K8*8"),
        ("D7", "=D8:E12*11"),
        ("E8", "=INDIRECT(\"B13\")"),
        ("E12", "=FILTER(K10:L13,K10:L13>1,0)"),
        ("A13", "=SORT(D10:E14)"),
        ("E14", "=INDIRECT(\"B14\")"),
    ];
    let circular = Book::of(&cells).circular();
    assert!(circular.split(' ').any(|at| at == "D7") && !circular.split(' ').any(|at| at == "E8"), "{circular}");
}

/// A circle away from the arrays costs them nothing: an edit beside it does not lay them out again.
#[test]
fn a_circle_apart_from_the_arrays_leaves_them_alone() {
    let (mut wb, mut calc) = (Workbook::new(), Calc::new());
    let sheet = wb.sheet_mut(0).unwrap();
    for c in 0..8_000 {
        sheet.cells.set(CellRef::new(0, c), Cell::formula(Formula::new("SEQUENCE(20)")));
    }
    sheet.cells.set(CellRef::new(50, 0), Cell::formula(Formula::new("A51")));
    #[allow(clippy::disallowed_methods)] // tests run off wasm
    let began = std::time::Instant::now();
    calc.recalc_all(&mut wb);
    let all = began.elapsed().as_secs_f64();
    let edit = [1.0, 2.0, 3.0].map(|typed| {
        wb.sheet_mut(0).unwrap().cells.set(CellRef::new(60, 0), Cell::value(Value::Number(typed)));
        #[allow(clippy::disallowed_methods)] // tests run off wasm
        let began = std::time::Instant::now();
        calc.cells_changed(&mut wb, &[(0, CellRef::new(60, 0))]);
        began.elapsed().as_secs_f64()
    });
    let edit = edit.into_iter().fold(f64::MAX, f64::min);
    assert_eq!((wb.sheet(0).unwrap().circular.len(), wb.sheet(0).unwrap().value(CellRef::new(19, 7_999))), (1, Value::Number(20.0)));
    eprintln!("all {all:.3} s, edit {edit:.4} s");
    assert!(all < 5.0, "8,000 arrays side by side took {all:.3} s");
    assert!(edit < (all / 4.0).max(0.05), "an edit took {edit:.3} s, everything {all:.3} s");
}

/// The list of circular references is there again once the graph is built for cells that were put back.
#[test]
fn circles_are_known_after_the_graph_is_built_again() {
    let book = Book::of(&[("A1", "=SEQUENCE(2)"), ("B1", "=B1")]);
    let mut calc = Calc::new();
    calc.rebuild(&book.wb);
    assert_eq!(calc.circular, book.calc.circular);
    assert_eq!(calc.circular.len(), 1);
}

/// A chain of formulas each with many conditions takes no more stack than one with few.
#[test]
fn many_conditions_in_a_chain_of_formulas_are_worked_out() {
    let deep = std::thread::Builder::new().stack_size(1 << 20).spawn(|| {
        let (mut wb, mut calc) = (Workbook::new(), Calc::new());
        let sheet = wb.sheet_mut(0).unwrap();
        for r in 1..=60 {
            let ifs: String = (0..120).map(|i| format!("B{r}=\"x{i}\",{i},")).collect();
            let switch: String = (0..120).map(|i| format!("\"x{i}\",{i},")).collect();
            for (col, text) in [("A", format!("IFS({ifs}TRUE,A{}+1)", r + 1)), ("C", format!("SWITCH(B{r},{switch}C{}+1)", r + 1))] {
                sheet.cells.set(CellRef::parse(&format!("{col}{r}")).unwrap(), Cell::formula(Formula::new(&text)));
            }
        }
        calc.recalc_all(&mut wb);
        ["A1", "C1"].map(|at| wb.sheet(0).unwrap().value(CellRef::parse(at).unwrap()))
    });
    assert_eq!(deep.unwrap().join().unwrap(), [Value::Number(60.0), Value::Number(60.0)]);
}

/// A condition of a database function that is a formula reads the records below the first one too.
#[test]
fn a_condition_written_as_a_formula_follows_every_record() {
    let mut book = Book::of(&[
        ("A1", "k"),
        ("B1", "v"),
        ("A2", "a"),
        ("A3", "b"),
        ("B2", "1"),
        ("B3", "10"),
        ("C2", "5"),
        ("E2", "=C2>0"),
        ("G1", "=DSUM(A1:B3,2,E1:E2)"),
    ]);
    assert_eq!(book.number("G1"), 1.0);
    book.set("C3", "5");
    assert_eq!(book.number("G1"), 11.0);
    book.set("C2", "");
    assert_eq!(book.number("G1"), 10.0);
}

/// Without a field DCOUNT counts records, and of whole columns the blank ones below are records too, whether the
/// condition is a formula or not.
#[test]
fn blank_records_of_whole_columns_meet_a_condition_written_as_a_formula() {
    let book = Book::of(&[
        ("A1", "n"),
        ("A2", "1"),
        ("A3", "2"),
        ("A4", "9"),
        ("D1", "low"),
        ("D2", "=A2<5"),
        ("E1", "n"),
        ("E2", "<>9"),
        ("F1", "near"),
        ("F2", "=ROW(A2)<100"),
        ("H1", "=DCOUNT(A:B,,D1:D2)"),
        ("H2", "=DCOUNT(A:B,,E1:E2)"),
        ("H3", "=DCOUNT(A:B,1,D1:D2)"),
        ("H4", "=DCOUNTA(A1:A60000,,F1:F2)"),
        ("H5", "=DCOUNT(A:B,,D:D)"),
        ("H6", "=DSUM(A:B,1,D1:D2)"),
    ]);
    let all = f64::from(MAX_ROWS) - 1.0;
    let got = ["H1", "H2", "H3", "H4", "H5", "H6"].map(|at| book.number(at));
    assert_eq!(got, [all - 1.0, all - 1.0, 2.0, 98.0, all, 3.0]);
}

/// Thousands of arrays are worked out in a time that grows with their number, not with its square.
#[test]
fn many_arrays_take_no_time_for_one_another() {
    let time = |count: u32| {
        let (mut wb, mut calc) = (Workbook::new(), Calc::new());
        let sheet = wb.sheet_mut(0).unwrap();
        for r in 0..count {
            sheet.cells.set(CellRef::new(r, 0), Cell::value(Value::from("a,b")));
            sheet.cells.set(CellRef::new(r, 2), Cell::formula(Formula::new(&format!("TEXTSPLIT(A{},\",\")", r + 1))));
            sheet.cells.set(CellRef::new(r, 6), Cell::formula(Formula::new(&format!("D{}&\"\"", r + 1))));
        }
        calc.recalc_all(&mut wb);
        let changed: Vec<_> = (0..count).map(|r| (0, CellRef::new(r, 0))).collect();
        // The best of three: another program may have had the processor in the others.
        let times = [(); 3].map(|()| {
            #[allow(clippy::disallowed_methods)] // tests run off wasm
            let began = std::time::Instant::now();
            calc.cells_changed(&mut wb, &changed);
            began.elapsed().as_secs_f64()
        });
        assert_eq!(wb.sheet(0).unwrap().value(CellRef::new(count - 1, 6)), Value::from("b"));
        times.into_iter().fold(f64::MAX, f64::min)
    };
    let (few, many) = (time(2_000).max(0.002), time(16_000));
    assert!(many < few * 40.0, "2,000 arrays took {few:.3} s, 16,000 took {many:.3} s");
}

/// Formulas over whole columns take the time of the rows in use, not of all there are, also where the columns are
/// counted, matched with their row numbers, or one of two ends before the other.
#[test]
fn whole_columns_take_the_time_of_the_rows_in_use() {
    let time = |formula: &str| {
        let mut wb = Workbook::new();
        let sheet = wb.sheet_mut(0).unwrap();
        for r in 0..400 {
            sheet.cells.set(CellRef::new(r, 0), Cell::value(Value::Number(f64::from(r % 40))));
            sheet.cells.set(CellRef::new(r, 1), Cell::value(Value::Number(f64::from(r))));
        }
        for r in 0..100 {
            sheet.cells.set(CellRef::new(r, 5), Cell::formula(Formula::new(formula)));
        }
        // The best of three: another program may have had the processor in the others.
        let times = [(); 3].map(|()| {
            #[allow(clippy::disallowed_methods)] // tests run off wasm
            let began = std::time::Instant::now();
            Calc::new().recalc_all(&mut wb);
            began.elapsed().as_secs_f64()
        });
        times.into_iter().fold(f64::MAX, f64::min)
    };
    let formulas = [
        "SUMPRODUCT(--(A:A=7),ROW(A:A))",
        "SUMPRODUCT(--(MMULT(--(A:B=7),{1;1})>0))",
        "SUM(--(FREQUENCY(IF(A:A=7,B:B),ROW(A:A))>0))",
        "SUM(XLOOKUP({1;2;3},A:A,ROW(A:A)))",
        "SUMIF(A:A,7,B2)",
        "SUMIF(A:A,\"<>7\",B2:B9)",
        "SUM(FILTER(A:B,A:A=7))",
        "SUM(FILTER(A:B,A1:B1=0))",
        "IFERROR(FILTER(A:B,A1:A9=7),0)",
        "INDEX(SORTBY(A:B,B:B,-1),1,1)",
        "LEN(CONCAT(IF(A:A=7,B:B,\"\")))",
    ];
    for formula in formulas {
        let bounded = formula.replace("A:A", "A1:A400").replace("B:B", "B1:B400").replace("A:B", "A1:B400");
        let (whole, rows) = (time(formula), time(&bounded));
        // A million rows written out take 5 ms at least, and a hundred formulas half a second.
        assert!(whole < rows * 20.0 + 0.15, "={formula} 100 times took {whole:.3} s, of the rows in use {rows:.3} s");
    }
}

/// So are formulas that read all of them.
#[test]
fn many_arrays_are_read_in_a_time_that_grows_with_their_number() {
    let time = |count: u32| {
        let (mut wb, mut calc) = (Workbook::new(), Calc::new());
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.cells.set(CellRef::new(0, 25), Cell::value(Value::Number(6.0)));
        for r in 0..count {
            sheet.cells.set(CellRef::new(r, 0), Cell::formula(Formula::new("SEQUENCE(1,$Z$1)")));
        }
        for r in 0..10 {
            sheet.cells.set(CellRef::new(r, 10), Cell::formula(Formula::new("COUNT(A:H)")));
        }
        calc.recalc_all(&mut wb);
        let times = [6, 6, 6].map(|wide| {
            wb.sheet_mut(0).unwrap().cells.set(CellRef::new(0, 25), Cell::value(Value::Number(f64::from(wide))));
            #[allow(clippy::disallowed_methods)] // tests run off wasm
            let began = std::time::Instant::now();
            calc.cells_changed(&mut wb, &[(0, CellRef::new(0, 25))]);
            assert_eq!(wb.sheet(0).unwrap().value(CellRef::new(9, 10)), Value::Number(f64::from(count) * f64::from(wide)));
            began.elapsed().as_secs_f64()
        });
        times.into_iter().fold(f64::MAX, f64::min)
    };
    let (few, many) = (time(1_000).max(0.002), time(8_000));
    assert!(many < few * 30.0, "1,000 arrays took {few:.3} s, 8,000 took {many:.3} s");
}

/// A formula has the same random numbers however often a calculation works it out, and others in the next.
#[test]
fn random_numbers_hold_through_one_calculation() {
    let mut wb = Workbook::new();
    let formulas = [
        ("A1", "=C2-C2"),
        ("A2", "=SUM(C1#)-SUM(C1:C5)"),
        ("A3", "=E1-E1"),
        ("C1", "=RANDARRAY(5)"),
        ("E1", "=RAND()"),
        ("E2", "=RAND()"),
        ("G1", "=RANDARRAY(RANDBETWEEN(2,6))"),
        ("G9", "=COUNT(G1:G8)-ROWS(G1#)"),
    ];
    for (at, text) in formulas {
        wb.sheet_mut(0).unwrap().cells.set(CellRef::parse(at).unwrap(), Cell::formula(Formula::new(&text[1..])));
    }
    let mut calc = Calc::new();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..20 {
        calc.recalc_all(&mut wb);
        let number = |at: &str| match wb.sheet(0).unwrap().value(CellRef::parse(at).unwrap()) {
            Value::Number(n) => n,
            other => panic!("{at} holds {other:?}"),
        };
        assert_eq!((number("A1"), number("A2"), number("A3"), number("G9")), (0.0, 0.0, 0.0, 0.0));
        assert_ne!(number("E1"), number("E2"));
        assert!((0.0..1.0).contains(&number("E1")));
        seen.insert(number("E1").to_bits());
    }
    assert_eq!(seen.len(), 20);
}
