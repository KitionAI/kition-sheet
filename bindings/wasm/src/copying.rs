//! The copy the person sees: after Cmd+C (Cmd+X) the
//! copied cells' frame is a dashed one; pasting leaves it there, so the cells paste again, unless
//! they were cut (a cut pastes once). Enter on the target pastes once and ends the copy; Escape
//! ends it, typing in a cell ends it, and so does a change to the copied cells. Ending it leaves
//! the system clipboard as it is, but a Cmd+V of
//! that same text then pastes nothing.
//!
//! The clipboard is the person's. A call through the tools, an agent's or a host's steps, has one of
//! its own ([`CallClipboard`]), put in the session's place while one of its commands runs, so it
//! neither reads nor changes the person's, nor what they cut. Session state, never saved.

use std::sync::Arc;

use kition_sheet_engine::Clipboard;

use super::*;

/// How many copied cells are compared with what they hold now before giving up and taking them
/// as they were (a whole column's copy compares its stored cells only).
const COMPARED_CELLS: usize = 20_000;

/// The copy the grid marks: its sheet (index), its cells, whether they were cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Copied {
    pub(crate) sheet: usize,
    pub(crate) range: RangeRef,
    pub(crate) cut: bool,
}

/// The clipboard of a call through the tools: empty when the call starts, it holds what the call's own steps
/// copied or cut. A host runs a call's steps in the call's editor state and puts the person's back
/// after them (`KitDocument::editor_state`), so the state names the clipboard ([`Self::id`]) and
/// carries it from step to step; a state that names none has none.
#[derive(Clone, Debug, Default)]
pub(crate) struct CallClipboard {
    /// What the latest such call copied, with the id its editor state names it by.
    held: Option<(u64, Clipboard)>,
    /// The editor state in place is that call's.
    open: bool,
    /// The last id given.
    last: u64,
}

impl CallClipboard {
    /// What the running call copied.
    pub(crate) fn current(&self) -> Option<&Clipboard> {
        self.held.as_ref().filter(|_| self.open).map(|(_, clip)| clip)
    }

    /// The id the call's editor state names its clipboard by.
    pub(crate) fn id(&self) -> Option<u64> {
        self.held.as_ref().filter(|_| self.open).map(|(id, _)| *id)
    }

    /// An editor state naming the clipboard `id` (`None`: a call's start, the person's) was put in
    /// place.
    pub(crate) fn restore(&mut self, id: Option<u64>) {
        self.open = id.is_some() && self.held.as_ref().map(|(held, _)| *held) == id;
    }

    /// Hands the running call's clipboard over to a command; an earlier call's is dropped.
    fn take(&mut self) -> Option<Clipboard> {
        self.held.take().filter(|_| self.open).map(|(_, clip)| clip)
    }

    /// Keeps what the call's clipboard holds after a command, under its id while it stays filled.
    fn keep(&mut self, clip: Option<Clipboard>) {
        if clip.is_some() && !self.open {
            self.last += 1;
        }
        self.open = clip.is_some();
        self.held = clip.map(|clip| (self.last, clip));
    }
}

impl SheetDocument {
    /// Runs `run`, a command through the tools, with its call's clipboard in the place of the person's, which
    /// is put back as it was however the command ends. A person's command runs with their own. The
    /// headless kit serves agents: every call through it is one's.
    pub(crate) fn with_call_clipboard<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        if !self.has_call_clipboard() {
            return run(self);
        }
        let own = self.call_clipboard.take();
        let persons = std::mem::replace(&mut self.session.clipboard, own);
        let result = run(self);
        let own = std::mem::replace(&mut self.session.clipboard, persons);
        self.call_clipboard.keep(own);
        result
    }

    fn has_call_clipboard(&self) -> bool {
        self.through_tools() || agent::agents_only()
    }

    /// Refuses a paste through the tools that gives nothing to paste in a call that copied nothing.
    pub(crate) fn refuse_empty_paste(&self, command: &str, params: &Json) -> Result<(), String> {
        let given = |key: &str| params.get(key).is_some_and(Json::is_string);
        if command != "edit.paste" || !self.has_call_clipboard() || self.session.clipboard.is_some() || given("text") || given("html") {
            return Ok(());
        }
        Err("edit.paste: this call copied nothing, and what the person copied is not pasted for it: put an edit.copy {range} step before it in the same call, or write the values with range.setValues {range, values}".into())
    }

    /// The clipboard a lease request (`collaborationScope`) pastes: the person's, or for an agent's
    /// step (`asAgent`), asked for between its steps in the person's editor state, what the latest
    /// agent's call copied.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn lease_clipboard(&self, params: &Json) -> Option<&Clipboard> {
        if params["asAgent"] == true { self.call_clipboard.held.as_ref().map(|(_, clip)| clip) } else { self.session.clipboard.as_ref() }
    }

    /// The person's copy while it is still marked: the clipboard holds it, from this workbook, and
    /// its cells hold what they held when copied.
    pub(crate) fn copy_live(&self) -> Option<Copied> {
        let marked = self.copy_mark.as_ref()?;
        let clip = self.session.clipboard.as_ref()?;
        let doc = self.session.doc().ok()?;
        if clip.text != marked.text || clip.doc_uid != doc.uid || !unchanged(&clip.wb, doc, clip.sheet, clip.range) {
            return None;
        }
        Some(Copied { sheet: clip.sheet, range: clip.range, cut: clip.cut })
    }

    /// The person copied (cut): the grid marks it.
    pub(crate) fn copy_marked(&mut self) {
        self.copy_mark = self.session.clipboard.clone();
        self.copy_spent = None;
        self.edits += 1;
    }

    /// Ends the person's copy (Escape, Enter's paste, typing, the copied cells changed): its mark
    /// goes and the clipboard within the workbook empties; the system clipboard keeps its text, but
    /// a paste of that text is the copy that ended.
    pub(crate) fn end_copy(&mut self) {
        let Some(marked) = self.copy_mark.take() else { return };
        if self.session.clipboard.as_ref().is_some_and(|clip| clip.text == marked.text) {
            self.session.clipboard = None;
        }
        self.copy_spent = Some(marked);
        self.edits += 1;
    }

    /// Whether a person's paste of `params` would paste the copy that ended (Escape, Enter's paste,
    /// a cut pasted once, typing): nothing is pasted then. A copy whose cells changed ends here.
    pub(crate) fn paste_ended(&mut self, params: &Json) -> bool {
        if self.copy_mark.is_some() && self.copy_live().is_none() {
            if self.session.clipboard.as_ref().is_some_and(|clip| self.copy_mark.as_ref().is_some_and(|marked| marked.text == clip.text)) {
                // The copied cells changed: the copy ended.
                self.end_copy();
            } else {
                // The person's own edit emptied the clipboard (rows inserted, cells moved): the
                // system clipboard's text pastes as any other.
                self.copy_mark = None;
            }
        }
        if self.copy_mark.is_some() {
            return false;
        }
        // Its text alone does not tell it: a copied picture's is that of any other.
        self.copy_spent.as_ref().is_some_and(|spent| kition_sheet_engine::cmd::edit::gives(spent, params))
    }

    /// Before the person's Paste Special: a cut whose cells changed since (an agent inserted a row
    /// above them) ended, as [`Self::paste_ended`] has it, rather than move what is there now.
    pub(crate) fn end_changed_cut(&mut self) {
        if self.copy_mark.is_some() && self.copy_live().is_none() && self.session.clipboard.as_ref().is_some_and(|clip| clip.cut) {
            self.end_copy();
        }
    }

    /// After the person's paste: a cut's paste moved the cells and emptied the clipboard, which
    /// ends the copy (a cut pastes once).
    pub(crate) fn after_paste(&mut self) {
        if self.copy_mark.is_some() && self.session.clipboard.is_none() {
            self.end_copy();
        }
    }

    /// Enter on the target, the copy still marked: pastes it once and ends it.
    /// Answers whether it did.
    pub(crate) fn enter_pastes(&mut self) -> Result<bool, String> {
        if self.copy_live().is_none() {
            return Ok(false);
        }
        self.tab_run = None;
        self.session.execute("edit.paste", json!({})).map_err(engine_error)?;
        self.end_copy();
        Ok(true)
    }

    /// The marching ants: a dashed frame round the copied cells, on their sheet.
    pub(crate) fn copy_frame(&self) -> Option<RangeRef> {
        let copied = self.copy_live()?;
        let shown = self.session.doc().ok()?.wb.active_sheet;
        (copied.sheet == shown).then_some(copied.range)
    }
}

/// Whether `range` of sheet `sheet` holds in `now` what it held in `then`: the same workbook, or
/// the same cells (values, formulas, formatting), pictures and links in it.
fn unchanged(then: &Arc<Workbook>, now: &DocState, sheet: usize, range: RangeRef) -> bool {
    let (Some(old), Some(new)) = (then.sheets.get(sheet), now.wb.sheets.get(sheet)) else { return false };
    if Arc::ptr_eq(old, new) {
        return true;
    }
    if old.name != new.name {
        return false;
    }
    if !links(old, range).eq(links(new, range)) {
        return false;
    }
    // Two cells with a picture hold the same value whatever the pictures are.
    let (mut held, mut holds) = (pictures(old, range), pictures(new, range));
    loop {
        match (held.next(), holds.next()) {
            (None, None) => break,
            // A picture that was copied before its bytes came is still that picture.
            (Some((at, was)), Some((place, is))) if at == place && CellPicture::same(Some(&now.arrived(was)), Some(is)) => {}
            _ => return false,
        }
    }
    let mut count = 0usize;
    for (cell, held) in old.cells.iter_range(range) {
        count += 1;
        if count > COMPARED_CELLS {
            return true;
        }
        if new.cell(cell) != Some(held) {
            return false;
        }
    }
    new.cells.iter_range(range).take(count + 1).count() == count
}

/// The pictures in the cells of `range`, in order.
fn pictures(sheet: &Sheet, range: RangeRef) -> impl Iterator<Item = (&CellRef, &Arc<CellPicture>)> {
    sheet.cell_pictures.range(range.start..=range.end).filter(move |(cell, _)| range.contains(**cell))
}

/// The links of the cells of `range`, in order.
fn links(sheet: &Sheet, range: RangeRef) -> impl Iterator<Item = (&CellRef, &Hyperlink)> {
    sheet.hyperlinks.range(range.start..=range.end).filter(move |(cell, _)| range.contains(**cell))
}
