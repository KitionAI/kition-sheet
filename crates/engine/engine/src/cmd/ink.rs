//! `drawing.ink` and `drawing.erase`: the Kit Harness Protocol's `KitDrawing 1.2` ink over the
//! active sheet's ink strokes (an `Ink` shape per stroke, `draw.rs`, holding it as the shared
//! `kition_office_core::ink::InkStroke`), through the ink contract Kition's kits share. A command's
//! points are sheet points, and the engine's are pixels (`lengths`); each command is one undo step.

use kition_office_core::ink::{self, InkStroke, InkTool};
use kition_office_core::model as dm;
use kition_office_core::ops::{DrawingError, MAX_LENGTH};
use kition_sheet_model::{Shape, ShapeKind, Sheet};
use serde_json::{Value as Json, json};

use super::*;

/// How far around the eraser's path it takes ink, pixels (3 points).
pub const ERASER_RADIUS: f64 = 4.0;

/// The most points a stroke is given in one step, and the eraser's path: the shared library reads no
/// further.
pub const MAX_SAMPLES: usize = ink::MAX_POINTS * 8;
const MAX_PATH: usize = 100_000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "drawing.ink",
            "Draw Ink Strokes",
            [],
            None,
            "{strokes: [{tool?: pen|pencil|highlighter, color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}, width?, points: [[x, y, pressure?], …]}], sheet?} (sheet points; members left out take the current pen; sheet: the sheet's index or name, default the active one)",
            has_doc,
            add
        ),
        cmd!(
            "drawing.erase",
            "Erase Ink",
            [],
            None,
            "{path: [[x, y], …] | x, y, radius?, sheet?} (deletes the strokes the path touches; sheet: the sheet's index or name, default the active one)",
            has_doc,
            erase
        ),
    ]
}

fn fail(cmd: &str, e: DrawingError) -> EngineError {
    let property = e.property.as_deref().map(|p| format!(" ({p})")).unwrap_or_default();
    bad(cmd, format!("{}{property}: {}", e.code, e.message))
}

/// Refuses `points`, what `name` holds, over `most` or with one that is no place within `limit`. The
/// shared library leaves such points out without a word, and the line would go another way.
fn refuse_unusable(command: &str, name: &str, points: Option<&Json>, most: usize, limit: Option<f64>) -> Result<()> {
    let Some(points) = points.and_then(Json::as_array) else { return Ok(()) };
    if points.len() > most {
        return Err(fail(command, DrawingError::invalid(format!("`{name}` has {} points: at most {most}", points.len()))));
    }
    let usable = |point: &Json| (0..2usize).all(|n| point.get(n).and_then(Json::as_f64).is_some_and(|v| limit.is_none_or(|limit| v.abs() <= limit)));
    let Some(at) = points.iter().position(|point| !usable(point)) else { return Ok(()) };
    let within = limit.map(|limit| format!(", each within ±{limit}")).unwrap_or_default();
    Err(fail(command, DrawingError::invalid(format!("`{name}[{at}]` is no place on a sheet: a point is [x, y] in points{within}"))))
}

fn tool_name(t: InkTool) -> &'static str {
    match t {
        InkTool::Pen => "pen",
        InkTool::Pencil => "pencil",
        InkTool::Highlighter => "highlighter",
    }
}

/// An ink shape's strokes as they are stored, moved into the sheet's coordinates: a stroke's points
/// are kept in points from the shape's corner, its anchor and the sheet are the engine's pixels.
pub fn strokes_of(sheet: &Sheet, sh: &Shape) -> Vec<InkStroke> {
    let (x, y) = (sheet.col_left(sh.anchor.cell.col) + f64::from(sh.anchor.dx), sheet.row_top(sh.anchor.cell.row) + f64::from(sh.anchor.dy));
    sh.ink
        .iter()
        .map(|st| InkStroke { points: st.points.iter().map(|p| [x + lengths::to_px(p[0]), y + lengths::to_px(p[1]), p[2]]).collect(), ..st.clone() })
        .collect()
}

/// An ink stroke shape of `sheet` (one stroke), as a shared stroke in sheet coordinates.
pub fn stroke_of(sheet: &Sheet, sh: &Shape) -> InkStroke {
    strokes_of(sheet, sh).into_iter().next().unwrap_or_default()
}

/// Which of `strokes` the eraser touches, by their place in the list. The eraser's path and radius
/// and a stroke's points are pixels; a stroke's width is points, and reaches as far as it is drawn.
pub fn touched(gesture: &ink::EraserGesture, strokes: &[InkStroke]) -> Vec<usize> {
    let drawn: Vec<InkStroke> = strokes.iter().map(|stroke| InkStroke { width: lengths::to_px(stroke.width), ..stroke.clone() }).collect();
    gesture.hits(&drawn)
}

fn current_pen(s: &Session) -> InkStroke {
    let state = super::draw::draw_state(s);
    let tool = state["tool"].as_str().and_then(InkTool::parse).unwrap_or_default();
    let color = dm::color_param(&state["color"]).ok();
    InkStroke { tool, color, width: state["width"].as_f64().unwrap_or(2.0), points: Vec::new() }
}

fn ink_ids(s: &Session, si: usize) -> Vec<u32> {
    s.doc()
        .ok()
        .and_then(|d| d.wb.sheet(si).map(|sh| sh.shapes.iter().filter(|x| x.kind == ShapeKind::Ink).map(|x| x.id).collect()))
        .unwrap_or_default()
}

fn add(s: &mut Session, p: &Json) -> Result<Json> {
    match p.get("strokes").and_then(Json::as_array) {
        Some(strokes) => {
            for (n, stroke) in strokes.iter().enumerate() {
                refuse_unusable("drawing.ink", &format!("strokes[{n}].points"), stroke.get("points"), MAX_SAMPLES, Some(MAX_LENGTH))?;
            }
        }
        None => refuse_unusable("drawing.ink", "points", p.get("points"), MAX_SAMPLES, Some(MAX_LENGTH))?,
    }
    let strokes = ink::parse_strokes(p, &current_pen(s)).map_err(|e| fail("drawing.ink", e))?;
    let si = target_sheet(s, p)?;
    let mut calls = Vec::with_capacity(strokes.len());
    for st in &strokes {
        // Any colour: the stroke keeps the shared colour as it was given.
        let color = match &st.color {
            Some(c) => json!(c),
            None => super::draw::draw_state(s)["color"].clone(),
        };
        // A dot is a stroke too: two points at one place.
        let mut points: Vec<Json> = st.points.iter().map(|q| json!(q)).collect();
        if points.len() == 1 {
            points.push(points[0].clone());
        }
        calls.push(json!({ "points": points, "color": color, "width": st.width, "tool": tool_name(st.tool), "sheet": si }));
    }
    let before = ink_ids(s, si);
    for call in calls {
        s.execute("ink.stroke", call)?;
    }
    let ids: Vec<String> = ink_ids(s, si).into_iter().filter(|id| !before.contains(id)).map(|id| id.to_string()).collect();
    Ok(json!({ "ids": ids }))
}

fn erase(s: &mut Session, p: &Json) -> Result<Json> {
    refuse_unusable("drawing.erase", "path", p.get("path"), MAX_PATH, None)?;
    let gesture = ink::parse_eraser(p, ERASER_RADIUS).map_err(|e| fail("drawing.erase", e))?;
    let si = target_sheet(s, p)?;
    let d = s.doc()?;
    let sheet = d.wb.sheet(si).ok_or(EngineError::NoDocument)?;
    if sheet.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let inks: Vec<&Shape> = sheet.shapes.iter().filter(|x| x.kind == ShapeKind::Ink).collect();
    let strokes: Vec<InkStroke> = inks.iter().map(|x| stroke_of(sheet, x)).collect();
    let hit: Vec<u32> = touched(&gesture, &strokes).into_iter().filter_map(|i| inks.get(i).map(|x| x.id)).collect();
    if hit.is_empty() {
        return Ok(json!({ "erased": 0, "ids": [] }));
    }
    edit(s, |cx| {
        cx.sheet_mut(si)?.shapes.retain(|x| !hit.contains(&x.id));
        Ok(())
    })?;
    if s.selected_shape.is_some_and(|id| hit.contains(&id)) {
        s.selected_shape = None;
    }
    Ok(json!({ "erased": hit.len(), "ids": hit.iter().map(u32::to_string).collect::<Vec<_>>() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_office_core::model::DrawingObject;

    fn inks(s: &mut Session) -> Vec<DrawingObject> {
        let ids: Vec<String> = s.doc().unwrap().wb.active().unwrap().shapes.iter().map(|x| x.id.to_string()).collect();
        if ids.is_empty() {
            return Vec::new();
        }
        let d = s.execute("drawing.describe", json!({ "ids": ids })).unwrap();
        serde_json::from_value::<Vec<DrawingObject>>(d["objects"].clone()).unwrap().into_iter().filter(|o| o.kind == dm::ObjectKind::Ink).collect()
    }

    #[test]
    fn strokes_draw_describe_undo_erase_and_reopen_as_xlsx() {
        let mut s = Session::new();
        s.new_workbook();
        let r = s
            .execute(
                "drawing.ink",
                json!({ "strokes": [
                    { "points": [[100, 100], [200, 100]], "color": { "rgb": "#C00000" }, "width": 1.5 },
                    { "tool": "highlighter", "points": [[100, 160], [200, 160]] },
                ] }),
            )
            .unwrap();
        let ids: Vec<String> = serde_json::from_value(r["ids"].clone()).unwrap();
        assert_eq!(ids.len(), 2);
        let objects = inks(&mut s);
        let pen = objects.iter().find(|o| o.ink.as_ref().unwrap()[0].tool == InkTool::Pen).unwrap();
        let st = &pen.ink.as_ref().unwrap()[0];
        assert_eq!(st.width, 1.5, "the width exactly");
        assert!(
            (st.points[0][0] - 100.0).abs() < 0.2 && (st.points[1][0] - 200.0).abs() < 0.2 && (st.points[0][1] - 100.0).abs() < 0.2,
            "{:?}",
            st.points
        );
        assert_eq!(st.color, Some(dm::Color::rgb(kition_sheet_model::stored::Rgb(0xC0, 0, 0))));
        let hl = objects.iter().find(|o| o.ink.as_ref().unwrap()[0].tool == InkTool::Highlighter).unwrap();
        assert_eq!(hl.ink.as_ref().unwrap()[0].width, 2.0, "the current pen's width for a stroke without its own");
        // Ink moves, but keeps its size and look.
        s.execute("drawing.transform", json!({ "ids": [pen.id], "dx": 10 })).unwrap();
        assert!(s.execute("drawing.transform", json!({ "ids": [pen.id], "rotateBy": 90 })).is_err());
        assert!(s.execute("drawing.format", json!({ "ids": [pen.id], "fill": { "color": { "rgb": "#00FF00" } } })).is_err());
        // The eraser takes the stroke its path crosses, and only it.
        let r = s.execute("drawing.erase", json!({ "path": [[160, 80], [160, 120]] })).unwrap();
        assert_eq!(r["erased"], 1);
        let left = inks(&mut s);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].ink.as_ref().unwrap()[0].tool, InkTool::Highlighter);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(inks(&mut s).len(), 2, "undo brings it back");

        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "i.xlsx", "base64": b64})).unwrap();
        let reopened = inks(&mut back);
        assert_eq!(reopened.len(), 2, "the strokes reopen as ink, not as shapes holding their points as text");
        let pen = reopened.iter().find(|o| o.ink.as_ref().unwrap()[0].tool == InkTool::Pen).unwrap();
        let st = &pen.ink.as_ref().unwrap()[0];
        assert_eq!((st.width, st.color.clone()), (1.5, Some(dm::Color::rgb(kition_sheet_model::stored::Rgb(0xC0, 0, 0)))));
        assert!((st.points[0][0] - 110.0).abs() < 0.5 && (st.points[1][0] - 210.0).abs() < 0.5, "{:?}", st.points);
        assert!(reopened.iter().any(|o| o.ink.as_ref().unwrap()[0].tool == InkTool::Highlighter), "a highlighter stays one");
    }

    #[test]
    fn pens_are_picked_up_with_their_own_look_and_bad_strokes_change_nothing() {
        let mut s = Session::new();
        s.new_workbook();
        let st = s.execute("ink.highlighter", json!({})).unwrap();
        assert_eq!((st["tool"].as_str(), st["width"].as_f64(), &st["color"]), (Some("highlighter"), Some(12.0), &json!({ "rgb": "#FFFF00" })));
        // Picking up the same pen again keeps it in hand.
        assert_eq!(s.execute("ink.highlighter", json!({ "width": 8 })).unwrap()["tool"], "highlighter");
        assert_eq!(s.execute("ink.state", json!({})).unwrap()["width"], 8.0);
        assert_eq!(s.execute("ink.select", json!({})).unwrap()["tool"], "select");
        assert!(s.execute("drawing.ink", json!({ "strokes": [{ "points": [] }] })).is_err());
        assert!(inks(&mut s).is_empty());
        assert_eq!(s.execute("drawing.erase", json!({ "x": 5, "y": 5 })).unwrap()["erased"], 0);
    }

    /// The pen's colour `ink.state` reads goes back to `ink.pen` unchanged, as a colour object; a
    /// colour string is refused with the object it stands for, and the pen stays as it was.
    #[test]
    fn the_pens_colour_reads_and_writes_as_a_colour_object() {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("ink.pen", json!({ "color": { "theme": "accent2", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}] } })).unwrap();
        let read = s.execute("ink.state", json!({})).unwrap();
        assert_eq!(read["color"], json!({ "theme": "accent2", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}] }));
        s.execute("ink.pencil", json!({})).unwrap();
        s.execute("ink.pen", json!({ "color": read["color"] })).unwrap();
        assert_eq!(s.execute("ink.state", json!({})).unwrap()["color"], read["color"], "written back unchanged");
        let e = s.execute("ink.pen", json!({ "color": "#FF0000" })).unwrap_err().to_string();
        assert!(e.contains(r##"{"rgb": "#FF0000"}"##), "{e}");
        assert_eq!(s.execute("ink.state", json!({})).unwrap()["color"], read["color"], "the refused colour leaves the pen");
        let e = s.execute("drawing.ink", json!({ "strokes": [{ "points": [[1, 1], [9, 9]], "color": "accent1" }] })).unwrap_err().to_string();
        assert!(e.contains(r#"{"theme": "accent1"}"#), "{e}");
        assert!(s.execute("ink.stroke", json!({ "points": [[1, 1], [9, 9]], "color": "#00FF00" })).is_err());
        assert!(inks(&mut s).is_empty());
    }

    /// `drawing.ink` and `drawing.erase` work on the sheet `sheet` names, the active one staying.
    #[test]
    fn ink_goes_on_the_sheet_named() {
        let mut s = Session::new();
        s.new_workbook();
        s.execute("sheet.insert", json!({ "name": "Two" })).unwrap();
        s.execute("sheet.activate", json!({ "sheet": 0 })).unwrap();
        let r = s.execute("drawing.ink", json!({ "sheet": "Two", "strokes": [{ "points": [[100, 100], [200, 100]] }] })).unwrap();
        assert_eq!(r["ids"].as_array().map(Vec::len), Some(1));
        let wb = &s.doc().unwrap().wb;
        let two = wb.sheet_index("Two").unwrap();
        assert_eq!(wb.active_sheet, 0);
        assert!(wb.sheets[0].shapes.is_empty());
        assert_eq!(wb.sheets[two].shapes.iter().filter(|x| x.kind == ShapeKind::Ink).count(), 1);
        assert_eq!(s.execute("drawing.erase", json!({ "path": [[150, 80], [150, 120]] })).unwrap()["erased"], 0, "not on the active sheet");
        assert_eq!(s.execute("drawing.erase", json!({ "sheet": "Two", "path": [[150, 80], [150, 120]] })).unwrap()["erased"], 1);
        assert!(s.doc().unwrap().wb.sheets[two].shapes.is_empty());
    }
}
