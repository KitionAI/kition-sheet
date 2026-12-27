//! Excel does not open a workbook whose cell, formula or validation passes one of its limits, so
//! an edit that would write one is refused. The limits are the ones Excel 16 holds a file to; its
//! characters are UTF-16 units.

use kition_sheet_core::CellRef;
use kition_sheet_engine::{DocState, Session};
use serde_json::{Value as Json, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

/// Runs a call that stays inside the limits.
fn takes(s: &mut Session, command: &str, params: Json) {
    s.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
}

/// Runs a call that passes a limit: refused with `why`, and the workbook stays as it was.
fn refuses(s: &mut Session, command: &str, params: Json, why: &str) {
    let before = s.doc().unwrap().wb.clone();
    let error = match s.execute(command, params) {
        Ok(_) => panic!("{command} was not refused: {why}"),
        Err(error) => error.to_string(),
    };
    assert!(error.contains(why), "{command}: {error}");
    assert!(*before == *s.doc().unwrap().wb, "{command} changed the workbook");
}

fn text(s: &Session, a1: &str) -> String {
    s.doc().unwrap().wb.active().unwrap().input_text(CellRef::parse(a1).unwrap())
}

const CELL: &str = "a cell holds at most 32767 characters";
const LITERAL: &str = "a text value in a formula holds at most 255 characters";
const NESTING: &str = "a formula nests at most 64 levels of functions";
const LENGTH: &str = "a formula holds at most 8192 characters";
const MESSAGE: &str = "a validation's titles and messages hold at most 255 characters each";
const LIST: &str = "a list typed into a rule holds at most 255 characters";

fn literal(n: usize) -> String {
    format!("=\"{}\"", "y".repeat(n))
}

/// `calls` IFs, one inside the other: `calls - 1` levels of nesting.
fn nested(calls: usize) -> String {
    format!("={}1{}", "IF(1,".repeat(calls), ")".repeat(calls))
}

#[test]
fn a_cell_takes_no_more_text_than_excel_opens() {
    let mut s = session();
    takes(&mut s, "cell.set", json!({"cell": "A1", "input": "x".repeat(32_767)}));
    refuses(&mut s, "cell.set", json!({"cell": "A2", "input": "x".repeat(32_768)}), CELL);
    refuses(&mut s, "range.setValues", json!({"range": "A2", "values": [["ok", "x".repeat(32_768)]]}), CELL);
    refuses(&mut s, "range.fill", json!({"range": "A2:A3", "input": "x".repeat(32_768)}), CELL);
    // Excel counts UTF-16 units: an emoji is two.
    takes(&mut s, "cell.set", json!({"cell": "B1", "input": "\u{1F600}".repeat(16_383)}));
    refuses(&mut s, "cell.set", json!({"cell": "B2", "input": "\u{1F600}".repeat(16_384)}), CELL);
    // Pasting and replacing fell back to plain text when a text could not be read.
    refuses(&mut s, "edit.paste", json!({"at": "C1", "text": "x".repeat(32_768)}), CELL);
    refuses(&mut s, "edit.replace", json!({"text": "x", "replacement": "xx", "all": true}), CELL);
    assert_eq!(text(&s, "A1").len(), 32_767);
}

/// A refusal names the place, the limit and what was given.
#[test]
fn a_refusal_names_the_place_the_limit_and_the_length() {
    let mut s = session();
    let long = |n: usize| "x".repeat(n);
    for (command, params, says) in [
        ("cell.set", json!({"cell": "B3", "input": long(40_000)}), format!("B3: {CELL}, not 40000")),
        ("cell.set", json!({"cell": "B3", "input": literal(300)}), format!("B3: {LITERAL}, not 300")),
        ("cell.set", json!({"cell": "B3", "input": nested(70)}), format!("B3: {NESTING}, not 69")),
        (
            "data.validation",
            json!({"range": "B1", "kind": "whole", "operator": "greaterThan", "value": 1, "errorTitle": long(300)}),
            format!("Sheet1: {MESSAGE}, not 300 in its error title"),
        ),
        (
            "data.validation",
            json!({"range": "B1", "kind": "list", "value": long(300)}),
            format!("Sheet1: {LIST}, not 300: put the entries in cells and give their range (\"=Lists!A1:A300\")"),
        ),
    ] {
        assert_eq!(s.execute(command, params).unwrap_err().to_string(), says);
    }
}

/// A fill writes one text to all its cells: it is refused at the first, before the workbook is
/// searched for each of them.
#[test]
fn a_fill_of_many_cells_is_refused_at_the_first() {
    let mut s = session();
    refuses(&mut s, "range.fill", json!({"range": "A1:A200000", "input": "x".repeat(32_768)}), &format!("A1: {CELL}"));
}

/// A conditional format keeps a formula that does not parse as it was given: its length counts too.
#[test]
fn a_rule_whose_formula_does_not_parse_is_held_to_the_length() {
    let mut s = session();
    let red = json!({"fill": {"color": {"rgb": "#FF0000"}}});
    let rule = |arguments: usize| json!({"range": "B1", "rule": {"kind": "expression", "formula": format!("=SUM({})", vec!["1"; arguments].join(",")), "style": red}});
    refuses(&mut s, "conditionalFormat.apply", rule(4_100), LENGTH);
}

#[test]
fn a_formula_takes_no_longer_text_value_than_excel_opens() {
    let mut s = session();
    takes(&mut s, "cell.set", json!({"cell": "A1", "input": literal(255)}));
    takes(&mut s, "cell.set", json!({"cell": "A2", "input": format!("=\"{}\"", "\"\"".repeat(255))}));
    refuses(&mut s, "cell.set", json!({"cell": "A3", "input": literal(256)}), LITERAL);
    refuses(&mut s, "cell.set", json!({"cell": "A3", "input": format!("=INDEX({{\"{}\"}},1)", "y".repeat(256))}), LITERAL);
    refuses(&mut s, "range.setValues", json!({"range": "A3", "values": [[literal(256)]]}), LITERAL);
    refuses(&mut s, "edit.paste", json!({"at": "A3", "text": literal(256)}), LITERAL);
    refuses(&mut s, "name.define", json!({"name": "long", "refersTo": literal(256)}), LITERAL);
    refuses(&mut s, "data.validation", json!({"range": "B1", "kind": "custom", "value": format!("=A1<>\"{}\"", "y".repeat(256))}), LITERAL);
    let red = json!({"fill": {"color": {"rgb": "#FF0000"}}});
    refuses(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "B1", "rule": {"kind": "expression", "formula": format!("=A1=\"{}\"", "y".repeat(256)), "style": red}}),
        LITERAL,
    );
    refuses(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "B1", "rule": {"kind": "containsText", "text": "y".repeat(256), "style": red}}),
        LITERAL,
    );
}

#[test]
fn a_formula_nests_no_deeper_than_excel_opens() {
    let mut s = session();
    takes(&mut s, "cell.set", json!({"cell": "A1", "input": nested(65)}));
    refuses(&mut s, "cell.set", json!({"cell": "A2", "input": nested(66)}), NESTING);
    refuses(&mut s, "name.define", json!({"name": "deep", "refersTo": nested(66)}), NESTING);
    // Parentheses and operators are no levels of their own.
    takes(&mut s, "cell.set", json!({"cell": "A3", "input": format!("={}1{}", "(".repeat(100), ")".repeat(100))}));
}

#[test]
fn a_formula_takes_no_more_characters_than_excel_opens() {
    let mut s = session();
    // `"aaa…"&"aaa…"`, of `length` characters after the `=`: 31 parts of 255, and one more.
    let joined = |length: usize| format!("={}&\"{}\"", vec![format!("\"{}\"", "a".repeat(253)); 31].join("&"), "a".repeat(length - 31 * 256 - 2));
    takes(&mut s, "cell.set", json!({"cell": "A3", "input": joined(8_192)}));
    refuses(&mut s, "cell.set", json!({"cell": "A4", "input": joined(8_193)}), LENGTH);
    // A file writes newer functions with a prefix (`_xlfn.`), and Excel counts it.
    let prefixed = |length: usize| format!("=CONCAT(\"a\")&{}", &joined(length - 12)[1..]);
    takes(&mut s, "cell.set", json!({"cell": "A4", "input": prefixed(8_186)}));
    refuses(&mut s, "cell.set", json!({"cell": "A5", "input": prefixed(8_187)}), LENGTH);
}

#[test]
fn a_validation_takes_no_longer_texts_than_excel_opens() {
    let mut s = session();
    let rule = |key: &str, n: usize| {
        let mut rule = json!({"range": "B1", "kind": "whole", "operator": "greaterThan", "value": 1});
        rule[key] = json!("e".repeat(n));
        rule
    };
    for key in ["inputTitle", "inputMessage", "errorTitle", "errorMessage"] {
        takes(&mut s, "data.validation", rule(key, 255));
        refuses(&mut s, "data.validation", rule(key, 256), MESSAGE);
    }
    let list = |n: usize| json!({"range": "B2", "kind": "list", "value": format!("\"{}\"", "a".repeat(n))});
    takes(&mut s, "data.validation", list(255));
    refuses(&mut s, "data.validation", list(256), LIST);
}

#[test]
fn a_refused_csv_field_leaves_no_sheet_behind() {
    let mut s = session();
    refuses(&mut s, "data.fromTextCsv", json!({"text": format!("a,b\n1,{}", "x".repeat(32_768))}), CELL);
    takes(&mut s, "data.fromTextCsv", json!({"text": format!("a,b\n1,{}", "x".repeat(32_767))}));
}

#[test]
fn a_refused_import_leaves_the_workbook_as_it_was() {
    let mut s = session();
    takes(&mut s, "cell.set", json!({"cell": "A1", "input": "kept"}));
    let (undo, journal) = (s.doc().unwrap().undo.len(), s.journal.len());
    // The KDM state follows the edits, so a sheet made and taken back must leave it usable.
    s.snapshot().unwrap();
    let csv = format!("a,b\n1,\"=\"\"{}\"\"\"\n", "y".repeat(256));
    refuses(&mut s, "data.fromTextCsv", json!({"text": csv}), LITERAL);
    let objects = json!([{"a": literal(256)}]).to_string();
    refuses(&mut s, "data.fromTextCsv", json!({"text": objects, "sheet": "Data"}), LITERAL);
    refuses(&mut s, "data.fromTextCsv", json!({"text": format!("a\n{}", nested(66).replace(',', ";"))}), "");
    assert_eq!((s.doc().unwrap().undo.len(), s.journal.len()), (undo, journal));
    let mut other = Session::new();
    other.open_snapshot(&s.snapshot().unwrap(), s.blobs().unwrap()).unwrap();
    assert_eq!(other.doc().unwrap().wb.sheets.len(), 1);
    takes(&mut s, "data.fromTextCsv", json!({"text": "a\n1", "sheet": "Data"}));
    assert_eq!(s.doc().unwrap().wb.sheets.len(), 2);
    takes(&mut s, "edit.undo", json!({}));
    takes(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s, "A1"), "");
}

#[test]
fn the_formulas_of_scale_bar_and_icon_thresholds_are_held_to_the_limits() {
    let mut s = session();
    let formula = |body: String| json!({"kind": "formula", "value": body});
    let long = |n: usize| format!("=LEN(\"{}\")", "y".repeat(n));
    let color = json!({"rgb": "#FF0000"});
    for (value, why) in [(long(256), LITERAL), (nested(66), NESTING)] {
        let rules = [
            json!({"kind": "colorScale", "stops": [{"threshold": formula(value.clone()), "color": color}, {"threshold": {"kind": "max"}, "color": color}]}),
            json!({"kind": "dataBar", "min": {"kind": "min"}, "max": formula(value.clone())}),
            json!({"kind": "iconSet", "set": "3Arrows", "thresholds": [{"kind": "percent", "value": 0}, formula(value.clone()), {"kind": "percent", "value": 0.67}]}),
        ];
        for rule in rules {
            refuses(&mut s, "conditionalFormat.apply", json!({"range": "C1", "rule": rule}), why);
        }
    }
    takes(&mut s, "conditionalFormat.apply", json!({"range": "C1", "rule": {"kind": "dataBar", "min": {"kind": "min"}, "max": formula(long(255))}}));
}

/// Without quotes, one word or number is still an entry typed into the list.
#[test]
fn a_typed_list_without_quotes_is_held_to_its_limit() {
    let mut s = session();
    let list = |value: String| json!({"range": "B2", "kind": "list", "value": value});
    takes(&mut s, "data.validation", list("a".repeat(255)));
    for value in ["a".repeat(256), "a".repeat(400), "1".repeat(400), "word ".repeat(80), "a,".repeat(200)] {
        refuses(&mut s, "data.validation", list(value), LIST);
    }
    takes(&mut s, "data.validation", list("=$A$1:$A$5".into()));
    // A formula that answers the entries is a formula, not a list typed in.
    takes(&mut s, "data.validation", list(format!("=OFFSET($A$1,0,0,{}5)", "1*".repeat(150))));
}

/// Sorting, or shifting cells, moves what the workbook holds past a limit without writing it.
#[test]
fn what_is_already_past_a_limit_can_be_moved() {
    let long = "x".repeat(32_768);
    let csv = format!("b,2\n{long},1\nc,3\n");
    let (mut wb, _) = kition_sheet_engine::io::open_bytes("Long.csv", csv.as_bytes()).unwrap();
    // And a formula as a file may bring it, which a sort rewrites for its new row.
    let formula = kition_sheet_engine::model::Formula::from_expr(kition_sheet_formula::parse(&format!("B2&\"{}\"", "y".repeat(256))).unwrap());
    let cell = kition_sheet_engine::model::Cell { formula: Some(std::sync::Arc::new(formula)), ..Default::default() };
    wb.sheet_mut(0).unwrap().set_cell(CellRef::new(1, 2), cell);
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Long.csv".into()));
    takes(&mut s, "data.sort", json!({"range": "A1:C3", "keys": [{"column": "B"}], "header": false}));
    assert_eq!(text(&s, "A1"), long);
    assert!(text(&s, "C1").starts_with("=B1&"), "{}", text(&s, "C1"));
    // Sorted to a row where its reference leaves the sheet.
    let mut up = Session::new();
    let (mut wb, _) = kition_sheet_engine::io::open_bytes("Up.csv", b"b,\na,\nc,\n").unwrap();
    let formula = kition_sheet_engine::model::Formula::from_expr(kition_sheet_formula::parse(&format!("A1&\"{}\"", "y".repeat(256))).unwrap());
    let cell = kition_sheet_engine::model::Cell { formula: Some(std::sync::Arc::new(formula)), ..Default::default() };
    wb.sheet_mut(0).unwrap().set_cell(CellRef::new(1, 1), cell);
    up.add_document(DocState::new(wb, None, "Up.csv".into()));
    takes(&mut up, "data.sort", json!({"range": "A1:B3", "keys": [{"column": "A"}], "header": false}));
    assert!(text(&up, "B1").starts_with("=#REF!&"), "{}", text(&up, "B1"));
    takes(&mut s, "cell.insert", json!({"range": "A1", "shift": "down"}));
    assert_eq!(text(&s, "A2"), long);
    // The formula moves and the cell it names does not.
    takes(&mut s, "cell.insert", json!({"range": "C1", "shift": "down"}));
    assert!(text(&s, "C2").starts_with("=B1&"), "{}", text(&s, "C2"));
    // A second cell of it is writing it.
    refuses(&mut s, "range.fill", json!({"range": "D1:D2", "input": long}), CELL);
    refuses(&mut s, "edit.fillDown", json!({"range": "A2:A3"}), CELL);
}

/// What a workbook already holds past a limit stays editable where the edit does not write it.
#[test]
fn content_that_is_already_there_does_not_block_other_edits() {
    let mut s = session();
    let csv = format!("{}\n", "x".repeat(32_768));
    let (wb, _) = kition_sheet_engine::io::open_bytes("Long.csv", csv.as_bytes()).unwrap();
    s.add_document(DocState::new(wb, None, "Long.csv".into()));
    assert_eq!(text(&s, "A1").len(), 32_768);
    takes(&mut s, "format.bold", json!({"range": "A1", "bold": true}));
    takes(&mut s, "cell.set", json!({"cell": "B1", "input": "1"}));
}

/// A workbook as an opened file brings it: content past a limit set straight on the model. It has
/// a cell formula, a name, a validation and a conditional format past one, all reading A5 of
/// Sheet1, and data.
fn opened_over_limit() -> Session {
    let mut s = session();
    takes(&mut s, "range.setValues", json!({"range": "A1", "values": [[1], [2], [3], [4], [5]]}));
    takes(&mut s, "data.validation", json!({"range": "C10", "kind": "custom", "value": "=A5>0"}));
    takes(&mut s, "conditionalFormat.apply", json!({"range": "D10", "rule": {"kind": "expression", "formula": "=A5>0", "preset": "redText"}}));
    takes(&mut s, "sheet.insert", json!({"name": "Spare"}));
    takes(&mut s, "sheet.activate", json!({"sheet": "Sheet1"}));
    let mut wb = (*s.doc().unwrap().wb).clone();
    let long = "y".repeat(300);
    let at = wb.sheet_index("Sheet1").unwrap();
    let sheet = wb.sheet_mut(at).unwrap();
    sheet.validations[0].f1 = format!("A5<>\"{long}\"");
    let kition_sheet_engine::model::CfRule::Expression { formula, .. } = &mut sheet.cond_formats[0].rule else { panic!("not an expression") };
    *formula = format!("A5<>\"{long}\"");
    wb.names.push(kition_sheet_engine::model::DefinedName {
        name: "long".into(),
        scope: None,
        formula: format!("Sheet1!$A$5&\"{long}\""),
        comment: String::new(),
        hidden: false,
    });
    let formula = kition_sheet_formula::parse(&format!("A5&\"{long}\"")).unwrap();
    let formula = Some(std::sync::Arc::new(kition_sheet_engine::model::Formula::from_expr(formula)));
    wb.sheet_mut(at).unwrap().set_cell(CellRef::new(0, 4), kition_sheet_engine::model::Cell { formula, ..Default::default() });
    wb.active_sheet = at;
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Long.xlsx".into()));
    s
}

/// Rows, columns, cells and sheets rewrite the references of what is already past a limit; that
/// enters nothing.
#[test]
fn what_is_already_past_a_limit_does_not_block_row_column_or_sheet_edits() {
    for (command, params) in [
        ("row.insert", json!({"rows": "2"})),
        ("row.delete", json!({"rows": "3"})),
        // The row the rules read: their references become #REF!.
        ("row.delete", json!({"rows": "5"})),
        ("column.insert", json!({"cols": "A"})),
        ("column.delete", json!({"cols": "A"})),
        ("cell.insert", json!({"range": "A1", "shift": "down"})),
        ("cell.delete", json!({"range": "A1", "shift": "up"})),
        ("cell.delete", json!({"range": "A5", "shift": "up"})),
        ("sheet.rename", json!({"name": "Renamed sheet"})),
        ("sheet.move", json!({"to": 0, "copy": true})),
        ("sheet.delete", json!({"sheet": "Spare"})),
        ("edit.moveCells", json!({"from": "A5", "to": "B7"})),
        // The formula past the limit itself.
        ("edit.moveCells", json!({"from": "E1", "to": "F3"})),
        ("edit.moveCells", json!({"from": "A5", "to": "A2", "insert": "down"})),
    ] {
        let mut s = opened_over_limit();
        takes(&mut s, command, params.clone());
        takes(&mut s, "cell.set", json!({"cell": "F1", "input": "1"}));
    }
    let mut s = opened_over_limit();
    takes(&mut s, "edit.cut", json!({"range": "A5"}));
    takes(&mut s, "edit.paste", json!({"at": "B7"}));
    // Deleting the sheet they read turns their references into #REF!.
    let mut s = opened_over_limit();
    takes(&mut s, "sheet.delete", json!({"sheet": "Sheet1"}));
}

/// A formula of `length` characters after the `=`, reading `cell`.
fn reading(cell: &str, length: usize) -> String {
    let parts = vec![format!("\"{}\"", "a".repeat(253)); 31].join("&");
    let fixed = cell.len() + parts.len() + 4;
    format!("={cell}&{parts}&\"{}\"", "a".repeat(length - fixed))
}

/// A row insert or a rename can lengthen a formula that was inside the limit: that is not refused.
/// Entering the longer formula is.
#[test]
fn a_formula_at_the_limit_does_not_block_the_edit_that_lengthens_it() {
    let at_limit = |s: &mut Session| {
        takes(s, "data.validation", json!({"range": "B1", "kind": "custom", "value": reading("A9", 8_192)}));
        takes(
            s,
            "conditionalFormat.apply",
            json!({"range": "C1", "rule": {"kind": "expression", "formula": reading("A9", 8_192), "preset": "redText"}}),
        );
        takes(s, "name.define", json!({"name": "long", "refersTo": reading("Sheet1!$A$9", 8_192)}));
    };
    let mut s = session();
    at_limit(&mut s);
    // Another rule of the same shape is a new one.
    refuses(&mut s, "data.validation", json!({"range": "D1", "kind": "custom", "value": reading("A10", 8_193)}), LENGTH);
    refuses(&mut s, "name.define", json!({"name": "other", "refersTo": reading("Sheet1!$A$10", 8_193)}), LENGTH);
    takes(&mut s, "row.insert", json!({"rows": "5"}));
    assert_eq!(s.doc().unwrap().wb.active().unwrap().validations[0].f1.len(), 8_193);
    refuses(&mut s, "data.validation", json!({"range": "D1", "kind": "custom", "value": reading("A100", 8_194)}), LENGTH);
    let mut s = session();
    at_limit(&mut s);
    takes(&mut s, "sheet.rename", json!({"name": "A much longer name"}));
}

#[test]
fn a_refused_import_keeps_undo_and_redo() {
    let mut s = session();
    takes(&mut s, "cell.set", json!({"cell": "A1", "input": "one"}));
    takes(&mut s, "cell.set", json!({"cell": "A2", "input": "two"}));
    takes(&mut s, "edit.undo", json!({}));
    let steps = |s: &Session| (s.doc().unwrap().undo.len(), s.doc().unwrap().redo.len());
    assert_eq!(steps(&s), (1, 1));
    for text in [format!("a\n{}", "x".repeat(32_768)), format!("a\n\"=\"\"{}\"\"\"\n", "y".repeat(256))] {
        refuses(&mut s, "data.fromTextCsv", json!({"text": text}), "at most");
        assert_eq!(steps(&s), (1, 1));
    }
    takes(&mut s, "edit.redo", json!({}));
    assert_eq!(text(&s, "A2"), "two");
    takes(&mut s, "edit.undo", json!({}));
    takes(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s, "A1"), "");
}

/// Inserting copied cells and subtotals take several steps: a refusal leaves none of them behind.
#[test]
fn a_refusal_part_way_through_a_command_changes_nothing() {
    let csv = format!("{},1\nb,2\n", "x".repeat(32_768));
    let (wb, _) = kition_sheet_engine::io::open_bytes("Long.csv", csv.as_bytes()).unwrap();
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Long.csv".into()));
    takes(&mut s, "cell.set", json!({"cell": "D1", "input": "1"}));
    takes(&mut s, "edit.undo", json!({}));
    for params in
        [json!({"from": "A1", "to": "A2", "copy": true, "insert": "down"}), json!({"from": "1:1", "to": "A3", "copy": true, "insert": "down"})]
    {
        refuses(&mut s, "edit.moveCells", params, CELL);
        assert_eq!((s.doc().unwrap().undo.len(), s.doc().unwrap().redo.len()), (0, 1));
    }
    takes(&mut s, "edit.moveCells", json!({"from": "A2:B2", "to": "A1", "copy": true, "insert": "down"}));
    assert_eq!(text(&s, "A1"), "b");

    // A group whose total row would hold more than a cell takes.
    let mut s = session();
    takes(&mut s, "range.setValues", json!({"range": "A1", "values": [["g", "n"], ["x".repeat(32_767), 1], ["b", 2]]}));
    refuses(&mut s, "data.subtotal", json!({"range": "A1:B3", "groupBy": "A", "columns": ["B"]}), CELL);
}
