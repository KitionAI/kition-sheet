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
