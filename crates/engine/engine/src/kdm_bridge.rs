//! The command bridge to each workbook's KDM state (Kition phase 3f, Task 2), the design of
//! Kition Slide's, Film's and Photo's.
//!
//! A document's KDM state ([`kdm_model::SheetSession`]) is its shared source of truth;
//! [`DocState::wb`] is the engine's own view of it. Commands run exactly as before on the
//! in-memory [`Workbook`]; at the end of every [`Session::execute`] (a command run by another
//! included) the bridge writes what changed since the KDM state last saw it ([`Link::synced`]) as
//! one transaction, with the structural edits the command logged
//! ([`DocState::take_structural_edits`]: taken after every command, so each edit's sheet index is
//! the workbook's as the command left it). An undoable command's commands are part of its one
//! undo step ([`Session::execute`]); their transactions are counted for it ([`Link::pending`])
//! and given to the step it pushes, found by a push counter ([`Link::pushed`], not the stack's
//! length: at the limit a push drops the oldest step). A change that pushed no step (view state,
//! `formula.calculateNow`, the watch list) is written as the system's: never an undo step, and
//! the redo steps survive. So is all the host writes for itself (`origin: "system"`): it is
//! nobody's step (KitModel M12a), and a person's undo leaves it. The panic guard's rollback after
//! commands that already wrote is written too, as part of the step below it.
//!
//! Undo is per person: each history step remembers how many KDM state undo steps it took
//! ([`crate::HistoryEntry::steps`]); undo and redo step the KDM state that many times and take the
//! KDM state's result (with every collaborator's edit since, recalculated: formula results are
//! derived) as the workbook, not the engine's own snapshot; the active sheet follows the
//! snapshot's by name. The selection, each sheet's remembered selection, the clipboard, the edit
//! mode, the active sheet, and each sheet's zoom, active cell and scroll position are this
//! person's own: never written ([`kdm_model::Known`] keeps them across the KDM state's reads).
//! After an import the selection follows its sheet and its rows and columns by object (a row
//! inserted above moves it down; a deleted one leaves it on the line now in its place), and each
//! sheet's remembered selection follows its sheet ([`DocState::follow_kdm`]).
//!
//! A KDM state that refuses a write or an undo is left ([`Session::kdm_resets`]): the document keeps
//! working from its own history snapshots, and the next edit makes a fresh KDM state.

use std::collections::HashMap;
use std::sync::Arc;

use kdm_model::SheetSession;
use kdm_model::kition_kit::comments::Role;
use kdm_model::kition_kit::kdm::asset::AssetRef;
use kdm_model::kition_kit::kdm::{ObjectId, Origin, UndoScope, Version};
use kdm_model::kition_kit::session::{Damage, MemoryBlobs};
use kition_sheet_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};
use kition_sheet_model::{CellPicture, Comment, CommentInfo, LostThread, StructuralEdit, Workbook};

use crate::opened::Opened;
use crate::{DocState, EngineError, HistoryEntry, Result, Selection, Session};

/// The origin of the local person's commands (used when nothing else was set with
/// [`Session::execute_as`]/[`Session::set_origin`]).
pub fn local_person() -> Origin {
    Origin::person("person:local")
}

fn kdm_error(error: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("workbook KDM state: {error}"))
}

fn no_kdm_state() -> EngineError {
    EngineError::Other("the workbook has no KDM state and none could be made".into())
}

/// One document's bridge state.
#[derive(Debug)]
pub struct Link {
    /// The KDM state, made lazily (the first edit or passthrough); `None` again after a reset.
    pub(crate) kdm: Option<SheetSession>,
    /// The version of a KDM state made here, before anything was written to it.
    pub(crate) made: Option<Version>,
    /// The objects of the sheets the workbook had when that KDM state was made, in their order.
    first_sheets: Vec<ObjectId>,
    /// The workbook as last written to (or read from) the KDM state.
    pub(crate) synced: Arc<Workbook>,
    pub(crate) resets: u64,
    /// How many times the objects that tell the sheets apart were lost: the document left its KDM state, or changed,
    /// was undone or redone while none could be made.
    lost: u64,
    /// How many undo steps [`DocState::push_undo`] ever pushed (only grows).
    pub(crate) pushed: u64,
    /// [`Link::pushed`] when the bridge last looked.
    pub(crate) mark: u64,
    /// KDM state steps the commands an undoable command ran have written: they belong to the step
    /// it pushes when it ends.
    pub(crate) pending: u32,
}

impl Link {
    pub(crate) fn new(wb: &Arc<Workbook>) -> Self {
        Self { kdm: None, made: None, first_sheets: Vec::new(), synced: wb.clone(), resets: 0, lost: 0, pushed: 0, mark: 0, pending: 0 }
    }
}

/// A sheet of the workbook as it stood once, to be told from the others by [`DocState::marked_sheet`] whatever
/// it is called and wherever it stands by then.
#[derive(Clone, Debug, Default)]
pub(crate) struct SheetMark {
    index: usize,
    /// Its object, where the workbook had a KDM state then.
    object: Option<ObjectId>,
    /// [`Link::lost`] then.
    lost: u64,
}

/// Where the selection was, by object, before an import: the sheets' objects, the active sheet,
/// and its row and column objects.
pub(crate) struct Place {
    sheets: Vec<ObjectId>,
    active: usize,
    rows: Vec<ObjectId>,
    cols: Vec<ObjectId>,
}

/// Refuses a file that would lack `missing` pictures and kept parts.
fn lacks(missing: usize) -> Result<()> {
    if missing == 0 {
        return Ok(());
    }
    Err(EngineError::Other(format!(
        "This workbook is missing {missing} of its pictures and kept parts, which have not loaded, so no file was written: it would lack them. In the editor, try again once they show."
    )))
}

impl DocState {
    /// The document's KDM state, if it has made one.
    pub fn kdm(&self) -> Option<&SheetSession> {
        self.link.kdm.as_ref()
    }

    /// Marks the sheet at `index`.
    pub(crate) fn mark_sheet(&self, index: usize) -> SheetMark {
        let object = self.kdm().and_then(|kdm| kdm.model().ids().sheets.get(index)).map(|sheet| sheet.object.clone());
        SheetMark { index, object, lost: self.link.lost }
    }

    /// Where the marked sheet stands now; `None` when the workbook has it no more, or when nothing tells it from
    /// the others any longer: its number does not, as a new sheet gets that of the last one deleted. A KDM state is
    /// made for the first change, so while there is none the workbook is as it was marked.
    pub(crate) fn marked_sheet(&self, mark: &SheetMark) -> Option<usize> {
        if mark.lost != self.link.lost {
            return None;
        }
        let Some(kdm) = self.kdm() else { return Some(mark.index) };
        kdm.model().ids().sheet_of(mark.object.as_ref().or_else(|| self.link.first_sheets.get(mark.index))?)
    }

    /// Whether the KDM state was written to since it was at `version`; without one, since it was made.
    pub(crate) fn edited_since(&self, version: Option<&Version>) -> bool {
        self.kdm().is_some_and(|kdm| {
            let now = kdm.version();
            version != Some(&now) && self.link.made.as_ref() != Some(&now)
        })
    }

    /// The workbook as a file of it holds it: naming the document its KDM state is of, so the file
    /// opened in another workspace is the same document (kit-data sheet.md Q5).
    pub fn file_workbook(&self) -> Workbook {
        let mut wb = (*self.wb).clone();
        if let Some(kdm) = self.kdm() {
            wb.identities.document = Some(kdm.doc_id().to_string());
        }
        wb
    }

    /// How many of the pictures and kept parts the KDM state names are not here: the host's store has
    /// not given them (Q6).
    pub fn missing_assets(&self) -> usize {
        self.kdm().map_or(0, |kdm| kdm.assets().iter().filter(|(_, have)| !have).count())
    }

    /// Whether the workbook has every picture and kept part it names: refused, with how many are
    /// missing, when it does not.
    pub fn holds_its_assets(&self) -> Result<()> {
        lacks(self.missing_assets())
    }

    /// Whether a picture or a print of `shown` (sheets by index, and the cells of them it shows) can
    /// be made now: refused, with how many are missing, while one of the pictures there is.
    pub fn shows_its_pictures(&self, shown: &[(usize, RangeRef)]) -> Result<()> {
        if self.missing_assets() == 0 {
            return Ok(());
        }
        let missing = shown.iter().filter_map(|(index, range)| Some((self.wb.sheet(*index)?, range))).map(|(sheet, range)| {
            let there = |anchor: &kition_sheet_model::Anchor| crate::cmd::print::anchored_range(sheet, anchor).intersects(range);
            let shows = |anchor: &kition_sheet_model::Anchor| crate::cmd::print::picture_range(sheet, anchor).intersects(range);
            sheet.images.iter().filter(|image| image.data.is_empty() && shows(&image.anchor)).count()
                + sheet.cell_pictures.iter().filter(|(cell, picture)| picture.data.is_empty() && range.contains(**cell)).count()
                + sheet.diagrams.iter().filter(|d| d.drawing_parts.iter().any(|part| part.data.is_empty()) && there(&d.anchor)).count()
        });
        lacks(missing.sum())
    }

    /// `picture` with its bytes when they came after it was read or copied without them.
    pub fn arrived(&self, picture: &Arc<CellPicture>) -> Arc<CellPicture> {
        let hash = picture.awaited.as_ref().filter(|_| picture.data.is_empty()).and_then(AssetRef::hash);
        match hash.and_then(|hash| self.kdm()?.asset(hash)) {
            Some(bytes) => Arc::new(picture.arrived(bytes.into())),
            None => picture.clone(),
        }
    }

    /// `kdm`'s workbook, clean.
    fn of_kdm_state(kdm: SheetSession, title: String) -> Self {
        let mut st = Self::calculated(kdm.workbook().clone(), None, title);
        st.link.kdm = Some(kdm);
        st
    }

    /// A `.ksheet` file's workbook with its KDM state and what else the file holds.
    pub(crate) fn of_ksheet(bytes: &[u8], title: String) -> Result<Self> {
        let file = kdm_model::ksheet::open_file(bytes).map_err(kdm_error)?;
        let mut kdm = SheetSession::open_snapshot(&file.content, MemoryBlobs::default()).map_err(kdm_error)?;
        if let Some(held) = &file.held {
            kdm.keep_results(held);
        }
        let mut st = Self::of_kdm_state(kdm, title);
        st.ksheet = Some(file.base);
        Ok(st)
    }

    /// Makes a new window on `of`'s workbook the same document when that is a `.ksheet`'s, with what
    /// its file holds. A workbook without a KDM state yet (itself a window just opened) is its
    /// file's document.
    pub(crate) fn share_ksheet(&mut self, of: &DocState) {
        let Some(base) = &of.ksheet else { return };
        let document = of.kdm().map_or_else(|| base.doc_id().to_owned(), |kdm| kdm.doc_id().to_string());
        self.ksheet = Some(base.clone());
        Arc::make_mut(&mut self.wb).identities.document = Some(document);
        self.saved = self.wb.clone();
        self.link.synced = self.wb.clone();
    }

    /// How many times the document left its KDM state (a write or undo the KDM state refused).
    pub fn kdm_resets(&self) -> u64 {
        self.link.resets
    }

    /// Writes what the workbook changed since the KDM state last saw it, at the end of a command
    /// (see the module docs). `captured`: the command ran inside an undoable one, whose step its
    /// writes belong to.
    pub(crate) fn sync_kdm(&mut self, origin: &Origin, captured: bool) {
        let edits = self.take_structural_edits();
        let pushed = self.link.pushed != self.link.mark;
        self.link.mark = self.link.pushed;
        let changed = !Arc::ptr_eq(&self.link.synced, &self.wb);
        if captured {
            if changed && let Some(steps) = self.record_kdm(origin, &edits) {
                self.link.pending = self.link.pending.saturating_add(steps);
            }
            return;
        }
        if !changed && !pushed && self.link.pending == 0 {
            return;
        }
        let pending = std::mem::take(&mut self.link.pending);
        if pushed {
            let steps = if changed { self.record_kdm(origin, &edits).map_or(0, |n| pending.saturating_add(n)) } else { pending };
            if let Some(top) = self.undo.last_mut() {
                top.steps = steps;
            }
        } else if pending == 0 {
            // No undo step: the system's, so it never undoes and the redo steps survive.
            let system = if UndoScope::of(origin.kind).is_none() { origin.clone() } else { Origin::system("view") };
            let _ = self.record_kdm(&system, &edits);
        } else {
            // A command rolled back after the commands it ran had written: those writes and the
            // rollback net nothing, and undo with the step below; they cleared the KDM state's redo
            // steps, so the history's go too.
            let steps = if changed { self.record_kdm(origin, &edits).map_or(0, |n| pending.saturating_add(n)) } else { pending };
            if let Some(top) = self.undo.last_mut() {
                top.steps = top.steps.saturating_add(steps);
            }
            self.redo.retain(|u| Some(u.scope) != UndoScope::of(origin.kind));
        }
        self.trim_kdm();
    }

    /// Writes the workbook on top of the KDM state (made now, baselined on [`Link::synced`], if
    /// there is none) and answers the undo steps that took; `None` when the KDM state refused and
    /// was left.
    fn record_kdm(&mut self, origin: &Origin, edits: &[StructuralEdit]) -> Option<u32> {
        let after = self.wb.clone();
        if self.link.kdm.is_none() {
            match SheetSession::create(&self.link.synced) {
                Ok(kdm) => {
                    self.opened.made(&self.link.synced, &kdm);
                    self.link.made = Some(kdm.version());
                    self.link.first_sheets = kdm.model().ids().sheets.iter().map(|sheet| sheet.object.clone()).collect();
                    self.link.kdm = Some(kdm);
                }
                Err(error) => {
                    log::warn!("the workbook can't be held in a KDM state: {error}");
                    self.link.synced = after;
                    self.link.lost = self.link.lost.saturating_add(1);
                    return Some(0);
                }
            }
        }
        let kdm = self.link.kdm.as_mut()?;
        match kdm.record(origin, &after, edits) {
            Ok(steps) => {
                // A picture this edit brought may be one other places waited for.
                if kdm.fill_view() {
                    self.wb = Arc::new(kdm.workbook().clone());
                    self.filled(&after);
                }
                self.link.synced = self.wb.clone();
                Some(steps)
            }
            Err(error) => {
                log::warn!("the workbook KDM state refused an edit: {error}");
                self.detach_kdm();
                None
            }
        }
    }

    /// The KDM state, made now from the current workbook if there is none yet (anything not written
    /// yet is written first).
    pub(crate) fn ensure_kdm(&mut self, origin: &Origin) -> Option<&mut SheetSession> {
        self.sync_kdm(origin, false);
        if self.link.kdm.is_none() {
            match SheetSession::create(&self.wb) {
                Ok(kdm) => {
                    self.opened.made(&self.wb, &kdm);
                    self.link.made = Some(kdm.version());
                    self.link.first_sheets = kdm.model().ids().sheets.iter().map(|sheet| sheet.object.clone()).collect();
                    self.link.kdm = Some(kdm);
                    self.link.synced = self.wb.clone();
                }
                Err(error) => {
                    log::warn!("the workbook can't be held in a KDM state: {error}");
                    return None;
                }
            }
        }
        self.link.kdm.as_mut()
    }

    /// Leaves the KDM state: every step's KDM state steps were the dropped KDM state's, and a fresh
    /// one never holds them.
    pub(crate) fn detach_kdm(&mut self) {
        // A `.ksheet` stays its document, with what its file holds.
        if self.ksheet.is_some() {
            self.wb = Arc::new(self.file_workbook());
        }
        self.link.kdm = None;
        self.link.resets = self.link.resets.saturating_add(1);
        self.link.lost = self.link.lost.saturating_add(1);
        self.link.synced = self.wb.clone();
        self.link.pending = 0;
        self.link.mark = self.link.pushed;
        for e in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            e.steps = 0;
        }
    }

    /// In an ordered session each accepted submission, including a group of commands,
    /// is one personal history step. The KDM state owns that boundary.
    pub(crate) fn step_live(&mut self, undo: bool, scope: UndoScope) -> Result<bool> {
        let place = self.place();
        let kdm = self.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
        let (outcome, _) = if undo { kdm.undo_in(scope) } else { kdm.redo_in(scope) }.map_err(kdm_error)?;
        self.follow_kdm(place);
        Ok(outcome.steps() != 0)
    }

    /// Lets the KDM state forget the steps the history can no longer take, and their blobs.
    pub(crate) fn trim_kdm(&mut self) {
        let sum = |v: &[HistoryEntry]| v.iter().map(|e| e.steps as usize).sum::<usize>();
        let undo = sum(&self.undo).saturating_add(self.link.pending as usize);
        let redo = sum(&self.redo);
        if let Some(kdm) = self.link.kdm.as_mut() {
            kdm.retain_steps(undo, redo);
        }
    }

    /// After undo or redo set the workbook to the step's own snapshot: steps the KDM state too
    /// (`steps` times) and takes its view (with every collaborator's edit since) instead, on the
    /// snapshot's active sheet. Without a KDM state the snapshot stays.
    ///
    /// The KDM state passes over a step whose objects are gone since (say an agent deleted the sheet
    /// a person's step edited) and goes on to the one below in the same call (`UndoOutcome`): so
    /// the calls may take back fewer of this step's KDM state steps than they took off the stack, or
    /// reach below it into the scope's next history steps. The history step, now on the other
    /// stack, counts the KDM state steps the calls left there, and the history steps below whose
    /// KDM state steps went with it leave their stack ([`absorb`]). A KDM state with nothing left to
    /// take stays as it is; only a KDM state that refuses is left.
    pub(crate) fn step_kdm(&mut self, steps: u32, undo: bool, scope: UndoScope) {
        if steps > 0
            && let Some(kdm) = self.link.kdm.as_mut()
        {
            let Some((made, beyond)) = take_steps(kdm, steps, undo, scope) else {
                log::warn!("the workbook KDM state refused an undo or redo");
                self.detach_kdm();
                return;
            };
            let (from, to) = if undo { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
            if let Some(e) = to.iter_mut().rev().find(|e| e.scope == scope) {
                e.steps = made;
            }
            absorb(from, scope, beyond);
        }
        if let Some(kdm) = self.link.kdm.as_mut() {
            kdm.keep_results(&self.wb);
            let mut wb = kdm.workbook().clone();
            let active = self.wb.active().and_then(|sheet| wb.sheet_index(&sheet.name));
            if let Some(i) = active
                && i != wb.active_sheet
            {
                wb.active_sheet = i;
                // This person's own: the view remembers it, and nothing is written.
                if let Err(error) = kdm.record(&Origin::system("view"), &wb, &[]) {
                    log::warn!("the workbook KDM state refused the active sheet: {error}");
                }
            }
            self.wb = Arc::new(wb);
        } else {
            // The step's own workbook, whose sheets nothing ties to those that were there until now.
            self.link.lost = self.link.lost.saturating_add(1);
        }
        self.link.synced = self.wb.clone();
        self.link.mark = self.link.pushed;
        self.trim_kdm();
    }

    /// A step under the other scope's later ones: the KDM state undoes (or redoes) the step's
    /// `steps` transactions of `scope` and the workbook becomes its view, with the other scope's
    /// later edits and every collaborator's. `None`, changing nothing, when the KDM state does not
    /// hold them; else the KDM state steps the calls left on the other stack, and how many they
    /// took off beyond this step's (passed over, [`DocState::step_kdm`]), for the caller, which
    /// moves the step to the other stack, gives the steps beyond to [`absorb`], then trims
    /// ([`DocState::trim_kdm`]).
    pub(crate) fn replay_kdm(&mut self, steps: u32, undo: bool, scope: UndoScope) -> Option<(u32, usize)> {
        let kdm = self.link.kdm.as_mut()?;
        let (available, can) = if undo { (kdm.steps().0, kdm.can_undo_in(scope)) } else { (kdm.steps().1, kdm.can_redo_in(scope)) };
        if steps == 0 || !can || usize::try_from(steps).unwrap_or(usize::MAX) > available {
            return None;
        }
        let Some(taken) = take_steps(kdm, steps, undo, scope) else {
            log::warn!("the workbook KDM state refused an undo or redo");
            self.detach_kdm();
            return None;
        };
        let mut wb = kdm.workbook().clone();
        let active = self.wb.active().and_then(|sheet| wb.sheet_index(&sheet.name));
        if let Some(i) = active
            && i != wb.active_sheet
        {
            wb.active_sheet = i;
            // This person's own: the view remembers it, and nothing is written.
            if let Err(error) = kdm.record(&Origin::system("view"), &wb, &[]) {
                log::warn!("the workbook KDM state refused the active sheet: {error}");
            }
        }
        self.wb = Arc::new(wb);
        self.link.synced = self.wb.clone();
        self.link.mark = self.link.pushed;
        Some(taken)
    }

    /// Where the selection is, by object (the KDM state's view is the workbook as of the last sync).
    fn place(&self) -> Option<Place> {
        let ids = self.link.kdm.as_ref()?.model().ids();
        let active = self.wb.active_sheet;
        let sheet = ids.sheets.get(active);
        Some(Place {
            sheets: ids.sheets.iter().map(|s| s.object.clone()).collect(),
            active,
            rows: sheet.map(|s| s.rows.to_vec()).unwrap_or_default(),
            cols: sheet.map(|s| s.cols.to_vec()).unwrap_or_default(),
        })
    }

    /// After an import: the workbook follows the KDM state (its view, recalculated), and the
    /// selection follows its sheet, rows and columns; each sheet's remembered selection follows
    /// its sheet.
    pub(crate) fn follow_kdm(&mut self, before: Option<Place>) {
        let Some(kdm) = self.link.kdm.as_ref() else { return };
        let wb = Arc::new(kdm.workbook().clone());
        let ids = kdm.model().ids();
        if let Some(before) = before {
            let mut memories = vec![Selection::default(); wb.sheets.len()];
            for (i, object) in before.sheets.iter().enumerate() {
                if let (Some(j), Some(sel)) = (ids.sheet_of(object), self.sheet_selections.get(i))
                    && let Some(slot) = memories.get_mut(j)
                {
                    *slot = sel.clone();
                }
            }
            let same_sheet = before.sheets.get(before.active).and_then(|o| ids.sheet_of(o)) == Some(wb.active_sheet);
            match ids.sheets.get(wb.active_sheet) {
                Some(after) if same_sheet => follow_lines(&mut self.selection, (&before.rows, &after.rows), (&before.cols, &after.cols)),
                _ if same_sheet => {}
                _ => self.selection = memories.get(wb.active_sheet).cloned().unwrap_or_default(),
            }
            self.sheet_selections = memories;
        }
        self.wb = wb;
        self.link.synced = self.wb.clone();
        self.calc.rebuild(&self.wb);
        self.revision += 1;
    }
}

/// Undoes (or redoes) `steps` KDM state steps of `scope`: calls the KDM state until the steps it took
/// off its stack (passed over or taken back, `UndoOutcome`) reach `steps`, or it has none left.
/// Answers how many it took back and how many it took off beyond `steps`; `None` when it refused.
fn take_steps(kdm: &mut SheetSession, steps: u32, undo: bool, scope: UndoScope) -> Option<(u32, usize)> {
    let want = steps as usize;
    let (mut consumed, mut made) = (0usize, 0u32);
    while consumed < want {
        let outcome = match if undo { kdm.undo_in(scope) } else { kdm.redo_in(scope) } {
            Ok((outcome, _)) => outcome,
            Err(_) => return None,
        };
        if outcome.steps() == 0 {
            break;
        }
        consumed += outcome.steps();
        made += u32::from(outcome.is_done());
    }
    Some((made, consumed.saturating_sub(want)))
}

/// KDM state steps of `scope` taken off beyond a history step's own (the KDM state passed over its
/// step and went on below): the history steps of `scope` below, from the top, whose KDM state steps
/// went with it leave `stack`, and one only partly taken keeps the rest.
pub(crate) fn absorb(stack: &mut Vec<HistoryEntry>, scope: UndoScope, mut beyond: usize) {
    while beyond > 0 {
        let Some(i) = stack.iter().rposition(|e| e.scope == scope && e.steps > 0) else { break };
        let Some(below) = stack.get(i).map(|e| e.steps as usize) else { break };
        if below <= beyond {
            stack.remove(i);
            beyond -= below;
        } else {
            if let Some(e) = stack.get_mut(i) {
                e.steps -= u32::try_from(beyond).unwrap_or(0);
            }
            beyond = 0;
        }
    }
}

/// How one axis's lines moved: each line object's index before and after.
struct LineMap<'a> {
    before: &'a [ObjectId],
    after: HashMap<&'a ObjectId, usize>,
    /// The last line of `before` still there, with its index before and after.
    last: Option<(usize, usize)>,
    max: u32,
}

impl<'a> LineMap<'a> {
    /// `None` when nothing moved.
    fn new(before: &'a [ObjectId], after: &'a [ObjectId], max: u32) -> Option<Self> {
        if before == after {
            return None;
        }
        let after: HashMap<&ObjectId, usize> = after.iter().enumerate().map(|(i, o)| (o, i)).collect();
        let last = before.iter().enumerate().rev().find_map(|(i, o)| after.get(o).map(|&j| (i, j)));
        Some(Self { before, after, last, max })
    }

    /// Where line `i` is now: its object's index; for a deleted line, the line now in its place
    /// (the next one still there); past the lines that have objects, shifted as the last one was.
    fn map(&self, i: u32) -> u32 {
        let at = i as usize;
        let found = self.before.get(at..).and_then(|rest| rest.iter().find_map(|o| self.after.get(o).copied()));
        let moved = match (found, self.last) {
            (Some(j), _) => j as i64,
            (None, Some((k, j))) => j as i64 + (at as i64 - k as i64),
            (None, None) => at as i64,
        };
        u32::try_from(moved.clamp(0, i64::from(self.max) - 1)).unwrap_or(i)
    }
}

/// Moves `sel` along its rows and columns as an import moved them (`(before, after)` objects).
/// Whole rows and whole columns stay whole.
fn follow_lines(sel: &mut Selection, rows: (&[ObjectId], &[ObjectId]), cols: (&[ObjectId], &[ObjectId])) {
    let rows = LineMap::new(rows.0, rows.1, MAX_ROWS);
    let cols = LineMap::new(cols.0, cols.1, MAX_COLS);
    if rows.is_none() && cols.is_none() {
        return;
    }
    let row = |r: u32| rows.as_ref().map_or(r, |m| m.map(r));
    let col = |c: u32| cols.as_ref().map_or(c, |m| m.map(c));
    let cell = |c: CellRef| CellRef::new(row(c.row), col(c.col));
    sel.active = cell(sel.active);
    sel.anchor = cell(sel.anchor);
    for r in &mut sel.ranges {
        let (r0, r1) = if r.start.row == 0 && r.end.row == MAX_ROWS - 1 { (0, MAX_ROWS - 1) } else { (row(r.start.row), row(r.end.row)) };
        let (c0, c1) = if r.start.col == 0 && r.end.col == MAX_COLS - 1 { (0, MAX_COLS - 1) } else { (col(r.start.col), col(r.end.col)) };
        *r = RangeRef::new(CellRef::new(r0, c0), CellRef::new(r1, c1));
    }
    if sel.ranges.is_empty() {
        sel.ranges.push(RangeRef::cell(sel.active));
    }
    if let Some(last) = sel.ranges.last()
        && !last.contains(sel.active)
    {
        sel.active = last.start;
    }
}

impl Session {
    /// Gives the active workbook's comments back what their file holds no place for (a `mirror`
    /// comments part's writers' and mentioned people's user ids, on opening): `edit` changes the
    /// workbook's comments and answers whether it changed any. Written as one `system` change
    /// labelled `comments` that no undo takes back: every undo and redo snapshot gets the same
    /// edit. Answers whether anything changed.
    pub fn restore_comments(&mut self, edit: impl Fn(&mut Workbook) -> bool) -> Result<bool> {
        let origin = self.origin();
        let st = self.doc_mut()?;
        st.sync_kdm(&origin, false);
        let mut wb = (*st.wb).clone();
        if !edit(&mut wb) {
            return Ok(false);
        }
        for entry in st.undo.iter_mut().chain(st.redo.iter_mut()) {
            edit(Arc::make_mut(&mut entry.wb));
        }
        // The file holds no place for what comes back: a workbook clean before stays clean.
        st.beside_the_file(|held| *held = wb);
        if st.link.kdm.is_some() {
            let edits = st.take_structural_edits();
            let _ = st.record_kdm(&Origin::system("comments"), &edits);
        } else {
            // The KDM state made later is made from what it last saw: with the ids.
            st.link.synced = st.wb.clone();
        }
        Ok(true)
    }

    /// Imports a file difference without replacing this session's KDM state or undo histories. What
    /// the file has no place for (threads without a cell; any comment, for a file whose comments are
    /// not read) stays, as when the file is opened beside the KDM state.
    pub fn reconcile_workbook(&mut self, read: &DocState) -> Result<()> {
        let mut fresh = Workbook::clone(&read.wb);
        let st = self.doc_mut()?;
        let place = st.place();
        let written = st.saved.clone();
        let kdm = st.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
        if read.comments_unread {
            keep_comments(kdm.workbook(), &mut fresh);
        }
        let file =
            if read.plain_text.is_none() && read.ksheet.is_none() { keep_lost_threads(kdm.workbook(), Some(&written), &mut fresh) } else { None };
        let without = file.as_deref().map(|file| InFile::of(file, &fresh));
        kdm.reconcile_file(&fresh).map_err(kdm_error)?;
        st.follow_kdm(place);
        for sheet in &mut Arc::make_mut(&mut st.wb).sheets {
            if let Some(imported) = fresh.sheets.iter().find(|imported| imported.sheet_id == sheet.sheet_id) {
                let sheet = Arc::make_mut(sheet);
                sheet.view_top_left = imported.view_top_left;
                sheet.zoom = imported.zoom;
            }
        }
        st.link.synced = st.wb.clone();
        st.read_again(file, read.opened.bytes().as_ref(), read.password.clone());
        st.opened = read.opened.numbered_as(&without.map_or_else(|| st.wb.clone(), |file| file.within(&st.wb))).at(st.kdm());
        Ok(())
    }

    /// Whose history a step of the running command goes in. `None` for what the host writes for
    /// itself and for an import: nobody undoes those (KitModel M12a).
    pub(crate) fn step_scope(&self) -> Option<UndoScope> {
        UndoScope::of(self.origin().kind)
    }

    /// The undo scope of who runs the next command ([`Session::origin`]): `edit.undo` and
    /// `edit.redo` work in it unless their `scope` parameter names another (engine rule E14a).
    pub fn undo_scope(&self) -> UndoScope {
        UndoScope::of(self.origin().kind).unwrap_or(UndoScope::Person)
    }

    /// Who the running (or next) command acts for: the origin of [`Session::execute_as`], or the
    /// local person.
    pub fn origin(&self) -> Origin {
        self.origin.clone().unwrap_or_else(local_person)
    }

    /// Who the person is (the host's `document.comments`: `me` their principal, `name` their
    /// display name): the writer of the comments they write and the author whose comments alone
    /// they edit. Both empty: no one known.
    pub fn set_comment_identity(&mut self, me: &str, name: &str) {
        self.comment_identity = (!me.is_empty() || !name.is_empty()).then(|| (me.to_owned(), name.to_owned()));
    }

    /// The person may only comment (`true`: a commenter): see [`Session::set_comment_identity`].
    pub fn set_comment_only(&mut self, on: bool) {
        self.comment_only = on;
    }

    /// Whether the host keeps attachments: see `Session::no_assets`.
    pub fn set_keeps_assets(&mut self, keeps: bool) {
        self.no_assets = !keeps;
    }

    /// The person may not write comments at all (the comment role `view`).
    pub fn set_comment_view(&mut self, on: bool) {
        self.comment_view = on;
    }

    /// What the person may do with comments ([`Session::set_comment_only`],
    /// [`Session::set_comment_view`]); who acts for them may do no more.
    pub fn comment_role(&self) -> Role {
        match (self.comment_view, self.comment_only) {
            (true, _) => Role::View,
            (false, true) => Role::Comment,
            (false, false) => Role::Edit,
        }
    }

    /// The person's display name (`setCommentName`; empty clears it): a comment whose writer is
    /// only this name is theirs ([`Session::set_comment_identity`] without a name takes it).
    pub fn set_comment_name(&mut self, name: &str) {
        self.comment_name = (!name.trim().is_empty()).then(|| name.to_owned());
    }

    /// Sets who the following commands act for (`None`: the local person); answers the previous
    /// setting, to put back.
    pub fn set_origin(&mut self, origin: Option<Origin>) -> Option<Origin> {
        std::mem::replace(&mut self.origin, origin)
    }

    /// Whether an undoable command is running (the commands it runs are part of its step).
    pub(crate) fn capturing(&self) -> bool {
        self.capturing
    }

    /// [`Session::execute`] as `origin` (a person, an agent): the KDM state records the edit as
    /// theirs, and it undoes as this KDM state's own step.
    pub fn execute_as(&mut self, id: &str, params: serde_json::Value, origin: &Origin) -> Result<serde_json::Value> {
        let previous = self.set_origin(Some(origin.clone()));
        let r = self.execute(id, params);
        self.set_origin(previous);
        r
    }

    /// After a command: replicates every document's changes. A KDM state whose write panicked is
    /// left (a reset), never the session.
    pub(crate) fn sync_all_kdm(&mut self, captured: bool) {
        let origin = self.origin();
        for st in &mut self.docs {
            let synced = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| st.sync_kdm(&origin, captured)));
            if synced.is_err() {
                st.detach_kdm();
            }
        }
    }

    /// The active document's KDM state, if it has made one (never makes one).
    pub fn kdm(&self) -> Option<&SheetSession> {
        self.active()?.kdm()
    }

    /// How many times the active document left its KDM state. Hosts watch this: the next edit's
    /// fresh KDM state is a new KDM document collaborators must join from its snapshot.
    pub fn kdm_resets(&self) -> u64 {
        self.active().map_or(0, DocState::kdm_resets)
    }

    /// The active document's KDM identity, `None` before it has made a KDM state.
    pub fn doc_id(&self) -> Option<String> {
        Some(self.kdm()?.doc_id().to_string())
    }

    fn active_kdm(&mut self) -> Result<&mut SheetSession> {
        let origin = self.origin();
        self.doc_mut()?.ensure_kdm(&origin).ok_or_else(no_kdm_state)
    }

    /// The active document's KDM state version.
    pub fn version(&mut self) -> Result<Version> {
        Ok(self.active_kdm()?.version())
    }

    /// The active document's KDM state as a snapshot, for a peer ([`Session::open_snapshot`]).
    pub fn snapshot(&mut self) -> Result<Vec<u8>> {
        self.active_kdm()?.snapshot().map_err(kdm_error)
    }

    /// SHA-256 of the active document's replicated state: equal on KDM states that converged.
    pub fn state_hash(&mut self) -> Result<String> {
        self.active_kdm()?.state_hash().map_err(kdm_error)
    }

    /// The active document's changes since `since` (`Version::empty()` for all of them).
    pub fn export_changes(&mut self, since: &Version) -> Result<Vec<u8>> {
        self.active_kdm()?.export_changes(since).map_err(kdm_error)
    }

    /// Every blob the active document's KDM state references or can still bring back.
    pub fn blobs(&mut self) -> Result<MemoryBlobs> {
        Ok(self.active_kdm()?.blobs().clone())
    }

    /// Adds a peer's blobs (before importing its changes): kept until the next import.
    pub fn add_blobs(&mut self, blobs: &MemoryBlobs) -> Result<()> {
        let origin = self.origin();
        let st = self.doc_mut()?;
        st.ensure_kdm(&origin).ok_or_else(no_kdm_state)?;
        let place = st.place();
        let kdm = st.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
        kdm.add_blobs(blobs);
        let mut was = st.wb.clone();
        // A view left stale by changes that arrived before their blobs follows the KDM state now.
        if kdm.view_stale() && kdm.retry_view().unwrap_or(false) {
            st.follow_kdm(place);
            was = st.wb.clone();
        } else if kdm.fill_view() {
            st.follow_kdm(place);
        }
        st.filled(&was);
        Ok(())
    }

    /// The assets the active document's KDM state references, each with whether this session has
    /// its bytes (kit-data sheet.md Q6: the editor puts what it has into the host's asset store
    /// and fetches what it lacks).
    pub fn assets(&mut self) -> Result<Vec<(String, bool)>> {
        Ok(self.active_kdm()?.assets())
    }

    /// The bytes of the asset `hash`, if this session has them.
    pub fn asset(&mut self, hash: &str) -> Result<Option<std::sync::Arc<[u8]>>> {
        Ok(self.active_kdm()?.asset(hash))
    }

    /// Adds asset bytes from the host's store; the workbook shows the pictures they fill.
    pub fn add_assets(&mut self, assets: &MemoryBlobs) -> Result<bool> {
        let origin = self.origin();
        let st = self.doc_mut()?;
        st.ensure_kdm(&origin).ok_or_else(no_kdm_state)?;
        let place = st.place();
        let kdm = st.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
        let filled = kdm.add_assets(assets).map_err(kdm_error)?;
        let was = st.wb.clone();
        if filled {
            st.follow_kdm(place);
        }
        st.filled(&was);
        Ok(filled)
    }

    /// The blobs a peer at `since` needs (`Version::empty()`: every blob the current state
    /// references), so a live change ships only its own pictures.
    pub fn blobs_since(&mut self, since: &Version) -> Result<MemoryBlobs> {
        Ok(MemoryBlobs(self.active_kdm()?.blobs_since(since).into_iter().collect()))
    }

    /// Imports a collaborator's (or stored) changes into the active document's KDM state (their
    /// blobs added first, [`Session::add_blobs`]). Local edits not written yet are written first.
    /// The workbook (recalculated) and the selection follow the KDM state; one whose view could not
    /// be loaded from it leaves it (a reset) rather than diff against it later.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        let origin = self.origin();
        let st = self.doc_mut()?;
        st.ensure_kdm(&origin).ok_or_else(no_kdm_state)?;
        let place = st.place();
        let kdm = st.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
        let (before, received) = (kdm.version(), kdm.received());
        let result = kdm.import_changes(bytes);
        let changed = kdm.version() != before;
        // The answer to this person's own edits: the workbook may be what it was.
        let answered = kdm.is_live() && kdm.received() == received;
        let follow = result.is_ok() || kdm.view_loaded();
        if changed && follow {
            st.follow_kdm(place);
            let mut canonical = (*st.wb).clone();
            if kition_sheet_xlsx::normalize_file_units(&mut canonical) {
                st.wb = std::sync::Arc::new(canonical);
                st.sync_kdm(&Origin::system("file units"), false);
            }
            if answered {
                st.stepped();
            }
        } else if changed && kdm.view_stale() && kdm.missing_blobs() {
            // The changes reference blobs still on their way: the KDM state keeps them and the view
            // stays as it was until `add_blobs` brings what it lacks (architecture section 16,
            // "missing blobs arrive late without corrupting the document").
            st.trim_kdm();
            return Ok(Damage::None);
        } else if changed {
            st.detach_kdm();
        }
        st.trim_kdm();
        result.map_err(kdm_error)
    }

    /// Takes a draft's changes (made on a KDM state forked from this one, `mergeChanges`) into the
    /// active workbook as one undo step of the person who accepts it, even when `origin` is an
    /// agent's (KitModel M12a: the KDM state records it in the person's history too), as a command's
    /// edit is: local edits not written yet are written first, the workbook (recalculated) and its
    /// selection follow the KDM state, and one Undo takes the whole draft back. Add the draft's blobs
    /// first ([`Session::add_blobs`]). A refused merge changes nothing. Answers the undo scope of
    /// the step (`None`: the draft changed nothing) and the damage.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        self.take_in("Merge Draft", |kdm| kdm.merge_changes(bytes, origin))
    }

    /// Writes the state a snapshot holds (a checkpoint of this workbook, `kdmState/restore`) over
    /// the active workbook by object id, as one undo step of `origin`'s scope, taken in as a
    /// merged draft is ([`Session::merge_changes`]). Nothing changes when the states are equal.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage> {
        self.take_in("Restore Version", |kdm| kdm.restore_state(snapshot, origin)).map(|(_, damage)| damage)
    }

    /// One transaction `write` makes on the active workbook's KDM state, taken into the workbook as
    /// a command's step: the workbook follows the KDM state, and the history gets the step (its undo
    /// steps the KDM state's) when the transaction is one.
    fn take_in(
        &mut self,
        label: &str,
        write: impl FnOnce(&mut SheetSession) -> kdm_model::kition_kit::session::Result<(Option<UndoScope>, Damage)>,
    ) -> Result<(Option<UndoScope>, Damage)> {
        let now = self.origin();
        let st = self.doc_mut()?;
        st.sync_kdm(&now, false);
        st.ensure_kdm(&now).ok_or_else(no_kdm_state)?;
        let place = st.place();
        let (before, selection) = (st.wb.clone(), st.selection.clone());
        let kdm = st.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
        let version = kdm.version();
        let result = write(kdm);
        let changed = kdm.version() != version;
        let follow = changed && (result.is_ok() || kdm.view_loaded());
        if follow {
            st.follow_kdm(place);
        } else if changed {
            st.detach_kdm();
        }
        // The step goes in the scope the KDM state recorded it in (a merged draft: the person's,
        // even when an agent made it).
        if follow && let Ok((Some(scope), _)) = &result {
            st.push_undo(HistoryEntry { label: label.to_owned(), wb: before, selection, steps: 1, scope: *scope });
            // The step is written already: the bridge has nothing of it left to record.
            st.link.mark = st.link.pushed;
        }
        st.trim_kdm();
        result.map_err(kdm_error)
    }

    /// A title no open untitled workbook has (`BookN`).
    fn next_untitled(&self) -> String {
        let n = (1..).find(|n| !self.docs.iter().any(|d| d.title == format!("Book{n}") && d.path.is_none())).unwrap_or(1);
        format!("Book{n}")
    }

    /// Opens another KDM state's snapshot (with the blobs it references) as a new document, a
    /// KDM state of the same KDM document under a fresh actor, and makes it active: clean, with an
    /// empty history.
    pub fn open_snapshot(&mut self, bytes: &[u8], blobs: MemoryBlobs) -> Result<usize> {
        let kdm = SheetSession::open_snapshot(bytes, blobs).map_err(kdm_error)?;
        let title = self.next_untitled();
        Ok(self.add_document(DocState::of_kdm_state(kdm, title)))
    }

    /// Opens a `.ksheet` file (Kition Sheet's own, kit-data sheet.md Q1): its content is the
    /// KDM state, so the workbook is the same document with the same ids. Opens clean.
    pub fn open_ksheet(&mut self, bytes: &[u8]) -> Result<usize> {
        let st = DocState::of_ksheet(bytes, self.next_untitled())?;
        Ok(self.add_document(st))
    }

    /// The active workbook's `.ksheet` file: its KDM state's content (made now if there is none
    /// yet), without row and column history, with the entries of the `.ksheet` it was opened from
    /// that this build does not know (`kdm_model::ksheet::save_file`).
    pub fn ksheet_bytes(&mut self) -> Result<Vec<u8>> {
        self.active_kdm()?;
        let st = self.doc()?;
        let kdm = st.kdm().ok_or_else(no_kdm_state)?;
        kdm_model::ksheet::save_workbook(kdm.kdm_state(), st.ksheet.as_ref(), &st.wb).map_err(kdm_error)
    }

    /// [`Session::open_snapshot`] for a host that keeps a document's KDM state beside its saved
    /// file `name`. The file is what the person saved: when `file` is not empty and the KDM state
    /// does not hold its content (id-blind), the file wins, recorded onto the KDM state as one
    /// `import` transaction (not an undo step) under the KDM state's own identity, so collaborators
    /// get it as ordinary changes. Either way the file's own view state (its active sheet, each
    /// sheet's zoom, active cell and scroll position) is this person's. The document opens clean,
    /// unless a thread that the changed file has on a cell has messages here that the file lacks.
    /// The file wins in the comments too: [`Session::open_with_kdm_state_keeping`] keeps the
    /// KDM state's when the file is unchanged since.
    pub fn open_with_kdm_state(&mut self, name: &str, file: &[u8], snapshot: &[u8], blobs: MemoryBlobs) -> Result<usize> {
        self.open_with_kdm_state_keeping(name, file, snapshot, blobs, false)
    }

    /// [`Session::open_with_kdm_state`], with `file_unchanged` (the frame's `fileUnchanged`): the
    /// file is as it was when the KDM state was stored, so the KDM state is the file's content plus
    /// its comments and is taken as holding the file (its view state from the file, nothing
    /// recorded). A commenter's comments live in the KDM state alone, since a read-only document's
    /// file is never written (Kit UI protocol UI-R7); recording the file would delete them. A
    /// file changed since wins whole, its comments with it; a file imported for its data that the
    /// format could hold comments in (ODS, XLSB, [`crate::io::reads_comments`]) brings its content,
    /// and the KDM state's comments stay. A plain-text file (`.csv`, `.tsv`, [`crate::io::plain_text`])
    /// takes no comment at all (owner 2026-12-18): comments a KDM state stored for it before are
    /// taken out, and the comment commands are refused on it.
    /// A `.ksheet` of another document than the KDM state's is refused, for the caller to open alone.
    pub fn open_with_kdm_state_keeping(
        &mut self,
        name: &str,
        file: &[u8],
        snapshot: &[u8],
        blobs: MemoryBlobs,
        file_unchanged: bool,
    ) -> Result<usize> {
        let (loaded, read, names) = if file.is_empty() {
            Default::default()
        } else {
            let (wb, read, names) = crate::io::open_named(name, file)?;
            (Some(wb), read, names)
        };
        let ksheet = if !file.is_empty() && crate::io::is_ksheet(name, file) {
            Some(kdm_model::ksheet::open_file(file).map_err(kdm_error)?.base)
        } else {
            None
        };
        // The KDM state holds asset references only (Q6): the file's own pictures and parts give
        // their bytes, until the host's asset store answers for the rest.
        let mut blobs = blobs;
        if let Some(wb) = &loaded {
            for (hash, bytes) in kdm_model::assets::of_workbook(wb).0 {
                blobs.0.entry(hash).or_insert(bytes);
            }
        }
        let kdm = SheetSession::open_snapshot(snapshot, blobs).map_err(kdm_error)?;
        // A `.ksheet` of another document than the stored KDM state's (a file copied over this one)
        // is that document: the caller opens it alone. Refused before the session takes either.
        if let Some(base) = &ksheet
            && base.doc_id() != kdm.doc_id().to_string()
        {
            return Err(EngineError::Other(format!("the file is document {}, the stored KDM state {}", base.doc_id(), kdm.doc_id())));
        }
        let title = self.next_untitled();
        let index = self.add_document(DocState::of_kdm_state(kdm, title));
        let plain_text = if file.is_empty() { None } else { crate::io::plain_text(name, file) };
        let st = self.doc_mut()?;
        st.ksheet = ksheet;
        st.plain_text = plain_text;
        st.read = read;
        if let Some(mut wb) = loaded {
            let opened = names.map(|names| Opened::read(file, names, Arc::new(wb.clone()))).unwrap_or_default();
            let kdm = st.link.kdm.as_mut().ok_or_else(no_kdm_state)?;
            // A file imported for its data (ODS, XLSB): the KDM state's comments are the workbook's
            // whatever the file says (data model 7.3), so they go into what it brings.
            if plain_text.is_none() && !crate::io::reads_comments(name, file) {
                keep_comments(kdm.workbook(), &mut wb);
            }
            let file = if plain_text.is_none() && st.ksheet.is_none() { keep_lost_threads(kdm.workbook(), None, &mut wb) } else { None };
            let without = file.as_deref().map(|file| InFile::of(file, &wb));
            let matches = !file_unchanged && file_matches(kdm, name, &wb)?;
            if file_unchanged || matches {
                kdm.restore_file_view(&wb);
                // A plain-text file holds no comment: those a KDM state stored for it before go.
                let comments = |wb: &Workbook| !wb.lost_threads.is_empty() || wb.sheets.iter().any(|sheet| !sheet.comments.is_empty());
                if plain_text.is_some() && comments(kdm.workbook()) {
                    let mut held = kdm.workbook().clone();
                    held.lost_threads.clear();
                    for sheet in held.sheets.iter_mut().filter(|sheet| !sheet.comments.is_empty()) {
                        Arc::make_mut(sheet).comments.clear();
                    }
                    kdm.record(&Origin::system("import"), &held, &[]).map_err(kdm_error)?;
                }
                st.wb = Arc::new(kdm.workbook().clone());
            } else {
                st.calc.recalc_loaded(&mut wb);
                kdm.record(&Origin::system("import"), &wb, &[]).map_err(kdm_error)?;
                st.wb = Arc::new(wb);
            }
            st.calc.rebuild(&st.wb);
            let opened = if file_unchanged {
                opened.beside(&st.wb)
            } else {
                opened.numbered_as(&without.map_or_else(|| st.wb.clone(), |file| file.within(&st.wb)))
            };
            st.opened = opened.at(st.kdm());
            // What was taken from the file is unsaved when its threads have more here.
            st.saved = file.filter(|_| !file_unchanged && !matches).unwrap_or_else(|| st.wb.clone());
            st.link.synced = st.wb.clone();
            st.selection = Selection::at(st.wb.active().map(|s| s.view_active).unwrap_or_default());
            st.sheet_selections.clear();
            st.revision += 1;
        }
        Ok(index)
    }
}

/// `held`'s comments and the persons they name put into `file`, a workbook read from a file that has no
/// place for comments. Such a file does not say which sheet one of its own is, either (Sheet numbers
/// them as they come), so they are told by their names. The comments of a sheet whose name the file has
/// no more, or twice, are on no cell then: nobody deleted what they say, and they are never put on
/// another sheet.
fn keep_comments(held: &Workbook, file: &mut Workbook) {
    file.persons = held.persons.clone();
    for (place, kept) in held.sheets.iter().enumerate().filter(|(_, sheet)| !sheet.comments.is_empty()) {
        let name = kept.name.to_lowercase();
        let mut named = file.sheets.iter_mut().filter(|sheet| sheet.name.to_lowercase() == name);
        if let (Some(sheet), None) = (named.next(), named.next()) {
            Arc::make_mut(sheet).comments = kept.comments.clone();
            continue;
        }
        for (at, comment) in &kept.comments {
            let (label, quote) = crate::cmd::insert::thread_place(held, place, *at, comment);
            let comment = Comment { range: None, threaded: true, ..comment.clone() };
            file.lost_threads.push(LostThread { label, quote, comment });
        }
    }
    file.sort_lost_threads();
}

/// The threads that a file has otherwise than the workbook made of it, which has messages the file lacks
/// ([`keep_lost_threads`]).
struct InFile {
    /// By the places of their sheets.
    threads: Vec<(usize, CellRef, Comment)>,
    /// The ids of the people it names.
    persons: Vec<String>,
}

impl InFile {
    fn of(file: &Workbook, merged: &Workbook) -> Self {
        let sheets = file.sheets.iter().zip(&merged.sheets).enumerate();
        let threads = sheets.flat_map(|(place, (file, merged))| {
            let other = file.comments.iter().filter(|(at, comment)| merged.comments.get(at) != Some(comment));
            other.map(move |(at, comment)| (place, *at, comment.clone()))
        });
        InFile { threads: threads.collect(), persons: file.persons.iter().map(|person| person.id.clone()).collect() }
    }

    /// `wb`, the workbook made of the file as the KDM state numbers it, with the threads as the file has
    /// them: what a save compares the workbook with.
    fn within(self, wb: &Arc<Workbook>) -> Arc<Workbook> {
        let mut wb = Workbook::clone(wb);
        wb.persons.retain(|person| self.persons.contains(&person.id));
        for (place, at, comment) in self.threads {
            if let Some(sheet) = wb.sheets.get_mut(place) {
                Arc::make_mut(sheet).comments.insert(at, comment);
            }
        }
        Arc::new(wb)
    }
}

/// The threads of `held` with messages that `written`, what its file held last, lacks in them, each with
/// these messages: they came from a thread that had lost its cell, and no file has them yet.
fn unwritten<'a>(held: &'a Workbook, written: &Workbook) -> Vec<(LostThread, Vec<Message<'a>>)> {
    let known: HashMap<String, &Comment> =
        written.sheets.iter().flat_map(|sheet| sheet.comments.values()).flat_map(|comment| comment.keys().map(move |key| (key, comment))).collect();
    let mut all = Vec::new();
    for (place, sheet) in held.sheets.iter().enumerate() {
        for (at, comment) in &sheet.comments {
            let Some(before) = comment.keys().find_map(|key| known.get(&key)) else { continue };
            let more: Vec<_> =
                messages(comment).filter(|message| !message.2.id.is_empty() && !messages(before).any(|one| same_message(&one, message))).collect();
            if !more.is_empty() {
                let (label, quote) = crate::cmd::insert::thread_place(held, place, *at, comment);
                all.push((LostThread { label, quote, comment: Comment { range: None, ..comment.clone() } }, more));
            }
        }
    }
    all
}

/// `held`'s threads without a cell put into `file`: only a `.ksheet` has a place for one, so for any
/// other file the KDM state's are the workbook's whatever it says. One that the file has on a cell is
/// there, and gets the messages it has here alone; so does one that got such messages before, which
/// `written`, what the file held last, lacks. Answers what the file holds, when the workbook has such
/// messages now.
fn keep_lost_threads(held: &Workbook, written: Option<&Workbook>, file: &mut Workbook) -> Option<Arc<Workbook>> {
    let lost = held.lost_threads.iter().map(|lost| (lost.clone(), messages(&lost.comment).collect::<Vec<_>>()));
    let kept: Vec<_> = lost.chain(written.map(|written| unwritten(held, written)).unwrap_or_default()).collect();
    if kept.is_empty() {
        return None;
    }
    // The cell each thread of the file is on.
    let mut there: HashMap<String, Option<(usize, CellRef)>> =
        file.lost_threads.iter().flat_map(|lost| lost.comment.keys()).map(|key| (key, None)).collect();
    for (place, sheet) in file.sheets.iter().enumerate() {
        for (at, comment) in &sheet.comments {
            for key in comment.keys() {
                there.entry(key).or_insert(Some((place, *at)));
            }
        }
    }
    let mut own = None;
    for (lost, own_messages) in kept {
        let place = lost.comment.keys().find_map(|key| there.get(&key).copied());
        let Some((sheet, at)) = place.flatten() else {
            if place.is_none() {
                people(held, file, std::iter::once(&lost.comment.info).chain(&lost.comment.reply_info));
                file.lost_threads.push(lost);
            }
            continue;
        };
        let Some(comment) = file.sheets.get(sheet).and_then(|sheet| sheet.comments.get(&at)) else { continue };
        let more: Vec<_> = own_messages.into_iter().filter(|message| !messages(comment).any(|one| same_message(&one, message))).collect();
        if more.is_empty() {
            continue;
        }
        // A note takes no answers.
        if !comment.threaded {
            people(held, file, more.iter().map(|(.., info)| info));
            file.lost_threads.push(lost);
            continue;
        }
        own.get_or_insert_with(|| Arc::new(file.clone()));
        people(held, file, more.iter().map(|(.., info)| info));
        let Some(comment) = file.sheets.get_mut(sheet).and_then(|sheet| Arc::make_mut(sheet).comments.get_mut(&at)) else { continue };
        for (author, text, info) in more {
            // In the order they were written, as far as it is known.
            let later = |i: &usize| !info.created.is_empty() && comment.reply_info(*i).created > info.created;
            let before = (0..comment.replies.len()).find(later).unwrap_or(comment.replies.len());
            comment.insert_reply(before, author.to_owned(), text.to_owned(), info);
        }
    }
    own
}

/// Who wrote it, its text, and what else is known of it.
type Message<'a> = (&'a str, &'a str, CommentInfo);

/// The messages of a thread, the one that opened it first.
fn messages(thread: &Comment) -> impl Iterator<Item = Message<'_>> {
    let replies = thread.replies.iter().enumerate().map(|(i, (author, text))| (author.as_str(), text.as_str(), thread.reply_info(i)));
    std::iter::once((thread.author.as_str(), thread.text.as_str(), thread.info.clone())).chain(replies)
}

/// Whether two messages are one: by their ids, and where one has none by what they say.
fn same_message(a: &Message<'_>, b: &Message<'_>) -> bool {
    let key = |info: &CommentInfo| kition_sheet_model::comment_key(&info.id, String::new);
    if a.2.id.is_empty() || b.2.id.is_empty() { (a.0, a.1, &a.2.created) == (b.0, b.1, &b.2.created) } else { key(&a.2) == key(&b.2) }
}

/// The people who wrote the messages of `infos` and whom they mention put into `file`, which lists those
/// of its own comments only.
fn people<'a>(held: &Workbook, file: &mut Workbook, infos: impl Iterator<Item = &'a CommentInfo>) {
    let named = |info: &'a CommentInfo| std::iter::once(&info.person).chain(info.mentions.iter().map(|mention| &mention.person));
    for id in infos.flat_map(named) {
        if !file.persons.iter().any(|person| person.id == *id)
            && let Some(person) = held.persons.iter().find(|person| person.id == *id)
        {
            file.persons.push(person.clone());
        }
    }
}

/// Whether `file` (read from the file `name`) is what the KDM state holds: its content, or (`.xlsx`
/// and the other formats keep less than the KDM state, and lose nothing it holds twice) what the
/// KDM state's view saves as `name` and reads back, compared id-blind without formula results or
/// view state ([`kdm_model::normalize`]). A format that Sheet does not write (ODS, XLSB, `.xls`) was not
/// written from the KDM state.
fn file_matches(kdm: &SheetSession, name: &str, file: &Workbook) -> Result<bool> {
    if kdm.holds(file).map_err(kdm_error)? {
        return Ok(true);
    }
    let Ok(saved) = crate::io::save_bytes(kdm.workbook(), name) else { return Ok(false) };
    let (mut again, _) = crate::io::open_bytes(name, &saved)?;
    keep_lost_threads(kdm.workbook(), None, &mut again);
    // The engine's JSON says what hid a row.
    let told = crate::io::FileKind::from_path(name) == Some(crate::io::FileKind::Json);
    let content = if told { kdm_model::normalize } else { file_content };
    Ok(content(&again) == content(file))
}

/// The content of `wb` ([`kdm_model::normalize`]) that an Excel file tells. Whether a filter or a person hid a
/// row it does not say: its reader goes by the criteria, so that is no difference between two workbooks.
pub(crate) fn file_content(wb: &Workbook) -> Workbook {
    let mut wb = kdm_model::normalize(wb);
    for sheet in wb.sheets.iter_mut().filter(|sheet| sheet.rows.values().any(|line| line.filtered)) {
        Arc::make_mut(sheet).rows.values_mut().for_each(|line| line.filtered = false);
    }
    wb
}
