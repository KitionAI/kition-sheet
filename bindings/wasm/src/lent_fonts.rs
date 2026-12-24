//! The font families a workbook's text is drawn with (engine contract E9b): what its host is asked
//! to lend once it opened and after each command that changed it. Families, not faces: a family's
//! bold and italic come with it.

use std::collections::{HashMap, HashSet};

use kition_kit::fonts::FontUse;
use kition_sheet_engine::core::CellRef;
use kition_sheet_engine::model::{CellStore, Sheet, StyleId, Workbook};

/// What one workbook asked for so far. Each cell is looked at once, and again when it changes:
/// the question comes after every command, of a workbook that may have a million cells.
#[derive(Default)]
pub(crate) struct Used {
    /// The cells looked at, by their sheet's place and number. A copy shares its cells with the
    /// workbook, but for those changed since.
    cells: HashMap<(usize, u32), CellStore>,
    seen: HashSet<String>,
    families: Vec<FontUse>,
}

impl Used {
    /// The families `workbook` uses, each once in any case, in the order found. One it no longer
    /// uses stays: a host is asked for a family once.
    pub(crate) fn families(&mut self, workbook: &Workbook) -> Vec<FontUse> {
        self.cells.retain(|(index, id), _| workbook.sheets.get(*index).is_some_and(|sheet| sheet.sheet_id == *id));
        for (index, sheet) in workbook.sheets.iter().enumerate() {
            match self.cells.insert((index, sheet.sheet_id), sheet.cells.clone()) {
                Some(before) => sheet.cells.diff(&before).into_iter().for_each(|at| self.cell(workbook, sheet, at)),
                None => sheet.cells.iter().for_each(|(at, _)| self.cell(workbook, sheet, at)),
            }
            for shape in &sheet.shapes {
                for run in kition_sheet_engine::shape_text::shape_text(shape).paras.iter().flat_map(|para| &para.runs) {
                    self.family(kition_sheet_engine::shape_text::family(run, &workbook.theme));
                }
            }
            if !sheet.charts.is_empty() || !sheet.diagrams.is_empty() {
                self.family(&workbook.theme.minor_font);
            }
            if !sheet.print.header.is_empty() || !sheet.print.footer.is_empty() {
                self.family(&workbook.styles.get(StyleId::DEFAULT).font.name);
            }
        }
        self.families.clone()
    }

    /// The fonts of a cell that shows something: its own, and those of its text's runs.
    fn cell(&mut self, workbook: &Workbook, sheet: &Sheet, at: CellRef) {
        let Some(cell) = sheet.cells.get(at).filter(|cell| !cell.value.is_empty()) else { return };
        self.family(&workbook.styles.get(cell.style).font.name);
        for name in cell.runs().into_iter().flat_map(|rich| &rich.runs).filter_map(|run| run.font.name.as_deref()) {
            self.family(name);
        }
    }

    fn family(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !self.seen.contains(name) {
            self.seen.insert(name.to_owned());
            if !self.families.iter().any(|used| used.font_family.eq_ignore_ascii_case(name)) {
                self.families.push(FontUse::family(name));
            }
        }
    }
}
