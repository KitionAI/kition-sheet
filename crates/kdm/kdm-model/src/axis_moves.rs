//! Sparse logical axis identities for ordered submissions. A run names an interval
//! of the original axis or of one insertion. Padding cells never creates a run.
//! The KDM list orders concurrent insertions and its projection gives each exported
//! transaction a before-image, including after live rebase and partial acceptance.
use kition_kit::axis::{Axis, AxisMove, MoveKind};
use kition_kit::kdm::{KdmState, ObjectId, Tx};
use kition_sheet_formula::adjust::{Axis as FormulaAxis, Edit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::{KdmResult, kdm_err};

#[derive(Clone, Serialize, Deserialize)]
struct Span {
    source: String,
    start: u32,
    end: u32,
}

#[derive(Clone, Serialize, Deserialize)]
struct Change {
    id: String,
    axis: Axis,
    count: u32,
    kind: MoveKind,
    // Insert before the first surviving anchor. Delete precisely these identities.
    spans: Vec<Span>,
}

fn slice(span: &Span, start: u32, end: u32) -> Span {
    Span { source: span.source.clone(), start, end }
}

fn layout(history: &[Change], axis: Axis) -> Vec<Span> {
    let mut lines = vec![Span { source: String::new(), start: 0, end: u32::MAX }];
    for entry in history.iter().filter(|e| e.axis == axis) {
        match entry.kind {
            MoveKind::Insert => {
                let mut spot = None;
                for anchor in &entry.spans {
                    if let Some((index, line)) =
                        lines.iter().enumerate().find(|(_, s)| s.source == anchor.source && s.end > anchor.start && s.start < anchor.end)
                    {
                        spot = Some((index, line.start.max(anchor.start)));
                        break;
                    }
                }
                let new = Span { source: entry.id.clone(), start: 0, end: entry.count };
                if let Some((index, at)) = spot {
                    let span = lines[index].clone();
                    let before = slice(&span, span.start, at);
                    let after = slice(&span, at, span.end);
                    lines.splice(index..=index, [before, new, after].into_iter().filter(|s| s.start < s.end));
                } else {
                    lines.push(new);
                }
            }
            MoveKind::Delete => lines = difference(&lines, &entry.spans).into_iter().map(|(_, s)| s).collect(),
        }
    }
    lines
}

/// Pieces of left absent from right, with their original display positions.
fn difference(left: &[Span], right: &[Span]) -> Vec<(u64, Span)> {
    let mut out = Vec::new();
    let mut pos = 0;
    for line in left {
        let mut covered: Vec<_> = right.iter().filter(|s| s.source == line.source && s.start < line.end && s.end > line.start).collect();
        covered.sort_unstable_by_key(|s| s.start);
        let mut start = line.start;
        for span in covered {
            if start < span.start {
                out.push((pos + u64::from(start - line.start), slice(line, start, span.start)));
            }
            start = start.max(span.end.min(line.end));
        }
        if start < line.end {
            out.push((pos + u64::from(start - line.start), slice(line, start, line.end)));
        }
        pos += u64::from(line.end - line.start);
    }
    out
}

fn history(value: &Value) -> KdmResult<Vec<Change>> {
    if value.is_null() { Ok(Vec::new()) } else { serde_json::from_value(value.clone()).map_err(kdm_err) }
}

pub(super) fn record(tx: &mut Tx<'_>, sheet: &ObjectId, edit: &Edit) -> KdmResult<()> {
    let (axis, at, count, kind) = match *edit {
        Edit::Insert { axis, at, count } => (axis, at, count, MoveKind::Insert),
        Edit::Delete { axis, at, count } => (axis, at, count, MoveKind::Delete),
        _ => return Ok(()),
    };
    let axis = match axis {
        FormulaAxis::Rows => Axis::Rows,
        FormulaAxis::Cols => Axis::Columns,
    };
    let mut entries = history(&tx.get(sheet, "axisHistory")?)?;
    let mut offset = 0u64;
    let mut spans = Vec::new();
    let end = if kind == MoveKind::Insert { u64::MAX } else { u64::from(at) + u64::from(count) };
    for line in layout(&entries, axis) {
        let next = offset + u64::from(line.end - line.start);
        let lo = offset.max(u64::from(at));
        let hi = next.min(end);
        if lo < hi {
            spans.push(slice(&line, line.start + (lo - offset) as u32, line.start + (hi - offset) as u32));
        }
        offset = next;
        if offset >= end {
            break;
        }
    }
    let id = tx.create("AxisChange", Default::default())?;
    let entry = Change { id: id.as_str().into(), axis, count, kind, spans };
    tx.set(&id, "change", json!(entry))?;
    tx.list_insert(sheet, "axisChanges", entries.len(), &id)?;
    entries.push(entry);
    tx.set(sheet, "axisHistory", json!(entries))
}

pub(super) fn repair(tx: &mut Tx<'_>, sheet: &ObjectId) -> KdmResult<bool> {
    let ids = tx.list_items(sheet, "axisChanges")?;
    let previous = tx.get(sheet, "axisHistory")?;
    if ids.is_empty() && previous.is_null() {
        return Ok(false);
    }
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        if tx.exists(&id) {
            entries.push(tx.get(&id, "change")?);
        }
    }
    let current = if entries.is_empty() { Value::Null } else { Value::Array(entries) };
    if current == previous {
        return Ok(false);
    }
    tx.set(sheet, "axisHistory", current)?;
    Ok(true)
}

fn movements(sheet: &str, axis: Axis, kind: MoveKind, from: &[Change], to: &[Change]) -> Result<Vec<AxisMove>, String> {
    let (left, right) = if kind == MoveKind::Insert { (to, from) } else { (from, to) };
    let delta = difference(&layout(left, axis), &layout(right, axis));
    let mut ranges: Vec<(u64, u32)> = Vec::new();
    for (at, span) in delta {
        let count = span.end - span.start;
        if let Some((prev, n)) = ranges.last_mut()
            && *prev + u64::from(*n) == at
        {
            *n = n.checked_add(count).ok_or("axis length overflow")?;
        } else {
            ranges.push((at, count));
        }
    }
    if kind == MoveKind::Delete {
        ranges.reverse();
    }
    ranges
        .into_iter()
        .map(|(at, count)| Ok(AxisMove { scope: sheet.into(), axis, kind, at: u32::try_from(at).map_err(|e| e.to_string())?, count }))
        .collect()
}

pub fn live_axis_moves(bytes: &[u8]) -> Result<Vec<AxisMove>, String> {
    let batch: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut result = Vec::new();
    for change in batch["changes"].as_array().ok_or("missing live transactions")? {
        let ops = change["ops"].as_array().ok_or("missing transaction operations")?;
        let mut previous = HashMap::new();
        let mut entries = HashMap::new();
        for op in ops.iter().filter(|op| op["field"] == "axisHistory" && op["op"] == "set") {
            let sheet = op["id"].as_str().ok_or("missing axis owner")?;
            let before = history(&op["was"]).map_err(|e| e.to_string())?;
            for e in before.iter().cloned().chain(history(&op["value"]).map_err(|e| e.to_string())?) {
                entries.insert(e.id.clone(), e);
            }
            previous.entry(sheet).or_insert(before);
        }
        for op in ops.iter().filter(|op| op["field"] == "axisChanges") {
            let sheet = op["id"].as_str().ok_or("missing axis owner")?;
            let history = previous.get_mut(sheet).ok_or("missing axis before-image")?;
            let id = op["item"].as_str().ok_or("missing axis change")?;
            let entry = entries.get(id).ok_or("unknown axis change")?;
            let before = history.clone();
            let kind = match op["op"].as_str() {
                Some("listInsert") => {
                    let index = op["index"].as_u64().ok_or("missing axis change index")? as usize;
                    history.insert(index.min(history.len()), entry.clone());
                    entry.kind
                }
                Some("listRemove") => {
                    history.retain(|e| e.id != id);
                    match entry.kind {
                        MoveKind::Insert => MoveKind::Delete,
                        MoveKind::Delete => MoveKind::Insert,
                    }
                }
                _ => continue,
            };
            result.extend(movements(sheet, entry.axis, kind, &before, history)?);
        }
    }
    Ok(result)
}

/// When a recipient also has pending structural edits, the editing surface is in
/// its speculative coordinate space. Compare the two displayed sets of line
/// identities around receive. The host still applies the agreed moves to grants.
pub(super) struct DisplayAxes(Vec<(String, Axis, Vec<Change>)>);

impl DisplayAxes {
    pub(super) fn before(kdm_state: &KdmState, incoming: &[u8]) -> KdmResult<Option<Self>> {
        let incoming = live_axis_moves(incoming).map_err(kdm_err)?;
        if incoming.is_empty() {
            return Ok(None);
        }
        let local = live_axis_moves(&kdm_state.export_live()?).map_err(kdm_err)?;
        if !incoming.iter().any(|m| local.iter().any(|l| l.scope == m.scope && l.axis == m.axis)) {
            return Ok(None);
        }
        let mut axes = Vec::new();
        for m in incoming {
            if !axes.iter().any(|(s, a, _)| s == &m.scope && *a == m.axis) {
                let old = kdm_state.get(&ObjectId::from_string(m.scope.as_str()), "axisHistory").unwrap_or(Value::Null);
                axes.push((m.scope, m.axis, history(&old)?));
            }
        }
        Ok(Some(Self(axes)))
    }

    pub(super) fn after(self, kdm_state: &KdmState) -> Vec<AxisMove> {
        let mut output = Vec::new();
        for (scope, axis, old) in self.0 {
            let Ok(new) = kdm_state.get(&ObjectId::from_string(scope.as_str()), "axisHistory").and_then(|v| history(&v)) else { continue };
            for kind in [MoveKind::Delete, MoveKind::Insert] {
                if let Ok(mut moves) = movements(&scope, axis, kind, &old, &new) {
                    output.append(&mut moves);
                }
            }
        }
        output
    }
}
