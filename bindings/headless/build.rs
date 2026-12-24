//! Optional kition-fonts build input (https://github.com/KitionAI/kition-fonts). With
//! `KITION_FONTS_DIR=<checkout>` (`.cargo/config.toml` sets it to the checkout next to this
//! repository) the program carries Droid Sans Fallback, the face the editor gives the engine for
//! Chinese and Japanese text; unset, it carries none, and such text is reported as missing and
//! exported as `?`. With `KITION_FONTS_REQUIRED` (releases) a build that cannot read the font fails.
//! Only the program carries it: the WebAssembly engine is another crate, and gets its fonts from
//! the editor at run time. It only reads the local checkout: no network.
use std::path::{Path, PathBuf};

const FONT: &str = "fonts/droid-sans-fallback/DroidSansFallbackFull.ttf";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=KITION_FONTS_DIR");
    println!("cargo::rerun-if-env-changed=KITION_FONTS_REQUIRED");
    let required = std::env::var_os("KITION_FONTS_REQUIRED").is_some();
    let font = match std::env::var_os("KITION_FONTS_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from) {
        None if required => Err("KITION_FONTS_DIR is not set".to_string()),
        None => Ok(None),
        Some(dir) => font(&dir).map(Some).map_err(|error| format!("KITION_FONTS_DIR={}: {error}", dir.display())),
    };
    let source = match font {
        Ok(Some(path)) => format!("Some(include_bytes!({:?}))", path.display().to_string()),
        Ok(None) => "None".to_string(),
        Err(error) if required => {
            println!("cargo::error={error}");
            return;
        }
        Err(error) => {
            println!("cargo::warning=building without kition-fonts, so Chinese text shows as boxes: {error}");
            "None".to_string()
        }
    };
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("fallback_font.rs");
    if let Err(error) = std::fs::write(&out, source) {
        println!("cargo::error=writing {}: {error}", out.display());
    }
}

/// Where the font is in the checkout `dir`.
fn font(dir: &Path) -> Result<PathBuf, String> {
    let path = dir.join(FONT).canonicalize().map_err(|error| format!("{FONT}: {error}"))?;
    println!("cargo::rerun-if-changed={}", path.display());
    Ok(path)
}
