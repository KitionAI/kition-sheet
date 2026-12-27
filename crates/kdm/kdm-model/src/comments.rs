//! Comments as the document's threads (KitModel M23, kit-data sheet.md Q3): a cell's comment is a
//! `CommentThread` anchored to the cell (`anchor`: `{ids: [sheet, row, col], page: sheet, label:
//! "B7"}`, the ids of [`crate::comment_anchor`]), holding its `Comment`s in order: the first is the
//! comment itself, the rest its replies. Each `Comment` has its writer's principal (`author`; empty
//! for a comment read from a file or written by the engine), their display name (`name`), its
//! `body` (a KDM `text`: two people editing it at once merge by character) and when it was written
//! (`created`), and what the file said of it: its id there (`uid`), its writer's person there
//! (`person`), when the file says it was written (`written`, the threaded comment's `dT`; kept
//! apart from `created`, which the file does not hold) and the people it mentions (`mentions`). The thread has `resolved`, `kind` (`note`,
//! an Office note; `thread`, a threaded comment) and `hidden` (a note shown only on hover); a note
//! also its text as the file's runs (`note`, marked as a cell's text is, with the writer's name
//! line the file starts it with) and its box (`shape`). A thread about a range of cells, not only
//! its own, has the range as a comment anchor of five ids (`range`: `{ids: [sheet, top, left,
//! bottom, right]}`, the lines' objects, as [`crate::comment_anchor`] names a range).
//!
//! Nothing in the content points at a thread: a sheet's comments are the threads anchored on it,
//! found by their anchors, and a principal that may only comment changes only these objects.
//!
//! A `Comment` object's id is made from the comment's own ([`kition_sheet_model::comment_key`]: a
//! KDM object id derived from the threaded comment's GUID the file keeps, so the same file read
//! again names it the same), a `CommentThread`'s from its first comment's
//! ([`kition_sheet_model::thread_key`]): the ids the engine's comment commands, `comment.list` and
//! the comments part name them by, so the embed's comment events (`thread:<id>`, `comment:<id>`)
//! name them alike, and the tool ids are the same (`thread:<id>`, `comment:<id>`): others' changes
//! of a thread or a comment are told under its id, so a write holding one cell's comment is not
//! touched by a comment made or changed on another cell. A thread moved to another cell keeps its
//! object, and so its id; its `address` is kept current by the writer as rows and columns move.
//! Deleting a thread deletes its comments; deleting the comment that opened it leaves its replies
//! in it, under the id it had.
//!
//! A thread whose cells were deleted (their row, their column, they themselves, their sheet) stays,
//! and its anchor names no objects any more, only what they were: `{label: "Sheet1!B4", quote}`
//! ([`kition_sheet_model::LostThread`], the thread's `address` and `range` empty). A note is its
//! cell's own and is deleted with it.

use std::collections::{HashMap, HashSet};

use kition_kit::kdm::{KdmState, ObjectId, Tx};
use kition_kit::session::{TextRun as Marked, write_rich_text, write_text};
use kition_sheet_formula::printer::quote_sheet;
use kition_sheet_model::{Comment, CommentInfo, LostThread, Mention, NoteShape, RichText, Sheet, TextRun, Workbook};
use serde_json::{Map, Value, json};

use crate::KdmResult;

pub(crate) const THREAD: &str = "CommentThread";
pub(crate) const COMMENT: &str = "Comment";
const BODY: &str = "body";
/// A note's text as the file's runs.
const NOTE: &str = "note";

/// The cell key (`<row>:<col>`) of a thread anchored on a cell of `sheet`, from its anchor.
fn key_of(anchor: &Value, sheet: &ObjectId) -> Option<String> {
    match anchor.get("ids")?.as_array()?.as_slice() {
        [on, row, col] if on.as_str() == Some(sheet.as_str()) => Some(crate::write::cell_key(row.as_str()?, col.as_str()?)),
        _ => None,
    }
}

/// The anchor of a thread on the cell `key` (`<row>:<col>` of line objects) of `sheet`.
fn anchor(sheet: &ObjectId, key: &str, address: &str) -> Value {
    let (row, col) = key.split_once(':').unwrap_or((key, ""));
    let label = address.rsplit_once('!').map_or(address, |(_, cell)| cell);
    json!({ "ids": [sheet.as_str(), row, col], "page": sheet.as_str(), "label": label })
}

/// The `range` of a thread about the cells from `first` to `last` (cell keys `<row>:<col>`) of
/// `sheet`.
fn range_value(sheet: &ObjectId, first: &str, last: &str) -> Value {
    let (top, left) = first.split_once(':').unwrap_or((first, ""));
    let (bottom, right) = last.split_once(':').unwrap_or((last, ""));
    json!({ "ids": [sheet.as_str(), top, left, bottom, right], "page": sheet.as_str() })
}

/// The cell keys (`<row>:<col>`) of the first and last cells of `thread`'s range on `sheet`;
/// `None` for a thread about its cell alone.
pub(crate) fn range_keys(kdm_state: &KdmState, thread: &ObjectId, sheet: &ObjectId) -> Option<(String, String)> {
    let v = kdm_state.get(thread, "range").ok()?;
    match v.get("ids")?.as_array()?.as_slice() {
        [on, top, left, bottom, right] if on.as_str() == Some(sheet.as_str()) => {
            Some((crate::write::cell_key(top.as_str()?, left.as_str()?), crate::write::cell_key(bottom.as_str()?, right.as_str()?)))
        }
        _ => None,
    }
}

/// Every thread anchored on a cell of `sheet`, by its cell key, ordered by key then object (the
/// first of two threads on one cell is that cell's comment; the other is on none, [`part`]).
pub(crate) fn entries(tx: &Tx<'_>, sheet: &ObjectId) -> KdmResult<Vec<(String, ObjectId)>> {
    let mut out = Vec::new();
    for thread in tx.objects_of_type(THREAD) {
        if let Some(key) = key_of(&tx.get(&thread, "anchor")?, sheet) {
            out.push((key, thread));
        }
    }
    out.sort();
    Ok(out)
}

/// [`entries`] as `kdm_state` holds them.
pub(crate) fn entries_of(kdm_state: &KdmState, sheet: &ObjectId) -> Vec<(String, ObjectId)> {
    let mut out: Vec<(String, ObjectId)> = kdm_state
        .objects_of_type(THREAD)
        .into_iter()
        .filter_map(|thread| Some((key_of(&kdm_state.get(&thread, "anchor").ok()?, sheet)?, thread)))
        .collect();
    out.sort();
    out
}

/// The threads anchored on `sheet`'s cells by cell key, the first of each key's (see
/// [`entries`]): what [`write`] and [`remove`] look a cell's thread up in, read once for a write of
/// many comments rather than once for each.
pub(crate) type Threads = HashMap<String, ObjectId>;

/// [`Threads`] of `sheet`.
pub(crate) fn threads(tx: &Tx<'_>, sheet: &ObjectId) -> KdmResult<Threads> {
    let mut out = Threads::new();
    for (key, thread) in entries(tx, sheet)? {
        out.entry(key).or_insert(thread);
    }
    Ok(out)
}

/// Makes `id`'s body read `new`, given that the view read `old` there (`None`: not known): only
/// the changed characters are written when the field holds `old`, so concurrent typing elsewhere
/// in it stays; otherwise the whole text is replaced. Answers whether it wrote.
fn put_text(tx: &mut Tx<'_>, id: &ObjectId, old: Option<&str>, new: &str) -> KdmResult<bool> {
    let len = tx.text_len(id, BODY)?;
    match old.filter(|old| old.chars().count() == len) {
        Some(old) if old == new => Ok(false),
        Some(old) => {
            write_text(tx, id, BODY, old, new).map_err(crate::kdm_err)?;
            Ok(true)
        }
        None if tx.text(id, BODY)? == new => Ok(false),
        None => {
            if len > 0 {
                tx.text_delete(id, BODY, 0, len)?;
            }
            if !new.is_empty() {
                tx.text_insert(id, BODY, 0, new)?;
            }
            Ok(len > 0 || !new.is_empty())
        }
    }
}

fn set(tx: &mut Tx<'_>, id: &ObjectId, field: &str, v: Value) -> KdmResult<bool> {
    if tx.get(id, field)? == v {
        return Ok(false);
    }
    tx.set(id, field, v)?;
    Ok(true)
}

/// A note's box as the KDM state stores it; its border colour only when the file gave one.
fn shape_value(b: &NoteShape) -> Value {
    let mut v = json!({ "anchor": b.anchor, "style": b.style, "fill": b.fill });
    if !b.stroke.is_empty() {
        v["stroke"] = json!(b.stroke);
    }
    v
}

fn registers(c: &Comment) -> Map<String, Value> {
    [
        ("kind".to_owned(), json!(if c.threaded { "thread" } else { "note" })),
        ("resolved".to_owned(), json!(c.resolved)),
        ("hidden".to_owned(), json!(c.hidden)),
        ("shape".to_owned(), c.shape.as_ref().map_or(Value::Null, shape_value)),
    ]
    .into_iter()
    .collect()
}

/// One comment of a thread as the view holds it: its writer's name, its text and what the file
/// said of it.
type Message = (String, String, CommentInfo);

/// The thread's comments as the view holds them: the comment itself, then its replies.
fn messages(c: &Comment) -> Vec<Message> {
    std::iter::once((c.author.clone(), c.text.clone(), c.info.clone()))
        .chain(c.replies.iter().enumerate().map(|(i, (name, text))| (name.clone(), text.clone(), c.reply_info(i))))
        .collect()
}

/// A string register: `null` when empty.
fn string_or_null(s: &str) -> Value {
    if s.is_empty() { Value::Null } else { json!(s) }
}

/// The registers a comment's `info` writes.
fn info_registers(info: &CommentInfo) -> [(&'static str, Value); 5] {
    let mentions = if info.mentions.is_empty() {
        Value::Null
    } else {
        info.mentions.iter().map(|m| json!({ "person": m.person, "id": m.id, "start": m.start, "length": m.length })).collect()
    };
    [
        ("author", json!(info.principal)),
        ("uid", string_or_null(&info.id)),
        ("person", string_or_null(&info.person)),
        ("written", string_or_null(&info.created)),
        ("mentions", mentions),
    ]
}

/// A note's runs as the marked runs of its `note` text (empty: none kept).
fn note_runs(rich: Option<&RichText>) -> Vec<Marked> {
    rich.map(|r| r.runs.iter().map(|run| Marked { insert: run.text.clone(), attributes: crate::marks::font_marks(&run.font) }).collect())
        .unwrap_or_default()
}

/// Makes the thread's `note` text hold `rich`'s runs. Answers whether it wrote.
fn put_note(tx: &mut Tx<'_>, id: &ObjectId, rich: Option<&RichText>) -> KdmResult<bool> {
    let old = tx.text_delta(id, NOTE).unwrap_or_default();
    let new = note_runs(rich);
    if old == new {
        return Ok(false);
    }
    write_rich_text(tx, id, NOTE, &old, &new).map_err(crate::kdm_err)?;
    Ok(true)
}

/// The object id of comment `n` of a thread (0 its first) with `info`, on the cell `address`
/// (`<sheet id>!<cell>`): [`kition_sheet_model::comment_key`].
fn comment_object(info: &CommentInfo, address: &str, n: usize) -> ObjectId {
    ObjectId::from_string(kition_sheet_model::comment_key(&info.id, || format!("{address}/{n}")))
}

/// The object id of the thread `c` on the cell `address`: the one it keeps ([`Comment::thread`]),
/// else its first comment's ([`kition_sheet_model::thread_key`]).
fn thread_object(c: &Comment, address: &str) -> ObjectId {
    if !c.thread.is_empty() {
        return ObjectId::from_string(c.thread.clone());
    }
    ObjectId::from_string(kition_sheet_model::thread_key(comment_object(&c.info, address, 0).as_str()))
}

/// Makes an object of type `ty` under the id `wanted`, else (the id taken) under a new one.
fn create_named(tx: &mut Tx<'_>, ty: &str, wanted: &ObjectId, fields: Map<String, Value>) -> KdmResult<ObjectId> {
    match tx.create_with_id(ty, wanted, fields.clone()) {
        Ok(id) => Ok(id),
        Err(_) => Ok(tx.create(ty, fields)?),
    }
}

/// A thread taken off its cell by a write, with the sheet and the cell key it was on: for the cell it
/// moved to, of any sheet. Those that no cell took are deleted at the end ([`delete_spare`]).
pub(crate) type Spare = Vec<(ObjectId, ObjectId, String)>;

/// Whether the thread `id` is on the cell `key` of `sheet`.
fn is_on(tx: &Tx<'_>, id: &ObjectId, sheet: &ObjectId, key: &str) -> bool {
    tx.exists(id) && tx.get(id, "anchor").is_ok_and(|anchor| key_of(&anchor, sheet).as_deref() == Some(key))
}

/// Writes `after` as the comment on the cell `key` of `sheet`, whose view held `before` (`None`:
/// none, or not known): its thread keeps its object (one moved from another cell or sheet too), its
/// registers set where they differ, its comments' bodies written by character, comments added and
/// removed. A thread on the cell that is another's (one moved away, one replaced) is set aside in
/// `spare`; one that `threads` has there still and that lost the cell ([`write_lost`]) is not. `range`:
/// the cell keys of the first and last cells of the range a thread is about. Answers whether it wrote.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write(
    tx: &mut Tx<'_>,
    threads: &mut Threads,
    spare: &mut Spare,
    sheet: &ObjectId,
    (key, address): (&str, &str),
    range: Option<(&str, &str)>,
    before: Option<&Comment>,
    after: &Comment,
) -> KdmResult<bool> {
    let range = range.map_or(Value::Null, |(first, last)| range_value(sheet, first, last));
    let wanted = thread_object(after, address);
    let mut before = before;
    let held = threads.remove(key).filter(|id| is_on(tx, id, sheet, key)).and_then(|id| {
        if id == wanted {
            threads.insert(key.to_owned(), id.clone());
            return Some(id);
        }
        spare.push((id, sheet.clone(), key.to_owned()));
        None
    });
    let id = match held {
        Some(id) => id,
        // The thread moved here from another cell: its object comes with it.
        None if tx.exists(&wanted) && tx.object_type(&wanted).ok().as_deref() == Some(THREAD) => {
            threads.retain(|_, id| *id != wanted);
            threads.insert(key.to_owned(), wanted.clone());
            before = None;
            wanted
        }
        None => {
            let mut fields = registers(after);
            fields.insert("address".to_owned(), json!(address));
            fields.insert("anchor".to_owned(), anchor(sheet, key, address));
            fields.insert("range".to_owned(), range);
            fields.retain(|_, v| !v.is_null());
            let id = create_named(tx, THREAD, &wanted, fields)?;
            put_note(tx, &id, after.rich.as_ref())?;
            write_messages(tx, &id, address, &[], &messages(after))?;
            threads.insert(key.to_owned(), id);
            return Ok(true);
        }
    };
    let mut wrote = set(tx, &id, "address", json!(address))?;
    wrote |= set(tx, &id, "anchor", anchor(sheet, key, address))?;
    wrote |= set(tx, &id, "range", range)?;
    for (field, v) in registers(after) {
        wrote |= set(tx, &id, &field, v)?;
    }
    wrote |= put_note(tx, &id, after.rich.as_ref())?;
    wrote |= write_messages(tx, &id, address, &before.map(messages).unwrap_or_default(), &messages(after))?;
    Ok(wrote)
}

/// The anchor of a thread whose cells are gone: what they were.
fn lost_anchor(lost: &LostThread) -> Value {
    let mut anchor = json!({ "label": lost.label });
    if !lost.quote.is_empty() {
        anchor["quote"] = json!(lost.quote);
    }
    anchor
}

/// Writes the workbook's threads without a cell (`after`; `before` as the view held them), each
/// keeping its object. Before the sheets are written: a thread that lost its cell is on none when
/// the cell's comments are looked for, and so is one that shares its cell with another thread and is
/// read as without one. Answers whether it wrote.
pub(crate) fn write_lost(tx: &mut Tx<'_>, before: &[LostThread], after: &[LostThread]) -> KdmResult<bool> {
    let mut wrote = false;
    for lost in after {
        let wanted = thread_object(&lost.comment, &lost.label);
        let held = tx.exists(&wanted) && tx.object_type(&wanted).ok().as_deref() == Some(THREAD);
        let known = before.iter().find(|was| thread_object(&was.comment, &was.label) == wanted);
        if held && known == Some(lost) && tx.get(&wanted, "anchor")?.get("ids").is_none() {
            continue;
        }
        let mut fields = registers(&lost.comment);
        fields.insert("anchor".to_owned(), lost_anchor(lost));
        fields.insert("address".to_owned(), Value::Null);
        fields.insert("range".to_owned(), Value::Null);
        let id = if held {
            for (field, v) in fields {
                wrote |= set(tx, &wanted, &field, v)?;
            }
            wanted
        } else {
            fields.retain(|_, v| !v.is_null());
            wrote = true;
            create_named(tx, THREAD, &wanted, fields)?
        };
        let was = known.map(|was| messages(&was.comment)).unwrap_or_default();
        wrote |= write_messages(tx, &id, &lost.label, &was, &messages(&lost.comment))?;
    }
    Ok(wrote)
}

/// Deletes the threads without a cell the view held (`before`) and `after` holds no more, after the
/// sheets are written: one that is on a cell again stays. Answers whether it deleted any.
pub(crate) fn delete_lost(tx: &mut Tx<'_>, before: &[LostThread], after: &Workbook) -> KdmResult<bool> {
    let kept: HashSet<ObjectId> = after.lost_threads.iter().map(|lost| thread_object(&lost.comment, &lost.label)).collect();
    let on_a_cell = |id: &ObjectId| {
        let on = |sheet: &Sheet| sheet.comments.iter().any(|(at, c)| thread_object(c, &format!("{}!{at}", sheet.sheet_id)) == *id);
        after.sheets.iter().any(|sheet| on(sheet))
    };
    let mut deleted = false;
    for lost in before {
        let id = thread_object(&lost.comment, &lost.label);
        if !kept.contains(&id) && tx.exists(&id) && !on_a_cell(&id) {
            delete(tx, &id)?;
            deleted = true;
        }
    }
    Ok(deleted)
}

/// Takes `id`, on a cell of the sheet named `sheet` that is there no more, off it: a thread stays
/// without a cell, a note goes with its own.
pub(crate) fn lose(tx: &mut Tx<'_>, id: &ObjectId, sheet: &str) -> KdmResult<()> {
    if tx.get(id, "kind")? == json!("note") {
        return delete(tx, id);
    }
    take_off(tx, id, sheet)
}

/// Leaves the thread `id`, on a cell of the sheet named `sheet`, without a cell.
fn take_off(tx: &mut Tx<'_>, id: &ObjectId, sheet: &str) -> KdmResult<()> {
    let label = tx.get(id, "anchor")?.get("label").and_then(Value::as_str).unwrap_or_default().to_owned();
    set(tx, id, "anchor", json!({ "label": format!("{}!{label}", quote_sheet(sheet)) }))?;
    set(tx, id, "address", Value::Null)?;
    set(tx, id, "range", Value::Null)?;
    Ok(())
}

/// Two people may have commented on one cell at the same time. A cell has one comment, so the first by
/// its object is that, and every other stays as a thread without a cell, a note too: nobody deleted
/// what it says. Answers whether there was one.
pub(crate) fn part(tx: &mut Tx<'_>) -> KdmResult<bool> {
    let mut threads = tx.objects_of_type(THREAD);
    threads.sort();
    let mut taken = HashSet::new();
    let mut parted = false;
    for id in threads {
        let anchor = tx.get(&id, "anchor")?;
        let Some(ids) = anchor.get("ids").and_then(Value::as_array) else { continue };
        let ids: Vec<&str> = ids.iter().filter_map(Value::as_str).collect();
        let [sheet, _, _] = ids.as_slice() else { continue };
        let sheet = ObjectId::from_string(*sheet);
        if taken.insert(ids.join(":")) || !tx.exists(&sheet) {
            continue;
        }
        let name = tx.get(&sheet, "name")?.as_str().unwrap_or_default().to_owned();
        set(tx, &id, "kind", json!("thread"))?;
        take_off(tx, &id, &name)?;
        parted = true;
    }
    Ok(parted)
}

/// The threads of `kdm_state` that are on no cell: all but those `placed` has as their cell's comment
/// (`false`: on a cell whose comment is another, see [`part`]). `named`: a sheet's name by its object.
pub(crate) fn read_lost(kdm_state: &KdmState, placed: &HashMap<ObjectId, bool>, named: impl Fn(&str) -> Option<String>) -> Vec<LostThread> {
    let mut out = Vec::new();
    for id in kdm_state.objects_of_type(THREAD).into_iter().filter(|id| placed.get(id) != Some(&true)) {
        let Some(mut comment) = read(kdm_state, &id).filter(|comment| comment.threaded || placed.contains_key(&id)) else { continue };
        comment.threaded = true;
        let anchor = kdm_state.get(&id, "anchor").unwrap_or_default();
        let said = |key: &str| anchor.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        // One a merge left on a deleted cell still names its objects, and its cell without a sheet.
        let sheet = anchor.pointer("/ids/0").and_then(Value::as_str).and_then(&named);
        let label = match sheet {
            Some(sheet) => format!("{}!{}", quote_sheet(&sheet), said("label")),
            None => said("label"),
        };
        out.push(LostThread { label, quote: said("quote"), comment });
    }
    out
}

/// Deletes the threads that were set aside and are where they were: no cell took them. After every
/// sheet is written. Answers whether it deleted any.
pub(crate) fn delete_spare(tx: &mut Tx<'_>, spare: Spare) -> KdmResult<bool> {
    let mut deleted = false;
    for (id, sheet, key) in spare {
        if is_on(tx, &id, &sheet, &key) {
            delete(tx, &id)?;
            deleted = true;
        }
    }
    Ok(deleted)
}

/// Makes `thread`'s comments `after`, given that the view held `before`: a comment keeps the
/// object of its id ([`comment_object`], on the cell `address`), the rest are made under theirs
/// or deleted.
fn write_messages(tx: &mut Tx<'_>, thread: &ObjectId, address: &str, before: &[Message], after: &[Message]) -> KdmResult<bool> {
    let mut seen = HashSet::new();
    let old: Vec<ObjectId> = tx
        .list_items(thread, "comments")?
        .into_iter()
        .filter(|o| tx.exists(o) && seen.insert(o.clone()) && tx.object_type(o).ok().as_deref() == Some(COMMENT))
        .collect();
    let before = if before.len() == old.len() { before } else { &[] };
    let mut wrote = false;
    let mut out = Vec::with_capacity(after.len());
    let mut taken = HashSet::new();
    for (k, (name, text, info)) in after.iter().enumerate() {
        let wanted = comment_object(info, address, k);
        let kept = old.iter().position(|o| *o == wanted).filter(|i| taken.insert(*i));
        match kept.map(|i| (i, wanted.clone())) {
            Some((i, id)) => {
                wrote |= set(tx, &id, "name", json!(name))?;
                for (field, v) in info_registers(info) {
                    // A comment that names only its principal shows it as its name: kept.
                    if field == "author" && info.principal.is_empty() {
                        continue;
                    }
                    wrote |= set(tx, &id, field, v)?;
                }
                wrote |= put_text(tx, &id, before.get(i).map(|(_, t, _)| t.as_str()), text)?;
                out.push(id);
            }
            None => {
                // An unknown time, id or person is left out.
                let fields =
                    [("name", json!(name))].into_iter().chain(info_registers(info)).filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.to_owned(), v));
                let id = create_named(tx, COMMENT, &wanted, fields.collect())?;
                tx.text_insert(&id, BODY, 0, text)?;
                wrote = true;
                out.push(id);
            }
        }
    }
    let keep: HashSet<&ObjectId> = out.iter().collect();
    for id in &old {
        if !keep.contains(id) {
            tx.delete(id)?;
            wrote = true;
        }
    }
    wrote |= kition_kit::kdm::list::sync_list(tx, thread, "comments", &out)? > 0;
    Ok(wrote)
}

/// Deletes a thread and its comments.
pub(crate) fn delete(tx: &mut Tx<'_>, id: &ObjectId) -> KdmResult<()> {
    for comment in tx.list_items(id, "comments")? {
        if tx.exists(&comment) {
            tx.delete(&comment)?;
        }
    }
    if tx.exists(id) {
        tx.delete(id)?;
    }
    Ok(())
}

/// Takes the thread off the cell `key` of `sheet`, which has none now, unless it is on another cell
/// already. A sheet written later may have it.
pub(crate) fn remove(tx: &Tx<'_>, threads: &mut Threads, spare: &mut Spare, sheet: &ObjectId, key: &str) {
    if let Some(id) = threads.remove(key).filter(|id| is_on(tx, id, sheet, key)) {
        spare.push((id, sheet.clone(), key.to_owned()));
    }
}

/// A comment from a thread; `None` when it names none, or holds no comment.
pub(crate) fn read(kdm_state: &KdmState, id: &ObjectId) -> Option<Comment> {
    if kdm_state.object_type(id).ok().as_deref() != Some(THREAD) {
        return None;
    }
    let string = |id: &ObjectId, field: &str| kdm_state.get(id, field).ok().and_then(|v| v.as_str().map(str::to_owned));
    let flag = |field: &str| kdm_state.get(id, field).ok().and_then(|v| v.as_bool()).unwrap_or(false);
    let mut seen = HashSet::new();
    let mut messages = kdm_state
        .list(id, "comments")
        .unwrap_or_default()
        .into_iter()
        .filter(|c| seen.insert(c.clone()) && kdm_state.object_type(c).ok().as_deref() == Some(COMMENT))
        .map(|c| {
            // The name the writer had; a comment made with only a principal shows that.
            let name = string(&c, "name").filter(|name| !name.is_empty()).or_else(|| string(&c, "author")).unwrap_or_default();
            let mentions = kdm_state
                .get(&c, "mentions")
                .ok()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default()
                .iter()
                .map(|m| Mention {
                    person: m["person"].as_str().unwrap_or_default().to_owned(),
                    id: m["id"].as_str().unwrap_or_default().to_owned(),
                    start: m["start"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
                    length: m["length"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
                })
                .collect();
            // The writer's principal beside the name they wrote with; a comment with only a
            // principal is that principal's by name.
            let principal = string(&c, "name").filter(|name| !name.is_empty()).and(string(&c, "author")).unwrap_or_default();
            let info = CommentInfo {
                principal,
                id: string(&c, "uid").unwrap_or_default(),
                person: string(&c, "person").unwrap_or_default(),
                created: string(&c, "written").unwrap_or_default(),
                mentions,
            };
            (name, kdm_state.text(&c, BODY).unwrap_or_default(), info)
        });
    let (author, text, info) = messages.next()?;
    let (replies, reply_info): (Vec<_>, Vec<_>) = messages.map(|(name, text, info)| ((name, text), info)).unzip();
    let runs = kdm_state.text_delta(id, NOTE).unwrap_or_default();
    // A note's runs; a name line with no font is kept as one plain run.
    let rich = (!runs.is_empty()).then(|| {
        crate::marks::rich_of(&runs)
            .unwrap_or_else(|| RichText { runs: vec![TextRun::new(runs.iter().map(|r| r.insert.as_str()).collect::<String>(), Default::default())] })
    });
    let shape = kdm_state.get(id, "shape").ok().filter(|v| !v.is_null()).and_then(|v| {
        Some(NoteShape {
            anchor: serde_json::from_value(v.get("anchor")?.clone()).ok()?,
            style: v.get("style")?.as_str()?.to_owned(),
            fill: v.get("fill")?.as_str()?.to_owned(),
            stroke: v.get("stroke").and_then(Value::as_str).unwrap_or_default().to_owned(),
        })
    });
    // Its own comment does not name the thread: the one that opened it was deleted.
    let own = info.id.is_empty() || kition_sheet_model::thread_key(&kition_sheet_model::comment_key(&info.id, String::new)) == id.as_str();
    let mut comment = Comment {
        author,
        text,
        replies,
        threaded: string(id, "kind").as_deref() != Some("note"),
        resolved: flag("resolved"),
        // Left out, a note is hidden until hovered, as a new note is.
        hidden: kdm_state.get(id, "hidden").ok().and_then(|v| v.as_bool()).unwrap_or(true),
        info,
        reply_info,
        rich,
        shape,
        // Its range, by its lines, is the reader's to find (see [`range_keys`]).
        range: None,
        thread: if own { String::new() } else { id.to_string() },
    };
    comment.tidy();
    Some(comment)
}
