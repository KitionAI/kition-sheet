//! The ordinary formulas of a file: those with neither an array range nor the mark of a dynamic array.
//!
//! Such a formula takes the one cell of a range that stands in its own row or column wherever one value
//! is wanted. `data/ordinary_formulas.tsv` holds one case per line,
//! `=formula of the file<TAB>value<TAB>formula here`. The cases stand in A101 and below, where no range
//! of the fixture has a cell in the same row, so a range that is reduced gives `#VALUE!` (a whole column
//! gives the blank cell of the row). Each is read from a file, worked out, and saved: the file must have
//! the same ordinary formula again.

use std::fmt::Write as _;
use std::io::{Read, Write as _};

use kition_sheet_calc::Calc;
use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use kition_sheet_engine::io::open_bytes;
use kition_sheet_xlsx::{read_xlsx, write_xlsx};

const FIXTURE: &str = include_str!("../../calc/tests/data/fixture.tsv");
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// A sheet of the fixture as a file has it, with more rows after its own.
fn sheet(name: &str, more: &str) -> String {
    let mut rows: std::collections::BTreeMap<u32, std::collections::BTreeMap<u32, String>> = Default::default();
    for line in FIXTURE.lines() {
        let parts: Vec<&str> = line.trim_start_matches('@').splitn(3, '\t').collect();
        let [target, kind, value] = parts[..] else { panic!("{line}") };
        let Some((of, at)) = target.split_once('!').filter(|_| kind != "name") else { continue };
        if of != name {
            continue;
        }
        let (cell, value) = (CellRef::parse(at).unwrap(), escaped(value));
        let xml = match kind {
            "n" => format!("<c r=\"{at}\"><v>{value}</v></c>"),
            "b" => format!("<c r=\"{at}\" t=\"b\"><v>{}</v></c>", u8::from(value.eq_ignore_ascii_case("TRUE"))),
            "s" => format!("<c r=\"{at}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{value}</t></is></c>"),
            _ => format!("<c r=\"{at}\"><f>{}</f></c>", value.trim_start_matches('=')),
        };
        rows.entry(cell.row).or_default().insert(cell.col, xml);
    }
    let rows: String = rows.into_iter().map(|(r, cells)| format!("<row r=\"{}\">{}</row>", r + 1, cells.into_values().collect::<String>())).collect();
    format!("<worksheet xmlns=\"{MAIN}\"><sheetData>{rows}{more}</sheetData></worksheet>")
}

/// A workbook file of the fixture whose Sheet1 has these rows more.
fn file(more: &str) -> Vec<u8> {
    let names: String = FIXTURE
        .lines()
        .filter_map(|line| line.strip_prefix('@')?.split_once("\tname\t"))
        .map(|(name, to)| format!("<definedName name=\"{name}\">{}</definedName>", escaped(to.trim_start_matches('='))))
        .collect();
    let part = |n: u32| format!("<sheet name=\"Sheet{n}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>");
    let relation = |n: u32| format!("<Relationship Id=\"rId{n}\" Type=\"{RELS}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>");
    let package = "http://schemas.openxmlformats.org/package/2006";
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                "<Types xmlns=\"{package}/content-types\"><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/></Types>"
            ),
        ),
        (
            "_rels/.rels",
            format!(
                "<Relationships xmlns=\"{package}/relationships\"><Relationship Id=\"rId1\" Type=\"{RELS}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                "<workbook xmlns=\"{MAIN}\" xmlns:r=\"{RELS}\"><sheets>{}{}</sheets><definedNames>{names}</definedNames></workbook>",
                part(1),
                part(2)
            ),
        ),
        ("xl/_rels/workbook.xml.rels", format!("<Relationships xmlns=\"{package}/relationships\">{}{}</Relationships>", relation(1), relation(2))),
        ("xl/worksheets/sheet1.xml", sheet("Sheet1", more)),
        ("xl/worksheets/sheet2.xml", sheet("Sheet2", "")),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The cell elements of the first sheet of a file, by address.
fn cells(bytes: &[u8]) -> std::collections::HashMap<String, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml.split("<c r=\"").skip(1).map(|c| (c[..c.find('"').unwrap()].to_string(), c[..c.find("</c>").unwrap_or(c.len())].to_string())).collect()
}

/// The formula of a cell element, where it is an ordinary one.
fn ordinary(cell: &str) -> Option<String> {
    if cell.split('>').next().unwrap().contains(" cm=") {
        return None;
    }
    let body = &cell[cell.find("<f>")? + 3..cell.find("</f>")?];
    Some(body.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&"))
}

/// The text files have for a formula: newer functions have a prefix there.
fn in_file(formula: &str) -> String {
    kition_sheet_xlsx::formula_file_text(formula, &kition_sheet_formula::given::unknown)
}

fn show(value: &Value) -> String {
    match value {
        Value::Number(n) => format!("n:{n:?}"),
        Value::Text(t) => format!("s:{}", t.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")),
        Value::Bool(b) => format!("b:{}", if *b { "TRUE" } else { "FALSE" }),
        Value::Error(e) => format!("e:{}", e.as_str()),
        Value::Empty => "n:0".into(),
        Value::Array(_) => "array".into(),
    }
}

/// Numbers are the same at the digits a spreadsheet keeps.
fn same(got: &str, want: &str) -> bool {
    match (got.strip_prefix("n:"), want.strip_prefix("n:")) {
        (Some(a), Some(b)) => {
            let (a, b): (f64, f64) = (a.parse().unwrap(), b.parse().unwrap());
            (a - b).abs() <= 1e-13 * a.abs().max(b.abs())
        }
        _ => got == want,
    }
}

/// Each formula read from a file: its value, what it is here, and what is written for it again.
fn read_back(formulas: &[&str]) -> Vec<(String, String, Option<String>)> {
    let row = |i: usize| 101 + i;
    let rows: String = formulas
        .iter()
        .enumerate()
        .map(|(i, f)| format!("<row r=\"{0}\"><c r=\"A{0}\"><f>{1}</f></c></row>", row(i), escaped(&in_file(f))))
        .collect();
    let (mut wb, _) = read_xlsx(&file(&rows)).unwrap();
    Calc::new().recalc_all(&mut wb);
    let saved = write_xlsx(&wb).unwrap();
    let written = cells(&saved);
    let sheet = wb.sheet(0).unwrap();
    (0..formulas.len())
        .map(|i| {
            let at = CellRef::parse(&format!("A{}", row(i))).unwrap();
            let formula = sheet.cell(at).and_then(|c| c.formula.as_ref()).map(|f| f.text.clone()).unwrap_or_default();
            (show(&sheet.value(at)), formula, ordinary(&written[&at.a1()]))
        })
        .collect()
}

#[test]
fn an_ordinary_formula_of_a_file_takes_one_cell_where_one_value_is_wanted() {
    if let (Ok(from), Ok(to)) = (std::env::var("FORMULA_TABLE"), std::env::var("FORMULA_TABLE_OUT")) {
        let text = std::fs::read_to_string(from).unwrap();
        let formulas: Vec<&str> = text.lines().filter(|l| l.starts_with('=')).map(|l| l.split('\t').next().unwrap()).collect();
        let mut out = String::new();
        for (f, (value, here, again)) in formulas.iter().zip(read_back(&formulas)) {
            let again = again.is_some_and(|again| again == in_file(f));
            writeln!(out, "{f}\t{value}\t={here}\t{}", if again { "same" } else { "other" }).unwrap();
        }
        std::fs::write(to, out).unwrap();
    }
    let cases: Vec<Vec<&str>> =
        include_str!("data/ordinary_formulas.tsv").lines().filter(|l| l.starts_with('=')).map(|l| l.split('\t').collect()).collect();
    let formulas: Vec<&str> = cases.iter().map(|c| c[0]).collect();
    let mut wrong = String::new();
    for (case, (value, here, again)) in cases.iter().zip(read_back(&formulas)) {
        let [formula, expected, read] = case[..] else { panic!("no case: {case:?}") };
        if !same(&value, expected) {
            writeln!(wrong, "{formula}  expected {expected}, got {value}").unwrap();
        }
        if read != format!("={here}") {
            writeln!(wrong, "{formula}  expected to be {read}, is ={here}").unwrap();
        }
        let written = in_file(formula);
        if again.as_ref() != Some(&written) {
            writeln!(wrong, "{formula}  expected to be written again as {written}, is {again:?}").unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// A cell of the range is changed after the file is opened: each formula follows the one of its row, and
/// the file has the same ordinary formulas again.
#[test]
fn an_ordinary_formula_follows_the_cell_of_its_row_when_it_changes() {
    let rows: String = (1..=3)
        .map(|i| {
            let row = 200 + i;
            format!("<row r=\"{row}\"><c r=\"A{row}\"><v>{i}</v></c><c r=\"B{row}\"><f>$A$201:$A$203*2</f><v>{}</v></c></row>", 2 * i)
        })
        .collect();
    let (wb, _) = open_bytes("ordinary.xlsx", &file(&rows)).unwrap();
    let mut s = Session::new();
    s.add_document(kition_sheet_engine::DocState::new(wb, None, "Ordinary".into()));
    let results = |s: &Session| [201, 202, 203].map(|row| s.doc().unwrap().wb.sheet(0).unwrap().value(CellRef::parse(&format!("B{row}")).unwrap()));
    assert_eq!(results(&s), [2.0, 4.0, 6.0].map(Value::Number));
    s.execute("cell.set", serde_json::json!({"cell": "A202", "input": "10"})).unwrap();
    assert_eq!(results(&s), [2.0, 20.0, 6.0].map(Value::Number));
    let written = cells(&write_xlsx(&s.doc().unwrap().wb).unwrap());
    for row in [201, 202, 203] {
        assert_eq!(ordinary(&written[&format!("B{row}")]).as_deref(), Some("$A$201:$A$203*2"), "B{row}");
    }
}
