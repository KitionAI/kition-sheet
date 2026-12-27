//! Form controls (check boxes, buttons, list boxes… drawn by the legacy VML drawing, described by
//! the `controls` element and its `ctrlProp` parts): kept verbatim so a saved file gives them
//! back, with what drawing them needs (kind, place, checked, caption).
//!
//! VML is not well-formed XML (files hold `<br>` without an end), so it is handled as text:
//! each `<v:shape>…</v:shape>` and `<v:shapetype>…</v:shapetype>` block is found and kept as
//! written.

use kition_sheet_core::CellRef;
use kition_sheet_model::{FormControl, NoteShape};

use crate::xml::esc_attr;

/// Most controls read from one sheet.
const MAX_CONTROLS: usize = 2000;

/// Every element named `name` (any prefix) in `xml`, as written: from its start tag to its end
/// (or the start tag itself when it is empty).
pub(crate) fn raw_elements(xml: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while out.len() < MAX_CONTROLS {
        let Some(found) = xml.get(at..).and_then(|rest| rest.find('<')).map(|i| at + i) else { break };
        at = found + 1;
        let tag_end = xml.get(found + 1..).and_then(|rest| rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/')).map(|i| found + 1 + i);
        let Some(tag_end) = tag_end else { break };
        let tag = xml.get(found + 1..tag_end).unwrap_or("");
        if tag.rsplit(':').next() != Some(name) {
            continue;
        }
        let Some(close) = xml.get(found..).and_then(|rest| rest.find('>')).map(|i| found + i) else { break };
        if xml.get(close - 1..close) == Some("/") {
            out.push(xml.get(found..=close).unwrap_or("").to_owned());
            at = close + 1;
            continue;
        }
        let end_tag = format!("</{tag}>");
        let Some(end) = xml.get(close..).and_then(|rest| rest.find(&end_tag)).map(|i| close + i + end_tag.len()) else { break };
        out.push(xml.get(found..end).unwrap_or("").to_owned());
        at = end;
    }
    out
}

/// The value of the attribute `name` (any prefix) of a start tag, as it is written.
fn raw_attr<'a>(element: &'a str, name: &str) -> Option<&'a str> {
    crate::xml::attributes(element).into_iter().find(|(own, _)| own.rsplit(':').next() == Some(name)).map(|(_, value)| value)
}

/// An attribute's value in a start tag (`name="…"` or `name='…'`, any prefix on the name).
pub(crate) fn attr(element: &str, name: &str) -> Option<String> {
    raw_attr(element, name).map(crate::xml::unescape)
}

/// `element` with `to` for the value of the attribute `name` (any prefix) of its start tag, in the
/// quotes it stands in. `None` where it has no such attribute.
pub(crate) fn with_attr(element: &str, name: &str, to: &str) -> Option<String> {
    let value = raw_attr(element, name)?;
    let at = value.as_ptr() as usize - element.as_ptr() as usize;
    let to = esc_attr(to);
    let single = at.checked_sub(1).and_then(|quote| element.as_bytes().get(quote)) == Some(&b'\'');
    let mut out = element.to_owned();
    out.replace_range(at..at + value.len(), &if single { to.replace('\'', "&apos;") } else { to });
    Some(out)
}

/// The text inside an element (`<x:Checked>1</x:Checked>` → `1`), tags stripped.
fn inner_text(element: &str, name: &str) -> Option<String> {
    let block = raw_elements(element, name).into_iter().next()?;
    let start = block.find('>')? + 1;
    let end = block.rfind("</")?;
    let inner = block.get(start..end)?;
    let mut text = String::new();
    let mut in_tag = false;
    for c in inner.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    Some(crate::xml::unescape(text.trim()))
}

/// The form controls of a sheet's legacy drawing, matched with the sheet's `control` elements
/// (shape id → element) and their properties parts (relationship id → part).
/// The notes' boxes of the legacy drawing, by cell: whether the note is shown on the sheet
/// (`x:Visible`) and its box (`None`: the default box beside the cell).
pub(crate) fn note_shapes(vml: &str) -> Vec<(CellRef, bool, Option<NoteShape>)> {
    let mut out = Vec::new();
    for shape in raw_elements(vml, "shape") {
        let Some(data) = raw_elements(&shape, "ClientData").into_iter().next() else { continue };
        if attr(&data, "ObjectType").as_deref() != Some("Note") {
            continue;
        }
        let number = |name: &str| inner_text(&data, name).and_then(|n| n.trim().parse::<u32>().ok());
        let (Some(row), Some(col)) = (number("Row"), number("Column")) else { continue };
        let anchor: Vec<i64> =
            inner_text(&data, "Anchor").map(|a| a.split(',').filter_map(|n| n.trim().parse::<i64>().ok()).collect()).unwrap_or_default();
        let box_ = <[i64; 8]>::try_from(anchor).ok().map(|mut anchor| {
            // Columns and rows from the cell's, so the box moves with it.
            for k in [0, 4] {
                anchor[k] -= i64::from(col);
            }
            for k in [2, 6] {
                anchor[k] -= i64::from(row);
            }
            // Its place and size; the stacking order and visibility come from the note.
            let style = attr(&shape, "style")
                .unwrap_or_default()
                .split(';')
                .map(str::trim)
                .filter(|p| !p.is_empty() && !p.starts_with("z-index") && !p.starts_with("visibility"))
                .collect::<Vec<_>>()
                .join(";");
            NoteShape {
                anchor,
                style,
                fill: attr(&shape, "fillcolor").unwrap_or_else(|| NoteShape::FILL.to_owned()),
                stroke: attr(&shape, "strokecolor").unwrap_or_default(),
            }
        });
        out.push((CellRef::new(row, col), !raw_elements(&data, "Visible").is_empty(), box_.filter(|b| !b.is_default())));
    }
    out
}

pub(crate) fn read(vml: &str, controls: &[String], props: &dyn Fn(&str) -> Option<String>) -> Vec<FormControl> {
    let types = raw_elements(vml, "shapetype");
    let mut out = Vec::new();
    for shape in raw_elements(vml, "shape") {
        let Some(kind) = raw_elements(&shape, "ClientData").first().and_then(|d| attr(d, "ObjectType")) else { continue };
        if kind == "Note" {
            continue;
        }
        let shape_id = attr(&shape, "id").and_then(|id| id.trim_start_matches("_x0000_s").parse::<u32>().ok()).unwrap_or(0);
        let shape_type = attr(&shape, "type")
            .map(|t| t.trim_start_matches('#').to_owned())
            .and_then(|t| types.iter().find(|st| attr(st, "id").as_deref() == Some(t.as_str())).cloned())
            .unwrap_or_default();
        let anchor: Vec<f32> =
            inner_text(&shape, "Anchor").map(|a| a.split(',').filter_map(|n| n.trim().parse::<f32>().ok()).collect()).unwrap_or_default();
        let cell = |c: usize, r: usize| {
            CellRef::new(anchor.get(r).copied().unwrap_or(0.0).max(0.0) as u32, anchor.get(c).copied().unwrap_or(0.0).max(0.0) as u32)
        };
        let offset = |i: usize| anchor.get(i).copied().unwrap_or(0.0).clamp(0.0, 10_000.0);
        let control = controls.iter().find(|c| attr(c, "shapeId").and_then(|id| id.parse::<u32>().ok()) == Some(shape_id)).cloned();
        let props = control.as_deref().and_then(|c| attr(c, "id")).and_then(|rid| props(&rid));
        let checked = inner_text(&shape, "Checked").is_some_and(|v| v.trim() == "1")
            || props
                .as_deref()
                .and_then(|p| attr(raw_elements(p, "formControlPr").first()?, "checked"))
                .is_some_and(|v| v.eq_ignore_ascii_case("checked"));
        let text = raw_elements(&shape, "textbox").first().and_then(|t| inner_text(t, "textbox")).unwrap_or_default();
        out.push(FormControl {
            vml: shape,
            shape_type,
            control,
            props,
            shape_id,
            kind,
            from: (cell(0, 2), offset(1), offset(3)),
            to: (cell(4, 6), offset(5), offset(7)),
            checked,
            text,
        });
        if out.len() >= MAX_CONTROLS {
            break;
        }
    }
    out
}

/// The VML shape blocks of the controls, the shape types they use (once each), and the shape id
/// blocks (1024 ids each) they take.
pub(crate) fn vml_parts(controls: &[FormControl]) -> (String, String, Vec<u32>) {
    let mut shapes = String::new();
    let mut types: Vec<&str> = Vec::new();
    let mut blocks = Vec::new();
    for c in controls {
        shapes.push_str(&c.vml);
        if !c.shape_type.is_empty() && !types.contains(&c.shape_type.as_str()) {
            types.push(&c.shape_type);
        }
        let block = c.shape_id / 1024;
        if !blocks.contains(&block) {
            blocks.push(block);
        }
    }
    (types.concat(), shapes, blocks)
}
