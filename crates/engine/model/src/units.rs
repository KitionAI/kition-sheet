//! Spreadsheet lengths: Kition Sheet's own units, not ones derived from
//! Windows' 96 dpi pixels.
//!
//! - **Column widths.** A width of `w` characters is `w` times one *character unit*, a whole
//!   number of 1/180-inch steps (0.4 pt) set by the workbook's default font: its digit width
//!   at that resolution. Calibri, Arial or Helvetica at 11 pt is 16 steps (6.4 pt, 8.53 px), so
//!   a column 10 characters wide is 64 pt. There is no padding term.
//! - **Row heights are whole points.** A row the kit sizes itself is one line of the default font:
//!   16 pt at 11 pt, whatever the face ([`default_row_height_pt`]); a height a file gives that
//!   is not a whole number of pixels (`ht="37.15"`) is cut to whole points ([`file_row_height_pt`]).
//! - **Wrapped text.** Lines are 1.525 em apart ([`line_pitch_pt`]); a row of `n` wrapped lines
//!   is `n` pitches tall, rounded up to a whole point ([`wrapped_height_pt`]).

/// One step of the character unit, in points (1/180 inch).
pub const CHAR_STEP_PT: f64 = 0.4;

/// Pixels (96 dpi) per point.
pub const PX_PER_PT: f64 = 96.0 / 72.0;

/// How a face's digits measure: their width in em, and whether the width in steps rounds to
/// the nearest step (else up).
fn digit_em(font: &str) -> (f64, bool) {
    let name = font.trim().to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| name.contains(k));
    if has(&["仿宋", "fangsong"]) {
        (0.545, false)
    } else if has(&["楷", "kaiti", "stkaiti"]) {
        (0.5, false)
    } else if has(&["宋", "simsun", "songti", "stsong", "nsimsun"]) {
        (7.0 / 15.0, true)
    } else if has(&["雅黑", "yahei", "pingfang", "苹方", "等线", "dengxian", "cambria"]) {
        (0.6, false)
    } else if has(&["times", "georgia", "garamond", "palatino", "book antiqua", "serif"]) && !name.contains("sans") {
        (0.5, false)
    } else {
        (0.556, false)
    }
}

/// The character unit for a default font, in 1/180-inch steps (16 for Calibri 11).
pub fn char_steps(font: &str, size: f32) -> f64 {
    let size = if size.is_finite() { f64::from(size).clamp(1.0, 409.0) } else { 11.0 };
    let (em, nearest) = digit_em(font);
    let steps = size * 2.5 * em;
    let steps = if nearest { (steps + 0.5).floor() } else { (steps - 1e-6).ceil() };
    steps.max(1.0)
}

/// The width of one character of column width, in pixels at 96 dpi.
pub fn char_width_px(font: &str, size: f32) -> f64 {
    char_steps(font, size) * CHAR_STEP_PT * PX_PER_PT
}

/// The height of a row of one line in a font of `size` points (any face), in whole
/// points.
pub fn default_row_height_pt(size: f32) -> f64 {
    // Font size → row height (pt).
    const TABLE: [(f64, f64); 10] =
        [(9.0, 13.0), (10.0, 15.0), (11.0, 16.0), (12.0, 17.0), (13.0, 19.0), (14.0, 20.0), (16.0, 23.0), (18.0, 26.0), (24.0, 34.0), (36.0, 51.0)];
    let size = if size.is_finite() { f64::from(size).clamp(1.0, 409.0) } else { 11.0 };
    let first = TABLE[0];
    let last = TABLE[TABLE.len() - 1];
    let exact = if size <= first.0 {
        first.1 * size / first.0
    } else if size >= last.0 {
        last.1 * size / last.0
    } else {
        TABLE.windows(2).find(|pair| size <= pair[1].0).map_or(last.1, |pair| {
            let ((a, ha), (b, hb)) = (pair[0], pair[1]);
            ha + (hb - ha) * (size - a) / (b - a)
        })
    };
    exact.round().max(1.0)
}

/// A row height a file gives (`ht`, points): whole points, cut down,
/// unless it is a whole number of pixels (as Kition Sheet and other spreadsheet apps write them), which is kept.
/// A height that came through an `f32` of pixels is a little off (92 pt is 91.999998): whole points
/// are told within a thousandth, so the same height read again is the same.
pub fn file_row_height_pt(pt: f64) -> f64 {
    if !pt.is_finite() || pt <= 0.0 {
        return 0.0;
    }
    let whole = pt.round();
    if whole >= 1.0 && (pt - whole).abs() < 1e-3 {
        return whole;
    }
    let px = pt * PX_PER_PT;
    if (px - px.round()).abs() < 0.01 { pt } else { pt.floor().max(1.0) }
}

/// The distance between the baselines of wrapped lines in a font of `size` points, in points.
pub fn line_pitch_pt(size: f32) -> f64 {
    let size = if size.is_finite() { f64::from(size).clamp(1.0, 409.0) } else { 11.0 };
    size * 1.525
}

/// The height of a row holding `lines` wrapped lines in a font of `size` points, in points.
pub fn wrapped_height_pt(size: f32, lines: usize) -> f64 {
    let lines = lines.clamp(1, 10_000) as f64;
    (lines * line_pitch_pt(size) - 1e-6).ceil()
}

/// The space between the text at the bottom of a cell and the cell's edge, in points.
const FOOT_PT: f64 = 0.45;

/// How far below the top of a cell `height` tall the first baseline of its text is, in points.
/// The text is `lines` lines in a font of `size` points and reaches `below` under its baseline: the
/// descent of its face. Text at the bottom stands on the cell's edge by that descent, whatever its face
/// and the row's height; the line box ([`line_pitch_pt`]) is that of Chinese faces, which hang lower
/// than Latin ones. Lines that are taller together than the cell start at its top.
pub fn first_baseline_pt(align: crate::VAlign, height: f64, lines: usize, size: f32, below: f64) -> f64 {
    use crate::VAlign;
    let em = if size.is_finite() { f64::from(size).clamp(1.0, 409.0) } else { 11.0 };
    let top = em * 1.1;
    let pitch = line_pitch_pt(size);
    let following = lines.clamp(1, 10_000) as f64 * pitch - pitch;
    let first = match align {
        VAlign::Top => top,
        VAlign::Center | VAlign::Justify | VAlign::Distributed => (height - pitch - following) / 2.0 + top,
        VAlign::Bottom => height - FOOT_PT - below - following,
    };
    if lines > 1 { first.max(top) } else { first }
}

/// The face of a font as a file names it: a theme font (`scheme` minor or major) is the
/// theme's Latin face.
pub fn face_name<'a>(font: &'a crate::Font, theme: &'a crate::Theme) -> &'a str {
    match font.scheme.as_deref() {
        Some("minor") if !theme.minor_font.is_empty() => &theme.minor_font,
        Some("major") if !theme.major_font.is_empty() => &theme.major_font,
        _ => &font.name,
    }
}

/// The workbook's default font (its Normal style's): face name and size.
pub fn normal_font(wb: &crate::Workbook) -> (String, f32) {
    let font = &wb.styles.get(crate::StyleId::DEFAULT).font;
    (face_name(font, &wb.theme).to_owned(), font.size)
}

/// The width of one character of column width in a workbook, in pixels at 96 dpi.
pub fn workbook_char_px(wb: &crate::Workbook) -> f64 {
    let (name, size) = normal_font(wb);
    char_width_px(&name, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The character units of the default fonts.
    #[test]
    fn character_units_follow_the_default_font() {
        for (font, size, steps) in [
            ("Calibri", 11.0, 16.0),
            ("Calibri", 12.0, 17.0),
            ("Calibri", 10.0, 14.0),
            ("Arial", 11.0, 16.0),
            ("Helvetica", 11.0, 16.0),
            ("黑体", 11.0, 16.0),
            ("微软雅黑", 11.0, 17.0),
            ("Cambria", 11.0, 17.0),
            ("Times New Roman", 11.0, 14.0),
            ("仿宋", 11.0, 15.0),
            ("楷体", 11.0, 14.0),
            ("宋体", 9.0, 11.0),
            ("宋体", 10.0, 12.0),
            ("宋体", 11.0, 13.0),
            ("宋体", 12.0, 14.0),
            ("宋体", 13.0, 15.0),
            ("宋体", 14.0, 16.0),
            ("宋体", 16.0, 19.0),
            ("宋体", 18.0, 21.0),
            ("宋体", 24.0, 28.0),
            ("宋体", 36.0, 42.0),
        ] {
            assert_eq!(char_steps(font, size), steps, "{font} {size}");
        }
        assert!((char_width_px("Calibri", 11.0) - 8.5333).abs() < 0.001);
    }

    #[test]
    fn text_stands_on_the_bottom_of_its_cell_by_its_descent() {
        use crate::VAlign::{Bottom, Center, Top};
        // 11 pt text reaching 3 pt under its baseline, in a new sheet's row and in a taller one.
        for height in [14.25, 30.0] {
            assert!((first_baseline_pt(Bottom, height, 1, 11.0, 3.0) - (height - 3.45)).abs() < 1e-9);
        }
        // At the top and in the middle the face does not matter.
        for below in [2.0, 3.0] {
            assert!((first_baseline_pt(Top, 30.0, 1, 10.0, below) - 11.0).abs() < 1e-9);
            assert!((first_baseline_pt(Center, 30.0, 1, 10.0, below) - 18.375).abs() < 1e-9);
        }
        // The last of two lines stands as one line does; two that do not fit start at the top.
        assert!((first_baseline_pt(Bottom, 40.0, 2, 10.0, 3.0) + line_pitch_pt(10.0) - 36.55).abs() < 1e-9);
        for align in [Top, Center, Bottom] {
            assert!((first_baseline_pt(align, 20.0, 2, 10.0, 3.0) - 11.0).abs() < 1e-9);
        }
    }

    #[test]
    fn row_heights_and_wrapped_lines() {
        assert_eq!(default_row_height_pt(11.0), 16.0);
        assert_eq!(default_row_height_pt(9.0), 13.0);
        assert_eq!(default_row_height_pt(15.0), 22.0);
        // Heights a generator wrote (37.15 pt) are cut to whole points; whole pixels are kept.
        assert_eq!(file_row_height_pt(37.15), 37.0);
        assert_eq!(file_row_height_pt(14.6), 14.0);
        assert_eq!(file_row_height_pt(14.25), 14.25);
        assert_eq!(file_row_height_pt(16.0), 16.0);
        // Every whole height is the same after a way through pixels held in an `f32`.
        for pt in 1..=409 {
            let px = (f64::from(pt) * PX_PER_PT) as f32;
            assert_eq!(file_row_height_pt(f64::from(px) / PX_PER_PT), f64::from(pt));
        }
        // Four, six and eight lines of 10 pt text: 61, 92 and 122 pt.
        assert_eq!(wrapped_height_pt(10.0, 4), 61.0);
        assert_eq!(wrapped_height_pt(10.0, 6), 92.0);
        assert_eq!(wrapped_height_pt(10.0, 8), 122.0);
        // Hostile sizes stay finite.
        assert!(first_baseline_pt(crate::VAlign::Bottom, 16.0, usize::MAX, f32::NAN, 3.0).is_finite());
        assert!(default_row_height_pt(f32::NAN).is_finite() && char_steps("x", f32::INFINITY).is_finite());
    }
}
