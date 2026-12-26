//! Drawing shapes on synthetic packages: groups (nested, with their child spaces), custom
//! geometry, transparency, gradients, pens, kept text bodies and style references, one-cell
//! anchors, written back and read again.

use std::io::Read;

use kition_sheet_core::CellRef;
use kition_sheet_model::stored::{
    Color as Paint, ColorMod, Dash, DashPreset, Fill, Geom, Line, LineCap, LineEnd, LineEndKind, LineJoin, Rgb, SchemeSlot, TextBody,
};
use kition_sheet_model::{AnchorMode, Shape, ShapeKind, Sheet, Workbook};

use super::minimal;
use crate::{read_xlsx, write_xlsx};

const NS: &str = r#"xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// A one-sheet package whose drawing holds `anchors`; the sheet's rows and columns are 20 × 64
/// pixels (15 points, the default width).
pub(super) fn with_drawing(anchors: &str) -> Vec<u8> {
    with_drawing_in("", anchors)
}

/// [`with_drawing`] on a sheet whose columns are `cols` (`<cols>…</cols>`).
fn with_drawing_in(cols: &str, anchors: &str) -> Vec<u8> {
    let drawing = format!(r#"<?xml version="1.0"?><xdr:wsDr {NS}>{anchors}</xdr:wsDr>"#);
    let srels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/></Relationships>"#;
    minimal(
        &format!(r#"<sheetFormatPr defaultRowHeight="15"/>{cols}<sheetData/><drawing r:id="rId1"/>"#),
        &[("xl/worksheets/_rels/sheet1.xml.rels", srels), ("xl/drawings/drawing1.xml", &drawing)],
        "",
        "",
    )
}

pub(super) fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn sheet(wb: &Workbook) -> &Sheet {
    wb.sheet(0).unwrap()
}

/// Whether two shapes are the same, their places within a hundredth of a pixel.
fn assert_same(x: &Shape, y: &Shape) {
    let close = |p: f32, q: f32| (p - q).abs() < 0.01;
    assert!(
        x.anchor.cell == y.anchor.cell
            && close(x.anchor.dx, y.anchor.dx)
            && close(x.anchor.dy, y.anchor.dy)
            && close(x.anchor.width, y.anchor.width)
            && close(x.anchor.height, y.anchor.height)
            && x.anchor.mode == y.anchor.mode
            && x.anchor.one_cell == y.anchor.one_cell,
        "{:?} became {:?}",
        x.anchor,
        y.anchor
    );
    assert_eq!(Shape { id: 0, anchor: y.anchor, ..x.clone() }, Shape { id: 0, ..y.clone() });
}

/// Reads, writes and reads again: the shapes must come back the same.
fn round_trip(bytes: &[u8]) -> (Workbook, Workbook, Vec<u8>) {
    let (first, _) = read_xlsx(bytes).unwrap();
    let saved = write_xlsx(&first).unwrap();
    let (second, _) = read_xlsx(&saved).unwrap();
    assert_eq!(sheet(&first).shapes.len(), sheet(&second).shapes.len());
    for (x, y) in sheet(&first).shapes.iter().zip(&sheet(&second).shapes) {
        assert_same(x, y);
    }
    (first, second, saved)
}

fn sp(id: u32, x: i64, y: i64, cx: i64, cy: i64, fill: &str) -> String {
    format!(
        r#"<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="{id}" name="s{id}"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{fill}"/></a:solidFill></xdr:spPr></xdr:sp>"#
    )
}

const EMU: i64 = 9525;

#[test]
fn grouped_shapes_are_read_in_place_and_written_back_as_groups() {
    // A group at C3 of 200 × 100 px whose child space is twice as large, holding a shape and a
    // nested group, itself shifting its child space by (1000, 1000) px.
    let nested = format!(
        r#"<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="5" name="inner"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="{}" y="0"/><a:ext cx="{}" cy="{}"/><a:chOff x="{}" y="{}"/><a:chExt cx="{}" cy="{}"/></a:xfrm></xdr:grpSpPr>{}{}</xdr:grpSp>"#,
        200 * EMU,
        200 * EMU,
        200 * EMU,
        1000 * EMU,
        1000 * EMU,
        200 * EMU,
        200 * EMU,
        sp(6, 1000 * EMU, 1000 * EMU, 100 * EMU, 100 * EMU, "00FF00"),
        sp(7, 1100 * EMU, 1100 * EMU, 100 * EMU, 100 * EMU, "0000FF"),
    );
    let group = format!(
        r#"<xdr:oneCellAnchor><xdr:from><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="{}" cy="{}"/><xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="2" name="outer"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/><a:chOff x="0" y="0"/><a:chExt cx="{}" cy="{}"/></a:xfrm></xdr:grpSpPr>{}{}</xdr:grpSp><xdr:clientData/></xdr:oneCellAnchor>"#,
        200 * EMU,
        100 * EMU,
        200 * EMU,
        100 * EMU,
        400 * EMU,
        200 * EMU,
        sp(3, 0, 0, 200 * EMU, 100 * EMU, "FF0000"),
        nested,
    );
    let (wb, second, saved) = round_trip(&with_drawing(&group));
    let s = sheet(&wb);
    assert_eq!(s.shapes.len(), 3);
    let (x0, y0) = (s.col_left(2), s.row_top(2));
    let px = |sh: &Shape| {
        (
            s.col_left(sh.anchor.cell.col) + f64::from(sh.anchor.dx) - x0,
            s.row_top(sh.anchor.cell.row) + f64::from(sh.anchor.dy) - y0,
            sh.anchor.width,
            sh.anchor.height,
        )
    };
    // Halved: the child space is 400 × 200 for a 200 × 100 group.
    let r = px(&s.shapes[0]);
    assert!(r.0.abs() < 1e-3 && r.1.abs() < 1e-3 && (r.2, r.3) == (100.0, 50.0), "{r:?}");
    // Group keys are object ids: one outer group, and a nested one inside it, none a shape's id.
    let outer = s.shapes[0].groups.clone();
    assert_eq!(outer.len(), 1);
    assert!(s.shapes.iter().flat_map(|sh| sh.groups.iter()).all(|k| s.shapes.iter().all(|sh| sh.id != *k)));
    // The nested group sits at 200 in the outer child space (100 px on the sheet) and maps its
    // own (1000, 1000)–(1200, 1200) onto 200 × 200 of the outer space (100 × 100 px).
    let a = px(&s.shapes[1]);
    assert!((a.0 - 100.0).abs() < 1e-3 && a.1.abs() < 1e-3 && (a.2 - 50.0).abs() < 1e-3, "{a:?}");
    let b = px(&s.shapes[2]);
    assert!((b.0 - 150.0).abs() < 1e-3 && (b.1 - 50.0).abs() < 1e-3, "{b:?}");
    assert_eq!(s.shapes[1].groups.len(), 2);
    assert_eq!(s.shapes[1].groups[0], outer[0]);
    assert_eq!(s.shapes[2].groups, s.shapes[1].groups);
    assert_ne!(s.shapes[1].groups[1], outer[0]);
    assert!(s.shapes.iter().all(|sh| sh.anchor.mode == AnchorMode::MoveOnly));
    // Written as one anchor holding the group and its nested group.
    let xml = part(&saved, "xl/drawings/drawing1.xml");
    assert_eq!(xml.matches("<xdr:grpSp>").count(), 2, "{xml}");
    assert_eq!(xml.matches("<xdr:oneCellAnchor>").count(), 1, "{xml}");
    let again = sheet(&second);
    assert_eq!(again.shapes[2].groups.len(), 2);
    assert_eq!(again.shapes[1].groups, again.shapes[2].groups);
    assert_eq!(again.shapes[0].groups, vec![again.shapes[1].groups[0]]);
}

/// A shape anchored from one marker to another, each a column, its offset, a row and its offset.
fn two_cell(id: u32, from: [i64; 4], to: [i64; 4]) -> String {
    let marker = |name: &str, [col, dx, row, dy]: [i64; 4]| {
        format!("<xdr:{name}><xdr:col>{col}</xdr:col><xdr:colOff>{dx}</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>{dy}</xdr:rowOff></xdr:{name}>")
    };
    let (from, to) = (marker("from", from), marker("to", to));
    format!("<xdr:twoCellAnchor>{from}{to}{}<xdr:clientData/></xdr:twoCellAnchor>", sp(id, 0, 0, EMU, EMU, "FF0000"))
}

/// The edges of columns 8.43 characters (71.94 px) wide are no whole EMU: an object between two
/// cells keeps both of its markers however often another object of the sheet changes and the drawing
/// is written again.
#[test]
fn an_untouched_two_cell_anchor_keeps_its_markers() {
    let anchors = [
        ([0, 100_000, 2, 3_000], [1, 50_000, 4, 9_001]),
        ([6, 209_965, 2, 0], [7, 199_595, 9, 7]),
        ([3, 121_993, 0, 1], [7, 79_919, 5, 100_001]),
        ([8, 217_296, 1, 0], [12, 209_568, 3, 0]),
    ];
    let drawn: String = (3..).zip(anchors).map(|(id, (from, to))| two_cell(id, from, to)).collect();
    let cols = r#"<cols><col min="1" max="40" width="8.43" customWidth="1"/></cols>"#;
    let mut bytes = with_drawing_in(cols, &format!("{}{drawn}", two_cell(2, [0, 0, 20, 0], [1, 0, 22, 0])));
    for round in 0..20u8 {
        let mut wb = read_xlsx(&bytes).unwrap().0;
        assert!((sheet(&wb).col_width(3) - 71.94).abs() < 0.001, "{}", sheet(&wb).col_width(3));
        let places = |wb: &Workbook| sheet(wb).shapes.iter().map(|shape| shape.anchor).collect::<Vec<_>>();
        let read = places(&wb);
        crate::normalize_file_units(&mut wb);
        assert_eq!(places(&wb), read, "round {round}: the places a file gives are in the file's own units already");
        wb.sheet_mut(0).unwrap().shapes[0].fill = Fill::Solid(Paint::rgb(Rgb(round, 0, 0)));
        bytes = write_xlsx(&wb).unwrap();
        let xml = part(&bytes, "xl/drawings/drawing1.xml");
        for (id, (from, to)) in (3..).zip(anchors) {
            let whole = two_cell(id, from, to);
            let markers = whole.split("<xdr:sp>").next().unwrap();
            assert!(xml.contains(markers), "round {round}: {markers} in {xml}");
        }
    }
}

/// An object from row 1 to row 600,001 is 12.8 million pixels high (rows of 16 points): no limit of
/// one marker's offset cuts it.
#[test]
fn a_two_cell_anchor_is_as_long_as_its_rows() {
    let (mut wb, second, _) = round_trip(&with_drawing(&two_cell(2, [1, 0, 0, 0], [3, 0, 600_000, 0])));
    crate::normalize_file_units(&mut wb);
    for wb in [&wb, &second] {
        assert_eq!(sheet(wb).shapes[0].anchor.height, 12_800_000.0);
    }
}

/// A group's width, 15,986 2/3 px here, is no exact `f32`; its members are still read at the place
/// the file names, to the EMU, however far from the group's edge.
#[test]
fn the_members_of_a_wide_group_are_read_to_the_emu() {
    let (width, height, x) = (152_273_000, 381_000, 76_730_225);
    let group = format!(
        r#"<xdr:oneCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="{width}" cy="{height}"/><xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="2" name="wide"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/><a:chOff x="0" y="0"/><a:chExt cx="{width}" cy="{height}"/></a:xfrm></xdr:grpSpPr>{}{}</xdr:grpSp><xdr:clientData/></xdr:oneCellAnchor>"#,
        sp(3, 0, 0, 635_000, height, "FF0000"),
        sp(4, x, 0, 635_000, height, "00FF00"),
    );
    let (wb, second, _) = round_trip(&with_drawing(&group));
    for wb in [&wb, &second] {
        let s = sheet(wb);
        let anchor = s.shapes[1].anchor;
        let left = (s.col_left(anchor.cell.col) + f64::from(anchor.dx)) * EMU as f64;
        assert!((left - x as f64).abs() < 0.5, "{left}: {anchor:?}");
        assert_eq!(anchor.width, (635_000.0 / EMU as f64) as f32);
    }
}

#[test]
fn a_turned_and_mirrored_group_turns_its_members() {
    // A group turned a quarter and flipped: its member keeps its size and takes the turn.
    let group = format!(
        r#"<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="{}" cy="{}"/><xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="2" name="g"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm rot="5400000" flipH="1"><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/><a:chOff x="0" y="0"/><a:chExt cx="{}" cy="{}"/></a:xfrm></xdr:grpSpPr>{}</xdr:grpSp><xdr:clientData/></xdr:oneCellAnchor>"#,
        100 * EMU,
        100 * EMU,
        100 * EMU,
        100 * EMU,
        100 * EMU,
        100 * EMU,
        sp(3, 0, 0, 100 * EMU, 50 * EMU, "FF0000"),
    );
    let (wb, _, _) = round_trip(&with_drawing(&group));
    let sh = &sheet(&wb).shapes[0];
    assert_eq!((sh.anchor.width, sh.anchor.height), (100.0, 50.0));
    // Mirrored by the group: the member is mirrored too (up-down after the turn).
    assert!(sh.flip_v && !sh.flip_h);
    assert!(sh.rotation == 90.0 || sh.rotation == 270.0, "{}", sh.rotation);
    assert!(sh.anchor.one_cell);
}

#[test]
fn custom_geometry_is_kept_with_its_guides_and_redrawn_when_edited() {
    let shape = r#"<xdr:oneCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="952500" cy="476250"/>
      <xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2" name="path"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm>
        <a:custGeom><a:avLst/><a:gdLst><a:gd name="mid" fmla="*/ w 1 2"/></a:gdLst><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="0" b="0"/>
          <a:pathLst><a:path w="200" h="100"><a:moveTo><a:pt x="0" y="100"/></a:moveTo><a:lnTo><a:pt x="mid" y="0"/></a:lnTo><a:lnTo><a:pt x="200" y="100"/></a:lnTo><a:close/></a:path>
          <a:path w="200" h="100" fill="none" stroke="0"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:cubicBezTo><a:pt x="50" y="0"/><a:pt x="150" y="100"/><a:pt x="200" y="100"/></a:cubicBezTo></a:path></a:pathLst></a:custGeom>
        <a:noFill/><a:ln w="9525"><a:solidFill><a:srgbClr val="B4C6E7"/></a:solidFill><a:miter lim="800000"/></a:ln></xdr:spPr></xdr:sp><xdr:clientData/></xdr:oneCellAnchor>"#;
    let (wb, _, saved) = round_trip(&with_drawing(shape));
    let sh = &sheet(&wb).shapes[0];
    let Geom::Custom { paths, source } = &sh.geometry else { panic!("{:?}", sh.geometry) };
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[0].d, "M 0 100 L 100 0 L 200 100 Z");
    assert_eq!((paths[1].filled, paths[1].stroked), (false, false));
    assert!(source.as_deref().is_some_and(|s| s.contains("fmla=\"*/ w 1 2\"")));
    // The pen in points, its miter limit a multiple of its width.
    assert_eq!((sh.stroke.join, sh.stroke.miter_limit, sh.stroke.width), (Some(LineJoin::Miter), Some(8.0), Some(0.75)));
    let xml = part(&saved, "xl/drawings/drawing1.xml");
    assert!(xml.contains(r#"<a:gd name="mid" fmla="*/ w 1 2"/>"#), "the guides are written back: {xml}");
    assert!(!xml.contains("prstGeom"), "{xml}");
    assert!(xml.contains(r#"<xdr:oneCellAnchor>"#));

    // Edited paths are written as plain paths (the guides no longer describe them).
    let mut wb = wb;
    if let Geom::Custom { paths, .. } = &mut wb.sheet_mut(0).unwrap().shapes[0].geometry {
        paths[0].d = "M 0 0 L 200 0 L 200 100 Z".into();
    }
    let saved = write_xlsx(&wb).unwrap();
    let xml = part(&saved, "xl/drawings/drawing1.xml");
    assert!(!xml.contains("fmla") && xml.contains(r#"<a:pt x="200" y="0"/>"#), "{xml}");
    let (back, _) = read_xlsx(&saved).unwrap();
    let Geom::Custom { paths, .. } = &sheet(&back).shapes[0].geometry else { panic!() };
    assert_eq!(paths[0].d, "M 0 0 L 200 0 L 200 100 Z");
}

#[test]
fn transparency_gradients_and_pens_are_kept() {
    let shape = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>4</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>
      <xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2" name="a"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>
        <a:solidFill><a:schemeClr val="accent2"><a:lumMod val="60000"/><a:lumOff val="40000"/><a:alpha val="35000"/></a:schemeClr></a:solidFill>
        <a:ln w="28575" cap="rnd"><a:solidFill><a:srgbClr val="C00000"><a:alpha val="50000"/></a:srgbClr></a:solidFill><a:prstDash val="sysDash"/><a:round/><a:headEnd type="oval"/><a:tailEnd type="stealth"/></a:ln></xdr:spPr></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>
      <xdr:twoCellAnchor><xdr:from><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>6</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>4</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>
      <xdr:sp><xdr:nvSpPr><xdr:cNvPr id="3" name="b"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
        <a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:srgbClr val="4472C4"/></a:gs><a:gs pos="100000"><a:srgbClr val="4472C4"><a:alpha val="0"/></a:srgbClr></a:gs></a:gsLst><a:lin ang="5400000" scaled="1"/></a:gradFill>
        </xdr:spPr></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#;
    let (wb, _, saved) = round_trip(&with_drawing(shape));
    let s = sheet(&wb);
    let a = &s.shapes[0];
    assert_eq!((a.kind, a.preset()), (ShapeKind::Shape, Some("ellipse")));
    let lighter = Paint::theme(SchemeSlot::Accent2).with(ColorMod::LumMod(60_000)).with(ColorMod::LumOff(40_000)).with_alpha(0.35);
    assert_eq!(a.fill, Fill::Solid(lighter));
    assert_eq!((a.stroke.fill.clone(), a.stroke.width), (Some(Fill::Solid(Paint::rgb(Rgb(0xC0, 0, 0)).with_alpha(0.5))), Some(2.25)));
    assert_eq!(
        (a.stroke.cap, a.stroke.dash.clone(), a.stroke.join),
        (Some(LineCap::Round), Some(Dash::Preset(DashPreset::ShortDash)), Some(LineJoin::Round))
    );
    assert_eq!((a.stroke.head.map(|e| e.kind), a.stroke.tail.map(|e| e.kind)), (Some(LineEndKind::Oval), Some(LineEndKind::Stealth)));
    let Fill::Gradient(g) = &s.shapes[1].fill else { panic!("{:?}", s.shapes[1].fill) };
    assert_eq!((g.angle, g.scaled, g.rotate_with_shape, g.stops.len()), (90.0, true, true, 2));
    assert_eq!((g.stops[1].pos, g.stops[1].color.alpha), (1.0, Some(0.0)));
    assert_eq!(s.shapes[1].gradient_kept, None, "both attributes were written");
    // A theme colour stays a theme colour, its lighter variant as the format stores it.
    let xml = part(&saved, "xl/drawings/drawing1.xml");
    assert!(
        xml.contains(r#"<a:schemeClr val="accent2"><a:lumMod val="60000"/><a:lumOff val="40000"/><a:alpha val="35000"/></a:schemeClr>"#),
        "{xml}"
    );
}

#[test]
fn a_text_body_is_kept_while_its_text_is_and_lends_its_look_to_new_text() {
    let shape = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>4</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>
      <xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2" name="t"/><xdr:cNvSpPr txBox="1"/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></xdr:spPr>
        <xdr:txBody><a:bodyPr vert="horz" lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"/><a:lstStyle/>
          <a:p><a:pPr algn="ctr"><a:lnSpc><a:spcPct val="109000"/></a:lnSpc></a:pPr><a:r><a:rPr lang="zh-CN" sz="1400" b="1" spc="-10"><a:solidFill><a:srgbClr val="1F3864"><a:alpha val="100000"/></a:srgbClr></a:solidFill><a:latin typeface="Arial"/><a:ea typeface="PingFang SC"/><a:hlinkClick r:id="rId9"/></a:rPr><a:t>Title</a:t></a:r><a:r><a:rPr lang="en-US" sz="1000"/><a:t> and more</a:t></a:r></a:p>
          <a:p><a:endParaRPr sz="800"/></a:p></xdr:txBody></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#;
    let (wb, _, saved) = round_trip(&with_drawing(shape));
    let sh = &sheet(&wb).shapes[0];
    assert_eq!(sh.text.text(), "Title and more\n");
    let body = sh.text_kept.as_deref().unwrap();
    assert!(body.starts_with("<xdr:txBody><a:bodyPr vert=\"horz\""), "{body}");
    assert!(!body.contains("hlinkClick"), "relationships are not kept: {body}");
    let xml = part(&saved, "xl/drawings/drawing1.xml");
    assert!(xml.contains(r#"<a:latin typeface="Arial"/><a:ea typeface="PingFang SC"/>"#) && xml.contains(r#"<a:spcPct val="109000"/>"#), "{xml}");
    // The look the text is drawn with.
    let text = crate::shape_text(sh);
    assert_eq!(text.anchor, crate::TextPlace::Middle);
    assert_eq!(text.insets, [0.0; 4]);
    let title = &text.paras[0].runs[0];
    assert_eq!((title.size, title.bold, title.color.clone(), title.font.as_deref()), (14.0, true, Paint::rgb(Rgb(0x1F, 0x38, 0x64)), Some("Arial")));
    assert_eq!((text.paras[0].align, text.paras[0].line_multiple), (crate::TextPlace::Middle, 1.09));
    assert_eq!(text.paras[1].size, 8.0);

    // New text takes the box and the first run's look.
    let mut wb = wb;
    wb.sheet_mut(0).unwrap().shapes[0].set_text("New");
    let saved = write_xlsx(&wb).unwrap();
    let xml = part(&saved, "xl/drawings/drawing1.xml");
    assert!(
        xml.contains(r#"anchor="ctr""#) && xml.contains(r#"sz="1400" b="1""#) && xml.contains("<a:t>New</a:t>") && !xml.contains("more"),
        "{xml}"
    );
    let (back, _) = read_xlsx(&saved).unwrap();
    assert_eq!(sheet(&back).shapes[0].text.text(), "New");
}

#[test]
fn style_references_give_the_colours_and_are_written_back() {
    // Inserted shapes often name their fill and pen by theme style reference only.
    let shape = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>
      <xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2" name="s"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="star5"><a:avLst><a:gd name="adj" fmla="val 19098"/></a:avLst></a:prstGeom></xdr:spPr>
        <xdr:style><a:lnRef idx="2"><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></xdr:style>
      </xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#;
    let (wb, _, saved) = round_trip(&with_drawing(shape));
    let sh = &sheet(&wb).shapes[0];
    assert_eq!(sh.fill, Fill::Solid(Paint::theme(SchemeSlot::Accent1)));
    assert_eq!(sh.stroke.fill, Some(Fill::Solid(Paint::theme(SchemeSlot::Accent1).with(ColorMod::Shade(50_000)))));
    assert_eq!(sh.geometry, Geom::Preset { preset: "star5".into(), adjust: [("adj".to_string(), 19098.0)].into() });
    assert!(sh.adjust_kept.is_empty(), "a `val` guide is the adjust value itself");
    let xml = part(&saved, "xl/drawings/drawing1.xml");
    assert!(xml.contains(r#"<a:prstGeom prst="star5"><a:avLst><a:gd name="adj" fmla="val 19098"/></a:avLst></a:prstGeom>"#), "{xml}");
    assert!(xml.contains(r#"<xdr:style><a:lnRef idx="2">"#), "{xml}");
}

#[test]
fn shapes_made_in_kition_round_trip_unchanged() {
    let mut wb = Workbook::new();
    let s = wb.sheet_mut(0).unwrap();
    let at = |a: &str| CellRef::parse(a).unwrap();
    // A rectangle, an arrow, a text box and a line.
    let kinds =
        [(ShapeKind::Shape, "rect", false), (ShapeKind::Shape, "line", true), (ShapeKind::TextBox, "rect", false), (ShapeKind::Shape, "line", false)];
    for (i, (kind, preset, arrow)) in kinds.into_iter().enumerate() {
        let pen = if arrow { Paint::rgb(Rgb(0, 0, 0)) } else { Paint::theme(SchemeSlot::Accent1).with(ColorMod::LumMod(75_000)) };
        s.shapes.push(Shape {
            id: i as u32 + 1,
            kind,
            anchor: kition_sheet_model::Anchor { cell: at("B2"), dx: 3.0, dy: 2.0, width: 90.0, height: 30.0, ..Default::default() },
            geometry: Geom::preset(preset),
            fill: if i == 0 { Fill::Solid(Paint::theme(SchemeSlot::Accent1)) } else { Fill::None },
            stroke: Line {
                fill: Some(Fill::Solid(pen)),
                tail: arrow.then_some(LineEnd { kind: LineEndKind::Triangle, ..Default::default() }),
                ..Default::default()
            },
            text: if kind == ShapeKind::TextBox { TextBody::plain("a\n\nb") } else { TextBody::default() },
            ..Default::default()
        });
    }
    let saved = write_xlsx(&wb).unwrap();
    let (back, _) = read_xlsx(&saved).unwrap();
    assert_eq!(sheet(&back).shapes.len(), 4);
    for (a, b) in wb.sheet(0).unwrap().shapes.iter().zip(&sheet(&back).shapes) {
        assert_same(a, b);
    }
}

#[test]
fn shape_text_takes_its_colour_from_the_style_unless_a_run_sets_one() {
    // The default shape: its style's font reference makes its text white (lt1).
    let shape = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>4</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>
      <xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2" name="s"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr>
        <xdr:style><a:lnRef idx="2"><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></xdr:style>
        <xdr:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="1100"/><a:t>White</a:t></a:r><a:r><a:rPr lang="en-US" sz="1100"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:rPr><a:t> red</a:t></a:r></a:p></xdr:txBody></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#;
    let (wb, _, _) = round_trip(&with_drawing(shape));
    let mut sh = sheet(&wb).shapes[0].clone();
    let runs = &crate::shape_text(&sh).paras[0].runs;
    assert_eq!((runs[0].color.clone(), runs[1].color.clone()), (Paint::theme(SchemeSlot::Light1), Paint::rgb(Rgb(0xFF, 0, 0))));
    // Plain text typed into it is white too.
    sh.text = TextBody::plain("Typed");
    sh.text_kept = None;
    assert_eq!(crate::shape_text(&sh).paras[0].runs[0].color, Paint::theme(SchemeSlot::Light1));
}

#[test]
fn a_file_shapes_text_without_its_place_is_drawn_top_left_and_written_back_unchanged() {
    // An empty `a:bodyPr` and paragraphs without `a:pPr`: DrawingML's top and left.
    let body = r#"<xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Hi</a:t></a:r></a:p><a:p><a:r><a:t>there</a:t></a:r></a:p></xdr:txBody>"#;
    let shape = format!(
        r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>4</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>
      <xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2" name="s"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr>{body}</xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#
    );
    let (wb, _, saved) = round_trip(&with_drawing(&shape));
    let sh = &sheet(&wb).shapes[0];
    assert_eq!(
        (sh.kind, sh.text.vertical_align, sh.text.paragraphs[0].props.align),
        (ShapeKind::Shape, None, None),
        "left unset as the file gives it"
    );
    assert_eq!(sh.text_kept, None, "the writer writes it as it was");
    let drawn = crate::shape_text(sh);
    assert_eq!(
        (drawn.anchor, drawn.paras[0].align, drawn.paras[1].align),
        (crate::TextPlace::Start, crate::TextPlace::Start, crate::TextPlace::Start)
    );
    assert_eq!(drawn.insets, [7.2, 3.6, 7.2, 3.6]);
    assert!(drawn.wrap);
    let xml = part(&saved, "xl/drawings/drawing1.xml");
    assert!(xml.contains(body), "{xml}");
}
