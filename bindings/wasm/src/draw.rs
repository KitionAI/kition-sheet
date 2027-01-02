//! A small rasteriser for the grid: axis-aligned rectangles and lines, and single-line text with
//! ab_glyph, into straight RGBA8: the in-page editor shows the grid as pixels, painted here.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, Once, PoisonError, RwLock};

use ab_glyph::{CodepointIdIter, Font, FontArc, FontRef, FontVec, GlyphId, Outline, PxScale, ScaleFont, VariableFont};
use kition_fontbook::PackagedFont;
use kition_sheet_engine::pdf::{PACKAGE, TriedFor, in_order, raised, stands_on, want_package_font, want_package_text};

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
        // No other font is compiled in: the others are files the kit brings.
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

/// How far text set in the font `name`, drawn in `face`, reaches under its baseline, in ems: as the
/// face does, and a Chinese font that another face stands in for as that font does.
pub fn descent(name: &str, face: &FontArc) -> f32 {
    let own = || -face.descent_unscaled() / face.units_per_em().filter(|upm| *upm > 0.0).unwrap_or(1000.0);
    kition_sheet_engine::metrics::cjk_descent(name).unwrap_or_else(own)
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

/// Whether there are faces beside the built-in ones: the kit's files ([`fonts_from_package`]) or one
/// added at run time ([`add_fallback`]).
static HOST_ADDED: AtomicBool = AtomicBool::new(false);

/// Whether there are faces beside the built-in ones ([`fonts_from_package`], [`add_fallback`]).
pub fn fonts_added() -> bool {
    HOST_ADDED.load(Ordering::Relaxed)
}

/// Whether a face the renderer has draws `c` (the text's face, a face added at run time, or a
/// built-in one); otherwise it shows as an empty box.
pub fn draws(primary: &FontArc, c: char) -> bool {
    c.is_control() || face_for(primary, c).2.0 != 0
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

/// Chinese fonts and the open faces of their style that kition-resources has: Ma Shan Zheng, a Kai
/// (brush script) face, for 楷体. kition-resources has no open Song (宋体) or FangSong (仿宋) face; those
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
    /// The file the kit brings that it is in, by its place in [`PACKAGE`].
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

/// Faces added at run time for one script or for signs, tried after the built-in ones: Nanum Gothic (Korean) and BIZ
/// UDPGothic (numbers in signs: Ⅱ, ⑵) have arrows, stars and box lines too, which keep the built-in symbol faces.
static LAST: RwLock<Vec<Fallback>> = RwLock::new(Vec::new());

/// A face tried for the characters others lack.
struct Fallback {
    face: FontArc,
    tried_for: TriedFor,
    /// The file the kit brings that it is in, by its place in [`PACKAGE`].
    packaged: Option<usize>,
}

/// A face the kit brings whose file did not come yet. It has the file's characters, and the file is asked
/// for once text is measured or drawn in it. Meanwhile it draws those the page drew with a font of its
/// system ([`add_interim_glyphs`]); each other one gets the room it takes before its font is there
/// ([`PackagedFont::room_for`]), and its glyph is its place in `undrawn`, past [`UNDRAWN`].
struct ToCome {
    at: usize,
    font: &'static PackagedFont,
    weight: u16,
    /// What the page drew, as a font file.
    drawn: Option<FontArc>,
    /// The characters looked up that it did not draw.
    undrawn: Mutex<Undrawn>,
    /// Lists characters ([`Font::codepoint_ids`]), which only a font file can: nothing here asks.
    listing: FontRef<'static>,
}

/// Characters in the order they were first looked up, and the place of each.
#[derive(Default)]
struct Undrawn {
    characters: Vec<char>,
    places: HashMap<char, u16>,
}

/// The first glyph of a [`ToCome`] that is not drawn.
const UNDRAWN: u16 = 0x8000;

impl ToCome {
    fn face(at: usize, weight: u16, drawn: Option<FontArc>) -> Option<FontArc> {
        let listing = FontRef::try_from_slice(kition_sheet_engine::fonts::UBUNTU_LIGHT).ok()?;
        Some(FontArc::new(Self { at, font: PACKAGE.get(at)?, weight, drawn, undrawn: Mutex::default(), listing }))
    }

    fn undrawn(&self) -> MutexGuard<'_, Undrawn> {
        self.undrawn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A length in thousandths of an em, in the face's units.
    fn units(&self, thousandths: f32) -> f32 {
        thousandths * self.units_per_em().unwrap_or(1000.0) / 1000.0
    }

    /// The glyph `id` when the page drew it, and the face that has it.
    fn drawn(&self, id: GlyphId) -> Option<&FontArc> {
        self.drawn.as_ref().filter(|_| id.0 != 0 && id.0 < UNDRAWN)
    }
}

impl Font for ToCome {
    fn units_per_em(&self) -> Option<f32> {
        self.drawn.as_ref().map_or(Some(1000.0), Font::units_per_em)
    }

    fn ascent_unscaled(&self) -> f32 {
        want_package_font(self.at);
        self.drawn.as_ref().map_or(900.0, Font::ascent_unscaled)
    }

    fn descent_unscaled(&self) -> f32 {
        self.drawn.as_ref().map_or(-250.0, Font::descent_unscaled)
    }

    fn line_gap_unscaled(&self) -> f32 {
        self.drawn.as_ref().map_or(0.0, Font::line_gap_unscaled)
    }

    /// Also asked when nothing is measured or drawn, so nothing is asked for here.
    fn glyph_id(&self, c: char) -> GlyphId {
        if !self.font.covers(c) {
            return GlyphId(0);
        }
        if let Some(id) = self.drawn.as_ref().map(|face| face.glyph_id(c)).filter(|id| self.drawn(*id).is_some()) {
            return id;
        }
        let Undrawn { characters, places } = &mut *self.undrawn();
        let place = *places.entry(c).or_insert_with(|| {
            characters.push(c);
            u16::try_from(characters.len() - 1).unwrap_or(u16::MAX)
        });
        GlyphId(UNDRAWN | place)
    }

    fn h_advance_unscaled(&self, id: GlyphId) -> f32 {
        want_package_font(self.at);
        if let Some(face) = self.drawn(id) {
            return face.h_advance_unscaled(id);
        }
        let c = id.0.checked_sub(UNDRAWN).and_then(|place| self.undrawn().characters.get(usize::from(place)).copied());
        // The page draws it, until the file came.
        want_package_text(self.at, self.weight, c);
        self.units(c.map_or(500.0, |c| f32::from(self.font.room_for(u32::from(c)))))
    }

    fn h_side_bearing_unscaled(&self, _: GlyphId) -> f32 {
        0.0
    }

    fn v_advance_unscaled(&self, _: GlyphId) -> f32 {
        self.units(1000.0)
    }

    fn v_side_bearing_unscaled(&self, _: GlyphId) -> f32 {
        0.0
    }

    fn kern_unscaled(&self, _: GlyphId, _: GlyphId) -> f32 {
        0.0
    }

    fn outline(&self, id: GlyphId) -> Option<Outline> {
        self.drawn(id)?.outline(id)
    }

    fn glyph_count(&self) -> usize {
        usize::from(u16::MAX)
    }

    fn codepoint_ids(&self) -> CodepointIdIter<'_> {
        self.listing.codepoint_ids()
    }

    fn glyph_raster_image2(&self, _: GlyphId, _: u16) -> Option<ab_glyph::v2::GlyphImage<'_>> {
        None
    }
}

/// Has the faces beside the built-in ones as files the kit brings, given one by one
/// ([`add_package_font`]), for the grid and for the PDF export: call it before a workbook opens. A web
/// build always does, and so does the headless program. A face is chosen as if every file were here.
pub fn fonts_from_package() {
    kition_sheet_engine::pdf::fonts_from_package();
    HOST_ADDED.store(true, Ordering::Relaxed);
    let (mut families, mut fallbacks, mut last) = (Vec::new(), Vec::new(), Vec::new());
    for (at, font) in PACKAGE.iter().enumerate() {
        let (Some(face), Some(heavy)) = (ToCome::face(at, font.weight, None), ToCome::face(at, 700, None)) else { return };
        let (family, bold) = (font.family.to_ascii_lowercase(), font.weight >= 600);
        let fallback = || Fallback { face: face.clone(), tried_for: TriedFor::of(&family), packaged: Some(at) };
        if !is_stand_in(&family) {
            let faces = if is_for_one_script(&family) { &mut last } else { &mut fallbacks };
            faces.push(fallback());
        } else if family == HEBREW && !font.italic {
            last.push(fallback());
        }
        if font.weights.is_some() && !bold {
            families.push(Styled { family: family.clone(), bold: true, italic: font.italic, face: heavy, packaged: Some(at) });
        }
        families.push(Styled { family, bold, italic: font.italic, face, packaged: Some(at) });
    }
    *FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = families;
    *FALLBACKS.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = fallbacks;
    *LAST.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = last;
}

/// Takes characters the page drew with a font of its system for the kit's `file` at `weight`, which did not
/// come yet: the grid is drawn with them until it does (engine contract E9c). A PDF never is. Answers whether
/// it took any.
pub fn add_interim_glyphs(file: &str, weight: u16, glyphs: &[i32]) -> bool {
    let Some(at) = kition_sheet_engine::pdf::add_interim_glyphs(file, weight, glyphs) else { return false };
    let Some(font) = PACKAGE.get(at) else { return false };
    let face = |weight: u16| {
        let file = kition_sheet_engine::pdf::interim_font(at, weight)?;
        ToCome::face(at, weight, Some(FontArc::try_from_vec(file.to_vec()).ok()?))
    };
    let own = face(font.weight);
    let heavy = font.weights.and_then(|_| face(700));
    for styled in FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()).iter_mut().filter(|styled| styled.packaged == Some(at)) {
        let drawn = if styled.bold && font.weights.is_some() { &heavy } else { &own };
        styled.face = drawn.clone().unwrap_or_else(|| styled.face.clone());
    }
    for faces in [&FALLBACKS, &LAST] {
        for fallback in faces.write().unwrap_or_else(|poisoned| poisoned.into_inner()).iter_mut().filter(|fallback| fallback.packaged == Some(at)) {
            fallback.face = own.clone().unwrap_or_else(|| fallback.face.clone());
        }
    }
    true
}

/// A file the kit brings came, empty when it could not be read: its text is then drawn in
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
    ONE_SCRIPT.contains(&family) || TriedFor::of(family) != TriedFor::All
}

/// The families of [`LAST`], as their font files name them, beside those of [`TriedFor`].
const ONE_SCRIPT: &[&str] = &["nanumgothic", "biz udpgothic", "noto sans arabic"];

/// The one stand-in that is also in [`LAST`]: it has Hebrew.
const HEBREW: &str = "arimo";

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

fn add(bytes: Vec<u8>) -> usize {
    if let Some(added) = stand_ins(&bytes) {
        let count = added.len();
        let hebrew = added.iter().find(|styled| styled.family == HEBREW && !styled.bold && !styled.italic);
        LAST.write().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(hebrew.map(|styled| Fallback {
            face: styled.face.clone(),
            tried_for: TriedFor::All,
            packaged: None,
        }));
        FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(added);
        return count;
    }
    let named = family_of(&bytes);
    let last = named.as_ref().is_some_and(|(family, ..)| is_for_one_script(family));
    let tried_for = named.as_ref().map_or(TriedFor::All, |(family, ..)| TriedFor::of(family));
    if let Some(named) = named {
        FAMILIES.write().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(styled(&bytes, named));
    }
    match FontArc::try_from_vec(bytes) {
        Ok(face) => {
            let faces = if last { &LAST } else { &FALLBACKS };
            faces.write().unwrap_or_else(|poisoned| poisoned.into_inner()).push(Fallback { face, tried_for, packaged: None });
            1
        }
        Err(_) => 0,
    }
}

/// The glyph `face` draws `c` with: its own, or that of the character that stands for one it lacks
/// ([`drawn_as`](kition_sheet_engine::pdf::drawn_as)). 0 when it has neither.
fn glyph_of(face: &FontArc, c: char) -> GlyphId {
    face.glyph_id(kition_sheet_engine::pdf::drawn_as(c, |c| face.glyph_id(c).0 != 0))
}

/// The face that draws `c`, `primary` or the first fallback that has it, and its glyph there (0, the
/// empty box, when no face has it). The number tells faces apart (0 is `primary`), so kerning stays
/// within one face.
fn face_for(primary: &FontArc, c: char) -> (usize, FontArc, GlyphId) {
    let own = glyph_of(primary, c);
    if c.is_control() || own.0 != 0 {
        return (0, primary.clone(), own);
    }
    let fallbacks = FALLBACKS.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    let last = LAST.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    fallbacks
        .iter()
        .map(|fallback| &fallback.face)
        .chain(built_in())
        .chain(last.iter().filter(|fallback| fallback.tried_for.takes(c)).map(|fallback| &fallback.face))
        .enumerate()
        .map(|(index, face)| (index + 1, face, glyph_of(face, c)))
        .find(|(_, _, glyph)| glyph.0 != 0)
        .map_or_else(|| (0, primary.clone(), own), |(which, face, glyph)| (which, face.clone(), glyph))
}

/// How far above the baseline `face` draws `c`, in ems: a Thai mark stands on the sign `under` it ([`stands_on`]).
fn rise(face: &FontArc, c: char, under: Option<char>) -> f32 {
    let ink = |c: char| face.outline(face.glyph_id(c)).map(|outline| outline.bounds);
    let heights = under.and_then(|under| Some((ink(under)?.min.y, ink(c)?.max.y))).zip(face.units_per_em());
    heights.map_or(0.0, |((top, bottom), units)| raised(top / units, bottom / units))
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
        // The image's rows, and columns, whose pixels are in the clip.
        let within = |from: f64, to: f64, at: i64, size: usize| {
            let (first, end) = ((from.ceil() as i64 - at).max(0), (to.ceil() as i64 - at).min(size as i64));
            (first < end).then_some((first as usize, end as usize))
        };
        let (Some((top, bottom)), Some((left, right))) = (within(clip.y0, clip.y1, oy, h), within(clip.x0, clip.x1, ox, w)) else { return };
        let (ox, wide) = ((ox + left as i64) as usize, right - left);
        for row in top..bottom {
            let (from, to) = ((row * w + left) * 4, ((oy + row as i64) as usize * self.w + ox) * 4);
            let (Some(over), Some(under)) = (image.get(from..from + wide * 4), self.px.get_mut(to..to + wide * 4)) else { return };
            for ([ur, ug, ub, _], [r, g, b, a]) in under.as_chunks_mut::<4>().0.iter_mut().zip(over.as_chunks::<4>().0) {
                match a {
                    0 => {}
                    255 => (*ur, *ug, *ub) = (*r, *g, *b),
                    _ => {
                        let a = f32::from(*a) / 255.0;
                        for (under, over) in [(ur, r), (ug, g), (ub, b)] {
                            *under = (f32::from(*over) * a + f32::from(*under) * (1.0 - a)).round() as u8;
                        }
                    }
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

/// One line of text set in a face at a pixel size (its em). Right-to-left words are drawn as they are read,
/// their letters joined, and Thai marks on the vowels under them ([`in_order`], [`stands_on`]).
pub struct Line<'a> {
    pub font: &'a FontArc,
    pub size: f32,
    pub text: &'a str,
}

/// The characters of `text`, each with the one before it and the one after.
fn with_neighbours(text: &str) -> impl Iterator<Item = (Option<char>, char, Option<char>)> + '_ {
    let mut before = None;
    let mut chars = text.chars();
    std::iter::from_fn(move || {
        let c = chars.next()?;
        Some((before.replace(c), c, chars.clone().next()))
    })
}

impl Line<'_> {
    pub fn width(&self) -> f64 {
        let mut width = 0.0;
        let mut last = None;
        for c in in_order(self.text).chars() {
            let (which, face, id) = face_for(self.font, c);
            let font = face.as_scaled(em_scale(&face, self.size));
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
        for (before, c, after) in with_neighbours(&in_order(self.text)) {
            let (which, face, id) = face_for(self.font, c);
            let y = y - f64::from(rise(&face, c, stands_on(before, c, after)) * self.size);
            let scaled = face.as_scaled(em_scale(&face, self.size));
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
            for (before, c, after) in with_neighbours(&in_order(self.text)) {
                let (which, face, id) = face_for(self.font, c);
                let y = y - f64::from(rise(&face, c, stands_on(before, c, after)) * self.size);
                let scaled = face.as_scaled(em_scale(&face, self.size));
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
