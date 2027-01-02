//! Fonts the host lends by family (engine contract E9b): text that names one is measured and set
//! in its own face, out of a font file or a collection.
//!
//! A face with TrueType outlines whose licence allows it is embedded as a subset ([`TrueType`]).
//! Any other (CFF outlines, a licence that forbids embedding) is drawn from its outlines by a
//! Type 3 font, which has a `ToUnicode` map too, so its text stays searchable and copyable.

use std::fmt::Write as _;
use std::sync::{Arc, RwLock};

use ttf_parser::{Face, GlyphId, OutlineBuilder, Tag, name_id};

use crate::n;
use crate::truetype::{TrueType, drawn_as};

/// A face the host lent. Faces are never unloaded: their files live as long as the process.
pub struct LentFace {
    data: &'static [u8],
    index: u32,
    /// Its family names in every language, in lower case.
    names: Vec<String>,
    weight: u16,
    italic: bool,
    /// Condensed or expanded: used only when its family has no face of normal width.
    other_width: bool,
    face: Face<'static>,
    /// The face as a subset is made from it, when it may be embedded.
    embedded: Option<TrueType>,
}

/// The lent face for a family (its place in the order lent), and the styles it lacks, which are
/// left to synthesise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lent {
    pub index: usize,
    pub bold: bool,
    pub italic: bool,
}

static LENT: RwLock<Vec<Arc<LentFace>>> = RwLock::new(Vec::new());

fn faces() -> std::sync::RwLockReadGuard<'static, Vec<Arc<LentFace>>> {
    LENT.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The `OS/2` fsType bits let a file carry the glyphs it uses: not the restricted licence alone,
/// not "no subsetting" and not bitmap embedding only.
fn embeddable(face: &Face<'_>) -> bool {
    let kind = face.raw_face().table(Tag::from_bytes(b"OS/2")).and_then(|os2| Some(u16::from_be_bytes([*os2.get(8)?, *os2.get(9)?])));
    kind.is_none_or(|kind| kind & 0x000F != 0x0002 && kind & 0x0300 == 0)
}

impl LentFace {
    fn parse(data: &'static [u8], index: u32) -> Option<LentFace> {
        let face = Face::parse(data, index).ok()?;
        // A face whose outlines cannot be read (bitmaps only, an unknown format) would draw
        // nothing: the text keeps the face it is drawn in without it.
        (0..face.number_of_glyphs().min(500)).find(|glyph| face.outline_glyph(GlyphId(*glyph), &mut Skip).is_some())?;
        let mut names: Vec<String> = face
            .names()
            .into_iter()
            .filter(|name| matches!(name.name_id, name_id::FAMILY | name_id::TYPOGRAPHIC_FAMILY))
            .filter_map(|name| Some(name.to_string()?.trim().to_lowercase()))
            .collect();
        names.sort();
        names.dedup();
        if names.is_empty() {
            return None;
        }
        Some(LentFace {
            data,
            index,
            names,
            weight: face.weight().to_number(),
            italic: face.is_italic(),
            other_width: face.width() != ttf_parser::Width::Normal,
            embedded: embeddable(&face).then(|| TrueType::parse_face(data.into(), index)).flatten(),
            face,
        })
    }

    /// The font file and the face's index in it.
    pub fn file(&self) -> (&'static [u8], u32) {
        (self.data, self.index)
    }

    pub(crate) fn embedded(&self) -> Option<&TrueType> {
        self.embedded.as_ref()
    }

    /// The glyph that draws `c`, if the face has one.
    pub fn glyph(&self, c: char) -> Option<u16> {
        self.face.glyph_index(c).map(|glyph| glyph.0).filter(|glyph| *glyph != 0)
    }

    fn scale(&self) -> f32 {
        1000.0 / f32::from(self.face.units_per_em().max(1))
    }

    /// How far the face reaches below the baseline, in thousandths of an em.
    pub(crate) fn descent_1000(&self) -> f32 {
        -f32::from(self.face.descender()) * self.scale()
    }

    /// A glyph's advance in thousandths of an em.
    pub(crate) fn advance_1000(&self, glyph: u16) -> u32 {
        (f32::from(self.face.glyph_hor_advance(GlyphId(glyph)).unwrap_or(0)) * self.scale()) as u32
    }

    /// The character whose glyph draws `c` ([`drawn_as`]).
    pub(crate) fn drawn_as(&self, c: char) -> char {
        drawn_as(c, |c| self.glyph(c).is_some())
    }

    /// The advance of `c` in thousandths of an em, if the face has it.
    pub fn width_1000(&self, c: char) -> Option<u32> {
        self.glyph(c).map(|glyph| self.advance_1000(glyph))
    }

    /// Where the ink of `c` ends and begins above the baseline, in ems.
    pub(crate) fn heights(&self, c: char) -> Option<(f32, f32)> {
        let ink = self.face.glyph_bounding_box(GlyphId(self.glyph(c)?))?;
        let ems = |height: i16| f32::from(height) * self.scale() / 1000.0;
        Some((ems(ink.y_max), ems(ink.y_min)))
    }

    /// Its PostScript name, as PDF names a font.
    pub(crate) fn postscript(&self) -> String {
        let name = self.face.names().into_iter().find(|name| name.name_id == name_id::POST_SCRIPT_NAME && name.is_unicode());
        let name: String =
            name.and_then(|name| name.to_string()).unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(63).collect();
        if name.is_empty() { "Lent".into() } else { name }
    }

    /// The bounding box of the face's glyphs in thousandths of an em.
    pub(crate) fn bbox_1000(&self) -> [i32; 4] {
        let b = self.face.global_bounding_box();
        [b.x_min, b.y_min, b.x_max, b.y_max].map(|v| (f32::from(v) * self.scale()) as i32)
    }

    /// A Type 3 glyph procedure: the outline filled, and stroked `stroke` thousandths of an em
    /// wide too for a synthetic bold.
    pub(crate) fn procedure(&self, glyph: u16, stroke: Option<f32>) -> String {
        let mut path = Path { ops: String::new(), scale: self.scale(), at: (0.0, 0.0) };
        let bounds = self.face.outline_glyph(GlyphId(glyph), &mut path);
        let pad = stroke.unwrap_or(0.0) / 2.0;
        let [x0, y0, x1, y1] = bounds.map_or([0.0; 4], |b| {
            let k = path.scale;
            [f32::from(b.x_min) * k - pad, f32::from(b.y_min) * k - pad, f32::from(b.x_max) * k + pad, f32::from(b.y_max) * k + pad]
        });
        let mut out = format!("{} 0 {} {} {} {} d1\n", self.advance_1000(glyph), n(x0), n(y0), n(x1), n(y1));
        if bounds.is_some() {
            if let Some(width) = stroke {
                let _ = writeln!(out, "{} w 1 j", n(width));
            }
            out.push_str(&path.ops);
            out.push_str(if stroke.is_some() { "B" } else { "f" });
        }
        out
    }
}

/// Takes an outline and keeps nothing of it.
struct Skip;

impl OutlineBuilder for Skip {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {}
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    fn close(&mut self) {}
}

/// An outline as PDF path operators, in thousandths of an em.
struct Path {
    ops: String,
    scale: f32,
    /// The current point, in font units.
    at: (f32, f32),
}

impl Path {
    fn op(&mut self, points: &[(f32, f32)], operator: &str) {
        for (x, y) in points {
            let _ = write!(self.ops, "{} {} ", n(x * self.scale), n(y * self.scale));
        }
        self.ops.push_str(operator);
        self.ops.push('\n');
        self.at = points.last().copied().unwrap_or(self.at);
    }
}

impl OutlineBuilder for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.op(&[(x, y)], "m");
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.op(&[(x, y)], "l");
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x0, y0) = self.at;
        let third = |from: f32, control: f32| from + (control - from) * 2.0 / 3.0;
        self.op(&[(third(x0, x1), third(y0, y1)), (third(x, x1), third(y, y1)), (x, y)], "c");
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.op(&[(x1, y1), (x2, y2), (x, y)], "c");
    }
    fn close(&mut self) {
        self.op(&[], "h");
    }
}

/// Adds the faces of a font file the host lent, those at `indices` (every one when empty).
/// Answers how many it added: a face lent before, and one that cannot be read, are skipped.
pub fn lend(bytes: Vec<u8>, indices: &[u32]) -> usize {
    let mut lent = LENT.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A collection may come again for another of its families: its bytes are kept once.
    let known = lent.iter().find(|face| face.data == bytes.as_slice()).map(|face| face.data);
    let all: Vec<u32> = (0..ttf_parser::fonts_in_collection(&bytes).unwrap_or(1).min(256)).collect();
    let wanted: Vec<u32> = if indices.is_empty() { all } else { all.into_iter().filter(|index| indices.contains(index)).collect() };
    if !wanted.iter().any(|index| Face::parse(&bytes, *index).is_ok()) {
        return 0;
    }
    let data: &'static [u8] = known.unwrap_or_else(|| Box::leak(bytes.into_boxed_slice()));
    let before = lent.len();
    for index in wanted {
        if known.is_some() && lent.iter().any(|face| std::ptr::eq(face.data, data) && face.index == index) {
            continue;
        }
        lent.extend(LentFace::parse(data, index).map(Arc::new));
    }
    lent.len() - before
}

/// The lent face for the family `name`, in any of its names and any case: the one nearest the
/// slant, then the weight asked for.
pub fn lent(name: &str, bold: bool, italic: bool) -> Option<Lent> {
    let faces = faces();
    if faces.is_empty() {
        return None;
    }
    let name = name.trim().to_lowercase();
    let weight = if bold { 700 } else { 400 };
    let (index, face) = faces
        .iter()
        .enumerate()
        .filter(|(_, face)| face.names.contains(&name))
        .min_by_key(|(_, face)| (face.other_width, face.italic != italic, face.weight.abs_diff(weight)))?;
    Some(Lent { index, bold: bold && face.weight < 600, italic: italic && !face.italic })
}

/// The lent face at `index`, in the order lent.
pub fn lent_at(index: usize) -> Option<Arc<LentFace>> {
    faces().get(index).cloned()
}
