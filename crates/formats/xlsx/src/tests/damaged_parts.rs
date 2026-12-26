//! A part the archive cannot give back (its checksum does not match, say): what hangs off a sheet
//! is left out with a warning and the sheet's cells are kept; a sheet whose own part, or the list of
//! what hangs off it, cannot be read fails the open, for a save would write it back empty.

use std::io::Write;

use kition_sheet_core::{CellRef, Value};
use kition_sheet_model::Workbook;

use super::{CT, ROOT_RELS};
use crate::{IoError, ReadReport, read_xlsx};

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PR: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
/// In every part, so the damage has a place.
const MARK: &str = "damage-here";

fn rels(items: &[(&str, &str, &str)]) -> String {
    let items: String = items.iter().map(|(id, kind, target)| format!(r#"<Relationship Id="{id}" Type="{R}/{kind}" Target="{target}"/>"#)).collect();
    format!(r#"<?xml version="1.0"?><Relationships xmlns="{PR}">{items}</Relationships><!--{MARK}-->"#)
}

/// A sheet with a cell, a picture, a note with its box, a table and printer settings; the part
/// `damaged` does not match its checksum.
fn workbook(damaged: &str) -> Vec<u8> {
    let book = format!(
        r#"<?xml version="1.0"?><workbook xmlns="{MAIN}" xmlns:r="{R}"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="Other" sheetId="2" r:id="rId2"/></sheets></workbook><!--{MARK}-->"#
    );
    let sheet = format!(
        r#"<?xml version="1.0"?><worksheet xmlns="{MAIN}" xmlns:r="{R}"><sheetData><row r="1"><c r="A1"><v>7</v></c></row></sheetData><hyperlinks><hyperlink ref="A1" location="Other!A1"/></hyperlinks><pageSetup orientation="portrait" r:id="rId5"/><drawing r:id="rId1"/><legacyDrawing r:id="rId3"/><tableParts count="1"><tablePart r:id="rId4"/></tableParts></worksheet><!--{MARK}-->"#
    );
    let other =
        format!(r#"<?xml version="1.0"?><worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1"><v>8</v></c></row></sheetData></worksheet>"#);
    let drawing = format!(
        r#"<?xml version="1.0"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{R}"><xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="952500" cy="952500"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="2" name="P"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId1"/></xdr:blipFill><xdr:spPr/></xdr:pic><xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr><!--{MARK}-->"#
    );
    let comments = format!(
        r#"<?xml version="1.0"?><comments xmlns="{MAIN}"><authors><author>Ann</author></authors><commentList><comment ref="A1" authorId="0"><text><t>note</t></text></comment></commentList></comments><!--{MARK}-->"#
    );
    let table = format!(
        r#"<?xml version="1.0"?><table xmlns="{MAIN}" id="1" name="T" displayName="T" ref="C1:C3"><tableColumns count="1"><tableColumn id="1" name="H"/></tableColumns></table><!--{MARK}-->"#
    );
    let parts: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", CT.into()),
        ("_rels/.rels", ROOT_RELS.into()),
        ("xl/workbook.xml", book),
        ("xl/_rels/workbook.xml.rels", rels(&[("rId1", "worksheet", "worksheets/sheet1.xml"), ("rId2", "worksheet", "worksheets/sheet2.xml")])),
        ("xl/worksheets/sheet1.xml", sheet),
        ("xl/worksheets/sheet2.xml", other),
        (
            "xl/worksheets/_rels/sheet1.xml.rels",
            rels(&[
                ("rId1", "drawing", "../drawings/drawing1.xml"),
                ("rId2", "comments", "../comments1.xml"),
                ("rId3", "vmlDrawing", "../drawings/vmlDrawing1.vml"),
                ("rId4", "table", "../tables/table1.xml"),
                ("rId5", "printerSettings", "../printerSettings/printerSettings1.bin"),
            ]),
        ),
        ("xl/drawings/drawing1.xml", drawing),
        ("xl/drawings/_rels/drawing1.xml.rels", rels(&[("rId1", "image", "../media/image1.png")])),
        ("xl/media/image1.png", format!("\u{89}PNG {MARK}")),
        ("xl/drawings/vmlDrawing1.vml", format!("<xml><!--{MARK}--></xml>")),
        ("xl/comments1.xml", comments),
        ("xl/tables/table1.xml", table),
        ("xl/printerSettings/printerSettings1.bin", format!("settings {MARK}")),
    ];
    assert!(damaged.is_empty() || parts.iter().any(|(name, _)| *name == damaged), "{damaged}");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in &parts {
        zip.start_file(*name, stored).unwrap();
        zip.write_all(if *name == damaged { data.replace(MARK, "Damage-Here") } else { data.clone() }.as_bytes()).unwrap();
    }
    let mut bytes = zip.finish().unwrap().into_inner();
    if let Some(at) = bytes.windows(MARK.len()).position(|w| w == b"Damage-Here") {
        bytes[at] = b'd';
    }
    bytes
}

fn a1(wb: &Workbook, sheet: usize) -> Value {
    wb.sheets[sheet].value(CellRef::new(0, 0))
}

#[test]
fn a_sheet_keeps_its_cells_when_a_part_it_leads_to_cannot_be_read() {
    let (whole, report) = read_xlsx(&workbook("")).unwrap();
    assert!(report.warnings.iter().all(|w| w.contains("styles")), "{:?}", report.warnings);
    let holds = |wb: &Workbook| {
        let s = &wb.sheets[0];
        [!s.images.is_empty(), !s.comments.is_empty(), !s.tables.is_empty(), s.kept.printer_settings.is_some()]
    };
    assert_eq!(holds(&whole), [true; 4]);
    for (part, left) in [
        ("xl/drawings/drawing1.xml", [false, true, true, true]),
        ("xl/drawings/_rels/drawing1.xml.rels", [false, true, true, true]),
        ("xl/media/image1.png", [false, true, true, true]),
        ("xl/drawings/vmlDrawing1.vml", [true; 4]),
        ("xl/comments1.xml", [true, false, true, true]),
        ("xl/tables/table1.xml", [true, true, false, true]),
        ("xl/printerSettings/printerSettings1.bin", [true, true, true, false]),
    ] {
        let (wb, report) = read_xlsx(&workbook(part)).unwrap_or_else(|e| panic!("{part}: {e}"));
        assert_eq!((a1(&wb, 0), a1(&wb, 1)), (Value::Number(7.0), Value::Number(8.0)), "{part}");
        assert_eq!(wb.sheets[0].hyperlinks.len(), 1, "{part}");
        assert_eq!(holds(&wb), left, "{part}");
        assert!(report.warnings.iter().any(|w| w.contains(part)), "{part}: {:?}", report.warnings);
        crate::write_xlsx(&wb).unwrap_or_else(|e| panic!("{part}: {e}"));
    }
}

#[test]
fn a_workbook_whose_sheets_cannot_be_read_does_not_open() {
    for part in ["xl/worksheets/sheet1.xml", "xl/worksheets/_rels/sheet1.xml.rels", "xl/workbook.xml", "xl/_rels/workbook.xml.rels"] {
        let error = read_xlsx(&workbook(part)).map(|_| ()).unwrap_err();
        assert!(!matches!(error, IoError::TooLarge(_)) && error.to_string().contains(part), "{part}: {error}");
    }
    let error = read_xlsx(&workbook("xl/worksheets/sheet1.xml")).map(|_| ()).unwrap_err();
    assert!(error.to_string().contains("\"Data\""), "{error}");
}

/// Relationships that are no XML name no sheet: the workbook would open without any.
#[test]
fn a_workbook_whose_relationships_are_broken_does_not_open() {
    let book = format!(r#"<workbook xmlns="{MAIN}" xmlns:r="{R}"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#);
    let bytes = super::make_zip(&[
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("xl/workbook.xml", book.as_bytes()),
        ("xl/_rels/workbook.xml.rels", b"<Relationships><<<"),
        ("xl/worksheets/sheet1.xml", b"<worksheet/>"),
    ]);
    assert!(read_xlsx(&bytes).is_err());
}

/// What a report holds of what the file keeps never takes the place of something lost.
#[test]
fn notes_never_push_a_loss_out_of_the_report() {
    let mut report = ReadReport::default();
    (0..5000).for_each(|n| report.note(format!("kept {n}")));
    report.warn("a picture is lost");
    assert_eq!(report.losses().collect::<Vec<_>>(), ["a picture is lost"]);
    (0..5000).for_each(|n| report.warn(format!("lost {n}")));
    assert_eq!((report.losses().count(), report.notes.len()), (1000, 1000));
}
