//! A rich text cell's runs as marks on its `Cell`'s `text` field (plan K5).
//!
//! Each property a run sets is one mark key (schema `Cell.text.marks`), so two people formatting
//! different properties or different characters of one cell both keep theirs. The properties a
//! drawing's text run has too are its shared marks (`kition_office_core::stored::RUN_MARKS`, under
//! the same names and values): `bold`, `italic` (booleans), `strikethrough` (`single`, `none`),
//! `underline` (a boolean) with `underlineStyle` `double` for a double underline, `baseline` (0.3
//! superscript, -0.25 subscript, 0 on the baseline), `fontFamily` (the face name), `fontSize` (points) and
//! `color` (the shared office colour: `{"rgb": "#C00000"}`, a theme slot with `lumMod`/`lumOff`,
//! or `{"auto": true}`). The spreadsheet's own, which a drawing's text has no equivalent of, are
//! the kit's marks: `underlineAccounting` (`true`: the underline is an accounting one, under the
//! whole cell), `colorKept` beside `color` only when the file's own spelling differs from what
//! that colour writes back (a legacy palette index, `FFC00000`, an unrounded tint: `{rgb?, theme?,
//! indexed?, tint?, auto?}` as the file names it), `fontClass` (the font's class) and `charset` (numbers), `scheme`
//! (`major`, `minor`), and `extra` for the rest (`{outline?, shadow?, condense?, extend?}`).
//! Every key expands `after`: typing at the end of a run continues it, as typing at a caret does.

use std::collections::BTreeMap;

use kition_kit::session::TextRun as Marked;
use kition_sheet_model::{Cell, Color, RichText, RunColor, RunFont, TextRun, Underline, VertAlign};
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
    if let Some(u) = f.underline {
        put("underline", Some(Value::Bool(u != Underline::None)));
        put("underlineStyle", matches!(u, Underline::Double | Underline::DoubleAccounting).then(|| json!("double")));
        put("underlineAccounting", matches!(u, Underline::SingleAccounting | Underline::DoubleAccounting).then_some(Value::Bool(true)));
    }
    put("fontFamily", f.name.clone().map(Value::String));
    put("fontSize", f.size.filter(|s| s.is_finite()).map(|s| json!(s)));
    if let Some(c) = &f.color {
        let shared = c.shared();
        put("color", shared.and_then(|s| serde_json::to_value(s).ok()));
        // What the file wrote that the shared colour does not give back.
        if shared.map(RunColor::from_shared).as_ref() != Some(c) {
            put("colorKept", Some(color_value(c)).filter(|v| v.as_object().is_some_and(|m| !m.is_empty())));
        }
    }
    put("baseline", f.vert.map(|v| json!(baseline_of(v))));
    put("fontClass", f.family.map(|v| json!(v)));
    put("charset", f.charset.map(|v| json!(v)));
    put("scheme", f.scheme.clone().map(Value::String));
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
        color: run_color(marks),
        vert: marks.get("baseline").and_then(Value::as_f64).filter(|b| b.is_finite()).map(vert_of),
        family: number("fontClass"),
        charset: number("charset"),
        scheme: string("scheme"),
        outline: extra("outline"),
        shadow: extra("shadow"),
        condense: extra("condense"),
        extend: extra("extend"),
    }
}

/// A run's underline from its `underline`, `underlineStyle` (a double one: `double`; another style a
/// cell has none of reads as a single underline) and `underlineAccounting` marks.
fn underline_of(marks: &BTreeMap<String, Value>) -> Option<Underline> {
    let on = marks.get("underline").and_then(Value::as_bool)?;
    let double = marks.get("underlineStyle").and_then(Value::as_str) == Some("double");
    let accounting = marks.get("underlineAccounting").and_then(Value::as_bool) == Some(true);
    Some(match (on, double, accounting) {
        (false, _, _) => Underline::None,
        (true, false, false) => Underline::Single,
        (true, true, false) => Underline::Double,
        (true, false, true) => Underline::SingleAccounting,
        (true, true, true) => Underline::DoubleAccounting,
    })
}

/// A cell's superscript and subscript as the shared `baseline`, a fraction of the size (the
/// values DrawingML gives them).
fn baseline_of(v: VertAlign) -> f64 {
    match v {
        VertAlign::Baseline => 0.0,
        VertAlign::Superscript => 0.3,
        VertAlign::Subscript => -0.25,
    }
}

/// A shared `baseline` as a cell's vertical alignment: raised is superscript, lowered subscript.
fn vert_of(baseline: f64) -> VertAlign {
    if baseline > 0.0 {
        VertAlign::Superscript
    } else if baseline < 0.0 {
        VertAlign::Subscript
    } else {
        VertAlign::Baseline
    }
}

/// A run's colour from its marks: the kept spelling while it still is the shared colour (or no
/// shared colour can say it), else the shared colour (edited since).
fn run_color(marks: &BTreeMap<String, Value>) -> Option<RunColor> {
    let kept = marks.get("colorKept").and_then(color_of);
    let shared = marks.get("color").and_then(|v| serde_json::from_value::<Color>(v.clone()).ok());
    match (kept, shared) {
        (Some(kept), Some(shared)) if kept.shared() == Some(shared) => Some(kept),
        (Some(kept), None) if kept.shared().is_none() => Some(kept),
        (_, Some(shared)) => Some(RunColor::from_shared(shared)),
        (_, None) => None,
    }
}

fn color_value(c: &RunColor) -> Value {
    let mut m = Map::new();
    if let Some(v) = c.auto {
        m.insert("auto".into(), Value::Bool(v));
    }
    if let Some(v) = &c.rgb {
        m.insert("rgb".into(), Value::String(v.clone()));
    }
    if let Some(v) = c.theme {
        m.insert("theme".into(), json!(v));
    }
    if let Some(v) = c.indexed {
        m.insert("indexed".into(), json!(v));
    }
    if let Some(v) = c.tint.filter(|t| t.is_finite()) {
        m.insert("tint".into(), json!(v));
    }
    Value::Object(m)
}

fn color_of(v: &Value) -> Option<RunColor> {
    let m = v.as_object()?;
    let number = |key: &str| m.get(key).and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok());
    let c = RunColor {
        auto: m.get("auto").and_then(Value::as_bool),
        rgb: m.get("rgb").and_then(Value::as_str).map(str::to_owned),
        theme: number("theme"),
        indexed: number("indexed"),
        tint: m.get("tint").and_then(Value::as_f64).filter(|t| t.is_finite()),
    };
    (c != RunColor::default()).then_some(c)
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
            color: Some(RunColor { theme: Some(4), tint: Some(-0.249977111117893), ..RunColor::default() }),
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
        assert_eq!(marks.len(), 15, "{marks:?}");
        // The shared marks' names and values.
        assert_eq!(
            (
                marks.get("underline"),
                marks.get("underlineStyle"),
                marks.get("underlineAccounting"),
                marks.get("strikethrough"),
                marks.get("baseline")
            ),
            (Some(&json!(true)), Some(&json!("double")), Some(&json!(true)), Some(&json!("single")), Some(&json!(-0.25)))
        );
        // The shared colour, and the file's unrounded tint kept beside it.
        assert_eq!(marks.get("color"), Some(&json!({ "theme": "accent1", "mods": [["lumMod", 0.75]] })));
        assert_eq!(marks.get("colorKept"), Some(&json!({ "theme": 4, "tint": -0.249977111117893 })));
        assert_eq!(marks.get("extra"), Some(&json!({ "outline": true, "shadow": false, "extend": true })));
        assert_eq!(marks_font(&marks), f);
        assert!(font_marks(&RunFont::default()).is_empty());
        // Values this version cannot read are left out.
        let odd: BTreeMap<String, Value> =
            [("bold".to_owned(), json!("yes")), ("underline".to_owned(), json!("wavy")), ("italic".to_owned(), json!(true))].into_iter().collect();
        // A mark of the shared list a cell reads with its own words: every underline style other
        // than a double one is a single underline, a double strike a strike.
        let wavy: BTreeMap<String, Value> =
            [("underline".to_owned(), json!(true)), ("underlineStyle".to_owned(), json!("wavy")), ("strikethrough".to_owned(), json!("double"))]
                .into_iter()
                .collect();
        assert_eq!(marks_font(&wavy), RunFont { underline: Some(Underline::Single), strike: Some(true), ..RunFont::default() });
        assert_eq!(marks_font(&odd), RunFont { italic: Some(true), ..RunFont::default() });
    }

    #[test]
    fn a_run_colour_is_the_shared_colour_and_its_spelling_is_kept_only_when_needed() {
        let red = RunFont { color: Some(RunColor { rgb: Some("FFC00000".into()), ..RunColor::default() }), ..RunFont::default() };
        let marks = font_marks(&red);
        assert_eq!(marks.get("color"), Some(&json!({ "rgb": "#C00000" })));
        assert!(!marks.contains_key("colorKept"), "FFC00000 is what the shared colour writes back");
        assert_eq!(marks_font(&marks), red);
        // An edited colour drops the kept spelling.
        let mut edited = font_marks(&RunFont { color: Some(RunColor { indexed: Some(10), ..RunColor::default() }), ..RunFont::default() });
        assert_eq!(edited.get("color"), Some(&json!({ "rgb": "#FF0000" })), "an index is its legacy palette's colour");
        assert_eq!(edited.get("colorKept"), Some(&json!({ "indexed": 10 })));
        edited.insert("color".into(), json!({ "rgb": "#00FF00" }));
        assert_eq!(marks_font(&edited).color, Some(RunColor { rgb: Some("FF00FF00".into()), ..RunColor::default() }));
    }
}
