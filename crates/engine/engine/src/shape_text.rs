//! Laying out a drawing shape's text in the area its outline has for it: paragraphs broken into lines at
//! spaces and between East Asian characters, but not beside the marks no line starts or ends with, each
//! line placed by its paragraph's alignment, the block by the box's anchor and insets. Surfaces measure
//! with their own faces and draw the pieces.

use kition_office_core::line_breaks;
pub use kition_sheet_xlsx::{ShapeText, ShapeTextPara, ShapeTextRun, TextPlace, shape_text};

/// Sheet pixels per point.
const PX_PER_PT: f32 = 96.0 / 72.0;

/// A piece of one run on one line: where its text starts (left, baseline) in the shape's box, in
/// sheet pixels, and its size in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece<'a> {
    pub x: f32,
    pub baseline: f32,
    pub size: f32,
    pub text: String,
    pub run: &'a ShapeTextRun,
}

/// The font a run is set in: its own (a theme font, named as `+mn-lt` or `+mj-lt`, is the
/// theme's), else the theme's body font.
pub fn family<'a>(run: &'a ShapeTextRun, theme: &'a kition_sheet_model::Theme) -> &'a str {
    match run.font.as_deref() {
        Some(font) if font.starts_with("+mj") => &theme.major_font,
        Some(font) if !font.starts_with('+') => font,
        _ => &theme.minor_font,
    }
}

/// A word of one run, and whether a line may start at it.
struct Word<'a> {
    run: &'a ShapeTextRun,
    text: String,
    starts: bool,
}

/// The words of a paragraph's runs: characters up to and including a space, or one East Asian character
/// with the marks that stay with it. A word that goes on in another run is two that no line parts.
fn words(runs: &[ShapeTextRun]) -> Vec<Word<'_>> {
    let runs = runs.iter().take(10_000);
    let east_asian = runs.clone().any(|run| run.text.chars().any(line_breaks::is_east_asian));
    let mut out: Vec<Word> = Vec::new();
    let mut last: Option<char> = None;
    for run in runs {
        let mut word = Word { run, text: String::new(), starts: false };
        for c in run.text.chars() {
            let parts = match last {
                Some(_) if c == ' ' => false,
                Some(' ') => !east_asian || !line_breaks::starts_no_line(c),
                Some(last) => line_breaks::between(last, c),
                None => true,
            };
            if parts && !word.text.is_empty() {
                out.push(std::mem::replace(&mut word, Word { run, text: String::new(), starts: false }));
            }
            if word.text.is_empty() {
                word.starts = parts;
            }
            word.text.push(c);
            last = Some(c);
        }
        if !word.text.is_empty() {
            out.push(word);
        }
    }
    out
}

/// `words` with each too wide for a line of `width` parted beside its East Asian characters (a row of
/// marks no line starts with): what does not fit goes on on the next line.
fn fitted<'a>(words: Vec<Word<'a>>, width: f32, measure: &dyn Fn(&ShapeTextRun, f32, &str) -> f32) -> Vec<(Word<'a>, f32)> {
    let wide = |run: &ShapeTextRun, text: &str| measure(run, run.size * PX_PER_PT, text);
    let mut out = Vec::with_capacity(words.len());
    for word in words {
        let taken = wide(word.run, &word.text);
        if wide(word.run, word.text.trim_end_matches(' ')) <= width || !word.text.chars().any(line_breaks::is_east_asian) {
            out.push((word, taken));
            continue;
        }
        let (mut part, mut last) = (Word { run: word.run, text: String::new(), starts: word.starts }, None);
        for c in word.text.chars() {
            // A space ends its line: it goes with the character before it.
            if c != ' ' && last.is_some_and(|last| line_breaks::is_east_asian(last) || line_breaks::is_east_asian(c)) {
                let done = std::mem::replace(&mut part, Word { run: word.run, text: String::new(), starts: true });
                let taken = wide(done.run, &done.text);
                out.push((done, taken));
            }
            part.text.push(c);
            if c != ' ' {
                last = Some(c);
            }
        }
        let taken = wide(part.run, &part.text);
        out.push((part, taken));
    }
    out
}

/// Where a shape `w` × `h` (sheet pixels) has its text, inside its insets: x, y, width and height. The
/// area an outline has for text is smaller than its box where the box's corners are outside of it.
pub fn text_area(text: &ShapeText, w: f32, h: f32) -> [f32; 4] {
    let room = text.outline.as_ref().and_then(|outline| {
        // A quarter of a turn stands the outline on its side about the centre of the box.
        let (w, h) = (f64::from(w), f64::from(h));
        let area = kition_office_core::preset::build(&outline.preset, w, h, &outline.adjust)?.text_rect;
        let (x0, x1) = if outline.flip_h { (w - area.x1, w - area.x0) } else { (area.x0, area.x1) };
        let (y0, y1) = if outline.flip_v { (h - area.y1, h - area.y0) } else { (area.y0, area.y1) };
        // How far each side is from the centre: left, top, right, bottom.
        let mut sides = [w / 2.0 - x0, h / 2.0 - y0, x1 - w / 2.0, y1 - h / 2.0];
        sides.rotate_right(usize::from(outline.quarters));
        Some([w / 2.0 - sides[0], h / 2.0 - sides[1], w / 2.0 - sides[2], h / 2.0 - sides[3]])
    });
    let room = room.map_or([0.0; 4], |room| room.map(|side| if side.is_finite() { side.max(0.0) as f32 } else { 0.0 }));
    let [il, it, ir, ib] = std::array::from_fn(|side| text.insets[side] * PX_PER_PT + room[side]);
    [il, it, w - il - ir, h - it - ib]
}

/// The pieces of `text` in a box `w` × `h` (sheet pixels); `measure` gives the width (pixels) of
/// some text of a run at a size (pixels).
pub fn layout<'a>(text: &'a ShapeText, w: f32, h: f32, measure: &dyn Fn(&ShapeTextRun, f32, &str) -> f32) -> Vec<Piece<'a>> {
    let [left, top, width, room] = text_area(text, w, h);
    // Lines: (height, baseline offset, width, align, pieces with x from the line start).
    let mut lines: Vec<(f32, f32, f32, TextPlace, Vec<Piece<'a>>)> = Vec::new();
    let mut space_before = Vec::new();
    for para in text.paras.iter().take(10_000) {
        let indent = para.indent * PX_PER_PT;
        let avail = (width - indent).max(1.0);
        let height = |size_px: f32| para.line_points.map_or(size_px * 1.2 * para.line_multiple, |p| p * PX_PER_PT);
        let first_line = lines.len();
        let mut line: Vec<Piece<'a>> = Vec::new();
        let (mut x, mut tallest) = (0.0f32, 0.0f32);
        let finish = |line: &mut Vec<Piece<'a>>, x: f32, tallest: f32, lines: &mut Vec<(f32, f32, f32, TextPlace, Vec<Piece<'a>>)>| {
            let size = if tallest > 0.0 { tallest } else { para.size * PX_PER_PT };
            let lh = height(size).max(1.0);
            // The baseline sits where a line of `size` puts it, the extra spacing above.
            lines.push((lh, lh - size * 0.25, x, para.align, std::mem::take(line)));
        };
        let words = fitted(words(&para.runs), if text.wrap { avail } else { f32::INFINITY }, measure);
        // How much a line takes that goes on with a word: up to the next one it may end before, without the
        // spaces at the end.
        let mut needed: Vec<f32> = words.iter().map(|(_, taken)| *taken).collect();
        let mut rest = 0.0;
        for ((word, _), needed) in words.iter().zip(&mut needed).rev() {
            if rest == 0.0 && word.text.ends_with(' ') {
                *needed = measure(word.run, word.run.size * PX_PER_PT, word.text.trim_end_matches(' '));
            }
            *needed += rest;
            rest = if word.starts { 0.0 } else { *needed };
        }
        for ((word, ww), needed) in words.into_iter().zip(needed) {
            let size = word.run.size * PX_PER_PT;
            if text.wrap && word.starts && x > 0.0 && x + needed > avail && !word.text.trim().is_empty() {
                finish(&mut line, x, tallest, &mut lines);
                (x, tallest) = (0.0, 0.0);
            }
            tallest = tallest.max(size);
            match line.last_mut() {
                // Words of one run on one line draw as one piece.
                Some(p) if std::ptr::eq(p.run, word.run) => p.text.push_str(&word.text),
                _ => line.push(Piece { x: indent + x, baseline: 0.0, size, text: word.text, run: word.run }),
            }
            x += ww;
        }
        finish(&mut line, x, tallest, &mut lines);
        space_before.push((first_line, para.space_before * PX_PER_PT));
    }
    // Space before each paragraph (not above the first).
    let mut extra = vec![0.0f32; lines.len()];
    for (i, (line, space)) in space_before.into_iter().enumerate() {
        if i > 0
            && let Some(e) = extra.get_mut(line)
        {
            *e = space;
        }
    }
    let total: f32 = lines.iter().map(|l| l.0).sum::<f32>() + extra.iter().sum::<f32>();
    let mut y = match text.anchor {
        TextPlace::Start => top,
        TextPlace::Middle => top + (room - total) / 2.0,
        TextPlace::End => top + room - total,
    };
    let mut out = Vec::new();
    for ((lh, base, taken, align, pieces), gap) in lines.into_iter().zip(extra) {
        y += gap;
        // A line that is wider than the area stands over both of its sides.
        let free = width - taken;
        let dx = left
            + match align {
                TextPlace::Start => 0.0,
                TextPlace::Middle => free / 2.0,
                TextPlace::End => free,
            };
        for mut p in pieces {
            p.x += dx;
            p.baseline = y + base;
            out.push(p);
        }
        y += lh;
    }
    out
}

/// The face shape text is drawn and printed with: Ubuntu Light (bundled), as Kition Sheet's page
/// draws it (`None` only if the bundled face would not load).
pub fn face() -> Option<&'static ab_glyph::FontArc> {
    static FACE: std::sync::OnceLock<Option<ab_glyph::FontArc>> = std::sync::OnceLock::new();
    FACE.get_or_init(|| ab_glyph::FontArc::try_from_slice(crate::fonts::UBUNTU_LIGHT).ok()).as_ref()
}

/// The width (pixels) of `text` at `size` pixels in `font`, kerned.
pub fn text_width(font: &ab_glyph::FontArc, size: f32, text: &str) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let scaled = font.as_scaled(ab_glyph::PxScale::from(size));
    let mut last = None;
    let mut w = 0.0;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(prev) = last {
            w += scaled.kern(prev, id);
        }
        w += scaled.h_advance(id);
        last = Some(id);
    }
    w
}

/// The glyph outlines of `text` at `size` pixels in `font`, its baseline at `y` from `x`;
/// `italic` slants them (a synthetic oblique, as the page draws it).
pub fn outline(font: &ab_glyph::FontArc, size: f32, text: &str, x: f64, y: f64, italic: bool) -> kition_office_core::kurbo::BezPath {
    use ab_glyph::{Font, ScaleFont};
    use kition_office_core::kurbo::{BezPath, Point};
    let scaled = font.as_scaled(ab_glyph::PxScale::from(size));
    let (kx, ky) = (f64::from(scaled.h_scale_factor()), f64::from(scaled.v_scale_factor()));
    let mut path = BezPath::new();
    let (mut pen, mut last) = (x, None);
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(prev) = last {
            pen += f64::from(scaled.kern(prev, id));
        }
        let at = |p: ab_glyph::Point| {
            let (gx, gy) = (f64::from(p.x) * kx, f64::from(p.y) * ky);
            Point::new(pen + gx + if italic { gy * 0.21 } else { 0.0 }, y - gy)
        };
        if let Some(o) = font.outline(id) {
            let mut end: Option<Point> = None;
            for curve in &o.curves {
                let (start, stop) = match curve {
                    ab_glyph::OutlineCurve::Line(a, b) | ab_glyph::OutlineCurve::Quad(a, _, b) | ab_glyph::OutlineCurve::Cubic(a, _, _, b) => {
                        (at(*a), at(*b))
                    }
                };
                if end.is_none_or(|e| (e - start).hypot() > 1e-6) {
                    if end.is_some() {
                        path.close_path();
                    }
                    path.move_to(start);
                }
                match curve {
                    ab_glyph::OutlineCurve::Line(..) => path.line_to(stop),
                    ab_glyph::OutlineCurve::Quad(_, q, _) => path.quad_to(at(*q), stop),
                    ab_glyph::OutlineCurve::Cubic(_, q, r, _) => path.curve_to(at(*q), at(*r), stop),
                }
                end = Some(stop);
            }
            if end.is_some() {
                path.close_path();
            }
        }
        pen += f64::from(scaled.h_advance(id));
        last = Some(id);
    }
    path
}

/// Art text (KitDrawing 1.3 DR26): runs' outlines (shape pixels, each with its colour) filling the
/// text area `margins` (x, y, w, h), bent by `preset` at its `adjust` values with the warp
/// geometry Kition's kits share, and mapped by `place`: each run's contours, flattened.
pub fn warped_contours<C: Copy>(
    runs: &[(C, kition_office_core::kurbo::BezPath)],
    margins: (f64, f64, f64, f64),
    preset: &str,
    adjust: &[(String, f64)],
    place: kition_office_core::kurbo::Affine,
) -> Vec<(C, Vec<Vec<[f32; 2]>>)> {
    use kition_office_core::kurbo::{Affine, PathEl, Shape as _};
    let ink = runs.iter().filter(|(_, p)| !p.elements().is_empty()).map(|(_, p)| p.bounding_box()).reduce(|a, b| a.union(b));
    let Some(ink) = ink.filter(|b| b.width() > 0.0 && b.height() > 0.0) else { return Vec::new() };
    let (x, y, w, h) = margins;
    let fit = Affine::scale_non_uniform(w / ink.width(), h / ink.height()) * Affine::translate(-ink.origin().to_vec2());
    let back = place * Affine::translate((x, y));
    runs.iter()
        .filter(|(_, p)| !p.elements().is_empty())
        .map(|(color, p)| {
            let bent = back * kition_office_core::warp::warp_path_adj(preset, adjust, w, h, &(fit * p));
            let mut contours: Vec<Vec<[f32; 2]>> = Vec::new();
            for el in bent.elements() {
                match *el {
                    PathEl::MoveTo(q) => contours.push(vec![[q.x as f32, q.y as f32]]),
                    PathEl::LineTo(q) => {
                        if let Some(c) = contours.last_mut() {
                            c.push([q.x as f32, q.y as f32]);
                        }
                    }
                    _ => {}
                }
            }
            (*color, contours)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_sheet_model::{Shape, ShapeKind};

    fn fixed(_: &ShapeTextRun, size: f32, text: &str) -> f32 {
        text.chars().count() as f32 * size * 0.5
    }

    #[test]
    fn plain_text_wraps_at_spaces_and_between_east_asian_characters() {
        let sh = Shape {
            kind: ShapeKind::TextBox,
            text: kition_sheet_model::stored::TextBody::plain("aaaa bbbb cccc\n\u{4E00}\u{4E01}\u{4E02}\u{4E03}\u{4E04}\u{4E05}\u{4E06}\u{4E07}"),
            ..Default::default()
        };
        let text = shape_text(&sh);
        // 11 pt is 14.67 px, a character 7.33 px: six characters fit in 50 px of room.
        let pieces = layout(&text, 50.0 + 2.0 * 9.6, 400.0, &fixed);
        let lines: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(lines, ["aaaa ", "bbbb ", "cccc", "\u{4E00}\u{4E01}\u{4E02}\u{4E03}\u{4E04}\u{4E05}", "\u{4E06}\u{4E07}"]);
        // A text box's text starts at its top left inset, one line under the other.
        assert!((pieces[0].x - 9.6).abs() < 1e-3);
        assert!(pieces[1].baseline > pieces[0].baseline);
    }

    #[test]
    fn a_shape_whose_text_leaves_its_place_out_is_drawn_at_the_top_left() {
        let sh = Shape { kind: ShapeKind::Shape, text: kition_sheet_model::stored::TextBody::plain("ab"), ..Default::default() };
        let text = shape_text(&sh);
        assert_eq!((text.anchor, text.paras[0].align), (TextPlace::Start, TextPlace::Start));
        let pieces = layout(&text, 200.0, 100.0, &fixed);
        assert!((pieces[0].x - 9.6).abs() < 1e-3 && pieces[0].baseline < 30.0, "{pieces:?}");
    }

    #[test]
    fn a_shape_centres_its_plain_text() {
        let mut sh = Shape { kind: ShapeKind::Shape, ..Default::default() };
        sh.set_text("ab");
        let text = shape_text(&sh);
        let pieces = layout(&text, 200.0, 100.0, &fixed);
        let width = 2.0 * 11.0 * PX_PER_PT * 0.5;
        assert!((pieces[0].x - (200.0 - width) / 2.0).abs() < 1e-3, "{pieces:?}");
        assert!(pieces[0].baseline > 40.0 && pieces[0].baseline < 60.0, "{pieces:?}");
    }

    #[test]
    fn marks_stay_with_their_text_at_the_ends_of_lines() {
        let lines = |runs: &[&str], chars: f32| -> Vec<String> {
            let mut text =
                shape_text(&Shape { kind: ShapeKind::TextBox, text: kition_sheet_model::stored::TextBody::plain("a"), ..Default::default() });
            let first = text.paras[0].runs[0].clone();
            text.paras[0].runs = runs.iter().map(|t| ShapeTextRun { text: (*t).to_owned(), ..first.clone() }).collect();
            let mut lines: Vec<(f32, String)> = Vec::new();
            for piece in layout(&text, chars * 11.0 * PX_PER_PT * 0.5 + 0.1 + 2.0 * 9.6, 400.0, &fixed) {
                match lines.last_mut() {
                    Some((y, line)) if (*y - piece.baseline).abs() < 1e-3 => line.push_str(&piece.text),
                    _ => lines.push((piece.baseline, piece.text)),
                }
            }
            lines.into_iter().map(|(_, line)| line).collect()
        };
        // None starts with a closing mark or ends with an opening one.
        assert_eq!(lines(&["\u{4E00}\u{4E8C}\u{4E09}\u{FF0C}\u{56DB}"], 3.0), ["\u{4E00}\u{4E8C}", "\u{4E09}\u{FF0C}\u{56DB}"]);
        assert_eq!(lines(&["\u{4E00}\u{4E8C}\u{FF08}\u{4E09}\u{FF09}"], 3.0), ["\u{4E00}\u{4E8C}", "\u{FF08}\u{4E09}\u{FF09}"]);
        // Nor where the mark, or the rest of a word, is in a run of its own.
        assert_eq!(lines(&["\u{4E00}\u{4E8C}\u{4E09}", "\u{FF0C}", "\u{56DB}"], 3.0), ["\u{4E00}\u{4E8C}", "\u{4E09}\u{FF0C}\u{56DB}"]);
        assert_eq!(lines(&["ab cd", "ef gh"], 5.0), ["ab ", "cdef ", "gh"]);
        // The space a run starts with takes no room at the end of a line.
        assert_eq!(lines(&["aa bb", " cc"], 5.0), ["aa bb ", "cc"]);
        // Nor after a space, in text with East Asian characters.
        assert_eq!(lines(&["\u{4E00}\u{4E8C} \u{2014}\u{2014} \u{4E09}"], 4.0), ["\u{4E00}", "\u{4E8C} \u{2014}\u{2014} ", "\u{4E09}"]);
        assert_eq!(lines(&["ab \u{2014} cd"], 3.0), ["ab ", "\u{2014} ", "cd"]);
        // A row of marks wider than the area goes on on the next line.
        assert_eq!(lines(&["\u{4E00}\u{FF01}\u{FF01}\u{FF01}\u{FF01}"], 3.0), ["\u{4E00}\u{FF01}\u{FF01}", "\u{FF01}\u{FF01}"]);
        assert_eq!(lines(&["abcd\u{FF0C}ef"], 3.0), ["abcd", "\u{FF0C}ef"]);
        assert_eq!(lines(&["\u{4E00}\u{4E8C} \u{2014}\u{2014} \u{4E09}"], 3.0), ["\u{4E00}\u{4E8C} ", "\u{2014}\u{2014} ", "\u{4E09}"]);
    }

    #[test]
    fn text_is_in_the_area_its_outline_has_for_it() {
        let shape =
            |geometry| Shape { kind: ShapeKind::Shape, text: kition_sheet_model::stored::TextBody::plain("ab"), geometry, ..Default::default() };
        let area = |geometry| text_area(&shape_text(&shape(geometry)), 200.0, 100.0);
        let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1);
        assert!(close(area(kition_sheet_model::stored::Geom::preset("rect")), [9.6, 4.8, 200.0 - 19.2, 100.0 - 9.6]));
        // The box inside an ellipse: its sides stand at the cosine of 45 degrees.
        let inside = (1.0 - std::f32::consts::FRAC_1_SQRT_2) / 2.0;
        let [x, y, w, h] = area(kition_sheet_model::stored::Geom::preset("ellipse"));
        assert!((x - 200.0 * inside - 9.6).abs() < 0.1 && (y - 100.0 * inside - 4.8).abs() < 0.1, "{x} {y}");
        assert!((w - (200.0 * (1.0 - 2.0 * inside) - 19.2)).abs() < 0.1 && (h - (100.0 * (1.0 - 2.0 * inside) - 9.6)).abs() < 0.1, "{w} {h}");
        let text = shape_text(&shape(kition_sheet_model::stored::Geom::preset("ellipse")));
        assert!((layout(&text, 200.0, 100.0, &fixed)[0].x - x).abs() < 1e-3);
        // The area is where the outline is seen: a triangle has it below the middle, upside down above it,
        // and on its side beside it. A shape turned aslant has its whole box.
        let triangle = |flip_v, rotation| {
            let shape = Shape { flip_v, rotation, ..shape(kition_sheet_model::stored::Geom::preset("triangle")) };
            text_area(&shape_text(&shape), 100.0, 100.0)
        };
        let (left, top, across, down) = (25.0 + 9.6, 50.0 + 4.8, 50.0 - 19.2, 50.0 - 9.6);
        assert!(close(triangle(false, 0.0), [left, top, across, down]), "{:?}", triangle(false, 0.0));
        for upside_down in [triangle(true, 0.0), triangle(false, 180.0)] {
            assert!(close(upside_down, [left, 4.8, across, down]), "{upside_down:?}");
        }
        assert!(close(triangle(true, 180.0), triangle(false, 0.0)));
        // A quarter of a turn clockwise: the base is at the left.
        assert!(close(triangle(false, 90.0), [9.6, 25.0 + 4.8, 50.0 - 19.2, 50.0 - 9.6]), "{:?}", triangle(false, 90.0));
        assert!(close(triangle(false, 30.0), [9.6, 4.8, 100.0 - 19.2, 100.0 - 9.6]));
    }

    #[test]
    fn a_line_wider_than_the_area_is_centred_over_it() {
        // A number in a small circle stands in its middle, as it does in a large one.
        let mut sh = Shape { kind: ShapeKind::Shape, geometry: kition_sheet_model::stored::Geom::preset("ellipse"), ..Default::default() };
        sh.set_text("10");
        let text = shape_text(&sh);
        for size in [20.0, 30.0, 200.0] {
            let piece = &layout(&text, size, size, &fixed)[0];
            assert!((piece.x + 11.0 * PX_PER_PT * 0.5 - size / 2.0).abs() < 0.01, "{size}: {piece:?}");
        }
    }
}
