//! The `.ksheet` file as a KDM state (kit-data sheet.md Q1, Q8): the file holds the workbook's KDM
//! content (`content.json`, `kition-sheet-ksheet`), its state and nothing else. No formula
//! results (they are calculated again on open, as for the KDM state; those of a workbook in manual
//! calculation are an entry of their own, [`crate::results`]), no picture bytes (asset
//! references, [`crate::assets`]), no view state, and no history: the record of row and column
//! moves (`axisChanges`, `axisHistory`) the live KDM state keeps for ordering collaborators' changes
//! is left out of the file, and so is every deleted row and column (its tombstone) nothing else
//! names. A deleted line a reference still names (a range ending on it, say) stays: it is where
//! that reference resolves, so it is state. Opening a file gives the same document: its id, and
//! the ids of its objects.
//!
//! Entries of the container this build does not know are kept beside the document they were read
//! with ([`FileBase`]) and written back as they were (KitModel M25).

use std::collections::HashSet;
use std::sync::Arc;

use kition_kit::kdm::{ActorId, KDM_VERSION, KdmError, KdmState, ObjectId, Origin, Tx};
use kition_kit::session::{KitModel, MemoryBlobs};
use kition_sheet_calc::Calc;
use kition_sheet_calc::manual::same_entries;
use kition_sheet_ksheet::{self as ksheet, Container, Meta};
use kition_sheet_model::{Sheet, Workbook};
use serde_json::{Value, json};

use crate::{Result, SheetModel, kit_err, read_document, results};

/// The kit a `.ksheet` file is for.
const KIT: &str = "kit.sheet";

/// Whether `bytes` are a `.ksheet` file (by its first entry, without unzipping).
pub fn is_ksheet(bytes: &[u8]) -> bool {
    ksheet::is_container(bytes)
}

/// Why a file's content or a host's snapshot does not load: `newer-version: …`,
/// `not-a-sheet: …` or `damaged: …`.
fn refused(error: KdmError) -> crate::KitError {
    match error {
        KdmError::NewerSchema { .. } => kit_err(format!("newer-version: {error}")),
        KdmError::Schema(_) => kit_err(format!("not-a-sheet: {error}")),
        other => kit_err(format!("damaged: {other}")),
    }
}

/// A file's content loaded as a KDM state of `actor`; a host's snapshot is refused.
fn load_content(content: &[u8], actor: ActorId) -> Result<KdmState> {
    KdmState::load_content(SheetModel::schema(), content, actor).map_err(refused)
}

/// What a `.ksheet` file holds besides its content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileBase {
    /// The document the file holds.
    doc_id: String,
    /// Entries this build does not know, in the order read, written back as they were.
    extra: Vec<(String, Vec<u8>)>,
    /// The results of the content the file holds ([`results`]), written back beside the same one.
    results: Option<Vec<u8>>,
}

impl FileBase {
    /// The document the file holds.
    pub fn doc_id(&self) -> &str {
        &self.doc_id
    }
}

/// A `.ksheet` file, read: its content (`content.json`, for opening as a KDM state) and what else
/// it holds.
#[derive(Clone, Debug)]
pub struct OpenedFile {
    pub content: Vec<u8>,
    pub base: FileBase,
    /// The workbook with the results the file has for it, which is in manual calculation
    /// ([`crate::SheetSession::keep_results`]).
    pub held: Option<Workbook>,
}

/// The container's parts with the KDM state its content loads as, checked against `meta.json`. A
/// file holds content, never a host's snapshot (data model 7.4, C10): one with a `version` is
/// `damaged`, since read as a snapshot it would keep another session's line of changes and list
/// items naming no object (C13).
fn read(bytes: &[u8], actor: ActorId) -> Result<(Container, KdmState)> {
    let parts = ksheet::read(bytes).map_err(|error| kit_err(error.to_string()))?;
    let kdm_state = load_content(&parts.content, actor)?;
    let doc_id = kdm_state.doc_id().to_string();
    if parts.meta.doc_id != doc_id {
        return Err(kit_err(format!("damaged: meta.json names document {}, the content {doc_id}", parts.meta.doc_id)));
    }
    Ok((parts, kdm_state))
}

/// The document a `.ksheet` file holds, as a KDM state of `actor`: `not-a-sheet: …`, `damaged: …`
/// or `newer-version: …` for bytes it does not open.
pub fn open(bytes: &[u8], actor: ActorId) -> Result<KdmState> {
    read(bytes, actor).map(|(_, kdm_state)| kdm_state)
}

/// Reads a `.ksheet` file to edit and save again: its content, and what a save of the same
/// document writes back ([`save_file`]). Refuses what [`open`] refuses.
pub fn open_file(bytes: &[u8]) -> Result<OpenedFile> {
    let (parts, kdm_state) = read(bytes, ActorId::random())?;
    let content = kdm_state.content_snapshot().map_err(kit_err)?;
    let held = held(&parts, &kdm_state)?;
    let results = held.as_ref().and_then(|_| parts.extra.iter().find(|(name, _)| name == results::ENTRY)).map(|(_, entry)| entry.clone());
    Ok(OpenedFile { content, base: FileBase { doc_id: parts.meta.doc_id, extra: unknown(parts.extra), results }, held })
}

/// The entries this build does not know.
fn unknown(extra: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    extra.into_iter().filter(|(name, _)| name != results::ENTRY).collect()
}

/// The workbook of `kdm_state`, a file's, with the results that `parts`, the file's, have for it.
fn held(parts: &Container, kdm_state: &KdmState) -> Result<Option<Workbook>> {
    let Some((_, entry)) = parts.extra.iter().find(|(name, _)| name == results::ENTRY) else { return Ok(None) };
    let (mut workbook, _) = read_document(kdm_state, &MemoryBlobs::default()).map_err(kit_err)?;
    Ok(results::put(entry, &parts.content, &mut workbook).then_some(workbook))
}

/// The content a `.ksheet` file holds (`content.json`), for opening it as a KDM state.
pub fn content(bytes: &[u8]) -> Result<Vec<u8>> {
    open_file(bytes).map(|opened| opened.content)
}

/// The workbook a `.ksheet` file holds, naming its document (`identities.document`). Pictures
/// whose bytes are in the host's asset store read as empty until the editor hands them in.
pub fn decode(bytes: &[u8]) -> Result<Workbook> {
    let (parts, kdm_state) = read(bytes, ActorId::random())?;
    let mut workbook = match held(&parts, &kdm_state)? {
        Some(mut held) => {
            Calc::new().recalc_loaded(&mut held);
            held
        }
        None => {
            let (mut workbook, _) = read_document(&kdm_state, &MemoryBlobs::default()).map_err(kit_err)?;
            crate::recalc(&mut workbook);
            workbook
        }
    };
    workbook.identities.document = Some(kdm_state.doc_id().to_string());
    Ok(workbook)
}

/// The `.ksheet` file of `kdm_state`'s state, for a document no file was opened for: its content
/// without row and column history. The same state gives the same bytes.
pub fn encode(kdm_state: &KdmState) -> Result<Vec<u8>> {
    write(kdm_state, Vec::new(), &Results::None)
}

/// The `.ksheet` file `kdm_state` saves to. `base` is what its file held: when it is the same
/// document, the entries this build does not know are written back after the content, and beside an
/// unchanged content the results of a workbook in manual calculation; another document's are not.
pub fn save_file(kdm_state: &KdmState, base: Option<&FileBase>) -> Result<Vec<u8>> {
    let base = base_of(kdm_state, base);
    let results = base.and_then(|base| base.results.as_deref()).map_or(Results::None, Results::Read);
    write(kdm_state, extra_of(base), &results)
}

/// [`save_file`] of the workbook `shown`, which is `kdm_state`'s: in manual calculation the file has
/// the results it shows.
pub fn save_workbook(kdm_state: &KdmState, base: Option<&FileBase>, shown: &Workbook) -> Result<Vec<u8>> {
    write(kdm_state, extra_of(base_of(kdm_state, base)), &Results::Shown(shown))
}

/// `base`, when it is of the same document.
fn base_of<'a>(kdm_state: &KdmState, base: Option<&'a FileBase>) -> Option<&'a FileBase> {
    let doc_id = kdm_state.doc_id().to_string();
    base.filter(|base| base.doc_id == doc_id)
}

fn extra_of(base: Option<&FileBase>) -> Vec<(String, Vec<u8>)> {
    base.map(|base| base.extra.clone()).unwrap_or_default()
}

/// Where a file's results in manual calculation come from.
enum Results<'a> {
    None,
    /// The entry of the file that was read, which is of its content alone.
    Read(&'a [u8]),
    /// The workbook that is shown.
    Shown(&'a Workbook),
}

/// `bytes` (a `.ksheet` file) holding the document `snapshot` instead of its own (`file.fork`,
/// KitModel M7a): the content and `meta.json`'s docId are the snapshot's, everything else is as it
/// was, so a copy of the file keeps the entries this build does not know, and the results of a workbook
/// that is the same.
pub fn replace_kdm_state(bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>> {
    let parts = ksheet::read(bytes).map_err(|error| kit_err(error.to_string()))?;
    let kdm_state = KdmState::load(SheetModel::schema(), snapshot, ActorId::random()).map_err(refused)?;
    let mut shown = open_file(bytes)?.held;
    if let Some(held) = &shown {
        let (now, _) = read_document(&kdm_state, &MemoryBlobs::default()).map_err(kit_err)?;
        let same = |(a, b): (&Arc<Sheet>, &Arc<Sheet>)| a.name == b.name && same_entries(a, b);
        if held.sheets.len() != now.sheets.len() || !held.sheets.iter().zip(&now.sheets).all(same) {
            shown = None;
        }
    }
    write(&kdm_state, unknown(parts.extra), &shown.as_ref().map_or(Results::None, Results::Shown))
}

/// The file of `kdm_state`'s state with the entries `extra` after its content, and before them its
/// `results` in manual calculation.
fn write(kdm_state: &KdmState, mut extra: Vec<(String, Vec<u8>)>, results: &Results) -> Result<Vec<u8>> {
    let content = kdm_state.content_snapshot().map_err(kit_err)?;
    let droppable = unnamed_gone_lines(&content)?;
    let mut scratch = load_content(&content, ActorId::random())?;
    let mut failed = None;
    let result = scratch.transact(&Origin::system("file"), |tx| {
        without_history(tx, &droppable).map_err(|error| {
            let message = error.to_string();
            failed = Some(error);
            KdmError::Engine(message)
        })
    });
    if let Some(error) = failed {
        return Err(kit_err(error));
    }
    result.map_err(kit_err)?;
    let content = scratch.content_snapshot().map_err(kit_err)?;
    let entry = match results {
        Results::None => None,
        Results::Read(entry) => results::is_of(entry, &content).then(|| (results::ENTRY.to_owned(), entry.to_vec())),
        Results::Shown(shown) => results::entry(shown, &content),
    };
    if let Some(entry) = entry {
        extra.insert(0, entry);
    }
    let parts = Container {
        meta: Meta {
            kit: KIT.to_owned(),
            kdm: KDM_VERSION,
            schema_version: scratch.schema().schema_version,
            doc_id: scratch.doc_id().to_string(),
            ..Meta::default()
        },
        content,
        extra,
    };
    ksheet::write(&parts).map_err(|error| kit_err(error.to_string()))
}

/// The deleted rows and columns nothing names but their sheet's list (and what goes with them:
/// entries keyed by them, the move record): those a file leaves out.
fn unnamed_gone_lines(content: &[u8]) -> Result<HashSet<String>> {
    let content: Value = serde_json::from_slice(content).map_err(|error| kit_err(format!("damaged: {error}")))?;
    let Some(objects) = content.get("objects").and_then(Value::as_object) else { return Ok(HashSet::new()) };
    let gone: HashSet<&str> = objects
        .iter()
        .filter(|(_, object)| {
            matches!(object.get("$type").and_then(Value::as_str), Some("Row" | "Column")) && object.get("gone") == Some(&json!(true))
        })
        .map(|(id, _)| id.as_str())
        .collect();
    if gone.is_empty() {
        return Ok(HashSet::new());
    }
    let keyed_by_gone = |key: &str| key.split(':').any(|part| gone.contains(part));
    // The objects a file leaves out with the lines: the move record, and what entries keyed by a
    // deleted line hold.
    let mut skipped: HashSet<&str> = gone.clone();
    for (id, object) in objects {
        match object.get("$type").and_then(Value::as_str) {
            Some("Sheet") => {
                skipped.extend(object.get("axisChanges").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str));
                let entries = object.get("cells").and_then(Value::as_object).into_iter().flatten();
                skipped.extend(entries.filter(|(key, _)| keyed_by_gone(key)).filter_map(|(_, value)| value.as_str()));
            }
            // A comment on a deleted cell goes with it, and so do its comments.
            Some(crate::comments::THREAD) if on_gone(object, &gone) => {
                skipped.insert(id.as_str());
                skipped.extend(object.get("comments").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str));
            }
            _ => {}
        }
    }
    let mut named = String::new();
    for (id, object) in objects {
        if skipped.contains(id.as_str()) {
            continue;
        }
        let Some(fields) = object.as_object() else { continue };
        let sheet = fields.get("$type").and_then(Value::as_str) == Some("Sheet");
        for (field, value) in fields {
            if sheet && matches!(field.as_str(), "rows" | "columns" | "axisChanges" | "axisHistory") {
                continue;
            }
            if sheet && matches!(field.as_str(), "cells" | "hyperlinks") {
                for (key, entry) in value.as_object().into_iter().flatten() {
                    if !keyed_by_gone(key) {
                        named.push_str(key);
                        named.push_str(&entry.to_string());
                    }
                }
                continue;
            }
            named.push_str(&value.to_string());
        }
    }
    Ok(gone.into_iter().filter(|line| !named.contains(line)).map(str::to_owned).collect())
}

/// Whether a thread (as content JSON) is anchored on a cell of a deleted line.
fn on_gone(thread: &Value, gone: &HashSet<&str>) -> bool {
    match thread.pointer("/anchor/ids").and_then(Value::as_array).map(Vec::as_slice) {
        Some([_, row, col]) => [row, col].iter().any(|line| line.as_str().is_some_and(|line| gone.contains(line))),
        _ => false,
    }
}

/// Leaves the record of row and column moves out, and the deleted rows and columns in
/// `droppable` with what is keyed by them (a cell, a comment, a link left on them) (Q8).
fn without_history(tx: &mut Tx<'_>, droppable: &HashSet<String>) -> std::result::Result<bool, KdmError> {
    let root = crate::root_id();
    for sheet in tx.list_items(&root, "sheets")? {
        if !tx.exists(&sheet) {
            continue;
        }
        let mut dropped = HashSet::new();
        for field in ["rows", "columns"] {
            let lines = tx.list_items(&sheet, field)?;
            for (index, line) in lines.iter().enumerate().rev() {
                if droppable.contains(line.as_str()) && tx.exists(line) {
                    tx.list_remove(&sheet, field, index)?;
                    tx.delete(line)?;
                    dropped.insert(line.as_str().to_owned());
                }
            }
        }
        if !dropped.is_empty() {
            for field in ["cells", "hyperlinks"] {
                for (key, value) in tx.map_entries(&sheet, field)? {
                    if !key.split(':').any(|part| dropped.contains(part)) {
                        continue;
                    }
                    if field == "cells"
                        && let Some(cell) = crate::cells::object_of(tx, &value)
                    {
                        tx.delete(&cell)?;
                    }
                    tx.map_delete(&sheet, field, &key)?;
                }
            }
            for (key, thread) in crate::comments::entries(tx, &sheet)? {
                if key.split(':').any(|part| dropped.contains(part)) {
                    crate::comments::delete(tx, &thread)?;
                }
            }
        }
        let changes: Vec<ObjectId> = tx.list_items(&sheet, "axisChanges")?;
        for index in (0..changes.len()).rev() {
            tx.list_remove(&sheet, "axisChanges", index)?;
        }
        for change in &changes {
            if tx.exists(change) {
                tx.delete(change)?;
            }
        }
        if tx.get(&sheet, "axisHistory")? != Value::Null {
            tx.set(&sheet, "axisHistory", Value::Null)?;
        }
    }
    Ok(true)
}
