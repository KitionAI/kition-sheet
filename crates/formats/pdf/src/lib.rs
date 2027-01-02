//! A tiny, self-contained PDF 1.7 writer for Kition Sheet's print and PDF export.
//!
//! - The 14 standard fonts (no embedding) with WinAnsiEncoding, plus approximate width tables
//!   ([`text_width`]) so callers can measure, align and wrap text.
//! - Vector drawing: rectangles, lines (solid or dashed), polygons, circles (Bézier), clipping.
//! - RGBA images as RGB image XObjects with a soft mask for alpha (run-length encoded).
//! - Coordinates are points with a **top-left origin** (y grows down); text `y` is the baseline.
//!
//! Streams are written uncompressed (images use the trivial RunLengthDecode filter); the one
//! dependency reads the fonts a host lends ([`lend`]).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod fonts;
mod lent;
mod metrics;
mod order;
mod package;
mod truetype;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

pub use lent::{Lent, LentFace, lend, lent, lent_at};
pub use order::{in_order, is_unseen, raised, stands_on};
pub use package::{
    PACKAGE, TriedFor, add_interim_glyphs, add_package_font, fonts_from_package, has_package_fonts, interim_font, interim_text, want_package_font,
    want_package_text, wanted_package_fonts,
};
pub use truetype::{TrueType, add_font, drawn_as};

/// RGB colour, 0–255 per channel.
pub type Rgb = [u8; 3];

/// The standard 14 fonts minus Symbol and ZapfDingbats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Font {
    #[default]
    Helvetica,
    HelveticaBold,
    HelveticaOblique,
    HelveticaBoldOblique,
    TimesRoman,
    TimesBold,
    TimesItalic,
    TimesBoldItalic,
    Courier,
    CourierBold,
    CourierOblique,
    CourierBoldOblique,
}

/// A font family for [`Font::styled`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Family {
    #[default]
    Sans,
    Serif,
    Mono,
}

impl Font {
    pub const ALL: [Font; 12] = [
        Font::Helvetica,
        Font::HelveticaBold,
        Font::HelveticaOblique,
        Font::HelveticaBoldOblique,
        Font::TimesRoman,
        Font::TimesBold,
        Font::TimesItalic,
        Font::TimesBoldItalic,
        Font::Courier,
        Font::CourierBold,
        Font::CourierOblique,
        Font::CourierBoldOblique,
    ];

    /// PostScript base font name.
    pub fn base_name(self) -> &'static str {
        match self {
            Font::Helvetica => "Helvetica",
            Font::HelveticaBold => "Helvetica-Bold",
            Font::HelveticaOblique => "Helvetica-Oblique",
            Font::HelveticaBoldOblique => "Helvetica-BoldOblique",
            Font::TimesRoman => "Times-Roman",
            Font::TimesBold => "Times-Bold",
            Font::TimesItalic => "Times-Italic",
            Font::TimesBoldItalic => "Times-BoldItalic",
            Font::Courier => "Courier",
            Font::CourierBold => "Courier-Bold",
            Font::CourierOblique => "Courier-Oblique",
            Font::CourierBoldOblique => "Courier-BoldOblique",
        }
    }

    fn is_bold(self) -> bool {
        use Font::{CourierBold, CourierBoldOblique, HelveticaBold, HelveticaBoldOblique, TimesBold, TimesBoldItalic};
        matches!(self, HelveticaBold | HelveticaBoldOblique | TimesBold | TimesBoldItalic | CourierBold | CourierBoldOblique)
    }

    fn is_italic(self) -> bool {
        use Font::{CourierBoldOblique, CourierOblique, HelveticaBoldOblique, HelveticaOblique, TimesBoldItalic, TimesItalic};
        matches!(self, HelveticaOblique | HelveticaBoldOblique | TimesItalic | TimesBoldItalic | CourierOblique | CourierBoldOblique)
    }

    fn index(self) -> usize {
        Font::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }

    /// The face of `family` with the given weight and slant.
    pub fn styled(family: Family, bold: bool, italic: bool) -> Font {
        match (family, bold, italic) {
            (Family::Sans, false, false) => Font::Helvetica,
            (Family::Sans, true, false) => Font::HelveticaBold,
            (Family::Sans, false, true) => Font::HelveticaOblique,
            (Family::Sans, true, true) => Font::HelveticaBoldOblique,
            (Family::Serif, false, false) => Font::TimesRoman,
            (Family::Serif, true, false) => Font::TimesBold,
            (Family::Serif, false, true) => Font::TimesItalic,
            (Family::Serif, true, true) => Font::TimesBoldItalic,
            (Family::Mono, false, false) => Font::Courier,
            (Family::Mono, true, false) => Font::CourierBold,
            (Family::Mono, false, true) => Font::CourierOblique,
            (Family::Mono, true, true) => Font::CourierBoldOblique,
        }
    }

    /// Picks a standard family for a font name: serif faces map to Times, monospaced ones to
    /// Courier, everything else to Helvetica.
    pub fn family_for(name: &str) -> Family {
        let n = name.to_ascii_lowercase();
        const SERIF: [&str; 10] = ["times", "cambria", "georgia", "garamond", "serif", "book", "palatino", "baskerville", "tinos", "caladea"];
        const MONO: [&str; 8] = ["courier", "consolas", "mono", "menlo", "lucida console", "cousine", "code", "typewriter"];
        if MONO.iter().any(|m| n.contains(m)) {
            Family::Mono
        } else if SERIF.iter().any(|s| n.contains(s)) && !n.contains("sans") {
            Family::Serif
        } else {
            Family::Sans
        }
    }

    /// How far the font reaches below the baseline, in 1/1000 em: as the open faces of its widths do
    /// (Arimo, Tinos, Cousine), which the grid draws such text in.
    fn descent(self) -> u16 {
        match self {
            Font::Helvetica | Font::HelveticaBold | Font::HelveticaOblique | Font::HelveticaBoldOblique => 212,
            Font::TimesRoman | Font::TimesBold | Font::TimesItalic | Font::TimesBoldItalic => 216,
            Font::Courier | Font::CourierBold | Font::CourierOblique | Font::CourierBoldOblique => 300,
        }
    }

    /// Advance width of a character in 1/1000 em.
    pub fn char_width(self, c: char) -> u16 {
        let table: Option<&[u16; 95]> = match self {
            Font::Helvetica | Font::HelveticaOblique => Some(&metrics::HELVETICA),
            Font::HelveticaBold | Font::HelveticaBoldOblique => Some(&metrics::HELVETICA_BOLD),
            Font::TimesRoman | Font::TimesItalic => Some(&metrics::TIMES),
            Font::TimesBold | Font::TimesBoldItalic => Some(&metrics::TIMES_BOLD),
            _ => None,
        };
        let Some(table) = table else { return 600 };
        let ascii = |c: char| -> Option<u16> {
            let i = (c as u32).checked_sub(32)? as usize;
            table.get(i).copied()
        };
        if let Some(w) = ascii(c) {
            return w;
        }
        match c {
            '—' | '…' | '‰' | '™' => 1000,
            _ => metrics::fold(c).and_then(ascii).unwrap_or(match self {
                Font::TimesRoman | Font::TimesItalic | Font::TimesBold | Font::TimesBoldItalic => 500,
                _ => 556,
            }),
        }
    }
}

/// Whether `c` needs an embedded font (the standard fonts' WinAnsiEncoding lacks it).
fn needs_embedding(c: char) -> bool {
    win_ansi(c) == b'?' && c != '?' && !c.is_control()
}

/// What text is set in: a standard font, and the face of the family the text names when the host
/// lent it ([`lend`]). A character that face lacks is drawn as in the standard font alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextFont {
    standard: Font,
    lent: Option<Lent>,
}

impl From<Font> for TextFont {
    fn from(standard: Font) -> TextFont {
        TextFont { standard, lent: None }
    }
}

impl TextFont {
    /// `family` in the weight and slant of `standard`, which stands in for it when the host has
    /// not lent it.
    pub fn named(standard: Font, family: &str) -> TextFont {
        TextFont { standard, lent: lent(family, standard.is_bold(), standard.is_italic()) }
    }

    fn face(self) -> Option<Arc<LentFace>> {
        self.lent.and_then(|lent| lent_at(lent.index))
    }
}

/// What draws a character.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The standard font.
    Standard,
    /// A font added for the characters the standard fonts lack ([`add_font`]).
    Added(usize),
    /// The lent face of the text's family.
    Lent(usize),
    /// A face compiled in ([`fonts`]).
    BuiltIn(usize),
    /// No font has the character: an empty box.
    Missing,
}

/// The built-in face whose empty box stands for a character no font has.
const BOX: usize = 1;

/// What draws `c` in text set in `font`, whose lent face is `own`; and its width there, in
/// thousandths of an em. A lent face draws only text that names its family: what a font lacks is
/// the same whatever other documents asked the host for.
fn source(font: TextFont, own: Option<&LentFace>, c: char) -> (Source, u32) {
    if let (Some(lent), Some(width)) = (font.lent, own.and_then(|face| face.width_1000(face.drawn_as(c)))) {
        return (Source::Lent(lent.index), width);
    }
    let standard = u32::from(font.standard.char_width(c));
    if !needs_embedding(c) {
        return (Source::Standard, standard);
    }
    if let Some((index, added)) = truetype::font_for(c) {
        return (Source::Added(index), added.width_1000(added.drawn_as(c)).unwrap_or(standard));
    }
    let faces = truetype::built_in();
    let own = faces.iter().enumerate().find_map(|(index, face)| Some((Source::BuiltIn(index), face.width_1000(face.drawn_as(c))?)));
    own.unwrap_or_else(|| (Source::Missing, faces.get(BOX).map_or(standard, |face| face.advance_1000(0))))
}

/// How far above the baseline a Thai mark that `font` draws stands on the sign `under` it, in ems ([`stands_on`]).
fn rise(which: Source, own: Option<&LentFace>, c: char, under: Option<char>) -> f32 {
    let Some(under) = under else { return 0.0 };
    let of = |face: &TrueType| Some((face.heights(under)?.0, face.heights(c)?.1));
    let heights = match which {
        Source::Added(index) => truetype::font_at(index).and_then(|face| of(&face)),
        Source::BuiltIn(index) => truetype::built_in().get(index).and_then(|face| of(face)),
        Source::Lent(_) => own.and_then(|face| Some((face.heights(under)?.0, face.heights(c)?.1))),
        Source::Standard | Source::Missing => None,
    };
    heights.map_or(0.0, |(top, bottom)| raised(top, bottom))
}

/// Width of `text` in points when set in `font` at `size` points: in the lent face of its family,
/// and, for characters the standard fonts lack, in the font that draws them ([`add_font`]).
pub fn text_width(font: impl Into<TextFont>, size: f32, text: &str) -> f32 {
    let font = font.into();
    let own = font.face();
    let units: u32 = in_order(text).chars().map(|c| source(font, own.as_deref(), c).1).sum();
    units as f32 * size / 1000.0
}

/// How far text set in `font` at `size` points reaches below its baseline, in points: the descent of
/// the lent face of its family, else of the standard font.
pub fn descent(font: impl Into<TextFont>, size: f32) -> f32 {
    let font = font.into();
    let thousandths = font.face().map_or_else(|| f32::from(font.standard.descent()), |face| face.descent_1000());
    thousandths * size / 1000.0
}

/// Whether some font can draw `c` (so a PDF shows it, rather than an empty box).
pub fn can_draw(c: char) -> bool {
    is_unseen(c) || source(Font::Helvetica.into(), None, c).0 != Source::Missing
}

/// A font of the document that is not a standard one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Embedded {
    /// A font added at run time, by its index.
    Added(usize),
    /// A lent face embedded in the document, by its index.
    Lent(usize),
    /// A lent face drawn from its outlines, by its index; stroked too for a synthetic bold.
    Outlines(usize, bool),
    /// A face compiled in, by its index.
    BuiltIn(usize),
}

impl Embedded {
    /// The name a page's content selects the font by.
    fn resource(self) -> String {
        match self {
            Embedded::Added(index) => format!("E{}", index + 1),
            Embedded::Lent(index) => format!("L{}", index + 1),
            Embedded::Outlines(index, false) => format!("O{}", index + 1),
            Embedded::Outlines(index, true) => format!("B{}", index + 1),
            Embedded::BuiltIn(index) => format!("S{}", index + 1),
        }
    }
}

/// How many glyphs one Type 3 font holds: its character codes are one byte, and 0 is left out.
const TYPE3_GLYPHS: usize = 255;
/// The stroke a synthetic bold adds, in ems.
const BOLD_STROKE: f32 = 0.03;
/// How far a synthetic italic leans, as in the grid.
const OBLIQUE: f32 = 0.21;

/// The glyphs of the fonts embedded in a document: per font, the original glyph of each
/// character id (CID `i + 1`) and the character it shows. The empty box (glyph 0) has an id for each
/// character it stands for, so the text of the document has them.
#[derive(Default)]
struct Embeds {
    fonts: BTreeMap<Embedded, (std::collections::HashMap<(u16, Option<char>), u16>, Vec<(u16, char)>)>,
}

impl Embeds {
    /// The character id of `c`, drawn by `glyph` of `font` (assigned on first use); one of its own when `apart`, for a
    /// glyph that stands in the place of another character.
    fn cid(&mut self, font: Embedded, glyph: Option<u16>, c: char, apart: bool) -> Option<u16> {
        let glyph = glyph?;
        let (map, list) = self.fonts.entry(font).or_default();
        let key = (glyph, (apart || glyph == 0).then_some(c));
        if let Some(cid) = map.get(&key) {
            return Some(*cid);
        }
        if list.len() >= 65_000 {
            return None;
        }
        list.push((glyph, c));
        let cid = list.len() as u16;
        map.insert(key, cid);
        Some(cid)
    }
}

/// Unicode → WinAnsiEncoding (CP1252) byte; unmappable characters become `?`.
pub fn win_ansi(c: char) -> u8 {
    let u = c as u32;
    if (0x20..0x7F).contains(&u) || (0xA0..=0xFF).contains(&u) {
        return u as u8;
    }
    match c {
        '€' => 0x80,
        '‚' => 0x82,
        'ƒ' => 0x83,
        '„' => 0x84,
        '…' => 0x85,
        '†' => 0x86,
        '‡' => 0x87,
        'ˆ' => 0x88,
        '‰' => 0x89,
        'Š' => 0x8A,
        '‹' => 0x8B,
        'Œ' => 0x8C,
        'Ž' => 0x8E,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '˜' => 0x98,
        '™' => 0x99,
        'š' => 0x9A,
        '›' => 0x9B,
        'œ' => 0x9C,
        'ž' => 0x9E,
        'Ÿ' => 0x9F,
        '\t' => b' ',
        _ => b'?',
    }
}

/// A PDF literal string `( … )` for `text` in WinAnsiEncoding.
fn pdf_string(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 2);
    s.push('(');
    for c in text.chars() {
        let b = win_ansi(c);
        match b {
            b'(' | b')' | b'\\' => {
                s.push('\\');
                s.push(b as char);
            }
            0x20..=0x7E => s.push(b as char),
            _ => {
                let _ = write!(s, "\\{b:03o}");
            }
        }
    }
    s.push(')');
    s
}

/// A number for a content stream: finite, short.
fn n(v: f32) -> String {
    let v = if v.is_finite() { v.clamp(-1.0e7, 1.0e7) } else { 0.0 };
    let r = (v * 1000.0).round() / 1000.0;
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        let s = format!("{r:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn rgb_op(c: Rgb, stroke: bool) -> String {
    let f = |v: u8| n(v as f32 / 255.0);
    format!("{} {} {} {}", f(c[0]), f(c[1]), f(c[2]), if stroke { "RG" } else { "rg" })
}

struct ImageData {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    alpha: Option<Vec<u8>>,
}

/// A page under construction. Obtain one with [`PdfDoc::add_page`].
pub struct Page {
    width: f32,
    height: f32,
    content: String,
    fonts: [bool; 12],
    images: Vec<ImageData>,
    depth: u32,
    embeds: Arc<Mutex<Embeds>>,
    embedded: BTreeSet<Embedded>,
}

/// Most bytes of content per page before further drawing is dropped (keeps hostile inputs from
/// exhausting memory).
const MAX_PAGE_CONTENT: usize = 64 * 1024 * 1024;
/// Largest image (pixels) embedded.
const MAX_IMAGE_PIXELS: u64 = 40_000_000;

impl Page {
    pub fn width(&self) -> f32 {
        self.width
    }
    pub fn height(&self) -> f32 {
        self.height
    }
    fn y(&self, y: f32) -> f32 {
        self.height - y
    }
    fn full(&self) -> bool {
        self.content.len() > MAX_PAGE_CONTENT
    }
    fn op(&mut self, s: &str) {
        if !self.full() {
            self.content.push_str(s);
            self.content.push('\n');
        }
    }

    /// Saves the graphics state (pair with [`Page::restore`]).
    pub fn save(&mut self) {
        self.depth = self.depth.saturating_add(1);
        self.content.push_str("q\n");
    }
    /// Restores the graphics state saved by [`Page::save`]; extra calls are ignored.
    pub fn restore(&mut self) {
        if self.depth > 0 {
            self.depth -= 1;
            self.content.push_str("Q\n");
        }
    }
    /// Intersects the clip with a rectangle (until the next [`Page::restore`]).
    pub fn clip_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let s = format!("{} {} {} {} re W n", n(x), n(self.y(y + h)), n(w.max(0.0)), n(h.max(0.0)));
        self.op(&s);
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let s = format!("{}\n{} {} {} {} re f", rgb_op(color, false), n(x), n(self.y(y + h)), n(w), n(h));
        self.op(&s);
    }

    pub fn rect_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, width: f32, color: Rgb) {
        let s = format!("{}\n{} w [] 0 d\n{} {} {} {} re S", rgb_op(color, true), n(width), n(x), n(self.y(y + h)), n(w), n(h));
        self.op(&s);
    }

    pub fn stroke_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Rgb) {
        self.stroke_line_dashed(x0, y0, x1, y1, width, color, &[]);
    }

    /// A line with a dash pattern (`[on, off, …]` in points; empty = solid).
    pub fn stroke_line_dashed(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Rgb, dash: &[f32]) {
        let d: Vec<String> = dash.iter().take(8).map(|v| n(v.max(0.0))).collect();
        let s =
            format!("{}\n{} w [{}] 0 d\n{} {} m {} {} l S", rgb_op(color, true), n(width), d.join(" "), n(x0), n(self.y(y0)), n(x1), n(self.y(y1)));
        self.op(&s);
    }

    /// An open polyline.
    pub fn polyline(&mut self, pts: &[[f32; 2]], width: f32, color: Rgb, dash: &[f32]) {
        if pts.len() < 2 {
            return;
        }
        let d: Vec<String> = dash.iter().take(8).map(|v| n(v.max(0.0))).collect();
        let mut s = format!("{}\n{} w [{}] 0 d 1 j\n", rgb_op(color, true), n(width), d.join(" "));
        self.path(&mut s, pts, false);
        s.push_str(" S");
        self.op(&s);
    }

    fn path(&self, s: &mut String, pts: &[[f32; 2]], close: bool) {
        for (i, p) in pts.iter().enumerate() {
            let _ = write!(s, "{} {} {} ", n(p[0]), n(self.y(p[1])), if i == 0 { "m" } else { "l" });
        }
        if close {
            s.push('h');
        }
    }

    /// A closed polygon, filled and/or stroked.
    pub fn polygon(&mut self, pts: &[[f32; 2]], fill: Option<Rgb>, stroke: Option<(Rgb, f32)>) {
        if pts.len() < 2 || (fill.is_none() && stroke.is_none()) {
            return;
        }
        let mut s = String::new();
        if let Some(f) = fill {
            s.push_str(&rgb_op(f, false));
            s.push('\n');
        }
        if let Some((c, w)) = stroke {
            let _ = writeln!(s, "{}\n{} w [] 0 d 1 j", rgb_op(c, true), n(w));
        }
        self.path(&mut s, pts, true);
        s.push_str(match (fill.is_some(), stroke.is_some()) {
            (true, true) => " B",
            (true, false) => " f",
            _ => " S",
        });
        self.op(&s);
    }

    /// Closed contours filled together with the nonzero rule (glyph outlines, holes and all).
    pub fn fill_contours(&mut self, contours: &[Vec<[f32; 2]>], fill: Rgb) {
        let mut s = String::new();
        s.push_str(&rgb_op(fill, false));
        s.push('\n');
        let mut any = false;
        for c in contours.iter().filter(|c| c.len() >= 3) {
            self.path(&mut s, c, true);
            s.push('\n');
            any = true;
        }
        if any {
            s.push('f');
            self.op(&s);
        }
    }

    /// A circle approximated by four cubic Béziers.
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, fill: Option<Rgb>, stroke: Option<(Rgb, f32)>) {
        if r <= 0.0 || (fill.is_none() && stroke.is_none()) {
            return;
        }
        const K: f32 = 0.552_284_8;
        let k = r * K;
        let y = self.y(cy);
        let mut s = String::new();
        if let Some(f) = fill {
            s.push_str(&rgb_op(f, false));
            s.push('\n');
        }
        if let Some((c, w)) = stroke {
            let _ = writeln!(s, "{}\n{} w [] 0 d", rgb_op(c, true), n(w));
        }
        let _ = write!(
            s,
            "{} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c h",
            n(cx + r),
            n(y),
            n(cx + r),
            n(y + k),
            n(cx + k),
            n(y + r),
            n(cx),
            n(y + r),
            n(cx - k),
            n(y + r),
            n(cx - r),
            n(y + k),
            n(cx - r),
            n(y),
            n(cx - r),
            n(y - k),
            n(cx - k),
            n(y - r),
            n(cx),
            n(y - r),
            n(cx + k),
            n(y - r),
            n(cx + r),
            n(y - k),
            n(cx + r),
            n(y)
        );
        s.push_str(match (fill.is_some(), stroke.is_some()) {
            (true, true) => " B",
            (true, false) => " f",
            _ => " S",
        });
        self.op(&s);
    }

    /// Text with its baseline starting at `(x, y)`.
    pub fn text(&mut self, x: f32, y: f32, size: f32, font: impl Into<TextFont>, color: Rgb, text: &str) {
        self.text_rotated(x, y, size, font, color, text, 0.0);
    }

    /// Text rotated by `angle` radians (clockwise on the page, like the y-down coordinate
    /// system) about its baseline origin.
    pub fn text_rotated(&mut self, x: f32, y: f32, size: f32, font: impl Into<TextFont>, color: Rgb, text: &str, angle: f32) {
        if text.is_empty() || !(size.is_finite() && size > 0.0) {
            return;
        }
        let font = font.into();
        let (sn, cs) = if angle.is_finite() { angle.sin_cos() } else { (0.0, 1.0) };
        let size = size.min(10_000.0);
        // Runs, each in one font and at one height, with where each starts along the baseline.
        let own = font.face();
        let mut runs: Vec<Run> = Vec::new();
        let mut pen = 0.0;
        let shown = order::as_read(&in_order(text));
        for (at, (c, read)) in shown.iter().copied().enumerate() {
            let (which, width) = source(font, own.as_deref(), c);
            let beside = |at: Option<usize>| at.and_then(|at| shown.get(at)).map(|(c, _)| *c);
            let rise = rise(which, own.as_deref(), c, stands_on(beside(at.checked_sub(1)), c, beside(Some(at + 1))));
            match runs.last_mut() {
                Some(run) if run.which == which && run.rise == rise => run.text.push((c, read)),
                _ => runs.push(Run { which, text: vec![(c, read)], start: pen, rise }),
            }
            pen += width as f32 * size / 1000.0;
        }
        // Clockwise in y-down = counter-clockwise negated in PDF's y-up space.
        let mut s = format!("BT\n{}\n{} {} {} {} {} {} Tm\n", rgb_op(color, false), n(cs), n(-sn), n(sn), n(cs), n(x), n(self.y(y)));
        let (mut leaning, mut risen) = (false, 0.0);
        for Run { which, text, start, rise } in runs {
            if rise != risen {
                risen = rise;
                let _ = writeln!(s, "{} Ts", n(rise * size));
            }
            // The text's own face says what it lacks; a face that only fills in for another font's
            // missing characters has one weight, and stands upright.
            let (bold, italic) = match (which, font.lent) {
                (Source::Lent(index), Some(lent)) if lent.index == index => (lent.bold, lent.italic),
                _ => (font.standard.is_bold(), false),
            };
            if italic != leaning {
                leaning = italic;
                let lean = if italic { OBLIQUE } else { 0.0 };
                let (at_x, at_y) = (x + start * cs, self.y(y) - start * sn);
                let _ = writeln!(s, "{} {} {} {} {} {} Tm", n(cs), n(-sn), n(sn + lean * cs), n(cs - lean * sn), n(at_x), n(at_y));
            }
            let drawn = match which {
                Source::Standard => None,
                Source::Added(index) => truetype::font_at(index).map(|face| (Embedded::Added(index), Glyphs::Added(face))),
                Source::Lent(index) => lent_at(index).map(|face| {
                    (if face.embedded().is_some() { Embedded::Lent(index) } else { Embedded::Outlines(index, bold) }, Glyphs::Lent(face))
                }),
                Source::BuiltIn(index) => truetype::built_in().get(index).map(|face| (Embedded::BuiltIn(index), Glyphs::Added(face.clone()))),
                Source::Missing => Some((Embedded::BuiltIn(BOX), Glyphs::Box)),
            };
            let Some((embedded, glyphs)) = drawn else {
                let fi = font.standard.index();
                if let Some(f) = self.fonts.get_mut(fi) {
                    *f = true;
                }
                let _ = writeln!(s, "/F{} {} Tf\n{} Tj", fi + 1, n(size), pdf_string(&text.into_iter().map(|(c, _)| c).collect::<String>()));
                continue;
            };
            let cids: Vec<u16> = match self.embeds.lock() {
                // A radical drawn with its ideograph is that ideograph in the PDF's text too, so the
                // ideograph itself is found and copied as it is wherever it stands.
                Ok(mut embeds) => {
                    let mut cid = |(c, read): (char, char)| {
                        let drawn = glyphs.drawn_as(c);
                        embeds.cid(embedded, glyphs.glyph(drawn), if read == c { drawn } else { read }, read != c).unwrap_or(0)
                    };
                    text.into_iter().map(&mut cid).collect()
                }
                Err(_) => Vec::new(),
            };
            self.embedded.insert(embedded);
            if let Embedded::Outlines(..) = embedded {
                // The glyphs are stroked by their own procedures, in the stroking colour.
                if bold {
                    let _ = writeln!(s, "{}", rgb_op(color, true));
                }
                for part in cids.chunk_by(|a, b| type3_code(*a).0 == type3_code(*b).0) {
                    let hex: String = part.iter().map(|cid| format!("{:02X}", type3_code(*cid).1)).collect();
                    let chunk = part.first().map_or(0, |cid| type3_code(*cid).0);
                    let _ = writeln!(s, "/{}_{chunk} {} Tf\n<{hex}> Tj", embedded.resource(), n(size));
                }
                continue;
            }
            let hex: String = cids.iter().map(|cid| format!("{cid:04X}")).collect();
            // An added font has one face: bold is drawn by stroking its outlines too.
            if bold {
                let _ = write!(s, "{}\n2 Tr {} w\n", rgb_op(color, true), n(size * BOLD_STROKE));
            }
            let _ = writeln!(s, "/{} {} Tf\n<{hex}> Tj", embedded.resource(), n(size));
            if bold {
                s.push_str("0 Tr\n");
            }
        }
        // How high text stands outlasts the text it was said in.
        if risen != 0.0 {
            s.push_str("0 Ts\n");
        }
        s.push_str("ET");
        self.op(&s);
    }

    /// Draws an RGBA image (`pw`×`ph` pixels, row-major, straight alpha) into the box
    /// `(x, y, w, h)`. Malformed or oversized buffers are ignored.
    pub fn image_rgba(&mut self, x: f32, y: f32, w: f32, h: f32, rgba: &[u8], pw: u32, ph: u32) {
        let px = pw as u64 * ph as u64;
        if pw == 0 || ph == 0 || px > MAX_IMAGE_PIXELS || (rgba.len() as u64) < px * 4 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let px = px as usize;
        let mut rgb = Vec::with_capacity(px * 3);
        let mut alpha = Vec::with_capacity(px);
        for p in rgba.as_chunks::<4>().0.iter().take(px) {
            rgb.extend_from_slice(&[p[0], p[1], p[2]]);
            alpha.push(p[3]);
        }
        let alpha = if alpha.iter().all(|a| *a == 255) { None } else { Some(alpha) };
        let idx = self.images.len();
        self.images.push(ImageData { width: pw, height: ph, rgb, alpha });
        let s = format!("q {} 0 0 {} {} {} cm /Im{} Do Q", n(w), n(h), n(x), n(self.y(y + h)), idx + 1);
        self.op(&s);
    }
}

/// The Type 3 font (of the several one face may need) and the code in it of a character id; code 0,
/// which no font defines, for id 0.
fn type3_code(cid: u16) -> (usize, usize) {
    match usize::from(cid).checked_sub(1) {
        Some(at) => (at / TYPE3_GLYPHS, at % TYPE3_GLYPHS + 1),
        None => (0, 0),
    }
}

/// A piece of a line of text, in one font and at one height.
struct Run {
    which: Source,
    /// Each character as it is drawn and as the PDF's text has it ([`order::as_read`]).
    text: Vec<(char, char)>,
    /// Where it starts along the baseline.
    start: f32,
    /// How far above the baseline it stands, in ems ([`rise`]).
    rise: f32,
}

/// A font whose glyphs text is written in.
enum Glyphs {
    Added(Arc<TrueType>),
    Lent(Arc<LentFace>),
    /// The empty box, whatever the character.
    Box,
}

impl Glyphs {
    fn glyph(&self, c: char) -> Option<u16> {
        match self {
            Glyphs::Added(face) => face.glyph(c),
            Glyphs::Lent(face) => face.glyph(c),
            Glyphs::Box => Some(0),
        }
    }

    fn drawn_as(&self, c: char) -> char {
        match self {
            Glyphs::Added(face) => face.drawn_as(c),
            Glyphs::Lent(face) => face.drawn_as(c),
            Glyphs::Box => c,
        }
    }
}

/// A stream object holding `data`; `entries` go in its dictionary.
fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let mut object = format!("<< /Length {}{entries} >>\nstream\n", data.len()).into_bytes();
    object.extend_from_slice(data);
    object.extend_from_slice(b"\nendstream");
    object
}

/// A `ToUnicode` map of character codes `digits` hexadecimal digits long: `chars[i]` is what code
/// `i + 1` shows. A joined form of Arabic letters is those letters.
fn to_unicode(digits: usize, chars: &[char]) -> Vec<u8> {
    let mut cmap = format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<{}> <{}>\nendcodespacerange\n",
        "0".repeat(digits),
        "F".repeat(digits)
    );
    for chunk in chars.iter().enumerate().collect::<Vec<_>>().chunks(100) {
        let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
        for (i, c) in chunk {
            let (first, second) = order::letters_of(**c).unwrap_or((**c, None));
            let letters: String = std::iter::once(first).chain(second).collect();
            let hex: String = letters.encode_utf16().map(|u| format!("{u:04X}")).collect();
            let _ = writeln!(cmap, "<{:0digits$X}> <{hex}>", i + 1);
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
    cmap.into_bytes()
}

/// A subset of `face` as a CID-keyed font: the objects from number `base` on. `list` is the glyph
/// and the character of each character id, `tag` sets the subset's name apart.
fn cid_font(face: &TrueType, list: &[(u16, char)], base: u32, tag: usize) -> Vec<Vec<u8>> {
    let tag: String = (0..6).map(|i| char::from(b'A' + ((tag * 7 + i * 3 + list.len()) % 26) as u8)).collect();
    let name = format!("{tag}+{}", face.name);
    let glyphs: Vec<u16> = std::iter::once(0).chain(list.iter().map(|(g, _)| *g)).collect();
    // Composite glyphs' parts go after the glyphs shown, so character ids stay as assigned.
    let mut all = glyphs.clone();
    let shown: std::collections::HashSet<u16> = glyphs.iter().copied().collect();
    all.extend(face.closure(glyphs.iter().copied()).into_iter().filter(|g| !shown.contains(g)));
    let chars: Vec<(char, u16)> = list.iter().enumerate().map(|(i, (_, c))| (*c, i as u16 + 1)).collect();
    let file = face.subset(&all, &chars).unwrap_or_default();
    let scale = |v: u16| u32::from(v) * 1000 / u32::from(face.units_per_em);
    let widths: Vec<String> = list.iter().map(|(g, _)| scale(face.advance(*g)).to_string()).collect();
    let [x0, y0, x1, y1] = face.bbox_1000();
    let (ascent, descent) = face.metrics_1000();
    let font = format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
        base + 1,
        base + 4
    );
    let descendant = format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 1000 /W [1 [{}]] /CIDToGIDMap /Identity >>",
        base + 2,
        widths.join(" ")
    );
    let descriptor = format!(
        "<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [{x0} {y0} {x1} {y1}] /ItalicAngle 0 /Ascent {ascent} /Descent {descent} /CapHeight {ascent} /StemV 80 /FontFile2 {} 0 R >>",
        base + 3
    );
    let shows: Vec<char> = list.iter().map(|(_, c)| *c).collect();
    vec![
        font.into_bytes(),
        descendant.into_bytes(),
        descriptor.into_bytes(),
        stream(&format!(" /Length1 {}", file.len()), &file),
        stream("", &to_unicode(4, &shows)),
    ]
}

/// Glyphs of `face` drawn from their outlines as a Type 3 font: the objects from number `base` on.
/// `list` is the glyph and the character of each code; `bold` strokes the outlines too.
fn type3_font(face: &LentFace, list: &[(u16, char)], base: u32, bold: bool) -> Vec<Vec<u8>> {
    let stroke = bold.then_some(BOLD_STROKE * 1000.0);
    let names: String = (1..=list.len()).map(|code| format!("/g{code} ")).collect();
    let procedures: String = (1..=list.len()).map(|code| format!("/g{code} {} 0 R ", base + 2 + code as u32)).collect();
    let widths: Vec<String> = list.iter().map(|(glyph, _)| face.advance_1000(*glyph).to_string()).collect();
    let [x0, y0, x1, y1] = face.bbox_1000();
    let font = format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [{x0} {y0} {x1} {y1}] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << {procedures}>> /Encoding << /Type /Encoding /Differences [1 {names}] >> /FirstChar 1 /LastChar {} /Widths [{}] /FontDescriptor {} 0 R /Resources << >> /ToUnicode {} 0 R >>",
        list.len(),
        widths.join(" "),
        base + 1,
        base + 2
    );
    let descriptor = format!("<< /Type /FontDescriptor /FontName /{} /Flags 4 /ItalicAngle 0 >>", face.postscript());
    let shows: Vec<char> = list.iter().map(|(_, c)| *c).collect();
    let mut objects = vec![font.into_bytes(), descriptor.into_bytes(), stream("", &to_unicode(2, &shows))];
    objects.extend(list.iter().map(|(glyph, _)| stream("", face.procedure(*glyph, stroke).as_bytes())));
    objects
}

/// Document metadata.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub title: String,
    pub author: String,
    pub creator: String,
}

/// A PDF document under construction.
#[derive(Default)]
pub struct PdfDoc {
    pages: Vec<Page>,
    pub info: Info,
    embeds: Arc<Mutex<Embeds>>,
}

/// PackBits-style run-length encoding (PDF `RunLengthDecode`).
fn run_length(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2 + 16);
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        let mut run = 1;
        while i + run < data.len() && run < 128 && data[i + run] == b {
            run += 1;
        }
        if run >= 2 {
            out.push((257 - run) as u8);
            out.push(b);
            i += run;
            continue;
        }
        // Literal run until the next repeat of 3+ or 128 bytes.
        let start = i;
        let mut len = 0;
        while i < data.len() && len < 128 {
            if i + 2 < data.len() && data[i] == data[i + 1] && data[i] == data[i + 2] {
                break;
            }
            i += 1;
            len += 1;
        }
        if len == 0 {
            // Next is a repeat; loop will handle it.
            continue;
        }
        out.push((len - 1) as u8);
        out.extend_from_slice(&data[start..start + len]);
    }
    out.push(128);
    out
}

fn pdf_text_string(s: &str) -> String {
    pdf_string(s)
}

impl PdfDoc {
    pub fn new() -> PdfDoc {
        PdfDoc::default()
    }

    /// Adds a page of `width_pt` × `height_pt` points and returns it for drawing.
    pub fn add_page(&mut self, width_pt: f32, height_pt: f32) -> &mut Page {
        let width = if width_pt.is_finite() { width_pt.clamp(3.0, 14_400.0) } else { 612.0 };
        let height = if height_pt.is_finite() { height_pt.clamp(3.0, 14_400.0) } else { 792.0 };
        self.pages.push(Page {
            width,
            height,
            content: String::new(),
            fonts: [false; 12],
            images: Vec::new(),
            depth: 0,
            embeds: self.embeds.clone(),
            embedded: BTreeSet::new(),
        });
        let i = self.pages.len() - 1;
        &mut self.pages[i]
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// The page at `i`, to keep drawing on it.
    pub fn page_mut(&mut self, i: usize) -> Option<&mut Page> {
        self.pages.get_mut(i)
    }

    /// Serializes the document. A document without pages gets one blank Letter page.
    pub fn finish(mut self) -> Vec<u8> {
        if self.pages.is_empty() {
            self.add_page(612.0, 792.0);
        }
        // Object numbering: 1 catalog, 2 page tree, 3 info, then fonts, then per page.
        let mut used = [false; 12];
        for p in &self.pages {
            for (u, f) in used.iter_mut().zip(p.fonts.iter()) {
                *u |= *f;
            }
        }
        let mut next = 4u32;
        let mut font_ids = [0u32; 12];
        for (i, u) in used.iter().enumerate() {
            if *u {
                font_ids[i] = next;
                next += 1;
            }
        }
        let mut objects: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut kids = Vec::new();
        let mut font_dict = String::new();
        for (i, id) in font_ids.iter().enumerate() {
            if *id != 0 {
                let _ = write!(font_dict, "/F{} {} 0 R ", i + 1, id);
                let name = Font::ALL.get(i).copied().unwrap_or_default().base_name();
                let enc = if name.starts_with("Symbol") { "" } else { " /Encoding /WinAnsiEncoding" };
                objects.push((*id, format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name}{enc} >>").into_bytes()));
            }
        }
        // The added and lent fonts the pages use.
        let used_embedded: BTreeSet<Embedded> = self.pages.iter().flat_map(|p| p.embedded.iter().copied()).collect();
        let embeds = match self.embeds.lock() {
            Ok(mut e) => std::mem::take(&mut e.fonts),
            Err(poisoned) => std::mem::take(&mut poisoned.into_inner().fonts),
        };
        for font in used_embedded {
            let Some((_, list)) = embeds.get(&font) else { continue };
            let name = font.resource();
            let made: Vec<(String, Vec<Vec<u8>>)> = match font {
                Embedded::Added(index) => truetype::font_at(index).map(|face| (name, cid_font(&face, list, next, index))).into_iter().collect(),
                Embedded::Lent(index) => {
                    let face = lent_at(index);
                    face.as_ref().and_then(|face| face.embedded()).map(|face| (name, cid_font(face, list, next, index + 1000))).into_iter().collect()
                }
                Embedded::BuiltIn(index) => {
                    truetype::built_in().get(index).map(|face| (name, cid_font(face, list, next, index + 2000))).into_iter().collect()
                }
                Embedded::Outlines(index, bold) => {
                    let Some(face) = lent_at(index) else { continue };
                    let mut base = next;
                    let fonts = list.chunks(TYPE3_GLYPHS).enumerate().map(|(chunk, list)| {
                        let made = type3_font(&face, list, base, bold);
                        base += made.len() as u32;
                        (format!("{name}_{chunk}"), made)
                    });
                    fonts.collect()
                }
            };
            for (name, parts) in made {
                let _ = write!(font_dict, "/{name} {next} 0 R ");
                for object in parts {
                    objects.push((next, object));
                    next += 1;
                }
            }
        }
        for page in &mut self.pages {
            while page.depth > 0 {
                page.restore();
            }
            let mut xobjects = String::new();
            for (k, img) in page.images.iter().enumerate() {
                let img_id = next;
                next += 1;
                let smask = match &img.alpha {
                    Some(a) => {
                        let id = next;
                        next += 1;
                        let data = run_length(a);
                        let mut o = format!(
                            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /RunLengthDecode /Length {} >>\nstream\n",
                            img.width,
                            img.height,
                            data.len()
                        )
                        .into_bytes();
                        o.extend_from_slice(&data);
                        o.extend_from_slice(b"\nendstream");
                        objects.push((id, o));
                        format!(" /SMask {id} 0 R")
                    }
                    None => String::new(),
                };
                let data = run_length(&img.rgb);
                let mut o = format!(
                    "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8{} /Filter /RunLengthDecode /Length {} >>\nstream\n",
                    img.width,
                    img.height,
                    smask,
                    data.len()
                )
                .into_bytes();
                o.extend_from_slice(&data);
                o.extend_from_slice(b"\nendstream");
                objects.push((img_id, o));
                let _ = write!(xobjects, "/Im{} {} 0 R ", k + 1, img_id);
            }
            let content_id = next;
            let page_id = next + 1;
            next += 2;
            let body = std::mem::take(&mut page.content);
            let mut o = format!("<< /Length {} >>\nstream\n", body.len()).into_bytes();
            o.extend_from_slice(body.as_bytes());
            o.extend_from_slice(b"endstream");
            objects.push((content_id, o));
            let xo = if xobjects.is_empty() { String::new() } else { format!(" /XObject << {xobjects}>>") };
            objects.push((
                page_id,
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /ProcSet [/PDF /Text /ImageB /ImageC] /Font << {}>>{} >> /Contents {} 0 R >>",
                    n(page.width),
                    n(page.height),
                    font_dict,
                    xo,
                    content_id
                )
                .into_bytes(),
            ));
            kids.push(page_id);
        }
        objects.push((1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()));
        let kids_s: Vec<String> = kids.iter().map(|k| format!("{k} 0 R")).collect();
        objects.push((2, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids_s.join(" "), kids.len()).into_bytes()));
        let creator = if self.info.creator.is_empty() { "Kition Sheet" } else { &self.info.creator };
        let mut info = format!("<< /Producer {} /Creator {}", pdf_text_string("Kition Sheet PDF"), pdf_text_string(creator));
        if !self.info.title.is_empty() {
            let _ = write!(info, " /Title {}", pdf_text_string(&self.info.title));
        }
        if !self.info.author.is_empty() {
            let _ = write!(info, " /Author {}", pdf_text_string(&self.info.author));
        }
        info.push_str(" >>");
        objects.push((3, info.into_bytes()));
        objects.sort_by_key(|(id, _)| *id);

        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
        let mut offsets = vec![0usize; next as usize];
        for (id, body) in &objects {
            if let Some(slot) = offsets.get_mut(*id as usize) {
                *slot = out.len();
            }
            out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", next);
        for off in offsets.iter().skip(1) {
            let _ = writeln!(x, "{off:010} 00000 n ");
        }
        let _ = write!(x, "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{}\n%%EOF\n", next, xref);
        out.extend_from_slice(x.as_bytes());
        out
    }
}

#[cfg(test)]
mod tests;
