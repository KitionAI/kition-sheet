//! Threaded comments (`xl/threadedComments/threadedComment<N>.xml`) and the people who wrote them
//! (`xl/persons/person.xml`), written for the comments that are threads (kit-data sheet.md Q3): a
//! thread is its comment and replies, each naming its writer by person, and `done` when it is
//! resolved. Each thread also has its placeholder in the sheet's comments part (`tc=<id>`), which
//! readers without threaded comments show. Ids are made from what they name, so the same workbook
//! writes the same bytes.

use std::fmt::Write as _;

use kition_sheet_core::CellRef;
use kition_sheet_model::{Sheet, Workbook};

use crate::write::XML_DECL;
use crate::xml::{esc, esc_attr};

pub const CT_THREADED: &str = "application/vnd.ms-excel.threadedcomments+xml";
pub const REL_THREADED: &str = "http://schemas.microsoft.com/office/2017/10/relationships/threadedComment";
pub const CT_PERSON: &str = "application/vnd.ms-excel.person+xml";
pub const REL_PERSON: &str = "http://schemas.microsoft.com/office/2017/10/relationships/person";
const NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";

/// A GUID (`{XXXXXXXX-XXXX-4XXX-8XXX-XXXXXXXXXXXX}`) made from `seed`.
fn guid(seed: &str) -> String {
    let hash = |basis: u64| seed.bytes().fold(basis, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let (a, b) = (hash(0xcbf2_9ce4_8422_2325), hash(0x8422_2325_cbf2_9ce4));
    format!("{{{:08X}-{:04X}-4{:03X}-8{:03X}-{:012X}}}", a >> 32, (a >> 16) & 0xFFFF, a & 0xFFF, (b >> 48) & 0xFFF, b & 0xFFFF_FFFF_FFFF)
}

/// The id of the thread on `cell` of the sheet whose comments are part `n`.
pub fn thread_id(n: u32, cell: CellRef) -> String {
    guid(&format!("thread/{n}/{}", cell.a1()))
}

/// The id of the person named `name`.
fn person_id(name: &str) -> String {
    guid(&format!("person/{name}"))
}

/// The threaded comments part of `sheet`, whose comments are part `n`.
pub fn threaded_xml(sheet: &Sheet, n: u32) -> String {
    let mut s = format!("{XML_DECL}<ThreadedComments xmlns=\"{NS}\" xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    for (cell, c) in sheet.comments.iter().filter(|(_, c)| c.threaded) {
        let id = thread_id(n, *cell);
        let done = if c.resolved { " done=\"1\"" } else { "" };
        let _ = write!(
            s,
            "<threadedComment ref=\"{}\" personId=\"{}\" id=\"{id}\"{done}><text>{}</text></threadedComment>",
            cell.a1(),
            person_id(&c.author),
            esc(&c.text)
        );
        for (i, (who, text)) in c.replies.iter().enumerate() {
            let _ = write!(
                s,
                "<threadedComment ref=\"{}\" personId=\"{}\" id=\"{}\" parentId=\"{id}\"><text>{}</text></threadedComment>",
                cell.a1(),
                person_id(who),
                guid(&format!("reply/{n}/{}/{i}", cell.a1())),
                esc(text)
            );
        }
    }
    s.push_str("</ThreadedComments>");
    s
}

/// The people who wrote the workbook's threaded comments (`xl/persons/person.xml`); `None` when it
/// has none.
pub fn persons_xml(wb: &Workbook) -> Option<String> {
    let mut names: Vec<&str> = wb
        .sheets
        .iter()
        .flat_map(|sheet| sheet.comments.values().filter(|c| c.threaded))
        .flat_map(|c| std::iter::once(c.author.as_str()).chain(c.replies.iter().map(|(who, _)| who.as_str())))
        .collect();
    if names.is_empty() {
        return None;
    }
    names.sort_unstable();
    names.dedup();
    let mut s = format!("{XML_DECL}<personList xmlns=\"{NS}\" xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    for name in names {
        let _ =
            write!(s, "<person displayName=\"{}\" id=\"{}\" userId=\"{}\" providerId=\"None\"/>", esc_attr(name), person_id(name), esc_attr(name));
    }
    s.push_str("</personList>");
    Some(s)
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
