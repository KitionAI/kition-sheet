//! A word a command does not know is refused with the words it takes, a value of the wrong form
//! with the right form, and nothing is written; a command that makes something answers its id.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "A1", "values": [["n", "m"], [3, 1], [1, 2], [2, 3]]})).unwrap();
    s
}

/// Refused, naming the parameter and listing what it takes; the workbook is unchanged.
fn refused(s: &mut Session, command: &str, params: Json, says: &[&str]) {
    let before = s.doc().unwrap().wb.clone();
    let error = s.execute(command, params.clone()).err().unwrap_or_else(|| panic!("{command} {params} was taken")).to_string();
    for words in says {
        assert!(error.contains(words), "{command} {params}: `{error}` does not say `{words}`");
    }
    assert!(std::sync::Arc::ptr_eq(&before, &s.doc().unwrap().wb), "{command} {params} wrote");
}

#[test]
fn an_unknown_word_is_refused_with_the_words_it_takes() {
    let mut s = session();
    s.execute("chart.insert", json!({"range": "A1:B4"})).unwrap();
    s.execute("table.insert", json!({"range": "A1:B4", "name": "T"})).unwrap();
    refused(
        &mut s,
        "format.underline",
        json!({"range": "A2", "style": "wavy"}),
        &["`style`", "single, double, singleAccounting, doubleAccounting or none"],
    );
    refused(&mut s, "format.borders", json!({"range": "A2", "preset": "around"}), &["`preset`", "outside"]);
    refused(&mut s, "format.borders", json!({"range": "A2", "style": "bold"}), &["`style`", "thin", "mediumDashDot"]);
    refused(&mut s, "format.borders", json!({"range": "A2", "color": "reddish"}), &["`color`", r##"{"rgb": "#RRGGBB"}"##]);
    refused(&mut s, "format.orientation", json!({"range": "A2", "angle": "diagonal"}), &["`angle`", "-90 to 90", "vertical"]);
    refused(&mut s, "cell.insert", json!({"range": "A2", "shift": "entireRow"}), &["`shift`", "right, down, row or column"]);
    refused(&mut s, "page.orientation", json!({"orientation": "wide"}), &["portrait or landscape"]);
    refused(&mut s, "page.size", json!({"paper": "Foolscap"}), &["`paper`", "a4"]);
    refused(&mut s, "page.margins", json!({"preset": "tight"}), &["normal, wide or narrow"]);
    refused(&mut s, "formula.calculationOptions", json!({"mode": "auto"}), &["automatic, automaticExceptTables or manual"]);
    refused(
        &mut s,
        "data.sort",
        json!({"range": "A1:B4", "header": true, "keys": [{"column": "A", "order": "descending"}]}),
        &["`order`", "asc or desc"],
    );
    refused(&mut s, "data.sort", json!({"range": "A1:B4", "header": true, "keys": [{"order": "desc"}]}), &["\"column\": \"B\""]);
    refused(&mut s, "edit.autoFill", json!({"source": "A2", "target": "A2:A9", "mode": "linear"}), &["series, extend, copy, formats or values"]);
    refused(&mut s, "chart.set", json!({"legend": "outside"}), &["none, top, left, right or bottom"]);
    refused(&mut s, "chart.set", json!({"chart": "first", "legend": "top"}), &["`chart`", "such as 3"]);
    refused(&mut s, "chart.addElement", json!({"element": "trendline"}), &["title, legend, dataLabels, gridlines, axisTitles or smooth"]);
    refused(&mut s, "chart.quickLayout", json!({"layout": 9}), &["1 to 6"]);
    refused(&mut s, "table.totalFunction", json!({"table": "T", "column": "n", "function": "median"}), &["`function`", "countNums"]);
    refused(&mut s, "table.totalFunction", json!({"table": "T", "column": "z", "function": "sum"}), &["no column `z`", "n, m"]);
    refused(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "A2:A4", "rule": {"kind": "cellValue", "operator": "greater", "value": 1}}),
        &["greaterThan"],
    );
    refused(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "A2:A4", "rule": {"kind": "cellValue", "value": 1, "preset": "greenFill"}}),
        &["`preset`", "greenFillDarkGreenText"],
    );
    refused(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "A2:A4", "rule": {"kind": "timePeriod", "period": "lastYear"}}),
        &["`period`", "last7Days"],
    );
    refused(&mut s, "conditionalFormat.apply", json!({"range": "A2:A4", "rule": {"kind": "dataBar", "min": {"kind": "lowest"}}}), &["min or max"]);
    refused(&mut s, "data.validation", json!({"range": "C2", "kind": "whole", "operator": "greater", "value": "1"}), &["greaterThan"]);
}

#[test]
fn a_command_that_makes_something_answers_its_id() {
    let mut s = session();
    let table = s.execute("table.insert", json!({"range": "A1:B4", "name": "T"})).unwrap();
    assert!(table["id"].is_u64(), "{table}");
    let rule = s.execute("conditionalFormat.apply", json!({"range": "A2:A4", "rule": {"kind": "cellValue", "value": 1}})).unwrap();
    assert_eq!(rule["index"], json!(0), "{rule}");
    s.execute("comment.add", json!({"cell": "B2", "body": "First"})).unwrap();
    let reply = s.execute("comment.reply", json!({"cell": "B2", "body": "Second"})).unwrap();
    let listed = s.execute("comment.list", json!({})).unwrap();
    assert_eq!((&listed[0]["id"], &listed[0]["comments"][1]["id"]), (&reply["id"], &reply["comment"]), "{reply} {listed}");
    assert!(reply["id"].as_str().is_some_and(|id| id.starts_with("thread:")), "{reply}");
    assert!(reply["comment"].as_str().is_some_and(|id| id.starts_with("comment:")), "{reply}");
    let copy = s.execute("sheet.move", json!({"sheet": "Sheet1", "copy": true, "to": 1})).unwrap();
    assert!(copy["id"].is_u64(), "{copy}");
}

#[test]
fn a_wrong_form_or_an_old_word_is_refused_too() {
    let mut s = session();
    s.execute("chart.insert", json!({"range": "A1:B4"})).unwrap();
    refused(&mut s, "format.numberFormat", json!({"range": "A2", "preset": "Short Date"}), &["`preset`", "shortDate"]);
    refused(&mut s, "format.numberFormat", json!({"range": "A2", "preset": "number", "code": "0.0"}), &["not both"]);
    refused(&mut s, "arrange.align", json!({"ids": [1, 2], "vertical": "middle"}), &["`vertical`", "top, center or bottom"]);
    refused(&mut s, "arrange.align", json!({"ids": [1, 2]}), &["`horizontal`", "`vertical`"]);
    refused(&mut s, "chart.insert", json!({"range": "A1:B4", "kind": "pie", "subtype": "stacked"}), &["leave `subtype` out"]);
    refused(&mut s, "chart.set", json!({"kind": "column", "subtype": "3d"}), &["clustered, stacked, stacked100"]);
    refused(&mut s, "sheet.tabColor", json!({"color": "teal-ish"}), &["`color`", "#C00000"]);
    refused(&mut s, "page.printTitles", json!({"rows": "top"}), &["`rows`", "1:2"]);
    refused(&mut s, "link.insert", json!({"cell": "B", "target": "https://example.org"}), &["`cell`", "B3"]);
    refused(&mut s, "shape.insert", json!({"at": "here"}), &["`at`", "B3"]);
    refused(&mut s, "data.group", json!({"rows": "two"}), &["`rows`", "3:5"]);
    s.execute("pivot.insert", json!({"source": "A1:B4", "rows": ["n"], "values": ["m"]})).unwrap();
    refused(&mut s, "pivot.sort", json!({"field": "n", "order": "ascending"}), &["asc, desc or none"]);
    refused(&mut s, "pivot.valueSettings", json!({"field": "Sum of m", "function": "avg"}), &["`function`", "average"]);
    refused(&mut s, "pivot.addField", json!({"field": "m", "area": "data"}), &["rows, columns, values or filters"]);
    refused(&mut s, "pivot.grandTotals", json!({"mode": "cols"}), &["off, on, rows or columns"]);
}

#[test]
fn makers_answer_what_names_their_object_and_take_the_sheet_they_make_it_on() {
    let mut s = session();
    s.execute("sheet.insert", json!({"name": "Two"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    let spark = s.execute("sparkline.insert", json!({"range": "Sheet1!A2:B2", "location": "C2", "sheet": "Two"})).unwrap();
    assert_eq!(spark, json!({"id": "Two!C2", "location": "C2"}));
    assert_eq!(s.doc().unwrap().wb.sheet(1).unwrap().sparklines.len(), 1, "on the sheet named");
    let link = s.execute("link.insert", json!({"cell": "Two!D4", "target": "https://example.org"})).unwrap();
    assert_eq!(link, json!({"id": "Two!D4", "cell": "D4"}));
    // Spaces around an address are not its own, but one that does not break is.
    s.execute("link.insert", json!({"cell": "Two!D5", "target": " file:///tmp/Rent\u{a0} "})).unwrap();
    let at = kition_sheet_core::CellRef::parse("D5").unwrap();
    assert_eq!(s.doc().unwrap().wb.sheet(1).unwrap().hyperlinks[&at].target, "file:///tmp/Rent\u{a0}");
    let rule =
        s.execute("data.validation", json!({"range": "E2:E5", "kind": "whole", "operator": "between", "value": "1", "secondValue": "9"})).unwrap();
    assert_eq!(rule, json!({"index": 0, "range": "E2:E5"}));
    let boxes = s.execute("checkbox.insert", json!({"range": "F2:F3"})).unwrap();
    assert_eq!(boxes, json!({"ids": ["Sheet1!F2:F3"]}));
    let group = s.execute("data.group", json!({"rows": "3:5", "sheet": "Two"})).unwrap();
    assert_eq!(group, json!({"id": "Two!3:5", "rows": "3:5"}));
    let name = s.execute("name.define", json!({"name": "Rate", "refersTo": "=0.07", "scope": "Two"})).unwrap();
    assert_eq!(name["id"], json!("Two!Rate"));
    let imported = s.execute("data.fromTextCsv", json!({"text": "a,b\n1,2", "sheet": "Imported"})).unwrap();
    assert!(imported["id"].is_u64() && imported["table"].is_u64(), "{imported}");
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    let shape = s.execute("shape.insert", json!({"kind": "ellipse", "at": "B2", "sheet": "Two"})).unwrap();
    let two_at = |s: &Session| s.doc().unwrap().wb.sheet_index("Two").unwrap();
    let two = s.doc().unwrap().wb.sheet(two_at(&s)).unwrap().clone();
    assert!(two.shapes.iter().any(|x| json!(x.id) == shape["id"]), "the shape is on Two: {shape}");
    let text = s.execute("artText.insert", json!({"at": "Two!C3", "text": "Hi"})).unwrap();
    assert!(s.doc().unwrap().wb.sheet(two_at(&s)).unwrap().shapes.iter().any(|x| x.id.to_string() == text["id"].as_str().unwrap_or("")), "{text}");
    s.execute("ink.stroke", json!({"points": [[10, 10], [40, 20]], "sheet": "Two"})).unwrap();
    assert!(s.doc().unwrap().wb.sheet(two_at(&s)).unwrap().shapes.len() >= 3);
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "Sheet1", "no maker moved to another sheet");
}
