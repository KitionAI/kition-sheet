//! The fonts the editor ships as files beside the engine (engine contract E9c): known before any of
//! them is read, each asked for once text is set in it.

use std::sync::{Mutex, MutexGuard};

use kition_fontbook::kition_fonts::{
    ARIMO_ITALIC_VARIABLE, ARIMO_VARIABLE, CALADEA_BOLD, CALADEA_BOLD_ITALIC, CALADEA_ITALIC, CALADEA_REGULAR, CARLITO_BOLD, CARLITO_BOLD_ITALIC,
    CARLITO_ITALIC, CARLITO_REGULAR, COUSINE_REGULAR, DROID_SANS_FALLBACK_FULL, MA_SHAN_ZHENG_REGULAR, NANUM_GOTHIC_REGULAR, TINOS_BOLD,
    TINOS_ITALIC, TINOS_REGULAR,
};
use kition_fontbook::{Package, PackagedFont};

use crate::truetype;

/// The files of the package's `resources/fonts/` folder (`web/scripts/build-engine.sh` copies them there), in
/// the order they are tried for a character: Chinese, the metric-compatible stand-ins for the common
/// Windows fonts, a Kai face for 楷体, and Korean last.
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
];

static FILES: Mutex<Package> = Mutex::new(Package::new(&[]));

fn files() -> MutexGuard<'static, Package> {
    FILES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Has the fonts for characters the standard ones lack as files of the package, given one by one
/// ([`add_package_font`]), as the editor has them: call it before anything else.
pub fn fonts_from_package() {
    *files() = Package::new(PACKAGE);
    truetype::fonts_from_package(PACKAGE);
}

/// Whether the fonts are files of the package ([`fonts_from_package`]).
pub fn has_package_fonts() -> bool {
    files().fonts().next().is_some()
}

/// Text is set in the font at `at` of [`PACKAGE`]: its file is asked for if it did not come yet.
pub fn want_package_font(at: usize) {
    files().want(at);
}

/// The files of the package text needs that did not come yet.
pub fn wanted_package_fonts() -> Vec<&'static str> {
    files().wanted()
}

/// A file of the package came, or could not be read (`bytes` is empty). Answers its place in
/// [`PACKAGE`] and its bytes, which live as long as the process; `None` for a file that is not in the
/// package or came before.
pub fn add_package_font(file: &str, bytes: Vec<u8>) -> Option<(usize, &'static [u8])> {
    let at = files().settle(file)?;
    let bytes: &'static [u8] = bytes.leak();
    truetype::package_font_came(at, bytes);
    Some((at, bytes))
}
