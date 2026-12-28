//! Core editing survives save and reopen: each test edits a new workbook only through engine
//! commands (as the editor and the agent do), checks the edit took, saves it as .xlsx, opens the
//! saved bytes again and compares the whole workbook before and after.
//!
//! The comparison is the engine's own workbook model (`common::view`: values, formulas, styles,
//! number formats, column widths and row heights, merges, names, sheets, freeze panes), normalised
//! by `kdm_model::normalize` and without the per-person view state (zoom, active cell, scroll).

mod common;

use common::{run, view};
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const NAME: &str = "Round trip.xlsx";

fn exec(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    run(doc, command, params).unwrap_or_else(|error| panic!("{error}"))
}

fn new_workbook() -> SheetDocument {
    SheetDocument::create(NAME, 0, 0).unwrap_or_else(|error| panic!("{error}"))
}

fn cell(doc: &mut SheetDocument, cell: &str) -> Value {
    exec(doc, "cell.get", json!({ "cell": cell }))
}

fn model(doc: &mut SheetDocument) -> Value {
    serde_json::to_value(view(doc).unwrap_or_else(|error| panic!("view: {error}"))).unwrap_or_else(|error| panic!("{error}"))
}

/// Saves `doc` as .xlsx, opens the bytes again and asserts the workbook did not change.
fn assert_survives_save_and_reopen(doc: &mut SheetDocument) {
    let before = model(doc);
    let bytes = doc.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}"));
    let mut reopened = SheetDocument::open(NAME, &bytes).unwrap_or_else(|error| panic!("reopen: {error}"));
    let after = model(&mut reopened);
    let mut changes = Vec::new();
    differences(&before, &after, "", &mut changes);
    assert!(changes.is_empty(), "the workbook changed across save and reopen:\n{}", changes.join("\n"));
}

/// Each JSON pointer where `before` and `after` differ, with both values.
fn differences(before: &Value, after: &Value, at: &str, out: &mut Vec<String>) {
    match (before, after) {
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys().chain(b.keys().filter(|key| !a.contains_key(*key))) {
                differences(a.get(key).unwrap_or(&Value::Null), b.get(key).unwrap_or(&Value::Null), &format!("{at}/{key}"), out);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (index, (x, y)) in a.iter().zip(b).enumerate() {
                differences(x, y, &format!("{at}/{index}"), out);
            }
        }
        _ if before != after => out.push(format!("{at}: {before} -> {after}")),
        _ => {}
    }
}

#[test]
fn entered_values_and_formulas_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A1", "values": [
            ["Item", "Qty", "Price", "Total", "Paid"],
            ["Tea", 2, 3.5, "=B2*C2", true],
            ["Coffee", 3, 4.25, "=B3*C3", false],
            ["Sum", "=SUM(B2:B3)", null, "=SUM(D2:D3)", null],
        ] }),
    );
    exec(&mut doc, "cell.set", json!({ "cell": "F1", "input": "Note" }));
    exec(&mut doc, "cell.set", json!({ "cell": "F2", "input": "=IF(E2,\"settled\",\"open\")" }));
    exec(&mut doc, "cell.set", json!({ "cell": "F3", "input": "=CONCAT(A3,\" x\",B3)" }));
    assert_eq!(cell(&mut doc, "D2")["value"], json!(7.0));
    assert_eq!(cell(&mut doc, "D4")["value"], json!(19.75));
    assert_eq!(cell(&mut doc, "B4")["value"], json!(5.0));
    assert_eq!(cell(&mut doc, "F2")["value"], json!("settled"));
    assert_eq!(cell(&mut doc, "F3")["value"], json!("Coffee x3"));
    assert_eq!(cell(&mut doc, "E3")["value"], json!(false));
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn font_fill_and_border_formatting_survives_save_and_reopen() {
    let mut doc = new_workbook();
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A1", "values": [["Bold", "Italic", "Under", "Strike", "Font", "Size", "Red", "Filled", "Boxed"]] }),
    );
    exec(&mut doc, "format.bold", json!({ "range": "A1", "bold": true }));
    exec(&mut doc, "format.italic", json!({ "range": "B1", "italic": true }));
    exec(&mut doc, "format.underline", json!({ "range": "C1", "underline": true, "style": "double" }));
    exec(&mut doc, "format.strikethrough", json!({ "range": "D1", "strikethrough": true }));
    exec(&mut doc, "format.fontName", json!({ "range": "E1", "fontFamily": "Georgia" }));
    exec(&mut doc, "format.fontSize", json!({ "range": "F1", "fontSize": 18 }));
    exec(&mut doc, "format.color", json!({ "range": "G1", "color": { "rgb": "#C00000" } }));
    exec(&mut doc, "format.fillColor", json!({ "range": "H1", "color": { "rgb": "#FFFF00" } }));
    exec(&mut doc, "format.borders", json!({ "range": "I1", "preset": "thickOutside" }));
    let font = |doc: &mut SheetDocument, at: &str| cell(doc, at)["style"]["font"].clone();
    assert_eq!(font(&mut doc, "A1")["bold"], json!(true));
    assert_eq!(font(&mut doc, "B1")["italic"], json!(true));
    assert_ne!(font(&mut doc, "C1")["underline"], json!("none"));
    assert_eq!(font(&mut doc, "D1")["strikethrough"], json!("single"));
    assert_eq!(font(&mut doc, "E1")["fontFamily"], json!("Georgia"));
    assert_eq!(font(&mut doc, "F1")["fontSize"], json!(18.0));
    assert!(font(&mut doc, "G1").get("color").is_some(), "an automatic colour is left out; G1 has one of its own");
    assert_eq!(cell(&mut doc, "H1")["style"]["fill"]["color"], json!({ "rgb": "#FFFF00" }));
    assert_ne!(cell(&mut doc, "I1")["style"]["borders"]["top"]["style"], json!("none"));
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn alignment_and_merges_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A1", "values": [["Centred title", null, null], ["Right", "Top", "A long text that wraps inside its cell"], ["Indented", "Turned", null]] }),
    );
    exec(&mut doc, "cell.mergeCenter", json!({ "range": "A1:C1" }));
    exec(&mut doc, "format.alignRight", json!({ "range": "A2" }));
    exec(&mut doc, "format.alignTop", json!({ "range": "B2" }));
    exec(&mut doc, "format.wrapText", json!({ "range": "C2", "wrap": true }));
    exec(&mut doc, "format.increaseIndent", json!({ "range": "A3" }));
    exec(&mut doc, "format.orientation", json!({ "range": "B3", "angle": 45 }));
    let align = |doc: &mut SheetDocument, at: &str| cell(doc, at)["style"]["align"].clone();
    assert!(cell(&mut doc, "A1")["merge"].is_string() || cell(&mut doc, "A1")["merge"].is_object(), "{}", cell(&mut doc, "A1"));
    assert_eq!(align(&mut doc, "A2")["horizontal"], json!("right"));
    assert_eq!(align(&mut doc, "B2")["vertical"], json!("top"));
    assert_eq!(align(&mut doc, "C2")["wrap"], json!(true));
    assert_eq!(align(&mut doc, "A3")["indentLevel"], json!(1));
    assert_eq!(align(&mut doc, "B3")["rotation"], json!(45));
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn number_formats_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [[1234.5, 0.256, 1234567.891, 42.1, 45000]] }));
    exec(&mut doc, "format.accounting", json!({ "range": "A1", "symbol": "$" }));
    exec(&mut doc, "format.percent", json!({ "range": "B1" }));
    exec(&mut doc, "format.comma", json!({ "range": "C1" }));
    exec(&mut doc, "format.numberFormat", json!({ "range": "D1", "code": "0.000" }));
    exec(&mut doc, "format.numberFormat", json!({ "range": "E1", "code": "yyyy-mm-dd" }));
    let text = |doc: &mut SheetDocument, at: &str| cell(doc, at)["text"].clone();
    assert_eq!(text(&mut doc, "B1"), json!("26%"));
    assert_eq!(text(&mut doc, "D1"), json!("42.100"));
    assert_eq!(text(&mut doc, "E1"), json!("2023-03-15"));
    assert!(text(&mut doc, "C1").as_str().unwrap().contains("1,234,567"), "{}", text(&mut doc, "C1"));
    assert!(text(&mut doc, "A1").as_str().unwrap().contains('$'), "{}", text(&mut doc, "A1"));
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn row_and_column_changes_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["a", "b", "c", "d"], [1, 2, 3, 4], [5, 6, 7, 8]] }));
    exec(&mut doc, "column.setWidth", json!({ "cols": "A:A", "width": 90 }));
    exec(&mut doc, "row.setHeight", json!({ "rows": "1:1", "height": 24 }));
    exec(&mut doc, "row.insert", json!({ "rows": "2:2" }));
    exec(&mut doc, "column.insert", json!({ "cols": "B:B" }));
    exec(&mut doc, "column.hide", json!({ "cols": "E:E" }));
    assert_eq!(cell(&mut doc, "A3")["value"], json!(1.0), "a row was inserted above the first data row");
    assert_eq!(cell(&mut doc, "C1")["value"], json!("b"), "a column was inserted before b");
    assert!(cell(&mut doc, "B2")["value"].is_null());
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn sheet_management_survives_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["first"]] }));
    exec(&mut doc, "sheet.insert", json!({ "name": "Data" }));
    exec(&mut doc, "range.setValues", json!({ "range": "Data!A1", "values": [["second"]] }));
    exec(&mut doc, "sheet.insert", json!({ "name": "Archive" }));
    exec(&mut doc, "sheet.rename", json!({ "sheet": 0, "name": "Summary" }));
    exec(&mut doc, "sheet.tabColor", json!({ "sheet": "Data", "color": { "rgb": "#FF0000" } }));
    exec(&mut doc, "sheet.move", json!({ "sheet": "Archive", "to": 0 }));
    exec(&mut doc, "sheet.hide", json!({ "sheet": "Archive" }));
    let inspect = exec(&mut doc, "file.inspect", json!({}));
    let sheets: Vec<(Value, Value)> =
        inspect["sheets"].as_array().unwrap().iter().map(|sheet| (sheet["name"].clone(), sheet["visibility"].clone())).collect();
    assert_eq!(sheets.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>(), [json!("Archive"), json!("Summary"), json!("Data")], "{inspect}");
    assert_ne!(sheets[0].1, json!("visible"), "{inspect}");
    assert!(inspect["sheets"][2]["tabColor"].is_string() || inspect["sheets"][2]["tabColor"].is_object(), "{inspect}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn defined_names_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [[10], [20], [30]] }));
    exec(&mut doc, "name.define", json!({ "name": "Amounts", "refersTo": "=Sheet1!$A$1:$A$3" }));
    exec(&mut doc, "cell.set", json!({ "cell": "B1", "input": "=SUM(Amounts)" }));
    assert_eq!(cell(&mut doc, "B1")["value"], json!(60.0));
    let names = exec(&mut doc, "name.manage", json!({}));
    assert!(names.to_string().contains("Amounts"), "{names}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn frozen_panes_and_gridlines_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Name", "Q1", "Q2"], ["North", 1, 2]] }));
    exec(&mut doc, "view.freezePanes", json!({ "cell": "B2" }));
    exec(&mut doc, "view.gridlines", json!({ "showGridlines": false }));
    let inspect = exec(&mut doc, "file.inspect", json!({}));
    assert_eq!(inspect["sheets"][0]["freeze"], json!([1, 1]), "{inspect}");
    assert_survives_save_and_reopen(&mut doc);
}

/// Saves `doc` as .xlsx and opens the saved bytes again, for reads compared across the reopen.
fn save_and_reopen(doc: &mut SheetDocument) -> SheetDocument {
    let bytes = doc.save(Some(NAME)).unwrap_or_else(|error| panic!("save: {error}"));
    SheetDocument::open(NAME, &bytes).unwrap_or_else(|error| panic!("reopen: {error}"))
}

/// The rows of the first sheet that the workbook holds hidden, numbered from 1.
fn hidden_rows(doc: &mut SheetDocument) -> Vec<u64> {
    let model = model(doc);
    let mut rows: Vec<u64> = model["sheets"][0]["rows"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, line)| line["hidden"] == json!(true))
        .filter_map(|(index, _)| index.parse::<u64>().ok().map(|index| index + 1))
        .collect();
    rows.sort_unstable();
    rows
}

/// A 4 x 4 PNG made in the test, for a command that takes a picture.
fn png() -> Vec<u8> {
    let picture = image::RgbImage::from_pixel(4, 4, image::Rgb([200, 40, 40]));
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(picture)
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap_or_else(|error| panic!("png: {error}"));
    bytes
}

#[test]
fn filled_cells_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [[1], [2], [3]] }));
    exec(&mut doc, "cell.set", json!({ "cell": "B1", "input": "=A1*2" }));
    exec(&mut doc, "edit.fillDown", json!({ "range": "B1:B3" }));
    exec(&mut doc, "cell.set", json!({ "cell": "D1", "input": "7" }));
    exec(&mut doc, "edit.fillRight", json!({ "range": "D1:F1" }));
    exec(&mut doc, "cell.set", json!({ "cell": "H3", "input": "up" }));
    exec(&mut doc, "edit.fillUp", json!({ "range": "H1:H3" }));
    exec(&mut doc, "cell.set", json!({ "cell": "L5", "input": "9" }));
    exec(&mut doc, "edit.fillLeft", json!({ "range": "J5:L5" }));
    exec(&mut doc, "range.setValues", json!({ "range": "A10", "values": [[1], [2]] }));
    exec(&mut doc, "edit.autoFill", json!({ "source": "A10:A11", "target": "A10:A14" }));
    exec(&mut doc, "cell.set", json!({ "cell": "C10", "input": "2" }));
    exec(&mut doc, "edit.fillSeries", json!({ "range": "C10:C14", "kind": "linear", "step": 3 }));
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "E10", "values": [["Ada Lovelace", "Ada"], ["Alan Turing", "Alan"], ["Grace Hopper", null]] }),
    );
    let smart = exec(&mut doc, "edit.smartFill", json!({ "range": "F12" }));
    assert_eq!(smart["filled"], json!(1), "{smart}");
    assert_eq!(cell(&mut doc, "B3")["formula"], json!("=A3*2"), "Fill Down adjusts the relative reference");
    assert_eq!(cell(&mut doc, "B3")["value"], json!(6.0));
    assert_eq!(cell(&mut doc, "F1")["value"], json!(7.0));
    assert_eq!(cell(&mut doc, "H1")["value"], json!("up"));
    assert_eq!(cell(&mut doc, "J5")["value"], json!(9.0));
    assert_eq!(cell(&mut doc, "A14")["value"], json!(5.0), "AutoFill continues 1, 2 to 5");
    assert_eq!(cell(&mut doc, "C14")["value"], json!(14.0), "a linear series from 2 in steps of 3");
    assert_eq!(cell(&mut doc, "F12")["value"], json!("Grace"), "smart fill takes the first name");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn cleared_cells_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [[12, "keep", "Example", "gone", "stays"]] }));
    exec(&mut doc, "format.bold", json!({ "range": "A1:E1", "bold": true }));
    exec(&mut doc, "link.insert", json!({ "cell": "C1", "target": "https://example.org", "text": "Example" }));
    exec(&mut doc, "link.insert", json!({ "cell": "D1", "target": "https://example.com", "text": "gone" }));
    exec(&mut doc, "link.insert", json!({ "cell": "F1", "target": "https://example.net", "text": "Linked" }));
    exec(&mut doc, "comment.addNote", json!({ "cell": "D1", "body": "A note to clear" }));
    exec(&mut doc, "comment.addNote", json!({ "cell": "E1", "body": "A note that stays" }));
    exec(&mut doc, "edit.clearContents", json!({ "range": "A1" }));
    exec(&mut doc, "edit.clearFormats", json!({ "range": "B1" }));
    exec(&mut doc, "edit.clearHyperlinks", json!({ "range": "C1" }));
    assert!(cell(&mut doc, "C1")["hyperlink"].is_null(), "{}", cell(&mut doc, "C1"));
    assert_eq!(cell(&mut doc, "D1")["hyperlink"]["target"], json!("https://example.com"), "Clear Hyperlinks leaves the link beside the range");
    exec(&mut doc, "edit.clearAll", json!({ "range": "D1" }));
    let bold = |doc: &mut SheetDocument, at: &str| cell(doc, at)["style"]["font"]["bold"].clone();
    assert!(cell(&mut doc, "A1")["value"].is_null(), "{}", cell(&mut doc, "A1"));
    assert_eq!(bold(&mut doc, "A1"), json!(true), "Clear Contents keeps the format");
    assert_eq!(cell(&mut doc, "B1")["value"], json!("keep"));
    assert_ne!(bold(&mut doc, "B1"), json!(true), "Clear Formats removes the bold");
    assert_eq!(cell(&mut doc, "C1")["value"], json!("Example"));
    assert!(cell(&mut doc, "C1")["hyperlink"].is_null(), "{}", cell(&mut doc, "C1"));
    let cleared = cell(&mut doc, "D1");
    assert!(cleared["value"].is_null() && cleared["comment"].is_null() && cleared["hyperlink"].is_null(), "{cleared}");
    assert_ne!(bold(&mut doc, "D1"), json!(true), "Clear All removes the format too");
    assert_eq!(cell(&mut doc, "E1")["comment"]["text"], json!("A note that stays"));
    assert_eq!(cell(&mut doc, "F1")["hyperlink"]["target"], json!("https://example.net"), "a link in no cleared range stays");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn find_and_replace_results_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["North", "South"], ["north east", "West"], ["Northwind", 1]] }));
    let found = exec(&mut doc, "edit.find", json!({ "text": "North", "all": true }));
    assert_eq!(found["count"], json!(3), "{found}");
    let replaced = exec(&mut doc, "edit.replace", json!({ "text": "South", "replacement": "Southwest", "all": true }));
    assert_eq!(replaced["replaced"], json!(1), "{replaced}");
    let replaced = exec(&mut doc, "edit.replace", json!({ "text": "north", "replacement": "N.", "matchCase": true, "all": true }));
    assert_eq!(replaced["replaced"], json!(1), "{replaced}");
    assert_eq!(cell(&mut doc, "B1")["value"], json!("Southwest"));
    assert_eq!(cell(&mut doc, "A2")["value"], json!("N. east"));
    assert_eq!(cell(&mut doc, "A1")["value"], json!("North"), "a replace that matches case leaves North as it is");
    let find = json!({ "text": "North", "all": true });
    let found = exec(&mut doc, "edit.find", find.clone());
    assert_eq!(found["count"], json!(2), "{found}");
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "edit.find", find), found, "Find answers the same matches after the reopen");
}

#[test]
fn conditional_formatting_rules_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A1", "values": [[5, 5, 5, 5, "box"], [15, 15, 15, 15, "bay"], [25, 25, 25, 25, "fox"], [35, 35, 35, 35, "dog"]] }),
    );
    exec(
        &mut doc,
        "conditionalFormat.apply",
        json!({ "range": "A1:A4", "rule": { "kind": "cellValue", "operator": "greaterThan", "value": 10, "preset": "lightRedFillDarkRedText" } }),
    );
    exec(&mut doc, "conditionalFormat.apply", json!({ "range": "B1:B4", "rule": { "kind": "colorScale" } }));
    exec(&mut doc, "conditionalFormat.apply", json!({ "range": "C1:C4", "rule": { "kind": "dataBar" } }));
    exec(&mut doc, "conditionalFormat.apply", json!({ "range": "D1:D4", "rule": { "kind": "iconSet", "set": "3Arrows" } }));
    exec(&mut doc, "conditionalFormat.apply", json!({ "range": "E1:E4", "rule": { "kind": "containsText", "text": "o", "preset": "redText" } }));
    let rules = |doc: &mut SheetDocument| exec(doc, "conditionalFormat.manageRules", json!({}));
    let ranges = |rules: &Value| rules["rules"].as_array().unwrap().iter().map(|rule| rule["ranges"][0].clone()).collect::<Vec<_>>();
    let listed = rules(&mut doc);
    assert_eq!(ranges(&listed), [json!("E1:E4"), json!("D1:D4"), json!("C1:C4"), json!("B1:B4"), json!("A1:A4")], "the newest rule first");
    exec(&mut doc, "conditionalFormat.manageRules", json!({ "moveDown": 0 }));
    exec(&mut doc, "conditionalFormat.manageRules", json!({ "delete": 2 }));
    let listed = rules(&mut doc);
    assert_eq!(ranges(&listed), [json!("D1:D4"), json!("E1:E4"), json!("B1:B4"), json!("A1:A4")], "{listed}");
    let kinds: Vec<Value> = listed["rules"].as_array().unwrap().iter().map(|rule| rule["rule"]["kind"].clone()).collect();
    assert_eq!(kinds, [json!("iconSet"), json!("containsText"), json!("colorScale"), json!("cellValue")], "{listed}");
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(rules(&mut reopened), listed, "Manage Rules lists the same rules after the reopen");
}

#[test]
fn sorts_and_filters_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A1", "values": [
            ["Name", "Region", "Sales"],
            ["Ada", "East", 50],
            ["Bo", "West", 150],
            ["Cy", "East", 200],
            ["Di", "North", 120],
            ["Ed", "West", 80],
            ["Cy", "East", 200],
        ] }),
    );
    let names = |doc: &mut SheetDocument| (2..=6).map(|row| cell(doc, &format!("A{row}"))["value"].clone()).collect::<Vec<_>>();
    let removed = exec(&mut doc, "data.removeDuplicates", json!({ "range": "A1:C7", "header": true }));
    assert_eq!(removed["removed"], json!(1), "{removed}");
    assert!(cell(&mut doc, "A7")["value"].is_null(), "the second Cy row is gone");
    exec(&mut doc, "data.sortAscending", json!({ "range": "A1:C6", "column": "C" }));
    assert_eq!(names(&mut doc), [json!("Ada"), json!("Ed"), json!("Di"), json!("Bo"), json!("Cy")], "by sales, smallest first");
    exec(&mut doc, "data.sortDescending", json!({ "range": "A1:C6", "column": "A" }));
    assert_eq!(names(&mut doc), [json!("Ed"), json!("Di"), json!("Cy"), json!("Bo"), json!("Ada")], "by name, Z to A");
    exec(
        &mut doc,
        "data.sort",
        json!({ "range": "A1:C6", "header": true, "keys": [{ "column": "B", "order": "asc" }, { "column": "C", "order": "desc" }] }),
    );
    assert_eq!(names(&mut doc), [json!("Cy"), json!("Ada"), json!("Di"), json!("Bo"), json!("Ed")], "by region, then sales largest first");
    exec(&mut doc, "range.setValues", json!({ "range": "H1", "values": [["Region"], ["West"]] }));
    let copied = exec(&mut doc, "data.advancedFilter", json!({ "range": "A1:C6", "criteria": "H1:H2", "copyTo": "J1" }));
    assert_eq!(copied["range"], json!("J1:L3"), "{copied}");
    assert_eq!(cell(&mut doc, "J2")["value"], json!("Bo"));
    assert_eq!(cell(&mut doc, "L3")["value"], json!(80.0));
    // The filter is there from `data.filter` on, and clearing it takes its criteria only.
    let unfiltered = |doc: &mut SheetDocument| {
        let filter = model(doc)["sheets"][0]["autofilter"].clone();
        assert_eq!(filter["range"], span((0, 5), (0, 2)), "{filter}");
        assert_eq!(filter["criteria"], json!([]), "{filter}");
    };
    exec(&mut doc, "data.filter", json!({ "range": "A1:C6" }));
    unfiltered(&mut doc);
    exec(&mut doc, "data.filterBy", json!({ "column": "B", "values": ["East"] }));
    assert_eq!(hidden_rows(&mut doc), [4, 5, 6], "only the East rows show");
    exec(&mut doc, "data.clearFilter", json!({}));
    assert_eq!(hidden_rows(&mut doc), Vec::<u64>::new());
    unfiltered(&mut doc);
    exec(&mut doc, "data.filterBy", json!({ "column": "C", "custom": { "operator": ">", "value": "100" } }));
    assert_eq!(hidden_rows(&mut doc), [3, 6], "Ada (50) and Ed (80) are hidden");
    exec(&mut doc, "cell.set", json!({ "cell": "C3", "input": "300" }));
    exec(&mut doc, "data.reapply", json!({}));
    assert_eq!(hidden_rows(&mut doc), [6], "reapplied, Ada (now 300) shows again");
    let filter = model(&mut doc)["sheets"][0]["autofilter"].clone();
    assert_eq!(filter["criteria"][0]["column"], json!(2), "{filter}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn data_tools_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "sheet.insert", json!({ "name": "East" }));
    exec(&mut doc, "range.setValues", json!({ "range": "East!A1", "values": [["", "Q1"], ["Apples", 10], ["Pears", 5]] }));
    exec(&mut doc, "sheet.insert", json!({ "name": "West" }));
    exec(&mut doc, "range.setValues", json!({ "range": "West!A1", "values": [["", "Q1"], ["Pears", 1], ["Plums", 7]] }));
    exec(&mut doc, "sheet.activate", json!({ "sheet": "Sheet1" }));
    let consolidated = exec(
        &mut doc,
        "data.consolidate",
        json!({ "sources": ["East!A1:B3", "West!A1:B3"], "destination": "K1", "topRow": true, "leftColumn": true }),
    );
    assert_eq!(consolidated["range"], json!("K1:L4"), "{consolidated}");
    assert_eq!(cell(&mut doc, "K3")["value"], json!("Pears"));
    assert_eq!(cell(&mut doc, "L3")["value"], json!(6.0), "Pears added up from both sheets");
    assert_eq!(cell(&mut doc, "L4")["value"], json!(7.0));

    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Ada,London,36"], ["Alan,Wilmslow,41"], ["Grace,New York,85"]] }));
    exec(&mut doc, "data.textToColumns", json!({ "range": "A1:A3", "delimiters": [","] }));
    assert_eq!(cell(&mut doc, "A1")["value"], json!("Ada"));
    assert_eq!(cell(&mut doc, "B3")["value"], json!("New York"));
    assert_eq!(cell(&mut doc, "C1")["value"], json!(36.0));

    exec(&mut doc, "range.setValues", json!({ "range": "E1", "values": [[3], [42], [7]] }));
    exec(
        &mut doc,
        "data.validation",
        json!({
            "range": "E1:E5", "kind": "whole", "operator": "between", "value": "1", "secondValue": "10",
            "errorTitle": "Out of range", "errorMessage": "Enter a whole number from 1 to 10."
        }),
    );
    let refused = json!({ "cell": "E1", "input": "12" });
    let accepted = json!({ "cell": "E1", "input": "5" });
    let refusal = exec(&mut doc, "data.validate", refused.clone());
    assert_eq!(refusal["ok"], json!(false), "{refusal}");
    assert_eq!(refusal["message"], json!("Enter a whole number from 1 to 10."), "{refusal}");
    let acceptance = exec(&mut doc, "data.validate", accepted.clone());
    assert_eq!(acceptance["ok"], json!(true), "{acceptance}");
    let invalid = exec(&mut doc, "data.circleInvalid", json!({}));
    assert_eq!(invalid["invalid"], json!(["E2"]), "{invalid}");

    exec(&mut doc, "data.group", json!({ "rows": "10:12" }));
    exec(&mut doc, "data.group", json!({ "rows": "14:15" }));
    exec(&mut doc, "data.hideDetail", json!({ "rows": "10:12" }));
    exec(&mut doc, "data.hideDetail", json!({ "rows": "14:15" }));
    assert_eq!(hidden_rows(&mut doc), [10, 11, 12, 14, 15], "both groups are collapsed");
    exec(&mut doc, "data.showDetail", json!({ "rows": "10:12" }));
    assert_eq!(hidden_rows(&mut doc), [14, 15], "the second group stays collapsed");
    exec(&mut doc, "data.group", json!({ "cols": "H:I" }));
    exec(&mut doc, "data.group", json!({ "cols": "H:I" }));
    exec(&mut doc, "data.ungroup", json!({ "cols": "H:I" }));
    let outline = model(&mut doc)["sheets"][0].clone();
    assert_eq!(outline["rows"]["9"]["outlineLevel"], json!(1), "row 10 is grouped");
    assert_eq!(outline["cols"]["7"]["outlineLevel"], json!(1), "column H is grouped twice and ungrouped once");

    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A20", "values": [["Region", "Sales"], ["East", 10], ["East", 20], ["West", 5], ["West", 7]] }),
    );
    let subtotals = exec(&mut doc, "data.subtotal", json!({ "range": "A20:B24", "groupBy": "A", "function": "sum", "columns": ["B"] }));
    assert_eq!(subtotals["groups"], json!(2), "{subtotals}");
    assert_eq!(cell(&mut doc, "A23")["value"], json!("East Total"));
    assert_eq!(cell(&mut doc, "B23")["value"], json!(30.0));
    assert_eq!(cell(&mut doc, "A26")["value"], json!("West Total"));
    assert_eq!(cell(&mut doc, "B26")["value"], json!(12.0));
    assert_eq!(cell(&mut doc, "B27")["value"], json!(42.0), "the grand total");

    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "data.validate", refused), refusal, "the reopened validation refuses the same input");
    assert_eq!(exec(&mut reopened, "data.validate", accepted), acceptance);
    assert_eq!(exec(&mut reopened, "data.circleInvalid", json!({})), invalid);
}

#[test]
fn page_setup_survives_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Region", "Q1", "Q2"], ["North", 1, 2]] }));
    exec(&mut doc, "page.orientation", json!({ "orientation": "landscape" }));
    exec(&mut doc, "page.size", json!({ "paper": "letter" }));
    exec(&mut doc, "page.margins", json!({ "left": 36, "right": 36, "top": 72, "bottom": 72, "header": 18, "footer": 18 }));
    exec(&mut doc, "page.printArea", json!({ "range": "A1:D20" }));
    exec(&mut doc, "page.printTitles", json!({ "rows": "1:1", "cols": "A:A" }));
    exec(&mut doc, "page.scaleToFit", json!({ "scale": 0.85 }));
    exec(&mut doc, "page.scaleToFit", json!({ "width": 1, "height": 0 }));
    exec(&mut doc, "page.printGridlines", json!({ "gridlines": true }));
    exec(&mut doc, "page.printHeadings", json!({ "headings": true }));
    exec(&mut doc, "page.breaks", json!({ "insert": true, "cell": "A21" }));
    exec(&mut doc, "page.breaks", json!({ "insert": true, "cell": "E1" }));
    exec(&mut doc, "page.headerFooter", json!({ "header": "&CQuarterly report", "footer": "&CPage &P of &N" }));
    let first = json!({ "sheet": "Sheet1" });
    let setup = exec(&mut doc, "page.pageSetup", first.clone());
    assert_eq!(setup["orientation"], json!("landscape"), "{setup}");
    assert_eq!(setup["paper"], json!("letter"), "{setup}");
    assert_eq!(setup["margins"], json!({ "left": 36.0, "right": 36.0, "top": 72.0, "bottom": 72.0 }), "{setup}");
    assert_eq!(setup["headerDistance"], json!(18.0), "{setup}");
    assert_eq!(setup["printArea"], json!("A1:D20"), "{setup}");
    assert_eq!(setup["titleRows"], json!({ "first": 1, "last": 1 }), "{setup}");
    assert_eq!(setup["titleColumns"], json!({ "first": "A", "last": "A" }), "{setup}");
    assert_eq!(setup["scale"], json!(0.85), "{setup}");
    assert_eq!(setup["fitTo"], json!({ "width": 1, "height": 0 }), "{setup}");
    assert_eq!(setup["gridlines"], json!(true), "{setup}");
    assert_eq!(setup["headings"], json!(true), "{setup}");
    assert_eq!(setup["rowBreaks"], json!([21]), "{setup}");
    assert_eq!(setup["columnBreaks"], json!(["E"]), "{setup}");
    assert_eq!(setup["header"], json!("&CQuarterly report"), "{setup}");
    assert_eq!(setup["footer"], json!("&CPage &P of &N"), "{setup}");

    exec(&mut doc, "sheet.insert", json!({ "name": "Print" }));
    let second = exec(
        &mut doc,
        "page.pageSetup",
        json!({
            "sheet": "Print", "orientation": "landscape", "paper": "a4", "margins": { "left": 72, "top": 36, "right": 18, "bottom": 36 },
            "headerDistance": 20, "footerDistance": 22, "fitTo": { "width": 1, "height": 2 }, "centerHorizontally": true, "centerVertically": true,
            "header": "&L&A", "footer": "&RPage &P", "printArea": "A1:F50", "titleRows": { "first": 1, "last": 2 },
            "titleColumns": { "first": "A", "last": "B" }, "rowBreaks": [46], "columnBreaks": ["K"]
        }),
    );
    assert_eq!(second["paper"], json!("a4"), "{second}");
    assert_eq!(second["fitTo"], json!({ "width": 1, "height": 2 }), "{second}");
    assert_eq!(second["centerHorizontally"], json!(true), "{second}");
    assert_eq!(second["centerVertically"], json!(true), "{second}");
    assert_eq!(second["titleColumns"], json!({ "first": "A", "last": "B" }), "{second}");
    assert_eq!(second["rowBreaks"], json!([46]), "{second}");
    assert_eq!(second["columnBreaks"], json!(["K"]), "{second}");
    assert_eq!(second["footerDistance"], json!(22.0), "{second}");

    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "page.pageSetup", first), setup, "the reopened sheet reports the same page setup");
    assert_eq!(exec(&mut reopened, "page.pageSetup", json!({ "sheet": "Print" })), second);
}

#[test]
fn themes_and_sheet_backgrounds_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Themed"]] }));
    exec(&mut doc, "sheet.insert", json!({ "name": "Cover" }));
    exec(&mut doc, "theme.set", json!({ "name": "Ocean" }));
    assert_eq!(exec(&mut doc, "file.inspect", json!({}))["theme"], json!("Ocean"));
    assert_eq!(model(&mut doc)["theme"]["colors"]["accent1"], json!({ "rgb": "#1F78B4" }), "the Ocean palette");
    let colors: Vec<Value> =
        ["#FFFFFF", "#101820", "#F2F2F2", "#203040", "#C0392B", "#E67E22", "#F1C40F", "#27AE60", "#2980B9", "#8E44AD", "#0563C1", "#954F72"]
            .iter()
            .map(|rgb| json!({ "rgb": rgb }))
            .collect();
    exec(&mut doc, "theme.colors", json!({ "colors": colors }));
    exec(&mut doc, "theme.fonts", json!({ "major": "Georgia", "minor": "Verdana" }));
    let theme = model(&mut doc)["theme"].clone();
    assert_eq!(theme["name"], json!("Ocean"), "theme colours keep the theme's name: {theme}");
    assert_eq!(theme["colors"]["accent1"], json!({ "rgb": "#C0392B" }), "{theme}");
    assert_eq!(theme["colors"]["hyperlink"], json!({ "rgb": "#0563C1" }), "{theme}");
    assert_eq!(theme["fonts"]["major"]["latin"], json!("Georgia"), "{theme}");
    assert_eq!(theme["fonts"]["minor"]["latin"], json!("Verdana"), "{theme}");

    let picture = kition_sheet_engine::io::base64_encode(&png());
    exec(&mut doc, "page.background", json!({ "sheet": "Sheet1", "base64": picture }));
    exec(&mut doc, "page.background", json!({ "sheet": "Cover", "base64": picture }));
    let inspect = exec(&mut doc, "file.inspect", json!({}));
    assert_eq!([&inspect["sheets"][0]["images"], &inspect["sheets"][1]["images"]], [&json!(1), &json!(1)], "both sheets have one: {inspect}");
    exec(&mut doc, "page.background", json!({ "sheet": "Cover", "clear": true }));
    let inspect = exec(&mut doc, "file.inspect", json!({}));
    assert_eq!(inspect["sheets"][0]["images"], json!(1), "{inspect}");
    assert_eq!(inspect["sheets"][1]["images"], json!(0), "the cleared background is gone: {inspect}");
    assert_eq!(model(&mut doc)["sheets"][0]["images"][0]["alt"], json!("Sheet background"));
    assert_survives_save_and_reopen(&mut doc);
}

/// The tables of the first sheet, as the workbook model holds them.
fn tables(doc: &mut SheetDocument) -> Vec<Value> {
    model(doc)["sheets"][0]["tables"].as_array().cloned().unwrap_or_default()
}

/// A range as the workbook model writes it, from zero-based first and last rows and columns.
fn span(rows: (u32, u32), columns: (u32, u32)) -> Value {
    json!({ "start": { "row": rows.0, "column": columns.0 }, "end": { "row": rows.1, "column": columns.1 } })
}

#[test]
fn table_styles_options_and_totals_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A1", "values": [
            ["Name", "Region", "Sales", "Units", "Notes"],
            ["Ada", "East", 50, 1, null],
            ["Bo", "West", 150, 2, null],
            ["Ada", "East", 50, 1, null],
            ["Cy", "North", 200, 3, null],
            ["Di", "West", 120, 4, null],
        ] }),
    );
    let made = exec(&mut doc, "table.formatAs", json!({ "range": "A1:D6", "style": "TableStyleLight9" }));
    assert_eq!(made["table"], json!("Table1"), "{made}");
    exec(&mut doc, "cell.set", json!({ "cell": "G1", "input": "=SUM(Table1[Sales])" }));
    assert_eq!(cell(&mut doc, "G1")["value"], json!(570.0));
    exec(&mut doc, "table.bandedRows", json!({ "table": "Table1", "bandedRows": false }));
    exec(&mut doc, "table.bandedColumns", json!({ "table": "Table1", "bandedColumns": true }));
    exec(&mut doc, "table.firstColumn", json!({ "table": "Table1", "firstColumn": true }));
    exec(&mut doc, "table.lastColumn", json!({ "table": "Table1", "lastColumn": true }));
    exec(&mut doc, "table.style", json!({ "table": "Table1", "style": "TableStyleMedium9" }));
    let table = tables(&mut doc)[0].clone();
    assert_eq!(table["bandedRows"], json!(false), "{table}");
    assert_eq!(table["bandedColumns"], json!(true), "{table}");
    assert_eq!(table["firstColumn"], json!(true), "{table}");
    assert_eq!(table["lastColumn"], json!(true), "{table}");
    assert_eq!(table["style"], json!("TableStyleMedium9"), "{table}");

    exec(&mut doc, "table.rename", json!({ "table": "Table1", "name": "Sales" }));
    assert_eq!(tables(&mut doc)[0]["name"], json!("Sales"));
    assert_eq!(cell(&mut doc, "G1")["formula"], json!("=SUM(Sales[Sales])"), "the structured reference follows the new name");
    let removed = exec(&mut doc, "table.removeDuplicates", json!({ "table": "Sales" }));
    assert_eq!(removed["removed"], json!(1), "{removed}");
    assert_eq!(cell(&mut doc, "A5")["value"], json!("Di"));
    assert_eq!(tables(&mut doc)[0]["range"], span((0, 4), (0, 3)), "the table loses the removed row");
    let resized = exec(&mut doc, "table.resize", json!({ "table": "Sales", "range": "A1:E5" }));
    assert_eq!(resized["range"], json!("A1:E5"), "{resized}");
    let table = tables(&mut doc)[0].clone();
    assert_eq!(table["range"], span((0, 4), (0, 4)), "{table}");
    assert_eq!(table["columns"][4]["name"], json!("Notes"), "{table}");
    exec(&mut doc, "table.totalRow", json!({ "table": "Sales", "totalRow": true }));
    exec(&mut doc, "table.totalFunction", json!({ "table": "Sales", "column": "Units", "function": "average" }));
    let table = tables(&mut doc)[0].clone();
    assert_eq!(table["totalRow"], json!(true), "{table}");
    assert_eq!(table["range"], span((0, 5), (0, 4)), "{table}");
    assert_eq!(table["columns"][3]["totals"], json!("average"), "{table}");
    assert_eq!(cell(&mut doc, "A6")["value"], json!("Total"));
    assert_eq!(cell(&mut doc, "D6")["formula"], json!("=SUBTOTAL(101,Sales[Units])"));
    assert_eq!(cell(&mut doc, "D6")["value"], json!(2.5), "the average of 1, 2, 3 and 4");

    exec(&mut doc, "range.setValues", json!({ "range": "A10", "values": [["Code", "Qty"], ["x", 1], ["y", 2]] }));
    let plain = exec(&mut doc, "table.formatAs", json!({ "range": "A10:B12", "style": "TableStyleLight1", "filter": false }));
    let plain = plain["table"].as_str().unwrap().to_string();
    exec(&mut doc, "table.headerRow", json!({ "table": plain, "headerRow": false }));
    let table = tables(&mut doc)[1].clone();
    assert_eq!(table["headerRow"], json!(false), "{table}");
    assert_eq!(table["range"], span((10, 11), (0, 1)), "the header's row leaves the table: {table}");
    assert!(cell(&mut doc, "A10")["value"].is_null(), "{}", cell(&mut doc, "A10"));

    exec(&mut doc, "range.setValues", json!({ "range": "A15", "values": [["Code", "Qty"], ["p", 1], ["q", 2]] }));
    let dark = exec(&mut doc, "table.formatAs", json!({ "range": "A15:B17", "style": "TableStyleDark2" }));
    exec(&mut doc, "table.convertToRange", json!({ "table": dark["table"] }));
    assert_eq!(tables(&mut doc).len(), 2, "the converted table is gone");
    assert_eq!(cell(&mut doc, "A16")["value"], json!("p"));
    let names: Vec<Value> = tables(&mut doc).iter().map(|table| table["name"].clone()).collect();
    assert_eq!(names, [json!("Sales"), json!(plain)], "the others are the ones that were there");
    let converted = ["A15", "B15", "A16", "B16", "A17", "B17"].map(|at| cell(&mut doc, at)["value"].clone());
    assert_eq!(converted, [json!("Code"), json!("Qty"), json!("p"), json!(1.0), json!("q"), json!(2.0)], "every cell keeps its value");
    assert_ne!(cell(&mut doc, "A15")["style"]["fill"], json!({ "none": true }), "the table's look stays in the cells");

    let pivot = exec(&mut doc, "table.summarizePivot", json!({ "table": "Sales", "destination": "Sheet1!J1" }));
    assert_eq!(pivot["source"], json!("Sales"), "{pivot}");
    assert_eq!(model(&mut doc)["sheets"][0]["pivots"][0]["source"], json!("Sales"));
    assert_eq!(cell(&mut doc, "G1")["value"], json!(520.0), "the sum without the removed row");
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    // The comparison leaves out what a formula calculates.
    assert_eq!(cell(&mut reopened, "G1")["value"], json!(520.0));
    assert_eq!(cell(&mut reopened, "D6")["value"], json!(2.5));
}

/// What Pivot tables lists for the pivot table named `name`.
fn pivot(doc: &mut SheetDocument, name: &str) -> Value {
    let list = exec(doc, "pivot.list", json!({}));
    list.as_array().into_iter().flatten().find(|pivot| pivot["name"] == json!(name)).cloned().unwrap_or(Value::Null)
}

/// The value of `at` on the sheet named `sheet`.
fn value_on(doc: &mut SheetDocument, sheet: &str, at: &str) -> Value {
    exec(doc, "cell.get", json!({ "cell": at, "sheet": sheet }))["value"].clone()
}

#[test]
fn pivot_tables_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A1", "values": [
            ["Region", "Product", "Date", "Units", "Sales"],
            ["East", "Apples", "1/15/2026", 10, 100],
            ["West", "Apples", "2/10/2026", 5, 50],
            ["East", "Pears", "3/3/2026", 8, 120],
            ["North", "Pears", "4/20/2026", 2, 30],
            ["West", "Plums", "5/5/2026", 7, 70],
            ["East", "Plums", "6/30/2026", 4, 60],
            ["North", "Apples", "7/4/2026", 9, 90],
            ["West", "Pears", "8/8/2026", 3, 45],
        ] }),
    );
    exec(&mut doc, "sheet.insert", json!({ "name": "Report" }));
    let source = "Sheet1!$A$1:$E$9";
    let made = exec(
        &mut doc,
        "pivot.insert",
        json!({ "source": source, "destination": "Report!A3", "name": "By region", "rows": ["Region"], "values": ["Sales"] }),
    );
    assert_eq!(made["range"], json!("A3:B7"), "{made}");
    assert_eq!(value_on(&mut doc, "Report", "A4"), json!("East"));
    assert_eq!(value_on(&mut doc, "Report", "B4"), json!(280.0), "East sold 100 + 120 + 60");
    let by_region = json!({ "pivot": "By region" });
    let fields = exec(&mut doc, "pivot.fields", by_region.clone());
    assert_eq!(fields["fields"][0]["name"], json!("Region"), "{fields}");
    assert_eq!(fields["fields"][0]["areas"], json!(["rows"]), "{fields}");

    let field = |name: &str, area: &str| json!({ "pivot": "By region", "field": name, "area": area });
    exec(&mut doc, "pivot.addField", field("Product", "columns"));
    assert_eq!(pivot(&mut doc, "By region")["columns"][0]["field"], json!("Product"));
    exec(&mut doc, "pivot.addField", json!({ "pivot": "By region", "field": "Units", "area": "values", "function": "average" }));
    assert_eq!(pivot(&mut doc, "By region")["values"][1]["name"], json!("Average of Units"));
    exec(&mut doc, "pivot.removeField", field("Average of Units", "values"));
    assert_eq!(pivot(&mut doc, "By region")["values"].as_array().map(Vec::len), Some(1));
    assert_eq!(pivot(&mut doc, "By region")["values"][0]["field"], json!("Sales"), "the field that was not removed");
    exec(&mut doc, "pivot.moveField", json!({ "pivot": "By region", "field": "Product", "from": "columns", "to": "rows" }));
    let listed = pivot(&mut doc, "By region");
    assert_eq!(listed["rows"][1]["field"], json!("Product"), "{listed}");
    assert_eq!(listed["columns"], json!([]), "{listed}");
    exec(
        &mut doc,
        "pivot.valueSettings",
        json!({ "pivot": "By region", "index": 0, "function": "max", "name": "Top sale", "numberFormat": "#,##0" }),
    );
    exec(&mut doc, "pivot.valueSettings", json!({ "pivot": "By region", "index": 0, "showAs": "percentOfGrandTotal" }));
    let value = pivot(&mut doc, "By region")["values"][0].clone();
    assert_eq!(value["function"], json!("max"), "{value}");
    assert_eq!(value["name"], json!("Top sale"), "{value}");
    assert_eq!(value["field"], json!("Sales"), "{value}");
    assert_eq!(value["numberFormat"], json!("#,##0"), "{value}");
    assert_eq!(value["showAs"], json!("percentOfGrandTotal"), "{value}");
    exec(&mut doc, "pivot.filter", json!({ "pivot": "By region", "field": "Product", "selected": ["Apples", "Pears"] }));
    exec(&mut doc, "pivot.sort", json!({ "pivot": "By region", "field": "Region", "order": "desc" }));
    exec(&mut doc, "pivot.collapse", json!({ "pivot": "By region", "field": "Region", "items": ["East"] }));
    let listed = pivot(&mut doc, "By region");
    assert_eq!(listed["filters"], json!([{ "field": "Product", "selected": ["Apples", "Pears"], "report": false }]), "{listed}");
    assert_eq!(listed["rows"][0]["sort"], json!("desc"), "{listed}");
    assert_eq!(listed["rows"][0]["collapsed"], json!(["East"]), "{listed}");
    assert_eq!(value_on(&mut doc, "Report", "A4"), json!("West"), "Z to A");
    exec(&mut doc, "pivot.layout", json!({ "pivot": "By region", "layout": "outline", "showHeaders": false }));
    let listed = pivot(&mut doc, "By region");
    assert_eq!((listed["layout"].clone(), listed["showHeaders"].clone()), (json!("outline"), json!(false)), "{listed}");
    exec(&mut doc, "pivot.subtotals", json!({ "pivot": "By region", "mode": "bottom" }));
    assert_eq!(pivot(&mut doc, "By region")["subtotals"], json!("bottom"));
    exec(&mut doc, "pivot.reportLayout", json!({ "pivot": "By region", "layout": "tabular" }));
    assert_eq!(pivot(&mut doc, "By region")["layout"], json!("tabular"));
    exec(&mut doc, "pivot.grandTotals", json!({ "pivot": "By region", "mode": "rows" }));
    let listed = pivot(&mut doc, "By region");
    assert_eq!((listed["grandTotalsRows"].clone(), listed["grandTotalsColumns"].clone()), (json!(true), json!(false)), "{listed}");
    exec(&mut doc, "pivot.style", json!({ "pivot": "By region", "style": "PivotStyleMedium9" }));
    assert_eq!(pivot(&mut doc, "By region")["style"], json!("PivotStyleMedium9"));

    exec(
        &mut doc,
        "pivot.insert",
        json!({ "source": source, "destination": "Report!K3", "name": "By quarter", "rows": ["Date"], "values": ["Units"] }),
    );
    exec(&mut doc, "pivot.group", json!({ "pivot": "By quarter", "field": "Date", "by": "quarters" }));
    assert_eq!(pivot(&mut doc, "By quarter")["rows"][0]["group"], json!("quarters"));
    assert_eq!(value_on(&mut doc, "Report", "K4"), json!("Qtr1"));
    assert_eq!(value_on(&mut doc, "Report", "L4"), json!(23.0), "10 + 5 + 8 units in the first quarter");
    exec(&mut doc, "cell.set", json!({ "cell": "Sheet1!D2", "input": "20" }));
    let refreshed = exec(&mut doc, "pivot.refresh", json!({ "pivot": "By quarter" }));
    assert_eq!(refreshed["records"], json!(8), "{refreshed}");
    assert_eq!(value_on(&mut doc, "Report", "L4"), json!(33.0), "the refresh reads the new 20 units");
    exec(&mut doc, "pivot.changeSource", json!({ "pivot": "By quarter", "source": "Sheet1!$A$1:$E$5" }));
    assert_eq!(pivot(&mut doc, "By quarter")["source"], json!("Sheet1!$A$1:$E$5"));
    assert_eq!(value_on(&mut doc, "Report", "K6"), json!("Grand Total"));
    assert_eq!(value_on(&mut doc, "Report", "L6"), json!(35.0), "the first four records only");
    exec(
        &mut doc,
        "pivot.insert",
        json!({ "source": source, "destination": "Report!R3", "name": "Scratch", "rows": ["Product"], "values": ["Sales"] }),
    );
    exec(&mut doc, "pivot.delete", json!({ "pivot": "Scratch" }));
    assert!(pivot(&mut doc, "Scratch").is_null());
    assert!(value_on(&mut doc, "Report", "R3").is_null(), "the deleted report is cleared");

    let list = exec(&mut doc, "pivot.list", json!({}));
    let names: Vec<Value> = list.as_array().unwrap().iter().map(|pivot| pivot["name"].clone()).collect();
    assert_eq!(names, [json!("By region"), json!("By quarter")], "the other two are still there: {list}");
    let by_quarter = |doc: &mut SheetDocument| {
        assert_eq!(pivot(doc, "By quarter")["source"], json!("Sheet1!$A$1:$E$5"));
        assert_eq!(value_on(doc, "Report", "L6"), json!(35.0), "the first four records only");
    };
    by_quarter(&mut doc);
    let fields = exec(&mut doc, "pivot.fields", by_region.clone());
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "pivot.list", json!({})), list, "Pivot tables lists the same pivot tables after the reopen");
    assert_eq!(exec(&mut reopened, "pivot.fields", by_region), fields);
    by_quarter(&mut reopened);
}

#[test]
fn goal_seek_scenarios_and_data_tables_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Price", 10], ["Quantity", 5], ["Revenue", "=B1*B2"]] }));
    let sought = exec(&mut doc, "data.goalSeek", json!({ "set": "B3", "to": 120, "changing": "B2" }));
    assert_eq!(sought["converged"], json!(true), "{sought}");
    assert_eq!(cell(&mut doc, "B2")["value"], json!(12.0), "Goal Seek writes the quantity that makes 120");
    assert_eq!(cell(&mut doc, "B3")["value"], json!(120.0));
    // The scenario shown below writes over it.
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(cell(&mut reopened, "B2")["value"], json!(12.0), "what Goal Seek wrote is saved");
    assert_eq!(cell(&mut reopened, "B3")["value"], json!(120.0));

    exec(&mut doc, "data.scenarioAdd", json!({ "name": "Low", "changing": "B1:B2", "values": [8, 4], "comment": "A slow month" }));
    exec(&mut doc, "data.scenarioAdd", json!({ "name": "High", "changing": "B1:B2", "values": [12, 9] }));
    exec(&mut doc, "data.scenarioAdd", json!({ "name": "Spare", "changing": "B1" }));
    let deleted = exec(&mut doc, "data.scenarioDelete", json!({ "name": "Spare" }));
    assert_eq!(deleted["deleted"], json!("Spare"), "{deleted}");
    let on_sheet = json!({ "sheet": "Sheet1" });
    let scenarios = exec(&mut doc, "data.scenarioManager", on_sheet.clone());
    let names: Vec<Value> = scenarios["scenarios"].as_array().unwrap().iter().map(|scenario| scenario["name"].clone()).collect();
    assert_eq!(names, [json!("Low"), json!("High")], "{scenarios}");
    assert_eq!(scenarios["scenarios"][0]["comment"], json!("A slow month"), "{scenarios}");
    exec(&mut doc, "data.scenarioShow", json!({ "name": "High" }));
    assert_eq!(cell(&mut doc, "B1")["value"], json!(12.0));
    assert_eq!(cell(&mut doc, "B2")["value"], json!(9.0));
    assert_eq!(cell(&mut doc, "B3")["value"], json!(108.0));

    exec(&mut doc, "range.setValues", json!({ "range": "D1", "values": [[null, "=B3"], [10, null], [11, null], [12, null]] }));
    let table = exec(&mut doc, "data.dataTable", json!({ "range": "D1:E4", "columnInput": "B1" }));
    assert_eq!(table["range"], json!("E2:E4"), "{table}");
    assert_eq!(cell(&mut doc, "E2")["value"], json!(90.0), "a price of 10 times 9");
    assert_eq!(cell(&mut doc, "E4")["value"], json!(108.0));
    exec(&mut doc, "range.setValues", json!({ "range": "G1", "values": [["=B3", 2, 3], [10, null, null], [20, null, null]] }));
    let table = exec(&mut doc, "data.dataTable", json!({ "range": "G1:I3", "rowInput": "B2", "columnInput": "B1" }));
    assert_eq!(table["mode"], json!("twoVariable"), "{table}");
    assert_eq!(cell(&mut doc, "H2")["value"], json!(20.0), "a price of 10 times 2");
    assert_eq!(cell(&mut doc, "I3")["value"], json!(60.0), "a price of 20 times 3");

    let summary = exec(&mut doc, "data.scenarioSummary", json!({ "resultCells": "B3" }));
    assert_eq!(summary["sheet"], json!("Scenario Summary"), "{summary}");
    assert_eq!(value_on(&mut doc, "Scenario Summary", "B2"), json!("Scenario Summary"));
    assert_eq!(value_on(&mut doc, "Scenario Summary", "B8"), json!("$B$3"));
    assert_eq!(value_on(&mut doc, "Scenario Summary", "D8"), json!(32.0), "the revenue of the Low scenario, 8 times 4");
    assert_eq!(value_on(&mut doc, "Scenario Summary", "E8"), json!(108.0));

    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "data.scenarioManager", on_sheet), scenarios, "Scenario Manager lists the same scenarios after the reopen");
    for (at, value) in [("B3", 108.0), ("E2", 90.0), ("E4", 108.0), ("H2", 20.0), ("I3", 60.0)] {
        assert_eq!(value_on(&mut reopened, "Sheet1", at), json!(value), "{at}");
    }
}

/// The word list the spelling reads of this file check against (`KITION_SHEET_WORDS`), so that
/// they answer the same on a machine with no system word list (a hosted CI runner).
const WORDS: &str = "a\nand\nnorth\nregion\nregional\nregions\nsales\nsouth\nthe\ntotal\nvalue\n";

/// A new file that holds [`WORDS`], under a name nothing has yet.
fn words_file() -> std::path::PathBuf {
    for n in 0..1000 {
        let path = std::env::temp_dir().join(format!("kition-sheet-roundtrip-words-{}-{n}.txt", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                std::io::Write::write_all(&mut file, WORDS.as_bytes()).unwrap_or_else(|error| panic!("{error}"));
                return path;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => panic!("{}: {error}", path.display()),
        }
    }
    panic!("no free name for the word list");
}

/// Whether this process checks spelling against [`WORDS`]. The engine reads its word list once
/// per process, so otherwise this runs the test `name` again in a child process with
/// `KITION_SHEET_WORDS` naming a file that holds [`WORDS`], asserts that it passed, and answers
/// false.
fn spelling_reads_test_words(name: &str) -> bool {
    let set = std::env::var_os("KITION_SHEET_WORDS");
    if set.is_some_and(|path| std::fs::read_to_string(path).is_ok_and(|text| text == WORDS)) {
        return true;
    }
    let words = words_file();
    let out = std::process::Command::new(std::env::current_exe().unwrap_or_else(|error| panic!("{error}")))
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env("KITION_SHEET_WORDS", &words)
        .output();
    std::fs::remove_file(&words).unwrap_or_else(|error| panic!("{error}"));
    let out = out.unwrap_or_else(|error| panic!("{error}"));
    let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && log.contains("1 passed"), "{log}");
    false
}

#[test]
fn protection_and_proofing_survive_save_and_reopen() {
    if !spelling_reads_test_words("protection_and_proofing_survive_save_and_reopen") {
        return;
    }
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Region", "Sales"], ["Noth", 10], ["South", 20]] }));
    exec(&mut doc, "cell.set", json!({ "cell": "C1", "input": "Teh total vlaue" }));
    let issue = |at: &str, word: &str, suggestion: &str| json!({ "cell": at, "word": word, "suggestions": [suggestion] });
    let spelling = exec(&mut doc, "spelling.check", json!({}));
    assert_eq!(spelling["issues"], json!([issue("C1", "Teh", "The"), issue("C1", "vlaue", "value"), issue("A2", "Noth", "North")]), "{spelling}");
    let thesaurus = json!({ "word": "region" });
    let related = exec(&mut doc, "spelling.thesaurus", thesaurus.clone());
    assert_eq!(related, json!(["regional", "regions"]));
    exec(&mut doc, "spelling.change", json!({ "cell": "A2", "word": "Noth", "to": "North" }));
    let changed = exec(&mut doc, "spelling.change", json!({ "word": "vlaue", "to": "value", "all": true }));
    assert_eq!(changed["replaced"], json!(1), "{changed}");
    assert_eq!(cell(&mut doc, "A2")["value"], json!("North"));
    assert_eq!(cell(&mut doc, "C1")["value"], json!("Teh total value"));
    let first_sheet = json!({ "sheet": "Sheet1" });
    let spelling = exec(&mut doc, "spelling.check", first_sheet.clone());
    assert_eq!(spelling["issues"], json!([issue("C1", "Teh", "The")]), "{spelling}");

    exec(&mut doc, "cell.lock", json!({ "range": "B2:B3", "locked": false }));
    assert_eq!(cell(&mut doc, "B2")["style"]["protection"]["locked"], json!(false));
    assert_eq!(cell(&mut doc, "A2")["style"]["protection"]["locked"], json!(true));
    exec(&mut doc, "sheet.insert", json!({ "name": "Notes" }));
    exec(&mut doc, "sheet.protect", json!({ "sheet": "Notes" }));
    assert!(model(&mut doc)["sheets"][1]["protection"].is_object());
    exec(&mut doc, "sheet.unprotect", json!({ "sheet": "Notes" }));
    assert!(model(&mut doc)["sheets"][1]["protection"].is_null(), "the Notes sheet is unprotected");
    exec(&mut doc, "sheet.protect", json!({ "sheet": "Sheet1", "formatCells": true, "sort": true, "autoFilter": true }));
    let protection = model(&mut doc)["sheets"][0]["protection"].clone();
    assert_eq!(protection["formatCells"], json!(true), "{protection}");
    assert_eq!(protection["sort"], json!(true), "{protection}");
    assert_eq!(protection["autoFilter"], json!(true), "{protection}");
    assert_eq!(protection["insertRows"], json!(false), "{protection}");
    let structure = exec(&mut doc, "workbook.protect", json!({ "protectedStructure": true }));
    assert_eq!(structure["protectedStructure"], json!(true), "{structure}");
    assert_eq!(model(&mut doc)["protectedStructure"], json!(true));

    let statistics = exec(&mut doc, "workbook.statistics", json!({}));
    assert_eq!(statistics["workbook"]["sheets"], json!(2), "{statistics}");
    let accessibility = exec(&mut doc, "accessibility.check", json!({}));
    assert_eq!(accessibility, json!([{ "sheet": "Sheet1", "issue": "Default sheet name" }]));
    let add_ins = exec(&mut doc, "addIn.manage", json!({}));
    assert_eq!(add_ins["addIns"], json!([]), "{add_ins}");

    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "spelling.check", first_sheet), spelling, "Spelling finds the same word after the reopen");
    assert_eq!(exec(&mut reopened, "spelling.thesaurus", thesaurus), related);
    assert_eq!(exec(&mut reopened, "workbook.statistics", json!({})), statistics);
    assert_eq!(exec(&mut reopened, "accessibility.check", json!({})), accessibility);
    assert_eq!(exec(&mut reopened, "addIn.manage", json!({})), add_ins);
}

#[test]
fn autosum_and_library_functions_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [[1, 10, 100], [2, 20, 200], [3, 30, 300], [4, 40, 400]] }));
    let summed = exec(&mut doc, "formula.autoSum", json!({ "range": "A5" }));
    assert_eq!(summed["formula"], json!("=SUM(A1:A4)"), "{summed}");
    assert_eq!(cell(&mut doc, "A5")["value"], json!(10.0));
    exec(&mut doc, "formula.autoSum", json!({ "function": "AVERAGE", "range": "B1:C4" }));
    assert_eq!(cell(&mut doc, "B5")["formula"], json!("=AVERAGE(B1:B4)"), "a block takes a total below each column");
    assert_eq!(cell(&mut doc, "C5")["value"], json!(250.0));
    exec(&mut doc, "range.setValues", json!({ "range": "E1", "values": [[5, 7, 9]] }));
    let largest = exec(&mut doc, "formula.autoSum", json!({ "function": "MAX", "range": "H1" }));
    assert_eq!(largest["formula"], json!("=MAX(E1:G1)"), "{largest}");
    assert_eq!(cell(&mut doc, "H1")["value"], json!(9.0));

    let libraries = [
        ("formula.financial", json!({}), "PMT", "=PMT(0.05/12,60,-10000)"),
        ("formula.logical", json!({}), "IF", "=IF(A5>5,\"big\",\"small\")"),
        ("formula.text", json!({}), "LEFT", "=LEFT(\"Kition\",3)"),
        ("formula.dateTime", json!({}), "DATE", "=DATE(2026,12,18)"),
        ("formula.lookupReference", json!({}), "VLOOKUP", "=VLOOKUP(2,A1:C4,3,FALSE)"),
        ("formula.mathTrig", json!({}), "ROUND", "=ROUND(17.456,1)"),
        ("formula.moreFunctions", json!({ "category": "statistical" }), "MEDIAN", "=MEDIAN(A1:A4)"),
    ];
    let mut answers = Vec::new();
    for (row, (command, params, function, formula)) in libraries.iter().enumerate() {
        let listed = exec(&mut doc, command, params.clone());
        let names: Vec<&str> = listed.as_array().unwrap().iter().filter_map(|entry| entry["name"].as_str()).collect();
        assert!(names.contains(function), "{command} lists {function}: {names:?}");
        exec(&mut doc, "cell.set", json!({ "cell": format!("A{}", row + 7), "input": formula }));
        answers.push(listed);
    }
    assert!((cell(&mut doc, "A7")["value"].as_f64().unwrap() - 188.712336).abs() < 1e-6, "{}", cell(&mut doc, "A7"));
    assert_eq!(cell(&mut doc, "A8")["value"], json!("big"));
    assert_eq!(cell(&mut doc, "A9")["value"], json!("Kit"));
    assert_eq!(cell(&mut doc, "A10")["value"], json!(46374.0), "the date serial of 18 December 2026");
    assert_eq!(cell(&mut doc, "A11")["value"], json!(200.0));
    assert_eq!(cell(&mut doc, "A12")["value"], json!(17.5));
    assert_eq!(cell(&mut doc, "A13")["value"], json!(2.5));

    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    let results =
        |doc: &mut SheetDocument| ["A5", "B5", "C5", "H1", "A7", "A8", "A9", "A10", "A11", "A12", "A13"].map(|at| cell(doc, at)["value"].clone());
    assert_eq!(results(&mut reopened), results(&mut doc), "the formulas give the same results after the reopen");
    for ((command, params, _, _), listed) in libraries.iter().zip(answers) {
        assert_eq!(exec(&mut reopened, command, params.clone()), listed, "{command} lists the same functions after the reopen");
    }
}

/// Two quarters of four regions in `A1:C5`, for charts.
fn quarters(doc: &mut SheetDocument) {
    exec(
        doc,
        "range.setValues",
        json!({ "range": "A1", "values": [["Region", "Q1", "Q2"], ["North", 10, 14], ["South", 20, 25], ["East", 30, 28], ["West", 40, 45]] }),
    );
}

/// The objects of one list (`charts`, `images`, `shapes`, `sparklines`) that the sheet at `sheet` holds.
fn objects(doc: &mut SheetDocument, sheet: usize, list: &str) -> Vec<Value> {
    model(doc)["sheets"][sheet][list].as_array().cloned().unwrap_or_default()
}

/// The ids of such a list, from the back of the stack to the front.
fn stack(doc: &mut SheetDocument, list: &str) -> Vec<Value> {
    objects(doc, 0, list).iter().map(|object| object["id"].clone()).collect()
}

/// The chart `id` of the first sheet as the workbook holds it.
fn chart(doc: &mut SheetDocument, id: &Value) -> Value {
    let charts = objects(doc, 0, "charts");
    charts.iter().find(|chart| chart["id"] == *id).cloned().unwrap_or_else(|| panic!("no chart {id}: {charts:?}"))
}

/// The axis `id` of a chart.
fn axis(chart: &Value, id: u32) -> Value {
    chart["axes"].as_array().into_iter().flatten().find(|axis| axis["id"] == json!(id)).cloned().unwrap_or_default()
}

/// Runs a command that makes an object and gives the new object's id.
fn make(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    let made = exec(doc, command, params);
    assert!(made["id"].is_u64() || made["id"].is_string(), "{command}: {made}");
    made["id"].clone()
}

/// The object `id` as `drawing.describe` reads it.
fn described(doc: &mut SheetDocument, id: &Value) -> Value {
    exec(doc, "drawing.describe", json!({ "ids": [id] }))["objects"][0].clone()
}

/// Asserts the `x`, `y`, `width` and `height` of a described object, in points.
fn assert_frame(object: &Value, expected: [f64; 4]) {
    for (member, expected) in ["x", "y", "width", "height"].into_iter().zip(expected) {
        let found = object["frame"][member].as_f64().unwrap_or(f64::NAN);
        assert!((found - expected).abs() < 0.01, "`{member}` is {found}, not {expected}: {object}");
    }
}

/// Asserts where an object of the workbook is: its cell's row and column (from zero), then in points how far
/// from that cell's corner it starts, its width and its height.
fn assert_anchor(object: &Value, cell: (u32, u32), lengths: [f64; 4]) {
    let anchor = &object["anchor"];
    assert_eq!(anchor["from"]["cell"], json!({ "row": cell.0, "column": cell.1 }), "{object}");
    let found = [&anchor["from"]["dx"], &anchor["from"]["dy"], &anchor["width"], &anchor["height"]];
    for (found, expected) in found.into_iter().zip(lengths) {
        assert!((found.as_f64().unwrap_or(0.0) - expected).abs() < 0.01, "{found} is not {expected}: {anchor}");
    }
}

#[test]
fn inserted_tables_links_symbols_and_checkboxes_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Item", "Qty"], ["Tea", 2], ["Coffee", 3]] }));
    let made = exec(&mut doc, "table.insert", json!({ "range": "A1:B3", "name": "Stock", "style": "TableStyleMedium9" }));
    assert_eq!(made["table"], json!("Stock"), "{made}");
    exec(&mut doc, "range.setValues", json!({ "range": "D1", "values": [[10, 20], [30, 40]] }));
    let made = exec(&mut doc, "table.insert", json!({ "range": "D1:E2", "header": false, "filter": false, "columnPrefix": "Field" }));
    assert_eq!(made["range"], json!("D1:E3"), "a header row is put over the data: {made}");
    let (stock, plain) = (tables(&mut doc)[0].clone(), tables(&mut doc)[1].clone());
    assert_eq!((stock["name"].clone(), stock["style"].clone()), (json!("Stock"), json!("TableStyleMedium9")), "{stock}");
    assert_eq!((stock["range"].clone(), plain["range"].clone()), (span((0, 2), (0, 1)), span((0, 2), (3, 4))));
    assert_eq!(plain["columns"][1]["name"], json!("Field2"), "{plain}");
    assert_eq!(cell(&mut doc, "D1")["value"], json!("Field1"));
    assert_eq!(cell(&mut doc, "D3")["value"], json!(30.0), "the data moved down a row");

    let link = json!({ "cell": "G1", "target": "https://example.org/guide", "text": "Guide", "tooltip": "Open the guide" });
    exec(&mut doc, "link.insert", link);
    exec(&mut doc, "link.insert", json!({ "cell": "G2", "target": "Sheet1!A1", "text": "Back to the list" }));
    exec(&mut doc, "link.insert", json!({ "cell": "G3", "target": "mailto:team@example.org" }));
    exec(&mut doc, "link.insert", json!({ "cell": "G4", "target": "https://example.com", "text": "Gone" }));
    exec(&mut doc, "link.insert", json!({ "cell": "G4", "remove": true }));
    let links = |doc: &mut SheetDocument| ["G1", "G2", "G3", "G4"].map(|at| cell(doc, at)["hyperlink"].clone());
    let linked = links(&mut doc);
    assert_eq!(linked[0]["target"], json!("https://example.org/guide"), "{linked:?}");
    assert_eq!(linked[0]["tooltip"], json!("Open the guide"), "{linked:?}");
    assert_eq!(linked[1]["target"], json!("Sheet1!A1"), "{linked:?}");
    assert_eq!(linked[2]["target"], json!("mailto:team@example.org"), "{linked:?}");
    assert!(linked[3].is_null(), "the link is removed: {linked:?}");
    assert_eq!(cell(&mut doc, "G1")["value"], json!("Guide"));
    assert_eq!(cell(&mut doc, "G4")["value"], json!("Gone"), "the text stays");

    exec(&mut doc, "cell.set", json!({ "cell": "I1", "input": "Width" }));
    exec(&mut doc, "symbol.insert", json!({ "char": "±", "cell": "I1" }));
    exec(&mut doc, "symbol.insert", json!({ "char": "Ω", "cell": "I2" }));
    assert_eq!(cell(&mut doc, "I1")["value"], json!("Width±"), "the symbol goes after the cell's text");
    assert_eq!(cell(&mut doc, "I2")["value"], json!("Ω"));

    exec(&mut doc, "range.setValues", json!({ "range": "K1", "values": [[null], [true], ["done"]] }));
    let made = exec(&mut doc, "checkbox.insert", json!({ "range": "K1:K3" }));
    assert_eq!(made["ids"], json!(["Sheet1!K1:K3"]), "{made}");
    let boxes = |doc: &mut SheetDocument| {
        ["K1", "K2", "K3"].map(|at| {
            let cell = cell(doc, at);
            (cell["value"].clone(), cell["style"]["checkbox"].clone())
        })
    };
    let ticked = [(json!(false), json!(true)), (json!(true), json!(true)), (json!(false), json!(true))];
    assert_eq!(boxes(&mut doc), ticked, "a cell that held TRUE is ticked, the others are not");

    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(links(&mut reopened), linked);
    assert_eq!(boxes(&mut reopened), ticked);
}

#[test]
fn inserted_charts_and_sparklines_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let kinds = [
        (json!({ "kind": "column" }), "column", Value::Null),
        (json!({ "kind": "column", "subtype": "stacked" }), "column", json!("stacked")),
        (json!({ "kind": "column", "subtype": "stacked100" }), "column", json!("percentStacked")),
        (json!({ "kind": "bar" }), "bar", Value::Null),
        (json!({ "kind": "bar", "subtype": "stacked" }), "bar", json!("stacked")),
        (json!({ "kind": "line" }), "line", Value::Null),
        (json!({ "kind": "line", "subtype": "markers" }), "lineMarkers", Value::Null),
        (json!({ "kind": "line", "subtype": "stacked" }), "line", json!("stacked")),
        (json!({ "kind": "area" }), "area", Value::Null),
        (json!({ "kind": "area", "subtype": "stacked" }), "area", json!("stacked")),
        (json!({ "kind": "radar" }), "radar", Value::Null),
        (json!({ "kind": "pie", "range": "A1:B5" }), "pie", Value::Null),
        (json!({ "kind": "doughnut", "range": "A1:B5" }), "doughnut", Value::Null),
    ];
    for (place, (given, kind, grouping)) in kinds.into_iter().enumerate() {
        let mut params = json!({ "range": "A1:C5", "at": format!("F{}", 1 + 20 * place), "width": 240, "height": 150 });
        params.as_object_mut().unwrap().extend(given.as_object().unwrap().clone());
        let id = make(&mut doc, "chart.insert", params);
        let made = chart(&mut doc, &id);
        assert_eq!((made["kind"].clone(), made["grouping"].clone()), (json!(kind), grouping), "{given}: {made}");
        assert_anchor(&made, (20 * u32::try_from(place).unwrap(), 5), [0.0, 0.0, 240.0, 150.0]);
    }
    let combo = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "combo", "title": "Both quarters", "at": "N1" }));
    exec(&mut doc, "object.setAnchorMode", json!({ "kind": "chart", "id": combo, "mode": "absolute" }));
    let made = chart(&mut doc, &combo);
    let kinds: Vec<Value> = made["series"].as_array().unwrap().iter().map(|series| series["kind"].clone()).collect();
    assert_eq!(kinds, [json!("column"), json!("line")], "{made}");
    assert_eq!(made["title"], json!("Both quarters"));
    assert_eq!(made["source"]["ref"], json!("Sheet1!A1:C5"), "{made}");
    assert_eq!(described(&mut doc, &combo)["placement"]["mode"], json!("absolute"));

    let recommended = make(&mut doc, "chart.recommended", json!({ "range": "A1:C5" }));
    exec(&mut doc, "chart.move", json!({ "chart": recommended, "at": "N21" }));
    assert_eq!(chart(&mut doc, &recommended)["kind"], json!("column"), "a few rows are columns");
    let days: Vec<Value> = (1..=14).map(|day| json!([format!("Day {day}"), day * day])).collect();
    exec(&mut doc, "range.setValues", json!({ "range": "A20", "values": [["Day", "Visits"]] }));
    exec(&mut doc, "range.setValues", json!({ "range": "A21", "values": days }));
    let recommended = make(&mut doc, "chart.recommended", json!({ "range": "A20:B34" }));
    exec(&mut doc, "chart.move", json!({ "chart": recommended, "at": "N41" }));
    let made = chart(&mut doc, &recommended);
    assert_eq!((made["kind"].clone(), made["title"].clone()), (json!("line"), json!("Visits")), "many rows are a line: {made}");

    exec(&mut doc, "sparkline.insert", json!({ "range": "Sheet1!B2:C2", "location": "D2", "kind": "line" }));
    exec(&mut doc, "sparkline.insert", json!({ "range": "Sheet1!B2:C2", "location": "D2", "kind": "column", "markers": true }));
    exec(&mut doc, "sparkline.insert", json!({ "range": "Sheet1!B3:C3", "location": "D3", "kind": "winLoss" }));
    let made = exec(&mut doc, "sparkline.insert", json!({ "range": "Sheet1!B4:C4", "location": "D4" }));
    assert_eq!(made["id"], json!("Sheet1!D4"), "{made}");
    let sparklines = objects(&mut doc, 0, "sparklines");
    let kinds: Vec<Value> = sparklines.iter().map(|sparkline| sparkline["kind"].clone()).collect();
    assert_eq!(kinds, [json!("column"), json!("winLoss"), json!("line")], "one sparkline in a cell: {sparklines:?}");
    assert_eq!((sparklines[0]["source"].clone(), sparklines[0]["markers"].clone()), (json!("Sheet1!B2:C2"), json!(true)), "{sparklines:?}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn inserted_pictures_shapes_and_text_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let bytes = kition_sheet_engine::io::base64_encode(&png());
    let logo = make(&mut doc, "image.insert", json!({ "base64": bytes, "at": "E2", "width": 60, "height": 45, "altText": "Logo" }));
    let spare = make(&mut doc, "image.insert", json!({ "base64": bytes, "at": "E8" }));
    exec(&mut doc, "object.delete", json!({ "kind": "image", "id": spare }));
    exec(&mut doc, "object.move", json!({ "kind": "image", "id": logo, "at": "F4", "dx": 6, "dy": 3, "width": 90, "height": 60 }));
    let mode = exec(&mut doc, "object.setAnchorMode", json!({ "kind": "image", "id": logo, "mode": "moveAndSize" }));
    assert_eq!(mode["mode"], json!("moveAndSize"), "{mode}");
    let images = objects(&mut doc, 0, "images");
    assert_eq!(images.len(), 1, "the other picture is deleted");
    assert_eq!((images[0]["id"].clone(), images[0]["alt"].clone()), (logo.clone(), json!("Logo")));
    assert_eq!(images[0]["data"], json!(bytes), "the picture's own bytes");
    assert_anchor(&images[0], (3, 5), [6.0, 3.0, 90.0, 60.0]);
    let placed = exec(&mut doc, "image.insert", json!({ "base64": bytes, "placement": "cell", "at": "A8", "altText": "Chip" }));
    assert_eq!(placed["cell"], json!("A8"), "{placed}");
    let chip = cell(&mut doc, "A8");
    assert_eq!((chip["kind"].clone(), chip["picture"]["altText"].clone()), (json!("picture"), json!("Chip")), "{chip}");

    let mut shapes = Vec::new();
    for (place, (kind, preset)) in
        [("roundedRectangle", "roundRect"), ("ellipse", "ellipse"), ("triangle", "triangle"), ("line", "line"), ("arrow", "line")]
            .into_iter()
            .enumerate()
    {
        let shape = make(&mut doc, "shape.insert", json!({ "kind": kind, "at": format!("K{}", 2 + 8 * place), "width": 90 }));
        assert_eq!(described(&mut doc, &shape)["geometry"]["preset"], json!(preset), "{kind}");
        shapes.push(shape);
    }
    let arrow = objects(&mut doc, 0, "shapes")[4].clone();
    assert!(arrow["stroke"]["tail"].is_object(), "an arrow is a line with an arrowhead: {arrow}");
    let start = make(
        &mut doc,
        "shape.insert",
        json!({
            "kind": "rectangle", "at": "N2", "text": "Start", "fill": { "color": { "rgb": "#FFE699" } },
            "stroke": { "color": { "rgb": "#7F6000" }, "width": 3 },
        }),
    );
    exec(&mut doc, "object.move", json!({ "kind": "shape", "id": start, "at": "N10", "dx": 9, "dy": 6, "width": 120, "height": 45 }));
    exec(&mut doc, "object.setAnchorMode", json!({ "kind": "shape", "id": start, "mode": "absolute" }));
    let shape = described(&mut doc, &start);
    assert_eq!(shape["text"]["paragraphs"][0]["runs"][0]["text"], json!("Start"), "{shape}");
    assert_eq!(shape["fill"]["color"], json!({ "rgb": "#FFE699" }), "{shape}");
    assert_eq!((shape["stroke"]["color"].clone(), shape["stroke"]["width"].clone()), (json!({ "rgb": "#7F6000" }), json!(3.0)), "{shape}");
    assert_eq!(shape["placement"]["mode"], json!("absolute"), "{shape}");
    let moved = objects(&mut doc, 0, "shapes")[5].clone();
    assert_eq!(moved["id"], start);
    assert_anchor(&moved, (9, 13), [9.0, 6.0, 120.0, 45.0]);

    let note = make(&mut doc, "textBox.insert", json!({ "at": "E12", "width": 120, "height": 60, "text": "First words" }));
    exec(&mut doc, "shape.setText", json!({ "id": note, "text": "Edited words\non two lines" }));
    let paragraphs = |object: &Value| -> Vec<Value> {
        object["text"]["paragraphs"].as_array().into_iter().flatten().map(|paragraph| paragraph["runs"][0]["text"].clone()).collect()
    };
    let text = described(&mut doc, &note);
    assert_eq!(text["kind"], json!("textBox"), "{text}");
    assert_eq!(paragraphs(&text), [json!("Edited words"), json!("on two lines")], "{text}");
    let art = make(&mut doc, "artText.insert", json!({ "at": "E20", "text": "Sale", "warp": "textArchUp" }));
    let text = described(&mut doc, &art);
    assert_eq!(paragraphs(&text), [json!("Sale")], "{text}");
    assert_eq!(text["text"]["warp"]["preset"], json!("textArchUp"), "{text}");
    assert_eq!(text["text"]["paragraphs"][0]["runs"][0]["fontSize"], json!(36.0), "{text}");
    let gone = make(&mut doc, "shape.insert", json!({ "kind": "ellipse", "at": "N30" }));
    exec(&mut doc, "object.delete", json!({ "kind": "shape", "id": gone }));
    shapes.extend([start, note, art]);
    assert_eq!(objects(&mut doc, 0, "shapes").len(), shapes.len(), "the deleted shape is gone and the others stay");

    let sales = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": "E30" }));
    let gone = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "line", "at": "E50" }));
    exec(&mut doc, "object.delete", json!({ "kind": "chart", "id": gone }));
    exec(&mut doc, "object.move", json!({ "kind": "chart", "id": sales, "at": "F32", "dx": 3, "dy": 9, "width": 270, "height": 180 }));
    exec(&mut doc, "object.setAnchorMode", json!({ "kind": "chart", "id": sales, "mode": "moveOnly" }));
    assert_eq!(stack(&mut doc, "charts"), std::slice::from_ref(&sales));
    assert_anchor(&chart(&mut doc, &sales), (31, 5), [3.0, 9.0, 270.0, 180.0]);
    assert_eq!(described(&mut doc, &sales)["placement"]["mode"], json!("moveOnly"));

    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(cell(&mut reopened, "A8"), chip, "the picture in the cell is the same after the reopen");
}

#[test]
fn recommended_pivots_survive_save_and_reopen() {
    let mut doc = new_workbook();
    exec(
        &mut doc,
        "range.setValues",
        json!({ "range": "A1", "values": [
            ["Region", "Product", "Units", "Sales"],
            ["East", "Apples", 10, 100],
            ["West", "Apples", 5, 50],
            ["East", "Pears", 8, 120],
            ["North", "Pears", 2, 30],
            ["West", "Plums", 7, 70],
            ["East", "Plums", 4, 60],
        ] }),
    );
    exec(&mut doc, "sheet.insert", json!({ "name": "Report" }));
    let source = json!({ "source": "Sheet1!$A$1:$D$7" });
    let recommended = exec(&mut doc, "pivot.recommended", source.clone());
    let first = recommended["suggestions"][0].clone();
    assert_eq!(first["title"], json!("Sum of Units by Region"), "{recommended}");
    assert_eq!(exec(&mut doc, "pivot.list", json!({})), json!([]), "a suggestion alone makes nothing");
    exec(&mut doc, "pivot.recommended", json!({ "source": source["source"], "apply": first["index"], "destination": "Report!A3" }));
    let list = exec(&mut doc, "pivot.list", json!({}));
    assert_eq!(list.as_array().map(Vec::len), Some(1), "{list}");
    assert_eq!(list[0]["rows"][0]["field"], json!("Region"), "{list}");
    assert_eq!(list[0]["values"][0]["name"], json!("Sum of Units"), "{list}");
    assert_eq!(value_on(&mut doc, "Report", "A4"), json!("East"));
    assert_eq!(value_on(&mut doc, "Report", "B4"), json!(22.0), "East sold 10 + 8 + 4 units");
    exec(
        &mut doc,
        "pivot.insert",
        json!({ "source": source["source"], "destination": "Report!E3", "name": "By product", "rows": ["Product"], "values": ["Sales"] }),
    );
    assert_eq!(pivot(&mut doc, "By product")["rows"][0]["field"], json!("Product"));
    assert_eq!(value_on(&mut doc, "Report", "F4"), json!(150.0), "apples sold for 100 + 50");

    let list = exec(&mut doc, "pivot.list", json!({}));
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "pivot.list", json!({})), list);
    assert_eq!(exec(&mut reopened, "pivot.recommended", source), recommended, "the same suggestions after the reopen");
    assert_eq!(value_on(&mut reopened, "Report", "B4"), json!(22.0));
}

#[test]
fn chart_layouts_and_elements_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let insert = |doc: &mut SheetDocument, kind: &str, at: &str| make(doc, "chart.insert", json!({ "range": "A1:C5", "kind": kind, "at": at }));
    let sales = insert(&mut doc, "column", "F1");
    let answer = exec(
        &mut doc,
        "chart.set",
        json!({
            "chart": sales, "title": "Units by region", "legend": "left", "dataLabels": true, "gridlines": false, "style": 4,
            "xTitle": "Region", "yTitle": "Units", "at": "G2", "dx": 6, "dy": 3, "width": 300, "height": 180,
        }),
    );
    assert_eq!(answer, json!({ "style": 4 }));
    let set = chart(&mut doc, &sales);
    assert_eq!((set["title"].clone(), set["legend"].clone(), set["style"].clone()), (json!("Units by region"), json!("left"), json!(4)), "{set}");
    assert_eq!(set["labels"]["value"], json!(true), "{set}");
    assert_eq!((axis(&set, 1)["title"].clone(), axis(&set, 2)["title"].clone()), (json!("Region"), json!("Units")), "{set}");
    assert!(axis(&set, 2)["majorGridlines"].is_null(), "{set}");
    assert_anchor(&set, (1, 6), [6.0, 3.0, 300.0, 180.0]);

    let layouts = [
        (json!("right"), false, true, Value::Null),
        (json!("top"), true, false, Value::Null),
        (json!("bottom"), false, true, Value::Null),
        (json!("bottom"), true, false, Value::Null),
        (Value::Null, false, true, json!("Axis Title")),
        (json!("right"), false, true, json!("Axis Title")),
    ];
    for (place, (legend, labels, gridlines, title)) in layouts.into_iter().enumerate() {
        let id = insert(&mut doc, "column", &format!("F{}", 21 + 20 * place));
        exec(&mut doc, "chart.quickLayout", json!({ "chart": id, "layout": place + 1 }));
        let made = chart(&mut doc, &id);
        assert_eq!(made["legend"], legend, "layout {}: {made}", place + 1);
        assert_eq!(made["labels"]["value"] == json!(true), labels, "layout {}: {made}", place + 1);
        assert_eq!(axis(&made, 2)["majorGridlines"].is_object(), gridlines, "layout {}: {made}", place + 1);
        assert_eq!((axis(&made, 1)["title"].clone(), axis(&made, 2)["title"].clone()), (title.clone(), title), "layout {}: {made}", place + 1);
    }

    let line = insert(&mut doc, "line", "P1");
    let element = |doc: &mut SheetDocument, id: &Value, name: &str, shown: bool| {
        exec(doc, "chart.addElement", json!({ "chart": id, "element": name, "shown": shown }));
    };
    exec(&mut doc, "chart.set", json!({ "chart": line, "title": "" }));
    for name in ["title", "dataLabels", "axisTitles", "smooth"] {
        element(&mut doc, &line, name, true);
    }
    exec(&mut doc, "chart.addElement", json!({ "chart": line, "element": "legend", "position": "top" }));
    element(&mut doc, &line, "gridlines", false);
    let made = chart(&mut doc, &line);
    assert_eq!((made["title"].clone(), made["legend"].clone()), (json!("Chart Title"), json!("top")), "{made}");
    assert_eq!(made["labels"]["value"], json!(true), "{made}");
    assert_eq!((axis(&made, 1)["title"].clone(), axis(&made, 2)["title"].clone()), (json!("Axis Title"), json!("Axis Title")), "{made}");
    assert!(axis(&made, 2)["majorGridlines"].is_null(), "{made}");
    assert!(made["series"].as_array().unwrap().iter().all(|series| series["smooth"] == json!(true)), "{made}");
    let bare = insert(&mut doc, "column", "P21");
    exec(&mut doc, "chart.quickLayout", json!({ "chart": bare, "layout": 6 }));
    for name in ["legend", "gridlines", "axisTitles"] {
        element(&mut doc, &bare, name, false);
    }
    let made = chart(&mut doc, &bare);
    assert!(made["legend"].is_null() && axis(&made, 2)["majorGridlines"].is_null() && axis(&made, 1)["title"].is_null(), "{made}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn chart_data_types_and_places_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    exec(&mut doc, "sheet.insert", json!({ "name": "Charts" }));
    exec(&mut doc, "sheet.activate", json!({ "sheet": 0 }));
    let insert = |doc: &mut SheetDocument, range: &str, at: &str| make(doc, "chart.insert", json!({ "range": range, "kind": "column", "at": at }));
    let names = |chart: &Value| -> Vec<Value> { chart["series"].as_array().unwrap().iter().map(|series| series["name"]["ref"].clone()).collect() };

    let wider = insert(&mut doc, "A1:B5", "F1");
    assert_eq!(names(&chart(&mut doc, &wider)), [json!("Sheet1!$B$1")]);
    exec(&mut doc, "chart.selectData", json!({ "chart": wider, "range": "Sheet1!A1:C5" }));
    let made = chart(&mut doc, &wider);
    assert_eq!(names(&made), [json!("Sheet1!$B$1"), json!("Sheet1!$C$1")], "{made}");
    assert_eq!(made["source"]["ref"], json!("Sheet1!A1:C5"), "{made}");
    assert_eq!(made["series"][1]["values"]["ref"], json!("Sheet1!$C$2:$C$5"), "{made}");
    let switched = insert(&mut doc, "A1:C5", "F21");
    exec(&mut doc, "chart.switchRowColumn", json!({ "chart": switched }));
    let made = chart(&mut doc, &switched);
    assert_eq!(names(&made), ["$A$2", "$A$3", "$A$4", "$A$5"].map(|at| json!(format!("Sheet1!{at}"))), "each region is a series: {made}");
    assert_eq!(made["byRows"], json!(true), "{made}");
    assert_eq!(made["series"][0]["categories"]["ref"], json!("Sheet1!$B$1:$C$1"), "{made}");

    let retyped = insert(&mut doc, "A1:C5", "F41");
    exec(&mut doc, "chart.changeType", json!({ "chart": retyped, "kind": "area", "subtype": "stacked" }));
    let made = chart(&mut doc, &retyped);
    assert_eq!((made["kind"].clone(), made["grouping"].clone()), (json!("area"), json!("stacked")), "{made}");
    let line = insert(&mut doc, "A1:C5", "F61");
    exec(&mut doc, "chart.set", json!({ "chart": line, "kind": "lineMarkers" }));
    assert_eq!(chart(&mut doc, &line)["kind"], json!("lineMarkers"));

    let moved = insert(&mut doc, "A1:C5", "F81");
    exec(&mut doc, "chart.move", json!({ "chart": moved, "sheet": "Charts", "at": "B2" }));
    let there = objects(&mut doc, 1, "charts");
    assert_eq!(there.iter().map(|chart| chart["id"].clone()).collect::<Vec<_>>(), [moved], "the chart is on the other sheet");
    assert_eq!(there[0]["anchor"]["from"]["cell"], json!({ "row": 1, "column": 1 }), "{there:?}");
    assert_eq!(names(&there[0])[0], json!("Sheet1!$B$1"), "its data stay where they are: {there:?}");
    exec(&mut doc, "chart.move", json!({ "chart": wider, "at": "P1" }));
    assert_eq!(chart(&mut doc, &wider)["anchor"]["from"]["cell"], json!({ "row": 0, "column": 15 }));
    let gone = insert(&mut doc, "A1:C5", "P21");
    exec(&mut doc, "chart.delete", json!({ "chart": gone }));
    assert_eq!(stack(&mut doc, "charts"), [switched, retyped, line, wider], "the moved chart is in front and the deleted one is gone");
    assert_survives_save_and_reopen(&mut doc);

    // A bar chart's axes are read on the sides a bar chart has them: the type is compared, not the axes.
    let bars = insert(&mut doc, "A1:C5", "P41");
    exec(&mut doc, "chart.changeType", json!({ "chart": bars, "kind": "bar", "subtype": "stacked100" }));
    let mut reopened = save_and_reopen(&mut doc);
    for doc in [&mut doc, &mut reopened] {
        let made = chart(doc, &bars);
        assert_eq!((made["kind"].clone(), made["grouping"].clone()), (json!("bar"), json!("percentStacked")), "{made}");
    }
}

#[test]
fn chart_and_shape_colours_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let red = json!({ "rgb": "#C00000" });
    let green = json!({ "rgb": "#70AD47" });
    let blue = json!({ "rgb": "#4472C4" });
    let colours = |doc: &mut SheetDocument, id: &Value| -> Vec<Value> {
        let chart = described(doc, id)["chart"].clone();
        chart["series"].as_array().unwrap().iter().map(|series| series["color"].clone()).collect()
    };
    let columns = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": "F1" }));
    exec(&mut doc, "chart.changeColors", json!({ "chart": columns, "colors": [red, green] }));
    assert_eq!(colours(&mut doc, &columns), [red.clone(), green.clone()]);
    exec(&mut doc, "chart.formatSelection", json!({ "chart": columns, "series": 1, "color": blue }));
    assert_eq!(colours(&mut doc, &columns), [red.clone(), blue.clone()]);
    exec(&mut doc, "chart.shapeFill", json!({ "kind": "series", "chart": columns, "series": 0, "color": green }));
    assert_eq!(colours(&mut doc, &columns), [green.clone(), blue.clone()]);
    let palette = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "bar", "at": "F21" }));
    exec(&mut doc, "chart.changeColors", json!({ "chart": palette, "palette": "accent2" }));
    let accents = colours(&mut doc, &palette);
    assert!(accents.iter().all(|colour| colour["theme"] == json!("accent2")) && accents[0] != accents[1], "two shades of one accent: {accents:?}");
    let automatic = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": "F41" }));
    exec(&mut doc, "chart.changeColors", json!({ "chart": automatic, "colors": [red, green] }));
    exec(&mut doc, "chart.changeColors", json!({ "chart": automatic, "palette": "colorful" }));
    assert_eq!(colours(&mut doc, &automatic), [Value::Null, Value::Null], "the colourful palette is the theme's own");
    let pie = make(&mut doc, "chart.insert", json!({ "range": "A1:B5", "kind": "pie", "at": "F61" }));
    exec(&mut doc, "chart.changeColors", json!({ "chart": pie, "colors": [red, green, blue] }));
    let points = chart(&mut doc, &pie)["series"][0]["points"].clone();
    assert_eq!(points.as_array().map(Vec::len), Some(4), "each slice has its colour: {points}");
    assert_eq!((points[0]["fill"]["color"].clone(), points[3]["fill"]["color"].clone()), (red.clone(), red.clone()), "{points}");

    let painted = make(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "P1" }));
    exec(&mut doc, "chart.shapeFill", json!({ "kind": "shape", "id": painted, "color": green }));
    exec(&mut doc, "chart.shapeOutline", json!({ "kind": "shape", "id": painted, "color": red }));
    let shape = described(&mut doc, &painted);
    assert_eq!((shape["fill"]["color"].clone(), shape["stroke"]["color"].clone()), (green, red), "{shape}");
    let clear = make(&mut doc, "shape.insert", json!({ "kind": "ellipse", "at": "P11" }));
    exec(&mut doc, "chart.shapeFill", json!({ "kind": "shape", "id": clear, "color": null }));
    exec(&mut doc, "chart.shapeOutline", json!({ "kind": "shape", "id": clear, "color": null }));
    let shape = described(&mut doc, &clear);
    assert_eq!((shape["fill"].clone(), shape["stroke"].clone()), (json!({ "none": true }), json!({ "none": true })), "{shape}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn drawing_objects_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let frame = |x: u32, y: u32, width: u32, height: u32| json!({ "x": x, "y": y, "width": width, "height": height });
    let plan = make(
        &mut doc,
        "drawing.insert",
        json!({
            "kind": "shape", "geometry": { "preset": "roundRect" }, "frame": frame(300, 30, 120, 60),
            "fill": { "color": { "rgb": "#DDEBF7" } }, "stroke": { "color": { "rgb": "#1F4E78" }, "width": 1.5 }, "text": "Plan",
        }),
    );
    let note = make(
        &mut doc,
        "drawing.insert",
        json!({ "kind": "textBox", "frame": frame(300, 150, 150, 60), "placement": { "kind": "cell", "mode": "absolute" }, "text": "A note" }),
    );
    let bent = make(&mut doc, "drawing.insert", json!({ "kind": "textBox", "frame": frame(600, 30, 150, 60), "text": "Bent" }));
    let gone = make(&mut doc, "drawing.insert", json!({ "geometry": { "preset": "ellipse" }, "frame": frame(600, 150, 60, 60) }));
    let sales = make(
        &mut doc,
        "drawing.insert",
        json!({ "kind": "chart", "range": "A1:C5", "chart": { "kind": "bar", "title": "Units", "legend": "right" }, "frame": frame(300, 300, 240, 150) }),
    );
    let bytes = kition_sheet_engine::io::base64_encode(&png());
    let logo = make(&mut doc, "image.insert", json!({ "base64": bytes, "at": "A10", "altText": "Logo" }));
    let media = described(&mut doc, &logo)["picture"]["media"].clone();
    let copy = make(
        &mut doc,
        "drawing.insert",
        json!({ "kind": "picture", "picture": { "media": media, "description": "A copy" }, "frame": frame(600, 300, 60, 45) }),
    );

    exec(&mut doc, "drawing.transform", json!({ "ids": [plan], "dx": 30, "dy": 15, "rotateBy": 30, "flipH": true }));
    exec(&mut doc, "drawing.transform", json!({ "ids": [note], "frame": { "width": 180, "height": 75 } }));
    let answer = exec(&mut doc, "drawing.transform", json!({ "ids": [sales, copy], "dx": 15 }));
    assert_eq!(answer["frames"].as_array().map(Vec::len), Some(2), "{answer}");
    exec(
        &mut doc,
        "drawing.format",
        json!({ "ids": [plan, note], "fill": { "color": { "rgb": "#FFE699" } }, "stroke": { "color": { "rgb": "#7F6000" }, "width": 3 } }),
    );
    exec(&mut doc, "drawing.format", json!({ "ids": [plan], "geometry": { "preset": "hexagon" } }));
    let words = json!({ "verticalAlign": "center", "paragraphs": [
        { "align": "center", "runs": [
            { "text": "Q3 ", "bold": true, "fontSize": 14, "color": { "rgb": "#C00000" } },
            { "text": "results", "italic": true },
        ] },
        { "runs": [{ "text": "Second line" }] },
    ] });
    exec(&mut doc, "drawing.text", json!({ "ids": [note], "text": words }));
    exec(&mut doc, "drawing.text", json!({ "ids": [bent], "warp": { "preset": "textWave1" } }));
    let deleted = exec(&mut doc, "drawing.delete", json!({ "ids": [gone] }));
    assert_eq!(deleted, json!({ "deleted": 1 }));

    let shape = described(&mut doc, &plan);
    assert_frame(&shape, [330.0, 45.0, 120.0, 60.0]);
    assert_eq!((shape["frame"]["rotation"].clone(), shape["frame"]["flipH"].clone()), (json!(30.0), json!(true)), "{shape}");
    assert_eq!(shape["geometry"]["preset"], json!("hexagon"), "{shape}");
    assert_eq!((shape["fill"]["color"].clone(), shape["stroke"]["width"].clone()), (json!({ "rgb": "#FFE699" }), json!(3.0)), "{shape}");
    assert_eq!(shape["text"]["paragraphs"][0]["runs"][0]["text"], json!("Plan"), "{shape}");
    let shape = described(&mut doc, &note);
    assert_frame(&shape, [300.0, 150.0, 180.0, 75.0]);
    assert_eq!(shape["placement"]["mode"], json!("absolute"), "{shape}");
    assert_eq!(shape["text"]["verticalAlign"], json!("center"), "{shape}");
    let runs = &shape["text"]["paragraphs"][0]["runs"];
    assert_eq!((runs[0]["bold"].clone(), runs[0]["fontSize"].clone()), (json!(true), json!(14.0)), "{shape}");
    assert_eq!((runs[0]["color"].clone(), runs[1]["italic"].clone()), (json!({ "rgb": "#C00000" }), json!(true)), "{shape}");
    assert_eq!(shape["text"]["paragraphs"][1]["runs"][0]["text"], json!("Second line"), "{shape}");
    assert_eq!(described(&mut doc, &bent)["text"]["warp"]["preset"], json!("textWave1"));
    let object = described(&mut doc, &sales);
    assert_frame(&object, [315.0, 300.0, 240.0, 150.0]);
    assert_eq!((object["chart"]["kind"].clone(), object["chart"]["legend"].clone()), (json!("bar"), json!("right")), "{object}");
    let object = described(&mut doc, &copy);
    assert_frame(&object, [615.0, 300.0, 60.0, 45.0]);
    assert_eq!((object["picture"]["media"].clone(), object["picture"]["description"].clone()), (media, json!("A copy")), "{object}");

    let all = json!({ "ids": [plan, note, bent, sales, logo, copy] });
    let before = exec(&mut doc, "drawing.describe", all.clone());
    assert_eq!(objects(&mut doc, 0, "shapes").len(), 3, "the deleted shape is gone");
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "drawing.describe", all), before, "every object is described the same after the reopen");
}

#[test]
fn connected_and_grouped_shapes_survive_save_and_reopen() {
    let mut doc = new_workbook();
    let insert = |doc: &mut SheetDocument, preset: &str, x: u32, y: u32| {
        make(doc, "drawing.insert", json!({ "geometry": { "preset": preset }, "frame": { "x": x, "y": y, "width": 90, "height": 45 } }))
    };
    let first = insert(&mut doc, "rect", 60, 45);
    let second = insert(&mut doc, "rect", 300, 165);
    let third = insert(&mut doc, "ellipse", 540, 45);
    let elbow = make(
        &mut doc,
        "drawing.connect",
        json!({ "from": first, "to": second, "fromSite": 3, "toSite": 1, "geometry": { "preset": "bentConnector3" } }),
    );
    let straight = make(&mut doc, "drawing.connect", json!({ "from": first, "to": second }));
    exec(&mut doc, "drawing.reconnect", json!({ "ids": [straight], "end": "end", "to": third, "site": 1 }));
    exec(&mut doc, "drawing.reconnect", json!({ "ids": [straight], "end": "start", "to": second, "site": 0 }));
    let loose = make(&mut doc, "drawing.connect", json!({ "from": first, "to": third, "fromSite": 2, "toSite": 2 }));
    exec(&mut doc, "drawing.reconnect", json!({ "ids": [loose], "end": "end", "point": [450, 300] }));
    exec(&mut doc, "drawing.transform", json!({ "ids": [third], "dy": 30 }));
    let line = described(&mut doc, &elbow);
    assert_eq!(line["geometry"]["preset"], json!("bentConnector3"), "{line}");
    assert_eq!(line["connection"], json!({ "start": { "id": first, "site": 3 }, "end": { "id": second, "site": 1 } }), "{line}");
    assert_frame(&line, [150.0, 67.5, 150.0, 120.0]);
    let line = described(&mut doc, &straight);
    assert_eq!((line["connection"]["start"]["id"].clone(), line["connection"]["end"]["id"].clone()), (second, third), "{line}");
    let line = described(&mut doc, &loose);
    assert_eq!((line["connection"]["start"]["id"].clone(), line["connection"]["end"].clone()), (first, Value::Null), "one end is free: {line}");
    assert_frame(&line, [105.0, 90.0, 345.0, 210.0]);

    let (one, two) = (insert(&mut doc, "rect", 60, 345), insert(&mut doc, "triangle", 210, 375));
    let group = make(&mut doc, "drawing.group", json!({ "ids": [one, two] }));
    exec(&mut doc, "drawing.transform", json!({ "ids": [group], "dx": 30, "dy": 15 }));
    let grouped = described(&mut doc, &group);
    assert_eq!((grouped["kind"].clone(), grouped["members"].clone()), (json!("group"), json!([one, two])), "{grouped}");
    assert_frame(&grouped, [90.0, 360.0, 240.0, 75.0]);
    assert_frame(&described(&mut doc, &two), [240.0, 390.0, 90.0, 45.0]);
    let (three, four) = (insert(&mut doc, "rect", 390, 345), insert(&mut doc, "ellipse", 540, 345));
    let apart = make(&mut doc, "drawing.group", json!({ "ids": [three, four] }));
    exec(&mut doc, "drawing.transform", json!({ "ids": [apart], "dy": 30 }));
    let members = exec(&mut doc, "drawing.ungroup", json!({ "ids": [apart] }));
    assert_eq!(members, json!({ "ids": [three, four] }));
    assert_frame(&described(&mut doc, &four), [540.0, 375.0, 90.0, 45.0]);

    let all = json!({ "ids": [elbow, straight, loose, group, one, two, three, four] });
    let before = exec(&mut doc, "drawing.describe", all.clone());
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "drawing.describe", all), before, "the connectors and the group are described the same after the reopen");
}

#[test]
fn arranged_objects_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let bytes = kition_sheet_engine::io::base64_encode(&png());
    let shape = |doc: &mut SheetDocument, at: &str, width: u32| {
        make(doc, "shape.insert", json!({ "kind": "rectangle", "at": at, "width": width, "height": 36 }))
    };
    let (a, b, c, d) = (shape(&mut doc, "E2", 60), shape(&mut doc, "F6", 90), shape(&mut doc, "G10", 120), shape(&mut doc, "H14", 60));
    let picture = |doc: &mut SheetDocument, at: &str, height: u32| {
        make(doc, "image.insert", json!({ "base64": bytes, "at": at, "width": 60, "height": height }))
    };
    let (low, high) = (picture(&mut doc, "A10", 30), picture(&mut doc, "C12", 60));
    let graph = |doc: &mut SheetDocument, at: &str| make(doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": at }));
    let (under, over) = (graph(&mut doc, "K1"), graph(&mut doc, "L5"));

    exec(&mut doc, "arrange.bringForward", json!({ "kind": "shape", "id": a }));
    assert_eq!(stack(&mut doc, "shapes"), [b.clone(), a.clone(), c.clone(), d.clone()], "one step forward");
    exec(&mut doc, "arrange.sendBackward", json!({ "kind": "shape", "id": d, "toBack": true }));
    assert_eq!(stack(&mut doc, "shapes"), [d.clone(), b.clone(), a.clone(), c.clone()], "behind all the others");
    exec(&mut doc, "arrange.bringForward", json!({ "kind": "image", "id": low, "toFront": true }));
    assert_eq!(stack(&mut doc, "images"), [high.clone(), low.clone()]);
    exec(&mut doc, "arrange.sendBackward", json!({ "kind": "chart", "id": over }));
    assert_eq!(stack(&mut doc, "charts"), [over.clone(), under.clone()]);
    exec(&mut doc, "drawing.arrange", json!({ "ids": [b], "order": "front" }));
    assert_eq!(stack(&mut doc, "shapes"), [d.clone(), a.clone(), c.clone(), b.clone()]);
    exec(&mut doc, "drawing.arrange", json!({ "ids": [under], "order": "back" }));
    assert_eq!(stack(&mut doc, "charts"), [under.clone(), over.clone()]);

    let edges = |doc: &mut SheetDocument, id: &Value| -> [f64; 4] {
        let frame = described(doc, id)["frame"].clone();
        let [x, y, width, height] = ["x", "y", "width", "height"].map(|member| frame[member].as_f64().unwrap());
        [x, y, x + width, y + height]
    };
    let near = |found: f64, expected: f64| (found - expected).abs() < 0.01;
    let right = edges(&mut doc, &c)[2];
    exec(&mut doc, "arrange.align", json!({ "kind": "shape", "ids": [a, c], "horizontal": "right" }));
    assert!(near(edges(&mut doc, &a)[2], right) && near(edges(&mut doc, &c)[2], right), "both end where the one further right did");
    let bottom = edges(&mut doc, &high)[3];
    exec(&mut doc, "arrange.align", json!({ "kind": "image", "ids": [low, high], "vertical": "bottom" }));
    assert!(near(edges(&mut doc, &low)[3], bottom) && near(edges(&mut doc, &high)[3], bottom), "both end where the lower one did");
    let left = edges(&mut doc, &b)[0];
    exec(&mut doc, "arrange.group", json!({ "kind": "shape", "ids": [b, d] }));
    assert!(near(edges(&mut doc, &b)[0], left) && near(edges(&mut doc, &d)[0], left), "Group lines the shapes up on the left");
    exec(&mut doc, "arrange.rotate", json!({ "kind": "shape", "id": a, "flip": "horizontal" }));
    exec(&mut doc, "arrange.rotate", json!({ "kind": "shape", "id": b, "flip": "vertical" }));
    exec(&mut doc, "arrange.rotate", json!({ "kind": "shape", "id": d }));
    assert_eq!(described(&mut doc, &a)["frame"]["flipH"], json!(true));
    assert_eq!(described(&mut doc, &b)["frame"]["flipV"], json!(true));
    let turned = described(&mut doc, &d);
    assert_eq!((turned["frame"]["width"].clone(), turned["frame"]["height"].clone()), (json!(36.0), json!(60.0)), "{turned}");

    let pane = exec(&mut doc, "arrange.selectionPane", json!({}));
    let listed: Vec<(Value, Value)> = pane.as_array().unwrap().iter().map(|entry| (entry["kind"].clone(), entry["id"].clone())).collect();
    let kinds = ["shape", "shape", "shape", "shape", "image", "image", "chart", "chart"].map(|kind| json!(kind));
    assert_eq!(listed, kinds.into_iter().zip([d, a, c, b, high, low, under, over]).collect::<Vec<_>>(), "{pane}");
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "arrange.selectionPane", json!({})), pane, "the Selection pane lists the same after the reopen");
}

#[test]
fn described_chart_changes_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let (first, second) = (json!([10, 20, 30, 40]), json!([14, 25, 28, 45]));
    let columns = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": "F1" }));
    exec(
        &mut doc,
        "drawing.chart",
        json!({
            "ids": [columns], "title": "Units by region", "legend": "right", "labels": { "value": true, "position": "insideEnd" },
            "text": { "fontSize": 12, "color": { "rgb": "#333333" }, "fontFamily": "Arial", "bold": true },
            "axes": [
                { "id": 1, "title": "Region", "hidden": true },
                { "id": 2, "title": "Units", "min": 0, "max": 60, "major": 20, "numberFormat": "0.0", "majorGridlines": null },
            ],
            "categories": ["North", "South", "East", "West"],
            "series": [
                {
                    "name": "Q1", "values": first, "color": { "rgb": "#4472C4" }, "trendline": { "kind": "linear", "forward": 1 },
                    "points": [{ "index": 2, "fill": { "color": { "rgb": "#C00000" } } }],
                },
                { "name": "Q2", "values": second, "errorBars": { "kind": "fixedValue", "value": 2 } },
            ],
        }),
    );
    let made = described(&mut doc, &columns)["chart"].clone();
    assert_eq!((made["title"].clone(), made["legend"].clone()), (json!("Units by region"), json!("right")), "{made}");
    assert_eq!((made["labels"]["value"].clone(), made["labels"]["position"].clone()), (json!(true), json!("insideEnd")), "{made}");
    assert_eq!((made["text"]["fontSize"].clone(), made["text"]["fontFamily"].clone()), (json!(12.0), json!("Arial")), "{made}");
    assert_eq!(axis(&made, 1)["hidden"], json!(true), "{made}");
    let values = axis(&made, 2);
    assert_eq!((values["max"].clone(), values["major"].clone(), values["numberFormat"].clone()), (json!(60.0), json!(20.0), json!("0.0")), "{made}");
    assert!(values["majorGridlines"].is_null(), "{made}");
    assert_eq!(made["series"][0]["points"][0]["index"], json!(2), "{made}");
    assert_eq!(made["series"][0]["trendline"]["forward"], json!(1.0), "{made}");
    assert_eq!(made["series"][1]["errorBars"], json!({ "kind": "fixedValue", "value": 2.0 }), "{made}");

    let line = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": "F21" }));
    exec(
        &mut doc,
        "drawing.chart",
        json!({
            "ids": [line], "kind": "line", "legend": null, "labels": { "value": true, "position": "top" },
            "series": [
                { "name": "Q1", "values": first, "lineWidth": 3, "marker": "diamond", "smooth": true },
                { "name": "Q2", "values": second, "trendline": { "kind": "movingAverage", "period": 2 } },
            ],
        }),
    );
    let made = described(&mut doc, &line)["chart"].clone();
    assert_eq!((made["kind"].clone(), made["legend"].clone()), (json!("line"), Value::Null), "{made}");
    let series = &made["series"][0];
    assert_eq!(
        (series["lineWidth"].clone(), series["marker"].clone(), series["smooth"].clone()),
        (json!(3.0), json!("diamond"), json!(true)),
        "{made}"
    );
    assert_eq!(made["series"][1]["trendline"]["kind"], json!("movingAverage"), "{made}");

    let mixed = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": "F41" }));
    exec(
        &mut doc,
        "drawing.chart",
        json!({
            "ids": [mixed],
            "series": [{ "name": "Q1", "values": first, "kind": "column" }, { "name": "Q2", "values": second, "kind": "line", "secondary": true }],
            "axes": [{ "id": 4, "title": "Second quarter", "min": 0, "max": 50 }],
        }),
    );
    let made = described(&mut doc, &mixed)["chart"].clone();
    assert_eq!((made["series"][1]["kind"].clone(), made["series"][1]["secondary"].clone()), (json!("line"), json!(true)), "{made}");
    assert_eq!((axis(&made, 4)["title"].clone(), axis(&made, 4)["max"].clone()), (json!("Second quarter"), json!(50.0)), "{made}");

    let all = json!({ "ids": [columns, line, mixed] });
    let before = exec(&mut doc, "drawing.describe", all.clone());
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(exec(&mut reopened, "drawing.describe", all), before, "the charts are described the same after the reopen");
}

#[test]
fn ink_strokes_survive_save_and_reopen() {
    let mut doc = new_workbook();
    let drawn = exec(
        &mut doc,
        "drawing.ink",
        json!({ "strokes": [
            { "tool": "pen", "color": { "rgb": "#C00000" }, "width": 1.5, "points": [[60, 60], [120, 90], [180, 60]] },
            { "tool": "pencil", "color": { "rgb": "#595959" }, "width": 1, "points": [[60, 150], [180, 150]] },
            { "tool": "highlighter", "color": { "rgb": "#FFFF00" }, "width": 12, "points": [[60, 210], [180, 210]] },
            { "tool": "pen", "color": { "rgb": "#1F5FC9" }, "width": 2, "points": [[300, 60], [300, 120]] },
        ] }),
    );
    let ids = drawn["ids"].as_array().unwrap().clone();
    assert_eq!(ids.len(), 4, "{drawn}");
    let erased = exec(&mut doc, "drawing.erase", json!({ "path": [[120, 135], [120, 165]] }));
    assert_eq!(erased, json!({ "erased": 1, "ids": [ids[1]] }), "the eraser takes the stroke that its path crosses");
    let erased = exec(&mut doc, "drawing.erase", json!({ "x": 303, "y": 90, "radius": 6 }));
    assert_eq!(erased, json!({ "erased": 1, "ids": [ids[3]] }));
    assert_eq!(objects(&mut doc, 0, "shapes").len(), 2, "the other strokes stay");
    let stroke = |doc: &mut SheetDocument, id: &Value| {
        let object = described(doc, id);
        assert_eq!(object["kind"], json!("ink"), "{object}");
        object["ink"][0].clone()
    };
    let pen = stroke(&mut doc, &ids[0]);
    assert_eq!((pen["tool"].clone(), pen["color"].clone(), pen["width"].clone()), (json!("pen"), json!({ "rgb": "#C00000" }), json!(1.5)), "{pen}");
    for (point, expected) in pen["points"].as_array().unwrap().iter().zip([[60.0, 60.0], [120.0, 90.0], [180.0, 60.0]]) {
        let near = |n: usize| (point[n].as_f64().unwrap() - expected[n]).abs() < 0.01;
        assert!(near(0) && near(1), "{pen}");
    }
    let marked = stroke(&mut doc, &ids[2]);
    assert_eq!((marked["tool"].clone(), marked["width"].clone()), (json!("highlighter"), json!(12.0)), "{marked}");
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!((stroke(&mut reopened, &ids[0]), stroke(&mut reopened, &ids[2])), (pen, marked), "the strokes are the same ink after the reopen");
}

#[test]
fn pens_and_ink_turned_into_shapes_survive_save_and_reopen() {
    let mut doc = new_workbook();
    let stroke = |doc: &mut SheetDocument, points: Value| make(doc, "ink.stroke", json!({ "points": points }));
    let look = |doc: &mut SheetDocument, id: &Value| {
        let stroke = described(doc, id)["ink"][0].clone();
        (stroke["tool"].clone(), stroke["color"].clone(), stroke["width"].clone())
    };
    let red = json!({ "rgb": "#C00000" });
    exec(&mut doc, "ink.pen", json!({ "color": red, "width": 3 }));
    let pen = stroke(&mut doc, json!([[60, 60], [120, 90], [180, 60]]));
    exec(&mut doc, "ink.pencil", json!({ "width": 1.5 }));
    let pencil = stroke(&mut doc, json!([[60, 120], [180, 135]]));
    let square = stroke(&mut doc, json!([[300, 60], [360, 60], [360, 120], [300, 120], [300, 60]]));
    exec(&mut doc, "ink.highlighter", json!({}));
    let marker = stroke(&mut doc, json!([[60, 180], [180, 180]]));
    let picked = exec(&mut doc, "ink.pen", json!({ "color": red, "width": 3 }));
    assert_eq!(picked, json!({ "tool": "pen", "color": red, "width": 3.0 }));
    let triangle = stroke(&mut doc, json!([[420, 120], [450, 60], [480, 120], [420, 120]]));
    let line = stroke(&mut doc, json!([[300, 180], [420, 210]]));
    let drawn = [&pen, &pencil, &marker].map(|id| look(&mut doc, id));
    assert_eq!(drawn[0], (json!("pen"), red.clone(), json!(3.0)));
    assert_eq!(drawn[1], (json!("pencil"), json!({ "rgb": "#595959" }), json!(1.5)));
    assert_eq!(drawn[2], (json!("highlighter"), json!({ "rgb": "#FFFF00" }), json!(12.0)));

    let turned = exec(&mut doc, "ink.toShape", json!({}));
    assert_eq!(turned, json!({ "id": line, "kind": "shape", "preset": "line" }), "the last stroke when none is named");
    for (id, preset) in [(&square, "rect"), (&triangle, "triangle")] {
        let turned = exec(&mut doc, "ink.toShape", json!({ "id": id }));
        assert_eq!(turned["preset"], json!(preset), "{turned}");
    }
    let shape = described(&mut doc, &triangle);
    assert_eq!((shape["kind"].clone(), shape["geometry"]["preset"].clone()), (json!("shape"), json!("triangle")), "{shape}");
    assert_eq!((shape["stroke"]["color"].clone(), shape["stroke"]["width"].clone()), (red, json!(3.0)), "it is drawn with the stroke's pen: {shape}");
    assert_eq!(shape["fill"], json!({ "none": true }), "{shape}");
    assert_frame(&shape, [420.0, 60.0, 60.0, 60.0]);
    assert_survives_save_and_reopen(&mut doc);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!([&pen, &pencil, &marker].map(|id| look(&mut reopened, id)), drawn, "each stroke keeps its pen after the reopen");
}

#[test]
fn a_removed_chart_title_stays_removed_after_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let insert = |doc: &mut SheetDocument, at: &str| make(doc, "chart.insert", json!({ "range": "A1:B5", "kind": "column", "at": at }));
    let removed = insert(&mut doc, "F1");
    assert_eq!(chart(&mut doc, &removed)["title"], json!("Q1"));
    exec(&mut doc, "chart.addElement", json!({ "chart": removed, "element": "title", "shown": false }));
    // Without a title of its own, a chart of one series shows that series' name.
    let automatic = insert(&mut doc, "F21");
    exec(&mut doc, "chart.set", json!({ "chart": automatic, "title": null }));
    let titles = |doc: &mut SheetDocument| [&removed, &automatic].map(|id| chart(doc, id)["title"].clone());
    assert_eq!(titles(&mut doc), [json!(""), Value::Null]);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(titles(&mut reopened), [json!(""), Value::Null], "a title that was removed does not come back as the series' name");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn a_data_label_number_format_survives_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    let sales = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": "F1" }));
    exec(
        &mut doc,
        "drawing.chart",
        json!({ "ids": [sales], "labels": { "value": true, "position": "outsideEnd", "numberFormat": "0.0\" units\"" } }),
    );
    let labels = json!({ "value": true, "position": "outsideEnd", "numberFormat": "0.0\" units\"" });
    assert_eq!(described(&mut doc, &sales)["chart"]["labels"], labels);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(described(&mut reopened, &sales)["chart"]["labels"], labels);
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn a_shape_inserted_with_its_own_fill_and_outline_survives_save_and_reopen() {
    let mut doc = new_workbook();
    let fill = json!({ "color": { "rgb": "#FFE699" } });
    let stroke = json!({ "color": { "rgb": "#7F6000" }, "width": 3 });
    let both = make(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "B2", "fill": fill, "stroke": stroke }));
    let bare = make(&mut doc, "shape.insert", json!({ "kind": "ellipse", "at": "B12", "fill": { "none": true } }));
    let shape = described(&mut doc, &both);
    assert_eq!(shape["fill"]["color"], fill["color"], "{shape}");
    assert_eq!((shape["stroke"]["color"].clone(), shape["stroke"]["width"].clone()), (stroke["color"].clone(), json!(3.0)), "{shape}");
    assert_eq!(described(&mut doc, &bare)["fill"], json!({ "none": true }));
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn quotes_in_a_charts_number_format_and_sheet_name_survive_save_and_reopen() {
    let mut doc = new_workbook();
    quarters(&mut doc);
    exec(&mut doc, "sheet.rename", json!({ "sheet": 0, "name": "The \"first\" half" }));
    let sales = make(&mut doc, "chart.insert", json!({ "range": "A1:C5", "kind": "column", "at": "F1" }));
    exec(&mut doc, "drawing.chart", json!({ "ids": [sales], "axes": [{ "id": 2, "numberFormat": "0\" units\"" }] }));
    let kept = |doc: &mut SheetDocument| {
        let chart = chart(doc, &sales);
        (axis(&chart, 2)["numberFormat"].clone(), chart["source"]["ref"].clone())
    };
    let expected = (json!("0\" units\""), json!("'The \"first\" half'!A1:C5"));
    assert_eq!(kept(&mut doc), expected);
    let mut reopened = save_and_reopen(&mut doc);
    assert_eq!(kept(&mut reopened), expected);
    assert_survives_save_and_reopen(&mut doc);
}
