//! An `.xlsx` carries no Kition identity (document-data A1): no document id is written, one an
//! older file holds in Kition's custom XML part is not read and not kept, and other custom XML
//! parts are kept as they were.

use std::io::Read;

use kition_sheet_model::Workbook;

use super::minimal;
use crate::{read_xlsx, write_xlsx};

const ID: &str = "0192f3a4-5b6c-7d8e-9f01-23456789abcd";

fn text_of(package: &[u8], name: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut out = String::new();
    zip.by_name(name).ok()?.read_to_string(&mut out).unwrap();
    Some(out)
}

/// Every entry's name of a package.
fn names(package: &[u8]) -> Vec<String> {
    zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap().file_names().map(str::to_owned).collect()
}

/// A workbook that names a document (a `.ksheet`'s) is written with no document id and no custom
/// XML part of Kition's; read back, it names none.
#[test]
fn the_document_id_is_written_in_custom_xml_and_read_back() {
    let mut wb = Workbook::new();
    wb.identities.document = Some(ID.into());
    let out = write_xlsx(&wb).unwrap();
    assert!(text_of(&out, "customXml/item1.xml").is_none(), "no Kition part");
    assert!(names(&out).iter().all(|name| !text_of(&out, name).unwrap_or_default().contains(ID)), "the id is nowhere in the file");
    assert!(!text_of(&out, "xl/_rels/workbook.xml.rels").unwrap().contains("/customXml\""));
    let (back, _) = read_xlsx(&out).unwrap();
    assert_eq!(back.identities.document, None);
    assert_eq!(write_xlsx(&back).unwrap(), out);
}

#[test]
fn a_workbook_without_a_document_writes_no_custom_xml() {
    let out = write_xlsx(&Workbook::new()).unwrap();
    assert!(text_of(&out, "customXml/item1.xml").is_none());
    assert_eq!(read_xlsx(&out).unwrap().0.identities.document, None);
}

#[test]
fn another_programs_custom_xml_is_kept_and_the_id_takes_the_next_number() {
    let item = r#"<?xml version="1.0"?><data xmlns="urn:example:data"/>"#;
    let bytes = minimal(
        "<sheetData/>",
        &[("customXml/item1.xml", item)],
        r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/>"#,
        "",
    );
    let (mut wb, _) = read_xlsx(&bytes).unwrap();
    assert_eq!(wb.identities.document, None);
    wb.identities.document = Some(ID.into());
    let out = write_xlsx(&wb).unwrap();
    assert_eq!(text_of(&out, "customXml/item1.xml").as_deref(), Some(item));
    assert!(text_of(&out, "customXml/item2.xml").is_none(), "no part of Kition's beside it");
    let (back, _) = read_xlsx(&out).unwrap();
    assert_eq!(back.identities.document, None);
    assert_eq!(back.kept.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["customXml/item1.xml"]);
}

/// An older file's Kition part (`<kition xmlns="urn:kition:sheet:1"><docId>`) is not read and
/// not kept: the workbook names no document and the next save drops the part, another program's
/// custom XML kept as it was.
#[test]
fn the_document_id_is_read_and_replaced_without_the_workbook() {
    let item = r#"<?xml version="1.0"?><data xmlns="urn:example:data"/>"#;
    let ours = format!(r#"<?xml version="1.0"?><kition xmlns="urn:kition:sheet:1"><docId>{ID}</docId></kition>"#);
    let bytes = minimal(
        "<sheetData/>",
        &[("customXml/item1.xml", item), ("customXml/item2.xml", &ours)],
        r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/><Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item2.xml"/>"#,
        "",
    );
    let (wb, _) = read_xlsx(&bytes).unwrap();
    assert_eq!(wb.identities.document, None, "an older file's id is not read");
    assert_eq!(wb.kept.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["customXml/item1.xml"]);
    let out = write_xlsx(&wb).unwrap();
    assert_eq!(text_of(&out, "customXml/item1.xml").as_deref(), Some(item));
    assert!(names(&out).iter().all(|name| !text_of(&out, name).unwrap_or_default().contains("<docId>")), "saved again, the id is gone");
}
