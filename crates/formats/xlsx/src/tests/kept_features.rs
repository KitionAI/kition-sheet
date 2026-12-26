//! Worksheet features the editor does not show come back from a save as the file had them, in the
//! order the format asks for: passwords of protected sheets and workbooks, the ranges people may
//! edit, scenarios, the last sort, ignored errors, the headers and footers of the first and the
//! even pages, and every link however many there are. What is not kept is said.

use std::io::Read;

use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_model::{KeptRel, SheetProtection};

use super::{make_zip, minimal};
use crate::{read_xlsx, write_xlsx};

const BIN: &str = "http://example.com/rel?kind=a&b=\"c\"<d>";

/// A part of a saved workbook.
fn part(package: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap_or_else(|e| panic!("{name}: {e}")).read_to_string(&mut out).unwrap();
    out
}

/// The worksheet of a file with `body`, after it was opened and saved.
fn saved(body: &str) -> (String, Vec<String>) {
    let (wb, report) = read_xlsx(&minimal(body, &[], "", "")).unwrap();
    let out = write_xlsx(&wb).unwrap();
    // It opens again, and says nothing the first open did not.
    let again = read_xlsx(&out).unwrap().1;
    assert!(again.warnings.iter().all(|w| report.warnings.contains(w)), "{:?}", again.warnings);
    (part(&out, "xl/worksheets/sheet1.xml"), report.warnings)
}

/// Whether the elements named stand in `xml` in this order.
fn in_order(xml: &str, names: &[&str]) {
    let at: Vec<usize> = names.iter().map(|n| xml.find(&format!("<{n}")).unwrap_or_else(|| panic!("no <{n}> in {xml}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{names:?} stand at {at:?} in {xml}");
}

const DATA: &str = r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row></sheetData>"#;

#[test]
fn every_link_of_a_long_list_is_kept() {
    let links: String = (1..=12_000).map(|r| format!(r#"<hyperlink ref="B{r}" r:id="rId{r}"/>"#)).collect();
    let targets: String = (1..=12_000)
        .map(|r| {
            format!(
                r#"<Relationship Id="rId{r}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/{r}" TargetMode="External"/>"#
            )
        })
        .collect();
    let rels = format!(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{targets}</Relationships>"#
    );
    let file = minimal(&format!("{DATA}<hyperlinks>{links}</hyperlinks>"), &[("xl/worksheets/_rels/sheet1.xml.rels", &rels)], "", "");
    let (wb, report) = read_xlsx(&file).unwrap();
    let last = |wb: &kition_sheet_model::Workbook| {
        let sheet = wb.sheet(0).unwrap();
        (sheet.hyperlinks.len(), sheet.hyperlinks.get(&CellRef::parse("B12000").unwrap()).map(|h| h.target.clone()))
    };
    assert_eq!(last(&wb), (12_000, Some("https://example.com/12000".into())));
    assert!(report.warnings.iter().all(|w| !w.contains("link")), "{:?}", report.warnings);
    assert_eq!(last(&read_xlsx(&write_xlsx(&wb).unwrap()).unwrap().0), last(&wb));
}

#[test]
fn a_link_over_whole_columns_stays_on_what_they_hold_and_says_so() {
    let row = r#"<row r="1048576"><c r="A1048576"><v>3</v></c></row></sheetData>"#;
    let body = format!(r#"{}<hyperlinks><hyperlink ref="A1:C1048576" location="Data!A1"/></hyperlinks>"#, DATA.replace("</sheetData>", row));
    let (wb, report) = read_xlsx(&minimal(&body, &[], "", "")).unwrap();
    let links: Vec<String> = wb.sheet(0).unwrap().hyperlinks.keys().map(CellRef::a1).collect();
    assert_eq!(links, ["A1", "A2", "A1048576"], "the cells that hold something");
    assert!(report.warnings.iter().any(|w| w.contains("the link over A:C")), "{:?}", report.warnings);
}

#[test]
fn a_protected_sheet_keeps_its_password() {
    for password in [r#"algorithmName="SHA-512" hashValue="q8qX/w==" saltValue="xYz0AA==" spinCount="100000""#, r#"password="83AF""#] {
        let (xml, warnings) = saved(&format!(r#"{DATA}<sheetProtection {password} sheet="1" objects="1" scenarios="1" formatCells="0"/>"#));
        let element = xml.split("<sheetProtection").nth(1).and_then(|rest| rest.split('>').next()).unwrap();
        for attr in password.split(' ').chain([r#"sheet="1""#, r#"formatCells="0""#]) {
            assert!(element.contains(attr), "{attr} in {element}");
        }
        assert!(warnings.iter().any(|w| w.contains("password, which stays in the file")), "{warnings:?}");
    }
    // One without a password is written without one, and one no longer protected not at all.
    let (mut wb, _) = read_xlsx(&minimal(&format!(r#"{DATA}<sheetProtection sheet="1" password="83AF"/>"#), &[], "", "")).unwrap();
    wb.sheet_mut(0).unwrap().protection = None;
    assert!(!part(&write_xlsx(&wb).unwrap(), "xl/worksheets/sheet1.xml").contains("sheetProtection"));
    let mut plain = kition_sheet_model::Workbook::new();
    plain.sheet_mut(0).unwrap().protection = Some(SheetProtection::default());
    let xml = part(&write_xlsx(&plain).unwrap(), "xl/worksheets/sheet1.xml");
    assert!(xml.contains("<sheetProtection") && !xml.contains("password"), "{xml}");
}

#[test]
fn a_protected_workbook_keeps_its_password() {
    let element = r#"<workbookProtection workbookAlgorithmName="SHA-512" workbookHashValue="q8qX/w==" workbookSaltValue="xYz0AA==" workbookSpinCount="100000" lockStructure="1" lockWindows="1"/>"#;
    let (wb, _) = read_xlsx(&minimal(DATA, &[], "", element)).unwrap();
    assert!(wb.protected_structure);
    let xml = part(&write_xlsx(&wb).unwrap(), "xl/workbook.xml");
    for attr in [
        "workbookAlgorithmName=\"SHA-512\"",
        "workbookHashValue=\"q8qX/w==\"",
        "workbookSaltValue=",
        "workbookSpinCount=",
        "lockStructure=\"1\"",
        "lockWindows=\"1\"",
    ] {
        assert!(xml.contains(attr), "{attr} in {xml}");
    }
    assert_eq!(xml.matches("<workbookProtection").count(), 1);
    in_order(&xml, &["workbookPr", "workbookProtection", "bookViews", "sheets"]);
    // Unprotected here: no password stays behind.
    let mut open = wb.clone();
    open.protected_structure = false;
    assert!(!part(&write_xlsx(&open).unwrap(), "xl/workbook.xml").contains("lockStructure"));
}

#[test]
fn features_the_editor_does_not_show_stay_in_the_file_in_order() {
    // A custom view has elements of its own of the same names: they are not the sheet's.
    let body = format!(
        r#"{DATA}<sheetProtection sheet="1" password="83AF"/><protectedRanges><protectedRange password="CC1A" sqref="A1:A2 C3" name="Input"/></protectedRanges><scenarios current="0"><scenario name="Best &amp; worst" count="1"><inputCells r="A1" val="9"/></scenario></scenarios><sortState ref="A1:A2"><sortCondition descending="1" ref="A1:A2"/></sortState><customSheetViews><customSheetView guid="{{0}}"><headerFooter differentFirst="1"><firstHeader>view</firstHeader></headerFooter></customSheetView></customSheetViews><mergeCells count="1"><mergeCell ref="D1:E1"/></mergeCells><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/><headerFooter differentOddEven="1" differentFirst="1"><oddHeader>&amp;COdd</oddHeader><oddFooter>&amp;P</oddFooter><evenHeader>&amp;LEven</evenHeader><evenFooter>even foot</evenFooter><firstHeader>&amp;RFirst &lt;1&gt;</firstHeader><firstFooter>first foot</firstFooter></headerFooter><rowBreaks count="1" manualBreakCount="1"><brk id="1" max="16383" man="1"/></rowBreaks><cellWatches><cellWatch r="A1"/></cellWatches><ignoredErrors><ignoredError sqref="A1:A2" numberStoredAsText="1"/></ignoredErrors>"#
    );
    let (xml, warnings) = saved(&body);
    in_order(
        &xml,
        &[
            "sheetData",
            "sheetProtection",
            "protectedRanges",
            "scenarios",
            "sortState",
            "mergeCells",
            "pageMargins",
            "headerFooter",
            "rowBreaks",
            "cellWatches",
            "ignoredErrors",
        ],
    );
    for kept in [
        r#"<protectedRange password="CC1A" sqref="A1:A2 C3" name="Input"/>"#,
        r#"<scenario name="Best &amp; worst" count="1"><inputCells r="A1" val="9"/></scenario>"#,
        r#"<sortCondition descending="1" ref="A1:A2"/>"#,
        r#"<cellWatch r="A1"/>"#,
        r#"<ignoredError sqref="A1:A2" numberStoredAsText="1"/>"#,
        r#"<headerFooter differentOddEven="1" differentFirst="1"><oddHeader>&amp;COdd</oddHeader><oddFooter>&amp;P</oddFooter><evenHeader>&amp;LEven</evenHeader><evenFooter>even foot</evenFooter><firstHeader>&amp;RFirst &lt;1&gt;</firstHeader><firstFooter>first foot</firstFooter></headerFooter>"#,
    ] {
        assert!(xml.contains(kept), "{kept} in {xml}");
    }
    assert!(warnings.iter().any(|w| w.contains("custom views")), "{warnings:?}");
    // Saved once more it is the same.
    let (wb, _) = read_xlsx(&minimal(&body, &[], "", "")).unwrap();
    let once = write_xlsx(&wb).unwrap();
    let twice = write_xlsx(&read_xlsx(&once).unwrap().0).unwrap();
    assert_eq!(part(&twice, "xl/worksheets/sheet1.xml"), xml);
    // A header changed here is the one written, the other pages' stay.
    let mut changed = wb.clone();
    changed.sheet_mut(0).unwrap().print.header = "&CNew".into();
    let xml = part(&write_xlsx(&changed).unwrap(), "xl/worksheets/sheet1.xml");
    assert!(xml.contains("<oddHeader>&amp;CNew</oddHeader>") && xml.contains("<firstFooter>first foot</firstFooter>"), "{xml}");
}

#[test]
fn a_file_written_with_a_prefix_keeps_its_features_too() {
    let sheet = r#"<?xml version="1.0"?><x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData><x:row r="1"><x:c r="A1"><x:v>1</x:v></x:c></x:row></x:sheetData><x:scenarios><x:scenario name="S" count="1"><x:inputCells r="A1" val="2"/></x:scenario></x:scenarios></x:worksheet>"#;
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    let file = minimal("", &[], "", "");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        let name = entry.name().to_owned();
        parts.push((name.clone(), if name == "xl/worksheets/sheet1.xml" { sheet.as_bytes().to_vec() } else { data }));
    }
    let parts: Vec<(&str, &[u8])> = parts.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
    let (wb, _) = read_xlsx(&make_zip(&parts)).unwrap();
    let xml = part(&write_xlsx(&wb).unwrap(), "xl/worksheets/sheet1.xml");
    assert!(xml.contains(r#"<scenarios><scenario name="S" count="1"><inputCells r="A1" val="2"/></scenario></scenarios>"#), "{xml}");
}

#[test]
fn a_declaration_nobody_uses_does_not_lose_the_last_sort() {
    let sort = r#"<sortState xmlns:rd="http://example.com/richdata" ref="A1:A2"><sortCondition ref="A1:A2" descending="1"/></sortState>"#;
    let (xml, warnings) = saved(&format!("{DATA}{sort}"));
    assert!(xml.contains(r#"<sortState ref="A1:A2"><sortCondition ref="A1:A2" descending="1"/></sortState>"#), "{xml}");
    assert!(!warnings.iter().any(|w| w.contains("sort")), "{warnings:?}");
    // Names of the other vocabulary cannot stand without it: that is said, as nothing to act on.
    let used = sort.replace("<sortCondition ", "<sortCondition rd:kind=\"x\" ");
    let (_, report) = read_xlsx(&minimal(&format!("{DATA}{used}"), &[], "", "")).unwrap();
    assert!(report.warnings.iter().any(|w| w.contains("last sorted")), "{:?}", report.warnings);
    assert_eq!(report.losses().count(), 0);
}

#[test]
fn what_a_save_leaves_out_is_said() {
    let phonetic = r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>課</t><rPh sb="0" eb="1"><t>カ</t></rPh></is></c></row></sheetData>"#;
    let (_, warnings) = saved(phonetic);
    assert!(warnings.iter().any(|w| w.contains("phonetic")), "{warnings:?}");
    let (_, report) = read_xlsx(&minimal(phonetic, &[], "", "")).unwrap();
    assert_eq!(report.losses().count(), 0, "no cell reads otherwise without them");
}

#[test]
fn a_few_links_over_ranges_do_not_fill_the_memory() {
    let target = format!("https://example.com/{}", "a".repeat(5_000));
    let rels = format!(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{target}" TargetMode="External"/></Relationships>"#
    );
    let links: String = (0..100).map(|i| format!(r#"<hyperlink ref="A{}:J{}" r:id="rId1"/>"#, i * 1000 + 1, (i + 1) * 1000)).collect();
    let file = minimal(&format!("{DATA}<hyperlinks>{links}</hyperlinks>"), &[("xl/worksheets/_rels/sheet1.xml.rels", &rels)], "", "");
    let (wb, report) = read_xlsx(&file).unwrap();
    let read = &wb.sheet(0).unwrap().hyperlinks;
    let texts: usize = read.values().map(|link| link.target.len()).sum();
    assert!(read.len() >= 10_000 && texts <= crate::sheet_read::LINK_ROOM, "{} links, {texts} bytes", read.len());
    assert!(report.losses().any(|w| w.contains("the link over A99001:J100000 is kept on its cells that hold something")), "{:?}", report.warnings);
    // Written as few links, with the one address they share.
    let out = write_xlsx(&wb).unwrap();
    assert_eq!(part(&out, "xl/worksheets/_rels/sheet1.xml.rels").matches("/hyperlink\"").count(), 1);
    assert!(part(&out, "xl/worksheets/sheet1.xml").matches("<hyperlink ").count() <= 100);
    assert_eq!(read_xlsx(&out).unwrap().0.sheet(0).unwrap().hyperlinks.len(), read.len());
}

#[test]
fn equal_links_side_by_side_are_written_as_one() {
    let each: String = ["B2", "C2", "B3", "C3", "D3"].iter().map(|at| format!(r#"<hyperlink ref="{at}" location="Data!A1"/>"#)).collect();
    let others = r#"<hyperlink ref="B4:C4" location="Data!A2"/><hyperlink ref="F1:F3" location="Data!A1" tooltip="t"/>"#;
    let (written, _) = saved(&format!("{DATA}<hyperlinks>{each}{others}</hyperlinks>"));
    let refs: Vec<&str> = written.split("<hyperlink ref=\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
    assert_eq!(refs, ["F1:F3", "B2:C2", "B3:D3", "B4:C4"]);
    // As many cells in one as a link read is put on each of, though none of them holds anything.
    let long = r#"<hyperlinks><hyperlink ref="C1:D5000" location="Data!A1"/><hyperlink ref="C5001:D9000" location="Data!A1"/></hyperlinks>"#;
    let (wb, _) = read_xlsx(&minimal(&format!("{DATA}{long}"), &[], "", "")).unwrap();
    assert_eq!(wb.sheet(0).unwrap().hyperlinks.len(), 18_000);
    let (again, report) = read_xlsx(&write_xlsx(&wb).unwrap()).unwrap();
    assert_eq!((again.sheet(0).unwrap().hyperlinks.len(), report.losses().count()), (18_000, 0));
}

#[test]
fn a_kept_relationship_with_unusual_characters_is_written_well_formed() {
    let mut wb = kition_sheet_model::Workbook::new();
    wb.kept.package.push(KeptRel { id: "r&1".into(), ty: BIN.into(), target: "https://example.com/?a=1&b=2".into(), external: true });
    let out = write_xlsx(&wb).unwrap();
    let rels = crate::xml::parse(part(&out, "_rels/.rels").as_bytes()).unwrap();
    let rel = rels.kids("Relationship").find(|r| r.attr("Id") == Some("r&1")).unwrap();
    assert_eq!(rel.attr("Type"), Some(BIN));
    assert!(read_xlsx(&out).is_ok());
}

#[test]
fn a_link_on_a_block_of_cells_is_on_each() {
    let (wb, _) =
        read_xlsx(&minimal(&format!(r#"{DATA}<hyperlinks><hyperlink ref="A1:B3" location="Data!A1"/></hyperlinks>"#), &[], "", "")).unwrap();
    let block = RangeRef::parse("A1:B3").unwrap();
    assert!(block.iter().all(|c| wb.sheet(0).unwrap().hyperlinks.contains_key(&c)));
}
