//! The comment scenarios: each drives a session through the engine's commands as a person or an
//! agent would (comment.*, data.sort, edit.cut/copy/paste, row and column insert and delete,
//! sheet.move/rename/delete), then saves the workbook through `file.saveBytes`. Each file is
//! named after its scenario. [`check`] opens the saved bytes again and compares their comments
//! with the session's.

use kition_sheet_core::CellRef;
use kition_sheet_engine::Session;
use kition_sheet_model::Workbook;
use serde_json::{Value as Json, json};

pub type Steps = fn(&mut Session) -> Result<(), String>;

/// A scenario: its file's stem and its steps on a new blank workbook.
pub struct Scenario {
    pub name: &'static str,
    pub steps: Steps,
}

const fn sc(name: &'static str, steps: Steps) -> Scenario {
    Scenario { name, steps }
}

pub const SCENARIOS: &[Scenario] = &[
    sc("note-one", note_one),
    sc("note-rich-runs", note_rich_runs),
    sc("note-shown", note_shown),
    sc("thread-one", thread_one),
    sc("thread-3-replies", thread_3_replies),
    sc("thread-resolved", thread_resolved),
    sc("thread-mentions", thread_mentions),
    sc("thread-edited", thread_edited),
    sc("thread-reply-deleted", thread_reply_deleted),
    sc("comments-moved", comments_moved),
    sc("notes-and-threads", notes_and_threads),
    sc("several-sheets", several_sheets),
    sc("after-sort", after_sort),
    sc("after-cut-paste", after_cut_paste),
    sc("after-copy-paste", after_copy_paste),
    sc("after-insert-rows-columns", after_insert_rows_columns),
    sc("after-delete-rows-columns", after_delete_rows_columns),
    sc("after-sheet-copy-rename-delete", after_sheet_copy_rename_delete),
    sc("after-convert-notes", after_convert_notes),
    sc("text-cjk", text_cjk),
    sc("text-emoji", text_emoji),
    sc("text-rtl", text_rtl),
    sc("text-xml-special", text_xml_special),
    sc("body-10000-chars", body_10000_chars),
    sc("scale-2000-threads-2000-notes", scale_2000),
    sc("role-commenter", role_commenter),
    sc("role-editor", role_editor),
    sc("mention-only-person", mention_only_person),
    sc("range-thread", range_thread),
    sc("range-after-row-insert-delete", range_after_row_insert_delete),
    sc("range-after-sort", range_after_sort),
    sc("roundtrip-spec-threads", |s| round_trip(s, "spec-threads.xlsx", &crate::spec::threads()?)),
    sc("roundtrip-spec-notes", |s| round_trip(s, "spec-notes.xlsx", &crate::spec::notes()?)),
];

/// A session on a new blank workbook.
pub fn start() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

pub fn run(s: &mut Session, command: &str, params: Json) -> Result<Json, String> {
    s.execute(command, params.clone()).map_err(|e| format!("{command} {params}: {e}"))
}

/// Runs `command`, which must be refused.
fn refused(s: &mut Session, command: &str, params: Json) -> Result<(), String> {
    match s.execute(command, params.clone()) {
        Ok(_) => Err(format!("{command} {params}: done, but it should have been refused")),
        Err(_) => Ok(()),
    }
}

/// The scenario's workbook as an .xlsx, through `file.saveBytes`.
pub fn save(s: &mut Session) -> Result<Vec<u8>, String> {
    let answer = run(s, "file.saveBytes", json!({"format": "xlsx"}))?;
    let encoded = answer["base64"].as_str().ok_or("file.saveBytes gave no base64")?;
    kition_sheet_engine::io::base64_decode(encoded).ok_or_else(|| "file.saveBytes gave bad base64".to_owned())
}

/// Plays `scenario` on a new session and saves it.
pub fn play(scenario: &Scenario) -> Result<(Session, Vec<u8>), String> {
    let mut s = start();
    (scenario.steps)(&mut s).map_err(|e| format!("{}: {e}", scenario.name))?;
    let bytes = save(&mut s).map_err(|e| format!("{}: {e}", scenario.name))?;
    Ok((s, bytes))
}

/// Each comment of the workbook as one line: its sheet and cell, kind, state, ids and times when
/// known, and each comment's writer and text.
pub fn comments(wb: &Workbook) -> Vec<String> {
    let mut out = Vec::new();
    for sheet in &wb.sheets {
        for (at, c) in &sheet.comments {
            let mut line = format!("{}!{} ", sheet.name, at.a1());
            if c.threaded {
                line.push_str(&format!("thread resolved={}", c.resolved));
            } else {
                line.push_str(&format!("note hidden={}", c.hidden));
            }
            if let Some(range) = c.range {
                line.push_str(&format!(" range={}", range.a1()));
            }
            out.push(line);
            out.push(format!("  [0] {:?}: {:?}", c.author, c.text));
            out.extend(mentioned(&c.info));
            for (i, (author, text)) in c.replies.iter().enumerate() {
                out.push(format!("  [{}] {author:?}: {text:?}", i + 1));
                out.extend(mentioned(&c.reply_info(i)));
            }
        }
    }
    out
}

/// A comment's mentions as a summary line of their own (`    mentions=[start+length person, …]`),
/// after the comment's line; none for a comment that mentions no one.
fn mentioned(info: &kition_sheet_model::CommentInfo) -> Option<String> {
    if info.mentions.is_empty() {
        return None;
    }
    let all: Vec<String> = info.mentions.iter().map(|m| format!("{}+{} {}", m.start, m.length, m.person)).collect();
    Some(format!("    mentions=[{}]", all.join(", ")))
}

/// The ids and times the session's comments already have, as `(place, id, time)`. A comment
/// copied here gets its id when the file is written, from its place; read back, such a made id
/// is left out again (the same workbook writes the same bytes), so an empty id stays empty.
fn known_ids(wb: &Workbook) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for sheet in &wb.sheets {
        for (at, c) in sheet.comments.iter().filter(|(_, c)| c.threaded) {
            let place = format!("{}!{}", sheet.name, at.a1());
            out.push((format!("{place}/0"), c.info.id.clone(), c.info.created.clone()));
            for i in 0..c.replies.len() {
                let info = c.reply_info(i);
                out.push((format!("{place}/{}", i + 1), info.id, info.created));
            }
        }
    }
    out
}

/// Opens `bytes` again and compares their comments with the session's: the same places, kinds,
/// states, writers and texts, and every id and time the session knew (also when it knew none).
pub fn check(s: &Session, bytes: &[u8]) -> Result<(), String> {
    let want = s.doc().map_err(|e| e.to_string())?.file_workbook();
    let (got, _) = kition_sheet_engine::io::open_bytes("sample.xlsx", bytes).map_err(|e| format!("reopen: {e}"))?;
    let (want_lines, got_lines) = (comments(&want), comments(&got));
    if want_lines != got_lines {
        let first = want_lines.iter().zip(&got_lines).position(|(a, b)| a != b).unwrap_or(want_lines.len().min(got_lines.len()));
        return Err(format!(
            "reopened comments differ at line {first}: wrote {:?}, read {:?} ({} lines written, {} read)",
            want_lines.get(first),
            got_lines.get(first),
            want_lines.len(),
            got_lines.len()
        ));
    }
    let read = known_ids(&got);
    for ((place, id, time), (_, read_id, read_time)) in known_ids(&want).iter().zip(&read) {
        if id != read_id {
            return Err(format!("{place}: id {id} read back as {read_id}"));
        }
        if time != read_time {
            return Err(format!("{place}: time {time} read back as {read_time}"));
        }
    }
    Ok(())
}

/// Opens `bytes` (named `name`) as a person does, gives it one new reply (on its first thread)
/// and one new note (on the first cell without a comment), and leaves it to be saved.
pub fn round_trip(s: &mut Session, name: &str, bytes: &[u8]) -> Result<(), String> {
    run(s, "file.open", json!({"name": name, "base64": kition_sheet_engine::io::base64_encode(bytes)}))?;
    // comment.list gives every thread and note, sheet by sheet; the first threaded one takes the reply.
    let listed = run(s, "comment.list", json!({}))?;
    let ids: Vec<String> = listed.as_array().into_iter().flatten().filter_map(|t| t["id"].as_str().map(str::to_owned)).collect();
    if let Some(id) = ids.iter().find(|id| is_thread(s, id)) {
        run(s, "comment.reply", json!({"id": id, "body": "Checked again after opening", "author": "Kition Reviewer"}))?;
    }
    let free = free_cell(s)?;
    run(s, "comment.addNote", json!({"cell": free, "body": "A note added after opening", "author": "Kition Reviewer"}))?;
    Ok(())
}

/// Whether the comment `id` (`Sheet1!B2`, `'My Sheet'!B2`) is a threaded comment, not a note.
fn is_thread(s: &Session, id: &str) -> bool {
    let Ok(d) = s.doc() else { return false };
    let Some((sheet, cell)) = id.rsplit_once('!') else { return false };
    let sheet = sheet.strip_prefix('\'').and_then(|q| q.strip_suffix('\'')).map_or(sheet.to_owned(), |q| q.replace("''", "'"));
    let Some(at) = CellRef::parse(cell) else { return false };
    d.wb.sheets.iter().filter(|sh| sh.name == sheet).any(|sh| sh.comments.get(&at).is_some_and(|c| c.threaded))
}

/// The first cell of the active sheet, by rows of columns A to Z, without a comment.
fn free_cell(s: &Session) -> Result<String, String> {
    let d = s.doc().map_err(|e| e.to_string())?;
    let sheet = d.wb.active().ok_or("no active sheet")?;
    for row in 1..=10_000 {
        for col in b'A'..=b'Z' {
            let a1 = format!("{}{row}", col as char);
            if CellRef::parse(&a1).is_some_and(|at| !sheet.comments.contains_key(&at)) {
                return Ok(a1);
            }
        }
    }
    Err("no free cell".into())
}

fn values(s: &mut Session, range: &str, values: Json) -> Result<(), String> {
    run(s, "range.setValues", json!({"range": range, "values": values})).map(|_| ())
}

fn note(s: &mut Session, cell: &str, body: &str, author: &str) -> Result<(), String> {
    run(s, "comment.addNote", json!({"cell": cell, "body": body, "author": author})).map(|_| ())
}

fn thread(s: &mut Session, cell: &str, body: &str, author: &str) -> Result<(), String> {
    run(s, "comment.add", json!({"cell": cell, "body": body, "author": author})).map(|_| ())
}

fn reply(s: &mut Session, cell: &str, body: &str, author: &str) -> Result<(), String> {
    run(s, "comment.reply", json!({"cell": cell, "body": body, "author": author})).map(|_| ())
}

fn note_one(s: &mut Session) -> Result<(), String> {
    values(s, "A1:B2", json!([["Item", "Amount"], ["Rent", 1200]]))?;
    note(s, "B2", "Check the total against the lease", "Ann Lee")
}

/// A note in runs (read from a file: a command writes plain text), its text edited, and one left
/// as it was.
fn note_rich_runs(s: &mut Session) -> Result<(), String> {
    run(s, "file.open", json!({"name": "spec-notes.xlsx", "base64": kition_sheet_engine::io::base64_encode(&crate::spec::notes()?)}))?;
    run(s, "comment.edit", json!({"cell": "A1", "body": "\nRegions as of May"}))?;
    Ok(())
}

fn note_shown(s: &mut Session) -> Result<(), String> {
    values(s, "C3", json!([[42]]))?;
    note(s, "C3", "This note is always shown", "Ann Lee")?;
    run(s, "comment.showNote", json!({"cell": "C3"}))?;
    note(s, "E5", "This one shows on hover", "Ann Lee")
}

fn thread_one(s: &mut Session) -> Result<(), String> {
    values(s, "B2", json!([[310]]))?;
    thread(s, "B2", "Is this the final figure?", "Ann Lee")
}

fn thread_3_replies(s: &mut Session) -> Result<(), String> {
    values(s, "B2", json!([[310]]))?;
    thread(s, "B2", "Is this the final figure?", "Ann Lee")?;
    reply(s, "B2", "Not yet, waiting for March", "Bo Chen")?;
    reply(s, "B2", "March is in now", "Cy Park")?;
    reply(s, "B2", "Then it is final", "Ann Lee")
}

fn thread_resolved(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "Please round to whole dollars", "Ann Lee")?;
    reply(s, "B2", "Done", "Bo Chen")?;
    run(s, "comment.resolve", json!({"cell": "B2"}))?;
    thread(s, "D4", "Resolved, then opened again", "Bo Chen")?;
    run(s, "comment.resolve", json!({"cell": "D4"}))?;
    run(s, "comment.resolve", json!({"cell": "D4", "resolved": false}))?;
    Ok(())
}

/// A person types @name in a comment: the text names them (commands write no mention ids).
/// A person types @name in a comment and picks the person: the comment mentions them.
fn thread_mentions(s: &mut Session) -> Result<(), String> {
    let mention =
        |person: &str, name: &str, start: u32| json!({"person": person, "name": name, "start": start, "length": name.encode_utf16().count() + 1});
    run(
        s,
        "comment.add",
        json!({"cell": "B2", "body": "@Bo Chen can you confirm this?", "author": "Ann Lee", "mentions": [mention("user:bo", "Bo Chen", 0)]}),
    )?;
    run(
        s,
        "comment.reply",
        json!({"cell": "B2", "body": "@Ann Lee confirmed, and @Cy Park agrees", "author": "Bo Chen", "mentions": [mention("user:ann", "Ann Lee", 0), mention("user:cy", "Cy Park", 24)]}),
    )?;
    // Text typed before a mention moves it; `mentions` given again replaces them.
    run(s, "comment.edit", json!({"cell": "B2", "body": "Hi, @Bo Chen can you confirm this?"}))?;
    run(s, "comment.add", json!({"cell": "D4", "body": "Ping 🙂 @Bo Chen", "author": "Ann Lee", "mentions": [mention("user:bo", "Bo Chen", 8)]}))?;
    Ok(())
}

/// A person who writes nothing, only mentioned: a person the people picker gave.
fn mention_only_person(s: &mut Session) -> Result<(), String> {
    run(
        s,
        "comment.add",
        json!({"cell": "B2", "body": "@Dana Ruiz please review the totals", "author": "Ann Lee", "mentions": [{"person": "dana.ruiz@example.org", "name": "Dana Ruiz", "start": 0, "length": 10}]}),
    )?;
    Ok(())
}

/// A thread about a range: on the active cell, about the range; any of its cells finds it.
fn range_thread(s: &mut Session) -> Result<(), String> {
    values(s, "B3:D7", json!([[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12], [13, 14, 15]]))?;
    run(s, "select.set", json!({"range": "B3:D7", "active": "D7"}))?;
    run(s, "comment.add", json!({"body": "Check this block", "author": "Ann Lee", "anchor": {"page": "Sheet1", "label": "Sheet1!B3:D7"}}))?;
    reply(s, "C4", "Replied from a cell of the range", "Bo Chen")?;
    run(s, "select.set", json!({"range": "F2:G3", "active": "F2"}))?;
    run(s, "comment.add", json!({"body": "On the selected range", "author": "Cy Park"}))?;
    thread(s, "J2", "About its cell alone", "Ann Lee")?;
    Ok(())
}

/// A range thread after rows inserted inside and above it and a column deleted inside it.
fn range_after_row_insert_delete(s: &mut Session) -> Result<(), String> {
    run(s, "select.set", json!({"range": "B3:D7", "active": "B3"}))?;
    run(s, "comment.add", json!({"body": "Grows, moves and narrows", "author": "Ann Lee", "anchor": {"label": "Sheet1!B3:D7"}}))?;
    run(s, "row.insert", json!({"rows": "5:6"}))?;
    run(s, "row.insert", json!({"rows": "1:1"}))?;
    run(s, "column.delete", json!({"cols": "C:C"}))?;
    run(s, "row.delete", json!({"rows": "6:6"}))?;
    Ok(())
}

/// A range thread in sorted rows: it keeps its cell alone.
fn range_after_sort(s: &mut Session) -> Result<(), String> {
    values(s, "A1:C5", json!([[5, "e", 50], [3, "c", 30], [1, "a", 10], [4, "d", 40], [2, "b", 20]]))?;
    run(s, "select.set", json!({"range": "B2:C3", "active": "B2"}))?;
    run(s, "comment.add", json!({"body": "Sorted away from its range", "author": "Ann Lee"}))?;
    run(s, "select.set", json!({"range": "E1:F2", "active": "E1"}))?;
    run(s, "comment.add", json!({"body": "Outside the sorted cells, keeps its range", "author": "Bo Chen"}))?;
    run(s, "data.sort", json!({"range": "A1:C5", "header": false, "keys": [{"column": "A", "order": "asc"}]}))?;
    Ok(())
}

fn thread_edited(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "First draft of the question", "Ann Lee")?;
    reply(s, "B2", "First draft of the answer", "Bo Chen")?;
    run(s, "comment.edit", json!({"cell": "B2", "comment": "0", "body": "The question, edited"}))?;
    run(s, "comment.edit", json!({"cell": "B2", "comment": "1", "body": "The answer, edited"}))?;
    note(s, "D2", "A note before its edit", "Ann Lee")?;
    run(s, "comment.edit", json!({"cell": "D2", "body": "The note, edited"}))?;
    Ok(())
}

fn thread_reply_deleted(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "Keep this thread", "Ann Lee")?;
    reply(s, "B2", "This reply goes", "Bo Chen")?;
    reply(s, "B2", "This reply stays", "Cy Park")?;
    run(s, "comment.delete", json!({"cell": "Sheet1!B2", "comment": "1"}))?;
    thread(s, "C3", "This whole thread goes", "Ann Lee")?;
    run(s, "comment.delete", json!({"cell": "Sheet1!C3", "comment": "0"}))?;
    note(s, "D4", "This note goes", "Ann Lee")?;
    run(s, "comment.delete", json!({"cell": "D4"}))?;
    Ok(())
}

fn comments_moved(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "Moved to F9", "Ann Lee")?;
    reply(s, "B2", "And its reply with it", "Bo Chen")?;
    run(s, "comment.move", json!({"cell": "B2", "anchor": {"label": "Sheet1!F9"}}))?;
    note(s, "C3", "Moved to H2", "Ann Lee")?;
    run(s, "comment.move", json!({"cell": "C3", "anchor": {"label": "Sheet1!H2"}}))?;
    Ok(())
}

fn notes_and_threads(s: &mut Session) -> Result<(), String> {
    values(s, "A1:C3", json!([["Region", "Q1", "Q2"], ["North", 10, 12], ["South", 8, 9]]))?;
    note(s, "A2", "North includes the islands", "Ann Lee")?;
    thread(s, "B2", "Q1 looks low", "Bo Chen")?;
    reply(s, "B2", "Two stores opened late", "Ann Lee")?;
    note(s, "C3", "Estimate", "Cy Park")?;
    thread(s, "B3", "Source?", "Cy Park")?;
    run(s, "comment.resolve", json!({"cell": "B3"}))?;
    Ok(())
}

fn several_sheets(s: &mut Session) -> Result<(), String> {
    run(s, "sheet.insert", json!({"name": "Costs"}))?;
    run(s, "sheet.insert", json!({"name": "Plan 2027"}))?;
    thread(s, "Sheet1!B2", "On the first sheet", "Ann Lee")?;
    note(s, "Sheet1!C4", "A note on the first sheet", "Ann Lee")?;
    thread(s, "Costs!A1", "On the costs sheet", "Bo Chen")?;
    reply(s, "Costs!A1", "A reply there", "Ann Lee")?;
    note(s, "'Plan 2027'!D7", "A note on a sheet whose name has a space", "Cy Park")?;
    thread(s, "'Plan 2027'!E8", "And a thread there", "Cy Park")?;
    Ok(())
}

fn after_sort(s: &mut Session) -> Result<(), String> {
    values(s, "A1:B5", json!([["Item", "Amount"], ["Pear", 3], ["Apple", 1], ["Fig", 2], ["Kiwi", 5]]))?;
    note(s, "A2", "Pear note", "Ann Lee")?;
    thread(s, "B3", "Apple's amount", "Ann Lee")?;
    reply(s, "B3", "Checked", "Bo Chen")?;
    thread(s, "A5", "Kiwi row", "Cy Park")?;
    note(s, "D3", "Beside the data, stays", "Ann Lee")?;
    run(s, "data.sort", json!({"range": "A1:B5", "header": true, "keys": [{"column": "B", "order": "asc"}]}))?;
    Ok(())
}

fn after_cut_paste(s: &mut Session) -> Result<(), String> {
    values(s, "A1:A2", json!([["moved"], ["moved too"]]))?;
    thread(s, "A1", "A thread that moves", "Ann Lee")?;
    reply(s, "A1", "Its reply moves too", "Bo Chen")?;
    note(s, "A2", "A note that moves", "Ann Lee")?;
    note(s, "D1", "A note the pasted cell replaces", "Cy Park")?;
    run(s, "edit.cut", json!({"range": "A1:A2"}))?;
    run(s, "select.set", json!({"range": "D1"}))?;
    run(s, "edit.paste", json!({}))?;
    Ok(())
}

fn after_copy_paste(s: &mut Session) -> Result<(), String> {
    values(s, "A1:A2", json!([["copied"], ["copied too"]]))?;
    thread(s, "A1", "A thread that is copied", "Ann Lee")?;
    reply(s, "A1", "Its reply is copied too", "Bo Chen")?;
    note(s, "A2", "A note that is copied", "Ann Lee")?;
    run(s, "edit.copy", json!({"range": "A1:A2"}))?;
    run(s, "select.set", json!({"range": "C5"}))?;
    run(s, "edit.paste", json!({}))?;
    run(s, "select.set", json!({"range": "E9"}))?;
    run(s, "edit.paste", json!({}))?;
    Ok(())
}

fn after_insert_rows_columns(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "Above the inserted rows", "Ann Lee")?;
    thread(s, "D5", "Moves down two rows and right one column", "Ann Lee")?;
    reply(s, "D5", "Its reply too", "Bo Chen")?;
    note(s, "F8", "A note that moves", "Cy Park")?;
    run(s, "row.insert", json!({"rows": "3:4"}))?;
    run(s, "column.insert", json!({"cols": "C:C"}))?;
    Ok(())
}

fn after_delete_rows_columns(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "Stays", "Ann Lee")?;
    thread(s, "B4", "Goes with its row", "Ann Lee")?;
    note(s, "C6", "Goes with its column", "Bo Chen")?;
    thread(s, "E8", "Moves up a row and left a column", "Cy Park")?;
    reply(s, "E8", "Its reply too", "Ann Lee")?;
    note(s, "F9", "A note that moves up and left", "Bo Chen")?;
    run(s, "row.delete", json!({"rows": "4:4"}))?;
    run(s, "column.delete", json!({"cols": "C:C"}))?;
    Ok(())
}

fn after_sheet_copy_rename_delete(s: &mut Session) -> Result<(), String> {
    values(s, "A1:B2", json!([["Item", "Amount"], ["Rent", 1200]]))?;
    thread(s, "B2", "On the original sheet", "Ann Lee")?;
    reply(s, "B2", "Copied with the sheet", "Bo Chen")?;
    note(s, "A2", "A note copied with the sheet", "Ann Lee")?;
    run(s, "sheet.move", json!({"sheet": 0, "to": 1, "copy": true}))?;
    run(s, "sheet.rename", json!({"sheet": 1, "name": "Budget copy"}))?;
    run(s, "sheet.rename", json!({"sheet": 0, "name": "Budget & Plan"}))?;
    run(s, "sheet.insert", json!({"name": "Scratch"}))?;
    thread(s, "Scratch!A1", "Goes with its sheet", "Cy Park")?;
    run(s, "sheet.delete", json!({"sheet": "Scratch"}))?;
    run(s, "sheet.activate", json!({"sheet": 0}))?;
    Ok(())
}

fn after_convert_notes(s: &mut Session) -> Result<(), String> {
    note(s, "B2", "First note, converted", "Cy Park")?;
    note(s, "C3", "Second note, converted", "Dana Ruiz")?;
    note(s, "E9", "Outside the range, stays a note", "Cy Park")?;
    run(s, "comment.convertNotes", json!({"range": "B2:C3"}))?;
    reply(s, "B2", "A reply once it is a thread", "Ann Lee")
}

fn text_cjk(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "这个数字需要再核对一下。", "王小明")?;
    reply(s, "B2", "確認しました。問題ありません。", "山田太郎")?;
    reply(s, "B2", "네, 맞습니다.", "김민준")?;
    note(s, "C3", "注释：含税价格", "陈静")
}

fn text_emoji(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "Ship it 🚀👍🏽 — family 👨‍👩‍👧 and flag 🇯🇵", "Ann 🙂 Lee")?;
    reply(s, "B2", "🎉🎉🎉", "Bo 🐼 Chen")?;
    note(s, "C3", "Note with a pin 📌 and math 𝑥²", "Cy 🌟")
}

fn text_rtl(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", "هل هذا الرقم صحيح؟", "مريم")?;
    reply(s, "B2", "כן, בדקתי את זה", "דניאל")?;
    reply(s, "B2", "Mixed: العدد 42 is right", "Ann Lee")?;
    note(s, "C3", "ملاحظة: السعر شامل الضريبة", "يوسف")
}

fn text_xml_special(s: &mut Session) -> Result<(), String> {
    let author = r#"Ann & "Bo" <Co> 'Di'"#;
    thread(s, "B2", r#"a < b && c > d, "quoted" and 'single'; ]]> &amp; <tag/>"#, author)?;
    reply(s, "B2", r#"<reply> & "answer" 'done'"#, r#"O'Brien & <Partners>"#)?;
    note(s, "C3", r#"5 > 3 & 2 < 4 "note" 'text' ]]>"#, author)
}

/// A body of exactly 10,000 characters, in lines of 100.
fn long_body(lead: &str) -> String {
    let line: String = "The quick brown fox jumps over the lazy dog; 0123456789 ".chars().cycle().take(99).collect();
    let mut body: String = std::iter::repeat_n(format!("{line}\n"), 100).collect();
    body.replace_range(..lead.len(), lead);
    body.pop();
    body.push('.');
    body
}

fn body_10000_chars(s: &mut Session) -> Result<(), String> {
    thread(s, "B2", &long_body("Thread"), "Ann Lee")?;
    reply(s, "B2", &long_body("Reply"), "Bo Chen")?;
    note(s, "D2", &long_body("Note"), "Cy Park")
}

fn scale_2000(s: &mut Session) -> Result<(), String> {
    for row in 1..=2000 {
        thread(s, &format!("A{row}"), &format!("Thread {row}"), if row % 2 == 0 { "Ann Lee" } else { "Bo Chen" })?;
        if row % 3 == 0 {
            reply(s, &format!("A{row}"), &format!("Reply to {row}"), "Cy Park")?;
        }
        if row % 4 == 0 {
            run(s, "comment.resolve", json!({"cell": format!("A{row}")}))?;
        }
        note(s, &format!("C{row}"), &format!("Note {row}"), "Dana Ruiz")?;
    }
    Ok(())
}

/// Bo, a commenter: he writes and replies as himself, resolves and reopens any thread (KitCommon
/// CM-C12), deletes only his own, edits only his own text; another's thread he may not delete or
/// move.
fn role_commenter(s: &mut Session) -> Result<(), String> {
    s.set_comment_identity("user:ann", "Ann Lee");
    thread(s, "B2", "Ann asks", "ignored")?;
    s.set_comment_identity("user:bo", "Bo Chen");
    s.set_comment_only(true);
    reply(s, "B2", "Bo answers", "ignored")?;
    run(s, "comment.edit", json!({"cell": "B2", "comment": "1", "body": "Bo answers, edited"}))?;
    refused(s, "comment.edit", json!({"cell": "B2", "comment": "0", "body": "not his"}))?;
    run(s, "comment.resolve", json!({"cell": "B2"}))?;
    run(s, "comment.resolve", json!({"cell": "B2", "resolved": false}))?;
    refused(s, "comment.delete", json!({"cell": "Sheet1!B2", "comment": "0"}))?;
    refused(s, "comment.move", json!({"cell": "B2", "anchor": {"label": "Sheet1!F9"}}))?;
    refused(s, "comment.delete", json!({"range": "A1:Z9"}))?;
    thread(s, "C3", "Bo's own thread, resolved", "ignored")?;
    run(s, "comment.resolve", json!({"cell": "C3"}))?;
    thread(s, "D4", "Bo's own thread, deleted", "ignored")?;
    run(s, "comment.delete", json!({"cell": "Sheet1!D4", "comment": "0"}))?;
    Ok(())
}

/// Ann and Bo, editors: each writes as themselves and edits only their own text; either resolves,
/// moves or deletes any thread.
fn role_editor(s: &mut Session) -> Result<(), String> {
    s.set_comment_identity("user:ann", "Ann Lee");
    thread(s, "B2", "Ann asks", "ignored")?;
    thread(s, "C3", "Ann's second thread", "ignored")?;
    s.set_comment_identity("user:bo", "Bo Chen");
    reply(s, "B2", "Bo answers", "ignored")?;
    refused(s, "comment.edit", json!({"cell": "B2", "comment": "0", "body": "not his text"}))?;
    run(s, "comment.resolve", json!({"cell": "B2"}))?;
    run(s, "comment.move", json!({"cell": "C3", "anchor": {"label": "Sheet1!E6"}}))?;
    note(s, "F2", "Bo's note", "ignored")?;
    s.set_comment_identity("user:ann", "Ann Lee");
    run(s, "comment.delete", json!({"cell": "Sheet1!F2", "comment": "0"}))?;
    note(s, "G3", "Ann's note", "ignored")?;
    Ok(())
}
