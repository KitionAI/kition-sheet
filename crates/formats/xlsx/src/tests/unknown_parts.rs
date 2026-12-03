//! Parts Sheet does not model are written back byte for byte (kit-data sheet.md Q4, decision D9):
//! the VBA project and its signature, custom XML, a link to another workbook, printer settings, a
//! background picture, a thumbnail; with the relationships that lead to them under their own ids
//! and the markup naming those ids. An `.xlsm` keeps its macros; an `.xlsx` leaves them out.

use std::io::Read;

use super::make_zip;
use crate::{read_xlsx, write_xlsm, write_xlsx};

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PR: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const VBA: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 1, 2, 3, 255];
const SIGNATURE: &[u8] = &[7, 7, 7, 0, 9];
const PRINTER: &[u8] = &[0, 1, 0, 2, 0, 3, 0xFE];
const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 0];
const ITEM: &str = r#"<?xml version="1.0"?><root xmlns="urn:example:data"><value>kept</value></root>"#;
const ITEM_PROPS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?><ds:datastoreItem ds:itemID="{11111111-2222-3333-4444-555555555555}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml"><ds:schemaRefs/></ds:datastoreItem>"#;
const LINK: &str = r#"<?xml version="1.0"?><externalLink xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><externalBook r:id="rId1"><sheetNames><sheetName val="Prices"/></sheetNames></externalBook></externalLink>"#;

fn rel(id: &str, ty: &str, target: &str) -> String {
    format!(r#"<Relationship Id="{id}" Type="{ty}" Target="{target}"/>"#)
}

fn rels(items: &[String]) -> String {
    format!(r#"<?xml version="1.0"?><Relationships xmlns="{PR}">{}</Relationships>"#, items.concat())
}

/// A macro-enabled workbook with parts Sheet does not model.
fn workbook() -> Vec<u8> {
    let types = r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="bin" ContentType="application/vnd.ms-office.vbaProject"/><Default Extension="png" ContentType="image/png"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.ms-excel.sheet.macroEnabled.main+xml"/><Override PartName="/xl/vbaProjectSignature.bin" ContentType="application/vnd.ms-office.vbaProjectSignature"/><Override PartName="/xl/printerSettings/printerSettings1.bin" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.printerSettings"/><Override PartName="/customXml/itemProps1.xml" ContentType="application/vnd.openxmlformats-officedocument.customXmlProperties+xml"/><Override PartName="/xl/externalLinks/externalLink1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.externalLink+xml"/></Types>"#;
    let root = rels(&[
        rel("rId1", &format!("{R}/officeDocument"), "xl/workbook.xml"),
        rel("rId2", "http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail", "docProps/thumbnail.png"),
    ]);
    let wb = format!(
        r#"<?xml version="1.0"?><workbook xmlns="{MAIN}" xmlns:r="{R}"><workbookPr codeName="ThisWorkbook"/><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets><externalReferences><externalReference r:id="rId4"/></externalReferences></workbook>"#
    );
    let wb_rels = rels(&[
        rel("rId1", &format!("{R}/worksheet"), "worksheets/sheet1.xml"),
        rel("rId2", "http://schemas.microsoft.com/office/2006/relationships/vbaProject", "vbaProject.bin"),
        rel("rId3", &format!("{R}/customXml"), "../customXml/item1.xml"),
        rel("rId4", &format!("{R}/externalLink"), "externalLinks/externalLink1.xml"),
        rel("rId5", &format!("{R}/calcChain"), "calcChain.xml"),
        // A part of a kind Sheet does not know, named as a part the writer makes.
        rel("rId6", "urn:example:rel/thing", "theme/theme1.xml"),
    ]);
    let sheet = format!(
        r#"<?xml version="1.0"?><worksheet xmlns="{MAIN}" xmlns:r="{R}"><sheetPr codeName="Sheet1"/><sheetData><row r="1"><c r="A1"><v>7</v></c></row></sheetData><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/><pageSetup orientation="portrait" r:id="rId1"/><picture r:id="rId2"/></worksheet>"#
    );
    let sheet_rels = rels(&[
        rel("rId1", &format!("{R}/printerSettings"), "../printerSettings/printerSettings1.bin"),
        rel("rId2", &format!("{R}/image"), "../media/image1.png"),
    ]);
    let vba_rels = rels(&[rel("rId1", "http://schemas.microsoft.com/office/2006/relationships/vbaProjectSignature", "vbaProjectSignature.bin")]);
    let item_rels = rels(&[rel("rId1", &format!("{R}/customXmlProps"), "itemProps1.xml")]);
    let link_rels = format!(
        r#"<?xml version="1.0"?><Relationships xmlns="{PR}"><Relationship Id="rId1" Type="{R}/externalLinkPath" Target="Prices.xlsx" TargetMode="External"/></Relationships>"#
    );
    let calc = format!(r#"<?xml version="1.0"?><calcChain xmlns="{MAIN}"><c r="A1" i="1"/></calcChain>"#);
    let thing = r#"<?xml version="1.0"?><thing xmlns="urn:example:thing"/>"#;
    make_zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("docProps/thumbnail.png", PNG),
        ("xl/workbook.xml", wb.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
        ("xl/printerSettings/printerSettings1.bin", PRINTER),
        ("xl/media/image1.png", PNG),
        ("xl/vbaProject.bin", VBA),
        ("xl/_rels/vbaProject.bin.rels", vba_rels.as_bytes()),
        ("xl/vbaProjectSignature.bin", SIGNATURE),
        ("customXml/item1.xml", ITEM.as_bytes()),
        ("customXml/_rels/item1.xml.rels", item_rels.as_bytes()),
        ("customXml/itemProps1.xml", ITEM_PROPS.as_bytes()),
        ("xl/externalLinks/externalLink1.xml", LINK.as_bytes()),
        ("xl/externalLinks/_rels/externalLink1.xml.rels", link_rels.as_bytes()),
        ("xl/calcChain.xml", calc.as_bytes()),
        ("xl/theme/theme1.xml", thing.as_bytes()),
    ])
}

fn bytes_of(package: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut file = zip.by_name(name).ok()?;
    let mut out = Vec::new();
    file.read_to_end(&mut out).unwrap();
    Some(out)
}

fn text_of(package: &[u8], name: &str) -> String {
    String::from_utf8(bytes_of(package, name).unwrap_or_else(|| panic!("no {name}"))).unwrap()
}

#[test]
fn unknown_parts_come_back_byte_for_byte_in_an_xlsm() {
    let (wb, report) = read_xlsx(&workbook()).unwrap();
    assert!(!report.warnings.iter().any(|w| w.contains("macro") || w.contains("VBA")), "{:?}", report.warnings);
    assert!(report.warnings.iter().any(|w| w.contains("links to other workbooks") && w.contains("does not update")), "{:?}", report.warnings);
    assert!(wb.kept.has_macros());
    let out = write_xlsm(&wb).unwrap();
    for (name, bytes) in [
        ("xl/vbaProject.bin", VBA),
        ("xl/vbaProjectSignature.bin", SIGNATURE),
        ("xl/printerSettings/printerSettings1.bin", PRINTER),
        ("xl/media/image1.png", PNG),
        ("docProps/thumbnail.png", PNG),
        ("customXml/item1.xml", ITEM.as_bytes()),
        ("customXml/itemProps1.xml", ITEM_PROPS.as_bytes()),
        ("xl/externalLinks/externalLink1.xml", LINK.as_bytes()),
    ] {
        assert_eq!(bytes_of(&out, name).as_deref(), Some(bytes), "{name}");
    }
    assert!(bytes_of(&out, "xl/calcChain.xml").is_none(), "the calculation chain is never kept");
    let types = text_of(&out, "[Content_Types].xml");
    assert!(
        types.contains(r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.ms-excel.sheet.macroEnabled.main+xml"/>"#),
        "{types}"
    );
    assert!(types.contains(r#"<Override PartName="/xl/vbaProject.bin" ContentType="application/vnd.ms-office.vbaProject"/>"#), "{types}");
    let wb_rels = text_of(&out, "xl/_rels/workbook.xml.rels");
    for expected in [
        r#"Id="rId2" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin""#,
        r#"Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml""#,
        r#"Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLink" Target="externalLinks/externalLink1.xml""#,
    ] {
        assert!(wb_rels.contains(expected), "{expected} in {wb_rels}");
    }
    assert_eq!(wb_rels.matches(r#"Id="rId4""#).count(), 1, "no id is given twice: {wb_rels}");
    assert!(text_of(&out, "xl/_rels/vbaProject.bin.rels").contains(r#"Target="vbaProjectSignature.bin""#));
    assert!(text_of(&out, "xl/externalLinks/_rels/externalLink1.xml.rels").contains(r#"Target="Prices.xlsx" TargetMode="External""#));
    let book = text_of(&out, "xl/workbook.xml");
    assert!(book.contains(r#"<workbookPr codeName="ThisWorkbook"/>"#), "{book}");
    assert!(book.contains(r#"<externalReference r:id="rId4"/>"#), "{book}");
    let sheet = text_of(&out, "xl/worksheets/sheet1.xml");
    assert!(sheet.contains(r#"<sheetPr codeName="Sheet1">"#), "{sheet}");
    assert!(sheet.contains(r#"orientation="portrait" r:id="rId1"/>"#), "{sheet}");
    assert!(sheet.contains(r#"<picture r:id="rId2"/>"#), "{sheet}");
    let sheet_rels = text_of(&out, "xl/worksheets/_rels/sheet1.xml.rels");
    assert!(sheet_rels.contains(r#"Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/printerSettings" Target="../printerSettings/printerSettings1.bin""#), "{sheet_rels}");
    assert!(text_of(&out, "_rels/.rels").contains(r#"Target="docProps/thumbnail.png""#));
    // A kept part named as one the writer makes moves aside, and its relationship follows.
    assert!(text_of(&out, "xl/theme/kept/theme1.xml").contains("urn:example:thing"));
    assert!(wb_rels.contains(r#"Id="rId6" Type="urn:example:rel/thing" Target="theme/kept/theme1.xml""#), "{wb_rels}");
    // Opened again, the same parts are kept, and saving again gives the same bytes.
    let (again, _) = read_xlsx(&out).unwrap();
    let mut moved = wb.kept.clone();
    for part in &mut moved.parts {
        if part.name == "xl/theme/theme1.xml" {
            part.name = "xl/theme/kept/theme1.xml".into();
        }
    }
    for rel in &mut moved.workbook {
        if rel.target == "xl/theme/theme1.xml" {
            rel.target = "xl/theme/kept/theme1.xml".into();
        }
    }
    let names = |k: &kition_sheet_model::KeptParts| {
        let mut n: Vec<String> = k.parts.iter().map(|p| p.name.clone()).collect();
        n.sort();
        n
    };
    assert_eq!(names(&again.kept), names(&moved));
    assert_eq!(again.sheets[0].kept, wb.sheets[0].kept);
    assert_eq!(write_xlsm(&again).unwrap(), write_xlsm(&again).unwrap());
    assert_eq!(write_xlsm(&read_xlsx(&write_xlsm(&again).unwrap()).unwrap().0).unwrap(), write_xlsm(&again).unwrap());
}

#[test]
fn an_xlsx_leaves_the_macros_out_and_keeps_the_rest() {
    let (wb, _) = read_xlsx(&workbook()).unwrap();
    let out = write_xlsx(&wb).unwrap();
    assert!(bytes_of(&out, "xl/vbaProject.bin").is_none());
    assert!(bytes_of(&out, "xl/vbaProjectSignature.bin").is_none());
    assert!(!text_of(&out, "xl/_rels/workbook.xml.rels").contains("vbaProject"));
    assert!(!text_of(&out, "[Content_Types].xml").contains("macroEnabled"));
    assert_eq!(bytes_of(&out, "customXml/item1.xml").as_deref(), Some(ITEM.as_bytes()));
    assert_eq!(bytes_of(&out, "xl/printerSettings/printerSettings1.bin").as_deref(), Some(PRINTER));
}
