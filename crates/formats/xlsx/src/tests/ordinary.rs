//! The formulas of a file that take one cell of a range, and those that take all of it.

use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_model::{Formula, Workbook};

use super::minimal;
use crate::package::Package;
use crate::{read_xlsx, write_xlsx};

const SHEET: &str = "xl/worksheets/sheet1.xml";

fn at(a1: &str) -> CellRef {
    CellRef::parse(a1).unwrap()
}

/// A sheet of one column of numbers, A1:A3, and these cells in the rows after them.
fn book(cells: &str) -> Vec<u8> {
    let numbers = "<row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row><row r=\"3\"><c r=\"A3\"><v>3</v></c></row>";
    minimal(&format!("<sheetData>{numbers}{cells}</sheetData>"), &[], "", "")
}

fn formula(wb: &Workbook, a1: &str) -> String {
    wb.sheet(0).unwrap().cell(at(a1)).unwrap().formula.as_ref().unwrap().text.clone()
}

/// The cell element of a saved workbook: what it is marked with, and its formula element.
fn saved(bytes: &[u8], a1: &str) -> (Option<String>, String) {
    let mut package = Package::open(bytes).unwrap();
    let sheet = package.read_xml(SHEET).unwrap().unwrap();
    let cell = sheet.child("sheetData").unwrap().kids("row").flat_map(|r| r.kids("c")).find(|c| c.attr("r") == Some(a1)).unwrap();
    let f = cell.child("f").unwrap();
    let range = f.attr("ref").map(|r| format!("{} {r}: ", f.attr("t").unwrap_or("")));
    (cell.attr("cm").map(Into::into), range.unwrap_or_default() + &f.text)
}

#[test]
fn an_ordinary_formula_takes_the_cell_of_its_row_and_stays_ordinary() {
    let cells = "<row r=\"4\"><c r=\"B4\"><f>$A$1:$A$3*2</f><v>2</v></c><c r=\"C4\"><f>SUM(A1:A3)</f><v>6</v></c>\
        <c r=\"D4\"><f>SUM(A1:A3*2)</f><v>12</v></c><c r=\"E4\"><f>SUMPRODUCT(A1:A3*2)</f><v>12</v></c></row>";
    let bytes = book(cells);
    let (wb, _) = read_xlsx(&bytes).unwrap();
    assert_eq!(formula(&wb, "B4"), "@$A$1:$A$3*2");
    assert_eq!(formula(&wb, "C4"), "SUM(A1:A3)");
    assert_eq!(formula(&wb, "D4"), "SUM(@A1:A3*2)");
    assert_eq!(formula(&wb, "E4"), "SUMPRODUCT(A1:A3*2)");
    let again = write_xlsx(&wb).unwrap();
    for (a1, text) in [("B4", "$A$1:$A$3*2"), ("C4", "SUM(A1:A3)"), ("D4", "SUM(A1:A3*2)"), ("E4", "SUMPRODUCT(A1:A3*2)")] {
        assert_eq!(saved(&again, a1), (None, text.to_string()), "{a1}");
    }
    assert!(!Package::open(&again).unwrap().has("xl/metadata.xml"), "nothing in it is a dynamic array");
}

/// A long formula is read to its end, and so are functions that stand deep in one another.
#[test]
fn a_long_ordinary_formula_takes_the_cell_of_its_row_too() {
    let sum = format!("A1:A3{}", "+0".repeat(2000));
    let names = format!("A4{}+SUM(A1:A3)", "+A4".repeat(700));
    let deep = format!("{}A1:A3{}", "IF(A4=0,(1+".repeat(40), "),0)".repeat(40));
    let cells = format!("<row r=\"4\"><c r=\"B4\"><f>{sum}</f></c><c r=\"C4\"><f>{names}</f></c><c r=\"D4\"><f>{deep}</f></c></row>");
    let (wb, _) = read_xlsx(&book(&cells)).unwrap();
    assert_eq!(formula(&wb, "B4"), format!("@{sum}"));
    assert_eq!(formula(&wb, "C4"), names);
    assert_eq!(formula(&wb, "D4"), deep.replace("A1:A3", "@A1:A3"));
    let again = write_xlsx(&wb).unwrap();
    assert_eq!([saved(&again, "B4"), saved(&again, "C4"), saved(&again, "D4")], [(None, sum), (None, names), (None, deep)]);
}

/// What stands where several matches or parts are given is one value in an ordinary formula.
#[test]
fn a_function_that_gives_several_values_is_marked_when_it_is_typed() {
    let cases = [
        ("TEXTSPLIT(\"a,b\",\",\")", "array B9: _xlfn.TEXTSPLIT(\"a,b\",\",\")"),
        ("REGEXEXTRACT(\"a1b2\",\"[0-9]\",1)", "array B9: _xlfn.REGEXEXTRACT(\"a1b2\",\"[0-9]\",1)"),
        ("LET(x,MUNIT(3),x)", "array B9: _xlfn.LET(_xlpm.x,_xlfn.MUNIT(3),_xlpm.x)"),
    ];
    for (typed, file) in cases {
        let mut wb = Workbook::new();
        let mut cell = kition_sheet_model::Cell::formula(Formula::new(typed));
        cell.value = Value::Number(0.0);
        wb.sheet_mut(0).unwrap().cells.set(at("B9"), cell);
        assert_eq!(saved(&write_xlsx(&wb).unwrap(), "B9"), (Some("1".into()), file.to_string()), "{typed}");
    }
}

#[test]
fn an_ordinary_formula_shows_the_first_of_several_values() {
    let cases = [
        ("_xlfn.MUNIT(3)", "@MUNIT(3)"),
        ("_xlfn.REGEXEXTRACT(\"a1b2\",\"[0-9]\",1)", "@REGEXEXTRACT(\"a1b2\",\"[0-9]\",1)"),
        ("_xlfn.REGEXEXTRACT(\"a1b2\",\"[0-9]\",0)", "REGEXEXTRACT(\"a1b2\",\"[0-9]\",0)"),
    ];
    for (file, here) in cases {
        let (wb, _) = read_xlsx(&book(&format!("<row r=\"4\"><c r=\"B4\"><f>{file}</f></c></row>"))).unwrap();
        assert_eq!(formula(&wb, "B4"), here);
        assert_eq!(saved(&write_xlsx(&wb).unwrap(), "B4"), (None, file.to_string()));
    }
}

#[test]
fn shared_ordinary_formulas_take_the_cell_of_their_own_row() {
    let cells = "<row r=\"4\"><c r=\"B4\"><f t=\"shared\" ref=\"B4:B5\" si=\"0\">A2:A4+1</f></c></row>\
        <row r=\"5\"><c r=\"B5\"><f t=\"shared\" si=\"0\"/></c></row>";
    let (wb, _) = read_xlsx(&book(cells)).unwrap();
    assert_eq!((formula(&wb, "B4"), formula(&wb, "B5")), ("@A2:A4+1".into(), "@A3:A5+1".into()));
    let again = write_xlsx(&wb).unwrap();
    assert_eq!((saved(&again, "B4"), saved(&again, "B5")), ((None, "A2:A4+1".into()), (None, "A3:A5+1".into())));
}

#[test]
fn a_formula_marked_as_a_dynamic_array_takes_every_cell() {
    let cells = "<row r=\"4\"><c r=\"B4\" cm=\"1\"><f t=\"array\" ref=\"B4:B6\">A1:A3*2</f><v>2</v></c>\
        <c r=\"C4\" cm=\"1\"><f t=\"array\" ref=\"C4\">SUM(A1:A3*2)</f><v>12</v></c>\
        <c r=\"D4\" cm=\"1\"><f t=\"array\" ref=\"D4\">SUMPRODUCT(_xlfn.SINGLE(A2:A4)*A1:A3)</f><v>0</v></c></row>";
    let (wb, _) = read_xlsx(&book(cells)).unwrap();
    assert_eq!(formula(&wb, "B4"), "A1:A3*2");
    assert_eq!(formula(&wb, "C4"), "SUM(A1:A3*2)");
    assert_eq!(formula(&wb, "D4"), "SUMPRODUCT(@A2:A4*A1:A3)");
    let again = write_xlsx(&wb).unwrap();
    let marked = |text: &str| (Some("1".to_string()), text.to_string());
    assert_eq!(saved(&again, "B4"), marked("array B4: A1:A3*2"));
    assert_eq!(saved(&again, "C4"), marked("array C4: SUM(A1:A3*2)"));
    // As an ordinary formula it would take every cell of both ranges, so the sign is in the file.
    assert_eq!(saved(&again, "D4"), marked("array D4: SUMPRODUCT(_xlfn.SINGLE(A2:A4)*A1:A3)"));
}

#[test]
fn a_formula_entered_over_a_range_is_neither() {
    let cells = "<row r=\"4\"><c r=\"B4\"><f t=\"array\" ref=\"B4:B6\">A1:A3*2</f><v>2</v></c></row>";
    let (wb, _) = read_xlsx(&book(cells)).unwrap();
    let f = wb.sheet(0).unwrap().cell(at("B4")).unwrap().formula.clone().unwrap();
    assert_eq!((f.text.as_str(), f.array), ("A1:A3*2", RangeRef::parse("B4:B6")));
    assert_eq!(saved(&write_xlsx(&wb).unwrap(), "B4"), (None, "array B4:B6: A1:A3*2".into()));
}

/// Typed here, a formula takes every cell; where every range has `@` the file has an ordinary one.
#[test]
fn what_is_typed_here_is_marked_where_an_ordinary_formula_would_say_another_thing() {
    let cases = [
        ("A1:A3*2", Some("1"), "array B9: A1:A3*2"),
        ("@A1:A3*2", None, "A1:A3*2"),
        ("@A1:A3*A1:A3", Some("1"), "array B9: _xlfn.SINGLE(A1:A3)*A1:A3"),
        ("SQRT(@A1:A3)", None, "SQRT(A1:A3)"),
        ("SUM(@A1:A3)", Some("1"), "array B9: SUM(_xlfn.SINGLE(A1:A3))"),
        ("@(A1:A3*2)", Some("1"), "array B9: _xlfn.SINGLE(A1:A3*2)"),
        ("@INDEX(A1:B3,1,1)", None, "INDEX(A1:B3,1,1)"),
        ("ABS(@$A:$A)", None, "ABS($A:$A)"),
    ];
    for (typed, mark, file) in cases {
        let mut wb = Workbook::new();
        let mut cell = kition_sheet_model::Cell::formula(Formula::new(typed));
        cell.value = Value::Number(0.0);
        wb.sheet_mut(0).unwrap().cells.set(at("B9"), cell);
        let bytes = write_xlsx(&wb).unwrap();
        assert_eq!(saved(&bytes, "B9"), (mark.map(Into::into), file.to_string()), "{typed}");
        // And it is read as what it was, but for a sign that says nothing.
        let read = formula(&read_xlsx(&bytes).unwrap().0, "B9");
        assert_eq!(read, if typed == "@INDEX(A1:B3,1,1)" { "INDEX(A1:B3,1,1)" } else { typed });
    }
}

/// A name of the workbook and a column of a table stand for ranges too, and the column's own formula
/// is read and written as its cells' is.
#[test]
fn names_and_table_columns_are_reduced_as_ranges_are() {
    let sheet = "<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>In</t></is></c><c r=\"B1\" t=\"inlineStr\"><is><t>Out</t></is></c></row>\
        <row r=\"2\"><c r=\"A2\"><v>2</v></c><c r=\"B2\"><f>T[In]*Rates</f><v>4</v></c></row>\
        <row r=\"3\"><c r=\"A3\"><v>3</v></c><c r=\"B3\"><f>T[In]*Rates</f><v>9</v></c></row></sheetData>\
        <tableParts count=\"1\"><tablePart r:id=\"rId1\"/></tableParts>";
    let table = r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="T" displayName="T" ref="A1:B3"><autoFilter ref="A1:B3"/><tableColumns count="2"><tableColumn id="1" name="In"/><tableColumn id="2" name="Out"><calculatedColumnFormula>T[In]*Rates</calculatedColumnFormula></tableColumn></tableColumns></table>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/></Relationships>"#;
    let names = "<definedNames><definedName name=\"Rates\">Data!$A$1:$A$3</definedName></definedNames>";
    let bytes = minimal(sheet, &[("xl/tables/table1.xml", table), ("xl/worksheets/_rels/sheet1.xml.rels", rels)], "", "");
    // The names stand after the sheets.
    let bytes = crate::tests::over::with(&bytes, &[("xl/workbook.xml", &|xml| xml.replace("</sheets>", &format!("</sheets>{names}")))]);
    let (wb, _) = read_xlsx(&bytes).unwrap();
    assert_eq!(formula(&wb, "B2"), "@T[In]*@Rates");
    assert_eq!(wb.sheet(0).unwrap().tables[0].columns[1].formula.as_deref(), Some("@T[In]*@Rates"));
    let again = write_xlsx(&wb).unwrap();
    assert_eq!((saved(&again, "B2"), saved(&again, "B3")), ((None, "T[In]*Rates".into()), (None, "T[In]*Rates".into())));
    let table = Package::open(&again).unwrap().read_xml("xl/tables/table1.xml").unwrap().unwrap();
    let column = table.child("tableColumns").unwrap().kids("tableColumn").nth(1).unwrap();
    assert_eq!(column.child("calculatedColumnFormula").unwrap().text, "T[In]*Rates");
}
