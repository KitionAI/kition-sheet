//! Sheets Sheet does not show (a chart on a tab of its own, a dialog, a macro sheet) stay in the
//! file: their parts byte for byte with what they lead to, their tabs where they stood among the
//! worksheets, and the defined names scoped to them.

use std::io::Read;
use std::sync::Arc;

use kition_sheet_model::{DefinedName, Sheet, Visibility, Workbook};

use super::make_zip;
use crate::{read_xlsx, write_xlsm, write_xlsx};

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PR: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MACRO: &str = "http://schemas.microsoft.com/office/2006/relationships/xlMacrosheet";

const CHART: &str = r#"<?xml version="1.0"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea/></c:chart></c:chartSpace>"#;
const DRAWING: &str = r#"<?xml version="1.0"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"><xdr:absoluteAnchor/></xdr:wsDr>"#;

fn rels(items: &[(&str, &str, &str)]) -> String {
    let items: String = items.iter().map(|(id, ty, target)| format!(r#"<Relationship Id="{id}" Type="{ty}" Target="{target}"/>"#)).collect();
    format!(r#"<?xml version="1.0"?><Relationships xmlns="{PR}">{items}</Relationships>"#)
}

fn worksheet(value: u32) -> String {
    format!(r#"<?xml version="1.0"?><worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1"><v>{value}</v></c></row></sheetData></worksheet>"#)
}

fn chart_sheet() -> String {
    format!(
        r#"<?xml version="1.0"?><chartsheet xmlns="{MAIN}" xmlns:r="{R}"><sheetPr codeName="Chart1"/><sheetViews><sheetView workbookViewId="0"/></sheetViews><drawing r:id="rId1"/></chartsheet>"#
    )
}

fn macro_sheet() -> String {
    format!(
        r#"<?xml version="1.0"?><xm:macrosheet xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main" xmlns="{MAIN}"><sheetData><row r="1"><c r="A1"><f>HALT()</f></c></row></sheetData></xm:macrosheet>"#
    )
}

fn dialog_sheet() -> String {
    format!(r#"<?xml version="1.0"?><dialogsheet xmlns="{MAIN}"><sheetViews><sheetView workbookViewId="0"/></sheetViews></dialogsheet>"#)
}

/// `First`, the chart sheet `Totals & more`, `Second` with a chart sheet's names around it, the
/// dialog `Ask` (hidden), `Third`, and the macro sheet `Macro1`.
fn workbook() -> Vec<u8> {
    let types = r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/chartsheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml"/><Override PartName="/xl/dialogsheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.dialogsheet+xml"/><Override PartName="/xl/macrosheets/sheet1.xml" ContentType="application/vnd.ms-excel.macrosheet+xml"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/><Override PartName="/xl/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#;
    let root = rels(&[("rId1", &format!("{R}/officeDocument"), "xl/workbook.xml")]);
    let wb = format!(
        r#"<?xml version="1.0"?><workbook xmlns="{MAIN}" xmlns:r="{R}"><bookViews><workbookView firstSheet="2" activeTab="2"/></bookViews><sheets><sheet name="First" sheetId="1" r:id="rId1"/><sheet name="Totals &amp; more" sheetId="4" r:id="rId2"/><sheet name="Second" sheetId="2" r:id="rId3"/><sheet name="Ask" sheetId="5" state="hidden" r:id="rId4"/><sheet name="Third" sheetId="3" r:id="rId5"/><sheet name="Macro1" sheetId="6" r:id="rId6"/></sheets><definedNames><definedName name="_xlnm.Print_Area" localSheetId="2">Second!$A$1:$B$2</definedName><definedName name="Local" localSheetId="4">Third!$A$1</definedName><definedName name="Of_Chart" localSheetId="1" hidden="1">Second!$A$1&amp;"x"</definedName><definedName name="Of_Macro" localSheetId="5">Macro1!$A$1</definedName></definedNames></workbook>"#
    );
    let wb_rels = rels(&[
        ("rId1", &format!("{R}/worksheet"), "worksheets/sheet1.xml"),
        ("rId2", &format!("{R}/chartsheet"), "chartsheets/sheet1.xml"),
        ("rId3", &format!("{R}/worksheet"), "worksheets/sheet2.xml"),
        ("rId4", &format!("{R}/dialogsheet"), "dialogsheets/sheet1.xml"),
        ("rId5", &format!("{R}/worksheet"), "worksheets/sheet3.xml"),
        ("rId6", MACRO, "macrosheets/sheet1.xml"),
    ]);
    make_zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("xl/workbook.xml", wb.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", worksheet(1).as_bytes()),
        ("xl/worksheets/sheet2.xml", worksheet(2).as_bytes()),
        ("xl/worksheets/sheet3.xml", worksheet(3).as_bytes()),
        ("xl/chartsheets/sheet1.xml", chart_sheet().as_bytes()),
        ("xl/chartsheets/_rels/sheet1.xml.rels", rels(&[("rId1", &format!("{R}/drawing"), "../drawings/drawing1.xml")]).as_bytes()),
        ("xl/drawings/drawing1.xml", DRAWING.as_bytes()),
        ("xl/drawings/_rels/drawing1.xml.rels", rels(&[("rId1", &format!("{R}/chart"), "../charts/chart1.xml")]).as_bytes()),
        ("xl/charts/chart1.xml", CHART.as_bytes()),
        ("xl/dialogsheets/sheet1.xml", dialog_sheet().as_bytes()),
        ("xl/macrosheets/sheet1.xml", macro_sheet().as_bytes()),
    ])
}

fn part(package: &[u8], name: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut file = zip.by_name(name).ok()?;
    let mut out = String::new();
    file.read_to_string(&mut out).unwrap();
    Some(out)
}

/// The tabs of a package in order: name, sheet id, and the part each leads to.
fn tabs(package: &[u8]) -> Vec<(String, u32, String)> {
    let book = crate::xml::parse(part(package, "xl/workbook.xml").unwrap().as_bytes()).unwrap();
    let rels = crate::xml::parse(part(package, "xl/_rels/workbook.xml.rels").unwrap().as_bytes()).unwrap();
    let sheets = book.child("sheets").unwrap();
    sheets
        .kids("sheet")
        .map(|s| {
            let id = s.attr("id").unwrap();
            let target = rels.kids("Relationship").find(|r| r.attr("Id") == Some(id)).and_then(|r| r.attr("Target")).unwrap();
            (s.attr("name").unwrap().to_owned(), s.attr_u32("sheetId").unwrap(), target.to_owned())
        })
        .collect()
}

fn names(package: &[u8]) -> Vec<(String, Option<u32>, String)> {
    let book = crate::xml::parse(part(package, "xl/workbook.xml").unwrap().as_bytes()).unwrap();
    let Some(names) = book.child("definedNames") else { return vec![] };
    names.kids("definedName").map(|d| (d.attr("name").unwrap().to_owned(), d.attr_u32("localSheetId"), d.text.clone())).collect()
}

fn titles(package: &[u8]) -> Vec<String> {
    tabs(package).into_iter().map(|(name, ..)| name).collect()
}

#[test]
fn a_chart_sheet_a_dialog_and_a_macro_sheet_stay_in_the_file() {
    let (wb, report) = read_xlsx(&workbook()).unwrap();
    assert_eq!(wb.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["First", "Second", "Third"]);
    assert!(report.warnings.iter().any(|w| w.contains("Totals & more") && w.contains("chartsheet")), "{:?}", report.warnings);
    let out = write_xlsm(&wb).unwrap();
    assert_eq!(
        tabs(&out),
        [
            ("First".to_owned(), 1, "worksheets/sheet1.xml".to_owned()),
            ("Totals & more".to_owned(), 4, "chartsheets/sheet1.xml".to_owned()),
            ("Second".to_owned(), 2, "worksheets/sheet2.xml".to_owned()),
            ("Ask".to_owned(), 5, "dialogsheets/sheet1.xml".to_owned()),
            ("Third".to_owned(), 3, "worksheets/sheet3.xml".to_owned()),
            ("Macro1".to_owned(), 6, "macrosheets/sheet1.xml".to_owned()),
        ]
    );
    for (name, written) in [
        ("xl/chartsheets/sheet1.xml", chart_sheet()),
        ("xl/drawings/drawing1.xml", DRAWING.to_owned()),
        ("xl/charts/chart1.xml", CHART.to_owned()),
        ("xl/dialogsheets/sheet1.xml", dialog_sheet()),
        ("xl/macrosheets/sheet1.xml", macro_sheet()),
    ] {
        assert_eq!(part(&out, name), Some(written), "{name}");
    }
    assert!(part(&out, "xl/chartsheets/_rels/sheet1.xml.rels").unwrap().contains(r#"Id="rId1""#));
    assert!(part(&out, "xl/drawings/_rels/drawing1.xml.rels").unwrap().contains(r#"Target="../charts/chart1.xml""#));
    let types = part(&out, "[Content_Types].xml").unwrap();
    assert!(types.contains(
        r#"PartName="/xl/chartsheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml""#
    ));
    let book = part(&out, "xl/workbook.xml").unwrap();
    assert!(book.contains(r#"name="Ask" sheetId="5" state="hidden""#), "{book}");
    // The sheet that was active and the first tab shown, counted among all the tabs.
    assert!(book.contains(r#"firstSheet="2" activeTab="2""#), "{book}");
    // Every name scoped to a sheet names the place that sheet has now, the kept ones' as written.
    let mut names = names(&out);
    names.sort();
    assert_eq!(
        names,
        [
            ("Local".to_owned(), Some(4), "Third!$A$1".to_owned()),
            ("Of_Chart".to_owned(), Some(1), "Second!$A$1&\"x\"".to_owned()),
            ("Of_Macro".to_owned(), Some(5), "Macro1!$A$1".to_owned()),
            ("_xlnm.Print_Area".to_owned(), Some(2), "Second!$A$1:$B$2".to_owned()),
        ]
    );
    // Opened and saved again, the same.
    let (again, _) = read_xlsx(&out).unwrap();
    assert_eq!(again.kept, wb.kept);
    assert_eq!(write_xlsm(&again).unwrap(), out);
}

#[test]
fn the_kept_sheets_keep_their_place_as_worksheets_come_go_and_move() {
    let (wb, _) = read_xlsx(&workbook()).unwrap();
    let edited = |edit: &dyn Fn(&mut Workbook)| {
        let mut wb = wb.clone();
        edit(&mut wb);
        write_xlsm(&wb).unwrap()
    };
    // A sheet whose number and name the kept chart sheet has: the kept one gives way.
    let out = edited(&|wb| {
        let mut sheet = Sheet::new("totals & MORE");
        sheet.sheet_id = 4;
        wb.sheets.insert(1, Arc::new(sheet));
        wb.names.push(DefinedName { name: "New".into(), scope: Some(1), formula: "1".into(), comment: String::new(), hidden: false });
        wb.names[0].scope = Some(3);
    });
    assert_eq!(titles(&out), ["First", "Totals & more (2)", "totals & MORE", "Second", "Ask", "Third", "Macro1"]);
    let mut ids: Vec<u32> = tabs(&out).iter().map(|(_, id, _)| *id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 7, "every tab has a number of its own");
    let mut scopes = names(&out);
    scopes.sort();
    assert_eq!(
        scopes.iter().map(|(n, s, _)| (n.as_str(), s.unwrap())).collect::<Vec<_>>(),
        [("Local", 5), ("New", 2), ("Of_Chart", 1), ("Of_Macro", 6), ("_xlnm.Print_Area", 3)]
    );
    // Without the worksheet before it, a kept sheet stands after the one before that.
    let out = edited(&|wb| {
        wb.sheets.remove(1);
        wb.names.clear();
    });
    assert_eq!(titles(&out), ["First", "Totals & more", "Ask", "Third", "Macro1"]);
    let out = edited(&|wb| {
        wb.sheets.remove(0);
        wb.names.clear();
    });
    assert_eq!(titles(&out), ["Totals & more", "Second", "Ask", "Third", "Macro1"]);
    // A worksheet moved takes the kept sheets after it along.
    let out = edited(&|wb| {
        wb.sheets.rotate_left(1);
        wb.names.clear();
    });
    assert_eq!(titles(&out), ["Second", "Ask", "Third", "Macro1", "First", "Totals & more"]);
}

#[test]
fn a_workbook_without_macros_leaves_the_macro_sheet_out() {
    let (wb, _) = read_xlsx(&workbook()).unwrap();
    assert!(wb.kept.has_macros());
    let out = write_xlsx(&wb).unwrap();
    assert_eq!(titles(&out), ["First", "Totals & more", "Second", "Ask", "Third"]);
    assert!(part(&out, "xl/macrosheets/sheet1.xml").is_none());
    assert!(!names(&out).iter().any(|(name, ..)| name == "Of_Macro"));
}

#[test]
fn a_chart_sheet_that_is_the_only_tab_shown_stays_the_only_one() {
    let (mut wb, _) = read_xlsx(&workbook()).unwrap();
    for i in 0..wb.sheets.len() {
        wb.sheet_mut(i).unwrap().visibility = Visibility::Hidden;
    }
    let book = part(&write_xlsx(&wb).unwrap(), "xl/workbook.xml").unwrap();
    assert_eq!(book.matches(r#"state="hidden""#).count(), 4, "{book}");
    assert!(book.contains(r#"activeTab="1""#), "{book}");
}

/// A kept chart sheet's drawing named as one the writer makes moves aside with what leads to it.
#[test]
fn a_kept_chart_and_a_sheet_s_own_chart_do_not_share_a_part() {
    let (mut wb, _) = read_xlsx(&workbook()).unwrap();
    let png = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 0];
    wb.sheet_mut(0).unwrap().images.push(kition_sheet_model::Image {
        id: 9,
        anchor: kition_sheet_model::Anchor { width: 40.0, height: 30.0, ..Default::default() },
        data: png.into(),
        awaited: None,
        mime: "image/png".into(),
        alt: String::new(),
        blip_ext: None,
        crop: Default::default(),
        adjust: Default::default(),
    });
    let out = write_xlsx(&wb).unwrap();
    assert_eq!(part(&out, "xl/drawings/kept/drawing1.xml").as_deref(), Some(DRAWING));
    assert!(part(&out, "xl/chartsheets/_rels/sheet1.xml.rels").unwrap().contains(r#"Target="../drawings/kept/drawing1.xml""#));
    assert!(part(&out, "xl/drawings/kept/_rels/drawing1.xml.rels").unwrap().contains(r#"Target="../../charts/chart1.xml""#));
    assert!(part(&out, "xl/drawings/drawing1.xml").unwrap().contains("xdr:pic"));
}

/// A workbook opened from its document state can name kept parts whose bytes its host has not given:
/// they are left out of the file with what cannot stand without them, never written empty.
#[test]
fn a_kept_part_without_its_bytes_is_left_out_with_what_names_it() {
    let (mut wb, _) = read_xlsx(&workbook()).unwrap();
    let whole = write_xlsm(&wb).unwrap();
    for part in wb.kept.parts.iter_mut().filter(|part| part.name == "xl/drawings/drawing1.xml") {
        part.data = Default::default();
    }
    let out = write_xlsm(&wb).unwrap();
    assert_eq!(titles(&out), ["First", "Second", "Ask", "Third", "Macro1"]);
    for gone in ["xl/chartsheets/sheet1.xml", "xl/drawings/drawing1.xml", "xl/charts/chart1.xml"] {
        assert!(part(&whole, gone).is_some());
        assert_eq!(part(&out, gone), None, "{gone}");
    }
    assert!(!names(&out).iter().any(|(name, ..)| name == "Of_Chart"));
    // The other kept tabs are as they were, and so is the workbook that waits for the bytes.
    for kept in ["xl/dialogsheets/sheet1.xml", "xl/macrosheets/sheet1.xml"] {
        assert_eq!(part(&out, kept), part(&whole, kept), "{kept}");
    }
    assert!(wb.kept.parts.iter().any(|part| part.name == "xl/chartsheets/sheet1.xml"));

    // A dialog without its bytes: its tab goes, and the chart sheet stays.
    let (mut wb, _) = read_xlsx(&workbook()).unwrap();
    for part in wb.kept.parts.iter_mut().filter(|part| part.name == "xl/dialogsheets/sheet1.xml") {
        part.data = Default::default();
    }
    let out = write_xlsm(&wb).unwrap();
    assert_eq!(titles(&out), ["First", "Totals & more", "Second", "Third", "Macro1"]);
    assert_eq!(part(&out, "xl/charts/chart1.xml").as_deref(), Some(CHART));
}
