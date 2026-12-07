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
    refused(&mut s, "format.borders", json!({"range": "A2", "color": "reddish"}), &["`color`", "#00B050"]);
    refused(&mut s, "format.orientation", json!({"range": "A2", "angle": "diagonal"}), &["`angle`", "-90 to 90", "vertical"]);
    refused(&mut s, "cell.insert", json!({"range": "A2", "shift": "entireRow"}), &["`shift`", "right, down, row or column"]);
    refused(&mut s, "page.orientation", json!({"orientation": "wide"}), &["portrait or landscape"]);
    refused(&mut s, "page.size", json!({"paper": "Foolscap"}), &["`paper`", "A4"]);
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
        json!({"range": "A2:A4", "rule": {"kind": "cellIs", "operator": "greater", "value": 1}}),
        &["greaterThan"],
    );
    refused(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "A2:A4", "rule": {"kind": "cellIs", "value": 1, "preset": "greenFill"}}),
        &["`preset`", "greenFillDarkGreenText"],
    );
    refused(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "A2:A4", "rule": {"kind": "timePeriod", "period": "lastYear"}}),
        &["`period`", "last7Days"],
    );
    refused(&mut s, "conditionalFormat.apply", json!({"range": "A2:A4", "rule": {"kind": "dataBar", "min": {"kind": "lowest"}}}), &["min or max"]);
    refused(&mut s, "data.validation", json!({"range": "C2", "kind": "whole", "operator": "greater", "formula1": "1"}), &["greaterThan"]);
}

#[test]
fn a_command_that_makes_something_answers_its_id() {
    let mut s = session();
    let table = s.execute("table.insert", json!({"range": "A1:B4", "name": "T"})).unwrap();
    assert!(table["id"].is_u64(), "{table}");
    let rule = s.execute("conditionalFormat.apply", json!({"range": "A2:A4", "rule": {"kind": "cellIs", "value": 1}})).unwrap();
    assert_eq!(rule["index"], json!(0), "{rule}");
    s.execute("comment.add", json!({"cell": "B2", "body": "First"})).unwrap();
    let reply = s.execute("comment.reply", json!({"cell": "B2", "body": "Second"})).unwrap();
    assert_eq!(reply, json!({"id": "Sheet1!B2", "comment": "1"}));
    let listed = s.execute("comment.list", json!({})).unwrap();
    assert_eq!(listed[0]["comments"][1]["id"], reply["comment"], "{listed}");
    let copy = s.execute("sheet.move", json!({"sheet": "Sheet1", "copy": true, "to": 1})).unwrap();
    assert!(copy["id"].is_u64(), "{copy}");
}
