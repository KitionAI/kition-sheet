//! Manual calculation: the results a workbook holds stay until the person asks for new ones,
//! whatever rebuilds it: its file being opened, an edit that moves cells, an undo, another
//! person's change. A held result may come from a function this engine does not know, so
//! calculating it again would lose it.

use std::collections::HashSet;
use std::sync::Arc;

use kition_sheet_core::{CellRef, Value};
use kition_sheet_formula::{Expr, given};
use kition_sheet_model::{CalcMode, DefinedName, Formula, Sheet, Workbook};

use crate::recalc::{Calc, Key};

impl Calc {
    /// Calculates `wb` as read from a file. In manual calculation the results the file holds stay,
    /// and only the formulas without one are calculated, unless the file asks for all of them.
    pub fn recalc_loaded(&mut self, wb: &mut Workbook) {
        crate::filter::restore_filtered_rows(wb);
        if wb.calc.full_calc_on_load { self.recalc_all(wb) } else { self.recalc_rearranged(wb, &wb.clone(), &[]) }
    }

    /// Calculates `wb`, which was `before`, after an edit that moved cells or changed the defined
    /// names. In manual calculation each formula keeps its result, wherever it is now; the ones the
    /// edit wrote (`entered`) are calculated, as a formula typed in is.
    pub fn recalc_rearranged(&mut self, wb: &mut Workbook, before: &Workbook, entered: &[Key]) {
        if wb.calc.mode != CalcMode::Manual {
            return self.recalc_all(wb);
        }
        let held = wb.clone();
        self.recalc_all(wb);
        let entered: HashSet<Key> = entered.iter().copied().collect();
        self.hold(&held, before, wb, |sheet, cell| (!entered.contains(&(sheet, cell))).then_some((sheet, cell)));
    }

    /// In manual calculation, puts the results of `held` back into `wb`, which was calculated anew.
    /// `was` answers where a cell of `wb` is in `held`.
    pub fn keep_results(&mut self, held: &Workbook, wb: &mut Workbook, was: impl Fn(usize, CellRef) -> Option<(usize, CellRef)>) {
        if wb.calc.mode == CalcMode::Manual {
            self.rebuild(wb);
            self.hold(held, held, wb, was);
        }
    }

    /// Puts back the result of every formula that is the same in `held` and in `wb`. The others are
    /// calculated from these results, not from new ones: a formula without a result, one that lost
    /// a cell or a name (`before` has those there were) it read, and one laid out over other cells.
    fn hold(&mut self, held: &Workbook, before: &Workbook, wb: &mut Workbook, was: impl Fn(usize, CellRef) -> Option<(usize, CellRef)>) {
        let mut anew: Vec<Key> = Vec::new();
        for i in 0..wb.sheets.len() {
            let Some(sheet) = wb.sheet(i) else { continue };
            let mut kept: Vec<(CellRef, Value)> = Vec::new();
            for (at, cell) in sheet.cells.iter() {
                let Some(formula) = &cell.formula else { continue };
                let result = || {
                    let lost = || formula.expr_arc().is_some_and(|expr| lost_name(wb, i, &expr, before, &mut HashSet::new()));
                    if sheet.spill_ranges.contains_key(&at) || lost_cell(formula) || lost() {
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

/// Whether `formula` says that a cell it read is gone. A text that it holds may read the same.
fn lost_cell(formula: &Formula) -> bool {
    let says = |text: &str| text.contains("#REF!");
    let elsewhere = |expr: Arc<Expr>| {
        let bare = Expr::clone(&expr).map(&mut |one| if matches!(one, Expr::Text(_)) { Expr::Text("".into()) } else { one });
        says(&kition_sheet_formula::print(&bare))
    };
    says(&formula.text) && formula.expr_arc().is_none_or(elsewhere)
}

/// Whether a formula on the sheet `on` reads a name `wb` no longer defines and `before` did, itself or
/// through another name (`seen` are the names looked at, each on the sheet it was looked for: two
/// sheets may have each their own by one name).
fn lost_name(wb: &Workbook, on: usize, expr: &Expr, before: &Workbook, seen: &mut HashSet<(usize, String)>) -> bool {
    // A name of a LAMBDA is called as a function is.
    let kinds = |name: &str| wb.name_kind(name, on);
    let mut read: Vec<String> = given::of_others(expr, &kinds).into_iter().map(|(name, _)| name).collect();
    // A name that INDIRECT is given in its text.
    read.extend(given::texts_given_to(expr, "INDIRECT", &kinds).iter().filter_map(|text| match kition_sheet_formula::parse(text) {
        Ok(Expr::Name(name)) => Some(name),
        _ => None,
    }));
    read.iter().any(|name| {
        let (sheet, bare) = match name.split_once('!') {
            Some((sheet, bare)) => (wb.sheet_index(sheet.trim_matches('\'')).unwrap_or(on), bare),
            None => (on, name.as_str()),
        };
        if !seen.insert((sheet, bare.to_lowercase())) {
            return false;
        }
        match wb.name(bare, sheet) {
            Some(definition) => {
                kition_sheet_formula::parse(&definition.formula).is_ok_and(|expr| lost_name(wb, definition.scope.unwrap_or(on), &expr, before, seen))
            }
            None => before.names.iter().any(|name| name.name.eq_ignore_ascii_case(bare) && read_on(before, name, wb, sheet)),
        }
    })
}

/// Whether the formulas of the sheet `sheet` of `wb` could read `name`, which `before` defines: a name
/// of one sheet is not there for the formulas of the others.
fn read_on(before: &Workbook, name: &DefinedName, wb: &Workbook, sheet: usize) -> bool {
    let Some(scope) = name.scope else { return true };
    let (Some(was), Some(is)) = (before.sheet(scope), wb.sheet(sheet)) else { return false };
    if was.sheet_id != 0 && is.sheet_id != 0 { was.sheet_id == is.sheet_id } else { was.name.eq_ignore_ascii_case(&is.name) }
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
