//! Cell styles (font, fill, borders, alignment, number format, protection), interned per
//! workbook.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::stored::{self, ColorBase, ColorMod, SchemeSlot};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct StyleId(pub u32);

impl StyleId {
    pub const DEFAULT: StyleId = StyleId(0);
}

/// A cell format's colour: explicit RGB, a theme slot with tint, or automatic (black text / no
/// fill), what SpreadsheetML's `color` element holds.
///
/// Stored and answered as the shared office colour (`crate::stored::Color`):
/// `{"rgb": "#C00000"}`, or a theme slot by name with the tint as luminance transforms, the same
/// arithmetic as SpreadsheetML's tint (a negative tint `t` is `["lumMod", 1 + t]`, a positive one
/// `["lumMod", 1 - t], ["lumOff", t]`): `{"theme": "accent1", "mods": [["lumMod", 0.75]]}`.
/// Automatic is no colour: a member holding it is left out. Where a colour is required (a list of
/// colours) automatic is written `{"auto": true}`, the shared type's automatic colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Color {
    #[default]
    Auto,
    /// 0xRRGGBB
    Rgb(u32),
    /// Theme index (0 = Background 1 / lt1, 1 = Text 1 / dk1, 2 = lt2, 3 = dk2, 4–9 = Accent 1–6,
    /// 10 hyperlink, 11 followed) and tint in thousandths (-1000..=1000).
    Theme(u8, i16),
}

impl Color {
    pub fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color::Rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32)
    }
    pub fn from_hex(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        let h = if h.len() == 8 { h.get(2..)? } else { h };
        if h.len() != 6 {
            return None;
        }
        u32::from_str_radix(h, 16).ok().map(Color::Rgb)
    }
    /// Resolved RGB, `None` for automatic.
    pub fn resolve(&self, theme: &Theme) -> Option<[u8; 3]> {
        match *self {
            Color::Auto => None,
            Color::Rgb(v) => Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]),
            Color::Theme(i, tint) => {
                let base = theme.colors.get(i as usize).copied().unwrap_or(0);
                Some(apply_tint([(base >> 16) as u8, (base >> 8) as u8, base as u8], tint as f64 / 1000.0))
            }
        }
    }
    pub fn hex(&self, theme: &Theme) -> Option<String> {
        self.resolve(theme).map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
    }
    /// Whether it is automatic (a member holding it is left out).
    pub fn is_auto(&self) -> bool {
        matches!(self, Color::Auto)
    }

    /// The shared stored colour; `None` for automatic.
    pub fn stored(&self) -> Option<stored::Color> {
        match *self {
            Color::Auto => None,
            Color::Rgb(v) => Some(stored::Color::rgb(stored::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))),
            Color::Theme(i, tint) => {
                let slot = THEME_SLOTS.get(usize::from(i)).copied().unwrap_or(SchemeSlot::Light1);
                let t = i32::from(tint.clamp(-1000, 1000));
                // Thousandths of the tint as 1/100,000 of the transforms' amounts.
                let c = stored::Color::theme(slot);
                Some(match t.cmp(&0) {
                    std::cmp::Ordering::Less => c.with(ColorMod::LumMod((1000 + t) * 100)),
                    std::cmp::Ordering::Equal => c,
                    std::cmp::Ordering::Greater => c.with(ColorMod::LumMod((1000 - t) * 100)).with(ColorMod::LumOff(t * 100)),
                })
            }
        }
    }

    /// The cell colour a stored colour is: an RGB value (a preset or system colour as its
    /// value), or a theme slot with no transform, `lumMod` alone (darker) or `lumMod` and
    /// `lumOff` adding to 1 (lighter). `None` for what a cell format cannot hold (opacity, other
    /// transforms).
    pub fn from_stored(c: &stored::Color) -> Option<Color> {
        if c.alpha.is_some_and(|a| a < 1.0) {
            return None;
        }
        let rgb = |r: stored::Rgb| Color::rgb(r.0, r.1, r.2);
        match &c.base {
            ColorBase::Rgb(r) if c.mods.is_empty() => Some(rgb(*r)),
            ColorBase::Preset(name) if c.mods.is_empty() => stored::preset_rgb(name).map(rgb),
            ColorBase::System { last, .. } if c.mods.is_empty() => Some(rgb(*last)),
            ColorBase::Theme(slot) => {
                let slot = match slot {
                    SchemeSlot::Background1 => SchemeSlot::Light1,
                    SchemeSlot::Text1 => SchemeSlot::Dark1,
                    SchemeSlot::Background2 => SchemeSlot::Light2,
                    SchemeSlot::Text2 => SchemeSlot::Dark2,
                    other => *other,
                };
                let index = THEME_SLOTS.iter().position(|s| *s == slot)?;
                let thousandths = |units: i32| (f64::from(units) / 100.0).round() as i32;
                let tint = match c.mods.as_slice() {
                    [] => 0,
                    [ColorMod::LumMod(m)] if (0..=100_000).contains(m) => thousandths(*m) - 1000,
                    [ColorMod::LumMod(m), ColorMod::LumOff(o)] if m + o == 100_000 && (0..=100_000).contains(o) => thousandths(*o),
                    _ => return None,
                };
                Some(Color::Theme(u8::try_from(index).ok()?, i16::try_from(tint.clamp(-1000, 1000)).ok()?))
            }
            _ => None,
        }
    }
}

/// The theme slots by a cell format's theme index (SpreadsheetML's order: `lt1`, `dk1`, `lt2`,
/// `dk2`, the six accents, the two link colours).
pub const THEME_SLOTS: [SchemeSlot; 12] = [
    SchemeSlot::Light1,
    SchemeSlot::Dark1,
    SchemeSlot::Light2,
    SchemeSlot::Dark2,
    SchemeSlot::Accent1,
    SchemeSlot::Accent2,
    SchemeSlot::Accent3,
    SchemeSlot::Accent4,
    SchemeSlot::Accent5,
    SchemeSlot::Accent6,
    SchemeSlot::Hyperlink,
    SchemeSlot::FollowedHyperlink,
];

/// Automatic, where a colour is required: `{"auto": true}`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AutoColor {
    auto: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ColorForm {
    Auto(AutoColor),
    Stored(stored::Color),
}

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.stored() {
            Some(c) => c.serialize(s),
            None => AutoColor { auto: true }.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match ColorForm::deserialize(d)? {
            ColorForm::Auto(AutoColor { auto: true }) => Ok(Color::Auto),
            ColorForm::Auto(AutoColor { auto: false }) => Err(serde::de::Error::custom("an automatic colour is `{\"auto\": true}`")),
            ColorForm::Stored(c) => Color::from_stored(&c).ok_or_else(|| {
                serde::de::Error::custom("a cell colour is an RGB value or a theme slot with at most a lumMod and lumOff, without opacity")
            }),
        }
    }
}

/// Tint as in ECMA-376: lighten towards white (positive) or darken (negative) in HSL luminance.
pub fn apply_tint(rgb: [u8; 3], tint: f64) -> [u8; 3] {
    if tint == 0.0 {
        return rgb;
    }
    let (h, s, l) = rgb_to_hsl(rgb);
    let l = if tint < 0.0 { l * (1.0 + tint) } else { l * (1.0 - tint) + tint };
    hsl_to_rgb(h, s, l.clamp(0.0, 1.0))
}

fn rgb_to_hsl([r, g, b]: [u8; 3]) -> (f64, f64, f64) {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [u8; 3] {
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return [v, v, v];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [(hue(h + 1.0 / 3.0) * 255.0).round() as u8, (hue(h) * 255.0).round() as u8, (hue(h - 1.0 / 3.0) * 255.0).round() as u8]
}

/// Workbook theme: 12 colours and the heading/body fonts.
///
/// Stored as the shared office theme (`crate::stored::Theme`): its name, the twelve
/// colours by slot name (`dk1` … `folHlink`) and the heading and body fonts' Latin faces
/// (`fonts.major.latin`, `fonts.minor.latin`), with the theme part as the file wrote it (`raw`,
/// the kit's own member) beside them.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    /// lt1, dk1, lt2, dk2, accent1..6, hlink, folHlink (0xRRGGBB).
    pub colors: [u32; 12],
    pub major_font: String,
    pub minor_font: String,
    /// The theme part a file had, verbatim (its fills, effects and per-script fonts), written back
    /// while the fields above still say what it says.
    pub raw: Option<String>,
}

/// [`Theme`] as stored: the shared theme, the kept part beside it.
#[derive(Serialize, Deserialize)]
struct ThemeForm {
    #[serde(flatten)]
    theme: stored::Theme,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    raw: Option<String>,
}

impl Serialize for Theme {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut theme = stored::Theme { name: self.name.clone(), ..stored::Theme::default() };
        for (slot, value) in THEME_SLOTS.iter().zip(self.colors) {
            theme.colors.set(*slot, stored::Color::rgb(stored::Rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)));
        }
        theme.fonts.major.latin.clone_from(&self.major_font);
        theme.fonts.minor.latin.clone_from(&self.minor_font);
        ThemeForm { theme, raw: self.raw.clone() }.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Theme {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let form = ThemeForm::deserialize(d)?;
        let mut colors = [0u32; 12];
        for (out, slot) in colors.iter_mut().zip(THEME_SLOTS) {
            let c = form.theme.colors.rgb(slot).unwrap_or_default();
            *out = (u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2);
        }
        Ok(Theme { name: form.theme.name, colors, major_font: form.theme.fonts.major.latin, minor_font: form.theme.fonts.minor.latin, raw: form.raw })
    }
}

impl Default for Theme {
    /// Kition Sheet's own default theme ("Classic"): original palette.
    fn default() -> Self {
        Theme {
            name: "Classic".into(),
            colors: [0xFFFFFF, 0x000000, 0xE8E8E8, 0x0E2841, 0x156082, 0xE97132, 0x196B24, 0x0F9ED5, 0xA02B93, 0x4EA72E, 0x467886, 0x96607D],
            major_font: crate::DEFAULT_FONT.into(),
            minor_font: crate::DEFAULT_FONT.into(),
            raw: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    SingleAccounting,
    DoubleAccounting,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VertAlign {
    #[default]
    Baseline,
    Superscript,
    Subscript,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Font {
    #[serde(rename = "fontFamily")]
    pub name: String,
    #[serde(rename = "fontSize")]
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: Underline,
    /// Stored and read as the shared word: `none` or `single` (a cell has no double line).
    #[serde(rename = "strikethrough", with = "strike_word")]
    pub strike: bool,
    #[serde(default, skip_serializing_if = "Color::is_auto")]
    pub color: Color,
    /// Raised or lowered text: `baseline`, `superscript` or `subscript`.
    #[serde(rename = "verticalPosition")]
    pub vert: VertAlign,
    /// `charset`: the character set a file names for the face (fonts are substituted by it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charset: Option<u32>,
    /// `scheme`: `minor` or `major` when the font follows the theme's body or heading font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
}

/// A cell's strikethrough as the shared run mark's words: `none` or `single`.
pub mod strike_word {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(on: &bool, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(word(*on))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        parse(&String::deserialize(d)?).map_err(D::Error::custom)
    }

    pub fn word(on: bool) -> &'static str {
        if on { "single" } else { "none" }
    }

    /// The word as on or off; anything else names the words a cell takes.
    pub fn parse(word: &str) -> Result<bool, String> {
        match word {
            "none" => Ok(false),
            "single" => Ok(true),
            other => Err(format!("`strikethrough` is `none` or `single` (a cell has no double strikethrough), not `{other}`")),
        }
    }

    /// The same, for a member that may be left out.
    pub mod option {
        use serde::{Deserialize, Deserializer, Serializer, de::Error};

        pub fn serialize<S: Serializer>(on: &Option<bool>, s: S) -> Result<S::Ok, S::Error> {
            match on {
                Some(on) => s.serialize_str(super::word(*on)),
                None => s.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
            Option::<String>::deserialize(d)?.map(|w| super::parse(&w)).transpose().map_err(D::Error::custom)
        }
    }
}

impl Font {
    /// Sets the face, forgetting what named the previous one (its character set and theme font
    /// reference), as choosing a font does.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
        self.charset = None;
        self.scheme = None;
    }
}

impl Eq for Font {}
impl Hash for Font {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.name.hash(h);
        self.size.to_bits().hash(h);
        (self.bold, self.italic, self.underline, self.strike, self.color, self.vert).hash(h);
        (self.charset, &self.scheme).hash(h);
    }
}

impl Default for Font {
    fn default() -> Self {
        Font {
            name: crate::DEFAULT_FONT.into(),
            size: crate::DEFAULT_FONT_SIZE,
            bold: false,
            italic: false,
            underline: Underline::None,
            strike: false,
            color: Color::Auto,
            vert: VertAlign::Baseline,
            charset: None,
            scheme: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PatternType {
    #[default]
    None,
    Solid,
    Gray50,
    Gray75,
    Gray25,
    Gray125,
    Gray0625,
    DarkHorizontal,
    DarkVertical,
    DarkDown,
    DarkUp,
    DarkGrid,
    DarkTrellis,
    LightHorizontal,
    LightVertical,
    LightDown,
    LightUp,
    LightGrid,
    LightTrellis,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fill {
    pub pattern: PatternType,
    /// Pattern foreground (the solid colour for `Solid`).
    #[serde(default, skip_serializing_if = "Color::is_auto")]
    pub fg: Color,
    #[serde(default, skip_serializing_if = "Color::is_auto")]
    pub bg: Color,
}

impl Fill {
    pub fn solid(c: Color) -> Fill {
        Fill { pattern: PatternType::Solid, fg: c, bg: Color::Auto }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BorderStyle {
    #[default]
    None,
    Thin,
    Medium,
    Thick,
    Dashed,
    Dotted,
    Double,
    Hair,
    MediumDashed,
    DashDot,
    MediumDashDot,
    DashDotDot,
    MediumDashDotDot,
    SlantDashDot,
}

impl BorderStyle {
    pub fn width(&self) -> f32 {
        match self {
            BorderStyle::None => 0.0,
            BorderStyle::Hair | BorderStyle::Thin | BorderStyle::Dashed | BorderStyle::Dotted | BorderStyle::DashDot | BorderStyle::DashDotDot => 1.0,
            BorderStyle::Medium
            | BorderStyle::MediumDashed
            | BorderStyle::MediumDashDot
            | BorderStyle::MediumDashDotDot
            | BorderStyle::SlantDashDot => 2.0,
            BorderStyle::Thick | BorderStyle::Double => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BorderLine {
    pub style: BorderStyle,
    #[serde(default, skip_serializing_if = "Color::is_auto")]
    pub color: Color,
}

impl BorderLine {
    pub fn thin() -> BorderLine {
        BorderLine { style: BorderStyle::Thin, color: Color::Auto }
    }
    pub fn is_none(&self) -> bool {
        self.style == BorderStyle::None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Borders {
    pub left: BorderLine,
    pub right: BorderLine,
    pub top: BorderLine,
    pub bottom: BorderLine,
    #[serde(rename = "diagonalDown")]
    pub diag_down: BorderLine,
    #[serde(rename = "diagonalUp")]
    pub diag_up: BorderLine,
    /// Lines between the columns and between the rows of a range (`vertical`, `horizontal`),
    /// which table and pivot table styles give their parts.
    #[serde(default, skip_serializing_if = "BorderLine::is_none")]
    pub vertical: BorderLine,
    #[serde(default, skip_serializing_if = "BorderLine::is_none")]
    pub horizontal: BorderLine,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HAlign {
    #[default]
    General,
    Left,
    Center,
    Right,
    Fill,
    Justify,
    CenterAcross,
    Distributed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VAlign {
    Top,
    Center,
    #[default]
    Bottom,
    Justify,
    Distributed,
}

/// A cell format's alignment. Written with `rotation` in degrees, -90 to 90, and stacked text
/// (one letter under another) as `textDirection: "stacked"`, not the file's 255.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "AlignmentForm", try_from = "AlignmentForm")]
pub struct Alignment {
    pub h: HAlign,
    pub v: VAlign,
    pub wrap: bool,
    pub shrink: bool,
    pub indent: u8,
    /// Degrees -90..=90, or [`Alignment::STACKED`] for vertical stacked text (the file's code).
    pub rotation: i16,
}

impl Alignment {
    /// The rotation the file writes for stacked text.
    pub const STACKED: i16 = 255;
}

/// The JSON form of an [`Alignment`].
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AlignmentForm {
    horizontal: HAlign,
    vertical: VAlign,
    wrap: bool,
    shrink: bool,
    indent: u8,
    rotation: i16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text_direction: Option<TextDirection>,
}

/// How a cell's text runs, besides its rotation: `stacked`, one letter under another.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum TextDirection {
    Stacked,
}

impl From<Alignment> for AlignmentForm {
    fn from(a: Alignment) -> Self {
        let stacked = a.rotation == Alignment::STACKED;
        AlignmentForm {
            horizontal: a.h,
            vertical: a.v,
            wrap: a.wrap,
            shrink: a.shrink,
            indent: a.indent,
            rotation: if stacked { 0 } else { a.rotation },
            text_direction: stacked.then_some(TextDirection::Stacked),
        }
    }
}

impl TryFrom<AlignmentForm> for Alignment {
    type Error = String;
    fn try_from(f: AlignmentForm) -> Result<Self, String> {
        let rotation = match f.text_direction {
            Some(TextDirection::Stacked) => Alignment::STACKED,
            None if (-90..=90).contains(&f.rotation) => f.rotation,
            None => return Err(format!("`rotation` is degrees from -90 to 90, got {} (stacked text is `textDirection: \"stacked\"`)", f.rotation)),
        };
        Ok(Alignment { h: f.horizontal, v: f.vertical, wrap: f.wrap, shrink: f.shrink, indent: f.indent, rotation })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Protection {
    pub locked: bool,
    pub hidden: bool,
}

impl Default for Protection {
    fn default() -> Self {
        Protection { locked: true, hidden: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Style {
    pub font: Font,
    pub fill: Fill,
    pub borders: Borders,
    pub align: Alignment,
    /// Number format code; "General" by default.
    #[serde(rename = "numberFormat")]
    pub num_fmt: NumFmt,
    pub protection: Protection,
    /// A cell control: the cell's TRUE or FALSE shows as a checkbox (Insert › Checkbox,
    /// 复选框). It belongs to the cell's content rather than its look: Clear Formats, the
    /// format painter and Paste Special › Formats leave it where it is, and it never spreads to
    /// inserted lines or to cells merged away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checkbox: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NumFmt(pub Arc<str>);

impl Default for NumFmt {
    fn default() -> Self {
        NumFmt(Arc::from("General"))
    }
}

impl NumFmt {
    pub fn new(s: &str) -> NumFmt {
        NumFmt(Arc::from(s))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Interned styles. Index 0 is the default (Normal) style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleTable {
    styles: Vec<Style>,
    #[serde(skip)]
    index: HashMap<Style, StyleId>,
}

impl Default for StyleTable {
    fn default() -> Self {
        let d = Style::default();
        let mut index = HashMap::new();
        index.insert(d.clone(), StyleId::DEFAULT);
        StyleTable { styles: vec![d], index }
    }
}

impl StyleTable {
    pub fn get(&self, id: StyleId) -> &Style {
        self.styles.get(id.0 as usize).or_else(|| self.styles.first()).unwrap_or(&DEFAULT_STYLE)
    }
    pub fn intern(&mut self, s: Style) -> StyleId {
        if self.index.is_empty() && !self.styles.is_empty() {
            self.rebuild_index();
        }
        if let Some(id) = self.index.get(&s) {
            return *id;
        }
        let id = StyleId(self.styles.len() as u32);
        self.index.insert(s.clone(), id);
        self.styles.push(s);
        id
    }
    /// The style `id` changed by `f`, interned.
    pub fn derive(&mut self, id: StyleId, f: impl FnOnce(&mut Style)) -> StyleId {
        let mut s = self.get(id).clone();
        f(&mut s);
        self.intern(s)
    }
    /// `id` with its checkbox set as `on` (the same id when it already is).
    pub fn with_checkbox(&mut self, id: StyleId, on: bool) -> StyleId {
        if self.get(id).checkbox == on { id } else { self.derive(id, |s| s.checkbox = on) }
    }
    /// `to` carrying `from`'s checkbox: a format put on a cell leaves its checkbox as it was.
    pub fn keep_checkbox(&mut self, from: StyleId, to: StyleId) -> StyleId {
        let on = self.get(from).checkbox;
        self.with_checkbox(to, on)
    }
    pub fn len(&self) -> usize {
        self.styles.len()
    }
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (StyleId, &Style)> {
        self.styles.iter().enumerate().map(|(i, s)| (StyleId(i as u32), s))
    }
    /// Makes `style` the default (Normal) style, id 0: a file's own Normal style. Cells without a
    /// style of their own (and new cells) take it.
    pub fn set_default(&mut self, style: Style) {
        match self.styles.first_mut() {
            Some(first) => *first = style,
            None => self.styles.push(style),
        }
        self.rebuild_index();
    }
    pub fn rebuild_index(&mut self) {
        // The first of equal styles keeps its id (the default's is 0).
        self.index = self.styles.iter().enumerate().rev().map(|(i, s)| (s.clone(), StyleId(i as u32))).collect();
    }
}

static DEFAULT_STYLE: std::sync::LazyLock<Style> = std::sync::LazyLock::new(Style::default);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interning() {
        let mut t = StyleTable::default();
        let bold = t.derive(StyleId::DEFAULT, |s| s.font.bold = true);
        assert_ne!(bold, StyleId::DEFAULT);
        // A file's own Normal style: id 0, and the style it replaced is a style like any other.
        let mut file = t.clone();
        let normal = Style { font: Font { name: "Arial".into(), ..Font::default() }, ..Style::default() };
        file.set_default(normal.clone());
        assert_eq!(file.get(StyleId::DEFAULT), &normal);
        assert_eq!(file.intern(normal.clone()), StyleId::DEFAULT);
        assert_eq!(file.intern(Style::default()), StyleId(2));
        assert_eq!(file.derive(StyleId::DEFAULT, |s| s.font.bold = true), StyleId(3));
        assert_eq!(t.derive(StyleId::DEFAULT, |s| s.font.bold = true), bold);
        assert_eq!(t.derive(bold, |s| s.font.bold = false), StyleId::DEFAULT);
        assert_eq!(t.len(), 2);
        assert!(!t.get(StyleId(999)).font.bold);
    }

    #[test]
    fn colors() {
        let th = Theme::default();
        assert_eq!(Color::from_hex("#FF0000").unwrap().resolve(&th), Some([255, 0, 0]));
        assert_eq!(Color::from_hex("FF00FF00").unwrap().resolve(&th), Some([0, 255, 0]));
        assert_eq!(Color::Theme(0, -500).resolve(&th), Some([128, 128, 128]));
        assert_eq!(Color::Theme(1, 500).resolve(&th), Some([128, 128, 128]));
        assert_eq!(Color::Auto.resolve(&th), None);
    }
}
