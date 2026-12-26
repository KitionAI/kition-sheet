//! Manual calculation: the results a workbook holds stay until the person asks for new ones,
//! whatever rebuilds it: its file being opened, an edit that moves cells, an undo, another
//! person's change. A held result may come from a function this engine does not know, so
//! calculating it again would lose it.

use std::collections::HashSet;

use kition_sheet_core::{CellRef, Value};
use kition_sheet_model::{CalcMode, Sheet, Workbook};

use crate::recalc::{Calc, Key};

impl Calc {
    /// Calculates `wb` as read from a file. In manual calculation the results the file holds stay,
    /// and only the formulas without one are calculated, unless the file asks for all of them.
    pub fn recalc_loaded(&mut self, wb: &mut Workbook) {
        if wb.calc.full_calc_on_load { self.recalc_all(wb) } else { self.recalc_rearranged(wb, &[]) }
    }

    /// Calculates `wb` after an edit that moved cells. In manual calculation each formula keeps its
    /// result, wherever it is now; the ones the edit wrote (`entered`) are calculated, as a formula
    /// typed in is.
    pub fn recalc_rearranged(&mut self, wb: &mut Workbook, entered: &[Key]) {
        if wb.calc.mode != CalcMode::Manual {
            return self.recalc_all(wb);
        }
        let held = wb.clone();
        self.recalc_all(wb);
        let entered: HashSet<Key> = entered.iter().copied().collect();
        keep_results(&held, wb, |sheet, cell| (!entered.contains(&(sheet, cell))).then_some((sheet, cell)));
    }
}

/// In manual calculation, puts the results of `held` back into `wb`, which was calculated anew: of
/// every formula that is the same in both. `was` answers where a cell of `wb` is in `held`. A
/// formula that lost what it read, and one laid out over other cells, keep the new result.
pub fn keep_results(held: &Workbook, wb: &mut Workbook, was: impl Fn(usize, CellRef) -> Option<(usize, CellRef)>) {
    if wb.calc.mode != CalcMode::Manual {
        return;
    }
    for i in 0..wb.sheets.len() {
        let Some(sheet) = wb.sheet(i) else { continue };
        let kept: Vec<(CellRef, Value)> = sheet
            .cells
            .iter()
            .filter_map(|(at, cell)| {
                let text = cell.formula.as_ref()?.text.as_str();
                if sheet.spill_ranges.contains_key(&at) || text.contains("#REF!") {
                    return None;
                }
                let (sheet, before) = was(i, at)?;
                let old = held.sheet(sheet)?.cell(before)?;
                let same = old.formula.as_ref().is_some_and(|formula| formula.text == text);
                (same && !old.value.is_empty() && old.value != cell.value).then(|| (at, old.value.clone()))
            })
            .collect();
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
