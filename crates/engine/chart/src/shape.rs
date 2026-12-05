//! Drawing shapes as primitives: the outline of their kind, preset or custom geometry, filled in a
//! colour or a gradient with its transparency, stroked with their pen, turned and mirrored about
//! their centre. Their text is the caller's (it draws glyphs in its own faces).

use kition_office_core::preset::FillMode;
use kition_office_core::stored::{self, CustomPath, Fill, Geom, Gradient, LineEndKind, SchemeSlot};
use kition_sheet_model::{Color, Shape, ShapeKind, Theme};

use crate::{Paint, Prim, Rgba};

/// Pixels (96 dpi) per point.
const PX_PER_PT: f64 = 96.0 / 72.0;

/// A cell colour (a shape's text run's) with an opacity in 1,000ths of a percent; `None` for
/// automatic.
pub fn shape_rgba(c: Color, alpha: Option<u32>, theme: &Theme) -> Option<Rgba> {
    let [r, g, b] = c.resolve(theme)?;
    let a = alpha.map_or(255, |a| ((a.min(100_000) as f32) / 100_000.0 * 255.0).round() as u8);
    Some([r, g, b, a])
}

/// The workbook theme's colours by slot, for the shared drawing code's colour resolution.
struct ThemeColors<'a>(&'a Theme);

impl kition_office_core::display::Resources for ThemeColors<'_> {
    fn theme_color(&self, slot: &str) -> Option<stored::Rgb> {
        let slot = match SchemeSlot::parse(slot)? {
            SchemeSlot::Bg1 => SchemeSlot::Lt1,
            SchemeSlot::Tx1 => SchemeSlot::Dk1,
            SchemeSlot::Bg2 => SchemeSlot::Lt2,
            SchemeSlot::Tx2 => SchemeSlot::Dk2,
            other => other,
        };
        let i = kition_sheet_model::style::THEME_SLOTS.iter().position(|s| *s == slot)?;
        let v = *self.0.colors.get(i)?;
        Some(stored::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}

/// A described colour resolved against the workbook's theme, its transforms and opacity applied
/// as the shared drawing code applies them.
fn described_rgba(c: &kition_office_core::model::Color, theme: &Theme) -> Option<Rgba> {
    let r = kition_office_core::display::resolve(c, &ThemeColors(theme))?;
    Some([r.0, r.1, r.2, r.3])
}

/// A shape's stored colour resolved against the workbook's theme; `None` for the automatic
/// colour and a preset colour without a known value.
pub fn paint_rgba(c: &stored::Color, theme: &Theme) -> Option<Rgba> {
    described_rgba(&kition_office_core::model::Color::try_from(c).ok()?, theme)
}

/// The one colour a fill paints with where one colour is drawn (a pen): a solid fill's, a
/// gradient's first stop's, a pattern's foreground.
fn flat_rgba(f: &Fill, theme: &Theme) -> Option<Rgba> {
    match f {
        Fill::Solid(c) => paint_rgba(c, theme),
        Fill::Gradient(g) => g.stops.first().and_then(|s| paint_rgba(&s.color, theme)),
        Fill::Pattern(p) => paint_rgba(&p.fg, theme),
        _ => None,
    }
}

/// One sub-path in the shape's box: its points, whether it closes, how it is filled (`None`: not
/// at all; `lighten`, `darken`… shade the shape's fill) and whether it is stroked.
struct Sub {
    pts: Vec<[f32; 2]>,
    closed: bool,
    fill: Option<FillMode>,
    stroke: bool,
}

fn closed(pts: Vec<[f32; 2]>) -> Sub {
    Sub { pts, closed: true, fill: Some(FillMode::Norm), stroke: true }
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<[f32; 2]> {
    (0..72)
        .map(|i| {
            let a = i as f32 / 72.0 * std::f32::consts::TAU;
            [cx + rx * a.cos(), cy + ry * a.sin()]
        })
        .collect()
}

/// The outline of a preset by name from the preset catalog Kition's kits share
/// (`kition-office-core`), with the shape's adjust values (`Geom::adjust_values`: a guide not
/// given takes the preset's default), flattened into sub-paths; `None` for a name the catalog
/// does not draw.
fn preset(geom: &Geom, name: &str, w: f32, h: f32) -> Option<Vec<Sub>> {
    let g = kition_office_core::preset::build(name, f64::from(w), f64::from(h), &geom.adjust_values())?;
    let mut out = Vec::new();
    for sub in &g.paths {
        let fill = (sub.fill != FillMode::None).then_some(sub.fill);
        let mut els = Vec::new();
        kurbo::flatten(&sub.path, 0.2, |el| els.push(el));
        let mut pts: Vec<[f32; 2]> = Vec::new();
        let finish = |pts: &mut Vec<[f32; 2]>, closed: bool, out: &mut Vec<Sub>| {
            if pts.len() > 1 {
                out.push(Sub { pts: std::mem::take(pts), closed, fill: if closed { fill } else { None }, stroke: sub.stroke });
            }
            pts.clear();
        };
        for el in els.into_iter().take(1_000_000) {
            match el {
                kurbo::PathEl::MoveTo(p) => {
                    finish(&mut pts, false, &mut out);
                    pts.push([p.x as f32, p.y as f32]);
                }
                kurbo::PathEl::LineTo(p) => pts.push([p.x as f32, p.y as f32]),
                kurbo::PathEl::ClosePath => finish(&mut pts, true, &mut out),
                _ => {}
            }
        }
        // An open sub-path (a line, an arc) still strokes; a filled one closes implicitly.
        let implicit = fill.is_some();
        finish(&mut pts, implicit, &mut out);
    }
    Some(out)
}

/// The outline of a shape `w` × `h`: its custom paths, else its preset, else (a name the catalog
/// does not draw) a line for a line preset and its box for any other.
fn outline(sh: &Shape, w: f32, h: f32) -> Vec<Sub> {
    match &sh.geom {
        Geom::Custom { paths, .. } if !paths.is_empty() => paths.iter().take(1000).flat_map(|p| custom(p, w, h)).collect(),
        Geom::Preset { preset: name, .. } => preset(&sh.geom, name, w, h).unwrap_or_else(|| {
            if sh.is_line() {
                vec![Sub { pts: vec![[0.0, 0.0], [w, h]], closed: false, fill: None, stroke: true }]
            } else {
                vec![closed(vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])]
            }
        }),
        Geom::Custom { .. } => vec![closed(vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])],
    }
}

/// Our path syntax (`M L C Q Z` with numbers) into commands.
fn parse_path(d: &str) -> Vec<(char, Vec<f32>)> {
    let mut out: Vec<(char, Vec<f32>)> = Vec::new();
    for token in d.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()).take(2_000_000) {
        match token {
            "M" | "L" | "C" | "Q" | "Z" => out.push((token.chars().next().unwrap_or('Z'), Vec::new())),
            _ => {
                if let (Some(last), Ok(v)) = (out.last_mut(), token.parse::<f32>())
                    && v.is_finite()
                {
                    last.1.push(v);
                }
            }
        }
    }
    out
}

/// EMU per pixel (96 dpi): a custom path without its own space is in EMU.
const EMU_PER_PX: f32 = 9525.0;

/// The sub-paths of a custom path, flattened, in the shape's box `w` × `h`.
fn custom(p: &CustomPath, w: f32, h: f32) -> Vec<Sub> {
    let sx = if p.w > 0.0 { w / p.w as f32 } else { 1.0 / EMU_PER_PX };
    let sy = if p.h > 0.0 { h / p.h as f32 } else { 1.0 / EMU_PER_PX };
    let at = |x: f32, y: f32| [x * sx, y * sy];
    let mode = p.fill_mode();
    let fill = (mode != FillMode::None).then_some(mode);
    let mut subs = Vec::new();
    let mut cur: Vec<[f32; 2]> = Vec::new();
    let flush = |cur: &mut Vec<[f32; 2]>, closed: bool, subs: &mut Vec<Sub>| {
        if cur.len() > 1 {
            subs.push(Sub { pts: std::mem::take(cur), closed, fill, stroke: p.stroked });
        } else {
            cur.clear();
        }
    };
    for (c, v) in parse_path(&p.d) {
        let last = cur.last().copied().unwrap_or([0.0, 0.0]);
        match (c, v.as_slice()) {
            ('M', [x, y, ..]) => {
                flush(&mut cur, false, &mut subs);
                cur.push(at(*x, *y));
            }
            ('L', [x, y, ..]) => cur.push(at(*x, *y)),
            ('C', [x1, y1, x2, y2, x, y, ..]) => {
                let (p1, p2, p3) = (at(*x1, *y1), at(*x2, *y2), at(*x, *y));
                for i in 1..=16 {
                    let t = i as f32 / 16.0;
                    let u = 1.0 - t;
                    let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                    cur.push([
                        k[0] * last[0] + k[1] * p1[0] + k[2] * p2[0] + k[3] * p3[0],
                        k[0] * last[1] + k[1] * p1[1] + k[2] * p2[1] + k[3] * p3[1],
                    ]);
                }
            }
            ('Q', [x1, y1, x, y, ..]) => {
                let (p1, p2) = (at(*x1, *y1), at(*x, *y));
                for i in 1..=12 {
                    let t = i as f32 / 12.0;
                    let u = 1.0 - t;
                    cur.push([u * u * last[0] + 2.0 * u * t * p1[0] + t * t * p2[0], u * u * last[1] + 2.0 * u * t * p1[1] + t * t * p2[1]]);
                }
            }
            ('Z', _) => {
                let start = cur.first().copied();
                flush(&mut cur, true, &mut subs);
                // A path going on after a close starts where that sub-path did.
                if let Some(s) = start {
                    cur.push(s);
                }
            }
            _ => {}
        }
        if cur.len() > 1_000_000 {
            break;
        }
    }
    flush(&mut cur, false, &mut subs);
    subs
}

/// The fill colour a `lighten`/`darken` path gives `c`.
fn shade(c: Rgba, how: FillMode) -> Rgba {
    let (k, to) = match how {
        FillMode::Lighten => (0.4, 255.0),
        FillMode::LightenLess => (0.2, 255.0),
        FillMode::Darken => (0.4, 0.0),
        FillMode::DarkenLess => (0.2, 0.0),
        FillMode::Norm | FillMode::None => return c,
    };
    let m = |v: u8| (f32::from(v) + (to - f32::from(v)) * k).round() as u8;
    [m(c[0]), m(c[1]), m(c[2]), c[3]]
}

/// The paint of a gradient over the box `w` × `h` (before the shape turns).
fn gradient_paint(g: &Gradient, theme: &Theme, w: f32, h: f32) -> Option<Paint> {
    let mut stops: Vec<(f32, Rgba)> = g.stops.iter().filter_map(|s| Some((s.pos.clamp(0.0, 1.0) as f32, paint_rgba(&s.color, theme)?))).collect();
    if stops.is_empty() {
        return None;
    }
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (cx, cy) = (w / 2.0, h / 2.0);
    if g.path.is_some() {
        return Some(Paint::Radial { center: [cx, cy], radius: (w * w + h * h).sqrt() / 2.0, stops });
    }
    let a = (g.angle as f32).to_radians();
    let (dx, dy) = (a.cos(), a.sin());
    let half = (w * dx.abs() + h * dy.abs()) / 2.0;
    Some(Paint::Linear { from: [cx - dx * half, cy - dy * half], to: [cx + dx * half, cy + dy * half], stops })
}

/// An arrowhead at `tip`, coming from `from`, `size` long.
fn arrowhead(tip: [f32; 2], from: [f32; 2], size: f32, kind: LineEndKind, color: Rgba) -> Option<Prim> {
    let (dx, dy) = (tip[0] - from[0], tip[1] - from[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if !(len.is_finite() && len > 1e-3) {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let back = [tip[0] - ux * size, tip[1] - uy * size];
    let half = size * 0.5;
    let pts = match kind {
        LineEndKind::None => return None,
        LineEndKind::Diamond => vec![
            tip,
            [back[0] + ux * size / 2.0 + nx * half, back[1] + uy * size / 2.0 + ny * half],
            back,
            [back[0] + ux * size / 2.0 - nx * half, back[1] + uy * size / 2.0 - ny * half],
        ],
        LineEndKind::Oval => ellipse(tip[0] - ux * half, tip[1] - uy * half, half, half),
        LineEndKind::Triangle | LineEndKind::Stealth | LineEndKind::Arrow => {
            vec![tip, [back[0] + nx * half, back[1] + ny * half], [back[0] - nx * half, back[1] - ny * half]]
        }
    };
    Some(Prim::Path { contours: vec![pts], paint: Paint::Solid(color) })
}

/// An ink shape's strokes (points from its corner, in points) as pen lines in its box (pixels),
/// each in its colour at its tool's opacity.
fn render_ink(sh: &Shape, theme: &Theme) -> Vec<Prim> {
    let px = |v: f64| (v * PX_PER_PT) as f32;
    sh.ink
        .iter()
        .take(10_000)
        .filter(|st| st.points.len() > 1)
        .map(|st| {
            let [r, g, b, a] = st.color.as_ref().and_then(|c| described_rgba(c, theme)).unwrap_or([0, 0, 0, 255]);
            let alpha = (f64::from(a) * st.tool.alpha()).round().clamp(0.0, 255.0) as u8;
            let pts = st.points.iter().take(100_000).map(|p| [px(p[0]), px(p[1])]).collect();
            Prim::Line { pts, color: [r, g, b, alpha], width: px(st.width).max(0.5), dash: false }
        })
        .collect()
}

/// The primitives of a shape `w` × `h` (sheet pixels) with its top-left at the origin: its
/// shadow and glow, its fill, then its outline and arrowheads. Text is not included. Lengths in
/// points (the pen's width, effects' sizes) are drawn as pixels at 96 dpi for the pen, as the
/// sheet's own units for effects.
pub fn render_shape(sh: &Shape, theme: &Theme, w: f32, h: f32) -> Vec<Prim> {
    if sh.kind == ShapeKind::Ink {
        return render_ink(sh, theme);
    }
    let (w, h) = (if w.is_finite() { w.max(0.0) } else { 0.0 }, if h.is_finite() { h.max(0.0) } else { 0.0 });
    let subs = outline(sh, w, h);
    // Mirroring and rotation about the centre.
    let (cx, cy) = (w / 2.0, h / 2.0);
    let rad = (sh.rot as f32).to_radians();
    let (sin, cos) = rad.sin_cos();
    let turn = |p: [f32; 2]| {
        let x = if sh.flip_h { w - p[0] } else { p[0] } - cx;
        let y = if sh.flip_v { h - p[1] } else { p[1] } - cy;
        [cx + x * cos - y * sin, cy + x * sin + y * cos]
    };
    let fill_paint = match &sh.fill {
        Fill::Solid(c) => paint_rgba(c, theme).map(Paint::Solid),
        Fill::Gradient(g) => gradient_paint(g, theme, w, h),
        _ => None,
    };
    let turn_paint = |p: Paint| match p {
        Paint::Linear { from, to, stops } => Paint::Linear { from: turn(from), to: turn(to), stops },
        Paint::Radial { center, radius, stops } => Paint::Radial { center: turn(center), radius, stops },
        solid => solid,
    };
    let mut out = Vec::new();
    // Shadow and glow, under the shape: the shadow as copies of its filled outline moved its
    // distance (spread over its blur), the glow as wide soft pens along its outline.
    let fx = &sh.effects;
    if fx.shadow.is_some() || fx.glow.is_some() {
        let closed: Vec<Vec<[f32; 2]>> = subs.iter().filter(|s| s.pts.len() > 2).map(|s| s.pts.iter().map(|p| turn(*p)).collect()).collect();
        if let Some(sd) = &fx.shadow
            && let Some(rgba) = paint_rgba(&sd.color, theme)
        {
            let a = (sd.angle as f32).to_radians();
            let distance = sd.distance as f32;
            let (dx, dy) = (distance * a.cos(), distance * a.sin());
            let blur = (sd.blur as f32).clamp(0.0, 100.0);
            let spots: Vec<(f32, f32)> = if blur < 0.5 {
                vec![(0.0, 0.0)]
            } else {
                (0..8).map(|k| (k as f32).to_radians() * 45.0).map(|t| (blur / 2.0 * t.cos(), blur / 2.0 * t.sin())).collect()
            };
            let alpha = (f32::from(rgba[3]) / spots.len() as f32 * if spots.len() > 1 { 2.0 } else { 1.0 }).clamp(1.0, 255.0) as u8;
            for (ox, oy) in spots {
                let moved: Vec<Vec<[f32; 2]>> = closed.iter().map(|c| c.iter().map(|p| [p[0] + dx + ox, p[1] + dy + oy]).collect()).collect();
                out.push(Prim::Path { contours: moved, paint: Paint::Solid([rgba[0], rgba[1], rgba[2], alpha]) });
            }
        }
        if let Some(g) = &fx.glow
            && let Some(rgba) = paint_rgba(&g.color, theme)
        {
            let size = (g.size as f32).clamp(0.0, 150.0);
            for k in (1..=4).rev() {
                let width = 2.0 * size * k as f32 / 4.0;
                let alpha = (f32::from(rgba[3]) / 4.0).clamp(1.0, 255.0) as u8;
                for c in &closed {
                    let mut pts = c.clone();
                    if let Some(first) = pts.first().copied() {
                        pts.push(first);
                    }
                    out.push(Prim::Line { pts, color: [rgba[0], rgba[1], rgba[2], alpha], width, dash: false });
                }
            }
        }
    }
    // Fills: the plain sub-paths together (so holes stay holes), lightened or darkened ones apart.
    if let Some(paint) = fill_paint {
        let plain: Vec<Vec<[f32; 2]>> =
            subs.iter().filter(|s| s.fill == Some(FillMode::Norm) && s.pts.len() > 2).map(|s| s.pts.iter().map(|p| turn(*p)).collect()).collect();
        if !plain.is_empty() {
            out.push(Prim::Path { contours: plain, paint: turn_paint(paint.clone()) });
        }
        let base = paint.mean();
        for s in subs.iter().filter(|s| s.pts.len() > 2) {
            if let Some(how) = s.fill.filter(|f| *f != FillMode::Norm) {
                out.push(Prim::Path { contours: vec![s.pts.iter().map(|p| turn(*p)).collect()], paint: Paint::Solid(shade(base, how)) });
            }
        }
    }
    let line = &sh.line;
    // The pen's width in pixels (one pixel when the file gives none).
    let pen = line.width.map_or(1.0, |pt| ((pt * PX_PER_PT) as f32).max(0.5));
    let stroke = line.fill.as_ref().and_then(|f| flat_rgba(f, theme));
    if let Some(color) = stroke {
        let dash = line.dash.as_ref().is_some_and(|d| !d.pattern().is_empty());
        for s in subs.iter().filter(|s| s.stroke && s.pts.len() > 1) {
            let mut pts: Vec<[f32; 2]> = s.pts.iter().map(|p| turn(*p)).collect();
            if s.closed
                && let Some(first) = pts.first().copied()
            {
                pts.push(first);
            }
            out.push(Prim::Line { pts, color, width: pen, dash });
        }
        // Arrowheads at the ends of the first open sub-path.
        if let Some(s) = subs.iter().find(|s| !s.closed && s.pts.len() > 1) {
            let pts: Vec<[f32; 2]> = s.pts.iter().map(|p| turn(*p)).collect();
            let size = (pen * 4.0).max(6.0);
            if let (Some(end), [.., a, b]) = (line.tail, pts.as_slice()) {
                out.extend(arrowhead(*b, *a, size, end.kind, color));
            }
            if let (Some(end), [a, b, ..]) = (line.head, pts.as_slice()) {
                out.extend(arrowhead(*a, *b, size, end.kind, color));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_office_core::stored::{Color as Paint2, GradientStop, Line, LineEnd, Rgb};

    fn theme() -> Theme {
        Theme::default()
    }

    fn rgb(v: u32) -> Paint2 {
        Paint2::rgb(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }

    fn pixel(img: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2], img[i + 3]]
    }

    #[test]
    fn a_see_through_fill_and_pen_keep_their_opacity() {
        let sh = Shape {
            fill: Fill::Solid(rgb(0xFF0000).with_alpha(0.5)),
            // Three points: four pixels.
            line: Line::solid(rgb(0x0000FF).with_alpha(0.25), 3.0),
            ..Default::default()
        };
        let prims = render_shape(&sh, &theme(), 40.0, 20.0);
        let Prim::Path { paint: Paint::Solid(fill), .. } = &prims[0] else { panic!("{prims:?}") };
        assert_eq!(*fill, [255, 0, 0, 128]);
        let Prim::Line { color, width, .. } = &prims[1] else { panic!("{prims:?}") };
        assert_eq!((*color, *width), ([0, 0, 255, 64], 4.0));
        // Over a transparent background the middle keeps half its opacity.
        let img = crate::rasterize(&prims, 40, 20, [255, 255, 255, 0]);
        assert_eq!(pixel(&img, 40, 20, 10), [255, 0, 0, 128]);
    }

    #[test]
    fn a_gradient_runs_along_its_angle() {
        let g = Gradient::linear(
            vec![GradientStop { pos: 0.0, color: rgb(0x000000) }, GradientStop { pos: 1.0, color: rgb(0xFFFFFF).with_alpha(0.0) }],
            0.0,
        );
        let sh = Shape { fill: Fill::Gradient(g.clone()), ..Default::default() };
        let img = crate::rasterize(&render_shape(&sh, &theme(), 100.0, 10.0), 100, 10, [0, 0, 0, 0]);
        let (left, right) = (pixel(&img, 100, 1, 5), pixel(&img, 100, 98, 5));
        assert!(left[0] < 10 && left[3] > 245, "{left:?}");
        assert!(right[3] < 10, "the last stop is see-through: {right:?}");
        // At 90 degrees it runs top to bottom.
        let sh = Shape { fill: Fill::Gradient(Gradient { angle: 90.0, ..g }), ..Default::default() };
        let img = crate::rasterize(&render_shape(&sh, &theme(), 10.0, 100.0), 10, 100, [0, 0, 0, 0]);
        assert!(pixel(&img, 10, 5, 1)[3] > 245 && pixel(&img, 10, 5, 98)[3] < 10);
    }

    #[test]
    fn custom_geometry_is_drawn_in_the_shapes_box_and_holes_stay_holes() {
        // A square with a square hole, in a 100 × 100 path space, on a 50 × 50 shape.
        let geom = Geom::Custom {
            paths: vec![CustomPath::with_fill_mode(
                100.0,
                100.0,
                "M 0 0 L 100 0 L 100 100 L 0 100 Z M 25 25 L 75 25 L 75 75 L 25 75 Z",
                FillMode::Norm,
                true,
            )],
            source: None,
        };
        let sh = Shape { fill: Fill::Solid(rgb(0x00FF00)), geom, ..Default::default() };
        let prims = render_shape(&sh, &theme(), 50.0, 50.0);
        let Prim::Path { contours, .. } = &prims[0] else { panic!("{prims:?}") };
        assert_eq!(contours.len(), 2);
        assert_eq!(contours[0][2], [50.0, 50.0]);
        let img = crate::rasterize(&prims, 50, 50, [255, 255, 255, 0]);
        assert_eq!(pixel(&img, 50, 5, 5), [0, 255, 0, 255]);
        assert_eq!(pixel(&img, 50, 25, 25)[3], 0, "the hole");
        // An open, unfilled path is only stroked.
        let geom = Geom::Custom { paths: vec![CustomPath::with_fill_mode(10.0, 10.0, "M 0 10 L 0 0", FillMode::None, true)], source: None };
        let sh = Shape { line: Line::solid(rgb(0), 0.75), fill: Fill::Solid(rgb(0xFF0000)), geom, ..Default::default() };
        let prims = render_shape(&sh, &theme(), 2.0, 30.0);
        assert!(matches!(prims.as_slice(), [Prim::Line { pts, .. }] if pts == &vec![[0.0, 30.0], [0.0, 0.0]]), "{prims:?}");
    }

    #[test]
    fn rotation_and_mirroring_turn_the_outline_about_the_centre() {
        let line = Shape { geom: Geom::preset("line"), line: Line::solid(rgb(0), 0.75), ..Default::default() };
        let sh = Shape { flip_v: true, ..line.clone() };
        let prims = render_shape(&sh, &theme(), 10.0, 10.0);
        let Prim::Line { pts, .. } = &prims[0] else { panic!() };
        assert_eq!(pts, &vec![[0.0, 10.0], [10.0, 0.0]], "a flipped line runs up");
        let sh = Shape { rot: 90.0, ..line };
        let prims = render_shape(&sh, &theme(), 10.0, 0.0);
        let Prim::Line { pts, .. } = &prims[0] else { panic!() };
        assert!((pts[0][0] - 5.0).abs() < 1e-4 && (pts[0][1] + 5.0).abs() < 1e-4 && (pts[1][1] - 5.0).abs() < 1e-4, "{pts:?}");
    }

    #[test]
    fn presets_by_name_and_arrowheads() {
        let sh = Shape { fill: Fill::Solid(rgb(0)), geom: Geom::preset("diamond"), ..Default::default() };
        let Prim::Path { contours, .. } = &render_shape(&sh, &theme(), 20.0, 10.0)[0] else { panic!() };
        assert_eq!(contours[0], vec![[10.0, 0.0], [20.0, 5.0], [10.0, 10.0], [0.0, 5.0]]);
        // An arrow: a line with a head at its end.
        let arrow = |end: LineEndKind, head: bool| Shape {
            geom: Geom::preset("line"),
            line: Line {
                tail: (!head).then_some(LineEnd { kind: end, ..Default::default() }),
                head: head.then_some(LineEnd { kind: end, ..Default::default() }),
                ..Line::solid(rgb(0), 0.75)
            },
            ..Default::default()
        };
        let prims = render_shape(&arrow(LineEndKind::Triangle, false), &theme(), 40.0, 0.0);
        assert!(matches!(prims.as_slice(), [Prim::Line { color: [0, 0, 0, 255], .. }, Prim::Path { .. }]), "{prims:?}");
        // A pen's own head.
        assert_eq!(render_shape(&arrow(LineEndKind::Oval, true), &theme(), 40.0, 0.0).len(), 2);
    }

    #[test]
    fn presets_come_from_the_shared_catalog() {
        // A preset this kit never drew itself now draws, as the other kits draw it.
        let heart = Shape { fill: Fill::Solid(rgb(0xFF0000)), geom: Geom::preset("heart"), ..Default::default() };
        let prims = render_shape(&heart, &Theme::default(), 100.0, 80.0);
        assert!(prims.iter().any(|p| matches!(p, Prim::Path { .. })), "{prims:?}");
        // The outline spans what the shared geometry spans.
        let subs = preset(&heart.geom, "heart", 100.0, 80.0).unwrap_or_default();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in subs.iter().flat_map(|s| &s.pts) {
            (x0, y0, x1, y1) = (x0.min(p[0]), y0.min(p[1]), x1.max(p[0]), y1.max(p[1]));
        }
        let shared = kition_office_core::preset::build("heart", 100.0, 80.0, &[]).map(|g| kurbo::Shape::bounding_box(&g.outline()));
        let bb = shared.unwrap_or_default();
        for (a, b) in [(x0, bb.x0), (y0, bb.y0), (x1, bb.x1), (y1, bb.y1)] {
            assert!((f64::from(a) - b).abs() < 0.5, "{a} vs {b}");
        }
    }

    #[test]
    fn adjust_values_follow_the_guides_with_defaults() {
        let geom = Geom::Preset { preset: "rightArrow".into(), adjust: [("adj2".to_string(), 40000.0), ("adj9".to_string(), f64::NAN)].into() };
        let defaults = kition_office_core::preset::info("rightArrow").map(|i| i.defaults.to_vec()).unwrap_or_default();
        assert_eq!(geom.adjust_values(), vec![defaults[0], 40000.0]);
        assert!(Geom::preset("roundRect").adjust_values().is_empty(), "no values given, none used");
    }

    #[test]
    fn theme_colours_resolve_with_their_transforms() {
        let accent = paint_rgba(&Paint2::theme(SchemeSlot::Accent1), &theme()).unwrap();
        let [r, g, b] = kition_sheet_model::Color::Theme(4, 0).resolve(&theme()).unwrap();
        assert_eq!(accent, [r, g, b, 255]);
        // A darker variant is the cell colour of the same tint.
        let darker = Paint2::theme(SchemeSlot::Accent1).with(kition_office_core::stored::ColorMod::LumMod(75_000));
        let [r, g, b] = kition_sheet_model::Color::Theme(4, -250).resolve(&theme()).unwrap();
        let got = paint_rgba(&darker, &theme()).unwrap();
        assert!(got.iter().zip([r, g, b]).all(|(a, b)| a.abs_diff(b) <= 1), "{got:?} vs {:?}", [r, g, b]);
        assert_eq!(paint_rgba(&Paint2::auto(), &theme()), None);
    }
}
