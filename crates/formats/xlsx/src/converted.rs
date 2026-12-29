//! What the writer puts into a file otherwise than the workbook has it, collected where it does so,
//! for who hands the file on ([`converted`]).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher as _};

use kition_sheet_core::{CellError, CellRef, Value};
use kition_sheet_model::{Cell, FilterCriterion, Plot, ShapeKind, Sheet, Workbook};

/// How something of a workbook is in its Excel file, where that is not as the workbook has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Conversion {
    /// An error value of a cell itself that the format has no code for: `#CIRC!` is 0, `#SPILL!`
    /// and `#CALC!` are `#VALUE!`. (A formula's is what it gave last, and computed again.)
    ErrorValue,
    /// A table's header cell that is not its column's name as plain text, which it is there.
    HeaderCell,
    /// A table without a row under its header: its cells alone.
    Table,
    /// A picture whose bytes are not there: nothing.
    Picture,
    /// An icon: a rectangle with the icon's name as its text.
    Icon,
    /// An ink stroke: without the pen's pressure.
    InkPressure,
    /// A chart of a newer kind: without its style number.
    ChartStyle,
    /// A filter that shows a text, told at the header cell of its column: the dates that look like the
    /// text show too.
    DateText,
}

/// Where a [`Conversion`] is, on its sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Cell(CellRef),
    /// The object with this id: a table, or an object of the drawing.
    Object(u32),
}

/// One thing the file has otherwise than the workbook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Converted {
    pub how: Conversion,
    /// The sheet's index.
    pub sheet: usize,
    pub at: Place,
}

/// What was converted in a workbook as it was written, by the id of the sheet (`Sheet::sheet_id`):
/// the sheet's index, and a hash of what stands in the file for it.
type Found = BTreeMap<(u32, Conversion, Place), (usize, u64)>;

#[derive(Default)]
struct Writing {
    /// The sheet written now: its index and its id.
    sheet: (usize, u32),
    /// Of the workbook written before this one: for a file written over the one the workbook was
    /// read from ([`crate::write_over`]), that one as it was read.
    before: Found,
    now: Found,
    /// The sheets whose cells the file has otherwise than the one it is written over.
    anew: BTreeSet<u32>,
}

impl Writing {
    /// What the file has otherwise than the workbook. What was the same when the file was read stands
    /// as the file has it.
    fn converted(self) -> Vec<Converted> {
        let Writing { before, now, anew, .. } = self;
        let kept = |key: &(u32, Conversion, Place), hash: u64| {
            // A chart's is in a part of its own.
            let stays = key.1 == Conversion::ChartStyle || !anew.contains(&key.0);
            stays && before.get(key).is_some_and(|(_, was)| *was == hash)
        };
        let said = now.iter().filter(|(key, (_, hash))| !kept(key, *hash));
        let mut said: Vec<_> = said.map(|((_, how, at), (sheet, _))| Converted { how: *how, sheet: *sheet, at: *at }).collect();
        said.sort_unstable();
        said
    }

    fn add(&mut self, how: Conversion, at: Place, there: impl Hash) {
        let mut hash = DefaultHasher::new();
        there.hash(&mut hash);
        let (index, id) = self.sheet;
        self.now.insert((id, how, at), (index, hash.finish()));
    }
}

thread_local! {
    /// While [`converted`] runs: what has been written so far.
    static WRITING: RefCell<Option<Writing>> = const { RefCell::new(None) };
}

fn with(change: impl FnOnce(&mut Writing)) {
    WRITING.with_borrow_mut(|writing| {
        if let Some(writing) = writing {
            change(writing);
        }
    });
}

/// Runs `write`, which writes an Excel file: what it gives, and what that file has otherwise than
/// the workbook.
pub fn converted<T>(write: impl FnOnce() -> T) -> (T, Vec<Converted>) {
    WRITING.set(Some(Writing::default()));
    let given = write();
    (given, WRITING.take().unwrap_or_default().converted())
}

/// Whether an Excel file of `wb` may have something otherwise than the workbook: no file is written to
/// learn that there is nothing.
pub fn may_convert(wb: &Workbook) -> bool {
    let error = |cell: &Cell| match &cell.value {
        Value::Error(_) | Value::Array(_) if cell.formula.is_none() => {
            matches!(cell.value.scalar(), Value::Error(CellError::Circ | CellError::Spill | CellError::Calc))
        }
        _ => false,
    };
    let filtered = |sheet: &Sheet| {
        let of_tables = sheet.tables.iter().flat_map(|table| &table.criteria);
        of_tables.chain(sheet.autofilter.iter().flat_map(|filter| &filter.criteria)).any(|(_, one)| shows_dates_too(one))
    };
    wb.sheets.iter().any(|sheet| {
        crate::sheet_write::converts_a_table(sheet)
            || filtered(sheet)
            || sheet.images.iter().any(|image| image.data.is_empty())
            || sheet.cell_pictures.values().any(|picture| picture.data.is_empty())
            || sheet.shapes.iter().any(|shape| matches!(shape.kind, ShapeKind::Icon | ShapeKind::Ink))
            || sheet.charts.iter().any(|chart| chart.style.is_some() && crate::chartex::is_chartex(Plot::of(chart)))
            || sheet.cells.iter().any(|(_, cell)| error(cell))
    })
}

/// Whether `criterion` names texts and leaves out all dates: a file has the texts alone, by which dates
/// are shown too.
pub(crate) fn shows_dates_too(criterion: &FilterCriterion) -> bool {
    matches!(criterion, FilterCriterion::Dates { dates, values, .. } if dates.is_empty() && !values.is_empty())
}

/// A workbook is written from its start.
pub(crate) fn workbook() {
    with(|writing| {
        writing.before = std::mem::take(&mut writing.now);
        writing.anew.clear();
    });
}

/// The sheet written now: its index and its id.
pub(crate) fn sheet(index: usize, id: u32) {
    with(|writing| writing.sheet = (index, id));
}

/// The cells of the sheet `id` are this kit's in the file, also those nobody changed.
pub(crate) fn anew(id: u32) {
    with(|writing| {
        writing.anew.insert(id);
    });
}

/// At a cell, where the file has `there`.
pub(crate) fn cell(how: Conversion, at: CellRef, there: impl Hash) {
    with(|writing| writing.add(how, Place::Cell(at), there));
}

/// At the object `id`, for which the file has `there`.
pub(crate) fn object(how: Conversion, id: u32, there: impl Hash) {
    with(|writing| writing.add(how, Place::Object(id), there));
}
