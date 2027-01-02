//! The Kition Sheet document model: workbooks, sheets, a copy-on-write cell store, interned
//! styles, defined names, tables, conditional formats, validation, comments, charts and print
//! settings. Pure data; calculation lives in `kition-sheet-calc`.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod b64;
pub mod cell;
mod cellmap;
pub mod chart_words;
pub mod features;
pub mod filter_dates;
pub mod forms;
pub mod identities;
pub mod kept;
pub mod rich;
pub mod shape_text;
mod shared_bytes;
pub mod sheet;
pub mod store;
pub mod structure;
pub mod style;
pub mod units;
pub mod workbook;

pub use cell::{Cell, CellPicture, Formula};
pub use features::*;
pub use filter_dates::{DatePeriod, DateSpan};
pub use identities::{CellIdentity, SheetIdentities, WorkbookIdentities};
pub use kept::{KeptPart, KeptParts, KeptRel, SheetKept};
/// The shared chart description's types a stored chart holds: its type, its legend's place, a
/// main axis's scale.
pub use kition_office_core::chart::{AxisSpec, ChartKind, Grouping, LegendPos};
/// The shared office values a drawing shape holds (fill, line, effects, geometry) and its ink.
pub use kition_office_core::ink::{InkStroke, InkTool};
/// The shared stored values (kition-office-core's `stored`) with the one colour every kit stores
/// (kition-kdm's `color`), under one path.
pub mod stored {
    pub use kition_kdm::color::{Color, ColorBase, ColorMod, Rgb, SchemeSlot, preset_rgb};
    pub use kition_office_core::stored::*;
}
pub use rich::{RichText, RunColor, RunFont, TextRun};
pub use shared_bytes::SharedBytes;
pub use sheet::{DEFAULT_COL_WIDTH, DEFAULT_ROW_HEIGHT, LineIndex, Sheet, Visibility};
pub use store::CellStore;
pub use structure::StructuralEdit;
pub use style::{
    Alignment, BorderLine, BorderStyle, Borders, Color, Fill, Font, HAlign, NumFmt, PatternType, Style, StyleId, StyleTable, Theme, Underline,
    VAlign, VertAlign,
};
pub use workbook::{
    CalcMode, CalcSettings, CellStyleInfo, DefinedName, DocProps, Extensions, FileVersion, Palette, PropValue, StyleParts, TableStyleDef,
    TableStyleElement, TableStyles, Workbook, WorkbookView,
};

/// Font used for new workbooks. Only a name: renderers substitute an available open font
/// (e.g. the metric-compatible Carlito) when it isn't installed.
pub const DEFAULT_FONT: &str = "Calibri";
pub const DEFAULT_FONT_SIZE: f32 = 11.0;
