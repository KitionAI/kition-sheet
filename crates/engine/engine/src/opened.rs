//! The Excel file an open workbook was read from or last written to, kept in memory so that a save
//! writes what nobody changed as that file has it ([`kition_sheet_xlsx::write_over`]): the very bytes
//! of the sheets, charts and pictures no one touched, with what this kit does not read. It is no part
//! of the workbook, and a KDM state has none of it.

use std::cell::{LazyCell, RefCell};
use std::sync::Arc;

use kdm_model::SheetSession;
use kdm_model::kition_kit::kdm::Version;
use kition_office_core::original::Source;
use kition_sheet_model::{SheetIdentities, Workbook};
use kition_sheet_xlsx::Names;

use crate::{DocState, EngineError, Result};

/// Gives a workbook with the ids its objects have in the KDM state that holds it.
pub type WithIds = fn(&Workbook, Option<&SheetSession>) -> Result<Workbook>;

/// What is known of the file: what it calls its parts, the workbook as it reads, and the version of
/// the KDM state that then held it (`None` where there was none yet).
#[derive(Clone, Debug)]
struct Known {
    names: Names,
    wb: Arc<Workbook>,
    version: Option<Version>,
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
        Opened { source: RefCell::new(Source::read(&format, bytes.to_vec(), Known { names, wb, version: None })), stored: RefCell::default() }
    }

    /// The same file for a workbook whose KDM state holds it at `version`.
    #[must_use]
    pub fn at(self, version: Option<Version>) -> Self {
        let mut source = self.source.take();
        if let Some(file) = source.file() {
            let known = Known { version, ..file.known.clone() };
            source = Source::read(&file.format, file.bytes.clone(), known);
        }
        Opened { source: RefCell::new(source), ..self }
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
        let is = if kdm_model::normalize(&read) == kdm_model::normalize(&stored) { Some(stored) } else { through_a_kdm_state(&read).map(Arc::new) };
        let settled = is.map(|is| self.numbered_as(&is)).unwrap_or_default();
        self.source.replace(settled.source.into_inner());
    }

    /// The same file for `is`, the workbook it reads as under other numbers for its sheets and what
    /// is on them. Empty when the two cannot be told to hold the same things.
    #[must_use]
    pub fn numbered_as(&self, is: &Arc<Workbook>) -> Self {
        let source = self.source.borrow();
        let Some(file) = source.file() else { return Opened::default() };
        let Some(names) = file.known.names.clone().numbered_as(&file.known.wb, is) else { return Opened::default() };
        let known = Known { names, wb: is.clone(), version: file.known.version.clone() };
        Opened { source: RefCell::new(Source::read(&file.format, file.bytes.clone(), known)), stored: RefCell::default() }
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
                let written = kition_sheet_xlsx::write_over(now, &file.known.wb, file, &file.known.names, format, &|| *moved);
                let (bytes, names) = written.map_err(other)?;
                (Arc::new(bytes), names)
            }
        };
        if let Some(names) = names {
            let known = Known { names, wb: d.wb.clone(), version: d.kdm().map(SheetSession::version) };
            self.source.borrow_mut().give(format, bytes.clone(), known);
        }
        Ok(Some(bytes.to_vec()))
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
