//! `drawing.*`: the Kit Harness Protocol's `KitDrawing 1.0` commands over the active sheet's
//! shapes and text boxes, through the drawing model Kition's kits share (`kition-office-core`). A
//! shape's frame is resolved from its cell anchor, in the engine's pixels, and a command gives and
//! answers it in points (`lengths`); a changed frame is written back as a cell and an offset,
//! keeping the anchor's mode (move and size with cells, move only, absolute). Only the members an
//! operation changed are written back.
//!
//! Charts (`KitDrawing 1.1`) are drawing objects too, described and changed through `chart_spec`:
//! they share the sheet's object numbering with shapes, so an id names one or the other.

use kition_office_core::Xfrm;
use kition_office_core::model::{self as dm, DrawingObject};
use kition_office_core::ops::{DrawingError, DrawingOp};
use kition_sheet_core::CellRef;
use kition_sheet_model::stored::{self, ColorMod, ConvertError, Fill, Geom, Line, RectAlign, SchemeSlot, quant};
use kition_sheet_model::{Anchor, AnchorMode, Image, Shape, ShapeKind, Sheet, Workbook};
use serde_json::{Value as Json, json};

use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "drawing.describe", "Describe Drawing Objects", [], None, "{ids?} (default: the selected object, else every shape on the sheet)", has_doc, describe),
        cmd!(
            "drawing.insert",
            "Insert Drawing Object",
            [],
            None,
            "{kind?: shape|textBox|chart|picture, sheet?, geometry?: {preset, adjust?}, frame?: {x, y, width, height, rotation?, flipH?, flipV?} (sheet points; rotation in degrees, clockwise), placement?: {kind: cell, mode?}, fill?, stroke?, text?, chart?: {kind?, grouping?, title?, legend?, labels?, text?, axes?, series?} (a chart of the selected cells, or of `range`, as drawing.describe writes one; its members as drawing.chart takes them), picture?: {path?, media?, description?} (one of: path, an image file in the workspace; media, a picture the workbook holds, as drawing.describe writes it), range?}",
            has_doc,
            insert
        ),
        cmd!("drawing.delete", "Delete Drawing Objects", [], None, "{ids}", has_doc, |s, p| apply(s, "drawing.delete", p)),
        cmd!(
            "drawing.transform",
            "Transform Drawing Objects",
            [],
            None,
            "{ids, frame?, dx?, dy?, rotateBy?, flipH?, flipV?} ({ids: [one id], frame} sets one object's frame, one drawing.transform per object; dx, dy, rotateBy, flipH and flipV change each object's)",
            has_doc,
            |s, p| { apply(s, "drawing.transform", p) }
        ),
        cmd!("drawing.format", "Format Drawing Objects", [], None, "{ids, fill?, stroke?, geometry?}", has_doc, |s, p| apply(s, "drawing.format", p)),
        cmd!(
            "drawing.text",
            "Set Drawing Object Text",
            [],
            None,
            "{ids, text?: {paragraphs, verticalAlign?, insets?, wrap?, autofit?, warp?, textDirection?, columns?, columnSpacing?} (the text object drawing.describe reads), warp?}",
            has_doc,
            |s, p| apply(s, "drawing.text", p)
        ),
        cmd!(
            "drawing.reconnect",
            "Reconnect Connector",
            [],
            None,
            "{ids: [one connector], end: start|end, to?: id, site?: n, point?: [x, y]}",
            has_doc,
            |s, p| apply(s, "drawing.reconnect", p)
        ),
        cmd!(
            "drawing.connect",
            "Connect Drawing Objects",
            [],
            None,
            "{from, to, fromSite?, toSite?, geometry?: {preset: straightConnector1|bentConnector3|curvedConnector3}}",
            has_doc,
            connect
        ),
        cmd!("drawing.group", "Group Drawing Objects", [], None, "{ids} (two or more shapes or groups on the sheet, not in a group)", has_doc, group),
        cmd!("drawing.ungroup", "Ungroup Drawing Objects", [], None, "{ids} (groups)", has_doc, ungroup),
        cmd!(
            "drawing.arrange",
            "Arrange Drawing Objects",
            [],
            None,
            "{ids, order: front|back|forward|backward} (charts stay above shapes)",
            has_doc,
            arrange
        ),
        cmd!(
            "drawing.chart",
            "Change Chart",
            [],
            None,
            "{ids, kind?, grouping?: clustered|stacked|percentStacked, title?: text|null, legend?: top|bottom|left|right|null, labels?: {value?, position?, numberFormat?}, text?: office.Chart.TextMarks {fontSize?: pt, color?, fontFamily?, bold?} | null (all of its text; the members given change, the others stay), axes?: [{id (as drawing.describe gives it: 1 the category axis, 2 the value axis, 4 the secondary value axis: there once a series is secondary, in this call too), min?, max?, major?, numberFormat?, hidden?, title?, majorGridlines?: office.Stroke ({} the chart's own line) | null (none)}], series?: [{name, values, color?, points?, lineWidth?, marker?, smooth?, trendline?, errorBars?, secondary? (true: drawn against axis 4), kind?, grouping?}] (names, values and categories are the cells', as drawing.describe reads them; a scatter chart's X values are its categories)}",
            has_doc,
            |s, p| apply(s, "drawing.chart", p)
        ),
    ]
}

/// Longest text a shape holds, as a cell does.
const MAX_TEXT: usize = 32_767;

fn fail(cmd: &str, e: DrawingError) -> EngineError {
    let property = e.property.as_deref().map(|p| format!(" ({p})")).unwrap_or_default();
    bad(cmd, format!("{}{property}: {}", e.code, e.message))
}

fn object_ids(p: &Json) -> std::result::Result<Option<Vec<u32>>, DrawingError> {
    let list: Vec<&Json> = match (p.get("ids"), p.get("id")) {
        (Some(Json::Array(a)), _) => a.iter().collect(),
        (None, Some(v)) => vec![v],
        (None, None) => return Ok(None),
        _ => return Err(DrawingError::invalid("`ids` is a list of ids")),
    };
    list.into_iter()
        .map(|v| {
            let text = match v {
                Json::String(s) => s.clone(),
                Json::Number(n) => n.to_string(),
                _ => return Err(DrawingError::invalid("an id is a string")),
            };
            text.parse::<u32>().map_err(|_| DrawingError::not_found(&text))
        })
        .collect::<std::result::Result<Vec<_>, _>>()
        .map(Some)
}

/// The active sheet's drawing objects, bottom to top: its shapes, then its charts (drawn over them).
pub fn objects(wb: &Workbook) -> Vec<DrawingObject> {
    described(wb, picture_object)
}

/// The [`objects`] without which pictures they show ([`placed_picture`]): what is asked at every step of the pointer.
pub fn placed_objects(wb: &Workbook) -> Vec<DrawingObject> {
    described(wb, placed_picture)
}

fn described(wb: &Workbook, picture: fn(&Sheet, &Image) -> DrawingObject) -> Vec<DrawingObject> {
    let si = wb.active_sheet;
    let Some(sheet) = wb.active() else { return Vec::new() };
    // A group stands where its first member is, in the members' place.
    let mut out = Vec::new();
    let mut groups_seen = Vec::new();
    for sh in &sheet.shapes {
        match sh.groups.first() {
            None => out.push(to_drawing(sheet, sh)),
            Some(&key) if !groups_seen.contains(&key) => {
                groups_seen.push(key);
                if let Some(g) = group_object(sheet, key) {
                    out.push(g);
                }
            }
            Some(_) => {}
        }
    }
    out.extend(sheet.images.iter().map(|img| picture(sheet, img)));
    out.extend(sheet.charts.iter().map(|c| chart_spec::to_drawing(wb, si, sheet, c)));
    out
}

/// A picture over the cells, described as the shared picture object: its frame from its cell
/// anchor, its bytes by their `media` id (the asset reference they are stored under), its
/// alternative text as `description`.
pub fn picture_object(sheet: &Sheet, img: &Image) -> DrawingObject {
    let mut object = placed_picture(sheet, img);
    object.picture.get_or_insert_default().media = Some(img.media());
    object
}

/// The [`picture_object`] without its `media`, which is worked out from all the bytes of the picture.
fn placed_picture(sheet: &Sheet, img: &Image) -> DrawingObject {
    let a = &img.anchor;
    let mut placement = dm::Placement { kind: dm::PlacementKind::Cell, ..Default::default() };
    placement.extra.insert("mode".into(), json!(mode_name(a.mode)));
    placement.extra.insert("cell".into(), json!(a.cell.to_string()));
    DrawingObject {
        id: img.id.to_string(),
        kind: dm::ObjectKind::Picture,
        frame: Xfrm::new(
            sheet.col_left(a.cell.col) + f64::from(a.dx),
            sheet.row_top(a.cell.row) + f64::from(a.dy),
            f64::from(a.width.max(0.0)),
            f64::from(a.height.max(0.0)),
        ),
        placement,
        picture: Some(dm::PictureSpec { path: None, media: None, description: Some(img.alt.clone()).filter(|alt| !alt.is_empty()) }),
        ..Default::default()
    }
}

/// The shapes in group `key` (at any depth), in their order.
fn group_shapes(sheet: &Sheet, key: u32) -> Vec<&Shape> {
    sheet.shapes.iter().filter(|sh| sh.groups.contains(&key)).collect()
}

/// Is `id` a group's key on `sheet` (and not a shape's id)?
fn is_group(sheet: &Sheet, id: u32) -> bool {
    !sheet.shapes.iter().any(|sh| sh.id == id) && sheet.shapes.iter().any(|sh| sh.groups.contains(&id))
}

/// Group `key`, described (`KitDrawing 1.4`, DR22): its frame bounds its members, which are its
/// shapes and its nested groups, by id.
pub fn group_object(sheet: &Sheet, key: u32) -> Option<DrawingObject> {
    let shapes = group_shapes(sheet, key);
    let bounds = shapes.iter().map(|sh| to_drawing(sheet, sh).frame.bounds()).reduce(|a, b| a.union(b))?;
    let mut members: Vec<String> = Vec::new();
    for sh in &shapes {
        let depth = sh.groups.iter().position(|k| *k == key)?;
        let member = sh.groups.get(depth + 1).copied().unwrap_or(sh.id).to_string();
        if !members.contains(&member) {
            members.push(member);
        }
    }
    let mut placement = dm::Placement { kind: dm::PlacementKind::Cell, ..Default::default() };
    placement.extra.insert("mode".into(), json!("moveOnly"));
    Some(DrawingObject {
        id: key.to_string(),
        kind: dm::ObjectKind::Group,
        frame: Xfrm::new(bounds.x0, bounds.y0, bounds.width(), bounds.height()),
        placement,
        members: Some(members),
        ..Default::default()
    })
}

/// The sheet that holds object `id` (a shape, a group's key or a chart): object ids are the
/// workbook's, so an id names its sheet.
pub(crate) fn sheet_holding(wb: &Workbook, id: u32) -> Option<usize> {
    wb.sheets.iter().position(|sh| {
        sh.shapes.iter().any(|x| x.id == id || x.groups.contains(&id))
            || sh.charts.iter().any(|c| c.id == id)
            || sh.images.iter().any(|img| img.id == id)
    })
}

/// The one sheet holding the objects `ids` name (`cmd` names the command), on any sheet; the
/// active sheet when there are none. Refused: an id no sheet holds, ids on two sheets.
fn sheet_of_ids<T: AsRef<str>>(cmd: &str, wb: &Workbook, ids: &[T]) -> Result<usize> {
    let mut found: Option<(usize, &str)> = None;
    for text in ids {
        let text = text.as_ref();
        let si = text.parse::<u32>().ok().and_then(|id| sheet_holding(wb, id)).ok_or_else(|| fail(cmd, DrawingError::not_found(text)))?;
        match found {
            Some((first, other)) if first != si => {
                return Err(fail(
                    cmd,
                    DrawingError::invalid(format!("objects {other} and {text} are on different sheets: give the ids of one sheet")),
                ));
            }
            None => found = Some((si, text)),
            _ => {}
        }
    }
    Ok(found.map_or(wb.active_sheet, |(si, _)| si))
}

/// Object `id`, on whichever sheet holds it, described: a shape (a group's member among them), a group, or a chart.
fn object_of(wb: &Workbook, id: u32) -> Option<DrawingObject> {
    let si = sheet_holding(wb, id)?;
    let sheet = wb.sheet(si)?;
    if let Some(sh) = sheet.shapes.iter().find(|sh| sh.id == id) {
        return Some(to_drawing(sheet, sh));
    }
    if is_group(sheet, id) {
        return group_object(sheet, id);
    }
    if let Some(img) = sheet.images.iter().find(|img| img.id == id) {
        return Some(picture_object(sheet, img));
    }
    sheet.charts.iter().find(|c| c.id == id).map(|c| chart_spec::to_drawing(wb, si, sheet, c))
}

fn describe(s: &mut Session, p: &Json) -> Result<Json> {
    let d = s.doc()?;
    let all = objects(&d.wb);
    let ids = match object_ids(p).map_err(|e| fail("drawing.describe", e))? {
        Some(ids) => ids,
        None => match s.selected_shape {
            Some(id) => vec![id],
            None => all.iter().filter_map(|o| o.id.parse().ok()).collect(),
        },
    };
    let mut objects = Vec::new();
    for id in ids {
        let text = id.to_string();
        let o = all
            .iter()
            .find(|o| o.id == text)
            .cloned()
            .or_else(|| object_of(&d.wb, id))
            .ok_or_else(|| fail("drawing.describe", DrawingError::not_found(&text)))?;
        objects.push(o);
    }
    let objects: Vec<DrawingObject> = objects.into_iter().map(lengths::object_in_points).collect();
    let mut out = json!({ "objects": objects });
    if objects.len() > 1 {
        out["selection"] = dm::describe_many(&objects);
    }
    Ok(out)
}

/// Why `drawing.insert` takes no table: a sheet has its tables in its cells.
const TABLE: &str = "a table on a sheet is made of cells: write them with range.setValues, then table.insert {range}";

pub(crate) fn insert(s: &mut Session, p: &Json) -> Result<Json> {
    insert_at(s, p, None)
}

/// [`insert`], placed without a `frame` at the cell `at` (default the active cell).
pub(crate) fn insert_at(s: &mut Session, p: &Json, at: Option<CellRef>) -> Result<Json> {
    // The sheet `sheet` names, else that of a chart's cells, else the active one; the object's own
    // parameters are the rest.
    let sheet_index = target_sheet(s, p)?;
    let mut own = p.clone();
    if let Some(map) = own.as_object_mut() {
        map.remove("sheet");
    }
    let p = &own;
    if p.get("kind").and_then(Json::as_str) == Some("table") || p.get("table").is_some() {
        return Err(fail("drawing.insert", DrawingError::unsupported("kind", TABLE)));
    }
    let DrawingOp::Insert(o) = DrawingOp::parse("drawing.insert", p).map_err(|e| fail("drawing.insert", e))? else {
        return Err(bad("drawing.insert", "not an insert"));
    };
    let mut o = *o;
    o.frame = lengths::frame_in_pixels(&o.frame);
    if p.get("placement").is_none() {
        o.placement.kind = dm::PlacementKind::Cell;
    }
    if o.placement.kind != dm::PlacementKind::Cell {
        return Err(fail("drawing.insert", DrawingError::unsupported("placement.kind", "objects on a sheet are anchored to cells")));
    }
    let mode = match o.placement.extra.get("mode") {
        None => None,
        Some(mode) => Some(
            mode.as_str()
                .and_then(anchor_mode)
                .ok_or_else(|| fail("drawing.insert", DrawingError::invalid("mode is moveAndSize, moveOnly or absolute")))?,
        ),
    };
    if o.kind == dm::ObjectKind::Chart {
        return insert_chart(s, p, &o, sheet_index, mode);
    }
    if o.kind == dm::ObjectKind::Picture {
        return insert_picture(s, p, &o, sheet_index, mode);
    }
    if o.kind == dm::ObjectKind::Ink {
        return Err(fail("drawing.insert", DrawingError::unsupported("kind", "ink is drawn with drawing.ink")));
    }
    let d = s.doc()?;
    let sheet = d.wb.sheet(sheet_index).ok_or(EngineError::NoDocument)?;
    if sheet.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    if p.get("frame").is_none() {
        // At the cell `at` (default the active cell), the size `shape.insert` gives.
        let at = at.unwrap_or(d.selection.active);
        let (w, h) = if o.kind == dm::ObjectKind::TextBox { (144.0, 48.0) } else { (144.0, 96.0) };
        o.frame = Xfrm::new(sheet.col_left(at.col), sheet.row_top(at.row), w, h);
    }
    let id = next_object_id(&d.wb)?;
    let text_box = o.kind == dm::ObjectKind::TextBox;
    let mut shape = Shape {
        id,
        kind: if text_box { ShapeKind::TextBox } else { ShapeKind::Shape },
        // A text box is white with a grey pen, a shape the theme's accent, as `shape.insert` makes them.
        fill: Fill::Solid(if text_box { stored::Color::rgb(stored::Rgb(255, 255, 255)) } else { stored::Color::theme(SchemeSlot::Accent1) }),
        stroke: Line {
            fill: Some(Fill::Solid(if text_box { stored::Color::rgb(stored::Rgb(0x80, 0x80, 0x80)) } else { accent_pen() })),
            ..Line::default()
        },
        // A shape's text is white, as in a newly inserted shape.
        style_refs: (!text_box).then(|| kition_sheet_xlsx::DEFAULT_SHAPE_STYLE.to_string()),
        ..Default::default()
    };
    if let Some(mode) = mode {
        shape.anchor.mode = mode;
    }
    let base = DrawingObject { text: None, geometry: dm::Geometry::preset("rect"), ..to_drawing(sheet, &shape) };
    // What the command leaves out keeps the new shape's defaults.
    if p.get("fill").is_none() {
        o.fill.clone_from(&base.fill);
    }
    if p.get("stroke").is_none() {
        o.stroke.clone_from(&base.stroke);
    }
    write_back(sheet, &mut shape, &base, &o).map_err(|e| fail("drawing.insert", e))?;
    // A new object starts in the cell that shows its corner.
    (shape.anchor.cell, shape.anchor.dx, shape.anchor.dy) = lengths::corner(sheet, o.frame.x, o.frame.y);
    edit(s, |cx| {
        cx.sheet_mut(sheet_index)?.shapes.push(shape);
        Ok(())
    })?;
    s.selected_shape = Some(id);
    Ok(json!({ "id": id.to_string() }))
}

/// `drawing.insert` of a chart on the sheet `si`: Insert › Chart of its cells `range` (default: the
/// selected ones), then the members given, as `drawing.describe` writes them. Its data are the cells' (DR16): categories and series
/// given must be what the cells hold, as a description of a chart of those cells reads; otherwise
/// nothing is inserted.
fn insert_chart(s: &mut Session, p: &Json, o: &DrawingObject, si: usize, mode: Option<AnchorMode>) -> Result<Json> {
    let spec = o.chart.clone().unwrap_or_default();
    let mut given = p.get("chart").cloned().unwrap_or_else(|| json!({}));
    // Its axes, as described for another chart, are this chart's main axes.
    kition_office_core::chart::new_chart_axes(&mut given, &spec.kind);
    let (t, sub) = chart_spec::insert_type(&spec.kind, spec.grouping).ok_or_else(|| {
        fail("drawing.insert", DrawingError::unsupported("chart.kind", "insert a chart of a type and grouping the shared controls offer"))
    })?;
    let mut params = json!({ "kind": t, "subtype": sub, "sheet": si });
    if let Some(mode) = mode {
        params["mode"] = json!(mode_name(mode));
    }
    if let Some(range) = p.get("range") {
        params["range"] = range.clone();
    }
    if let Some(title) = given.get("title").and_then(Json::as_str) {
        params["title"] = json!(title);
    }
    if p.get("frame").is_some() {
        params["width"] = json!(o.frame.width);
        params["height"] = json!(o.frame.height);
    }
    let made = s.execute("chart.insert", lengths::in_points("chart.insert", params))?;
    let id = made.get("id").and_then(Json::as_u64).ok_or_else(|| bad("drawing.insert", "the new chart was not made"))?.to_string();
    // The members given beyond the type and title, and the place, as `drawing.chart` and
    // `drawing.transform` set them (one undo step with the insert: commands run inside it push none).
    let rest: serde_json::Map<String, Json> = given
        .as_object()
        .map(|m| m.iter().filter(|(k, _)| !["kind", "grouping", "title"].contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    if !rest.is_empty() {
        let mut change = Json::Object(rest);
        change["ids"] = json!([id]);
        if let Err(error) = apply(s, "drawing.chart", &change) {
            // Nothing is inserted: the new chart goes again.
            edit(s, |cx| {
                cx.sheet_mut(si)?.charts.retain(|c| c.id.to_string() != id);
                Ok(())
            })?;
            return Err(error);
        }
    }
    if p.get("frame").is_some_and(|f| f.get("x").is_some() || f.get("y").is_some()) {
        let f = &o.frame;
        let placed = json!({ "ids": [id], "frame": { "x": f.x, "y": f.y, "width": f.width, "height": f.height } });
        apply(s, "drawing.transform", &lengths::in_points("drawing.transform", placed))?;
    }
    s.selected_shape = id.parse().ok();
    Ok(json!({ "id": id }))
}

/// `drawing.insert` of a picture on the sheet `si`: the image file `picture.path` names (in the workspace, lent
/// by the host), or a picture the workbook holds, by the `media` id `drawing.describe` gives it;
/// at `frame` (default: at the active cell, its own size up to 480 points wide), with
/// `picture.description` as its alternative text. Answers its id.
fn insert_picture(s: &mut Session, p: &Json, o: &DrawingObject, si: usize, mode: Option<AnchorMode>) -> Result<Json> {
    let picture = o.picture.clone().unwrap_or_default();
    let source = match (&picture.path, &picture.media) {
        (Some(path), None) => json!({ "path": path }),
        (None, Some(media)) => {
            let d = s.doc()?;
            let bytes =
                d.wb.sheets
                    .iter()
                    .flat_map(|sheet| sheet.images.iter())
                    .find(|img| img.media() == *media)
                    .map(|img| (img.data.clone(), img.mime.clone()))
                    .ok_or_else(|| {
                        fail(
                            "drawing.insert",
                            DrawingError::invalid(format!(
                                "no picture `{media}` in this workbook: `picture.media` names a picture drawing.describe lists"
                            )),
                        )
                    })?;
            if bytes.0.is_empty() {
                return Err(fail(
                    "drawing.insert",
                    DrawingError::invalid(format!("the picture `{media}` has not loaded yet: try again once it shows")),
                ));
            }
            json!({ "base64": crate::io::base64_encode(&bytes.0), "mime": bytes.1 })
        }
        _ => {
            return Err(fail(
                "drawing.insert",
                DrawingError::invalid("a picture is inserted with `picture: {path}` (a file) or `{media}` (as drawing.describe writes it)"),
            ));
        }
    };
    let mut params = source;
    params["placement"] = json!("overCells");
    params["sheet"] = json!(si);
    if let Some(alt) = picture.description {
        params["altText"] = json!(alt);
    }
    if let Some(mode) = mode {
        params["mode"] = json!(mode_name(mode));
    }
    // Its place: the cell under the frame's top-left corner and the offset within it.
    let placed = p.get("frame").filter(|f| f.get("x").is_some() || f.get("y").is_some()).map(|_| (o.frame.x.max(0.0), o.frame.y.max(0.0)));
    let mut offset = (0.0f32, 0.0f32);
    if let Some((x, y)) = placed {
        let d = s.doc()?;
        let sheet = d.wb.sheet(si).ok_or(EngineError::NoDocument)?;
        let (cell, dx, dy) = lengths::corner(sheet, x, y);
        offset = (dx, dy);
        params["at"] = json!(cell.a1());
    }
    if p.get("frame").is_some() {
        params["width"] = json!(o.frame.width);
        params["height"] = json!(o.frame.height);
    }
    let made = s.execute("image.insert", lengths::in_points("image.insert", params))?;
    let id = made.get("id").and_then(Json::as_u64).ok_or_else(|| bad("drawing.insert", "the new picture was not made"))?;
    if placed.is_some() {
        edit(s, |cx| {
            if let Some(img) = cx.sheet_mut(si)?.images.iter_mut().find(|img| u64::from(img.id) == id) {
                (img.anchor.dx, img.anchor.dy) = offset;
            }
            Ok(())
        })?;
    }
    s.selected_shape = u32::try_from(id).ok();
    Ok(json!({ "id": id.to_string() }))
}

/// What a drawing command makes of the objects it names: each as it is to be.
struct Planned {
    ids: Vec<u32>,
    sheet_index: usize,
    changes: Vec<Shape>,
    charts: Vec<kition_sheet_model::Chart>,
    /// A picture's place and its alternative text; its bytes stay as they are.
    pictures: Vec<(u32, Anchor, String)>,
}

/// Works out what `cmd` (`op`, read from `p`) does, or why it is refused, and changes nothing.
fn planned(wb: &Workbook, cmd: &str, p: &Json, op: &DrawingOp) -> Result<Planned> {
    let ids: Vec<u32> = op.ids().iter().map(|id| id.parse::<u32>().map_err(|_| fail(cmd, DrawingError::not_found(id)))).collect::<Result<_>>()?;
    // The objects' own sheet, whichever is active.
    let sheet_index = sheet_of_ids(cmd, wb, &op.ids())?;
    let sheet = wb.sheet(sheet_index).ok_or(EngineError::NoDocument)?;
    // Sheet protection locks drawing objects (there is no "edit objects" allowance yet).
    if sheet.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let applied = |before: &DrawingObject| lengths::applied(op, before).map_err(|e| fail(cmd, e));
    let mut changes = Vec::new();
    let mut charts = Vec::new();
    let mut pictures = Vec::new();
    for id in &ids {
        // A group: deleted with its members, moved and sized by carrying them (DR22).
        if is_group(sheet, *id) {
            if matches!(op, DrawingOp::Delete(_)) {
                continue;
            }
            let before = group_object(sheet, *id).ok_or_else(|| fail(cmd, DrawingError::not_found(&id.to_string())))?;
            let after = applied(&before)?;
            let (b, a) = (before.frame, after.frame);
            if (a.rotation, a.flip_h, a.flip_v) != (b.rotation, b.flip_h, b.flip_v) {
                return Err(fail(cmd, DrawingError::unsupported("frame.rotation", "a sheet's group moves and resizes; its members turn one by one")));
            }
            if (DrawingObject { frame: b, ..after.clone() }) != before {
                return Err(fail(cmd, DrawingError::unsupported("kind", "a group's members are formatted one by one")));
            }
            lengths::check_frame(&a).map_err(|e| fail(cmd, e))?;
            for sh in group_shapes(sheet, *id) {
                let mb = to_drawing(sheet, sh);
                let ma = DrawingObject { frame: carried(&mb.frame, &b, &a), ..mb.clone() };
                let mut shape = sh.clone();
                write_back(sheet, &mut shape, &mb, &ma).map_err(|e| fail(cmd, e))?;
                changes.push(shape);
            }
            continue;
        }
        if let Some(c) = sheet.charts.iter().find(|c| c.id == *id) {
            let before = chart_spec::to_drawing(wb, sheet_index, sheet, c);
            let after = applied(&before)?;
            let mut chart = c.clone();
            chart_spec::write_back(sheet, &mut chart, &before, &after).map_err(|e| fail(cmd, e))?;
            charts.push(chart);
            continue;
        }
        if matches!(op, DrawingOp::Chart { .. }) {
            return Err(fail(cmd, DrawingError::unsupported("kind", format!("object {id} is not a chart"))));
        }
        if let Some(img) = sheet.images.iter().find(|img| img.id == *id) {
            // A new frame does not ask which picture it is.
            let before = if matches!(op, DrawingOp::Transform(_)) { placed_picture(sheet, img) } else { picture_object(sheet, img) };
            let after = applied(&before)?;
            let (mut anchor, mut alt) = (img.anchor, img.alt.clone());
            picture_back(sheet, &mut anchor, &mut alt, &before, &after).map_err(|e| fail(cmd, e))?;
            pictures.push((img.id, anchor, alt));
            continue;
        }
        let sh = sheet.shapes.iter().find(|sh| sh.id == *id).ok_or_else(|| fail(cmd, DrawingError::not_found(&id.to_string())))?;
        let before = to_drawing(sheet, sh);
        let after = applied(&before)?;
        if after.frame != before.frame && !sh.groups.is_empty() {
            return Err(fail(cmd, DrawingError::unsupported("frame", format!("object {id} is in a group: move the group, or ungroup it"))));
        }
        let mut shape = sh.clone();
        write_back(sheet, &mut shape, &before, &after).map_err(|e| fail(cmd, e))?;
        // An icon's text is its name and is not drawn: one given words, its name's too, is an
        // ordinary shape, which shows them. A look or a layout alone would change nothing seen.
        if sh.kind == ShapeKind::Icon && matches!(op, DrawingOp::Text { .. }) {
            if !p.get("text").is_some_and(Json::is_string) && words(&after) == words(&before) {
                let how = format!(
                    "object {id} is an icon: its text is its name, which is not drawn. To write on it, give the words alone first, `text: \"...\"`"
                );
                return Err(fail(cmd, DrawingError::unsupported("text", how)));
            }
            shape.kind = ShapeKind::Shape;
        }
        changes.push(shape);
    }
    Ok(Planned { ids, sheet_index, changes, charts, pictures })
}

/// Why `cmd` refuses `p`, by the checks it makes itself before it changes anything; `None` when it does not, or
/// is none of the commands that arrange objects.
pub fn refusal(wb: &Workbook, cmd: &str, p: &Json) -> Option<EngineError> {
    match cmd {
        "drawing.transform" => DrawingOp::parse(cmd, p).map_err(|e| fail(cmd, e)).and_then(|op| planned(wb, cmd, p, &op)).err(),
        "drawing.arrange" => stacked(wb, p).err(),
        "drawing.group" => groupable(wb, p).err(),
        "arrange.align" => match super::extra::lined_up(wb, cmd, p) {
            Ok(objects) if objects.len() < 2 => Some(bad(cmd, "two objects or more of one kind are lined up")),
            other => other.err(),
        },
        _ => None,
    }
}

fn apply(s: &mut Session, cmd: &str, p: &Json) -> Result<Json> {
    let op = DrawingOp::parse(cmd, p).map_err(|e| fail(cmd, e))?;
    let Planned { ids, sheet_index, changes, charts, pictures } = planned(&s.doc()?.wb, cmd, p, &op)?;
    let delete = matches!(op, DrawingOp::Delete(_));
    // Objects that are as asked already are no step to undo: OK in a window sends all that it shows.
    let as_asked = s.doc()?.wb.sheet(sheet_index).is_some_and(|sheet| {
        changes.iter().all(|shape| sheet.shapes.contains(shape))
            && charts.iter().all(|chart| sheet.charts.contains(chart))
            && pictures.iter().all(|(id, anchor, alt)| sheet.images.iter().any(|img| (img.id, img.anchor, &img.alt) == (*id, *anchor, alt)))
    });
    if as_asked && !delete {
        return frames(s, &ids);
    }
    edit(s, |cx| {
        let sheet = cx.sheet_mut(sheet_index)?;
        if delete {
            sheet.shapes.retain(|sh| !ids.contains(&sh.id) && !sh.groups.iter().any(|k| ids.contains(k)));
            sheet.charts.retain(|c| !ids.contains(&c.id));
            sheet.images.retain(|img| !ids.contains(&img.id));
            return Ok(());
        }
        for (id, anchor, alt) in &pictures {
            if let Some(slot) = sheet.images.iter_mut().find(|img| img.id == *id) {
                (slot.anchor, slot.alt) = (*anchor, alt.clone());
            }
        }
        for shape in &changes {
            if let Some(slot) = sheet.shapes.iter_mut().find(|sh| sh.id == shape.id) {
                *slot = shape.clone();
            }
        }
        reroute_connectors(sheet);
        for chart in &charts {
            if let Some(slot) = sheet.charts.iter_mut().find(|c| c.id == chart.id) {
                *slot = chart.clone();
            }
        }
        Ok(())
    })?;
    if delete {
        if s.selected_shape.is_some_and(|id| ids.contains(&id)) {
            s.selected_shape = None;
        }
        return Ok(json!({ "deleted": ids.len() }));
    }
    frames(s, &ids)
}

/// Where each object asked for is now, in the order asked: a group as one, and a connector where its ends took it.
fn frames(s: &Session, ids: &[u32]) -> Result<Json> {
    let d = s.doc()?;
    let frames: Vec<Json> = ids.iter().filter_map(|id| object_of(&d.wb, *id)).map(|object| json!(lengths::frame_in_points(&object.frame))).collect();
    Ok(json!({ "frames": frames }))
}

/// The words of a described object's text, without their looks.
fn words(o: &DrawingObject) -> String {
    o.text.as_ref().map(dm::TextBody::text).unwrap_or_default()
}

/// Where a member at `was` goes with its group, whose frame `from` becomes `to`.
pub fn carried(was: &Xfrm, from: &Xfrm, to: &Xfrm) -> Xfrm {
    let (sx, sy) = (to.width / from.width.max(1e-6), to.height / from.height.max(1e-6));
    let mut now = Xfrm {
        x: to.x + (was.x - from.x) * sx,
        y: to.y + (was.y - from.y) * sy,
        // At least a pixel; a level or an upright line has no height or no width, and stays so.
        width: (was.width * sx).max(was.width.min(1.0)),
        height: (was.height * sy).max(was.height.min(1.0)),
        ..*was
    };
    lengths::settle(&mut now, was);
    now
}

/// `drawing.connect` (`KitDrawing 1.4`, DR25), one undo step: a connector line glued to two
/// shapes' sites (named, or the nearest pair), which follows them.
fn connect(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "drawing.connect";
    let c = kition_office_core::connect::Connect::parse(p).map_err(|e| fail(CMD, e))?;
    let d = s.doc()?;
    let sheet_index = sheet_of_ids(CMD, &d.wb, &[c.from.as_str(), c.to.as_str()])?;
    let sheet = d.wb.sheet(sheet_index).ok_or(EngineError::NoDocument)?;
    if sheet.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let end_of = |text: &str| -> Result<(u32, DrawingObject)> {
        let id: u32 = text.parse().map_err(|_| fail(CMD, DrawingError::not_found(text)))?;
        let sh = sheet.shapes.iter().find(|sh| sh.id == id).ok_or_else(|| {
            let what = if sheet.charts.iter().any(|ch| ch.id == id) || is_group(sheet, id) {
                DrawingError::unsupported("from", format!("object {id} is not a shape"))
            } else {
                DrawingError::not_found(text)
            };
            fail(CMD, what)
        })?;
        Ok((id, to_drawing(sheet, sh)))
    };
    let ((from, a), (to, b)) = (end_of(&c.from)?, end_of(&c.to)?);
    let (i, j, p0, p1) = c.sites(&a, &b).map_err(|e| fail(CMD, e))?;
    let id = next_object_id(&d.wb)?;
    let mut shape = Shape {
        id,
        geometry: Geom::preset("line"),
        stroke: Line { fill: Some(Fill::Solid(stored::Color::theme(SchemeSlot::Accent1))), ..Line::default() },
        ..Default::default()
    };
    let base = to_drawing(sheet, &shape);
    let after = DrawingObject { frame: kition_office_core::connect::line_frame(p0, p1), geometry: dm::Geometry::preset(&c.preset), ..base.clone() };
    write_back(sheet, &mut shape, &base, &after).map_err(|e| fail(CMD, e))?;
    shape.connection = Some(kition_sheet_model::ShapeConnection {
        start: Some(kition_sheet_model::ConnectionEnd { id: from, site: i as u32 }),
        end: Some(kition_sheet_model::ConnectionEnd { id: to, site: j as u32 }),
    });
    edit(s, |cx| {
        cx.sheet_mut(sheet_index)?.shapes.push(shape);
        Ok(())
    })?;
    s.selected_shape = Some(id);
    Ok(json!({ "id": id.to_string() }))
}

/// `drawing.group` (`KitDrawing 1.4`, DR22), one undo step: the shapes, and the shapes of the
/// groups named, gain a new outermost group, its key a fresh object id. Charts are not grouped.
fn group(s: &mut Session, p: &Json) -> Result<Json> {
    let d = s.doc()?;
    let (sheet_index, ids) = groupable(&d.wb, p)?;
    let key = next_object_id(&d.wb)?;
    edit(s, |cx| {
        let sheet = cx.sheet_mut(sheet_index)?;
        for sh in &mut sheet.shapes {
            if ids.contains(&sh.id) || sh.groups.first().is_some_and(|k| ids.contains(k)) {
                sh.groups.insert(0, key);
            }
        }
        Ok(())
    })?;
    s.selected_shape = Some(key);
    Ok(json!({ "id": key.to_string() }))
}

/// The sheet and the objects `drawing.group` makes one group of.
fn groupable(wb: &Workbook, p: &Json) -> Result<(usize, Vec<u32>)> {
    const CMD: &str = "drawing.group";
    let named = kition_office_core::arrange::group_ids(p, 2).map_err(|e| fail(CMD, e))?;
    let sheet_index = sheet_of_ids(CMD, wb, &named)?;
    let sheet = wb.sheet(sheet_index).ok_or(EngineError::NoDocument)?;
    if sheet.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let mut ids: Vec<u32> = Vec::new();
    for text in &named {
        let id: u32 = text.parse().map_err(|_| fail(CMD, DrawingError::not_found(text)))?;
        if sheet.charts.iter().any(|c| c.id == id) {
            return Err(fail(CMD, DrawingError::unsupported("kind", format!("object {id} is a chart: a sheet's groups hold shapes"))));
        }
        let top = if is_group(sheet, id) {
            group_shapes(sheet, id).first().is_some_and(|sh| sh.groups.first() == Some(&id))
        } else {
            match sheet.shapes.iter().find(|sh| sh.id == id) {
                None => return Err(fail(CMD, DrawingError::not_found(text))),
                Some(sh) => sh.groups.is_empty(),
            }
        };
        if !top {
            return Err(fail(CMD, DrawingError::unsupported("ids", format!("object {id} is in a group: ungroup it first"))));
        }
        ids.push(id);
    }
    Ok((sheet_index, ids))
}

/// `drawing.ungroup` (DR22), one undo step: each group named loses its key from its shapes;
/// answers its members (shapes and nested groups).
fn ungroup(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "drawing.ungroup";
    let named = kition_office_core::arrange::group_ids(p, 1).map_err(|e| fail(CMD, e))?;
    let d = s.doc()?;
    let sheet_index = sheet_of_ids(CMD, &d.wb, &named)?;
    let sheet = d.wb.sheet(sheet_index).ok_or(EngineError::NoDocument)?;
    if sheet.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let mut keys = Vec::new();
    let mut members: Vec<String> = Vec::new();
    for text in &named {
        let id: u32 = text.parse().map_err(|_| fail(CMD, DrawingError::not_found(text)))?;
        let g = if is_group(sheet, id) { group_object(sheet, id) } else { None };
        let Some(g) = g else { return Err(fail(CMD, DrawingError::unsupported("kind", format!("object {id} is not a group")))) };
        members.extend(g.members.unwrap_or_default());
        keys.push(id);
    }
    edit(s, |cx| {
        let sheet = cx.sheet_mut(sheet_index)?;
        for sh in &mut sheet.shapes {
            sh.groups.retain(|k| !keys.contains(k));
        }
        Ok(())
    })?;
    s.selected_shape = None;
    Ok(json!({ "ids": members }))
}

/// `drawing.arrange` (`KitDrawing 1.4`, DR21), one undo step. A sheet keeps its charts above
/// its pictures and those above its shapes (as it draws and saves them), so each moves among its own
/// kind: Bring to Front puts a shape over the other shapes, under the pictures and the charts.
fn arrange(s: &mut Session, p: &Json) -> Result<Json> {
    let to = stacked(&s.doc()?.wb, p)?;
    if !to.moved {
        return Ok(json!({}));
    }
    edit(s, |cx| {
        let sheet = cx.sheet_mut(to.sheet)?;
        let rank = |order: &[u32], id: u32| order.iter().position(|x| *x == id).unwrap_or(usize::MAX);
        sheet.shapes.sort_by_key(|sh| rank(&to.shapes, sh.groups.first().copied().filter(|key| to.shapes.contains(key)).unwrap_or(sh.id)));
        sheet.images.sort_by_key(|image| rank(&to.pictures, image.id));
        sheet.charts.sort_by_key(|c| rank(&to.charts, c.id));
        Ok(())
    })?;
    Ok(json!({}))
}

/// A sheet's objects by id from back to front as `drawing.arrange` is to leave them: its shapes, its pictures, which
/// stay above the shapes, and its charts, which stay above both.
struct Stacked {
    sheet: usize,
    shapes: Vec<u32>,
    pictures: Vec<u32>,
    charts: Vec<u32>,
    moved: bool,
}

/// Works out what `drawing.arrange` does, or why it is refused, and changes nothing. A group moves as one, and is
/// passed as one; named by its own id, a shape in a group moves among all the shapes.
fn stacked(wb: &Workbook, p: &Json) -> Result<Stacked> {
    const CMD: &str = "drawing.arrange";
    let (named, order) = kition_office_core::arrange::Order::parse(p).map_err(|e| fail(CMD, e))?;
    let index = sheet_of_ids(CMD, wb, &named)?;
    let sheet = wb.sheet(index).ok_or(EngineError::NoDocument)?;
    if sheet.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let members = sheet.shapes.iter().any(|sh| !sh.groups.is_empty() && named.iter().any(|id| *id == sh.id.to_string()));
    let mut shapes: Vec<u32> = Vec::new();
    for sh in &sheet.shapes {
        let one = if members { sh.id } else { sh.groups.first().copied().unwrap_or(sh.id) };
        if !shapes.contains(&one) {
            shapes.push(one);
        }
    }
    let pictures: Vec<u32> = sheet.images.iter().map(|image| image.id).collect();
    let charts: Vec<u32> = sheet.charts.iter().map(|c| c.id).collect();
    let has = |stack: &[u32], id: &str| stack.iter().any(|one| one.to_string() == id);
    if let Some(id) = named.iter().find(|id| !has(&shapes, id) && !has(&pictures, id) && !has(&charts, id)) {
        let why = format!(
            "object {id} is a group: name groups, and shapes that are in a group, in calls of their own; a group in another group keeps its place"
        );
        return Err(fail(CMD, DrawingError::unsupported("ids", why)));
    }
    let moved = |stack: &[u32]| -> Result<Vec<u32>> {
        let ids: Vec<String> = named.iter().filter(|id| has(stack, id)).cloned().collect();
        if ids.is_empty() {
            return Ok(stack.to_vec());
        }
        let stack: Vec<String> = stack.iter().map(u32::to_string).collect();
        let to = kition_office_core::arrange::arrange(&stack, &ids, order).map_err(|e| fail(CMD, e))?;
        Ok(to.iter().filter_map(|id| id.parse().ok()).collect())
    };
    let to = Stacked { sheet: index, shapes: moved(&shapes)?, pictures: moved(&pictures)?, charts: moved(&charts)?, moved: false };
    let changed = to.shapes != shapes || to.pictures != pictures || to.charts != charts;
    Ok(Stacked { moved: changed, ..to })
}

/// A new shape's `fill` and `stroke`, given as `drawing.insert` takes them (a fill `{"color":
/// {"rgb": "#RRGGBB"}}` or `{"none": true}`, a stroke `{"color": {…}, "width": 2}`), written onto
/// `sh` of `sheet` as `drawing.format` writes them; `command` names the command in an error.
pub(crate) fn format_new(sheet: &Sheet, sh: &mut Shape, command: &str, p: &Json) -> Result<()> {
    let look: serde_json::Map<String, Json> = ["fill", "stroke"].iter().filter_map(|k| Some(((*k).to_owned(), p.get(*k)?.clone()))).collect();
    if look.is_empty() {
        return Ok(());
    }
    let mut params = look;
    params.insert("ids".into(), json!([sh.id.to_string()]));
    let op = DrawingOp::parse("drawing.format", &Json::Object(params)).map_err(|e| fail(command, e))?;
    let before = to_drawing(sheet, sh);
    let after = lengths::applied(&op, &before).map_err(|e| fail(command, e))?;
    write_back(sheet, sh, &before, &after).map_err(|e| fail(command, e))
}

/// A new shape's pen: the theme's first accent, a quarter darker.
pub(crate) fn accent_pen() -> stored::Color {
    stored::Color::theme(SchemeSlot::Accent1).with(ColorMod::LumMod(75_000))
}

/// A Sheet shape, described (`KitDrawing` DR1): its frame from its anchor, in the engine's pixels
/// (a command answers it in points, [`lengths::object_in_points`]), and its stored geometry, fill,
/// pen and effects as the shared conversions describe them, so the description is a subset of what
/// is stored, member for member. An icon is a shape whose text is its name, as its file has it.
pub fn to_drawing(sheet: &Sheet, sh: &Shape) -> DrawingObject {
    let a = &sh.anchor;
    let (x, y, w, h) = (
        sheet.col_left(a.cell.col) + f64::from(a.dx),
        sheet.row_top(a.cell.row) + f64::from(a.dy),
        f64::from(a.width.max(0.0)),
        f64::from(a.height.max(0.0)),
    );
    let mut placement = dm::Placement { kind: dm::PlacementKind::Cell, ..Default::default() };
    placement.extra.insert("mode".into(), json!(mode_name(a.mode)));
    placement.extra.insert("cell".into(), json!(a.cell.to_string()));
    if sh.kind == ShapeKind::Ink {
        return DrawingObject {
            id: sh.id.to_string(),
            kind: dm::ObjectKind::Ink,
            frame: Xfrm::new(x, y, w, h),
            placement,
            ink: Some(super::ink::strokes_of(sheet, sh)),
            ..Default::default()
        };
    }
    let frame = Xfrm { x, y, width: w, height: h, rotation: sh.rotation.rem_euclid(360.0), flip_h: sh.flip_h, flip_v: sh.flip_v };
    let text_box = sh.kind == ShapeKind::TextBox;
    DrawingObject {
        id: sh.id.to_string(),
        kind: if text_box { dm::ObjectKind::TextBox } else { dm::ObjectKind::Shape },
        frame,
        placement,
        geometry: dm::Geometry::from(&sh.geometry),
        fill: dm::Fill::try_from(&sh.fill).ok(),
        stroke: if sh.stroke.is_empty() { None } else { dm::Stroke::try_from(&sh.stroke).ok() },
        text: Some(rich_text(sh)),
        chart: None,
        picture: None,
        table: None,
        ink: None,
        members: None,
        effects: dm::Effects::try_from(&sh.effects).ok().filter(|e| !e.is_empty()),
        connection: sh.connection.as_ref().map(|c| kition_office_core::connect::Connection {
            start: c.start.map(|e| kition_office_core::connect::End { id: e.id.to_string(), site: e.site as usize }),
            end: c.end.map(|e| kition_office_core::connect::End { id: e.id.to_string(), site: e.site as usize }),
        }),
    }
}

/// A picture changed from `before` to `after` (both as [`picture_object`] describes it): it moves
/// and resizes, and its alternative text changes; it does not turn or flip, and has no fill, pen,
/// geometry or text of its own.
fn picture_back(
    sheet: &Sheet,
    anchor: &mut Anchor,
    alt: &mut String,
    before: &DrawingObject,
    after: &DrawingObject,
) -> std::result::Result<(), DrawingError> {
    let (a, b) = (&after.frame, &before.frame);
    if (a.rotation, a.flip_h, a.flip_v) != (b.rotation, b.flip_h, b.flip_v) {
        return Err(DrawingError::unsupported("frame.rotation", "a picture on a sheet moves and resizes; it does not turn or flip"));
    }
    let (was, now) = (before.picture.clone().unwrap_or_default(), after.picture.clone().unwrap_or_default());
    if now.media != was.media || now.path.is_some() {
        return Err(DrawingError::unsupported("picture.media", "a picture keeps its image: insert another one and delete this"));
    }
    let look = DrawingObject { frame: before.frame, picture: before.picture.clone(), placement: before.placement.clone(), ..after.clone() };
    if look != *before {
        return Err(DrawingError::unsupported("kind", "a picture has no fill, pen, geometry, effects or text of its own"));
    }
    if after.placement != before.placement {
        if after.placement.kind != dm::PlacementKind::Cell {
            return Err(DrawingError::unsupported("placement.kind", "objects on a sheet are anchored to cells"));
        }
        if let Some(mode) = after.placement.extra.get("mode").and_then(Json::as_str) {
            anchor.mode = anchor_mode(mode).ok_or_else(|| DrawingError::invalid("mode is moveAndSize, moveOnly or absolute"))?;
        }
    }
    if a != b {
        lengths::check_frame(a)?;
        *anchor = lengths::moved(sheet, *anchor, b, a);
    }
    if now.description != was.description {
        *alt = now.description.unwrap_or_default();
    }
    Ok(())
}

/// Connectors glued to shapes on `sheet` moved to their ends' sites (`KitDrawing 1.4`, DR25):
/// after anything that moves a shape, in the same change. An end whose shape is gone stays where
/// it is, free.
pub fn reroute_connectors(sheet: &mut Sheet) {
    if !sheet.shapes.iter().any(|sh| sh.connection.is_some()) {
        return;
    }
    let objects: Vec<DrawingObject> = sheet.shapes.iter().map(|sh| to_drawing(sheet, sh)).collect();
    let mut moves = Vec::new();
    for (i, sh) in sheet.shapes.iter().enumerate() {
        if sh.connection.is_none() {
            continue;
        }
        let conn = objects[i].connection.clone().unwrap_or_default();
        if let Some(f) = kition_office_core::connect::reroute(&objects[i], &conn, &objects)
            && f != objects[i].frame
        {
            let mut shape = sh.clone();
            let after = DrawingObject { frame: f, ..objects[i].clone() };
            if write_back(sheet, &mut shape, &objects[i], &after).is_ok() {
                moves.push((i, shape));
            }
        }
    }
    for (i, shape) in moves {
        if let Some(slot) = sheet.shapes.get_mut(i) {
            *slot = shape;
        }
    }
}

/// A shape's text as the shared description's (DR8), through the shared conversion from the
/// stored text (`stored::TextBody` to `model::TextBody`): an anchor or a paragraph's alignment the
/// text leaves out is described as the one it is drawn with, DrawingML's top and left; a warp that
/// draws nothing (`textNoShape`, `textPlain`) is left out.
fn rich_text(sh: &Shape) -> dm::TextBody {
    let mut body = sh.text.clone();
    body.vertical_align = body.vertical_align.or(Some(stored::VerticalAlign::Top));
    for p in &mut body.paragraphs {
        p.props.align = p.props.align.or(Some(stored::Align::Left));
    }
    body.warp = body.warp.filter(|w| kition_office_core::warp::is_warp(&w.preset) && w.preset != "textPlain");
    dm::TextBody::try_from(&body).unwrap_or_else(|_| dm::TextBody { warp: body.warp.clone(), ..dm::TextBody::plain(&body.text()) })
}

/// A failed conversion from the description, as a command's error on `property`.
fn unsupported(property: &str) -> impl Fn(ConvertError) -> DrawingError + '_ {
    move |e| DrawingError::unsupported(property, e.0)
}

pub(super) fn mode_name(m: AnchorMode) -> &'static str {
    match m {
        AnchorMode::MoveAndSize => "moveAndSize",
        AnchorMode::MoveOnly => "moveOnly",
        AnchorMode::Absolute => "absolute",
    }
}

pub(super) fn anchor_mode(name: &str) -> Option<AnchorMode> {
    match name {
        "moveAndSize" => Some(AnchorMode::MoveAndSize),
        "moveOnly" => Some(AnchorMode::MoveOnly),
        "absolute" => Some(AnchorMode::Absolute),
        _ => None,
    }
}

/// A cell colour described: `None` for automatic. (A chart's colours are the shared stored
/// colour; this pair stays to check a cell colour's tint reads back through the description.)
#[cfg(test)]
pub(super) fn cell_color(c: kition_sheet_model::Color) -> Option<dm::Color> {
    stored::described_colour(&c.stored()?).ok()
}

/// A described colour as a cell colour: an RGB value or a theme slot with no transform, `luminanceMultiply`,
/// or `luminanceMultiply` and `luminanceOffset` making a tint, opaque.
#[cfg(test)]
pub(super) fn cell_color_back(c: &dm::Color) -> std::result::Result<kition_sheet_model::Color, DrawingError> {
    let stored = stored::stored_colour(c).map_err(unsupported("color"))?;
    kition_sheet_model::Color::from_stored(&stored).ok_or_else(|| {
        DrawingError::unsupported(
            "color.mods",
            "a chart colour is opaque RGB, or a theme colour with at most a tint (luminanceMultiply, luminanceOffset)",
        )
    })
}

/// Writes the members that differ between `before` and `after` into `sh`.
fn write_back(sheet: &Sheet, sh: &mut Shape, before: &DrawingObject, after: &DrawingObject) -> std::result::Result<(), DrawingError> {
    // Ink moves; its points are its own, so it neither resizes nor turns, and its look is its pen's.
    if sh.kind == ShapeKind::Ink {
        let (a, b) = (&after.frame, &before.frame);
        if (a.width, a.height, a.rotation, a.flip_h, a.flip_v) != (b.width, b.height, b.rotation, b.flip_h, b.flip_v) {
            return Err(DrawingError::unsupported("frame", "ink moves; it does not resize or turn: delete it and draw it again with drawing.ink"));
        }
        for (property, changed) in [
            ("fill", after.fill != before.fill),
            ("stroke", after.stroke != before.stroke),
            ("geometry", after.geometry != before.geometry),
            ("text", after.text != before.text),
        ] {
            if changed {
                return Err(DrawingError::unsupported(property, "ink keeps its pen's look: delete it and draw it again with drawing.ink"));
            }
        }
    }
    // A connector's glued ends (`drawing.reconnect`): to shapes on the sheet.
    if after.connection != before.connection {
        let end = |e: &Option<kition_office_core::connect::End>| -> std::result::Result<Option<kition_sheet_model::ConnectionEnd>, DrawingError> {
            let Some(e) = e else { return Ok(None) };
            let id = e.id.parse::<u32>().ok().filter(|id| sheet.shapes.iter().any(|s| s.id == *id)).ok_or_else(|| DrawingError::not_found(&e.id))?;
            Ok(Some(kition_sheet_model::ConnectionEnd { id, site: u32::try_from(e.site).unwrap_or(0) }))
        };
        let c = after.connection.clone().unwrap_or_default();
        let (start, end) = (end(&c.start)?, end(&c.end)?);
        sh.connection = (start.is_some() || end.is_some()).then_some(kition_sheet_model::ShapeConnection { start, end });
    }
    if after.frame != before.frame {
        let f = &after.frame;
        lengths::check_frame(f)?;
        sh.anchor = lengths::moved(sheet, sh.anchor, &before.frame, f);
        sh.rotation = quant::angle(f.rotation);
        sh.flip_h = f.flip_h;
        sh.flip_v = f.flip_v;
    }
    if after.placement != before.placement
        && let Some(mode) = after.placement.extra.get("mode").and_then(Json::as_str)
    {
        sh.anchor.mode = anchor_mode(mode).ok_or_else(|| DrawingError::invalid("mode is moveAndSize, moveOnly or absolute"))?;
    }
    if after.geometry != before.geometry {
        sh.geometry = Geom::from(&after.geometry);
        sh.adjust_kept.clear();
    }
    if after.effects != before.effects {
        let e = stored::Effects::try_from(&after.effects.clone().unwrap_or_default()).map_err(unsupported("effects"))?;
        // On the file's grid; what the description does not hold of a shadow (its scale, skew,
        // alignment) stays, and a new one is centred and does not turn with the shape.
        sh.effects.shadow = e.shadow.map(|new| {
            let like = sh.effects.shadow.clone().unwrap_or_else(|| stored::Shadow {
                align: Some(RectAlign::Center),
                rotate_with_shape: false,
                ..new.clone()
            });
            stored::Shadow {
                color: new.color,
                blur: quant::extent(new.blur),
                distance: quant::extent(new.distance),
                angle: quant::angle(new.angle),
                ..like
            }
        });
        sh.effects.glow = e.glow.map(|g| stored::Glow { size: quant::extent(g.size), ..g });
    }
    if after.fill != before.fill {
        sh.fill = match &after.fill {
            None => Fill::None,
            Some(f) => on_grid(Fill::try_from(f).map_err(unsupported("fill"))?),
        };
        sh.gradient_kept = None;
    }
    if after.stroke != before.stroke
        && let Some(st) = &after.stroke
    {
        let pen = Line::try_from(st).map_err(unsupported("stroke"))?;
        if st.none {
            sh.stroke.fill = Some(Fill::None);
        } else {
            match pen.fill {
                Some(f) => sh.stroke.fill = Some(f),
                // A pen without a colour on a shape without one takes a new shape's.
                None if sh.stroke.fill.as_ref().is_none_or(Fill::is_none) => sh.stroke.fill = Some(Fill::Solid(accent_pen())),
                None => {}
            }
            if let Some(w) = pen.width {
                sh.stroke.width = Some(quant::extent(w));
            }
            if pen.dash.is_some() {
                sh.stroke.dash = pen.dash;
            }
        }
        sh.stroke_gradient_kept = None;
    }
    if after.text != before.text
        && let Some(t) = &after.text
    {
        if let Some(w) = &t.warp
            && !kition_office_core::warp::is_warp(&w.preset)
        {
            return Err(DrawingError::unsupported("warp", format!("no text warp `{}`", w.preset)));
        }
        if t.text().chars().nth(MAX_TEXT).is_some() {
            return Err(DrawingError::invalid("text is longer than 32,767 characters"));
        }
        // A shape without text starts from the kit's look (`Shape::kit_text`).
        let text = text_back(&sh.kit_text(), before.text.as_ref(), t)?;
        if text != sh.text {
            sh.text = text;
            sh.text_kept = None;
        }
    }
    Ok(())
}

/// Whether a described text sets no look: paragraphs and runs without any member but their runs
/// and text.
fn is_plain(t: &dm::TextBody) -> bool {
    t.paragraphs.iter().all(|p| {
        *p == dm::Paragraph { runs: p.runs.clone(), ..dm::Paragraph::default() }
            && p.runs.iter().all(|r| *r == dm::Run { text: r.text.clone(), ..dm::Run::default() })
    })
}

/// The stored text after a described text changed from `before` (`None`: the shape had none
/// described) to `after`, starting from `stored`: only what changed is written, so what the
/// description does not hold (spacing, bullets, a run's language…) stays.
/// - its layout (anchor, insets, wrap, autofit) and warp, each when changed;
/// - plain text (no alignment, no run properties) is put into the stored paragraphs: the
///   characters kept keep their looks (`shape_text::retext`);
/// - paragraphs with the same runs as before take the paragraph and run members that changed;
/// - other paragraphs replace the stored ones, through the shared conversion, sizes on the file's
///   grid.
fn text_back(stored: &stored::TextBody, before: Option<&dm::TextBody>, after: &dm::TextBody) -> std::result::Result<stored::TextBody, DrawingError> {
    let was = before.cloned().unwrap_or_default();
    let mut body = stored.clone();
    if (&after.vertical_align, &after.insets, &after.wrap, &after.autofit) != (&was.vertical_align, &was.insets, &was.wrap, &was.autofit) {
        let frame = stored::TextBody::try_from(&dm::TextBody { paragraphs: Vec::new(), ..after.clone() }).map_err(unsupported("text"))?;
        body.vertical_align = frame.vertical_align;
        body.insets = frame.insets.map(|v| v.map(quant::length));
        body.wrap = frame.wrap;
        // A shrink keeps its last scale while it still shrinks.
        if !(matches!(frame.autofit, Some(stored::Autofit::Shrink { .. })) && matches!(body.autofit, Some(stored::Autofit::Shrink { .. }))) {
            body.autofit = frame.autofit;
        }
    }
    // Its direction and columns, each when changed, as drawing.describe reads them.
    if after.text_direction != was.text_direction {
        body.direction = after.text_direction;
    }
    if (after.columns, after.column_spacing) != (was.columns, was.column_spacing) {
        body.columns = after.columns;
        body.column_spacing = after.column_spacing.map(quant::length);
    }
    if after.warp != was.warp {
        body.warp.clone_from(&after.warp);
    }
    if after.paragraphs == was.paragraphs {
        return Ok(body);
    }
    if is_plain(after) {
        return Ok(kition_sheet_model::shape_text::retext(&body, &after.text()));
    }
    let same_runs = |a: &dm::Paragraph, b: &dm::Paragraph| a.runs.len() == b.runs.len() && a.runs.iter().zip(&b.runs).all(|(x, y)| x.text == y.text);
    let described =
        stored::TextBody::try_from(&dm::TextBody { paragraphs: after.paragraphs.clone(), ..dm::TextBody::default() }).map_err(unsupported("text"))?;
    let aligned = after.paragraphs.len() == was.paragraphs.len()
        && after.paragraphs.len() == body.paragraphs.len()
        && after.paragraphs.iter().zip(&was.paragraphs).all(|(a, b)| same_runs(a, b))
        && was.paragraphs.iter().zip(&body.paragraphs).all(|(w, p)| w.runs.len() == p.runs.len());
    if !aligned {
        body.paragraphs = described.paragraphs;
        for r in body.paragraphs.iter_mut().flat_map(|p| p.runs.iter_mut()) {
            r.props.font_size = r.props.font_size.map(quant::text_points);
        }
        kition_sheet_model::shape_text::normalize(&mut body);
        return Ok(body);
    }
    for (((a, w), d), p) in after.paragraphs.iter().zip(&was.paragraphs).zip(&described.paragraphs).zip(body.paragraphs.iter_mut()) {
        // The alignment, its last line and its means are written together, as they are inherited.
        if (a.align, a.align_last, a.justify_by) != (w.align, w.align_last, w.justify_by) {
            (p.props.align, p.props.align_last, p.props.justify_by) = (d.props.align, d.props.align_last, d.props.justify_by);
        }
        // The paragraph's other members, each when changed.
        if (a.indent_left, a.indent_right, a.indent_first_line) != (w.indent_left, w.indent_right, w.indent_first_line) {
            (p.props.margin_left, p.props.margin_right, p.props.indent) = (d.props.margin_left, d.props.margin_right, d.props.indent);
        }
        if (a.line_spacing, a.space_before, a.space_after) != (w.line_spacing, w.space_before, w.space_after) {
            (p.props.line_spacing, p.props.space_before, p.props.space_after) = (d.props.line_spacing, d.props.space_before, d.props.space_after);
        }
        if (&a.bullet, &a.bullet_color, a.bullet_size) != (&w.bullet, &w.bullet_color, w.bullet_size) {
            p.props.bullet.clone_from(&d.props.bullet);
            p.props.bullet_color.clone_from(&d.props.bullet_color);
            p.props.bullet_size = d.props.bullet_size;
        }
        if a.right_to_left != w.right_to_left {
            p.props.rtl = d.props.rtl;
        }
        if a.level.is_some() && a.level != w.level {
            p.level = d.level;
        }
        for (((ar, wr), dr), pr) in a.runs.iter().zip(&w.runs).zip(&d.runs).zip(p.runs.iter_mut()) {
            let (to, from) = (&mut pr.props, &dr.props);
            // Each script's font: a family or a theme font (`themeFont…`), stored as one member.
            if (&ar.font_family, ar.theme_font) != (&wr.font_family, wr.theme_font) {
                to.font_family.clone_from(&from.font_family);
            }
            if (&ar.font_family_east_asian, ar.theme_font_east_asian) != (&wr.font_family_east_asian, wr.theme_font_east_asian) {
                to.font_family_east_asian.clone_from(&from.font_family_east_asian);
            }
            if (&ar.font_family_complex_script, ar.theme_font_complex_script) != (&wr.font_family_complex_script, wr.theme_font_complex_script) {
                to.font_family_complex_script.clone_from(&from.font_family_complex_script);
            }
            if ar.font_size != wr.font_size {
                to.font_size = from.font_size.map(quant::text_points);
            }
            if ar.bold != wr.bold {
                to.bold = from.bold;
            }
            if ar.italic != wr.italic {
                to.italic = from.italic;
            }
            if ar.underline != wr.underline {
                to.underline = from.underline;
            }
            if ar.color != wr.color {
                to.fill.clone_from(&from.fill);
            }
            if ar.strikethrough != wr.strikethrough {
                to.strikethrough = from.strikethrough;
            }
            if ar.baseline != wr.baseline {
                to.baseline = from.baseline;
            }
            if ar.highlight != wr.highlight {
                to.highlight.clone_from(&from.highlight);
            }
            if ar.caps != wr.caps {
                to.caps = from.caps;
            }
            if ar.spacing != wr.spacing {
                to.spacing = from.spacing;
            }
            if ar.stroke != wr.stroke {
                to.stroke.clone_from(&from.stroke);
            }
            if ar.effects != wr.effects {
                to.effects.clone_from(&from.effects);
            }
            if ar.link != wr.link {
                to.link.clone_from(&from.link);
            }
        }
    }
    kition_sheet_model::shape_text::normalize(&mut body);
    Ok(body)
}

/// A fill given by a command on the file's grid: a gradient's stops at whole 1/100,000 of its
/// length and its angle at whole 1/60,000 degree.
fn on_grid(f: Fill) -> Fill {
    match f {
        Fill::Gradient(mut g) => {
            for stop in &mut g.stops {
                stop.pos = quant::fraction(stop.pos);
            }
            g.angle = quant::angle(g.angle);
            Fill::Gradient(g)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let mut s = Session::new();
        s.new_workbook();
        s
    }

    fn obj(s: &mut Session, id: &str) -> DrawingObject {
        let d = s.execute("drawing.describe", json!({ "ids": [id] })).unwrap();
        serde_json::from_value(d["objects"][0].clone()).unwrap()
    }

    /// A picture is a drawing object: described as the shared picture object (`media`,
    /// `description`, frame); inserted again as described, it reads the same; it moves, resizes,
    /// takes a new description and is deleted through drawing.*.
    #[test]
    fn a_picture_describes_by_its_media_inserts_as_described_and_changes_through_drawing() {
        let mut s = session();
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFklEQVR4nGP4z8DAwMDAxMDAwMDAAAANHQEDasKb6QAAAABJRU5ErkJggg==";
        let made = s.execute("image.insert", json!({ "base64": png, "at": "B3", "altText": "Logo", "width": 40, "height": 30 })).unwrap();
        let id = made["id"].as_u64().unwrap().to_string();
        let describe = |s: &mut Session, id: &str| s.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0].clone();
        let read = describe(&mut s, &id);
        assert_eq!(read["kind"], "picture", "{read}");
        assert!(read["picture"]["media"].as_str().is_some_and(|media| media.starts_with("kition-asset:")), "{read}");
        assert_eq!(read["picture"]["description"], "Logo");
        assert!(read["picture"].get("path").is_none());
        let all = s.execute("drawing.describe", json!({})).unwrap();
        assert!(all["objects"].as_array().unwrap().iter().any(|o| o["id"] == json!(id)), "every object on the sheet lists the picture: {all}");

        let mut given = read.clone();
        given.as_object_mut().unwrap().remove("id");
        let copy = s.execute("drawing.insert", given).unwrap()["id"].as_str().unwrap().to_owned();
        assert_ne!(copy, id);
        let mut again = describe(&mut s, &copy);
        again["id"] = read["id"].clone();
        assert_eq!(again, read, "inserted as described, the picture reads the same");
        assert_eq!(s.doc().unwrap().wb.active().unwrap().images.len(), 2);

        let missing = s.execute("drawing.insert", json!({ "kind": "picture", "picture": { "media": "kition-asset:0000" } })).unwrap_err();
        assert!(missing.to_string().contains("no picture"), "{missing}");

        s.execute("drawing.transform", json!({ "ids": [copy], "frame": { "x": 200, "y": 100, "width": 80, "height": 60 } })).unwrap();
        s.execute("drawing.format", json!({ "ids": [copy], "picture": { "description": "Moved logo" } })).unwrap();
        let moved = describe(&mut s, &copy);
        assert_eq!((moved["frame"]["x"].as_f64(), moved["frame"]["width"].as_f64()), (Some(200.0), Some(80.0)), "{moved}");
        assert_eq!(moved["picture"]["description"], "Moved logo");
        assert_eq!(moved["picture"]["media"], read["picture"]["media"]);
        let turned = s.execute("drawing.transform", json!({ "ids": [copy], "rotateBy": 15 })).unwrap_err();
        assert!(turned.to_string().contains("does not turn"), "{turned}");

        s.execute("drawing.delete", json!({ "ids": [copy] })).unwrap();
        assert_eq!(s.doc().unwrap().wb.active().unwrap().images.len(), 1);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.doc().unwrap().wb.active().unwrap().images.len(), 2);
    }

    /// A shape as drawing.describe reads it goes back unchanged: its members given to
    /// drawing.insert make a shape that reads the same, and given back to the shape itself
    /// (drawing.transform, drawing.format, drawing.text) leave it as it was.
    #[test]
    fn a_described_shape_writes_back_as_it_reads() {
        const MEMBERS: [&str; 7] = ["kind", "frame", "geometry", "fill", "stroke", "effects", "text"];
        let mut s = session();
        let describe = |s: &mut Session, id: &str| s.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0].clone();
        let made = s.execute(
            "drawing.insert",
            json!({ "geometry": { "preset": "roundRect" }, "frame": { "x": 120, "y": 40, "width": 150, "height": 60 }, "text": "Q4" }),
        );
        let id = made.unwrap()["id"].as_str().unwrap().to_string();
        s.execute("drawing.transform", json!({ "ids": [id], "rotateBy": 30 })).unwrap();
        s.execute("drawing.format", json!({ "ids": [id], "fill": { "color": { "rgb": "#C00000" } } })).unwrap();
        let read = describe(&mut s, &id);
        assert_eq!(read["frame"]["rotation"], json!(30.0), "{read}");

        let mut given = json!({});
        for member in MEMBERS {
            if !read[member].is_null() {
                given[member] = read[member].clone();
            }
        }
        let copy = s.execute("drawing.insert", given).unwrap()["id"].as_str().unwrap().to_string();
        let again = describe(&mut s, &copy);
        for member in MEMBERS {
            assert_eq!(again[member], read[member], "drawing.insert took `{member}` as drawing.describe read it");
        }

        s.execute("drawing.transform", json!({ "ids": [id], "frame": read["frame"] })).unwrap();
        s.execute("drawing.format", json!({ "ids": [id], "geometry": read["geometry"], "fill": read["fill"], "stroke": read["stroke"] })).unwrap();
        s.execute("drawing.text", json!({ "ids": [id], "text": read["text"] })).unwrap();
        assert_eq!(describe(&mut s, &id), read, "written back, the shape reads the same");
    }

    #[test]
    fn a_new_shape_has_white_text_and_a_text_box_black() {
        let mut s = session();
        s.execute("drawing.insert", json!({ "text": "Shape" })).unwrap();
        s.execute("drawing.insert", json!({ "kind": "textBox", "text": "Box", "frame": { "x": 300, "y": 40, "width": 120, "height": 40 } })).unwrap();
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "d.xlsx", "base64": b64})).unwrap();
        let shapes = &back.doc().unwrap().wb.sheet(0).unwrap().shapes;
        let colors: Vec<stored::Color> = shapes.iter().map(|sh| crate::shape_text::shape_text(sh).paras[0].runs[0].color.clone()).collect();
        assert_eq!(colors, [stored::Color::theme(SchemeSlot::Light1), stored::Color::rgb(stored::Rgb(0, 0, 0))]);
    }

    #[test]
    fn a_shape_made_by_command_stores_its_middle_and_centre_and_keeps_them_reopened() {
        let mut s = session();
        let id: u32 = s.execute("drawing.insert", json!({ "text": "Mid" })).unwrap()["id"].as_str().unwrap().parse().unwrap();
        let box_id: u32 = s.execute("drawing.insert", json!({ "kind": "textBox", "text": "Top" })).unwrap()["id"].as_str().unwrap().parse().unwrap();
        let check = |s: &Session| {
            let shapes = &s.doc().unwrap().wb.sheet(0).unwrap().shapes;
            let shape = shapes.iter().find(|sh| sh.id == id).unwrap();
            assert_eq!(
                (shape.text.vertical_align, shape.text.paragraphs[0].props.align),
                (Some(stored::VerticalAlign::Center), Some(stored::Align::Center))
            );
            let drawn = crate::shape_text::shape_text(shape);
            assert_eq!((drawn.anchor, drawn.paras[0].align), (crate::shape_text::TextPlace::Middle, crate::shape_text::TextPlace::Middle));
            // A text box stores none: DrawingML's top left.
            let text_box = shapes.iter().find(|sh| sh.id == box_id).unwrap();
            assert_eq!((text_box.text.vertical_align, text_box.text.paragraphs[0].props.align), (None, None));
            let drawn = crate::shape_text::shape_text(text_box);
            assert_eq!((drawn.anchor, drawn.paras[0].align), (crate::shape_text::TextPlace::Start, crate::shape_text::TextPlace::Start));
        };
        check(&s);
        let o = obj(&mut s, &id.to_string());
        let t = o.text.unwrap();
        assert_eq!((t.vertical_align, t.paragraphs[0].align), (dm::VerticalAlign::Center, Some(dm::Align::Center)));
        let t = obj(&mut s, &box_id.to_string()).text.unwrap();
        assert_eq!((t.vertical_align, t.paragraphs[0].align), (dm::VerticalAlign::Top, Some(dm::Align::Left)), "described as drawn");
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "m.xlsx", "base64": b64})).unwrap();
        check(&back);
    }

    #[test]
    fn insert_edit_undo_and_reopen_as_xlsx() {
        let mut s = session();
        let id = s
            .execute("drawing.insert", json!({ "geometry": { "preset": "ellipse" }, "frame": { "x": 100, "y": 50, "width": 120, "height": 60 }, "fill": { "color": { "rgb": "#5645D4" } }, "stroke": { "color": { "theme": "accent2" }, "width": 2 }, "text": "Q3" }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let o = obj(&mut s, &id);
        assert_eq!((o.frame.x, o.frame.y, o.frame.width), (100.0, 50.0, 120.0));
        assert_eq!(o.geometry, dm::Geometry::preset("ellipse"));
        assert_eq!(o.fill, Some(dm::Fill::Solid(dm::Color::rgb(stored::Rgb(0x56, 0x45, 0xD4)))));
        assert_eq!(o.placement.kind, dm::PlacementKind::Cell);
        // Left out, the fill and pen are a new shape's: the theme's accent.
        let plain = s.execute("drawing.insert", json!({})).unwrap()["id"].as_str().unwrap().to_string();
        let p = obj(&mut s, &plain);
        assert_eq!(p.fill, Some(dm::Fill::Solid(dm::Color::theme(SchemeSlot::Accent1))));
        assert!(!p.stroke.unwrap().none);
        s.execute("drawing.delete", json!({ "ids": [plain] })).unwrap();

        s.execute("drawing.transform", json!({ "ids": [id], "dx": 30, "dy": 10, "rotateBy": 45 })).unwrap();
        s.execute(
            "drawing.format",
            json!({ "ids": [id], "fill": { "color": { "theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}] } }, "geometry": { "preset": "star5" } }),
        )
        .unwrap();
        s.execute("drawing.text", json!({ "ids": [id], "text": "Q4" })).unwrap();
        let o = obj(&mut s, &id);
        assert!((o.frame.x - 130.0).abs() < 1e-3 && (o.frame.y - 60.0).abs() < 1e-3 && (o.frame.rotation - 45.0).abs() < 1e-9, "{:?}", o.frame);
        assert_eq!(o.geometry, dm::Geometry::preset("star5"));
        assert_eq!(o.fill, Some(dm::Fill::Solid(dm::Color { mods: vec![ColorMod::LumMod(75_000)], ..dm::Color::theme(SchemeSlot::Accent1) })));
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(obj(&mut s, &id).text.unwrap().text(), "Q3");
        s.execute("edit.redo", json!({})).unwrap();

        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "d.xlsx", "base64": b64})).unwrap();
        let o = obj(&mut back, &id);
        assert!((o.frame.x - 130.0).abs() < 0.1 && (o.frame.rotation - 45.0).abs() < 1e-6, "{:?}", o.frame);
        assert_eq!(o.geometry, dm::Geometry::preset("star5"));
        assert_eq!(o.text.unwrap().text(), "Q4");
        back.execute("drawing.format", json!({ "ids": [id], "stroke": { "none": true } })).unwrap();
        assert!(obj(&mut back, &id).stroke.unwrap().none);
    }

    #[test]
    fn charts_show_their_cells_change_by_property_undo_and_reopen_as_xlsx() {
        let mut s = session();
        // The chart's cells, and cells next to them it does not show.
        for (cell, input) in [
            ("A1", ""),
            ("B1", "East"),
            ("C1", "West"),
            ("A2", "Q1"),
            ("B2", "10"),
            ("C2", "4"),
            ("A3", "Q2"),
            ("B3", "20"),
            ("C3", "6"),
            ("A4", "Q3"),
            ("B4", "99"),
            ("D1", "North"),
            ("D2", "7"),
        ] {
            s.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
        }
        let id = s
            .execute("drawing.insert", json!({ "kind": "chart", "range": "A1:C3", "chart": { "kind": "line", "title": "Sales", "legend": "top" }, "frame": { "x": 300, "y": 20, "width": 360, "height": 220 } }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let o = obj(&mut s, &id);
        assert_eq!((o.kind, o.frame.x, o.frame.width), (dm::ObjectKind::Chart, 300.0, 360.0));
        let c = o.chart.unwrap();
        assert_eq!(
            (c.kind, c.title.as_deref(), c.legend),
            (kition_office_core::chart::ChartKind::Line, Some("Sales"), Some(kition_office_core::chart::LegendPos::Top))
        );
        assert_eq!(c.categories, ["Q1", "Q2"]);
        assert_eq!((c.series[0].name.as_str(), c.series[0].values.clone()), ("East", vec![Some(10.0), Some(20.0)]));
        // The chart shows the cells: change one, and the description follows.
        s.execute("cell.set", json!({ "cell": "B3", "input": "25" })).unwrap();
        assert_eq!(obj(&mut s, &id).chart.unwrap().series[0].values[1], Some(25.0));

        s.execute("drawing.chart", json!({ "ids": [id], "kind": "column", "labels": { "value": true }, "axes": [{ "id": 2, "title": "USD" }], "series": [{ "name": "East", "values": [10, 25], "color": { "rgb": "#FF0000" } }, { "name": "West", "values": [4, 6] }] })).unwrap();
        let c = obj(&mut s, &id).chart.unwrap();
        assert_eq!((c.kind, c.labels.value, c.y_axis.title.as_deref()), (kition_office_core::chart::ChartKind::Column, true, Some("USD")));
        // The members that stood beside them once are refused, naming where they are now.
        for (old, now) in [("dataLabels", "labels.value"), ("yTitle", "axes")] {
            let e = s.execute("drawing.chart", json!({ "ids": [id], old: true })).unwrap_err();
            assert!(e.to_string().contains(now), "{old}: {e}");
        }
        assert_eq!(c.series[0].color, Some(dm::Color::rgb(stored::Rgb(255, 0, 0))));
        // Its data are the cells': a change to them is refused, and changes nothing.
        let e = s.execute("drawing.chart", json!({ "ids": [id], "title": "No", "categories": ["X", "Y"] })).unwrap_err();
        assert!(e.to_string().contains("unsupported") && e.to_string().contains("chart.categories"), "{e}");
        assert_eq!(obj(&mut s, &id).chart.unwrap().title.as_deref(), Some("Sales"));
        let e = s.execute("drawing.chart", json!({ "ids": [id], "series": [{ "name": "East", "values": [1, 2] }] })).unwrap_err();
        assert!(e.to_string().contains("chart.series"), "{e}");
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(obj(&mut s, &id).chart.unwrap().kind, kition_office_core::chart::ChartKind::Line);
        s.execute("edit.redo", json!({})).unwrap();
        // It moves and resizes; it does not turn.
        s.execute("drawing.transform", json!({ "ids": [id], "dx": 40 })).unwrap();
        assert!((obj(&mut s, &id).frame.x - 340.0).abs() < 0.01);
        assert!(s.execute("drawing.transform", json!({ "ids": [id], "rotateBy": 90 })).unwrap_err().to_string().contains("unsupported"));

        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "c.xlsx", "base64": b64})).unwrap();
        let objects = back.execute("drawing.describe", json!({})).unwrap()["objects"].as_array().unwrap().clone();
        let o: DrawingObject = serde_json::from_value(objects.iter().find(|o| o["kind"] == "chart").unwrap().clone()).unwrap();
        let c = o.chart.unwrap();
        assert_eq!(
            (c.kind, c.labels.value, c.y_axis.title.as_deref(), c.series[0].values.clone()),
            (kition_office_core::chart::ChartKind::Column, true, Some("USD"), vec![Some(10.0), Some(25.0)])
        );
        back.execute("drawing.chart", json!({ "ids": [o.id], "legend": null })).unwrap();
        assert_eq!(obj(&mut back, &o.id).chart.unwrap().legend, None);
        // A series' smoothing is the chart's.
        back.execute("drawing.chart", json!({ "ids": [o.id], "kind": "line", "seriesFormat": [{ "index": 1, "smooth": true }] })).unwrap();
        assert!(obj(&mut back, &o.id).chart.unwrap().series[1].smooth);
        assert!(back.doc().unwrap().wb.sheets[0].charts[0].series[1].smooth);
        // Axes, label positions, line widths and markers, in one step each, undone, and saved.
        back.execute(
            "drawing.chart",
            json!({ "ids": [o.id], "axes": [{ "id": 2, "min": 0, "max": 50, "major": 10, "numberFormat": "0.0" }, { "id": 1, "hidden": true }], "labels": { "position": "bottom" }, "seriesFormat": [{ "index": 0, "marker": "square", "lineWidth": 4 }] }),
        )
        .unwrap();
        let set = |s: &mut Session| obj(s, &o.id).chart.unwrap();
        let c = set(&mut back);
        assert_eq!((c.y_axis.max, c.y_axis.major, c.y_axis.number_format.as_deref(), c.x_axis.hidden), (Some(50.0), Some(10.0), Some("0.0"), true));
        assert_eq!(
            (c.labels.position.as_deref(), c.series[0].marker.as_deref(), c.series[0].line_width),
            (Some("bottom"), Some("square"), Some(4.0))
        );
        back.execute("edit.undo", json!({})).unwrap();
        assert_eq!(set(&mut back).y_axis.max, None);
        back.execute("edit.redo", json!({})).unwrap();
        let b64 = back.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut again = Session::new();
        again.execute("file.open", json!({"name": "c.xlsx", "base64": b64})).unwrap();
        let r = super::objects(&again.doc().unwrap().wb).into_iter().find_map(|o| o.chart).unwrap();
        assert_eq!(
            (r.y_axis, r.x_axis.hidden, r.labels.position, r.series[0].marker.clone()),
            (c.y_axis, true, c.labels.position, c.series[0].marker.clone())
        );
        // A position the type does not take, and bounds on a category axis, are refused.
        for (change, says) in
            [(json!({ "labels": { "position": "outsideEnd" } }), "invalid"), (json!({ "axes": [{ "id": 1, "min": 1 }] }), "unsupported")]
        {
            let mut p = change.clone();
            p["ids"] = json!([o.id]);
            let e = back.execute("drawing.chart", p).unwrap_err();
            assert!(e.to_string().contains(says), "{change}: {e}");
        }
        // A type that does not take the position goes back to its own.
        back.execute("drawing.chart", json!({ "ids": [o.id], "kind": "column" })).unwrap();
        assert_eq!(set(&mut back).labels.position, None);
        back.execute("drawing.delete", json!({ "ids": [o.id] })).unwrap();
        assert!(back.execute("drawing.describe", json!({})).unwrap()["objects"].as_array().unwrap().iter().all(|o| o["kind"] != "chart"));
    }

    #[test]
    fn shapes_and_charts_move_in_their_stacks_in_one_step_and_reopen() {
        let mut s = session();
        let ins = |s: &mut Session, preset: &str, x: f64| -> String {
            s.execute("drawing.insert", json!({ "geometry": { "preset": preset }, "frame": { "x": x, "y": 40, "width": 80, "height": 60 } })).unwrap()
                ["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (a, b, c) = (ins(&mut s, "rect", 40.0), ins(&mut s, "ellipse", 60.0), ins(&mut s, "triangle", 80.0));
        s.execute("cell.set", json!({ "cell": "A1", "input": "1" })).unwrap();
        let chart = s
            .execute("drawing.insert", json!({ "kind": "chart", "range": "A1", "frame": { "x": 300, "y": 40, "width": 200, "height": 120 } }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let order = |s: &mut Session| -> Vec<String> { objects(&s.doc().unwrap().wb).into_iter().map(|o| o.id).collect() };
        assert_eq!(order(&mut s), [a.clone(), b.clone(), c.clone(), chart.clone()]);
        // Bring to Front: over the other shapes, under the chart.
        s.execute("drawing.arrange", json!({ "ids": [a], "order": "front" })).unwrap();
        assert_eq!(order(&mut s), [b.clone(), c.clone(), a.clone(), chart.clone()]);
        s.execute("drawing.arrange", json!({ "ids": [c, chart], "order": "back" })).unwrap();
        assert_eq!(order(&mut s), [c.clone(), b.clone(), a.clone(), chart.clone()]);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(order(&mut s), [b.clone(), c.clone(), a.clone(), chart.clone()]);
        assert!(s.execute("drawing.arrange", json!({ "ids": ["999"], "order": "front" })).is_err());
        // Saved bottom to top as it is drawn: the rectangle over the triangle, the chart over all.
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "z.xlsx", "base64": b64})).unwrap();
        let presets: Vec<String> = objects(&back.doc().unwrap().wb)
            .iter()
            .map(|o| match &o.geometry {
                dm::Geometry::Preset { preset, .. } if o.kind != dm::ObjectKind::Chart => preset.clone(),
                _ => "chart".into(),
            })
            .collect();
        assert_eq!(presets, ["ellipse", "triangle", "rect", "chart"]);
    }

    #[test]
    fn gradient_fills_format_describe_undo_and_reopen() {
        let mut s = session();
        let id = s
            .execute("drawing.insert", json!({ "geometry": { "preset": "rect" }, "frame": { "x": 60, "y": 40, "width": 160, "height": 80 } }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let gradient = json!({ "gradient": { "stops": [{ "position": 0, "color": { "rgb": "#204080" } }, { "position": 1, "color": { "rgb": "#C7CFDF" } }], "angle": 90 } });
        s.execute("drawing.format", json!({ "ids": [id], "fill": gradient })).unwrap();
        let expected: dm::Fill = serde_json::from_value(gradient).unwrap();
        assert_eq!(obj(&mut s, &id).fill.as_ref(), Some(&expected));
        s.execute("drawing.format", json!({ "ids": [id], "fill": { "gradient": { "stops": [{ "position": 0, "color": { "rgb": "#FFFFFF" } }, { "position": 1, "color": { "rgb": "#000000" } }], "path": "circle" } } })).unwrap();
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(obj(&mut s, &id).fill.as_ref(), Some(&expected));
        // Saved as .xlsx and reopened.
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "g.xlsx", "base64": b64})).unwrap();
        let o = objects(&back.doc().unwrap().wb).into_iter().find(|o| o.geometry == dm::Geometry::preset("rect")).unwrap();
        assert_eq!(o.fill, Some(expected));
    }

    #[test]
    fn shadows_and_glows_format_describe_draw_and_reopen() {
        let mut s = session();
        let id = s
            .execute(
                "drawing.insert",
                json!({ "geometry": { "preset": "rect" }, "frame": { "x": 60, "y": 40, "width": 160, "height": 80 }, "fill": { "color": { "rgb": "#204080" } } }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        s.execute(
            "drawing.format",
            json!({ "ids": [id], "effects": { "shadow": { "color": { "rgb": "#000000", "alpha": 0.4 }, "blur": 4, "distance": 3, "angle": 45 }, "glow": { "color": { "rgb": "#5645D4", "alpha": 0.6 }, "size": 6 } } }),
        )
        .unwrap();
        let e = obj(&mut s, &id).effects.unwrap();
        let shadow = e.shadow.clone().unwrap();
        assert_eq!((shadow.blur, shadow.distance, shadow.angle, shadow.color.alpha), (4.0, 3.0, 45.0, Some(0.4)));
        assert_eq!(e.glow.as_ref().map(|g| (g.size, g.color.alpha)), Some((6.0, Some(0.6))));
        // Drawn under the shape: the glow's pens and the shadow's copies come before its fill.
        let sheet = s.doc().unwrap().wb.active().unwrap().clone();
        let shape = sheet.shapes.iter().find(|x| x.id.to_string() == id).unwrap();
        let prims = kition_sheet_chart::render_shape(shape, &s.doc().unwrap().wb.theme, 160.0, 80.0);
        let fill_at = prims
            .iter()
            .position(|p| matches!(p, kition_sheet_chart::Prim::Path { paint: kition_sheet_chart::Paint::Solid([0x20, 0x40, 0x80, 255]), .. }))
            .unwrap();
        assert!(fill_at > 8, "shadow and glow first: {fill_at}");
        s.execute("drawing.format", json!({ "ids": [id], "effects": { "shadow": null } })).unwrap();
        assert!(obj(&mut s, &id).effects.is_some_and(|e| e.shadow.is_none() && e.glow.is_some()));
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(obj(&mut s, &id).effects, Some(e.clone()));
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "e.xlsx", "base64": b64})).unwrap();
        let o = objects(&back.doc().unwrap().wb).into_iter().find(|o| o.geometry == dm::Geometry::preset("rect")).unwrap();
        assert_eq!(o.effects, Some(e));
    }

    #[test]
    fn shape_text_takes_runs_and_alignment_draws_and_reopens() {
        let mut s = session();
        let id = s
            .execute(
                "drawing.insert",
                json!({ "geometry": { "preset": "rect" }, "frame": { "x": 60, "y": 40, "width": 200, "height": 100 }, "text": "x" }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let paragraphs = json!([
            { "align": "center", "runs": [{ "text": "Q3 " }, { "text": "results", "bold": true, "fontSize": 18, "color": { "rgb": "#C00000" } }] },
            { "runs": [{ "text": "up 12%", "italic": true, "underline": "single", "fontFamily": "Arial" }] }
        ]);
        s.execute("drawing.text", json!({ "ids": [id], "text": { "paragraphs": paragraphs } })).unwrap();
        let check = |t: dm::TextBody| {
            assert_eq!(t.text(), "Q3 results\nup 12%");
            assert_eq!(t.paragraphs[0].align, Some(dm::Align::Center));
            let r = &t.paragraphs[0].runs[1];
            assert_eq!((r.bold, r.font_size, r.color.clone()), (Some(true), Some(18.0), Some(dm::Color::rgb(stored::Rgb(0xC0, 0, 0)))));
            let r = &t.paragraphs[1].runs[0];
            assert_eq!((r.italic, r.underline, r.font_family.as_deref()), (Some(true), Some(stored::Underline::Single), Some("Arial")));
        };
        check(obj(&mut s, &id).text.unwrap());
        // It is drawn so: the bold run at 18 pt, in the middle.
        let sheet = s.doc().unwrap().wb.active().unwrap().clone();
        let shape = sheet.shapes.iter().find(|x| x.id.to_string() == id).unwrap();
        let drawn = crate::shape_text::shape_text(shape);
        assert_eq!(
            (drawn.paras[0].align, drawn.paras[0].runs[1].size, drawn.paras[0].runs[1].bold),
            (crate::shape_text::TextPlace::Middle, 18.0, true)
        );
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(obj(&mut s, &id).text.unwrap().text(), "x");
        s.execute("edit.redo", json!({})).unwrap();
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "t.xlsx", "base64": b64})).unwrap();
        let o = objects(&back.doc().unwrap().wb).into_iter().find(|o| o.geometry == dm::Geometry::preset("rect")).unwrap();
        check(o.text.unwrap());
    }

    #[test]
    fn shapes_group_move_and_resize_together_ungroup_and_reopen() {
        let mut s = session();
        let ins = |s: &mut Session, preset: &str, x: f64| -> String {
            s.execute("drawing.insert", json!({ "geometry": { "preset": preset }, "frame": { "x": x, "y": 40, "width": 80, "height": 60 } })).unwrap()
                ["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (a, b, c) = (ins(&mut s, "rect", 60.0), ins(&mut s, "ellipse", 200.0), ins(&mut s, "triangle", 400.0));
        let g = s.execute("drawing.group", json!({ "ids": [a, b] })).unwrap()["id"].as_str().unwrap().to_string();
        let group = obj(&mut s, &g);
        assert_eq!(group.kind, dm::ObjectKind::Group);
        assert_eq!(group.members.as_deref(), Some(&[a.clone(), b.clone()][..]));
        assert!((group.frame.x - 60.0).abs() < 0.5 && (group.frame.width - 220.0).abs() < 0.5, "{:?}", group.frame);
        // The sheet's objects: the group in its members' place, and the triangle.
        let ids: Vec<String> = objects(&s.doc().unwrap().wb).into_iter().map(|o| o.id).collect();
        assert_eq!(ids, [g.clone(), c.clone()]);
        assert_eq!(obj(&mut s, &a).frame.x, 60.0, "a member is still described");
        // Moving and sizing the group carries its members.
        s.execute("drawing.transform", json!({ "ids": [g], "dx": 30 })).unwrap();
        assert!((obj(&mut s, &b).frame.x - 230.0).abs() < 0.5);
        let f = obj(&mut s, &g).frame;
        s.execute("drawing.transform", json!({ "ids": [g], "frame": { "x": f.x, "y": f.y, "width": f.width * 2.0, "height": f.height } })).unwrap();
        let m = obj(&mut s, &b).frame;
        assert!((m.x - (f.x + 140.0 * 2.0)).abs() < 1.0 && (m.width - 160.0).abs() < 1.0, "{m:?}");
        // Refusals: a turn, a look, a member moved alone, a member grouped again.
        assert!(s.execute("drawing.transform", json!({ "ids": [g], "rotateBy": 90 })).unwrap_err().to_string().contains("unsupported"));
        assert!(
            s.execute("drawing.format", json!({ "ids": [g], "fill": { "color": { "rgb": "#FF0000" } } }))
                .unwrap_err()
                .to_string()
                .contains("unsupported")
        );
        assert!(s.execute("drawing.transform", json!({ "ids": [a], "dx": 5 })).unwrap_err().to_string().contains("unsupported"));
        assert!(s.execute("drawing.group", json!({ "ids": [a, c] })).unwrap_err().to_string().contains("unsupported"));
        // Saved and reopened, the group is there with its two members.
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "g.xlsx", "base64": b64})).unwrap();
        let reopened: Vec<DrawingObject> = objects(&back.doc().unwrap().wb).into_iter().filter(|o| o.kind == dm::ObjectKind::Group).collect();
        assert_eq!(reopened.len(), 1);
        assert_eq!(reopened[0].members.as_ref().map(Vec::len), Some(2));
        // Ungroup: the members again, one step.
        let r = s.execute("drawing.ungroup", json!({ "ids": [g] })).unwrap();
        assert_eq!(r["ids"], json!([a, b]));
        assert_eq!(objects(&s.doc().unwrap().wb).len(), 3);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(obj(&mut s, &g).kind, dm::ObjectKind::Group);
        // Deleting the group deletes its members.
        s.execute("drawing.delete", json!({ "ids": [g] })).unwrap();
        let left: Vec<String> = objects(&s.doc().unwrap().wb).into_iter().map(|o| o.id).collect();
        assert_eq!(left, [c]);
    }

    #[test]
    fn a_connector_joins_two_shapes_follows_them_and_reopens() {
        let mut s = session();
        let ins = |s: &mut Session, x: f64, y: f64| -> String {
            s.execute("drawing.insert", json!({ "geometry": { "preset": "rect" }, "frame": { "x": x, "y": y, "width": 100, "height": 50 } })).unwrap()
                ["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (a, b) = (ins(&mut s, 50.0, 40.0), ins(&mut s, 400.0, 240.0));
        let c = s.execute("drawing.connect", json!({ "from": a, "to": b, "geometry": { "preset": "bentConnector3" } })).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let o = obj(&mut s, &c);
        let conn = o.connection.clone().unwrap();
        assert_eq!((conn.start.as_ref().unwrap().id.as_str(), conn.end.as_ref().unwrap().id.as_str()), (a.as_str(), b.as_str()));
        assert_eq!(o.geometry, dm::Geometry::preset("bentConnector3"));
        let site = |s: &mut Session, id: &str, k: usize| kition_office_core::connect::sites(&obj(s, id))[k];
        let near = |p: kition_office_core::Point, q: kition_office_core::Point| (p - q).hypot() < 1.0;
        let (p0, p1) = kition_office_core::connect::line_ends(&o.frame);
        let (sa, sb) = (conn.start.as_ref().unwrap().site, conn.end.as_ref().unwrap().site);
        assert!(near(p0, site(&mut s, &a, sa)) && near(p1, site(&mut s, &b, sb)), "{p0:?} {p1:?}");
        // b moves: the end follows in the same step; undo puts both back.
        s.execute("drawing.transform", json!({ "ids": [b], "dx": -200, "dy": 100 })).unwrap();
        let (q0, q1) = kition_office_core::connect::line_ends(&obj(&mut s, &c).frame);
        assert!(near(q0, p0) && near(q1, site(&mut s, &b, sb)), "{q0:?} {q1:?}");
        s.execute("edit.undo", json!({})).unwrap();
        let (r0, r1) = kition_office_core::connect::line_ends(&obj(&mut s, &c).frame);
        assert!(near(r0, p0) && near(r1, p1), "{r0:?} {r1:?}");
        // Saved and reopened, it is a connector glued to the same shapes.
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let bytes = kition_sheet_xlsx::write_xlsx(&s.doc().unwrap().wb).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("xl/drawings/drawing1.xml").unwrap(), &mut xml).unwrap();
        assert!(xml.contains("<xdr:cxnSp") && xml.contains("<a:stCxn id=") && !xml.contains("{{cxn:"), "{xml}");
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "c.xlsx", "base64": b64})).unwrap();
        let objects = objects(&back.doc().unwrap().wb);
        let connector = objects.iter().find(|o| o.connection.is_some()).unwrap();
        let ends = connector.connection.clone().unwrap();
        let ids: Vec<&str> = objects.iter().filter(|o| o.geometry == dm::Geometry::preset("rect")).map(|o| o.id.as_str()).collect();
        assert_eq!(vec![ends.start.unwrap().id.as_str(), ends.end.unwrap().id.as_str()], ids);
        assert!(s.execute("drawing.connect", json!({ "from": a, "to": a })).is_err());
    }

    #[test]
    fn art_text_warps_keep_the_text_save_and_come_off() {
        let mut s = session();
        let id = s
            .execute(
                "drawing.insert",
                json!({ "kind": "textBox", "text": { "paragraphs": [{ "runs": [{ "text": "Art", "bold": true }, { "text": " text" }] }] } }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        s.execute("drawing.text", json!({ "ids": [id], "warp": { "preset": "textArchUp", "adjust": { "adj": 10800000 } } })).unwrap();
        let t = obj(&mut s, &id).text.unwrap();
        let w = t.warp.clone().unwrap();
        assert_eq!(
            (t.text().as_str(), t.paragraphs[0].runs[0].bold, w.preset.as_str(), w.adjust["adj"]),
            ("Art text", Some(true), "textArchUp", 10800000.0)
        );
        // Saved and reopened, the warp and its adjust value are kept.
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "w.xlsx", "base64": b64})).unwrap();
        let again = objects(&back.doc().unwrap().wb).into_iter().find_map(|o| o.text.and_then(|t| t.warp)).unwrap();
        assert_eq!(again, w);
        // Removed: the text stays; undo bends it again.
        s.execute("drawing.text", json!({ "ids": [id], "warp": null })).unwrap();
        let t = obj(&mut s, &id).text.unwrap();
        assert_eq!((t.warp.clone(), t.text().as_str()), (None, "Art text"));
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(obj(&mut s, &id).text.unwrap().warp.unwrap().preset, "textArchUp");
        assert!(s.execute("drawing.text", json!({ "ids": [id], "warp": "textSpiral" })).is_err());
    }

    #[test]
    fn connectors_follow_shapes_moved_by_other_edits() {
        let mut s = session();
        let ins = |s: &mut Session, x: f64, y: f64| -> String {
            s.execute("drawing.insert", json!({ "geometry": { "preset": "rect" }, "frame": { "x": x, "y": y, "width": 60, "height": 30 } })).unwrap()
                ["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        // Over rows 11 and 12, and over rows 16 and 17.
        let (a, b) = (ins(&mut s, 37.5, 150.0), ins(&mut s, 300.0, 225.0));
        let c = s.execute("drawing.connect", json!({ "from": a, "to": b })).unwrap()["id"].as_str().unwrap().to_string();
        let glued = |s: &mut Session| {
            let conn = obj(s, &c);
            let end = conn.connection.as_ref().unwrap().end.clone().unwrap();
            let site = kition_office_core::connect::sites(&obj(s, &end.id))[end.site];
            let (_, p1) = kition_office_core::connect::line_ends(&conn.frame);
            (p1 - site).hypot() < 1.0
        };
        let before = obj(&mut s, &c).frame;
        // The editor's own Move Object (what a drag runs) moves b; the end follows.
        s.execute("object.move", json!({ "kind": "shape", "id": b.parse::<u32>().unwrap(), "dx": 30, "dy": 60 })).unwrap();
        assert!(glued(&mut s) && obj(&mut s, &c).frame != before);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(obj(&mut s, &c).frame, before);
        // Rows inserted between a and b push b down, and the connector's end with it.
        s.execute("row.insert", json!({ "rows": "13:16" })).unwrap();
        assert!(glued(&mut s) && obj(&mut s, &c).frame.height > before.height, "{:?} {before:?}", obj(&mut s, &c).frame);
    }

    #[test]
    fn a_plain_line_glued_at_both_ends_is_a_connector_that_saves() {
        let mut s = session();
        let ins = |s: &mut Session, preset: &str, x: f64, y: f64| -> String {
            s.execute("drawing.insert", json!({ "geometry": { "preset": preset }, "frame": { "x": x, "y": y, "width": 80, "height": 40 } })).unwrap()
                ["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (a, b, line) = (ins(&mut s, "rect", 40.0, 40.0), ins(&mut s, "rect", 300.0, 240.0), ins(&mut s, "line", 150.0, 150.0));
        s.execute("drawing.reconnect", json!({ "ids": [line], "end": "start", "to": a, "site": 3 })).unwrap();
        s.execute("drawing.reconnect", json!({ "ids": [line], "end": "end", "to": b, "site": 1 })).unwrap();
        let o = obj(&mut s, &line);
        let conn = o.connection.clone().unwrap();
        assert_eq!((conn.start.unwrap().id, conn.end.unwrap().id), (a.clone(), b.clone()));
        let (p0, p1) = kition_office_core::connect::line_ends(&o.frame);
        assert!((p0 - kition_office_core::connect::sites(&obj(&mut s, &a))[3]).hypot() < 1.0, "{p0:?}");
        assert!((p1 - kition_office_core::connect::sites(&obj(&mut s, &b))[1]).hypot() < 1.0, "{p1:?}");
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "l.xlsx", "base64": b64})).unwrap();
        assert!(objects(&back.doc().unwrap().wb).iter().any(|o| o.connection.as_ref().is_some_and(|c| c.start.is_some() && c.end.is_some())));
    }

    #[test]
    fn a_chart_series_becomes_a_line_on_the_secondary_axis_and_back() {
        use kition_office_core::chart::ChartKind;
        use kition_sheet_model::Plot;
        let mut s = session();
        for (cell, input) in [
            ("A1", "Month"),
            ("B1", "Sales"),
            ("C1", "Share"),
            ("A2", "Jan"),
            ("B2", "100"),
            ("C2", "0.2"),
            ("A3", "Feb"),
            ("B3", "300"),
            ("C3", "0.5"),
        ] {
            s.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
        }
        let id = s
            .execute(
                "drawing.insert",
                json!({ "kind": "chart", "range": "A1:C3", "chart": { "kind": "column" }, "frame": { "x": 300, "y": 20, "width": 360, "height": 220 } }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        s.execute("drawing.chart", json!({ "ids": [id], "seriesFormat": [{ "index": 1, "kind": "line", "secondary": true }] })).unwrap();
        let c = obj(&mut s, &id).chart.unwrap();
        assert_eq!(
            (c.kind.clone(), c.series[1].kind.clone(), c.series[1].secondary, c.series[0].secondary),
            (kition_office_core::chart::ChartKind::Column, Some(kition_office_core::chart::ChartKind::Line), true, false)
        );
        let model = s.doc().unwrap().wb.sheet(0).unwrap().charts[0].clone();
        assert_eq!((Plot::of(&model), model.series[1].kind.clone(), model.series[1].secondary), (Plot::Combo, Some(ChartKind::Line), true));
        // Saved and reopened, it is still a combination on two axes.
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "k.xlsx", "base64": b64})).unwrap();
        let again = objects(&back.doc().unwrap().wb).into_iter().find_map(|o| o.chart).unwrap();
        assert_eq!((again.series[1].kind.clone(), again.series[1].secondary), (Some(kition_office_core::chart::ChartKind::Line), true));
        // One type again: no longer a combination.
        s.execute("drawing.chart", json!({ "ids": [id], "seriesFormat": [{ "index": 1, "kind": null, "secondary": false }] })).unwrap();
        let model = s.doc().unwrap().wb.sheet(0).unwrap().charts[0].clone();
        assert_eq!((Plot::of(&model), model.series[1].kind.clone(), model.series[1].secondary), (Plot::Column, None, false));
        assert!(s.execute("drawing.chart", json!({ "ids": [id], "seriesFormat": [{ "index": 1, "kind": "pie" }] })).is_err());
    }

    /// What drawing.describe reads of a chart is written back by the same names: the secondary
    /// value axis 4 (formatted in the call that makes a series secondary), the chart's text and a
    /// point's colour; saved and reopened, each reads the same.
    #[test]
    fn a_charts_secondary_axis_text_and_point_colours_are_written_as_read() {
        let mut s = session();
        for (cell, input) in [
            ("A1", "Month"),
            ("B1", "Sales"),
            ("C1", "Share"),
            ("A2", "Jan"),
            ("B2", "100"),
            ("C2", "0.2"),
            ("A3", "Feb"),
            ("B3", "300"),
            ("C3", "0.5"),
        ] {
            s.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
        }
        let id = s.execute("drawing.insert", json!({ "kind": "chart", "range": "A1:C3", "chart": { "kind": "column" } })).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        // Axis 4 is refused while no series is secondary.
        assert!(s.execute("drawing.chart", json!({ "ids": [id], "axes": [{ "id": 4, "max": 1 }] })).is_err());
        s.execute(
            "drawing.chart",
            json!({
                "ids": [id],
                "seriesFormat": [{ "index": 1, "kind": "line", "secondary": true }],
                "axes": [{ "id": 4, "min": 0, "max": 1, "numberFormat": "0%", "title": "Share" }],
                "text": { "fontSize": 12, "color": { "rgb": "#333333" }, "fontFamily": "Arial", "bold": true },
            }),
        )
        .unwrap();
        let described = s.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0]["chart"].clone();
        let mut series = described["series"].clone();
        series[0]["points"] = json!([{ "index": 1, "fill": { "color": { "rgb": "#FF0000" } } }]);
        s.execute("drawing.chart", json!({ "ids": [id], "series": series })).unwrap();
        let check = |c: &kition_office_core::chart::ChartSpec, what: &str| {
            let a = &c.secondary_axis;
            assert_eq!((a.min, a.max, a.number_format.as_deref(), a.title.as_deref()), (Some(0.0), Some(1.0), Some("0%"), Some("Share")), "{what}");
            let t = &c.text;
            assert_eq!((t.font_size, t.font_family.as_deref(), t.bold), (Some(12.0), Some("Arial"), Some(true)), "{what}");
            assert_eq!(t.color, Some(kition_office_core::model::color_param(&json!({ "rgb": "#333333" })).unwrap()), "{what}");
            assert_eq!(c.series[0].points.iter().map(|p| p.index).collect::<Vec<_>>(), vec![1], "{what}");
        };
        let c = obj(&mut s, &id).chart.unwrap();
        check(&c, "described");
        let axes = s.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0]["chart"]["axes"].clone();
        assert_eq!(
            axes.as_array().map(|a| a.iter().map(|x| x["id"].clone()).collect::<Vec<_>>()),
            Some(vec![json!(1), json!(2), json!(4)]),
            "{axes}"
        );
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "k.xlsx", "base64": b64})).unwrap();
        let again = objects(&back.doc().unwrap().wb).into_iter().find_map(|o| o.chart).unwrap();
        check(&again, "reopened");
        // Back on the primary axis, the series takes the secondary axis with it.
        s.execute("drawing.chart", json!({ "ids": [id], "seriesFormat": [{ "index": 1, "kind": null, "secondary": false }] })).unwrap();
        let c = obj(&mut s, &id).chart.unwrap();
        assert!(!c.has_secondary() && c.secondary_axis.is_default(), "{:?}", c.secondary_axis);
    }

    /// A run's fonts of every script, a family or a theme font, are written as drawing.describe
    /// reads them (`fontFamilyEastAsian`, `themeFontComplexScript`…), on a text whose runs stay.
    #[test]
    fn a_runs_script_fonts_are_written_as_read() {
        let mut s = session();
        let id = s
            .execute("drawing.insert", json!({ "kind": "textBox", "frame": { "x": 10, "y": 10, "width": 200, "height": 60 }, "text": { "paragraphs": [{ "runs": [{ "text": "Hello 你好" }] }] } }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let mut text = s.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0]["text"].clone();
        let run = &mut text["paragraphs"][0]["runs"][0];
        run["fontFamilyEastAsian"] = json!("SimSun");
        run["themeFontComplexScript"] = json!("minorEastAsian");
        run["themeFont"] = json!("major");
        s.execute("drawing.text", json!({ "ids": [id], "text": text })).unwrap();
        let read = s.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0]["text"]["paragraphs"][0]["runs"][0].clone();
        assert_eq!(
            (read["fontFamilyEastAsian"].clone(), read["themeFontComplexScript"].clone(), read["themeFont"].clone(), read.get("fontFamily").cloned()),
            (json!("SimSun"), json!("minorEastAsian"), json!("major"), None),
            "{read}"
        );
        // A family and a theme font of one script together are refused.
        let mut both = text.clone();
        both["paragraphs"][0]["runs"][0]["fontFamily"] = json!("Arial");
        assert!(s.execute("drawing.text", json!({ "ids": [id], "text": both })).is_err());
    }

    #[test]
    fn chart_trendlines_and_error_bars_set_draw_and_reopen() {
        let mut s = session();
        for (cell, input) in [
            ("A1", "Month"),
            ("B1", "Sales"),
            ("A2", "Jan"),
            ("B2", "1"),
            ("A3", "Feb"),
            ("B3", "3"),
            ("A4", "Mar"),
            ("B4", "2"),
            ("A5", "Apr"),
            ("B5", "5"),
        ] {
            s.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
        }
        let id = s
            .execute(
                "drawing.insert",
                json!({ "kind": "chart", "range": "A1:B5", "chart": { "kind": "column" }, "frame": { "x": 300, "y": 20, "width": 360, "height": 220 } }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let lines = |s: &Session| {
            let doc = s.doc().unwrap();
            let sheet = doc.wb.sheet(0).unwrap();
            let chart = &sheet.charts[0];
            let data = kition_sheet_chart::resolve(&doc.wb, 0, chart);
            kition_sheet_chart::render(chart, &data, 360.0, 220.0, &kition_sheet_chart::ApproxMeasure)
                .iter()
                .filter(|p| matches!(p, kition_sheet_chart::Prim::Line { width, .. } if *width == 1.5 || *width == 0.75))
                .count()
        };
        let before = lines(&s);
        s.execute(
            "drawing.chart",
            json!({ "ids": [id], "seriesFormat": [{ "index": 0, "trendline": { "kind": "linear" }, "errorBars": { "kind": "standardError" } }] }),
        )
        .unwrap();
        let c = obj(&mut s, &id).chart.unwrap();
        assert_eq!(
            (c.series[0].trendline.as_ref().unwrap().kind.as_str(), c.series[0].error_bars.as_ref().unwrap().kind.as_str()),
            ("linear", "standardError")
        );
        // A file's code is not a word a command takes: the refusal names the words.
        let refused = s
            .execute("drawing.chart", json!({ "ids": [id], "seriesFormat": [{ "index": 0, "trendline": { "kind": "exp" } }] }))
            .unwrap_err()
            .to_string();
        assert!(refused.contains("exponential") && refused.contains("movingAverage"), "{refused}");
        // One trendline, and an error bar with its two caps on each of the four columns.
        assert_eq!(lines(&s), before + 1 + 4 * 3);
        let b64 = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap()["base64"].as_str().unwrap().to_string();
        let mut back = Session::new();
        back.execute("file.open", json!({"name": "t.xlsx", "base64": b64})).unwrap();
        let again = objects(&back.doc().unwrap().wb).into_iter().find_map(|o| o.chart).unwrap();
        assert_eq!(
            (again.series[0].trendline.clone(), again.series[0].error_bars.clone()),
            (c.series[0].trendline.clone(), c.series[0].error_bars.clone())
        );
        s.execute("drawing.chart", json!({ "ids": [id], "seriesFormat": [{ "index": 0, "trendline": null, "errorBars": null }] })).unwrap();
        assert_eq!(lines(&s), before);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(lines(&s), before + 13);
    }

    /// 5% is 0.05 to a command, in the model and when drawn, and 5 in the file.
    #[test]
    fn error_bars_of_5_percent_are_drawn_alike_before_and_after_a_save() {
        let mut s = session();
        for (cell, input) in [("A1", "Month"), ("B1", "Sales"), ("A2", "Jan"), ("B2", "40"), ("A3", "Feb"), ("B3", "40")] {
            s.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
        }
        let made =
            json!({ "kind": "chart", "range": "A1:B3", "chart": { "kind": "column" }, "frame": { "x": 300, "y": 20, "width": 360, "height": 220 } });
        let id = s.execute("drawing.insert", made).unwrap()["id"].as_str().unwrap().to_string();
        let drawn = |s: &Session| {
            let doc = s.doc().unwrap();
            let chart = &doc.wb.sheet(0).unwrap().charts[0];
            kition_sheet_chart::render(chart, &kition_sheet_chart::resolve(&doc.wb, 0, chart), 360.0, 220.0, &kition_sheet_chart::ApproxMeasure)
        };
        let mut set = |kind: &str, value: f64| {
            let bars = json!({ "ids": [&id], "seriesFormat": [{ "index": 0, "errorBars": { "kind": kind, "value": value } }] });
            s.execute("drawing.chart", bars).unwrap();
            let b64 = s.execute("file.saveBytes", json!({ "format": "xlsx" })).unwrap()["base64"].as_str().unwrap().to_string();
            let mut back = Session::new();
            back.execute("file.open", json!({ "name": "t.xlsx", "base64": b64 })).unwrap();
            let bars = objects(&back.doc().unwrap().wb).into_iter().find_map(|o| o.chart).unwrap().series[0].error_bars.clone().unwrap();
            assert_eq!((bars.kind.as_str(), bars.value), (kind, Some(value)));
            (drawn(&s), drawn(&back))
        };
        let (none, _) = set("percentage", 0.0);
        let (five, reopened) = set("percentage", 0.05);
        assert_ne!(five, none);
        assert_eq!(five, reopened);
        // Both values are 40, so 5% of each is 2.
        assert_eq!(five, set("fixedValue", 2.0).0);
    }

    #[test]
    fn insert_art_text_makes_a_drawing_object_with_its_warp() {
        let mut s = session();
        let id = s.execute("artText.insert", json!({ "text": "Kition", "warp": "textArchUp" })).unwrap()["id"].as_str().unwrap().to_string();
        let o = obj(&mut s, &id);
        let t = o.text.clone().unwrap();
        assert_eq!(
            (o.kind, t.text().as_str(), t.paragraphs[0].runs[0].font_size, t.warp.unwrap().preset.as_str()),
            (dm::ObjectKind::TextBox, "Kition", Some(36.0), "textArchUp")
        );
        assert_eq!(o.fill, Some(dm::Fill::None));
        let flat = s.execute("artText.insert", json!({})).unwrap()["id"].as_str().unwrap().to_string();
        assert_eq!(obj(&mut s, &flat).text.unwrap().warp, None);
    }

    #[test]
    fn a_shape_moves_with_its_rows() {
        let mut s = session();
        let id = s.execute("drawing.insert", json!({ "frame": { "x": 70, "y": 45, "width": 50, "height": 20 } })).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let before = obj(&mut s, &id).frame;
        s.execute("row.insert", json!({ "rows": "1:2" })).unwrap();
        let after = obj(&mut s, &id).frame;
        assert!(after.y > before.y + 1.0, "inserting rows above moves the shape down: {before:?} → {after:?}");
        assert_eq!(after.x, before.x);
    }

    #[test]
    fn failures_change_nothing_and_protection_refuses() {
        let mut s = session();
        let id = s.execute("drawing.insert", json!({})).unwrap()["id"].as_str().unwrap().to_string();
        let before = s.doc().unwrap().wb.clone();
        // A transform's amount in the file's unit (5 for 5%) is refused.
        let e = s.execute("drawing.format", json!({ "ids": [id], "fill": { "color": { "rgb": "#000000", "mods": [["tint", 5]] } } })).unwrap_err();
        assert!(e.to_string().contains("invalid"), "{e}");
        let e = s.execute("drawing.transform", json!({ "ids": [id, "4242"], "dx": 1 })).unwrap_err();
        assert!(e.to_string().contains("not-found"), "{e}");
        assert_eq!(*s.doc().unwrap().wb, *before);
        // A run colour that does not read fails the text, which stays.
        let e = s
            .execute("drawing.text", json!({ "ids": [id], "text": { "paragraphs": [{ "runs": [{ "text": "x", "bold": true, "color": { "rgb": "#000000", "mods": [["tint", 5]] } }] }] } }))
            .unwrap_err();
        assert!(e.to_string().contains("invalid"), "{e}");
        assert_eq!(*s.doc().unwrap().wb, *before);
        s.execute("drawing.delete", json!({ "ids": [id] })).unwrap();
        assert!(s.doc().unwrap().wb.active().unwrap().shapes.is_empty());
    }

    #[test]
    fn theme_tints_round_trip() {
        for tint in [-500i16, 0, 250, 600] {
            let c = cell_color(kition_sheet_model::Color::Theme(5, tint)).unwrap();
            assert_eq!(cell_color_back(&c).unwrap(), kition_sheet_model::Color::Theme(5, tint), "tint {tint}");
        }
    }
}
