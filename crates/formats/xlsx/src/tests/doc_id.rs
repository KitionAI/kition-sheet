//! An `.xlsx` carries the KDM document it is a copy of in a custom XML part (kit-data sheet.md
//! Q5): written on save, read on open; other custom XML parts are kept beside it.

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

#[test]
fn the_document_id_is_written_in_custom_xml_and_read_back() {
    let mut wb = Workbook::new();
    wb.identities.document = Some(ID.into());
    let out = write_xlsx(&wb).unwrap();
    let item = text_of(&out, "customXml/item1.xml").unwrap();
    assert!(item.contains(&format!(r#"<kition xmlns="urn:kition:sheet:1"><docId>{ID}</docId></kition>"#)), "{item}");
    assert!(text_of(&out, "customXml/itemProps1.xml").unwrap().contains("ds:itemID="));
    assert!(text_of(&out, "customXml/_rels/item1.xml.rels").unwrap().contains(r#"Target="itemProps1.xml""#));
    assert!(text_of(&out, "xl/_rels/workbook.xml.rels").unwrap().contains(r#"/customXml" Target="../customXml/item1.xml""#));
    assert!(text_of(&out, "[Content_Types].xml").unwrap().contains("/customXml/itemProps1.xml"));
    let (back, _) = read_xlsx(&out).unwrap();
    assert_eq!(back.identities.document.as_deref(), Some(ID));
    // Kition's own part is not kept as an unknown part: saving again writes it once.
    assert!(back.kept.parts.is_empty(), "{:?}", back.kept.parts.iter().map(|p| &p.name).collect::<Vec<_>>());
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
    assert!(text_of(&out, "customXml/item2.xml").unwrap().contains(ID));
    let (back, _) = read_xlsx(&out).unwrap();
    assert_eq!(back.identities.document.as_deref(), Some(ID));
    assert_eq!(back.kept.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["customXml/item1.xml"]);
}

/// `file.identity` and `file.fork` of an `.xlsx`: the id is read without the workbook, and a fork
/// rewrites only Kition's part (another program's custom XML and every other entry as they were).
#[test]
fn the_document_id_is_read_and_replaced_without_the_workbook() {
    const OTHER: &str = "0192f3a4-5b6c-7d8e-9f01-000000000002";
    let item = r#"<?xml version="1.0"?><data xmlns="urn:example:data"/>"#;
    let bytes = minimal(
        "<sheetData/>",
        &[("customXml/item1.xml", item)],
        r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/>"#,
        "",
    );
    assert_eq!(crate::doc_id_of(&bytes), None, "another program's custom XML names no document");
    assert!(crate::with_doc_id(&bytes, OTHER).is_err(), "a package naming none is its own fork");
    let (mut wb, _) = read_xlsx(&bytes).unwrap();
    wb.identities.document = Some(ID.into());
    let named = write_xlsx(&wb).unwrap();
    assert_eq!(crate::doc_id_of(&named).as_deref(), Some(ID));

    let forked = crate::with_doc_id(&named, OTHER).unwrap();
    assert_eq!(crate::doc_id_of(&forked).as_deref(), Some(OTHER));
    assert_eq!(read_xlsx(&forked).unwrap().0.identities.document.as_deref(), Some(OTHER));
    assert_eq!(text_of(&forked, "customXml/item1.xml").as_deref(), Some(item));
    let names = |package: &[u8]| zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap().file_names().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(names(&forked), names(&named));
    for name in names(&named).iter().filter(|name| *name != "customXml/item2.xml") {
        assert_eq!(text_of(&forked, name), text_of(&named, name), "{name}");
    }
    assert!(crate::with_doc_id(&named, "not an id").is_err());
    assert_eq!(crate::doc_id_of(b"not a package"), None);
}
