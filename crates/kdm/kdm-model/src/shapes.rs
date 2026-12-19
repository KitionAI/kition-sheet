//! Drawing shapes as `Shape` objects: each shape's frame, text and other properties are fields of
//! their own, so two people's concurrent edits to different shapes, or to one shape's text and its
//! fill, all survive a merge (`KitDrawing 1.0` DR14).
//!
//! A shape names its sheet (`sheet`); readers order those references by `z` (ties by object
//! id). The sheet also maintains a `shapes` ownership map for SDK traversal and receipts.
//!
//! - `frame`: where it sits (`from`, its cell as position tokens and offset; `width`, `height` in points; `mode`), rotation
//!   (degrees, clockwise) and mirroring;
//! - `text`: the characters of the shape's text (`kition_office_core::stored::TextBody`), its
//!   paragraphs separated by `\n` and a line break `U+000B`, merged character by character. Each
//!   run property is a mark of the field under its shared name and value
//!   (`RunProps::to_marks`, `RunProps::from_marks`; schema marks from `RunMark::complete_definition`);
//!   a field run (`a:fld`) also has the kit's `field` mark, its type, and a date field with a
//!   pattern its `format` mark (a Unicode date pattern);
//! - every other member is a field of its own ([`MEMBERS`]), so two people changing two different
//!   ones of the same shape at once both keep theirs: its `kind`, the shared drawing object's
//!   `geometry`, `fill`, `stroke` and `effects` (`kition_office_core::stored`), an ink shape's
//!   `ink` strokes, its `groups`, a connector's `connection`, `styleRefs` and the kit's own
//!   `…Kept` members (`textKept` among them); and of the text, `textFrame` (`TextBody::frame`:
//!   insets, vertical alignment, wrap, autofit, warp, list style…, left out when none is set) and
//!   `paragraphs` (each paragraph's properties, `Paragraph::without_runs`, in order; left out when
//!   every paragraph has none and the text is not one empty paragraph). The paragraphs' properties
//!   are one field: two people changing paragraph properties of one shape at once keep one
//!   person's list, and a paragraph typed concurrently by another person has none;
//! - `z`: its place in the sheet's stacking order.

use std::collections::BTreeMap;

use kition_kit::kdm::{KdmState, ObjectId, Tx};
use kition_kit::session::{TextRun, write_rich_text};
use kition_sheet_model::Shape;
use kition_sheet_model::stored::{Paragraph, Run, RunKind, RunProps, TextBody};
use serde_json::{Map, Value as Json, json};

use crate::KdmResult;
use crate::codec::{Decode, Encode};
use crate::features::{anchor_value, from_json, read_anchor, to_json};

/// The object type.
pub(crate) const SHAPE: &str = "Shape";

/// The members of a serialized [`Shape`] that the `frame` and `text` fields hold.
const OWN: [&str; 5] = ["anchor", "rotation", "flipH", "flipV", "text"];

/// The fields that hold the shape's other members, one field each, under the member's name.
pub(crate) const MEMBERS: [&str; 16] = [
    "id",
    "kind",
    "geometry",
    "fill",
    "stroke",
    "effects",
    "ink",
    "groups",
    "connection",
    "textKept",
    "styleRefs",
    "adjustKept",
    "gradientKept",
    "strokeGradientKept",
    TEXT_FRAME,
    PARAGRAPHS,
];

/// The fields of the text's frame and of its paragraphs' properties.
pub(crate) const TEXT_FRAME: &str = "textFrame";
pub(crate) const PARAGRAPHS: &str = "paragraphs";

/// The kit's own mark of a field run: the field's type (`dateTime`, `slideNumber`…).
pub(crate) const FIELD: &str = "field";
/// The kit's own mark of a date field's pattern (`office.Paragraph.Run` `format`).
pub(crate) const FORMAT: &str = "format";

pub(crate) fn frame<E: Encode + ?Sized>(e: &mut E, s: usize, sh: &Shape) -> KdmResult<Json> {
    let mut frame = json!({ "rotation": sh.rotation, "flipH": sh.flip_h, "flipV": sh.flip_v });
    crate::features::put_anchor(&mut frame, anchor_value(e, s, &sh.anchor)?);
    Ok(frame)
}

pub(crate) fn props(sh: &Shape) -> KdmResult<Json> {
    let mut v = to_json(sh)?;
    if let Some(map) = v.as_object_mut() {
        for key in OWN {
            map.remove(key);
        }
        let frame = sh.text.frame();
        if frame != TextBody::default()
            && let Json::Object(mut f) = to_json(&frame)?
        {
            f.remove("paragraphs");
            map.insert(TEXT_FRAME.into(), Json::Object(f));
        }
        let listed = sh.text.paragraphs.iter().any(|p| p.without_runs() != Paragraph::default())
            || (sh.text.paragraphs.len() == 1 && sh.text.text().is_empty());
        if listed {
            let mut paragraphs = Vec::with_capacity(sh.text.paragraphs.len());
            for p in &sh.text.paragraphs {
                let mut v = to_json(&p.without_runs())?;
                if let Some(o) = v.as_object_mut() {
                    o.remove("runs");
                }
                paragraphs.push(v);
            }
            map.insert(PARAGRAPHS.into(), Json::Array(paragraphs));
        }
    }
    Ok(v)
}

/// A shape's text as the runs of its `text` field: each run's characters with its properties as
/// marks (a line break `U+000B`, a field with its `field` mark), paragraphs separated by an
/// unmarked `\n`.
pub(crate) fn text_runs(text: &TextBody) -> Vec<TextRun> {
    let mut out: Vec<TextRun> = Vec::new();
    for (i, p) in text.paragraphs.iter().enumerate() {
        if i > 0 {
            out.push(TextRun::new("\n"));
        }
        for r in &p.runs {
            let mut attributes = r.props.to_marks();
            if let RunKind::Field { field, format } = &r.kind {
                attributes.insert(FIELD.into(), Json::String(field.clone()));
                if let Some(format) = format {
                    attributes.insert(FORMAT.into(), Json::String(format.clone()));
                }
            }
            out.push(TextRun { insert: r.content().to_string(), attributes });
        }
    }
    // Adjacent runs with the same marks are one, as the field gives them back.
    let mut merged: Vec<TextRun> = Vec::with_capacity(out.len());
    for run in out.into_iter().filter(|r| !r.insert.is_empty()) {
        match merged.last_mut() {
            Some(last) if last.attributes == run.attributes => last.insert.push_str(&run.insert),
            _ => merged.push(run),
        }
    }
    merged
}

/// A shape's text from its `text` field's runs and its member fields ([`TEXT_FRAME`],
/// [`PARAGRAPHS`]). A paragraph beyond the listed ones has no properties.
pub(crate) fn text_of(runs: &[TextRun], members: &Map<String, Json>) -> TextBody {
    let mut body: TextBody = members.get(TEXT_FRAME).and_then(|f| serde_json::from_value(f.clone()).ok()).unwrap_or_default();
    let listed: Option<Vec<Paragraph>> = members.get(PARAGRAPHS).and_then(|p| serde_json::from_value(p.clone()).ok());
    let empty = runs.iter().all(|r| r.insert.is_empty());
    let count = if empty && listed.is_none() { 0 } else { runs.iter().map(|r| r.insert.matches('\n').count()).sum::<usize>() + 1 };
    let listed = listed.unwrap_or_default();
    body.paragraphs = (0..count).map(|i| listed.get(i).map(Paragraph::without_runs).unwrap_or_default()).collect();
    let mut at = 0;
    for run in runs {
        let marks: BTreeMap<&str, &Json> = run.attributes.iter().map(|(k, v)| (k.as_str(), v)).collect();
        let props = RunProps::from_marks(marks.iter().map(|(k, v)| (*k, *v))).unwrap_or_default();
        let field = marks.get(FIELD).and_then(|f| f.as_str());
        let format = marks.get(FORMAT).and_then(|f| f.as_str()).map(str::to_string);
        for (j, piece) in run.insert.split('\n').enumerate() {
            if j > 0 {
                at += 1;
            }
            let Some(p) = body.paragraphs.get_mut(at) else { break };
            if let Some(field) = field {
                p.runs.push(Run {
                    text: piece.to_string(),
                    kind: RunKind::Field { field: field.to_string(), format: format.clone() },
                    props: props.clone(),
                });
                continue;
            }
            for (k, part) in piece.split('\u{b}').enumerate() {
                if k > 0 {
                    p.runs.push(Run { kind: RunKind::Break, props: props.clone(), ..Run::default() });
                }
                p.runs.push(Run::with(part, props.clone()));
            }
        }
    }
    kition_sheet_model::shape_text::normalize(&mut body);
    body
}

/// Writes a shape's other members into their fields ([`MEMBERS`]): those that changed since
/// `before` (all of them for a new shape); a member left out clears its field. `true` when it
/// wrote.
pub(crate) fn write_members(tx: &mut Tx, object: &ObjectId, before: Option<&Json>, after: &Json) -> KdmResult<bool> {
    let mut wrote = false;
    for name in MEMBERS {
        let was = before.and_then(|b| b.get(name));
        let now = after.get(name);
        if was != now {
            tx.set(object, name, now.cloned().unwrap_or(Json::Null))?;
            wrote = true;
        }
    }
    Ok(wrote)
}

/// A shape's other members: its member fields that are set, by `get` (a KDM state's or a
/// transaction's read of one field).
pub(crate) fn members_of(get: impl Fn(&str) -> KdmResult<Json>) -> KdmResult<Json> {
    let mut members = Map::new();
    for name in MEMBERS {
        let value = get(name)?;
        if !value.is_null() {
            members.insert(name.to_string(), value);
        }
    }
    Ok(Json::Object(members))
}

/// A shape from its object's fields (its text from the `text` field's runs); `None` when its
/// properties do not read.
pub(crate) fn read<D: Decode + ?Sized>(d: &D, s: usize, frame: &Json, props: &Json, text: &[TextRun]) -> Option<Shape> {
    let mut v: Map<String, Json> = props.as_object().cloned().unwrap_or_default();
    let body = text_of(text, &v);
    v.remove(TEXT_FRAME);
    v.remove(PARAGRAPHS);
    let anchor = read_anchor(d, s, frame).unwrap_or_default();
    v.insert("anchor".into(), to_json(&anchor).ok()?);
    v.insert("rotation".into(), frame.get("rotation").cloned().unwrap_or(json!(0)));
    v.insert("flipH".into(), frame.get("flipH").cloned().unwrap_or(json!(false)));
    v.insert("flipV".into(), frame.get("flipV").cloned().unwrap_or(json!(false)));
    let mut shape: Shape = from_json(Json::Object(v))?;
    shape.text = body;
    Some(shape)
}

/// The live `Shape` objects of sheet `sheet`, bottom to top.
pub(crate) fn of_sheet(kdm_state: &KdmState, sheet: &ObjectId) -> Vec<ObjectId> {
    let mut found: Vec<(f64, ObjectId)> = kdm_state
        .objects_of_type(SHAPE)
        .into_iter()
        .filter(|id| kdm_state.get(id, "sheet").ok().as_ref().and_then(Json::as_str) == Some(sheet.as_str()))
        .map(|id| (kdm_state.get(&id, "z").ok().and_then(|z| z.as_f64()).filter(|z| z.is_finite()).unwrap_or(0.0), id))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.as_str().cmp(b.1.as_str())));
    found.into_iter().map(|(_, id)| id).collect()
}

/// Makes the text field of `object` hold `now`'s runs, given that it holds `was`'s: only the
/// changed characters are deleted and inserted, and only the changed marks set, so concurrent
/// typing elsewhere in the text stays. `true` when it wrote.
pub(crate) fn write_text(tx: &mut Tx<'_>, object: &ObjectId, was: &TextBody, now: &TextBody) -> KdmResult<bool> {
    let (old, new) = (text_runs(was), text_runs(now));
    if old == new {
        return Ok(false);
    }
    write_rich_text(tx, object, "text", &old, &new).map_err(crate::kdm_err)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_sheet_model::stored::{Color, Fill, RUN_MARKS, Rgb};

    #[test]
    fn the_shape_text_declares_every_shared_run_mark_and_the_field_mark() {
        let schema: Json = serde_json::from_str(crate::SCHEMA).unwrap_or_default();
        let marks = &schema["types"]["Shape"]["fields"]["text"]["marks"];
        // Every mark says what its value is (KitModel M31): the shared definition with the kind of
        // a boolean or string mark.
        for m in RUN_MARKS {
            assert_eq!(marks[m.name], m.complete_definition(), "mark {}", m.name);
        }
        assert_eq!(marks[FIELD], json!({ "expand": "none", "kind": "string" }));
        assert_eq!(marks[FORMAT], json!({ "expand": "none", "kind": "string" }));
        assert_eq!(marks.as_object().map(Map::len), Some(RUN_MARKS.len() + 2));
    }

    #[test]
    fn text_runs_read_back_as_the_text() {
        let red = RunProps { bold: Some(true), fill: Some(Fill::Solid(Color::rgb(Rgb(0xC0, 0, 0)))), ..RunProps::default() };
        let body = TextBody {
            paragraphs: vec![
                Paragraph {
                    runs: vec![Run::new("a"), Run::with("b", red.clone()), Run { kind: RunKind::Break, props: red.clone(), ..Run::default() }],
                    ..Paragraph::default()
                },
                Paragraph::default(),
                Paragraph {
                    runs: vec![
                        Run { text: "7".into(), kind: RunKind::Field { field: "dateTime".into(), format: None }, props: RunProps::default() },
                        Run {
                            text: "December 8, 2026".into(),
                            kind: RunKind::Field { field: "dateTime".into(), format: Some("MMMM d, yyyy".into()) },
                            props: RunProps::default(),
                        },
                    ],
                    ..Paragraph::default()
                },
            ],
            ..TextBody::default()
        };
        let runs = text_runs(&body);
        assert_eq!(runs.iter().map(|r| r.insert.as_str()).collect::<String>(), "ab\u{b}\n\n7December 8, 2026");
        assert_eq!(text_of(&runs, &Map::new()), body);
        assert_eq!(text_of(&[], &Map::new()), TextBody::default());
    }
}
