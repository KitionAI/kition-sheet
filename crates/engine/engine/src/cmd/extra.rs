//! More ribbon commands: Chart Design and Format, object arrangement, workbook views, table
//! tools, Get Data, cell checkboxes, theme colours and fonts.

use kition_office_core::Xfrm;
use kition_office_core::chart::LegendPos;
use kition_sheet_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef, Value};
use kition_sheet_model::*;
use serde_json::{Value as Json, json};

use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        // Chart Design / Format
        cmd!(
            "chart.addElement",
            "Add Chart Element",
            ["Chart Design", "Chart Layouts"],
            None,
            "{chart?, element: title|legend|dataLabels|gridlines|axisTitles|smooth, shown?: bool, position?: bottom|top|left|right}",
            has_doc,
            add_element
        ),
        cmd!("chart.quickLayout", "Quick Layout", ["Chart Design", "Chart Layouts"], None, "{chart?, layout: 1..6}", has_doc, quick_layout),
        cmd!(
            "chart.changeColors",
            "Change Colors",
            ["Chart Design", "Chart Styles"],
            None,
            "{chart?, palette?: colorful|monochrome|accent1..accent6, colors?: [{rgb?: hex, theme?: string, alpha?: number, mods?: json}]} (a pie's or doughnut's slices take the colours in turn)",
            has_doc,
            change_colors
        ),
        cmd!(
            "chart.selectData",
            "Select Data…",
            ["Chart Design", "Data"],
            None,
            "{chart?, range: \"Sheet1!A1:D7\", byRows?: bool}",
            has_doc,
            select_data
        ),
        cmd!("chart.changeType", "Change Chart Type…", ["Chart Design", "Type"], None, "{chart?, kind, subtype?}", has_doc, |s, p| s
            .execute("chart.set", p.clone())),
        cmd!(
            "chart.move",
            "Move Chart…",
            ["Chart Design", "Location"],
            None,
            "{chart?, sheet?: name (moves to that sheet), at?: \"B2\"}",
            has_doc,
            move_chart
        ),
        cmd!(
            "chart.formatSelection",
            "Format Selection",
            ["Format", "Current Selection"],
            None,
            "{chart?, series?: index, color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}} (color: a colour object such as {\"rgb\": \"#4472C4\"}, null for none)",
            has_doc,
            format_series
        ),
        cmd!(
            "chart.shapeFill",
            "Shape Fill",
            ["Format", "Shape Styles"],
            None,
            "{kind?: series|shape (default series), chart?, id? (the shape), series?, color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}} (color: a colour object such as {\"rgb\": \"#4472C4\"}, null for none)",
            has_doc,
            shape_fill
        ),
        cmd!(
            "chart.shapeOutline",
            "Shape Outline",
            ["Format", "Shape Styles"],
            None,
            "{kind: shape, id?, color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}} (color: a colour object such as {\"rgb\": \"#4472C4\"}, null for none)",
            has_doc,
            shape_outline
        ),
        // Arrange
        cmd!(
            "arrange.bringForward",
            "Bring Forward",
            ["Page Layout", "Arrange"],
            None,
            "{kind: chart|image|shape, id, toFront?: bool}",
            has_doc,
            |s, p| arrange(s, p, true)
        ),
        cmd!(
            "arrange.sendBackward",
            "Send Backward",
            ["Page Layout", "Arrange"],
            None,
            "{kind: chart|image|shape, id, toBack?: bool}",
            has_doc,
            |s, p| arrange(s, p, false)
        ),
        cmd!(query "arrange.selectionPane", "Selection Pane", ["Page Layout", "Arrange"], None, "{} → objects on the sheet in stacking order", has_doc, selection_pane),
        cmd!(
            "arrange.align",
            "Align",
            ["Page Layout", "Arrange"],
            None,
            "{kind: chart|image|shape, ids: [..], horizontal?: left|center|right, vertical?: top|center|bottom} (one or both)",
            has_doc,
            align
        ),
        cmd!(
            "arrange.group",
            "Group",
            ["Page Layout", "Arrange"],
            None,
            "{kind, ids} (moves objects together: aligns their anchors to the first)",
            has_doc,
            |s, p| align(s, &super::format::merge_json(p.clone(), &json!({"horizontal": "left"})))
        ),
        cmd!(
            "arrange.rotate",
            "Rotate",
            ["Page Layout", "Arrange"],
            None,
            "{kind: shape, id, flip?: horizontal|vertical} (swaps width/height for 90° turns)",
            has_doc,
            rotate
        ),
        // Views
        cmd!(noundo "view.normal", "Normal", ["View", "Workbook Views"], None, "{}", has_doc, |s, _| set_view(s, "normal")),
        cmd!(noundo "view.pageLayout", "Page Layout", ["View", "Workbook Views"], None, "{}", has_doc, |s, _| set_view(s, "pageLayout")),
        cmd!(noundo "view.pageBreakPreview", "Page Break Preview", ["View", "Workbook Views"], None, "{}", has_doc, |s, _| set_view(s, "pageBreakPreview")),
        cmd!(noundo "view.customViews", "Custom Views…", ["View", "Workbook Views"], None, "{save?: name, show?: name, delete?: name} → list", has_doc, custom_views),
        cmd!(noundo "view.split", "Split", ["View", "Window"], None, "{} (toggles a split at the active cell; shown as frozen panes in this version)", has_doc, split),
        cmd!(noundo "view.newWindow", "New Window", ["View", "Window"], None, "{} opens a second window on the same workbook (a linked copy)", has_doc, new_window),
        cmd!(noundo "view.arrangeAll", "Arrange All", ["View", "Window"], None, "{}", has_doc, |_, _| ok()),
        cmd!(noundo "view.hideWindow", "Hide", ["View", "Window"], None, "{}", has_doc, hide_window),
        cmd!(noundo "view.unhideWindow", "Unhide…", ["View", "Window"], None, "{index?}", has_doc, unhide_window),
        cmd!(query "view.switchWindows", "Switch Windows", ["View", "Window"], None, "{} → open windows", always, switch_windows),
        cmd!(noundo "view.ruler", "Ruler", ["View", "Show"], None, "{showRuler?}", has_doc, |_, _| ok()),
        // Table tools
        cmd!("table.resize", "Resize Table", ["Table Design", "Properties"], None, "{table?, range: \"A1:F20\"}", has_doc, table_resize),
        cmd!("table.removeDuplicates", "Remove Duplicates", ["Table Design", "Tools"], None, "{table?, columns?}", has_doc, table_remove_duplicates),
        // Import data
        cmd!(
            "data.fromTextCsv",
            "From Text/CSV",
            ["Data", "Import Data"],
            None,
            "{path | text, delimiter?: \",\", sheet?: new sheet name} → {id (the new sheet's), sheet, table, tableName, rows, cols}: imports into a new sheet as a table",
            has_doc,
            from_csv
        ),
        cmd!(
            "data.getData",
            "Get Data",
            ["Data", "Import Data"],
            None,
            "{path | text | base64} (CSV/TSV/JSON array of objects) → new sheet table",
            has_doc,
            from_csv
        ),
        cmd!(
            "data.fromTableRange",
            "From Table/Range",
            ["Data", "Import Data"],
            None,
            "{range?} → {id (the new sheet's), sheet, table, tableName, rows, cols}: copies the table/range to a new sheet as a table",
            has_doc,
            from_table_range
        ),
        cmd!(query "data.queriesConnections", "Queries & Connections", ["Data", "Queries & Connections"], None, "{} → imported tables", has_doc, queries),
        // Scripts: for agents only, shown in no tab, menu or palette (owner, 2026-12-03).
        // Cell controls, themes, borders, styles
        cmd!(
            "checkbox.insert",
            "Checkbox",
            ["Insert", "Cell Controls"],
            None,
            "{range?} → {ids: [\"Sheet1!B2:B9\"]} (cells hold TRUE/FALSE and draw as checkboxes; Space toggles)",
            has_doc,
            checkbox
        ),
        cmd!("cell.toggleCheckbox", "Toggle Checkbox", [], Some("Space"), "{cell?}", has_doc, toggle_checkbox),
        cmd!(
            "theme.colors",
            "Colors",
            ["Page Layout", "Themes"],
            None,
            "{name: theme name | colors: [{rgb: hex}]} (colors: the twelve theme colours as colour objects {\"rgb\": \"#RRGGBB\"})",
            has_doc,
            theme_colors
        ),
        cmd!("theme.fonts", "Fonts", ["Page Layout", "Themes"], None, "{major, minor}", has_doc, theme_fonts),
        cmd!(
            "theme.effects",
            "Effects",
            ["Page Layout", "Themes"],
            None,
            "{name} (chart effects preset; stored with the theme name)",
            has_doc,
            |_, _| ok()
        ),
        cmd!(
            "page.background",
            "Background",
            ["Page Layout", "Page Setup"],
            None,
            "{path? | clear?: bool, sheet?: name or index (default the active sheet)} (sheet background picture)",
            has_doc,
            background
        ),
        cmd!(
            "format.drawBorder",
            "Draw Border",
            ["Home", "Font"],
            None,
            "{range, edge: top|bottom|left|right|outline|grid, style?, color?}",
            has_doc,
            draw_border
        ),
        cmd!("style.add", "New Cell Style…", ["Home", "Styles"], None, "{name, fromCell?: \"A1\" (default: active cell)}", has_doc, new_cell_style),
        cmd!(query "addIn.manage", "Add-ins", ["Home", "Add-ins"], None, "{} → Kition Sheet extends through the agent instead of add-ins", always, |_, _| Ok(json!({"addIns": [], "hint": "Use Kition's agent"}))),
        cmd!(query "formula.recentlyUsed", "Recently Used", ["Formulas", "Function Library"], None, "{} → recently used functions in this workbook", has_doc, recently_used),
        cmd!(query "formula.financial", "Financial", ["Formulas", "Function Library"], None, "{}", always, |s, _| s.execute("formula.functions", json!({"category": "financial"}))),
        cmd!(query "formula.logical", "Logical", ["Formulas", "Function Library"], None, "{}", always, |s, _| s.execute("formula.functions", json!({"category": "logical"}))),
        cmd!(query "formula.text", "Text", ["Formulas", "Function Library"], None, "{}", always, |s, _| s.execute("formula.functions", json!({"category": "text"}))),
        cmd!(query "formula.dateTime", "Date & Time", ["Formulas", "Function Library"], None, "{}", always, |s, _| s.execute("formula.functions", json!({"category": "dateTime"}))),
        cmd!(query "formula.lookupReference", "Lookup & Reference", ["Formulas", "Function Library"], None, "{}", always, |s, _| s.execute("formula.functions", json!({"category": "lookup"}))),
        cmd!(query "formula.mathTrig", "Math & Trig", ["Formulas", "Function Library"], None, "{}", always, |s, _| s.execute("formula.functions", json!({"category": "mathTrig"}))),
        cmd!(query "formula.moreFunctions", "More Functions", ["Formulas", "Function Library"], None, "{category?: statistical|engineering|information|database|compatibility|web|cube}", always, |s, p| {
            let category = given_text("formula.moreFunctions", p, "category")?.flatten().unwrap_or("statistical");
            s.execute("formula.functions", json!({ "category": category }))
        }),
        cmd!(
            "formula.useInFormula",
            "Use in Formula",
            ["Formulas", "Defined Names"],
            None,
            "{name} (inserts the name into the cell being edited)",
            has_doc,
            use_in_formula
        ),
        cmd!(query "formula.watchWindow", "Watch Window", ["Formulas", "Formula Auditing"], None, "{add?: \"Sheet1!B5\", remove?: \"…\"} → watched cells with current values", has_doc, watch_window),
    ]
}

fn find_chart(s: &Session, p: &Json) -> Result<(usize, usize)> {
    let d = s.doc()?;
    // A chart named by id is found on whichever sheet holds it.
    if let Some(id) = id_param("chart", p, "chart")? {
        return d
            .wb
            .sheets
            .iter()
            .enumerate()
            .find_map(|(si, sh)| sh.charts.iter().position(|c| c.id == id).map(|ci| (si, ci)))
            .ok_or_else(|| bad("chart", format!("`chart`: no chart {id} (drawing.describe lists the charts' ids)")));
    }
    let si = d.wb.active_sheet;
    let sh = d.wb.sheet(si).ok_or(EngineError::NoDocument)?;
    sh.charts.len().checked_sub(1).map(|i| (si, i)).ok_or_else(|| bad("chart", "no chart on this sheet"))
}

fn with_chart(s: &mut Session, p: &Json, f: impl FnOnce(&mut Chart) -> Result<()>) -> Result<Json> {
    let (si, ci) = find_chart(s, p)?;
    edit(s, |cx| {
        let sheet = cx.sheet_mut(si)?;
        if sheet.is_protected() {
            return Err(EngineError::Other(PROTECTED.into()));
        }
        let c = sheet.charts.get_mut(ci).ok_or_else(|| bad("chart", "no such chart"))?;
        f(c)?;
        Ok(json!({"chart": c.id}))
    })
}

fn add_element(s: &mut Session, p: &Json) -> Result<Json> {
    let el = str_param(p, "element").unwrap_or("title").to_string();
    let on = bool_param(p, "shown").unwrap_or(true);
    let pos = word_param(
        "chart.addElement",
        p,
        "position",
        &[("bottom", LegendPos::Bottom), ("top", LegendPos::Top), ("left", LegendPos::Left), ("right", LegendPos::Right)],
        LegendPos::Bottom,
    )?;
    with_chart(s, p, |c| {
        match el.as_str() {
            "title" => c.title = if on { c.title.clone().filter(|t| !t.is_empty()).or(Some("Chart Title".into())) } else { Some(String::new()) },
            "legend" => c.legend = on.then_some(pos),
            "dataLabels" => c.labels.value = on,
            "gridlines" => c.set_gridlines(on),
            "axisTitles" => {
                let x = on.then(|| c.x_title().unwrap_or("Axis Title").to_string());
                let y = on.then(|| c.y_title().unwrap_or("Axis Title").to_string());
                c.set_x_title(x);
                c.set_y_title(y);
            }
            "smooth" => {
                for s in &mut c.series {
                    s.smooth = on;
                }
            }
            other => {
                return Err(bad(
                    "chart.addElement",
                    format!("unknown element `{other}`: `element` is title, legend, dataLabels, gridlines, axisTitles or smooth"),
                ));
            }
        }
        Ok(())
    })
}

fn quick_layout(s: &mut Session, p: &Json) -> Result<Json> {
    let n = match p.get("layout") {
        None | Some(Json::Null) => 1,
        Some(v) => match v.as_u64() {
            Some(n @ 1..=6) => n as u32,
            _ => return Err(bad("chart.quickLayout", format!("`layout` is a layout number from 1 to 6, got {v}"))),
        },
    };
    with_chart(s, p, |c| {
        let (legend, labels, grid, axes) = match n {
            2 => (Some(LegendPos::Top), true, false, false),
            3 => (Some(LegendPos::Bottom), false, true, false),
            4 => (Some(LegendPos::Bottom), true, false, false),
            5 => (None, false, true, true),
            6 => (Some(LegendPos::Right), false, true, true),
            _ => (Some(LegendPos::Right), false, true, false),
        };
        c.legend = legend;
        c.labels.value = labels;
        c.set_gridlines(grid);
        let x = axes.then(|| c.x_title().unwrap_or("Axis Title").to_string());
        let y = axes.then(|| c.y_title().unwrap_or("Axis Title").to_string());
        c.set_x_title(x);
        c.set_y_title(y);
        Ok(())
    })
}

fn change_colors(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "chart.changeColors";
    let explicit: Option<Vec<stored::Color>> = match p.get("colors") {
        None | Some(Json::Null) => None,
        Some(Json::Array(list)) if !list.is_empty() => {
            Some(list.iter().enumerate().map(|(i, c)| colour_object(CMD, &format!("colors[{i}]"), c)).collect::<Result<_>>()?)
        }
        Some(other) => return Err(bad(CMD, format!("`colors` lists colour objects such as {{\"rgb\": \"#4472C4\"}}, got {other}"))),
    };
    let palette = str_param(p, "palette").unwrap_or("colorful").to_string();
    let accent = match palette.as_str() {
        "colorful" | "monochrome" => None,
        name => match name.strip_prefix("accent").and_then(|k| k.parse::<u8>().ok()).filter(|k| (1..=6).contains(k)) {
            Some(k) => Some(k),
            None => return Err(bad(CMD, format!("unknown palette `{name}`: colorful, monochrome or accent1 to accent6"))),
        },
    };
    // The colour of the `i`-th series (or slice).
    let color = move |i: usize| -> Option<stored::Color> {
        match &explicit {
            Some(cols) => cols.get(i % cols.len()).cloned(),
            None if palette == "monochrome" => Color::Theme(4, (-400 + (i.min(6) as i16 * 200)).clamp(-800, 800)).stored(),
            None => accent.and_then(|k| Color::Theme(3 + k, (-500 + i.min(6) as i16 * 250).clamp(-800, 800)).stored()),
        }
    };
    // A pie's or doughnut's slices take the colours (varied by point).
    let (si, ci) = find_chart(s, p)?;
    let d = s.doc()?;
    let points =
        d.wb.sheet(si)
            .and_then(|sh| sh.charts.get(ci))
            .filter(|c| Plot::of(c).is_pie())
            .map(|c| kition_sheet_chart::resolve(&d.wb, si, c).series.first().map(|s| s.values.len()).unwrap_or(0).min(10_000));
    with_chart(s, p, |c| {
        match points {
            Some(n) => {
                let points = (0..n).map(&color).collect::<Option<Vec<stored::Color>>>().unwrap_or_default();
                for se in &mut c.series {
                    se.fill = None;
                    se.points.clear();
                }
                // The slices' colours are the first series' points'.
                if let Some(first) = c.series.first_mut() {
                    first.points = points
                        .iter()
                        .enumerate()
                        .map(|(index, c)| stored::DataPoint { index, fill: Some(stored::Fill::Solid(c.clone())), ..Default::default() })
                        .collect();
                }
            }
            None => {
                for (i, se) in c.series.iter_mut().enumerate() {
                    se.fill = color(i).map(stored::Fill::Solid);
                }
            }
        }
        Ok(())
    })
}

fn select_data(s: &mut Session, p: &Json) -> Result<Json> {
    let range = str_param(p, "range").ok_or_else(|| bad("chart.selectData", "missing `range`"))?.to_string();
    let (sheet_name, body) = split_sheet(&range);
    let d = s.doc()?;
    let src_si = match sheet_name {
        Some(n) => d.wb.sheet_index(&n).ok_or_else(|| bad("chart.selectData", "no such sheet"))?,
        None => d.wb.active_sheet,
    };
    let r = RangeRef::parse(body).ok_or_else(|| bad("chart.selectData", "not a range"))?;
    let src = d.wb.sheet(src_si).ok_or(EngineError::NoDocument)?;
    let by_rows = bool_param(p, "byRows").unwrap_or(r.width() > r.height() + 1);
    let (si, ci) = find_chart(s, p)?;
    let chart = d.wb.sheet(si).and_then(|sh| sh.charts.get(ci)).ok_or(EngineError::NoDocument)?;
    let series = super::insert::series_for(&d.wb, src, r, by_rows, chart);
    let source = stored::CellRef::new(&format!("{}!{}", kition_sheet_formula::quote_sheet(&src.name), r.a1()));
    with_chart(s, p, move |c| {
        c.series = series;
        c.source = Some(source);
        c.by_rows = by_rows;
        Ok(())
    })
}

fn move_chart(s: &mut Session, p: &Json) -> Result<Json> {
    let (si, ci) = find_chart(s, p)?;
    let target = match p.get("sheet").and_then(Json::as_str) {
        Some(n) => Some(s.doc()?.wb.sheet_index(n).ok_or_else(|| bad("chart.move", "no such sheet"))?),
        None => None,
    };
    let workbook = &s.doc()?.wb;
    if [si, target.unwrap_or(si)].into_iter().any(|index| workbook.sheet(index).is_some_and(Sheet::is_protected)) {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let at = cell_param(p, "at");
    edit(s, |cx| {
        let mut chart = cx.sheet_mut(si)?.charts.remove(ci);
        if let Some(a) = at {
            chart.anchor.cell = a;
        }
        let dest = target.unwrap_or(si);
        cx.sheet_mut(dest)?.charts.push(chart);
        Ok(Json::Null)
    })
}

/// A colour object (`{"rgb": "#4472C4"}`, `{"theme": "accent1"}`, …) a chart or shape command gives
/// as `key` (`cmd` names the command in an error), as stored.
fn colour_object(cmd: &str, key: &str, v: &Json) -> Result<stored::Color> {
    let c = kition_office_core::model::color_param(v).map_err(|e| bad(cmd, format!("`{key}`: {e}")))?;
    stored::stored_colour(&c).map_err(|e| bad(cmd, format!("`{key}`: {}", e.0)))
}

/// A fill or pen colour: a colour object; absent or `null` is none; anything else is refused.
fn paint(cmd: &str, p: &Json) -> Result<Option<stored::Color>> {
    match p.get("color") {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(none)) if none == "none" => Err(bad(cmd, "`color`: no colour is `null`, not the string \"none\"")),
        Some(v) => colour_object(cmd, "color", v).map(Some),
    }
}

fn format_series(s: &mut Session, p: &Json) -> Result<Json> {
    let idx = u32_param(p, "series").unwrap_or(0) as usize;
    let color = paint("chart.formatSelection", p)?;
    with_chart(s, p, |c| {
        if let Some(se) = c.series.get_mut(idx) {
            se.fill = color.map(stored::Fill::Solid);
        }
        Ok(())
    })
}

fn shape_fill(s: &mut Session, p: &Json) -> Result<Json> {
    if word_param("chart.shapeFill", p, "kind", &[("series", false), ("shape", true)], false)? {
        let color = paint("chart.shapeFill", p)?.map_or(stored::Fill::None, stored::Fill::Solid);
        return with_shape(s, "chart.shapeFill", p, |sh| sh.fill = color);
    }
    format_series(s, p)
}

/// The pen `line` painted in `color` (no colour: no pen), its other members kept.
fn colored(line: &stored::Line, color: Option<stored::Color>) -> stored::Line {
    stored::Line { fill: Some(color.map_or(stored::Fill::None, stored::Fill::Solid)), ..line.clone() }
}

fn shape_outline(s: &mut Session, p: &Json) -> Result<Json> {
    let color = paint("chart.shapeOutline", p)?;
    with_shape(s, "chart.shapeOutline", p, |sh| sh.stroke = colored(&sh.stroke, color))
}

/// Changes shape `id` (`cmd` names the command), on whichever sheet holds it; without `id`, the
/// selected shape. Neither: refused, naming `id`.
fn with_shape(s: &mut Session, cmd: &str, p: &Json, f: impl FnOnce(&mut Shape)) -> Result<Json> {
    let id = match id_param("shape", p, "id")? {
        Some(id) => id,
        None => s.selected_shape.ok_or_else(|| bad(cmd, "give `id`: the shape's id (drawing.describe lists them); no shape is selected"))?,
    };
    let d = s.doc()?;
    let si = super::drawing::sheet_holding(&d.wb, id)
        .filter(|si| d.wb.sheet(*si).is_some_and(|sh| sh.shapes.iter().any(|x| x.id == id)))
        .ok_or_else(|| bad(cmd, format!("`id`: no shape {id} (drawing.describe lists the shapes' ids)")))?;
    if d.wb.sheet(si).is_some_and(Sheet::is_protected) {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?.shapes.iter_mut().find(|x| x.id == id).ok_or_else(|| bad(cmd, format!("`id`: no shape {id}")))?;
        f(sh);
        sh.drop_stale_kept();
        Ok(Json::Null)
    })
}

fn arrange(s: &mut Session, p: &Json, forward: bool) -> Result<Json> {
    let cmd = if forward { "arrange.bringForward" } else { "arrange.sendBackward" };
    let id = u32_param(p, "id").ok_or_else(|| bad(cmd, "missing `id`"))?;
    let kind = word_param(cmd, p, "kind", &[("shape", "shape"), ("chart", "chart"), ("image", "image")], "shape")?.to_string();
    let extreme = bool_param(p, "toFront").or(bool_param(p, "toBack")).unwrap_or(false);
    let wb = &s.doc()?.wb;
    let si = wb.active_sheet;
    if wb.sheet(si).is_some_and(Sheet::is_protected) {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    fn reorder<T>(v: &mut Vec<T>, i: usize, forward: bool, extreme: bool) {
        if i >= v.len() {
            return;
        }
        let item = v.remove(i);
        let j = match (forward, extreme) {
            (true, true) => v.len(),
            (false, true) => 0,
            (true, false) => (i + 1).min(v.len()),
            (false, false) => i.saturating_sub(1),
        };
        v.insert(j, item);
    }
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        match kind.as_str() {
            "chart" => {
                if let Some(i) = sh.charts.iter().position(|c| c.id == id) {
                    reorder(&mut sh.charts, i, forward, extreme);
                }
            }
            "image" => {
                if let Some(i) = sh.images.iter().position(|c| c.id == id) {
                    reorder(&mut sh.images, i, forward, extreme);
                }
            }
            _ => {
                if let Some(i) = sh.shapes.iter().position(|c| c.id == id) {
                    reorder(&mut sh.shapes, i, forward, extreme);
                }
            }
        }
        Ok(Json::Null)
    })
}

fn selection_pane(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    let mut v = Vec::new();
    let mut groups = Vec::new();
    for c in &sh.shapes {
        // A group stands before its shapes, which say that they are in it: it is selected in their place.
        if let Some(&group) = c.groups.first()
            && !groups.contains(&group)
        {
            groups.push(group);
            v.push(json!({"kind": "group", "id": group, "name": format!("Group {group}"), "at": c.anchor.cell.a1()}));
        }
        let mut shape = json!({"kind": "shape", "id": c.id, "name": format!("{:?} {}", c.kind, c.id), "at": c.anchor.cell.a1(), "mode": anchor_mode_name(c.anchor.mode)});
        if let Some(group) = c.groups.first() {
            shape["group"] = json!(group);
        }
        v.push(shape);
    }
    for c in &sh.images {
        v.push(json!({"kind": "image", "id": c.id, "name": format!("Picture {}", c.id), "at": c.anchor.cell.a1(), "mode": anchor_mode_name(c.anchor.mode)}));
    }
    for c in &sh.charts {
        v.push(json!({"kind": "chart", "id": c.id, "name": format!("Chart {}", c.id), "title": c.title, "at": c.anchor.cell.a1(), "mode": anchor_mode_name(c.anchor.mode)}));
    }
    Ok(Json::Array(v))
}

fn anchors_of<'a>(sh: &'a mut Sheet, kind: &str) -> Vec<(u32, &'a mut Anchor)> {
    match kind {
        "chart" => sh.charts.iter_mut().map(|c| (c.id, &mut c.anchor)).collect(),
        "image" => sh.images.iter_mut().map(|c| (c.id, &mut c.anchor)).collect(),
        _ => sh.shapes.iter_mut().map(|c| (c.id, &mut c.anchor)).collect(),
    }
}

/// Which edges `arrange.align` lines objects up by: `horizontal` (left, center or right) and
/// `vertical` (top, center or bottom), one or both.
pub fn alignment(cmd: &str, p: &Json) -> Result<(Option<&'static str>, Option<&'static str>)> {
    let horizontal = word_param(cmd, p, "horizontal", &[("left", Some("left")), ("center", Some("center")), ("right", Some("right"))], None)?;
    let vertical = word_param(cmd, p, "vertical", &[("top", Some("top")), ("center", Some("center")), ("bottom", Some("bottom"))], None)?;
    if horizontal.is_none() && vertical.is_none() {
        return Err(bad(cmd, "give `horizontal` (left, center or right), `vertical` (top, center or bottom), or both"));
    }
    Ok((horizontal, vertical))
}

/// An object's top-left corner `at` (size `size`) moved to line up with the extent
/// `(left, top, right, bottom)` of all of them.
pub fn aligned(at: (f64, f64), size: (f64, f64), extent: (f64, f64, f64, f64), horizontal: Option<&str>, vertical: Option<&str>) -> (f64, f64) {
    let (left, top, right, bottom) = extent;
    let x = match horizontal {
        Some("left") => left,
        Some("right") => right - size.0,
        Some(_) => (left + right) / 2.0 - size.0 / 2.0,
        None => at.0,
    };
    let y = match vertical {
        Some("top") => top,
        Some("bottom") => bottom - size.1,
        Some(_) => (top + bottom) / 2.0 - size.1 / 2.0,
        None => at.1,
    };
    (x, y)
}

/// The objects of the active sheet that `arrange.align` lines up, each with its left, top, width and height in
/// pixels; refused on a protected sheet, whose objects stay where they are.
pub(super) fn lined_up(wb: &Workbook, cmd: &str, p: &Json) -> Result<Vec<(u32, f64, f64, f32, f32)>> {
    let kind = object_kind(cmd, p)?;
    alignment(cmd, p)?;
    let ids: Vec<u32> =
        p.get("ids").and_then(Json::as_array).map(|a| a.iter().filter_map(|v| v.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
    let sheet = wb.active().ok_or(EngineError::NoDocument)?;
    if sheet.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    let anchors: Vec<(u32, &Anchor)> = match kind {
        "chart" => sheet.charts.iter().map(|c| (c.id, &c.anchor)).collect(),
        "image" => sheet.images.iter().map(|c| (c.id, &c.anchor)).collect(),
        _ => sheet.shapes.iter().map(|c| (c.id, &c.anchor)).collect(),
    };
    let named = anchors.into_iter().filter(|(id, _)| ids.contains(id));
    Ok(named.map(|(id, a)| (id, sheet.col_left(a.cell.col) + a.dx as f64, sheet.row_top(a.cell.row) + a.dy as f64, a.width, a.height)).collect())
}

fn object_kind(cmd: &str, p: &Json) -> Result<&'static str> {
    word_param(cmd, p, "kind", &[("shape", "shape"), ("chart", "chart"), ("image", "image")], "shape")
}

fn align(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "arrange.align";
    let kind = object_kind(CMD, p)?;
    let (horizontal, vertical) = alignment(CMD, p)?;
    let wb = &s.doc()?.wb;
    let si = wb.active_sheet;
    let geo = lined_up(wb, CMD, p)?;
    if geo.len() < 2 {
        return Ok(Json::Null);
    }
    edit(s, |cx| {
        let sheet = cx.sheet_mut(si)?;
        let left = geo.iter().map(|g| g.1).fold(f64::INFINITY, f64::min);
        let right = geo.iter().map(|g| g.1 + g.3 as f64).fold(f64::NEG_INFINITY, f64::max);
        let top = geo.iter().map(|g| g.2).fold(f64::INFINITY, f64::min);
        let bottom = geo.iter().map(|g| g.2 + g.4 as f64).fold(f64::NEG_INFINITY, f64::max);
        let shc = sheet.clone();
        for (id, a) in anchors_of(sheet, kind) {
            let Some(g) = geo.iter().find(|g| g.0 == id) else { continue };
            let (x, y) = aligned((g.1, g.2), (g.3 as f64, g.4 as f64), (left, top, right, bottom), horizontal, vertical);
            let was = Xfrm::new(g.1, g.2, f64::from(g.3), f64::from(g.4));
            *a = lengths::moved(&shc, *a, &was, &Xfrm { x, y, ..was });
        }
        Ok(Json::Null)
    })
}

fn rotate(s: &mut Session, p: &Json) -> Result<Json> {
    match str_param(p, "flip") {
        Some("horizontal") => with_shape(s, "arrange.rotate", p, |sh| sh.flip_h = !sh.flip_h),
        Some("vertical") => with_shape(s, "arrange.rotate", p, |sh| sh.flip_v = !sh.flip_v),
        Some(other) => Err(bad("arrange.rotate", format!("unknown flip `{other}`: horizontal or vertical"))),
        None => with_shape(s, "arrange.rotate", p, |sh| std::mem::swap(&mut sh.anchor.width, &mut sh.anchor.height)),
    }
}

fn set_view(s: &mut Session, mode: &str) -> Result<Json> {
    s.view_mode = mode.to_string();
    Ok(json!({"view": mode}))
}

const VIEWS_NAME: &str = "_sc_custom_views";
const WATCH_NAME: &str = "_sc_watch";

/// Workbook-level JSON stored in a hidden defined name (round-trips through XLSX).
fn stash_get(wb: &Workbook, key: &str) -> Json {
    wb.names
        .iter()
        .find(|n| n.name == key)
        .and_then(|n| n.formula.strip_prefix('"').and_then(|t| t.strip_suffix('"')).map(|t| t.replace("\"\"", "\"")))
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(json!({}))
}

fn stash_set(wb: &mut Workbook, key: &str, v: &Json) {
    let text = v.to_string();
    let formula = format!("\"{}\"", text.replace('"', "\"\""));
    wb.names.retain(|n| n.name != key);
    wb.names.push(DefinedName { name: key.into(), scope: None, formula, comment: String::new(), hidden: true });
}

fn custom_views(s: &mut Session, p: &Json) -> Result<Json> {
    let d = s.doc()?;
    let mut views = stash_get(&d.wb, VIEWS_NAME);
    if let Some(name) = str_param(p, "save") {
        let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
        views[name] = json!({"sheet": d.wb.active_sheet, "selection": d.selection.a1(), "zoom": f64::from(sh.zoom) / 100.0, "freeze": sh.freeze});
        let v = views.clone();
        edit(s, |cx| {
            stash_set(&mut cx.wb, VIEWS_NAME, &v);
            Ok(())
        })?;
    } else if let Some(name) = str_param(p, "show") {
        let v = views.get(name).cloned().ok_or_else(|| bad("view.customViews", "no such view"))?;
        let freeze = serde_json::from_value::<Option<(u32, u32)>>(v.get("freeze").cloned().unwrap_or(Json::Null))
            .map_err(|_| bad("view.customViews", "invalid saved frozen panes"))?
            .map(|(rows, cols)| (rows.min(MAX_ROWS - 1), cols.min(MAX_COLS - 1)));
        if let Some(si) = v["sheet"].as_u64() {
            s.execute("sheet.activate", json!({"sheet": si}))?;
        }
        if let Some(sel) = v["selection"].as_str() {
            s.execute("select.set", json!({"range": sel}))?;
        }
        if let Some(z) = v["zoom"].as_f64() {
            s.execute("view.zoom", json!({"zoom": z}))?;
        }
        // Pane counts do not change sheet geometry or table headers.
        commit(s.doc_mut()?, |cx| {
            let si = cx.sheet_index();
            cx.sheet_mut(si)?.freeze = freeze;
            Ok(())
        })?;
    } else if let Some(name) = str_param(p, "delete") {
        if let Some(o) = views.as_object_mut() {
            o.remove(name);
        }
        let v = views.clone();
        edit(s, |cx| {
            stash_set(&mut cx.wb, VIEWS_NAME, &v);
            Ok(())
        })?;
    }
    Ok(stash_get(&s.doc()?.wb, VIEWS_NAME))
}

fn split(s: &mut Session, _: &Json) -> Result<Json> {
    let has = s.doc()?.wb.active().is_some_and(|sh| sh.freeze.is_some());
    if has { s.execute("view.unfreezePanes", json!({})) } else { s.execute("view.freezePanes", json!({})) }
}

fn new_window(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc()?;
    let mut copy = crate::DocState::new((*d.wb).clone(), d.path.clone(), format!("{}:2", d.display_title()));
    copy.share_ksheet(d);
    copy.selection = d.selection.clone();
    copy.plain_text = d.plain_text;
    copy.opened = d.opened.clone();
    let i = s.add_document(copy);
    Ok(json!({"index": i}))
}

fn hide_window(s: &mut Session, _: &Json) -> Result<Json> {
    s.hidden_windows.push(s.active_index());
    let n = s.documents().len();
    if n > 1 {
        let next = (0..n).find(|i| !s.hidden_windows.contains(i)).unwrap_or(0);
        s.set_active(next);
    }
    ok()
}

fn unhide_window(s: &mut Session, p: &Json) -> Result<Json> {
    let i = u32_param(p, "index").map(|v| v as usize).or_else(|| s.hidden_windows.last().copied());
    if let Some(i) = i {
        s.hidden_windows.retain(|x| *x != i);
        s.set_active(i);
    }
    ok()
}

fn switch_windows(s: &mut Session, _: &Json) -> Result<Json> {
    Ok(Json::Array(
        s.documents()
            .iter()
            .enumerate()
            .map(|(i, d)| json!({"index": i, "title": d.display_title(), "active": i == s.active_index(), "hidden": s.hidden_windows.contains(&i)}))
            .collect(),
    ))
}

/// A range typed for Resize Table: `A1:D20`, `$A$1:$D$20` or whole columns `A:D`, on the table's
/// own sheet; rows and columns past the sheet's last are cut to it. Whole rows (`1:2`), another
/// sheet, an empty or a backwards reference (`B1:A0`) are not ranges a table can take.
fn resize_range(text: &str, sheet: &str) -> Option<RangeRef> {
    let (on, body) = split_sheet(text.trim());
    if on.is_some_and(|n| !n.eq_ignore_ascii_case(sheet)) {
        return None;
    }
    let part = |t: &str| -> Option<(Option<u32>, Option<u32>)> {
        let t = t.trim().replace('$', "").to_ascii_uppercase();
        let letters: String = t.chars().take_while(char::is_ascii_alphabetic).collect();
        let digits = &t[letters.len()..];
        if letters.is_empty() || letters.len() > 4 || !digits.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let col = letters.bytes().fold(0u64, |n, b| n * 26 + u64::from(b - b'A' + 1));
        let col = (col.min(u64::from(MAX_COLS)) - 1) as u32;
        let row = if digits.is_empty() {
            None
        } else {
            let n: u64 = digits.parse().ok().filter(|n| *n >= 1)?;
            Some((n.min(u64::from(MAX_ROWS)) - 1) as u32)
        };
        Some((Some(col), row))
    };
    let (a, b) = body.split_once(':').unwrap_or((body, body));
    let ((Some(c0), r0), (Some(c1), r1)) = (part(a)?, part(b)?) else { return None };
    let (r0, r1) = match (r0, r1) {
        (Some(x), Some(y)) => (x, y),
        (None, None) => (0, MAX_ROWS - 1),
        _ => return None,
    };
    if r1 < r0 || c1 < c0 {
        return None;
    }
    Some(RangeRef::new(CellRef::new(r0, c0), CellRef::new(r1, c1)))
}

fn table_resize(s: &mut Session, p: &Json) -> Result<Json> {
    let text = str_param(p, "range").ok_or_else(|| bad("table.resize", "missing `range`"))?;
    let d = s.doc()?;
    let si = d.wb.active_sheet;
    let sh = d.wb.sheet(si).ok_or(EngineError::NoDocument)?;
    let r = resize_range(text, &sh.name).ok_or_else(|| EngineError::Other("Enter a valid range on this sheet.".into()))?;
    // A table named is on this sheet: the call goes to its sheet (`elsewhere`).
    let ti = match str_param(p, "table") {
        Some(n) => sh.tables.iter().position(|t| t.name.eq_ignore_ascii_case(n)).ok_or_else(|| bad("table", format!("no table named `{n}`")))?,
        None => sh.tables.iter().position(|t| t.range.contains(d.selection.active)).ok_or_else(|| bad("table.resize", "select a cell in a table"))?,
    };
    if sh.tables.iter().enumerate().any(|(i, t)| i != ti && t.range.intersects(&r)) {
        return Err(EngineError::Other("A table can't overlap another table.".into()));
    }
    if sh.cells.iter().any(|(_, x)| x.formula.as_ref().and_then(|f| f.array).is_some_and(|a| !a.is_single() && a.intersects(&r))) {
        return Err(EngineError::Other("Multi-cell array formulas aren't allowed in tables.".into()));
    }
    let prefix = s.prefs.column_prefix.clone();
    edit(s, |cx| {
        let sheet = cx.sheet_mut(si)?;
        let headers: Vec<String> = (r.start.col..=r.end.col).map(|c| sheet.value(CellRef::new(r.start.row, c)).display()).collect();
        sheet.merges.retain(|m| !m.intersects(&r));
        let t = sheet.tables.get_mut(ti).ok_or_else(|| bad("table", "gone"))?;
        if r.start.row != t.range.start.row || !r.intersects(&t.range) {
            return Err(EngineError::Other(
                "The headers must remain in the same row, and the resulting table range must overlap the original table range.".into(),
            ));
        }
        let mut cols = Vec::new();
        for (i, h) in headers.iter().enumerate() {
            let name = if h.is_empty() { format!("{prefix}{}", i + 1) } else { h.clone() };
            let existing = t.columns.iter().find(|c| c.name.eq_ignore_ascii_case(&name)).cloned();
            cols.push(existing.unwrap_or(TableColumn { name, totals: TotalsFn::None, totals_label: None, formula: None }));
        }
        t.columns = cols;
        t.range = r;
        cx.structural = true;
        Ok(json!({ "range": r.a1() }))
    })
}

/// Remove Duplicates in a table: its data rows are compared and the table loses the rows removed,
/// so no blank rows stay in it.
fn table_remove_duplicates(s: &mut Session, p: &Json) -> Result<Json> {
    let d = s.doc()?;
    let si = d.wb.active_sheet;
    // The table a call names, by its name or by cells, else the one around the active cell. A name no
    // table has is refused: the region in view was not asked for.
    let within = |c: CellRef| d.wb.sheet(si).and_then(|sh| sh.tables.iter().position(|t| t.range.contains(c)));
    let found = match str_param(p, "table") {
        Some(n) => Some(d.wb.table(n).filter(|(sheet, _)| *sheet == si).ok_or_else(|| bad("table", format!("no table named `{n}`")))?.1),
        None if p.get("range").is_some() => within(target_range(s, p)?.start),
        None => within(d.selection.active),
    };
    let Some(ti) = found else { return s.execute("data.removeDuplicates", p.clone()) };
    let Some(t) = d.wb.sheet(si).and_then(|sh| sh.tables.get(ti)).cloned() else { return Err(EngineError::NoDocument) };
    let Some(data) = t.data_range() else { return Ok(json!({"removed": 0})) };
    let mut params = serde_json::Map::new();
    params.insert("range".into(), json!(RangeRef::new(t.header_range().map_or(data.start, |h| h.start), data.end).a1()));
    params.insert("header".into(), json!(t.header_row));
    if let Some(c) = p.get("columns") {
        params.insert("columns".into(), c.clone());
    }
    let out = s.execute("data.removeDuplicates", Json::Object(params))?;
    let removed = out.get("removed").and_then(Json::as_u64).unwrap_or(0) as u32;
    if removed > 0 && !t.totals_row && removed < data.height() {
        edit(s, |cx| {
            if let Some(x) = cx.sheet_mut(si)?.tables.get_mut(ti) {
                x.range.end.row -= removed;
            }
            cx.structural = true;
            Ok(())
        })?;
    }
    Ok(out)
}

/// A field of an imported text in its cell at `at`. What only might be a number, a date or a time (an
/// account number with zeros in front or more digits than a number keeps, `1-2`) stays its text.
fn imported_cell(field: &str, sheet: usize, at: CellRef, wb: &mut Workbook) -> Result<Option<Cell>> {
    if super::edit::looks_like_code(field) || kition_sheet_core::parse::maybe_moment(field, wb.date_system) {
        return Ok(Some(Cell::value(Value::text(field))));
    }
    super::edit::input_to_cell(field, sheet, at, wb)
}

fn from_csv(s: &mut Session, p: &Json) -> Result<Json> {
    // A file's bytes are decoded as those of a CSV file that is opened are.
    let text = if let Some(t) = str_param(p, "text") {
        t.to_string()
    } else if let Some(b) = str_param(p, "base64") {
        kition_sheet_xlsx::decode_text(&crate::io::base64_decode(b).ok_or_else(|| bad("data.getData", "invalid base64"))?)
    } else if let Some(path) = str_param(p, "path") {
        kition_sheet_xlsx::decode_text(&s.read_path(path)?)
    } else {
        s.ui_requests.push(crate::UiRequest::Dialog("open".into(), json!({})));
        return ok();
    };
    // JSON array of objects → rows.
    let rows: Vec<Vec<Json>> =
        if text.trim_start().starts_with('[') {
            let arr: Vec<Json> = serde_json::from_str(&text).map_err(|e| bad("data.getData", e.to_string()))?;
            let mut keys: Vec<String> = Vec::new();
            for o in &arr {
                if let Some(m) = o.as_object() {
                    for k in m.keys() {
                        if !keys.contains(k) {
                            keys.push(k.clone());
                        }
                    }
                }
            }
            let mut out = vec![keys.iter().map(|k| json!(k)).collect::<Vec<_>>()];
            for o in &arr {
                out.push(keys.iter().map(|k| o.get(k).cloned().unwrap_or(Json::Null)).collect());
            }
            out
        } else {
            let delim = str_param(p, "delimiter")
                .and_then(|d| d.chars().next())
                .unwrap_or(if text.lines().next().is_some_and(|l| l.contains('\t')) { '\t' } else { ',' });
            let opts = kition_sheet_xlsx::CsvOptions { delimiter: delim as u8, parse_values: false, ..Default::default() };
            let wb = kition_sheet_xlsx::read_csv(text.as_bytes(), &opts).map_err(|e| EngineError::Other(e.to_string()))?;
            let sh = wb.sheet(0).ok_or(EngineError::NoDocument)?;
            let Some(u) = sh.used_range() else { return Err(EngineError::Other("The file is empty.".into())) };
            let field = |r: u32, c: u32| match sh.value(CellRef::new(r, c)) {
                Value::Empty => Json::Null,
                v => json!(v.display()),
            };
            (u.start.row..=u.end.row).map(|r| (u.start.col..=u.end.col).map(|c| field(r, c)).collect()).collect()
        };
    if rows.is_empty() || rows.len() > 1_048_576 {
        return Err(EngineError::Other("Nothing to import.".into()));
    }
    let name = str_param(p, "sheet").map(str::to_string).or_else(|| {
        str_param(p, "path").and_then(|x| std::path::Path::new(x).file_stem().and_then(|f| f.to_str()).map(|f| f.chars().take(31).collect()))
    });
    // A formula that does not hold and a value past one of Excel's limits refuse the import before
    // anything is made, so that the workbook and its undo and redo steps stay as they were: the
    // values that may be one are tried on a workbook of their own.
    let tried = |value: &Json| match value {
        Json::String(text) => text.starts_with(['=', '+', '-']) || text.len() > crate::limits::SAFE_FORMULA_BYTES,
        Json::Array(_) | Json::Object(_) => true,
        _ => false,
    };
    if rows.iter().flatten().any(tried) {
        let values: Vec<Vec<Json>> = rows.iter().map(|row| row.iter().map(|v| if tried(v) { v.clone() } else { Json::Null }).collect()).collect();
        let mut trial = crate::Session::new();
        trial.prefs = s.prefs.clone();
        trial.new_workbook();
        trial.execute("range.setValues", json!({"range": "A1", "values": values}))?;
    }
    let r = s.execute("sheet.insert", json!({"name": name})).or_else(|_| s.execute("sheet.insert", json!({})))?;
    let w = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    // The fields first, each read by itself; of a JSON array what is no string as it is given.
    let others: Vec<Vec<Json>> = rows.iter().map(|row| row.iter().map(|v| if v.is_string() { Json::Null } else { v.clone() }).collect()).collect();
    if others.iter().flatten().any(|v| !v.is_null()) {
        s.execute("range.setValues", json!({"range": "A1", "values": others}))?;
    }
    let made = s.doc()?.wb.active_sheet;
    edit(s, |cx| {
        for (r, row) in rows.iter().enumerate() {
            for (c, field) in row.iter().enumerate().filter_map(|(c, v)| v.as_str().map(|field| (c, field))) {
                let at = CellRef::new(r as u32, c as u32);
                if let Some(cell) = imported_cell(field, made, at, &mut cx.wb)? {
                    cx.sheet_mut(made)?.set_cell(at, cell);
                    cx.touch(made, at);
                }
            }
        }
        Ok(())
    })?;
    let range = RangeRef::new(CellRef::new(0, 0), CellRef::new(rows.len() as u32 - 1, w as u32 - 1));
    let table = s.execute("table.insert", json!({"range": range.a1(), "header": true})).ok();
    let _ = s.execute("column.autofitWidth", json!({"cols": RangeRef::cols(0, w as u32 - 1).a1()}));
    // The new sheet's id, and the table's when one was made.
    let table = table.unwrap_or_default();
    Ok(json!({"id": r["id"], "sheet": r["name"], "table": table["id"], "tableName": table["table"], "rows": rows.len(), "cols": w}))
}

fn from_table_range(s: &mut Session, p: &Json) -> Result<Json> {
    let source = target_sheet(s, p)?;
    let r = target_range(s, p)?;
    let d = s.doc()?;
    let sh = d.wb.sheet(source).ok_or(EngineError::NoDocument)?;
    let r = if r.is_single() { crate::selection::current_region(sh, r.start) } else { r };
    let text = crate::display::range_text(&d.wb, source, r);
    from_csv(s, &json!({"text": text, "delimiter": "\t", "sheet": format!("{} (2)", sh.name).chars().take(31).collect::<String>()}))
}

fn queries(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc()?;
    Ok(Json::Array(
        d.wb.sheets
            .iter()
            .flat_map(|sh| {
                sh.tables
                    .iter()
                    .map(move |t| json!({"name": t.name, "sheet": sh.name, "range": t.range.a1(), "rows": t.range.height().saturating_sub(1)}))
            })
            .collect(),
    ))
}

/// Whether `cell` shows a checkbox: its style has one and it holds TRUE or FALSE (a checkbox
/// cell holding anything else shows that).
pub fn is_checkbox(wb: &Workbook, sheet: usize, cell: CellRef) -> bool {
    wb.sheet(sheet).is_some_and(|sh| {
        let at = sh.merge_at(cell).map_or(cell, |m| m.start);
        wb.styles.get(sh.style_id(at)).checkbox && matches!(sh.value(at), Value::Bool(_))
    })
}

/// Enabled with a workbook open, unless the active cell shows a checkbox (it can't be typed in; Space
/// and a click toggle it): what types into a cell (Insert Link, Insert Function) is greyed there. A
/// call that names its cell is looked at by the command.
pub fn not_on_checkbox(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    let active = |d: &crate::DocState| is_checkbox(&d.wb, d.wb.active_sheet, d.selection.active);
    if p.get("cell").is_none() && s.active().is_some_and(active) { Err("the active cell is a checkbox".into()) } else { Ok(()) }
}

/// Refused on a cell that shows a checkbox: what would type in it (clear the checkbox first).
pub const CHECKBOX_LOCKED: &str = "A checkbox can't be typed in. Clear its contents, then type.";

/// Insert › Checkbox (a cell control, 复选框): every cell of the range (a merged
/// area's first cell) holds FALSE, unless it held TRUE or FALSE, and shows a checkbox; what was in
/// it (text, a formula, a picture) goes, its format stays and it is centred. Cells of an array
/// formula refuse it.
fn checkbox(s: &mut Session, p: &Json) -> Result<Json> {
    let ranges = target_ranges(s, p)?;
    let si = target_sheet(s, p)?;
    if ranges.iter().map(RangeRef::count).sum::<u64>() > 100_000 {
        return Err(bad("checkbox.insert", "range too large"));
    }
    {
        let d = s.doc()?;
        let sh = d.wb.sheet(si).ok_or_else(|| bad("sheet", "no such sheet"))?;
        let arrays = sh
            .cells
            .iter()
            .any(|(_, x)| x.formula.as_ref().and_then(|f| f.array).is_some_and(|a| !a.is_single() && ranges.iter().any(|r| a.intersects(r))));
        if arrays {
            return Err(EngineError::Other("You can't change part of an array.".into()));
        }
    }
    edit(s, |cx| {
        for r in &ranges {
            for c in r.iter() {
                let merge = cx.wb.sheet(si).and_then(|sh| sh.merge_at(c));
                if merge.is_some_and(|m| m.start != c) {
                    continue;
                }
                let st = cx.wb.sheet(si).map(|sh| sh.style_id(c)).unwrap_or_default();
                let new = cx.wb.styles.derive(st, |s| {
                    s.checkbox = true;
                    s.align.h = HAlign::Center;
                    s.align.v = VAlign::Center;
                });
                let sh = cx.sheet_mut(si)?;
                let v = sh.value(c);
                let held = sh.cell(c).is_some_and(|x| x.formula.is_none());
                let value = if held && matches!(v, Value::Bool(_)) { v } else { Value::Bool(false) };
                sh.cell_pictures.remove(&c);
                sh.set_cell(c, Cell { value, formula: None, style: new, rich: None });
                cx.touch(si, c);
            }
        }
        // Checkboxes are known by their cells.
        let name = cx.wb.sheet(si).map(|sh| crate::formula::printer::quote_sheet(&sh.name)).unwrap_or_default();
        Ok(json!({"ids": ranges.iter().map(|r| format!("{name}!{}", r.a1())).collect::<Vec<_>>()}))
    })
}

/// Ticks or clears the checkbox of `cell` (default: every checkbox of the selection), as a click
/// on it and Space do. Cells without a checkbox are left alone.
fn toggle_checkbox(s: &mut Session, p: &Json) -> Result<Json> {
    let si = target_sheet(s, p)?;
    let d = s.doc()?;
    let cells: Vec<CellRef> = match cell_param(p, "cell") {
        Some(c) => vec![d.wb.sheet(si).and_then(|sh| sh.merge_at(c)).map_or(c, |m| m.start)],
        None => d.selection.ranges.iter().flat_map(|r| r.iter()).take(100_000).collect(),
    };
    let cells: Vec<CellRef> = cells.into_iter().filter(|c| is_checkbox(&d.wb, si, *c)).collect();
    if cells.is_empty() {
        return Ok(json!({ "toggled": 0 }));
    }
    let n = cells.len();
    edit(s, |cx| {
        for c in cells {
            let sh = cx.sheet_mut(si)?;
            if let Some(cell) = sh.cells.get_mut(c)
                && let Value::Bool(b) = cell.value
                && cell.formula.is_none()
            {
                cell.value = Value::Bool(!b);
                cx.changed.push((si, c));
            }
        }
        Ok(json!({ "toggled": n }))
    })
}

fn theme_colors(s: &mut Session, p: &Json) -> Result<Json> {
    let mut params = p.clone();
    if params.get("name").is_none() {
        params["name"] = json!(s.doc()?.wb.theme.name.clone());
    }
    s.execute("theme.set", params)
}

fn theme_fonts(s: &mut Session, p: &Json) -> Result<Json> {
    let name = s.doc()?.wb.theme.name.clone();
    let colors: Vec<Color> = s.doc()?.wb.theme.colors.iter().map(|c| Color::Rgb(*c)).collect();
    s.execute("theme.set", json!({"name": name, "colors": colors, "majorFont": p.get("major"), "minorFont": p.get("minor")}))
}

fn background(s: &mut Session, p: &Json) -> Result<Json> {
    if bool_param(p, "clear").unwrap_or(false) {
        let si = target_sheet(s, p)?;
        return edit(s, |cx| {
            cx.sheet_mut(si)?.images.retain(|i| i.alt != "Sheet background");
            Ok(Json::Null)
        });
    }
    let mut params = p.clone();
    params["altText"] = json!("Sheet background");
    params["at"] = json!("A1");
    super::insert::insert_picture_at(s, &params, CellRef::new(0, 0))
}

fn draw_border(s: &mut Session, p: &Json) -> Result<Json> {
    let edge = str_param(p, "edge").unwrap_or("grid");
    let preset = match edge {
        "top" => "top",
        "bottom" => "bottom",
        "left" => "left",
        "right" => "right",
        "outline" => "outside",
        "grid" => "all",
        other => {
            return Err(bad("format.drawBorder", format!("unknown edge `{other}`: `edge` is top, bottom, left, right, outline or grid")));
        }
    };
    let mut params = p.clone();
    params["preset"] = json!(preset);
    s.execute("format.borders", params)
}

fn new_cell_style(s: &mut Session, p: &Json) -> Result<Json> {
    let name = str_param(p, "name").ok_or_else(|| bad("style.add", "missing `name`"))?.to_string();
    let from = sheet_of(s, p, "fromCell")?;
    let d = s.doc()?;
    let sh = d.wb.sheet(from).ok_or(EngineError::NoDocument)?;
    let c = cell_param(p, "fromCell").unwrap_or(d.selection.active);
    let style = d.wb.styles.get(sh.style_id(c)).clone();
    edit(s, |cx| {
        // Redefining a built-in style keeps it built in, now changed from its default.
        let info = cx.wb.cell_style_info.iter().find(|(n, _)| n.eq_ignore_ascii_case(&name)).map(|(_, i)| i.clone());
        cx.wb.cell_styles.retain(|(n, _)| !n.eq_ignore_ascii_case(&name));
        cx.wb.cell_style_info.retain(|n, _| !n.eq_ignore_ascii_case(&name));
        if let Some(mut info) = info.filter(|i| i.builtin.is_some()) {
            info.custom_builtin = true;
            cx.wb.cell_style_info.insert(name.clone(), info);
        }
        cx.wb.cell_styles.push((name.clone(), style.clone()));
        Ok(json!({"name": name}))
    })
}

fn recently_used(s: &mut Session, _: &Json) -> Result<Json> {
    let mut seen: Vec<String> = Vec::new();
    for (id, p) in s.journal.iter().rev() {
        if id != "cell.set" {
            continue;
        }
        let input = p.get("input").and_then(Json::as_str).unwrap_or("");
        if let Ok(e) = kition_sheet_formula::parse(input.trim_start_matches('=')) {
            for f in e.functions() {
                if !seen.iter().any(|x| x == f) {
                    seen.push(f.to_string());
                }
            }
        }
        if seen.len() >= 10 {
            break;
        }
    }
    Ok(json!(seen))
}

fn use_in_formula(s: &mut Session, p: &Json) -> Result<Json> {
    let name = str_param(p, "name").ok_or_else(|| bad("formula.useInFormula", "missing `name`"))?;
    s.ui_requests.push(crate::UiRequest::EditCell(Some(format!("={name}"))));
    ok()
}

fn watch_window(s: &mut Session, p: &Json) -> Result<Json> {
    let mut list: Vec<String> =
        stash_get(&s.doc()?.wb, WATCH_NAME).as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let mut changed = false;
    if let Some(a) = str_param(p, "add") {
        if !list.iter().any(|x| x == a) {
            list.push(a.to_string());
        }
        changed = true;
    }
    if let Some(r) = str_param(p, "remove") {
        list.retain(|x| x != r);
        changed = true;
    }
    if changed {
        let v = json!(list.clone());
        let d = s.doc_mut()?;
        // The watch list is view state: don't add an undo step.
        let wb = std::sync::Arc::make_mut(&mut d.wb);
        stash_set(wb, WATCH_NAME, &v);
    }
    let d = s.doc()?;
    let rows: Vec<Json> = list
        .iter()
        .map(|w| {
            let (sheet, body) = split_sheet(w);
            let si = sheet.and_then(|n| d.wb.sheet_index(&n)).unwrap_or(d.wb.active_sheet);
            let c = CellRef::parse(body).unwrap_or_default();
            let sh = d.wb.sheet(si);
            json!({"cell": w, "value": sh.map(|s| s.value(c).display()), "formula": sh.and_then(|s| s.cell(c)).and_then(|x| x.formula.as_ref()).map(|f| format!("={}", f.text))})
        })
        .collect();
    Ok(Json::Array(rows))
}
