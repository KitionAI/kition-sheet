//! A workbook written over the file it was read from ([`crate::write_over`]).

use std::io::Read;
use std::sync::Arc;

use kition_office_core::original::Source;
use kition_sheet_core::{CellRef, Value};
use kition_sheet_model::{Cell, Sheet, SheetIdentities, StyleId, Workbook};

use super::{make_zip, minimal};
use crate::{Names, read_xlsx, read_xlsx_named, write_over, write_xlsx};

type Parts = std::collections::BTreeMap<String, Vec<u8>>;

fn parts(bytes: &[u8]) -> Parts {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let count = zip.len();
    let one = |i| {
        let mut entry = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        (entry.name().to_owned(), data)
    };
    (0..count).map(one).collect()
}

fn text(bytes: &[u8], name: &str) -> String {
    let parts = parts(bytes);
    String::from_utf8(parts.get(name).unwrap_or_else(|| panic!("no {name} in {:?}", parts.keys())).clone()).unwrap()
}

/// `bytes` read, changed by `edit` and written over itself, and what the new file calls its parts.
fn over_named(bytes: &[u8], edit: impl Fn(&mut Workbook)) -> (Vec<u8>, Option<Names>) {
    over_where(bytes, true, edit)
}

/// The same where the rows and columns of its sheets are the ones they were (`stay`), or others.
fn over_where(bytes: &[u8], stay: bool, edit: impl Fn(&mut Workbook)) -> (Vec<u8>, Option<Names>) {
    let (read, _, names) = read_xlsx_named(bytes).unwrap();
    let source = Source::read(names.format(), bytes.to_vec(), ());
    let mut now = read.clone();
    edit(&mut now);
    write_over(&now, &read, source.file().unwrap(), &names, "xlsx", &|| false, &|_| stay).unwrap()
}

fn over(bytes: &[u8], edit: impl Fn(&mut Workbook)) -> Vec<u8> {
    over_named(bytes, edit).0
}

fn write(wb: &mut Workbook, sheet: usize, cell: &str, value: Value) {
    let at = CellRef::parse(cell).unwrap();
    let style = wb.sheet(sheet).unwrap().style_id(at);
    let mut cell = Cell::value(value);
    cell.style = style;
    wb.sheet_mut(sheet).unwrap().set_cell(at, cell);
}

fn value(bytes: &[u8], sheet: usize, cell: &str) -> Value {
    read_xlsx(bytes).unwrap().0.sheet(sheet).unwrap().value(CellRef::parse(cell).unwrap())
}

const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// Two sheets whose words and looks are in the tables `strings` and `styles`; the second has what
/// this kit does not read.
fn book(strings: &str, styles: &str) -> Vec<u8> {
    let types = concat!(
        r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
        r#"<Override PartName="/xl/worksheets/first.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        r#"<Override PartName="/xl/worksheets/second.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        r#"<Override PartName="/xl/words.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#,
        r#"<Override PartName="/xl/looks.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
        r#"<Override PartName="/xl/calcChain.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml"/>"#,
        r#"</Types>"#
    );
    let book = format!(
        r#"<?xml version="1.0"?><workbook xmlns="{MAIN}" xmlns:r="{RELS}"><sheets><sheet name="One" sheetId="4" r:id="a"/><sheet name="Two" sheetId="2" r:id="b"/></sheets></workbook>"#
    );
    let leads = |id: &str, kind: &str, target: &str| format!(r#"<Relationship Id="{id}" Type="{RELS}/{kind}" Target="{target}"/>"#);
    let rels = format!(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}{}{}{}{}</Relationships>"#,
        leads("a", "worksheet", "worksheets/first.xml"),
        leads("b", "worksheet", "worksheets/second.xml"),
        leads("c", "sharedStrings", "words.xml"),
        leads("d", "styles", "looks.xml"),
        leads("e", "calcChain", "calcChain.xml"),
    );
    let sheet = |data: &str, more: &str| format!(r#"<?xml version="1.0"?><worksheet xmlns="{MAIN}"><sheetData>{data}</sheetData>{more}</worksheet>"#);
    let first = sheet(r#"<row r="1"><c r="A1" t="s"><v>1</v></c><c r="B1" s="1"><v>5</v></c></row>"#, "");
    let second = sheet(
        r#"<row r="1" spans="1:3"><c r="A1" t="s" s="2"><v>2</v></c><c r="B1"><f>One!B1*2</f><v>10</v></c></row>"#,
        r#"<extLst><ext uri="{urn:example}"><own xmlns="urn:example"/></ext></extLst>"#,
    );
    let chain = format!(r#"<?xml version="1.0"?><calcChain xmlns="{MAIN}"><c r="B1" i="2"/></calcChain>"#);
    make_zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", super::ROOT_RELS.as_bytes()),
        ("xl/workbook.xml", book.as_bytes()),
        ("xl/_rels/workbook.xml.rels", rels.as_bytes()),
        ("xl/worksheets/first.xml", first.as_bytes()),
        ("xl/worksheets/second.xml", second.as_bytes()),
        ("xl/words.xml", strings.as_bytes()),
        ("xl/looks.xml", styles.as_bytes()),
        ("xl/calcChain.xml", chain.as_bytes()),
    ])
}

fn strings() -> String {
    format!(
        r#"<?xml version="1.0"?><sst xmlns="{MAIN}" count="2" uniqueCount="3"><si><t>nobody says this</t></si><si><t>old</t></si><si><t>stays</t><phoneticPr fontId="0"/></si></sst>"#
    )
}

fn styles() -> String {
    format!(
        concat!(
            r#"<?xml version="1.0"?><styleSheet xmlns="{}"><fonts count="2"><font><sz val="11"/><name val="Arial"/></font><font><b/><sz val="11"/><name val="Arial"/></font></fonts>"#,
            r#"<fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders>"#,
            r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
            r#"<cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="2" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#,
            r#"<xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" quotePrefix="1"/></cellXfs><own xmlns="urn:example"/></styleSheet>"#
        ),
        MAIN
    )
}

/// The parts of `before` that `after` has otherwise or not at all, and those only `after` has.
fn differences(before: &[u8], after: &[u8]) -> Vec<String> {
    let (before, after) = (parts(before), parts(after));
    let mut out: Vec<String> = before.iter().filter(|(name, data)| after.get(*name) != Some(*data)).map(|(name, _)| name.clone()).collect();
    out.extend(after.keys().filter(|name| !before.contains_key(*name)).cloned());
    out
}

#[test]
fn a_workbook_that_is_the_same_is_the_file() {
    let file = book(&strings(), &styles());
    let (saved, names) = over_named(&file, |_| {});
    assert!(saved == file && names.is_some());
    // The ids Kition gives its objects are no change of the workbook.
    let with_ids = over(&file, |wb| {
        for (k, sheet) in wb.sheets.iter_mut().enumerate() {
            Arc::make_mut(sheet).identities = SheetIdentities { object: format!("sheet-{k}"), ..Default::default() };
        }
    });
    assert!(with_ids == file);
}

#[test]
fn a_new_text_goes_to_the_end_of_the_files_and_the_old_one_is_emptied() {
    let file = book(&strings(), &styles());
    let saved = over(&file, |wb| write(wb, 0, "A1", Value::Text("new".into())));
    let own = ["[Content_Types].xml", "docProps/app.xml", "docProps/core.xml", "_rels/.rels", "xl/_rels/workbook.xml.rels"];
    let differ: Vec<String> = differences(&file, &saved).into_iter().filter(|name| !own.contains(&name.as_str())).collect();
    assert_eq!(differ, ["xl/calcChain.xml", "xl/words.xml", "xl/worksheets/first.xml"], "the order of calculation is not kept");
    let words = text(&saved, "xl/words.xml");
    assert!(words.contains(r#"<si><t>nobody says this</t></si>"#) && words.contains(r#"<si><t>stays</t><phoneticPr fontId="0"/></si>"#), "{words}");
    assert!(words.contains("new") && !words.contains("old"), "{words}");
    assert_eq!((value(&saved, 0, "A1"), value(&saved, 1, "A1")), (Value::Text("new".into()), Value::Text("stays".into())));
    assert_eq!(text(&saved, "xl/worksheets/second.xml"), text(&file, "xl/worksheets/second.xml"));
}

#[test]
fn a_new_format_goes_to_the_end_of_the_files() {
    let file = book(&strings(), &styles());
    let saved = over(&file, |wb| {
        let at = CellRef::parse("B1").unwrap();
        let style = wb.sheet(0).unwrap().style_id(at);
        let style = wb.styles.derive(style, |style| style.font.italic = true);
        let mut cell = wb.sheet(0).unwrap().cell(at).unwrap().clone();
        cell.style = style;
        wb.sheet_mut(0).unwrap().set_cell(at, cell);
    });
    let looks = text(&saved, "xl/looks.xml");
    assert!(looks.contains(r#"quotePrefix="1""#) && looks.contains(r#"<own xmlns="urn:example"/>"#), "what the kit does not read stays: {looks}");
    assert_eq!(looks.matches("<xf ").count(), 5, "one more than the file's four: {looks}");
    let (read, _) = read_xlsx(&saved).unwrap();
    let style = |sheet: usize, cell: &str| {
        let sheet = read.sheet(sheet).unwrap();
        read.styles.get(sheet.style_id(CellRef::parse(cell).unwrap())).clone()
    };
    assert!(style(0, "B1").font.italic && style(1, "A1").font.bold);
    assert_eq!(style(0, "B1").num_fmt, style_of(&file, 0, "B1").num_fmt);
    assert_eq!(text(&saved, "xl/worksheets/second.xml"), text(&file, "xl/worksheets/second.xml"));
}

fn style_of(bytes: &[u8], sheet: usize, cell: &str) -> kition_sheet_model::Style {
    let (read, _) = read_xlsx(bytes).unwrap();
    let id: StyleId = read.sheet(sheet).unwrap().style_id(CellRef::parse(cell).unwrap());
    read.styles.get(id).clone()
}

/// Strings written in a way nothing can be added to: the workbook writes its own, and every sheet
/// with it, so that no number means another text.
#[test]
fn a_table_that_cannot_go_on_takes_its_sheets_with_it() {
    let odd = strings().replace("</sst>", "</sst><!-- by hand -->").replace("<si>", "<!-- one --><si>");
    let file = book(&odd, &styles());
    assert!(over(&file, |_| {}) == file, "nothing changed: the very file");
    let saved = over(&file, |wb| write(wb, 0, "A1", Value::Text("new".into())));
    assert_eq!((value(&saved, 0, "A1"), value(&saved, 1, "A1")), (Value::Text("new".into()), Value::Text("stays".into())));
}

/// The ids of a sheet are written beside the part as it went into the file: they hold for the
/// sheets that are the file's too.
#[test]
fn object_ids_hold_for_the_sheets_that_stayed() {
    let mut wb = Workbook::new();
    wb.sheets.push(Arc::new(Sheet::new("Second")));
    wb.number_sheets();
    let id = |k: usize| SheetIdentities { object: format!("sheet-{k}"), axes: [vec![format!("row-{k}")], Vec::new()], ..Default::default() };
    for k in 0..2 {
        wb.sheet_mut(k).unwrap().identities = id(k);
        write(&mut wb, k, "A1", Value::Number(1.0));
    }
    let plain = write_xlsx(&wb).unwrap();
    // As another program would write the second sheet, but for the sake of the ids Kition wrote.
    let first = over(&plain, |wb| write(wb, 0, "A1", Value::Number(2.0)));
    let (read, _) = read_xlsx(&first).unwrap();
    assert_eq!((&read.sheet(0).unwrap().identities, &read.sheet(1).unwrap().identities), (&id(0), &id(1)));
    // A file without ids gets them with the first change, for the sheets as they are in it.
    let file = book(&strings(), &styles());
    let saved = over(&file, |wb| {
        for k in 0..2 {
            wb.sheet_mut(k).unwrap().identities = id(k);
        }
        write(wb, 0, "B1", Value::Number(6.0));
    });
    let (read, _) = read_xlsx(&saved).unwrap();
    assert_eq!((&read.sheet(0).unwrap().identities, &read.sheet(1).unwrap().identities), (&id(0), &id(1)));
    let types = text(&saved, "[Content_Types].xml");
    assert!(types.contains("<Override PartName=\"/xl/kition/identities.json\""), "told by its name, as in a file Kition writes alone: {types}");
    // Saved again over that one, with other ids.
    let again = over(&saved, |wb| {
        wb.sheet_mut(1).unwrap().identities = id(7);
        write(wb, 0, "B1", Value::Number(7.0));
    });
    assert_eq!(read_xlsx(&again).unwrap().0.sheet(1).unwrap().identities, id(7));
}

/// The document id older builds wrote into a file goes with the first change.
#[test]
fn an_older_files_document_id_is_not_carried_on() {
    let ours = r#"<?xml version="1.0"?><kition xmlns="urn:kition:sheet:1"><docId>0192f3a4-5b6c-7d8e-9f01-23456789abcd</docId></kition>"#;
    let file = minimal(
        "<sheetData/>",
        &[("customXml/item2.xml", ours)],
        r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item2.xml"/>"#,
        "",
    );
    let saved = over(&file, |wb| write(wb, 0, "A1", Value::Number(1.0)));
    assert!(!parts(&saved).values().any(|data| String::from_utf8_lossy(data).contains("docId")));
    assert!(!text(&saved, "xl/_rels/workbook.xml.rels").contains("customXml"));
}

/// Of the strict form of the standard nothing goes into a package of the other form.
#[test]
fn a_file_of_the_strict_form_is_written_alone() {
    let strict: Vec<(String, Vec<u8>)> = parts(&book(&strings(), &styles()))
        .into_iter()
        .map(|(name, data)| {
            let text = String::from_utf8(data).unwrap();
            let text = text
                .replace(
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
                    "http://purl.oclc.org/ooxml/officeDocument/relationships",
                )
                .replace(MAIN, "http://purl.oclc.org/ooxml/spreadsheetml/main");
            (name, text.into_bytes())
        })
        .collect();
    let file = make_zip(&strict.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect::<Vec<_>>());
    let (saved, names) = over_named(&file, |wb| write(wb, 0, "B1", Value::Number(6.0)));
    assert!(names.is_none());
    assert_eq!(value(&saved, 0, "B1"), Value::Number(6.0));
    assert!(!parts(&saved).values().any(|data| String::from_utf8_lossy(data).contains("purl.oclc.org")));
}

const SECOND: &str = "xl/worksheets/second.xml";

/// [`book`] whose second sheet has `inside` in it.
fn book_with(inside: &str) -> Vec<u8> {
    let sheet = format!(r#"<?xml version="1.0"?><worksheet xmlns="{MAIN}" xmlns:r="{RELS}" xmlns:own="urn:example" own:id="4">{inside}</worksheet>"#);
    let mut all = parts(&book(&strings(), &styles()));
    all.insert(SECOND.to_owned(), sheet.into_bytes());
    make_zip(&all.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect::<Vec<_>>())
}

/// Three numbers and their doubles, with one formula for all, in a sheet that says more than this kit
/// knows.
const DOUBLES: &str = concat!(
    r#"<sheetPr filterMode="1"><outlinePr summaryBelow="0"/><pageSetUpPr autoPageBreaks="0"/></sheetPr><dimension ref="A1:C9"/>"#,
    r#"<sheetViews><sheetView view="pageLayout" workbookViewId="0"><selection activeCell="B2" sqref="B2:C3"/></sheetView></sheetViews>"#,
    r#"<sheetFormatPr baseColWidth="9" defaultRowHeight="15" own:descent="0.25"/>"#,
    r#"<cols><col min="1" max="1" width="12.5" bestFit="1" customWidth="1"/></cols>"#,
    "<sheetData>\n",
    r#"<row r="1" spans="1:3"><c r="A1"><v>1</v></c><c r="B1"><f t="shared" ref="B1:B3" si="0">A1*2</f><v>2</v></c></row>"#,
    r#"<row r="2" own:descent="0.25"><c r="A2" own:mark="1"><v>2</v></c><c r="B2"><f t="shared" si="0"/><v>4</v></c></row>"#,
    r#"<row r="3"><c r="A3"><v>3</v></c><c r="B3"><f t="shared" si="0"/><v>6</v></c></row><row r="9" thickBot="1"/>"#,
    "</sheetData>\n",
    r#"<phoneticPr fontId="0"/><pageMargins left="0.5" right="0.5" top="1" bottom="1" header="0.3" footer="0.3" own:unit="in"/>"#,
    r#"<pageSetup paperSize="9" horizontalDpi="600"/><headerFooter scaleWithDoc="0"><oddHeader>&amp;CTotals</oddHeader></headerFooter>"#,
    r#"<extLst><ext uri="{urn:example}"><own:rows from="2" to="3"/></ext></extLst>"#
);

/// A cell that changed is all that changes in its sheet.
#[test]
fn in_a_changed_sheet_the_rest_is_as_it_was() {
    let file = book_with(DOUBLES);
    let before = text(&file, SECOND);
    let saved = over(&file, |wb| write(wb, 1, "A3", Value::Number(5.0)));
    assert!(
        !differences(&file, &saved)
            .iter()
            .any(|name| ["xl/worksheets/first.xml", "xl/workbook.xml", "xl/words.xml", "xl/looks.xml"].contains(&name.as_str()))
    );
    assert_eq!(text(&saved, SECOND), before.replace("<v>3</v>", "<v>5</v>"));
    // A new row stands before the one that only the file has.
    let saved = over(&file, |wb| write(wb, 1, "A5", Value::Number(5.0)));
    let row = r#"<row r="5" spans="1:2"><c r="A5"><v>5</v></c></row>"#;
    let after = before.replace(r#"<row r="9""#, &format!(r#"{row}<row r="9""#)).replace("A1:C9", "A1:B5");
    assert_eq!(text(&saved, SECOND), after);
    // The colour of the tab goes where the sheet's other properties are.
    let saved = over(&file, |wb| wb.sheet_mut(1).unwrap().tab_color = Some(kition_sheet_model::Color::Rgb(0xFF0000)));
    let after = text(&saved, SECOND);
    let (properties, rest) = after.split_once("</sheetPr>").unwrap();
    assert!(properties.contains("<tabColor ") && properties.contains(r#"filterMode="1""#) && properties.contains("<outlinePr"), "{after}");
    assert_eq!(rest, before.split_once("</sheetPr>").unwrap().1);
}

/// `text` with a prefix for the names of the workbook's elements, as some programs write them.
fn prefixed(text: &str) -> String {
    let mut out = String::new();
    for (i, tag) in text.replace("xmlns=\"", "xmlns:x=\"").split('<').enumerate() {
        let (slash, tag) = tag.strip_prefix('/').map_or(("", tag), |tag| ("/", tag));
        let own = i > 0 && !tag.starts_with('?') && !tag.split([' ', '/', '>']).next().unwrap().contains(':');
        out += &[if i > 0 { "<" } else { "" }, slash, if own { "x:" } else { "" }, tag].concat();
    }
    out
}

/// Whatever the file calls the namespace of the workbook, its strings, formats and sheets go on.
#[test]
fn a_prefix_for_the_workbooks_elements_makes_no_other_file() {
    let own = ["xl/workbook.xml", "xl/worksheets/first.xml", SECOND, "xl/words.xml", "xl/looks.xml"];
    let plain = book_with(DOUBLES);
    let mut all = parts(&plain);
    for name in own {
        let text = String::from_utf8(all[name].clone()).unwrap().replace(r#"<own xmlns="urn:example"/>"#, "");
        all.insert(name.to_owned(), prefixed(&text).into_bytes());
    }
    let file = make_zip(&all.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect::<Vec<_>>());
    assert!(text(&file, SECOND).contains("<x:row r=\"3\"><x:c r=\"A3\">"));
    assert!(over(&file, |_| {}) == file);
    let saved = over(&file, |wb| write(wb, 1, "A3", Value::Text("Pier".into())));
    let number = r#"<c r="A3"><v>3</v></c>"#;
    assert_eq!(text(&saved, SECOND), text(&plain, SECOND).replace(number, r#"<c r="A3" t="s"><v>3</v></c>"#));
    for name in own.iter().filter(|name| ![SECOND, "xl/words.xml"].contains(name)) {
        assert_eq!(text(&saved, name), text(&file, name), "{name}");
    }
    assert!(text(&saved, "xl/words.xml").contains("<si><t>nobody says this</t></si>"));
    assert_eq!((value(&saved, 0, "A1"), value(&saved, 1, "A3")), (Value::Text("old".into()), Value::Text("Pier".into())));
}

/// Several cells take their formula from the first of them: where that one says another thing, each
/// says its own.
#[test]
fn cells_whose_formula_was_said_by_a_changed_one_say_it_themselves() {
    let file = book_with(DOUBLES);
    let saved = over(&file, |wb| write(wb, 1, "B1", Value::Number(7.0)));
    let after = text(&saved, SECOND);
    assert!(!after.contains("shared") && after.contains("<f>A2*2</f>") && after.contains("<f>A3*2</f>"), "{after}");
    assert!(after.contains(r#"own:mark="1""#) && after.contains(r#"<row r="9" thickBot="1"/>"#), "{after}");
    // One that takes it goes without the others.
    let after = text(&over(&file, |wb| write(wb, 1, "B2", Value::Number(7.0))), SECOND);
    assert_eq!(after, text(&file, SECOND).replace(r#"<f t="shared" si="0"/><v>4</v>"#, "<v>7</v>"));
}

/// What the file says of a row by its number is no longer true once rows moved; what it says of the
/// sheet is.
#[test]
fn where_rows_moved_the_cells_are_written_anew_and_the_rest_stays() {
    let slicers = r#"<ext uri="{s}"><own:slicerList/></ext>"#;
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{slicers}</extLst>")));
    let after = text(&over_where(&file, false, |wb| write(wb, 1, "A3", Value::Number(5.0))).0, SECOND);
    for piece in [r#"own:id="4""#, "<outlinePr", r#"view="pageLayout""#, "<phoneticPr", r#"horizontalDpi="600""#, r#"scaleWithDoc="0""#, slicers] {
        assert!(after.contains(piece), "{piece}: {after}");
    }
    for piece in ["own:mark", "own:descent=\"0.25\"><c", "thickBot", "own:rows", "shared"] {
        assert!(!after.contains(piece), "{piece}: {after}");
    }
    assert!(after.contains("<v>5</v>") && after.contains("<f>A3*2</f>"), "{after}");
}

/// The rules of the newer form are read with the others, and written with them once one changed.
#[test]
fn a_rule_is_not_in_a_changed_sheet_twice() {
    let newer = r#"<ext uri="{CCE6A557-97BC-4b89-ADB6-D9C93CAAB3DF}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><x14:dataValidations xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main" count="1"><x14:dataValidation type="list" allowBlank="1"><x14:formula1><xm:f>One!$A$1:$A$3</xm:f></x14:formula1><xm:sqref>C1</xm:sqref></x14:dataValidation></x14:dataValidations></ext>"#;
    let older = r#"<dataValidations count="1"><dataValidation type="whole" imeMode="off" sqref="A1"><formula1>1</formula1><formula2>9</formula2></dataValidation></dataValidations><pageMargins"#;
    let formats = concat!(
        r#"<conditionalFormatting sqref="A1:A3" own:note="1"><cfRule type="cellIs" dxfId="0" priority="7" operator="greaterThan"><formula>1</formula></cfRule>"#,
        r#"<cfRule type="cellIs" dxfId="0" priority="3" operator="lessThan"><formula>9</formula></cfRule></conditionalFormatting><dataValidations"#
    );
    let inside = DOUBLES.replace("<pageMargins", older).replace("<dataValidations", formats).replace("</extLst>", &format!("{newer}</extLst>"));
    let file = book_with(&inside);
    let before = text(&file, SECOND);
    assert_eq!(text(&over(&file, |wb| write(wb, 1, "A3", Value::Number(5.0))), SECOND), before.replace("<v>3</v>", "<v>5</v>"));

    let read = |bytes: &[u8]| {
        let sheet = read_xlsx(bytes).unwrap().0.sheet(1).unwrap().clone();
        (sheet.validations.len(), sheet.cond_formats.len())
    };
    assert_eq!(read(&file), (2, 2));
    let saved = over(&file, |wb| {
        let sheet = wb.sheet_mut(1).unwrap();
        let mut one = sheet.validations[0].clone();
        one.ranges = vec![kition_sheet_core::RangeRef::parse("A9").unwrap()];
        sheet.validations.push(one);
    });
    let after = text(&saved, SECOND);
    assert_eq!(read(&saved), (3, 2));
    assert!(!after.contains("x14:dataValidation") && after.contains("own:note") && after.contains("own:rows"), "{after}");
    let saved = over(&file, |wb| {
        wb.sheet_mut(1).unwrap().cond_formats.remove(0);
    });
    let after = text(&saved, SECOND);
    assert_eq!(read(&saved), (2, 1));
    assert!(!after.contains("own:note") && after.contains("x14:dataValidation") && after.contains("imeMode"), "{after}");
}

/// Without the panes there is nothing that was selected in one of them.
#[test]
fn panes_go_with_what_was_selected_in_them() {
    let views = concat!(
        r#"<sheetViews><sheetView showRuler="0" workbookViewId="0"><pane xSplit="1" ySplit="1" topLeftCell="B2" activePane="bottomRight" state="frozen"/>"#,
        r#"<selection pane="topRight" activeCell="B1" sqref="B1"/><selection pane="bottomLeft"/><selection pane="bottomRight" activeCell="B2" sqref="B2:C3"/>"#,
        r#"</sheetView></sheetViews><sheetFormatPr"#
    );
    let (head, rest) = DOUBLES.split_once("<sheetViews>").unwrap();
    let file = book_with(&format!("{head}{}", rest.split_once("</sheetViews>").unwrap().1.replacen("<sheetFormatPr", views, 1)));
    let before = text(&file, SECOND);
    assert_eq!(text(&over(&file, |wb| write(wb, 1, "A3", Value::Number(5.0))), SECOND), before.replace("<v>3</v>", "<v>5</v>"));
    let after = text(&over(&file, |wb| wb.sheet_mut(1).unwrap().freeze = None), SECOND);
    assert!(!after.contains("pane") && after.contains(r#"showRuler="0""#) && after.matches("<selection").count() == 1, "{after}");
}

/// A sheet whose rows say no numbers is written by this kit alone.
#[test]
fn a_sheet_that_does_not_number_its_rows_is_written_anew() {
    let file = book_with(&DOUBLES.replace(r#"<row r="2" "#, "<row "));
    assert!(over(&file, |_| {}) == file);
    let saved = over(&file, |wb| write(wb, 1, "A3", Value::Number(5.0)));
    assert!(!text(&saved, SECOND).contains("own:"));
    assert_eq!((value(&saved, 1, "A2"), value(&saved, 1, "A3")), (Value::Number(2.0), Value::Number(5.0)));
}

/// A new name leaves the others, the views and the settings of the workbook as the file has them.
#[test]
fn in_a_changed_workbook_part_the_rest_is_as_it_was() {
    const BOOK: &str = "xl/workbook.xml";
    let more = concat!(
        r#"</sheets><definedNames><definedName name="Rate" description="Of 2026">0.07</definedName><definedName name="Own" function="1" vbProcedure="1">0</definedName>"#,
        r#"</definedNames><customWorkbookViews><customWorkbookView name="Mine" guid="{6C2E0A1B-0000-4000-8000-000000000001}" windowWidth="9" windowHeight="9" activeSheetId="4"/></customWorkbookViews>"#
    );
    let mut all = parts(&book(&strings(), &styles()));
    let part = text(&book(&strings(), &styles()), BOOK)
        .replace("<sheets>", r#"<workbookPr showBorderUnselectedTables="0"/><sheets>"#)
        .replace("</sheets>", more);
    all.insert(BOOK.to_owned(), part.into_bytes());
    let file = make_zip(&all.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect::<Vec<_>>());
    let saved = over(&file, |wb| {
        let mut one = wb.names.iter().find(|name| name.name == "Rate").unwrap().clone();
        one.name = "Other".into();
        wb.names.push(one);
    });
    let after = text(&saved, BOOK);
    assert_eq!(after.matches("<definedName ").count(), 3, "{after}");
    assert!(after.contains(r#"<definedName name="Other""#), "{after}");
    for piece in [r#"description="Of 2026""#, r#"vbProcedure="1""#, "customWorkbookView ", "showBorderUnselectedTables"] {
        assert!(after.contains(piece), "{piece}: {after}");
    }
    // With other sheets a name that holds in one of them would be another's.
    let after = text(&over(&file, |wb| wb.sheet_mut(1).unwrap().name = "Three".into()), BOOK);
    assert!(after.contains(r#"name="Three""#) && !after.contains("description") && after.contains("customWorkbookView "), "{after}");
}
