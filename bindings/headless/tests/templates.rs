//! `template.instantiate` (`KitTemplates 1.0`, the kits' engine row of section 12) on the Sheet kit,
//! as a host calls it: kition-headless's conformance check (`template_ready`) with sample workbooks.
//! An `.xltx` with a comment is written as an `.xlsx` workbook, its comment left out by default and
//! kept on request (TF2, TI5); an `.xltm` is written as an `.xlsx` and reports its macros as
//! `macros_dropped` (TF3); a plain `.xlsx` stays an `.xlsx` with no Kition id; a `.ksheet` embeds
//! its KDM state, so a new workbook made from one is a fork under a new internal id with no history
//! (TI1), its comment threads left out unless kept. A file of another format and a package of
//! another kit's document are refused, and an existing target is never replaced (TI6). The engine's
//! own `fork_file` and `instantiate_format`, the editor's steps, are checked on the same samples
//! (`check_with_page`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::{Read, Write};
use std::sync::Arc;

use kition_headless::template_ready::{self, Page, Template, TemplateProbe};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::KitDocument;
use kition_sheet::SheetFiles;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

const MANIFEST: &str = include_str!("../../../kit.json");

/// The comments a workbook holds: the notes and threaded comments of an Excel package's sheets, or
/// the `Comment` objects of a `.ksheet`'s KDM state.
struct Probe;

impl TemplateProbe for Probe {
    fn comments(&self, file: &[u8], format: &str) -> Result<usize, String> {
        if format == "ksheet" {
            return template_ready::kdm_comments(&SheetFiles, file);
        }
        let (wb, _) = kition_sheet_engine::io::open_bytes(&format!("file.{format}"), file).map_err(|error| error.to_string())?;
        Ok(wb.sheets.iter().map(|sheet| sheet.comments.len()).sum())
    }
}

/// A budget with a heading and a total, saved as `name` (its extension gives the format), with a
/// comment on the total when `comment` is set.
fn budget(name: &str, comment: bool) -> Vec<u8> {
    let mut doc = SheetDocument::create(name, 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": "Budget" })).unwrap();
    doc.execute("cell.set", json!({ "cell": "B4", "input": "=SUM(B2:B3)" })).unwrap();
    if comment {
        doc.execute("comment.add", json!({ "cell": "B4", "body": "Fill in this year's figures.", "author": "Ann" })).unwrap();
    }
    doc.save(Some(name)).unwrap()
}

/// An `.xltm`: a template with a VBA project, its main part the macro-enabled template's.
fn macro_template() -> Vec<u8> {
    use kition_sheet_engine::model::{KeptPart, KeptParts, KeptRel, Workbook};
    let mut wb = Workbook::new();
    wb.kept = KeptParts {
        parts: vec![KeptPart {
            name: "xl/vbaProject.bin".into(),
            content_type: "application/vnd.ms-office.vbaProject".into(),
            data: vec![0xD0, 0xCF, 0x11, 0xE0, 1, 2, 3].into(),
            awaited: None,
            rels: vec![],
        }],
        workbook: vec![KeptRel {
            id: "rId42".into(),
            ty: "http://schemas.microsoft.com/office/2006/relationships/vbaProject".into(),
            target: "xl/vbaProject.bin".into(),
            external: false,
        }],
        code_name: Some("ThisWorkbook".into()),
        ..KeptParts::default()
    };
    let xlsm = kition_sheet_engine::io::save_bytes(&wb, "Macros.xlsm").unwrap();
    // The same package with the macro-enabled template's main part.
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(xlsm)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().to_owned();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if name == "[Content_Types].xml" {
            data = String::from_utf8(data)
                .unwrap()
                .replace("application/vnd.ms-excel.sheet.macroEnabled.main+xml", "application/vnd.ms-excel.template.macroEnabled.main+xml")
                .into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn workbooks_instantiate_as_templates_by_the_rules() {
    let templates = [
        Template::new("budget.xltx", budget("budget.xltx", true)).comments(1),
        Template::new("macros.xltm", macro_template()).lossy(&["macros_dropped"]),
        Template::new("plain.xlsx", budget("plain.xlsx", false)),
        Template::new("reviewed.ksheet", budget("reviewed.ksheet", true)).comments(1),
        Template::new("plain.xls", xls(false)),
    ];
    let kit = || {
        let info = KitInfo::from_manifest(MANIFEST, &[], kition_sheet_kit::EDITOR_STATE).unwrap();
        Headless::<SheetDocument>::with_kdm_state_port(info).with_comment_members().with_file_identity(FileIdentity::Embedded(Arc::new(SheetFiles)))
    };
    if let Err(failures) = template_ready::check_with_page(MANIFEST, &templates, &Probe, Page::of::<SheetDocument>(), kit) {
        panic!("template.instantiate breaks the rules:\n{}", failures.join("\n"));
    }
}

/// TF2 and TI4 on an `.xltx`: the new workbook's main part is the workbook's, its core properties
/// carry `now` as the creation and modification times with no revision, and the author and title
/// given; the answer names the properties written.
#[test]
fn an_xltx_becomes_a_workbook_with_new_core_properties() {
    use kition_kit::template::{InstantiateFormatParams, TemplateComments, TemplateProperties};
    let template = budget("budget.xltx", true);
    let params = InstantiateFormatParams {
        instantiates_as: Some("xlsx".into()),
        now: "2026-12-19T09:30:00Z".into(),
        properties: TemplateProperties { author: Some("Bo".into()), title: Some("Budget 2027".into()) },
        comments: TemplateComments::Drop,
    };
    let made = SheetDocument::instantiate_format(&template, "xltx", &params).unwrap();
    assert_eq!(made.format, "xlsx");
    assert_eq!(made.properties, params.properties);
    assert!(made.lossy.is_empty(), "{:?}", made.lossy);
    let part = |name: &str| {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&made.bytes)).unwrap();
        let mut text = String::new();
        archive.by_name(name).map(|mut entry| entry.read_to_string(&mut text).unwrap()).ok().map(|_| text)
    };
    let types = part("[Content_Types].xml").unwrap();
    assert!(types.contains("spreadsheetml.sheet.main+xml") && !types.contains("template.main+xml"), "{types}");
    assert!(!types.contains("comments+xml"), "the comment parts are left out: {types}");
    let core = part("docProps/core.xml").unwrap();
    for wanted in [
        "<dc:creator>Bo</dc:creator>",
        "<dc:title>Budget 2027</dc:title>",
        ">2026-12-19T09:30:00Z</dcterms:created>",
        ">2026-12-19T09:30:00Z</dcterms:modified>",
    ] {
        assert!(core.contains(wanted), "{wanted} in {core}");
    }
    assert!(!core.contains("cp:revision"), "{core}");
}

/// A BIFF record.
fn rec(kind: u16, data: &[u8]) -> Vec<u8> {
    let mut out = kind.to_le_bytes().to_vec();
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// A compound file holding the one stream `Workbook` (regular 512-byte sectors).
fn compound(stream: &[u8]) -> Vec<u8> {
    let mut stream = stream.to_vec();
    stream.resize(stream.len().max(4096).div_ceil(512) * 512, 0);
    let sectors = stream.len() / 512;
    let mut b = vec![0u8; 512 * 3];
    b[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    b[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
    b[26..28].copy_from_slice(&3u16.to_le_bytes());
    b[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    b[30..32].copy_from_slice(&9u16.to_le_bytes());
    b[32..34].copy_from_slice(&6u16.to_le_bytes());
    b[44..48].copy_from_slice(&1u32.to_le_bytes());
    b[48..52].copy_from_slice(&1u32.to_le_bytes());
    b[56..60].copy_from_slice(&4096u32.to_le_bytes());
    b[60..64].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    b[68..72].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    for i in 0..109 {
        b[76 + i * 4..80 + i * 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    }
    b[76..80].copy_from_slice(&0u32.to_le_bytes());
    let fat = 512;
    for i in 0..128 {
        b[fat + i * 4..fat + i * 4 + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    }
    b[fat..fat + 4].copy_from_slice(&0xFFFF_FFFDu32.to_le_bytes());
    b[fat + 4..fat + 8].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    for s in 0..sectors {
        let next = if s + 1 == sectors { 0xFFFF_FFFE } else { (s + 3) as u32 };
        b[fat + (s + 2) * 4..fat + (s + 2) * 4 + 4].copy_from_slice(&next.to_le_bytes());
    }
    for (k, (entry, kind, start, size)) in
        [("Root Entry", 5u8, 0xFFFF_FFFEu32, 0u32), ("Workbook", 2, 2, stream.len() as u32)].into_iter().enumerate()
    {
        let e = 1024 + k * 128;
        let units: Vec<u16> = entry.encode_utf16().collect();
        for (i, u) in units.iter().enumerate() {
            b[e + i * 2..e + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
        b[e + 64..e + 66].copy_from_slice(&((units.len() as u16 + 1) * 2).to_le_bytes());
        b[e + 66] = kind;
        for at in [68, 72, 76] {
            b[e + at..e + at + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        }
        if k == 0 {
            b[e + 76..e + 80].copy_from_slice(&1u32.to_le_bytes());
        }
        b[e + 116..e + 120].copy_from_slice(&start.to_le_bytes());
        b[e + 120..e + 124].copy_from_slice(&size.to_le_bytes());
    }
    b.extend_from_slice(&stream);
    b
}

/// An Excel 97-2003 workbook (BIFF8) of one sheet with 5 in A1, and a note on A1 when `note` is
/// set.
fn xls(note: bool) -> Vec<u8> {
    let bof = |dt: u16| {
        let mut d = 0x0600u16.to_le_bytes().to_vec();
        d.extend_from_slice(&dt.to_le_bytes());
        d.extend_from_slice(&[0; 12]);
        rec(0x0809, &d)
    };
    let mut globals = bof(0x0005);
    globals.extend(rec(0x0042, &1200u16.to_le_bytes()));
    let sheet_at = globals.len();
    let mut sheet_record = 0u32.to_le_bytes().to_vec();
    sheet_record.extend_from_slice(&[0, 0, 6, 0]);
    sheet_record.extend_from_slice(b"Sheet1");
    globals.extend(rec(0x0085, &sheet_record));
    globals.extend(rec(0x000A, &[]));
    let mut sheet = bof(0x0010);
    let mut number = vec![0, 0, 0, 0, 0, 0];
    number.extend_from_slice(&5.0f64.to_le_bytes());
    sheet.extend(rec(0x0203, &number));
    if note {
        // OBJ (ftCmo: a note, id 1), TXO with its text in a CONTINUE, NOTE on A1 by Ann.
        let mut obj = vec![0x15, 0, 0x12, 0, 0x19, 0, 1, 0];
        obj.extend_from_slice(&[0; 14]);
        obj.extend_from_slice(&[0, 0, 0, 0]);
        sheet.extend(rec(0x005D, &obj));
        let text = "Fill in this year's figures.";
        let mut txo = vec![0u8; 18];
        txo[10..12].copy_from_slice(&(text.len() as u16).to_le_bytes());
        sheet.extend(rec(0x01B6, &txo));
        let mut chars = vec![0u8];
        chars.extend_from_slice(text.as_bytes());
        sheet.extend(rec(0x003C, &chars));
        let mut runs = vec![0u8; 16];
        runs[8..10].copy_from_slice(&(text.len() as u16).to_le_bytes());
        sheet.extend(rec(0x003C, &runs));
        let mut note = vec![0, 0, 0, 0, 0, 0, 1, 0];
        note.extend_from_slice(&3u16.to_le_bytes());
        note.push(0);
        note.extend_from_slice(b"Ann");
        note.push(0);
        sheet.extend(rec(0x001C, &note));
    }
    sheet.extend(rec(0x000A, &[]));
    let mut stream = globals;
    let first = stream.len() as u32;
    stream.extend(sheet);
    stream[sheet_at + 4..sheet_at + 8].copy_from_slice(&first.to_le_bytes());
    compound(&stream)
}

/// TI5 for a format the kit only reads: an `.xls` whose notes would have to be left out is
/// refused as `template_unsupported` (the kit cannot write an `.xls` without them); with the
/// comments kept, or with no comment to leave out, it is the template's bytes.
#[test]
fn an_xls_with_comments_is_refused_unless_they_are_kept() {
    use kition_kit::template::{InstantiateFormatParams, TemplateComments, TemplateError};
    let noted = xls(true);
    assert_eq!(Probe.comments(&noted, "xls").unwrap(), 1, "the sample holds its note");
    let params = |comments| InstantiateFormatParams { now: "2026-12-19T09:30:00Z".into(), comments, ..InstantiateFormatParams::default() };
    match SheetDocument::instantiate_format(&noted, "xls", &params(TemplateComments::Drop)) {
        Err(TemplateError::Unsupported(detail)) => assert!(detail.contains("comments"), "{detail}"),
        other => panic!("an .xls with a note and comments: \"drop\" is refused, not {other:?}"),
    }
    let kept = SheetDocument::instantiate_format(&noted, "xls", &params(TemplateComments::Keep)).unwrap();
    assert_eq!((kept.bytes, kept.format.as_str()), (noted, "xls"));
    let plain = xls(false);
    let made = SheetDocument::instantiate_format(&plain, "xls", &params(TemplateComments::Drop)).unwrap();
    assert_eq!(made.bytes, plain);
}

/// Saving an `.xltx` writes a template: the template's main part content type, which opens again
/// as the same workbook; an `.xlsx` save stays a workbook (owner 2026-12-19: `.xltx` is edited).
#[test]
fn saving_an_xltx_writes_a_template() {
    let saved = budget("Budget.xltx", false);
    let part = |bytes: &[u8], name: &str| {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
        text
    };
    let types = part(&saved, "[Content_Types].xml");
    assert!(types.contains("spreadsheetml.template.main+xml") && !types.contains("spreadsheetml.sheet.main+xml"), "{types}");
    let mut reopened = SheetDocument::open("Budget.xltx", &saved).unwrap();
    assert_eq!(reopened.execute("cell.get", json!({ "cell": "A1" })).unwrap()["value"], "Budget");
    let again = reopened.save(Some("Budget.xltx")).unwrap();
    assert!(part(&again, "[Content_Types].xml").contains("spreadsheetml.template.main+xml"));
    assert!(part(&budget("Budget.xlsx", false), "[Content_Types].xml").contains("spreadsheetml.sheet.main+xml"));
}
