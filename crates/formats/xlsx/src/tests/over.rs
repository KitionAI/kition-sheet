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
    let (read, _, names) = read_xlsx_named(bytes).unwrap();
    let source = Source::read(names.format(), bytes.to_vec(), ());
    let mut now = read.clone();
    edit(&mut now);
    write_over(&now, &read, source.file().unwrap(), &names, "xlsx", &|| false).unwrap()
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
