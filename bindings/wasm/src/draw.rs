//! A small rasteriser for the grid: axis-aligned rectangles and lines, and single-line text with
//! ab_glyph, into straight RGBA8: the in-page editor shows the grid as pixels, painted here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Once, RwLock};

use ab_glyph::{CodepointIdIter, Font, FontArc, FontRef, FontVec, GlyphId, Outline, PxScale, ScaleFont, VariableFont};
use kition_fontbook::PackagedFont;
use kition_sheet_engine::pdf::{PACKAGE, want_package_font};

pub type Rgba = [u8; 4];

/// How far a synthetic italic leans: the horizontal shift per pixel of height (about 12°).
pub const OBLIQUE: f64 = 0.21;

/// The faces cells are drawn in: Ubuntu Light (sans) and Hack (mono), bundled.
pub struct Faces {
    pub sans: FontArc,
    pub mono: FontArc,
}

impl Faces {
    pub fn load() -> Option<Self> {
        // A web build embeds no font but these: the others are files of the editor's package.
        static PACKAGED: Once = Once::new();
        if cfg!(target_arch = "wasm32") {
            PACKAGED.call_once(fonts_from_package);
        }
        Some(Self {
            sans: FontArc::try_from_slice(kition_sheet_engine::fonts::UBUNTU_LIGHT).ok()?,
            mono: FontArc::try_from_slice(kition_sheet_engine::fonts::HACK_REGULAR).ok()?,
        })
    }

    /// The face a cell set in the font `name` is drawn in: the font itself when the host lent it
    /// ([`add_lent`]); else the open, metric-compatible stand-in for a proprietary font when the
    /// editor has added it, so text takes the width it takes in that font; else Ubuntu Light or
    /// Hack. `bold` and `italic` in the answer are what is left to
    /// synthesise (the stand-in has no such face).
    pub fn pick(&self, name: &str, bold: bool, italic: bool) -> Picked {
        if let Some(lent) = lent(name, bold, italic) {
            return lent;
        }
        self.pick_from(&FAMILIES.read().unwrap_or_else(|poisoned| poisoned.into_inner()), name, bold, italic)
    }

    /// `pick` among the stand-in faces `families`.
    pub(crate) fn pick_from(&self, families: &[Styled], name: &str, bold: bool, italic: bool) -> Picked {
        let lower = name.trim().to_lowercase();
        // Chinese faces draw their Latin letters in the Arial stand-in,
        // a sans face (and the engine measures them as Arial); their Chinese characters come
        // from the fallback faces.
        let cjk = kition_sheet_engine::metrics::CJK_FACES.contains(&lower.as_str());
        // A Chinese face with an open counterpart the editor added (楷体: a Kai face) draws in it,
        // its Chinese characters and its Latin letters alike.
        if let Some(styled) = CJK_STAND_INS.iter().find(|(chinese, _)| *chinese == lower).and_then(|(_, open)| {
            families.iter().filter(|styled| styled.family == *open && !styled.italic).min_by_key(|styled| u8::from(styled.bold))
        }) {
            return Picked { face: styled.face.clone(), bold: bold && !styled.bold, italic };
        }
        let family = STAND_INS.iter().find(|(office, _)| *office == lower).map_or(if cjk { "arimo" } else { lower.as_str() }, |(_, open)| open);
        let best = families
            .iter()
            .filter(|styled| styled.family == family && (!styled.bold || bold) && (!styled.italic || italic))
            .max_by_key(|styled| u8::from(styled.bold) + u8::from(styled.italic));
        if let Some(styled) = best {
            return Picked { face: styled.face.clone(), bold: bold && !styled.bold, italic: italic && !styled.italic };
        }
        let mono = lower.contains("courier") || lower.contains("mono") || lower.contains("consolas");
        Picked { face: if mono { self.mono.clone() } else { self.sans.clone() }, bold, italic }
    }
}

/// What the renderer draws a font in when it has no face of that family (see
/// [`Faces::substitute`]).
pub struct Substitute {
    /// The open, metric-compatible stand-in to add for a proprietary font (`carlito` for Calibri).
    pub stand_in: Option<&'static str>,
    /// Drawn in the built-in monospace face (else the built-in sans).
    pub mono: bool,
}

impl Faces {
    /// `None` when a face of the font `name`'s family (or its stand-in's) has been added; else
    /// what it is drawn in instead.
    pub fn substitute(&self, name: &str) -> Option<Substitute> {
        if lent(name, false, false).is_some() {
            return None;
        }
        let lower = name.trim().to_ascii_lowercase();
        let stand_in = STAND_INS.iter().find(|(office, _)| *office == lower).map(|(_, open)| *open);
        let family = stand_in.unwrap_or(lower.as_str());
        let families = FAMILIES.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        if families.iter().any(|styled| styled.family == family) {
            return None;
        }
        Some(Substitute { stand_in, mono: lower.contains("courier") || lower.contains("mono") || lower.contains("consolas") })
    }
}

/// Whether the host has added any font at run time ([`add_fallback`]); a face the program carries
/// ([`ship`]) is not one.
static HOST_ADDED: AtomicBool = AtomicBool::new(false);

/// Whether the host has added any font at run time (see [`add_fallback`]).
pub fn fonts_added() -> bool {
    HOST_ADDED.load(Ordering::Relaxed)
}

/// Whether a face the renderer has draws `c` (the text's face, a face added at run time, or a
/// built-in one); otherwise it shows as an empty box.
pub fn draws(primary: &FontArc, c: char) -> bool {
    c.is_control() || face_for(primary, c).1.glyph_id(c).0 != 0
}

/// The faces tried last for a character no other face has: the built-in sans and monospace
/// faces and the symbol faces that come with them (★ ✔ ☐ ☑ ▲ ▼ ● →…).
fn built_in() -> &'static [FontArc] {
    static FACES: std::sync::OnceLock<Vec<FontArc>> = std::sync::OnceLock::new();
    FACES.get_or_init(|| {
        [
            kition_sheet_engine::fonts::UBUNTU_LIGHT,
            kition_sheet_engine::fonts::HACK_REGULAR,
            kition_sheet_engine::fonts::NOTO_EMOJI_REGULAR,
            kition_sheet_engine::fonts::EMOJI_ICON,
        ]
        .into_iter()
        .filter_map(|bytes| FontArc::try_from_slice(bytes).ok())
        .collect()
    })
}

/// A face picked for a font (see `Faces::pick`), and the styles it still has to synthesise.
pub struct Picked {
    pub face: FontArc,
    pub bold: bool,
    pub italic: bool,
}

/// Proprietary fonts and their open, metric-compatible stand-ins (the same advance widths).
const STAND_INS: &[(&str, &str)] = &[
    ("calibri", "carlito"),
    ("calibri light", "carlito"),
    ("cambria", "caladea"),
    ("arial", "arimo"),
    ("helvetica", "arimo"),
    ("liberation sans", "arimo"),
    ("times new roman", "tinos"),
    ("times", "tinos"),
    ("liberation serif", "tinos"),
    ("courier new", "cousine"),
    ("courier", "cousine"),
    ("liberation mono", "cousine"),
];

/// Chinese fonts and the open faces of their style that kition-fonts has: Ma Shan Zheng, a Kai
/// (brush script) face, for 楷体. kition-fonts has no open Song (宋体) or FangSong (仿宋) face; those
/// draw their Chinese characters in the fallback faces.
const CJK_STAND_INS: &[(&str, &str)] = &[
    ("楷体", "ma shan zheng"),
    ("kaiti", "ma shan zheng"),
    ("楷体_gb2312", "ma shan zheng"),
    ("stkaiti", "ma shan zheng"),
    ("华文楷体", "ma shan zheng"),
    ("kaiti sc", "ma shan zheng"),
];

/// A face added at run time for its family (see `STAND_INS`), with its style.
pub(crate) struct Styled {
    family: String,
    bold: bool,
    italic: bool,
    face: FontArc,
    /// The file of the editor's package it is in, by its place in [`PACKAGE`].
    packaged: Option<usize>,
}

/// The stand-in faces added at run time, by family.
static FAMILIES: RwLock<Vec<Styled>> = RwLock::new(Vec::new());

/// A font file's family (lower case) and whether it is bold and italic, from its tables.
fn family_of(bytes: &[u8]) -> Option<(String, bool, bool)> {
    let face = ttf_parser::Face::parse(bytes, 0).ok()?;
    let name = |id| face.names().into_iter().find(|n| n.name_id == id && n.is_unicode()).and_then(|n| n.to_string());
    let family = name(ttf_parser::name_id::TYPOGRAPHIC_FAMILY).or_else(|| name(ttf_parser::name_id::FAMILY))?;
    Some((family.to_ascii_lowercase(), face.is_bold() || face.weight().to_number() >= 600, face.is_italic()))
}

/// A font file's faces when it is a stand-in for a proprietary font (see `STAND_INS`): the face,
/// and a variable one's bold instance too.
pub(crate) fn stand_ins(bytes: &[u8]) -> Option<Vec<Styled>> {
    family_of(bytes).filter(|(family, ..)| is_stand_in(family)).map(|named| styled(bytes, named))
}

/// A font file's faces under its family name: the face, and a variable one's bold instance too.
fn styled(bytes: &[u8], (family, bold, italic): (String, bool, bool)) -> Vec<Styled> {
    let mut added = Vec::new();
    if let Ok(mut heavy) = FontVec::try_from_vec(bytes.to_vec())
        && !bold
        && heavy.set_variation(b"wght", 700.0)
    {
        added.push(Styled { family: family.clone(), bold: true, italic, face: FontArc::new(heavy), packaged: None });
    }
    if let Ok(face) = FontArc::try_from_vec(bytes.to_vec()) {
        added.push(Styled { family, bold, italic, face, packaged: None });
    }
    added
}

/// Faces added at run time for characters the built-in ones lack (Chinese in a web build, which
/// has no system fonts), tried in the order added.
static FALLBACKS: RwLock<Vec<Fallback>> = RwLock::new(Vec::new());

/// Faces added at run time for one script, tried after the built-in ones: Nanum Gothic (Korean) has
/// arrows, stars and box lines too, which keep the built-in symbol faces.
static LAST: RwLock<Vec<Fallback>> = RwLock::new(Vec::new());

/// A face tried for the characters others lack.
struct Fallback {
    face: FontArc,
    /// The file of the editor's package it is in, by its place in [`PACKAGE`].
    packaged: Option<usize>,
}

impl From<FontArc> for Fallback {
    fn from(face: FontArc) -> Self {
        Self { face, packaged: None }
    }
}

/// A face of the editor's package whose file did not come yet. It has the file's characters, takes a
/// guessed width for each and draws nothing; the file is asked for once text is measured or drawn in
/// it.
struct ToCome {
    at: usize,
    font: &'static PackagedFont,
    /// Lists characters ([`Font::codepoint_ids`]), which only a font file can: nothing here asks.
    listing: FontRef<'static>,
}

impl ToCome {
    const HALF_EM: GlyphId = GlyphId(1);
    const EM: GlyphId = GlyphId(2);
}

impl Font for ToCome {
    fn units_per_em(&self) -> Option<f32> {
        Some(1000.0)
    }

    fn ascent_unscaled(&self) -> f32 {
        want_package_font(self.at);
        900.0
    }

    fn descent_unscaled(&self) -> f32 {
        -250.0
    }

    fn line_gap_unscaled(&self) -> f32 {
        0.0
    }

    fn glyph_id(&self, c: char) -> GlyphId {
        match self.font.covers(c) {
            false => GlyphId(0),
            // From the Hangul Jamo on: the East Asian scripts, a character of which takes an em.
            true if u32::from(c) < 0x1100 => Self::HALF_EM,
            true => Self::EM,
        }
    }

    fn h_advance_unscaled(&self, id: GlyphId) -> f32 {
        want_package_font(self.at);
        if id == Self::EM { 1000.0 } else { 500.0 }
    }

    fn h_side_bearing_unscaled(&self, _: GlyphId) -> f32 {
        0.0
    }

    fn v_advance_unscaled(&self, _: GlyphId) -> f32 {
        1000.0
    }

    fn v_side_bearing_unscaled(&self, _: GlyphId) -> f32 {
        0.0
    }

    fn kern_unscaled(&self, _: GlyphId, _: GlyphId) -> f32 {
        0.0
    }

    fn outline(&self, _: GlyphId) -> Option<Outline> {
        None
    }

    fn glyph_count(&self) -> usize {
        3
    }

    fn codepoint_ids(&self) -> CodepointIdIter<'_> {
        self.listing.codepoint_ids()
    }

    fn glyph_raster_image2(&self, _: GlyphId, _: u16) -> Option<ab_glyph::v2::GlyphImage<'_>> {
        None
    }
}

/// Has the faces beside the built-in ones as files of the editor's package, given one by one
/// ([`add_package_font`]), for the grid and for the PDF export: call it before a workbook opens. A web
/// build always does. A face is chosen as if every file were here.
pub fn fonts_from_package() {
    let Ok(listing) = FontRef::try_from_slice(kition_sheet_engine::fonts::UBUNTU_LIGHT) else { return };
    kition_sheet_engine::pdf::fonts_from_package();
    HOST_ADDED.store(true, Ordering::Relaxed);
    let (mut families, mut fallbacks, mut last) = (Vec::new(), Vec::new(), Vec::new());
    for (at, font) in PACKAGE.iter().enumerate() {
        let face = FontArc::new(ToCome { at, font, listing: listing.clone() });
        let (family, bold) = (font.family.to_ascii_lowercase(), font.weight >= 600);
        if !is_stand_in(&family) {
            let faces = if is_for_one_script(&family) { &mut last } else { &mut fallbacks };
            faces.push(Fallback { face: face.clone(), packaged: Some(at) });
        }
        if font.weights.is_some() && !bold {
            families.push(Styled { family: family.clone(), bold: true, italic: font.italic, face: face.clone(), packaged: Some(at) });
        }
        families.push(Styled { family, bold, italic: font.italic, face, packaged: Some(at) });
    }
    *FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = families;
    *FALLBACKS.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = fallbacks;
    *LAST.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = last;
}

/// A file of the editor's package came, empty when it could not be read: its text is then drawn in
/// the other faces. Answers how many files it added.
pub fn add_package_font(file: &str, bytes: Vec<u8>) -> usize {
    let Some((at, bytes)) = kition_sheet_engine::pdf::add_package_font(file, bytes) else { return 0 };
    let face = FontRef::try_from_slice(bytes).ok();
    let heavy = face.clone().and_then(|mut face| face.set_variation(b"wght", 700.0).then(|| FontArc::from(face)));
    let face = face.map(FontArc::from);
    // Each in its place: the faces are tried in the package's order, whichever file comes first.
    FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()).retain_mut(|styled| {
        styled.packaged != Some(at)
            || (if styled.bold { heavy.as_ref().or(face.as_ref()) } else { face.as_ref() }).is_some_and(|face| {
                styled.face = face.clone();
                true
            })
    });
    for faces in [&FALLBACKS, &LAST] {
        faces.write().unwrap_or_else(|poisoned| poisoned.into_inner()).retain_mut(|fallback| {
            fallback.packaged != Some(at)
                || face.as_ref().is_some_and(|face| {
                    fallback.face = face.clone();
                    true
                })
        });
    }
    usize::from(face.is_some())
}

fn is_stand_in(family: &str) -> bool {
    STAND_INS.iter().any(|(_, open)| *open == family)
}

fn is_for_one_script(family: &str) -> bool {
    ONE_SCRIPT.contains(&family)
}

/// The families of [`LAST`], as their font files name them.
const ONE_SCRIPT: &[&str] = &["nanumgothic"];

/// The faces the host lent, by their place among the lent faces (`kition_sheet_engine::pdf::lent`,
/// which finds a family's nearest). They draw only the text that names them: a character another
/// face lacks is drawn in a face the kit ships, so a workbook looks the same whatever other
/// workbooks asked the host for.
static LENT: RwLock<Vec<(usize, FontArc)>> = RwLock::new(Vec::new());

/// Adds the faces of font files the host lent (engine contract E9b), each file with the indices of
/// its faces to add (every face when there are none), for the grid and for the PDF export. Answers
/// how many it added.
pub fn add_lent(files: Vec<(Vec<u8>, Vec<u32>)>) -> usize {
    let added = files.into_iter().map(|(bytes, indices)| kition_sheet_engine::pdf::lend(bytes, &indices)).sum();
    let mut faces = LENT.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    let from = faces.last().map_or(0, |(index, _)| index + 1);
    let new = (from..).map_while(|index| Some((index, kition_sheet_engine::pdf::lent_at(index)?.file())));
    faces.extend(new.filter_map(|(index, (data, face))| Some((index, FontArc::from(FontRef::try_from_slice_and_index(data, face).ok()?)))));
    added
}

/// The lent face for the font `name`.
fn lent(name: &str, bold: bool, italic: bool) -> Option<Picked> {
    let lent = kition_sheet_engine::pdf::lent(name, bold, italic)?;
    let faces = LENT.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (_, face) = faces.iter().find(|(index, _)| *index == lent.index)?;
    Some(Picked { face: face.clone(), bold: lent.bold, italic: lent.italic })
}

/// Adds a font file (TTF or OTF): a stand-in for a proprietary font joins its family; any other
/// face draws the cells set in its family (JetBrains Mono for `JetBrains Mono`) and is a fallback for
/// characters other faces lack. Answers how many faces it added.
pub fn add_fallback(bytes: Vec<u8>) -> usize {
    let added = add(bytes);
    if added > 0 {
        HOST_ADDED.store(true, Ordering::Relaxed);
    }
    added
}

/// [`add_fallback`] for a face the program carries, which is not copied: the host has added nothing.
#[cfg(not(target_arch = "wasm32"))]
pub fn ship(bytes: &'static [u8]) -> usize {
    let (Some((family, bold, italic)), Ok(face)) = (family_of(bytes), FontArc::try_from_slice(bytes)) else { return 0 };
    FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()).push(Styled { family, bold, italic, face: face.clone(), packaged: None });
    FALLBACKS.write().unwrap_or_else(|poisoned| poisoned.into_inner()).push(face.into());
    1
}

fn add(bytes: Vec<u8>) -> usize {
    if let Some(added) = stand_ins(&bytes) {
        let count = added.len();
        FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(added);
        return count;
    }
    let named = family_of(&bytes);
    let last = named.as_ref().is_some_and(|(family, ..)| is_for_one_script(family));
    if let Some(named) = named {
        FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(styled(&bytes, named));
    }
    match FontArc::try_from_vec(bytes) {
        Ok(face) => {
            let faces = if last { &LAST } else { &FALLBACKS };
            faces.write().unwrap_or_else(|poisoned| poisoned.into_inner()).push(face.into());
            1
        }
        Err(_) => 0,
    }
}

/// The face that draws `c`: `primary`, or the first fallback that has it. The number tells faces
/// apart (0 is `primary`), so kerning stays within one face.
fn face_for(primary: &FontArc, c: char) -> (usize, FontArc) {
    if c.is_control() || primary.glyph_id(c).0 != 0 {
        return (0, primary.clone());
    }
    let fallbacks = FALLBACKS.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    let last = LAST.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    fallbacks
        .iter()
        .map(|fallback| &fallback.face)
        .chain(built_in())
        .chain(last.iter().map(|fallback| &fallback.face))
        .enumerate()
        .find(|(_, face)| face.glyph_id(c).0 != 0)
        .map_or_else(|| (0, primary.clone()), |(index, face)| (index + 1, face.clone()))
}

/// An area being drawn: `w` × `h` pixels, clipped to `clip` (x0, y0, x1, y1).
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// A rectangle in canvas pixels.
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn intersect(self, other: Rect) -> Rect {
        Rect { x0: self.x0.max(other.x0), y0: self.y0.max(other.y0), x1: self.x1.min(other.x1), y1: self.y1.min(other.y1) }
    }

    pub fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
}

impl Canvas {
    pub fn new(w: u32, h: u32, background: Rgba) -> Self {
        Self { w: w as usize, h: h as usize, px: background.repeat(w as usize * h as usize) }
    }

    fn bounds(&self) -> Rect {
        Rect { x0: 0.0, y0: 0.0, x1: self.w as f64, y1: self.h as f64 }
    }

    /// Blends `color` at `coverage` (0..1) over the pixel, keeping it opaque.
    fn blend(&mut self, x: usize, y: usize, color: Rgba, coverage: f32) {
        let a = coverage.clamp(0.0, 1.0) * f32::from(color[3]) / 255.0;
        if a <= 0.0 || x >= self.w || y >= self.h {
            return;
        }
        let i = (y * self.w + x) * 4;
        if let Some(px) = self.px.get_mut(i..i + 3) {
            for (channel, source) in px.iter_mut().zip(color) {
                *channel = (f32::from(source) * a + f32::from(*channel) * (1.0 - a)).round() as u8;
            }
        }
    }

    /// Draws straight-alpha RGBA `image` (`w` × `h`) with its top-left at (`x`, `y`), clipped to
    /// `clip`.
    pub fn image(&mut self, image: &[u8], w: usize, h: usize, x: f64, y: f64, clip: Rect) {
        let clip = clip.intersect(self.bounds());
        let (ox, oy) = (x.round() as i64, y.round() as i64);
        for row in 0..h {
            let py = oy + row as i64;
            if (py as f64) < clip.y0 || (py as f64) >= clip.y1 {
                continue;
            }
            for col in 0..w {
                let px = ox + col as i64;
                if (px as f64) < clip.x0 || (px as f64) >= clip.x1 {
                    continue;
                }
                let i = (row * w + col) * 4;
                if let Some(&[r, g, b, a]) = image.get(i..i + 4).and_then(|p| <&[u8; 4]>::try_from(p).ok()) {
                    self.blend(px as usize, py as usize, [r, g, b, 255], f32::from(a) / 255.0);
                }
            }
        }
    }

    /// Fills `rect` (pixel edges rounded to whole pixels).
    pub fn fill(&mut self, rect: Rect, color: Rgba) {
        let r = rect.intersect(self.bounds());
        if r.is_empty() {
            return;
        }
        let (x0, x1) = (r.x0.round() as usize, r.x1.round() as usize);
        for y in r.y0.round() as usize..r.y1.round() as usize {
            for x in x0..x1 {
                self.blend(x, y, color, 1.0);
            }
        }
    }

    /// A horizontal line `width` pixels thick whose top edge is at `y`.
    pub fn hline(&mut self, x0: f64, x1: f64, y: f64, width: f64, color: Rgba) {
        self.fill(Rect { x0, y0: y, x1, y1: y + width }, color);
    }

    /// A vertical line `width` pixels thick whose left edge is at `x`.
    pub fn vline(&mut self, x: f64, y0: f64, y1: f64, width: f64, color: Rgba) {
        self.fill(Rect { x0: x, y0, x1: x + width, y1 }, color);
    }
}

/// The scale that sets `face`'s em at `size` pixels (a point size is an em; ab_glyph's own
/// `PxScale` is the face's ascent-to-descent height, which made text a fifth too small).
pub fn em_scale(face: &FontArc, size: f32) -> PxScale {
    let upm = face.units_per_em().filter(|u| *u > 0.0).unwrap_or(1000.0);
    let height = face.height_unscaled();
    PxScale::from(if height > 0.0 { size * height / upm } else { size })
}

/// One line of text set in a face at a pixel size (its em).
pub struct Line<'a> {
    pub font: &'a FontArc,
    pub size: f32,
    pub text: &'a str,
}

impl Line<'_> {
    pub fn width(&self) -> f64 {
        let mut width = 0.0;
        let mut last = None;
        for c in self.text.chars() {
            let (which, face) = face_for(self.font, c);
            let font = face.as_scaled(em_scale(&face, self.size));
            let id = font.glyph_id(c);
            if let Some((before, prev)) = last
                && before == which
            {
                width += font.kern(prev, id);
            }
            width += font.h_advance(id);
            last = Some((which, id));
        }
        f64::from(width)
    }

    /// The glyph outlines of the text with its baseline at `y`, starting at `x` (pixels), as one
    /// path; `italic` slants them by [`OBLIQUE`].
    pub fn outline(&self, x: f64, y: f64, italic: bool) -> kition_office_core::kurbo::BezPath {
        use kition_office_core::kurbo::{BezPath, Point};
        let mut path = BezPath::new();
        let mut pen = x;
        let mut last = None;
        for c in self.text.chars() {
            let (which, face) = face_for(self.font, c);
            let scaled = face.as_scaled(em_scale(&face, self.size));
            let id = scaled.glyph_id(c);
            if let Some((before, prev)) = last
                && before == which
            {
                pen += f64::from(scaled.kern(prev, id));
            }
            let (kx, ky) = (f64::from(scaled.h_scale_factor()), f64::from(scaled.v_scale_factor()));
            let at = |p: ab_glyph::Point| {
                let (gx, gy) = (f64::from(p.x) * kx, f64::from(p.y) * ky);
                Point::new(pen + gx + if italic { gy * OBLIQUE } else { 0.0 }, y - gy)
            };
            if let Some(o) = face.outline(id) {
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
            last = Some((which, id));
        }
        path
    }

    /// Ascent and descent in pixels.
    pub fn metrics(&self) -> (f64, f64) {
        let font = self.font.as_scaled(em_scale(self.font, self.size));
        (f64::from(font.ascent()), f64::from(-font.descent()))
    }

    /// Draws the text with its baseline at `y`, starting at `x`, clipped to `clip`; `bold`
    /// overstrikes it (a synthetic bold: the text again, a 24th of the size to the right).
    pub fn draw(&self, canvas: &mut Canvas, x: f64, y: f64, clip: Rect, color: Rgba, bold: bool) {
        self.draw_styled(canvas, x, y, clip, color, bold, false);
    }

    /// [`Line::draw`], and `italic` slants it (a synthetic oblique: the faces have no italic, so
    /// each pixel moves right by [`OBLIQUE`] of its height above the baseline).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_styled(&self, canvas: &mut Canvas, x: f64, y: f64, clip: Rect, color: Rgba, bold: bool, italic: bool) {
        self.draw_weighted(canvas, x, y, clip, color, bold, bold, italic);
    }

    /// [`Line::draw_styled`], emboldening the characters of the text's own face when `bold` and
    /// those a fallback face draws (Chinese in a Latin face, say) when `heavy`: a bold face for
    /// the Latin letters has no bold Chinese.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_weighted(&self, canvas: &mut Canvas, x: f64, y: f64, clip: Rect, color: Rgba, bold: bool, heavy: bool, italic: bool) {
        let clip = clip.intersect(canvas.bounds());
        if clip.is_empty() {
            return;
        }
        let strikes: &[f64] = if bold || heavy { &[0.0, (f64::from(self.size) / 24.0).max(0.5)] } else { &[0.0] };
        for (pass, dx) in strikes.iter().enumerate() {
            let mut pen = x + dx;
            let mut last = None;
            for c in self.text.chars() {
                let (which, face) = face_for(self.font, c);
                let scaled = face.as_scaled(em_scale(&face, self.size));
                let id = scaled.glyph_id(c);
                if let Some((before, prev)) = last
                    && before == which
                {
                    pen += f64::from(scaled.kern(prev, id));
                }
                let glyph = id.with_scale_and_position(em_scale(&face, self.size), ab_glyph::point(pen as f32, y as f32));
                pen += f64::from(scaled.h_advance(id));
                last = Some((which, id));
                if pen < clip.x0 || (pass > 0 && !(if which == 0 { bold } else { heavy })) {
                    continue;
                }
                let Some(outlined) = face.outline_glyph(glyph) else { continue };
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, coverage| {
                    let (px, py) = (f64::from(bounds.min.x) + f64::from(gx), f64::from(bounds.min.y) + f64::from(gy));
                    if !italic {
                        if px >= clip.x0 && px < clip.x1 && py >= clip.y0 && py < clip.y1 {
                            canvas.blend(px as usize, py as usize, color, coverage);
                        }
                        return;
                    }
                    // Slanted: the pixel's coverage split between the two pixels it now spans.
                    let shifted = px + (y - (py + 0.5)) * OBLIQUE;
                    let left = shifted.floor();
                    let right_share = (shifted - left) as f32;
                    for (column, share) in [(left, 1.0 - right_share), (left + 1.0, right_share)] {
                        if share > 0.0 && column >= clip.x0 && column < clip.x1 && py >= clip.y0 && py < clip.y1 {
                            canvas.blend(column as usize, py as usize, color, coverage * share);
                        }
                    }
                });
                if pen > clip.x1 {
                    break;
                }
            }
        }
    }
}
