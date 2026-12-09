//! What an agent is offered of the kit: one way to do each thing (owner, 2026-12-09). The editor
//! keeps its ribbon, menu, key and dialog commands; an agent is not offered the ones another
//! command already does, and a call to one as an agent is refused naming the command to use.
//!
//! [`WITHHELD`] is the one list: the manifest's `agent.exclude` names the same ids in the same
//! order (a test checks it), so a host that reads the manifest leaves them out of its agent's
//! catalogue, and the kit refuses them itself to any agent caller however the call arrives. The
//! headless `kition-sheet` that `kition mcp` runs serves agents only ([`serve_agents_only`]): its
//! catalogue leaves the withheld commands and parameters out, and lists each withheld id as a
//! keyword of the command that replaces it, so an unknown-command answer names that command.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

/// The editor's commands an agent is not offered, each with what an agent uses instead.
pub const WITHHELD: &[(&str, &str)] = &[
    // Cell formatting is one command, format.set, with the style cell.get reads.
    ("format.bold", "format.set {range, style: {font: {bold: true}}}"),
    ("format.italic", "format.set {range, style: {font: {italic: true}}}"),
    ("format.underline", "format.set {range, style: {font: {underline: \"single\"}}}"),
    ("format.doubleUnderline", "format.set {range, style: {font: {underline: \"double\"}}}"),
    ("format.strikethrough", "format.set {range, style: {font: {strikethrough: \"single\"}}}"),
    ("format.superscript", "format.set {range, style: {font: {verticalPosition: \"superscript\"}}}"),
    ("format.subscript", "format.set {range, style: {font: {verticalPosition: \"subscript\"}}}"),
    ("format.fontName", "format.set {range, style: {font: {fontFamily}}}"),
    ("format.fontSize", "format.set {range, style: {font: {fontSize}}}"),
    ("format.increaseFontSize", "format.set {range, style: {font: {fontSize}}} (read the size with cell.get)"),
    ("format.decreaseFontSize", "format.set {range, style: {font: {fontSize}}} (read the size with cell.get)"),
    ("format.color", "format.set {range, style: {font: {color: {\"rgb\": \"#RRGGBB\"}}}}"),
    ("format.fillColor", "format.set {range, style: {fill: {pattern: \"solid\", fg: {\"rgb\": \"#RRGGBB\"}}}}"),
    ("format.alignLeft", "format.set {range, style: {align: {horizontal: \"left\"}}}"),
    ("format.alignCenter", "format.set {range, style: {align: {horizontal: \"center\"}}}"),
    ("format.alignRight", "format.set {range, style: {align: {horizontal: \"right\"}}}"),
    ("format.justify", "format.set {range, style: {align: {horizontal: \"justify\"}}}"),
    ("format.alignTop", "format.set {range, style: {align: {vertical: \"top\"}}}"),
    ("format.alignMiddle", "format.set {range, style: {align: {vertical: \"center\"}}}"),
    ("format.alignBottom", "format.set {range, style: {align: {vertical: \"bottom\"}}}"),
    ("format.wrapText", "format.set {range, style: {align: {wrap: true}}}"),
    ("format.shrinkToFit", "format.set {range, style: {align: {shrink: true}}}"),
    ("format.orientation", "format.set {range, style: {align: {rotation}}}"),
    ("format.increaseIndent", "format.set {range, style: {align: {indent}}} (read the indent with cell.get)"),
    ("format.decreaseIndent", "format.set {range, style: {align: {indent}}} (read the indent with cell.get)"),
    ("format.numberFormat", "format.set {range, style: {numberFormat: \"0.00\"}}"),
    ("format.accounting", "format.set {range, style: {numberFormat}}"),
    ("format.percent", "format.set {range, style: {numberFormat: \"0%\"}}"),
    ("format.comma", "format.set {range, style: {numberFormat: \"#,##0.00\"}}"),
    ("format.increaseDecimal", "format.set {range, style: {numberFormat}} (read the format with cell.get)"),
    ("format.decreaseDecimal", "format.set {range, style: {numberFormat}} (read the format with cell.get)"),
    ("format.borders", "format.set {range, style: {borders: {top, bottom, left, right}}}"),
    ("format.drawBorder", "format.set {range, style: {borders: {top, bottom, left, right}}}"),
    ("cell.lock", "format.set {range, style: {protection: {locked}}}"),
    ("cell.mergeCenter", "cell.merge {range}, then format.set {range, style: {align: {horizontal: \"center\"}}}"),
    ("cell.mergeAcross", "cell.merge {range} for each row"),
    ("edit.formatPainter", "format.set {range, style} with the style cell.get reads"),
    ("cell.formatText", "cell.set {cell, runs} (each run's font as cell.get reads it)"),
    ("checkbox.insert", "format.set {range, style: {checkbox: true}} and range.setValues {range, values} with true or false"),
    ("cell.toggleCheckbox", "range.setValues {range, values} with true or false"),
    // Values and formulas are written with range.setValues.
    ("range.fill", "range.setValues {range, values}"),
    ("symbol.insert", "range.setValues {range, values}"),
    ("command.runLine", "range.setValues {range, values}"),
    ("formula.autoSum", "range.setValues {range, values: [[\"=SUM(B2:B9)\"]]}"),
    ("edit.beginEdit", "range.setValues {range, values}"),
    ("formula.insertFunction", "range.setValues {range, values} with the formula; formula.functions lists functions"),
    ("formula.useInFormula", "range.setValues {range, values} with the formula"),
    ("edit.fillDown", "edit.autoFill {source, target, mode: \"copy\"}"),
    ("edit.fillRight", "edit.autoFill {source, target, mode: \"copy\"}"),
    ("edit.fillUp", "edit.autoFill {source, target, mode: \"copy\"}"),
    ("edit.fillLeft", "edit.autoFill {source, target, mode: \"copy\"}"),
    // Drawing objects are made and changed with drawing.*, by the ids sheet_inspect lists.
    ("shape.insert", "drawing.insert {kind: \"shape\", geometry: {preset}, frame}"),
    ("textBox.insert", "drawing.insert {kind: \"textBox\", frame, text}"),
    ("artText.insert", "drawing.insert {kind: \"textBox\", frame, text: {warp, paragraphs}}"),
    ("shape.setText", "drawing.text {id, text}"),
    ("chart.recommended", "drawing.insert {kind: \"chart\", range, chart: {kind}}"),
    ("chart.quickLayout", "drawing.chart {id, title, legend, dataLabels, gridlines, xTitle, yTitle}"),
    ("chart.formatSelection", "drawing.chart {id, series: [{color}]}"),
    ("chart.shapeFill", "drawing.chart {id, series: [{color}]} for a series, drawing.format {ids, fill} for a shape"),
    ("chart.shapeOutline", "drawing.format {ids, stroke}"),
    ("chart.delete", "drawing.delete {ids}"),
    ("object.delete", "drawing.delete {ids}"),
    ("object.move", "drawing.transform {ids, frame} or {ids, dx, dy}"),
    ("arrange.bringForward", "drawing.arrange {ids, order: \"forward\"} or order \"front\""),
    ("arrange.sendBackward", "drawing.arrange {ids, order: \"backward\"} or order \"back\""),
    ("arrange.rotate", "drawing.transform {ids, rotateBy, flipH, flipV}"),
    ("arrange.align", "drawing.transform {ids, frame} for each object"),
    ("arrange.group", "drawing.group {ids}"),
    ("arrange.selectionPane", "drawing.describe {ids}"),
    ("ink.stroke", "drawing.ink {strokes}"),
    ("ink.pen", "drawing.ink {strokes}"),
    ("ink.pencil", "drawing.ink {strokes}"),
    ("ink.highlighter", "drawing.ink {strokes}"),
    ("ink.eraser", "drawing.erase {x, y, radius}"),
    ("ink.select", "drawing.ink {strokes}"),
    ("ink.lasso", "drawing.describe {ids}"),
    ("ink.shape", "drawing.insert {kind: \"shape\", geometry: {preset}, frame}"),
    ("ink.state", "drawing.ink {strokes}"),
    // One command per setting group.
    ("view.freezeTopRow", "view.freezePanes {sheet, cell: \"A2\"}"),
    ("view.freezeFirstColumn", "view.freezePanes {sheet, cell: \"B1\"}"),
    ("view.freezeRows", "view.freezePanes {sheet, cell}"),
    ("view.freezeColumns", "view.freezePanes {sheet, cell}"),
    ("view.split", "view.freezePanes {sheet, cell}"),
    ("view.zoomIn", "view.zoom {sheet, zoom}"),
    ("view.zoomOut", "view.zoom {sheet, zoom}"),
    ("view.zoomToFit", "view.zoom {sheet, zoom}"),
    ("view.zoomToActual", "view.zoom {sheet, zoom: 1}"),
    ("view.zoomToSelection", "view.zoom {sheet, zoom}"),
    ("view.normal", "sheet_inspect {preview: true} (the view mode is the editor's)"),
    ("view.pageLayout", "sheet_inspect {preview: true} (the view mode is the editor's)"),
    ("view.pageBreakPreview", "sheet_inspect {preview: true} (the view mode is the editor's)"),
    ("page.orientation", "page.pageSetup {sheet, orientation}"),
    ("page.size", "page.pageSetup {sheet, paper}"),
    ("page.margins", "page.pageSetup {sheet, margins: {left, top, right, bottom}, headerDistance, footerDistance}"),
    ("page.printArea", "page.pageSetup {sheet, printArea}"),
    ("page.printTitles", "page.pageSetup {sheet, titleRows: {first, last}, titleColumns: {first, last}}"),
    ("page.scaleToFit", "page.pageSetup {sheet, scale} or {sheet, fitTo: {width, height}}"),
    ("page.printGridlines", "page.pageSetup {sheet, gridlines}"),
    ("page.printHeadings", "page.pageSetup {sheet, headings}"),
    ("page.breaks", "page.pageSetup {sheet, rowBreaks, columnBreaks}"),
    ("page.headerFooter", "page.pageSetup {sheet, header, footer}"),
    ("theme.colors", "theme.set {name} or {colors}"),
    ("theme.fonts", "theme.set {majorFont, minorFont}"),
    ("data.sortAscending", "data.sort {range, keys: [{column, order: \"asc\"}]}"),
    ("data.sortDescending", "data.sort {range, keys: [{column, order: \"desc\"}]}"),
    ("table.removeDuplicates", "data.removeDuplicates {range, columns}"),
    ("table.summarizePivot", "pivot.insert {source, destination, rows, values}"),
    ("pivot.reportLayout", "pivot.layout {pivot, layout}"),
    ("pivot.grandTotals", "pivot.layout {pivot, grandTotalsRows, grandTotalsColumns}"),
    ("pivot.subtotals", "pivot.layout {pivot, subtotals}"),
    ("pivot.style", "pivot.layout {pivot, style}"),
    ("formula.financial", "formula.functions {category: \"Financial\"}"),
    ("formula.logical", "formula.functions {category: \"Logical\"}"),
    ("formula.text", "formula.functions {category: \"Text\"}"),
    ("formula.dateTime", "formula.functions {category: \"DateTime\"}"),
    ("formula.lookupReference", "formula.functions {category: \"Lookup\"}"),
    ("formula.mathTrig", "formula.functions {category: \"MathTrig\"}"),
    ("formula.moreFunctions", "formula.functions {category}"),
    ("formula.recentlyUsed", "sheet.read {formulas: true} (the functions the formulas use)"),
    ("formula.errorChecking", "the sheet_check tool"),
    ("comment.addNote", "comment.add {cell, body}"),
    // Commands name what they act on; the selection and the active cell are the editor's.
    ("select.set", "the command's `range` (or the step's `on`)"),
    ("select.move", "the command's `range`"),
    ("select.next", "the command's `range`"),
    ("select.currentRegion", "the command's `range` (sheet_inspect lists each sheet's used range)"),
    ("select.row", "the command's `range`, such as \"3:3\""),
    ("select.column", "the command's `range`, such as \"C:C\""),
    ("select.gridPoints", "the command's `range` or `ids`"),
    ("edit.selectAll", "the command's `range` (sheet_inspect lists each sheet's used range)"),
    ("edit.goTo", "the command's `range`"),
    ("sheet.next", "the run's `target: {\"sheet\": \"sheet:<id>\"}`"),
    ("sheet.previous", "the run's `target: {\"sheet\": \"sheet:<id>\"}`"),
    ("comment.next", "comment.list, then the comment's `id`"),
    ("comment.previous", "comment.list, then the comment's `id`"),
    ("comment.goto", "comment.list, then the comment's `id`"),
    ("edit.findOptions", "edit.find {text, within, lookIn, wholeCell, byColumns}"),
    // Reads.
    ("select.stats", "sheet.read {range}"),
    ("workbook.statistics", "file.properties"),
    ("name.manage", "sheet_query (the workbook's `names`)"),
    ("app.commands", "the sheet_commands tool"),
    ("file.printPreview", "sheet_inspect {preview: true}"),
    // The editor's own protocol: what is being typed, its panels, its view.
    ("editor.viewport", "nothing: the editor's view"),
    ("editor.wording", "nothing: the editor's language"),
    ("editor.prepareReplica", "nothing: the editor's preparation"),
    ("editor.scheme", "nothing: the editor's colour scheme"),
    ("editor.formula", "range.setValues {range, values}"),
    ("editor.cycleReference", "range.setValues {range, values} with the reference written as wanted"),
    ("editor.acceptFunction", "range.setValues {range, values}"),
    ("editor.contextMenu", "sheet_commands {query}"),
    ("editor.insertText", "range.setValues {range, values}"),
    ("editor.editText", "range.setValues {range, values}"),
    ("editor.freezePreview", "view.freezePanes {sheet, cell}"),
    ("editor.preedit", "range.setValues {range, values}"),
    ("editor.validation", "data.validate {cell, input}"),
    ("editor.commentAnchor", "comment.list"),
    ("editor.commentPlaces", "comment.list"),
    ("view.focusCell", "nothing: the editor's highlight of the selection's rows and columns"),
];

/// Parameters an agent's call may not give a command it is offered, each with what it uses
/// instead: (command, parameter, instead). A parameter inside an object parameter is named by its
/// path (`rule.preset`).
pub const WITHHELD_PARAMS: &[(&str, &str, &str)] = &[
    ("format.set", "edges", "give the borders in `style.borders` ({top, bottom, left, right}, each {style, color})"),
    ("format.set", "merge", "merge with cell.merge {range} and unmerge with cell.unmerge {range}"),
    // A rule is written as conditionalFormat.manageRules and sheet_query read it.
    ("conditionalFormat.apply", "rule.preset", "give the format in `rule.style` ({fill: {fg: {rgb}}, font: {color: {rgb}}})"),
    // A filter's criterion is written as data.filterValues and sheet_query read it.
    ("data.filterBy", "values", "give `criterion: {kind: \"values\", values, blanks}`"),
    ("data.filterBy", "blanks", "give `criterion: {kind: \"values\", values, blanks}`"),
    ("data.filterBy", "custom", "give `criterion: {kind: \"custom\", operator, value, secondOperator?, secondValue?, and}`"),
    ("data.filterBy", "top", "give `criterion: {kind: \"top\", bottom, percent, count}`"),
    ("data.filterBy", "aboveAverage", "give `criterion: {kind: \"average\", above}`"),
    ("pivot.recommended", "apply", "make the pivot table with pivot.insert {source, destination, rows, values}"),
    ("link.insert", "remove", "remove links with edit.clearHyperlinks {range}"),
];

/// Values of a parameter an agent's call may not give, each with what it uses instead:
/// (command, parameter, value, instead).
const WITHHELD_VALUES: &[(&str, &str, &str, &str)] = &[
    ("cell.insert", "shift", "row", "row.insert {range}"),
    ("cell.insert", "shift", "column", "column.insert {range}"),
    ("cell.delete", "shift", "row", "row.delete {range}"),
    ("cell.delete", "shift", "column", "column.delete {range}"),
    ("table.formatAs", "mode", "table", "table.insert {range, style}"),
];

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

/// What an agent uses instead of `command`, when the editor keeps `command` for itself.
pub fn withheld(command: &str) -> Option<&'static str> {
    WITHHELD.iter().find(|(id, _)| *id == command).map(|(_, instead)| *instead)
}

/// Refuses what an agent's call may not say: a withheld command, a withheld parameter, a withheld
/// value. Runs before the command, so a refused call changes nothing.
pub fn refuse(command: &str, params: &Value) -> Result<(), String> {
    if let Some(instead) = withheld(command) {
        return Err(format!("`{command}` is the editor's, not offered to agents: use {instead}"));
    }
    for (id, param, instead) in WITHHELD_PARAMS {
        if *id == command && param.split('.').try_fold(params, |at, key| at.get(key)).is_some() {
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

/// The commands an agent is offered: the catalogue without [`WITHHELD`], without the parameters
/// kept for the editor, and with each kept command found by the ids it replaces (`keywords`).
pub(crate) fn offer(commands: &mut Vec<kition_kit::KitCommand>) {
    commands.retain(|command| withheld(&command.id).is_none());
    for command in commands.iter_mut() {
        for (id, param, instead) in WITHHELD_PARAMS {
            if command.id != *id {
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
        for (old, instead) in WITHHELD {
            if instead.split([' ', ',']).next() == Some(command.id.as_str()) && !command.keywords.iter().any(|keyword| keyword == old) {
                command.keywords.push((*old).to_owned());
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

    /// The manifest's `agent.exclude` is this list, in its order: one list, which hosts that read
    /// the manifest and the kit itself both keep from agents.
    #[test]
    fn the_manifest_excludes_exactly_the_withheld_commands() {
        let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap_or_default();
        let excluded: Vec<&str> = manifest["agent"]["exclude"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let withheld: Vec<&str> = WITHHELD.iter().map(|(id, _)| *id).collect();
        assert_eq!(excluded, withheld);
    }

    /// Every withheld command names what replaces it, and a command named as a replacement is one
    /// the kit offers.
    #[test]
    fn every_replacement_is_a_command_agents_are_offered() {
        let doc = <crate::SheetDocument as kition_kit::KitDocument>::create("Untitled.xlsx", 64, 64).unwrap_or_else(|error| panic!("{error}"));
        let ids: Vec<String> = kition_kit::KitDocument::commands(&doc).into_iter().map(|command| command.id).collect();
        for (old, instead) in WITHHELD {
            assert!(ids.iter().any(|id| id == old), "{old} is not a command");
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
