//! Where every kind of reference goes when rows, columns and cells are put in, taken out, moved, copied
//! and filled. What each formula must be afterwards comes from a plain list of where each line of the
//! sheet went, not from the program; and the numbers of the cells show that it still reads the same ones.

use std::collections::BTreeMap;

use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_engine::Session;
use kition_sheet_model::Workbook;
use serde_json::{Value as Json, json};

const ROWS: u32 = 16;
const COLUMNS: u32 = 8;

/// One reference of the sheet: its lines, and which of them are fixed with `$`.
#[derive(Clone, Copy)]
enum Kind {
    Cell,
    Range,
    /// `C:E`, whatever the rows.
    Columns,
    /// `3:7`, whatever the columns.
    Rows,
}

#[derive(Clone, Copy)]
struct Reference {
    kind: Kind,
    from: (u32, u32),
    to: (u32, u32),
    /// `$` before the first row, first column, last row and last column.
    fixed: [bool; 4],
}

fn letters(column: u32) -> String {
    CellRef::new(0, column).to_string().replace('1', "")
}

impl Reference {
    fn text(&self, sheet: &str) -> String {
        let dollar = |i: usize| if self.fixed[i] { "$" } else { "" };
        let (r0, c0, r1, c1) = (self.from.0 + 1, letters(self.from.1), self.to.0 + 1, letters(self.to.1));
        let first = format!("{}{c0}{}{r0}", dollar(1), dollar(0));
        match self.kind {
            Kind::Cell => format!("{sheet}{first}"),
            Kind::Range => format!("{sheet}{first}:{}{c1}{}{r1}", dollar(3), dollar(2)),
            Kind::Columns => format!("{sheet}{}{c0}:{}{c1}", dollar(1), dollar(3)),
            Kind::Rows => format!("{sheet}{}{r0}:{}{r1}", dollar(0), dollar(2)),
        }
    }
    fn has(&self, row: u32, column: u32) -> bool {
        let rows = matches!(self.kind, Kind::Columns) || (self.from.0..=self.to.0).contains(&row);
        let columns = matches!(self.kind, Kind::Rows) || (self.from.1..=self.to.1).contains(&column);
        rows && columns
    }
}

fn references() -> Vec<Reference> {
    let mut all = Vec::new();
    let cells = [(0, 0), (2, 1), (4, 3), (5, 4), (7, 2), (9, 7), (15, 5)];
    for (i, at) in cells.into_iter().enumerate() {
        all.push(Reference { kind: Kind::Cell, from: at, to: at, fixed: [i % 2 == 0, i % 3 == 0, i % 2 == 0, i % 3 == 0] });
    }
    let ranges = [((0, 0), (2, 1)), ((2, 1), (8, 1)), ((3, 2), (5, 4)), ((4, 3), (4, 6)), ((5, 2), (6, 5)), ((1, 0), (14, 7)), ((8, 4), (9, 4))];
    for (i, (from, to)) in ranges.into_iter().enumerate() {
        all.push(Reference { kind: Kind::Range, from, to, fixed: [i % 2 == 0, i % 3 == 0, i % 4 == 0, i % 5 == 0] });
    }
    for (i, (from, to)) in [(1, 1), (2, 4), (3, 6)].into_iter().enumerate() {
        all.push(Reference { kind: Kind::Columns, from: (0, from), to: (0, to), fixed: [false, i % 2 == 0, false, i % 2 == 0] });
    }
    for (i, (from, to)) in [(2, 2), (3, 6), (5, 9)].into_iter().enumerate() {
        all.push(Reference { kind: Kind::Rows, from: (from, 0), to: (to, 0), fixed: [i % 2 == 0, false, i % 2 == 0, false] });
    }
    all
}

/// Each cell has a number of its own that no other sum of cells gives by chance.
fn number(row: u32, column: u32) -> f64 {
    let i = u64::from(row * COLUMNS + column + 1);
    ((i * i * 7919 + i * 104_729) % 1_000_003) as f64
}

/// The numbers on `Data`; the formulas on `Data` itself (from row 101, column AA), on `Other`, and in names.
fn workbook(references: &[Reference]) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let run = |s: &mut Session, command: &str, params: Json| {
        s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
    };
    run(&mut s, "sheet.rename", json!({"sheet": "Sheet1", "name": "Data"}));
    run(&mut s, "sheet.insert", json!({"name": "Other"}));
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            run(
                &mut s,
                "cell.set",
                json!({"sheet": "Data", "cell": CellRef::new(row, column).to_string(), "input": number(row, column).to_string()}),
            );
        }
    }
    for (i, r) in references.iter().enumerate() {
        run(&mut s, "cell.set", json!({"sheet": "Data", "cell": format!("AA{}", 101 + i), "input": format!("=SUM({})", r.text(""))}));
        run(&mut s, "cell.set", json!({"sheet": "Other", "cell": format!("A{}", 1 + i), "input": format!("=SUM({})", r.text("Data!"))}));
        // A name keeps a reference to one place only when that is fixed.
        let fixed = Reference { fixed: [true; 4], ..*r };
        run(&mut s, "name.define", json!({"name": format!("Ref_{i}"), "refersTo": format!("={}", fixed.text("Data!"))}));
    }
    run(&mut s, "sheet.activate", json!({"sheet": "Data"}));
    s
}

/// The formulas of a sheet with their values, by rows.
fn formulas(wb: &Workbook, sheet: usize) -> Vec<(String, Value)> {
    let cells = wb.sheet(sheet).unwrap().cells.iter();
    cells.filter_map(|(_, cell)| cell.formula.as_ref().map(|f| (f.text.to_string(), cell.value.clone()))).collect()
}

/// The numbers of the cells of `Data`, by where they are.
fn numbers(wb: &Workbook) -> BTreeMap<(u32, u32), f64> {
    let cells = wb.sheet(0).unwrap().cells.iter().filter(|(_, cell)| cell.formula.is_none());
    cells.filter_map(|(at, cell)| if let Value::Number(n) = cell.value { Some(((at.row, at.col), n)) } else { None }).collect()
}

/// Makes one edit and compares every formula with what `expected` says its reference is now (`None`: it
/// refers to nothing any more), then takes the edit back.
fn check(s: &mut Session, references: &[Reference], (command, params): (&str, Json), expected: impl Fn(&Reference) -> Option<Reference>) {
    let before = (formulas(&s.doc().unwrap().wb, 0), formulas(&s.doc().unwrap().wb, 1));
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
    let wb = s.doc().unwrap().wb.clone();
    let there = numbers(&wb);
    let (here, other) = (formulas(&wb, 0), formulas(&wb, 1));
    for (i, r) in references.iter().enumerate() {
        let told = format!("{command} {params}: {}", r.text(""));
        let now = expected(r);
        let text = |sheet: &str| now.map_or("SUM(#REF!)".into(), |r| format!("SUM({})", r.text(sheet)));
        let sum: f64 = now.map_or(0.0, |r| there.iter().filter(|(at, _)| r.has(at.0, at.1)).map(|(_, n)| n).sum());
        let value = if now.is_some() { Value::Number(sum) } else { Value::Error(kition_sheet_core::CellError::Ref) };
        assert_eq!(here[i], (text(""), value.clone()), "{told} on its own sheet");
        assert_eq!(other[i], (text("Data!"), value), "{told} on another sheet");
        let name = wb.names.iter().find(|n| n.name == format!("Ref_{i}")).unwrap();
        let fixed = now.map_or("#REF!".into(), |r| Reference { fixed: [true; 4], ..r }.text("Data!"));
        assert_eq!(name.formula, fixed, "{told} in a name");
    }
    s.execute("edit.undo", json!({})).unwrap();
    let after = (formulas(&s.doc().unwrap().wb, 0), formulas(&s.doc().unwrap().wb, 1));
    assert_eq!(after, before, "{command} {params} taken back");
}

/// Where the lines `from..=to` are after `count` lines are put in at `at`, or taken out from it: the
/// first and the last of them that are left.
fn lines(from: u32, to: u32, at: u32, count: u32, put_in: bool) -> Option<(u32, u32)> {
    let mut left = (from..=to).filter_map(|line| match line < at {
        true => Some(line),
        false if put_in => Some(line + count),
        false => (line >= at + count).then(|| line - count),
    });
    let first = left.next()?;
    Some((first, left.next_back().unwrap_or(first)))
}

fn moved_rows(r: &Reference, at: u32, count: u32, put_in: bool) -> Option<Reference> {
    if matches!(r.kind, Kind::Columns) {
        return Some(*r);
    }
    let (first, last) = lines(r.from.0, r.to.0, at, count, put_in)?;
    Some(Reference { from: (first, r.from.1), to: (last, r.to.1), ..*r })
}

fn moved_columns(r: &Reference, at: u32, count: u32, put_in: bool) -> Option<Reference> {
    if matches!(r.kind, Kind::Rows) {
        return Some(*r);
    }
    let (first, last) = lines(r.from.1, r.to.1, at, count, put_in)?;
    Some(Reference { from: (r.from.0, first), to: (r.to.0, last), ..*r })
}

#[test]
fn references_follow_rows_and_columns_put_in_and_taken_out() {
    let all = references();
    let mut s = workbook(&all);
    for count in [1, 2, 4] {
        for at in 0..10 {
            let rows = format!("{}:{}", at + 1, at + count);
            check(&mut s, &all, ("row.insert", json!({"sheet": "Data", "rows": rows})), |r| moved_rows(r, at, count, true));
            check(&mut s, &all, ("row.delete", json!({"sheet": "Data", "rows": rows})), |r| moved_rows(r, at, count, false));
        }
        for at in 0..COLUMNS {
            let columns = format!("{}:{}", letters(at), letters(at + count - 1));
            check(&mut s, &all, ("column.insert", json!({"sheet": "Data", "cols": columns})), |r| moved_columns(r, at, count, true));
            check(&mut s, &all, ("column.delete", json!({"sheet": "Data", "cols": columns})), |r| moved_columns(r, at, count, false));
        }
    }
}

/// Cells put in or taken out take along the references to what is beside or below them alone; a range
/// that reaches further to the sides keeps its place.
#[test]
fn references_follow_cells_put_in_and_taken_out() {
    let all = references();
    let mut s = workbook(&all);
    for (from, to) in [((2, 1), (3, 1)), ((3, 2), (5, 4)), ((4, 0), (4, 7)), ((0, 3), (15, 3)), ((5, 2), (5, 5)), ((8, 4), (9, 5))] {
        let block = format!("Data!{}:{}", CellRef::new(from.0, from.1), CellRef::new(to.0, to.1));
        let (tall, wide) = (to.0 - from.0 + 1, to.1 - from.1 + 1);
        let within_columns = |r: &Reference| !matches!(r.kind, Kind::Rows) && r.from.1 >= from.1 && r.to.1 <= to.1;
        let within_rows = |r: &Reference| !matches!(r.kind, Kind::Columns) && r.from.0 >= from.0 && r.to.0 <= to.0;
        for (command, shift, put_in) in [("cell.insert", "down", true), ("cell.delete", "up", false)] {
            check(&mut s, &all, (command, json!({"range": block, "shift": shift})), |r| {
                if within_columns(r) { moved_rows(r, from.0, tall, put_in) } else { Some(*r) }
            });
        }
        for (command, shift, put_in) in [("cell.insert", "right", true), ("cell.delete", "left", false)] {
            check(&mut s, &all, (command, json!({"range": block, "shift": shift})), |r| {
                if within_rows(r) { moved_columns(r, from.1, wide, put_in) } else { Some(*r) }
            });
        }
    }
}

/// Cells moved take the references to them along, and leave the others as they are.
#[test]
fn references_follow_cells_moved() {
    let all = references();
    let mut s = workbook(&all);
    for (from, to, there) in [
        ((2, 1), (8, 1), (20, 10)),
        ((3, 2), (5, 4), (0, 12)),
        ((4, 3), (4, 6), (30, 0)),
        ((5, 4), (5, 4), (7, 2)),
        ((0, 0), (2, 1), (9, 6)),
        ((8, 4), (9, 4), (0, 0)),
    ] {
        let block = RangeRef::new(CellRef::new(from.0, from.1), CellRef::new(to.0, to.1));
        let over = RangeRef::new(CellRef::new(there.0, there.1), CellRef::new(there.0 + to.0 - from.0, there.1 + to.1 - from.1));
        let of = |r: &Reference| match r.kind {
            Kind::Cell | Kind::Range => Some(RangeRef::new(CellRef::new(r.from.0, r.from.1), CellRef::new(r.to.0, r.to.1))),
            _ => None,
        };
        // Not those that only a part of is moved, or that something is put over.
        let clear = |r: &&Reference| of(r).is_none_or(|range| block.contains_range(&range) || !(block.intersects(&range) || over.intersects(&range)));
        let some: Vec<Reference> = all.iter().filter(clear).copied().collect();
        let mut part = workbook(&some);
        check(&mut part, &some, ("edit.moveCells", json!({"from": format!("Data!{block}"), "to": format!("Data!{}", over.start)})), |r| {
            if !of(r).is_some_and(|range| block.contains_range(&range)) {
                return Some(*r);
            }
            let go = |(row, column): (u32, u32)| (row + there.0 - from.0, column + there.1 - from.1);
            Some(Reference { from: go(r.from), to: go(r.to), ..*r })
        });
    }
    // Rows and columns elsewhere are not touched by a move.
    check(&mut s, &all, ("edit.moveCells", json!({"from": "Data!L20:M22", "to": "Data!P40"})), |r| Some(*r));
}

/// A formula copied or filled keeps what has a `$` and moves the rest as far as it went itself; what would
/// lie off the sheet is `#REF!`.
#[test]
fn copied_and_filled_formulas_move_what_is_not_fixed() {
    let all = references();
    for (down, right) in [(1i64, 0i64), (0, 1), (5, 3), (-3, 0), (0, -2), (-6, -4), (40, 20)] {
        let mut s = workbook(&[]);
        let from = (19i64, 9i64);
        for (i, r) in all.iter().enumerate() {
            let at = |down: i64, right: i64| CellRef::new((from.0 + down) as u32, (from.1 + right) as u32).to_string();
            s.execute("cell.set", json!({"sheet": "Other", "cell": at(0, 0), "input": format!("=SUM({})", r.text("Data!"))})).unwrap();
            let line =
                |line: u32, by: i64, fixed: bool, whole: bool| if fixed || whole { Some(line) } else { u32::try_from(i64::from(line) + by).ok() };
            let (columns, rows) = (matches!(r.kind, Kind::Columns), matches!(r.kind, Kind::Rows));
            let corner = |at: (u32, u32), i: usize| Some((line(at.0, down, r.fixed[i], columns)?, line(at.1, right, r.fixed[i + 1], rows)?));
            let expected = corner(r.from, 0).zip(corner(r.to, 2)).map(|(a, b)| {
                // The corners may change places where only one of them is fixed; each `$` goes with its line.
                let (mut a, mut b, mut fixed) = (a, b, r.fixed);
                if a.0 > b.0 {
                    std::mem::swap(&mut a.0, &mut b.0);
                    fixed.swap(0, 2);
                }
                if a.1 > b.1 {
                    std::mem::swap(&mut a.1, &mut b.1);
                    fixed.swap(1, 3);
                }
                Reference { from: a, to: b, fixed, ..*r }
            });
            let want = expected.map_or("SUM(Data!#REF!)".into(), |r| format!("SUM({})", r.text("Data!")));
            s.execute("edit.copy", json!({"range": format!("Other!{}", at(0, 0))})).unwrap();
            s.execute("edit.paste", json!({"at": format!("Other!{}", at(down, right))})).unwrap();
            let text = |s: &Session, cell: &str| {
                let cell = CellRef::parse(cell).unwrap();
                s.doc().unwrap().wb.sheet(1).unwrap().cells.get(cell).unwrap().formula.as_ref().unwrap().text.replace("Data!#REF!", "#REF!")
            };
            assert_eq!(text(&s, &at(down, right)), want.replace("Data!#REF!", "#REF!"), "{i}: {} copied {down} down and {right} right", r.text(""));
            if down > 0 && right == 0 {
                s.execute("edit.fillDown", json!({"range": format!("Other!{}:{}", at(0, 0), at(down, 0))})).unwrap();
                assert_eq!(text(&s, &at(down, 0)), want, "{i}: {} filled down", r.text(""));
            }
            if right > 0 && down == 0 {
                s.execute("edit.fillRight", json!({"range": format!("Other!{}:{}", at(0, 0), at(0, right))})).unwrap();
                assert_eq!(text(&s, &at(0, right)), want, "{i}: {} filled right", r.text(""));
            }
        }
    }
}
