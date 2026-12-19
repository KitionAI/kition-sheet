//! Threaded comments (`xl/threadedComments/threadedComment<N>.xml`) and the people who wrote them
//! (`xl/persons/person.xml`), written for the comments that are threads (kit-data sheet.md Q3,
//! [MS-XLSX] 2.1.17, 2.6.203 to 2.6.212): a thread is its comment and replies, each with its `id`,
//! its writer's `personId`, when it was written (`dT`) and the people it mentions, the replies
//! naming the first by `parentId`, and the first `done` when it is resolved. Each thread also has
//! its placeholder in the sheet's comments part (`tc=<id>`), which readers without threaded
//! comments show.
//!
//! What the file said is kept: ids, persons with their `userId` and `providerId`, times and
//! mentions. What a comment made here lacks is made from what it names, so the same workbook
//! writes the same bytes: a thread's id from its part and cell, a reply's from its place in the
//! thread, and a writer's person from their name (`providerId="None"`, `userId` the name). Read
//! back, such a made id is left out again. A person Kition made for a mention
//! (`providerId="PeoplePicker"`, named by the host's user id in the workbook) is written by name
//! only, its `userId` the name and its id made from the name: no user id of the host goes into
//! the file (KitCommon CM-C13); the document's comments part keeps the ids.
//!
//! A thread about a range of cells, not only its own, has the range in its first comment's
//! extension list (`extLst`, which [MS-XLSX] 2.6.205 leaves open for extensions), as Kition's
//! extension ([`RANGE_URI`]): `<x:ext uri="https://kition.ai/sheet/comment-range"><k:range
//! ref="B3:D7"/></x:ext>`. A reader without it sees a thread on its cell.

use std::fmt::Write as _;

use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_model::{Comment, CommentInfo, Mention, Person, Sheet, Workbook, guid};

use crate::write::XML_DECL;
use crate::xml::{El, esc, esc_attr};

pub const CT_THREADED: &str = "application/vnd.ms-excel.threadedcomments+xml";
pub const REL_THREADED: &str = "http://schemas.microsoft.com/office/2017/10/relationships/threadedComment";
pub const CT_PERSON: &str = "application/vnd.ms-excel.person+xml";
pub const REL_PERSON: &str = "http://schemas.microsoft.com/office/2017/10/relationships/person";
const NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";
/// The extension that holds the range a thread is about.
pub const RANGE_URI: &str = "https://kition.ai/sheet/comment-range";
/// Kition Sheet's namespace for its extensions.
const KITION_NS: &str = "https://kition.ai/sheet";
/// The `providerId` of a person known only by name.
const NO_PROVIDER: &str = "None";
/// The `providerId` of a person Kition made for a mention ([MS-XLSX] 2.3.7.1).
const PEOPLE_PICKER: &str = "PeoplePicker";

/// The id made for the thread on `cell` of the sheet whose comments are part `n`.
pub fn thread_id(n: u32, cell: CellRef) -> String {
    guid(&format!("thread/{n}/{}", cell.a1()))
}

/// The id made for reply `i` (0: the first reply) of that thread.
fn reply_id(n: u32, cell: CellRef, i: usize) -> String {
    guid(&format!("reply/{n}/{}/{i}", cell.a1()))
}

/// The id made for the person named `name`.
fn person_id(name: &str) -> String {
    guid(&format!("person/{name}"))
}

/// A person as the file holds them: one Kition made for a mention (`providerId="PeoplePicker"`, its
/// id made from the host's user id, `mention/<user id>`) by name only, its `userId` the name and its
/// id made from the name (CM-C13); any other as it is.
fn in_file(p: &Person) -> Person {
    match p.user_id.as_deref() {
        Some(user) if p.provider_id.as_deref() == Some(PEOPLE_PICKER) && p.id == guid(&format!("mention/{user}")) => {
            Person { id: guid(&format!("mention/{}", p.display_name)), user_id: Some(p.display_name.clone()), ..p.clone() }
        }
        _ => p.clone(),
    }
}

/// The id the file names the workbook person `id` by ([`in_file`]).
fn id_in_file(persons: &[Person], id: &str) -> String {
    persons.iter().find(|p| p.id == id).map_or_else(|| id.to_owned(), |p| in_file(p).id)
}

/// The id the thread on `cell` is written with.
pub fn thread_id_of(c: &Comment, n: u32, cell: CellRef) -> String {
    if c.info.id.is_empty() { thread_id(n, cell) } else { c.info.id.clone() }
}

/// The person a comment by `name` is written as: the one it names, else a person of the workbook
/// known only by that name (`providerId="None"`), else the one made for the name.
fn person_of(persons: &[Person], info: &CommentInfo, name: &str) -> String {
    if !info.person.is_empty() {
        return info.person.clone();
    }
    persons
        .iter()
        .find(|p| p.display_name == name && p.provider_id.as_deref() == Some(NO_PROVIDER) && p.user_id.as_deref().is_none_or(|u| u == name))
        .map_or_else(|| person_id(name), |p| p.id.clone())
}

/// A `threadedComment` element.
fn comment_xml(
    s: &mut String,
    persons: &[Person],
    cell: CellRef,
    (name, text): (&str, &str),
    info: &CommentInfo,
    id: &str,
    parent: Option<&str>,
    (done, range): (bool, Option<RangeRef>),
) {
    let _ = write!(s, "<threadedComment ref=\"{}\"", cell.a1());
    if !info.created.is_empty() {
        let _ = write!(s, " dT=\"{}\"", esc_attr(&info.created));
    }
    let _ = write!(s, " personId=\"{}\" id=\"{}\"", esc_attr(&id_in_file(persons, &person_of(persons, info, name))), esc_attr(id));
    if let Some(parent) = parent {
        let _ = write!(s, " parentId=\"{}\"", esc_attr(parent));
    }
    if done {
        s.push_str(" done=\"1\"");
    }
    let _ = write!(s, "><text>{}</text>", esc(text));
    if !info.mentions.is_empty() {
        s.push_str("<mentions>");
        for m in &info.mentions {
            let _ = write!(
                s,
                "<mention mentionpersonId=\"{}\" mentionId=\"{}\" startIndex=\"{}\" length=\"{}\"/>",
                esc_attr(&id_in_file(persons, &m.person)),
                esc_attr(&m.id),
                m.start,
                m.length
            );
        }
        s.push_str("</mentions>");
    }
    if let Some(range) = range {
        let _ = write!(s, "<extLst><x:ext uri=\"{RANGE_URI}\"><k:range xmlns:k=\"{KITION_NS}\" ref=\"{}\"/></x:ext></extLst>", range.a1());
    }
    s.push_str("</threadedComment>");
}

/// The threaded comments part of `sheet`, whose comments are part `n`.
pub fn threaded_xml(wb: &Workbook, sheet: &Sheet, n: u32) -> String {
    let mut s = format!("{XML_DECL}<ThreadedComments xmlns=\"{NS}\" xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    for (cell, c) in sheet.comments.iter().filter(|(_, c)| c.threaded) {
        let id = thread_id_of(c, n, *cell);
        let range = c.range.filter(|r| r.contains(*cell) && !r.is_single());
        comment_xml(&mut s, &wb.persons, *cell, (&c.author, &c.text), &c.info, &id, None, (c.resolved, range));
        for (i, (who, text)) in c.replies.iter().enumerate() {
            let info = c.reply_info(i);
            let rid = if info.id.is_empty() { reply_id(n, *cell, i) } else { info.id.clone() };
            comment_xml(&mut s, &wb.persons, *cell, (who, text), &info, &rid, Some(&id), (false, None));
        }
    }
    s.push_str("</ThreadedComments>");
    s
}

/// The people of the workbook's threaded comments (`xl/persons/person.xml`): the ones the file
/// listed, as it listed them, then the ones made for writers known only by name; `None` when there
/// are none.
pub fn persons_xml(wb: &Workbook) -> Option<String> {
    let mut made: Vec<&str> = wb
        .sheets
        .iter()
        .flat_map(|sheet| sheet.comments.values().filter(|c| c.threaded))
        .flat_map(|c| {
            std::iter::once((c.author.as_str(), c.info.clone()))
                .chain(c.replies.iter().enumerate().map(|(i, (who, _))| (who.as_str(), c.reply_info(i))))
        })
        .filter(|(name, info)| {
            let id = person_of(&wb.persons, info, name);
            !wb.persons.iter().any(|p| p.id == id) && id == person_id(name)
        })
        .map(|(name, _)| name)
        .collect();
    made.sort_unstable();
    made.dedup();
    if wb.persons.is_empty() && made.is_empty() {
        return None;
    }
    let mut s = format!("{XML_DECL}<personList xmlns=\"{NS}\" xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    let made = made.into_iter().map(|name| Person {
        display_name: name.to_owned(),
        id: person_id(name),
        user_id: Some(name.to_owned()),
        provider_id: Some(NO_PROVIDER.to_owned()),
    });
    let mut written = std::collections::HashSet::new();
    // Two people Kition made for mentions of one name are one person of the file.
    for p in wb.persons.iter().map(in_file).chain(made).filter(|p| written.insert(p.id.clone())) {
        let _ = write!(s, "<person displayName=\"{}\" id=\"{}\"", esc_attr(&p.display_name), esc_attr(&p.id));
        if let Some(user) = &p.user_id {
            let _ = write!(s, " userId=\"{}\"", esc_attr(user));
        }
        if let Some(provider) = &p.provider_id {
            let _ = write!(s, " providerId=\"{}\"", esc_attr(provider));
        }
        s.push_str("/>");
    }
    s.push_str("</personList>");
    Some(s)
}

/// The persons part as read: every person, and those the writer would make for their name left
/// out (they are made again).
pub fn read_persons(x: &El) -> Vec<Person> {
    x.kids("person")
        .filter_map(|p| {
            Some(Person {
                display_name: p.attr("displayName")?.to_owned(),
                id: p.attr("id")?.to_owned(),
                user_id: p.attr("userId").map(str::to_owned),
                provider_id: p.attr("providerId").map(str::to_owned),
            })
        })
        .filter(|p| {
            !(p.id == person_id(&p.display_name)
                && p.user_id.as_deref() == Some(p.display_name.as_str())
                && p.provider_id.as_deref() == Some(NO_PROVIDER))
        })
        .collect()
}

/// The number `n` of a threaded comments part named `…/threadedComment<n>.xml`.
pub fn part_number(target: &str) -> Option<u32> {
    target.rsplit('/').next()?.strip_prefix("threadedComment")?.strip_suffix(".xml")?.parse().ok()
}

/// What a `threadedComment` element says besides its writer and text. `made` is the id the writer
/// would make for it, `name` its writer's name: an id or person equal to the one made is left out.
pub fn read_info(t: &El, made: Option<&str>, name: &str) -> CommentInfo {
    let id = t.attr("id").filter(|id| Some(*id) != made).unwrap_or_default().to_owned();
    let person = t.attr("personId").filter(|p| *p != person_id(name)).unwrap_or_default().to_owned();
    let mentions = t
        .child("mentions")
        .map(|m| {
            m.kids("mention")
                .map(|m| Mention {
                    person: m.attr("mentionpersonId").unwrap_or_default().to_owned(),
                    id: m.attr("mentionId").unwrap_or_default().to_owned(),
                    start: m.attr_u32("startIndex").unwrap_or(0),
                    length: m.attr_u32("length").unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();
    CommentInfo { id, person, created: t.attr("dT").unwrap_or_default().to_owned(), mentions, ..Default::default() }
}

/// The range a thread on `cell` is about, from its first comment's Kition extension; `None` when
/// it has none, or one that does not hold its cell.
pub fn read_range(t: &El, cell: CellRef) -> Option<RangeRef> {
    t.child("extLst")?
        .kids("ext")
        .filter(|ext| ext.attr("uri") == Some(RANGE_URI))
        .find_map(|ext| RangeRef::parse(ext.child("range")?.attr("ref")?))
        .filter(|r| r.contains(cell) && !r.is_single())
}

/// The id the writer would make for reply `i` of the thread on `cell` in part `n`.
pub fn made_reply_id(n: Option<u32>, cell: CellRef, i: usize) -> Option<String> {
    n.map(|n| reply_id(n, cell, i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_guids_made_from_what_they_name() {
        let id = thread_id(1, CellRef::new(1, 1));
        assert_eq!(id, thread_id(1, CellRef::new(1, 1)));
        assert_ne!(id, thread_id(2, CellRef::new(1, 1)));
        assert_eq!(id.len(), 38);
        assert!(id.starts_with('{') && id.ends_with('}'));
        assert_ne!(person_id("Ann"), person_id("Bo"));
    }
}
