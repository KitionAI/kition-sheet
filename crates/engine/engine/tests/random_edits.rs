//! Made-up workbooks, each changed by a long row of made-up edits. After every edit the cells hold what
//! a full calculation of the workbook gives, and what each formula gives by itself; undoing the edits one
//! by one brings back every state before them, and doing them again every state after.
//!
//! The numbers that choose the edits come from the number of the workbook, so a failure is the same
//! each time. `RANDOM_EDITS=17` runs workbook 17 alone and `RANDOM_EDITS=0..2000` as many as asked for.
//! A failure is told by the fewest of its edits that still go wrong.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::Arc;

use kition_sheet_calc::{Calc, evaluate};
use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_engine::Session;
use kition_sheet_model::Workbook;
use serde_json::{Value as Json, json};

const WORKBOOKS: std::ops::Range<u64> = 0..100;
const EDITS: usize = 200;
const ROWS: u32 = 14;
const COLUMNS: u32 = 7;
const SHEETS: [&str; 2] = ["Sheet1", "Sheet2"];

struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        Random(seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }
    /// A number from 0 to `n` - 1.
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) % u64::from(n)) as u32
    }
    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len() as u32) as usize]
    }
    fn cell(&mut self) -> CellRef {
        CellRef::new(self.below(ROWS), self.below(COLUMNS))
    }
    /// An address as a formula has it, with a `$` here and there.
    fn address(&mut self) -> String {
        let at = self.cell().to_string();
        let row = at.find(|c: char| c.is_ascii_digit()).unwrap();
        let dollar = |yes| if yes { "$" } else { "" };
        format!("{}{}{}{}", dollar(self.below(4) == 0), &at[..row], dollar(self.below(4) == 0), &at[row..])
    }
    fn sheet(&mut self) -> &'static str {
        if self.below(5) == 0 { ["Sheet1!", "Sheet2!"][self.below(2) as usize] } else { "" }
    }
    fn range(&mut self) -> String {
        let (sheet, a) = (self.sheet(), self.cell());
        let b = CellRef::new(a.row + self.below(5), a.col + self.below(2));
        match self.below(12) {
            0 => format!("{sheet}${}:${}", a.row + 1, b.row + 1),
            1 => {
                let column = |c: u32| char::from(b'A' + c as u8);
                format!("{sheet}{}:{}", column(a.col), column(b.col))
            }
            2 => "List".into(),
            _ => format!("{sheet}{a}:{b}"),
        }
    }
    fn number(&mut self) -> String {
        match self.below(8) {
            0 => "0".into(),
            1 => format!("-{}", self.below(20)),
            2 => format!("{}.5", self.below(9)),
            _ => self.below(12).to_string(),
        }
    }
    /// A formula's part that gives one value, at most `depth` deep.
    fn value(&mut self, depth: u32) -> String {
        if depth == 0 || self.below(4) == 0 {
            return match self.below(6) {
                0 => self.number(),
                1 => format!("\"{}\"", self.one(&["a", "b", "3", ""])),
                2 => "Rate".into(),
                _ => format!("{}{}", self.sheet(), self.address()),
            };
        }
        let d = depth - 1;
        match self.below(22) {
            0..5 => format!("{}{}{}", self.value(d), self.one(&["+", "-", "*", "/", "&", "=", ">"]), self.value(d)),
            5 => format!("SUM({},{})", self.range(), self.value(d)),
            6 => format!("{}({})", self.one(&["SUM", "MAX", "COUNT", "COUNTA", "COUNTBLANK", "AVERAGE"]), self.range()),
            7 => format!("IF({}>{},{},{})", self.value(d), self.number(), self.value(d), self.value(d)),
            8 => format!("IFERROR({},{})", self.value(d), self.value(0)),
            9 => format!("COUNTIF({},\"{}{}\")", self.range(), self.one(&[">", "<", "<>", ""]), self.number()),
            10 => format!("SUMIF({},\">{}\",{})", self.range(), self.number(), self.range()),
            11 => format!("VLOOKUP({},{},1,{})", self.value(0), self.range(), self.one(&["FALSE", "TRUE"])),
            12 => format!("INDEX({},{},1)", self.range(), 1 + self.below(4)),
            13 => format!("MATCH({},{},0)", self.value(0), self.range()),
            14 => format!("SUM(OFFSET({},{},{},{},1))", self.address(), self.below(3), self.below(2), 1 + self.below(3)),
            15 => format!("INDIRECT(\"{}{}\")", self.sheet(), self.cell()),
            16 => format!("SUMPRODUCT({}*1)", self.range()),
            17 => format!("SUBTOTAL({},{})", self.one(&["9", "2", "109"]), self.range()),
            18 => format!("LET(x,{},x+x)", self.value(d)),
            19 => format!("MATCH(TRUE,{}=\"\",0)", self.range()),
            20 => format!("@{}", self.range()),
            _ => format!("SUM({}#)", self.cell()),
        }
    }
    fn formula(&mut self) -> String {
        match self.below(9) {
            0 => format!("={}*{}", self.range(), self.number()),
            1 => {
                let range = self.range();
                format!(
                    "={}",
                    match self.below(8) {
                        0 => format!("SEQUENCE({},{})", 1 + self.below(4), 1 + self.below(2)),
                        1 => format!("SORT({range})"),
                        2 => format!("UNIQUE({range})"),
                        3 => format!("FILTER({range},{range}>1,0)"),
                        4 => format!("TRANSPOSE({range})"),
                        5 => format!("ROW({range})"),
                        6 => format!("SEQUENCE(1+MOD({},4),2)", self.value(1)),
                        _ => format!("{}#", self.cell()),
                    }
                )
            }
            _ => format!("={}", self.value(3)),
        }
    }
    fn input(&mut self) -> String {
        match self.below(10) {
            0 => self.one(&["a", "b", "TRUE", "1/2/2024", "#N/A"]).into(),
            1 | 2 => self.number(),
            _ => self.formula(),
        }
    }
    fn block(&mut self) -> String {
        let a = self.cell();
        format!("{a}:{}", CellRef::new(a.row + self.below(4), a.col + self.below(3)))
    }
    fn edit(&mut self) -> (&'static str, Json) {
        let sheet = SHEETS[usize::from(self.below(4) == 0)];
        let there = SHEETS[usize::from(self.below(4) == 0)];
        let cell = self.cell().to_string();
        let block = self.block();
        let row = 1 + self.below(ROWS);
        let column = char::from(b'A' + self.below(COLUMNS) as u8);
        let (rows, columns) = (format!("{row}:{}", row + self.below(2)), column.to_string());
        match self.below(44) {
            0 => ("row.insert", json!({"sheet": sheet, "rows": rows})),
            1 => ("row.delete", json!({"sheet": sheet, "rows": rows})),
            2 => ("column.insert", json!({"sheet": sheet, "cols": columns})),
            3 => ("column.delete", json!({"sheet": sheet, "cols": columns})),
            4 => ("cell.insert", json!({"range": format!("{sheet}!{block}"), "shift": self.one(&["down", "right"])})),
            5 => ("cell.delete", json!({"range": format!("{sheet}!{block}"), "shift": self.one(&["up", "left"])})),
            6 | 7 => ("edit.clearContents", json!({"range": format!("{sheet}!{block}")})),
            8 => ("edit.fillDown", json!({"range": format!("{sheet}!{block}")})),
            9 => ("edit.fillRight", json!({"range": format!("{sheet}!{block}")})),
            10 | 11 => ("edit.copy", json!({"range": format!("{sheet}!{block}")})),
            12 => ("edit.cut", json!({"range": format!("{sheet}!{block}")})),
            13..16 => ("edit.paste", json!({"at": format!("{there}!{cell}")})),
            16 => ("edit.moveCells", json!({"from": format!("{sheet}!{block}"), "to": format!("{there}!{cell}")})),
            17 => {
                let a = self.cell();
                let range = format!("{sheet}!{a}:{}", CellRef::new(a.row + 1 + self.below(4), a.col + 1));
                let by = CellRef::new(0, a.col).to_string().replace('1', "");
                ("data.sort", json!({"range": range, "keys": [{"column": by, "order": self.one(&["asc", "desc"])}]}))
            }
            18 => {
                let to = format!("=Sheet1!{}", self.one(&["$B$2", "$C$3:$C$5", "$A$1"]));
                ("name.define", json!({"name": self.one(&["Rate", "List"]), "refersTo": to}))
            }
            20 => ("cell.merge", json!({"range": format!("{sheet}!{block}")})),
            21 => ("cell.unmerge", json!({"range": format!("{sheet}!{block}")})),
            19 => ("range.fill", json!({"range": format!("{sheet}!{block}"), "input": self.formula()})),
            _ => ("cell.set", json!({"sheet": sheet, "cell": cell, "input": self.input()})),
        }
    }
}

fn shown(v: &Value) -> String {
    match v {
        Value::Empty => String::new(),
        Value::Number(n) => format!("{:?}", if *n == 0.0 { 0.0 } else { *n }),
        Value::Text(t) => format!("'{t}"),
        Value::Bool(b) => b.to_string().to_uppercase(),
        Value::Error(e) => e.as_str().into(),
        Value::Array(_) => "an array".into(),
    }
}

/// Everything in the cells of a workbook, a line for each.
fn state(wb: &Workbook) -> Vec<String> {
    let mut lines = Vec::new();
    for sheet in &wb.sheets {
        for (at, cell) in sheet.cells.iter() {
            if cell.value.is_empty() && cell.formula.is_none() {
                continue;
            }
            let mut line = format!("{}!{at} {}", sheet.name, shown(&cell.value));
            if let Some(f) = &cell.formula {
                let _ = write!(line, " ={}", f.text);
            }
            if let Some(range) = sheet.spill_ranges.get(&at) {
                let _ = write!(line, " over {range}");
            }
            if sheet.circular.contains(&at) {
                line += " in a circle";
            }
            lines.push(line);
        }
        lines.extend(sheet.spill.iter().map(|(at, v)| format!("{}!{at} {} (spilled)", sheet.name, shown(v))));
        let mut merged: Vec<String> = sheet.merges.iter().map(|m| format!("{}!{} is merged", sheet.name, m.a1())).collect();
        merged.sort();
        lines.extend(merged);
    }
    lines.extend(wb.names.iter().map(|n| format!("{} is {}", n.name, n.formula)));
    lines
}

fn difference(before: &[String], after: &[String], words: (&str, &str)) -> Option<String> {
    let only = |a: &[String], b: &[String], word: &str| -> String {
        a.iter().filter(|line| !b.contains(line)).take(8).map(|line| format!("\n    {word}: {line}")).collect()
    };
    (before != after).then(|| only(before, after, words.0) + &only(after, before, words.1))
}

/// The formulas whose cells do not hold what they give on their own, with what is in the workbook now.
fn unsettled(wb: &Workbook) -> String {
    let mut out = String::new();
    for (si, sheet) in wb.sheets.iter().enumerate() {
        for (at, cell) in sheet.cells.iter() {
            let Some(f) = &cell.formula else { continue };
            if sheet.circular.contains(&at) || cell.value == Value::Error(kition_sheet_core::CellError::Spill) {
                continue;
            }
            let given = match evaluate(wb, si, at, &f.text) {
                Value::Array(a) => a.data.first().cloned().unwrap_or_default(),
                v => v,
            };
            let given = if given.is_empty() { Value::Number(0.0) } else { given };
            if shown(&given) != shown(&cell.value) {
                let _ = write!(out, "\n    {}!{at} ={} holds {} and gives {}", sheet.name, f.text, shown(&cell.value), shown(&given));
            }
        }
    }
    out
}

/// The workbook the last step that can be undone goes back to.
fn last_step(s: &Session) -> Option<*const Workbook> {
    s.doc().unwrap().undo.last().map(|entry| Arc::as_ptr(&entry.wb))
}

type Change = (&'static str, Json);

fn edits_of(number: u64) -> Vec<Change> {
    let mut random = Random::new(number);
    (0..EDITS).map(|_| random.edit()).collect()
}

/// Two merged areas of a sheet that share cells.
fn overlapping(wb: &Workbook) -> Option<String> {
    wb.sheets.iter().find_map(|sheet| {
        let over = |(i, m): (usize, &RangeRef)| sheet.merges[i + 1..].iter().find(|n| n.intersects(m)).map(|n| (*m, *n));
        let (one, other) = sheet.merges.iter().enumerate().find_map(over)?;
        Some(format!("\n    {}: merged {} over {}", sheet.name, one.a1(), other.a1()))
    })
}

/// Makes the edits, and says which commands were taken, or what went wrong first.
fn made(edits: &[Change]) -> Result<BTreeSet<&'static str>, String> {
    let mut s = Session::new();
    s.new_workbook();
    if s.doc().unwrap().wb.sheets.len() < 2 {
        s.execute("sheet.insert", json!({"name": "Sheet2"})).unwrap();
    }
    for (name, to) in [("Rate", "=Sheet1!$B$2"), ("List", "=Sheet1!$C$3:$C$5")] {
        s.execute("name.define", json!({"name": name, "refersTo": to})).unwrap();
    }
    s.doc_mut().unwrap().undo.clear();
    let mut states = vec![state(&s.doc().unwrap().wb)];
    let mut taken = BTreeSet::new();
    for (i, (command, params)) in edits.iter().enumerate() {
        let steps = last_step(&s);
        // An edit that is refused changes nothing.
        let refused = s.execute(command, params.clone()).is_err();
        if !refused {
            taken.insert(*command);
        }
        let wb = &s.doc().unwrap().wb;
        let now = state(wb);
        let mut full = (**wb).clone();
        Calc::new().recalc_all(&mut full);
        let wrong = difference(&now, &state(&full), ("the edits left", "a full calculation gives"));
        let unsettled = Some(unsettled(wb)).filter(|u| !u.is_empty());
        if let Some(d) = wrong.or(unsettled).or_else(|| overlapping(wb)) {
            return Err(format!("  after {}{d}", i + 1));
        }
        if last_step(&s) != steps {
            states.push(now);
        } else if states.last() != Some(&now) {
            return Err(format!("  {} can't be undone{}", i + 1, if refused { ", though it was refused" } else { "" }));
        }
    }
    // The oldest steps are let go of.
    let after = s.doc().unwrap().undo.len();
    states.drain(..states.len() - 1 - after);
    for (command, order) in [("edit.undo", (0..after).rev().collect::<Vec<_>>()), ("edit.redo", (1..=after).collect())] {
        for i in order {
            s.execute(command, json!({})).map_err(|e| format!("  {command} to step {i}: {e}"))?;
            if let Some(d) = difference(&states[i], &state(&s.doc().unwrap().wb), ("was", "is")) {
                return Err(format!("  {command} to step {i} of {after}{d}"));
            }
        }
    }
    Ok(taken)
}

/// The fewest of the edits that still go wrong, and how.
fn least(mut edits: Vec<Change>) -> String {
    let mut size = edits.len() / 2;
    while size > 0 {
        let mut at = 0;
        while at < edits.len() {
            let mut fewer = edits.clone();
            fewer.drain(at..(at + size).min(fewer.len()));
            if made(&fewer).is_err() {
                edits = fewer;
            } else {
                at += size;
            }
        }
        size /= 2;
    }
    let lines: String = edits.iter().map(|(command, params)| format!("  {command} {params}\n")).collect();
    lines + &made(&edits).err().unwrap_or_default()
}

#[test]
fn every_edit_leaves_what_a_full_calculation_gives_and_can_be_undone() {
    let workbooks = match std::env::var("RANDOM_EDITS").ok() {
        None => WORKBOOKS,
        Some(asked) => match asked.split_once("..") {
            Some((from, to)) => from.parse().unwrap()..to.parse().unwrap(),
            None => asked.parse().unwrap()..asked.parse::<u64>().unwrap() + 1,
        },
    };
    let few = workbooks.end - workbooks.start < 100;
    let next = Arc::new(std::sync::atomic::AtomicU64::new(workbooks.start));
    let threads = std::thread::available_parallelism().map_or(2, usize::from).min(8);
    let workers: Vec<_> = (0..threads)
        .map(|_| {
            let (next, end) = (next.clone(), workbooks.end);
            // As deep as the main thread of a program.
            std::thread::Builder::new().stack_size(8 << 20).spawn(move || {
                let (mut wrong, mut taken) = (Vec::new(), BTreeSet::new());
                loop {
                    let number = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if number >= end {
                        return (wrong, taken);
                    }
                    match made(&edits_of(number)) {
                        Ok(commands) => taken.extend(commands),
                        Err(first) => wrong.push((number, first)),
                    }
                }
            })
        })
        .collect();
    let (mut wrong, mut taken) = (Vec::<(u64, String)>::new(), BTreeSet::new());
    for worker in workers {
        let (of_one, commands) = worker.unwrap().join().unwrap();
        wrong.extend(of_one);
        taken.extend(commands);
    }
    wrong.sort_by_key(|(number, first)| (first.contains("edit."), *number));
    let told: Vec<String> = wrong.iter().take(4).map(|(number, _)| format!("workbook {number}:\n{}", least(edits_of(*number)))).collect();
    assert!(wrong.is_empty(), "{} workbooks went wrong\n{}", wrong.len(), told.join("\n"));
    // A command that is always refused would be tried by none of them.
    let made_up: BTreeSet<&str> = (0..100).flat_map(edits_of).map(|(command, _)| command).collect();
    assert!(few || taken == made_up, "never taken: {:?}", made_up.difference(&taken).collect::<Vec<_>>());
}
