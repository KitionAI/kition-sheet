//! Form controls (check boxes, buttons, list boxes… drawn by the legacy VML drawing, described by
//! the `controls` element and its `ctrlProp` parts): kept verbatim so a saved file gives them
//! back, with what drawing them needs (kind, place, checked, caption).
//!
//! VML is not well-formed XML (files hold `<br>` without an end), so it is handled as text:
//! each `<v:shape>…</v:shape>` and `<v:shapetype>…</v:shapetype>` block is found and kept as
//! written, but for the cells it names: a control goes with those under it ([`place_control`]) and its
//! formulas follow the ones they read ([`map_control_formulas`]).

use kition_sheet_core::CellRef;
use kition_sheet_model::{AnchorMode, FormControl, NoteShape};

use crate::tables::EMU_PER_PX;
use crate::xml::{esc, esc_attr};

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

/// `xml` with `to` for the text of its first element `name`.
fn with_text(xml: &str, name: &str, to: &str) -> Option<String> {
    let one = raw_elements(xml, name).into_iter().next()?;
    let (from, end) = (one.find('>')? + 1, one.rfind("</")?);
    Some(xml.replacen(&one, &[one.get(..from)?, &esc(to), one.get(end..)?].concat(), 1))
}

/// How a form control goes with the cells under it, as its file says: its newer description says what
/// it does with them, its drawing what it does not.
pub fn control_mode(control: &FormControl) -> AnchorMode {
    let newer = control.control.as_deref().and_then(|element| raw_elements(element, "anchor").into_iter().next());
    let (moves, sizes) = match newer {
        Some(anchor) => {
            let does = |name: &str| attr(&anchor, name).is_some_and(|value| matches!(value.trim(), "1" | "true"));
            (does("moveWithCells"), does("sizeWithCells"))
        }
        None => {
            let no = |flag: &str, name: &str| {
                inner_text(flag, name).is_some_and(|said| matches!(said.to_ascii_lowercase().as_str(), "false" | "f" | "0"))
            };
            let does = |name: &str| raw_elements(&control.vml, name).first().is_none_or(|flag| no(flag, name));
            (does("MoveWithCells"), does("SizeWithCells"))
        }
    };
    match (moves, sizes) {
        (false, _) => AnchorMode::Absolute,
        (true, false) => AnchorMode::MoveOnly,
        (true, true) => AnchorMode::MoveAndSize,
    }
}

/// A corner of a form control: the cell it is in, and how far into it (px).
type Corner = (CellRef, f32, f32);

/// What changes of a corner: its column, the offset in it, its row and the offset in that, each as it
/// was and as it is.
type Moved = [(f64, f64); 4];

fn moved((cell, dx, dy): Corner, (now, x, y): Corner) -> Moved {
    let pair = |was: u32, is: u32| (f64::from(was), f64::from(is));
    let offset = |was: f32, is: f32| (f64::from(was), f64::from(is));
    [pair(cell.col, now.col), offset(dx, x), pair(cell.row, now.row), offset(dy, y)]
}

/// Puts a form control with its corners at `from` and `to`, also in what its file says of it.
pub fn place_control(control: &mut FormControl, from: (CellRef, f32, f32), to: (CellRef, f32, f32)) {
    let corners = [moved(control.from, from), moved(control.to, to)];
    (control.from, control.to) = (from, to);
    let anchor = inner_text(&control.vml, "Anchor").unwrap_or_default();
    let places = anchor.split(',').zip(corners.iter().flatten());
    let places = places.map(|(said, (was, is))| if was == is { said.trim().to_owned() } else { is.round().to_string() });
    if let Some(vml) = with_text(&control.vml, "Anchor", &places.collect::<Vec<_>>().join(", ")) {
        control.vml = vml;
    }
    if let Some(element) = &mut control.control {
        *element = at_corners(element, &corners);
    }
}

/// A description of an object with its corners in elements `from` and `to`, where they are now.
fn at_corners(object: &str, corners: &[Moved; 2]) -> String {
    let mut object = object.to_owned();
    for (corner, numbers) in ["from", "to"].into_iter().zip(corners) {
        let Some(was) = raw_elements(&object, corner).into_iter().next() else { continue };
        let mut is = was.clone();
        for ((name, unit), (was, now)) in [("col", 1.0), ("colOff", EMU_PER_PX), ("row", 1.0), ("rowOff", EMU_PER_PX)].into_iter().zip(numbers) {
            if was != now {
                is = with_text(&is, name, &(now * unit).round().to_string()).unwrap_or(is);
            }
        }
        object = object.replacen(&was, &is, 1);
    }
    object
}

/// The sheet's drawing `xml` with the controls that went from their places in `was` to those in `is`: it
/// may describe them a third time, as shapes called after those of the legacy drawing. `None` where it
/// has none of them.
pub(crate) fn placed_in_drawing(xml: &str, was: &[FormControl], is: &[FormControl]) -> Option<String> {
    let before = |control: &FormControl| was.iter().find(|one| one.shape_id == control.shape_id).map(|one| (one.from, one.to));
    let gone: Vec<(String, [Moved; 2])> = is
        .iter()
        .filter_map(|control| Some((control, before(control)?)))
        .filter(|(control, (from, to))| (control.from, control.to) != (*from, *to))
        .map(|(control, (from, to))| (format!("_x0000_s{}", control.shape_id), [moved(from, control.from), moved(to, control.to)]))
        .collect();
    if gone.is_empty() || !xml.contains("spid=") {
        return None;
    }
    let mut out = xml.to_owned();
    for anchor in raw_elements(xml, "twoCellAnchor") {
        let named = raw_elements(&anchor, "compatExt").first().and_then(|shape| attr(shape, "spid"));
        if let Some((_, corners)) = gone.iter().find(|(id, _)| Some(id) == named.as_ref()) {
            out = out.replacen(&anchor, &at_corners(&anchor, corners), 1);
        }
    }
    (out != xml).then_some(out)
}

/// The attributes with a control's formulas, in its properties part and in its element.
const IN_PROPERTIES: &[&str] = &["fmlaLink", "fmlaRange", "fmlaGroup", "fmlaTxbx"];
const IN_ELEMENT: &[&str] = &["linkedCell", "listFillRange"];

/// Gives `to` every formula of a form control: the cell it is linked to, the cells of its list, the
/// ones its caption or its picture shows. Each of its descriptions says them.
pub fn map_control_formulas(control: &mut FormControl, to: &mut dyn FnMut(&mut String)) {
    let mut mapped = |text: String| {
        let mut now = text.clone();
        to(&mut now);
        (now != text).then_some(now)
    };
    for name in ["FmlaLink", "FmlaRange", "FmlaGroup", "FmlaTxbx", "FmlaPict"] {
        if let Some(now) = inner_text(&control.vml, name).and_then(&mut mapped)
            && let Some(vml) = with_text(&control.vml, name, &now)
        {
            control.vml = vml;
        }
    }
    for (xml, holder, names) in [(&mut control.props, "formControlPr", IN_PROPERTIES), (&mut control.control, "controlPr", IN_ELEMENT)] {
        let Some(xml) = xml else { continue };
        let Some(was) = raw_elements(xml, holder).into_iter().next() else { continue };
        let mut is = was.clone();
        for name in names {
            if let Some(now) = attr(&is, name).and_then(&mut mapped) {
                is = with_attr(&is, name, &now).unwrap_or(is);
            }
        }
        if is != was {
            *xml = xml.replacen(&was, &is, 1);
        }
    }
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
