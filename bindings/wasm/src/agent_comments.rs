//! The comment commands as an agent and a host's steps call them: in the one form every kit gives
//! them (KitCommon section 3, `kition_kit::comments`). A thread is named by its `thread:…` id, a
//! comment by its `comment:…` id, and a place by an `anchor`, the cell or range with its sheet; who
//! writes is the caller. The editor's own calls name a cell or mean the selection, which the engine
//! reads (`cmd::insert`).

use std::sync::OnceLock;

use kition_kit::KitCommand;
use kition_kit::comments::{Anchors, COMMANDS, COMMENT, MAX_BODY, Role, THREAD, WRITES};
use kition_kit::kdm::Tx;
use kition_kit::kdm::comment::CommentAnchor;
use kition_kit::session::KitError;
use kition_sheet_engine::cmd::insert::{On, Thread, every_thread};
use kition_sheet_engine::core::{CellRef, RangeRef};
use kition_sheet_engine::model::Workbook;
use serde_json::{Value, json};

/// Whether `command` is one of the seven every kit has in one form.
pub(crate) fn shared(command: &str) -> bool {
    COMMANDS.contains(&command)
}

/// Where a thread goes, as the refusal of another form writes it.
const PLACE: &str = "{\"label\": \"Sheet1!B4\"}, the cell with its sheet, or a range (\"Sheet1!B4:C9\"), as comment.list gives it";

/// A thread's place in a workbook: the cell or range its `label` names.
struct Cells;

impl Anchors for Cells {
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "x-khp-type": "kdm.CommentAnchor",
            "additionalProperties": false,
            "description": "Where the thread is: `label` is the cell with its sheet, {label: \"Sheet1!B4\"}, or a range, {label: \"Sheet1!B4:C9\"}, as comment.list gives it",
            "properties": {
                "label": { "type": "string", "required": true, "description": "The cell with its sheet, \"Sheet1!B4\", or a range, \"Sheet1!B4:C9\"" },
                "page": { "type": "string", "description": "The sheet's name, which `label` says already" },
                "quote": { "type": "string", "description": "What the cell showed: read only, it places nothing" },
            },
        })
    }

    fn notation(&self) -> String {
        "{ label: string, page?: string, quote?: string }".into()
    }

    /// The workbook places its threads itself (`cmd::insert`), never through the KDM state.
    fn check(&self, _: &Tx<'_>, _: &Value) -> kition_kit::session::Result<CommentAnchor> {
        Err(KitError::new(format!("a workbook's comment is on a cell: {PLACE}")))
    }
}

/// The parameters each command takes of an agent.
fn takes(command: &str) -> &'static [&'static str] {
    match command {
        "comment.list" => &["resolved", "author"],
        "comment.add" => &["anchor", "body", "mentions"],
        "comment.reply" | "comment.edit" => &["id", "body", "mentions"],
        "comment.resolve" => &["id", "resolved"],
        "comment.move" => &["id", "anchor"],
        _ => &["id"],
    }
}

/// What a person alone gives a comment command, and what is so without it.
const PERSONS: [(&str, &str); 3] = [
    ("name", "a comment carries its writer's own name"),
    ("author", "the caller is who writes, changes, moves or deletes"),
    ("created", "a comment is dated when it is written"),
];

/// Refuses a call of `command` by one who may only read, one that gives what is a person's to give
/// (who writes, and when), and one that names its thread, comment or place another way than by `id`
/// and `anchor`.
pub(crate) fn refuse(command: &str, params: &Value, role: Role) -> Result<(), String> {
    if role == Role::View && WRITES.contains(&command) {
        return Err(format!("read-only: {command} changes comments, and this document is open to view only"));
    }
    let takes = takes(command);
    let mut given = params.as_object().into_iter().flatten().map(|(key, _)| key.as_str()).filter(|key| !takes.contains(key));
    let Some(key) = given.next() else { return Ok(()) };
    if let Some((_, so)) = PERSONS.iter().find(|(person, _)| *person == key) {
        return Err(format!("invalid-params: `{key}` is not yours to give, whatever its value: leave it out, {so}"));
    }
    let named = |take: &&str| match *take {
        "id" => format!("`id` ({})", id_of(command)),
        "anchor" => format!("`anchor` ({PLACE})"),
        take => format!("`{take}`"),
    };
    let takes: Vec<String> = takes.iter().map(named).collect();
    Err(format!("invalid-params: {command} takes no `{key}`; it takes {}", takes.join(", ")))
}

/// What `id` names in `command`.
fn id_of(command: &str) -> &'static str {
    match command {
        "comment.edit" => "the comment's, `comment:…`",
        "comment.delete" => "a comment's, `comment:…`, or a whole thread's, `thread:…`",
        _ => "the thread's, `thread:…`",
    }
}

/// Refuses a call whose `id` or `anchor` names nothing in `wb`, or something else than `command`
/// acts on, and one without words to write. Its members are those of the catalogue
/// ([`SheetDocument::refuse_mistyped`](crate::SheetDocument)).
pub(crate) fn check(wb: &Workbook, command: &str, params: &Value) -> Result<(), String> {
    match command {
        "comment.add" => place(wb, params)?,
        "comment.move" => {
            thread(wb, params)?;
            place(wb, params)?;
        }
        "comment.reply" | "comment.resolve" => drop(thread(wb, params)?),
        "comment.edit" => comment(wb, params)?,
        "comment.delete" => match id(params) {
            whole if whole.starts_with(THREAD) => drop(thread(wb, params)?),
            _ => comment(wb, params)?,
        },
        _ => {}
    }
    match params.get("body").and_then(Value::as_str) {
        Some(body) if body.trim().is_empty() => Err("invalid-params: `body` is empty: write the comment's text".into()),
        Some(body) if body.chars().count() > MAX_BODY => Err(format!("invalid-params: `body` is longer than {MAX_BODY} characters")),
        _ => Ok(()),
    }
}

/// The call's `id`.
fn id(params: &Value) -> &str {
    params.get("id").and_then(Value::as_str).unwrap_or_default()
}

/// The refusal of an `id` that is not spelled as a `what`'s is.
fn misspelt(id: &str, what: &str, prefix: &str) -> String {
    format!("invalid-params: `id` is `{id}`: a {what}'s id starts with `{prefix}` ({{\"id\": \"{prefix}…\"}}, as comment.list gives it)")
}

/// The thread `id` names.
fn thread(wb: &Workbook, params: &Value) -> Result<Thread, String> {
    let id = id(params);
    if !id.starts_with(THREAD) {
        return Err(misspelt(id, "thread", THREAD));
    }
    every_thread(wb).into_iter().find(|thread| thread.id == id).ok_or_else(|| format!("not-found: no thread `{id}`; comment.list gives the ids"))
}

/// Refuses an `id` that names no comment. A thread's is no one comment: the refusal lists the
/// thread's comments, each by its id with its writer's name, so the next call names the one meant.
fn comment(wb: &Workbook, params: &Value) -> Result<(), String> {
    const LISTED: usize = 20;
    let id = id(params);
    let threads = every_thread(wb);
    if id.starts_with(COMMENT) {
        let found = threads.iter().any(|thread| thread.comments.iter().any(|comment| comment == id));
        return if found { Ok(()) } else { Err(format!("not-found: no comment `{id}`; comment.list gives the ids")) };
    }
    let thread = threads.iter().find(|thread| thread.id == id);
    let Some((thread, held)) = thread.and_then(|thread| Some((thread, thread.on.thread(wb)?))) else {
        return Err(misspelt(id, "comment", COMMENT));
    };
    let writers = std::iter::once(held.author.as_str()).chain(held.replies.iter().map(|(writer, _)| writer.as_str()));
    let comments: Vec<String> = thread
        .comments
        .iter()
        .zip(writers)
        .take(LISTED)
        .map(|(comment, writer)| format!("`{comment}` by {}", if writer.is_empty() { "a writer not named" } else { writer }))
        .collect();
    let more = match thread.comments.len().saturating_sub(LISTED) {
        0 => String::new(),
        more => format!(", and {more} more, which comment.list gives"),
    };
    Err(format!(
        "invalid-params: `{id}` is a thread's id: `id` is the one comment to change, `comment:…`. This thread holds {}{more}",
        comments.join(", ")
    ))
}

/// Refuses an `anchor` that names no cell of the workbook with its sheet.
fn place(wb: &Workbook, params: &Value) -> Result<(), String> {
    let anchor = params.get("anchor").unwrap_or(&Value::Null);
    let member = |key: &str| anchor.get(key).and_then(Value::as_str);
    let label = member("label").ok_or_else(|| format!("invalid-params: `anchor` names the place in `label`: {PLACE}"))?;
    let (named, body) = kition_sheet_engine::cmd::split_sheet(label);
    let first = body.split(':').next().unwrap_or(body);
    if CellRef::parse(first).is_none() || RangeRef::parse(body).is_none() {
        return Err(format!("invalid-params: `anchor.label` is `{label}`, which names no cell: {PLACE}"));
    }
    let sheet = |name: &str| {
        let gone = || format!("not-found: the workbook has no sheet `{name}`, which `anchor` names; sheet_inspect lists its sheets");
        wb.sheet_index(name).ok_or_else(gone)
    };
    match (named, member("page")) {
        (Some(named), Some(page)) if sheet(&named)? != sheet(page)? => {
            Err(format!("invalid-params: `anchor.label` names the sheet `{named}` and `anchor.page` the sheet `{page}`: leave `page` out"))
        }
        (Some(name), _) => sheet(&name).map(drop),
        (None, Some(page)) => sheet(page).map(drop),
        (None, None) => Err(format!("invalid-params: `anchor.label` is `{label}`, which names no sheet: {PLACE}")),
    }
}

/// The thread without a cell that a comment command names, by its id or by a comment's of it.
/// `None` for every other call.
pub(crate) fn lost_thread(wb: &Workbook, command: &str, params: &Value) -> Option<Thread> {
    let named = [params.get("id"), params.get("comment")].into_iter().flatten().filter_map(Value::as_str);
    let names = |thread: &Thread| named.clone().any(|id| thread.id == id || thread.comments.iter().any(|comment| comment == id));
    if wb.lost_threads.is_empty() || !command.starts_with("comment.") {
        return None;
    }
    every_thread(wb).into_iter().find(|thread| matches!(thread.on, On::Lost(_)) && names(thread))
}

/// What the workbook's own commands do, where the shared words do not say it: (command, its
/// parameter or the whole command, text).
const SAID: &[(&str, Option<&str>, &str)] = &[
    (
        "comment.list",
        None,
        "Lists the comment threads and notes with their anchors, resolved state and comments, sheet by sheet: the `thread:…` and `comment:…` ids the other comment commands take. A thread whose cells were deleted comes last and is `orphaned`, its anchor what they were. Changes nothing.",
    ),
    (
        "comment.add",
        None,
        "Starts a comment thread at `anchor` with its first comment. Answers the thread's id, `thread:…`. A cell holds one thread: on a cell that has one the call is refused, naming it, and comment.reply answers in it (`comment:…`).",
    ),
    (
        "comment.reply",
        None,
        "Adds a comment at the end of the thread `id`. Answers the reply's own id, `comment:…`, which comment.edit and comment.delete take.",
    ),
    (
        "comment.edit",
        Some("id"),
        "The comment's id, `comment:…`, as comment.list gives it and comment.reply answers it; a thread's id is refused, naming the thread's comments",
    ),
    (
        "comment.move",
        None,
        "Anchors the thread `id` at another place, which has no comment. One who may only comment moves only a thread whose every comment is their own.",
    ),
];

/// Whether `command` lists its parameter `name`: what an agent gives, and who a new comment is by,
/// which Kition's tools offer a person alone (`kition_kit::schema::AGENT_CLOSED`).
fn lists(command: &str, name: &str) -> bool {
    takes(command).contains(&name) || matches!((command, name), ("comment.add" | "comment.reply", "name" | "author"))
}

/// `command` as the kit's program lists it: its parameters and answer those of every kit. Nothing the
/// person selected decides what it does.
pub(crate) fn offer(command: &mut KitCommand) {
    static SHARED: OnceLock<Vec<KitCommand>> = OnceLock::new();
    let Some(every_kits) = SHARED.get_or_init(|| kition_kit::comments::commands(&Cells)).iter().find(|shared| shared.id == command.id) else {
        return;
    };
    command.description = every_kits.description.clone();
    command.schema = every_kits.schema.clone();
    command.output_schema = every_kits.output_schema.clone();
    command.reads = &[];
    command.targets = None;
    if let Some(schema) = command.schema.as_mut().and_then(Value::as_object_mut) {
        schema.retain(|name, _| lists(&command.id, name));
        let member = |(name, node): (&String, &Value)| {
            let optional = if node["required"] == json!(true) { "" } else { "?" };
            let kind = match node["type"].as_str() {
                Some("object") => Cells.notation(),
                Some("array") => "CommentMentions".to_owned(),
                kind => kind.unwrap_or("json").to_owned(),
            };
            format!("{name}{optional}: {kind}")
        };
        command.params = Some(format!("{{ {} }}", schema.iter().map(member).collect::<Vec<_>>().join(", ")));
    }
    // A note is listed as a thread of one comment, which the grid shows by itself or on hover.
    let listed = "/properties/threads/items/properties";
    if command.id == "comment.list"
        && let Some(thread) = command.output_schema.as_mut().and_then(|output| output.pointer_mut(listed)).and_then(Value::as_object_mut)
    {
        thread.insert("note".into(), json!({ "type": "boolean", "description": "true for a note, which takes no reply" }));
        thread
            .insert("shown".into(), json!({ "type": "boolean", "description": "Whether the grid shows the note by itself; left out for a thread" }));
    }
    for (_, param, text) in SAID.iter().filter(|(id, ..)| *id == command.id) {
        match param {
            None => command.description = (*text).to_owned(),
            Some(param) => {
                if let Some(node) = command.schema.as_mut().and_then(|schema| schema.get_mut(*param)).and_then(Value::as_object_mut) {
                    node.insert("description".into(), Value::String((*text).to_owned()));
                }
            }
        }
    }
}

/// `answer`, the engine's to `command`, as every kit answers it: the threads, the id of what was
/// written (the thread, or the reply's own, so that an agent that goes on with what it just wrote
/// goes on with that), nothing for a change.
pub(crate) fn show(command: &str, mut answer: Value) -> Value {
    let written = |id: Option<Value>| id.filter(Value::is_string).map_or_else(|| json!({}), |id| json!({ "id": id }));
    match command {
        "comment.list" => json!({ "threads": answer }),
        "comment.add" => written(answer.get_mut("id").map(Value::take)),
        "comment.reply" => written(answer.get_mut("comment").map(Value::take)),
        _ => json!({}),
    }
}
