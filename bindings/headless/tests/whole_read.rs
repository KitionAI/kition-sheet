//! One `sheet_inspect` reads the whole workbook: `content` holds, for the active sheet and in
//! `otherSheets` for the others, the values, the formulas, the formats, merged areas and rules of its
//! cells, each in the form the command that writes it takes. Filling in a workbook made from another one is then one read and one write.
//! Through the kits' MCP server's tools on the `kition-sheet` executable, as an agent calls them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const FILE: &str = "Costs.xlsx";

/// A workspace served by the kits' MCP server's tools, with the `kition-sheet` executable.
struct Workspace {
    kits: KitManager,
    _dir: tempfile::TempDir,
}

impl Workspace {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
        Self { kits, _dir: dir }
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        let answer = tools::call_as(&self.kits, tool, &input, CallOptions::default(), "whole-read-agent").await.unwrap();
        answer.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    async fn run(&self, steps: Value) {
        self.ok("sheet_run", json!({ "path": FILE, "steps": steps })).await;
    }

    async fn content(&self) -> Value {
        self.ok("sheet_inspect", json!({ "path": FILE })).await["content"].clone()
    }
}

/// A form with two sheets: a title over merged columns, lines with a date, an amount and a sum
/// filled down, a list and a date rule, a defined name, and a sheet that takes only some cells.
async fn form(ws: &Workspace) {
    ws.ok("sheet_create", json!({ "path": FILE })).await;
    ws.run(json!([
        { "command": "range.setValues", "params": { "range": "A1", "values": [
            ["Costs"], ["Day", "Kind", "Amount", "With tax"],
            ["2027-04-18", "Rent", 1200, "=C3*1.1"], ["2027-04-19", "Food", 450.5, "=C4*1.1"], [null, null, null, "=C5*1.1"],
            [null, "Sum", "=SUM(C3:C5)"]] } },
        { "command": "cell.merge", "params": { "range": "A1:D1" } },
        { "command": "format.set", "params": { "range": "A2:D2", "style": { "font": { "bold": true }, "fill": { "color": { "rgb": "#1F4E78" } } } } },
        { "command": "format.set", "params": { "range": "C3:D6", "style": { "numberFormat": "#,##0.00" } } },
        { "command": "data.validation", "params": { "range": "B3:B5", "kind": "list", "value": "Rent,Food,Other" } },
        { "command": "data.validation", "params": { "range": "A3:A5", "kind": "date", "operator": "greaterThanOrEqual", "value": "2027-01-01" } },
        { "command": "data.validation", "params": { "range": "C3:C5", "kind": "decimal", "value": 0, "secondValue": "=C1+5000.5" } },
        { "command": "name.define", "params": { "name": "Amounts", "refersTo": "=Sheet1!$C$3:$C$5" } },
        { "command": "sheet.insert", "params": { "name": "Answers" } }
    ]))
    .await;
    ws.run(json!([
        { "command": "range.setValues", "params": { "range": "Answers!A1", "values": [["Name", null], ["Done", true]] } },
        { "command": "format.set", "params": { "range": "Answers!B1:B2", "style": { "protection": { "locked": false } } } },
        { "command": "sheet.protect", "params": { "sheet": "Answers" } }
    ]))
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_inspect_reads_what_a_workbook_holds_in_the_forms_the_commands_take() {
    let ws = Workspace::new();
    form(&ws).await;
    let content = ws.content().await;
    let costs = &content;
    assert_eq!((&costs["id"], &costs["range"], &costs["columns"]), (&json!("sheet:1"), &json!("A1:D6"), &json!(["A", "B", "C", "D"])), "{content}");
    // Values as `range.setValues` takes them: a date is its text, a row ends with its last value.
    assert_eq!(costs["rows"][0], json!([1, "Costs"]));
    assert_eq!(costs["rows"][2], json!([3, "2027-04-18", "Rent", 1200.0, 1320.0]));
    assert_eq!(costs["rows"][3], json!([4, "2027-04-19", "Food", 450.5, 495.55]));
    // A formula filled down is listed once.
    assert_eq!(costs["formulas"], json!({ "D3:D5": "=C3*1.1", "C6": "=SUM(C3:C5)" }));
    assert_eq!(costs["merges"], json!(["A1:D1"]));
    assert_eq!(content["names"], json!({ "Amounts": "=Sheet1!$C$3:$C$5" }));
    // Rules in the members `data.validation` takes.
    let rules = costs["validations"].as_array().unwrap();
    assert!(rules.contains(&json!({ "range": "B3:B5", "kind": "list", "value": "Rent,Food,Other" })), "{rules:?}");
    assert!(rules.contains(&json!({ "range": "A3:A5", "kind": "date", "operator": "greaterThanOrEqual", "value": "2027-01-01" })), "{rules:?}");
    assert!(rules.contains(&json!({ "range": "C3:C5", "kind": "decimal", "value": 0, "secondValue": "=C1+5000.5" })), "{rules:?}");
    // The format of the headings is listed once, with nothing the workbook's default has.
    let of = |range: &str| {
        let ranges = costs["ranges"].as_array().unwrap();
        let name = ranges
            .iter()
            .find(|area| area["range"].as_str().unwrap().split(',').any(|one| one == range))
            .unwrap_or_else(|| panic!("{range}: {ranges:?}"));
        content["formats"][name["format"].as_str().unwrap()].clone()
    };
    assert_eq!(of("A2:D2")["font"], json!({ "bold": true }));
    assert_eq!(of("A2:D2")["fill"]["color"], json!({ "rgb": "#1F4E78" }));
    // The other sheet says which of its cells take a value.
    let answers = &content["otherSheets"][0];
    assert_eq!((&answers["name"], &answers["protected"], &answers["unlocked"]), (&json!("Answers"), &json!(true), &json!("B1:B2")));
    assert_eq!(answers["rows"], json!([[1, "Name"], [2, "Done", true]]));
}

/// A read whose formulas do not all fit ends between two rows, and the reads its hints name have
/// every formula once.
#[tokio::test(flavor = "multi_thread")]
async fn inspect_keeps_every_formula_in_the_rows_it_shows() {
    let ws = Workspace::new();
    ws.ok("sheet_create", json!({ "path": FILE })).await;
    let values: Vec<Vec<String>> = (1..=21).map(|r| (1..=25).map(|c| format!("={r}*100+{c}")).collect()).collect();
    ws.run(json!([{ "command": "range.setValues", "params": { "range": "A1", "values": values } }])).await;
    let mut page = ws.content().await;
    let mut next = 1;
    loop {
        let rows = page["rows"].as_array().unwrap();
        assert!(!rows.is_empty());
        let formulas = page["formulas"].as_object().unwrap();
        assert_eq!(formulas.len(), rows.len() * 25);
        for row in rows {
            assert_eq!(row[0], next);
            for (col, expected) in ('A'..='Y').zip(&values[next - 1]) {
                assert_eq!(formulas[&format!("{col}{next}")], *expected);
            }
            next += 1;
        }
        if next > values.len() {
            assert!(page.get("more").is_none());
            break;
        }
        let range = format!("A{next}:Y21");
        assert!(page["more"].as_str().unwrap().contains(&range));
        page = ws.ok("sheet_inspect", json!({ "path": FILE, "target": { "id": "sheet:1", "range": range } })).await["content"].clone();
    }
    assert_eq!(next, 22);

    // A cut in the middle of a row moves the whole row to the next read.
    let part = ws.ok("sheet_inspect", json!({ "path": FILE, "target": { "range": "B1:Y21" } })).await;
    let part = &part["content"];
    assert_eq!(part["range"], "B1:Y20");
    assert_eq!(part["formulas"].as_object().unwrap().len(), 480);
    assert!(part["more"].as_str().unwrap().contains("B21:Y21"));
}

/// What one answer has no room for is said, each with how to read it: a long text, the columns and
/// the rows past the ones listed, and the sheets after the ones that filled it.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_cut_is_said_and_read_by_its_range() {
    let ws = Workspace::new();
    ws.ok("sheet_create", json!({ "path": FILE })).await;
    let long = "long ".repeat(100);
    ws.run(json!([
        { "command": "range.setValues", "params": { "range": "A1", "values": [[long], ["short"]] } },
        { "command": "range.setValues", "params": { "range": "CZ300", "values": [["last"]] } }
    ]))
    .await;
    let content = ws.content().await;
    assert_eq!(content["lengths"], json!({ "A1": 500 }));
    assert_eq!(content["rows"][0][1].as_str().map(|text| (text.chars().count(), text.ends_with('…'))), Some((201, true)));
    let more = content["more"].as_str().unwrap();
    assert_eq!(content["range"], "A1:BH100");
    assert!(more.contains("\"BI1:CZ100\"") && more.contains("\"A101:CZ300\""), "{more}");
    let whole = ws.ok("sheet_inspect", json!({ "path": FILE, "target": { "range": "A1" } })).await["content"].clone();
    assert_eq!((&whole["rows"][0][1], whole.get("lengths")), (&json!(long), None));

    let full = json!(vec![vec!["x".repeat(190); 26]; 6]);
    let mut steps = vec![json!({ "command": "edit.clearContents", "params": { "range": "A1:CZ300" } })];
    steps.push(json!({ "command": "range.setValues", "params": { "range": "A1", "values": full } }));
    for name in ["Second", "Third"] {
        steps.push(json!({ "command": "sheet.insert", "params": { "name": name } }));
        steps.push(json!({ "command": "range.setValues", "params": { "range": format!("{name}!A1"), "values": full } }));
    }
    ws.run(json!(steps)).await;
    let content = ws.content().await;
    let third = &content["otherSheets"][1];
    assert_eq!((&third["name"], &third["range"], third.get("rows")), (&json!("Third"), &json!("A1:Z6"), None), "{third}");
    assert!(third["more"].as_str().unwrap().contains("\"A1:Z6\""), "{third}");
}

/// T3 of the agent interface standard for a whole sheet: its values, formulas, formats, merged areas
/// and rules, written as they were read into an empty sheet, read the same there.
#[tokio::test(flavor = "multi_thread")]
async fn a_sheet_written_as_it_was_read_reads_the_same() {
    let ws = Workspace::new();
    form(&ws).await;
    let read = ws.content().await;
    let costs = &read;
    let mut steps = vec![json!({ "command": "sheet.insert", "params": { "name": "Copy" } })];
    let rows = costs["rows"].as_array().unwrap().iter().map(|row| row.as_array().unwrap()[1..].to_vec()).collect::<Vec<_>>();
    let step = |command: &str, params: Value| json!({ "command": command, "params": params });
    steps.push(step("range.setValues", json!({ "range": "Copy!A1", "values": rows })));
    // A formula listed for an area is its first cell's, filled over the rest.
    for (range, formula) in costs["formulas"].as_object().unwrap() {
        let first = range.split(':').next().unwrap();
        steps.push(step("range.setValues", json!({ "range": format!("Copy!{first}"), "values": [[formula]] })));
        if first != range {
            steps.push(step("edit.autoFill", json!({ "source": first, "target": range, "mode": "copy" })));
        }
    }
    for area in costs["ranges"].as_array().unwrap() {
        for range in area["range"].as_str().unwrap().split(',') {
            let style = &read["formats"][area["format"].as_str().unwrap()];
            steps.push(step("format.set", json!({ "range": format!("Copy!{range}"), "style": style })));
        }
    }
    for range in costs["merges"].as_array().unwrap() {
        steps.push(step("cell.merge", json!({ "range": format!("Copy!{}", range.as_str().unwrap()) })));
    }
    for rule in costs["validations"].as_array().unwrap() {
        let mut rule = rule.clone();
        rule["range"] = json!(format!("Copy!{}", rule["range"].as_str().unwrap()));
        steps.push(step("data.validation", rule));
    }
    ws.run(json!(steps)).await;
    let after = ws.content().await;
    let copy = after["otherSheets"].as_array().unwrap().iter().find(|sheet| sheet["name"] == "Copy").unwrap();
    for member in ["range", "rows", "formulas", "ranges", "merges", "validations"] {
        assert_eq!(copy[member], costs[member], "{member}");
    }
    assert_eq!(after["formats"], read["formats"]);
}

/// A sheet too long to list whole says so and how to ask for the rest, which `target` then reads.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_sheet_says_what_is_left_and_a_target_reads_it() {
    let ws = Workspace::new();
    ws.ok("sheet_create", json!({ "path": FILE })).await;
    let rows: Vec<Value> = (1..=250).map(|n| json!([n, format!("Line {n}")])).collect();
    ws.run(json!([{ "command": "range.setValues", "params": { "range": "A1", "values": rows } }])).await;
    let content = ws.content().await;
    let sheet = &content;
    assert_eq!((&sheet["range"], sheet["rows"].as_array().unwrap().len()), (&json!("A1:B100"), 100));
    let more = sheet["more"].as_str().unwrap();
    assert!(more.contains(r#"target {"id": "sheet:1", "range": "A101:B250"}"#), "{more}");
    let rest = ws.ok("sheet_inspect", json!({ "path": FILE, "target": { "id": "sheet:1", "range": "A101:B250" } })).await;
    let sheet = &rest["content"];
    assert_eq!((sheet["rows"][0].clone(), sheet["rows"].as_array().unwrap().len()), (json!([101, 101.0, "Line 101"]), 150));
    assert!(sheet.get("more").is_none(), "{sheet}");
}
