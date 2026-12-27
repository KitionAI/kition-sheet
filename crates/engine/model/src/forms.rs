//! How the model's values are written as JSON (the stored form of a `.ksheet`'s content and of the
//! KDM state, and what commands answer): member names in lower camel case, a word of a fixed set in
//! lower camel case, a value of several shapes an object with a `kind`, nothing unset written as
//! `null` (KitModel M28), and lengths in points, ratios as fractions (M29).
//!
//! The engine keeps some values in its own units (lengths in pixels at 96 dpi, margins in inches,
//! a scale in percent, a window in twips); the modules here
//! convert them where they are written and read, exactly: a value read back is the value written.
//! The spreadsheet's own units stay as they are: row heights and column widths are lengths (in
//! points), cell indents are levels, a cell's text rotation is the format's degrees (stacked text
//! is a text direction, not the file's 255).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::features::{CfValueKind, FilterCriterion};
use crate::style::Color;

/// Points per pixel (96 dpi).
const PT_PER_PX: f64 = 0.75;

/// A length the engine keeps in pixels at 96 dpi, as points. Exact both ways: a pixel value is
/// an `f32`, and three quarters of it is an `f64` without rounding.
pub fn px_to_pt(px: f32) -> f64 {
    f64::from(px) * PT_PER_PX
}

/// The pixels a length in points is (the inverse of [`px_to_pt`]).
pub fn pt_to_px(pt: f64) -> f32 {
    (pt / PT_PER_PX) as f32
}

/// A place or a size of an object on a sheet (pixels), as points: with four decimals (finer than
/// the file's grid, a 12,700th of a point) where that is the same `f32`, else as [`px_to_pt`].
/// 100 points are 133.33333 pixels, an `f32` whose exact three quarters is 99.99999618530273; what
/// a command was given reads back as that number, and as the same pixels.
pub fn object_pt(px: f32) -> f64 {
    let exact = px_to_pt(px);
    let short = (exact * 1e4).round() / 1e4;
    if pt_to_px(short) == px { short } else { exact }
}

/// A place or a size of an object (`f32` pixels) written as points ([`object_pt`]).
pub(crate) mod object_px_pt {
    use super::*;

    pub use super::px_pt::deserialize;

    pub fn serialize<S: Serializer>(px: &f32, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(object_pt(*px))
    }
}

/// A pixel length (`f32`) written as points.
pub mod px_pt {
    use super::*;

    pub fn serialize<S: Serializer>(px: &f32, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(px_to_pt(*px))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
        f64::deserialize(d).map(pt_to_px)
    }
}

/// An optional pixel length written as points (with `skip_serializing_if = "Option::is_none"`
/// and `default`).
pub mod opt_px_pt {
    use super::*;

    pub fn serialize<S: Serializer>(px: &Option<f32>, s: S) -> Result<S::Ok, S::Error> {
        match px {
            Some(px) => s.serialize_some(&px_to_pt(*px)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
        Option::<f64>::deserialize(d).map(|pt| pt.map(pt_to_px))
    }
}

/// Page margins the engine keeps in inches, written as points (`[left, right, top, bottom,
/// header, footer]`) on the grid of whole EMU (M29): an `f32` inch is not an exact decimal
/// (0.7 is 0.699999988…), so its points are rounded to what a file holds (50.4, not
/// 50.399999141693115); read back, they are the same `f32`.
pub mod inch_pt {
    use super::*;
    use crate::stored::quant;

    pub fn serialize<S: Serializer>(inches: &[f32; 6], s: S) -> Result<S::Ok, S::Error> {
        inches.map(|i| quant::length(f64::from(i) * 72.0)).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[f32; 6], D::Error> {
        <[f64; 6]>::deserialize(d).map(|pt| pt.map(|p| (p / 72.0) as f32))
    }
}

/// A scale the engine keeps in percent (`100`), written as a fraction (`1`).
pub mod percent_fraction {
    use super::*;

    pub fn serialize<S: Serializer>(percent: &u16, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(f64::from(*percent) / 100.0)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
        f64::deserialize(d).map(|f| (f * 100.0).round().clamp(0.0, f64::from(u16::MAX)) as u16)
    }
}

/// A number that is a count or a ratio (a top/bottom rule's or a top filter's `count`): a whole number is written
/// as an integer (`10`), any other as a fraction (`0.25`); either reads back as the same value.
pub(crate) mod count_or_ratio {
    use super::*;

    pub fn serialize<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
        if v.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(v) { s.serialize_u64(*v as u64) } else { s.serialize_f64(*v) }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        f64::deserialize(d)
    }
}

/// A cell-value rule's operand, which the engine keeps as formula text (`5`, `"abc"`, `$B$1`),
/// written as it is typed into a cell (`5`, `abc`, `=$B$1`): what `conditionalFormat.apply`
/// takes reads back unchanged. A text that would type as a number or a formula keeps its quotes
/// behind `=` (`="5"`).
pub mod operand {
    use super::*;

    /// The formula text a typed operand stands for: a number or `=formula` as it is (without the
    /// `=`), any other text quoted.
    pub fn formula(input: &str) -> String {
        if kition_sheet_core::parse::parse_number_text(input).is_some() || input.starts_with('=') {
            input.trim_start_matches('=').to_string()
        } else {
            format!("\"{}\"", input.replace('"', "\"\""))
        }
    }

    /// The typed form of an operand's formula text (the inverse of [`formula`]).
    pub fn input(formula: &str) -> String {
        if kition_sheet_core::parse::parse_number_text(formula).is_some() {
            return formula.to_string();
        }
        let literal = formula
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .filter(|inner| !inner.replace("\"\"", "").contains('"'))
            .map(|inner| inner.replace("\"\"", "\""));
        match literal {
            Some(text) if kition_sheet_core::parse::parse_number_text(&text).is_none() && !text.starts_with('=') => text,
            _ => format!("={formula}"),
        }
    }

    pub fn serialize<S: Serializer>(v: &str, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&input(v))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        String::deserialize(d).map(|v| formula(&v))
    }
}

/// An optional [`operand`] (with `skip_serializing_if = "Option::is_none"` and `default`).
pub mod opt_operand {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => s.serialize_some(&operand::input(v)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
        Option::<String>::deserialize(d).map(|v| v.map(|v| operand::formula(&v)))
    }
}

/// An optional share the engine keeps in thousandths (`600`), written as a fraction (`0.6`).
pub mod opt_per_mille_fraction {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<u32>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => s.serialize_some(&(f64::from(*v) / 1000.0)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
        Option::<f64>::deserialize(d).map(|f| f.map(|f| (f * 1000.0).round().clamp(0.0, f64::from(u32::MAX)) as u32))
    }
}

/// An optional length the engine keeps in twips (1/20 point), written as points.
pub mod opt_twips_pt_i32 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<i32>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => s.serialize_some(&(f64::from(*v) / 20.0)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i32>, D::Error> {
        Option::<f64>::deserialize(d).map(|f| f.map(|f| (f * 20.0).round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32))
    }
}

/// An optional length the engine keeps in twips (1/20 point), written as points.
pub mod opt_twips_pt_u32 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<u32>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => s.serialize_some(&(f64::from(*v) / 20.0)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
        Option::<f64>::deserialize(d).map(|f| f.map(|f| (f * 20.0).round().clamp(0.0, f64::from(u32::MAX)) as u32))
    }
}

/// A word of a file format's fixed set kept as the file wrote it (`Checkbox`, `GBox`), written in
/// lower camel case (`checkbox`; `groupBox` for `GBox`) and read back with its first letter as the file had it
/// (upper case).
pub mod file_word {
    use super::*;

    fn lower_first(s: &str) -> String {
        let mut chars = s.chars();
        chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
    }

    fn upper_first(s: &str) -> String {
        let mut chars = s.chars();
        chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
    }

    /// The file's abbreviated words and the whole words written for them.
    const WHOLE: &[(&str, &str)] = &[("GBox", "groupBox")];

    pub fn serialize<S: Serializer>(word: &str, s: S) -> Result<S::Ok, S::Error> {
        match WHOLE.iter().find(|(file, _)| *file == word) {
            Some((_, whole)) => s.serialize_str(whole),
            None => s.serialize_str(&lower_first(word)),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        let word = String::deserialize(d)?;
        Ok(match WHOLE.iter().find(|(_, whole)| *whole == word) {
            Some((file, _)) => (*file).to_owned(),
            None => upper_first(&word),
        })
    }
}

// ---------------------------------------------------------------- the model's own forms

/// A ratio (0 to 1) as the percent the model and the file keep, without the binary noise of the
/// division it came from (0.07 is 7, not 7.000000000000001).
fn percent_of(ratio: f64) -> f64 {
    let percent = ratio * 100.0;
    let tidy = (percent * 1e9).round() / 1e9;
    if tidy.is_finite() { tidy } else { percent }
}

/// The JSON form of a [`CfValueKind`]: a percent or percentile as a ratio, 0 to 1.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum CfValueForm {
    Min,
    Max,
    Number { value: f64 },
    Percent { value: f64 },
    Percentile { value: f64 },
    Formula { value: String },
}

impl From<CfValueKind> for CfValueForm {
    fn from(k: CfValueKind) -> Self {
        match k {
            CfValueKind::Min => CfValueForm::Min,
            CfValueKind::Max => CfValueForm::Max,
            CfValueKind::Number(value) => CfValueForm::Number { value },
            CfValueKind::Percent(value) => CfValueForm::Percent { value: value / 100.0 },
            CfValueKind::Percentile(value) => CfValueForm::Percentile { value: value / 100.0 },
            CfValueKind::Formula(value) => CfValueForm::Formula { value },
        }
    }
}

impl From<CfValueForm> for CfValueKind {
    fn from(f: CfValueForm) -> Self {
        match f {
            CfValueForm::Min => CfValueKind::Min,
            CfValueForm::Max => CfValueKind::Max,
            CfValueForm::Number { value } => CfValueKind::Number(value),
            CfValueForm::Percent { value } => CfValueKind::Percent(percent_of(value)),
            CfValueForm::Percentile { value } => CfValueKind::Percentile(percent_of(value)),
            CfValueForm::Formula { value } => CfValueKind::Formula(value),
        }
    }
}

/// A colour scale's stops, written `[{"threshold", "color"}]`.
pub(crate) mod scale_stops {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::features::CfValueKind;
    use crate::style::Color;

    #[derive(Serialize)]
    struct StopRef<'a> {
        threshold: &'a CfValueKind,
        #[serde(skip_serializing_if = "is_auto")]
        color: &'a Color,
    }

    fn is_auto(c: &&Color) -> bool {
        c.is_auto()
    }

    #[derive(Deserialize)]
    struct Stop {
        threshold: CfValueKind,
        #[serde(default, skip_serializing_if = "Color::is_auto")]
        color: Color,
    }

    pub fn serialize<S: Serializer>(stops: &[(CfValueKind, Color)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(stops.iter().map(|(threshold, color)| StopRef { threshold, color }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(CfValueKind, Color)>, D::Error> {
        Ok(Vec::<Stop>::deserialize(d)?.into_iter().map(|stop| (stop.threshold, stop.color)).collect())
    }
}

/// A threaded comment's replies, written `[{"author", "text"}]`.
pub(crate) mod comment_replies {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize)]
    struct ReplyRef<'a> {
        author: &'a str,
        text: &'a str,
    }

    #[derive(Deserialize)]
    struct Reply {
        author: String,
        text: String,
    }

    pub fn serialize<S: Serializer>(replies: &[(String, String)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(replies.iter().map(|(author, text)| ReplyRef { author, text }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, String)>, D::Error> {
        Ok(Vec::<Reply>::deserialize(d)?.into_iter().map(|r| (r.author, r.text)).collect())
    }
}

/// A filter's criteria by column offset, written `[{"column", "criterion"}]`.
pub(crate) mod column_criteria {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::features::FilterCriterion;

    #[derive(Serialize)]
    struct ColumnRef<'a> {
        column: u32,
        criterion: &'a FilterCriterion,
    }

    #[derive(Deserialize)]
    struct Column {
        column: u32,
        criterion: FilterCriterion,
    }

    pub fn serialize<S: Serializer>(criteria: &[(u32, FilterCriterion)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(criteria.iter().map(|(column, criterion)| ColumnRef { column: *column, criterion }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(u32, FilterCriterion)>, D::Error> {
        Ok(Vec::<Column>::deserialize(d)?.into_iter().map(|c| (c.column, c.criterion)).collect())
    }
}

/// A form control's corner: the cell it is in and its offset in that cell (pixels at 96 dpi),
/// written `{"cell", "dx", "dy"}` in points.
pub(crate) mod control_corner {
    use kition_sheet_core::CellRef;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Corner {
        cell: CellRef,
        #[serde(with = "crate::forms::object_px_pt")]
        dx: f32,
        #[serde(with = "crate::forms::object_px_pt")]
        dy: f32,
    }

    pub fn serialize<S: Serializer>(corner: &(CellRef, f32, f32), s: S) -> Result<S::Ok, S::Error> {
        let (cell, dx, dy) = *corner;
        Corner { cell, dx, dy }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<(CellRef, f32, f32), D::Error> {
        let c = Corner::deserialize(d)?;
        Ok((c.cell, c.dx, c.dy))
    }
}

/// The JSON form of an [`Anchor`](crate::Anchor): the cell the object starts in with its offset
/// there (`from`), its size and how it follows the cells, lengths in points.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnchorForm {
    #[serde(with = "control_corner")]
    from: (kition_sheet_core::CellRef, f32, f32),
    #[serde(with = "object_px_pt")]
    width: f32,
    #[serde(with = "object_px_pt")]
    height: f32,
    #[serde(default)]
    mode: crate::AnchorMode,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    one_cell: bool,
}

impl From<crate::Anchor> for AnchorForm {
    fn from(a: crate::Anchor) -> AnchorForm {
        AnchorForm { from: (a.cell, a.dx, a.dy), width: a.width, height: a.height, mode: a.mode, one_cell: a.one_cell }
    }
}

impl From<AnchorForm> for crate::Anchor {
    fn from(f: AnchorForm) -> crate::Anchor {
        crate::Anchor { cell: f.from.0, dx: f.from.1, dy: f.from.2, width: f.width, height: f.height, mode: f.mode, one_cell: f.one_cell }
    }
}

/// The JSON form of a [`FilterCriterion`].
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum CriterionForm {
    Values {
        values: Vec<String>,
        #[serde(default)]
        blanks: bool,
    },
    Custom {
        #[serde(rename = "operator")]
        op: String,
        value: String,
        #[serde(default, rename = "secondOperator", skip_serializing_if = "Option::is_none")]
        op2: Option<String>,
        #[serde(default, rename = "secondValue", skip_serializing_if = "Option::is_none")]
        value2: Option<String>,
        and: bool,
    },
    Top {
        bottom: bool,
        percent: bool,
        #[serde(with = "count_or_ratio")]
        count: f64,
    },
    Average {
        above: bool,
    },
    FillColor {
        #[serde(default, skip_serializing_if = "Color::is_auto")]
        color: Color,
    },
    FontColor {
        #[serde(default, skip_serializing_if = "Color::is_auto")]
        color: Color,
    },
    Dates {
        dates: Vec<crate::filter_dates::DateSpan>,
        #[serde(default)]
        values: Vec<String>,
        #[serde(default)]
        blanks: bool,
    },
    TimePeriod {
        period: crate::filter_dates::DatePeriod,
    },
}

impl From<FilterCriterion> for CriterionForm {
    fn from(c: FilterCriterion) -> Self {
        match c {
            FilterCriterion::Values { values, blanks } => CriterionForm::Values { values, blanks },
            FilterCriterion::Custom { a: (op, value), b, and } => {
                let (op2, value2) = match b {
                    Some((op2, value2)) => (Some(op2), Some(value2)),
                    None => (None, None),
                };
                CriterionForm::Custom { op, value, op2, value2, and }
            }
            FilterCriterion::Top10 { bottom, percent, count } => CriterionForm::Top { bottom, percent, count },
            FilterCriterion::AboveAverage(above) => CriterionForm::Average { above },
            FilterCriterion::FillColor(color) => CriterionForm::FillColor { color },
            FilterCriterion::FontColor(color) => CriterionForm::FontColor { color },
            FilterCriterion::Dates { dates, values, blanks } => CriterionForm::Dates { dates, values, blanks },
            FilterCriterion::TimePeriod(period) => CriterionForm::TimePeriod { period },
        }
    }
}

impl From<CriterionForm> for FilterCriterion {
    fn from(f: CriterionForm) -> Self {
        match f {
            CriterionForm::Values { values, blanks } => FilterCriterion::Values { values, blanks },
            CriterionForm::Custom { op, value, op2, value2, and } => {
                FilterCriterion::Custom { a: (op, value), b: op2.map(|op2| (op2, value2.unwrap_or_default())), and }
            }
            CriterionForm::Top { bottom, percent, count } => FilterCriterion::Top10 { bottom, percent, count },
            CriterionForm::Average { above } => FilterCriterion::AboveAverage(above),
            CriterionForm::FillColor { color } => FilterCriterion::FillColor(color),
            CriterionForm::FontColor { color } => FilterCriterion::FontColor(color),
            CriterionForm::Dates { dates, values, blanks } => FilterCriterion::Dates { dates, values, blanks },
            CriterionForm::TimePeriod { period } => FilterCriterion::TimePeriod(period),
        }
    }
}

/// A workbook's named cell styles, written `[{"name", "style"}]` (the `cellStyles` register).
pub mod named_styles {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::style::Style;

    #[derive(Serialize)]
    struct NamedRef<'a> {
        name: &'a str,
        style: &'a Style,
    }

    #[derive(Deserialize)]
    struct Named {
        name: String,
        style: Style,
    }

    pub fn serialize<S: Serializer>(styles: &[(String, Style)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(styles.iter().map(|(name, style)| NamedRef { name, style }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, Style)>, D::Error> {
        Ok(Vec::<Named>::deserialize(d)?.into_iter().map(|n| (n.name, n.style)).collect())
    }
}

/// Colours kept as `0xRRGGBB`, written as the shared type's `"#RRGGBB"`.
pub mod rgb_list {
    use crate::stored::Rgb;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(colors: &[u32], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(colors.iter().map(|v| Rgb((v >> 16) as u8, (v >> 8) as u8, *v as u8)))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u32>, D::Error> {
        Ok(Vec::<Rgb>::deserialize(d)?.into_iter().map(|c| (u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2)).collect())
    }
}

/// Whether a crop cuts nothing.
pub fn is_no_crop(crop: &crate::stored::Crop) -> bool {
    *crop == crate::stored::NO_CROP
}

/// Run colours (a palette's recently used ones) as the shared colour, with the file's own
/// spelling kept beside it only when the shared colour does not give it back:
/// `[{"color": {"rgb": "#C00000"}}, {"color": …, "kept": {"indexed": 10}}]`.
pub mod recent_colors {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::rich::RunColor;
    use crate::style::Color;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Entry {
        color: Color,
    }

    pub fn serialize<S: Serializer>(colors: &[RunColor], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(colors.iter().filter_map(RunColor::shared).map(|color| Entry { color }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<RunColor>, D::Error> {
        Ok(Vec::<Entry>::deserialize(d)?.into_iter().map(|e| RunColor::from_shared(e.color)).collect())
    }
}
