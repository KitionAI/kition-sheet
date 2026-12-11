//! What an agent is offered of the kit: one way to do each thing (owner, 2026-12-09). The editor
//! keeps its ribbon, menu, key and dialog commands; an agent is not offered the ones another
//! command already does, and a call to one as an agent is refused naming the command to use.
//!
//! [`editor_only`] is the one list, the manifest's `agent.editorOnly`: Kition's tools leave those
//! commands out of an agent's catalogue and refuse them naming the replacement, and the kit
//! refuses them itself to any agent caller however the call arrives. What the declaration cannot
//! say, a parameter or a value of an offered command kept for the editor ([`WITHHELD_PARAMS`],
//! `WITHHELD_VALUES`), the kit refuses alone. The
//! headless `kition-sheet` that `kition mcp` runs serves agents only ([`serve_agents_only`]): its
//! catalogue leaves the withheld commands and parameters out, and lists each withheld id as a
//! keyword of the command that replaces it, so an unknown-command answer names that command.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

/// The editor's commands an agent is not offered, each with what an agent uses instead: the
/// manifest's `agent.editorOnly`, the one list. Kition's tools leave them out of an agent's
/// catalogue and refuse them by that declaration; the kit refuses them too, to an agent's call
/// however it arrives.
pub fn editor_only() -> &'static [(String, String)] {
    static LIST: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap_or_default();
        manifest["agent"]["editorOnly"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(id, instead)| (id.clone(), instead.as_str().unwrap_or_default().to_owned()))
            .collect()
    })
}

/// Parameters an agent's call may not give a command it is offered, each with what it uses
/// instead: (command, parameter, instead). A parameter inside an object parameter is named by its
/// path (`rule.preset`).
pub const WITHHELD_PARAMS: &[(&str, &str, &str)] =
    &[("conditionalFormat.apply", "rule.preset", "give the format in `rule.style` ({fill: {fg: {rgb}}, font: {color: {rgb}}})")];

/// Values of a parameter an agent's call may not give, each with what it uses instead:
/// (command, parameter, value, instead).
const WITHHELD_VALUES: &[(&str, &str, &str, &str)] = &[
    ("cell.insert", "shift", "row", "row.insert {range}"),
    ("cell.insert", "shift", "column", "column.insert {range}"),
    ("cell.delete", "shift", "row", "row.delete {range}"),
    ("cell.delete", "shift", "column", "column.delete {range}"),
    ("table.formatAs", "mode", "table", "table.insert {range, style}"),
    // A chart of a type drawing.insert makes is made there; chart.insert keeps the others
    // (waterfall, histogram, funnel, treemap, sunburst, box and whisker, stock, bubble).
    ("chart.insert", "kind", "column", INSERT_CHART),
    ("chart.insert", "kind", "bar", INSERT_CHART),
    ("chart.insert", "kind", "line", INSERT_CHART),
    ("chart.insert", "kind", "area", INSERT_CHART),
    ("chart.insert", "kind", "pie", INSERT_CHART),
    ("chart.insert", "kind", "doughnut", INSERT_CHART),
    ("chart.insert", "kind", "scatter", INSERT_CHART),
    ("chart.insert", "kind", "radar", INSERT_CHART),
    (
        "chart.insert",
        "kind",
        "combo",
        "drawing.insert {kind: \"chart\", range, chart: {kind: \"column\"}}, then drawing.chart {ids, seriesFormat: [{index, kind, secondary}]}",
    ),
];

/// What makes a chart of a type the shared description has.
const INSERT_CHART: &str = "drawing.insert {kind: \"chart\", range, chart: {kind, grouping, title}, frame}";

static AGENTS_ONLY: AtomicBool = AtomicBool::new(false);

/// Declares that this process serves agents only (the headless `kition-sheet` that `kition mcp`
/// runs): its catalogue then lists what an agent may call, in the form it may call it. Call it
/// before the first document is opened.
pub fn serve_agents_only() {
    AGENTS_ONLY.store(true, Ordering::Relaxed);
}

/// Whether this process serves agents only ([`serve_agents_only`]).
pub(crate) fn agents_only() -> bool {
    AGENTS_ONLY.load(Ordering::Relaxed)
}

/// Parameters an agent's call may not give: the manifest's `agent.editorOnly` keys
/// `"<command>#<parameter>"`, and [`WITHHELD_PARAMS`] (a member inside an object parameter, which
/// the declaration cannot name).
fn withheld_params() -> Vec<(&'static str, &'static str, &'static str)> {
    let declared = editor_only().iter().filter_map(|(key, instead)| key.split_once('#').map(|(id, param)| (id, param, instead.as_str())));
    declared.chain(WITHHELD_PARAMS.iter().copied()).collect()
}

/// What an agent uses instead of `command`, when the editor keeps `command` for itself.
pub fn withheld(command: &str) -> Option<&'static str> {
    editor_only().iter().find(|(id, _)| id == command).map(|(_, instead)| instead.as_str())
}

/// Refuses what an agent's call may not say: a withheld command, a withheld parameter, a withheld
/// value. Runs before the command, so a refused call changes nothing.
pub fn refuse(command: &str, params: &Value) -> Result<(), String> {
    if let Some(instead) = withheld(command) {
        return Err(format!("`{command}` is the editor's, not offered to agents: use {instead}"));
    }
    for (id, param, instead) in withheld_params() {
        if id == command && param.split('.').try_fold(params, |at, key| at.get(key)).is_some() {
            return Err(format!("{command}: `{param}` is the editor's, not offered to agents: {instead}"));
        }
    }
    for (id, param, value, instead) in WITHHELD_VALUES {
        if *id == command && params.get(*param).and_then(Value::as_str) == Some(*value) {
            return Err(format!("{command}: `{param}: \"{value}\"` is the editor's, not offered to agents: use {instead}"));
        }
    }
    Ok(())
}

/// The commands an agent is offered: the catalogue without [`editor_only`], without the parameters
/// kept for the editor, and with each kept command found by the ids it replaces (`keywords`).
pub(crate) fn offer(commands: &mut Vec<kition_kit::KitCommand>) {
    commands.retain(|command| withheld(&command.id).is_none());
    for command in commands.iter_mut() {
        for (id, param, instead) in withheld_params() {
            if command.id != id {
                continue;
            }
            let path: Vec<&str> = param.split('.').collect();
            if let Some((last, parents)) = path.split_last()
                && let Some(properties) = properties_at(command.schema.as_mut(), parents)
            {
                properties.remove(*last);
                command.description = format!("{} An agent gives no `{param}`: {instead}.", command.description);
            }
        }
        for (old, instead) in editor_only() {
            if instead.split([' ', ',']).next() == Some(command.id.as_str()) && !command.keywords.iter().any(|keyword| keyword == old) {
                command.keywords.push(old.clone());
            }
        }
    }
}

/// The parameters of an object parameter: `schema` (a command's parameters) itself for no
/// `parents`, and the `properties` of the parameter `parents` names otherwise.
fn properties_at<'a>(schema: Option<&'a mut Value>, parents: &[&str]) -> Option<&'a mut serde_json::Map<String, Value>> {
    let mut at = schema?;
    for key in parents {
        at = at.get_mut(*key)?.get_mut("properties")?;
    }
    at.as_object_mut()
}

/// Commands whose answer names the drawing objects they made by number (`id`, `ids`).
const ANSWERS_DRAWINGS: &[&str] =
    &["drawing.insert", "drawing.group", "drawing.connect", "chart.insert", "image.insert", "icon.insert", "ink.toShape"];

/// `value` (a number, a number in a string, or a list of them) as drawing ids, `drawing:<n>`.
fn drawing_ids(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(drawing_ids),
        Value::Number(number) => *value = Value::String(format!("drawing:{number}")),
        Value::String(text) if text.trim().parse::<u64>().is_ok() => *value = Value::String(format!("drawing:{}", text.trim())),
        _ => {}
    }
}

/// A pivot table as `pivot.insert` and `pivot.list` answer it, named by its id, `pivot:<sheet>:<n>`.
fn pivot_id(wb: &kition_sheet_engine::model::Workbook, pivot: &mut Value) {
    let sheet = pivot.get("sheet").and_then(Value::as_str).and_then(|name| wb.sheet_index(name)).and_then(|index| wb.sheet(index));
    if let (Some(sheet), Some(id)) = (sheet, pivot.get("id").and_then(Value::as_u64)) {
        pivot["id"] = Value::String(crate::ids::pivot_tool_id(sheet, id as u32));
    }
}

/// A table as `table.insert` answers it, named by its id, `table:<sheet>:<n>`.
fn table_id(wb: &kition_sheet_engine::model::Workbook, table: &mut Value) {
    let found = table
        .get("table")
        .and_then(Value::as_str)
        .and_then(|name| wb.sheets.iter().find_map(|sheet| sheet.tables.iter().find(|t| t.name.eq_ignore_ascii_case(name)).map(|t| (sheet, t.id))));
    if let Some((sheet, id)) = found {
        table["id"] = Value::String(crate::ids::table_tool_id(sheet, id));
    }
}

/// `answer` as an agent reads it: the objects it names, by the ids sheet_inspect, receipts and
/// diagnostics name them, never by number.
pub(crate) fn show(wb: &kition_sheet_engine::model::Workbook, command: &str, mut answer: Value) -> Value {
    if ANSWERS_DRAWINGS.contains(&command) {
        for key in ["id", "ids"] {
            if let Some(value) = answer.get_mut(key) {
                drawing_ids(value);
            }
        }
    }
    match command {
        "pivot.insert" => pivot_id(wb, &mut answer),
        "table.insert" => table_id(wb, &mut answer),
        "pivot.list" => answer.as_array_mut().into_iter().flatten().for_each(|pivot| pivot_id(wb, pivot)),
        _ => {}
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The manifest's `agent.editorOnly` is the one list, which Kition's tools and the kit itself
    /// both keep from agents: there is no second list (`agent.exclude`), and every entry names
    /// what an agent uses instead.
    #[test]
    fn the_manifest_declares_the_editor_only_commands_once() {
        let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap_or_default();
        assert!(manifest["agent"].get("exclude").is_none(), "agent.exclude is replaced by agent.editorOnly");
        assert!(editor_only().len() > 100, "{}", editor_only().len());
        assert!(editor_only().iter().all(|(id, instead)| id.contains('.') && !instead.trim().is_empty()));
    }

    /// Every withheld command names what replaces it, and a command named as a replacement is one
    /// the kit offers.
    #[test]
    fn every_replacement_is_a_command_agents_are_offered() {
        let doc = <crate::SheetDocument as kition_kit::KitDocument>::create("Untitled.xlsx", 64, 64).unwrap_or_else(|error| panic!("{error}"));
        let ids: Vec<String> = kition_kit::KitDocument::commands(&doc).into_iter().map(|command| command.id).collect();
        for (old, instead) in editor_only() {
            // A command's parameter kept for the editor (`"<command>#<parameter>"`) names no command.
            let command = old.split_once('#').map_or(old.as_str(), |(command, _)| command);
            assert!(ids.iter().any(|id| id == command), "{old} is not a command");
            if old.contains('#') {
                assert!(withheld(command).is_none(), "{old}: the command itself is withheld");
                continue;
            }
            let first = instead.split([' ', ',']).next().unwrap_or_default();
            if first.contains('.') {
                assert!(ids.iter().any(|id| id == first) && withheld(first).is_none(), "{old}: {first} is not offered");
            }
        }
        for (command, param, _) in WITHHELD_PARAMS {
            assert!(withheld(command).is_none(), "{command}.{param}: the command itself is withheld");
        }
    }

    #[test]
    fn a_withheld_command_parameter_or_value_is_refused_naming_what_to_use() {
        let refused = refuse("format.bold", &serde_json::json!({ "range": "A1" })).err().unwrap_or_default();
        assert!(refused.contains("format.set {range, style: {font: {bold: true}}}"), "{refused}");
        let refused = refuse("format.set", &serde_json::json!({ "range": "A1", "merge": true })).err().unwrap_or_default();
        assert!(refused.contains("cell.merge"), "{refused}");
        let refused = refuse("cell.insert", &serde_json::json!({ "range": "A1", "shift": "row" })).err().unwrap_or_default();
        assert!(refused.contains("row.insert"), "{refused}");
        assert!(refuse("format.set", &serde_json::json!({ "range": "A1", "style": { "font": { "bold": true } } })).is_ok());
        assert!(refuse("cell.insert", &serde_json::json!({ "range": "A1", "shift": "down" })).is_ok());
        assert!(refuse("range.setValues", &serde_json::json!({ "range": "A1", "values": [[1]] })).is_ok());
        // A rule and a filter's criterion are written as they read.
        let refused = refuse("conditionalFormat.apply", &serde_json::json!({ "range": "A1", "rule": { "kind": "blanks", "preset": "redText" } }))
            .err()
            .unwrap_or_default();
        assert!(refused.contains("rule.preset") && refused.contains("rule.style"), "{refused}");
        assert!(refuse("conditionalFormat.apply", &serde_json::json!({ "range": "A1", "rule": { "kind": "blanks", "style": {} } })).is_ok());
        let refused = refuse("data.filterBy", &serde_json::json!({ "column": "A", "values": ["x"] })).err().unwrap_or_default();
        assert!(refused.contains("criterion: {kind: \"values\""), "{refused}");
        assert!(refuse("data.filterBy", &serde_json::json!({ "column": "A", "criterion": { "kind": "values", "values": ["x"] } })).is_ok());
    }
}
