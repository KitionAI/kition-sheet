//! What a file loses is told: a workbook whose file holds something Kition Sheet does not read says so
//! in the notice the editor shows as it opens, whether or not a KDM state is opened beside it, and in
//! its check (`sheet.not-kept`). There, and in an export and a workbook made from it as a template, it
//! is lost only once the file that is written has it no more. What the file keeps without the editor
//! showing it is information, and stays through an edit and a save.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::{Read, Write};

use kition_kit::KitDocument;
use kition_kit::diagnostics::Severity;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

const CODE: &str = "sheet.not-kept";
const ICONS: &str = "icon filters in AutoFilters are not supported";
const FILTER: &str = "<autoFilter ref=\"A1:B3\"><filterColumn colId=\"0\"><iconFilter iconSet=\"3Arrows\" iconId=\"0\"/></filterColumn></autoFilter>";
const VIEWS: &str = "sheet \"Sheet1\" has custom views, which Sheet does not show";
const VIEWS_XML: &str = "<customSheetViews><customSheetView guid=\"{5E8C1A2B-0000-4000-8000-000000000001}\"/></customSheetViews>";

fn made() -> SheetDocument {
    let mut doc = SheetDocument::create("Plan.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["Region", "Sales"], ["North", 120], ["South", 80]] })).unwrap();
    doc
}

/// The text of a package's part.
fn part(package: &[u8], name: &str) -> Option<String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut text = String::new();
    archive.by_name(name).ok()?.read_to_string(&mut text).unwrap();
    Some(text)
}

/// `package` with each part passed through `edit`, and the parts of `more`.
fn edited(package: &[u8], edit: impl Fn(&str, String) -> String, more: &[(&str, &str)]) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        let data = String::from_utf8(data).map(|text| edit(entry.name(), text).into_bytes()).unwrap_or_else(|error| error.into_bytes());
        out.start_file(entry.name(), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    for (name, text) in more {
        out.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(text.as_bytes()).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// The plan with a filter by icon, which the kit does not read, and a chart sheet, which it keeps as
/// it is.
fn file() -> Vec<u8> {
    let edit = |name: &str, text: String| {
        match name {
        "xl/worksheets/sheet1.xml" => text.replace(
            "<pageMargins",
            &format!("{FILTER}<pageMargins"),
        ),
        "xl/workbook.xml" => text.replace("</sheets>", "<sheet name=\"Growth\" sheetId=\"9\" r:id=\"rIdG\"/></sheets>"),
        "xl/_rels/workbook.xml.rels" => text.replace(
            "</Relationships>",
            "<Relationship Id=\"rIdG\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet\" Target=\"chartsheets/sheet1.xml\"/></Relationships>",
        ),
        "[Content_Types].xml" => text.replace(
            "</Types>",
            "<Override PartName=\"/xl/chartsheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml\"/></Types>",
        ),
        _ => text,
    }
    };
    let chart = "<chartsheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetViews><sheetView workbookViewId=\"0\"/></sheetViews></chartsheet>";
    let bytes = edited(&made().save(Some("Plan.xlsx")).unwrap(), edit, &[("xl/chartsheets/sheet1.xml", chart)]);
    assert!(part(&bytes, "xl/worksheets/sheet1.xml").unwrap().contains("iconFilter "), "the file has the filter");
    bytes
}

/// A condition of its own for the column filtered by icon.
fn by_region() -> serde_json::Value {
    json!({ "cell": "A1", "criterion": { "kind": "values", "values": ["North"], "blanks": false } })
}

fn told(doc: &SheetDocument, severity: Severity) -> Vec<String> {
    doc.check().into_iter().filter(|d| d.code == CODE && d.severity == severity).map(|d| d.message).collect()
}

fn notice(doc: &SheetDocument) -> String {
    doc.inspect().unwrap()["notice"]["text"].as_str().unwrap_or_default().to_owned()
}

#[test]
fn what_a_file_loses_is_told_when_it_opens() {
    let bytes = file();
    let mut doc = SheetDocument::open("Plan.xlsx", &bytes).unwrap();
    assert_eq!(told(&doc, Severity::Warning), Vec::<String>::new());
    let kept = told(&doc, Severity::Info);
    assert_eq!(kept[0], format!("Not shown here, and kept in the file: {ICONS}."));
    assert!(kept.iter().any(|note| note.starts_with("sheet \"Growth\" is a chartsheet")), "the chart sheet is kept: {kept:?}");
    assert!(notice(&doc).ends_with(&format!("\n{ICONS}")), "{}", notice(&doc));
    // Beside a KDM state, as the editor opens it.
    let snapshot = SheetDocument::open("Plan.xlsx", &bytes).unwrap().snapshot().unwrap();
    let beside = SheetDocument::open_with_kdm_state("Plan.xlsx", &bytes, &snapshot, &[]).unwrap();
    assert_eq!((told(&beside, Severity::Warning), told(&beside, Severity::Info), notice(&beside)), (vec![], kept.clone(), notice(&doc)));
    // The chart sheet goes through an edit and a save, and so does the filter, which nobody changed:
    // who opens the file again is told the same.
    let first = notice(&doc);
    doc.execute("cell.set", json!({ "cell": "A9", "input": "x" })).unwrap();
    doc.execute("sheet.rename", json!({ "name": "Regions" })).unwrap();
    assert_eq!((told(&doc, Severity::Warning), told(&doc, Severity::Info)), (vec![], kept.clone()));
    doc.execute("edit.undo", json!({})).unwrap();
    let saved = doc.save(Some("Plan.xlsx")).unwrap();
    assert!(part(&saved, "xl/workbook.xml").unwrap().contains("name=\"Growth\""));
    let sheet = part(&saved, "xl/worksheets/sheet1.xml").unwrap();
    assert!(sheet.contains(FILTER) && sheet.contains("r=\"A9\""), "{sheet}");
    let again = SheetDocument::open("Plan.xlsx", &saved).unwrap();
    assert_eq!((told(&again, Severity::Warning), told(&again, Severity::Info), notice(&again)), (vec![], kept, first));
    // Another condition in its place, and it is gone.
    doc.execute("data.filterBy", by_region()).unwrap();
    assert_eq!(told(&doc, Severity::Warning), [format!("Not kept from the file that was opened: {ICONS}.")]);
    assert!(!told(&doc, Severity::Info).iter().any(|told| told.contains(ICONS)));
    assert!(!part(&doc.save(Some("Plan.xlsx")).unwrap(), "xl/worksheets/sheet1.xml").unwrap().contains("iconFilter"));
}

/// Of two columns filtered by icon one gets another condition: the check says that one of the two is
/// gone and that one is kept.
#[test]
fn of_several_things_told_alike_each_has_its_own_fate() {
    let second = "<filterColumn colId=\"1\"><iconFilter iconSet=\"3Arrows\" iconId=\"1\"/></filterColumn></autoFilter>";
    let both = |name: &str, text: String| if name == "xl/worksheets/sheet1.xml" { text.replace("</autoFilter>", second) } else { text };
    let mut doc = SheetDocument::open("Plan.xlsx", &edited(&file(), both, &[])).unwrap();
    assert_eq!(told(&doc, Severity::Info)[0], format!("Not shown here, and kept in the file: {ICONS}."));
    doc.execute("data.filterBy", by_region()).unwrap();
    assert_eq!(told(&doc, Severity::Warning), [format!("Not kept from the file that was opened: {ICONS} (1 of 2).")]);
    let kept = format!("Not shown here, and kept in the file: {ICONS} (1 of 2).");
    assert!(told(&doc, Severity::Info).contains(&kept), "{:?}", told(&doc, Severity::Info));
    let sheet = part(&doc.save(Some("Plan.xlsx")).unwrap(), "xl/worksheets/sheet1.xml").unwrap();
    assert!(sheet.contains("<iconFilter iconSet=\"3Arrows\" iconId=\"1\"/>") && !sheet.contains("iconId=\"0\""), "{sheet}");
}

/// Rows put in where the file has more than the editor shows: that follows its cells into the saved
/// file, and nothing of it is told as lost. With its rows gone it is.
#[test]
fn what_is_not_shown_follows_the_rows_put_in_above_it() {
    let rule = concat!(
        "<extLst><ext uri=\"{78C0D931-6437-407d-A8EE-F0AAD7539E65}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\">",
        "<x14:conditionalFormattings xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:conditionalFormatting>",
        "<x14:cfRule type=\"iconSet\" priority=\"1\" id=\"{0000000A-0000-4000-8000-000000000002}\"><x14:iconSet iconSet=\"3Stars\"/></x14:cfRule>",
        "<xm:sqref>B2:B3</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"
    );
    let edit = |name: &str, text: String| match name {
        "xl/worksheets/sheet1.xml" => text.replace("<pageMargins", &format!("{VIEWS_XML}<pageMargins")).replace("</worksheet>", rule),
        _ => text,
    };
    let bytes = edited(&made().save(Some("Plan.xlsx")).unwrap(), edit, &[]);
    let mut doc = SheetDocument::open("Plan.xlsx", &bytes).unwrap();
    let told_first = |cells: &str| format!("sheet \"Sheet1\": the conditional format of {cells} is of a newer form, which Sheet does not show");
    let (stars, views) = (told_first("B2:B3"), VIEWS);
    assert!(notice(&doc).ends_with(&format!("\n{stars}")), "{}", notice(&doc));
    doc.execute("row.insert", json!({ "rows": "2:3" })).unwrap();
    assert_eq!(told(&doc, Severity::Warning), Vec::<String>::new());
    assert_eq!(told(&doc, Severity::Info), [format!("Not shown here, and kept in the file: {stars}."), format!("{views}.")]);
    let sheet = part(&doc.save(Some("Plan.xlsx")).unwrap(), "xl/worksheets/sheet1.xml").unwrap();
    assert!(sheet.contains("3Stars") && sheet.contains("<xm:sqref>B4:B5</xm:sqref>") && sheet.contains(VIEWS_XML), "{sheet}");
    doc.execute("row.delete", json!({ "rows": "4:5" })).unwrap();
    assert_eq!(told(&doc, Severity::Warning), [format!("Not kept from the file that was opened: {stars}.")]);
}

/// An export made over the opened file still holds what the workbook does not have of it, until that
/// is changed: then the answer and the person are told what is left out.
#[test]
fn an_export_says_what_of_the_opened_file_may_not_be_in_it() {
    let mut doc = SheetDocument::open("Plan.xlsx", &file()).unwrap();
    doc.execute("cell.set", json!({ "cell": "A9", "input": "x" })).unwrap();
    let answer = doc.execute("file.export", json!({ "format": "xlsx" })).unwrap();
    let export = kition_sheet_engine::io::base64_decode(answer["data"].as_str().unwrap()).unwrap();
    assert!(part(&export, "xl/worksheets/sheet1.xml").unwrap().contains(FILTER));
    assert!(answer.get("note").is_none() && !notice(&doc).starts_with("The Excel file"), "{answer} {}", notice(&doc));
    doc.execute("data.filterBy", by_region()).unwrap();
    let answer = doc.execute("file.export", json!({ "format": "xlsx" })).unwrap();
    let said = format!("Left out, of the file that was opened: {ICONS}.");
    assert_eq!((answer["note"].as_str(), notice(&doc)), (Some(&*said), format!("The Excel file does not hold all of this workbook:\n{said}")));
}

#[test]
fn what_is_lost_without_harm_is_information_and_no_notice() {
    let views = |name: &str, text: String| match name {
        "xl/worksheets/sheet1.xml" => text.replace("<pageMargins", &format!("{VIEWS_XML}<pageMargins")),
        _ => text,
    };
    let doc = SheetDocument::open("Plan.xlsx", &edited(&made().save(Some("Plan.xlsx")).unwrap(), views, &[])).unwrap();
    assert_eq!((told(&doc, Severity::Info), told(&doc, Severity::Warning)), (vec![format!("{VIEWS}.")], vec![]));
    assert_eq!(notice(&doc), "");
}

#[test]
fn a_file_that_loses_nothing_says_nothing() {
    let doc = SheetDocument::open("Plan.xlsx", &made().save(Some("Plan.xlsx")).unwrap()).unwrap();
    assert_eq!((doc.check(), notice(&doc)), (vec![], String::new()));
}

#[test]
fn a_pivot_table_without_its_source_is_told() {
    let mut doc = made();
    doc.execute("pivot.insert", json!({ "source": "A1:B3", "destination": "Sheet1!D1", "rows": ["Region"], "values": ["Sales"] })).unwrap();
    assert_eq!(told(&doc, Severity::Warning), Vec::<String>::new());
    let mut doc = made();
    doc.execute("sheet.insert", json!({ "name": "Report" })).unwrap();
    doc.execute("pivot.insert", json!({ "source": "Sheet1!A1:B3", "destination": "Report!A1", "rows": ["Region"], "values": ["Sales"] })).unwrap();
    doc.execute("sheet.delete", json!({ "sheet": "Sheet1" })).unwrap();
    let told = told(&doc, Severity::Warning);
    assert!(told.len() == 1 && told[0].contains("on Report is saved as plain cells"), "{told:?}");
}

#[test]
fn a_workbook_made_from_a_template_has_what_the_kit_does_not_read_of_it() {
    let params = serde_json::from_value(json!({ "instantiatesAs": "xlsx", "now": "2026-12-25T00:00:00Z" })).unwrap();
    let made = SheetDocument::instantiate_format(&file(), "xlsx", &params).unwrap();
    assert!(part(&made.bytes, "xl/worksheets/sheet1.xml").unwrap().contains(FILTER));
    assert!(made.lossy.is_empty(), "{:?}", made.lossy.iter().map(|lost| lost.detail.clone()).collect::<Vec<_>>());
}
