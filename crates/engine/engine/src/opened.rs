//! The Excel file an open workbook was read from or last written to, kept in memory so that a save
//! writes what nobody changed as that file has it ([`kition_sheet_xlsx::write_over`]): the very bytes
//! of the sheets, charts and pictures no one touched, with what this kit does not read. It is no part
//! of the workbook, and a KDM state has none of it.

use std::cell::{LazyCell, OnceCell, RefCell};
use std::sync::Arc;

use kdm_model::kition_kit::kdm::Version;
use kdm_model::{LineIds, SheetSession};
use kition_office_core::original::Source;
use kition_sheet_formula::adjust::Edit;
use kition_sheet_model::{Cell, LineInfo, Sheet, SheetIdentities, Workbook};
use kition_sheet_xlsx::Names;

use crate::kdm_bridge::file_content;
use crate::{DocState, EngineError, Result};

/// Gives a workbook with the ids its objects have in the KDM state that holds it.
pub type WithIds = fn(&Workbook, Option<&SheetSession>) -> Result<Workbook>;

/// The objects of each sheet's rows and columns; `None` where the sheet was another one by then.
type Lines = Vec<Option<[LineIds; 2]>>;

/// What is known of the file: what it calls its parts, the workbook as it reads, the version of the
/// KDM state that then held it (`None` where there was none yet), and that KDM state's rows and
/// columns, once there is one.
#[derive(Clone, Debug)]
struct Known {
    names: Names,
    wb: Arc<Workbook>,
    version: Option<Version>,
    lines: OnceCell<Lines>,
}

impl Known {
    /// What went in and out of the rows and columns of the sheet numbered `sheet` since the file, where
    /// that is known.
    fn moves(&self, d: &DocState, sheet: u32) -> Option<Vec<Edit>> {
        let place = |wb: &Workbook| wb.sheets.iter().position(|one| one.sheet_id == sheet);
        d.kdm()?.line_edits(place(&d.wb)?, self.lines.get()?.get(place(&self.wb)?)?.as_ref()?)
    }
}

/// The file beside an open workbook; empty for a new one and one read from a file of another kind.
#[derive(Clone, Debug, Default)]
pub struct Opened {
    source: RefCell<Source<Known>>,
    /// The workbook of a KDM state stored beside the file, as it was opened, while it is not known
    /// whether that holds more than the file (a commenter's comments).
    stored: RefCell<Option<Arc<Workbook>>>,
}

impl Opened {
    /// For `wb`, read from the Excel file `bytes`, whose parts are called `names`.
    pub fn read(bytes: &[u8], names: Names, wb: Arc<Workbook>) -> Self {
        let format = names.format().to_owned();
        Opened {
            source: RefCell::new(Source::read(&format, bytes.to_vec(), Known { names, wb, version: None, lines: OnceCell::new() })),
            ..Opened::default()
        }
    }

    /// The same file for a workbook that the KDM state `kdm` holds as it is now.
    #[must_use]
    pub fn at(self, kdm: Option<&SheetSession>) -> Self {
        let mut source = self.source.take();
        if let Some(file) = source.file() {
            let known = Known { version: kdm.map(SheetSession::version), lines: lines_of(kdm), ..file.known.clone() };
            source = Source::read(&file.format, file.bytes.clone(), known);
        }
        Opened { source: RefCell::new(source), ..self }
    }

    /// The KDM state `kdm` was made of `wb`, the workbook as it was then: the file's rows and columns
    /// are that KDM state's in the sheets nobody had changed.
    pub(crate) fn made(&self, wb: &Workbook, kdm: &SheetSession) {
        let source = self.source.borrow();
        if let Some(known) = source.file().map(|file| &file.known) {
            known.lines.get_or_init(|| in_place(lines_of(Some(kdm)), wb, &known.wb));
        }
    }

    /// For the workbook `stored` of a KDM state kept beside this file, which holds what the file
    /// does and may hold more. Which it is costs a KDM state of the file, so it is seen to when the
    /// workbook is first saved.
    #[must_use]
    pub fn beside(self, stored: &Arc<Workbook>) -> Self {
        self.stored.replace(Some(stored.clone()));
        self
    }

    /// Settles what the file reads as, seen through a KDM state like the workbook open now.
    fn settle(&self) {
        let Some(stored) = self.stored.take() else { return };
        let Some(read) = self.source.borrow().file().map(|file| file.known.wb.clone()) else { return };
        let is = if file_content(&read) == file_content(&stored) { Some(stored.clone()) } else { through_a_kdm_state(&read).map(Arc::new) };
        let settled = is.map(|is| self.numbered_as(&is)).unwrap_or_default();
        let mut source = settled.source.into_inner();
        if let Some(file) = source.file() {
            let lines = in_place(file.known.lines.clone(), &stored, &file.known.wb).into();
            source = Source::read(&file.format, file.bytes.clone(), Known { lines, ..file.known.clone() });
        }
        self.source.replace(source);
    }

    /// The same file for `is`, the workbook it reads as under other numbers for its sheets and what
    /// is on them. Empty when the two cannot be told to hold the same things.
    #[must_use]
    pub fn numbered_as(&self, is: &Arc<Workbook>) -> Self {
        let source = self.source.borrow();
        let Some(file) = source.file() else { return Opened::default() };
        let Some(names) = file.known.names.clone().numbered_as(&file.known.wb, is) else { return Opened::default() };
        let known = Known { names, wb: is.clone(), ..file.known.clone() };
        Opened { source: RefCell::new(Source::read(&file.format, file.bytes.clone(), known)), ..Opened::default() }
    }

    /// The bytes of the Excel file; `None` where there is none.
    pub(crate) fn bytes(&self) -> Option<Arc<Vec<u8>>> {
        self.source.borrow().file().map(|file| file.bytes.clone())
    }

    /// The workbook `d` as the Excel file `path` names by its extension, over the one it was read
    /// from; `None` where there is none, or `path` names a file of another kind. `ids` puts the
    /// objects' ids into the workbook that is written; without it none are. The file is that one once
    /// the host says it was saved ([`Self::saved`]).
    pub fn write(&self, d: &DocState, path: &str, ids: Option<WithIds>) -> Result<Option<Vec<u8>>> {
        let Some(format) = crate::io::excel_format(path) else { return Ok(None) };
        self.settle();
        let (bytes, names) = {
            let source = self.source.borrow();
            let Some(file) = source.file() else { return Ok(None) };
            let now = LazyCell::new(|| ids.map_or_else(|| Ok((*d.wb).clone()), |ids| ids(&d.wb, d.kdm())));
            // An edit may leave the workbook as it was and its objects not: a row deleted at the end,
            // the cells of a range written and cleared again.
            let moved = LazyCell::new(|| {
                let Some(ids) = ids.filter(|_| d.edited_since(file.known.version.as_ref())) else { return false };
                !now.as_ref().is_ok_and(|now| as_read(now, &file.known.wb, ids))
            });
            if file.format == format && kition_sheet_xlsx::unchanged(&file.known.wb, &d.wb) && !*moved {
                (file.bytes.clone(), Some(file.known.names.clone()))
            } else {
                let now = now.as_ref().map_err(other)?;
                let written = kition_sheet_xlsx::write_over(now, &file.known.wb, file, &file.known.names, format, &|| *moved, &|sheet| {
                    file.known.moves(d, sheet)
                });
                let (bytes, names) = written.map_err(other)?;
                (Arc::new(bytes), names)
            }
        };
        if let Some(names) = names {
            let known = Known { names, wb: d.wb.clone(), version: d.kdm().map(SheetSession::version), lines: lines_of(d.kdm()) };
            self.source.borrow_mut().give(format, bytes.clone(), known);
        }
        Ok(Some(bytes.to_vec()))
    }

    /// Whether the file holds the workbook `d` as it is: a save writes the file's own bytes.
    pub fn holds(&self, d: &DocState) -> bool {
        self.settle();
        self.source.borrow().file().is_some_and(|file| kition_sheet_xlsx::unchanged(&file.known.wb, &d.wb))
    }

    /// What kind of Excel file it is (`"xlsm"`); `None` where there is none.
    pub fn format(&self) -> Option<String> {
        self.source.borrow().file().map(|file| file.format.to_string())
    }

    /// `wb`, a new workbook made from the one of this file, as the Excel file `path` names: the
    /// sheets, charts and pictures that are the same are the file's.
    pub fn new_from(&self, wb: &Workbook, path: &str) -> Result<Vec<u8>> {
        let source = self.source.borrow();
        let (Some(file), Some(format)) = (source.file(), crate::io::excel_format(path)) else { return crate::io::save_bytes(wb, path) };
        kition_sheet_xlsx::write_from(wb, &file.known.wb, file, &file.known.names, format).map_err(other)
    }

    /// The bytes last written reached the file.
    pub fn saved(&mut self) {
        self.source.get_mut().saved();
    }
}

/// The rows and columns of the sheets as `kdm` has them; none are known without it.
fn lines_of(kdm: Option<&SheetSession>) -> OnceCell<Lines> {
    kdm.map(|kdm| OnceCell::from(kdm.lines().into_iter().map(Some).collect::<Lines>())).unwrap_or_default()
}

/// Whether two cells are the same but for the result of their formula, which hangs on the day and on what hid
/// the rows it reads.
fn alike(a: &Cell, b: &Cell) -> bool {
    let Cell { value, formula, style, rich } = a;
    (formula.is_some() || *value == b.value) && (formula, style, rich) == (&b.formula, &b.style, &b.rich)
}

/// The rows and columns `lines` of the sheets of `wb`, of those that are the same in `file`.
fn in_place(lines: OnceCell<Lines>, wb: &Workbook, file: &Workbook) -> Lines {
    // The file does not say what hid a row ([`file_content`]).
    let line = |(at, line): (&u32, &LineInfo)| (*at, LineInfo { filtered: false, ..*line });
    let rows = |a: &Sheet, b: &Sheet| a.rows.iter().map(line).eq(b.rows.iter().map(line));
    let cells =
        |a: &Sheet, b: &Sheet| a.cells.len() == b.cells.len() && a.cells.iter().zip(b.cells.iter()).all(|(a, b)| a.0 == b.0 && alike(a.1, b.1));
    let same = |a: &Sheet, b: &Sheet| a.sheet_id == b.sheet_id && cells(a, b) && rows(a, b) && a.cols == b.cols && a.merges == b.merges;
    let stays = |at: usize| wb.sheets.get(at).zip(file.sheets.get(at)).is_some_and(|(a, b)| Arc::ptr_eq(a, b) || same(a, b));
    lines.into_inner().unwrap_or_default().into_iter().enumerate().map(|(at, lines)| lines.filter(|_| stays(at))).collect()
}

fn other(error: impl std::fmt::Display) -> EngineError {
    EngineError::Other(error.to_string())
}

/// Whether `now` has the object ids that `file`, the workbook its file reads as, gets in a KDM state
/// made of it, as whoever opens the file makes one. A drawing gets another each time the file is
/// read, so which it has says nothing.
fn as_read(now: &Workbook, file: &Workbook, ids: WithIds) -> bool {
    let read = SheetSession::create(file).ok().and_then(|made| ids(file, Some(&made)).ok());
    read.is_some_and(|read| {
        read.identities.names == now.identities.names
            && read.sheets.len() == now.sheets.len()
            && read.sheets.iter().zip(&now.sheets).all(|(a, b)| {
                let (a, b) = (&a.identities, &b.identities);
                a.drawings.keys().eq(b.drawings.keys()) && *a == SheetIdentities { drawings: a.drawings.clone(), ..b.clone() }
            })
    })
}

/// `wb`, read from a file, as a KDM state made of it gives it back.
fn through_a_kdm_state(wb: &Workbook) -> Option<Workbook> {
    let made = SheetSession::create(wb).ok()?;
    let mut read = SheetSession::open_snapshot(&made.snapshot().ok()?, made.blobs().clone()).ok()?;
    read.restore_file_view(wb);
    Some(read.workbook().clone())
}
