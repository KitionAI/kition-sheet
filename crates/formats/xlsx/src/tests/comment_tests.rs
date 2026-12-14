//! Comments in an `.xlsx` (kit-data sheet.md Q3): a threaded comment is written as Office writes
//! one, in the sheet's threaded comments part with its replies and their writers (`xl/persons`)
//! and whether it is resolved, plus the placeholder older readers show; a note as a legacy comment
//! with its VML shape, shown on the sheet when it is visible. No Kition extension holds their state.

use std::io::Read;

use kition_sheet_core::CellRef;
use kition_sheet_model::{Comment, Workbook};

fn minimal() -> Workbook {
    Workbook::new()
}

use crate::{read_xlsx, write_xlsx};

fn text_of(package: &[u8], name: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut out = String::new();
    zip.by_name(name).ok()?.read_to_string(&mut out).unwrap();
    Some(out)
}

fn at(a1: &str) -> CellRef {
    CellRef::parse(a1).unwrap()
}

#[test]
fn threads_and_notes_round_trip_in_office_parts() {
    let mut wb = minimal();
    let sheet = wb.sheet_mut(0).unwrap();
    let thread = Comment {
        author: "Ann".into(),
        text: "Is this right?".into(),
        replies: vec![("Bo".into(), "Yes & <checked>".into()), ("Ann".into(), "Thanks".into())],
        threaded: true,
        resolved: true,
        hidden: true,
        ..Default::default()
    };
    let note = Comment {
        author: "Cy".into(),
        text: "A note".into(),
        replies: vec![],
        threaded: false,
        resolved: false,
        hidden: false,
        ..Default::default()
    };
    let hidden = Comment {
        author: "Cy".into(),
        text: "Hidden note".into(),
        replies: vec![],
        threaded: false,
        resolved: false,
        hidden: true,
        ..Default::default()
    };
    sheet.comments.insert(at("B2"), thread.clone());
    sheet.comments.insert(at("D4"), note.clone());
    sheet.comments.insert(at("E5"), hidden.clone());
    let bytes = write_xlsx(&wb).unwrap();

    let threaded = text_of(&bytes, "xl/threadedComments/threadedComment1.xml").expect("a threaded comments part");
    assert_eq!(threaded.matches("<threadedComment ").count(), 3, "{threaded}");
    assert!(threaded.contains("done=\"1\"") && threaded.contains("parentId="), "{threaded}");
    let persons = text_of(&bytes, "xl/persons/person.xml").expect("a persons part");
    assert!(persons.contains("displayName=\"Ann\"") && persons.contains("displayName=\"Bo\"") && !persons.contains("Cy"), "{persons}");
    let comments = text_of(&bytes, "xl/comments1.xml").unwrap();
    assert!(comments.contains("[Threaded comment]") && comments.contains("tc={"), "{comments}");
    assert!(!comments.contains("comment-state") && !comments.contains("extLst"), "no Kition extension: {comments}");
    let types = text_of(&bytes, "[Content_Types].xml").unwrap();
    assert!(types.contains("application/vnd.ms-excel.threadedcomments+xml") && types.contains("application/vnd.ms-excel.person+xml"), "{types}");

    let (back, _) = read_xlsx(&bytes).unwrap();
    let comments = &back.sheets[0].comments;
    assert_eq!(comments.get(&at("B2")), Some(&thread));
    assert_eq!(comments.get(&at("D4")), Some(&note));
    assert_eq!(comments.get(&at("E5")), Some(&hidden));
    assert_eq!(write_xlsx(&back).unwrap(), bytes, "the same workbook writes the same bytes");
}

#[test]
fn a_workbook_without_threads_writes_no_threaded_parts() {
    let mut wb = minimal();
    wb.sheet_mut(0).unwrap().comments.insert(
        at("A1"),
        Comment { author: "Cy".into(), text: "note".into(), replies: vec![], threaded: false, resolved: false, hidden: true, ..Default::default() },
    );
    let bytes = write_xlsx(&wb).unwrap();
    assert!(text_of(&bytes, "xl/persons/person.xml").is_none());
    assert!(text_of(&bytes, "xl/threadedComments/threadedComment1.xml").is_none());
}
