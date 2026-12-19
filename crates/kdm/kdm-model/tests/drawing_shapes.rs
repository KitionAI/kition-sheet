//! Drawing shapes through the KDM state, as `Shape` objects: groups, preset and
//! custom geometry, rotation and mirroring, transparency, gradients, pens, kept text bodies and
//! style references, and one-cell anchors reach a peer; later changes to different shapes, and to
//! one shape's text body, frame and each of its other members, all reach it too (`KitDrawing 1.0`
//! DR14).

mod common;

use common::{Session, SharedBlobs, assert_kdm_state_clean, assert_same, assert_workbook_valid, at, edit, first, peer, sync};
use kition_sheet_model::stored::{
    Color, ColorMod, CustomPath, Dash, DashPreset, Fill, Geom, Gradient, GradientStop, Line, LineCap, Paragraph, Rgb, Run, RunProps, SchemeSlot,
    TextBody, VerticalAlign, Warp,
};
use kition_sheet_model::{Anchor, AnchorMode, GradientKept, Shape, ShapeKind, Workbook};

fn rgb(v: u32) -> Color {
    Color::rgb(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// A title in the middle of its box, 14 pt bold.
fn title() -> TextBody {
    TextBody {
        paragraphs: vec![Paragraph {
            runs: vec![Run::with("Title", RunProps { font_size: Some(14.0), bold: Some(true), ..RunProps::default() })],
            ..Paragraph::default()
        }],
        vertical_align: Some(VerticalAlign::Center),
        ..TextBody::default()
    }
}

fn shapes() -> Vec<Shape> {
    let anchor = |a1: &str| Anchor { cell: at(a1), dx: 2.0, dy: 3.0, width: 80.0, height: 40.0, mode: AnchorMode::MoveOnly, one_cell: true };
    vec![
        Shape {
            id: 10,
            kind: ShapeKind::TextBox,
            anchor: anchor("C3"),
            fill: Fill::Solid(Color::theme(SchemeSlot::Accent1).with(ColorMod::LumMod(60_000)).with(ColorMod::LumOff(40_000)).with_alpha(0.35)),
            stroke: Line {
                fill: Some(Fill::Solid(rgb(0xB4C6E7).with_alpha(0.8))),
                width: Some(0.75),
                dash: Some(Dash::Preset(DashPreset::Solid)),
                cap: Some(LineCap::Flat),
                ..Line::default()
            },
            text: title(),
            groups: vec![1],
            text_kept: Some(
                "<xdr:txBody><a:bodyPr anchor=\"ctr\"/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1400\" b=\"1\"/><a:t>Title</a:t></a:r></a:p></xdr:txBody>"
                    .into(),
            ),
            ..Default::default()
        },
        Shape {
            id: 11,
            anchor: anchor("E3"),
            stroke: Line { fill: Some(Fill::Solid(rgb(0))), ..Line::default() },
            groups: vec![1, 2],
            rotation: 90.0,
            flip_v: true,
            geometry: Geom::Custom {
                paths: vec![CustomPath { width: 200.0, height: 100.0, d: "M 0 100 L 100 0 L 200 100 Z".into(), filled: false, stroked: true, shade: None }],
                source: Some("<a:custGeom><a:avLst/><a:gdLst><a:gd name=\"mid\" fmla=\"*/ w 1 2\"/></a:gdLst></a:custGeom>".into()),
            },
            ..Default::default()
        },
        Shape {
            id: 12,
            anchor: anchor("E8"),
            geometry: Geom::Preset { preset: "star5".into(), adjust: [("adj".to_string(), 19098.0)].into() },
            fill: Fill::Gradient(Gradient {
                scaled: true,
                ..Gradient::linear(
                    vec![
                        GradientStop { pos: 0.0, color: rgb(0x4472C4) },
                        GradientStop { pos: 1.0, color: Color::theme(SchemeSlot::Dark1).with_alpha(0.0) },
                    ],
                    90.0,
                )
            }),
            gradient_kept: Some(GradientKept { rot_with_shape_absent: true, scaled_absent: false }),
            style_refs: Some("<xdr:style><a:lnRef idx=\"2\"><a:schemeClr val=\"accent1\"/></a:lnRef></xdr:style>".into()),
            ..Default::default()
        },
    ]
}

fn assert_converged(a: &Session, b: &Session) {
    assert_eq!(a.state_hash().ok(), b.state_hash().ok(), "same KDM state state");
    assert_same("views", &a.model().workbook, &b.model().workbook);
    assert_workbook_valid(&a.model().workbook);
    assert_kdm_state_clean(a.kdm_state());
}

#[test]
fn a_shapes_groups_geometry_transparency_and_text_body_reach_the_peer_and_later_changes_follow() {
    let blobs = SharedBlobs::default();
    let mut a = first(&Workbook::new(), &blobs);
    let mut b = peer(&a, 2, &blobs);
    edit(&mut a, &blobs, |wb| {
        if let Some(s) = wb.sheet_mut(0) {
            s.shapes = shapes();
        }
        vec![]
    });
    sync(&mut a, &mut b);
    assert_converged(&a, &b);
    assert_eq!(b.model().workbook.sheet(0).map(|s| s.shapes.clone()), Some(shapes()));

    // Two edits of the new fields, one after the other.
    edit(&mut a, &blobs, |wb| {
        if let Some(s) = wb.sheet_mut(0) {
            s.shapes[0].fill = Fill::Solid(rgb(0x112233).with_alpha(0.1));
            s.shapes[1].groups = vec![1];
        }
        vec![]
    });
    edit(&mut a, &blobs, |wb| {
        if let Some(s) = wb.sheet_mut(0) {
            s.shapes[2].fill = Fill::Solid(rgb(0x4472C4));
            s.shapes[2].gradient_kept = None;
            s.shapes[0].stroke.width = Some(2.25);
        }
        vec![]
    });
    sync(&mut a, &mut b);
    assert_converged(&a, &b);
    let after = b.model().workbook.sheet(0).map(|s| s.shapes.clone()).unwrap_or_default();
    assert_eq!(after.len(), 3);
    // Changes to different shapes both stay, and so do changes to two members of one shape
    // (each its own entry of the shape's `look`).
    assert_eq!(after[1].groups, vec![1], "the change of shape 11 stays");
    assert_eq!((after[2].fill.clone(), after[2].gradient_kept), (Fill::Solid(rgb(0x4472C4)), None), "the change of shape 12 stays");
    assert_eq!((after[0].fill.clone(), after[0].stroke.width), (Fill::Solid(rgb(0x112233).with_alpha(0.1)), Some(2.25)), "{:?}", after[0]);

    // An undo reaches the peer too.
    a.undo().unwrap_or_else(|e| panic!("undo: {e}"));
    sync(&mut a, &mut b);
    assert_converged(&a, &b);
}

#[test]
fn an_art_text_warp_a_connector_end_and_a_move_all_stay() {
    let blobs = SharedBlobs::default();
    let mut wb = Workbook::new();
    if let Some(s) = wb.sheet_mut(0) {
        s.shapes = shapes();
    }
    let mut a = first(&wb, &blobs);
    let mut b = peer(&a, 2, &blobs);
    let warped = TextBody { warp: Some(Warp { preset: "textArchUp".into(), ..Warp::default() }), ..title() };
    edit(&mut a, &blobs, |wb| {
        if let Some(s) = wb.sheet_mut(0) {
            s.shapes[0].text = warped.clone();
            s.shapes[0].text_kept = None;
            s.shapes[1].connection =
                Some(kition_sheet_model::ShapeConnection { start: Some(kition_sheet_model::ConnectionEnd { id: 12, site: 1 }), end: None });
        }
        vec![]
    });
    edit(&mut a, &blobs, |wb| {
        if let Some(s) = wb.sheet_mut(0) {
            s.shapes[0].anchor.dx = 55.0;
            s.shapes[0].fill = Fill::Solid(rgb(0x112233));
            s.shapes[1].stroke.fill = Some(Fill::Solid(rgb(0x00AA00)));
        }
        vec![]
    });
    sync(&mut a, &mut b);
    assert_converged(&a, &b);
    let after = b.model().workbook.sheet(0).map(|s| s.shapes.clone()).unwrap_or_default();
    // The warp (in the text body), then a move and fill of that shape; the glued end, then a pen
    // on the connector: each member is its own entry, so all stay.
    assert_eq!(
        (&after[0].text, after[0].text_kept.as_deref(), after[0].anchor.dx, after[0].fill.clone()),
        (&warped, None, 55.0, Fill::Solid(rgb(0x112233)))
    );
    assert_eq!(
        (after[1].connection.as_ref().and_then(|c| c.start).map(|e| e.id), after[1].stroke.fill.clone()),
        (Some(12), Some(Fill::Solid(rgb(0x00AA00))))
    );
}
