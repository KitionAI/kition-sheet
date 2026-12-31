//! The font files the engine compiles in, from `assets/fonts/` (each with its licence file there;
//! credited in NOTICE and docs/attribution.md). Statics, not constants, which every use may copy.
//! The grid and a PDF draw a character no other font has with the first of them that has it.

/// Ubuntu Light: the sans face cells and shape text are drawn in when no other face is chosen.
pub static UBUNTU_LIGHT: &[u8] = include_bytes!("../../../../assets/fonts/Ubuntu-Light.ttf");

/// Hack Regular: the monospace face.
pub static HACK_REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/Hack-Regular.ttf");

/// Noto Emoji (black and white): a symbol face tried last for characters no other face has.
pub static NOTO_EMOJI_REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/NotoEmoji-Regular.ttf");

/// emoji-icon-font: icon symbols, tried after Noto Emoji.
pub static EMOJI_ICON: &[u8] = include_bytes!("../../../../assets/fonts/emoji-icon-font.ttf");
