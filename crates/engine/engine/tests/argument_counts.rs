//! A function called with a number of arguments it does not take is refused as it is entered, as
//! Excel refuses it: Excel cannot open a workbook that holds such a formula.

use kition_sheet_engine::Session;
use kition_sheet_engine::core::CellRef;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1:C3", "values": [[1, 1, 1], [2, 1, 1], [3, 1, 1]]})).unwrap();
    s
}

/// Runs `command` and expects it refused, saying `says`, with the workbook as it was.
fn refused(s: &mut Session, command: &str, params: Value, says: &str) {
    let before = (*s.doc().unwrap().wb).clone();
    let error = s.execute(command, params.clone()).expect_err(&format!("{command} {params} was not refused")).to_string();
    assert!(error.contains(says), "{command} {params}: {error}");
    assert_eq!(*s.doc().unwrap().wb, before, "{command} {params} changed the workbook before it was refused");
}

#[test]
fn a_formula_with_a_wrong_argument_count_is_refused() {
    let mut s = session();
    for (formula, says) in [
        ("=ROUND(2.5,0,1)", "ROUND takes 2 arguments, not 3"),
        ("=IF(1,2,3,4)", "IF takes 1 to 3 arguments, not 4"),
        ("=IF()", "IF takes 1 to 3 arguments, not 0"),
        ("=LEFT(\"a\",1,2)", "LEFT takes 1 to 2 arguments, not 3"),
        ("=SUM()", "SUM takes at least 1 argument, not 0"),
        ("=LEN(\"a\",\"b\")", "LEN takes 1 argument, not 2"),
        ("=PI(1)", "PI takes no arguments, not 1"),
        ("=INDEX(A1:B2)", "INDEX takes 2 to 4 arguments, not 1"),
        ("=SUMIFS(A1:A3,B1:B3)", "SUMIFS takes at least 3 arguments, not 2"),
        ("=AVERAGE()", "AVERAGE takes at least 1 argument"),
        ("=NOT()", "NOT takes 1 argument, not 0"),
        ("=CONCAT()", "CONCAT takes at least 1 argument"),
        ("=SUMIF(A1:A3,1,B1:B3,2)", "SUMIF takes 2 to 3 arguments, not 4"),
        ("=MIN()", "MIN takes at least 1 argument"),
        ("=ACCRINTM(1,2,3)", "ACCRINTM takes 4 to 5 arguments, not 3"),
        ("=OFFSET(A1,1)", "OFFSET takes 3 to 5 arguments, not 2"),
        ("=TEXT(1)", "TEXT takes 2 arguments, not 1"),
        ("=ROW(A1,A2)", "ROW takes 0 to 1 arguments, not 2"),
        // Criteria, tests and names come in pairs.
        ("=SUMIFS(A1:A3,B1:B3,1,C1:C3)", "SUMIFS takes its arguments in pairs"),
        ("=COUNTIFS(A1:A3,1,B1:B3)", "COUNTIFS takes its arguments in pairs"),
        ("=AVERAGEIFS(A1:A3,B1:B3,1,C1:C3)", "AVERAGEIFS takes its arguments in pairs"),
        ("=MAXIFS(A1:A3,B1:B3,1,C1:C3)", "MAXIFS takes its arguments in pairs"),
        ("=MINIFS(A1:A3,B1:B3,1,C1:C3)", "MINIFS takes its arguments in pairs"),
        ("=IFS(1,2,3)", "IFS takes its arguments in pairs"),
        ("=SORTBY(A1:A3,B1:B3,1,C1:C3)", "SORTBY takes its arguments in pairs"),
        ("=LET(x,1,y,2)", "LET takes its arguments in pairs"),
        // A name that LET gives is what it was given, and only inside that LET.
        ("=LET(sum,LAMBDA(x,x*2),sum(3))+SUM()", "SUM takes at least 1 argument, not 0"),
        ("=LET(sum,SUM(),sum)", "SUM takes at least 1 argument, not 0"),
        ("=IF(sum,SUM())", "SUM takes at least 1 argument, not 0"),
        // Inside another call, and after the closing parentheses that are added.
        ("=SUM(1,ROUND(2))", "ROUND takes 2 arguments, not 1"),
        ("=ABS(1,2", "ABS takes 1 argument, not 2"),
    ] {
        refused(&mut s, "range.setValues", json!({"range": "E1", "values": [[formula]]}), says);
        refused(&mut s, "cell.set", json!({"cell": "E1", "input": formula}), "There's a problem with this formula: ");
    }
}

#[test]
fn formulas_excel_takes_are_still_entered() {
    let mut s = session();
    for formula in [
        "=ROUND(2.5,0)",
        "=ROUND(,)",
        "=IF(1,)",
        "=IF(TRUE)",
        "=LET(sum,LAMBDA(x,x*2),sum(3))+SUM(1)",
        "=SUM(,)",
        "=PI()",
        "=ROW()",
        "=SUMIFS(A1:A3,B1:B3,1)",
        "=COUNTIFS(A1:A3,1)",
        "=SORTBY(A1:A3,B1:B3)",
        "=OFFSET(A1,1,0)",
        "=LET(x,1,x+1)",
        "=LAMBDA(x,x)(1)",
        // A LET name is what it was given, also when a function has the same name.
        "=LET(t,LAMBDA(a,b,a+b),t(1,2))",
        "=NOSUCHFUNCTION()",
    ] {
        s.execute("cell.set", json!({"cell": "E1", "input": formula})).unwrap_or_else(|e| panic!("{formula}: {e}"));
        assert!(s.doc().unwrap().wb.sheet(0).unwrap().cell(CellRef::new(0, 4)).unwrap().formula.is_some(), "{formula}");
    }
}

/// Names, validation rules and conditional formats hold formulas Excel reads too.
#[test]
fn a_wrong_argument_count_is_refused_wherever_a_formula_is_entered() {
    let mut s = session();
    let says = "ROUND takes 2 arguments, not 3";
    refused(&mut s, "name.define", json!({"name": "Total", "refersTo": "=ROUND(Sheet1!$A$1,0,1)"}), says);
    refused(&mut s, "data.validation", json!({"range": "E1", "kind": "custom", "value": "=ROUND(A1,0,1)>0"}), says);
    refused(&mut s, "data.validation", json!({"range": "E1", "kind": "whole", "operator": "equal", "value": "=ROUND(A1,0,1)"}), says);
    refused(&mut s, "data.validation", json!({"range": "E1", "kind": "custom", "value": "=A1>0", "secondValue": "=ROUND(A1,0,1)"}), says);
    for rule in [
        json!({"kind": "expression", "formula": "=ROUND(A1,0,1)>0"}),
        json!({"kind": "cellValue", "value": "=ROUND(A1,0,1)"}),
        json!({"kind": "cellValue", "operator": "between", "value": 1, "secondValue": "=ROUND(A1,0,1)"}),
    ] {
        refused(&mut s, "conditionalFormat.apply", json!({"range": "A1:A3", "rule": rule}), says);
    }
}

/// Text to Columns keeps a piece it can't enter as text.
#[test]
fn text_to_columns_keeps_a_formula_it_cannot_enter_as_text() {
    let mut s = session();
    s.execute("cell.set", json!({"cell": "E1", "input": "'x;=PI(1)"})).unwrap();
    s.execute("data.textToColumns", json!({"range": "E1", "delimiters": [";"]})).unwrap();
    let sheet = s.doc().unwrap().wb.sheet(0).unwrap();
    assert_eq!(sheet.value(CellRef::new(0, 5)).display(), "=PI(1)");
}

/// Text to Columns, a paste and Replace keep a formula they can't enter as text, in the formats the
/// cell has.
#[test]
fn a_formula_kept_as_text_has_the_formats_of_its_cell() {
    let mut s = session();
    s.execute("cell.set", json!({"cell": "E1", "input": "'x;=PI(1)"})).unwrap();
    s.execute("cell.set", json!({"cell": "F3", "input": "'=PI(2"})).unwrap();
    s.execute("format.set", json!({"range": "F1:F3", "style": {"font": {"bold": true}}})).unwrap();
    s.execute("data.textToColumns", json!({"range": "E1", "delimiters": [";"]})).unwrap();
    s.execute("edit.paste", json!({"at": "F2", "text": "=PI(1)"})).unwrap();
    s.execute("edit.replace", json!({"text": "PI(2", "replacement": "PI(1)", "all": true})).unwrap();
    let wb = &s.doc().unwrap().wb;
    let sheet = wb.sheet(0).unwrap();
    for row in 0..3 {
        let at = CellRef::new(row, 5);
        assert_eq!(sheet.value(at).display(), "=PI(1)", "{}", at.a1());
        assert!(wb.styles.get(sheet.style_id(at)).font.bold, "{}", at.a1());
    }
}

/// A file with a formula that is refused imports nothing: no sheet, no undo step and no command in
/// the journal is left behind.
#[test]
fn a_refused_import_leaves_no_sheet() {
    let mut s = session();
    let steps = |s: &Session| (s.doc().unwrap().wb.sheets.len(), s.doc().unwrap().undo.len(), s.journal.len());
    let before = steps(&s);
    for text in ["Name,Total\nabc,=SUM()", "Name,Total\nabc,-ROUND(1)"] {
        refused(&mut s, "data.fromTextCsv", json!({"text": text}), "There's a problem with this formula: ");
        assert_eq!(steps(&s), before, "{text}");
    }
    s.execute("data.fromTextCsv", json!({"text": "Name,Total\nabc,=SUM(1)"})).unwrap();
    assert_eq!(s.doc().unwrap().wb.sheets.len(), 2);
}
