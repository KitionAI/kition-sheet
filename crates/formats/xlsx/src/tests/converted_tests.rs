//! What a file has otherwise than its workbook is said where it is written ([`crate::converted`]),
//! and what a file can hold is kept: the runs of a table's header, the opacity of a pen's colour.

use std::sync::Arc;

use kition_office_core::original::Source;
use kition_sheet_core::{CellError, CellRef, RangeRef, Value};
use kition_sheet_model::stored::{Color, Rgb, TextBody};
use kition_sheet_model::{
    Anchor, Cell, Formula, InkStroke, InkTool, RichText, RunFont, Shape, ShapeKind, StyleId, Table, TableColumn, TextRun, TotalsFn, Workbook,
};

use super::{ROOT_RELS, make_zip};
use crate::{Conversion, Converted, Place, converted, may_convert, read_xlsx, read_xlsx_named, write_over, write_xlsx};

fn at(cell: &str) -> CellRef {
    CellRef::parse(cell).unwrap()
}

fn table(id: u32, range: &str, totals_row: bool, columns: &[&str]) -> Table {
    let column = |name: &&str| TableColumn { name: (*name).into(), totals: TotalsFn::None, totals_label: None, formula: None };
    Table {
        id,
        name: format!("Table{id}"),
        range: RangeRef::parse(range).unwrap(),
        header_row: true,
        totals_row,
        columns: columns.iter().map(column).collect(),
        style: "TableStyleLight1".into(),
        banded_rows: true,
        banded_cols: false,
        first_col: false,
        last_col: false,
        filter_button: true,
        criteria: vec![],
    }
}

fn ink(id: u32, tool: InkTool, alpha: Option<f64>, pressure: f64) -> Shape {
    let color = Color { alpha, ..Color::rgb(Rgb(31, 95, 201)) };
    Shape {
        id,
        kind: ShapeKind::Ink,
        anchor: Anchor { cell: at("H2"), width: 80.0, height: 40.0, ..Default::default() },
        ink: vec![InkStroke { tool, color: Some(color), width: 2.0, points: vec![[0.0, 0.0, pressure], [60.0, 30.0, 0.5]] }],
        ..Default::default()
    }
}

#[test]
fn a_file_says_what_it_has_otherwise_than_the_workbook() {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    let bold = RunFont { bold: Some(true), ..RunFont::default() };
    let runs = RichText::new([TextRun::new("Reg", bold), TextRun::new("ion", RunFont::default())]).unwrap();
    sheet.set_cell(at("A1"), Cell { value: Value::text("Region"), formula: None, style: StyleId::DEFAULT, rich: Some(Arc::new(runs.clone())) });
    sheet.set_cell(at("B1"), Cell::value(Value::Number(2024.0)));
    sheet.set_cell(at("A2"), Cell::value(Value::text("North")));
    sheet.set_cell(at("B2"), Cell::value(Value::Number(120.0)));
    sheet.set_cell(at("D1"), Cell::value(Value::Error(CellError::Circ)));
    sheet.set_cell(at("D2"), Cell::value(Value::Error(CellError::Spill)));
    sheet.set_cell(at("D3"), Cell::value(Value::Error(CellError::Calc)));
    sheet.set_cell(at("D4"), Cell::value(Value::Error(CellError::NA)));
    // What a formula gave last is computed again by who opens the file.
    let formula = Formula::new("1+1");
    sheet.set_cell(at("D5"), Cell { value: Value::Error(CellError::Calc), formula: Some(Arc::new(formula)), style: StyleId::DEFAULT, rich: None });
    sheet.tables = vec![table(1, "A1:B2", false, &["Region", "2024"]), table(2, "F1:G2", true, &["Input", "Output"])];
    let icon = Shape { id: 7, kind: ShapeKind::Icon, text: TextBody::plain("check"), ..Default::default() };
    sheet.shapes = vec![icon, ink(8, InkTool::Pencil, Some(0.3), 0.9), ink(9, InkTool::Highlighter, None, 0.5)];

    let (bytes, said) = converted(|| write_xlsx(&wb).unwrap());
    let cell = |how, cell| Converted { how, sheet: 0, at: Place::Cell(at(cell)) };
    let object = |how, id| Converted { how, sheet: 0, at: Place::Object(id) };
    let expected = [
        cell(Conversion::ErrorValue, "D1"),
        cell(Conversion::ErrorValue, "D2"),
        cell(Conversion::ErrorValue, "D3"),
        cell(Conversion::HeaderCell, "B1"),
        object(Conversion::Table, 2),
        object(Conversion::Icon, 7),
        object(Conversion::InkPressure, 8),
    ];
    assert_eq!(said, expected);

    let (read, _) = read_xlsx(&bytes).unwrap();
    let sheet = read.sheet(0).unwrap();
    assert_eq!(sheet.cells.get(at("A1")).unwrap().runs(), Some(&runs), "a header that is its column's name keeps its runs");
    assert_eq!(sheet.value(at("B1")), Value::text("2024"));
    let strokes: Vec<_> = sheet.shapes.iter().flat_map(|shape| &shape.ink).map(|ink| (ink.tool, ink.color.clone().unwrap())).collect();
    let blue = Color::rgb(Rgb(31, 95, 201));
    assert_eq!(strokes, [(InkTool::Pencil, blue.clone().with_alpha(0.3)), (InkTool::Highlighter, blue)], "the pen's own opacity");
}

/// Whether a workbook has something that a file has otherwise is known without writing one.
#[test]
fn a_workbook_says_whether_a_file_of_it_may_be_otherwise() {
    type Change = fn(&mut kition_sheet_model::Sheet);
    let plain: [Change; 3] = [
        |sheet| sheet.set_cell(at("A1"), Cell::value(Value::Error(CellError::NA))),
        |sheet| {
            sheet.set_cell(at("A1"), Cell::value(Value::text("Region")));
            sheet.set_cell(at("B1"), Cell::value(Value::text("Sales")));
            sheet.tables = vec![table(1, "A1:B2", false, &["Region", "Sales"])];
        },
        |sheet| {
            let formula = Some(Arc::new(Formula::new("1+1")));
            sheet.set_cell(at("A1"), Cell { value: Value::Error(CellError::Calc), formula, style: StyleId::DEFAULT, rich: None });
        },
    ];
    let otherwise: [Change; 5] = [
        |sheet| sheet.set_cell(at("A1"), Cell::value(Value::Error(CellError::Spill))),
        |sheet| sheet.tables = vec![table(1, "A1:B2", false, &["Region", "Sales"])],
        |sheet| sheet.tables = vec![table(1, "A1:B2", true, &["Region", "Sales"])],
        |sheet| sheet.shapes = vec![Shape { id: 7, kind: ShapeKind::Icon, text: TextBody::plain("check"), ..Default::default() }],
        |sheet| sheet.shapes = vec![ink(8, InkTool::Pencil, None, 0.9)],
    ];
    for (changes, expected) in [(plain.as_slice(), false), (otherwise.as_slice(), true)] {
        for (i, change) in changes.iter().enumerate() {
            let mut wb = Workbook::new();
            wb.sheet_mut(0).unwrap().set_cell(at("C9"), Cell::value(Value::Number(120.0)));
            change(wb.sheet_mut(0).unwrap());
            let (_, said) = converted(|| write_xlsx(&wb).unwrap());
            assert_eq!((may_convert(&wb), !said.is_empty()), (expected, expected), "{i}: {said:?}");
        }
    }
}

/// What nobody changed stays as the file has it, an error only newer files hold too, also in a sheet
/// that was changed elsewhere. Where the sheet's rows moved, all its cells are the workbook's.
#[test]
fn what_stays_as_the_file_has_it_is_not_said() {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let typed = |part: &str, kind: &str| {
        format!(r#"<Override PartName="/xl/{part}" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.{kind}+xml"/>"#)
    };
    let types = format!(
        r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>{}{}{}</Types>"#,
        typed("workbook.xml", "sheet.main"),
        typed("worksheets/sheet1.xml", "worksheet"),
        typed("styles.xml", "styles"),
    );
    let book = format!(
        r#"<?xml version="1.0"?><workbook xmlns="{MAIN}" xmlns:r="{RELS}"><sheets><sheet name="Data" sheetId="1" r:id="a"/></sheets></workbook>"#
    );
    let leads = format!(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="a" Type="{RELS}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="b" Type="{RELS}/styles" Target="styles.xml"/></Relationships>"#
    );
    let sheet = format!(
        r#"<?xml version="1.0"?><worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1" t="e"><v>#CALC!</v></c><c r="B1"><v>1</v></c></row></sheetData></worksheet>"#
    );
    let styles = format!(
        concat!(
            r#"<?xml version="1.0"?><styleSheet xmlns="{}"><fonts count="1"><font><sz val="11"/><name val="Arial"/></font></fonts>"#,
            r#"<fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders>"#,
            r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
            r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs></styleSheet>"#
        ),
        MAIN
    );
    let file = make_zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("xl/workbook.xml", book.as_bytes()),
        ("xl/_rels/workbook.xml.rels", leads.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ("xl/styles.xml", styles.as_bytes()),
    ]);
    let (read, _, names) = read_xlsx_named(&file).unwrap();
    let source = Source::read(names.format(), file, ());
    let over = |now: &Workbook, stays: bool| {
        let (written, said) = converted(|| write_over(now, &read, source.file().unwrap(), &names, "xlsx", &|| false, &|_| stays.then(Vec::new)));
        (read_xlsx(&written.unwrap().0).unwrap().0.sheet(0).unwrap().value(at("A1")), said)
    };
    let mut renamed = read.clone();
    renamed.sheet_mut(0).unwrap().name = "Plan".into();
    assert_eq!(over(&renamed, true), (Value::Error(CellError::Calc), vec![]));
    let mut changed = read.clone();
    changed.sheet_mut(0).unwrap().set_cell(at("B1"), Cell::value(Value::Number(5.0)));
    let error = Converted { how: Conversion::ErrorValue, sheet: 0, at: Place::Cell(at("A1")) };
    assert_eq!(over(&changed, true), (Value::Error(CellError::Calc), vec![]));
    assert_eq!(over(&changed, false), (Value::Error(CellError::Value), vec![error]));
    // The cell itself was changed: its error is the workbook's now.
    let mut other = read.clone();
    other.sheet_mut(0).unwrap().set_cell(at("A1"), Cell::value(Value::Error(CellError::Circ)));
    assert_eq!(over(&other, true), (Value::Number(0.0), vec![error]));
    // So is one that is written as the file's would be: it does not keep the error it was.
    other.sheet_mut(0).unwrap().set_cell(at("A1"), Cell::value(Value::Error(CellError::Spill)));
    assert_eq!(over(&other, true), (Value::Error(CellError::Value), vec![error]));
    other.sheet_mut(0).unwrap().set_cell(at("A1"), Cell::value(Value::Error(CellError::Value)));
    assert_eq!(over(&other, true), (Value::Error(CellError::Value), vec![]));
}
