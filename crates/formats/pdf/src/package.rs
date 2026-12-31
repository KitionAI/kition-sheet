//! The fonts the kit brings as files (engine contract E9c; `fonts/<group>/<file>` in
//! `resources.lock.json`): known before any of them is read, each asked for once text is set in it.

use std::sync::{Arc, Mutex, MutexGuard};

use kition_fontbook::interim::InterimText;
use kition_fontbook::kition_fonts::{
    ARIMO_ITALIC_VARIABLE, ARIMO_VARIABLE, BIZUDP_GOTHIC_REGULAR, CALADEA_BOLD, CALADEA_BOLD_ITALIC, CALADEA_ITALIC, CALADEA_REGULAR, CARLITO_BOLD,
    CARLITO_BOLD_ITALIC, CARLITO_ITALIC, CARLITO_REGULAR, COUSINE_REGULAR, DROID_SANS_FALLBACK_FULL, MA_SHAN_ZHENG_REGULAR, NANUM_GOTHIC_REGULAR,
    NOTO_SANS_ARABIC_VARIABLE, NOTO_SANS_DEVANAGARI_VARIABLE, NOTO_SANS_MATH_REGULAR, NOTO_SANS_SYMBOLS_VARIABLE, NOTO_SANS_SYMBOLS2_REGULAR,
    NOTO_SANS_THAI_VARIABLE, TINOS_BOLD, TINOS_ITALIC, TINOS_REGULAR,
};
use kition_fontbook::{Package, PackagedFont};

use crate::truetype;

/// The files of the groups `kit.json` names, in the order they are tried for a character: Chinese, the
/// metric-compatible stand-ins for the common Windows fonts, a Kai face for 楷体, Korean, the numbers
/// in signs that Chinese text has (Ⅱ, ⑵, ⒉, ⑯) with BIZ UDPGothic, Arabic, Thai, Devanagari, and other signs
/// last ([`TriedFor`]).
pub static PACKAGE: &[&PackagedFont] = &[
    &DROID_SANS_FALLBACK_FULL,
    &CARLITO_REGULAR,
    &CARLITO_BOLD,
    &CARLITO_ITALIC,
    &CARLITO_BOLD_ITALIC,
    &CALADEA_REGULAR,
    &CALADEA_BOLD,
    &CALADEA_ITALIC,
    &CALADEA_BOLD_ITALIC,
    &ARIMO_VARIABLE,
    &ARIMO_ITALIC_VARIABLE,
    &TINOS_REGULAR,
    &TINOS_BOLD,
    &TINOS_ITALIC,
    &COUSINE_REGULAR,
    &MA_SHAN_ZHENG_REGULAR,
    &NANUM_GOTHIC_REGULAR,
    &BIZUDP_GOTHIC_REGULAR,
    &NOTO_SANS_ARABIC_VARIABLE,
    &NOTO_SANS_THAI_VARIABLE,
    &NOTO_SANS_DEVANAGARI_VARIABLE,
    &NOTO_SANS_MATH_REGULAR,
    &NOTO_SANS_SYMBOLS2_REGULAR,
    &NOTO_SANS_SYMBOLS_VARIABLE,
];

/// Which characters a font draws when the text's own lacks them. The fonts of one script and of signs have
/// Latin letters and digits too, which other fonts draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriedFor {
    /// Every character it has.
    All,
    /// Signs, those of mathematics too, that no face compiled in has; not what is an emoji by itself.
    Signs,
    Thai,
    /// Hindi, Marathi, Nepali, Sanskrit.
    Devanagari,
}

impl TriedFor {
    /// What the font of this family, or of this PostScript name, is tried for.
    pub fn of(name: &str) -> Self {
        let name: String = name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
        match name.strip_prefix("notosans") {
            Some(kind) if kind.starts_with("symbols") || kind.starts_with("math") => Self::Signs,
            Some(kind) if kind.starts_with("thai") => Self::Thai,
            Some(kind) if kind.starts_with("devanagari") => Self::Devanagari,
            _ => Self::All,
        }
    }

    pub fn takes(self, c: char) -> bool {
        let code = u32::from(c);
        match self {
            Self::All => true,
            Self::Signs => (0x2000..=0x1_FFFF).contains(&code) && !kition_fontbook::is_emoji(c),
            Self::Thai => (0xE00..=0xE7F).contains(&code),
            Self::Devanagari => matches!(code, 0x900..=0x97F | 0x1CD0..=0x1CFF | 0xA830..=0xA83F | 0xA8E0..=0xA8FF | 0x1_1B00..=0x1_1B09),
        }
    }
}

static FILES: Mutex<Package> = Mutex::new(Package::new(&[]));

fn files() -> MutexGuard<'static, Package> {
    FILES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Has the fonts for characters the standard ones lack as the files the kit brings, given one by one
/// ([`add_package_font`]), as the editor and the headless program do: call it before anything else.
pub fn fonts_from_package() {
    *files() = Package::new(PACKAGE);
    truetype::fonts_from_package(PACKAGE);
}

/// Whether the fonts are the files the kit brings ([`fonts_from_package`]).
pub fn has_package_fonts() -> bool {
    files().fonts().next().is_some()
}

/// Text is set in the font at `at` of [`PACKAGE`]: its file is asked for if it did not come yet.
pub fn want_package_font(at: usize) {
    files().want(at);
}

/// `text` is set in the font at `at` of [`PACKAGE`] at `weight`: its file is asked for if it did not come
/// yet, and the page draws the characters until it did ([`interim_text`]).
pub fn want_package_text(at: usize, weight: u16, text: impl IntoIterator<Item = char>) {
    files().want_text(at, weight, text);
}

/// The characters set in fonts still to come that the page did not draw yet (engine contract E9c). They are for
/// the grid alone: a PDF is written with the fonts themselves.
pub fn interim_text() -> Vec<InterimText> {
    files().interim_text()
}

/// Takes characters the page drew for `file` at `weight` with a font of its system. Answers the font's place
/// in [`PACKAGE`], or `None` when it took none.
pub fn add_interim_glyphs(file: &str, weight: u16, glyphs: &[i32]) -> Option<usize> {
    files().add_interim(file, weight, glyphs)
}

/// What the page drew for the font at `at` at `weight`, as a font file.
pub fn interim_font(at: usize, weight: u16) -> Option<Arc<Vec<u8>>> {
    files().interim(at, weight)
}

/// The files text needs that did not come yet, each `<group>/<file>`.
pub fn wanted_package_fonts() -> Vec<&'static str> {
    files().wanted()
}

/// A file came, or could not be read (`bytes` is empty). Answers its place in [`PACKAGE`] and its
/// bytes, which live as long as the process; `None` for a file that is not in the list or came before.
pub fn add_package_font(file: &str, bytes: Vec<u8>) -> Option<(usize, &'static [u8])> {
    let at = files().settle(file)?;
    let bytes: &'static [u8] = bytes.leak();
    truetype::package_font_came(at, bytes);
    Some((at, bytes))
}
