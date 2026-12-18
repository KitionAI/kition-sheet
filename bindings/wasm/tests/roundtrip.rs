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
    exec(&mut doc, "comment.addNote", json!({ "cell": "D1", "body": "A note to clear" }));
    exec(&mut doc, "comment.addNote", json!({ "cell": "E1", "body": "A note that stays" }));
    exec(&mut doc, "edit.clearContents", json!({ "range": "A1" }));
    exec(&mut doc, "edit.clearFormats", json!({ "range": "B1" }));
    exec(&mut doc, "edit.clearHyperlinks", json!({ "range": "C1" }));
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
    exec(&mut doc, "data.filter", json!({ "range": "A1:C6" }));
    exec(&mut doc, "data.filterBy", json!({ "column": "B", "values": ["East"] }));
    assert_eq!(hidden_rows(&mut doc), [4, 5, 6], "only the East rows show");
    exec(&mut doc, "data.clearFilter", json!({}));
    assert_eq!(hidden_rows(&mut doc), Vec::<u64>::new());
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
    exec(&mut doc, "page.background", json!({ "sheet": "Cover", "clear": true }));
    let inspect = exec(&mut doc, "file.inspect", json!({}));
    assert_eq!(inspect["sheets"][0]["images"], json!(1), "{inspect}");
    assert_eq!(inspect["sheets"][1]["images"], json!(0), "the cleared background is gone: {inspect}");
    assert_eq!(model(&mut doc)["sheets"][0]["images"][0]["alt"], json!("Sheet background"));
    assert_survives_save_and_reopen(&mut doc);
}
