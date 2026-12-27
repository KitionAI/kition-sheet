//! Address coverage follows logical axes, including their unmaterialized empty tail.
use kition_kit::{ContentAsk, ContentPremise, Covered, CoveredAsk, CoveredAt, Covers, DerivedValues, Premise, Under, Within};
use kition_sheet_engine::model::{LineInfo, Style, StyleId, Workbook};
use serde_json::{Value, json};

use crate::{SheetDocument, ids};

fn axis(window: &Within) -> bool {
    matches!(window.field.as_str(), "rows" | "columns") && window.parent.as_str().is_some_and(|id| id.starts_with("sheet:"))
}

fn line(id: &Value) -> bool {
    id.as_str().is_some_and(|id| id.starts_with("row:") || id.starts_with("column:"))
}

fn overlay(current: &mut Value, previous: &Value) {
    if let (Some(current), Some(previous)) = (current.as_object_mut(), previous.as_object()) {
        for (key, value) in previous {
            if value.is_null() {
                current.remove(key);
            } else if let Some(current) = current.get_mut(key) {
                overlay(current, value);
            } else {
                current.insert(key.clone(), value.clone());
            }
        }
    } else {
        *current = previous.clone();
    }
}

fn members(order: &Value, window: &Within) -> Result<Vec<Value>, String> {
    let anchors = order.get(&window.field).and_then(Value::as_object).ok_or("structural axis anchors are unavailable")?;
    Ok(anchors
        .iter()
        .filter_map(|(id, anchor)| {
            let index = anchor.get("index").and_then(Value::as_u64)?;
            let covered = if window.from == window.to { index <= window.from as u64 } else { index < window.to as u64 };
            covered.then(|| json!(id))
        })
        .collect())
}

fn at(value: &Value, path: &str) -> Value {
    path.split('.').try_fold(value, |value, key| value.get(key)).cloned().unwrap_or(Value::Null)
}

/// What line `axis` holds in `contents` ([`SheetDocument::axis_values`]); `None` for a line it does not have.
pub(crate) fn fields_of<'a>(contents: &'a Value, axis: &str) -> Option<&'a Value> {
    contents["held"].get(usize::try_from(contents["lines"].get(axis)?.as_u64()?).ok()?)
}

/// The values a row or a column has of its own, which `contents` gathers.
const LINE_VALUES: &[&str] = &[
    "layout",
    "fit",
    "style",
    "outline",
    "hidden",
    "insertFormat",
    "insertBoundary",
    "spellingInputs",
    "spellingHeader",
    "conditionalAreas",
    "headerReferences",
];

/// The values of the lines (rows or columns) no cell is in, by what is set on the line itself: a
/// workbook may set one format on all 16,384 columns, and their values are computed once.
#[derive(Default)]
pub(crate) struct PlainLines(Vec<(Option<LineInfo>, serde_json::Map<String, Value>)>);

impl PlainLines {
    /// The most kinds remembered: lines that all differ are not looked for in a long list.
    const KINDS: usize = 16;

    pub(crate) fn like(&self, info: Option<LineInfo>) -> Option<serde_json::Map<String, Value>> {
        self.0.iter().rev().find(|(kept, _)| *kept == info).map(|(_, values)| values.clone())
    }

    pub(crate) fn keep(&mut self, info: Option<LineInfo>, values: &serde_json::Map<String, Value>) {
        if self.0.len() == Self::KINDS {
            self.0.remove(0);
        }
        self.0.push((info, values.clone()));
    }
}

/// Styles as digests, each made once: they are compared, never shown, and a sheet has thousands of
/// cells in a few styles of 700 characters.
#[derive(Default)]
pub(crate) struct StyleDigests(std::cell::RefCell<std::collections::HashMap<StyleId, String>>);

impl StyleDigests {
    /// The digest of style `id`, which is `style`.
    pub(crate) fn of(&self, id: StyleId, style: impl FnOnce() -> Style) -> Result<String, String> {
        if let Some(digest) = self.0.borrow().get(&id) {
            return Ok(digest.clone());
        }
        let digest = kition_kit::session::sha256_hex(&serde_json::to_vec(&style()).map_err(|error| error.to_string())?);
        self.0.borrow_mut().insert(id, digest.clone());
        Ok(digest)
    }

    /// The digest of the style set on a line; null when none is.
    pub(crate) fn of_line(&self, wb: &Workbook, info: Option<LineInfo>) -> Result<Value, String> {
        info.and_then(|info| info.style).map_or(Ok(Value::Null), |id| Ok(json!(self.of(id, || wb.styles.get(id).clone())?)))
    }
}

impl SheetDocument {
    pub(crate) fn axis_order(&self, si: usize) -> Result<Value, String> {
        let state = self.doc_state()?;
        let kdm = state.kdm().ok_or("logical axes need an observed KDM state")?;
        let axes = kdm.model().ids().sheets.get(si).ok_or("logical sheet is unavailable")?;
        let mut order = serde_json::Map::new();
        for field in ["rows", "columns"] {
            let mut anchors = serde_json::Map::new();
            let mut live = 0usize;
            for id in kdm.kdm_state().list(&axes.object, field).map_err(|error| error.to_string())? {
                let gone = kdm.kdm_state().get(&id, "gone").map_err(|error| error.to_string())? == true;
                let padding = id.as_str().starts_with('p') && id.as_str().len() == 33;
                if gone || !padding {
                    anchors.insert(format!("{}:{id}", if field == "rows" { "row" } else { "column" }), json!({"index":live,"gone":gone}));
                }
                live = live.saturating_add(usize::from(!gone));
            }
            order.insert(field.into(), Value::Object(anchors));
        }
        Ok(Value::Object(order))
    }

    fn axis_members(&self, window: &Within, historical: Option<&Value>) -> Result<Vec<Value>, String> {
        let si = self
            .doc_state()?
            .wb
            .sheets
            .iter()
            .position(|sheet| json!(ids::sheet_tool_id(sheet)) == window.parent)
            .ok_or("address sheet is unavailable")?;
        let mut order = self.axis_order(si)?;
        if let Some(previous) = historical {
            overlay(&mut order, previous);
        }
        members(&order, window)
    }

    pub(crate) fn logical_axis_premises(&self, mut under: Under) -> Result<Under, String> {
        if !under.within.iter().any(axis) {
            return Ok(under);
        }
        let state = self.doc_state()?;
        let kdm = state.kdm().ok_or("logical axes need an observed KDM state")?;
        let mut owners = std::collections::BTreeMap::new();
        for (si, axes) in kdm.model().ids().sheets.iter().enumerate() {
            let Some(sheet) = state.wb.sheet(si) else { continue };
            for (prefix, ids) in [("row", &axes.rows), ("column", &axes.cols)] {
                for id in ids {
                    owners.insert(format!("{prefix}:{id}"), ids::sheet_tool_id(sheet));
                }
            }
        }
        under.objects.retain(|id| !line(id));
        let mut held = Vec::new();
        for premise in std::mem::take(&mut under.premises) {
            if let Some((id, sheet)) = premise.id.as_str().and_then(|id| owners.get(id).map(|owner| (id, owner))) {
                let fields = premise.fields.unwrap_or_else(|| vec!["*".into()]);
                if !fields.is_empty() {
                    under.content.push(ContentPremise {
                        id: json!("axis:all"),
                        field: "~contents".into(),
                        region: json!({"sheet":sheet,"axis":id,"fields":fields}),
                    });
                }
            } else {
                held.push(premise);
            }
        }
        under.premises = held;
        let mut physical = Vec::new();
        for window in std::mem::take(&mut under.within) {
            if !axis(&window) {
                physical.push(window);
                continue;
            }
            for id in self.axis_members(&window, None)? {
                under.objects.push(id.clone());
                under.premises.push(Premise::on(id).fields(Vec::<String>::new()).positions(["index", "gone"]));
            }
            let covers = under.covers.get_or_insert_with(Covers::default);
            if !covers.fields.iter().any(|field| field == "~axisOrder") {
                covers.fields.push("~axisOrder".into());
            }
        }
        under.within = physical;
        crate::place::merged(&mut under);
        Ok(under)
    }

    pub(crate) fn logical_axis_covered(&self, command: &str, params: &Value, objects: &[CoveredAsk]) -> Result<Option<CoveredAt>, String> {
        let raw = self.shared_edit_premises(command, params, self.call_premises(command, params)?)?;
        let windows: Vec<_> = raw.as_ref().into_iter().flat_map(|under| &under.within).filter(|window| axis(window)).collect();
        if windows.is_empty() {
            return self.premise_covered(command, params, objects);
        }
        let logical = self.logical_axis_premises(raw.clone().unwrap_or_default())?;
        let mut answer = self.premise_covered(command, params, objects)?.unwrap_or_else(|| CoveredAt { under: logical.objects, covered: Vec::new() });
        answer.under.retain(|id| !line(id));
        let mut unknown = false;
        for window in windows {
            let previous = objects.iter().find(|ask| ask.id == window.parent);
            unknown |= previous.is_some_and(|ask| ask.deleted || ask.unknown.iter().any(|field| field == "~axisOrder" || field == "$was"));
            answer.under.extend(self.axis_members(window, previous.and_then(|ask| ask.before.get("~axisOrder")))?);
        }
        answer.under.sort_by_key(Value::to_string);
        answer.under.dedup();
        for ask in objects {
            if let Some(covered) = answer.covered.iter_mut().find(|covered| covered.id == ask.id) {
                if unknown {
                    covered.covered = None;
                }
            } else {
                answer.covered.push(Covered {
                    id: ask.id.clone(),
                    covered: (!unknown).then(|| answer.under.contains(&ask.id)),
                    ..Default::default()
                });
            }
        }
        Ok(Some(answer))
    }

    pub(crate) fn axis_content_at(&self, ask: &ContentAsk) -> Result<Option<bool>, String> {
        if ask.premise.field != "~contents" {
            return Ok(None);
        }
        let axis = ask.premise.region.get("axis").and_then(Value::as_str).ok_or("axis content needs an identity")?;
        let fields = ask.premise.region.get("fields").and_then(Value::as_array).ok_or("axis content needs fields")?;
        let values = self.premise_derived(std::slice::from_ref(&ask.premise.id), &[])?;
        let now = values
            .iter()
            .find(|value| value.id == ask.premise.id)
            .and_then(|value| value.values.get("contents"))
            .ok_or("axis contents are unavailable")?;
        // ContentAsk carries the complete historical value, including absent axes.
        let before = &ask.before;
        let empty = self.empty_axis_contents(&ask.premise.region["sheet"], axis.starts_with("row:"))?;
        let before = fields_of(before, axis).unwrap_or(&empty);
        let now = fields_of(now, axis).unwrap_or(&empty);
        for field in fields.iter().filter_map(Value::as_str) {
            if field == "*" {
                if before != now {
                    return Ok(Some(true));
                }
            } else if at(before, field) != at(now, field) {
                return Ok(Some(true));
            }
        }
        Ok(Some(false))
    }

    fn empty_axis_contents(&self, sid: &Value, rows: bool) -> Result<Value, String> {
        let state = self.doc_state()?;
        let sheet = state.wb.sheets.iter().find(|sheet| json!(ids::sheet_tool_id(sheet)) == *sid).ok_or("axis sheet is unavailable")?;
        let style = state.wb.styles.get(Default::default());
        let layout = if rows { json!([[], [], null, sheet.default_row_height, style]) } else { json!([[], null, style]) };
        let hash = |value: &Value| serde_json::to_vec(value).map(|bytes| kition_kit::session::sha256_hex(&bytes)).map_err(|error| error.to_string());
        Ok(json!({"info":null,"~style":null,"~hidden":false,"~outline":0,"~fit":hash(&json!([]))?,"~layout":hash(&layout)?}))
    }

    /// The order of each sheet's lines and, under `axis:all`, what every line holds: `contents`
    /// `{lines: {"<line's id>": n}, held: [fields…]}`, a line by the place of its fields in `held`, where
    /// neighbours that hold the same share one: a format set on every column is one entry, not 16,384.
    pub(crate) fn axis_values(&self, wanted: &[Value], names: &[String], found: &mut Vec<DerivedValues>) -> Result<(), String> {
        let state = self.doc_state()?;
        let Some(kdm) = state.kdm() else { return Ok(()) };
        let requested: std::collections::HashSet<_> = wanted.iter().filter_map(Value::as_str).collect();
        let wants = |id: &str| wanted.is_empty() || requested.contains(id);
        let order = names.is_empty() || names.iter().any(|name| name == "axisOrder");
        let contents = wants("axis:all") && (names.is_empty() || names.iter().any(|name| name == "contents"));
        // A deleted line stays in the model. Missing values on it would discard
        // the history of every live line, including the spelling inputs.
        let mut gone = Vec::new();
        if wanted.is_empty() || wanted.iter().any(line) {
            for (field, ty) in [("rows", "Row"), ("columns", "Column")] {
                let Some(def) = kdm.kdm_state().schema().types.get(ty) else { continue };
                let values: serde_json::Map<_, _> =
                    def.derived.keys().filter(|name| names.is_empty() || names.contains(name)).map(|name| (name.clone(), Value::Null)).collect();
                if !values.is_empty() {
                    gone.push((field, values));
                }
            }
        }
        if !order && !contents && gone.is_empty() {
            return Ok(());
        }
        let mut layout = Vec::new();
        // Asked for every value of every object, `found` has the lines' already.
        let complete = wanted.is_empty() && (names.is_empty() || LINE_VALUES.iter().all(|value| names.iter().any(|name| name == value)));
        if contents && !complete {
            self.row_layout_values(&[], &[], &mut layout)?;
            self.edit_read_values(&[], &[], &mut layout)?;
            self.object_read_values(&[], &[], &mut layout)?;
            self.view_read_values(&[], &[], &mut layout)?;
            self.conditional_read_values(&[], &["conditionalAreas".into()], &mut layout)?;
            self.table_formula_values(&[], &[], &mut layout)?;
        }
        let mut by_axis = std::collections::BTreeMap::<String, serde_json::Map<String, Value>>::new();
        if contents {
            for value in found.iter().chain(&layout) {
                if let Some(id) = value.id.as_str().filter(|id| id.starts_with("row:") || id.starts_with("column:")) {
                    by_axis.entry(id.into()).or_default().extend(value.values.iter().map(|(key, value)| (format!("~{key}"), value.clone())));
                }
            }
        }
        let mut lines = serde_json::Map::new();
        let mut held: Vec<Value> = Vec::new();
        for (si, sheet) in state.wb.sheets.iter().enumerate() {
            let Some(axes) = kdm.model().ids().sheets.get(si) else { continue };
            let id = ids::sheet_tool_id(sheet);
            let give_order = order && wants(&id);
            if give_order || !gone.is_empty() {
                let anchors = self.axis_order(si)?;
                for (field, values) in &gone {
                    for (key, anchor) in anchors[*field].as_object().into_iter().flatten() {
                        if anchor["gone"] == true && wants(key) {
                            found.push(DerivedValues { id: json!(key), values: values.clone() });
                        }
                    }
                }
                if give_order {
                    found.push(DerivedValues { id: json!(id), values: serde_json::Map::from_iter([("axisOrder".into(), anchors)]) });
                }
            }
            if contents {
                for (prefix, ids) in [("row", &axes.rows), ("column", &axes.cols)] {
                    for raw in ids {
                        let axis = format!("{prefix}:{raw}");
                        let mut fields =
                            serde_json::Map::from_iter([("info".into(), kdm.kdm_state().get(raw, "info").map_err(|error| error.to_string())?)]);
                        if let Some(values) = by_axis.remove(&axis) {
                            fields.extend(values);
                        }
                        let fields = Value::Object(fields);
                        if held.last() != Some(&fields) {
                            held.push(fields);
                        }
                        lines.insert(axis, json!(held.len() - 1));
                    }
                }
            }
        }
        if contents {
            let all = json!({ "lines": lines, "held": held });
            found.push(DerivedValues { id: json!("axis:all"), values: serde_json::Map::from_iter([("contents".into(), all)]) });
        }
        Ok(())
    }
}
