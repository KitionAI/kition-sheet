//! Formatting: Home › Font, Alignment, Number, Styles, Cells › Format.

use kition_sheet_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};
use kition_sheet_model::*;
use serde_json::{Value as Json, json};

use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        // Font
        cmd!("format.bold", "Bold", ["Home", "Font"], Some("Cmd+B"), "{range?, bold?: bool}", has_doc, |s, p| toggle(
            s,
            p,
            "bold",
            |st| st.font.bold,
            |st, v| st.font.bold = v
        )),
        cmd!("format.italic", "Italic", ["Home", "Font"], Some("Cmd+I"), "{range?, italic?: bool}", has_doc, |s, p| toggle(
            s,
            p,
            "italic",
            |st| st.font.italic,
            |st, v| st.font.italic = v
        )),
        cmd!(
            "format.underline",
            "Underline",
            ["Home", "Font"],
            Some("Cmd+U"),
            "{range?, underline?: bool, style?: single|double|singleAccounting|doubleAccounting}",
            has_doc,
            underline
        ),
        cmd!("format.doubleUnderline", "Double Underline", ["Home", "Font"], None, "{range?}", has_doc, |s, p| underline(
            s,
            &with(p, "style", json!("double"))
        )),
        cmd!("format.strikethrough", "Strikethrough", ["Home", "Font"], Some("Cmd+Shift+X"), "{range?, strikethrough?: bool}", has_doc, |s, p| {
            toggle(s, p, "strikethrough", |st| st.font.strike, |st, v| st.font.strike = v)
        }),
        cmd!("format.superscript", "Superscript", ["Home", "Font"], None, "{range?, superscript?: bool}", has_doc, |s, p| toggle(
            s,
            p,
            "superscript",
            |st| st.font.vert == VertAlign::Superscript,
            |st, v| st.font.vert = if v { VertAlign::Superscript } else { VertAlign::Baseline }
        )),
        cmd!("format.subscript", "Subscript", ["Home", "Font"], None, "{range?, subscript?: bool}", has_doc, |s, p| toggle(
            s,
            p,
            "subscript",
            |st| st.font.vert == VertAlign::Subscript,
            |st, v| st.font.vert = if v { VertAlign::Subscript } else { VertAlign::Baseline }
        )),
        cmd!("format.fontName", "Font", ["Home", "Font"], None, "{range?, fontFamily: \"Calibri\"}", has_doc, font_name),
        cmd!("format.fontSize", "Font Size", ["Home", "Font"], None, "{range?, fontSize: 11}", has_doc, font_size),
        cmd!("format.increaseFontSize", "Increase Font Size", ["Home", "Font"], Some("Cmd+Shift+>"), "{range?}", can_grow, |s, p| step_font(
            s, p, true
        )),
        cmd!("format.decreaseFontSize", "Decrease Font Size", ["Home", "Font"], Some("Cmd+Shift+<"), "{range?}", can_shrink, |s, p| step_font(
            s, p, false
        )),
        cmd!(
            "format.color",
            "Font Color",
            ["Home", "Font"],
            None,
            "{range?, color: {rgb?: hex, theme?: string, mods?: json, auto?: bool}} (color: {\"rgb\": \"#C00000\"}, {\"theme\": \"accent1\", \"mods\": [{\"kind\": \"luminanceMultiply\", \"amount\": 0.75}]} or {\"auto\": true})",
            has_doc,
            font_color
        ),
        cmd!(
            "format.fillColor",
            "Fill Color",
            ["Home", "Font"],
            None,
            "{range?, color: {rgb?: hex, theme?: string, mods?: json, auto?: bool}} (color: {\"rgb\": \"#FFFF00\"}, {\"theme\": \"accent1\"}, or {\"auto\": true} for no fill)",
            has_doc,
            fill_color
        ),
        cmd!(
            "format.borders",
            "Borders",
            ["Home", "Font"],
            None,
            "{range?, preset: bottom|top|left|right|none|all|outside|thickOutside|thickBottom|doubleBottom|topBottom|topThickBottom|topDoubleBottom|insideHorizontal|insideVertical|inside|diagonalDown|diagonalUp, style?: thin|medium|thick|dashed|dotted|double|hair…, color?: {rgb?: hex, theme?: string, mods?: json, auto?: bool}}",
            has_doc,
            borders
        ),
        cmd!(
            "format.set",
            "Format Cells…",
            ["Home", "Cells", "Format"],
            Some("Cmd+1"),
            "{range?, style?: {font?, fill?, borders?, align?, numberFormat?, protection?} (partial Style JSON merged in, as cell.get reads it; colours as colour objects, fill: {color} for a solid fill, {none: true} for none, {pattern: {preset, fg, bg}}), edges?: [{preset: outside|inside|top|bottom|left|right|insideHorizontal|insideVertical|diagonalDown|diagonalUp|none, style?, color?}], merge?: bool} (without any of them a menu opens the Format Cells dialog)",
            has_doc,
            format_cells
        ),
        // Alignment
        cmd!("format.alignLeft", "Align Left", ["Home", "Alignment"], Some("Cmd+L"), "{range?}", has_doc, |s, p| halign(s, p, HAlign::Left)),
        cmd!("format.alignCenter", "Center", ["Home", "Alignment"], Some("Cmd+E"), "{range?}", has_doc, |s, p| halign(s, p, HAlign::Center)),
        cmd!("format.alignRight", "Align Right", ["Home", "Alignment"], None, "{range?}", has_doc, |s, p| halign(s, p, HAlign::Right)),
        cmd!("format.justify", "Justify", ["Home", "Alignment"], None, "{range?}", has_doc, |s, p| halign(s, p, HAlign::Justify)),
        cmd!("format.alignTop", "Top Align", ["Home", "Alignment"], None, "{range?}", has_doc, |s, p| valign(s, p, VAlign::Top)),
        cmd!("format.alignMiddle", "Middle Align", ["Home", "Alignment"], None, "{range?}", has_doc, |s, p| valign(s, p, VAlign::Center)),
        cmd!("format.alignBottom", "Bottom Align", ["Home", "Alignment"], None, "{range?}", has_doc, |s, p| valign(s, p, VAlign::Bottom)),
        cmd!("format.wrapText", "Wrap Text", ["Home", "Alignment"], None, "{range?, wrap?: bool}", has_doc, |s, p| toggle(
            s,
            p,
            "wrap",
            |st| st.align.wrap,
            |st, v| st.align.wrap = v
        )),
        cmd!("format.shrinkToFit", "Shrink to Fit", [], None, "{range?, shrink?: bool}", has_doc, |s, p| toggle(
            s,
            p,
            "shrink",
            |st| st.align.shrink,
            |st, v| st.align.shrink = v
        )),
        cmd!("format.increaseIndent", "Increase Indent", ["Home", "Alignment"], Some("Ctrl+Alt+Tab"), "{range?}", has_doc, |s, p| indent(s, p, 1)),
        cmd!("format.decreaseIndent", "Decrease Indent", ["Home", "Alignment"], Some("Ctrl+Alt+Shift+Tab"), "{range?}", has_doc, |s, p| indent(
            s, p, -1
        )),
        cmd!(
            "format.orientation",
            "Orientation",
            ["Home", "Alignment"],
            None,
            "{range?, angle: -90..90 (degrees clockwise) | \"vertical\" | \"counterclockwise\" | \"clockwise\" | \"up\" | \"down\" | 0}",
            has_doc,
            orientation
        ),
        cmd!("cell.mergeCenter", "Merge & Center", ["Home", "Alignment"], None, "{range?}", can_merge, |s, p| merge(s, p, "center")),
        cmd!("cell.mergeAcross", "Merge Across", ["Home", "Alignment"], None, "{range?}", can_merge, |s, p| merge(s, p, "across")),
        cmd!("cell.merge", "Merge Cells", ["Home", "Alignment"], None, "{range?}", can_merge, |s, p| merge(s, p, "cells")),
        cmd!("cell.unmerge", "Unmerge Cells", ["Home", "Alignment"], None, "{range?}", has_doc, |s, p| merge(s, p, "unmerge")),
        // Number
        cmd!(
            "format.numberFormat",
            "Number Format",
            ["Home", "Number"],
            None,
            "{range?, preset?: general|number|currency|accounting|shortDate|longDate|time|percentage|fraction|scientific|text|comma, code?: \"0.00\" (a format code, instead of preset)}",
            has_doc,
            number_format
        ),
        cmd!("format.accounting", "Accounting Number Format", ["Home", "Number"], None, "{range?, symbol?: \"$\"}", has_doc, |s, p| set_fmt(
            s, p, ACCOUNTING
        )),
        cmd!("format.percent", "Percent Style", ["Home", "Number"], Some("Ctrl+Shift+5"), "{range?}", has_doc, |s, p| set_fmt(s, p, "0%")),
        cmd!("format.comma", "Comma Style", ["Home", "Number"], None, "{range?}", has_doc, |s, p| set_fmt(s, p, COMMA)),
        cmd!("format.increaseDecimal", "Increase Decimal", ["Home", "Number"], None, "{range?}", has_doc, |s, p| decimals(s, p, 1)),
        cmd!("format.decreaseDecimal", "Decrease Decimal", ["Home", "Number"], None, "{range?}", has_doc, |s, p| decimals(s, p, -1)),
        // Styles
        cmd!(
            "style.apply",
            "Cell Styles",
            ["Home", "Styles"],
            None,
            "{range?, name: \"Good\"|\"Bad\"|\"Neutral\"|\"Heading 1\"|\"Title\"|\"Total\"|\"Accent1\"…|\"Normal\"}",
            has_doc,
            cell_style
        ),
        // Cells › Format
        cmd!(
            "row.setHeight",
            "Row Height…",
            ["Home", "Cells", "Format"],
            None,
            "{rows?: \"2:5\" | \"Data!2:5\", height: 15 (points), sheet?: name | index}",
            has_doc,
            row_height
        ),
        cmd!(
            "column.setWidth",
            "Column Width…",
            ["Home", "Cells", "Format"],
            None,
            "{cols?: \"B:D\" | \"Data!B:D\", width: 48 (points), sheet?: name | index}",
            has_doc,
            col_width
        ),
        cmd!("row.autofitHeight", "AutoFit Row Height", ["Home", "Cells", "Format"], None, "{rows?}", has_doc, autofit_rows),
        cmd!("column.autofitWidth", "AutoFit Column Width", ["Home", "Cells", "Format"], None, "{cols?}", has_doc, autofit_cols),
        cmd!("column.setDefaultWidth", "Default Width…", ["Home", "Cells", "Format"], None, "{width: 48 (points)}", has_doc, default_width),
        cmd!("row.hide", "Hide Rows", ["Home", "Cells", "Format", "Hide & Unhide"], Some("Cmd+9"), "{rows?}", has_doc, |s, p| hide(s, p, true, true)),
        cmd!("column.hide", "Hide Columns", ["Home", "Cells", "Format", "Hide & Unhide"], Some("Cmd+0"), "{cols?}", has_doc, |s, p| hide(
            s, p, false, true
        )),
        cmd!("row.show", "Unhide Rows", ["Home", "Cells", "Format", "Hide & Unhide"], Some("Cmd+Shift+9"), "{rows?}", has_doc, |s, p| hide(
            s, p, true, false
        )),
        cmd!("column.show", "Unhide Columns", ["Home", "Cells", "Format", "Hide & Unhide"], Some("Cmd+Shift+0"), "{cols?}", has_doc, |s, p| hide(
            s, p, false, false
        )),
        cmd!("cell.lock", "Lock Cell", ["Home", "Cells", "Format"], None, "{range?, locked?: bool}", has_doc, |s, p| toggle(
            s,
            p,
            "locked",
            |st| st.protection.locked,
            |st, v| st.protection.locked = v
        )),
    ]
}

const ACCOUNTING: &str = "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)";
const COMMA: &str = "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)";

fn with(p: &Json, key: &str, v: Json) -> Json {
    let mut m = p.as_object().cloned().unwrap_or_default();
    m.insert(key.into(), v);
    Json::Object(m)
}

/// Applies `f` to the style of every targeted cell (whole rows/columns set the line format too).
pub(crate) fn apply_style(s: &mut Session, p: &Json, f: impl Fn(&mut Style)) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let ranges = target_ranges(s, p)?;
    if s.doc()?.wb.sheet(sheet).is_some_and(|sh| sh.protection.as_ref().is_some_and(|pr| !pr.format_cells)) {
        return Err(EngineError::Other("The cell or chart you're trying to change is on a protected sheet.".into()));
    }
    // Rows a filter hides are left as they are; rows hidden by hand are formatted.
    let left_out = super::data::left_out(&s.doc()?.wb, sheet, &ranges);
    let is_left_out = |r: &RangeRef| !r.is_full_rows() && !r.is_full_cols() && (r.start.row..=r.end.row).all(|row| left_out.contains(&row));
    if !ranges.is_empty() && ranges.iter().all(is_left_out) {
        return Ok(Json::Null);
    }
    edit(s, |cx| {
        cx.sets_locks = true;
        let mut cache: std::collections::HashMap<StyleId, StyleId> = std::collections::HashMap::new();
        for r in &ranges {
            let full_rows = r.is_full_rows();
            let full_cols = r.is_full_cols();
            if full_rows || full_cols {
                // Line formats.
                let lines: Vec<u32> = if full_rows && !full_cols { (r.start.row..=r.end.row).collect() } else { (r.start.col..=r.end.col).collect() };
                for line in lines {
                    let cur = {
                        let sh = cx.wb.sheet(sheet);
                        let info = if full_rows && !full_cols { sh.and_then(|s| s.rows.get(&line)) } else { sh.and_then(|s| s.cols.get(&line)) };
                        info.and_then(|i| i.style).unwrap_or_default()
                    };
                    let new = *cache.entry(cur).or_insert_with(|| cx.wb.styles.derive(cur, &f));
                    let sh = cx.sheet_mut(sheet)?;
                    let map = if full_rows && !full_cols { &mut sh.rows } else { &mut sh.cols };
                    map.entry(line).or_default().style = Some(new);
                }
                // Existing cells in those lines.
                let cells: Vec<(CellRef, StyleId)> =
                    cx.wb.sheet(sheet).map(|sh| sh.cells.iter_range(*r).map(|(c, x)| (c, x.style)).collect()).unwrap_or_default();
                // Rows whose cells change take the height their new fonts need (whole rows: every
                // row; whole columns: the rows with cells in them).
                let mut fit: Vec<u32> =
                    if full_rows && !full_cols && r.height() <= 100_000 { (r.start.row..=r.end.row).collect() } else { Vec::new() };
                for (c, st) in cells {
                    let new = *cache.entry(st).or_insert_with(|| cx.wb.styles.derive(st, &f));
                    restyle_runs(cx, sheet, c, st, new)?;
                    cx.sheet_mut(sheet)?.set_style(c, new);
                    if (full_cols || !full_rows) && fit.len() < 100_000 {
                        fit.push(c.row);
                    }
                }
                fit.sort_unstable();
                fit.dedup();
                cx.fit_rows.extend(fit.into_iter().map(|row| (sheet, row)));
                continue;
            }
            if r.count() > 4_000_000 {
                return Err(bad("format", "selection too large to format cell by cell"));
            }
            if r.height() <= 100_000 {
                cx.fit_rows.extend((r.start.row..=r.end.row).map(|row| (sheet, row)));
            }
            for c in r.iter() {
                if left_out.contains(&c.row) {
                    continue;
                }
                let st = cx.wb.sheet(sheet).map(|sh| sh.style_id(c)).unwrap_or_default();
                let new = *cache.entry(st).or_insert_with(|| cx.wb.styles.derive(st, &f));
                if new != st {
                    restyle_runs(cx, sheet, c, st, new)?;
                    cx.sheet_mut(sheet)?.set_style(c, new);
                }
            }
        }
        Ok(Json::Null)
    })
}

/// A rich text cell at `c` restyled from `old` to `new`: its runs forget each font property the
/// new style changes, so formatting the cell formats all of its text.
pub(crate) fn restyle_runs(cx: &mut Ctx<'_>, sheet: usize, c: CellRef, old: StyleId, new: StyleId) -> Result<()> {
    let (before, after) = (&cx.wb.styles.get(old).font, &cx.wb.styles.get(new).font);
    if before == after {
        return Ok(());
    }
    let Some(rich) = cx.wb.sheet(sheet).and_then(|sh| sh.cells.get(c)).and_then(kition_sheet_model::Cell::runs) else { return Ok(()) };
    let runs = rich.clear_changed(before, after).map(std::sync::Arc::new);
    if runs.as_deref() == Some(rich) {
        return Ok(());
    }
    if let Some(cell) = cx.sheet_mut(sheet)?.cells.get_mut(c) {
        cell.rich = runs;
    }
    Ok(())
}

/// The cell whose format a call starts from when it flips or steps one (Bold, Increase Decimal): the
/// first of the cells it names, on their sheet; when it names none, the active cell.
fn addressed_cell(s: &Session, p: &Json) -> Result<(usize, CellRef)> {
    let sheet = target_sheet(s, p)?;
    let named = str_param(p, "range").or_else(|| str_param(p, "cell")).is_some();
    Ok((sheet, if named { target_range(s, p)?.start } else { s.doc()?.selection.active }))
}

/// The style of [`addressed_cell`].
fn addressed_style(s: &Session, p: &Json) -> Result<Style> {
    let (sheet, cell) = addressed_cell(s, p)?;
    let wb = &s.doc()?.wb;
    Ok(wb.styles.get(wb.sheet(sheet).ok_or(EngineError::NoDocument)?.style_id(cell)).clone())
}

/// Sets a switch of the cells' format named `key` (`bold`, `wrap`, …) to the parameter of that
/// name, or flips the first cell's when it is left out, and answers it under the same name.
fn toggle(s: &mut Session, p: &Json, key: &str, get: fn(&Style) -> bool, set: fn(&mut Style, bool)) -> Result<Json> {
    // `bool_param` would take `"true"` as left out and flip the cells instead.
    let on = match given_bool("", p, key)? {
        Some(v) => v,
        None => !get(&addressed_style(s, p)?),
    };
    apply_style(s, p, |st| set(st, on))?;
    Ok(json!({ key: on }))
}

fn underline(s: &mut Session, p: &Json) -> Result<Json> {
    let style = word_param(
        "format.underline",
        p,
        "style",
        &[
            ("single", Underline::Single),
            ("double", Underline::Double),
            ("singleAccounting", Underline::SingleAccounting),
            ("doubleAccounting", Underline::DoubleAccounting),
            ("none", Underline::None),
        ],
        Underline::Single,
    )?;
    let cur = addressed_style(s, p)?.font.underline;
    let on = given_bool("format.underline", p, "underline")?.unwrap_or(cur != style);
    let u = if on { style } else { Underline::None };
    apply_style(s, p, |st| st.font.underline = u)?;
    Ok(json!({"underline": on}))
}

fn font_name(s: &mut Session, p: &Json) -> Result<Json> {
    let Some(name) = str_param(p, "fontFamily").map(str::to_string) else {
        return Err(bad("format.fontName", "missing `fontFamily`: the face, as a cell's `style.font.fontFamily` reads"));
    };
    apply_style(s, p, |st| st.font.set_name(name.clone()))
}

fn font_size(s: &mut Session, p: &Json) -> Result<Json> {
    let size = f64_param(p, "fontSize").ok_or_else(|| bad("format.fontSize", "missing `fontSize`: points, 1 to 409"))?;
    if !(1.0..=409.0).contains(&size) {
        return Err(EngineError::Other("The number must be between 1 and 409.".into()));
    }
    let size = ((size * 2.0).round() / 2.0) as f32;
    apply_style(s, p, |st| st.font.size = size)
}

/// The font sizes the Font Size list offers; Increase and Decrease Font Size
/// step through them and stop at the ends (a size between two of them goes to the next one).
pub const FONT_SIZES: [f32; 17] = [6.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 36.0, 48.0, 72.0];

/// The size Increase (`up`) or Decrease Font Size gives `cur`: the next listed size, or `None` at
/// the end of the list.
pub fn next_font_size(cur: f32, up: bool) -> Option<f32> {
    if up { FONT_SIZES.iter().copied().find(|x| *x > cur) } else { FONT_SIZES.iter().rev().copied().find(|x| *x < cur) }
}

fn can_grow(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    can_step_font(s, p, true).then_some(()).ok_or_else(|| "the font is as large as Increase Font Size goes".into())
}

fn can_shrink(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    can_step_font(s, p, false).then_some(()).ok_or_else(|| "the font is as small as Decrease Font Size goes".into())
}

/// Whether the font of the cell a call starts from has a next size. A place that cannot be read is
/// refused by the command, which says what is wrong with it.
fn can_step_font(s: &Session, p: &Json, up: bool) -> bool {
    addressed_style(s, p).map_or(true, |style| next_font_size(style.font.size, up).is_some())
}

fn step_font(s: &mut Session, p: &Json, up: bool) -> Result<Json> {
    let cur = addressed_style(s, p)?.font.size;
    let Some(next) = next_font_size(cur, up) else {
        return Err(EngineError::Other(
            if up { "The font is already as large as Increase Font Size goes." } else { "The font is already as small as Decrease Font Size goes." }
                .into(),
        ));
    };
    apply_style(s, p, |st| st.font.size = next)?;
    Ok(json!({"fontSize": next}))
}

/// The forms a cell colour takes, for an error.
pub(crate) const CELL_COLOUR_FORMS: &str = "a colour is an object: {\"rgb\": \"#C00000\"}, {\"theme\": \"accent1\"} (with \
     `mods` [{\"kind\": \"luminanceMultiply\", \"amount\": 0.75}] for darker, [{\"kind\": \"luminanceMultiply\", \"amount\": 0.6}, {\"kind\": \"luminanceOffset\", \"amount\": 0.4}] for lighter), or {\"auto\": true} for automatic";

/// A cell colour a command gives as `key` (`cmd` names the command): the colour object the sheet
/// stores and reads (`{"rgb": "#C00000"}`, `{"theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}]}`),
/// `{"auto": true}` or `null` for automatic. A string is refused with the object it stands for.
pub(crate) fn cell_colour(cmd: &str, key: &str, v: &Json) -> Result<Color> {
    match v {
        Json::Null => Ok(Color::Auto),
        Json::String(s) => {
            let object = if matches!(s.trim().to_ascii_lowercase().as_str(), "auto" | "automatic" | "none") {
                "{\"auto\": true} (or null)".to_owned()
            } else if let Some(rgb) = kition_sheet_model::stored::Rgb::parse(s.trim()) {
                format!("{{\"rgb\": \"{rgb}\"}}")
            } else if kition_office_core::model::THEME_SLOTS.contains(&s.trim()) {
                format!("{{\"theme\": \"{}\"}}", s.trim())
            } else {
                "{\"rgb\": \"#RRGGBB\"}".to_owned()
            };
            Err(bad(cmd, format!("`{key}`: a colour is an object, not the string {s:?}: write {object}; {CELL_COLOUR_FORMS}")))
        }
        Json::Object(o) if o.contains_key("auto") => {
            serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("`{key}`: {e}; {CELL_COLOUR_FORMS}")))
        }
        Json::Object(_) => {
            let stored: kition_sheet_model::stored::Color =
                serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("`{key}`: {e}; {CELL_COLOUR_FORMS}")))?;
            Color::from_stored(&stored).ok_or_else(|| {
                bad(cmd, format!("`{key}`: a cell colour is an RGB value or a theme slot with at most a luminanceMultiply and luminanceOffset, opaque, not {v}; {CELL_COLOUR_FORMS}"))
            })
        }
        other => Err(bad(cmd, format!("`{key}`: {other} is not a colour; {CELL_COLOUR_FORMS}"))),
    }
}

fn font_color(s: &mut Session, p: &Json) -> Result<Json> {
    let c = cell_colour("format.color", "color", p.get("color").ok_or_else(|| bad("format.color", format!("give `color`; {CELL_COLOUR_FORMS}")))?)?;
    apply_style(s, p, |st| st.font.color = c)
}

fn fill_color(s: &mut Session, p: &Json) -> Result<Json> {
    // Automatic is no fill.
    let c = cell_colour(
        "format.fillColor",
        "color",
        p.get("color").ok_or_else(|| bad("format.fillColor", format!("give `color`; {CELL_COLOUR_FORMS}")))?,
    )?;
    apply_style(s, p, |st| st.fill = if c == Color::Auto { Fill::default() } else { Fill::solid(c) })
}

/// The line styles `format.borders` takes, as cells store them.
const BORDER_STYLES: &[(&str, BorderStyle)] = &[
    ("thin", BorderStyle::Thin),
    ("medium", BorderStyle::Medium),
    ("thick", BorderStyle::Thick),
    ("dashed", BorderStyle::Dashed),
    ("dotted", BorderStyle::Dotted),
    ("double", BorderStyle::Double),
    ("hair", BorderStyle::Hair),
    ("mediumDashed", BorderStyle::MediumDashed),
    ("dashDot", BorderStyle::DashDot),
    ("mediumDashDot", BorderStyle::MediumDashDot),
    ("dashDotDot", BorderStyle::DashDotDot),
    ("slantDashDot", BorderStyle::SlantDashDot),
    ("none", BorderStyle::None),
];

/// The presets `format.borders` takes.
const BORDER_PRESETS: &[&str] = &[
    "bottom",
    "top",
    "left",
    "right",
    "none",
    "all",
    "outside",
    "thickOutside",
    "thickBottom",
    "doubleBottom",
    "topBottom",
    "topThickBottom",
    "topDoubleBottom",
    "insideHorizontal",
    "insideVertical",
    "inside",
    "diagonalDown",
    "diagonalUp",
];

fn borders(s: &mut Session, p: &Json) -> Result<Json> {
    let presets: Vec<(&str, &str)> = BORDER_PRESETS.iter().map(|name| (*name, *name)).collect();
    let preset = word_param("format.borders", p, "preset", &presets, "bottom")?.to_string();
    let color = match p.get("color") {
        None | Some(Json::Null) => Color::Auto,
        Some(c) => cell_colour("format.borders", "color", c)?,
    };
    let base = word_param("format.borders", p, "style", BORDER_STYLES, BorderStyle::Thin)?;
    let sheet = target_sheet(s, p)?;
    let ranges = target_ranges(s, p)?;
    if s.doc()?.wb.sheet(sheet).is_some_and(|sh| sh.protection.as_ref().is_some_and(|pr| !pr.format_cells)) {
        return Err(EngineError::Other("The cell or chart you're trying to change is on a protected sheet.".into()));
    }
    let preset = preset.as_str();
    edit(s, |cx| {
        for r in &ranges {
            let full_rows = r.is_full_rows();
            let full_cols = r.is_full_cols();
            if full_rows || full_cols {
                // Whole columns or rows take line formats, as `apply_style` does: each line gets the
                // borders of a cell inside the range, away from its two ends along the line; then
                // the cells the file holds and the cells at those two ends get their own. Cell by
                // cell, a whole column was a million styled cells (it stopped the editor's engine).
                let by_rows = full_rows && !full_cols;
                let mut cells: Vec<CellRef> = cx.wb.sheet(sheet).map(|sh| sh.cells.iter_range(*r).map(|(c, _)| c).collect()).unwrap_or_default();
                if by_rows {
                    for row in r.start.row..=r.end.row {
                        cells.extend([CellRef::new(row, r.start.col), CellRef::new(row, r.end.col)]);
                    }
                } else {
                    for col in r.start.col..=r.end.col {
                        cells.extend([CellRef::new(r.start.row, col), CellRef::new(r.end.row, col)]);
                    }
                }
                cells.sort_unstable_by_key(|c| (c.row, c.col));
                cells.dedup();
                // Their styles before the lines change: an end cell's own borders are not the line's.
                let cells: Vec<(CellRef, StyleId)> =
                    cells.into_iter().map(|c| (c, cx.wb.sheet(sheet).map(|sh| sh.style_id(c)).unwrap_or_default())).collect();
                let lines = if by_rows { r.start.row..=r.end.row } else { r.start.col..=r.end.col };
                for line in lines {
                    let edges = if by_rows {
                        (line == r.start.row, line == r.end.row, false, false)
                    } else {
                        (false, false, line == r.start.col, line == r.end.col)
                    };
                    let cur = {
                        let sh = cx.wb.sheet(sheet);
                        let info = if by_rows { sh.and_then(|s| s.rows.get(&line)) } else { sh.and_then(|s| s.cols.get(&line)) };
                        info.and_then(|i| i.style).unwrap_or_default()
                    };
                    let new = cx.wb.styles.derive(cur, |s| set_borders(&mut s.borders, preset, base, color, edges));
                    let sh = cx.sheet_mut(sheet)?;
                    let map = if by_rows { &mut sh.rows } else { &mut sh.cols };
                    map.entry(line).or_default().style = Some(new);
                }
                if preset == "none" {
                    // The lines just outside keep no edge facing the range.
                    let (first, last, max) = if by_rows { (r.start.row, r.end.row, MAX_ROWS) } else { (r.start.col, r.end.col, MAX_COLS) };
                    let outside = [first.checked_sub(1).map(|l| (l, false)), last.checked_add(1).filter(|l| *l < max).map(|l| (l, true))];
                    for (line, after) in outside.into_iter().flatten() {
                        let sh = cx.wb.sheet(sheet);
                        let info = if by_rows { sh.and_then(|s| s.rows.get(&line)) } else { sh.and_then(|s| s.cols.get(&line)) };
                        let Some(cur) = info.and_then(|i| i.style) else { continue };
                        let new = cx.wb.styles.derive(cur, |s| {
                            let edge = match (by_rows, after) {
                                (true, false) => &mut s.borders.bottom,
                                (true, true) => &mut s.borders.top,
                                (false, false) => &mut s.borders.right,
                                (false, true) => &mut s.borders.left,
                            };
                            *edge = BorderLine::default();
                        });
                        let sh = cx.sheet_mut(sheet)?;
                        let map = if by_rows { &mut sh.rows } else { &mut sh.cols };
                        map.entry(line).or_default().style = Some(new);
                    }
                }
                for (c, st) in cells {
                    border_cell(cx, sheet, *r, c, st, preset, base, color)?;
                }
                continue;
            }
            if r.count() > 2_000_000 {
                return Err(bad("format.borders", "selection too large"));
            }
            for c in r.iter() {
                let st = cx.wb.sheet(sheet).map(|sh| sh.style_id(c)).unwrap_or_default();
                border_cell(cx, sheet, *r, c, st, preset, base, color)?;
            }
        }
        Ok(Json::Null)
    })
}

/// Gives cell `c` of range `r`, whose style was `st`, the borders `preset` gives it there.
#[allow(clippy::too_many_arguments)]
fn border_cell(cx: &mut Ctx<'_>, sheet: usize, r: RangeRef, c: CellRef, st: StyleId, preset: &str, base: BorderStyle, color: Color) -> Result<()> {
    let (top, bottom, left, right) = (c.row == r.start.row, c.row == r.end.row, c.col == r.start.col, c.col == r.end.col);
    let new = cx.wb.styles.derive(st, |s| set_borders(&mut s.borders, preset, base, color, (top, bottom, left, right)));
    cx.sheet_mut(sheet)?.set_style(c, new);
    if preset == "none" {
        // A shared line can be stored on either cell. Selected cells are handled
        // by this loop; remove only facing edges outside this range.
        for (boundary, dr, dc) in [(top, -1, 0), (bottom, 1, 0), (left, 0, -1), (right, 0, 1)] {
            if !boundary {
                continue;
            }
            let Some(neighbor) = c.offset(dr, dc) else { continue };
            let st = cx.wb.sheet(sheet).map(|sh| sh.style_id(neighbor)).unwrap_or_default();
            let new = cx.wb.styles.derive(st, |s| {
                let edge = match (dr, dc) {
                    (-1, _) => &mut s.borders.bottom,
                    (1, _) => &mut s.borders.top,
                    (_, -1) => &mut s.borders.right,
                    _ => &mut s.borders.left,
                };
                *edge = BorderLine::default();
            });
            if new != st {
                cx.sheet_mut(sheet)?.set_style(neighbor, new);
            }
        }
    }
    Ok(())
}

/// The borders `preset` draws on a cell whose sides `(top, bottom, left, right)` are the range's edges.
fn set_borders(b: &mut Borders, preset: &str, base: BorderStyle, color: Color, (top, bottom, left, right): (bool, bool, bool, bool)) {
    let line = |style: BorderStyle| BorderLine { style, color };
    match preset {
        "none" => *b = Borders::default(),
        "all" => {
            b.top = line(base);
            b.bottom = line(base);
            b.left = line(base);
            b.right = line(base);
        }
        "outside" | "thickOutside" => {
            let st = if preset == "thickOutside" { BorderStyle::Thick } else { base };
            if top {
                b.top = line(st);
            }
            if bottom {
                b.bottom = line(st);
            }
            if left {
                b.left = line(st);
            }
            if right {
                b.right = line(st);
            }
        }
        "inside" | "insideHorizontal" | "insideVertical" => {
            if preset != "insideVertical" {
                if !top {
                    b.top = line(base);
                }
                if !bottom {
                    b.bottom = line(base);
                }
            }
            if preset != "insideHorizontal" {
                if !left {
                    b.left = line(base);
                }
                if !right {
                    b.right = line(base);
                }
            }
        }
        "top" if top => b.top = line(base),
        "bottom" if bottom => b.bottom = line(base),
        "left" if left => b.left = line(base),
        "right" if right => b.right = line(base),
        "thickBottom" if bottom => b.bottom = line(BorderStyle::Thick),
        "doubleBottom" if bottom => b.bottom = line(BorderStyle::Double),
        "topBottom" => {
            if top {
                b.top = line(base);
            }
            if bottom {
                b.bottom = line(base);
            }
        }
        "topThickBottom" => {
            if top {
                b.top = line(base);
            }
            if bottom {
                b.bottom = line(BorderStyle::Thick);
            }
        }
        "topDoubleBottom" => {
            if top {
                b.top = line(base);
            }
            if bottom {
                b.bottom = line(BorderStyle::Double);
            }
        }
        "diagonalDown" => b.diag_down = line(base),
        "diagonalUp" => b.diag_up = line(base),
        _ => {}
    }
}

/// A partial Style patch as commands take it: its colours (`color`, `fg`, `bg`) are colour objects
/// ([`cell_colour`]); its fill is the shared fill, whole.
pub(crate) fn style_patch(command: &str, patch: &Json) -> Result<Json> {
    fn colours(command: &str, path: &str, v: &mut Json) -> Result<()> {
        let Json::Object(map) = v else { return Ok(()) };
        for (key, value) in map.iter_mut() {
            let at = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
            match value {
                _ if matches!(key.as_str(), "color" | "fg" | "bg") => {
                    let c = cell_colour(command, &at, value)?;
                    *value = serde_json::to_value(c).map_err(|e| EngineError::Other(e.to_string()))?;
                }
                Json::Object(_) => colours(command, &at, value)?,
                _ => {}
            }
        }
        Ok(())
    }
    /// A list where the style has an object (`align: ["center", "top"]`) is refused: its members
    /// are named, never read by their place. Colours are checked as colours.
    fn no_lists(command: &str, path: &str, v: &Json) -> Result<()> {
        match v {
            Json::Array(_) => Err(bad(
                command,
                format!(
                    "`{path}` is an object with named members, as cell.get reads it (such as {{\"align\": {{\"horizontal\": \"center\", \"vertical\": \"top\"}}}}), got a list {v}"
                ),
            )),
            Json::Object(map) => {
                for (key, value) in map {
                    if !matches!(key.as_str(), "color" | "fg" | "bg") {
                        no_lists(command, &format!("{path}.{key}"), value)?;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
    if !patch.is_object() {
        return Err(bad(
            command,
            format!("`style` is a partial Style object, as cell.get reads it (such as {{\"font\": {{\"bold\": true}}}}), got {patch}"),
        ));
    }
    no_lists(command, "style", patch)?;
    let mut patch = patch.clone();
    if let Some(fill) = patch.get_mut("fill")
        && !fill.is_object()
    {
        return Err(bad(
            command,
            format!(
                "`fill` is an object, not {fill}: {{\"color\": {{\"rgb\": \"#FFC7CE\"}}}} (a solid fill), {{\"none\": true}} (no fill), or {{\"pattern\": {{\"preset\": \"percent50\", \"fg\", \"bg\"}}}}"
            ),
        ));
    }
    colours(command, "", &mut patch)?;
    Ok(patch)
}

fn format_cells(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "format.set";
    let edges = match p.get("edges") {
        None | Some(Json::Null) => Vec::new(),
        Some(Json::Array(edges)) => edges.clone(),
        Some(other) => return Err(bad(C, format!("`edges` is a list of border presets, such as [{{\"preset\": \"outside\"}}], got {other}"))),
    };
    for (index, edge) in edges.iter().enumerate() {
        let Some(members) = edge.as_object() else {
            return Err(bad(C, format!("`edges[{index}]` is an object {{preset, style?, color?}}, such as {{\"preset\": \"outside\"}}, got {edge}")));
        };
        if let Some(other) = members.keys().find(|key| !matches!(key.as_str(), "preset" | "style" | "color")) {
            return Err(bad(C, format!("`edges[{index}].{other}` is not a member of a border preset: it takes preset, style and color")));
        }
    }
    let merge = given_bool(C, p, "merge")?;
    let Some(patch) = p.get("style") else {
        if edges.is_empty() && merge.is_none() {
            // Menu invocation without params: the UI opens the dialog.
            s.ui_requests.push(crate::UiRequest::Dialog("formatCells".into(), json!({})));
            return ok();
        }
        return format_cells_extras(s, p, &edges, merge);
    };
    let patch = style_patch("format.set", patch)?;
    // Validate by merging into the default style once: the patch alone decides, not whatever cell
    // the person has active.
    let base = serde_json::to_value(Style::default()).map_err(|e| EngineError::Other(e.to_string()))?;
    let merged = merge_json(base, &patch);
    let _: Style = serde_json::from_value(merged).map_err(|e| bad("format.set", e.to_string()))?;
    apply_style(s, p, |st| {
        if let Ok(cur) = serde_json::to_value(&*st)
            && let Ok(new) = serde_json::from_value::<Style>(merge_json(cur, &patch))
        {
            *st = new;
        }
    })?;
    format_cells_extras(s, p, &edges, merge)
}

/// The Format Cells dialog's borders (each a `format.borders` preset with its line and colour) and
/// its Merge Cells box, in the same undo step as its formats.
fn format_cells_extras(s: &mut Session, p: &Json, edges: &[Json], merge: Option<bool>) -> Result<Json> {
    let mut range = serde_json::Map::new();
    for key in ["range", "sheet"] {
        if let Some(v) = p.get(key) {
            range.insert(key.into(), v.clone());
        }
    }
    for edge in edges {
        let mut params = range.clone();
        for key in ["preset", "style", "color"] {
            if let Some(v) = edge.get(key) {
                params.insert(key.into(), v.clone());
            }
        }
        if !params.contains_key("preset") {
            return Err(bad("format.set", "`edges`: each needs a `preset`"));
        }
        s.execute("format.borders", Json::Object(params))?;
    }
    match merge {
        Some(true) => {
            s.execute("cell.merge", Json::Object(range))?;
        }
        Some(false) => {
            s.execute("cell.unmerge", Json::Object(range))?;
        }
        None => {}
    }
    ok()
}

/// Deep-merges `patch` into `base` (objects merge, everything else replaces).
pub(crate) fn merge_json(mut base: Json, patch: &Json) -> Json {
    match (&mut base, patch) {
        (Json::Object(b), Json::Object(p)) => {
            for (k, v) in p {
                // A colour is one value, and so is a fill: a patch's replaces the style's, never
                // merges into it.
                if matches!(k.as_str(), "color" | "fg" | "bg" | "fill") {
                    b.insert(k.clone(), v.clone());
                    continue;
                }
                let cur = b.remove(k).unwrap_or(Json::Null);
                b.insert(k.clone(), merge_json(cur, v));
            }
            base
        }
        (_, p) => p.clone(),
    }
}

fn halign(s: &mut Session, p: &Json, a: HAlign) -> Result<Json> {
    // Clicking the active alignment again returns to General.
    let cur = addressed_style(s, p)?.align.h;
    let a = if cur == a { HAlign::General } else { a };
    apply_style(s, p, |st| st.align.h = a)
}

fn valign(s: &mut Session, p: &Json, a: VAlign) -> Result<Json> {
    apply_style(s, p, |st| st.align.v = a)
}

fn indent(s: &mut Session, p: &Json, d: i32) -> Result<Json> {
    apply_style(s, p, |st| {
        st.align.indent = (st.align.indent as i32 + d).clamp(0, 250) as u8;
        if st.align.indent > 0 && matches!(st.align.h, HAlign::General | HAlign::Center | HAlign::Fill | HAlign::Justify | HAlign::CenterAcross) {
            st.align.h = HAlign::Left;
        }
    })
}

fn orientation(s: &mut Session, p: &Json) -> Result<Json> {
    let angle: i16 = match p.get("angle") {
        // Degrees clockwise, as `align.rotation` stores them; the model counts counterclockwise.
        Some(Json::Number(n)) => match n.as_f64() {
            Some(degrees) if (-90.0..=90.0).contains(&degrees) => -(degrees as i16),
            _ => {
                return Err(bad(
                    "format.orientation",
                    format!("`angle` is degrees clockwise from -90 to 90 (45), or vertical, counterclockwise, clockwise, up or down; got {n}"),
                ));
            }
        },
        Some(Json::String(t)) => match t.as_str() {
            "vertical" => 255,
            "counterclockwise" => 45,
            "clockwise" => -45,
            "up" => 90,
            "down" => -90,
            other => {
                return Err(bad(
                    "format.orientation",
                    format!(
                        "unknown angle `{other}`: `angle` is degrees clockwise from -90 to 90 (45), or vertical, counterclockwise, clockwise, up or down"
                    ),
                ));
            }
        },
        None | Some(Json::Null) => 0,
        Some(other) => {
            return Err(bad(
                "format.orientation",
                format!("`angle` is degrees clockwise from -90 to 90 (45), or vertical, counterclockwise, clockwise, up or down; got {other}"),
            ));
        }
    };
    apply_style(s, p, |st| st.align.rotation = angle)
}

/// Cells in a table can't be merged: the merge buttons are greyed there.
fn can_merge(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    let (Ok(sheet), Ok(ranges)) = (target_sheet(s, p), target_ranges(s, p)) else { return Ok(()) };
    if meets_a_table(s, sheet, &ranges) { Err(TABLE_MERGE.into()) } else { Ok(()) }
}

fn meets_a_table(s: &Session, sheet: usize, ranges: &[RangeRef]) -> bool {
    let sheet = s.active().and_then(|d| d.wb.sheet(sheet));
    sheet.is_some_and(|sh| sh.tables.iter().any(|t| ranges.iter().any(|r| r.intersects(&t.range))))
}

const TABLE_MERGE: &str = "Cells in a table can't be merged.";

/// The most cells a merge's answer lists as cleared; `clearedCount` says how many there are.
const CLEARED_LISTED: usize = 200;

/// Refuses an agent's merge of a range that covers only part of a merged one: the merge would be
/// taken apart and the value it shows cleared. A person is asked first by the editor.
fn refuse_part_of_a_merge(s: &Session, sheet: usize, ranges: &[RangeRef]) -> Result<()> {
    if s.origin().kind != kdm_model::kition_kit::kdm::OriginKind::Agent {
        return Ok(());
    }
    let Some(sheet) = s.doc()?.wb.sheet(sheet) else { return Ok(()) };
    for range in ranges {
        let Some(part) = sheet.merges.iter().find(|m| m.intersects(range) && !range.contains_range(m)) else { continue };
        // The range that holds every merge it meets, for a call that means all of them.
        let mut whole = *range;
        while let Some(m) = sheet.merges.iter().find(|m| m.intersects(&whole) && !whole.contains_range(m)) {
            whole = whole.union(m);
        }
        return Err(bad(
            "cell.merge",
            format!(
                "{} covers only part of the merged cells {part}: unmerge them first with cell.unmerge {{range: \"{part}\"}}, or merge the whole of both, {}",
                range.a1(),
                whole.a1(),
                part = part.a1()
            ),
        ));
    }
    Ok(())
}

/// Merges the ranges (`how`: across, center or cells) or takes their merges apart (unmerge). A merge
/// answers what it cost: the cells whose value or formula it cleared, and the merges it took apart.
fn merge(s: &mut Session, p: &Json, how: &str) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let ranges = target_ranges(s, p)?;
    if how != "unmerge" && meets_a_table(s, sheet, &ranges) {
        return Err(EngineError::Other(TABLE_MERGE.into()));
    }
    let how =
        if how == "center" && s.doc()?.wb.sheet(sheet).is_some_and(|sh| ranges.iter().all(|r| sh.merges.contains(r))) { "unmerge" } else { how };
    if how != "unmerge" {
        refuse_part_of_a_merge(s, sheet, &ranges)?;
    }
    let (cleared, unmerged) = edit(s, |cx| {
        let mut touched = Vec::new();
        let (mut cleared, mut unmerged) = (Vec::new(), Vec::new());
        for r in &ranges {
            let sh = cx.sheet_mut(sheet)?;
            unmerged.extend(sh.merges.iter().filter(|m| m.intersects(r) && *m != r).map(RangeRef::a1));
            // An array has no room over merged cells: one that is there gives way, and one that they were in
            // the way of is laid out.
            touched.extend(sh.spill_ranges.iter().filter(|(_, over)| over.intersects(r)).map(|(at, _)| (sheet, *at)));
            touched.extend(sh.circular.iter().map(|at| (sheet, *at)));
            if sh.merges.iter().any(|m| m.intersects(r)) {
                let blocked = kition_sheet_core::Value::Error(kition_sheet_core::CellError::Spill);
                touched.extend(sh.cells.iter().filter(|(_, x)| x.formula.is_some() && x.value == blocked).map(|(at, _)| (sheet, at)));
            }
            sh.merges.retain(|m| !m.intersects(r));
            match how {
                "unmerge" => {}
                "across" => {
                    for row in r.start.row..=r.end.row {
                        let m = RangeRef::new(CellRef::new(row, r.start.col), CellRef::new(row, r.end.col));
                        if !m.is_single() {
                            sh.merges.push(m);
                        }
                    }
                }
                _ => {
                    if !r.is_single() {
                        sh.merges.push(*r);
                    }
                    // Only the upper-left value survives, and only its
                    // checkbox: the others' go with their values.
                    if r.count() <= 1_000_000 {
                        let others: Vec<(CellRef, Cell)> =
                            sh.cells.iter_range(*r).filter(|(c, _)| *c != r.start).map(|(c, x)| (c, x.clone())).collect();
                        for (c, mut cell) in others {
                            if cell.formula.is_some() || !cell.value.is_empty() {
                                cleared.push(c.a1());
                            }
                            cell.value = kition_sheet_core::Value::Empty;
                            cell.formula = None;
                            cell.style = cx.wb.styles.with_checkbox(cell.style, false);
                            cx.sheet_mut(sheet)?.set_cell(c, cell);
                            touched.push((sheet, c));
                        }
                    }
                }
            }
        }
        cx.changed.extend(touched);
        Ok((cleared, unmerged))
    })?;
    if how == "center" {
        apply_style(s, p, |st| st.align.h = HAlign::Center)?;
    }
    if how == "unmerge" {
        return ok();
    }
    Ok(json!({"cleared": cleared.iter().take(CLEARED_LISTED).collect::<Vec<_>>(), "clearedCount": cleared.len(), "unmerged": unmerged}))
}

/// The number formats `format.numberFormat` takes by name (`preset`), and their codes.
pub const NUMBER_FORMAT_PRESETS: &[(&str, &str)] = &[
    ("general", "General"),
    ("number", "0.00"),
    ("currency", "\"$\"#,##0.00"),
    ("accounting", ACCOUNTING),
    ("shortDate", "m/d/yyyy"),
    ("longDate", "[$-F800]dddd, mmmm dd, yyyy"),
    ("time", "[$-F400]h:mm:ss AM/PM"),
    ("percentage", "0.00%"),
    ("fraction", "# ?/?"),
    ("scientific", "0.00E+00"),
    ("text", "@"),
    ("comma", COMMA),
];

fn number_format(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "format.numberFormat";
    let code = match (p.get("preset"), str_param(p, "code")) {
        (Some(_), Some(_)) => {
            return Err(bad(CMD, "give `preset` (a format's name, such as shortDate) or `code` (a format code, such as \"0.00\"), not both"));
        }
        (None, Some(code)) => code.to_string(),
        (Some(_), None) => word_param(CMD, p, "preset", NUMBER_FORMAT_PRESETS, "General")?.to_string(),
        (None, None) => {
            return Err(bad(CMD, "give `preset` (a format's name, such as shortDate) or `code` (a format code, such as \"0.00\")"));
        }
    };
    set_fmt(s, p, &code)
}

fn set_fmt(s: &mut Session, p: &Json, code: &str) -> Result<Json> {
    let nf = NumFmt::new(code);
    apply_style(s, p, |st| st.num_fmt = nf.clone())
}

/// Adds or removes one decimal place in the number format (Increase/Decrease Decimal).
pub fn adjust_decimals(code: &str, value: &kition_sheet_core::Value, delta: i32) -> String {
    if code == "General" {
        // Start from the displayed number of decimals.
        let text = value.as_f64().map(kition_sheet_core::number_to_text).unwrap_or_default();
        let dec = text.split_once('.').map_or(0, |(_, d)| d.len()) as i32;
        let n = (dec + delta).max(0) as usize;
        return if n == 0 { "0".into() } else { format!("0.{}", "0".repeat(n)) };
    }
    let sections: Vec<String> = code
        .split(';')
        .map(|sec| {
            // Find the last digit placeholder run before any exponent / percent etc.
            let chars: Vec<char> = sec.chars().collect();
            let mut in_quote = false;
            let mut in_bracket = false;
            let mut last_digit = None;
            let mut point = None;
            for (i, c) in chars.iter().enumerate() {
                if *c == '"' {
                    in_quote = !in_quote;
                }
                if *c == '[' && !in_quote {
                    in_bracket = true;
                }
                if *c == ']' && !in_quote {
                    in_bracket = false;
                    continue;
                }
                if in_quote || in_bracket {
                    continue;
                }
                if matches!(c, '0' | '#' | '?') {
                    last_digit = Some(i);
                }
                if *c == '.' && point.is_none() {
                    point = Some(i);
                }
                if matches!(c, 'E' | 'e') {
                    break;
                }
            }
            let Some(ld) = last_digit else { return sec.to_string() };
            let mut out: Vec<char> = chars.clone();
            if delta > 0 {
                match point {
                    Some(_) => out.insert(ld + 1, '0'),
                    None => {
                        out.insert(ld + 1, '0');
                        out.insert(ld + 1, '.');
                    }
                }
            } else if let Some(pt) = point
                && ld > pt
            {
                out.remove(ld);
                if ld == pt + 1 {
                    out.remove(pt);
                }
            }
            out.into_iter().collect()
        })
        .collect();
    sections.join(";")
}

fn decimals(s: &mut Session, p: &Json, delta: i32) -> Result<Json> {
    let (sheet, cell) = addressed_cell(s, p)?;
    let wb = &s.doc()?.wb;
    let sh = wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
    let new = adjust_decimals(wb.styles.get(sh.style_id(cell)).num_fmt.as_str(), &sh.value(cell), delta);
    set_fmt(s, p, &new)
}

/// Built-in cell styles (our own palette).
pub fn builtin_cell_style(name: &str, theme: &Theme) -> Option<Style> {
    let _ = theme;
    let mut s = Style::default();
    let accent = |i: u8, tint: i16| Color::Theme(i, tint);
    match name {
        "Normal" => {}
        "Good" => {
            s.fill = Fill::solid(Color::rgb(0xC6, 0xEF, 0xCE));
            s.font.color = Color::rgb(0x00, 0x61, 0x00);
        }
        "Bad" => {
            s.fill = Fill::solid(Color::rgb(0xFF, 0xC7, 0xCE));
            s.font.color = Color::rgb(0x9C, 0x00, 0x06);
        }
        "Neutral" => {
            s.fill = Fill::solid(Color::rgb(0xFF, 0xEB, 0x9C));
            s.font.color = Color::rgb(0x9C, 0x57, 0x00);
        }
        "Calculation" => {
            s.fill = Fill::solid(Color::rgb(0xF2, 0xF2, 0xF2));
            s.font.color = Color::rgb(0xFA, 0x7D, 0x00);
            s.font.bold = true;
            let l = BorderLine { style: BorderStyle::Thin, color: Color::rgb(0x7F, 0x7F, 0x7F) };
            s.borders = Borders { left: l, right: l, top: l, bottom: l, ..Default::default() };
        }
        "Check Cell" => {
            s.fill = Fill::solid(Color::rgb(0xA5, 0xA5, 0xA5));
            s.font.color = Color::rgb(0xFF, 0xFF, 0xFF);
            s.font.bold = true;
            let l = BorderLine { style: BorderStyle::Double, color: Color::rgb(0x3F, 0x3F, 0x3F) };
            s.borders = Borders { left: l, right: l, top: l, bottom: l, ..Default::default() };
        }
        "Explanatory Text" => {
            s.font.italic = true;
            s.font.color = Color::rgb(0x7F, 0x7F, 0x7F);
        }
        "Input" => {
            s.fill = Fill::solid(Color::rgb(0xFF, 0xCC, 0x99));
            s.font.color = Color::rgb(0x3F, 0x3F, 0x76);
            let l = BorderLine { style: BorderStyle::Thin, color: Color::rgb(0x7F, 0x7F, 0x7F) };
            s.borders = Borders { left: l, right: l, top: l, bottom: l, ..Default::default() };
        }
        "Linked Cell" => {
            s.font.color = Color::rgb(0xFA, 0x7D, 0x00);
            s.borders.bottom = BorderLine { style: BorderStyle::Double, color: Color::rgb(0xFF, 0x80, 0x01) };
        }
        "Note" => {
            s.fill = Fill::solid(Color::rgb(0xFF, 0xFF, 0xCC));
            let l = BorderLine { style: BorderStyle::Thin, color: Color::rgb(0xB2, 0xB2, 0xB2) };
            s.borders = Borders { left: l, right: l, top: l, bottom: l, ..Default::default() };
        }
        "Output" => {
            s.fill = Fill::solid(Color::rgb(0xF2, 0xF2, 0xF2));
            s.font.color = Color::rgb(0x3F, 0x3F, 0x3F);
            s.font.bold = true;
            let l = BorderLine { style: BorderStyle::Thin, color: Color::rgb(0x3F, 0x3F, 0x3F) };
            s.borders = Borders { left: l, right: l, top: l, bottom: l, ..Default::default() };
        }
        "Warning Text" => s.font.color = Color::rgb(0xFF, 0x00, 0x00),
        "Title" => {
            s.font.size = 18.0;
            s.font.color = Color::Theme(3, 0);
            s.font.name = theme.major_font.clone();
        }
        "Heading 1" => {
            s.font.size = 15.0;
            s.font.bold = true;
            s.font.color = Color::Theme(3, 0);
            s.borders.bottom = BorderLine { style: BorderStyle::Thick, color: accent(4, 0) };
        }
        "Heading 2" => {
            s.font.size = 13.0;
            s.font.bold = true;
            s.font.color = Color::Theme(3, 0);
            s.borders.bottom = BorderLine { style: BorderStyle::Thick, color: accent(4, 500) };
        }
        "Heading 3" => {
            s.font.bold = true;
            s.font.color = Color::Theme(3, 0);
            s.borders.bottom = BorderLine { style: BorderStyle::Medium, color: accent(4, 400) };
        }
        "Heading 4" => {
            s.font.bold = true;
            s.font.color = Color::Theme(3, 0);
        }
        "Total" => {
            s.font.bold = true;
            s.borders.top = BorderLine { style: BorderStyle::Thin, color: accent(4, 0) };
            s.borders.bottom = BorderLine { style: BorderStyle::Double, color: accent(4, 0) };
        }
        "Currency" => s.num_fmt = NumFmt::new(ACCOUNTING),
        "Comma" => s.num_fmt = NumFmt::new(COMMA),
        "Percent" => s.num_fmt = NumFmt::new("0%"),
        "Currency [0]" => s.num_fmt = NumFmt::new("_(\"$\"* #,##0_);_(\"$\"* \\(#,##0\\);_(\"$\"* \"-\"_);_(@_)"),
        "Comma [0]" => s.num_fmt = NumFmt::new("_(* #,##0_);_(* \\(#,##0\\);_(* \"-\"_);_(@_)"),
        n => {
            // AccentN, 20%/40%/60% - AccentN
            let (pct, rest) = match n.split_once("% - ") {
                Some((p, r)) => (p.parse::<i16>().ok(), r),
                None => (None, n),
            };
            let i: u8 = rest.strip_prefix("Accent")?.parse().ok()?;
            if !(1..=6).contains(&i) {
                return None;
            }
            match pct {
                None => {
                    s.fill = Fill::solid(accent(3 + i, 0));
                    s.font.color = Color::Theme(0, 0);
                }
                Some(p) => {
                    s.fill = Fill::solid(accent(3 + i, (1000 - p * 10).clamp(0, 1000)));
                    s.font.color = if p >= 60 { Color::Theme(0, 0) } else { Color::Theme(1, 0) };
                }
            }
        }
    }
    Some(s)
}

pub const CELL_STYLE_NAMES: &[&str] = &[
    "Normal",
    "Bad",
    "Good",
    "Neutral",
    "Calculation",
    "Check Cell",
    "Explanatory Text",
    "Input",
    "Linked Cell",
    "Note",
    "Output",
    "Warning Text",
    "Heading 1",
    "Heading 2",
    "Heading 3",
    "Heading 4",
    "Title",
    "Total",
    "20% - Accent1",
    "20% - Accent2",
    "20% - Accent3",
    "20% - Accent4",
    "20% - Accent5",
    "20% - Accent6",
    "40% - Accent1",
    "40% - Accent2",
    "40% - Accent3",
    "40% - Accent4",
    "40% - Accent5",
    "40% - Accent6",
    "60% - Accent1",
    "60% - Accent2",
    "60% - Accent3",
    "60% - Accent4",
    "60% - Accent5",
    "60% - Accent6",
    "Accent1",
    "Accent2",
    "Accent3",
    "Accent4",
    "Accent5",
    "Accent6",
    "Comma",
    "Comma [0]",
    "Currency",
    "Currency [0]",
    "Percent",
];

fn cell_style(s: &mut Session, p: &Json) -> Result<Json> {
    let name = str_param(p, "name").unwrap_or("Normal").to_string();
    let d = s.doc()?;
    let style =
        d.wb.cell_styles
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(&name))
            .map(|(_, s)| s.clone())
            .or_else(|| builtin_cell_style(&name, &d.wb.theme));
    let Some(style) = style else { return Err(bad("style.apply", format!("unknown cell style `{name}`"))) };
    // Number-format styles only change the number format.
    let only_fmt = matches!(name.as_str(), "Comma" | "Comma [0]" | "Currency" | "Currency [0]" | "Percent");
    apply_style(s, p, move |st| {
        if only_fmt {
            st.num_fmt = style.num_fmt.clone();
        } else {
            let keep_fmt = st.num_fmt.clone();
            *st = style.clone();
            if style.num_fmt.as_str() == "General" {
                st.num_fmt = keep_fmt;
            }
        }
    })
}

// ---------------------------------------------------------------- sizes

/// The rows (`"2:5"`, `"9"`, `"2:3,7"`, a row number) or columns (`"B:D"`, `"C"`, `"A,C:D"`) a
/// size command sets, as first and last indexes; default: the selection's.
pub fn line_targets(s: &Session, p: &Json, rows: bool) -> Result<Vec<(u32, u32)>> {
    let (key, other) = if rows { ("rows", "cols") } else { ("cols", "rows") };
    let span = |r: RangeRef| if rows { (r.start.row, r.end.row) } else { (r.start.col, r.end.col) };
    match p.get(key) {
        None | Some(Json::Null) if p.get(other).is_some_and(|given| !given.is_null()) => {
            Err(bad(other, format!("this command takes `{key}`, not `{other}`")))
        }
        None | Some(Json::Null) => Ok(s.doc()?.selection.ranges.iter().map(|r| span(*r)).collect()),
        Some(Json::Number(n)) if rows => match n.as_u64() {
            Some(row @ 1..=0x10_0000) => Ok(vec![(row as u32 - 1, row as u32 - 1)]),
            _ => Err(bad(key, format!("not a row number: {n}"))),
        },
        // The sheet, when the lines name it (`Data!2:5`), is [`line_sheet`]'s.
        Some(Json::String(t)) => areas(key, t)?
            .1
            .into_iter()
            .map(|part| {
                let part = part.trim();
                // A single row or column is the span from it to itself.
                let whole = if part.contains(':') { part.to_string() } else { format!("{part}:{part}") };
                // Rows are named by numbers, columns by letters (a cell range names both).
                let names = if rows { part.contains(|c: char| c.is_ascii_digit()) } else { part.contains(|c: char| c.is_ascii_alphabetic()) };
                names.then(|| RangeRef::parse(&whole)).flatten().map(span).ok_or_else(|| {
                    let example = if rows { "\"9\", \"2:5\" or \"2:3,7\"" } else { "\"C\", \"B:D\" or \"A,C:D\"" };
                    bad(key, format!("not {} like {example}: {part}", if rows { "rows" } else { "columns" }))
                })
            })
            .collect(),
        Some(other) => Err(bad(key, format!("expected a string like \"2:5\", got {other}"))),
    }
}

/// The sheet a command on whole rows or columns acts on (their size, hiding them): the one the call
/// names, by `sheet` or in its rows or columns (`Data!2:5`), else the active one.
fn line_sheet(s: &Session, p: &Json) -> Result<usize> {
    match call_sheet(s.doc()?, p)? {
        Some(sheet) => Ok(sheet),
        None => Ok(s.doc()?.wb.active_sheet),
    }
}

/// The sheet is protected and its rows (columns when `rows` is false) may not be formatted: they keep their size, and
/// stay hidden or shown.
pub(super) fn keeps_lines(sheet: &Sheet, rows: bool) -> bool {
    sheet.protection.as_ref().is_some_and(|may| !if rows { may.format_rows } else { may.format_columns })
}

/// Refuses a command that sizes, hides or shows rows (or columns) of a sheet that keeps them.
fn check_lines(s: &Session, sheet: usize, rows: bool) -> Result<()> {
    match s.doc()?.wb.sheet(sheet) {
        Some(sheet) if keeps_lines(sheet, rows) => Err(EngineError::Other(super::PROTECTED.into())),
        _ => Ok(()),
    }
}

/// The most a row's height and a column's width may be, in points.
const MAX_ROW_HEIGHT: f64 = 409.5;
const MAX_COL_WIDTH: f64 = 1350.0;

/// `row.setHeight`: `height` in points, the kit's length unit, as `file.inspect` reads it back
/// (the engine keeps rows in pixels at 96 dpi).
fn row_height(s: &mut Session, p: &Json) -> Result<Json> {
    let pt = f64_param(p, "height").ok_or_else(|| bad("row.setHeight", "missing `height`"))?;
    if !(0.0..=MAX_ROW_HEIGHT).contains(&pt) {
        return Err(EngineError::Other(format!("Row height must be between 0 and {MAX_ROW_HEIGHT} points.")));
    }
    let h = kition_sheet_model::forms::pt_to_px(pt);
    let si = line_sheet(s, p)?;
    let lines = line_targets(s, p, true)?;
    check_lines(s, si, true)?;
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        let mut turned = false;
        for (a, b) in lines {
            for r in a..=b.min(a.saturating_add(1_048_575)) {
                let e = sh.rows.entry(r).or_default();
                turned |= e.hidden != (h == 0.0);
                e.size = Some(h);
                e.hidden = h == 0.0;
                e.custom = true;
            }
        }
        cx.rows_turned |= turned;
        Ok(Json::Null)
    })
}

/// `column.setWidth`: `width` in points, as `file.inspect` reads it back (the engine keeps
/// columns in pixels at 96 dpi).
fn col_width(s: &mut Session, p: &Json) -> Result<Json> {
    let pt = f64_param(p, "width").ok_or_else(|| bad("column.setWidth", "missing `width`"))?;
    if !(0.0..=MAX_COL_WIDTH).contains(&pt) {
        return Err(EngineError::Other(format!("Column width must be between 0 and {MAX_COL_WIDTH} points.")));
    }
    let w = kition_sheet_model::forms::pt_to_px(pt);
    let si = line_sheet(s, p)?;
    let lines = line_targets(s, p, false)?;
    check_lines(s, si, false)?;
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        for (a, b) in lines {
            for c in a..=b {
                let e = sh.cols.entry(c).or_default();
                e.size = Some(w);
                e.hidden = w == 0.0;
            }
        }
        Ok(Json::Null)
    })
}

/// A column width in characters (of the default font's digit width, 7 px) → pixels.
pub fn chars_to_px(c: f64) -> f64 {
    if c <= 0.0 {
        0.0
    } else if c < 1.0 {
        (c * 12.0).round()
    } else {
        (c * 7.0 + 5.0).round()
    }
}

/// A column width in pixels → characters of the default font's digit width (what the editor shows
/// beside the width while a column is resized).
pub fn px_to_chars(px: f64) -> f64 {
    if px <= 12.0 { (px / 12.0 * 100.0).round() / 100.0 } else { ((px - 5.0) / 7.0 * 100.0 + 0.5).trunc() / 100.0 }
}

/// Approximate text width in pixels, from average glyph widths, for fonts `metrics` has no table
/// for.
pub fn approx_text_width(text: &str, size: f32, bold: bool) -> f32 {
    let mut w = 0.0;
    for c in text.chars() {
        w += match c {
            'i' | 'l' | 'j' | '\'' | '.' | ',' | ':' | ';' | '!' | '|' => 0.28,
            'f' | 't' | 'r' | 'I' | ' ' | '(' | ')' | '-' => 0.38,
            'm' | 'w' | 'M' | 'W' => 0.85,
            c if c.is_ascii_uppercase() => 0.65,
            c if c.is_ascii_digit() => 0.56,
            c if c.is_ascii() => 0.52,
            _ => 1.0,
        };
    }
    w * size * if bold { 1.07 } else { 1.0 } * 96.0 / 72.0
}

fn autofit_cols(s: &mut Session, p: &Json) -> Result<Json> {
    let si = line_sheet(s, p)?;
    let lines = line_targets(s, p, false)?;
    check_lines(s, si, false)?;
    edit(s, |cx| {
        let Some(sh) = cx.wb.sheet(si) else { return Ok(Json::Null) };
        let mut widths = Vec::new();
        let used = sh.used_range();
        for (a, b) in lines {
            for c in a..=b.min(a + 16383) {
                let Some(u) = used else { continue };
                let col = RangeRef::new(CellRef::new(u.start.row, c), CellRef::new(u.end.row, c));
                let mut max: f32 = 0.0;
                for (cell, _) in sh.cells.iter_range(col) {
                    if sh.merge_at(cell).is_some_and(|m| !m.is_single()) {
                        continue;
                    }
                    let st = cx.wb.styles.get(sh.style_id(cell));
                    let text = crate::display::cell_text(&cx.wb, sh, cell);
                    for line in text.lines() {
                        max = max.max(crate::metrics::text_width(line, &st.font) + 6.0 + st.align.indent as f32 * 9.0);
                    }
                }
                if max > 0.0 {
                    widths.push((c, max.clamp(8.0, 1785.0)));
                }
            }
        }
        let sh = cx.sheet_mut(si)?;
        for (c, w) in widths {
            let e = sh.cols.entry(c).or_default();
            e.size = Some(w.ceil());
            e.hidden = false;
        }
        Ok(Json::Null)
    })
}

fn autofit_rows(s: &mut Session, p: &Json) -> Result<Json> {
    let si = line_sheet(s, p)?;
    let lines = line_targets(s, p, true)?;
    check_lines(s, si, true)?;
    edit(s, |cx| {
        for (a, b) in lines {
            let b = b.min(a + 100_000);
            if let Some(sh) = cx.wb.sheet_mut(si) {
                for r in a..=b {
                    if let Some(e) = sh.rows.get_mut(&r) {
                        cx.rows_turned |= e.hidden;
                        e.custom = false;
                        e.hidden = false;
                    }
                }
            }
            cx.fit_rows.extend((a..=b).map(|r| (si, r)));
        }
        Ok(Json::Null)
    })
}

/// `column.setDefaultWidth`: `width` in points, as `column.setWidth` takes it and `file.inspect`
/// reads it back (`defaultColumnWidth`).
fn default_width(s: &mut Session, p: &Json) -> Result<Json> {
    let pt = f64_param(p, "width").ok_or_else(|| bad("column.setDefaultWidth", "missing `width`"))?;
    if !(0.0..=MAX_COL_WIDTH).contains(&pt) {
        return Err(EngineError::Other(format!("Column width must be between 0 and {MAX_COL_WIDTH} points.")));
    }
    check_lines(s, s.doc()?.wb.active_sheet, false)?;
    edit(s, |cx| {
        let si = cx.sheet_index();
        cx.sheet_mut(si)?.default_col_width = kition_sheet_model::forms::pt_to_px(pt);
        Ok(Json::Null)
    })
}

fn hide(s: &mut Session, p: &Json, rows: bool, on: bool) -> Result<Json> {
    let si = line_sheet(s, p)?;
    let lines = line_targets(s, p, rows)?;
    check_lines(s, si, rows)?;
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        for (a, b) in lines {
            // Unhiding a single selected line also reveals hidden neighbours (the lines
            // on both sides need not be selected).
            let (a, b) = if !on && a == b { (a.saturating_sub(1), b + 1) } else { (a, b) };
            for i in a..=b.min(a.saturating_add(1_048_575)) {
                let map = if rows { &mut sh.rows } else { &mut sh.cols };
                if on {
                    map.entry(i).or_default().hidden = true;
                } else if let Some(e) = map.get_mut(&i) {
                    e.hidden = false;
                    if e.size == Some(0.0) {
                        e.size = None;
                    }
                }
            }
        }
        cx.structural = true; // SUBTOTAL(10x) depends on hidden rows
        Ok(Json::Null)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_steps() {
        let v = kition_sheet_core::Value::Number(1.5);
        assert_eq!(adjust_decimals("General", &v, 1), "0.00");
        assert_eq!(adjust_decimals("General", &v, -1), "0");
        assert_eq!(adjust_decimals("0", &v, 1), "0.0");
        assert_eq!(adjust_decimals("0.00", &v, -1), "0.0");
        assert_eq!(adjust_decimals("0.0", &v, -1), "0");
        assert_eq!(adjust_decimals("#,##0.00;[Red]-#,##0.00", &v, 1), "#,##0.000;[Red]-#,##0.000");
        assert_eq!(adjust_decimals("0%", &v, 1), "0.0%");
    }

    #[test]
    fn width_units() {
        assert_eq!(chars_to_px(8.43), 64.0);
        assert!((px_to_chars(64.0) - 8.43).abs() < 0.01);
    }
}
