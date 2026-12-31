//! A workbook written over the file it was read from ([`crate::write_over`]).

use std::io::Read;
use std::sync::Arc;

use kition_office_core::original::Source;
use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_formula::adjust::{Axis, Edit, adjust_range};
use kition_sheet_model::{Cell, CfRule, Font, Sheet, SheetIdentities, StyleId, Workbook};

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
    write_over(&now, &read, source.file().unwrap(), &names, "xlsx", &|| false, &|_| stay.then(Vec::new)).unwrap()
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

/// Where another cell changed, a formula that takes the cell of its own row is as the file has it.
#[test]
fn formulas_that_take_one_cell_of_a_range_are_the_files_beside_a_changed_cell() {
    let cells = concat!(
        r#"<sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>$A$1:$A$2*2</f><v>2</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c><c r="B2"><f>$A$1:$A$2*2</f><v>4</v></c><c r="C2"><f>IF(A:A&gt;1,A:A)</f><v>2</v></c></row></sheetData>"#,
    );
    let file = book_with(cells);
    let after = text(&over(&file, |wb| write(wb, 1, "A1", Value::Number(7.0))), SECOND);
    assert_eq!(after, text(&file, SECOND).replace(r#"<c r="A1"><v>1</v>"#, r#"<c r="A1"><v>7</v>"#));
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

/// A data bar and the half of it that says its border, a rule for cells over 1, and a set of icons
/// that only the newer form has, between the two.
const RULES: &str = concat!(
    r#"<conditionalFormatting sqref="A1:A3"><cfRule type="dataBar" priority="2"><dataBar><cfvo type="min"/><cfvo type="max"/><color rgb="FF638EC6"/></dataBar>"#,
    r#"<extLst><ext uri="{B025F937-C7B1-47D3-B67F-A62EFF666E3E}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><x14:id>{0000000A-0000-4000-8000-000000000001}</x14:id></ext></extLst></cfRule></conditionalFormatting>"#,
    r#"<conditionalFormatting sqref="B1:B3" own:note="1"><cfRule type="cellIs" dxfId="0" priority="5" operator="greaterThan" own:why="over"><formula>1</formula></cfRule></conditionalFormatting><pageMargins"#
);
const NEWER_RULES: &str = concat!(
    r#"<ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><x14:conditionalFormattings xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">"#,
    r#"<x14:conditionalFormatting><x14:cfRule type="dataBar" id="{0000000A-0000-4000-8000-000000000001}"><x14:dataBar minLength="0" maxLength="100" border="1"/></x14:cfRule><xm:sqref>A1:A3</xm:sqref></x14:conditionalFormatting>"#,
    r#"<x14:conditionalFormatting><x14:cfRule type="iconSet" priority="4" id="{0000000A-0000-4000-8000-000000000002}"><x14:iconSet iconSet="3Stars"/></x14:cfRule><xm:sqref>B1:B3</xm:sqref></x14:conditionalFormatting>"#,
    r#"</x14:conditionalFormattings></ext>"#
);

#[test]
fn the_rules_nobody_changed_are_as_the_file_has_them_beside_one_that_did() {
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{NEWER_RULES}</extLst>")).replace("<pageMargins", RULES));
    let (bar, over_one) = RULES.trim_end_matches("<pageMargins").split_at(RULES.find("<conditionalFormatting sqref=\"B1").unwrap());
    let half = "border=\"1\"";
    let edited = |stay: bool, edit: &dyn Fn(&mut Sheet)| text(&over_where(&file, stay, |wb| edit(wb.sheet_mut(1).unwrap())).0, SECOND);
    let another = |sheet: &Sheet, priority: u32| {
        let mut rule = sheet.cond_formats[1].clone();
        rule.in_file = Default::default();
        rule.ranges = vec![kition_sheet_core::RangeRef::parse("D1:D3").unwrap()];
        rule.priority = priority;
        rule
    };
    // One goes: the others are the file's own, and so is the newer form.
    let after = edited(true, &|sheet| drop(sheet.cond_formats.remove(1)));
    assert!(after.contains(bar) && after.contains(NEWER_RULES) && !after.contains("own:why"), "{after}");
    // The other half goes with the data bar.
    let after = edited(true, &|sheet| drop(sheet.cond_formats.remove(0)));
    assert!(after.contains(over_one) && !after.contains(half) && !after.contains("dataBar") && after.contains("3Stars"), "{after}");
    // One is added after all of them, and one before.
    let after = edited(true, &|sheet| sheet.cond_formats.push(another(sheet, 9)));
    assert!(after.contains(&format!("{bar}{over_one}<conditionalFormatting sqref=\"D1:D3\"><cfRule")), "{after}");
    assert!(after.contains(NEWER_RULES) && after.contains("priority=\"6\""), "{after}");
    let after = edited(true, &|sheet| sheet.cond_formats.insert(0, another(sheet, 1)));
    let at = |piece: &str| after.find(piece).unwrap_or_else(|| panic!("{piece}: {after}"));
    assert!(at("sqref=\"D1:D3\"") < at(bar) && after.contains("priority=\"1\""), "{after}");
    assert!(after.contains(over_one) && after.contains(NEWER_RULES), "2, 4 and 5 are after 1 as they are: {after}");
    // Two before: every one after them moves up, and in the order they were in.
    let after = edited(true, &|sheet| {
        for priority in [1, 1, 1, 1] {
            sheet.cond_formats.insert(0, another(sheet, priority));
        }
    });
    for piece in
        ["<cfRule type=\"dataBar\" priority=\"5\">", "type=\"iconSet\" priority=\"6\"", "priority=\"7\" operator=\"greaterThan\" own:why=\"over\""]
    {
        assert!(after.contains(piece), "{piece}: {after}");
    }
    // For other cells: the newer half says the same ones; what only the newer form has holds for
    // cells that are no longer known where rows moved.
    let moved = |sheet: &mut Sheet| sheet.cond_formats[0].ranges = vec![kition_sheet_core::RangeRef::parse("A1:A9").unwrap()];
    let after = edited(true, &moved);
    assert!(after.contains(&bar.replace("A1:A3", "A1:A9")) && after.contains("<xm:sqref>A1:A9</xm:sqref>") && after.contains("3Stars"), "{after}");
    let elsewhere = |sheet: &mut Sheet| sheet.set_cell(CellRef::parse("A8").unwrap(), Cell::value(Value::Number(8.0)));
    let after = edited(false, &|sheet| {
        moved(sheet);
        elsewhere(sheet);
    });
    assert!(after.contains("<xm:sqref>A1:A9</xm:sqref>") && after.contains(half) && !after.contains("3Stars"), "{after}");
    // None is left.
    let after = edited(false, &|sheet| {
        sheet.cond_formats.clear();
        elsewhere(sheet);
    });
    assert!(!after.contains("onditionalFormatting") && !after.contains("extLst"), "{after}");
}

/// A formula that only the file has, with functions that a file writes with a prefix and a spilled range,
/// is written with all of them where it follows its cells.
#[test]
fn a_formula_of_the_newer_form_is_followed_as_files_write_it() {
    let formula = |cell: &str| format!("SUM(_xlfn.ANCHORARRAY({cell}))&gt;_xlfn.LET(_xlpm.x,1,_xlfn.XLOOKUP(_xlpm.x,{cell}:$A$3,{cell}:$A$3))");
    let newer = NEWER_RULES.replace("</x14:conditionalFormattings>", &NEWER_FORMULA.replace("B1&gt;One!$A$1+$A$3", &formula("One!$A$1")));
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{newer}</extLst>")).replace("<pageMargins", RULES));
    let before = text(&file, SECOND);
    assert!(before.contains(&formula("One!$A$1")));
    let reads = |bytes: &[u8], now: &str, what: &str| {
        let after = text(bytes, SECOND);
        assert!(after.contains(now), "{what}: {after}");
    };
    reads(&over(&file, |wb| wb.sheet_mut(0).unwrap().name = "First".into()), &formula("First!$A$1"), "a new name");
    let rows = Edit::Insert { axis: Axis::Rows, at: 0, count: 2 };
    reads(&over_lines_of(&file, 0, &rows, |_| {}), &formula("One!$A$3").replace("$A$3:$A$3", "$A$3:$A$5"), "rows above the cell");
}

/// What only the file knows of the cells of a sheet: a view somebody keeps, and a rule of the newer form
/// with a formula.
const VIEWS: &str = concat!(
    r#"</sheetData><customSheetViews><customSheetView guid="{0000000A-0000-4000-8000-000000000009}" scale="80">"#,
    r#"<selection activeCell="B2" sqref="B2:C3"/><autoFilter ref="A1:B3"/></customSheetView></customSheetViews>"#
);
const NEWER_FORMULA: &str = concat!(
    r#"<x14:conditionalFormatting><x14:cfRule type="expression" priority="6" id="{0000000A-0000-4000-8000-000000000003}"><xm:f>B1&gt;One!$A$1+$A$3</xm:f></x14:cfRule>"#,
    r#"<xm:sqref>B1:B3</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings>"#
);

/// `bytes` after rows went into its second sheet or out of it, as the editor changes the workbook.
fn over_lines(bytes: &[u8], lines: &Edit) -> Vec<u8> {
    over_lines_of(bytes, 1, lines, |_| {})
}

/// The same for the sheet `at`, with what else `edit` changes.
fn over_lines_of(bytes: &[u8], at: usize, lines: &Edit, edit: impl Fn(&mut Workbook)) -> Vec<u8> {
    let (read, _, names) = read_xlsx_named(bytes).unwrap();
    let source = Source::read(names.format(), bytes.to_vec(), ());
    let mut now = read.clone();
    let sheet = now.sheet_mut(at).unwrap();
    let cells: Vec<(CellRef, Cell)> = sheet.cells.iter().map(|(at, cell)| (at, cell.clone())).collect();
    sheet.cells = Default::default();
    for (at, cell) in cells {
        if let Some(to) = adjust_range(RangeRef::cell(at), lines) {
            sheet.cells.set(to.start, cell);
        }
    }
    for one in &mut sheet.cond_formats {
        one.ranges = one.ranges.iter().filter_map(|range| adjust_range(*range, lines)).collect();
    }
    sheet.cond_formats.retain(|one| !one.ranges.is_empty());
    let id = sheet.sheet_id;
    edit(&mut now);
    let moves = |sheet: u32| Some(if sheet == id { vec![lines.clone()] } else { Vec::new() });
    write_over(&now, &read, source.file().unwrap(), &names, "xlsx", &|| false, &moves).unwrap().0
}

#[test]
fn what_only_the_file_knows_follows_its_cells() {
    let newer = NEWER_RULES.replace("</x14:conditionalFormattings>", NEWER_FORMULA);
    let inside = DOUBLES.replace("</extLst>", &format!("{newer}</extLst>")).replace("<pageMargins", RULES).replace("</sheetData>", VIEWS);
    let file = book_with(&inside);
    let after = text(&over_lines(&file, &Edit::Insert { axis: Axis::Rows, at: 0, count: 2 }), SECOND);
    for piece in [
        "<xm:sqref>A3:A5</xm:sqref>",
        "border=\"1\"",
        "<x14:iconSet iconSet=\"3Stars\"/></x14:cfRule><xm:sqref>B3:B5</xm:sqref>",
        "<xm:f>B3&gt;One!$A$1+$A$5</xm:f></x14:cfRule><xm:sqref>B3:B5</xm:sqref>",
        "scale=\"80\"><selection activeCell=\"B4\" sqref=\"B4:C5\"/><autoFilter ref=\"A3:B5\"/></customSheetView>",
    ] {
        assert!(after.contains(piece), "{piece}: {after}");
    }
    // The rows they were for are gone: so are they, and what is not of these rows stays.
    let after = text(&over_lines(&file, &Edit::Delete { axis: Axis::Rows, at: 0, count: 3 }), SECOND);
    assert!(!after.contains("conditionalFormatting") && !after.contains("<autoFilter"), "{after}");
    assert!(after.contains("<customSheetView ") && after.contains("scale=\"80\""), "{after}");
}

/// The formula of a rule that only the newer form has names cells of another sheet: it goes on reading
/// them where rows went into that sheet, and by its new name, also where nothing else of its own sheet
/// changed. The rest of the sheet is the file's to the byte.
#[test]
fn a_rule_of_the_newer_form_follows_the_cells_of_another_sheet() {
    let newer = NEWER_RULES.replace("</x14:conditionalFormattings>", NEWER_FORMULA);
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{newer}</extLst>")).replace("<pageMargins", RULES));
    let before = text(&file, SECOND);
    let formula = "B1&gt;One!$A$1+$A$3";
    let reads = |bytes: &[u8], now: &str, what: &str| {
        assert!(before.contains(formula));
        assert_eq!(text(bytes, SECOND), before.replace(formula, now), "{what}");
    };
    let rows = |at: u32, count: u32| Edit::Insert { axis: Axis::Rows, at, count };
    reads(&over_lines_of(&file, 0, &rows(0, 2), |_| {}), "B1&gt;One!$A$3+$A$3", "rows above the cell");
    reads(&over_lines_of(&file, 0, &rows(1, 2), |_| {}), formula, "rows below it");
    let gone = Edit::Delete { axis: Axis::Rows, at: 0, count: 1 };
    reads(&over_lines_of(&file, 0, &gone, |_| {}), "B1&gt;#REF!+$A$3", "its row deleted");
    let named = |name: &'static str| move |wb: &mut Workbook| wb.sheet_mut(0).unwrap().name = name.into();
    reads(&over(&file, named("Q1 Sales")), "B1&gt;'Q1 Sales'!$A$1+$A$3", "a new name");
    reads(&over_lines_of(&file, 0, &rows(0, 2), named("First")), "B1&gt;First!$A$3+$A$3", "rows and a new name");
    // Each sheet has the name that was the other's.
    let exchanged = over(&file, |wb| {
        wb.sheet_mut(0).unwrap().name = "Two".into();
        wb.sheet_mut(1).unwrap().name = "One".into();
    });
    reads(&exchanged, "B1&gt;Two!$A$1+$A$3", "names exchanged");
    let without = over(&file, |wb| drop(wb.sheets.remove(0)));
    assert!(text(&without, SECOND).contains("<xm:f>B1&gt;#REF!+$A$3</xm:f>"), "{}", text(&without, SECOND));
}

/// The limits of a data bar are formulas, in both halves of it: each names the cell it did, where that
/// is now, and the bar is the file's still.
#[test]
fn the_limits_of_a_bar_follow_their_cells_in_both_halves() {
    let bar =
        RULES.replace("<cfvo type=\"min\"/><cfvo type=\"max\"/>", "<cfvo type=\"formula\" val=\"$B$1\"/><cfvo type=\"formula\" val=\"One!$A$1\"/>");
    let limits = "<x14:cfvo type=\"formula\"><xm:f>$B$1</xm:f></x14:cfvo><x14:cfvo type=\"formula\"><xm:f>One!$A$1</xm:f></x14:cfvo>";
    let newer = NEWER_RULES.replace("border=\"1\"/>", &format!("border=\"1\">{limits}</x14:dataBar>"));
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{newer}</extLst>")).replace("<pageMargins", &bar));
    let limit = |rule: &mut kition_sheet_model::CondFormat, to: [&str; 2]| {
        let kition_sheet_model::CfRule::DataBar { min, max, .. } = &mut rule.rule else { panic!("{rule:?}") };
        [*min, *max] = to.map(|formula| kition_sheet_model::CfValueKind::Formula(formula.into()));
    };
    let read = read_xlsx(&file).unwrap().0;
    let mut same = read.sheets[1].cond_formats[0].clone();
    limit(&mut same, ["$B$1", "One!$A$1"]);
    assert_eq!(same, read.sheets[1].cond_formats[0]);

    // Rows go in above the cells of the one sheet, then of the other.
    let before = text(&file, SECOND);
    for (at, [own, other]) in [(1, ["$B$3", "One!$A$1"]), (0, ["$B$1", "One!$A$3"])] {
        let rows = Edit::Insert { axis: Axis::Rows, at: 0, count: 2 };
        let after = text(&over_lines_of(&file, at, &rows, |wb| limit(&mut wb.sheet_mut(1).unwrap().cond_formats[0], [own, other])), SECOND);
        let cells = if at == 1 { "A3:A5" } else { "A1:A3" };
        for piece in [
            format!("<conditionalFormatting sqref=\"{cells}\"><cfRule type=\"dataBar\" priority=\"2\">"),
            format!(
                "<dataBar><cfvo type=\"formula\" val=\"{own}\"/><cfvo type=\"formula\" val=\"{other}\"/><color rgb=\"FF638EC6\"/></dataBar><extLst>"
            ),
            limits.replace("One!$A$1", other).replace("<xm:f>$B$1", &format!("<xm:f>{own}")),
            format!("</x14:dataBar></x14:cfRule><xm:sqref>{cells}</xm:sqref>"),
        ] {
            assert!(after.contains(&piece), "{piece}: {after}");
        }
        assert!(at == 1 || after == before.replace("One!$A$1", other), "nothing else of the sheet changed: {after}");
    }
    // The value is in single quotes, and so is the name that the sheet has now.
    let single = with(&file, &[(SECOND, &|text: String| text.replace("val=\"One!$A$1\"", "val='One!$A$1'"))]);
    let saved = over(&single, |wb| {
        wb.sheet_mut(0).unwrap().name = "Q1 Sales".into();
        limit(&mut wb.sheet_mut(1).unwrap().cond_formats[0], ["$B$1", "'Q1 Sales'!$A$1"]);
    });
    assert!(text(&saved, SECOND).contains("val='&apos;Q1 Sales&apos;!$A$1'"), "{}", text(&saved, SECOND));
    limit(&mut same, ["$B$1", "'Q1 Sales'!$A$1"]);
    assert_eq!(read_xlsx(&saved).unwrap().0.sheets[1].cond_formats[0], same);
    // A limit that the user changed is another rule: its other half goes, as it said the old one.
    let after = text(&over(&file, |wb| limit(&mut wb.sheet_mut(1).unwrap().cond_formats[0], ["$B$2", "One!$A$1"])), SECOND);
    assert!(after.contains("val=\"$B$2\"") && !after.contains("border=\"1\"") && after.contains("3Stars"), "{after}");
}

/// A rule whose formula names cells is the file's still where rows went in: only the formula is another.
#[test]
fn a_rule_that_asks_other_cells_is_the_files_where_rows_went_in() {
    let file = book_with(&DOUBLES.replace("<pageMargins", &RULES.replace("<formula>1</formula>", "<formula>$A$2+0</formula>")));
    let asks = |formula: &'static str| {
        move |wb: &mut Workbook| {
            let kition_sheet_model::CfRule::CellIs { a, .. } = &mut wb.sheet_mut(1).unwrap().cond_formats[1].rule else {
                panic!("a rule for cells over 1")
            };
            assert_eq!(a, "$A$2+0");
            *a = formula.into();
        }
    };
    let rows = Edit::Insert { axis: Axis::Rows, at: 1, count: 2 };
    let after = text(&over_lines_of(&file, 1, &rows, asks("$A$4+0")), SECOND);
    assert!(after.contains("own:why=\"over\"><formula>$A$4+0</formula>"), "{after}");
    let after = text(&over_lines_of(&file, 1, &rows, asks("$A$9+0")), SECOND);
    assert!(after.contains("<formula>$A$9+0</formula>") && !after.contains("own:why"), "another formula is another rule: {after}");
}

/// A new rule is put before all the others, also before the one that only the newer form has.
#[test]
fn a_new_rule_put_first_is_before_the_rules_of_the_newer_form() {
    let newer = NEWER_RULES.replace("priority=\"4\"", "priority=\"1\"");
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{newer}</extLst>")).replace("<pageMargins", RULES));
    let saved = over(&file, |wb| {
        let sheet = wb.sheet_mut(1).unwrap();
        let mut new = sheet.cond_formats[1].clone();
        for one in &mut sheet.cond_formats {
            one.priority += 1;
        }
        new.ranges = vec![RangeRef::parse("D1:D3").unwrap()];
        (new.priority, new.in_file) = (1, Default::default());
        sheet.cond_formats.insert(0, new);
    });
    let after = text(&saved, SECOND);
    let number = |from: &str| {
        let rest = &after[after.find(from).unwrap_or_else(|| panic!("{from}: {after}"))..];
        let rest = &rest[rest.find("priority=\"").unwrap() + 10..];
        rest[..rest.find('"').unwrap()].parse::<u32>().unwrap()
    };
    let numbers = ["sqref=\"D1:D3\"", "<x14:cfRule type=\"iconSet\"", "<cfRule type=\"dataBar\"", "sqref=\"B1:B3\" own:note"].map(number);
    assert!(numbers.is_sorted_by(|a, b| a < b), "{numbers:?}: {after}");
}

/// Two rules that say the same to this kit, each with more of its own in the file: with the first gone
/// the second is still itself, and put before the other it is before it in the file.
#[test]
fn a_rule_that_looks_like_another_keeps_what_it_is_in_the_file() {
    let rule = |priority: u32, look: u32, why: &str| {
        format!(r#"<cfRule type="cellIs" dxfId="{look}" priority="{priority}" operator="greaterThan" own:why="{why}"><formula>1</formula></cfRule>"#)
    };
    let formats =
        |first: String, second: String| format!(r#"<conditionalFormatting sqref="B1:B3" own:note="1">{first}{second}</conditionalFormatting>"#);
    let both = formats(rule(1, 0, "one"), rule(2, 1, "two"));
    let looks =
        r#"<dxfs count="2"><dxf><font><b/></font></dxf><dxf><font><b/></font><extLst><ext uri="{urn:example}"/></extLst></dxf></dxfs><own xmlns"#;
    let file = with(
        &book_with(&DOUBLES.replace("<pageMargins", &format!("{both}<pageMargins"))),
        &[("xl/looks.xml", &|text: String| text.replace("<own xmlns", looks))],
    );
    // Nothing else of the sheet is another, so the rest of it is the file's to the byte.
    let exchanged = |wb: &mut Workbook| {
        let rules = &mut wb.sheet_mut(1).unwrap().cond_formats;
        rules.swap(0, 1);
        (rules[0].priority, rules[1].priority) = (1, 2);
    };
    let after = text(&over(&file, exchanged), SECOND);
    assert_eq!(after, text(&file, SECOND).replace(&both, &formats(rule(2, 1, "two"), rule(3, 0, "one"))));
    // With another cell changed too.
    let after = text(&over(&file, |wb| (exchanged(wb), write(wb, 1, "A3", Value::Number(5.0))).1), SECOND);
    assert!(after.contains(&formats(rule(2, 1, "two"), rule(3, 0, "one"))) && after.contains("<v>5</v>"), "{after}");
    let saved = over(&file, |wb| {
        let rules = &mut wb.sheet_mut(1).unwrap().cond_formats;
        assert_eq!(rules[0].rule, rules[1].rule, "this kit cannot tell them apart");
        rules.remove(0);
        rules[0].priority = 1;
    });
    let after = text(&saved, SECOND);
    assert!(after.contains(r#"dxfId="1""#) && after.contains(r#"own:why="two""#) && !after.contains(r#"own:why="one""#), "{after}");
}

/// A rule names its look by its number in the styles part: each rule names its own, whether it is as
/// the file has it or written anew, and a look that is new comes after those that are there.
#[test]
fn a_rule_names_its_own_look_beside_one_that_changed() {
    let rule = |cells: &str, look: u32, priority: u32| {
        format!(
            r#"<conditionalFormatting sqref="{cells}"><cfRule type="cellIs" dxfId="{look}" priority="{priority}" operator="greaterThan"><formula>1</formula></cfRule></conditionalFormatting>"#
        )
    };
    // The numbers are not in the order of the rules, and none names the fourth look.
    let rules = [rule("A1:A3", 2, 1), rule("B1:B3", 0, 2), rule("C1:C3", 1, 3)].concat();
    let looks = concat!(
        r#"<dxfs count="4"><dxf><font><b/></font></dxf><dxf><font><i/></font></dxf><dxf><font><strike/></font></dxf>"#,
        r#"<dxf><font><color rgb="FF00FF00"/></font></dxf></dxfs><own xmlns"#
    );
    let file = with(
        &book_with(&DOUBLES.replace("<pageMargins", &format!("{rules}<pageMargins"))),
        &[("xl/looks.xml", &|text: String| text.replace("<own xmlns", looks))],
    );
    // What the look says that the rule for `cells` names, by its place in the list.
    let look = |bytes: &[u8], cells: &str| -> Option<String> {
        let (sheet, looks) = (text(bytes, SECOND), text(bytes, "xl/looks.xml"));
        let (_, rule) = sheet.split_once(&format!("<conditionalFormatting sqref=\"{cells}\""))?;
        let number = rule.split_once("dxfId=\"")?.1.split_once('"')?.0.parse::<usize>().ok()?;
        let (_, list) = looks.split_once("<dxfs")?;
        Some(list.split_once("</dxfs>")?.0.split("<dxf>").nth(number + 1)?.split("</dxf>").next()?.to_owned())
    };
    let seen = |bytes: &[u8]| ["A1:A3", "B1:B3", "C1:C3", "D1:D3"].map(|cells| look(bytes, cells));
    let font = |name: &str| Some(format!("<font><{name}/></font>"));
    assert_eq!(seen(&file), [font("strike"), font("b"), font("i"), None]);
    let styled = |sheet: &mut Sheet, at: usize, change: &dyn Fn(&mut Font)| {
        let CfRule::CellIs { style, .. } = &mut sheet.cond_formats[at].rule else { panic!("{:?}", sheet.cond_formats[at].rule) };
        change(&mut style.font);
    };
    // The first goes.
    let saved = over(&file, |wb| drop(wb.sheet_mut(1).unwrap().cond_formats.remove(0)));
    assert_eq!(seen(&saved), [None, font("b"), font("i"), None]);
    // The second looks as the third does.
    let saved = over(&file, |wb| {
        styled(wb.sheet_mut(1).unwrap(), 1, &|font| (font.bold, font.italic) = (false, true));
    });
    assert_eq!(seen(&saved), [font("strike"), font("i"), font("i"), None]);
    // One that is added has a look of its own.
    let saved = over(&file, |wb| {
        let sheet = wb.sheet_mut(1).unwrap();
        let mut new = sheet.cond_formats[0].clone();
        new.ranges = vec![RangeRef::parse("D1:D3").unwrap()];
        (new.priority, new.in_file) = (4, Default::default());
        sheet.cond_formats.push(new);
        styled(sheet, 3, &|font| (font.strike, font.bold, font.italic) = (false, true, true));
    });
    let [first, second, third, new] = seen(&saved);
    assert_eq!([first, second, third], [font("strike"), font("b"), font("i")]);
    let new = new.unwrap();
    assert!(new.contains("<b/>") && new.contains("<i/>") && !new.contains("strike"), "{new}");
    // The first and the last change places.
    let saved = over(&file, |wb| {
        let rules = &mut wb.sheet_mut(1).unwrap().cond_formats;
        rules.swap(0, 2);
        (rules[0].priority, rules[2].priority) = (1, 3);
    });
    assert_eq!(seen(&saved), [font("strike"), font("b"), font("i"), None]);
    assert!(text(&saved, SECOND).find("sqref=\"C1:C3\"") < text(&saved, SECOND).find("sqref=\"A1:A3\""));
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

/// `bytes` with some of its parts written otherwise.
pub(super) fn with(bytes: &[u8], changes: &[(&str, &dyn Fn(String) -> String)]) -> Vec<u8> {
    let mut all = parts(bytes);
    for (name, change) in changes {
        let text = change(text(bytes, name));
        all.insert((*name).to_owned(), text.into_bytes());
    }
    make_zip(&all.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect::<Vec<_>>())
}

const FIRST: &str = "xl/worksheets/first.xml";
const BOOK: &str = "xl/workbook.xml";

/// A file with all its words in its cells leads to no table of them, until a cell names one.
#[test]
fn a_file_without_a_table_of_strings_gets_one_with_the_first_cell_that_needs_it() {
    let words = |text: String| {
        let one = |s: &str| format!(r#" t="inlineStr"{s}><is><t>Rent</t></is></c>"#);
        text.replace(r#" t="s"><v>1</v></c>"#, &one("")).replace(r#" t="s" s="2"><v>2</v></c>"#, &one(r#" s="2""#))
    };
    let leads = |text: String| text.replace(&format!(r#"<Relationship Id="c" Type="{RELS}/sharedStrings" Target="words.xml"/>"#), "");
    let types = |text: String| {
        let kind = "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml";
        text.replace(&format!(r#"<Override PartName="/xl/words.xml" ContentType="{kind}"/>"#), "")
    };
    let changes: [(&str, &dyn Fn(String) -> String); 4] =
        [(FIRST, &words), (SECOND, &words), ("xl/_rels/workbook.xml.rels", &leads), ("[Content_Types].xml", &types)];
    let file = with(&book(&strings(), &styles()), &changes);
    let mut all = parts(&file);
    all.remove("xl/words.xml").unwrap();
    let file = make_zip(&all.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect::<Vec<_>>());
    assert_eq!((value(&file, 0, "A1"), value(&file, 1, "A1")), (Value::Text("Rent".into()), Value::Text("Rent".into())));
    let table = |bytes: &[u8]| parts(bytes).keys().any(|name| name.to_lowercase().contains("strings"));

    // A number needs none.
    let saved = over(&file, |wb| write(wb, 0, "B1", Value::Number(6.0)));
    assert!(!table(&saved) && text(&saved, FIRST).contains("inlineStr"));
    // The sheet written anew names one, though the workbook has no other words than before.
    let saved = over_where(&file, false, |wb| write(wb, 0, "B1", Value::Number(6.0))).0;
    assert!(table(&saved) && text(&saved, FIRST).contains(r#"t="s""#));
    for (sheet, cell) in [(0, "A1"), (1, "A1")] {
        assert_eq!(value(&saved, sheet, cell), Value::Text("Rent".into()));
    }
    let again = over(&saved, |wb| write(wb, 1, "A1", Value::Text("Food".into())));
    assert_eq!((value(&again, 0, "A1"), value(&again, 1, "A1")), (Value::Text("Rent".into()), Value::Text("Food".into())));
}

/// Items end where what the part is extended by begins.
#[test]
fn a_new_text_stands_before_what_the_strings_are_extended_by() {
    let own = r#"<extLst><ext uri="{own}"/></extLst></sst>"#;
    let saved = over(&book(&strings().replace("</sst>", own), &styles()), |wb| write(wb, 0, "A1", Value::Text("new".into())));
    let words = text(&saved, "xl/words.xml");
    assert!(words.ends_with(&format!("<si><t>new</t></si>{own}")), "{words}");
}

/// Elements with a prefix beside some without one are the same elements to a reader: they do not
/// stand in the sheet twice.
#[test]
fn what_the_file_has_under_a_prefix_is_not_in_a_changed_sheet_twice() {
    let (at_root, inside) = (format!(r#" xmlns:x="{MAIN}""#), format!(r#"<x:sheetData xmlns:x="{MAIN}">"#));
    for (root, start) in [(at_root.as_str(), "<x:sheetData>"), ("", inside.as_str())] {
        let named = |text: String| {
            let text = text.replace("<worksheet ", &format!("<worksheet{root} "));
            text.replace("<sheetData>", start).replace("</sheetData>", "</x:sheetData>")
        };
        let file = with(&book(&strings(), &styles()), &[(FIRST, &named)]);
        assert_eq!(value(&file, 0, "B1"), Value::Number(5.0));
        let saved = over(&file, |wb| write(wb, 0, "B1", Value::Number(6.0)));
        let after = text(&saved, FIRST);
        assert_eq!((value(&saved, 0, "B1"), after.matches("sheetData>").count()), (Value::Number(6.0), 2), "{after}");
    }
}

/// Numbers with zeros before them are the numbers they are.
#[test]
fn a_number_with_zeros_before_it_is_the_same_number() {
    let file = book_with(&DOUBLES.replacen(r#"si="0"/>"#, r#"si="00"/>"#, 1).replace(r#"workbookViewId="0""#, r#"workbookViewId="00""#));
    let after = text(&over(&file, |wb| write(wb, 1, "B1", Value::Number(7.0))), SECOND);
    assert!(!after.contains("shared") && after.contains("<f>A2*2</f>") && after.contains("<f>A3*2</f>"), "{after}");
    let after = text(&over(&file, |wb| wb.sheet_mut(1).unwrap().freeze = Some((1, 0))), SECOND);
    assert!(after.matches("<sheetView ").count() == 1 && after.contains("<pane ") && after.contains("pageLayout"), "{after}");
}

/// What this kit says once may stand in several pieces in the file, or be said there by another
/// attribute: none of them says the old beside the new.
#[test]
fn a_changed_width_is_the_only_one_a_column_has() {
    let two = concat!(
        r#"<cols><col min="1" max="1" width="12.5" bestFit="1" customWidth="1"/></cols>"#,
        r#"<cols><col min="2" max="2" width="15" customWidth="1"/></cols>"#
    );
    let one = r#"<cols><col min="1" max="1" width="12.5" bestFit="1" customWidth="1"/></cols>"#;
    let file = book_with(&DOUBLES.replace(one, two));
    assert!(text(&over(&file, |wb| write(wb, 1, "A3", Value::Number(5.0))), SECOND).contains(two), "no width changed");
    let saved = over(&file, |wb| wb.sheet_mut(1).unwrap().cols.get_mut(&1).unwrap().size = Some(40.0));
    let after = text(&saved, SECOND);
    let width = |bytes: &[u8]| read_xlsx(bytes).unwrap().0.sheet(1).unwrap().cols[&1].size.map(f32::round);
    assert_eq!((after.matches("<cols>").count(), width(&saved)), (1, Some(40.0)), "{after}");
    assert!(after.contains("<phoneticPr") && after.contains(r#"own:mark="1""#), "{after}");

    // The width of all other columns, by the number of letters in them.
    let file = book_with(&DOUBLES.replace(r#"defaultRowHeight="15""#, r#"defaultRowHeight="18" customHeight="1""#));
    let default = |bytes: &[u8]| read_xlsx(bytes).unwrap().0.sheet(1).unwrap().default_col_width;
    assert_ne!(default(&file), crate::FILE_DEFAULT_COL_PX);
    let saved = over(&file, |wb| wb.sheet_mut(1).unwrap().default_col_width = crate::FILE_DEFAULT_COL_PX);
    let after = text(&saved, SECOND);
    assert_eq!(default(&saved), crate::FILE_DEFAULT_COL_PX);
    assert!(!after.contains("baseColWidth") && after.contains(r#"own:descent="0.25"/>"#), "{after}");
}

/// `regressions/issue-default-row-height-kept`: the default row height that a file measured stays in a
/// sheet that changed. One that the person sets is the sheet's own.
#[test]
fn a_default_row_height_that_the_file_measured_stays_until_another_is_set() {
    let file = book_with(&DOUBLES.replace(r#"defaultRowHeight="15""#, r#"defaultRowHeight="14""#));
    let saved = over(&file, |wb| write(wb, 1, "A3", Value::Number(5.0)));
    let after = text(&saved, SECOND);
    assert!(after.contains(r#"<sheetFormatPr baseColWidth="9" defaultRowHeight="14" own:descent="0.25"/>"#), "{after}");
    let saved = over(&file, |wb| wb.sheet_mut(1).unwrap().default_row_height = 40.0);
    let after = text(&saved, SECOND);
    let format = after.split_once("<sheetFormatPr").unwrap().1.split_once("/>").unwrap().0;
    assert!([r#"defaultRowHeight="30""#, r#"customHeight="1""#, r#"baseColWidth="9""#].iter().all(|said| format.contains(said)), "{after}");
    assert_eq!(read_xlsx(&saved).unwrap().0.sheet(1).unwrap().default_row_height, 40.0);
}

/// Extensions of one kind are one in this kit: that one goes into the sheet once.
#[test]
fn an_extension_written_anew_is_there_once() {
    let sheet = |inside: &str| format!(r#"<worksheet xmlns="{MAIN}"><sheetData/>{inside}</worksheet>"#);
    let ext = |n: u32| format!(r#"<ext uri="{{u}}"><own n="{n}"/></ext>"#);
    let file = sheet(&format!("<extLst>{}{}{}</extLst>", ext(1), ext(2), ext(3)));
    let (was, is) = (sheet(&format!("<extLst>{}</extLst>", ext(7))), sheet(&format!("<cols/><extLst>{}</extLst>", ext(7))));
    let moves = crate::grammar::Moves { sheet: "One", edits: None, book: &[] };
    assert_eq!(crate::grammar::sheet([&file, &was, &is], moves).unwrap(), was);
}

const NAMES: &str = concat!(
    r#"</sheets><definedNames><definedName name="Rate" description="Of 2026">1</definedName><definedName name="Tax">2</definedName>"#,
    r#"<definedName name="Fee" localSheetId="00">3</definedName>"#,
    r#"<definedName name="_xlnm.Print_Area" localSheetId="0">One!$A$1:$A$2,One!$C$1:$C$2</definedName></definedNames>"#
);

/// A name is the one the file has, whatever its place among the others and however its sheet is
/// numbered.
#[test]
fn the_names_of_a_workbook_are_told_apart_as_a_reader_does() {
    let file = with(&book(&strings(), &styles()), &[(BOOK, &|text| text.replace("</sheets>", NAMES))]);
    let named = |bytes: &[u8]| {
        let (wb, _) = read_xlsx(bytes).unwrap();
        wb.names.iter().map(|name| format!("{}={}", name.name, name.formula)).collect::<Vec<_>>()
    };
    assert_eq!(named(&file), ["Rate=1", "Tax=2", "Fee=3"]);
    // One that holds in one sheet is taken out.
    let saved = over(&file, |wb| wb.names.retain(|name| name.name != "Fee"));
    assert_eq!(named(&saved), ["Rate=1", "Tax=2"], "{}", text(&saved, BOOK));
    assert!(text(&saved, BOOK).contains("description"));

    // One that is said anew stands last in the workbook and where it was in the file: each keeps its id.
    let ids = |bytes: &[u8]| {
        let (wb, _) = read_xlsx(bytes).unwrap();
        let mut all: Vec<_> = wb.names.iter().map(|name| name.name.clone()).zip(wb.identities.names).collect();
        all.sort();
        all
    };
    let saved = over(&file, |wb| {
        for (k, sheet) in wb.sheets.iter_mut().enumerate() {
            Arc::make_mut(sheet).identities = SheetIdentities { object: format!("sheet-{k}"), ..Default::default() };
        }
        let mut rate = wb.names.remove(0);
        rate.formula = "4".into();
        wb.names.push(rate);
        wb.identities.names = ["id-Tax", "id-Fee", "id-Rate"].map(str::to_owned).to_vec();
    });
    assert_eq!(ids(&saved), ["Fee", "Rate", "Tax"].map(|name| (name.to_owned(), format!("id-{name}"))), "{}", text(&saved, BOOK));
    assert!(text(&saved, BOOK).contains(r#"description="Of 2026""#));

    // Another sheet that is hidden is no other sheet: what names the first one stays, all of it.
    let after = text(&over(&file, |wb| wb.sheet_mut(1).unwrap().visibility = kition_sheet_model::Visibility::Hidden), BOOK);
    assert!(after.contains(r#"state="hidden""#) && after.contains("One!$A$1:$A$2,One!$C$1:$C$2") && after.contains("description"), "{after}");
}

/// A print area that a formula gives is that formula, not the blocks that its pieces look like. It is
/// saved with the names its sheets have now, once, and gives way to an area of blocks.
#[test]
fn a_print_area_given_by_a_formula_stays_one() {
    let area = |sheet: &str| format!("OFFSET({sheet}!$A$1,0,0,COUNTA({sheet}!$A:$A),2)");
    let defined = |formula: &str| format!(r#"<definedName name="_xlnm.Print_Area" localSheetId="0">{formula}</definedName>"#);
    let names = format!(r#"</sheets><definedNames><definedName name="Rate">1</definedName>{}</definedNames>"#, defined(&area("One")));
    let file = with(&book(&strings(), &styles()), &[(BOOK, &|text| text.replace("</sheets>", &names))]);
    let (read, _) = read_xlsx(&file).unwrap();
    assert!(read.sheet(0).unwrap().print.print_areas().is_empty());
    let given = read.names.iter().find(|name| name.is_print_area(0)).unwrap();
    assert_eq!((given.formula.as_str(), given.hidden, read.names.len()), (area("One").as_str(), true, 2));
    let saved = |bytes: &[u8], says: &str, what: &str| {
        let book = text(bytes, BOOK);
        assert!(book.contains(says) && book.matches("Print_Area").count() == 1, "{what}: {book}");
    };
    assert_eq!(over(&file, |_| {}), file);
    saved(&write_xlsx(&read).unwrap(), &defined(&area("One")), "written anew");
    let renamed = over(&file, |wb| {
        wb.sheet_mut(0).unwrap().name = "First".into();
        for name in &mut wb.names {
            name.formula = name.formula.replace("One!", "First!");
        }
    });
    saved(&renamed, &defined(&area("First")), "its sheet has another name");
    let set = over(&file, |wb| {
        wb.names.retain(|name| !name.is_print_area(0));
        wb.sheet_mut(0).unwrap().print.set_print_areas([RangeRef::parse("A1:B4").unwrap()]);
    });
    saved(&set, &defined("One!$A$1:$B$4"), "another area is set");
    // One of several blocks, and one whose cells are gone, are given by no formula.
    for (text, blocks) in [("One!$A$1:$A$2,One!$C$1", 2), ("One!#REF!", 0)] {
        let other = with(&file, &[(BOOK, &|book| book.replace(&area("One"), text))]);
        let (read, _) = read_xlsx(&other).unwrap();
        assert_eq!((read.sheet(0).unwrap().print.print_areas().len(), read.names.len()), (blocks, 1), "{text}");
    }
}

/// A print area of blocks and of a formula is one formula, in parentheses, that a sheet with another name
/// leaves whole; so are repeated lines that a formula gives. The file has them without the parentheses.
#[test]
fn a_formula_beside_the_blocks_of_a_print_area_keeps_them() {
    let area = |sheet: &str| format!("{sheet}!$A$1:$B$2,OFFSET({sheet}!$D$1,0,0,2,1)");
    let lines = |sheet: &str| format!("{sheet}!$A:$A,OFFSET({sheet}!$1:$1,0,0,2)");
    let defined = |name: &str, formula: &str| format!(r#"<definedName name="_xlnm.{name}" localSheetId="0">{formula}</definedName>"#);
    let both = |sheet: &str| [defined("Print_Area", &area(sheet)), defined("Print_Titles", &lines(sheet))];
    let names = format!("</sheets><definedNames>{}</definedNames>", both("One").concat());
    let file = with(&book(&strings(), &styles()), &[(BOOK, &|text| text.replace("</sheets>", &names))]);
    let (read, _) = read_xlsx(&file).unwrap();
    let print = &read.sheet(0).unwrap().print;
    assert!(print.print_areas().is_empty() && print.title_rows.or(print.title_cols).is_none());
    let given: Vec<_> = read.names.iter().map(|name| (name.formula.clone(), name.hidden)).collect();
    assert_eq!(given, [(format!("({})", area("One")), true), (format!("({})", lines("One")), true)]);
    let saved = |bytes: &[u8], sheet: &str, what: &str| {
        let book = text(bytes, BOOK);
        for says in both(sheet) {
            assert!(book.contains(&says), "{what}: {book}");
        }
        assert_eq!(book.matches("_xlnm.Print_").count(), 2, "{what}: {book}");
    };
    assert_eq!(over(&file, |_| {}), file);
    saved(&write_xlsx(&read).unwrap(), "One", "written anew");
    let renamed = over(&file, |wb| {
        wb.sheet_mut(0).unwrap().name = "First".into();
        for name in &mut wb.names {
            name.formula = name.formula.replace("One!", "First!");
        }
    });
    saved(&renamed, "First", "its sheet has another name");
    let set = over(&file, |wb| {
        wb.names.clear();
        wb.sheet_mut(0).unwrap().print.title_rows = Some((0, 0));
    });
    let book = text(&set, BOOK);
    assert!(book.contains(&defined("Print_Titles", "One!$1:$1")) && !book.contains("Print_Area"), "{book}");
}

/// A condition of a filter that this kit does not read stays on its column, wherever columns go in or
/// out, until the column has another one or goes itself; in a table too.
#[test]
fn a_condition_that_is_not_read_stays_on_its_column() {
    const UNREAD: &str = r#"hiddenButton="1"><dynamicFilter type="nextDecade" own:why="plan"/></filterColumn>"#;
    let filter = |range: &str, said: usize, unread: Option<usize>| {
        let mut all = vec![(said, format!(r#"<filterColumn colId="{said}"><filters><filter val="a"/></filters></filterColumn>"#))];
        all.extend(unread.map(|at| (at, format!(r#"<filterColumn colId="{at}" {UNREAD}"#))));
        all.sort();
        format!(r#"<autoFilter ref="{range}">{}</autoFilter>"#, all.into_iter().map(|(_, said)| said).collect::<String>())
    };
    let data = "<sheetData><row r=\"1\"><c r=\"B1\"><v>1</v></c><c r=\"D1\"><v>2</v></c></row></sheetData>";
    let file = book_with(&format!("{data}{}", filter("B1:D9", 1, Some(2))));
    // The sheet with a filter over `range`, whose condition that is read is on the column `said` of it.
    let now = |lines: Edit, range: &str, said: u32| {
        let range = RangeRef::parse(range).unwrap();
        let bytes = over_lines_of(&file, 1, &lines, |wb| {
            let filter = wb.sheet_mut(1).unwrap().autofilter.as_mut().unwrap();
            filter.range = range;
            filter.criteria[0].0 = said;
        });
        text(&bytes, SECOND)
    };
    let columns = |at: u32| Edit::Insert { axis: Axis::Cols, at, count: 1 };
    let gone = |at: u32| Edit::Delete { axis: Axis::Cols, at, count: 1 };
    for (lines, range, said, unread) in [
        (columns(0), "C1:E9", 1, Some(2)),
        (columns(2), "B1:E9", 2, Some(3)),
        (columns(3), "B1:E9", 1, Some(3)),
        (gone(1), "B1:C9", 0, Some(1)),
        (gone(3), "B1:C9", 1, None),
        (Edit::Insert { axis: Axis::Rows, at: 0, count: 1 }, "B2:D10", 1, Some(2)),
    ] {
        let after = now(lines.clone(), range, said);
        assert!(after.contains(&filter(range, said as usize, unread)), "{lines:?}: {after}");
    }
    // Another condition is set on its column.
    let set = over_lines_of(&file, 1, &columns(0), |wb| {
        let filter = wb.sheet_mut(1).unwrap().autofilter.as_mut().unwrap();
        filter.range = RangeRef::parse("C1:E9").unwrap();
        filter.criteria.push((2, kition_sheet_model::FilterCriterion::AboveAverage(true)));
    });
    let after = text(&set, SECOND);
    assert!(
        after.contains(r#"<filterColumn colId="2"><dynamicFilter type="aboveAverage"/></filterColumn>"#) && !after.contains("nextDecade"),
        "{after}"
    );

    let table = |range: &str, columns: &[&str], filter: &str| {
        let all: String = columns.iter().enumerate().map(|(at, name)| format!(r#"<tableColumn id="{}" name="{name}"/>"#, at + 1)).collect();
        let count = columns.len();
        format!(
            r#"<table xmlns="{MAIN}" xmlns:own="urn:example" id="1" name="T" displayName="T" ref="{range}">{filter}<tableColumns count="{count}">{all}</tableColumns></table>"#
        )
    };
    let theirs = table("B1:D9", &["Item", "Kind", "Paid"], &filter("B1:D9", 1, Some(2)));
    let kit = |range: &str, columns: &[&str], said: usize| table(range, columns, &filter(range, said, None));
    let (was, is) = (kit("B1:D9", &["Item", "Kind", "Paid"], 1), kit("B1:E9", &["Item", "New", "Kind", "Paid"], 2));
    let back = crate::grammar::conditions(&is, [&theirs, &was, &is], None).unwrap();
    assert!(back.contains(&filter("B1:E9", 2, Some(3))), "{back}");
}

/// A filter that is turned off and set on other cells is another one: no condition of the first is in
/// it, whether this kit read it or not.
#[test]
fn a_new_filter_has_no_condition_of_the_one_before() {
    const CONDITIONS: &str = concat!(
        r#"<filterColumn colId="1"><filters><filter val="a"/></filters></filterColumn>"#,
        r#"<filterColumn colId="3"><iconFilter iconSet="own:Set" iconId="1"/></filterColumn>"#
    );
    let data = "<sheetData><row r=\"1\"><c r=\"B1\"><v>1</v></c><c r=\"D1\"><v>2</v></c></row></sheetData>";
    let file = book_with(&format!(r#"{data}<autoFilter ref="A1:D9">{CONDITIONS}</autoFilter>"#));
    let row = Edit::Insert { axis: Axis::Rows, at: 0, count: 1 };
    for (lines, range, stays) in
        [(None, "A1:B9", false), (None, "A12:D20", false), (None, "C1:F9", false), (Some(&row), "A1:D9", false), (Some(&row), "A2:D10", true)]
    {
        let set = |wb: &mut Workbook| {
            let filter = wb.sheet_mut(1).unwrap().autofilter.as_mut().unwrap();
            filter.range = RangeRef::parse(range).unwrap();
            if !stays {
                filter.criteria.clear();
            }
        };
        let after = text(&lines.map_or_else(|| over(&file, set), |lines| over_lines_of(&file, 1, lines, set)), SECOND);
        assert!(after.contains(&format!(r#"<autoFilter ref="{range}""#)), "{range}: {after}");
        assert_eq!((after.contains("own:Set"), after.matches("<filterColumn").count()), (stays, if stays { 2 } else { 0 }), "{range}: {after}");
    }
}

/// An object of a drawing on a cell of its own.
fn anchored(object: &str) -> String {
    let at = |col: u32| format!("<xdr:col>{col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff>");
    format!("<xdr:twoCellAnchor><xdr:from>{}</xdr:from><xdr:to>{}</xdr:to>{object}<xdr:clientData/></xdr:twoCellAnchor>", at(1), at(3))
}

fn drawing(objects: &[String]) -> String {
    format!(r#"<xdr:wsDr xmlns:xdr="X" xmlns:a="A">{}</xdr:wsDr>"#, objects.concat())
}

fn shape(id: u32) -> String {
    format!(r#"<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="{id}" name="Shape"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr/></xdr:sp>"#)
}

/// A number stands for one object of a drawing, one this kit did not read included, and nothing
/// holds on to an object that is gone.
#[test]
fn the_numbers_in_a_drawing_stand_for_what_is_there() {
    let group = |inside: &[u32]| {
        let inside: String = inside.iter().map(|id| shape(*id)).collect();
        anchored(&format!(r#"<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="1" name="Group"/></xdr:nvGrpSpPr>{inside}</xdr:grpSp>"#))
    };
    let new = |id: u32| anchored(&shape(id));
    let merged = |theirs: &[String], was: &[String], is: &[String]| crate::grammar::drawing([&drawing(theirs), &drawing(was), &drawing(is)], || true);
    // The fourth in the group is not known to this kit, which gives its number to the new one.
    let (theirs, was) = (group(&[2, 3, 4]), group(&[2, 3]));
    let (theirs, was) = ([theirs], [was]);
    assert_eq!(merged(&theirs, &was, &[was[0].clone(), new(4)]), None);
    assert_eq!(merged(&theirs, &was, &[was[0].clone(), new(5)]), Some(drawing(&theirs)));

    let line = |ends: &str| {
        let start = r#"<xdr:cxnSp><xdr:nvCxnSpPr><xdr:cNvPr id="9" name="Line"/>"#;
        anchored(&format!("{start}<xdr:cNvCxnSpPr>{ends}</xdr:cNvCxnSpPr></xdr:nvCxnSpPr><xdr:spPr/></xdr:cxnSp>"))
    };
    let (start, end) = (r#"<a:stCxn id="1" idx="0"/>"#, r#"<a:endCxn id="6" idx="2"/>"#);
    let (theirs, was) = ([new(1), new(6), line(&[start, end].concat())], [new(1), new(6), line(end)]);
    let is = [new(6), line(end)];
    assert_eq!(merged(&theirs, &was, &is), Some(drawing(&[new(1), new(6), line(end)])), "the first one goes with the merge");
    let moved = [new(1), new(6), line(end), new(7)];
    assert_eq!(merged(&theirs, &was, &moved), Some(drawing(&theirs)));
}

const NOTES_RELS: &str = concat!(
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/></Relationships>"#
);

/// A note on `cell` in the file, with what this kit does not read of it, and its box.
fn note_of_file(cell: &str, author: u32, words: &str) -> String {
    format!(
        r#"<comment ref="{cell}" authorId="{author}" shapeId="0" own:mark="{cell}"><text><r><rPr><b/><sz val="9"/></rPr><t>{words}</t></r></text><commentPr locked="0"/></comment>"#
    )
}

fn box_of_file(id: u32, row: u32, col: u32) -> String {
    format!(
        concat!(
            r##"<v:shape id="_x0000_s{}" type="#_x0000_t202" style='position:absolute;width:108pt;height:60pt;z-index:1;visibility:hidden' fillcolor="infoBackground [80]" o:own="{}"><v:shadow on="f"/><v:textbox><div>one<br>two</div></v:textbox>"##,
            r#"<x:ClientData ObjectType="Note"><x:Anchor>{}, 15, {}, 2, {}, 31, {}, 9</x:Anchor><x:Row>{}</x:Row><x:Column>{}</x:Column></x:ClientData></v:shape>"#
        ),
        id,
        row,
        col + 1,
        row,
        col + 3,
        row + 4,
        row,
        col
    )
}

fn with_notes() -> Vec<u8> {
    let list = [note_of_file("A2", 0, "First"), note_of_file("B5", 1, "Second")].concat();
    let comments = format!(
        r#"<comments xmlns="{MAIN}" xmlns:own="urn:example"><authors><author>Ann</author><author>Bo &amp; Cy</author></authors><commentList>{list}</commentList></comments>"#
    );
    let shapes = [box_of_file(1025, 1, 0), box_of_file(1026, 4, 1)].concat();
    let vml = format!(
        r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout><v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/></v:shapetype>{shapes}</xml>"#
    );
    let mut all = parts(&book_with(r#"<sheetData/><legacyDrawing r:id="rId3"/>"#));
    let types = concat!(
        r#"<Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/>"#,
        r#"<Override PartName="/xl/comments1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"/></Types>"#
    );
    let types = String::from_utf8(all["[Content_Types].xml"].clone()).unwrap().replace("</Types>", types);
    let more = [
        ("[Content_Types].xml", types.as_str()),
        ("xl/worksheets/_rels/second.xml.rels", NOTES_RELS),
        ("xl/comments1.xml", &comments),
        ("xl/drawings/vmlDrawing1.vml", &vml),
    ];
    all.extend(more.map(|(name, text)| (name.to_owned(), text.as_bytes().to_vec())));
    make_zip(&all.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect::<Vec<_>>())
}

/// A note that changed is written by this kit, and the others and their boxes are as the file has them.
#[test]
fn the_notes_nobody_changed_are_as_the_file_has_them() {
    let file = with_notes();
    let at = |cell: &str| CellRef::parse(cell).unwrap();
    let edited = |edit: &dyn Fn(&mut Sheet)| {
        let saved = over_where(&file, false, |wb| edit(wb.sheet_mut(1).unwrap())).0;
        let read = read_xlsx(&saved).unwrap().0;
        let notes = read.sheet(1).unwrap().comments.iter().map(|(cell, note)| (cell.a1(), note.author.clone(), note.text.clone()));
        (text(&saved, "xl/comments1.xml"), text(&saved, "xl/drawings/vmlDrawing1.vml"), notes.collect::<Vec<_>>())
    };
    let said =
        |notes: &[(&str, &str, &str)]| notes.iter().map(|(cell, by, text)| (cell.to_string(), by.to_string(), text.to_string())).collect::<Vec<_>>();
    let (first, second) = (note_of_file("A2", 0, "First"), note_of_file("B5", 1, "Second"));
    let boxes = text(&file, "xl/drawings/vmlDrawing1.vml");

    let (notes, vml, read) = edited(&|sheet| sheet.comments.get_mut(&at("A2")).unwrap().set_text("Other words".into()));
    assert!(notes.contains(&second) && !notes.contains(&first), "{notes}");
    assert_eq!(vml, boxes);
    assert_eq!(read, said(&[("A2", "Ann", "Other words"), ("B5", "Bo & Cy", "Second")]));
    // A new one, by somebody new, and one gone.
    let (notes, vml, read) = edited(&|sheet| {
        let mut note = sheet.comments.remove(&at("A2")).unwrap();
        note.author = "Di".into();
        sheet.comments.insert(at("D9"), note);
    });
    assert!(
        notes.contains(&second) && !notes.contains("own:mark=\"A2\"") && notes.contains("<author>Bo &amp; Cy</author><author>Di</author>"),
        "{notes}"
    );
    assert!(vml.contains(&box_of_file(1026, 4, 1)) && !vml.contains(&box_of_file(1025, 1, 0)) && vml.contains("_x0000_s1027"), "{vml}");
    assert_eq!(read, said(&[("B5", "Bo & Cy", "Second"), ("D9", "Di", "First")]));
    // Three rows above them: they and their boxes are the file's own, three rows down.
    let (notes, vml, read) = edited(&|sheet| {
        let notes = std::mem::take(&mut sheet.comments);
        sheet.comments = notes.into_iter().map(|(cell, note)| (CellRef::new(cell.row + 3, cell.col), note)).collect();
    });
    let down = |note: &str, from: &str, to: &str| note.replacen(&format!("ref=\"{from}\""), &format!("ref=\"{to}\""), 1);
    assert!(notes.contains(&[down(&first, "A2", "A5"), down(&second, "B5", "B8")].concat()), "{notes}");
    for (id, row, col) in [(1025, 1, 0), (1026, 4, 1)] {
        let moved = box_of_file(id, row + 3, col).replace(&format!("o:own=\"{}\"", row + 3), &format!("o:own=\"{row}\""));
        assert!(vml.contains(&moved), "{moved}: {vml}");
    }
    assert_eq!(read, said(&[("A5", "Ann", "First"), ("B8", "Bo & Cy", "Second")]));
}

/// A note moved off a cell takes its box with it, and one put there gets a box of its own.
#[test]
fn a_box_goes_with_its_note_and_is_in_no_place_twice() {
    let file = with_notes();
    let at = |cell: &str| CellRef::parse(cell).unwrap();
    let saved = over_where(&file, false, |wb| {
        let sheet = wb.sheet_mut(1).unwrap();
        let moved = sheet.comments.remove(&at("A2")).unwrap();
        let mut other = moved.clone();
        other.set_text("Third".into());
        sheet.comments.insert(at("A3"), moved);
        sheet.comments.insert(at("A2"), other);
    })
    .0;
    let vml = text(&saved, "xl/drawings/vmlDrawing1.vml");
    assert_eq!(vml.matches("<v:shape ").count(), 3, "{vml}");
    let moved = box_of_file(1025, 2, 0).replace("o:own=\"2\"", "o:own=\"1\"");
    assert!(vml.contains(&moved) && vml.contains(&box_of_file(1026, 4, 1)) && vml.contains("_x0000_s1027"), "{vml}");
    let notes = read_xlsx(&saved).unwrap().0.sheet(1).unwrap().comments.clone();
    let words: Vec<(String, String)> = notes.iter().map(|(cell, note)| (cell.a1(), note.text.clone())).collect();
    assert_eq!(words, [("A2", "Third"), ("A3", "First"), ("B5", "Second")].map(|(cell, text)| (cell.to_owned(), text.to_owned())));
}

/// What the lists of the part say of themselves stays, and the first note with an id brings the name
/// of the ids with it: the other notes are the file's still.
#[test]
fn a_part_that_knows_no_ids_yet_gets_their_name_with_the_first() {
    let list = r#"<commentList own:sorted="1" xmlns:more="urn:more">"#;
    let file = with(&with_notes(), &[("xl/comments1.xml", &|text: String| text.replace("<commentList>", list))]);
    let saved = over_where(&file, false, |wb| {
        let sheet = wb.sheet_mut(1).unwrap();
        let mut note = sheet.comments[&CellRef::parse("A2").unwrap()].clone();
        note.set_text("Asked".into());
        note.threaded = true;
        note.push_reply("Di".into(), "Answered".into(), Default::default());
        sheet.comments.insert(CellRef::parse("D9").unwrap(), note);
    })
    .0;
    let notes = text(&saved, "xl/comments1.xml");
    let root = &notes[..notes.find("<authors").unwrap()];
    assert!(root.contains("xmlns:own=\"urn:example\"") && root.contains("xmlns:xr=") && root.contains("mc:Ignorable=\"xr\""), "{notes}");
    assert!(notes.contains(list) && notes.contains(" xr:uid="), "{notes}");
    for own in [note_of_file("A2", 0, "First"), note_of_file("B5", 1, "Second")] {
        assert!(notes.contains(&own), "{own}: {notes}");
    }
    assert_eq!(read_xlsx(&saved).unwrap().0.sheet(1).unwrap().comments.len(), 3);
}

/// However a part says that name, it says it once; where the name is another thing's there, or the file
/// has another one for what a reader may pass over, the part is this kit's.
#[test]
fn a_part_has_the_name_of_the_ids_once() {
    const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
    const XR: &str = "http://schemas.microsoft.com/office/spreadsheetml/2014/revision";
    let written = |root: &str| {
        let file = with(&with_notes(), &[("xl/comments1.xml", &|text: String| text.replacen("<comments ", &format!("<comments {root} "), 1))]);
        let saved = over_where(&file, false, |wb| {
            let sheet = wb.sheet_mut(1).unwrap();
            let mut note = sheet.comments[&CellRef::parse("A2").unwrap()].clone();
            note.set_text("Asked".into());
            note.threaded = true;
            note.push_reply("Di".into(), "Answered".into(), Default::default());
            sheet.comments.insert(CellRef::parse("D9").unwrap(), note);
        })
        .0;
        assert_eq!(read_xlsx(&saved).unwrap().0.sheet(1).unwrap().comments.len(), 3, "{root}");
        let notes = text(&saved, "xl/comments1.xml");
        assert!(notes.contains(" xr:uid=") && notes.matches(XR).count() == 1 && notes.matches(MC).count() <= 1, "{notes}");
        let root = notes[notes.find("<comments").unwrap()..notes.find("<authors").unwrap()].to_owned();
        (root, notes.contains(&note_of_file("A2", 0, "First")))
    };
    for spaced in [format!("xmlns:xr = \"{XR}\""), format!("xmlns:xr\n=\t'{XR}'")] {
        let (root, own) = written(&spaced);
        assert!(own && root.contains(&spaced) && root.matches("xmlns:xr").count() == 1, "{root}");
    }
    let (root, own) = written(&format!("xmlns:mc = '{MC}' xmlns:z=\"urn:z\" mc:Ignorable = 'z'"));
    assert!(own && root.contains("mc:Ignorable = 'z xr'") && root.matches("Ignorable").count() == 1, "{root}");
    for other in ["xmlns:xr=\"urn:another\"".to_owned(), format!("xmlns:m=\"{MC}\" m:Ignorable=\"m\"")] {
        let (root, own) = written(&other);
        assert!(!own && !root.contains(&other) && root.matches("xmlns:xr").count() <= 1, "{root}");
    }
}

/// Two groups of sparklines that say more than this kit reads: axes, marks, and the dates one is drawn by.
const SPARKS: &str = concat!(
    r#"<ext uri="{05C60535-1F16-4fd2-B633-F4F36F0B64E0}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xr2="urn:xr2">"#,
    r#"<x14:sparklineGroups xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">"#,
    r#"<x14:sparklineGroup manualMax="9" lineWeight="1.5" dateAxis="1" displayEmptyCellsAs="gap" high="1" maxAxisType="custom" xr2:uid="{1}">"#,
    r#"<x14:colorSeries theme="4"/><x14:colorHigh rgb="FFD00000"/><xm:f>One!A1:B1</xm:f><x14:sparklines>"#,
    r#"<x14:sparkline><xm:f>Two!A1:B1</xm:f><xm:sqref>C1</xm:sqref></x14:sparkline> <x14:sparkline><xm:f>Two!A2:B2</xm:f><xm:sqref>C2</xm:sqref></x14:sparkline>"#,
    r#"</x14:sparklines></x14:sparklineGroup>"#,
    r#"<x14:sparklineGroup type="column" displayEmptyCellsAs="gap" negative="1" xr2:uid="{2}"><x14:colorSeries theme="5"/><x14:colorNegative theme="6"/><x14:sparklines>"#,
    r#"<x14:sparkline><xm:f>Two!A3:B3</xm:f><xm:sqref>C3</xm:sqref></x14:sparkline></x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext>"#
);

/// The groups of sparklines keep all that they say where rows go in or out and where one of them changed:
/// that one is in a group of its own, and a new one in another.
#[test]
fn sparklines_keep_what_only_the_file_says_of_them() {
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{SPARKS}</extLst>")));
    let told = "sheet \"Two\": its sparklines say more than Sheet shows";
    // How many groups the saved file has no more, and how many it still has.
    let fate = |saved: &[u8]| {
        let (was, now) = (read_xlsx(&file).unwrap().1, read_xlsx(saved).unwrap().1);
        assert!(was.notes.iter().any(|note| note == told), "{:?}", was.notes);
        was.outcomes_in(&now).iter().find(|one| one.told == told).map(|one| (one.lost, one.kept)).unwrap()
    };
    let moved = |rows: &Edit, line: &dyn Fn(u32) -> u32| {
        over_lines_of(&file, 1, rows, |wb| {
            for one in &mut wb.sheet_mut(1).unwrap().sparklines {
                let row = line(one.cell.row);
                one.source = one.source.replace(&(one.cell.row + 1).to_string(), &(row + 1).to_string());
                one.cell.row = row;
            }
        })
    };
    // As the engine moves them: the cell, and the cells that it shows.
    let down = moved(&Edit::Insert { axis: Axis::Rows, at: 1, count: 2 }, &|row| if row > 0 { row + 2 } else { row });
    let expected = SPARKS.replace("A2:B2", "A4:B4").replace(">C2<", ">C4<").replace("A3:B3", "A5:B5").replace(">C3<", ">C5<");
    assert!(text(&down, SECOND).contains(&expected), "{}", text(&down, SECOND));
    assert_eq!(fate(&down), (0, 2));
    // The dates follow the sheet they are on, and nothing else of the sheet changed.
    let dates = over_lines_of(&file, 0, &Edit::Insert { axis: Axis::Rows, at: 0, count: 1 }, |_| {});
    assert_eq!(text(&dates, SECOND), text(&file, SECOND).replace("One!A1:B1", "One!A2:B2"));

    // One changed: the others are as they were, and it says all the rest as they do.
    let edited = |stay: bool, edit: &dyn Fn(&mut Sheet)| over_where(&file, stay, |wb| edit(wb.sheet_mut(1).unwrap())).0;
    let red = |sheet: &mut Sheet| {
        sheet.sparklines[1].color = kition_sheet_model::Color::Rgb(0xFF0000);
        sheet.sparklines[1].markers = true;
    };
    let saved = edited(true, &red);
    let after = text(&saved, SECOND);
    let second = r#" <x14:sparkline><xm:f>Two!A2:B2</xm:f><xm:sqref>C2</xm:sqref></x14:sparkline>"#;
    let (rest, own) = (SPARKS.replace(second, " "), second.trim());
    let end = "</x14:sparklineGroups></ext>";
    assert!(after.contains(rest.strip_suffix(end).unwrap()), "{after}");
    let (_, new) = after.split_once(rest.strip_suffix(end).unwrap()).unwrap();
    for piece in [
        "manualMax=\"9\"",
        "lineWeight=\"1.5\"",
        "high=\"1\"",
        " markers=\"1\"",
        "<x14:colorSeries rgb=\"FFFF0000\"/>",
        "colorHigh",
        "One!A1:B1",
        own,
    ] {
        assert!(new.contains(piece), "{piece}: {new}");
    }
    assert!(!new.contains("theme=\"4\"") && !new.contains("uid"), "{new}");
    assert_eq!(fate(&saved), (0, 2));
    // One goes, one is put in: that one stands in a group as this kit writes it.
    let saved = edited(true, &|sheet| {
        let mut new = sheet.sparklines.remove(2);
        (new.cell, new.source) = (CellRef::parse("D9").unwrap(), "Two!A1:A3".into());
        sheet.sparklines.push(new);
    });
    let after = text(&saved, SECOND);
    assert!(after.contains("<x14:colorHigh ") && after.contains("<xm:sqref>D9</xm:sqref>") && !after.contains("colorNegative"), "{after}");
    assert_eq!(fate(&saved), (1, 1));
    // Nothing is known of the rows: the groups stay, but for the dates, whose cells may be others by now.
    let saved = edited(false, &|sheet| {
        red(sheet);
        sheet.set_cell(CellRef::parse("A8").unwrap(), Cell::value(Value::Number(8.0)));
    });
    let after = text(&saved, SECOND);
    assert!(after.matches("lineWeight=\"1.5\"").count() == 2 && after.contains("colorNegative") && !after.contains("One!A1:B1"), "{after}");
    assert_eq!((fate(&saved), read_xlsx(&saved).unwrap().0.sheet(1).unwrap().sparklines.len()), ((1, 1), 3));
    // None is left.
    let after = text(&edited(true, &|sheet| sheet.sparklines.clear()), SECOND);
    assert!(!after.contains("sparkline") && after.contains("own:rows"), "{after}");
}

/// A sparkline that shows no cells in the file is given some; and a new one has all that its names need,
/// also where only another list of the file says what they stand for.
#[test]
fn a_sparkline_is_written_whole_whatever_the_file_leaves_out() {
    let whole = "<xm:f>Two!A1:B1</xm:f>";
    for none in ["", "<xm:f/>", "<xm:f></xm:f>"] {
        let file = book_with(&DOUBLES.replace("</extLst>", &format!("{}</extLst>", SPARKS.replace(whole, none))));
        let shown = |bytes: &[u8]| {
            read_xlsx(bytes).unwrap().0.sheet(1).unwrap().sparklines.iter().map(|one| (one.cell.a1(), one.source.clone())).collect::<Vec<_>>()
        };
        let mut wanted = shown(&file);
        assert_eq!((wanted.len(), wanted[0].clone()), (3, ("C1".to_owned(), String::new())), "{none}");
        let saved = over(&file, |wb| wb.sheet_mut(1).unwrap().sparklines[0].source = "Two!A1:B1".into());
        wanted[0].1 = "Two!A1:B1".into();
        assert_eq!(shown(&saved), wanted, "{none}");
        let after = text(&saved, SECOND);
        assert!(
            after.contains(&format!("<x14:sparkline>{whole}<xm:sqref>C1</xm:sqref></x14:sparkline>")) && after.contains("manualMax=\"9\""),
            "{none}: {after}"
        );
    }

    // The rules before it have the name for themselves, and so has each group.
    let xm = " xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"";
    let own = SPARKS.replace(xm, "").replace("<x14:sparklineGroup ", &format!("<x14:sparklineGroup{xm} "));
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{NEWER_RULES}{own}</extLst>")).replace("<pageMargins", RULES));
    let saved = over(&file, |wb| {
        let sheet = wb.sheet_mut(1).unwrap();
        let mut new = sheet.sparklines[0].clone();
        (new.cell, new.source) = (CellRef::parse("D9").unwrap(), "Two!A1:A3".into());
        sheet.sparklines.push(new);
    });
    let after = text(&saved, SECOND);
    let groups: Vec<&str> = after.split("<x14:sparklineGroup ").skip(1).collect();
    assert_eq!(groups.len(), 3, "{after}");
    for group in groups {
        let head = group.split_once('>').unwrap().0;
        assert_eq!(head.matches(xm.trim_start()).count(), 1, "{group}");
    }
}

/// An extension without a word that could name a cell stays wherever rows go; one that names cells where
/// all of the format do follows them; of any other, and of all that names cells where the rows are not
/// known, the report of the saved file tells that it is gone.
#[test]
fn an_extension_that_is_not_read_stays_or_is_told_of() {
    let by = r#"<ext uri="{by}"><own:review state="open" by="{0000000A-0000-4000-8000-00000000000B}">Seen by all</own:review></ext>"#;
    let add_in = r#"<ext uri="{F7C9EE02-42E1-4005-9D12-6889AFFD525C}"><own:webExtensions><own:webExtension appRef="{0000000A-0000-4000-8000-00000000000C}"><own:f>Two!$A$2:$B$3</own:f></own:webExtension></own:webExtensions></ext>"#;
    let file = book_with(&DOUBLES.replace("</extLst>", &format!("{by}{add_in}</extLst>")));
    let fates = |saved: &[u8]| {
        let (was, now) = (read_xlsx(&file).unwrap().1, read_xlsx(saved).unwrap().1);
        assert!(!was.losses().any(|loss| loss.contains("does not show")), "nobody needs to act on them as the file opens: {:?}", was.warnings);
        let told = |what: &str| format!("sheet \"Two\" has {what}, which Sheet does not show");
        ["more in the file (rows)", "more in the file (review)", "add-ins that belong to its cells"].map(|what| {
            let all = was.outcomes_in(&now);
            let one = all.iter().find(|one| *one.told == told(what)).unwrap_or_else(|| panic!("{what}: {:?}", was.warnings));
            (one.lost, one.kept)
        })
    };
    let (kept, lost) = ((0, 1), (1, 0));
    let saved = over(&file, |wb| write(wb, 1, "A3", Value::Number(5.0)));
    assert_eq!(fates(&saved), [kept, kept, kept]);
    let saved = over_lines(&file, &Edit::Insert { axis: Axis::Rows, at: 0, count: 2 });
    let after = text(&saved, SECOND);
    assert!(after.contains(by) && after.contains(&add_in.replace("$A$2:$B$3", "$A$4:$B$5")) && !after.contains("own:rows"), "{after}");
    assert_eq!(fates(&saved), [lost, kept, kept]);
    let saved = over_where(&file, false, |wb| write(wb, 1, "A3", Value::Number(5.0))).0;
    let after = text(&saved, SECOND);
    assert!(after.contains(by) && !after.contains("webExtension") && !after.contains("own:rows"), "{after}");
    assert_eq!(fates(&saved), [lost, kept, lost]);
}

/// A form control that went with its cells is where it is now in each part that describes it, and so is the
/// cell it is linked to. The rest of these parts, the note's box beside it too, is the file's to the byte.
#[test]
fn a_control_that_moved_is_there_in_all_that_the_file_says_of_it() {
    // A merge needs the sheet's style table and the content type of each part.
    let mut all = parts(&super::checkbox_tests::controls_and_a_note('"', "", true));
    let types = concat!(
        r#"<Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/>"#,
        r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
        r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
        r#"<Override PartName="/xl/comments1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"/>"#,
        r#"<Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#,
        r#"<Override PartName="/xl/ctrlProps/ctrlProp1.xml" ContentType="application/vnd.ms-excel.controlproperties+xml"/></Types>"#
    );
    all.insert("[Content_Types].xml".into(), super::CT.replace("</Types>", types).into_bytes());
    all.insert("xl/styles.xml".into(), styles().into_bytes());
    let rels = "xl/_rels/workbook.xml.rels";
    let style = format!(r#"<Relationship Id="rId2" Type="{RELS}/styles" Target="styles.xml"/></Relationships>"#);
    let links = String::from_utf8(all[rels].clone()).unwrap().replace("</Relationships>", &style);
    all.insert(rels.into(), links.into_bytes());
    let file = make_zip(&all.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect::<Vec<_>>());
    let down = |(cell, dx, dy): (CellRef, f32, f32)| (CellRef::new(cell.row + 3, cell.col), dx, dy);
    let after = over_lines_of(&file, 0, &Edit::Insert { axis: Axis::Rows, at: 1, count: 3 }, |wb| {
        let control = &mut wb.sheet_mut(0).unwrap().form_controls[0];
        let (from, to) = (down(control.from), down(control.to));
        crate::place_control(control, from, to);
        crate::map_control_formulas(control, &mut |formula| *formula = formula.replace('2', "5"));
    });
    let changed = |name: &str, changes: &[(&str, &str)]| {
        let mut wanted = text(&file, name);
        for (was, is) in changes {
            assert!(wanted.contains(was), "{was} in {name}");
            wanted = wanted.replace(was, is);
        }
        assert_eq!(text(&after, name), wanted, "{name}");
    };
    let rows = [("<xdr:row>1</xdr:row>", "<xdr:row>4</xdr:row>"), ("<xdr:row>2</xdr:row>", "<xdr:row>5</xdr:row>")];
    changed("xl/drawings/drawing1.xml", &rows);
    changed("xl/drawings/vmlDrawing1.vml", &[("\n    1, 0, 1, 4, 2, 32, 2, 6", "1, 0, 4, 4, 2, 32, 5, 6"), ("$D$2", "$D$5")]);
    changed("xl/ctrlProps/ctrlProp1.xml", &[("$D$2", "$D$5")]);
    let sheet = text(&after, "xl/worksheets/sheet1.xml");
    assert!(sheet.contains("linkedCell=\"D5\"") && sheet.contains(">4</xdr:row>") && sheet.contains(">5</xdr:row>"), "{sheet}");
    let (back, _) = read_xlsx(&after).unwrap();
    let control = &back.sheet(0).unwrap().form_controls[0];
    assert_eq!((control.from.0.a1(), control.to.0.a1()), ("B5".to_owned(), "C6".to_owned()));
    assert!(control.props.as_deref().is_some_and(|props| props.contains("$D$5")), "the control leads to its properties");
}
