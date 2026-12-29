//! [`SheetSession`]: one workbook's KDM state, its [`SheetModel`] view and its blobs, for the
//! engine's command bridge (Kition phase 3f, Task 2).
//!
//! It is `kition_kit::session::KitSession<SheetModel>`'s flow (transactions, per-actor undo, the
//! change exchange, the post-merge repair through [`KitModel::validate`], the view patched through
//! [`KitModel::apply`]) on concrete parts, as Kition Slide's `SlideSession` and Photo's
//! `PhotoSession` do: the engine must enumerate, ship and garbage-collect the picture blobs, which
//! `KitSession`'s boxed blob store does not allow. Edits are diff-bridged: the engine changes its
//! own [`Workbook`], and [`SheetSession::record`] writes what changed as one transaction
//! ([`write_changes`], with the command's structural edits), then adopts it as the view. The view
//! after an undo, a redo or an import is recalculated ([`SheetModel`] stores no formula results)
//! and keeps this person's own view state ([`crate::Known`]). Everything here is `Send`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kition_kit::kdm::{ActorId, DocId, KdmError, KdmState, ObjectId, Origin, OriginKind, Tx, UndoOutcome, UndoScope, Version};
use kition_kit::session::{BlobSource, Damage, KitModel, MemoryBlobs};
use kition_sheet_calc::Calc;
use kition_sheet_calc::manual::same_entries;
use kition_sheet_formula::adjust::Edit;
use kition_sheet_model::{CalcMode, StructuralEdit, Workbook};

use crate::blob_gc::{BlobIndex, Moved};
use crate::cells;
use crate::lines::{Axis, sheet_edits};
use crate::write::{create_ahead, write_changes_logged};
use crate::{Ids, LineIds, Result, SheetModel, kit_err, normalize, read_document, write_changes, write_document};

/// One open workbook as a KDM state and the engine's view of it. See the module docs.
pub struct SheetSession {
    live: bool,
    received: u64,
    display_moves: Option<Vec<kition_kit::axis::AxisMove>>,
    kdm_state: KdmState,
    model: SheetModel,
    blobs: MemoryBlobs,
    /// Which blobs are still needed ([`crate::blob_gc`]); the rest are dropped after each change.
    index: BlobIndex,
    /// The hashes each record, import, undo and redo started referencing, with the version right
    /// after it, for [`SheetSession::blobs_since`] (Kition Photo's blob log: chronological, so
    /// `since` cleanly splits it into "already has" and "needs"; trimmed with the store).
    blob_log: Vec<(Version, Vec<String>)>,
    /// This session's token, the `by` of the `Cell` objects it creates ahead, and the end of their
    /// ids (see `cells`).
    token: String,
    /// Whether the view could not follow the KDM state's last change (a picture whose blob has not
    /// arrived yet): the next import, undo, redo, or [`SheetSession::retry_view`] reads it whole.
    stale: bool,
    /// Whether bytes came to the store since [`SheetSession::fill_view`] last looked.
    brought: bool,
    /// Each sheet's lines as this session's last write left them, whose `index` fields the
    /// KDM state holds right: a write that keeps them ([`LineIds::same`]) reads none of them again
    /// (`settle::project_positions`). A change from elsewhere (an import, an undo, a redo, a
    /// repair) that may move lines forgets them.
    positioned: Vec<(ObjectId, [LineIds; 2])>,
}

/// A session's token for `by`: its actor, unique to the KDM state.
fn token_of(kdm_state: &KdmState) -> String {
    format!("{:x}", kdm_state.actor().get())
}

impl std::fmt::Debug for SheetSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SheetSession").field("doc", &self.kdm_state.doc_id()).field("actor", &self.kdm_state.actor()).finish_non_exhaustive()
    }
}

/// Whether the sheet `id` may hold cell pictures in `model` (its view's sheet has some). A sheet
/// the view does not hold, or a view that may be stale (`exact` false), is read regardless.
fn may_hold_pictures(model: &SheetModel, exact: bool, id: &ObjectId) -> bool {
    if !exact {
        return true;
    }
    model.ids().sheet_of(id).and_then(|k| model.workbook.sheets.get(k)).is_none_or(|sheet| !sheet.cell_pictures.is_empty())
}

impl SheetSession {
    /// A new KDM state holding `workbook`, written in its creating transaction (not an undo step).
    /// The view is `workbook` itself. The KDM state is of the document the workbook names (a
    /// `.ksheet`'s, `identities.document`), or of a new one: an Excel package names none.
    pub fn create(workbook: &Workbook) -> Result<Self> {
        let mut blobs = MemoryBlobs::default();
        let mut ids = Ids::default();
        let (mut kdm_state, ()) =
            KdmState::create_with(SheetModel::schema(), crate::file_doc_id(workbook), ActorId::random(), &Origin::system("create"), |tx| {
                write_document(tx, workbook, &mut ids, &mut blobs).map(|_| ())
            })
            .map_err(kit_err)?;
        kdm_state.take_changed();
        let mut model = SheetModel::from_parts(workbook.clone(), ids);
        model.note_shapes(&kdm_state, None);
        model.note_threads(&kdm_state);
        let index = BlobIndex::build(&kdm_state, &|id| may_hold_pictures(&model, true, id));
        let token = token_of(&kdm_state);
        Ok(Self {
            live: false,
            received: 0,
            display_moves: None,
            kdm_state,
            model,
            blobs,
            index,
            blob_log: Vec::new(),
            token,
            stale: false,
            // What the workbook holds of a picture may be what another place waits for from the start.
            brought: true,
            positioned: Vec::new(),
        })
    }

    /// Opens a snapshot (or a full change export) of another KDM state as a new KDM state of a fresh
    /// actor. `blobs` must hold the blobs it references. The view is recalculated.
    pub fn open_snapshot(bytes: &[u8], blobs: MemoryBlobs) -> Result<Self> {
        let mut kdm_state = KdmState::load(SheetModel::schema(), bytes, ActorId::random()).map_err(kit_err)?;
        kdm_state.take_changed();
        let model = SheetModel::load(&kdm_state, &blobs)?;
        let index = BlobIndex::build(&kdm_state, &|id| may_hold_pictures(&model, true, id));
        let token = token_of(&kdm_state);
        let mut session = Self {
            live: false,
            received: 0,
            display_moves: None,
            kdm_state,
            model,
            blobs,
            index,
            blob_log: Vec::new(),
            token,
            stale: false,
            brought: false,
            positioned: Vec::new(),
        };
        session.index.collect_garbage(&mut session.blobs);
        Ok(session)
    }

    /// The view: the workbook as of the last record, undo, redo or import.
    pub fn workbook(&self) -> &Workbook {
        &self.model.workbook
    }

    /// Restore the personal view from a matching file at its agreed KDM state revision.
    pub fn restore_file_view(&mut self, file: &Workbook) {
        let view = &mut self.model.workbook;
        for sheet in &file.sheets {
            if let Some(i) = view.sheet_index(&sheet.name)
                && let Some(target) = view.sheet_mut(i)
            {
                target.zoom = sheet.zoom;
                target.view_active = sheet.view_active;
                target.view_top_left = sheet.view_top_left;
                if target.cond_formats == sheet.cond_formats {
                    target.cond_formats.clone_from(&sheet.cond_formats);
                }
            }
        }
        if let Some(i) = file.active().and_then(|sheet| view.sheet_index(&sheet.name)) {
            view.active_sheet = i;
        }
        self.model.known.remember(view, &self.model.ids);
        if !file.calc.full_calc_on_load {
            self.keep_results(file);
        }
    }

    /// In manual calculation, takes the results `held` has (the KDM state stores none) for the
    /// sheets that hold the same entries in both.
    pub fn keep_results(&mut self, held: &Workbook) {
        let view = &mut self.model.workbook;
        if view.calc.mode != CalcMode::Manual {
            return;
        }
        let was: Vec<Option<usize>> = view
            .sheets
            .iter()
            .map(|sheet| held.sheet_index(&sheet.name).filter(|&i| held.sheet(i).is_some_and(|old| same_entries(old, sheet))))
            .collect();
        Calc::new().keep_results(held, view, |sheet, cell| Some(((*was.get(sheet)?)?, cell)));
    }

    pub fn model(&self) -> &SheetModel {
        &self.model
    }

    /// The conditional formats, validations and tables the KDM state holds that the last read left
    /// out (rows deleted under them, a table made over another one concurrently): the input check
    /// ([`crate::settle_inputs`]) leaves them as they are.
    pub fn unread_features(&self) -> Vec<ObjectId> {
        let read: std::collections::HashSet<&ObjectId> = self
            .model
            .ids()
            .sheets
            .iter()
            .flat_map(|sheet| sheet.features.cond_formats.iter().chain(&sheet.features.validations).chain(&sheet.features.tables))
            .collect();
        [crate::features::COND_FORMAT, crate::features::VALIDATION, crate::features::TABLE]
            .into_iter()
            .flat_map(|ty| self.kdm_state.objects_of_type(ty))
            .filter(|id| !read.contains(id))
            .collect()
    }

    /// A file without line ids numbers only live lines. Keep the gaps that Undo can fill,
    /// or a live row below a deletion can take the deleted row's id on the next read.
    fn keep_deleted_lines(&self, workbook: &mut Workbook) -> Result<()> {
        let prior: BTreeMap<_, _> = self.workbook().numbered_sheet_ids().into_iter().zip(&self.model.ids().sheets).collect();
        let saved: BTreeSet<_> = workbook.sheets.iter().map(|s| s.identities.object.clone()).collect();
        let numbers = workbook.numbered_sheet_ids();
        for (sheet, number) in workbook.sheets.iter_mut().zip(numbers) {
            if !sheet.identities.object.is_empty() {
                continue;
            }
            let Some(ids) = prior.get(&number) else { continue };
            if saved.contains(ids.object.as_str()) {
                continue;
            }
            for axis in Axis::BOTH {
                let all = self.kdm_state.list(&ids.object, axis.field()).map_err(kit_err)?;
                let live = ids.axis(axis);
                if all.len() == live.len() || live.len() > axis.limit() as usize {
                    continue;
                }
                let mut gone = BTreeMap::new();
                for (index, id) in all.iter().enumerate() {
                    if self.kdm_state.get(id, "gone").map_err(kit_err)?.as_bool() == Some(true) {
                        gone.insert(index, id.to_string());
                    }
                }
                if !gone.is_empty() && gone.len() + live.len() == all.len() {
                    let file = &mut Arc::make_mut(sheet).identities;
                    file.object = ids.object.to_string();
                    file.axes[axis.slot()] = live.iter().map(ToString::to_string).collect();
                    file.tombstones[axis.slot()] = gone;
                }
            }
        }
        Ok(())
    }

    /// Imports a file without rebuilding this KDM state or either undo history.
    pub fn reconcile_file(&mut self, workbook: &Workbook) -> Result<Damage> {
        let mut read = workbook.clone();
        self.keep_deleted_lines(&mut read)?;
        let fresh = Self::create(&read)?;
        let schema = SheetModel::schema();
        let before = self.kdm_state.state_json().map_err(kit_err)?;
        let after = fresh.kdm_state.state_json().map_err(kit_err)?;
        self.kdm_state
            .transact(&Origin::new(OriginKind::Import, "file:reread"), |tx| crate::reread::reconcile(tx, &schema, &before, &after))
            .map_err(kit_err)?;
        self.add_blobs(&fresh.blobs);
        self.settle().0
    }

    /// Writes what differs between the view and `after` as one transaction of `origin`, then
    /// makes `after` the view. `edits` are the structural edits the engine logged on the way from
    /// the view to `after` (`DocState::take_structural_edits`; empty when unknown: the write is
    /// then by position, correct but larger). Answers how many undo steps that made: 1, or 0 when
    /// nothing replicated changed or `origin` is a `system`/`import` one (never an undo step). On
    /// failure nothing is written and the view is unchanged.
    pub fn record(&mut self, origin: &Origin, after: &Workbook, edits: &[StructuralEdit]) -> Result<u32> {
        self.record_marked(origin, after, edits, &mut |_| {})
    }

    /// [`SheetSession::record`], calling `mark` as each of its phases ends: `write` (the diff of
    /// the view against `after` written), `positions` (the lines' and cells' addresses projected),
    /// `commit` (the transaction applied), and `view` (the view adopted, the blobs updated). The
    /// performance tests time them (`tests/perf_scale.rs`); the engine records through `record`.
    #[doc(hidden)]
    pub fn record_marked(&mut self, origin: &Origin, after: &Workbook, edits: &[StructuralEdit], mark: &mut dyn FnMut(&'static str)) -> Result<u32> {
        let person = !matches!(origin.kind, OriginKind::System | OriginKind::Import);
        let held = self.blobs.0.len();
        let mut ids = self.model.ids().clone();
        let mut before = self.kdm_state.version();
        let (model, blobs, positioned) = (&self.model, &mut self.blobs, &self.positioned);
        // A person's write that would create objects another KDM state may create too (padding
        // lines, `Cell` objects: derived ids) is not committed: those objects are made first, empty,
        // in a `system` transaction (not an undo step), and the write runs again on top of them.
        // Undoing the person's step then reverts only what they wrote into the objects, never the
        // objects a collaborator may have written into at the same time.
        // Axis before-images belong to ordered submissions. A standalone file
        // edit keeps the same object footprint and saved-file receipt as before.
        let live = self.live;
        let record_moves = |tx: &mut kition_kit::kdm::Tx<'_>, ids: &Ids| -> crate::KdmResult<()> {
            if live {
                for entry in edits {
                    if let Some(sheet) = ids.sheets.get(entry.sheet) {
                        crate::axis_moves::record(tx, &sheet.object, &entry.edit)?;
                    }
                }
            }
            Ok(())
        };
        let mut ahead = Vec::new();
        let result = self.kdm_state.transact(origin, |tx| {
            let (_, created) = write_changes_logged(tx, &model.workbook, after, edits, &mut ids, blobs)?;
            mark("write");
            if person && !created.is_empty() {
                ahead = created;
                return Err(KdmError::Engine("objects to create ahead".into()));
            }
            record_moves(tx, &ids)?;
            crate::settle::project_positions(tx, (&model.workbook, model.ids()), after, &ids, positioned)?;
            mark("positions");
            Ok(())
        });
        mark("commit");
        let mut changed = self.kdm_state.take_changed();
        let result = match result {
            Err(_) if !ahead.is_empty() => {
                let mut ahead_ids = self.model.ids().clone();
                self.kdm_state
                    .transact(&Origin::system("create"), |tx| create_ahead(tx, &ahead, &self.token, &self.model.workbook, &mut ahead_ids))
                    .map_err(kit_err)?;
                changed = self.kdm_state.take_changed();
                let view = self.model.workbook.clone();
                self.model.adopt_written(&self.kdm_state, view, ahead_ids, &changed);
                before = self.kdm_state.version();
                ids = self.model.ids().clone();
                let (model, blobs, positioned) = (&self.model, &mut self.blobs, &self.positioned);
                let result = self.kdm_state.transact(origin, |tx| {
                    write_changes(tx, &model.workbook, after, edits, &mut ids, blobs)?;
                    record_moves(tx, &ids)?;
                    crate::settle::project_positions(tx, (&model.workbook, model.ids()), after, &ids, positioned)
                });
                changed.extend(self.kdm_state.take_changed());
                result
            }
            result => result,
        };
        if let Err(error) = result {
            self.collect_unused_blobs();
            return Err(kit_err(error));
        }
        // The transaction projected every line of the view it leaves.
        self.positioned = ids.sheets.iter().map(|s| (s.object.clone(), [s.rows.clone(), s.cols.clone()])).collect();
        self.model.adopt_written(&self.kdm_state, after.clone(), ids, &changed);
        let moved = self.index.update(&self.kdm_state, &changed);
        let wrote = self.kdm_state.version() != before;
        let undoable = wrote && !matches!(origin.kind, OriginKind::System | OriginKind::Import);
        self.log_added(moved.added.iter().cloned());
        if undoable {
            self.index.push_step(moved);
        }
        self.brought |= self.blobs.0.len() > held;
        self.collect_unused_blobs();
        mark("view");
        Ok(u32::from(undoable))
    }

    /// Whether the KDM state holds `workbook`'s content, compared id-blind ([`normalize`]) as
    /// [`read_document`] reads both back. Errs if `workbook` cannot be written to a KDM state.
    pub fn holds(&self, workbook: &Workbook) -> Result<bool> {
        let mut blobs = MemoryBlobs::default();
        let mut ids = Ids::default();
        let (scratch, ()) = KdmState::create_with(SheetModel::schema(), DocId::new(), ActorId::random(), &Origin::system("create"), |tx| {
            write_document(tx, workbook, &mut ids, &mut blobs).map(|_| ())
        })
        .map_err(kit_err)?;
        let (theirs, _) = read_document(&scratch, &blobs).map_err(kit_err)?;
        let (mine, _) = read_document(&self.kdm_state, &self.blobs).map_err(kit_err)?;
        let value = |wb: &Workbook| serde_json::to_value(normalize(wb)).map_err(kit_err);
        Ok(value(&theirs)? == value(&mine)?)
    }

    /// Undoes this KDM state's last step of the person (never an import or a repair), repairs the
    /// result and patches the view. Answers whether there was one, and the damage.
    ///
    /// A step with nothing left to revert (its objects gone since) is passed over by the KDM state,
    /// which goes on to the step below in the same call ([`UndoOutcome`]); a call that finds only
    /// such steps changes nothing and still answers `true`.
    pub fn undo(&mut self) -> Result<(bool, Damage)> {
        let had = self.index.undo_steps() > 0;
        self.undo_in(UndoScope::Person).map(|(_, damage)| (had, damage))
    }

    /// [`SheetSession::undo`] in `scope` (KitModel M12a): the person's and the agents' steps on
    /// this KDM state are separate histories. Answers which steps the KDM state took off its stack
    /// ([`UndoOutcome`]: those it passed over and the one it took back, all of them now one redo
    /// step) and the damage; nothing when this session has no step to undo.
    pub fn undo_in(&mut self, scope: UndoScope) -> Result<(UndoOutcome, Damage)> {
        self.step_in(scope, true)
    }

    /// Like [`SheetSession::undo`].
    pub fn redo(&mut self) -> Result<(bool, Damage)> {
        let had = self.index.redo_steps() > 0;
        self.redo_in(UndoScope::Person).map(|(_, damage)| (had, damage))
    }

    /// [`SheetSession::redo`] in `scope`, answering like [`SheetSession::undo_in`].
    pub fn redo_in(&mut self, scope: UndoScope) -> Result<(UndoOutcome, Damage)> {
        self.step_in(scope, false)
    }

    fn step_in(&mut self, scope: UndoScope, undo: bool) -> Result<(UndoOutcome, Damage)> {
        let (steps, can) = if undo {
            (self.index.undo_steps(), self.kdm_state.can_undo_in(scope))
        } else {
            (self.index.redo_steps(), self.kdm_state.can_redo_in(scope))
        };
        if (!self.live && steps == 0) || !can {
            return Ok((UndoOutcome::default(), Damage::None));
        }
        let outcome = if undo { self.kdm_state.undo_in(scope) } else { self.kdm_state.redo_in(scope) }.map_err(kit_err)?;
        let (damage, moved) = self.settle();
        if outcome.is_done() {
            self.log_added(moved.added.iter().cloned());
        }
        // The steps the call took off the KDM state's stack leave the index's too; with one taken
        // back they become the one step on the other stack.
        self.index.stepped(undo, outcome.steps(), outcome.is_done(), moved);
        self.collect_unused_blobs();
        Ok((outcome, damage?))
    }

    /// Whether there is an undo step to take: one this session recorded, not trimmed by
    /// [`SheetSession::retain_steps`] (one the KDM state skips is still taken, see
    /// [`SheetSession::undo`]).
    // An acknowledged submission can group several local commands. Its personal
    // inverse may still reference blobs after the command history has been trimmed.
    fn collect_unused_blobs(&mut self) {
        if !self.live {
            self.index.collect_garbage(&mut self.blobs);
        }
    }

    /// Count of accepted peer batches, used by the editor to keep its viewport on a remote move.
    pub fn received(&self) -> u64 {
        self.received
    }

    /// Receiver-local coordinate changes when the grid also displayed pending structure.
    pub fn display_moves(&self) -> Option<&[kition_kit::axis::AxisMove]> {
        self.display_moves.as_deref()
    }

    pub fn is_live(&self) -> bool {
        self.live
    }

    pub fn can_undo(&self) -> bool {
        self.index.undo_steps() > 0
    }

    pub fn can_redo(&self) -> bool {
        self.index.redo_steps() > 0
    }

    /// Whether the KDM state holds a step of `scope` to undo (or redo), within the reachable steps.
    pub fn can_undo_in(&self, scope: UndoScope) -> bool {
        (self.live || self.index.undo_steps() > 0) && self.kdm_state.can_undo_in(scope)
    }

    pub fn can_redo_in(&self, scope: UndoScope) -> bool {
        (self.live || self.index.redo_steps() > 0) && self.kdm_state.can_redo_in(scope)
    }

    /// Keeps only the newest `undo` undo steps and the next `redo` redo steps reachable (the
    /// engine history's own) and drops the blobs only older steps needed: the KDM state has no
    /// limit of its own, so this is what keeps a long session's pictures bounded.
    pub fn retain_steps(&mut self, undo: usize, redo: usize) {
        self.index.retain(undo, redo);
        self.collect_unused_blobs();
        let blobs = &self.blobs;
        self.blob_log.retain(|(_, hashes)| hashes.iter().any(|hash| blobs.0.contains_key(hash)));
    }

    /// Undo and redo steps reachable, as [`SheetSession::retain_steps`] left them.
    pub fn steps(&self) -> (usize, usize) {
        (self.index.undo_steps(), self.index.redo_steps())
    }

    /// Imports remote or stored changes (their blobs added first, [`SheetSession::add_blobs`]),
    /// repairs the result and patches the view. An import whose repair or view load fails has
    /// still imported its changes: [`SheetSession::view_loaded`] tells whether the view followed.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        use kition_kit::kdm::live_port::LiveRequest;
        if let Some(request) = LiveRequest::from_import(bytes) {
            let incoming = matches!(&request, LiveRequest::Receive(..));
            let display = if let LiveRequest::Receive(_, bytes, _) = &request {
                crate::axis_moves::DisplayAxes::before(&self.kdm_state, bytes).map_err(kit_err)?
            } else {
                None
            };
            request.apply(&mut self.kdm_state, |tx, changed| crate::validate::validate(tx, changed).map(drop)).map_err(kit_err)?;
            self.display_moves = display.map(|before| before.after(&self.kdm_state));
            self.live = true;
            if incoming {
                self.received = self.received.saturating_add(1);
            }
            let changed = self.kdm_state.take_changed();
            self.forget_positions(&changed);
            let damage = self.refresh(&changed)?;
            let moved = self.index.update(&self.kdm_state, &changed);
            self.log_added(moved.added.iter().cloned());
            return Ok(damage);
        }
        self.kdm_state.import_changes(bytes).map_err(kit_err)?;
        let (damage, moved) = self.settle();
        self.log_added(moved.added.iter().cloned());
        self.index.imported();
        self.collect_unused_blobs();
        damage
    }

    /// Takes a draft's changes (made on a fork of this KDM state) in as one transaction of `origin`
    /// (`KdmState::merge_changes_repaired`), the repair of the merged state (`validate`) in the same
    /// change and undo step, so one undo gives back the exact state before. Patches the view as an
    /// import does; add the draft's blobs first ([`SheetSession::add_blobs`]). Answers the undo
    /// scope the KDM state recorded the step in (the person's, even for an agent's draft; `None`: no
    /// step) and the damage. A refused merge, or one whose repair fails, changes nothing.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        let before = self.kdm_state.version();
        let (kdm_state, model) = (&mut self.kdm_state, &self.model);
        let merged = kdm_state
            .merge_changes_repaired(bytes, origin, |tx, changed| crate::validate::validate_known(tx, changed, Some(model.ids())).map(drop))
            .map_err(kit_err)?;
        self.took_in(before, merged.scope)
    }

    /// What merging a draft's changes would change in the KDM state now, as a `StateDiff`, with the
    /// repair [`SheetSession::merge_changes`] runs (`validate`) on the copy
    /// (`KdmState::compare_changes_repaired`), so a draft's preview is what accepting it gives (a
    /// cell the draft typed into a row deleted here meanwhile is not in it). Nothing changes.
    /// Refuses what the merge refuses.
    pub fn compare_changes(&self, bytes: &[u8]) -> Result<kition_kit::kdm::diff::StateDiff> {
        let model = &self.model;
        self.kdm_state
            .compare_changes_repaired(bytes, |tx, changed| crate::validate::validate_known(tx, changed, Some(model.ids())).map(drop))
            .map_err(kit_err)
    }

    /// The replicated state merging a draft's changes would give, the repair included
    /// (`KdmState::merged_state_repaired`, see [`SheetSession::compare_changes`]); nothing changes.
    pub fn merged_state(&self, bytes: &[u8]) -> Result<serde_json::Value> {
        let model = &self.model;
        self.kdm_state
            .merged_state_repaired(bytes, |tx, changed| crate::validate::validate_known(tx, changed, Some(model.ids())).map(drop))
            .map_err(kit_err)
    }

    /// Writes the state `snapshot` holds (a snapshot or content of this workbook, as a host's
    /// checkpoint keeps it) over the KDM state as one transaction of `origin`, keyed by object id
    /// (`kition_kit::session::write_state`), so every object the two share keeps its id, with the
    /// repair of the restored state (`validate`) in the same change: one undo step of `origin`'s
    /// scope unless `origin` is a `system` or `import` one. Nothing changes when the states are
    /// equal. Refuses another document's snapshot. Add the blobs it references first. Answers the
    /// undo scope of the step (`None`: no step) and the damage.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        let schema = SheetModel::schema();
        let loaded = KdmState::load(Arc::clone(&schema), snapshot, ActorId::random()).map_err(kit_err)?;
        if loaded.doc_id() != self.kdm_state.doc_id() {
            return Err(kit_err(KdmError::WrongDocument { expected: self.kdm_state.doc_id().to_string(), found: loaded.doc_id().to_string() }));
        }
        let (now, then) = (kition_kit::session::state(&self.kdm_state)?, kition_kit::session::state(&loaded)?);
        if now == then {
            return Ok((None, Damage::None));
        }
        let changed: BTreeSet<ObjectId> =
            now.keys().chain(then.keys()).filter(|id| now.get(*id) != then.get(*id)).map(ObjectId::from_string).collect();
        let before = self.kdm_state.version();
        let (kdm_state, model) = (&mut self.kdm_state, &self.model);
        // A restore whose repair takes back all it writes records nothing (no change, no step).
        let result = kdm_state.transact_unless_unchanged(origin, |tx| {
            kition_kit::session::write_state(tx, &schema, &now, &then).map_err(crate::kdm_err)?;
            crate::validate::validate_known(tx, &changed, Some(model.ids())).map(drop)
        });
        let wrote = match result {
            Ok(((), wrote)) => wrote,
            Err(error) => {
                self.kdm_state.take_changed();
                return Err(kit_err(error));
            }
        };
        let scope = UndoScope::of(origin.kind).filter(|_| wrote);
        self.took_in(before, scope)
    }

    /// After a merge or a restore wrote one change since `before`, recorded in the undo scope
    /// `scope` (`None`: no step): patches the view as an import does and counts the change as an
    /// undo step. The view's repair has nothing left to write (the merge's or restore's own ran
    /// in its change); should it write, it joins the merge's undo step
    /// (`KdmState::transact_in_step`), so one undo still gives back the exact state before. A
    /// failed view load is the error, as an import's is: the change stays
    /// ([`SheetSession::view_loaded`] tells whether the view followed).
    fn took_in(&mut self, before: Version, scope: Option<UndoScope>) -> Result<(Option<UndoScope>, Damage)> {
        let wrote = self.kdm_state.version() != before;
        let scope = scope.filter(|_| wrote);
        let (damage, moved, scope) = self.settle_in(scope);
        self.log_added(moved.added.iter().cloned());
        if scope.is_some() {
            self.index.push_step(moved);
        }
        self.index.imported();
        self.collect_unused_blobs();
        damage.map(|damage| (scope, damage))
    }

    /// Whether the view matches the KDM state as it is now (its own read succeeds).
    pub fn view_loaded(&self) -> bool {
        read_document(&self.kdm_state, &self.blobs).is_ok()
    }

    /// The blobs a peer at `since` needs to reach this session's current state (Kition Photo's
    /// `blobs_since`): the hashes logged for a version `since` does not include, still in the
    /// store. An empty `since` answers every blob the current state references (a creating
    /// transaction or a snapshot is never logged).
    pub fn blobs_since(&self, since: &Version) -> Vec<(String, Arc<[u8]>)> {
        if *since == Version::empty() {
            return self.index.referenced().into_iter().filter_map(|hash| self.blobs.0.get(&hash).cloned().map(|bytes| (hash, bytes))).collect();
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for (version, hashes) in &self.blob_log {
            if since.includes(version) {
                continue;
            }
            for hash in hashes {
                if seen.insert(hash.clone())
                    && let Some(bytes) = self.blobs.0.get(hash)
                {
                    out.push((hash.clone(), bytes.clone()));
                }
            }
        }
        out
    }

    fn log_added(&mut self, added: impl IntoIterator<Item = String>) {
        let added: Vec<String> = added.into_iter().collect();
        if !added.is_empty() {
            self.blob_log.push((self.kdm_state.version(), added));
        }
    }

    pub fn export_changes(&self, since: &Version) -> Result<Vec<u8>> {
        self.kdm_state.export_changes(since).map_err(kit_err)
    }

    pub fn version(&self) -> Version {
        self.kdm_state.version()
    }

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.kdm_state.snapshot().map_err(kit_err)
    }

    pub fn state_hash(&self) -> Result<String> {
        self.kdm_state.state_hash().map_err(kit_err)
    }

    /// The objects of each sheet's rows and columns, for [`Self::line_edits`].
    pub fn lines(&self) -> Vec<[LineIds; 2]> {
        self.model().ids().sheets.iter().map(|sheet| Axis::BOTH.map(|axis| sheet.axis_lines(axis).clone())).collect()
    }

    /// What went into the rows and columns of the sheet at `sheet` and out of them since they were
    /// `was`, one edit after the other; nothing where all are where they were, and `None` where that is
    /// not known.
    pub fn line_edits(&self, sheet: usize, was: &[LineIds; 2]) -> Option<Vec<Edit>> {
        sheet_edits(&self.kdm_state, self.model().ids().sheets.get(sheet)?, was.each_ref())
    }

    pub fn doc_id(&self) -> DocId {
        self.kdm_state.doc_id()
    }

    pub fn kdm_state(&self) -> &KdmState {
        &self.kdm_state
    }

    /// The comment anchor ids of `range` on sheet `sheet` ([`crate::comment_anchor`]).
    pub fn comment_anchor(&self, sheet: usize, range: kition_sheet_core::RangeRef) -> Option<Vec<String>> {
        crate::comment_anchor(&self.kdm_state, self.model.ids(), sheet, range)
    }

    /// Where a comment anchor is now ([`crate::find_comment_anchor`]).
    pub fn find_comment_anchor(&self, anchor: &[String]) -> Option<(usize, kition_sheet_core::RangeRef)> {
        crate::find_comment_anchor(&self.kdm_state, self.model.ids(), anchor)
    }

    /// The blobs the KDM state references or an undo, redo or pending import can still need.
    pub fn blobs(&self) -> &MemoryBlobs {
        &self.blobs
    }

    /// Whether the view could not follow the KDM state's last change; see [`SheetSession::retry_view`].
    pub fn view_stale(&self) -> bool {
        self.stale
    }

    /// Whether the KDM state references a blob this session does not hold (one on its way from a
    /// peer).
    pub fn missing_blobs(&self) -> bool {
        self.index.referenced().iter().any(|hash| !self.blobs.0.contains_key(hash))
    }

    /// Reads a stale view whole again (after [`SheetSession::add_blobs`] brought what it lacked).
    /// Answers whether the view now follows the KDM state again; `false` when it was not stale.
    pub fn retry_view(&mut self) -> Result<bool> {
        if !self.stale {
            return Ok(false);
        }
        let blobs: &dyn BlobSource = &self.blobs;
        self.model.reload(&self.kdm_state, blobs)?;
        self.stale = false;
        Ok(true)
    }

    /// The assets the KDM state references (`kition-asset:<hash>`, [`crate::assets`]), each with
    /// whether this session has its bytes.
    pub fn assets(&self) -> Vec<(String, bool)> {
        let mut hashes = self.index.referenced();
        hashes.sort();
        hashes.into_iter().map(|hash| (hash.clone(), self.blobs.0.contains_key(&hash))).collect()
    }

    /// The bytes of the asset `hash`, if this session has them.
    pub fn asset(&self, hash: &str) -> Option<Arc<[u8]>> {
        self.blobs.0.get(hash).cloned()
    }

    /// Adds asset bytes the host handed in (each checked against its hash). When the KDM state
    /// references one this session lacked, the view is read again (its pictures had no bytes):
    /// answers whether it was.
    pub fn add_assets(&mut self, assets: &MemoryBlobs) -> Result<bool> {
        let referenced: BTreeSet<String> = self.index.referenced().into_iter().collect();
        let mut fills = false;
        for (hash, bytes) in &assets.0 {
            if kition_kit::session::sha256_hex(bytes) != *hash {
                return Err(kit_err(format!("asset {hash}: the bytes have another hash")));
            }
            if !self.blobs.0.contains_key(hash) {
                fills |= referenced.contains(hash);
                self.blobs.0.insert(hash.clone(), bytes.clone());
            }
        }
        if fills {
            let blobs: &dyn BlobSource = &self.blobs;
            self.model.reload(&self.kdm_state, blobs)?;
            self.stale = false;
        }
        Ok(fills)
    }

    /// Gives the pictures and parts of the view that wait for their bytes the ones a write or
    /// [`SheetSession::add_blobs`] brought since: another place names the same file, and the host is not
    /// asked for one this session has. Answers whether it gave any.
    pub fn fill_view(&mut self) -> bool {
        std::mem::take(&mut self.brought) && crate::assets::fill(&mut self.model.workbook, &self.blobs)
    }

    /// The same for `workbook`, an earlier state of the view, with the bytes this session has.
    pub fn fill(&self, workbook: &mut Workbook) -> bool {
        crate::assets::fill(workbook, &self.blobs)
    }

    /// Adds blobs (from a peer, before importing its changes): kept until the next import.
    pub fn add_blobs(&mut self, blobs: &MemoryBlobs) {
        let held = self.blobs.0.len();
        for (hash, bytes) in &blobs.0 {
            self.blobs.0.entry(hash.clone()).or_insert_with(|| bytes.clone());
        }
        self.brought |= self.blobs.0.len() > held;
        self.index.protect(blobs.0.keys().cloned());
    }

    /// As `KitSession`'s: repairs what changed in a `system` transaction (not an undo step), then
    /// patches the view with both; the view follows the KDM state even if the repair fails. Also
    /// answers which blobs moved (the index is updated either way, reading every changed sheet's
    /// cells when the view could not follow).
    fn settle(&mut self) -> (Result<Damage>, Moved) {
        let (damage, moved, _) = self.settle_in(None);
        (damage, moved)
    }

    /// [`SheetSession::settle`], its repair joining the top undo step of `step` (the merge or
    /// restore just recorded there, `KdmState::transact_in_step`) instead of a `system` transaction
    /// of its own; answers the scope the step is in after it (`None`: no step, or the repair took
    /// back all the step did and the KDM state dropped it).
    fn settle_in(&mut self, step: Option<UndoScope>) -> (Result<Damage>, Moved, Option<UndoScope>) {
        let mut changed = self.kdm_state.take_changed();
        self.forget_positions(&changed);
        let mut scope = step;
        let repaired = if changed.is_empty() {
            Ok(())
        } else {
            let mut kit_error = None;
            let view = self.model.ids();
            let origin = Origin::system("repair");
            let repair = |tx: &mut Tx<'_>| {
                crate::validate::validate_known(tx, &changed, Some(view)).map(|_| ()).map_err(kit_err).map_err(|error| {
                    let message = error.to_string();
                    kit_error = Some(error);
                    KdmError::Engine(message)
                })
            };
            let result = match step {
                Some(step) => self.kdm_state.transact_in_step(step, &origin, repair).map(|((), joined)| scope = joined),
                None => self.kdm_state.transact(&origin, repair),
            };
            match (result, kit_error) {
                (_, Some(error)) => Err(error),
                (result, None) => result.map_err(kit_err),
            }
        };
        let repairs = self.kdm_state.take_changed();
        self.forget_positions(&repairs);
        changed.extend(repairs);
        // A stale view (one change could not be applied) is read whole; patching it would miss
        // that change.
        let refreshed = if self.stale {
            let blobs: &dyn BlobSource = &self.blobs;
            self.model.reload(&self.kdm_state, blobs).map(|()| Damage::Full)
        } else {
            self.refresh(&changed)
        };
        self.stale = refreshed.is_err();
        let moved = self.index.update(&self.kdm_state, &changed);
        (refreshed.and_then(|damage| repaired.map(|()| damage)), moved, scope)
    }

    /// Forgets the lines known positioned unless `changed` holds only existing `Cell` objects (a
    /// change of cells, which moves no line).
    fn forget_positions(&mut self, changed: &BTreeSet<ObjectId>) {
        let kdm_state = &self.kdm_state;
        if !changed.iter().all(|id| kdm_state.object_type(id).is_ok_and(|ty| ty == cells::CELL)) {
            self.positioned.clear();
        }
    }

    fn refresh(&mut self, changed: &BTreeSet<ObjectId>) -> Result<Damage> {
        if changed.is_empty() {
            return Ok(Damage::None);
        }
        let blobs: &dyn BlobSource = &self.blobs;
        self.model.apply(&self.kdm_state, changed, blobs)
    }
}
