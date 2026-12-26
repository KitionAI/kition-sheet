//! Manual calculation: the results a workbook holds stay until the person asks for new ones,
//! whatever rebuilds it: its file being opened, an edit that moves cells, an undo, another
//! person's change. A held result may come from a function this engine does not know, so
//! calculating it again would lose it.

use std::collections::HashSet;

use kition_sheet_core::{CellRef, Value};
use kition_sheet_formula::Expr;
use kition_sheet_model::{CalcMode, DefinedName, Sheet, Workbook};

use crate::recalc::{Calc, Key};

impl Calc {
    /// Calculates `wb` as read from a file. In manual calculation the results the file holds stay,
    /// and only the formulas without one are calculated, unless the file asks for all of them.
    pub fn recalc_loaded(&mut self, wb: &mut Workbook) {
        if wb.calc.full_calc_on_load { self.recalc_all(wb) } else { self.recalc_rearranged(wb, &[], &[]) }
    }

    /// Calculates `wb` after an edit that moved cells or changed the defined names, which were
    /// `names` before it. In manual calculation each formula keeps its result, wherever it is now;
    /// the ones the edit wrote (`entered`) are calculated, as a formula typed in is.
    pub fn recalc_rearranged(&mut self, wb: &mut Workbook, names: &[DefinedName], entered: &[Key]) {
        if wb.calc.mode != CalcMode::Manual {
            return self.recalc_all(wb);
        }
        let held = wb.clone();
        self.recalc_all(wb);
        let entered: HashSet<Key> = entered.iter().copied().collect();
        self.hold(&held, names, wb, |sheet, cell| (!entered.contains(&(sheet, cell))).then_some((sheet, cell)));
    }

    /// In manual calculation, puts the results of `held` back into `wb`, which was calculated anew.
    /// `was` answers where a cell of `wb` is in `held`.
    pub fn keep_results(&mut self, held: &Workbook, wb: &mut Workbook, was: impl Fn(usize, CellRef) -> Option<(usize, CellRef)>) {
        if wb.calc.mode == CalcMode::Manual {
            self.rebuild(wb);
            self.hold(held, &held.names, wb, was);
        }
    }

    /// Puts back the result of every formula that is the same in `held` and in `wb`. The others are
    /// calculated from these results, not from new ones: a formula without a result, one that lost
    /// a cell or a name (`names` are those there were) it read, and one laid out over other cells.
    fn hold(&mut self, held: &Workbook, names: &[DefinedName], wb: &mut Workbook, was: impl Fn(usize, CellRef) -> Option<(usize, CellRef)>) {
        let mut anew: Vec<Key> = Vec::new();
        for i in 0..wb.sheets.len() {
            let Some(sheet) = wb.sheet(i) else { continue };
            let mut kept: Vec<(CellRef, Value)> = Vec::new();
            for (at, cell) in sheet.cells.iter() {
                let Some(formula) = &cell.formula else { continue };
                let result = || {
                    let lost = || formula.expr_arc().is_some_and(|expr| lost_name(wb, i, &expr, names, &mut HashSet::new()));
                    if sheet.spill_ranges.contains_key(&at) || formula.text.contains("#REF!") || lost() {
                        return None;
                    }
                    let (sheet, before) = was(i, at)?;
                    let old = held.sheet(sheet)?.cell(before)?;
                    let same = old.formula.as_ref().is_some_and(|old| old.text == formula.text);
                    (same && !old.value.is_empty()).then_some(&old.value)
                };
                match result() {
                    Some(value) if *value != cell.value => kept.push((at, value.clone())),
                    Some(_) => {}
                    None => anew.push((i, at)),
                }
            }
            if kept.is_empty() {
                continue;
            }
            let Some(sheet) = wb.sheet_mut(i) else { continue };
            for (at, value) in kept {
                if let Some(cell) = sheet.cells.get_mut(at) {
                    cell.value = value;
                }
            }
        }
        self.calculate_alone(wb, anew);
    }
}

/// Whether a formula on the sheet `on` reads a name `wb` no longer defines and `names` did, itself or
/// through another name (`seen` are the names looked at).
fn lost_name(wb: &Workbook, on: usize, expr: &Expr, names: &[DefinedName], seen: &mut HashSet<String>) -> bool {
    // A name of a LAMBDA is called as a function is.
    let mut read = kition_sheet_formula::given::of_others(expr);
    // A name that INDIRECT is given in its text.
    expr.walk(&mut |e| {
        if let Expr::Call(function, args) = e
            && function == "INDIRECT"
            && let Some(Expr::Text(text)) = args.first()
            && let Ok(Expr::Name(name)) = kition_sheet_formula::parse(text)
        {
            read.push((name, false));
        }
    });
    read.iter().any(|(name, _)| {
        if !seen.insert(name.to_lowercase()) {
            return false;
        }
        let (sheet, bare) = match name.split_once('!') {
            Some((sheet, bare)) => (wb.sheet_index(sheet.trim_matches('\'')).unwrap_or(on), bare),
            None => (on, name.as_str()),
        };
        match wb.name(bare, sheet) {
            Some(definition) => {
                kition_sheet_formula::parse(&definition.formula).is_ok_and(|expr| lost_name(wb, definition.scope.unwrap_or(on), &expr, names, seen))
            }
            None => names.iter().any(|name| name.name.eq_ignore_ascii_case(bare)),
        }
    })
}

/// Whether the cells of `a` and `b` hold the same entries in the same places, whatever the results
/// and formats.
pub fn same_entries(a: &Sheet, b: &Sheet) -> bool {
    let entries = |sheet: &'_ Sheet| -> Vec<(CellRef, Option<String>, Value)> {
        let entry = |(at, cell): (CellRef, &kition_sheet_model::Cell)| match &cell.formula {
            Some(formula) => Some((at, Some(formula.text.clone()), Value::Empty)),
            None => (!cell.value.is_empty()).then(|| (at, None, cell.value.clone())),
        };
        sheet.cells.iter().filter_map(entry).collect()
    };
    entries(a) == entries(b)
}
