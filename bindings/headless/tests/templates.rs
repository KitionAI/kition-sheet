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
            data: vec![0xD0, 0xCF, 0x11, 0xE0, 1, 2, 3],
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
