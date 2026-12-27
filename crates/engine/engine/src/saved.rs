//! Whether an open workbook has changes its file does not (engine contract E4).
//!
//! The rules are those of kition-kit's `SavedState`, which compares KDM states. They are told by the
//! workbook here: an undo leaves the empty cells and lines an edit made ahead in the KDM state
//! (`SheetSession::record`), and a KDM state has no results, which a file in manual calculation keeps.
//! A change of the workbook makes another one ([`Arc`]), so it need not be told; a step taken back does
//! too, and is compared with the file once ([`DocState::stepped`]), whatever the two share left out
//! ([`kdm_model::same_content`]). What it knows of the saves is the same: `given`, `given_before`,
//! `superseded` and `repeated`.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use kition_sheet_model::Workbook;

use crate::DocState;

/// The saves of a workbook that are not known to have reached its file.
#[derive(Clone, Debug, Default)]
pub(crate) struct Saves {
    /// The workbook whose bytes a save gave, until the host says whether they reached the file. It
    /// says neither when the workbook changed while they were written: the file may then hold this
    /// one, or what it held.
    given: RefCell<Option<Arc<Workbook>>>,
    /// The one whose bytes a save gave before the file was read again, until the host says whether
    /// they reached it: they are then what it holds.
    given_before: RefCell<Option<Arc<Workbook>>>,
    /// Bytes of another workbook than the file's were given before those of `given` and the host said
    /// nothing of them: the file may hold them, whatever becomes of the later ones, until a save is
    /// marked.
    superseded: Cell<bool>,
    /// The same of bytes of what the file holds: they say nothing while it holds that, and may yet be
    /// written over another file read in its place.
    repeated: Cell<bool>,
    /// The workbook is the one that the file held, while the file may hold another one.
    in_question: bool,
}

impl Saves {
    /// The bytes of the save the host answers for.
    fn answered(&mut self) -> Option<Arc<Workbook>> {
        self.given.take().or_else(|| self.given_before.take())
    }

    /// Whether the file holds `file`, whatever becomes of the bytes the host said nothing of: they are
    /// those of `file` itself, or there are none.
    fn known(&self, file: &Workbook) -> bool {
        let same = |given: &RefCell<Option<Arc<Workbook>>>| given.borrow().as_ref().is_none_or(|given| kdm_model::same_content(given, file));
        !self.superseded.get() && same(&self.given) && same(&self.given_before)
    }
}

impl DocState {
    /// Whether the workbook has changes its file does not.
    pub fn is_dirty(&self) -> bool {
        !Arc::ptr_eq(&self.wb, &self.saved) || self.saves.in_question
    }

    /// A save gave the host the bytes of the workbook as it is now.
    pub fn gave(&self) {
        let earlier = self.saves.given.replace(Some(self.wb.clone())).or_else(|| self.saves.given_before.take());
        if let Some(earlier) = earlier {
            let kind = if kdm_model::same_content(&earlier, &self.saved) { &self.saves.repeated } else { &self.saves.superseded };
            kind.set(true);
        }
    }

    /// The bytes given last are in the file. The workbook may have changed since.
    pub fn mark_saved(&mut self) {
        let given = self.saves.answered();
        match given {
            Some(given) => {
                self.saves.superseded.set(false);
                self.saves.repeated.set(false);
                self.saved = given;
                self.stepped();
            }
            None => self.is_the_file(),
        }
        self.opened.saved();
    }

    /// The bytes given last did not reach the file, which holds what it held before them. A workbook
    /// that a step brought back to that while they were written is saved now.
    pub fn save_dropped(&mut self) {
        self.saves.answered();
        self.saves.in_question &= self.saves.superseded.get();
    }

    /// The workbook is what its file, read again, holds; with more than that where `file`, what the file
    /// holds then, is given. The answer to a save under way is still about the bytes it gave: until it
    /// comes, they may yet be written over what was read, and so may those of a save before it.
    pub(crate) fn read_again(&mut self, file: Option<Arc<Workbook>>) {
        let (given, superseded, repeated) = (self.saves.answered(), self.saves.superseded.get(), self.saves.repeated.get());
        let more = file.is_some();
        let file = file.unwrap_or_else(|| self.wb.clone());
        let another = repeated && !kdm_model::same_content(&file, &self.saved);
        self.saved = file;
        self.saves = Saves::default();
        self.saves.given_before.replace(given);
        self.saves.superseded.set(superseded || another);
        self.saves.repeated.set(repeated && !another);
        self.saves.in_question = !more && !self.saves.known(&self.saved);
    }

    /// The file holds the workbook, and nothing else is known to have been written.
    fn is_the_file(&mut self) {
        self.saved = self.wb.clone();
        self.saves = Saves::default();
    }

    /// An undo or a redo was made, or somebody answered for an edit made live. Nothing is unsaved when
    /// the workbook is again what the file holds, whoever's step it was.
    pub(crate) fn stepped(&mut self) {
        let is_the_file = kdm_model::same_content(&self.wb, &self.saved);
        if is_the_file {
            self.saved = self.wb.clone();
        }
        self.saves.in_question = is_the_file && !self.saves.known(&self.saved);
    }

    /// Changes in the workbook what no file of it says otherwise after (the sheet in view, a zoom, a
    /// comment writer's id): it stays saved, or unsaved, as it was.
    pub(crate) fn beside_the_file(&mut self, change: impl FnOnce(&mut Workbook)) {
        let was = self.wb.clone();
        change(Arc::make_mut(&mut self.wb));
        let given = self.saves.given.get_mut().iter_mut().chain(self.saves.given_before.get_mut());
        for held in std::iter::once(&mut self.saved).chain(given) {
            if Arc::ptr_eq(held, &was) {
                *held = self.wb.clone();
            }
        }
    }
}
