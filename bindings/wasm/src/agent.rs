//! What an agent is offered of the kit: one way to do each thing (owner, 2026-12-09). The editor
//! keeps its ribbon, menu, key and dialog commands; an agent is not offered the ones another
//! command already does, and a call to one as an agent is refused naming the command to use.
//!
//! [`editor_only`] is the one list, the manifest's `agent.editorOnly`: Kition's tools leave those
//! commands out of an agent's catalogue and refuse them naming the replacement, and the kit
//! refuses them itself to any agent caller however the call arrives. What the declaration cannot
//! say, a parameter or a value of an offered command kept for the editor ([`WITHHELD_PARAMS`],
//! `WITHHELD_VALUES`), the kit refuses alone. The
//! kit's own check is an allow-list: an agent's call of a command that is neither in [`OFFERED`]
//! nor in [`SHARED`] is refused, so a command new to the engine is a person's until it is listed.
//! The headless `kition-sheet` that `kition mcp` runs serves agents only ([`serve_agents_only`]): its
//! catalogue leaves the withheld commands and parameters out, and lists each withheld id as a
//! keyword of the command that replaces it, so an unknown-command answer names that command.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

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
    &[("conditionalFormat.apply", "rule.preset", "give the format in `rule.style` ({fill: {color: {rgb}}, font: {color: {rgb}}})")];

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

/// Parameters an agent's call has to give: the command has no default for them, or what it does
/// without them is a person's (it opens its dialog, or takes a value only the editor gives). The
/// agent's catalogue marks them `required`, so a call without one is refused before it runs; a
/// person's call may leave them out. What a command needs one way or another (`path` or `text`,
/// `kind` or `clear: true`) is not here: its description says it, and [`needs`].
const REQUIRED: &[(&str, &[&str])] = &[
    ("chart.insert", &["kind"]),
    ("chart.selectData", &["range"]),
    ("column.setDefaultWidth", &["width"]),
    ("column.setWidth", &["width"]),
    ("comment.add", &["body"]),
    ("comment.edit", &["id", "body"]),
    ("comment.move", &["anchor"]),
    ("comment.reply", &["body"]),
    ("conditionalFormat.apply", &["rule"]),
    ("data.advancedFilter", &["criteria"]),
    ("data.consolidate", &["sources"]),
    ("data.dataTable", &["range"]),
    ("data.goalSeek", &["set", "to", "changing"]),
    ("data.scenarioAdd", &["name", "changing"]),
    ("data.scenarioDelete", &["name"]),
    ("data.scenarioShow", &["name"]),
    ("drawing.arrange", &["ids", "order"]),
    ("drawing.chart", &["ids"]),
    ("drawing.connect", &["from", "to"]),
    ("drawing.delete", &["ids"]),
    ("drawing.format", &["ids"]),
    ("drawing.group", &["ids"]),
    ("drawing.ink", &["strokes"]),
    ("drawing.reconnect", &["ids", "end"]),
    ("drawing.text", &["ids"]),
    ("drawing.transform", &["ids"]),
    ("drawing.ungroup", &["ids"]),
    ("edit.autoFill", &["target"]),
    ("edit.find", &["text"]),
    ("edit.moveCells", &["to"]),
    ("edit.replace", &["text", "replacement"]),
    ("file.saveAs", &["path"]),
    ("formula.evaluate", &["formula"]),
    ("link.insert", &["target"]),
    ("name.define", &["name"]),
    ("name.delete", &["name"]),
    ("object.setAnchorMode", &["kind", "id", "mode"]),
    ("pivot.addField", &["field", "area"]),
    ("pivot.changeSource", &["source"]),
    ("pivot.collapse", &["field"]),
    ("pivot.filter", &["field"]),
    ("pivot.group", &["field"]),
    ("pivot.moveField", &["field", "from", "to"]),
    ("pivot.removeField", &["field"]),
    ("pivot.sort", &["field"]),
    ("range.setValues", &["values"]),
    ("row.setHeight", &["height"]),
    ("sheet.move", &["to"]),
    ("sheet.rename", &["name"]),
    ("sheet.unhide", &["sheet"]),
    ("sparkline.insert", &["range", "location"]),
    ("spelling.addToDictionary", &["word"]),
    ("spelling.change", &["word", "to"]),
    ("spelling.thesaurus", &["word"]),
    ("style.add", &["name"]),
    ("table.deleteStyle", &["name"]),
    ("table.formatAs", &["mode"]),
    ("table.newStyle", &["name"]),
    ("table.rename", &["name"]),
    ("table.resize", &["range"]),
    ("table.setDefaultStyle", &["name"]),
    ("table.totalFunction", &["column"]),
    ("view.gridlineColor", &["color"]),
    ("view.zoom", &["zoom"]),
    ("window.activate", &["index"]),
];

/// An agent's call with what it left out and the command would ask a person for in its dialog:
/// `data.sort` without `keys` sorts by the range's first column (its first row when sorting
/// columns), ascending, as its description says.
pub(crate) fn complete(command: &str, mut params: Value) -> Value {
    if command == "data.sort"
        && let Some(params) = params.as_object_mut()
        && !params.contains_key("keys")
    {
        params.insert("keys".into(), json!([{ "column": 0, "order": "asc" }]));
    }
    params
}

/// What an agent's call lacks when its command asks the editor for the dialog `name`: no dialog
/// opens for an agent, so the call is refused with this instead of answering that it is done.
/// `None` for `file.save` without a path, which leaves the file to the host: it writes it after the
/// run.
pub(crate) fn needs(name: &str) -> Option<&'static str> {
    match name {
        "saveAs" | "saveChanges" => None,
        "formatCells" => Some(
            "give what to set in `style`, such as {\"font\": {\"bold\": true}} or {\"numberFormat\": \"0.00\"}; borders are `style.borders`, and cells are merged with cell.merge",
        ),
        "dataValidation" => {
            Some("give the rule's `kind` (whole, decimal, list, date, time, textLength, custom or any), or `clear: true` to remove the range's rules")
        }
        "insertPicture" => Some("give `path`, a picture file in the workspace, or `clear: true` to take the picture away"),
        "open" => Some("give `path`, a .csv file in the workspace, or `text`, the CSV itself"),
        "sort" => Some("give `keys`, a list with at least one column, such as [{\"column\": \"B\", \"order\": \"desc\"}]"),
        _ => Some("a parameter it needs is missing: sheet_commands lists its parameters"),
    }
}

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

/// Refuses a `.ksheet` of `wb` in a process that serves agents when it would name pictures or kept
/// parts nobody has: such a file holds no bytes of them, the host's store does (kit-data sheet.md
/// Q6), and a kit's process reaches no store (the editor puts them there before it saves). The
/// ones the workbook only names are in the store already.
pub(crate) fn keeps_named_assets(wb: &kition_sheet_engine::model::Workbook) -> Result<(), String> {
    let here = if agents_only() { kdm_model::assets::of_workbook(wb).0.len() } else { 0 };
    if here == 0 {
        return Ok(());
    }
    Err(format!(
        "A Kition Sheet file (.ksheet) names its pictures and kept parts and does not hold them, and there is no store to keep them in here: {here} of them would be lost, so no file was written. Save the workbook as .xlsx, or add them in the editor."
    ))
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

/// The commands Kition's tools run for an agent themselves (the read, the preview, the export):
/// the SDK keeps them from an agent's steps by default (`kition_kit::schema::AGENT_CLOSED`), and
/// the kit lets the tools' own calls through.
pub(crate) const SHARED: &[&str] = &["file.inspect", "file.render", "file.export"];

/// The commands an agent runs (agent-interface standard, section 4: the kit's own check is an
/// allow-list). Every command of the catalogue is here, in [`SHARED`], or in `agent.editorOnly`,
/// exactly once; a command new to the engine is a person's until it is listed here.
pub(crate) const OFFERED: &[&str] = &[
    "accessibility.check",
    "addIn.manage",
    "cell.delete",
    "cell.get",
    "cell.insert",
    "cell.merge",
    "cell.unmerge",
    "chart.addElement",
    "chart.changeColors",
    "chart.changeType",
    "chart.insert",
    "chart.move",
    "chart.selectData",
    "chart.set",
    "chart.switchRowColumn",
    "column.autofitWidth",
    "column.delete",
    "column.hide",
    "column.insert",
    "column.setDefaultWidth",
    "column.setWidth",
    "column.show",
    "comment.add",
    "comment.convertNotes",
    "comment.delete",
    "comment.edit",
    "comment.list",
    "comment.move",
    "comment.reply",
    "comment.resolve",
    "comment.showNote",
    "conditionalFormat.apply",
    "conditionalFormat.clearRules",
    "conditionalFormat.manageRules",
    "data.advancedFilter",
    "data.circleInvalid",
    "data.clearFilter",
    "data.consolidate",
    "data.dataTable",
    "data.filter",
    "data.filterBy",
    "data.filterValues",
    "data.fromTableRange",
    "data.fromTextCsv",
    "data.goalSeek",
    "data.group",
    "data.hideDetail",
    "data.queriesConnections",
    "data.reapply",
    "data.refreshAll",
    "data.removeDuplicates",
    "data.scenarioAdd",
    "data.scenarioDelete",
    "data.scenarioManager",
    "data.scenarioShow",
    "data.scenarioSummary",
    "data.showDetail",
    "data.sort",
    "data.subtotal",
    "data.textToColumns",
    "data.ungroup",
    "data.validate",
    "data.validation",
    "drawing.arrange",
    "drawing.chart",
    "drawing.connect",
    "drawing.delete",
    "drawing.describe",
    "drawing.erase",
    "drawing.format",
    "drawing.group",
    "drawing.ink",
    "drawing.insert",
    "drawing.reconnect",
    "drawing.text",
    "drawing.transform",
    "drawing.ungroup",
    "edit.autoFill",
    "edit.clearAll",
    "edit.clearContents",
    "edit.clearFormats",
    "edit.clearHyperlinks",
    "edit.copy",
    "edit.cut",
    "edit.fillSeries",
    "edit.find",
    "edit.goToSpecial",
    "edit.moveCells",
    "edit.paste",
    "edit.redo",
    "edit.replace",
    "edit.smartFill",
    "edit.undo",
    "file.properties",
    "file.save",
    "file.saveAs",
    "format.set",
    "formula.calculateNow",
    "formula.calculateSheet",
    "formula.calculationOptions",
    "formula.evaluate",
    "formula.evaluateFormula",
    "formula.functions",
    "formula.removeArrows",
    "formula.showFormulas",
    "formula.traceDependents",
    "formula.tracePrecedents",
    "formula.watchWindow",
    "history.list",
    "icon.insert",
    "ink.toShape",
    "link.insert",
    "name.addFromSelection",
    "name.define",
    "name.delete",
    "object.setAnchorMode",
    "page.background",
    "page.pageSetup",
    "pivot.addField",
    "pivot.changeSource",
    "pivot.collapse",
    "pivot.delete",
    "pivot.fields",
    "pivot.filter",
    "pivot.group",
    "pivot.insert",
    "pivot.layout",
    "pivot.list",
    "pivot.moveField",
    "pivot.recommended",
    "pivot.refresh",
    "pivot.removeField",
    "pivot.sort",
    "pivot.valueSettings",
    "range.setValues",
    "row.autofitHeight",
    "row.delete",
    "row.hide",
    "row.insert",
    "row.setHeight",
    "row.show",
    "sheet.activate",
    "sheet.delete",
    "sheet.hide",
    "sheet.insert",
    "sheet.move",
    "sheet.protect",
    "sheet.read",
    "sheet.rename",
    "sheet.tabColor",
    "sheet.unhide",
    "sheet.unprotect",
    "sparkline.insert",
    "spelling.addToDictionary",
    "spelling.change",
    "spelling.check",
    "spelling.thesaurus",
    "style.add",
    "style.apply",
    "table.bandedColumns",
    "table.bandedRows",
    "table.convertToRange",
    "table.deleteStyle",
    "table.filterButton",
    "table.firstColumn",
    "table.formatAs",
    "table.headerRow",
    "table.insert",
    "table.lastColumn",
    "table.newStyle",
    "table.rename",
    "table.resize",
    "table.setDefaultStyle",
    "table.style",
    "table.styles",
    "table.totalFunction",
    "table.totalRow",
    "theme.effects",
    "theme.set",
    "view.arrangeAll",
    "view.comments",
    "view.customViews",
    "view.formulaBar",
    "view.freezePanes",
    "view.gridlineColor",
    "view.gridlines",
    "view.headings",
    "view.hideWindow",
    "view.newWindow",
    "view.notes",
    "view.rightToLeft",
    "view.ruler",
    "view.showZeros",
    "view.switchWindows",
    "view.unfreezePanes",
    "view.unhideWindow",
    "view.zoom",
    "window.activate",
    "workbook.protect",
];

/// Whether an agent's call of `command` reaches the engine: an offered command or a shared one.
pub(crate) fn allowed(command: &str) -> bool {
    OFFERED.contains(&command) || SHARED.contains(&command)
}

/// Refuses an agent's call of a command that is neither offered to agents nor shared, naming what
/// an agent uses instead when `agent.editorOnly` says it. Runs before the command, so a refused
/// call changes nothing.
pub(crate) fn refuse_unoffered(command: &str) -> Result<(), String> {
    if allowed(command) {
        return Ok(());
    }
    match withheld(command) {
        Some(instead) => Err(format!("`{command}` is the editor's, not offered to agents: use {instead}")),
        None => Err(format!("`{command}` is not offered to agents: sheet_commands lists the commands an agent runs")),
    }
}

/// Refuses what an agent's call may not say: a withheld command, a withheld parameter, a withheld
/// value. Runs before the command, so a refused call changes nothing.
pub fn refuse(command: &str, params: &Value) -> Result<(), String> {
    refuse_unoffered(command)?;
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

/// Refuses an agent's `comment.edit` whose `id` is no comment's. A thread's id is no one comment:
/// the engine takes it for the thread's first, usually the person's the agent answers, and the
/// edit would replace what they wrote. The refusal lists the thread's comments, each by its id
/// with its writer's name, so the next call names the one meant.
pub(crate) fn refuse_no_comment(wb: &kition_sheet_engine::model::Workbook, command: &str, params: &Value) -> Result<(), String> {
    const LISTED: usize = 20;
    let Some(id) = params.get("id").and_then(Value::as_str).filter(|_| command == "comment.edit") else { return Ok(()) };
    let threads = kition_sheet_engine::cmd::insert::named_threads(wb);
    if threads.iter().any(|thread| thread.comments.iter().any(|comment| comment == id)) {
        return Ok(());
    }
    let thread = threads.iter().find(|thread| thread.id == id);
    let Some((thread, held)) = thread.and_then(|thread| Some((thread, wb.sheet(thread.sheet)?.comments.get(&thread.at)?))) else {
        return Err(format!("comment.edit: no comment `{id}`: `id` is a comment's id, `comment:…`, as comment.list gives it"));
    };
    let writers = std::iter::once(held.author.as_str()).chain(held.replies.iter().map(|(writer, _)| writer.as_str()));
    let comments: Vec<String> = thread
        .comments
        .iter()
        .zip(writers)
        .take(LISTED)
        .map(|(comment, writer)| format!("`{comment}` by {}", if writer.is_empty() { "a writer not named" } else { writer }))
        .collect();
    let more = match thread.comments.len().saturating_sub(LISTED) {
        0 => String::new(),
        more => format!(", and {more} more, which comment.list gives"),
    };
    Err(format!(
        "comment.edit: `{id}` is a thread's id: `id` is the one comment to change, `comment:…`. This thread holds {}{more}",
        comments.join(", ")
    ))
}

/// The commands an agent is offered: the catalogue's [`OFFERED`] and [`SHARED`] commands (never
/// [`editor_only`]), without the parameters kept for the editor, with those its call has to give
/// marked ([`REQUIRED`]), and with each kept command found by the ids it replaces (`keywords`).
pub(crate) fn offer(commands: &mut Vec<kition_kit::KitCommand>) {
    commands.retain(|command| allowed(&command.id));
    for command in commands.iter_mut() {
        say(command);
        // An agent names the comment by its id, so the selection and the sheet in view decide nothing.
        if command.id == "comment.edit" {
            command.reads = &[];
        }
        withhold_values(command);
        require(command);
        for (id, param, instead) in withheld_params() {
            if command.id != id {
                continue;
            }
            let path: Vec<&str> = param.split('.').collect();
            if let Some((last, parents)) = path.split_last()
                && let Some(properties) = properties_at(command.schema.as_mut(), parents)
            {
                properties.remove(*last);
                // `on` fills no parameter an agent may not give.
                if command.targets == Some(param) {
                    command.targets = None;
                }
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

/// What the agent's catalogue says of a command, or of one of its parameters, where an agent's
/// call differs from a person's: what it answers ([`show`]), and what it is refused
/// ([`refuse_no_comment`]).
const SAID: &[(&str, Option<&str>, &str)] = &[
    (
        "comment.add",
        None,
        "Starts a comment thread on a cell (by default the active cell's); on a cell that has a thread the comment becomes its reply. Answers the id of what it added: the new thread's, `thread:…`, or the reply's own, `comment:…`.",
    ),
    (
        "comment.reply",
        None,
        "Adds a reply to the comment thread on a cell. Answers the reply's own id, `comment:…`, which comment.edit and comment.delete take.",
    ),
    (
        "comment.edit",
        Some("id"),
        "The comment's id, `comment:…`, as comment.list gives it and comment.reply answers it; a thread's id is refused, naming the thread's comments",
    ),
];

/// Writes [`SAID`] into the agent's `command`.
fn say(command: &mut kition_kit::KitCommand) {
    for (_, param, text) in SAID.iter().filter(|(id, ..)| *id == command.id) {
        match param {
            None => command.description = (*text).to_owned(),
            Some(param) => {
                if let Some(node) = command.schema.as_mut().and_then(|schema| schema.get_mut(*param)).and_then(Value::as_object_mut) {
                    node.insert("description".into(), Value::String((*text).to_owned()));
                }
            }
        }
    }
}

/// Marks the parameters an agent's call has to give ([`REQUIRED`]), which have no default then.
fn require(command: &mut kition_kit::KitCommand) {
    let Some(schema) = command.schema.as_mut() else { return };
    for name in REQUIRED.iter().filter(|(id, _)| *id == command.id).flat_map(|(_, names)| *names) {
        if let Some(node) = schema.get_mut(*name).and_then(Value::as_object_mut) {
            node.insert("required".into(), Value::Bool(true));
            node.remove("default");
        }
    }
}

/// Takes the values an agent may not give ([`WITHHELD_VALUES`]) out of the lists its parameters
/// state, and says what gives each instead: in the command's description, and in the parameter's,
/// which a refusal of such a value repeats.
fn withhold_values(command: &mut kition_kit::KitCommand) {
    let withheld: Vec<_> = WITHHELD_VALUES.iter().filter(|(id, ..)| *id == command.id).collect();
    if let Some(properties) = command.schema.as_mut().and_then(Value::as_object_mut) {
        for (_, param, value, _) in &withheld {
            if let Some(values) = properties.get_mut(*param).and_then(|node| node.get_mut("enum")).and_then(Value::as_array_mut) {
                values.retain(|listed| listed.as_str() != Some(*value));
            }
        }
    }
    // The values one command replaces are told together, in the list's order.
    let mut told: Vec<(&str, Vec<String>)> = Vec::new();
    for group in withheld.chunk_by(|(_, param, _, instead), (_, next, _, same)| param == next && instead == same) {
        let Some((_, param, _, instead)) = group.first() else { continue };
        let values: Vec<String> = group.iter().map(|(_, _, value, _)| format!("`{value}`")).collect();
        command.description = format!("{} An agent gives no `{param}` {}: use {instead}.", command.description, values.join(", "));
        let says = format!("not {}: use {instead}", values.join(", "));
        match told.last_mut().filter(|(last, _)| last == param) {
            Some((_, parts)) => parts.push(says),
            None => told.push((*param, vec![says])),
        }
    }
    for (param, parts) in told {
        if let Some(node) = command.schema.as_mut().and_then(|schema| schema.get_mut(param)).and_then(Value::as_object_mut) {
            node.insert("description".into(), Value::String(parts.join("; ")));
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

/// Commands whose answer names the drawing objects they made or took away by number (`id`, `ids`).
const ANSWERS_DRAWINGS: &[&str] = &[
    "drawing.insert",
    "drawing.group",
    "drawing.ungroup",
    "drawing.connect",
    "drawing.ink",
    "drawing.erase",
    "chart.insert",
    "image.insert",
    "icon.insert",
    "ink.toShape",
];

/// `drawing.describe`'s answer with every drawing object it names by its id: each object's `id`,
/// a group's `members`, a connector's glued ends, and the `ids` of a selection of several.
fn described_ids(answer: &mut Value) {
    for object in answer.get_mut("objects").and_then(Value::as_array_mut).into_iter().flatten() {
        for key in ["id", "members"] {
            if let Some(value) = object.get_mut(key) {
                drawing_ids(value);
            }
        }
        for end in ["start", "end"] {
            if let Some(value) = object.get_mut("connection").and_then(|c| c.get_mut(end)).and_then(|e| e.get_mut("id")) {
                drawing_ids(value);
            }
        }
    }
    if let Some(value) = answer.get_mut("selection").and_then(|selection| selection.get_mut("ids")) {
        drawing_ids(value);
    }
}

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

/// A sheet a command made, as it answers it, named by its id, `sheet:<n>`.
fn sheet_id(sheet: &mut Value) {
    if let Some(id) = sheet.get("id").and_then(Value::as_u64) {
        sheet["id"] = Value::String(format!("sheet:{id}"));
    }
}

/// A table as `table.insert` answers it, named by its id, `table:<sheet>:<n>`, in the member
/// `id_member`; the member `name` holds its name.
fn table_id(wb: &kition_sheet_engine::model::Workbook, table: &mut Value, name: &str, id_member: &str) {
    let found = table
        .get(name)
        .and_then(Value::as_str)
        .and_then(|name| wb.sheets.iter().find_map(|sheet| sheet.tables.iter().find(|t| t.name.eq_ignore_ascii_case(name)).map(|t| (sheet, t.id))));
    if let Some((sheet, id)) = found {
        table[id_member] = Value::String(crate::ids::table_tool_id(sheet, id));
    }
}

/// `comment.add`'s answer as the id of what it added: the thread it started, or the reply it
/// became on a cell that had a thread (a thread just started holds one comment).
fn added_comment(wb: &kition_sheet_engine::model::Workbook, answer: &mut Value) {
    let Some(id) = answer.get("id").and_then(Value::as_str) else { return };
    let thread = kition_sheet_engine::cmd::insert::named_threads(wb).into_iter().find(|thread| thread.id == id);
    let reply = thread.filter(|thread| thread.comments.len() > 1).and_then(|thread| thread.comments.last().cloned());
    let added = json!({ "id": reply.as_deref().unwrap_or(id) });
    *answer = added;
}

/// `comment.reply`'s answer as the reply's own id. Answered its thread's, an agent that goes on
/// with what it just wrote would go on with the thread.
fn written_reply(answer: &mut Value) {
    if let Some(id) = answer.get_mut("comment").map(Value::take).filter(Value::is_string) {
        *answer = json!({ "id": id });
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
        "table.insert" => table_id(wb, &mut answer, "table", "id"),
        "sheet.insert" | "sheet.move" => sheet_id(&mut answer),
        "data.fromTextCsv" => {
            sheet_id(&mut answer);
            table_id(wb, &mut answer, "tableName", "table");
        }
        "pivot.list" => answer.as_array_mut().into_iter().flatten().for_each(|pivot| pivot_id(wb, pivot)),
        "drawing.describe" => described_ids(&mut answer),
        "comment.add" => added_comment(wb, &mut answer),
        "comment.reply" => written_reply(&mut answer),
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

    /// The allow-list (agent-interface standard, section 4): every command of the catalogue is in
    /// exactly one of the agent's set ([`OFFERED`]), the tools' shared list ([`SHARED`]) or
    /// `agent.editorOnly`; every listed command is the catalogue's; a closed one is not allowed, and
    /// a command in no list is refused.
    #[test]
    fn every_engine_command_is_in_exactly_one_list() {
        use std::collections::BTreeSet;
        let doc = <crate::SheetDocument as kition_kit::KitDocument>::create("Untitled.xlsx", 64, 64).unwrap_or_else(|error| panic!("{error}"));
        let catalogue: BTreeSet<String> = kition_kit::KitDocument::commands(&doc).into_iter().map(|command| command.id).collect();
        let engine: BTreeSet<String> = kition_sheet_engine::command_specs().iter().map(|spec| spec.id.to_owned()).collect();
        assert!(engine.is_subset(&catalogue), "the catalogue lists every engine command");
        let closed: BTreeSet<&str> = editor_only().iter().map(|(key, _)| key.as_str()).filter(|key| !key.contains('#')).collect();
        let mut wrong = Vec::new();
        for id in &catalogue {
            let lists = [OFFERED.contains(&id.as_str()), SHARED.contains(&id.as_str()), closed.contains(id.as_str())];
            if lists.iter().filter(|listed| **listed).count() != 1 {
                wrong.push(format!("{id}: {lists:?} (offered, shared, editorOnly)"));
            }
        }
        for id in OFFERED.iter().chain(SHARED).chain(closed.iter()) {
            if !catalogue.contains(*id) {
                wrong.push(format!("{id}: listed, but no command of the catalogue"));
            }
        }
        wrong.extend(closed.iter().filter(|id| allowed(id)).map(|id| format!("{id}: closed and allowed")));
        assert!(wrong.is_empty(), "{} commands:\n{}", wrong.len(), wrong.join("\n"));
        assert!(refuse_unoffered("sheet.notInTheEngine").is_err_and(|error| error.contains("not offered to agents")));
        assert!(refuse("sheet.notInTheEngine", &serde_json::json!({})).is_err());
        assert!(refuse_unoffered("format.bold").is_err_and(|error| error.contains("format.set")));
        assert!(refuse_unoffered("range.setValues").is_ok() && refuse_unoffered("file.inspect").is_ok());
        // A workbook is made by the sheet_create tool, opened and closed by the server (decision
        // batch 1, section 9): the lifecycle commands are the editor's.
        assert!(refuse_unoffered("file.new").is_err_and(|error| error.contains("sheet_create")));
        for command in ["file.open", "file.close"] {
            assert!(closed.contains(command) && !allowed(command), "{command}");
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

    /// Through the person's editor (no `serve_agents_only`), an agent's catalogue is the one the
    /// headless kit lists: no editor-only command, while the editor keeps all of its own.
    #[test]
    fn the_agents_catalogue_in_the_editor_offers_no_editor_only_command() {
        let doc = <crate::SheetDocument as kition_kit::KitDocument>::create("Untitled.xlsx", 64, 64).unwrap_or_else(|error| panic!("{error}"));
        let editor: Vec<String> = kition_kit::KitDocument::commands(&doc).into_iter().map(|command| command.id).collect();
        let agent: Vec<String> = kition_kit::KitDocument::agent_commands(&doc).into_iter().map(|command| command.id).collect();
        assert!(editor.iter().any(|id| id == "cell.set") && editor.iter().any(|id| id == "file.new"), "the editor keeps its commands");
        for (id, _) in editor_only().iter().filter(|(id, _)| !id.contains('#')) {
            assert!(!agent.contains(id), "{id} is not offered to an agent in the editor");
        }
        assert!(agent.iter().any(|id| id == "range.setValues") && agent.iter().any(|id| id == "format.set"), "{agent:?}");
    }
}
