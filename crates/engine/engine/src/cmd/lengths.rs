//! The unit of an object's place and size. Commands take and answer points, as everything stored is
//! (KitModel M29); the engine lays a sheet out in pixels at 96 dpi: its [`Anchor`]s, the shared
//! drawing objects of [`super::drawing::to_drawing`], the pointer. The two meet here and nowhere
//! else, by one table ([`lengths`]):
//!
//! - [`crate::Session::execute`] hands a command its lengths in pixels ([`in_pixels`]), so no command
//!   converts a parameter itself;
//! - whoever holds pixels and runs a command, a command that runs another too, hands them over in
//!   points ([`in_points`]);
//! - what a command answers of an object is in points ([`object_in_points`]).
//!
//! [`Anchor`]: kition_sheet_model::Anchor

use std::borrow::Cow;

use kition_office_core::Xfrm;
use kition_office_core::model::DrawingObject;
use kition_sheet_core::CellRef;
use kition_sheet_model::Sheet;
use kition_sheet_model::forms::object_pt;
use serde_json::{Value as Json, json};

/// Points per pixel (96 dpi).
pub(crate) const PT_PER_PX: f64 = 0.75;

/// The file's grid, one EMU, in pixels: a place or a size less than this apart is the same one.
const GRID_PX: f64 = 1.0 / 9525.0;

/// Pixels as points.
pub fn to_pt(px: f64) -> f64 {
    px * PT_PER_PX
}

/// Points as pixels.
pub fn to_px(pt: f64) -> f64 {
    pt / PT_PER_PX
}

/// Where the parameters of `command` hold a place or a size of an object: paths of member names,
/// `*` for each item of a list, `xy` for the first two numbers of a point. Line and pen widths and
/// font sizes are points in the engine too, and are not here.
fn lengths(command: &str) -> &'static [&'static str] {
    match command {
        "drawing.insert" | "drawing.transform" => &["frame.x", "frame.y", "frame.width", "frame.height", "dx", "dy"],
        "drawing.reconnect" => &["point.xy"],
        "drawing.ink" => &["strokes.*.points.*.xy", "points.*.xy"],
        "ink.stroke" => &["points.*.xy"],
        "drawing.erase" => &["path.*.xy", "x", "y", "radius"],
        "chart.insert" | "chart.set" | "image.insert" | "shape.insert" | "textBox.insert" | "object.move" => &["width", "height", "dx", "dy"],
        "icon.insert" => &["size"],
        _ => &[],
    }
}

/// `value` with the numbers at `path` turned by `turn`; what is no number there stays, for the
/// command to refuse.
fn turned(value: &mut Json, path: &str, turn: fn(f64) -> f64) {
    let (step, rest) = path.split_once('.').unwrap_or((path, ""));
    match step {
        "" => {
            if let Some(n) = value.as_f64().map(turn).filter(|n| n.is_finite()) {
                *value = json!(n);
            }
        }
        "*" => value.as_array_mut().into_iter().flatten().for_each(|item| turned(item, rest, turn)),
        "xy" => value.as_array_mut().into_iter().flatten().take(2).for_each(|item| turned(item, rest, turn)),
        name => {
            if let Some(member) = value.get_mut(name) {
                turned(member, rest, turn);
            }
        }
    }
}

/// The parameters `command` was given, its lengths in pixels.
pub fn in_pixels<'a>(command: &str, params: &'a Json) -> Cow<'a, Json> {
    let given = |path: &&&str| params.get(path.split('.').next().unwrap_or_default()).is_some();
    let mut params = Cow::Borrowed(params);
    for path in lengths(command).iter().filter(given) {
        turned(params.to_mut(), path, to_px);
    }
    params
}

/// `params` of `command`, whose lengths are pixels, as the command takes them.
pub fn in_points(command: &str, mut params: Json) -> Json {
    for path in lengths(command) {
        turned(&mut params, path, to_pt);
    }
    params
}

/// A frame (pixels) as a command answers it: its size as it is stored (`sheet_query` reads the same
/// numbers), its place with four decimals. Given back, it is the same frame ([`settle`]).
pub fn frame_in_points(f: &Xfrm) -> Xfrm {
    let size = |px: f64| object_pt(px as f32);
    Xfrm { x: place(f.x), y: place(f.y), width: size(f.width), height: size(f.height), ..*f }
}

/// A coordinate (pixels) as points with four decimals: less than a step of the file's grid away.
fn place(px: f64) -> f64 {
    (to_pt(px) * 1e4).round() / 1e4
}

/// An object described in pixels as a command answers it: its frame and an ink stroke's points in
/// points.
pub fn object_in_points(mut object: DrawingObject) -> DrawingObject {
    object.frame = frame_in_points(&object.frame);
    for point in object.ink.iter_mut().flatten().flat_map(|stroke| stroke.points.iter_mut()) {
        (point[0], point[1]) = (place(point[0]), place(point[1]));
    }
    object
}

/// What a command leaves as it was of `now`, a changed frame (pixels): a place or a size within the
/// file's grid of what it was is the same one, so a frame written back as it was read changes nothing.
pub fn settle(now: &mut Xfrm, was: &Xfrm) {
    for (now, was) in [(&mut now.x, was.x), (&mut now.y, was.y), (&mut now.width, was.width), (&mut now.height, was.height)] {
        if (*now - was).abs() < GRID_PX {
            *now = was;
        }
    }
}

/// The cell of `sheet` that a place (pixels) is in. A place a hair before a cell's edge, by less
/// than half the file's grid, is at the edge: the last digit of a number does not put an object into
/// the cell before.
pub fn cell_at(sheet: &Sheet, x: f64, y: f64) -> CellRef {
    let at = |v: f64| v.max(0.0) + GRID_PX / 2.0;
    CellRef::new(sheet.row_at(at(y)), sheet.col_at(at(x)))
}

/// The cell a place (pixels) is in ([`cell_at`]) and the place's offset there.
pub fn corner(sheet: &Sheet, x: f64, y: f64) -> (CellRef, f32, f32) {
    let cell = cell_at(sheet, x, y);
    let offset = |v: f64, edge: f64| (v - edge).max(0.0) as f32;
    (cell, offset(x, sheet.col_left(cell.col)), offset(y, sheet.row_top(cell.row)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commands_lengths_are_turned_and_nothing_else_is() {
        let given = json!({ "ids": ["7"], "frame": { "x": 48, "width": 96, "rotation": 30, "flipH": true }, "dx": 3 });
        let pixels = in_pixels("drawing.transform", &given);
        assert_eq!(*pixels, json!({ "ids": ["7"], "frame": { "x": 64.0, "width": 128.0, "rotation": 30, "flipH": true }, "dx": 4.0 }));
        assert_eq!(
            in_points("drawing.transform", pixels.into_owned()),
            json!({ "ids": ["7"], "frame": { "x": 48.0, "width": 96.0, "rotation": 30, "flipH": true }, "dx": 3.0 })
        );
        let ink = json!({ "strokes": [{ "points": [[3, 6, 0.5], ["a"]], "width": 1.5 }] });
        assert_eq!(
            *in_pixels("drawing.ink", &ink),
            json!({ "strokes": [{ "points": [[4.0, 8.0, 0.5], ["a"]], "width": 1.5 }] }),
            "not a pen's width, not the pressure"
        );
        assert_eq!(*in_pixels("drawing.erase", &json!({ "path": [[3, 6]], "radius": 6 })), json!({ "path": [[4.0, 8.0]], "radius": 8.0 }));
        assert_eq!(*in_pixels("drawing.reconnect", &json!({ "point": [3, 6] })), json!({ "point": [4.0, 8.0] }));
        // What is no number stays for the command to refuse, and a command without lengths is not copied.
        assert_eq!(*in_pixels("chart.set", &json!({ "width": "wide", "height": null })), json!({ "width": "wide", "height": null }));
        let other = json!({ "width": 3 });
        assert!(matches!(in_pixels("column.setWidth", &other), Cow::Borrowed(_)));
        assert!(matches!(in_pixels("chart.set", &json!({ "title": "T" })), Cow::Borrowed(_)));
    }

    #[test]
    fn an_answered_frame_is_short_and_given_back_is_the_same_frame() {
        // 100 points are no whole number of pixels; the engine keeps an `f32` of them.
        let was = Xfrm::new(64.0 + f64::from((100.0 / 0.75 - 128.0) as f32), 1.0 / 3.0, f64::from((100.0f64 / 0.75) as f32), 293.333_343_505_859_4);
        let read = frame_in_points(&was);
        assert_eq!((read.width, read.height), (100.0, 220.0));
        assert_eq!((read.x, read.y), (52.0, 0.25));
        let mut now = Xfrm { x: to_px(read.x), y: to_px(read.y), width: to_px(read.width), height: to_px(read.height), ..read };
        settle(&mut now, &was);
        assert_eq!(now, was);
        now.x += 0.01;
        settle(&mut now, &was);
        assert_eq!(now.x, was.x + 0.01, "a real move stays");
    }

    #[test]
    fn a_hair_before_a_cells_edge_is_the_edge() {
        let mut sheet = Sheet::new("S");
        sheet.default_col_width = 61.7;
        sheet.default_row_height = 20.0;
        let edge = sheet.col_left(3);
        assert_eq!(corner(&sheet, edge - 1e-6, 40.0 - 1e-6), (CellRef::new(2, 3), 0.0, 0.0));
        assert_eq!(corner(&sheet, edge + 5.0, 45.0), (CellRef::new(2, 3), (edge + 5.0 - sheet.col_left(3)) as f32, 5.0));
        assert_eq!(corner(&sheet, edge - 1.0, 39.0).0, CellRef::new(1, 2), "a pixel before it is not");
        assert_eq!(corner(&sheet, -4.0, -4.0), (CellRef::new(0, 0), 0.0, 0.0));
    }
}
