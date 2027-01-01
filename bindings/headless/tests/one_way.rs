//! One way per thing (the agent interface standard, kition-sdk `docs/standards/agent-interface.md`,
//! tests T1-T8): what an agent is offered is what the kit takes, through the kits' MCP server's
//! tools on the `kition-sheet` executable, as an agent calls them.
//!
//! - The guide's start section stays within 3,500 characters, and its example runs as written.
//! - Written forms: each member `format.set` lists for a cell's `style` is taken written alone; a
//!   member it does not list is refused by name, and nothing runs.
//! - Read and write use one name: a cell as `cell.get` reads it, written back by the same names
//!   (`format.set {style}`, `range.setValues`), reads the same.
//! - On the kit's workbooks (`conformance/`, the cases' inputs, the editor's sample): two runs of
//!   two steps with `basis`, the second step naming what the first made (`as`), are not refused.
//! - A workbook another program wrote, opened and saved without a change, has the same parts and
//!   keeps its ids.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_kits::{KitDefinition, KitManager};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const GUIDE: &str = include_str!("../../../agent/guide.md");
const AGENT: &str = "one-way-agent";

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()
}

/// A workspace served by the kits' MCP server's tools, with the `kition-sheet` executable.
struct Workspace {
    kits: KitManager,
    dir: tempfile::TempDir,
}

impl Workspace {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
        Self { kits, dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), AGENT).await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, &input).await.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    /// The refusal's message: the call must not run.
    async fn refused(&self, tool: &str, input: Value) -> String {
        match self.call(tool, &input).await {
            Ok(output) => panic!("{tool} {input} ran: {}", output.output),
            Err(error) => error.message,
        }
    }

    /// One `sheet_run` of one step: the step's answer.
    async fn step(&self, path: &str, command: &str, params: Value) -> Value {
        let ran = self.ok("sheet_run", json!({ "path": path, "steps": [{ "command": command, "params": params }] })).await;
        ran["completed"][0]["result"].clone()
    }

    /// The parameters `sheet_commands` lists for `command`.
    async fn listed(&self, path: &str, command: &str) -> Value {
        let answer = self.ok("sheet_commands", json!({ "path": path, "query": command })).await;
        let commands = answer["commands"].as_array().unwrap_or_else(|| panic!("sheet_commands answers a list: {answer}"));
        commands
            .iter()
            .find(|listed| listed["id"] == command)
            .map(|listed| listed["params"].clone())
            .unwrap_or_else(|| panic!("{command} is listed: {answer}"))
    }

    async fn close(self) {
        self.kits.shutdown().await;
    }
}

/// A new workbook of the kit's own: `Data` with a small table of values and formulas.
fn workbook() -> Vec<u8> {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("sheet.rename", json!({ "name": "Data" })).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["Item", "Cost"], ["Rent", 1200], ["Food", 450], ["Total", "=SUM(B2:B3)"]] }))
        .unwrap();
    doc.save(None).unwrap()
}

// The guide.

/// The start section, trimmed.
fn start() -> &'static str {
    let from = GUIDE.find("<!-- agent-start -->").unwrap() + "<!-- agent-start -->".len();
    let to = GUIDE.find("<!-- /agent-start -->").unwrap();
    GUIDE[from..to].trim()
}

/// The start section's `sheet_run` example: its input.
fn example() -> Value {
    let block = start().split("```json").nth(1).and_then(|rest| rest.split("```").next()).unwrap();
    let input = block.trim().strip_prefix("sheet_run").unwrap().trim();
    serde_json::from_str(input).unwrap_or_else(|e| panic!("the example is JSON: {e}\n{input}"))
}

#[test]
fn the_start_section_stays_within_its_budget() {
    let length = start().chars().count();
    assert!(length <= 3_500, "the start section is {length} characters");
}

/// The start section's loop on a new workbook: `sheet_create`, the example as written, and the
/// chart it made changed by the id the chart step answered, as the text after the example says.
#[tokio::test(flavor = "multi_thread")]
async fn the_start_sections_example_runs_as_written() {
    let ws = Workspace::new();
    let input = example();
    let path = input["path"].as_str().unwrap().to_owned();
    ws.ok("sheet_create", json!({ "path": path })).await;
    let read = ws.ok("sheet_inspect", json!({ "path": path })).await;
    let mut input = input;
    input["basis"] = read["revision"].clone();
    let ran = ws.ok("sheet_run", input).await;
    let chart = ran["completed"].as_array().unwrap().last().unwrap()["result"]["id"].clone();
    assert_eq!(chart, json!("drawing:1"), "the chart step answers its id, as the guide says: {ran}");
    let basis = ran["revision"].clone();
    ws.ok("sheet_run", json!({ "path": path, "basis": basis, "steps": [{ "command": "drawing.chart", "params": { "ids": [chart], "title": "Sales by region, Q1 and Q2" } }] }))
        .await;
    let described = ws.step(&path, "drawing.describe", json!({ "ids": ["drawing:1"] })).await;
    assert!(described.to_string().contains("Sales by region, Q1 and Q2"), "{described}");
    let total = ws.step(&path, "cell.get", json!({ "cell": "D2" })).await;
    assert_eq!(total["value"], json!(2550.0), "{total}");
    let header = ws.step(&path, "cell.get", json!({ "cell": "A1" })).await;
    assert_eq!(header["style"]["font"]["bold"], json!(true), "{header}");
    ws.ok("sheet_check", json!({ "path": path })).await;
    ws.close().await;
}

/// What an agent reads of its drawing objects names them as its writes take them: `drawing.describe`
/// gives each object, a group's members and the ids of several by `drawing:<n>`, `drawing.ungroup`
/// answers the members it frees the same way, and a write by a described id runs.
#[tokio::test(flavor = "multi_thread")]
async fn drawing_describe_and_ungroup_name_objects_by_the_ids_the_writes_take() {
    let ws = Workspace::new();
    let path = "Shapes.xlsx";
    ws.ok("sheet_create", json!({ "path": path })).await;
    let shape = |x: f64| json!({ "geometry": { "preset": "rect" }, "frame": { "x": x, "y": 20.0, "width": 60.0, "height": 40.0 } });
    let first = ws.step(path, "drawing.insert", shape(20.0)).await["id"].clone();
    let second = ws.step(path, "drawing.insert", shape(120.0)).await["id"].clone();
    let group = ws.step(path, "drawing.group", json!({ "ids": [first, second] })).await["id"].clone();
    let described = ws.step(path, "drawing.describe", json!({})).await;
    let objects = described["objects"].as_array().unwrap_or_else(|| panic!("{described}"));
    assert!(!objects.is_empty(), "{described}");
    for object in objects {
        let id = object["id"].as_str().unwrap_or_default();
        assert!(id.starts_with("drawing:"), "each object by its id: {described}");
    }
    let grouped = objects.iter().find(|object| object["id"] == group).unwrap_or_else(|| panic!("the group {group} is described: {described}"));
    assert_eq!(grouped["members"], json!([first, second]), "a group's members by their ids: {described}");
    let several = ws.step(path, "drawing.describe", json!({ "ids": [first, second] })).await;
    assert_eq!(several["selection"]["ids"], json!([first, second]), "several by their ids: {several}");
    let freed = ws.step(path, "drawing.ungroup", json!({ "ids": [group] })).await;
    assert_eq!(freed["ids"], json!([first, second]), "ungroup answers the members by their ids: {freed}");
    let read = ws.step(path, "drawing.describe", json!({ "ids": [first] })).await["objects"][0]["id"].clone();
    ws.step(path, "drawing.format", json!({ "ids": [read], "fill": { "color": { "rgb": "#00C000" } } })).await;
    ws.close().await;
}

// Written forms.

/// A value for each member of a cell's style written alone.
fn sample(path: &str) -> Value {
    match path {
        "font" => json!({ "bold": true }),
        "fill" => json!({ "color": { "rgb": "#FFC7CE" } }),
        "borders" => json!({ "bottom": { "style": "thin", "color": { "rgb": "#000000" } } }),
        "align" => json!({ "horizontal": "center" }),
        "numberFormat" => json!("#,##0.00"),
        "protection" => json!({ "locked": false }),
        other => panic!("no sample for style.{other}"),
    }
}

/// The members of a cell's style, as `cell.get` reads them, are the members `format.set` lists for
/// its `style` (its description names them); each is taken written alone and reads back as written.
#[tokio::test(flavor = "multi_thread")]
async fn each_member_format_set_lists_for_a_style_is_taken_and_no_other() {
    let ws = Workspace::new();
    std::fs::write(ws.path("Book.xlsx"), workbook()).unwrap();
    let listed = ws.listed("Book.xlsx", "format.set").await;
    let described = listed["properties"]["style"]["description"].as_str().unwrap_or_else(|| panic!("style is described: {listed}")).to_owned();
    let read = ws.step("Book.xlsx", "cell.get", json!({ "cell": "Data!A1" })).await;
    let members: BTreeSet<String> = read["style"].as_object().unwrap_or_else(|| panic!("cell.get reads a style: {read}")).keys().cloned().collect();
    assert_eq!(
        members,
        ["align", "borders", "fill", "font", "numberFormat", "protection"].map(str::to_owned).into_iter().collect::<BTreeSet<_>>(),
        "{read}"
    );
    for member in &members {
        assert!(described.contains(member.as_str()), "format.set's style names `{member}`: {described}");
    }
    for (n, member) in members.iter().enumerate() {
        let cell = format!("Data!E{}", n + 1);
        ws.step("Book.xlsx", "format.set", json!({ "range": cell, "style": { (member.as_str()): sample(member) } })).await;
        let read = ws.step("Book.xlsx", "cell.get", json!({ "cell": cell })).await;
        let written = sample(member);
        if let Some(fields) = written.as_object() {
            for (key, value) in fields {
                assert_eq!(&read["style"][member.as_str()][key.as_str()], value, "style.{member}.{key} reads as written: {read}");
            }
        } else {
            assert_eq!(read["style"][member.as_str()], written, "style.{member} reads as written: {read}");
        }
    }
    // A member the style does not list: refused by name, nothing run.
    let before = std::fs::read(ws.path("Book.xlsx")).unwrap();
    let refused = ws
        .refused("sheet_run", json!({ "path": "Book.xlsx", "steps": [{ "command": "format.set", "params": { "range": "Data!F1", "style": { "colour": { "rgb": "#FF0000" } } } }] }))
        .await;
    assert!(refused.contains("colour"), "{refused}");
    let refused = ws
        .refused(
            "sheet_run",
            json!({ "path": "Book.xlsx", "steps": [{ "command": "format.set", "params": { "range": "Data!F1", "colour": "red" } }] }),
        )
        .await;
    assert!(refused.contains("colour"), "{refused}");
    assert_eq!(std::fs::read(ws.path("Book.xlsx")).unwrap(), before, "nothing ran");
    ws.close().await;
}

/// The object a description writes for `member` (`fill: {color: {rgb: "#RRGGBB"}}`), as JSON, or
/// `None` when it writes none.
fn written_for(description: &str, member: &str) -> Option<Value> {
    let text = description.split_once(&format!("{member}: {{")).or_else(|| description.split_once(&format!("\"{member}\": {{")))?.1;
    let mut depth = 1;
    let end = text.char_indices().find(|(_, c)| {
        depth += i32::from(*c == '{') - i32::from(*c == '}');
        depth == 0
    })?;
    // The names of members are written without quotes.
    let mut json = String::from("{");
    let mut word = String::new();
    for c in text[..=end.0].chars() {
        if c.is_ascii_alphanumeric() {
            word.push(c);
            continue;
        }
        if c == ':' && !word.is_empty() && !json.ends_with('"') {
            word = format!("\"{word}\"");
        }
        json.push_str(&word);
        word.clear();
        json.push(c);
    }
    let json = json.replace("#RRGGBB", "#DDEBF7");
    Some(serde_json::from_str(&json).unwrap_or_else(|e| panic!("{member} is written as an object: {e}\n{json}\n{description}")))
}

/// The fill the descriptions of `format.set` and `conditionalFormat.apply` write is one the
/// commands take: a solid fill is `{color}`; `fg` is a pattern's, and refused alone.
#[tokio::test(flavor = "multi_thread")]
async fn the_fill_the_descriptions_write_is_one_the_commands_take() {
    let ws = Workspace::new();
    std::fs::write(ws.path("Book.xlsx"), workbook()).unwrap();
    let mut written = Vec::new();
    for command in ["format.set", "conditionalFormat.apply"] {
        let answer = ws.ok("sheet_commands", json!({ "path": "Book.xlsx", "query": command })).await;
        let listed = answer["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == command).cloned().unwrap();
        let mut texts = vec![listed["description"].as_str().unwrap_or_default().to_owned()];
        let mut nodes = vec![&listed["params"]];
        while let Some(node) = nodes.pop() {
            match node {
                Value::Object(members) => {
                    texts.extend(members.get("description").and_then(Value::as_str).map(str::to_owned));
                    nodes.extend(members.values());
                }
                Value::Array(items) => nodes.extend(items),
                _ => {}
            }
        }
        for text in &texts {
            assert!(!text.contains("fill: {fg") && !text.contains("{\"fg\""), "{command}: a solid fill is {{color}}: {text}");
        }
        written.extend(
            texts.iter().filter(|text| !text.contains("{color: {rgb}}")).filter_map(|text| written_for(text, "fill")).map(|fill| (command, fill)),
        );
    }
    assert!(
        ["format.set", "conditionalFormat.apply"].iter().all(|command| written.iter().any(|(of, _)| of == command)),
        "each writes a fill: {written:?}"
    );
    for (command, fill) in written {
        let params = |fill: &Value| match command {
            "format.set" => json!({ "range": "Data!A1", "style": { "fill": fill } }),
            _ => json!({ "range": "Data!B2:B4", "rule": { "kind": "cellValue", "value": 500, "style": { "fill": fill } } }),
        };
        ws.step("Book.xlsx", command, params(&fill)).await;
        let fg = json!({ "fg": { "rgb": "#DDEBF7" } });
        ws.refused("sheet_run", json!({ "path": "Book.xlsx", "steps": [{ "command": command, "params": params(&fg) }] })).await;
    }
    ws.close().await;
}

/// A validation rule's bounds are taken as the numbers `data.validation` lists, and the input they
/// allow passes; a rule that lacks one, or gives one it cannot read, is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_validation_rules_bounds_are_taken_as_numbers() {
    let ws = Workspace::new();
    std::fs::write(ws.path("Book.xlsx"), workbook()).unwrap();
    let rule = |more: Value| {
        let mut params = json!({ "range": "Data!C2:C4", "kind": "decimal", "operator": "between" });
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "path": "Book.xlsx", "steps": [{ "command": "data.validation", "params": params }] })
    };
    ws.ok("sheet_run", rule(json!({ "value": 0, "secondValue": 100 }))).await;
    for (input, ok) in [("85", true), ("101", false)] {
        let answer = ws.step("Book.xlsx", "data.validate", json!({ "cell": "C2", "input": input })).await;
        assert_eq!(answer["ok"], json!(ok), "{input}: {answer}");
    }
    for (given, says) in [
        (json!({ "value": 0 }), "secondValue"),
        (json!({ "secondValue": 9 }), "`value`"),
        (json!({ "value": "0 to 100", "secondValue": 100 }), "`value`"),
    ] {
        let refused = ws.refused("sheet_run", rule(given.clone())).await;
        assert!(refused.contains(says), "{given}: {refused}");
    }
    ws.close().await;
}

/// A merge says what it cost: `cell.merge` answers the cells it cleared and the merges it took
/// apart. A range that covers only part of a merge is refused, naming the way out, and clears
/// nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_answers_what_it_cleared_and_refuses_part_of_a_merge() {
    let ws = Workspace::new();
    let path = "Merge.xlsx";
    ws.ok("sheet_create", json!({ "path": path })).await;
    ws.step(path, "range.setValues", json!({ "range": "A1:C1", "values": [["T", "X", "Keep"]] })).await;
    let merged = ws.step(path, "cell.merge", json!({ "range": "A1:B1" })).await;
    assert_eq!(merged, json!({ "cleared": ["B1"], "clearedCount": 1, "unmerged": [] }));
    let refused = ws.refused("sheet_run", json!({ "path": path, "steps": [{ "command": "cell.merge", "params": { "range": "B1:C1" } }] })).await;
    for says in ["A1:B1", "cell.unmerge", "A1:C1"] {
        assert!(refused.contains(says), "{says}: {refused}");
    }
    let kept = ws.step(path, "cell.get", json!({ "cell": "C1" })).await;
    assert_eq!(kept["value"], json!("Keep"), "a refused merge clears nothing: {kept}");
    // The whole of both, as the refusal says.
    let merged = ws.step(path, "cell.merge", json!({ "range": "A1:C1" })).await;
    assert_eq!(merged, json!({ "cleared": ["C1"], "clearedCount": 1, "unmerged": ["A1:B1"] }));
    ws.close().await;
}

/// A workbook has no size of its own: one given for a new workbook is refused, and no file is made.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_workbook_takes_no_size() {
    let ws = Workspace::new();
    let message = ws.refused("sheet_create", json!({ "path": "Sized.xlsx", "size": { "width": 1280, "height": 720 } })).await;
    assert!(message.contains("no size of their own") && message.contains("leave `size` out"), "{message}");
    assert!(!ws.path("Sized.xlsx").exists());
    ws.ok("sheet_create", json!({ "path": "Sized.xlsx" })).await;
    assert!(ws.path("Sized.xlsx").exists());
    ws.close().await;
}

/// `sheet.insert` says where the new sheet is worked on: the later steps of its call land on it, and the
/// next call names it by the id answered. `format.set` writes an alignment as the `align` it takes.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_sheet_and_an_alignment_are_named_as_the_descriptions_write_them() {
    let ws = Workspace::new();
    let path = "Book.xlsx";
    std::fs::write(ws.path(path), workbook()).unwrap();
    let listed = ws.ok("sheet_commands", json!({ "path": path, "query": "sheet.insert" })).await;
    let insert = listed["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == "sheet.insert").unwrap();
    let says = insert["description"].as_str().unwrap();
    let id = written_for(says, "target").unwrap_or_else(|| panic!("the next call's target is written: {says}"));

    let write = |text: &str| json!({ "command": "range.setValues", "params": { "range": "A1", "values": [[text]] } });
    let steps = json!([{ "command": "sheet.insert", "params": { "name": "Later" } }, write("same call")]);
    let ran = ws.ok("sheet_run", json!({ "path": path, "steps": steps })).await;
    let made = &ran["completed"][0]["result"]["id"];
    assert_eq!(id.as_object().unwrap().keys().collect::<Vec<_>>(), ["id"], "{says}");
    let read = async |cell: &str| ws.step(path, "cell.get", json!({ "cell": cell })).await["value"].clone();
    assert_eq!(read("Later!A1").await, json!("same call"));
    let other = read("Data!A1").await;
    ws.ok("sheet_run", json!({ "path": path, "target": { "id": made }, "steps": [write("next call")] })).await;
    assert_eq!((read("Later!A1").await, read("Data!A1").await), (json!("next call"), other));

    let style = ws.listed(path, "format.set").await["properties"]["style"]["description"].as_str().unwrap().to_owned();
    let align = written_for(&style, "align").unwrap_or_else(|| panic!("an alignment is written: {style}"));
    ws.step(path, "format.set", json!({ "range": "Data!A1", "style": { "align": align } })).await;
    let set = ws.step(path, "cell.get", json!({ "cell": "Data!A1" })).await["style"]["align"].clone();
    for (member, value) in align.as_object().unwrap() {
        assert_eq!(&set[member], value, "{member}: {set}");
    }
    ws.close().await;
}

/// `sheet_export` writes the sheet its `options` name by the id `sheet_inspect` lists, the one form,
/// as the guide shows it: an imported CSV is on the workbook's second sheet.
#[tokio::test(flavor = "multi_thread")]
async fn an_export_writes_the_sheet_named_by_its_id() {
    let ws = Workspace::new();
    let path = "Import.xlsx";
    ws.ok("sheet_create", json!({ "path": path })).await;
    let made = ws.step(path, "data.fromTextCsv", json!({ "text": "Region,Sales\nNorth,12\n" })).await;
    assert_eq!((&made["id"], &made["table"]), (&json!("sheet:2"), &json!("table:2:1")), "{made}");
    ws.ok("sheet_export", json!({ "path": path, "to": "north.csv", "options": { "sheet": made["id"] } })).await;
    let written = std::fs::read_to_string(ws.path("north.csv")).unwrap();
    assert!(written.starts_with("Region,Sales") && written.contains("North,12"), "{written}");
    // By its position or its name the refusal shows the one form, and nothing is written.
    for options in [json!({ "pages": "2" }), json!({ "sheet": "Sheet1" })] {
        let input = json!({ "path": path, "to": "other.csv", "options": options });
        let refused = match ws.call("sheet_export", &input).await {
            Ok(output) => panic!("{options} was exported: {}", output.output),
            Err(error) => error.structured().to_string(),
        };
        assert!(refused.contains("sheet:2"), "{options}: {refused}");
    }
    assert!(!ws.path("other.csv").exists());
    // A sheet another command makes is named the same way.
    let made = ws.step(path, "sheet.insert", json!({ "name": "Notes" })).await;
    assert_eq!(made["id"], json!("sheet:3"), "{made}");
    let copied = ws.step(path, "sheet.move", json!({ "sheet": "Notes", "to": 0, "copy": true })).await;
    assert_eq!(copied["id"], json!("sheet:4"), "{copied}");
    ws.close().await;
}

/// The kinds `chart.insert` lists for an agent are the kinds it makes for one: `drawing.insert`
/// makes the others, and the description says so.
#[tokio::test(flavor = "multi_thread")]
async fn each_kind_chart_insert_lists_is_one_an_agent_makes() {
    let ws = Workspace::new();
    std::fs::write(ws.path("Book.xlsx"), workbook()).unwrap();
    let listed = ws.listed("Book.xlsx", "chart.insert").await;
    let kinds = listed["properties"]["kind"]["enum"].as_array().cloned().unwrap_or_else(|| panic!("the kinds are listed: {listed}"));
    assert!(kinds.contains(&json!("waterfall")) && kinds.contains(&json!("bubble")), "{kinds:?}");
    for kind in kinds {
        let made = ws.step("Book.xlsx", "chart.insert", json!({ "range": "Data!A1:B3", "kind": kind })).await;
        assert!(made["id"].as_str().is_some_and(|id| id.starts_with("drawing:")), "{kind}: {made}");
    }
    let refused = ws
        .refused(
            "sheet_run",
            json!({ "path": "Book.xlsx", "steps": [{ "command": "chart.insert", "params": { "range": "Data!A1:B3", "kind": "column" } }] }),
        )
        .await;
    assert!(refused.contains("drawing.insert"), "{refused}");
    ws.close().await;
}

/// The file types the tools say they open are the ones they open: a `.csv` is refused, and the
/// refusal does not name it as one of them.
#[tokio::test(flavor = "multi_thread")]
async fn the_file_types_the_tools_name_are_the_ones_they_open() {
    let named: BTreeSet<String> = kit()
        .agent
        .formats
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .filter_map(|word| word.strip_prefix('.'))
        .map(|extension| extension.trim_end_matches('.').to_owned())
        .collect();
    assert_eq!(named, kit().extensions.iter().map(|extension| (*extension).to_owned()).collect::<BTreeSet<_>>(), "{}", kit().agent.formats);
    let ws = Workspace::new();
    std::fs::write(ws.path("sales.csv"), "Item,Cost\nRent,1200\n").unwrap();
    let refused = ws.refused("sheet_inspect", json!({ "path": "sales.csv" })).await;
    let types = refused.split_once("is not a").map(|(_, rest)| rest.to_owned()).unwrap_or_else(|| panic!("{refused}"));
    assert!(types.contains(".xlsx") && !types.contains(".csv"), "{refused}");
    ws.close().await;
}

// Read and write with one name.

/// Every cell of the workbooks' used ranges, as `cell.get` reads it, written back with the members
/// it read: the style by `format.set {style}`, the content by `range.setValues` (a formula as its
/// text, a value as the input it reads); each cell then reads the same.
#[tokio::test(flavor = "multi_thread")]
async fn what_cell_get_reads_written_back_reads_the_same() {
    let ws = Workspace::new();
    let mut doc = SheetDocument::open("Book.xlsx", &workbook()).unwrap();
    doc.execute(
        "format.set",
        json!({ "range": "A1:B1", "style": { "font": { "bold": true, "color": { "rgb": "#FFFFFF" } }, "fill": { "color": { "rgb": "#1F4E78" } } } }),
    )
    .unwrap();
    doc.execute("format.set", json!({ "range": "B2:B4", "style": { "numberFormat": "#,##0", "align": { "horizontal": "right" } } })).unwrap();
    std::fs::write(ws.path("Book.xlsx"), doc.save(None).unwrap()).unwrap();
    for (name, bytes) in corpus().into_iter().chain([("Book.xlsx".to_owned(), std::fs::read(ws.path("Book.xlsx")).unwrap())]) {
        std::fs::write(ws.path(&name), &bytes).unwrap();
        let read = ws.ok("sheet_inspect", json!({ "path": name })).await;
        let sheets = read["details"]["workbook"]["sheets"].as_array().cloned().unwrap_or_else(|| panic!("{name}: the sheets: {read}"));
        let mut cells = Vec::new();
        for sheet in &sheets {
            let sheet_name = sheet["name"].as_str().unwrap();
            let used = ws.step(&name, "sheet.read", json!({ "sheet": sheet["id"], "range": "A1:H12" })).await;
            let rows = used["values"].as_array().cloned().unwrap_or_default();
            for (r, row) in rows.iter().enumerate() {
                for (c, value) in row.as_array().into_iter().flatten().enumerate() {
                    if !value.is_null() {
                        cells.push(format!("'{sheet_name}'!{}{}", (b'A' + c as u8) as char, r + 1));
                    }
                }
            }
        }
        assert!(!cells.is_empty(), "{name}: the workbook has cells");
        for cell in &cells {
            let before = ws.step(&name, "cell.get", json!({ "cell": cell })).await;
            let content = before["formula"].as_str().map_or_else(|| before["input"].clone(), |formula| json!(formula));
            let mut steps = vec![json!({ "command": "format.set", "params": { "range": cell, "style": before["style"] } })];
            if before["spilledFrom"].is_null() && before["array"].is_null() && before["runs"].is_null() {
                steps.push(json!({ "command": "range.setValues", "params": { "range": cell, "values": [[content]] } }));
            }
            ws.ok("sheet_run", json!({ "path": name, "steps": steps })).await;
            let after = ws.step(&name, "cell.get", json!({ "cell": cell })).await;
            assert_eq!(after, before, "{name} {cell}: read, written back, reads the same");
        }
    }
    ws.close().await;
}

// The corpus.

/// The kit's workbooks: `conformance/`, the cases' inputs and the editor's sample.
fn corpus() -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    let mut add = |path: PathBuf| {
        if path.extension().is_some_and(|extension| extension == "xlsx") {
            let name = format!("{}-{}", files.len(), path.file_name().unwrap().to_string_lossy());
            files.push((name, std::fs::read(&path).unwrap()));
        }
    };
    let mut conformance: Vec<PathBuf> = std::fs::read_dir(root.join("conformance")).unwrap().map(|entry| entry.unwrap().path()).collect();
    conformance.sort();
    conformance.into_iter().for_each(&mut add);
    let mut cases: Vec<PathBuf> = std::fs::read_dir(root.join("cases"))
        .unwrap()
        .flat_map(|family| std::fs::read_dir(family.unwrap().path()).into_iter().flatten())
        .flat_map(|case| std::fs::read_dir(case.unwrap().path().join("input")).into_iter().flatten())
        .map(|entry| entry.unwrap().path())
        .collect();
    cases.sort();
    cases.into_iter().for_each(&mut add);
    add(root.join("web/public/sample/Sample.xlsx"));
    files
}

#[tokio::test(flavor = "multi_thread")]
async fn two_runs_of_two_steps_with_basis_are_not_refused_on_the_corpus() {
    let ws = Workspace::new();
    let corpus = corpus();
    assert!(corpus.len() >= 15, "the corpus: {}", corpus.len());
    for (name, bytes) in &corpus {
        std::fs::write(ws.path(name), bytes).unwrap();
        let read = ws.ok("sheet_inspect", json!({ "path": name })).await;
        let sheet = read["details"]["workbook"]["sheets"][0]["id"].clone();
        assert!(sheet.as_str().is_some_and(|id| id.starts_with("sheet:")), "{name}: {read}");
        let ran = ws
            .call(
                "sheet_run",
                &json!({ "path": name, "basis": read["revision"], "target": { "id": sheet }, "steps": [
                    { "command": "range.setValues", "params": { "range": "AA1", "values": [["Checked"], [1], [2], ["=SUM(AA2:AA3)"]] } },
                    { "command": "format.set", "params": { "range": "AA1", "style": { "font": { "bold": true } } } },
                ] }),
            )
            .await
            .unwrap_or_else(|error| panic!("{name}: {}", error.structured()))
            .output;
        let ran = ws
            .call(
                "sheet_run",
                &json!({ "path": name, "basis": ran["revision"], "target": { "id": sheet }, "steps": [
                    { "command": "drawing.insert", "params": { "kind": "textBox", "text": "Checked", "frame": { "x": 40, "y": 40, "width": 120, "height": 40 } }, "as": "note" },
                    { "command": "drawing.format", "params": { "ids": ["$note"], "fill": { "color": { "rgb": "#FFF2CC" } } } },
                ] }),
            )
            .await
            .unwrap_or_else(|error| panic!("{name}: {}", error.structured()))
            .output;
        let made = ran["completed"][0]["result"]["id"].clone();
        assert!(made.as_str().is_some_and(|id| id.starts_with("drawing:")), "{name}: {ran}");
        let total = ws.step(name, "cell.get", json!({ "sheet": sheet, "cell": "AA4" })).await;
        assert_eq!(total["value"], json!(3.0), "{name}: {total}");
    }
    ws.close().await;
}

// Saved unchanged.

/// A workbook as another program writes one: its own parts and names, a sheet id that is not 1, a
/// shared string table, a theme and a style sheet with one bold font.
fn another_programs_workbook() -> Vec<u8> {
    let parts: [(&str, &str); 9] = [
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/><Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#,
        ),
        (
            "docProps/core.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Budget</dc:title><dc:creator>Another program</dc:creator></cp:coreProperties>"#,
        ),
        (
            "docProps/app.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Another Spreadsheet Program</Application></Properties>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Budget" sheetId="7" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/></Relationships>"#,
        ),
        (
            "xl/worksheets/sheet1.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="s" s="1"><v>0</v></c><c r="B1" t="s" s="1"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>1200</v></c></row><row r="3"><c r="A3" t="s"><v>3</v></c><c r="B3"><f>B2*2</f><v>2400</v></c></row></sheetData></worksheet>"#,
        ),
        (
            "xl/styles.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs></styleSheet>"#,
        ),
        (
            "xl/sharedStrings.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="4" uniqueCount="4"><si><t>Item</t></si><si><t>Cost</t></si><si><t>Rent</t></si><si><t>Twice</t></si></sst>"#,
        ),
    ];
    // A theme, as spreadsheet programs write one (the kit's own conformance workbook's).
    let basic = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/basic.xlsx")).unwrap();
    let theme = part(&basic, "xl/theme/theme1.xml");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in parts.into_iter().chain([("xl/theme/theme1.xml", theme.as_str())]) {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The names of a package's parts.
fn parts(bytes: &[u8]) -> BTreeSet<String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..archive.len()).map(|n| archive.by_index(n).unwrap().name().to_owned()).collect()
}

/// A part's text.
fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
    text
}

/// What an agent names the workbook's objects by: each sheet's id and name, and each drawing
/// object's id, as `inspect` lists them.
fn ids(doc: &SheetDocument) -> Vec<(Value, Value, Value)> {
    let read = doc.inspect().unwrap();
    read["workbook"]["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|sheet| (sheet["id"].clone(), sheet["name"].clone(), sheet["drawings"].clone()))
        .collect()
}

#[test]
fn a_workbook_another_program_made_saves_unchanged() {
    let made = another_programs_workbook();
    let doc = SheetDocument::open("Budget.xlsx", &made).unwrap();
    assert_eq!(ids(&doc)[0].0, json!("sheet:7"), "the sheet keeps the file's id");
    let saved = doc.save(Some("Budget.xlsx")).unwrap();
    assert_eq!(parts(&saved), parts(&made), "no part added, none lost");
    assert!(part(&saved, "xl/worksheets/sheet1.xml").contains("B2*2"), "the formula is kept");
    let reopened = SheetDocument::open("Budget.xlsx", &saved).unwrap();
    assert_eq!(ids(&reopened), ids(&doc), "the reopened workbook names its objects by the same ids");
    assert_eq!(reopened.save(Some("Budget.xlsx")).unwrap(), saved, "saved again unchanged: the same bytes");
    // The kit's own workbooks too.
    for (name, bytes) in corpus() {
        let doc = SheetDocument::open(&name, &bytes).unwrap();
        let saved = doc.save(Some(&name)).unwrap();
        assert_eq!(parts(&saved), parts(&bytes), "{name}: no part added, none lost");
        let reopened = SheetDocument::open(&name, &saved).unwrap();
        assert_eq!(ids(&reopened), ids(&doc), "{name}: the same ids");
    }
}
