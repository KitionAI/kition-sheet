//! `results.json`, the entry of a `.ksheet` for a workbook in manual calculation: the results its
//! formulas show, which stay until the person calculates and which nothing in the content gives (one
//! may be stale, or of a function that this engine does not know). A workbook that is calculated by
//! itself has none: its results are calculated as it opens.
//!
//! ```json
//! {"content": "<the SHA-256 of content.json>", "sheets": {"Pay": {"B1": 125, "B2": {"error": "#N/A"}}}}
//! ```
//!
//! The results are of the content beside them alone. Beside another one, and where they do not read
//! as results, the formulas are calculated.

use kition_kit::session::sha256_hex;
use kition_sheet_core::{CellError, CellRef, Value};
use kition_sheet_model::{CalcMode, Workbook};
use serde_json::{Map, Value as Json, json};

/// The entry's name.
pub(crate) const ENTRY: &str = "results.json";

/// The entry for `content` beside the results `workbook` shows; `None` when it has none to keep: it is
/// not in manual calculation, or asks to be calculated as it opens.
pub(crate) fn entry(workbook: &Workbook, content: &[u8]) -> Option<(String, Vec<u8>)> {
    if workbook.calc.mode != CalcMode::Manual || workbook.calc.full_calc_on_load {
        return None;
    }
    let mut sheets = Map::new();
    for sheet in &workbook.sheets {
        let formulas = sheet.cells.iter().filter(|(_, cell)| cell.formula.is_some());
        let results: Map<String, Json> = formulas.filter_map(|(at, cell)| Some((at.a1(), written(&cell.value)?))).collect();
        if !results.is_empty() {
            sheets.insert(sheet.name.clone(), Json::Object(results));
        }
    }
    let held = !sheets.is_empty();
    held.then(|| (ENTRY.to_owned(), json!({ "content": sha256_hex(content), "sheets": sheets }).to_string().into_bytes()))
}

/// Whether the results of `entry` are of `content`.
pub(crate) fn is_of(entry: &[u8], content: &[u8]) -> bool {
    let held = serde_json::from_slice::<Json>(entry).ok();
    held.as_ref().and_then(|held| held.get("content")?.as_str()) == Some(sha256_hex(content).as_str())
}

/// Puts the results `entry` has into the formulas of `workbook`, read from `content`. Answers whether
/// they are of that content.
pub(crate) fn put(entry: &[u8], content: &[u8], workbook: &mut Workbook) -> bool {
    let Some(held) = serde_json::from_slice::<Json>(entry).ok().filter(|_| is_of(entry, content)) else { return false };
    for (name, results) in held.get("sheets").and_then(Json::as_object).into_iter().flatten() {
        let Some(sheet) = workbook.sheet_index(name).and_then(|index| workbook.sheet_mut(index)) else { continue };
        for (at, result) in results.as_object().into_iter().flatten() {
            if let Some(cell) = CellRef::parse(at).and_then(|at| sheet.cells.get_mut(at)).filter(|cell| cell.formula.is_some())
                && let Some(value) = read(result)
            {
                cell.value = value;
            }
        }
    }
    true
}

fn written(value: &Value) -> Option<Json> {
    match value {
        Value::Number(number) => Some(json!(number)),
        Value::Text(text) => Some(json!(text.as_ref())),
        Value::Bool(held) => Some(json!(held)),
        Value::Error(error) => Some(json!({ "error": error.as_str() })),
        Value::Empty | Value::Array(_) => None,
    }
}

fn read(result: &Json) -> Option<Value> {
    match result {
        Json::Number(number) => number.as_f64().map(Value::Number),
        Json::String(text) => Some(Value::text(text.as_str())),
        Json::Bool(held) => Some(Value::Bool(*held)),
        Json::Object(error) => error.get("error")?.as_str().and_then(CellError::parse).map(Value::Error),
        Json::Null | Json::Array(_) => None,
    }
}
