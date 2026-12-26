//! Draw tab: pen and eraser tools, ink strokes, Ink to Shape.

use kition_office_core::model as dm;
use kition_sheet_model::stored::Rgb;
use kition_sheet_model::*;
use serde_json::{Value as Json, json};

use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(noundo "ink.pen", "Pen", ["Draw", "Tools"], None, "{active?: bool (default true), color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}, width?: 2} (color: a colour object such as {\"rgb\": \"#1F5FC9\"})", has_doc, |s, p| pen(s, p, "pen")),
        cmd!(noundo "ink.pencil", "Pencil", ["Draw", "Tools"], None, "{active?: bool (default true), color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}, width?: 1} (color: a colour object such as {\"rgb\": \"#595959\"})", has_doc, |s, p| pen(s, p, "pencil")),
        cmd!(noundo "ink.highlighter", "Highlighter", ["Draw", "Tools"], None, "{active?: bool (default true), color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}, width?: 12} (color: a colour object such as {\"rgb\": \"#FFFF00\"})", has_doc, |s, p| pen(
            s,
            p,
            "highlighter"
        )),
        cmd!(noundo "ink.eraser", "Eraser", ["Draw", "Tools"], None, "{active?: bool (default true)}", has_doc, eraser),
        cmd!(noundo "ink.select", "Select", ["Draw", "Tools"], None, "{}", has_doc, |s, _| {
            s.draw_tool = String::new();
            s.draw_shape = None;
            Ok(draw_state(s))
        }),
        // Insert › Shapes: the next drag on the sheet draws this shape (a line between two shapes
        // glues to them); `null` puts it down.
        cmd!(noundo "ink.shape", "Draw Shape", [], None, "{preset: DrawingML preset | null}", has_doc, |s, p| {
            s.draw_shape = match p.get("preset").and_then(Json::as_str) {
                Some(name) if kition_office_core::preset::info(name).is_some() || kition_office_core::connect::is_line_preset(name) => {
                    s.draw_tool = String::new();
                    Some(name.to_string())
                }
                Some(name) => return Err(bad("ink.shape", format!("preset `{name}` is not drawn"))),
                None => None,
            };
            Ok(json!({ "shape": s.draw_shape }))
        }),
        // The pen in use, as the shared Draw controls show it (the same in every kit).
        cmd!(query "ink.state", "Draw State", [], None, "{}", has_doc, |s, _| Ok(draw_state(s))),
        cmd!(noundo "ink.lasso", "Lasso Select", ["Draw", "Tools"], None, "{} (selects ink by dragging; same as Select Objects)", has_doc, |s, _| {
            s.draw_tool = String::new();
            ok()
        }),
        cmd!(
            "ink.stroke",
            "Ink Stroke",
            [],
            None,
            "{points: [[x,y],…] in sheet points, sheet?, color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}, width?: 2, tool?: pen|pencil|highlighter}",
            has_doc,
            stroke
        ),
        cmd!(
            "ink.toShape",
            "Ink to Shape",
            ["Draw", "Convert"],
            None,
            "{id?} converts an ink stroke (default: the last) into a rectangle, ellipse, triangle or line",
            has_doc,
            ink_to_shape
        ),
    ]
}

/// A pen's colour and width when picked up without them.
fn pen_defaults(tool: &str) -> (dm::Color, f32) {
    let (rgb, width) = match tool {
        "highlighter" => (Rgb(0xFF, 0xFF, 0x00), 12.0),
        "pencil" => (Rgb(0x59, 0x59, 0x59), 1.0),
        _ => (Rgb(0x1F, 0x5F, 0xC9), 2.0),
    };
    (dm::Color::rgb(rgb), width)
}

/// The colour a pen command or a stroke gives (`command` names the command): a colour object
/// (`{"rgb": "#1F5FC9"}`, `{"theme": "accent1"}`, …), refused with the reason otherwise.
fn pen_colour(command: &str, c: &Json) -> Result<dm::Color> {
    dm::color_param(c).map_err(|e| bad(command, format!("`color`: {e}")))
}

/// Picks up pen `tool` (`active: false` puts it down), with its colour and width.
fn pen(s: &mut Session, p: &Json, tool: &str) -> Result<Json> {
    let on = bool_param(p, "active").unwrap_or(true);
    if !on {
        if s.draw_tool == tool {
            s.draw_tool = String::new();
        }
        return Ok(draw_state(s));
    }
    let color = p.get("color").filter(|c| !c.is_null()).map(|c| pen_colour(&format!("ink.{tool}"), c)).transpose()?;
    // Another pen starts with its own look; the same pen keeps what was set.
    if s.draw_tool != tool {
        let (color, width) = pen_defaults(tool);
        s.draw_color = Some(color);
        s.draw_width = width;
    }
    s.draw_tool = tool.into();
    if let Some(c) = color {
        s.draw_color = Some(c);
    }
    if let Some(w) = f64_param(p, "width") {
        s.draw_width = w.clamp(0.25, 72.0) as f32;
    }
    Ok(draw_state(s))
}

fn eraser(s: &mut Session, p: &Json) -> Result<Json> {
    let on = bool_param(p, "active").unwrap_or(true);
    s.draw_tool = if on {
        "eraser".into()
    } else if s.draw_tool == "eraser" {
        String::new()
    } else {
        s.draw_tool.clone()
    };
    Ok(draw_state(s))
}

/// The pen in use: `{tool, color, width}` (`tool`: select, pen, pencil, highlighter or eraser).
pub fn draw_state(s: &Session) -> Json {
    let tool = if s.draw_tool.is_empty() { "select" } else { s.draw_tool.as_str() };
    let (color, width) = pen_defaults(tool);
    let color = s.draw_color.clone().unwrap_or(color);
    let width = if s.draw_width > 0.0 { s.draw_width } else { width };
    json!({ "tool": tool, "color": color, "width": width })
}

fn stroke(s: &mut Session, p: &Json) -> Result<Json> {
    // Each point with the pen's pressure there, 0 to 1 (0.5 where it is not given).
    let pts: Vec<[f64; 3]> = p
        .get("points")
        .and_then(Json::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|q| Some([q.get(0)?.as_f64()?, q.get(1)?.as_f64()?, q.get(2).and_then(Json::as_f64).unwrap_or(0.5).clamp(0.0, 1.0)]))
                .filter(|q| q[0].is_finite() && q[1].is_finite())
                .take(super::ink::MAX_SAMPLES)
                .collect()
        })
        .unwrap_or_default();
    if pts.len() < 2 {
        return Err(bad("ink.stroke", "a stroke needs at least two points"));
    }
    let minx = pts.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min).max(0.0);
    let miny = pts.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min).max(0.0);
    let maxx = pts.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max);
    let maxy = pts.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max);
    // The pen's colour: given as a colour object, else the pen in hand's.
    let color = match p.get("color").filter(|c| !c.is_null()) {
        Some(c) => pen_colour("ink.stroke", c)?,
        None => s.draw_color.clone().unwrap_or_else(|| pen_defaults("pen").0),
    };
    let width = f64_param(p, "width").unwrap_or(if s.draw_width <= 0.0 { 2.0 } else { f64::from(s.draw_width) }).clamp(0.25, 72.0);
    // A pencil's and a highlighter's ink is translucent (the tool's opacity).
    let tool = str_param(p, "tool").unwrap_or(if s.draw_tool.is_empty() || s.draw_tool == "eraser" { "pen" } else { s.draw_tool.as_str() });
    let tool = InkTool::parse(tool).ok_or_else(|| bad("ink.stroke", format!("unknown tool `{tool}`: `tool` is pen, pencil or highlighter")))?;
    let si = if p.get("sheet").is_some() { target_sheet(s, p)? } else { s.doc()?.wb.active_sheet };
    let d = s.doc()?;
    let sh = d.wb.sheet(si).ok_or(EngineError::NoDocument)?;
    if sh.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let (cell, dx, dy) = lengths::corner(sh, minx, miny);
    // Its points in points from the shape's corner.
    let points = pts.iter().map(|q| [lengths::to_pt(q[0] - minx), lengths::to_pt(q[1] - miny), q[2]]).collect();
    let id = next_object_id(&d.wb)?;
    let shape = Shape {
        id,
        kind: ShapeKind::Ink,
        anchor: Anchor {
            cell,
            dx,
            dy,
            width: (maxx - minx).max(1.0) as f32,
            height: (maxy - miny).max(1.0) as f32,
            // Ink is a freehand mark: pinned where it was drawn, it does not follow cells.
            mode: kition_sheet_model::AnchorMode::Absolute,
            one_cell: false,
        },
        ink: vec![InkStroke { tool, color: Some(color), width, points }],
        ..Default::default()
    };
    edit(s, |cx| {
        cx.sheet_mut(si)?.shapes.push(shape);
        Ok(json!({"id": id}))
    })
}

/// An ink stroke's width, points.
pub fn ink_width(sh: &Shape) -> f32 {
    sh.ink.first().map_or(2.0, |st| st.width as f32)
}

/// The pen that drew an ink stroke.
pub fn ink_tool(sh: &Shape) -> &'static str {
    match sh.ink.first().map(|st| st.tool) {
        Some(InkTool::Highlighter) => "highlighter",
        Some(InkTool::Pencil) => "pencil",
        _ => "pen",
    }
}

fn ink_to_shape(s: &mut Session, p: &Json) -> Result<Json> {
    let si = s.doc()?.wb.active_sheet;
    // The id as drawing.ink answers it (a string) or as a number.
    let id =
        match p.get("id") {
            None | Some(Json::Null) => None,
            Some(v) => Some(v.as_u64().or_else(|| v.as_str().and_then(|t| t.parse().ok())).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| {
                bad("ink.toShape", format!("`id` is an ink stroke's id as drawing.ink or ink.stroke answers it, such as 3, got {v}"))
            })?),
        };
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        if sh.is_protected() {
            return Err(EngineError::Other(PROTECTED.into()));
        }
        let idx = match id {
            Some(id) => sh.shapes.iter().position(|x| x.id == id && x.kind == ShapeKind::Ink),
            None => sh.shapes.iter().rposition(|x| x.kind == ShapeKind::Ink),
        }
        .ok_or_else(|| bad("ink.toShape", "no ink stroke to convert"))?;
        let ink = sh.shapes.get_mut(idx).ok_or_else(|| bad("ink.toShape", "gone"))?;
        let stroke = ink.ink.first().cloned().unwrap_or_default();
        // Its points in the shape's box (pixels).
        let pts: Vec<[f32; 2]> = stroke.points.iter().map(|q| [lengths::to_px(q[0]) as f32, lengths::to_px(q[1]) as f32]).collect();
        let (w, h) = (ink.anchor.width.max(1.0), ink.anchor.height.max(1.0));
        let closed = match (pts.first(), pts.last()) {
            (Some(a), Some(b)) => ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() < 0.25 * w.max(h),
            _ => false,
        };
        let preset = if !closed {
            "line"
        } else {
            // Corners hugging the bounding box mean a rectangle; one apex at the top a triangle.
            let near = |cx: f32, cy: f32| pts.iter().any(|q| ((q[0] - cx).powi(2) + (q[1] - cy).powi(2)).sqrt() < 0.15 * w.min(h).max(8.0));
            let corners = [near(0.0, 0.0), near(w, 0.0), near(0.0, h), near(w, h)].iter().filter(|b| **b).count();
            let apex = near(w / 2.0, 0.0);
            if corners >= 3 {
                "rect"
            } else if apex && near(0.0, h) && near(w, h) {
                "triangle"
            } else {
                "ellipse"
            }
        };
        // Drawn with the stroke's pen: its colour, its own opacity on top of its tool's, its width, round ends.
        let pen = stroke.color.as_ref().and_then(|c| stored::stored_colour(c).ok()).map(|c| {
            let opacity = c.opacity() * stroke.tool.alpha();
            c.with_alpha(opacity)
        });
        ink.kind = ShapeKind::Shape;
        ink.geometry = stored::Geom::preset(preset);
        ink.fill = stored::Fill::None;
        ink.stroke = stored::Line {
            fill: pen.map(stored::Fill::Solid),
            width: Some(stored::quant::extent(stroke.width)),
            cap: Some(stored::LineCap::Round),
            ..Default::default()
        };
        ink.ink.clear();
        Ok(json!({"id": ink.id, "kind": "shape", "preset": preset}))
    })
}
