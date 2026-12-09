//! A name follows its persistent target cell across positional edits.
use crate::{
    SheetDocument, ids,
    place::{merged, premise, window},
};
use kition_kit::Under;
use serde_json::{Value, json};

/// What a call writing through a defined name stands on, as the call it amounts to.
pub(crate) enum NamedWrite {
    /// Not a write through a defined name.
    None,
    /// `range.setValues` of one plain value into a one-cell name: the entry `cell.set {name,
    /// input}` makes, which holds the name's definition and the cell.
    Entry(Value),
    /// `range.setValues` into a name of several cells: the write to its cells (`range` in A1,
    /// `sheet` the cells' sheet), and the definitions it went through, which it holds as well.
    Cells(Value, Vec<usize>),
    /// `range` is neither A1 references nor a name in scope here (a name deleted since): the
    /// write stands on the whole document, as a write through a name it cannot resolve does.
    Unresolved,
}

impl SheetDocument {
    /// `range.setValues` whose `range` is a defined name (a reference in the sheet's reference
    /// grammar, as a formula writes it), as the call it amounts to for its premises.
    pub(crate) fn named_write(&self, command: &str, params: &Value) -> Result<NamedWrite, String> {
        if command != "range.setValues" {
            return Ok(NamedWrite::None);
        }
        let Some(text) = params.get("range").and_then(Value::as_str) else { return Ok(NamedWrite::None) };
        let (prefix, body) = match text.rsplit_once('!') {
            Some((sheet, body)) => (Some(sheet.trim_matches('\'').replace("''", "'")), body),
            None => (None, text),
        };
        if body.split(',').all(|part| kition_sheet_engine::core::RangeRef::parse(part).is_some()) {
            return Ok(NamedWrite::None);
        }
        let state = self.doc_state()?;
        let wb = &state.wb;
        let context = match (prefix, params.get("sheet")) {
            (Some(name), _) => wb.sheet_index(&name),
            (None, Some(Value::Number(index))) => index.as_u64().map(|index| index as usize),
            (None, Some(Value::String(sheet))) => match sheet.strip_prefix("sheet:") {
                Some(id) => id.parse().ok().and_then(|id| ids::sheet_index(wb, id)),
                None => wb.sheet_index(sheet),
            },
            _ => None,
        }
        .unwrap_or(wb.active_sheet);
        if wb.name(body, context).is_none() {
            return Ok(NamedWrite::Unresolved);
        }
        let Ok(named) = kition_sheet_engine::cmd::formulas::named_range(wb, context, body, "range.setValues") else {
            return Ok(NamedWrite::Unresolved);
        };
        let values = params.get("values").and_then(Value::as_array);
        let single = values.filter(|rows| rows.len() == 1).and_then(|rows| match &rows[0] {
            Value::Array(row) if row.len() == 1 => Some(&row[0]),
            Value::Array(_) => None,
            value => Some(value),
        });
        if named.range.is_single()
            && let Some(value) = single.filter(|value| !value.is_object())
        {
            let input = match value {
                Value::Null => String::new(),
                Value::Bool(true) => "TRUE".into(),
                Value::Bool(false) => "FALSE".into(),
                Value::Number(number) => number.to_string(),
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            return Ok(NamedWrite::Entry(json!({"sheet": context, "name": body, "input": input})));
        }
        let mut cells = params.clone();
        cells["range"] = json!(named.range.a1());
        cells["sheet"] = json!(named.sheet);
        Ok(NamedWrite::Cells(cells, named.definitions))
    }

    /// The premises of the definitions `definitions` (indexes in the workbook's names).
    pub(crate) fn name_definition_premises(&self, under: &mut Under, definitions: &[usize]) -> Result<(), String> {
        let state = self.doc_state()?;
        let kdm = state.kdm();
        for &index in definitions {
            if let Some(definition) = state.wb.names.get(index) {
                under.premises.push(premise("workbook", [format!("names[name={}]", json!(definition.name))]));
            }
            if let Some(raw) = kdm.and_then(|kdm| kdm.model().ids().names.get(index).cloned()) {
                let id = format!("name:{raw}");
                under.objects.push(json!(id));
                under.premises.push(premise(id, ["name", "scope", "formula", "props"]));
            }
        }
        Ok(())
    }

    pub(crate) fn named_cell_premises(&self, params: &Value, context: usize) -> Result<Option<Under>, String> {
        let state = self.doc_state()?;
        let wb = &state.wb;
        let Some(name) = params.get("name").and_then(Value::as_str) else { return Ok(None) };
        let Ok(resolved) = kition_sheet_engine::cmd::formulas::named_cell(wb, context, name) else { return Ok(None) };
        let Some(sheet) = wb.sheet(resolved.sheet) else { return Ok(None) };
        let Some(kdm) = state.kdm() else { return Ok(None) };
        let Some(axes) = kdm.model().ids().sheets.get(resolved.sheet) else { return Ok(None) };
        let (Some(row), Some(col)) = (axes.rows.get(resolved.at.row as usize), axes.cols.get(resolved.at.col as usize)) else { return Ok(None) };
        if sheet.cell(resolved.at).is_none() {
            return Ok(None);
        }
        let input = params.get("input").or_else(|| params.get("value")).and_then(Value::as_str).unwrap_or_default();
        let mut preview = wb.as_ref().clone();
        let parsed = kition_sheet_engine::cmd::edit::input_to_cell(input, resolved.sheet, resolved.at, &mut preview).map_err(crate::engine_error)?;
        if parsed.as_ref().is_some_and(|cell| cell.formula.is_some()) || params.get("array").and_then(Value::as_bool) == Some(true) {
            return Ok(None);
        }
        let sid = ids::sheet_tool_id(sheet);
        let mut under = Under::default();
        // The fitted-row digest includes the destination's complete cell value and style.
        // Its persistent row id survives insertion without exposing an internal cell id.
        under.premises.push(premise(format!("row:{row}"), ["info", "~layout"]));
        under.premises.push(premise(format!("column:{col}"), ["info.style"]));
        under.premises.push(premise(sid, ["props.protection", "merges", "tables", "validations"]));
        under.premises.push(premise("workbook", ["props.defaultStyle", "props.dateSystem"]));
        self.name_definition_premises(&mut under, &resolved.definitions)?;
        if let Some(index) = params.get("sheet").and_then(Value::as_u64) {
            window(&mut under, "workbook", "sheets", index as usize, index as usize + 1);
        }
        merged(&mut under);
        Ok(Some(under))
    }
}
