//! [`normalize`]: an id-blind form of a [`Workbook`], for comparing views. Style ids are local to
//! each view (the order a table interned its styles), formula results are derived (never
//! stored), and the per-person state is each person's own (G4), so two views of the same content
//! (a round trip, or two KDM states that converged) need not share them. [`same_content`] says the
//! same of two workbooks of one document without making either form, whatever they have in common.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use kition_sheet_core::{CellRef, Value};
use kition_sheet_model::{CalcMode, Cell, CellStore, Formula, RichText, RunColor, Sheet, StyleId, StyleTable, Workbook, rules_exchanged};

/// Whether a file of `a` and one of `b` hold the same: both are equal once normalized ([`normalize`]),
/// their rules are in the same order, and in manual calculation they show the same results, which are
/// then as much of the file as what was typed. The sheets, and the bands of cells, that both share are
/// not looked into, and the first cell that differs ends it.
pub fn same_content(a: &Workbook, b: &Workbook) -> bool {
    if std::ptr::eq(a, b) {
        return true;
    }
    if a.sheets.len() != b.sheets.len() {
        return false;
    }
    let styles = Styles::of(&a.styles, &b.styles);
    let held = a.calc.mode == CalcMode::Manual;
    let shared: Vec<bool> = a.sheets.iter().zip(&b.sheets).map(|(a, b)| styles.agree && Arc::ptr_eq(a, b)).collect();
    let same = |((a, b), shared): ((&Arc<Sheet>, &Arc<Sheet>), &bool)| {
        *shared
            || same_cells(a, b, &styles, held)
                && !rules_exchanged(&a.cond_formats, &b.cond_formats)
                && (!held || a.spill == b.spill && a.spill_ranges == b.spill_ranges)
    };
    // What there is beside the cells; of a sheet both share, nothing.
    let beside = |wb: &Workbook| {
        let sheet = |(sheet, shared): (&Arc<Sheet>, &bool)| {
            let sheet = if *shared {
                Sheet { sheet_id: sheet.sheet_id, ..Sheet::new(sheet.name.as_str()) }
            } else {
                Sheet { cells: CellStore::new(), ..Sheet::clone(sheet) }
            };
            Arc::new(sheet)
        };
        normalize(&Workbook { sheets: wb.sheets.iter().zip(&shared).map(sheet).collect(), ..wb.clone() })
    };
    a.sheets.iter().zip(&b.sheets).zip(&shared).all(same) && beside(a) == beside(b)
}

/// The styles of two workbooks, told apart by what they are and not by their numbers.
struct Styles<'a> {
    tables: [&'a StyleTable; 2],
    /// One table is the other with more styles after it, so what both workbooks share has one meaning.
    agree: bool,
    known: RefCell<HashMap<(StyleId, StyleId), bool>>,
}

impl<'a> Styles<'a> {
    fn of(a: &'a StyleTable, b: &'a StyleTable) -> Styles<'a> {
        Styles { tables: [a, b], agree: a.iter().zip(b.iter()).all(|(a, b)| a == b), known: RefCell::default() }
    }
    fn same(&self, x: StyleId, y: StyleId) -> bool {
        let [a, b] = self.tables;
        self.agree && x == y || *self.known.borrow_mut().entry((x, y)).or_insert_with(|| a.get(x) == b.get(y))
    }
    /// Whether a cell of the first or the second workbook has nothing in it: normalized, it is none.
    fn blank(&self, table: usize, cell: &Cell) -> bool {
        let plain = |id: StyleId| id == StyleId::DEFAULT || self.tables.get(table).is_some_and(|table| table.get(id) == table.get(StyleId::DEFAULT));
        cell.value.is_empty() && cell.formula.is_none() && plain(cell.style)
    }
}

/// Whether two sheets have the same cells; with `held`, also the same results.
fn same_cells(a: &Sheet, b: &Sheet, styles: &Styles<'_>, held: bool) -> bool {
    let same = |a: &Cell, b: &Cell| {
        let entry = match (&a.formula, &b.formula) {
            (Some(x), Some(y)) => (Arc::ptr_eq(x, y) || x.text == y.text && x.array == y.array) && (!held || a.value == b.value),
            (None, None) => a.value == b.value && a.runs().map(shared_colours) == b.runs().map(shared_colours),
            _ => false,
        };
        entry && styles.same(a.style, b.style)
    };
    a.cells.same_as(&b.cells, styles.agree, [&|cell| !styles.blank(0, cell), &|cell| !styles.blank(1, cell)], &same)
}

/// The runs with each colour the colour it is: the file's spelling of it (a palette index, a tint finer
/// than the shared colour holds) is the codec's, never stored.
fn shared_colours(rich: &RichText) -> RichText {
    let mut rich = rich.clone();
    for run in &mut rich.runs {
        run.font.color = run.font.color.as_ref().and_then(RunColor::shared).map(RunColor::from_shared);
    }
    rich
}

/// An id-blind copy of `wb`: the style table rebuilt with the styles in use only, numbered in
/// order of first use (each sheet's cells row by row, then its row and column info), every style
/// id rewritten to match; formula cells without their cached value and formulas without their
/// parse (`text` says it all); spills cleared; the active sheet, and each sheet's zoom, active
/// cell and scroll position, at their defaults; sheets without an id numbered as a read numbers
/// them (`Workbook::number_sheets`); a rich text run's colour, and a recent colour, as the shared
/// colour stores it.
pub fn normalize(wb: &Workbook) -> Workbook {
    let mut out = wb.clone();
    out.identities = Default::default();
    out.active_sheet = 0;
    // A view whose sheets are not numbered yet is the numbered one: the ids a read gives them.
    out.number_sheets();
    if let Some(palette) = out.palette.as_mut() {
        palette.recent = palette.recent.iter().filter_map(RunColor::shared).map(RunColor::from_shared).collect();
    }

    // Styles by first use.
    let mut order: Vec<StyleId> = vec![StyleId::DEFAULT];
    let mut index: HashMap<StyleId, ()> = HashMap::from([(StyleId::DEFAULT, ())]);
    let mut note = |id: StyleId, order: &mut Vec<StyleId>| {
        if index.insert(id, ()).is_none() {
            order.push(id);
        }
    };
    for sheet in &wb.sheets {
        for (_, cell) in sheet.cells.iter() {
            note(cell.style, &mut order);
        }
        for info in sheet.rows.values().chain(sheet.cols.values()) {
            if let Some(s) = info.style {
                note(s, &mut order);
            }
        }
    }
    let mut table = StyleTable::default();
    table.set_default(wb.styles.get(StyleId::DEFAULT).clone());
    let map: HashMap<StyleId, StyleId> = order.iter().map(|id| (*id, table.intern(wb.styles.get(*id).clone()))).collect();
    out.styles = table;
    let restyle = |id: StyleId| map.get(&id).copied().unwrap_or_default();

    for sheet in out.sheets.iter_mut() {
        let sheet = Arc::make_mut(sheet);
        sheet.identities = Default::default();
        sheet.zoom = 100;
        sheet.view_active = CellRef::default();
        sheet.view_top_left = CellRef::default();
        sheet.spill.clear();
        sheet.spill_ranges.clear();
        let mut cells = CellStore::new();
        for (c, cell) in sheet.cells.iter() {
            let formula = cell.formula.as_ref().map(|f| Arc::new(Formula { text: f.text.clone(), expr: None, array: f.array }));
            let value = if formula.is_some() { Value::Empty } else { cell.value.clone() };
            let rich = cell.runs().map(|runs| Arc::new(shared_colours(runs)));
            cells.set(c, Cell { value, formula, style: restyle(cell.style), rich });
        }
        sheet.cells = cells;
        for info in sheet.rows.values_mut().chain(sheet.cols.values_mut()) {
            info.style = info.style.map(restyle);
        }
        // A place in the workbook is a sheet and its cells: one written without its sheet names
        // the link's own.
        let own = kition_sheet_formula::printer::quote_sheet(&sheet.name);
        for link in sheet.hyperlinks.values_mut().filter(|link| !link.is_external()) {
            let (hash, place) = link.target.strip_prefix('#').map_or(("", link.target.as_str()), |place| ("#", place));
            if !place.contains('!') {
                link.target = format!("{hash}{own}!{place}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_ids_and_results_do_not_matter() {
        let mut a = Workbook::new();
        let bold = a.styles.derive(StyleId::DEFAULT, |s| s.font.bold = true);
        let italic = a.styles.derive(StyleId::DEFAULT, |s| s.font.italic = true);
        let mut b = Workbook::new();
        let italic_b = b.styles.derive(StyleId::DEFAULT, |s| s.font.italic = true);
        let bold_b = b.styles.derive(StyleId::DEFAULT, |s| s.font.bold = true);
        let put = |wb: &mut Workbook, bold: StyleId, italic: StyleId, result: f64| {
            let sheet = wb.sheet_mut(0).unwrap();
            sheet.cells.set(CellRef::new(0, 0), Cell { value: Value::Number(1.0), formula: None, style: bold, rich: None });
            let mut f = Cell::formula(Formula::new("=A1*2"));
            f.value = Value::Number(result);
            f.style = italic;
            sheet.cells.set(CellRef::new(1, 0), f);
            sheet.zoom = if result > 1.0 { 150 } else { 100 };
        };
        put(&mut a, bold, italic, 2.0);
        put(&mut b, bold_b, italic_b, 0.0);
        assert_ne!(a, b);
        assert_eq!(normalize(&a), normalize(&b));
        assert!(same_content(&a, &b), "the results are calculated");
        for wb in [&mut a, &mut b] {
            wb.calc.mode = CalcMode::Manual;
        }
        assert!(!same_content(&a, &b), "the results stay until somebody calculates");
        b.sheet_mut(0).unwrap().cells.get_mut(CellRef::new(1, 0)).unwrap().value = Value::Number(2.0);
        assert!(same_content(&a, &b));
    }

    /// Each difference of one thing is one, on a workbook of the same styles and of others.
    #[test]
    fn the_same_content_is_what_is_equal_normalized() {
        let mut a = Workbook::new();
        let bold = a.styles.derive(StyleId::DEFAULT, |s| s.font.bold = true);
        let sheet = a.sheet_mut(0).unwrap();
        for row in 0..200 {
            sheet.cells.set(CellRef::new(row, 0), Cell::value(f64::from(row).into()));
        }
        sheet.cells.set(CellRef::new(3, 1), Cell { style: bold, ..Cell::default() });
        sheet.rows.insert(2, kition_sheet_model::LineInfo { style: Some(bold), ..Default::default() });
        a.sheets.push(Arc::new(Sheet::new("Other")));
        // The same with its styles under other numbers.
        let mut renumbered = a.clone();
        renumbered.styles = StyleTable::default();
        renumbered.styles.derive(StyleId::DEFAULT, |s| s.font.italic = true);
        let now = renumbered.styles.derive(StyleId::DEFAULT, |s| s.font.bold = true);
        let sheet = renumbered.sheet_mut(0).unwrap();
        sheet.cells.get_mut(CellRef::new(3, 1)).unwrap().style = now;
        sheet.rows.get_mut(&2).unwrap().style = Some(now);

        type Edit = fn(&mut Workbook);
        let edits: [(Edit, bool); 10] = [
            (|_| {}, true),
            (|wb| wb.sheet_mut(0).unwrap().zoom = 150, true),
            (|wb| wb.sheet_mut(0).unwrap().cells.set(CellRef::new(150, 0), Cell::value(150.0.into())), true),
            (|wb| wb.sheet_mut(0).unwrap().cells.set(CellRef::new(150, 0), Cell::value(151.0.into())), false),
            (|wb| drop(wb.sheet_mut(0).unwrap().cells.remove(CellRef::new(150, 0))), false),
            (|wb| wb.sheet_mut(0).unwrap().cells.get_mut(CellRef::new(3, 1)).unwrap().style = StyleId::DEFAULT, false),
            (|wb| wb.sheet_mut(0).unwrap().rows.clear(), false),
            (|wb| wb.sheet_mut(1).unwrap().name = "Another".into(), false),
            (|wb| wb.sheet_mut(1).unwrap().merges.push(kition_sheet_core::RangeRef::parse("A1:B2").unwrap()), false),
            (|wb| wb.sheets.swap(0, 1), false),
        ];
        for (at, (edit, same)) in edits.into_iter().enumerate() {
            for base in [&a, &renumbered] {
                let mut b = base.clone();
                edit(&mut b);
                assert_eq!((same_content(&a, &b), same_content(&b, &a)), (same, same), "{at}");
                assert_eq!(normalize(&a) == normalize(&b), same, "{at}");
            }
        }
    }
}
