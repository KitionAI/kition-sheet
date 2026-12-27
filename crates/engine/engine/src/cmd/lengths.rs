//! The unit of an object's place and size. Commands take and answer points, as everything stored is
//! (KitModel M29); the engine lays a sheet out in pixels at 96 dpi: its [`Anchor`]s, the shared
//! drawing objects of [`super::drawing::to_drawing`], the pointer. The two meet here and nowhere
//! else, by one table ([`lengths`]):
//!
//! - [`crate::Session::execute`] hands a command its lengths in pixels ([`in_pixels`]), so no command
//!   converts a parameter itself;
//! - the commands whose parameters the shared drawing library reads ([`read_in_points`]) are handed
//!   them as they are given, because the library's limits are points; what it read is turned to
//!   pixels here ([`applied`], [`frame_in_pixels`], [`stroke_in_pixels`]);
//! - whoever holds pixels and runs a command, a command that runs another too, hands them over in
//!   points ([`in_points`]);
//! - what a command answers of an object is in points ([`object_in_points`]).
//!
//! [`Anchor`]: kition_sheet_model::Anchor

use std::borrow::Cow;

use kition_office_core::Xfrm;
use kition_office_core::ink::InkStroke;
use kition_office_core::model::DrawingObject;
use kition_office_core::ops::{DrawingError, DrawingOp};
use kition_sheet_core::CellRef;
use kition_sheet_model::{Anchor, Sheet};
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

/// Whether the shared drawing library reads the lengths of `command`, and checks them against its
/// limits, which are points ([`kition_office_core::ops::MAX_LENGTH`]).
fn read_in_points(command: &str) -> bool {
    matches!(command, "drawing.insert" | "drawing.transform" | "drawing.reconnect" | "drawing.ink")
}

/// The parameters `command` is handed: its lengths in pixels, unless the shared library reads them
/// ([`read_in_points`]).
pub fn in_pixels<'a>(command: &str, params: &'a Json) -> Cow<'a, Json> {
    if read_in_points(command) {
        return Cow::Borrowed(params);
    }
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

/// A frame with its place and size turned by `turn`; its rotation and mirroring stay.
fn turned_frame(f: &Xfrm, turn: fn(f64) -> f64) -> Xfrm {
    Xfrm { x: turn(f.x), y: turn(f.y), width: turn(f.width), height: turn(f.height), ..*f }
}

/// A frame the shared library read (points), in pixels.
pub fn frame_in_pixels(f: &Xfrm) -> Xfrm {
    turned_frame(f, to_px)
}

/// A stroke the shared library read (points), in pixels; its width stays points.
pub fn stroke_in_pixels(mut stroke: InkStroke) -> InkStroke {
    for point in &mut stroke.points {
        (point[0], point[1]) = (to_px(point[0]), to_px(point[1]));
    }
    stroke
}

/// What `op`, read in points, makes of `before`, an object in pixels: in pixels, and checked against
/// the library's limits in points. A frame given back as it was read is the same frame ([`settle`]).
pub fn applied(op: &DrawingOp, before: &DrawingObject) -> Result<DrawingObject, DrawingError> {
    let mut after = DrawingObject { frame: turned_frame(&before.frame, to_pt), ..before.clone() };
    op.apply(&mut after)?;
    after.frame = frame_in_pixels(&after.frame);
    settle(&mut after.frame, &before.frame);
    Ok(after)
}

/// Refuses a frame (pixels) past the library's limits, which are points.
pub fn check_frame(f: &Xfrm) -> Result<(), DrawingError> {
    kition_office_core::ops::check_frame(&turned_frame(f, to_pt))
}

/// A frame (pixels) as a command answers it: points with four decimals. Given back, it is the same
/// frame ([`settle`]).
pub fn frame_in_points(f: &Xfrm) -> Xfrm {
    turned_frame(f, place)
}

/// A place or a size (pixels) as points with four decimals: less than a step of the file's grid away.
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

/// The anchor of an object that was at `was` and is now at `now` (pixels). What did not change stays
/// as it is stored: an object that starts in a hidden column stays in that column when only its
/// width or its row changes, and does not go to the next one that is shown.
pub fn moved(sheet: &Sheet, mut anchor: Anchor, was: &Xfrm, now: &Xfrm) -> Anchor {
    let (cell, dx, dy) = corner(sheet, now.x, now.y);
    if now.x != was.x {
        (anchor.cell.col, anchor.dx) = (cell.col, dx);
    }
    if now.y != was.y {
        (anchor.cell.row, anchor.dy) = (cell.row, dy);
    }
    if now.width != was.width {
        anchor.width = now.width as f32;
    }
    if now.height != was.height {
        anchor.height = now.height as f32;
    }
    anchor
}

/// `anchor` put at the cell `at`, `dx` and `dy` (pixels) from the cell's left and top edges, each as
/// given. An offset that leaves the cell is the place it says, in the cell that is there: a file
/// has no offset to the left of a cell's edge, and what is written so would lose its size.
pub fn put(sheet: &Sheet, mut anchor: Anchor, at: Option<CellRef>, dx: Option<f64>, dy: Option<f64>) -> Anchor {
    anchor.cell = at.unwrap_or(anchor.cell);
    let (left, top) = (sheet.col_left(anchor.cell.col), sheet.row_top(anchor.cell.row));
    // At its very edge an object is in the cell it is put at, also in one that is hidden and has no size.
    let leaves = |offset: f64, size: f32| offset < 0.0 || offset > 0.0 && offset >= f64::from(size);
    if let Some(dx) = dx {
        anchor.dx = dx as f32;
        if leaves(dx, sheet.col_width(anchor.cell.col)) {
            let (cell, dx, _) = corner(sheet, left + dx, top);
            (anchor.cell.col, anchor.dx) = (cell.col, dx);
        }
    }
    if let Some(dy) = dy {
        anchor.dy = dy as f32;
        if leaves(dy, sheet.row_height(anchor.cell.row)) {
            let (cell, _, dy) = corner(sheet, left, top + dy);
            (anchor.cell.row, anchor.dy) = (cell.row, dy);
        }
    }
    anchor
}

/// A chart's width and height, points.
const CHART_SIZE: std::ops::RangeInclusive<f64> = 20.0..=10_000.0;

/// The smallest width and height a chart is given, pixels.
pub fn smallest_chart() -> f64 {
    to_px(*CHART_SIZE.start())
}

/// `size` (pixels), the width or the height `parameter` gives a chart: refused outside what a chart
/// takes, the same by every command. One that a file brought stays as it is until another is given.
pub fn chart_size(parameter: &str, size: f64) -> Result<f32, String> {
    let (pt, from, to) = (place(size), CHART_SIZE.start(), CHART_SIZE.end());
    if CHART_SIZE.contains(&pt) { Ok(size as f32) } else { Err(format!("`{parameter}` is points from {from} to {to}, got {pt}")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commands_lengths_are_turned_and_nothing_else_is() {
        let pixels = json!({ "ids": ["7"], "frame": { "x": 64, "width": 128, "rotation": 30, "flipH": true }, "dx": 4 });
        assert_eq!(
            in_points("drawing.transform", pixels),
            json!({ "ids": ["7"], "frame": { "x": 48.0, "width": 96.0, "rotation": 30, "flipH": true }, "dx": 3.0 })
        );
        let ink = json!({ "strokes": [{ "points": [[4, 8, 0.5], ["a"]], "width": 1.5 }] });
        assert_eq!(
            in_points("drawing.ink", ink),
            json!({ "strokes": [{ "points": [[3.0, 6.0, 0.5], ["a"]], "width": 1.5 }] }),
            "not a pen's width, not the pressure"
        );
        assert_eq!(in_points("drawing.reconnect", json!({ "point": [4, 8] })), json!({ "point": [3.0, 6.0] }));
        assert_eq!(
            *in_pixels("object.move", &json!({ "id": 7, "width": 96, "dx": 3 })),
            json!({ "id": 7, "width": 128.0, "dx": 4.0 }),
            "and not an id"
        );
        assert_eq!(*in_pixels("ink.stroke", &json!({ "points": [[3, 6, 0.5]] })), json!({ "points": [[4.0, 8.0, 0.5]] }));
        assert_eq!(*in_pixels("drawing.erase", &json!({ "path": [[3, 6]], "radius": 6 })), json!({ "path": [[4.0, 8.0]], "radius": 8.0 }));
        // What is no number stays for the command to refuse, and a command without lengths is not copied.
        assert_eq!(*in_pixels("chart.set", &json!({ "width": "wide", "height": null })), json!({ "width": "wide", "height": null }));
        let other = json!({ "width": 3 });
        assert!(matches!(in_pixels("column.setWidth", &other), Cow::Borrowed(_)));
        assert!(matches!(in_pixels("chart.set", &json!({ "title": "T" })), Cow::Borrowed(_)));
        // The shared library reads these in points, which its limits are.
        for command in ["drawing.insert", "drawing.transform", "drawing.reconnect", "drawing.ink"] {
            assert!(!lengths(command).is_empty() && matches!(in_pixels(command, &json!({ "frame": { "x": 3 } })), Cow::Borrowed(_)), "{command}");
        }
    }

    /// The commands older than `drawing.insert` take points too: 72 given is 72 read.
    #[test]
    fn a_size_given_to_an_older_command_is_the_size_read() {
        const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFklEQVR4nGP4z8DAwMDAxMDAwMDAAAANHQEDasKb6QAAAABJRU5ErkJggg==";
        let mut s = crate::Session::new();
        s.new_workbook();
        s.execute("range.setValues", json!({ "range": "A1:B3", "values": [["Item", "Cost"], ["Rent", 12], ["Food", 4]] })).unwrap();
        let made = |s: &mut crate::Session, command: &str, params: Json| s.execute(command, params).unwrap()["id"].as_u64().unwrap();
        let read = |s: &mut crate::Session, id: u64| {
            let read = s.execute("drawing.describe", json!({ "ids": [id] })).unwrap();
            ["x", "y", "width", "height"].map(|key| read["objects"][0]["frame"][key].as_f64().unwrap())
        };
        let sized = |command: &str, frame: [f64; 4], size: [f64; 2]| assert_eq!([frame[2], frame[3]], size, "{command}");
        let chart = made(&mut s, "chart.insert", json!({ "range": "A1:B3", "kind": "column", "at": "D2", "width": 72, "height": 54 }));
        sized("chart.insert", read(&mut s, chart), [72.0, 54.0]);
        let picture = made(&mut s, "image.insert", json!({ "base64": PNG, "mime": "image/png", "at": "D8", "width": 72, "height": 54 }));
        sized("image.insert", read(&mut s, picture), [72.0, 54.0]);
        let shape = made(&mut s, "shape.insert", json!({ "kind": "rectangle", "at": "D12", "width": 72, "height": 54 }));
        sized("shape.insert", read(&mut s, shape), [72.0, 54.0]);
        let text = made(&mut s, "textBox.insert", json!({ "at": "D18", "width": 72, "height": 54, "text": "T" }));
        sized("textBox.insert", read(&mut s, text), [72.0, 54.0]);
        let [x, y, ..] = read(&mut s, chart);
        s.execute("chart.set", json!({ "chart": chart, "width": 90, "height": 63, "dx": 3, "dy": 6 })).unwrap();
        assert_eq!(read(&mut s, chart), [x + 3.0, y + 6.0, 90.0, 63.0]);
        let [x, y, ..] = read(&mut s, shape);
        s.execute("object.move", json!({ "kind": "shape", "id": shape, "width": 90, "height": 63, "dx": 3, "dy": 6 })).unwrap();
        assert_eq!(read(&mut s, shape), [x + 3.0, y + 6.0, 90.0, 63.0]);
        // An icon is not one of the shared drawing objects: its anchor says its size, in pixels.
        let icon = made(&mut s, "icon.insert", json!({ "name": "check", "at": "D24", "size": 72 }));
        let anchor = s.doc().unwrap().wb.active().unwrap().shapes.iter().find(|shape| u64::from(shape.id) == icon).unwrap().anchor;
        assert_eq!((anchor.width, anchor.height), (96.0, 96.0));
    }

    /// The library's limit is 158,400 points on the numbers a command gives and answers, not on the
    /// engine's pixels.
    #[test]
    fn a_limit_is_checked_in_points() {
        let object = |frame: Xfrm| DrawingObject { id: "7".into(), frame, ..Default::default() };
        let far = object(Xfrm::new(16.0, to_px(120_000.0), 64.0, 64.0));
        let op = |params: Json| DrawingOp::parse("drawing.transform", &params).unwrap();
        let read = frame_in_points(&far.frame);
        assert_eq!(applied(&op(json!({ "ids": ["7"], "frame": read })), &far).unwrap(), far);
        assert_eq!(applied(&op(json!({ "ids": ["7"], "dx": 3 })), &far).unwrap().frame, Xfrm { x: 20.0, ..far.frame });
        assert!(check_frame(&far.frame).is_ok());
        let past = applied(&op(json!({ "ids": ["7"], "dy": 38_401 })), &far).unwrap_err();
        assert!(past.message.contains("±158400 pt"), "{}", past.message);
        assert!(check_frame(&Xfrm { y: to_px(158_401.0), ..far.frame }).is_err());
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
        // A group's box is a sum in double precision, too wide for an `f32` to hold it to the EMU.
        let wide = Xfrm::new(0.0, 0.0, to_px(12_072.01), 40.0);
        let read = frame_in_points(&wide);
        assert_eq!(read.width, 12_072.01);
        let mut now = frame_in_pixels(&read);
        settle(&mut now, &wide);
        assert_eq!(now, wide);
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
