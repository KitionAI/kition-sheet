//! A rich text cell's runs as marks on its `Cell`'s `text` field (plan K5).
//!
//! Each property a run sets is one mark key (schema `Cell.text.marks`), so two people formatting
//! different properties or different characters of one cell both keep theirs. The marks are the
//! shared run marks (`kition_office_core::stored::RUN_MARKS`), under the same names and values:
//! `bold`, `italic` (booleans), `strikethrough` (`single`, `none`), `underline` (one word: `none`,
//! `single`, `double`, and a cell's accounting underlines `singleAccounting` and
//! `doubleAccounting`, under the whole cell), `baseline` (0.3 superscript, -0.25 subscript, 0 on
//! the baseline), `fontFamily` (the face name), `fontSize` (points), `themeFont` (`major`,
//! `minor`) and `color` (the shared office colour: `{"rgb": "#C00000"}`, a theme slot with
//! `luminanceMultiply`/`luminanceOffset`, or `{"auto": true}`). The spreadsheet's own, which a
//! drawing's text has no equivalent of: `fontClass` (the font's class) and `charset` (numbers),
//! and `extra` for the rest (`{outline?, shadow?, condense?, extend?}`). Every key expands
//! `after`: typing at the end of a run continues it, as typing at a caret does.

use std::collections::BTreeMap;

use kition_kit::session::TextRun as Marked;
use kition_sheet_model::{Cell, Color, RichText, RunColor, RunFont, TextRun, Underline, VertAlign};

/// A cell's underlines as the one `underline` mark's words.
const UNDERLINES: [(Underline, &str); 5] = [
    (Underline::None, "none"),
    (Underline::Single, "single"),
    (Underline::Double, "double"),
    (Underline::SingleAccounting, "singleAccounting"),
    (Underline::DoubleAccounting, "doubleAccounting"),
];
use serde_json::{Map, Value, json};

/// The marks a run's font sets.
pub(crate) fn font_marks(f: &RunFont) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    let mut put = |key: &str, v: Option<Value>| {
        if let Some(v) = v {
            out.insert(key.to_owned(), v);
        }
    };
    put("bold", f.bold.map(Value::Bool));
    put("italic", f.italic.map(Value::Bool));
    put("strikethrough", f.strike.map(|s| json!(if s { "single" } else { "none" })));
    put("underline", f.underline.and_then(|u| UNDERLINES.iter().find(|(x, _)| *x == u)).map(|(_, word)| json!(word)));
    put("fontFamily", f.name.clone().map(Value::String));
    put("fontSize", f.size.filter(|s| s.is_finite()).map(|s| json!(s)));
    put("color", f.color.as_ref().and_then(RunColor::shared).and_then(|c| serde_json::to_value(c).ok()));
    put("baseline", f.vert.map(|v| json!(v.ratio())));
    put("fontClass", f.family.map(|v| json!(v)));
    put("charset", f.charset.map(|v| json!(v)));
    put("themeFont", f.scheme.clone().map(Value::String));
    let mut extra = Map::new();
    for (key, v) in [("outline", f.outline), ("shadow", f.shadow), ("condense", f.condense), ("extend", f.extend)] {
        if let Some(v) = v {
            extra.insert(key.to_owned(), Value::Bool(v));
        }
    }
    if !extra.is_empty() {
        out.insert("extra".to_owned(), Value::Object(extra));
    }
    out
}

/// The font a run's marks set; a mark whose value this version cannot read is left out.
pub(crate) fn marks_font(marks: &BTreeMap<String, Value>) -> RunFont {
    let flag = |key: &str| marks.get(key).and_then(Value::as_bool);
    let string = |key: &str| marks.get(key).and_then(Value::as_str).map(str::to_owned);
    let number = |key: &str| marks.get(key).and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok());
    let extra = |key: &str| marks.get("extra").and_then(|e| e.get(key)).and_then(Value::as_bool);
    RunFont {
        name: string("fontFamily"),
        size: marks.get("fontSize").and_then(Value::as_f64).filter(|s| s.is_finite()),
        bold: flag("bold"),
        italic: flag("italic"),
        underline: underline_of(marks),
        strike: marks.get("strikethrough").and_then(Value::as_str).and_then(|s| match s {
            "none" => Some(false),
            "single" | "double" => Some(true),
            _ => None,
        }),
        color: marks.get("color").and_then(|v| serde_json::from_value::<Color>(v.clone()).ok()).map(RunColor::from_shared),
        vert: marks.get("baseline").and_then(Value::as_f64).and_then(|b| VertAlign::of_ratio(b).ok()),
        family: number("fontClass"),
        charset: number("charset"),
        scheme: string("themeFont").filter(|w| w == "major" || w == "minor"),
        outline: extra("outline"),
        shadow: extra("shadow"),
        condense: extra("condense"),
        extend: extra("extend"),
    }
}

/// A run's underline from its `underline` mark, one of a cell's words.
fn underline_of(marks: &BTreeMap<String, Value>) -> Option<Underline> {
    let word = marks.get("underline").and_then(Value::as_str)?;
    UNDERLINES.iter().find(|(_, w)| *w == word).map(|(u, _)| *u)
}

/// A cell's runs as marked runs: empty unless it is a rich text cell ([`Cell::runs`]).
pub(crate) fn cell_runs(cell: Option<&Cell>) -> Vec<Marked> {
    let Some(rich) = cell.and_then(Cell::runs) else { return Vec::new() };
    rich.runs.iter().map(|r| Marked { insert: r.text.clone(), attributes: font_marks(&r.font) }).collect()
}

/// A text field's marked runs as rich text (`None`: no run sets anything this version reads).
pub(crate) fn rich_of(runs: &[Marked]) -> Option<RichText> {
    if runs.iter().all(|r| r.attributes.is_empty()) {
        return None;
    }
    RichText::new(runs.iter().map(|r| TextRun::new(r.insert.clone(), marks_font(&r.attributes))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_property_is_a_mark_and_reads_back() {
        let f = RunFont {
            name: Some("Cambria".into()),
            size: Some(10.5),
            bold: Some(true),
            italic: Some(false),
            underline: Some(Underline::DoubleAccounting),
            strike: Some(true),
            color: Some(RunColor { theme: Some(4), tint: Some(-0.25), ..RunColor::default() }),
            vert: Some(VertAlign::Subscript),
            family: Some(2),
            charset: Some(134),
            scheme: Some("minor".into()),
            outline: Some(true),
            shadow: Some(false),
            condense: None,
            extend: Some(true),
        };
        let marks = font_marks(&f);
        assert_eq!(marks.len(), 12, "{marks:?}");
        // The shared marks' names and values: one underline word, a ratio for raised or lowered
        // text, the theme font by name.
        assert_eq!(
            (marks.get("underline"), marks.get("strikethrough"), marks.get("baseline"), marks.get("themeFont")),
            (Some(&json!("doubleAccounting")), Some(&json!("single")), Some(&json!(-0.25)), Some(&json!("minor")))
        );
        // The shared colour only: no second spelling beside it.
        assert_eq!(marks.get("color"), Some(&json!({ "theme": "accent1", "mods": [{ "kind": "luminanceMultiply", "amount": 0.75 }] })));
        for removed in ["underlineStyle", "underlineAccounting", "colorKept", "scheme"] {
            assert!(!marks.contains_key(removed), "{removed}");
        }
        assert_eq!(marks.get("extra"), Some(&json!({ "outline": true, "shadow": false, "extend": true })));
        assert_eq!(marks_font(&marks), f);
        assert!(font_marks(&RunFont::default()).is_empty());
        // Values this version cannot read are left out.
        let odd: BTreeMap<String, Value> =
            [("bold".to_owned(), json!("yes")), ("underline".to_owned(), json!(true)), ("italic".to_owned(), json!(true))].into_iter().collect();
        assert_eq!(marks_font(&odd), RunFont { italic: Some(true), ..RunFont::default() });
    }

    #[test]
    fn a_run_colour_is_the_shared_colour() {
        let red = RunFont { color: Some(RunColor { rgb: Some("FFC00000".into()), ..RunColor::default() }), ..RunFont::default() };
        let marks = font_marks(&red);
        assert_eq!(marks.get("color"), Some(&json!({ "rgb": "#C00000" })));
        assert_eq!(marks_font(&marks), red);
        // A legacy palette index is stored as the colour it is, and reads back as that colour.
        let indexed = font_marks(&RunFont { color: Some(RunColor { indexed: Some(10), ..RunColor::default() }), ..RunFont::default() });
        assert_eq!(indexed.get("color"), Some(&json!({ "rgb": "#FF0000" })), "an index is its legacy palette's colour");
        assert_eq!(marks_font(&indexed).color, Some(RunColor { rgb: Some("FFFF0000".into()), ..RunColor::default() }));
    }
}
