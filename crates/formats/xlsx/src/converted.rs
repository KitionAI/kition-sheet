//! What the writer puts into a file otherwise than the workbook has it, collected where it does so,
//! for who hands the file on ([`converted`]).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use kition_sheet_core::CellRef;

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

/// One workbook as it was written.
#[derive(Default)]
struct Written {
    found: BTreeSet<Converted>,
    /// The hash of each sheet's part.
    parts: BTreeMap<usize, u64>,
}

#[derive(Default)]
struct Writing {
    sheet: usize,
    /// The workbook written before this one: for a file written over the one the workbook was read
    /// from ([`crate::write_over`]), that file as it was read.
    before: Written,
    now: Written,
}

impl Writing {
    /// What the file has otherwise than the workbook. A sheet that is the same in both stays as the
    /// file has it.
    fn converted(self) -> Vec<Converted> {
        let Writing { before, now, .. } = self;
        let kept = |it: &Converted| before.found.contains(it) && before.parts.get(&it.sheet) == now.parts.get(&it.sheet);
        now.found.iter().copied().filter(|it| !kept(it)).collect()
    }

    fn add(&mut self, how: Conversion, at: Place) {
        self.now.found.insert(Converted { how, sheet: self.sheet, at });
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

/// A workbook is written from its start.
pub(crate) fn workbook() {
    with(|writing| writing.before = std::mem::take(&mut writing.now));
}

/// The sheet written now.
pub(crate) fn sheet(index: usize) {
    with(|writing| writing.sheet = index);
}

/// That sheet's part, written.
pub(crate) fn part(xml: &str) {
    with(|writing| {
        let mut hash = DefaultHasher::new();
        xml.hash(&mut hash);
        writing.now.parts.insert(writing.sheet, hash.finish());
    });
}

pub(crate) fn cell(how: Conversion, at: CellRef) {
    with(|writing| writing.add(how, Place::Cell(at)));
}

pub(crate) fn object(how: Conversion, id: u32) {
    with(|writing| writing.add(how, Place::Object(id)));
}
