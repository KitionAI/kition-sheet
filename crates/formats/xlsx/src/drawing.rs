//! DrawingML spreadsheet drawings (`xl/drawings/drawingN.xml`): anchors, pictures, shapes and
//! chart frames.

use std::fmt::Write as _;

use std::collections::BTreeMap;

use kition_sheet_core::{CellRef, MAX_COLS, MAX_ROWS};
use kition_sheet_model::stored::{Fill, Geom, Line, TextBody, quant};
use kition_sheet_model::{
    Anchor, AnchorMode, ConnectionEnd, DiagramPart, GuideKept, Image, InkStroke, InkTool, Shape, ShapeConnection, ShapeKind, Sheet,
};

use crate::IoError;
use crate::converted::Conversion;
use crate::dml;
use crate::names::Role;
use crate::read::Ctx;
use crate::tables::EMU_PER_PX;
use crate::xml::{El, esc_attr};

// ---------------------------------------------------------------- reading

fn emu_px(v: Option<i64>) -> f32 {
    v.map(|e| (e as f64 / EMU_PER_PX).clamp(-1e7, 1e7) as f32).unwrap_or(0.0)
}

/// A marker's offset or an `ext` (pixels) as the file holds it, a whole number of EMU: the `f32` a
/// length of that many EMU is read as, whatever sums made it. The size of a two cell anchor is none:
/// it runs between two offsets, across columns whose edges are no whole EMU.
fn file_px(px: f64) -> f32 {
    emu_px(Some((px.max(0.0) * EMU_PER_PX).round() as i64))
}

fn marker(e: &El) -> (CellRef, f32, f32) {
    let num = |n: &str| e.child(n).and_then(|c| c.text.trim().parse::<i64>().ok());
    let col = num("col").unwrap_or(0).clamp(0, MAX_COLS as i64 - 1) as u32;
    let row = num("row").unwrap_or(0).clamp(0, MAX_ROWS as i64 - 1) as u32;
    (CellRef::new(row, col), emu_px(num("colOff")).max(0.0), emu_px(num("rowOff")).max(0.0))
}

fn ext_px(e: Option<&El>) -> (f32, f32) {
    match e {
        Some(x) => (emu_px(x.attr_i64("cx")).max(0.0), emu_px(x.attr_i64("cy")).max(0.0)),
        None => (0.0, 0.0),
    }
}

fn read_anchor(a: &El, sheet: &Sheet) -> Option<Anchor> {
    match a.name.as_str() {
        "twoCellAnchor" => {
            let (cell, dx, dy) = marker(a.child("from")?);
            let (to, tdx, tdy) = a.child("to").map(marker).unwrap_or((cell, dx, dy));
            let x1 = sheet.col_left(cell.col) + dx as f64;
            let y1 = sheet.row_top(cell.row) + dy as f64;
            let x2 = sheet.col_left(to.col) + tdx as f64;
            let y2 = sheet.row_top(to.row) + tdy as f64;
            // The file stores "Move and size with cells" as a plain twoCellAnchor, "Move but don't
            // size" as editAs="oneCell", and "Don't move or size" as editAs="absolute".
            let mode = match a.attr("editAs") {
                Some("absolute") => AnchorMode::Absolute,
                Some("oneCell") => AnchorMode::MoveOnly,
                _ => AnchorMode::MoveAndSize,
            };
            Some(Anchor { cell, dx, dy, width: (x2 - x1).max(0.0) as f32, height: (y2 - y1).max(0.0) as f32, mode, one_cell: false })
        }
        "oneCellAnchor" => {
            let (cell, dx, dy) = marker(a.child("from")?);
            let (width, height) = ext_px(a.child("ext"));
            Some(Anchor { cell, dx, dy, width, height, mode: AnchorMode::MoveOnly, one_cell: true })
        }
        "absoluteAnchor" => {
            let pos = a.child("pos");
            let x = emu_px(pos.and_then(|p| p.attr_i64("x"))).max(0.0) as f64;
            let y = emu_px(pos.and_then(|p| p.attr_i64("y"))).max(0.0) as f64;
            let col = sheet.col_at(x);
            let row = sheet.row_at(y);
            let (width, height) = ext_px(a.child("ext"));
            Some(Anchor {
                cell: CellRef::new(row, col),
                dx: (x - sheet.col_left(col)).max(0.0) as f32,
                dy: (y - sheet.row_top(row)).max(0.0) as f32,
                width,
                height,
                mode: AnchorMode::Absolute,
                one_cell: false,
            })
        }
        _ => None,
    }
}

fn mime_for(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

/// A 2-D affine map `x' = a x + c y + e`, `y' = b x + d y + f` (EMU of a group's child space to
/// sheet pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Affine([f64; 6]);

impl Affine {
    const ID: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    fn translate(x: f64, y: f64) -> Affine {
        Affine([1.0, 0.0, 0.0, 1.0, x, y])
    }
    fn scale(x: f64, y: f64) -> Affine {
        Affine([x, 0.0, 0.0, y, 0.0, 0.0])
    }
    /// Clockwise by `rad` (y grows downwards).
    fn rotate(rad: f64) -> Affine {
        let (s, c) = rad.sin_cos();
        Affine([c, s, -s, c, 0.0, 0.0])
    }
    /// `self` after `inner`.
    fn of(self, inner: Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = inner.0;
        Affine([a * a2 + c * b2, b * a2 + d * b2, a * c2 + c * d2, b * c2 + d * d2, a * e2 + c * f2 + e, b * e2 + d * f2 + f])
    }
    fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }
}

/// An object's `a:xfrm` (EMU; rotation in 60,000ths of a degree).
#[derive(Clone, Copy, Debug, Default)]
struct Xfrm {
    off: (f64, f64),
    ext: (f64, f64),
    ch_off: (f64, f64),
    ch_ext: (f64, f64),
    rot: i32,
    flip_h: bool,
    flip_v: bool,
}

fn read_xfrm(e: Option<&El>) -> Xfrm {
    let Some(e) = e else { return Xfrm::default() };
    let pair = |n: &str, x: &str, y: &str| {
        e.child(n).map(|c| (c.attr_f64(x).unwrap_or(0.0).clamp(-1e13, 1e13), c.attr_f64(y).unwrap_or(0.0).clamp(-1e13, 1e13))).unwrap_or((0.0, 0.0))
    };
    Xfrm {
        off: pair("off", "x", "y"),
        ext: pair("ext", "cx", "cy"),
        ch_off: pair("chOff", "x", "y"),
        ch_ext: pair("chExt", "cx", "cy"),
        rot: e.attr_i64("rot").unwrap_or(0).rem_euclid(21_600_000) as i32,
        flip_h: e.flag("flipH", false),
        flip_v: e.flag("flipV", false),
    }
}

/// The `a:xfrm` of a drawing object.
fn obj_xfrm(obj: &El) -> Option<&El> {
    match obj.name.as_str() {
        "graphicFrame" => obj.child("xfrm"),
        "grpSp" => obj.path(&["grpSpPr", "xfrm"]),
        _ => obj.path(&["spPr", "xfrm"]),
    }
}

/// Rotation (radians) and mirroring about the centre of the box `off` + `ext`.
fn turn(x: &Xfrm, off: (f64, f64), ext: (f64, f64)) -> Affine {
    let (cx, cy) = (off.0 + ext.0 / 2.0, off.1 + ext.1 / 2.0);
    let flip = Affine::scale(if x.flip_h { -1.0 } else { 1.0 }, if x.flip_v { -1.0 } else { 1.0 });
    let rot = Affine::rotate(f64::from(x.rot) / 60_000.0 * std::f64::consts::PI / 180.0);
    Affine::translate(cx, cy).of(rot).of(flip).of(Affine::translate(-cx, -cy))
}

/// The map from a group's child space into the space of `outer`, the group's own box being
/// `off` + `ext` there (the anchor's box, in pixels, for a group on the sheet).
fn group_map(outer: Affine, x: &Xfrm, off: (f64, f64), ext: (f64, f64), emu_ext: (f64, f64)) -> Affine {
    let ch = if x.ch_ext.0 > 0.0 && x.ch_ext.1 > 0.0 { x.ch_ext } else { emu_ext };
    // An anchor's size is an `f32` of pixels between two offsets of whole EMU. A box as large as its
    // child space to that precision is not scaled: the digits lost would move the members at the far
    // end of a wide group.
    let unscaled = |e: f64, c: f64| (e * EMU_PER_PX - c).abs() <= 2.0 + c * f64::from(f32::EPSILON);
    let k = |e: f64, c: f64| if c <= 0.0 || unscaled(e, c) { 1.0 / EMU_PER_PX } else { e / c };
    let fit = Affine::translate(off.0, off.1).of(Affine::scale(k(ext.0, ch.0), k(ext.1, ch.1))).of(Affine::translate(-x.ch_off.0, -x.ch_off.1));
    outer.of(turn(x, off, ext)).of(fit)
}

/// Where an object of a group lands: its box on the sheet (pixels), rotation and mirroring.
fn place_in(m: &Affine, x: &Xfrm) -> ((f64, f64, f64, f64), i32, bool, bool) {
    let (cx, cy) = m.apply(x.off.0 + x.ext.0 / 2.0, x.off.1 + x.ext.1 / 2.0);
    let [a, b, c, d, _, _] = m.0;
    let (su, sv) = ((a * a + b * b).sqrt(), (c * c + d * d).sqrt());
    let (w, h) = ((x.ext.0 * su).max(0.0), (x.ext.1 * sv).max(0.0));
    let phi = (b.atan2(a).to_degrees() * 60_000.0).round() as i64;
    let mirrored = a * d - b * c < 0.0;
    let rot = if mirrored { phi - i64::from(x.rot) } else { phi + i64::from(x.rot) };
    let rot = (rot.rem_euclid(21_600_000)) as i32;
    ((cx - w / 2.0, cy - h / 2.0, w, h), rot, x.flip_h, x.flip_v ^ mirrored)
}

/// An anchor for a box on the sheet (pixels), following its cells as `like` does.
fn anchor_at(sheet: &Sheet, r: (f64, f64, f64, f64), like: &Anchor) -> Anchor {
    let (x, y) = (r.0.clamp(0.0, 1e9), r.1.clamp(0.0, 1e9));
    // A box a rounding error above a line starts on that line.
    let col = sheet.col_at(x + 1e-3);
    let row = sheet.row_at(y + 1e-3);
    Anchor {
        cell: CellRef::new(row, col),
        dx: (x - sheet.col_left(col)).max(0.0) as f32,
        dy: (y - sheet.row_top(row)).max(0.0) as f32,
        width: r.2.clamp(0.0, 1e7) as f32,
        height: r.3.clamp(0.0, 1e7) as f32,
        mode: like.mode,
        one_cell: like.one_cell,
    }
}

fn anchor_box(sheet: &Sheet, a: &Anchor) -> (f64, f64, f64, f64) {
    (
        sheet.col_left(a.cell.col) + f64::from(a.dx),
        sheet.row_top(a.cell.row) + f64::from(a.dy),
        f64::from(a.width.max(0.0)),
        f64::from(a.height.max(0.0)),
    )
}

/// Where a drawing object goes: the anchor it sits in, or a group's map.
#[derive(Clone, Copy)]
enum Place {
    Anchor(Anchor),
    Group(Affine, Anchor),
}

/// What reading one drawing part keeps track of.
struct DrawingRead<'a> {
    rels: &'a [crate::package::Rel],
    /// Groups met so far on the sheet (their keys are object ids).
    groups: u32,
    /// Pictures' extension lists as written, by the picture's object id.
    blip_exts: std::collections::HashMap<String, String>,
    /// Shapes' drawing ids in the part (`cNvPr@id`) to their object ids, for connectors' ends.
    file_ids: std::collections::HashMap<u32, u32>,
}

pub fn read_drawing(cx: &mut Ctx<'_>, part: &str, sheet: &mut Sheet) -> Result<(), IoError> {
    let Some(x) = cx.optional_xml(part)? else { return Ok(()) };
    let rels = cx.optional_rels(part)?;
    let groups = sheet.shapes.iter().flat_map(|s| s.groups.iter().copied()).max().unwrap_or(0);
    let mut blip_exts = std::collections::HashMap::new();
    if let Some(raw) = cx.optional_part(part)? {
        for list in crate::xml::extension_lists(&raw) {
            if list.path.last().is_some_and(|n| n == "blip")
                && list.path.iter().any(|n| n == "pic")
                && let Some(id) = list.object
                && !list.exts.is_empty()
            {
                blip_exts.insert(id, list.exts.concat());
            }
        }
    }
    let mut dr = DrawingRead { rels: &rels, groups, blip_exts, file_ids: std::collections::HashMap::new() };
    let first = sheet.shapes.len();
    // A picture that is sized with its cells has the size of all it lies on, the hidden ones too.
    let all = sheet.all_shown();
    for a in &x.children {
        let Some(anchor) = read_anchor(a, sheet) else { continue };
        let whole = Some(anchor).filter(|a| a.mode == AnchorMode::MoveAndSize).and_then(|_| read_anchor(a, &all)).unwrap_or(anchor);
        for obj in alternate_content(&a.children) {
            read_object(cx, &mut dr, sheet, obj, Place::Anchor(if obj.name == "pic" { whole } else { anchor }), &[], 0)?;
        }
    }
    // Connectors' ends name drawing ids in the part: their shapes' object ids now (an end whose
    // shape was not read is left free).
    for sh in sheet.shapes.iter_mut().skip(first) {
        if let Some(c) = sh.connection.as_mut() {
            let map = |e: Option<ConnectionEnd>| e.and_then(|e| dr.file_ids.get(&e.id).map(|id| ConnectionEnd { id: *id, site: e.site }));
            c.start = map(c.start);
            c.end = map(c.end);
            if c.start.is_none() && c.end.is_none() {
                sh.connection = None;
            }
        }
    }
    Ok(())
}

/// The relationship type URI of a smart graphic part role.
fn diagram_rel_type(kind: &str) -> String {
    if kind == "diagramDrawing" {
        "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing".into()
    } else {
        format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}")
    }
}

/// The content type of a smart graphic part role.
pub(crate) fn diagram_content_type(role: &str) -> &'static str {
    match role {
        "data" => "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml",
        "layout" => "application/vnd.openxmlformats-officedocument.drawingml.diagramLayout+xml",
        "quickStyle" => "application/vnd.openxmlformats-officedocument.drawingml.diagramStyle+xml",
        "colors" => "application/vnd.openxmlformats-officedocument.drawingml.diagramColors+xml",
        _ => "application/vnd.ms-office.drawingml.diagramDrawing+xml",
    }
}

/// A smart graphic frame's parts (`dgm:relIds`: data, layout, quick style, colours) and the drawing
/// its data part names (`dsp:dataModelExt relId`), with the drawing's own parts (its pictures).
/// `None` without a data part or a drawing: nothing to draw.
fn read_diagram(cx: &mut Ctx<'_>, dr: &DrawingRead<'_>, gd: &El) -> Result<Option<DiagramRead>, IoError> {
    let Some(ids) = gd.child("relIds") else { return Ok(None) };
    let mut parts = Vec::new();
    let mut names = Vec::new();
    let mut data = None;
    for (attr, role) in [("dm", "data"), ("lo", "layout"), ("qs", "quickStyle"), ("cs", "colors")] {
        let Some(rel) = ids.attr(attr).and_then(|id| dr.rels.iter().find(|r| r.id == id && !r.external)) else { continue };
        let Some(bytes) = cx.optional_part(&rel.target)? else { continue };
        if role == "data" {
            data = Some(bytes.clone());
        }
        names.push((Role::Diagram(0, role), rel.target.clone()));
        parts.push(DiagramPart {
            role: role.into(),
            rel_type: diagram_rel_type(&rel.kind),
            content_type: diagram_content_type(role).into(),
            ext: "xml".into(),
            data: bytes.into(),
            awaited: None,
        });
    }
    // The drawing: the relationship the data part names.
    let Some(data) = data else { return Ok(None) };
    let drawing_id = kition_office_core::xml::parse(&String::from_utf8_lossy(&data))
        .ok()
        .and_then(|d| kition_office_core::xml::Xml::qfind(&d.root, "dsp:dataModelExt").and_then(|e| e.attr("relId").map(str::to_string)));
    let Some(rel) = drawing_id.and_then(|id| dr.rels.iter().find(|r| r.id == id && !r.external && r.kind == "diagramDrawing")) else {
        return Ok(None);
    };
    let target = rel.target.clone();
    let Some(bytes) = cx.optional_part(&target)? else { return Ok(None) };
    names.push((Role::Diagram(0, "drawing"), target.clone()));
    parts.push(DiagramPart {
        role: "drawing".into(),
        rel_type: diagram_rel_type(&rel.kind),
        content_type: diagram_content_type("drawing").into(),
        ext: "xml".into(),
        data: bytes.into(),
        awaited: None,
    });
    // The drawing's pictures, by the ids it names them by.
    let mut drawing_parts = Vec::new();
    for r in cx.optional_rels(&target)?.into_iter().filter(|r| !r.external).take(1000) {
        if let Some(bytes) = cx.optional_part(&r.target)? {
            let ext = r.target.rsplit('.').next().unwrap_or("bin").to_ascii_lowercase();
            names.push((Role::DiagramPicture(0, r.id.clone()), r.target.clone()));
            drawing_parts.push(DiagramPart {
                role: r.id.clone(),
                rel_type: format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{}", r.kind),
                content_type: mime_for(&r.target).to_string(),
                ext,
                data: bytes.into(),
                awaited: None,
            });
        }
    }
    Ok(Some((parts, drawing_parts, names)))
}

/// A smart graphic's parts, its drawing's, and what the file calls them.
type DiagramRead = (Vec<DiagramPart>, Vec<DiagramPart>, Vec<(Role, String)>);

/// Writes a smart graphic's parts under `xl/diagrams/`, related from the sheet's drawing;
/// returns the frame's `dgm:relIds` attributes. The data part is pointed at the drawing's new id.
pub fn write_diagram(out: &mut crate::write::Out, drels: &mut crate::write::Rels, d: &kition_sheet_model::Diagram) -> Vec<(&'static str, String)> {
    out.diagrams += 1;
    let n = out.diagrams;
    let drawing = d.part("drawing").map(|p| {
        let name = format!("drawing{n}.xml");
        out.part(&format!("xl/diagrams/{name}"), Some(&p.content_type), p.data.to_vec());
        out.is(&format!("xl/diagrams/{name}"), Role::Diagram(d.id, "drawing"));
        let mut rels = crate::write::Rels::default();
        for q in &d.drawing_parts {
            out.images += 1;
            let target = format!("media/image{}.{}", out.images, q.ext);
            out.default_type(&q.ext, &q.content_type);
            out.part(&format!("xl/{target}"), None, q.data.to_vec());
            out.is(&format!("xl/{target}"), Role::DiagramPicture(d.id, q.role.clone()));
            rels.add_as(&q.role, &q.rel_type, &format!("../{target}"));
        }
        if !rels.is_empty() {
            out.part(&format!("xl/diagrams/_rels/{name}.rels"), None, rels.xml().into_bytes());
        }
        drels.add_uri(&p.rel_type, &format!("../diagrams/{name}"))
    });
    let mut ids = Vec::new();
    for (attr, role, file) in [("dm", "data", "data"), ("lo", "layout", "layout"), ("qs", "quickStyle", "quickStyle"), ("cs", "colors", "colors")] {
        let Some(p) = d.part(role) else { continue };
        let data = match (role, &drawing) {
            ("data", Some(rid)) => retarget_drawing(&p.data, rid),
            _ => p.data.to_vec(),
        };
        out.part(&format!("xl/diagrams/{file}{n}.xml"), Some(&p.content_type), data);
        out.is(&format!("xl/diagrams/{file}{n}.xml"), Role::Diagram(d.id, role));
        ids.push((attr, drels.add_uri(&p.rel_type, &format!("../diagrams/{file}{n}.xml"))));
    }
    ids
}

/// A diagram data part with its `dsp:dataModelExt relId` set to `rid`.
fn retarget_drawing(data: &[u8], rid: &str) -> Vec<u8> {
    let s = String::from_utf8_lossy(data);
    let Some(ext) = s.find("dataModelExt") else { return data.to_vec() };
    let end = s[ext..].find('>').map_or(s.len(), |e| ext + e);
    let Some(at) = s[ext..end].find("relId=").map(|a| ext + a + "relId=".len()) else { return data.to_vec() };
    let Some(quote) = s[at..].chars().next().filter(|c| *c == '"' || *c == '\'') else { return data.to_vec() };
    let Some(close) = s[at + 1..end].find(quote).map(|c| at + 1 + c) else { return data.to_vec() };
    format!("{}{rid}{}", &s[..at + 1], &s[close..]).into_bytes()
}

/// Objects in markup-compatibility blocks: the first choice (chartex frames), else the fallback.
fn alternate_content(children: &[El]) -> Vec<&El> {
    children
        .iter()
        .flat_map(|o| match o.name.as_str() {
            "AlternateContent" => o
                .child("Choice")
                .filter(|c| c.child("graphicFrame").is_some())
                .or_else(|| o.child("Fallback"))
                .map(|c| c.children.iter().collect())
                .unwrap_or_default(),
            _ => vec![o],
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn read_object(
    cx: &mut Ctx<'_>,
    dr: &mut DrawingRead<'_>,
    sheet: &mut Sheet,
    obj: &El,
    place: Place,
    groups: &[u32],
    depth: usize,
) -> Result<(), IoError> {
    if !matches!(obj.name.as_str(), "pic" | "graphicFrame" | "sp" | "cxnSp" | "grpSp") {
        return Ok(());
    }
    let xf = read_xfrm(obj_xfrm(obj));
    // The object's box on the sheet, rotation and mirroring.
    let (anchor, rot, flip_h, flip_v) = match place {
        Place::Anchor(a) => (a, xf.rot, xf.flip_h, xf.flip_v),
        Place::Group(m, like) => {
            let (r, rot, fh, fv) = place_in(&m, &xf);
            (anchor_at(sheet, r, &like), rot, fh, fv)
        }
    };
    match obj.name.as_str() {
        "pic" => {
            let Some(rid) = obj.path(&["blipFill", "blip"]).and_then(|b| b.attr("embed")) else { return Ok(()) };
            let Some(rel) = dr.rels.iter().find(|r| r.id == rid && !r.external) else {
                cx.warn("a linked (not embedded) picture was skipped");
                return Ok(());
            };
            let target = rel.target.clone();
            let Some(data) = cx.optional_part(&target)? else {
                cx.warn(format!("missing picture {target}"));
                return Ok(());
            };
            let alt = obj.path(&["nvPicPr", "cNvPr"]).and_then(|c| c.attr("descr")).unwrap_or("").to_string();
            let id = cx.object_id(obj.path(&["nvPicPr", "cNvPr"]).and_then(|c| c.attr_u32("id")));
            cx.names.set(Role::Picture(id), &target);
            let blip_ext = obj.path(&["nvPicPr", "cNvPr"]).and_then(|c| c.attr("id")).and_then(|id| dr.blip_exts.get(id)).cloned();
            // Its crop and corrections, as the shared picture's.
            let (crop, adjust) = obj.child("blipFill").map(dml::read_picture).unwrap_or_default();
            let anchor = if matches!(place, Place::Group(..)) { sheet.whole_anchor(anchor) } else { anchor };
            sheet.images.push(Image {
                id,
                anchor,
                data: data.into(),
                awaited: None,
                mime: mime_for(&target).to_string(),
                alt,
                blip_ext,
                crop,
                adjust,
            });
        }
        "graphicFrame" => {
            let Some(gd) = obj.path(&["graphic", "graphicData"]) else { return Ok(()) };
            // The frame's own id (`cNvPr id`), kept when it is free.
            let frame_id = obj.path(&["nvGraphicFramePr", "cNvPr"]).and_then(|c| c.attr_u32("id"));
            let uri = gd.attr("uri").unwrap_or("");
            if let Some(rid) = gd.child("chart").and_then(|c| c.attr("id")) {
                let Some(rel) = dr.rels.iter().find(|r| r.id == rid) else { return Ok(()) };
                let target = rel.target.clone();
                if let Some(cx_xml) = cx.optional_xml(&target)? {
                    let chartex = uri.contains("chartex");
                    match if chartex { crate::chartex::read_chartex(&cx_xml) } else { crate::chart::read_chart(&cx_xml) } {
                        Some(mut ch) => {
                            ch.id = cx.object_id(frame_id);
                            cx.names.set(Role::Chart(ch.id), &target);
                            if chartex {
                                for rel in cx.pkg.rels(&target).unwrap_or_default() {
                                    match rel.kind.as_str() {
                                        "chartStyle" => cx.names.set(Role::ChartStyle(ch.id), &rel.target),
                                        "chartColorStyle" => cx.names.set(Role::ChartColors(ch.id), &rel.target),
                                        _ => {}
                                    }
                                }
                            }
                            ch.anchor = anchor;
                            sheet.charts.push(ch);
                        }
                        None => cx.warn(format!("chart {target} has no supported plot and was skipped")),
                    }
                }
            } else if uri.contains("chartex") || uri.contains("chartEx") {
                cx.warn("a histogram, waterfall, treemap… chart without its chart part was skipped");
            } else if uri.ends_with("/diagram") && matches!(place, Place::Anchor(_)) {
                match read_diagram(cx, dr, gd)? {
                    Some((parts, drawing_parts, names)) => {
                        let name = obj.path(&["nvGraphicFramePr", "cNvPr"]).and_then(|c| c.attr("name")).unwrap_or("").to_string();
                        let id = cx.object_id(frame_id);
                        names.into_iter().for_each(|(role, part)| cx.names.set(role.of_diagram(id), &part));
                        sheet.diagrams.push(kition_sheet_model::Diagram { id, anchor, name, parts, drawing_parts });
                    }
                    None => cx.warn("a smart graphic without its drawing was skipped"),
                }
            } else {
                cx.warn("an embedded object (OLE…) was skipped");
            }
        }
        "sp" | "cxnSp" => {
            if let Some(mut s) = read_shape(obj, anchor) {
                let nv = obj.child("nvSpPr").or_else(|| obj.child("nvCxnSpPr"));
                let file_id = nv.and_then(|n| n.child("cNvPr")).and_then(|c| c.attr_u32("id"));
                s.id = cx.object_id(file_id);
                if let Some(file_id) = file_id {
                    dr.file_ids.insert(file_id, s.id);
                }
                // A connector's ends, by drawing id until the whole part is read.
                let ends = nv.and_then(|n| n.child("cNvCxnSpPr"));
                let end = |name: &str| {
                    ends.and_then(|c| c.child(name)).and_then(|e| Some(ConnectionEnd { id: e.attr_u32("id")?, site: e.attr_u32("idx").unwrap_or(0) }))
                };
                let (start, stop) = (end("stCxn"), end("endCxn"));
                if start.is_some() || stop.is_some() {
                    s.connection = Some(ShapeConnection { start, end: stop });
                }
                s.groups = groups.to_vec();
                s.rotation = quant::angle(f64::from(rot) / 60_000.0);
                s.flip_h = flip_h;
                s.flip_v = flip_v;
                sheet.shapes.push(s);
            }
        }
        "grpSp" => {
            if depth >= 32 {
                cx.warn("groups nested too deeply were skipped");
                return Ok(());
            }
            let m = match place {
                Place::Anchor(a) => {
                    let r = anchor_box(sheet, &a);
                    group_map(Affine::ID, &xf, (r.0, r.1), (r.2, r.3), xf.ext)
                }
                Place::Group(m, _) => group_map(m, &xf, xf.off, xf.ext, xf.ext),
            };
            let like = match place {
                Place::Anchor(a) | Place::Group(_, a) => a,
            };
            // A group's key is an object id, as a shape's is: unique on the workbook, so the
            // group can be named (`KitDrawing` groups).
            dr.groups = dr.groups.saturating_add(1);
            let mut path = groups.to_vec();
            path.push(cx.object_id(obj.path(&["nvGrpSpPr", "cNvPr"]).and_then(|c| c.attr_u32("id"))));
            for child in alternate_content(&obj.children) {
                read_object(cx, dr, sheet, child, Place::Group(m, like), &path, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The `val N` guides of a preset's adjust list as its adjust values by guide name.
fn adjust_of(guides: &[GuideKept]) -> BTreeMap<String, f64> {
    guides.iter().filter_map(|g| Some((g.name.clone(), g.fmla.strip_prefix("val ")?.trim().parse::<f64>().ok().filter(|v| v.is_finite())?))).collect()
}

/// The guides adjust values are written as: `val N`, by guide name.
fn guides_of(adjust: &BTreeMap<String, f64>) -> Vec<GuideKept> {
    adjust.iter().map(|(name, v)| GuideKept { name: name.clone(), fmla: format!("val {}", v.round() as i64) }).collect()
}

/// A preset outline (`a:prstGeom`) with its adjust values, and the file's guides when the
/// values do not write them back as they were (another formula than `val N`, another order).
fn preset_of(g: &El) -> (Geom, Vec<GuideKept>) {
    let guides: Vec<GuideKept> = g
        .child("avLst")
        .map(|l| {
            l.kids("gd")
                .take(64)
                .filter_map(|gd| Some(GuideKept { name: gd.attr("name")?.to_string(), fmla: gd.attr("fmla")?.to_string() }))
                .collect()
        })
        .unwrap_or_default();
    let adjust = adjust_of(&guides);
    let kept = if guides_of(&adjust) == guides { Vec::new() } else { guides };
    (Geom::Preset { preset: g.attr("prst").unwrap_or("rect").to_string(), adjust }, kept)
}

fn read_shape(obj: &El, anchor: Anchor) -> Option<Shape> {
    let sp = obj.child("spPr")?;
    let tx_box = obj.path(&["nvSpPr", "cNvSpPr"]).is_some_and(|c| c.flag("txBox", false));
    let style = obj.child("style");
    let style_color = |n: &str| style.and_then(|s| s.child(n)).filter(|r| r.attr_u32("idx").unwrap_or(0) > 0).and_then(dml::read_color);
    let has_fill = |e: &El| e.children.iter().any(|c| dml::FILLS.contains(&c.name.as_str()));
    // Fill: the shape's own, else its style's (inserted shapes often hold only a reference).
    let (fill, gradient_kept) = match dml::read_fill(sp) {
        Some(f) => f,
        None if !has_fill(sp) => (style_color("fillRef").map_or(Fill::None, Fill::Solid), None),
        None => (Fill::None, None),
    };
    // The pen: its own paint, else its style's.
    let (line, stroke_gradient_kept) = match sp.child("ln") {
        Some(l) => {
            let (mut line, kept) = dml::read_line(l);
            if !has_fill(l) {
                line.fill = style_color("lnRef").map(Fill::Solid);
            }
            (line, kept)
        }
        None => (Line { fill: style_color("lnRef").map(Fill::Solid), ..Line::default() }, None),
    };
    // The outline: custom geometry, else the preset (a rectangle when the file names none).
    let (w_emu, h_emu) = (f64::from(anchor.width) * EMU_PER_PX, f64::from(anchor.height) * EMU_PER_PX);
    let (geom, adjust_kept) = match (sp.child("custGeom"), sp.child("prstGeom")) {
        (Some(cg), _) => (
            Geom::Custom {
                paths: kition_office_core::custgeom::read_cust_geom(cg, w_emu, h_emu),
                source: kition_office_core::custgeom::has_more_than_paths(cg).then(|| crate::xml::dml_xml(cg, "a:custGeom")),
            },
            Vec::new(),
        ),
        (None, Some(g)) => preset_of(g),
        (None, None) => (Geom::default(), Vec::new()),
    };
    let tb = obj.child("txBody");
    let text = tb.map(dml::read_text_body).unwrap_or_default();
    // The body as written, unless it is what the writer makes of the text.
    let text_kept = tb.map(|tb| crate::xml::dml_xml(tb, "xdr:txBody")).filter(|src| *src != dml::text_body_xml(&text));
    Some(Shape {
        id: 0,
        kind: if tx_box { ShapeKind::TextBox } else { ShapeKind::Shape },
        anchor,
        geometry: geom,
        fill,
        stroke: line,
        effects: dml::read_effects(sp),
        text,
        text_kept,
        style_refs: style.map(|s| crate::xml::dml_xml(s, "xdr:style")),
        adjust_kept,
        gradient_kept,
        stroke_gradient_kept,
        ..Default::default()
    })
    .map(|sh| as_ink(obj, sh))
}

/// The prefix of the name an ink stroke is written under, which reading takes it back by. The
/// stroke's opacity tells its tool; where its colour has one of its own, the tool's word follows.
const INK_NAME: &str = "Ink ";

/// The tools by their words in a stroke's name ([`INK_NAME`]).
const INK_TOOLS: &[(&str, InkTool)] = &[("highlighter ", InkTool::Highlighter), ("pencil ", InkTool::Pencil), ("pen ", InkTool::Pen)];

/// Points per pixel (96 dpi): an anchor's lengths are pixels, an ink stroke's points.
const PT_PER_PX: f64 = 0.75;

/// The pressure of a point of a pen that tells none; the file has no place for one that does.
const NO_PRESSURE: f64 = 0.5;

/// A shape read as an ink stroke when it is one Kition wrote: named [`INK_NAME`]…, without text,
/// and drawn by one open custom path. Its points become its stroke's (points from the anchor's
/// corner), its pen's colour, width and opacity the stroke's colour, width and tool; the opacity of
/// a stroke named with its tool is the colour's own on top of the tool's.
fn as_ink(obj: &El, mut sh: Shape) -> Shape {
    let named = obj.path(&["nvSpPr", "cNvPr"]).and_then(|c| c.attr("name")).and_then(|n| n.strip_prefix(INK_NAME));
    let path = match &sh.geometry {
        Geom::Custom { paths, .. } if named.is_some() && sh.text.is_empty() && paths.len() == 1 => paths.first().cloned(),
        _ => None,
    };
    let Some(p) = path.filter(|p| !p.d.contains('Z') && !p.d.contains('z')) else { return sh };
    let (sx, sy) = (
        if p.width > 0.0 { f64::from(sh.anchor.width) / p.width } else { 1.0 },
        if p.height > 0.0 { f64::from(sh.anchor.height) / p.height } else { 1.0 },
    );
    let nums: Vec<f64> = p.d.split(|c: char| c.is_whitespace() || c == ',').filter_map(|t| t.parse::<f64>().ok()).filter(|v| v.is_finite()).collect();
    let points: Vec<[f64; 3]> =
        nums.as_chunks::<2>().0.iter().take(100_000).map(|[x, y]| [x * sx * PT_PER_PX, y * sy * PT_PER_PX, NO_PRESSURE]).collect();
    // The pen's opacity names the tool that drew it.
    let paint = match &sh.stroke.fill {
        Some(Fill::Solid(c)) => Some(c.clone()),
        _ => None,
    };
    let told = named.and_then(|n| INK_TOOLS.iter().find(|(word, _)| n.starts_with(*word))).map(|(_, tool)| *tool);
    let tool = told.unwrap_or(match paint.as_ref().and_then(|c| c.alpha) {
        Some(a) if a <= 0.6 => InkTool::Highlighter,
        Some(a) if a < 1.0 => InkTool::Pencil,
        _ => InkTool::Pen,
    });
    let color = paint.and_then(|c| {
        let own = if told.is_some() { c.opacity() / tool.alpha() } else { 1.0 };
        kition_sheet_model::stored::described_colour(&c.with_alpha(own)).ok()
    });
    let width = sh.stroke.width.unwrap_or(2.0);
    sh.ink = vec![InkStroke { tool, color, width, points }];
    sh.kind = ShapeKind::Ink;
    sh.geometry = Geom::default();
    sh.fill = Fill::None;
    sh.stroke = Line::default();
    sh.text_kept = None;
    sh.adjust_kept = Vec::new();
    sh.gradient_kept = None;
    sh.stroke_gradient_kept = None;
    sh.anchor.mode = AnchorMode::Absolute;
    sh
}

/// An ink stroke: an open custom path through its points, its pen's colour, width and opacity on
/// the outline, no fill and no text (other apps show it as drawn; Kition reads it back as ink).
/// An ink shape holds one stroke (`ink.stroke` makes one per stroke); a second is not written.
fn write_ink(s: &mut String, sh: &Shape, (id, n): (u32, u32), bx: (f64, f64, f64, f64)) {
    let (w_emu, h_emu) = (emu(bx.2.max(0.0)), emu(bx.3.max(0.0)));
    let stroke = sh.ink.first();
    if stroke.is_some_and(|st| st.points.iter().any(|p| p[2] != NO_PRESSURE)) {
        crate::converted::object(Conversion::InkPressure, sh.id, ());
    }
    let color = stroke.and_then(|st| Some((kition_sheet_model::stored::stored_colour(st.color.as_ref()?).ok()?, st.tool)));
    let tool = color.as_ref().filter(|(c, _)| c.alpha.is_some()).and_then(|(_, tool)| INK_TOOLS.iter().find(|(_, t)| t == tool));
    let _ = write!(
        s,
        "<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"{INK_NAME}{}{}\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{w_emu}\" cy=\"{h_emu}\"/></a:xfrm>",
        tool.map_or("", |(word, _)| *word),
        n,
        emu(bx.0),
        emu(bx.1),
    );
    // Hundredths of the anchor's unit (pixels): the path's own coordinate space.
    let (pw, ph) = ((f64::from(sh.anchor.width) * 100.0).round().max(1.0), (f64::from(sh.anchor.height) * 100.0).round().max(1.0));
    let _ = write!(
        s,
        "<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{pw}\" h=\"{ph}\" fill=\"none\">"
    );
    for (i, p) in stroke.map(|st| st.points.as_slice()).unwrap_or_default().iter().enumerate() {
        let tag = if i == 0 { "a:moveTo" } else { "a:lnTo" };
        let at = |v: f64| (v / PT_PER_PX * 100.0).round().clamp(-2.0e9, 2.0e9) as i64;
        let _ = write!(s, "<{tag}><a:pt x=\"{}\" y=\"{}\"/></{tag}>", at(p[0]), at(p[1]));
    }
    s.push_str("</a:path></a:pathLst></a:custGeom><a:noFill/>");
    let width = stroke.map_or(25_400, |st| quant::length_units(st.width).max(0));
    let _ = write!(s, "<a:ln w=\"{width}\" cap=\"rnd\">");
    let drawn = color.map(|(c, tool)| {
        let opacity = c.opacity() * tool.alpha();
        c.with_alpha(opacity)
    });
    if let Some(c) = drawn.and_then(|c| dml::color_xml(&c)) {
        let _ = write!(s, "<a:solidFill>{c}</a:solidFill>");
    }
    s.push_str("<a:round/></a:ln></xdr:spPr></xdr:sp>");
}

// ---------------------------------------------------------------- writing

/// The opening `<xdr:twoCellAnchor>` for a model anchor, carrying the `editAs` when the mode
/// is not the default: omitted for "Move and size with cells", `editAs="oneCell"` for "Move but
/// don't size", `editAs="absolute"` for "Don't move or size". (Files hold pictures this way;
/// an anchor read from a `oneCellAnchor` is written as one while it does not size with cells;
/// `absoluteAnchor` is read on import but not written.)
/// Returns the opening tag and the matching closing tag.
fn anchor_open(sheet: &Sheet, a: &Anchor) -> (String, &'static str) {
    let px = |v: f64| ((v.max(0.0)) * EMU_PER_PX).round() as i64;
    let x1 = sheet.col_left(a.cell.col) + a.dx as f64;
    let y1 = sheet.row_top(a.cell.row) + a.dy as f64;
    let x2 = x1 + a.width.max(0.0) as f64;
    let y2 = y1 + a.height.max(0.0) as f64;
    let tc = sheet.col_at(x2);
    let tr = sheet.row_at(y2);
    let tdx = x2 - sheet.col_left(tc);
    let tdy = y2 - sheet.row_top(tr);
    if a.one_cell && a.mode == AnchorMode::MoveOnly {
        let open = format!(
            "<xdr:oneCellAnchor><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx=\"{}\" cy=\"{}\"/>",
            a.cell.col,
            px(a.dx as f64),
            a.cell.row,
            px(a.dy as f64),
            px(a.width as f64),
            px(a.height as f64)
        );
        return (open, "</xdr:oneCellAnchor>");
    }
    let edit = match a.mode {
        AnchorMode::MoveAndSize => "",
        AnchorMode::MoveOnly => " editAs=\"oneCell\"",
        AnchorMode::Absolute => " editAs=\"absolute\"",
    };
    let open = format!(
        "<xdr:twoCellAnchor{edit}><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:to><xdr:col>{tc}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{tr}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:to>",
        a.cell.col,
        px(a.dx as f64),
        a.cell.row,
        px(a.dy as f64),
        px(tdx),
        px(tdy)
    );
    (open, "</xdr:twoCellAnchor>")
}

pub(crate) fn file_anchor(sheet: &Sheet, anchor: &Anchor) -> Anchor {
    let mut result = *anchor;
    result.dx = file_px(f64::from(anchor.dx));
    result.dy = file_px(f64::from(anchor.dy));
    if anchor.one_cell && anchor.mode == AnchorMode::MoveOnly {
        result.width = file_px(f64::from(anchor.width));
        result.height = file_px(f64::from(anchor.height));
    } else {
        let x = sheet.col_left(anchor.cell.col) + f64::from(anchor.dx) + f64::from(anchor.width.max(0.0));
        let y = sheet.row_top(anchor.cell.row) + f64::from(anchor.dy) + f64::from(anchor.height.max(0.0));
        let col = sheet.col_at(x);
        let row = sheet.row_at(y);
        let right = sheet.col_left(col) + f64::from(file_px(x - sheet.col_left(col)));
        let bottom = sheet.row_top(row) + f64::from(file_px(y - sheet.row_top(row)));
        result.width = (right - sheet.col_left(anchor.cell.col) - f64::from(result.dx)).max(0.0) as f32;
        result.height = (bottom - sheet.row_top(anchor.cell.row) - f64::from(result.dy)).max(0.0) as f32;
    }
    result
}

fn xfrm(a: &Anchor, tag: &str) -> String {
    let e = |v: f32| ((v.max(0.0) as f64) * EMU_PER_PX).round() as i64;
    format!("<{tag}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></{tag}>", e(a.width), e(a.height))
}

/// One drawing object to write.
pub enum Obj<'a> {
    Image(&'a Image, String),
    Chart(&'a kition_sheet_model::Chart, String),
    Shape(&'a Shape),
    /// A smart graphic frame with its `dgm:relIds` attributes.
    Diagram(&'a kition_sheet_model::Diagram, Vec<(&'static str, String)>),
}

const EMU_PER_PX_F: f64 = EMU_PER_PX;

fn emu(v: f64) -> i64 {
    (v * EMU_PER_PX_F).round().clamp(-1e13, 1e13) as i64
}

/// The box (pixels) around shapes on the sheet.
fn bounds(sheet: &Sheet, shapes: &[&Shape]) -> (f64, f64, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for sh in shapes {
        let (x, y, w, h) = anchor_box(sheet, &sh.anchor);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + w), y1.max(y + h));
    }
    if x0.is_finite() { (x0, y0, x1 - x0, y1 - y0) } else { (0.0, 0.0, 0.0, 0.0) }
}

/// A group (`xdr:grpSp`) of the members at nesting `depth`, its child space the sheet's (EMU), so
/// each member keeps its place; members of a group inside it are written as that group.
fn write_group(s: &mut String, sheet: &Sheet, members: &[&Shape], depth: usize, next: &mut u32, ids: &mut PartIds) {
    *next += 1;
    // The group's key is its id (unique in the workbook, as a shape's is).
    let id = ids.take(members.first().and_then(|m| m.groups.get(depth)).copied().unwrap_or(0));
    let (x, y, w, h) = bounds(sheet, members);
    let _ = write!(
        s,
        "<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id=\"{}\" name=\"Group {}\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/><a:chOff x=\"{}\" y=\"{}\"/><a:chExt cx=\"{}\" cy=\"{}\"/></a:xfrm></xdr:grpSpPr>",
        id,
        *next - 1,
        emu(x),
        emu(y),
        emu(w),
        emu(h),
        emu(x),
        emu(y),
        emu(w),
        emu(h)
    );
    let mut inner = std::collections::HashSet::new();
    for sh in members {
        match sh.groups.get(depth + 1) {
            Some(&key) if depth < 32 => {
                if inner.insert(key) {
                    let sub: Vec<&Shape> = members.iter().copied().filter(|m| m.groups.get(depth + 1) == Some(&key)).collect();
                    write_group(s, sheet, &sub, depth + 1, next, ids);
                }
            }
            _ => {
                *next += 1;
                write_shape(s, sh, (ids.take(sh.id), *next - 1), anchor_box(sheet, &sh.anchor));
            }
        }
    }
    s.push_str("</xdr:grpSp>");
}

thread_local! {
    /// While a drawing part is written: each shape's object id to its drawing id there, for
    /// connectors' ends ([`write_drawing`] fills them in last).
    static DRAWING_IDS: std::cell::RefCell<std::collections::HashMap<u32, u32>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// A connector's ends as written before every shape's drawing id is known: placeholders that
/// [`fill_connection_ids`] replaces.
fn connection_xml(c: &ShapeConnection) -> String {
    let end =
        |tag: &str, e: &Option<ConnectionEnd>| e.map(|e| format!("<a:{tag} id=\"{{{{cxn:{}}}}}\" idx=\"{}\"/>", e.id, e.site)).unwrap_or_default();
    format!("<xdr:cNvCxnSpPr>{}{}</xdr:cNvCxnSpPr>", end("stCxn", &c.start), end("endCxn", &c.end))
}

/// `x` with each connector end's placeholder replaced by its shape's drawing id, or the end left
/// out when that shape was not written.
fn fill_connection_ids(x: String, ids: &std::collections::HashMap<u32, u32>) -> String {
    if !x.contains("{{cxn:") {
        return x;
    }
    let mut out = String::with_capacity(x.len());
    let mut rest = x.as_str();
    while let Some(at) = rest.find("{{cxn:") {
        let Some(close) = rest[at..].find("}}") else { break };
        let id: Option<u32> = rest[at + 6..at + close].parse().ok();
        match id.and_then(|id| ids.get(&id)) {
            Some(written) => {
                out.push_str(&rest[..at]);
                out.push_str(&written.to_string());
                rest = &rest[at + close + 2..];
            }
            None => {
                // Drop the whole `<a:stCxn …/>` element.
                let start = rest[..at].rfind('<').unwrap_or(at);
                out.push_str(&rest[..start]);
                let end = rest[at..].find("/>").map_or(rest.len(), |e| at + e + 2);
                rest = &rest[end..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A shape whose box on the sheet is `bx` (pixels): a `xdr:sp`, or a `xdr:cxnSp` for a connector.
/// `id` is its drawing id (`cNvPr id`), `n` the number in its name (`Shape n`).
fn write_shape(s: &mut String, sh: &Shape, (id, n): (u32, u32), bx: (f64, f64, f64, f64)) {
    DRAWING_IDS.with(|m| m.borrow_mut().insert(sh.id, id));
    let start = s.len();
    write_shape_as_sp(s, sh, (id, n), bx);
    // A connector is a `xdr:cxnSp`: its non-visual properties name its ends, and it has no text.
    if let Some(c) = &sh.connection {
        let mut part = s.split_off(start);
        part = part
            .replacen("<xdr:sp macro=\"\" textlink=\"\">", "<xdr:cxnSp macro=\"\">", 1)
            .replacen("<xdr:nvSpPr>", "<xdr:nvCxnSpPr>", 1)
            .replacen("</xdr:nvSpPr>", "</xdr:nvCxnSpPr>", 1);
        if let Some(a) = part.find("<xdr:cNvSpPr") {
            let end = part[a..].find("</xdr:cNvSpPr>").map(|e| a + e + "</xdr:cNvSpPr>".len()).or_else(|| part[a..].find("/>").map(|e| a + e + 2));
            if let Some(end) = end {
                part.replace_range(a..end, &connection_xml(c));
            }
        }
        if let (Some(a), Some(b)) = (part.find("<xdr:txBody>"), part.find("</xdr:txBody>")) {
            part.replace_range(a..b + "</xdr:txBody>".len(), "");
        }
        if let Some(a) = part.rfind("</xdr:sp>") {
            part.replace_range(a..a + "</xdr:sp>".len(), "</xdr:cxnSp>");
        }
        s.push_str(&part);
    }
}

/// One `xdr:sp` whose box on the sheet is `bx` (pixels).
fn write_shape_as_sp(s: &mut String, sh: &Shape, (id, n): (u32, u32), bx: (f64, f64, f64, f64)) {
    if sh.kind == ShapeKind::Ink {
        write_ink(s, sh, (id, n), bx);
        return;
    }
    if sh.kind == ShapeKind::Icon {
        crate::converted::object(Conversion::Icon, sh.id, ());
    }
    let tx = sh.kind == ShapeKind::TextBox;
    let _ = write!(
        s,
        "<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"Shape {}\"/><xdr:cNvSpPr{}/></xdr:nvSpPr><xdr:spPr><a:xfrm",
        n,
        if tx { " txBox=\"1\"" } else { "" },
    );
    let rot = quant::angle_units(sh.rotation);
    if rot != 0 {
        let _ = write!(s, " rot=\"{rot}\"");
    }
    if sh.flip_h {
        s.push_str(" flipH=\"1\"");
    }
    if sh.flip_v {
        s.push_str(" flipV=\"1\"");
    }
    let (w_emu, h_emu) = (emu(bx.2.max(0.0)), emu(bx.3.max(0.0)));
    let _ = write!(s, "><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{w_emu}\" cy=\"{h_emu}\"/></a:xfrm>", emu(bx.0), emu(bx.1));
    match &sh.geometry {
        Geom::Custom { paths, source } => {
            match source.as_deref().and_then(|src| kition_office_core::custgeom::source_if_current(src, paths, w_emu as f64, h_emu as f64)) {
                Some(src) => s.push_str(src),
                None => kition_office_core::custgeom::write_cust_geom(s, paths),
            }
        }
        Geom::Preset { preset, adjust } => {
            let name = if preset.is_empty() { "rect" } else { preset.as_str() };
            // The guides as the file wrote them while the adjust values are still theirs.
            let guides = if !sh.adjust_kept.is_empty() && adjust_of(&sh.adjust_kept) == *adjust { sh.adjust_kept.clone() } else { guides_of(adjust) };
            let _ = write!(s, "<a:prstGeom prst=\"{}\"><a:avLst>", esc_attr(name));
            for g in &guides {
                let _ = write!(s, "<a:gd name=\"{}\" fmla=\"{}\"/>", esc_attr(&g.name), esc_attr(&g.fmla));
            }
            s.push_str("</a:avLst></a:prstGeom>");
        }
    }
    s.push_str(&dml::fill_xml(&sh.fill, sh.gradient_kept.as_ref()));
    // A style that gives a pen (`a:lnRef` past 0) would draw one where the shape has none.
    let styled_pen = sh
        .style_refs
        .as_deref()
        .and_then(|src| crate::xml::parse(src.as_bytes()).ok())
        .and_then(|st| st.child("lnRef").and_then(|r| r.attr_u32("idx")))
        .is_some_and(|idx| idx > 0);
    if !sh.stroke.is_empty() || styled_pen {
        s.push_str(&dml::line_xml(&sh.stroke, sh.stroke_gradient_kept.as_ref()));
    }
    s.push_str(&dml::effects_xml(&sh.effects));
    s.push_str("</xdr:spPr>");
    if let Some(st) = &sh.style_refs {
        s.push_str(st);
    }
    // The body as the file wrote it while reading it still gives the shape's text.
    match sh.text_kept.as_deref().filter(|src| crate::xml::parse(src.as_bytes()).is_ok_and(|tb| dml::read_text_body(&tb) == sh.text)) {
        Some(src) => s.push_str(src),
        None if sh.text != TextBody::default() => s.push_str(&dml::text_body_xml(&sh.text)),
        None => {}
    }
    s.push_str("</xdr:sp>");
}

/// The drawing ids (`cNvPr id`) of one drawing part: each object's own id when it is one (from 1)
/// not yet written in the part, else a number after every id of the part.
struct PartIds {
    used: std::collections::HashSet<u32>,
    max: u32,
}

impl PartIds {
    fn new(objs: &[Obj<'_>]) -> PartIds {
        let max = objs
            .iter()
            .map(|o| match o {
                Obj::Image(img, _) => img.id,
                Obj::Chart(ch, _) => ch.id,
                Obj::Shape(sh) => sh.groups.iter().copied().fold(sh.id, u32::max),
                Obj::Diagram(d, _) => d.id,
            })
            .max()
            .unwrap_or(0);
        PartIds { used: std::collections::HashSet::new(), max }
    }

    fn take(&mut self, own: u32) -> u32 {
        if own >= 1 && self.used.insert(own) {
            return own;
        }
        loop {
            self.max = self.max.saturating_add(1);
            if self.used.insert(self.max) || self.max == u32::MAX {
                return self.max;
            }
        }
    }
}

/// The drawing part for a sheet's objects (relationship ids already assigned).
pub fn write_drawing(sheet: &Sheet, objs: &[Obj<'_>]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">",
    );
    // Names count the objects (`Shape 1`, `Picture 2`); ids are the objects' own (unique in the
    // workbook, so in the part), which a reader keeps.
    let mut next = 1u32;
    let mut ids = PartIds::new(objs);
    let mut written_groups = std::collections::HashSet::new();
    DRAWING_IDS.with(|m| m.borrow_mut().clear());
    let all = sheet.all_shown();
    for o in objs {
        if let Obj::Shape(sh) = o
            && let Some(&key) = sh.groups.first()
        {
            // A group, written once around all its members, where its first member is.
            if written_groups.insert(key) {
                let members: Vec<&Shape> = objs
                    .iter()
                    .filter_map(|o| match o {
                        Obj::Shape(m) if m.groups.first() == Some(&key) => Some(*m),
                        _ => None,
                    })
                    .collect();
                let bx = bounds(sheet, &members);
                let (open, close) = anchor_open(sheet, &anchor_at(sheet, bx, &sh.anchor));
                s.push_str(&open);
                write_group(&mut s, sheet, &members, 0, &mut next, &mut ids);
                s.push_str("<xdr:clientData/>");
                s.push_str(close);
            }
            continue;
        }
        next += 1;
        let n = next - 1;
        let id = ids.take(match o {
            Obj::Image(img, _) => img.id,
            Obj::Chart(ch, _) => ch.id,
            Obj::Shape(sh) => sh.id,
            Obj::Diagram(d, _) => d.id,
        });
        let close_tag;
        match o {
            Obj::Image(img, rid) => {
                let (open, close) = anchor_open(if img.anchor.mode == AnchorMode::MoveAndSize { &all } else { sheet }, &img.anchor);
                let (_, _, width, height) = sheet.shown_box(&img.anchor);
                close_tag = close;
                s.push_str(&open);
                let _ = write!(
                    s,
                    "<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{id}\" name=\"Picture {}\" descr=\"{}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"{rid}\"{}>{}<a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>",
                    n,
                    esc_attr(&img.alt),
                    {
                        // Its corrections, then its extensions as written.
                        let inner = dml::picture_adjust_xml(&img.adjust)
                            + &img.blip_ext.as_ref().map(|ext| format!("<a:extLst>{ext}</a:extLst>")).unwrap_or_default();
                        if inner.is_empty() { "/".to_owned() } else { format!(">{inner}</a:blip") }
                    },
                    dml::src_rect_xml(&img.crop),
                    xfrm(&Anchor { width: width as f32, height: height as f32, ..img.anchor }, "a:xfrm")
                );
            }
            Obj::Chart(ch, rid) if crate::chartex::is_chartex(kition_sheet_model::Plot::of(ch)) => {
                // Chartex frames come with a fallback for readers that don't know them.
                let (open, close) = anchor_open(sheet, &ch.anchor);
                close_tag = close;
                s.push_str(&open);
                let (prefix, ns) = crate::chartex::requires(kition_sheet_model::Plot::of(ch));
                let _ = write!(
                    s,
                    "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:{prefix}=\"{ns}\" Requires=\"{prefix}\"><xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{id}\" name=\"Chart {}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>{}<a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/drawing/2014/chartex\"><cx:chart xmlns:cx=\"http://schemas.microsoft.com/office/drawing/2014/chartex\" r:id=\"{rid}\"/></a:graphicData></a:graphic></xdr:graphicFrame></mc:Choice><mc:Fallback><xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"0\" name=\"\"/><xdr:cNvSpPr><a:spLocks noTextEdit=\"1\"/></xdr:cNvSpPr></xdr:nvSpPr><xdr:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\"/><a:t>This chart type can't be shown by this application.</a:t></a:r></a:p></xdr:txBody></xdr:sp></mc:Fallback></mc:AlternateContent>",
                    n,
                    xfrm(&ch.anchor, "xdr:xfrm"),
                    xfrm(&ch.anchor, "a:xfrm")
                );
            }
            Obj::Chart(ch, rid) => {
                let (open, close) = anchor_open(sheet, &ch.anchor);
                close_tag = close;
                s.push_str(&open);
                let _ = write!(
                    s,
                    "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{id}\" name=\"Chart {}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>{}<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart r:id=\"{rid}\"/></a:graphicData></a:graphic></xdr:graphicFrame>",
                    n,
                    xfrm(&ch.anchor, "xdr:xfrm")
                );
            }
            Obj::Shape(sh) => {
                let (open, close) = anchor_open(sheet, &sh.anchor);
                close_tag = close;
                s.push_str(&open);
                write_shape(&mut s, sh, (id, n), anchor_box(sheet, &sh.anchor));
            }
            Obj::Diagram(d, ids) => {
                let (open, close) = anchor_open(sheet, &d.anchor);
                close_tag = close;
                s.push_str(&open);
                let name = if d.name.is_empty() { format!("Diagram {n}") } else { d.name.clone() };
                let _ = write!(
                    s,
                    "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{id}\" name=\"{}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>{}<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"><dgm:relIds xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"",
                    esc_attr(&name),
                    xfrm(&d.anchor, "xdr:xfrm")
                );
                for (attr, rid) in ids {
                    let _ = write!(s, " r:{attr}=\"{rid}\"");
                }
                s.push_str("/></a:graphicData></a:graphic></xdr:graphicFrame>");
            }
        }
        s.push_str("<xdr:clientData/>");
        s.push_str(close_tag);
    }
    s.push_str("</xdr:wsDr>");
    let ids = DRAWING_IDS.with(|m| std::mem::take(&mut *m.borrow_mut()));
    fill_connection_ids(s, &ids)
}

/// File extension for an image MIME type.
pub fn image_ext(mime: &str, data: &[u8]) -> &'static str {
    match mime.to_ascii_lowercase().as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpeg",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        "image/svg+xml" => "svg",
        "image/x-emf" => "emf",
        "image/x-wmf" => "wmf",
        "image/webp" => "webp",
        _ => {
            if data.starts_with(b"\x89PNG") {
                "png"
            } else if data.starts_with(&[0xFF, 0xD8]) {
                "jpeg"
            } else if data.starts_with(b"GIF8") {
                "gif"
            } else {
                "png"
            }
        }
    }
}

pub fn image_content_type(ext: &str) -> &'static str {
    match ext {
        "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        "webp" => "image/webp",
        _ => "image/png",
    }
}

// ---------------------------------------------------------------- shape text, for drawing

/// Where a shape's text sits across or down its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextPlace {
    #[default]
    Start,
    Middle,
    End,
}

/// One run of a shape's text with its look.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeTextRun {
    pub text: String,
    /// Points.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Its paint: the run's colour (a gradient's first stop), else the style's text colour.
    pub color: kition_sheet_model::stored::Color,
    pub font: Option<String>,
}

/// One paragraph of a shape's text (a line break starts another).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeTextPara {
    pub align: TextPlace,
    pub runs: Vec<ShapeTextRun>,
    /// The size (points) of an empty paragraph's line.
    pub size: f32,
    /// Line spacing: a multiple of the font's line, or exact points.
    pub line_multiple: f32,
    pub line_points: Option<f32>,
    /// Space before the paragraph and left indent, in points.
    pub space_before: f32,
    pub indent: f32,
}

/// A shape's text as it is drawn: paragraphs, their place down the box, and the box's insets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeText {
    pub paras: Vec<ShapeTextPara>,
    pub anchor: TextPlace,
    /// Left, top, right, bottom insets in points.
    pub insets: [f32; 4],
    pub wrap: bool,
    /// Art text's preset text warp (`KitDrawing` 1.3 DR26): its name and adjust values; the text
    /// bends with it.
    pub warp: Option<(String, Vec<(String, f64)>)>,
    /// The outline whose own area holds the text, where that is smaller than the shape's box.
    pub outline: Option<TextOutline>,
}

/// A preset outline that has an area for text of its own (an ellipse, an arrow, a callout), as it stands on
/// the sheet. The text itself stays upright.
#[derive(Clone, Debug, PartialEq)]
pub struct TextOutline {
    pub preset: String,
    pub adjust: Vec<f64>,
    pub flip_h: bool,
    pub flip_v: bool,
    /// How many quarters of a turn clockwise, 0 to 3.
    pub quarters: u8,
}

/// The style references an inserted shape gets (`xdr:style`): its outline and fill from
/// the theme's first accent, its text in the theme's body font, white (lt1).
pub const DEFAULT_SHAPE_STYLE: &str = "<xdr:style><a:lnRef idx=\"2\"><a:schemeClr val=\"accent1\"><a:shade val=\"50000\"/></a:schemeClr></a:lnRef><a:fillRef idx=\"1\"><a:schemeClr val=\"accent1\"/></a:fillRef><a:effectRef idx=\"0\"><a:schemeClr val=\"accent1\"/></a:effectRef><a:fontRef idx=\"minor\"><a:schemeClr val=\"lt1\"/></a:fontRef></xdr:style>";

/// How a shape's text is drawn, from its stored text: what the text leaves out is DrawingML's
/// default, 11 points, the insets 0.1 inch across and 0.05 inch down, wrapped, at the top, each
/// paragraph to the left (a shape made in Kition stores its middle and centre:
/// `Shape::kit_text`), in the colour its style's font reference gives (`xdr:style/a:fontRef`),
/// else black. A paragraph's and its runs' unset properties come from the
/// body's list style at its level.
pub fn shape_text(sh: &Shape) -> ShapeText {
    use kition_sheet_model::stored::{Align, RunKind, Spacing, Strikethrough, Underline, VerticalAlign};
    // An icon's text names it and an ink stroke's holds its points: neither is shown.
    if matches!(sh.kind, ShapeKind::Icon | ShapeKind::Ink) {
        return ShapeText::default();
    }
    let body = &sh.text;
    let styled = sh
        .style_refs
        .as_deref()
        .and_then(|src| crate::xml::parse(src.as_bytes()).ok())
        .and_then(|st| st.child("fontRef").and_then(dml::read_color))
        .unwrap_or_else(|| kition_sheet_model::stored::Color::rgb(kition_sheet_model::stored::Rgb(0, 0, 0)));
    let anchor = match body.vertical_align {
        Some(VerticalAlign::Center) => TextPlace::Middle,
        Some(VerticalAlign::Bottom) => TextPlace::End,
        _ => TextPlace::Start,
    };
    let insets = body.resolved_insets().map(|v| v.clamp(0.0, 4000.0) as f32);
    let warp = body
        .warp
        .as_ref()
        .filter(|w| w.preset != "textNoShape" && w.preset != "textPlain")
        .map(|w| (w.preset.clone(), w.adjust.iter().filter(|(_, v)| v.is_finite()).take(8).map(|(k, v)| (k.clone(), *v)).collect()));
    let mut paras = Vec::new();
    for p in body.paragraphs.iter().take(10_000) {
        let mut props = p.props.clone();
        let mut run_defaults = kition_sheet_model::stored::RunProps::default();
        for level in [body.list_style.level(p.level), body.list_style.default_level.as_deref()].into_iter().flatten() {
            props.inherit(&level.para);
            run_defaults.inherit(&level.run);
        }
        let align = match props.align {
            Some(Align::Center) => TextPlace::Middle,
            Some(Align::Right) => TextPlace::End,
            // `auto` follows the paragraph's direction.
            Some(Align::Auto) if props.rtl == Some(true) => TextPlace::End,
            _ => TextPlace::Start,
        };
        let (line_multiple, line_points) = match props.line_spacing {
            Some(Spacing::Lines { value }) => (value.clamp(0.1, 10.0) as f32, None),
            // At least n points: drawn at its points, as the file writes it.
            Some(Spacing::Points { value } | Spacing::AtLeast { value }) => (1.0, Some(value.clamp(0.0, 2000.0) as f32)),
            Some(Spacing::Auto) | None => (1.0, None),
        };
        let space_before = match props.space_before {
            Some(Spacing::Points { value } | Spacing::AtLeast { value }) => value.clamp(0.0, 2000.0) as f32,
            _ => 0.0,
        };
        let indent = props.margin_left.map_or(0.0, |v| v.clamp(0.0, 4000.0) as f32);
        let look = |r: &kition_sheet_model::stored::RunProps, text: String| {
            let mut r = r.clone();
            r.inherit(&run_defaults);
            let color = match &r.fill {
                Some(Fill::Solid(c)) if !c.is_auto() => c.clone(),
                Some(Fill::Gradient(g)) => g.stops.first().map_or_else(|| styled.clone(), |s| s.color.clone()),
                Some(Fill::Pattern(pt)) => pt.fg.clone(),
                _ => styled.clone(),
            };
            ShapeTextRun {
                text,
                size: r.font_size.map_or(11.0, |v| v.clamp(1.0, 4000.0) as f32),
                bold: r.bold.unwrap_or(false),
                italic: r.italic.unwrap_or(false),
                underline: r.underline.is_some_and(|u| u != Underline::None),
                strike: r.strikethrough.is_some_and(|s| s != Strikethrough::None),
                color,
                font: r.font_family.or(r.font_family_east_asian),
            }
        };
        let empty_size = look(&p.end_props, String::new()).size;
        let mut line = ShapeTextPara { align, runs: Vec::new(), size: empty_size, line_multiple, line_points, space_before, indent };
        for r in &p.runs {
            if r.kind == RunKind::Break {
                // A line break: the line so far is a paragraph of its own, without space before.
                let next = ShapeTextPara { runs: Vec::new(), space_before: 0.0, size: look(&r.props, String::new()).size, ..line.clone() };
                let done = std::mem::replace(&mut line, next);
                paras.push(ShapeTextPara { size: done.runs.first().map_or(done.size, |r| r.size), ..done });
                continue;
            }
            line.runs.push(look(&r.props, r.text.clone()));
        }
        paras.push(ShapeTextPara { size: line.runs.first().map_or(line.size, |r| r.size), ..line });
    }
    // Turned by another angle, the shape has its whole box for the upright text.
    let quarters = (sh.rotation / 90.0).round();
    let outline = sh.geometry.preset_name().filter(|name| *name != "rect" && (sh.rotation - quarters * 90.0).abs() < 1.0).map(|name| TextOutline {
        preset: name.to_owned(),
        adjust: sh.geometry.adjust_values(),
        flip_h: sh.flip_h,
        flip_v: sh.flip_v,
        quarters: quarters.rem_euclid(4.0) as u8,
    });
    ShapeText { paras, anchor, insets, wrap: body.wrap.unwrap_or(true), warp, outline }
}
