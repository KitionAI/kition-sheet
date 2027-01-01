//! View tab (sheet view state that's saved with the file) and Page Layout settings.

use kition_sheet_core::CellRef;
use kition_sheet_model::{Color, Orientation};
use serde_json::{Value as Json, json};

use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "view.freezePanes",
            "Freeze Panes",
            ["View", "Window", "Freeze Panes"],
            None,
            "{cell?: \"B2\" (rows above and columns left of it freeze), top?: \"A11\" (the view's top-left cell: the panes start there, rows above and columns left of it stay out of view, as a scrolled view freezes), sheet?}",
            has_doc,
            freeze_panes
        ),
        cmd!("view.freezeTopRow", "Freeze Top Row", ["View", "Window", "Freeze Panes"], None, "{top?: \"A11\", sheet?}", has_doc, |s, p| {
            let si = view_sheet(s, p)?;
            set_freeze_at(s, si, Some((1, 0)), top_param(p))
        }),
        cmd!("view.freezeFirstColumn", "Freeze First Column", ["View", "Window", "Freeze Panes"], None, "{top?: \"D1\", sheet?}", has_doc, |s, p| {
            let si = view_sheet(s, p)?;
            set_freeze_at(s, si, Some((0, 1)), top_param(p))
        }),
        cmd!(
            "view.freezeRows",
            "Freeze to Current Row",
            ["View", "Window", "Freeze Panes"],
            None,
            "{cell?: \"C5\", top?: \"A11\", sheet?} (the rows above it freeze, no columns; 冻结至第 4 行)",
            has_doc,
            |s, p| freeze_lines(s, p, true)
        ),
        cmd!(
            "view.freezeColumns",
            "Freeze to Current Column",
            ["View", "Window", "Freeze Panes"],
            None,
            "{cell?: \"C5\", top?: \"A11\", sheet?} (the columns left of it freeze, no rows; 冻结至第 B 列)",
            has_doc,
            |s, p| freeze_lines(s, p, false)
        ),
        cmd!("view.unfreezePanes", "Unfreeze Panes", ["View", "Window", "Freeze Panes"], None, "{sheet?}", has_doc, |s, p| {
            let si = view_sheet(s, p)?;
            set_freeze(s, si, None)
        }),
        cmd!("view.gridlines", "Gridlines", ["View", "Show"], None, "{showGridlines?, sheet?}", has_doc, |s, p| sheet_flag(s, p, "gridlines")),
        cmd!(
            "view.gridlineColor",
            "Gridline Color",
            ["View", "Show"],
            None,
            "{color: {rgb?: hex, auto?: bool}, sheet?} (the sheet's gridlines, default the active sheet's; saved with it; color: {\"rgb\": \"#3366FF\"} or {\"auto\": true}) → {color, xlsxColor?: color (what an .xlsx file keeps, when another)}",
            has_doc,
            gridline_color
        ),
        cmd!(
            noundo "view.focusCell",
            "Focus Cell",
            ["View", "Show"],
            None,
            "{focusCell?, color?: \"#RRGGBB\"} (without `focusCell` or `color`: toggles) → {focusCell, color}; highlights the selection's rows and columns (高亮行列, the person's view, not saved with the workbook)",
            always,
            focus_cell
        ),
        cmd!("view.headings", "Headings", ["View", "Show"], None, "{showHeadings?, sheet?}", has_doc, |s, p| sheet_flag(s, p, "headings")),
        cmd!(
            noundo "view.formulaBar",
            "Formula Bar",
            ["View", "Show"],
            None,
            "{showFormulaBar?} (without it: toggles) → {showFormulaBar}; the person's view, not saved with the workbook",
            always,
            formula_bar
        ),
        cmd!("view.showZeros", "Show Zeros", [], None, "{showZeros?, sheet?}", has_doc, |s, p| sheet_flag(s, p, "zeros")),
        cmd!(
            "view.rightToLeft",
            "Sheet Right-to-Left",
            ["Page Layout", "Sheet Options"],
            None,
            "{rightToLeft?, sheet?}",
            has_doc,
            |s, p| sheet_flag(s, p, "rtl")
        ),
        cmd!("view.zoom", "Zoom", ["View", "Zoom"], None, "{zoom: 0.1..4 (a ratio, 1 is 100%), sheet?} → {zoom}", has_doc, zoom),
        cmd!(
            "view.zoomToSelection",
            "Zoom to Selection",
            ["View", "Zoom"],
            None,
            "{range?: \"B2:F20\" (default the selection), sheet?, viewWidth?, viewHeight?}",
            has_doc,
            zoom_selection
        ),
        cmd!(noundo "view.zoomIn", "Zoom In", [], None, "{sheet?} → {zoom}: the next multiple of 10% up, at most 400%", has_doc, |s, p| zoom_step(s, p, 1)),
        cmd!(noundo "view.zoomOut", "Zoom Out", [], None, "{sheet?} → {zoom}: the next multiple of 10% down, at least 10%", has_doc, |s, p| zoom_step(s, p, -1)),
        cmd!(noundo "view.zoomToFit", "Fit", [], None, "{sheet?} → {zoom}: 1, 100% (a sheet has no page to fit; fitting the whole grid would make it a dot)", has_doc, |s, p| zoom_to(s, p, 1.0)),
        cmd!(noundo "view.zoomToActual", "Actual Size", [], None, "{sheet?} → {zoom}: 1, 100%", has_doc, |s, p| zoom_to(s, p, 1.0)),
        cmd!(
            "page.orientation",
            "Orientation",
            ["Page Layout", "Page Setup"],
            None,
            "{orientation: portrait|landscape, sheet?}",
            has_doc,
            orientation
        ),
        cmd!(
            "page.size",
            "Size",
            ["Page Layout", "Page Setup"],
            None,
            "{paper: letter|legal|a4|a3|a5|tabloid|ledger|executive|b5|b4, sheet?}",
            has_doc,
            paper
        ),
        cmd!(
            "page.margins",
            "Margins",
            ["Page Layout", "Page Setup"],
            None,
            "{preset?: normal|wide|narrow, left?, right?, top?, bottom?, header?, footer? (points; 72 is an inch), sheet?}",
            has_doc,
            margins
        ),
        cmd!(
            "page.printArea",
            "Set Print Area",
            ["Page Layout", "Page Setup", "Print Area"],
            None,
            "{range?, clear?: bool, sheet?}",
            has_doc,
            print_area
        ),
        cmd!(
            "page.printTitles",
            "Print Titles",
            ["Page Layout", "Page Setup"],
            None,
            "{rows?: \"1:1\", cols?: \"A:A\", sheet?}",
            has_doc,
            print_titles
        ),
        cmd!(
            "page.scaleToFit",
            "Scale to Fit",
            ["Page Layout", "Scale to Fit"],
            None,
            "{scale?: 1 (a fraction: 0.1 to 4, 1 is 100%), width?: pages, height?: pages, sheet?}",
            has_doc,
            scale_fit
        ),
        cmd!("page.printGridlines", "Print Gridlines", ["Page Layout", "Sheet Options"], None, "{gridlines?, sheet?}", has_doc, |s, p| sheet_flag(
            s,
            p,
            "printGridlines"
        )),
        cmd!("page.printHeadings", "Print Headings", ["Page Layout", "Sheet Options"], None, "{headings?, sheet?}", has_doc, |s, p| sheet_flag(
            s,
            p,
            "printHeadings"
        )),
        cmd!(
            "page.breaks",
            "Breaks",
            ["Page Layout", "Page Setup"],
            None,
            "{insert?: bool, remove?: bool, reset?: bool, cell?, sheet?}",
            has_doc,
            breaks
        ),
        cmd!(
            "page.headerFooter",
            "Header & Footer",
            ["Insert", "Text"],
            None,
            "{header?: \"&C&P\", footer?: \"&CPage &P of &N\", sheet?}",
            has_doc,
            header_footer
        ),
        cmd!(
            "theme.set",
            "Themes",
            ["Page Layout", "Themes"],
            None,
            "{name: Classic|Slate|Meadow|Ember|Ocean|Orchid|Graphite, colors?: [{rgb: hex}], majorFont?, minorFont?} (colors: the twelve theme colours as colour objects {\"rgb\": \"#RRGGBB\"}, in the order light1, dark1, light2, dark2, accent1–6, hyperlink, followedHyperlink)",
            has_doc,
            theme
        ),
    ]
}

/// The sheet a view command acts on: the one `sheet`, or a `Sheet!` before its `cell` or `range`,
/// names, else the active one. `top` is a place on that sheet.
fn view_sheet(s: &Session, p: &Json) -> Result<usize> {
    let sheet = target_sheet(s, p)?;
    on_call_sheet(s, p, "top", sheet)?;
    beside(s, p, "top", sheet)?;
    Ok(sheet)
}

/// The view's top-left cell a freeze starts at (`top`), else the sheet's first cell.
fn top_param(p: &Json) -> CellRef {
    cell_param(p, "top").unwrap_or_default()
}

/// The frozen rows and columns above and left of `at`, counted from the view's top-left `top`
/// (a scrolled view freezes from its top-left); an axis where `at` is above or left
/// of `top` counts from the sheet's start.
fn counted(at: CellRef, top: CellRef) -> ((u32, u32), CellRef) {
    let row = if at.row > top.row { top.row } else { 0 };
    let col = if at.col > top.col { top.col } else { 0 };
    ((at.row - row, at.col - col), CellRef::new(row, col))
}

fn freeze_panes(s: &mut Session, p: &Json) -> Result<Json> {
    let si = view_sheet(s, p)?;
    let d = s.doc()?;
    let sh = d.wb.sheet(si).ok_or(EngineError::NoDocument)?;
    if sh.freeze.is_some() && p.get("cell").is_none() {
        // The view stays where it is.
        let top = sh.view_top_left;
        return set_freeze_at(s, si, None, top);
    }
    let at = cell_param(p, "cell").unwrap_or(d.selection.active);
    let ((rows, cols), top) = counted(at, top_param(p));
    set_freeze_at(s, si, if rows == 0 && cols == 0 { None } else { Some((rows, cols)) }, top)
}

/// Freezes the rows above the active cell (or `cell`), or the columns left of it, alone
/// (冻结至第 4 行 and 冻结至第 B 列 replace any frozen panes).
fn freeze_lines(s: &mut Session, p: &Json, rows: bool) -> Result<Json> {
    let id = if rows { "view.freezeRows" } else { "view.freezeColumns" };
    let si = view_sheet(s, p)?;
    let at = cell_param(p, "cell").unwrap_or(s.doc()?.selection.active);
    let ((r, c), top) = counted(at, top_param(p));
    let f = if rows { (r, 0) } else { (0, c) };
    if f == (0, 0) {
        return Err(bad(
            id,
            if rows { "there are no rows above the active cell to freeze" } else { "there are no columns left of the active cell to freeze" },
        ));
    }
    set_freeze_at(s, si, Some(f), top)
}

/// Freezes (or with `None` unfreezes) the panes of sheet `si`.
fn set_freeze(s: &mut Session, si: usize, f: Option<(u32, u32)>) -> Result<Json> {
    edit(s, |cx| {
        cx.sheet_mut(si)?.freeze = f;
        Ok(json!({"freeze": f}))
    })
}

/// Freezes `f` rows and columns from the view's top-left cell `top` (the sheet view's top-left
/// cell, `topLeftCell` in the file): the rows above it and the columns left of it are out of view
/// while the panes are frozen. On sheet `si`.
fn set_freeze_at(s: &mut Session, si: usize, f: Option<(u32, u32)>, top: CellRef) -> Result<Json> {
    let top = CellRef::new(top.row.min(kition_sheet_core::MAX_ROWS - 1), top.col.min(kition_sheet_core::MAX_COLS - 1));
    let f = f.map(|(r, c)| (r.min(kition_sheet_core::MAX_ROWS - 1 - top.row), c.min(kition_sheet_core::MAX_COLS - 1 - top.col)));
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        sh.freeze = f;
        sh.view_top_left = top;
        Ok(json!({"freeze": f, "top": top.a1()}))
    })
}

fn sheet_flag(s: &mut Session, p: &Json, which: &str) -> Result<Json> {
    let si = view_sheet(s, p)?;
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        let slot = match which {
            "gridlines" => &mut sh.show_gridlines,
            "headings" => &mut sh.show_headings,
            "zeros" => &mut sh.show_zeros,
            "rtl" => &mut sh.right_to_left,
            "printGridlines" => &mut sh.print.gridlines,
            _ => &mut sh.print.headings,
        };
        // The parameter, and the answer, is the stored setting's name.
        let param = match which {
            "gridlines" => "showGridlines",
            "headings" => "showHeadings",
            "zeros" => "showZeros",
            "rtl" => "rightToLeft",
            "printGridlines" => "gridlines",
            _ => "headings",
        };
        *slot = bool_param(p, param).unwrap_or(!*slot);
        Ok(json!({ param: *slot }))
    })
}

/// A sheet's gridline colour (`auto`: the automatic grey); `sheet`, default the active one. Answers
/// the colour, and `xlsxColor` where an .xlsx file keeps another ([`kition_sheet_xlsx::gridline_color`]).
fn gridline_color(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "view.gridlineColor";
    let given = p.get("color").ok_or_else(|| bad(CMD, "give `color`: a colour object such as {\"rgb\": \"#3366FF\"}, or {\"auto\": true}"))?;
    // Gridlines are an RGB value (or automatic): a theme colour is refused, not resolved.
    let color = match super::format::cell_colour(CMD, "color", given)? {
        Color::Auto => None,
        Color::Rgb(v) => Some(v),
        Color::Theme(..) => {
            return Err(bad(CMD, format!("`color`: gridlines take an RGB colour ({{\"rgb\": \"#3366FF\"}}) or {{\"auto\": true}}, not {given}")));
        }
    };
    let si = view_sheet(s, p)?;
    edit(s, |cx| {
        cx.sheet_mut(si)?.grid_color = color;
        let mut answer = json!({"color": color.map_or(Color::Auto, Color::Rgb)});
        // What an .xlsx file holds instead: which file the workbook is saved as is not known here.
        if let Some(kept) = color.map(kition_sheet_xlsx::gridline_color).filter(|kept| Some(*kept) != color) {
            answer["xlsxColor"] = json!(Color::Rgb(kept));
        }
        Ok(answer)
    })
}

/// `#RRGGBB` (or `RRGGBB`) as 0xRRGGBB: the person's Focus Cell colour, a preference, not the
/// document's.
fn hex_color(text: &str) -> Option<u32> {
    let hex = text.trim().trim_start_matches('#');
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| u32::from_str_radix(hex, 16).ok()).flatten()
}

/// The twelve theme colours a command gives: colour objects with an RGB value (`{"rgb": "#4472C4"}`),
/// as `theme.set` answers them; a theme colour is defined, not taken from the theme.
fn theme_colours(v: &Json) -> Result<[u32; 12]> {
    const CMD: &str = "theme.set";
    let list = v
        .as_array()
        .filter(|a| a.len() == 12)
        .ok_or_else(|| bad(CMD, format!("`colors` lists the 12 theme colours as colour objects ({{\"rgb\": \"#4472C4\"}}), got {v}")))?;
    let mut out = [0u32; 12];
    for (i, c) in list.iter().enumerate() {
        out[i] = match super::format::cell_colour(CMD, &format!("colors[{i}]"), c)? {
            Color::Rgb(rgb) => rgb,
            _ => return Err(bad(CMD, format!("`colors[{i}]`: a theme colour is an RGB value ({{\"rgb\": \"#4472C4\"}}), not {c}"))),
        };
    }
    Ok(out)
}

/// Highlights the rows and columns of the selection (高亮行列, Focus Cell) in a
/// colour. Like the formula bar it is the person's view: the workbook does not change.
fn focus_cell(s: &mut Session, p: &Json) -> Result<Json> {
    if let Some(text) = str_param(p, "color") {
        let color = hex_color(text).ok_or_else(|| bad("view.focusCell", format!("not a colour: `{text}`")))?;
        s.prefs.focus_color = format!("#{color:06X}");
    }
    s.prefs.focus_cell = match bool_param(p, "focusCell") {
        Some(on) => on,
        // A colour alone keeps it as it is; nothing toggles it.
        None if p.get("color").is_some() => s.prefs.focus_cell,
        None => !s.prefs.focus_cell,
    };
    Ok(json!({"focusCell": s.prefs.focus_cell, "color": s.prefs.focus_color}))
}

/// Shows or hides the formula bar. It is the person's view of every
/// workbook: the workbook does not change (no undo step, nothing to save).
fn formula_bar(s: &mut Session, p: &Json) -> Result<Json> {
    s.prefs.formula_bar = bool_param(p, "showFormulaBar").unwrap_or(!s.prefs.formula_bar);
    Ok(json!({"showFormulaBar": s.prefs.formula_bar}))
}

fn zoom(s: &mut Session, p: &Json) -> Result<Json> {
    let ratio = match p.get("zoom") {
        None | Some(Json::Null) => return Err(bad("view.zoom", "missing `zoom`: a ratio from 0.1 to 4 (1 is 100%)")),
        Some(v) => v
            .as_f64()
            .filter(|z| (0.1..=4.0).contains(z))
            .ok_or_else(|| bad("view.zoom", format!("`zoom` is a ratio from 0.1 to 4 (1 is 100%), got {v}")))?,
    };
    let si = view_sheet(s, p)?;
    let z = (ratio * 100.0).round() as u16;
    s.doc_mut()?.beside_the_file(|wb| {
        if let Some(sheet) = wb.sheet_mut(si) {
            sheet.zoom = z;
        }
    });
    Ok(json!({"zoom": f64::from(z) / 100.0}))
}

/// Zoom In and Zoom Out: the next multiple of 10% up or down from the sheet's zoom (`sheet`,
/// default the active one).
fn zoom_step(s: &mut Session, p: &Json, direction: i32) -> Result<Json> {
    let si = view_sheet(s, p)?;
    let now = i32::from(s.doc()?.wb.sheet(si).map_or(100, |sh| sh.zoom));
    let next = if direction > 0 { (now / 10 + 1) * 10 } else { ((now + 9) / 10 - 1) * 10 };
    zoom(s, &json!({"zoom": f64::from(next.clamp(10, 400)) / 100.0, "sheet": si}))
}

/// Sets the zoom of the sheet `p` names (default the active one) to `ratio`.
fn zoom_to(s: &mut Session, p: &Json, ratio: f64) -> Result<Json> {
    let si = view_sheet(s, p)?;
    zoom(s, &json!({"zoom": ratio, "sheet": si}))
}

/// Zooms the sheet so that `range` (default the selection) fills the view.
fn zoom_selection(s: &mut Session, p: &Json) -> Result<Json> {
    let si = view_sheet(s, p)?;
    let r = if p.get("range").is_some() { target_range(s, p)? } else { s.doc()?.selection.current() };
    let d = s.doc()?;
    let sh = d.wb.sheet(si).ok_or(EngineError::NoDocument)?;
    let w = (sh.col_left(r.end.col + 1) - sh.col_left(r.start.col)).max(1.0);
    let h = (sh.row_top(r.end.row + 1) - sh.row_top(r.start.row)).max(1.0);
    let vw = f64_param(p, "viewWidth").unwrap_or(1200.0);
    let vh = f64_param(p, "viewHeight").unwrap_or(700.0);
    let z = ((vw / w).min(vh / h) * 100.0).clamp(10.0, 400.0).floor();
    zoom(s, &json!({"zoom": z / 100.0, "sheet": si}))
}

fn orientation(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    let o = word_param(
        "page.orientation",
        p,
        "orientation",
        &[("portrait", Orientation::Portrait), ("landscape", Orientation::Landscape)],
        Orientation::Portrait,
    )?;
    edit(s, |cx| {
        cx.sheet_mut(si)?.print.orientation = o;
        Ok(Json::Null)
    })
}

fn paper(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    let paper = word_param("page.size", p, "paper", super::print::PAPERS, "A4")?.to_owned();
    edit(s, |cx| {
        cx.sheet_mut(si)?.print.paper = paper.clone();
        Ok(Json::Null)
    })
}

fn margins(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    let preset = word_param(
        "page.margins",
        p,
        "preset",
        &[
            ("normal", Some([0.7, 0.7, 0.75, 0.75, 0.3, 0.3])),
            ("wide", Some([1.0, 1.0, 1.0, 1.0, 0.5, 0.5])),
            ("narrow", Some([0.25, 0.25, 0.75, 0.75, 0.3, 0.3])),
        ],
        None,
    )?;
    edit(s, |cx| {
        let m = &mut cx.sheet_mut(si)?.print.margins;
        if let Some(pr) = preset {
            *m = pr;
        }
        // Points, as the sheet stores margins (kept in inches: the file's unit).
        for (i, k) in ["left", "right", "top", "bottom", "header", "footer"].iter().enumerate() {
            if let Some(v) = f64_param(p, k)
                && let Some(slot) = m.get_mut(i)
            {
                *slot = (v.clamp(0.0, 1440.0) / 72.0) as f32;
            }
        }
        Ok(Json::Null)
    })
}

fn print_area(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    let clear = bool_param(p, "clear").unwrap_or(false);
    let r = target_range(s, p)?;
    edit(s, |cx| {
        super::print::set_print_areas(cx, si, (!clear).then_some(r))?;
        Ok(Json::Null)
    })
}

fn print_titles(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    // Left out (or null) is none; a value that is not rows ("1:2") or columns ("A:B") is refused.
    let lines = |key: &str, rows: bool| -> Result<Option<(u32, u32)>> {
        let example = if rows { "rows such as \"1:2\"" } else { "columns such as \"A:B\"" };
        match p.get(key) {
            None | Some(Json::Null) => Ok(None),
            Some(Json::String(text)) if text.contains(':') => lines_named(key, text, rows).map(Some),
            Some(v) => Err(bad("page.printTitles", format!("`{key}` is {example}, got {v}"))),
        }
    };
    let (rows, cols) = (lines("rows", true)?, lines("cols", false)?);
    edit(s, |cx| {
        super::print::set_print_titles(cx, si, Some(rows), Some(cols))?;
        Ok(Json::Null)
    })
}

fn scale_fit(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    edit(s, |cx| {
        let pr = &mut cx.sheet_mut(si)?.print;
        // A fraction, as the sheet stores it (kept in percent: the file's unit).
        if let Some(sc) = f64_param(p, "scale").filter(|v| v.is_finite()) {
            pr.scale = (sc * 100.0).clamp(10.0, 400.0).round() as u16;
            pr.fit_to = None;
        }
        if p.get("width").is_some() || p.get("height").is_some() {
            pr.fit_to = Some((u32_param(p, "width").unwrap_or(0).min(32767) as u16, u32_param(p, "height").unwrap_or(0).min(32767) as u16));
        }
        Ok(Json::Null)
    })
}

fn breaks(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    let at = cell_param(p, "cell").unwrap_or(s.doc()?.selection.active);
    let insert = bool_param(p, "insert").unwrap_or(false);
    let remove = bool_param(p, "remove").unwrap_or(false);
    let reset = bool_param(p, "reset").unwrap_or(false);
    edit(s, |cx| {
        let pr = &mut cx.sheet_mut(si)?.print;
        if reset {
            pr.row_breaks.clear();
            pr.col_breaks.clear();
        } else if insert || !remove {
            if at.row > 0 && !pr.row_breaks.contains(&at.row) {
                pr.row_breaks.push(at.row);
                pr.row_breaks.sort_unstable();
            }
            if at.col > 0 && !pr.col_breaks.contains(&at.col) {
                pr.col_breaks.push(at.col);
                pr.col_breaks.sort_unstable();
            }
        } else {
            pr.row_breaks.retain(|r| *r != at.row);
            pr.col_breaks.retain(|c| *c != at.col);
        }
        Ok(Json::Null)
    })
}

fn header_footer(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    edit(s, |cx| {
        let pr = &mut cx.sheet_mut(si)?.print;
        if let Some(h) = str_param(p, "header") {
            pr.header = h.to_string();
        }
        if let Some(f) = str_param(p, "footer") {
            pr.footer = f.to_string();
        }
        Ok(Json::Null)
    })
}

/// Kition Sheet's own theme set (original palettes).
pub fn themes() -> Vec<(&'static str, [u32; 12])> {
    vec![
        ("Classic", [0xFFFFFF, 0x000000, 0xE8E8E8, 0x0E2841, 0x156082, 0xE97132, 0x196B24, 0x0F9ED5, 0xA02B93, 0x4EA72E, 0x467886, 0x96607D]),
        ("Slate", [0xFFFFFF, 0x1F2328, 0xEEF1F4, 0x3B4652, 0x4F6D8A, 0x8AA1B8, 0xC27C4C, 0x6F9A72, 0x9D6C9B, 0xD3B25A, 0x2F6FB0, 0x7A5C8F]),
        ("Meadow", [0xFFFFFF, 0x16241A, 0xEEF4EA, 0x2E4A33, 0x4D8B3F, 0x9BC53D, 0xE4B33A, 0x2E8C83, 0xC4643C, 0x7B6A9E, 0x2B7A57, 0x6E7F3A]),
        ("Ember", [0xFFFFFF, 0x2A1A14, 0xF6EEE8, 0x5A2E1E, 0xD9532B, 0xF2994A, 0xF2C94C, 0x8C3B2E, 0x4A6FA5, 0x6F8F4E, 0xB5472A, 0x8C6A5A]),
        ("Ocean", [0xFFFFFF, 0x0B1E2D, 0xE8F1F7, 0x123A5A, 0x1F78B4, 0x33A6CC, 0x52C7B8, 0x3B5BA5, 0xF2A65A, 0x8E6CB8, 0x1A6FA8, 0x6A7FB0]),
        ("Orchid", [0xFFFFFF, 0x24152B, 0xF3EDF6, 0x4B2C5E, 0x8E44AD, 0xC56CF0, 0xF78FB3, 0x3DC1D3, 0xF5CD79, 0x63CDDA, 0x7E3FA0, 0xB066B0]),
        ("Graphite", [0xFFFFFF, 0x111111, 0xEDEDED, 0x333333, 0x595959, 0x7F7F7F, 0xA5A5A5, 0x3C78D8, 0xCC4125, 0x6AA84F, 0x3C78D8, 0x8E7CC3]),
    ]
}

fn theme(s: &mut Session, p: &Json) -> Result<Json> {
    let name = str_param(p, "name").unwrap_or("Classic").to_string();
    let given = match p.get("colors") {
        None | Some(Json::Null) => None,
        Some(v) => Some(theme_colours(v)?),
    };
    let colors = given.or_else(|| themes().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(&name)).map(|(_, c)| c)).ok_or_else(|| {
        let names: Vec<&str> = themes().into_iter().map(|(n, _)| n).collect();
        bad("theme.set", format!("unknown theme `{name}`: `name` is one of {}, or `colors` lists 12 colour objects", names.join(", ")))
    })?;
    let major = str_param(p, "majorFont").map(str::to_string);
    let minor = str_param(p, "minorFont").map(str::to_string);
    edit(s, |cx| {
        cx.wb.theme.name = name.clone();
        cx.wb.theme.colors = colors;
        if let Some(m) = &major {
            cx.wb.theme.major_font = m.clone();
        }
        if let Some(m) = &minor {
            cx.wb.theme.minor_font = m.clone();
        }
        Ok(Json::Null)
    })
}

#[allow(dead_code)]
fn unused(_: CellRef) {}
