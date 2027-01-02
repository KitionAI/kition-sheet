//! Insert tab: tables, charts, sparklines, pictures, shapes, hyperlinks, comments and notes,
//! conditional formatting (Home › Styles) and symbols.

use kdm_model::kition_kit::comments::{Caller, Role, is_own};
use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_model::*;
use serde_json::{Value as Json, json};

use super::*;
use crate::cf::CellRule;
use crate::selection::current_region;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "table.insert",
            "Table",
            ["Insert", "Tables"],
            Some("Cmd+T"),
            "{range?, header?: true, style?: \"TableStyleMedium2\", name?, filter?: true, columnPrefix?: \"Column\", clearPictures?: bool (pictures in the header row go; without it they refuse the table)}",
            can_format_table,
            insert_table
        ),
        cmd!(
            "table.formatAs",
            "Format as Table",
            ["Home", "Styles"],
            None,
            "{range?, style?: \"TableStyleMedium2\" (default: the workbook's default table style), mode?: table|format (format: only the look, written into the cells, Only Format As Table), titleRows?: 1 (format), header?, filter?: true, columnPrefix?: \"Column\" (names for empty headers), clearPictures?: bool (pictures in the header row go; without it they refuse the table)}",
            can_format_table,
            insert_table
        ),
        cmd!(query "table.styles", "Table Styles Gallery", [], None, "{slot?: 0..6 (the gallery's theme colour: Text 1, Accent 1–6)} → {slot, colors, groups: [{id: light|medium|dark, styles: [{name, preview}]}], custom: [{name, preview, elements}], default, current, table, range}", has_doc, table_styles),
        cmd!(
            "table.newStyle",
            "New Table Style…",
            ["Home", "Styles", "Format as Table"],
            None,
            "{name, elements: {wholeTable?|headerRow?|totalRow?|firstColumn?|lastColumn?|firstRowStripe?|secondRowStripe?|firstColumnStripe?|secondColumnStripe?: {fill?: {rgb?: hex, theme?: string, mods?: json, auto?: bool}, color?: {rgb?: hex, theme?: string, mods?: json, auto?: bool}, bold?, italic?, border?: {rgb?: hex, theme?: string, mods?: json, auto?: bool} (around it), lines?: {rgb?: hex, theme?: string, mods?: json, auto?: bool} (inside it), size?: 1 (stripes)} (each colour a colour object such as {rgb: \"#C00000\"})}, replace?: \"name\" (modifies that style), default?: bool}",
            has_doc,
            table_new_style
        ),
        cmd!(
            "table.deleteStyle",
            "Delete Table Style",
            [],
            None,
            "{name} (a style the workbook defines; its tables take the default style)",
            has_doc,
            table_delete_style
        ),
        cmd!("table.setDefaultStyle", "Set As Default Table Style", [], None, "{name} (\"\": Kition Sheet's default)", has_doc, table_default_style),
        cmd!("table.totalRow", "Total Row", ["Table", "Table Style Options"], None, "{table?, totalRow?: bool}", has_doc, |s, p| table_flag(
            s, p, "totals"
        )),
        cmd!("table.bandedRows", "Banded Rows", ["Table", "Table Style Options"], None, "{table?, bandedRows?: bool}", has_doc, |s, p| table_flag(
            s,
            p,
            "bandedRows"
        )),
        cmd!("table.bandedColumns", "Banded Columns", ["Table", "Table Style Options"], None, "{table?, bandedColumns?: bool}", has_doc, |s, p| {
            table_flag(s, p, "bandedCols")
        }),
        cmd!("table.headerRow", "Header Row", ["Table", "Table Style Options"], None, "{table?, headerRow?: bool}", has_doc, table_header),
        cmd!("table.filterButton", "Filter Button", ["Table", "Table Style Options"], None, "{table?, filterButton?: bool}", has_doc, |s, p| {
            table_flag(s, p, "filter")
        }),
        cmd!(
            "table.firstColumn",
            "First Column",
            ["Table", "Table Style Options"],
            None,
            "{table?, firstColumn?: bool}",
            has_doc,
            |s, p| table_flag(s, p, "firstCol")
        ),
        cmd!("table.lastColumn", "Last Column", ["Table", "Table Style Options"], None, "{table?, lastColumn?: bool}", has_doc, |s, p| table_flag(
            s, p, "lastCol"
        )),
        cmd!(
            "table.style",
            "Table Styles",
            ["Table", "Table Styles"],
            None,
            "{table?, style: \"TableStyleMedium2\" | a style the workbook defines | \"None\" (no style)}",
            has_doc,
            table_style
        ),
        cmd!("table.rename", "Table Name", ["Table", "Properties"], None, "{table?, name}", has_doc, table_rename),
        cmd!("table.convertToRange", "Convert to Range", ["Table", "Tools"], None, "{table?}", has_doc, table_convert),
        cmd!(
            "table.totalFunction",
            "Totals Function",
            [],
            None,
            "{table?, column: \"Sales\", function: sum|average|count|countNums|max|min|stdDev|var|none}",
            has_doc,
            table_total_fn
        ),
        cmd!(
            "chart.insert",
            "Insert Chart",
            ["Insert", "Charts"],
            None,
            "{range?, kind?: column|bar|line|pie|doughnut|area|scatter|bubble|radar|combo|histogram|waterfall|funnel|treemap|sunburst|boxWhisker|stock (or a kind drawing.describe reads, lineMarkers), subtype?: clustered|stacked|stacked100|markers, title?, at?: \"H2\", width?, height?, seriesKinds?: [column|line|area…], secondary?: [series index], totals?: [point index]}",
            has_doc,
            insert_chart
        ),
        cmd!("chart.recommended", "Recommended Charts", ["Insert", "Charts"], None, "{range?}", has_doc, |s, p| insert_chart(
            s,
            &with(p, "kind", json!("auto"))
        )),
        cmd!(
            "chart.set",
            "Chart Properties",
            ["Chart Design"],
            None,
            "{chart?: id, kind?, title?, legend?: none|bottom|top|left|right, dataLabels?, gridlines?, style?, xTitle?, yTitle?, at?, width?, height?, dx?, dy?, totals?: [point index]}",
            has_doc,
            chart_set
        ),
        cmd!("chart.switchRowColumn", "Switch Row/Column", ["Chart Design", "Data"], None, "{chart?}", has_doc, chart_switch),
        cmd!("chart.delete", "Delete Chart", [], None, "{chart?}", has_doc, chart_delete),
        cmd!(
            "sparkline.insert",
            "Sparklines",
            ["Insert", "Sparklines"],
            None,
            "{range: \"B2:M2\", location: \"N2\", sheet?, kind?: line|column|winLoss, markers?} → {id: \"Sheet1!N2\", location}",
            has_doc,
            insert_sparkline
        ),
        cmd!(
            "image.insert",
            "Picture",
            ["Insert", "Illustrations"],
            None,
            "{path? | base64?: \"...\", mime?, at?: \"B2\", sheet?, width?, height?, altText?, mode?: moveOnly|moveAndSize|absolute, placement?: cell|overCells}",
            has_doc,
            insert_picture
        ),
        cmd!(
            "shape.insert",
            "Shapes",
            ["Insert", "Illustrations"],
            None,
            "{kind: rectangle|roundedRectangle|ellipse|triangle|line|arrow|textBox, at?, sheet?, width?, height?, text?, fill?: {color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}, none?: bool, gradient?: json}, stroke?: {color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}, width?: pt, none?: bool}} (as drawing.insert takes them)",
            has_doc,
            insert_shape
        ),
        cmd!(
            "icon.insert",
            "Icons",
            ["Insert", "Illustrations"],
            None,
            "{name: chart|table|sum|filter|lock|comment|picture|book|folder|search|calc|check|… , at?, sheet?, size?: 36, color?: {rgb?: hex, theme?: string, alpha?: number, mods?: json}} (color: a colour object such as {\"rgb\": \"#1F5FC9\"})",
            has_doc,
            insert_icon
        ),
        cmd!("textBox.insert", "Text Box", ["Insert", "Text"], None, "{at?, sheet?, width?, height?, text?}", has_doc, |s, p| insert_shape(
            s,
            &with(p, "kind", json!("textBox"))
        )),
        // Art text: a text box without fill or outline, its text large and coloured, optionally
        // bent by a preset text warp (KitDrawing 1.3 DR26), as `drawing.insert` makes it.
        cmd!(
            "artText.insert",
            "Art text",
            ["Insert", "Text"],
            None,
            "{at?: \"C3\" (default the active cell), sheet?, text?, warp?: preset (textArchUp, textWave1, textInflate…)}",
            has_doc,
            |s, p| {
                let text = p.get("text").and_then(Json::as_str).unwrap_or("Your text here");
                let mut params = json!({
                    "kind": "textBox",
                    "text": { "paragraphs": [{ "align": "center", "runs": [{ "text": text, "fontSize": 36, "bold": true, "color": { "rgb": "#156082" } }] }] },
                    "fill": { "none": true },
                    "stroke": { "none": true },
                });
                if let Some(w) = p.get("warp") {
                    params["warp"] = w.clone();
                }
                params["sheet"] = json!(sheet_of(s, p, "at")?);
                super::drawing::insert_at(s, &params, cell_param(p, "at"))
            }
        ),
        cmd!("shape.setText", "Edit Text Box", [], None, "{id: textBox id, text: string}", has_doc, shape_set_text),
        cmd!("object.delete", "Delete Object", [], None, "{kind: chart|image|shape, id}", has_doc, delete_object),
        cmd!("object.move", "Move Object", [], None, "{kind: chart|image|shape, id, at?: \"C3\", dx?, dy?, width?, height?}", has_doc, move_object),
        cmd!(
            "object.setAnchorMode",
            "Object Properties",
            [],
            None,
            "{kind: chart|image|shape, id, mode: moveAndSize|moveOnly|absolute}",
            has_doc,
            set_anchor_mode
        ),
        cmd!(
            "link.insert",
            "Link",
            ["Insert", "Links"],
            Some("Cmd+K"),
            "{cell?, target (a web address, mailto:, or a place in the workbook such as Sheet2!A1), text?, tooltip?, remove?: bool}",
            crate::cmd::extra::not_on_checkbox,
            insert_link
        ),
        // Comments (KitCommon 1.0 section 3): a thread is a cell's comment, named `thread:<id>`,
        // and each of its comments `comment:<id>` (the ids comment.list, the comments part and the
        // embed's comment events give); `cell` names a thread by its cell (`Sheet1!B4`).
        cmd!(
            "comment.addNote",
            "New Note",
            ["Review", "Notes"],
            None,
            "{body, cell?, anchor?, author?, name?} → {id, cell}: a note (a thread without replies, shown as the cell's note; it mentions no one)",
            can_comment,
            |s, p| add_comment(s, p, false)
        ),
        cmd!(
            "comment.add",
            "New Comment",
            ["Review", "Comments"],
            None,
            "{body, anchor?, cell?, author?, name?, mentions?: [{person, name, start, length}]} → {id, cell} (`id`: the thread's, `thread:…`; a cell that has a thread, or is in a thread's range, gets the comment as a reply; anchored on a range (`anchor.label` Sheet1!B3:D7, else the selected range), the thread is on the active cell and about the range; `mentions`: the people `@Name` in `body` names, `start` and `length` in UTF-16 units over `@Name`, letter case aside)",
            can_comment,
            |s, p| add_comment(s, p, true)
        ),
        cmd!(
            "comment.reply",
            "Reply",
            [],
            None,
            "{id?, cell?, body, author?, name?, mentions?: [{person, name, start, length}]} → {id, comment} (`id`: the thread's, `thread:…` as comment.list gives it; or `cell`: the thread's cell, or a cell of its range; the active cell's by default. Answers the thread's id and the reply's, `comment:…`)",
            can_comment,
            reply_comment
        ),
        cmd!(
            "comment.edit",
            "Edit Comment",
            [],
            None,
            "{id?, cell?, comment?, body, mentions?: [{person, name, start, length}]} (`id`: the comment's, `comment:…` as comment.list gives it, or its thread's, `thread:…`; or `cell`: the thread's cell; `comment`: the comment's id, or its place, \"0\" the thread's first comment and \"1\" its first reply, the first by default; `mentions` replaces the comment's: give them again to keep them, without it the comment mentions no one)",
            can_comment,
            edit_comment
        ),
        cmd!(
            "comment.resolve",
            "Resolve Thread",
            [],
            None,
            "{id?, cell?, resolved?: true} (`id`: the thread's, `thread:…`; or `cell`: the thread's cell; the active cell's by default)",
            can_comment,
            resolve_comment
        ),
        cmd!(
            "comment.delete",
            "Delete Comment",
            ["Review", "Comments"],
            None,
            "{id?, comment?, cell?, range?} — the comment `id` (`comment:…`; the thread's others stay, and the thread goes with its last) or the thread `id` (`thread:…`, its reply `comment`), else every thread in `cell`, `range` or the selection. One who may only comment deletes their own comments, and a thread only when every comment in it is theirs",
            can_comment,
            delete_comment
        ),
        cmd!(
            "comment.move",
            "Move Comment",
            [],
            None,
            "{id?, cell?, anchor} → {id, cell} (`id`: the thread's, `thread:…`; or `cell`: the thread's cell): the thread goes to the anchor's cell (`anchor.label`: \"Sheet1!C5\"); one who may only comment moves a thread only when every comment in it is theirs",
            can_comment,
            move_comment
        ),
        cmd!(
            "comment.convertNotes",
            "Convert to Comments",
            ["Review", "Notes"],
            None,
            "{cell?, range?, sheet?} → {converted}: each note in `cell` or `range`, else every note on the sheet, becomes a threaded comment with the note's writer and text",
            can_comment,
            convert_notes
        ),
        cmd!(
            "comment.showNote",
            "Show/Hide Note",
            ["Review", "Notes"],
            None,
            "{id?, cell?} (`id`: the note's thread, `thread:…`; the active cell's by default): shows or hides the note on the grid",
            can_comment,
            show_note
        ),
        cmd!(query "comment.list", "Comments", [], None, "{resolved?: bool, author?} → [{id, anchor, resolved, note, shown?, orphaned?, comments: [{id, author, name?, body, created?, mentions?: [{person, name, start, length}]}]}] (`id`: the thread's, `thread:…`; `orphaned`: its cells were deleted, and its anchor is what they were; `comments[].id`: the comment's, `comment:…`, the id the file keeps; `anchor.label`: a thread's range when it is about one; `created`: when the comment was written, left out when not known; `name`: left out when `author` is all that is known; `author` keeps the threads with a comment of this author, as `author` gives them)", has_doc, list_comments),
        cmd!(noundo "comment.goto", "Go to Comment", [], None, "{id?, cell?} → {id, cell?}: selects the thread's cell (`id`: the thread's, `thread:…`; or `cell`: its cell or any cell of its range), and a range thread's range", has_doc, |s, p| goto_comment(s, p, 0)),
        cmd!(noundo "comment.next", "Next Comment", ["Review", "Comments"], None, "{id?} → {id, cell}: the thread after `id` (`thread:…`; else after the active cell), round to the first", has_doc, |s, p| goto_comment(s, p, 1)),
        cmd!(noundo "comment.previous", "Previous Comment", ["Review", "Comments"], None, "{id?} → {id, cell}: the thread before `id` (`thread:…`; else before the active cell), round to the last", has_doc, |s, p| goto_comment(s, p, -1)),
        cmd!(noundo "view.comments", "Comments", ["Review", "Comments"], None, "{value?: bool} → {value}: shows or hides the comments panel (without `value`: toggles)", has_doc, show_comments),
        cmd!(noundo "view.notes", "Show All Notes", ["Review", "Notes"], None, "{value?: bool} → {value}: shows every note on the grid, or only those shown by themselves (without `value`: toggles); the workbook is not changed", has_doc, show_all_notes),
        cmd!(
            "symbol.insert",
            "Symbol",
            ["Insert", "Symbols"],
            None,
            "{char: \"€\", cell?: \"B2\" (default the active cell), sheet?} (inserted at the end of the cell's text)",
            has_doc,
            insert_symbol
        ),
        cmd!(
            "conditionalFormat.apply",
            "Conditional Formatting",
            ["Home", "Styles"],
            None,
            "{range?, rule: {kind: cellValue|expression|containsText|notContainsText|beginsWith|endsWith|blanks|noBlanks|errors|noErrors|duplicate|unique|top|aboveAverage|timePeriod|colorScale|dataBar|iconSet, operator?: greaterThan|lessThan|greaterThanOrEqual|lessThanOrEqual|equal|notEqual|between|notBetween, value?, secondValue?, formula?, text?, count?, bottom?, percent?, below?, equal?, standardDeviations?: 0 to 3, period?, stops?: [{threshold, color}], color?: colour object, min?: threshold, max?: threshold, gradient?, set?: 3Arrows|3TrafficLights1|3Flags|3Symbols|3Stars|4Rating|5Quarters…, thresholds?: [one threshold per icon, the floor first], reverse?, showValue?, style?: {fill: {color: {rgb: \"#RRGGBB\"}}, font: {color: {rgb: \"#RRGGBB\"}, bold, italic, strikethrough}, borders}|preset: lightRedFillDarkRedText|lightRedFill|redText|yellowFillDarkYellowText|greenFillDarkGreenText|redBorder}} (the rule as manageRules and sheet_query read it; a threshold is {kind: min|max|number|percent|percentile|formula, value?}, percent and percentile as ratios, 0 to 1; a rule refuses keys it does not read; newer rules take precedence) → {index: 0 (the new rule, first in manageRules), rules}",
            has_doc,
            add_cf
        ),
        cmd!(
            "conditionalFormat.clearRules",
            "Clear Rules",
            ["Home", "Styles", "Conditional Formatting"],
            None,
            "{range?|sheet: true}",
            has_doc,
            clear_cf
        ),
        cmd!(
            "conditionalFormat.manageRules",
            "Manage Rules…",
            ["Home", "Styles", "Conditional Formatting"],
            None,
            "{delete?: index, moveUp?: index, moveDown?: index, sheet?} (none of them: answers the rules)",
            has_doc,
            manage_cf
        ),
    ]
}

fn with(p: &Json, k: &str, v: Json) -> Json {
    let mut m = p.as_object().cloned().unwrap_or_default();
    m.insert(k.into(), v);
    Json::Object(m)
}

fn block(s: &Session, p: &Json) -> Result<RangeRef> {
    if p.get("range").is_some() {
        return target_range(s, p);
    }
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    let sel = d.selection.current();
    if !sel.is_single() {
        return Ok(sel);
    }
    Ok(current_region(sh, d.selection.active))
}

// ---------------------------------------------------------------- tables

/// Whether Format as Table (and Insert › Table) can run on the cells the call names, else on the
/// selection: one area, not several, on a sheet that is not protected (the button is greyed otherwise).
fn can_format_table(s: &Session, p: &Json) -> std::result::Result<(), String> {
    has_doc(s, p)?;
    let d = s.active().ok_or("no workbook open")?;
    if p.get("range").is_none() && d.selection.ranges.len() > 1 {
        return Err("select one range (not several) to format as a table".into());
    }
    // A place that cannot be read is refused by the command, which says what is wrong with it.
    let Ok(sheet) = target_sheet(s, p) else { return Ok(()) };
    if d.wb.sheet(sheet).is_some_and(|sh| sh.protection.is_some()) {
        return Err("the sheet is protected".into());
    }
    Ok(())
}

/// The range Format as Table takes: the one given, else the selection, else (one cell) the data
/// around it; whole rows or columns take the part of them that holds something.
fn table_block(s: &Session, p: &Json, sheet: usize) -> Result<RangeRef> {
    let r = block(s, p)?;
    if !(r.is_full_rows() || r.is_full_cols()) {
        return Ok(r);
    }
    s.doc()?
        .wb
        .sheet(sheet)
        .and_then(|sh| sh.used_range())
        .and_then(|u| r.intersection(&u))
        .ok_or_else(|| EngineError::Other("There is nothing in the selected rows or columns to format as a table.".into()))
}

fn insert_table(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let r = table_block(s, p, sheet)?;
    let d = s.doc()?;
    let style = match str_param(p, "style") {
        Some(n) if !n.trim().is_empty() => n.trim().to_string(),
        _ => crate::tables::default_style(&d.wb),
    };
    if str_param(p, "mode") == Some("format") {
        let rows = u32_param(p, "titleRows").unwrap_or(1).min(r.height());
        return format_only(s, sheet, r, &style, rows);
    }
    if d.wb.sheet(sheet).is_some_and(|sh| sh.tables.iter().any(|t| t.range.intersects(&r))) {
        return Err(EngineError::Other("A table can't overlap another table.".into()));
    }
    if r.count() > 50_000_000 {
        return Err(bad("table.insert", "range too large"));
    }
    // A table can't hold part of an array formula.
    let arrays = d
        .wb
        .sheet(sheet)
        .is_some_and(|sh| sh.cells.iter().any(|(_, x)| x.formula.as_ref().and_then(|f| f.array).is_some_and(|a| !a.is_single() && a.intersects(&r))));
    if arrays {
        return Err(EngineError::Other("Multi-cell array formulas aren't allowed in tables.".into()));
    }
    let header = bool_param(p, "header").unwrap_or_else(|| {
        let sh = d.wb.sheet(sheet);
        sh.is_some_and(|sh| (r.start.col..=r.end.col).all(|c| sh.value(CellRef::new(r.start.row, c)).is_text()) && r.height() > 1)
    });
    // A header row can't hold pictures (they are cleared; the header is named 列1…).
    let header_pictures: Vec<CellRef> = if header {
        d.wb.sheet(sheet)
            .map(|sh| sh.cell_pictures.keys().filter(|c| c.row == r.start.row && c.col >= r.start.col && c.col <= r.end.col).copied().collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    if !header_pictures.is_empty() && bool_param(p, "clearPictures") != Some(true) {
        return Err(EngineError::Other("A table's header row can't hold pictures.".into()));
    }
    let name = str_param(p, "name")
        .map(str::to_string)
        .unwrap_or_else(|| (1..).map(|n| format!("Table{n}")).find(|n| d.wb.table(n).is_none()).unwrap_or_else(|| "Table".into()));
    if d.wb.table(&name).is_some() || d.wb.names.iter().any(|n| n.name.eq_ignore_ascii_case(&name)) {
        return Err(EngineError::Other("The name entered already exists. Enter a unique name.".into()));
    }
    let prefix = str_param(p, "columnPrefix").filter(|x| !x.trim().is_empty()).map_or_else(|| s.prefs.column_prefix.clone(), str::to_string);
    let filter = bool_param(p, "filter").unwrap_or(true);
    let id = next_object_id(&d.wb)?;
    let made = edit(s, |cx| {
        // Merged cells in a table come apart (their text stays in the first cell).
        cx.sheet_mut(sheet)?.merges.retain(|m| !m.intersects(&r));
        for c in &header_pictures {
            let sh = cx.sheet_mut(sheet)?;
            sh.cell_pictures.remove(c);
            // The picture's stand-in value (#VALUE!) goes too: the header is named 列1….
            sh.set_value(*c, kition_sheet_core::Value::Empty);
            cx.touch(sheet, *c);
        }
        // Without a header row, insert one with generic names.
        let r = if header {
            r
        } else {
            if r.end.row + 1 >= kition_sheet_core::MAX_ROWS {
                return Err(EngineError::Other(super::sheet::PUSHES_OFF.into()));
            }
            let first = RangeRef::new(r.start, CellRef::new(r.start.row, r.end.col));
            super::sheet::put_cells_in(cx, sheet, kition_sheet_formula::adjust::Axis::Rows, first)?;
            let sh = cx.sheet_mut(sheet)?;
            for (i, c) in (r.start.col..=r.end.col).enumerate() {
                sh.set_value(CellRef::new(r.start.row, c), kition_sheet_core::Value::text(format!("{prefix}{}", i + 1)));
            }
            RangeRef::new(r.start, CellRef::new(r.end.row + 1, r.end.col))
        };
        let sh = cx.sheet_mut(sheet)?;
        let mut names: Vec<String> = Vec::new();
        // Lower-case names taken, and the next suffix for each header, so that thousands of equal
        // headers don't take cubic time.
        let mut taken = std::collections::HashSet::new();
        let mut next_suffix = std::collections::HashMap::new();
        for c in r.start.col..=r.end.col {
            // A header shows its text: a formula there becomes the value it shows.
            let mut n = sh.value(CellRef::new(r.start.row, c)).display();
            if n.is_empty() {
                n = format!("{prefix}{}", c - r.start.col + 1);
            }
            let base = n.clone();
            let key = base.to_ascii_lowercase();
            let mut k = next_suffix.get(&key).copied().unwrap_or(2);
            while taken.contains(&n.to_ascii_lowercase()) {
                n = format!("{base}{k}");
                k += 1;
            }
            next_suffix.insert(key, k);
            taken.insert(n.to_ascii_lowercase());
            // Headers are text.
            sh.set_value(CellRef::new(r.start.row, c), kition_sheet_core::Value::text(n.as_str()));
            names.push(n);
        }
        sh.tables.push(Table {
            id,
            name: name.clone(),
            range: r,
            header_row: true,
            totals_row: false,
            columns: names.into_iter().map(|n| TableColumn { name: n, totals: TotalsFn::None, totals_label: None, formula: None }).collect(),
            style: style.clone(),
            banded_rows: true,
            banded_cols: false,
            first_col: false,
            last_col: false,
            filter_button: filter,
            criteria: vec![],
        });
        cx.structural = true;
        Ok(json!({"id": id, "table": name, "range": r.a1(), "style": style}))
    })?;
    if !header {
        super::sheet::cancel_copy_mode(s);
    }
    Ok(made)
}

/// Only Format As Table: the style's look written into the cells as their own format, with
/// `title_rows` header rows; no table is made.
fn format_only(s: &mut Session, sheet: usize, r: RangeRef, style: &str, title_rows: u32) -> Result<Json> {
    if r.count() > 2_000_000 {
        return Err(bad("table.formatAs", "range too large to format cell by cell"));
    }
    if crate::tables::style_def(&s.doc()?.wb, style).is_none() {
        return Err(bad("table.formatAs", format!("no table style named `{style}`")));
    }
    edit(s, |cx| {
        let looks = crate::tables::range_looks(&cx.wb, sheet, r, style, title_rows);
        for (c, st) in looks {
            let id = cx.wb.styles.intern(st);
            cx.sheet_mut(sheet)?.set_style(c, id);
            cx.touch(sheet, c);
        }
        Ok(json!({"range": r.a1(), "style": style, "mode": "format"}))
    })
}

/// A table style element as `table.newStyle` takes it (and `table.styles` answers it).
fn element_style(kind: &str, v: &Json) -> Result<TableStyleElement> {
    // Each colour a colour object; left out: the part does not set it. A fill or text colour
    // that is automatic sets nothing; a border or lines given automatic are drawn in it.
    let colour = |key: &str| -> Result<Option<Color>> {
        match v.get(key) {
            None => Ok(None),
            Some(c) => Ok(Some(super::format::cell_colour("table.newStyle", &format!("{kind}.{key}"), c)?)),
        }
    };
    let mut st = Style::default();
    if let Some(c) = colour("fill")?.filter(|c| !c.is_auto()) {
        st.fill = Fill::solid(c);
    }
    if let Some(c) = colour("color")?.filter(|c| !c.is_auto()) {
        st.font.color = c;
    }
    st.font.bold = bool_param(v, "bold").unwrap_or(false);
    st.font.italic = bool_param(v, "italic").unwrap_or(false);
    if let Some(c) = colour("border")? {
        let line = BorderLine { style: BorderStyle::Thin, color: c };
        st.borders.top = line;
        st.borders.bottom = line;
        st.borders.left = line;
        st.borders.right = line;
    }
    if let Some(c) = colour("lines")? {
        let line = BorderLine { style: BorderStyle::Thin, color: c };
        st.borders.horizontal = line;
        st.borders.vertical = line;
    }
    let size = u32_param(v, "size").filter(|n| *n > 1 && kind.ends_with("Stripe")).map(|n| n.min(9));
    Ok(TableStyleElement { kind: kind.to_string(), size, style: st })
}

/// What `table.newStyle` would take to make style `def` again (for New Table Style's Modify).
fn element_specs(def: &TableStyleDef) -> Json {
    // The colours as table.newStyle takes them back: colour objects, theme colours kept.
    let mut out = serde_json::Map::new();
    for e in &def.elements {
        let st = &e.style;
        let mut v = serde_json::Map::new();
        if st.fill.pattern != PatternType::None {
            v.insert("fill".into(), json!(st.fill.fg));
        }
        if st.font.color != Color::Auto {
            v.insert("color".into(), json!(st.font.color));
        }
        if st.font.bold {
            v.insert("bold".into(), json!(true));
        }
        if st.font.italic {
            v.insert("italic".into(), json!(true));
        }
        if !st.borders.top.is_none() {
            v.insert("border".into(), json!(st.borders.top.color));
        }
        if !st.borders.horizontal.is_none() {
            v.insert("lines".into(), json!(st.borders.horizontal.color));
        }
        if let Some(n) = e.size {
            v.insert("size".into(), json!(n));
        }
        out.insert(e.kind.clone(), Json::Object(v));
    }
    Json::Object(out)
}

/// The gallery: its theme colours, the built-in styles for one of them by group, the workbook's
/// own styles, the default, the active table's style, and the range Format as Table would take.
fn table_styles(s: &mut Session, p: &Json) -> Result<Json> {
    use crate::tables::*;
    let d = s.doc()?;
    let wb = &d.wb;
    let sheet = wb.active_sheet;
    let table = wb.sheet(sheet).and_then(|sh| sh.table_at(d.selection.active));
    let current = table.map(|t| t.style.clone());
    let slot = u32_param(p, "slot").or_else(|| current.as_deref().and_then(slot_of)).unwrap_or(1).min(COLOR_SLOTS - 1);
    let colors: Vec<Json> = (0..COLOR_SLOTS).map(|k| json!(Color::Theme(slot_theme(k), 0).hex(&wb.theme))).collect();
    let item = |name: &str| style_def(wb, name).map(|def| json!({ "name": name, "preview": preview(wb, def) }));
    let groups: Vec<Json> = gallery(slot)
        .into_iter()
        .map(|(id, names)| json!({ "id": id, "styles": names.iter().filter_map(|n| item(n)).collect::<Vec<_>>() }))
        .collect();
    let custom: Vec<Json> =
        custom_styles(wb).map(|def| json!({ "name": def.name, "preview": preview(wb, def), "elements": element_specs(def) })).collect();
    let range = match table {
        Some(t) => Some(t.range.a1()),
        None => table_block(s, &json!({}), sheet).ok().map(|r| r.a1()),
    };
    Ok(json!({
        "slot": slot,
        "colors": colors,
        "groups": groups,
        "custom": custom,
        "default": default_style(wb),
        "current": current,
        "table": table.map(|t| t.name.clone()),
        "range": range,
    }))
}

/// A new table style's `xr9:uid`: a GUID (`{8-4-4-4-12}` hexadecimal digits) of a newly minted
/// object id's 128 bits. An object id's text is not a GUID since SDK 0.2.10 (22 base-62 digits),
/// so its value is written in the GUID form.
fn new_style_guid() -> String {
    let value = kdm_model::kition_kit::kdm::ObjectId::new().to_u128().unwrap_or_default();
    let hex = format!("{value:032x}");
    format!("{{{}-{}-{}-{}-{}}}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

fn table_new_style(s: &mut Session, p: &Json) -> Result<Json> {
    let name = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| bad("table.newStyle", "missing `name`"))?.to_string();
    if name.chars().count() > 255 {
        return Err(bad("table.newStyle", "the name is longer than 255 characters"));
    }
    if crate::tables::is_builtin(&name) || name.eq_ignore_ascii_case("None") {
        return Err(EngineError::Other(format!("“{name}” is a built-in style's name. Enter another name.")));
    }
    let replace = str_param(p, "replace").map(str::to_string);
    let wb = &s.doc()?.wb;
    let taken = crate::tables::custom_styles(wb)
        .any(|d| d.name.eq_ignore_ascii_case(&name) && replace.as_deref().is_none_or(|r| !r.eq_ignore_ascii_case(&name)));
    if taken {
        return Err(EngineError::Other(format!("A table style named “{name}” already exists. Enter another name.")));
    }
    if let Some(r) = &replace
        && !crate::tables::custom_styles(wb).any(|d| d.name.eq_ignore_ascii_case(r))
    {
        return Err(bad("table.newStyle", format!("no table style named `{r}` to modify")));
    }
    let mut elements = Vec::new();
    if let Some(Json::Object(map)) = p.get("elements") {
        for kind in crate::tables::ELEMENT_ORDER {
            if let Some(v) = map.get(kind) {
                elements.push(element_style(kind, v)?);
            }
        }
        if let Some(unknown) = map.keys().find(|k| !crate::tables::ELEMENT_ORDER.contains(&k.as_str())) {
            return Err(bad("table.newStyle", format!("`elements`: no table part named `{unknown}`")));
        }
    }
    let default = bool_param(p, "default");
    let uid = replace
        .as_ref()
        .and_then(|old| wb.table_styles.styles.iter().find(|style| style.name.eq_ignore_ascii_case(old)))
        .map(kdm_model::table_style_uid)
        .unwrap_or_else(new_style_guid);
    edit(s, |cx| {
        let ts = &mut cx.wb.table_styles;
        let def = TableStyleDef { name: name.clone(), table: None, pivot: Some(false), uid: Some(uid), elements };
        match &replace {
            Some(old) => {
                if let Some(slot) = ts.styles.iter_mut().find(|d| d.name.eq_ignore_ascii_case(old)) {
                    *slot = def;
                }
                if ts.default_table.as_deref().is_some_and(|d| d.eq_ignore_ascii_case(old)) {
                    ts.default_table = Some(name.clone());
                }
                for i in 0..cx.wb.sheets.len() {
                    if cx.wb.sheets.get(i).is_some_and(|sh| sh.tables.iter().any(|t| t.style.eq_ignore_ascii_case(old)))
                        && let Some(sh) = cx.wb.sheet_mut(i)
                    {
                        for t in sh.tables.iter_mut().filter(|t| t.style.eq_ignore_ascii_case(old)) {
                            t.style = name.clone();
                        }
                    }
                }
            }
            None => ts.styles.push(def),
        }
        match default {
            Some(true) => cx.wb.table_styles.default_table = Some(name.clone()),
            Some(false) if cx.wb.table_styles.default_table.as_deref() == Some(name.as_str()) => cx.wb.table_styles.default_table = None,
            _ => {}
        }
        cx.structural = true;
        Ok(json!({ "name": name }))
    })
}

fn table_delete_style(s: &mut Session, p: &Json) -> Result<Json> {
    let name = str_param(p, "name").ok_or_else(|| bad("table.deleteStyle", "missing `name`"))?.to_string();
    if !crate::tables::custom_styles(&s.doc()?.wb).any(|d| d.name.eq_ignore_ascii_case(&name)) {
        return Err(bad("table.deleteStyle", format!("no table style named `{name}` (only styles the workbook defines can be deleted)")));
    }
    edit(s, |cx| {
        let ts = &mut cx.wb.table_styles;
        ts.styles.retain(|d| !d.name.eq_ignore_ascii_case(&name));
        if ts.default_table.as_deref().is_some_and(|d| d.eq_ignore_ascii_case(&name)) {
            ts.default_table = None;
        }
        let fallback = crate::tables::default_style(&cx.wb);
        for i in 0..cx.wb.sheets.len() {
            if cx.wb.sheets.get(i).is_some_and(|sh| sh.tables.iter().any(|t| t.style.eq_ignore_ascii_case(&name)))
                && let Some(sh) = cx.wb.sheet_mut(i)
            {
                for t in sh.tables.iter_mut().filter(|t| t.style.eq_ignore_ascii_case(&name)) {
                    t.style = fallback.clone();
                }
            }
        }
        cx.structural = true;
        Ok(Json::Null)
    })
}

fn table_default_style(s: &mut Session, p: &Json) -> Result<Json> {
    let name = str_param(p, "name").map(str::trim).ok_or_else(|| bad("table.setDefaultStyle", "missing `name`"))?.to_string();
    let wb = &s.doc()?.wb;
    let known = name.is_empty() || crate::tables::is_builtin(&name) || crate::tables::custom_styles(wb).any(|d| d.name.eq_ignore_ascii_case(&name));
    if !known {
        return Err(bad("table.setDefaultStyle", format!("no table style named `{name}`")));
    }
    edit(s, |cx| {
        cx.wb.table_styles.default_table = (!name.is_empty()).then(|| name.clone());
        Ok(json!({ "default": crate::tables::default_style(&cx.wb) }))
    })
}

fn find_table(s: &Session, p: &Json) -> Result<(usize, usize)> {
    let d = s.doc()?;
    if let Some(n) = str_param(p, "table") {
        return d.wb.table(n).ok_or_else(|| bad("table", format!("no table named `{n}`")));
    }
    let sheet = d.wb.active_sheet;
    let sh = d.wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
    let ti = sh
        .tables
        .iter()
        .position(|t| t.range.contains(d.selection.active))
        .ok_or_else(|| EngineError::Disabled("table".into(), "select a cell in a table".into()))?;
    Ok((sheet, ti))
}

fn table_flag(s: &mut Session, p: &Json, which: &str) -> Result<Json> {
    let (si, ti) = find_table(s, p)?;
    // The parameter is the stored option's name (`totalRow`, `bandedColumns`, …).
    let param = match which {
        "totals" => "totalRow",
        "bandedRows" => "bandedRows",
        "bandedCols" => "bandedColumns",
        "filter" => "filterButton",
        "firstCol" => "firstColumn",
        _ => "lastColumn",
    };
    let on = bool_param(p, param);
    if which == "totals" && on != Some(false) {
        let sh = s.doc()?.wb.sheet(si).ok_or(EngineError::NoDocument)?;
        if let Some(t) = sh.tables.get(ti).filter(|t| !t.totals_row) {
            // Enabling totals writes or clears every column, including those without a function.
            let end = t.range.end.offset(1, 0).ok_or_else(|| EngineError::Other("There is no room for a total row below the table.".into()))?;
            let next = RangeRef::new(CellRef::new(end.row, t.range.start.col), end);
            if sh.tables.iter().any(|other| other.range.intersects(&next))
                || sh.merges.iter().any(|m| m.intersects(&next))
                || next.iter().any(|c| {
                    sh.value_ref(c).is_some() || sh.cell_pictures.contains_key(&c) || sh.hyperlinks.contains_key(&c) || sh.comments.contains_key(&c)
                })
            {
                return Err(EngineError::Other("Make room below the table before adding a total row.".into()));
            }
        }
    }
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        let Some(t) = sh.tables.get_mut(ti) else { return Ok(Json::Null) };
        match which {
            "totals" => {
                let v = on.unwrap_or(!t.totals_row);
                if v != t.totals_row {
                    t.totals_row = v;
                    if v {
                        t.range.end.row += 1;
                        if let Some(first) = t.columns.first_mut() {
                            first.totals_label = Some("Total".into());
                        }
                        if t.columns.len() > 1
                            && let Some(last) = t.columns.last_mut()
                            && last.totals == TotalsFn::None
                        {
                            last.totals = TotalsFn::Sum;
                        }
                    } else {
                        let row = t.range.end.row;
                        t.range.end.row = t.range.end.row.saturating_sub(1);
                        let (c0, c1) = (t.range.start.col, t.range.end.col);
                        for c in c0..=c1 {
                            sh.remove_cell(CellRef::new(row, c));
                        }
                    }
                    write_totals(sh, ti);
                    cx.structural = true;
                }
            }
            "bandedRows" => t.banded_rows = on.unwrap_or(!t.banded_rows),
            "bandedCols" => t.banded_cols = on.unwrap_or(!t.banded_cols),
            "firstCol" => t.first_col = on.unwrap_or(!t.first_col),
            "lastCol" => t.last_col = on.unwrap_or(!t.last_col),
            "filter" => t.filter_button = on.unwrap_or(!t.filter_button),
            _ => {}
        }
        Ok(Json::Null)
    })
}

/// Writes the totals row cells (labels and SUBTOTAL formulas).
fn write_totals(sh: &mut Sheet, ti: usize) {
    let Some(t) = sh.tables.get(ti).cloned() else { return };
    if !t.totals_row {
        return;
    }
    let row = t.range.end.row;
    for (i, col) in t.columns.iter().enumerate() {
        let c = CellRef::new(row, t.range.start.col + i as u32);
        if let Some(code) = col.totals.subtotal_code() {
            let f = format!("=SUBTOTAL({code},{}[{}])", t.name, col.name);
            sh.set_cell(
                c,
                Cell {
                    formula: Some(std::sync::Arc::new(Formula::new(&f))),
                    value: kition_sheet_core::Value::Empty,
                    style: sh.style_id(c),
                    rich: None,
                },
            );
        } else if let Some(l) = &col.totals_label {
            sh.set_value(c, kition_sheet_core::Value::text(l.as_str()));
        } else {
            sh.remove_cell(c);
        }
    }
}

fn table_total_fn(s: &mut Session, p: &Json) -> Result<Json> {
    let (si, ti) = find_table(s, p)?;
    let col = str_param(p, "column").ok_or_else(|| bad("table.totalFunction", "missing `column`"))?.to_string();
    let f = word_param(
        "table.totalFunction",
        p,
        "function",
        &[
            ("sum", TotalsFn::Sum),
            ("average", TotalsFn::Average),
            ("count", TotalsFn::Count),
            ("countNums", TotalsFn::CountNums),
            ("max", TotalsFn::Max),
            ("min", TotalsFn::Min),
            ("stdDev", TotalsFn::StdDev),
            ("var", TotalsFn::Var),
            ("none", TotalsFn::None),
        ],
        TotalsFn::Sum,
    )?;
    if let Some(t) = s.doc()?.wb.sheet(si).and_then(|sh| sh.tables.get(ti))
        && t.column_index(&col).is_none()
    {
        let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
        return Err(bad("table.totalFunction", format!("table `{}` has no column `{col}`: its columns are {}", t.name, names.join(", "))));
    }
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        if let Some(t) = sh.tables.get_mut(ti)
            && let Some(i) = t.column_index(&col)
            && let Some(c) = t.columns.get_mut(i)
        {
            c.totals = f;
        }
        write_totals(sh, ti);
        cx.structural = true;
        Ok(Json::Null)
    })
}

/// Header Row: off, the header's cells leave the table (their text goes, the names stay); on, the
/// row above the data takes the column names again.
fn table_header(s: &mut Session, p: &Json) -> Result<Json> {
    let (si, ti) = find_table(s, p)?;
    let t = s.doc()?.wb.sheet(si).and_then(|sh| sh.tables.get(ti)).cloned().ok_or(EngineError::NoDocument)?;
    let on = bool_param(p, "headerRow").unwrap_or(!t.header_row);
    if on == t.header_row {
        return ok();
    }
    if on && t.range.start.row == 0 {
        return Err(EngineError::Other("There is no row above the table for its header.".into()));
    }
    if !on && t.range.height() <= 1 {
        return Err(EngineError::Other("A table needs a row besides its header.".into()));
    }
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        let (c0, c1) = (t.range.start.col, t.range.end.col);
        if on {
            let row = t.range.start.row - 1;
            for (i, col) in t.columns.iter().enumerate() {
                let c = CellRef::new(row, c0 + i as u32);
                sh.set_value(c, kition_sheet_core::Value::text(col.name.as_str()));
            }
        } else {
            let row = t.range.start.row;
            for c in c0..=c1 {
                let at = CellRef::new(row, c);
                let style = sh.style_id(at);
                sh.cells.set(at, Cell { style, ..Default::default() });
            }
        }
        if let Some(x) = sh.tables.get_mut(ti) {
            x.header_row = on;
            if on {
                x.range.start.row -= 1;
            } else {
                x.range.start.row += 1;
            }
        }
        // A selection on the header goes to the first row of data, so the table stays selected.
        let (row, active) = (t.range.start.row, cx.sel.active);
        if !on && active.row == row && (c0..=c1).contains(&active.col) {
            *cx.sel = crate::Selection::range(RangeRef::cell(CellRef::new(row + 1, active.col)));
        }
        cx.structural = true;
        Ok(Json::Null)
    })
}

fn table_style(s: &mut Session, p: &Json) -> Result<Json> {
    let (si, ti) = find_table(s, p)?;
    let style = str_param(p, "style").map(str::trim).unwrap_or("TableStyleMedium2");
    // No style ("None", Clear in the gallery): the table keeps its options but shows no look.
    let style = if style.eq_ignore_ascii_case("None") { String::new() } else { style.to_string() };
    edit(s, |cx| {
        if let Some(t) = cx.sheet_mut(si)?.tables.get_mut(ti) {
            t.style = style.clone();
        }
        Ok(Json::Null)
    })
}

/// Names rewritten by a table rename, excluding string literals, function names and those the formula
/// gives itself.
pub fn table_references(expr: &kition_sheet_formula::Expr) -> std::collections::BTreeSet<String> {
    let others =
        kition_sheet_formula::given::of_others(expr, &kition_sheet_formula::given::unknown).into_iter().filter(|(_, called)| called.is_none());
    let mut names: std::collections::BTreeSet<String> = others.map(|(name, _)| name.to_ascii_lowercase()).collect();
    expr.walk(&mut |node| {
        if let kition_sheet_formula::Expr::Struct(reference) = node {
            names.insert(reference.table.to_ascii_lowercase());
        }
    });
    names
}

fn table_rename(s: &mut Session, p: &Json) -> Result<Json> {
    let (si, ti) = find_table(s, p)?;
    let name = str_param(p, "name").ok_or_else(|| bad("table.rename", "missing `name`"))?.to_string();
    if !super::sheet::is_table_name(&name) {
        return Err(EngineError::Other("The name that you entered is not valid.".into()));
    }
    if s.doc()?.wb.table(&name).is_some_and(|x| x != (si, ti)) {
        return Err(EngineError::Other("The name entered already exists. Enter a unique name.".into()));
    }
    edit(s, |cx| {
        let old = cx.wb.sheet(si).and_then(|sh| sh.tables.get(ti)).map(|t| t.name.clone()).unwrap_or_default();
        if let Some(t) = cx.sheet_mut(si)?.tables.get_mut(ti) {
            t.name = name.clone();
        }
        // A formula may give the new name to a value of its own, where it means the table.
        let taken = std::cell::Cell::new(false);
        let renamed = |e: kition_sheet_formula::Expr| {
            let e = kition_sheet_formula::given::rename(&e, &old, &name).unwrap_or_else(|| {
                taken.set(true);
                e
            });
            e.map(&mut |x| match x {
                kition_sheet_formula::Expr::Struct(mut st) if st.table.eq_ignore_ascii_case(&old) => {
                    st.table = name.clone();
                    kition_sheet_formula::Expr::Struct(st)
                }
                o => o,
            })
        };
        // What names the table follows the rename: formulas, defined names, and what sheets keep
        // beside their cells (pivot sources, rules, charts, calculated columns).
        for n in cx.wb.names.iter_mut() {
            super::sheet::map_formula_text(&mut n.formula, renamed);
        }
        for i in 0..cx.wb.sheets.len() {
            let keys: Vec<(CellRef, std::sync::Arc<Formula>)> =
                cx.wb.sheets.get(i).map(|s| s.cells.iter().filter_map(|(c, x)| x.formula.clone().map(|f| (c, f))).collect()).unwrap_or_default();
            let Some(sh) = cx.wb.sheet_mut(i) else { continue };
            super::sheet::adjust_feature_formulas(sh, renamed);
            for (c, f) in keys {
                let Some(e) = f.expr() else { continue };
                if !table_references(&e).contains(&old.to_ascii_lowercase()) {
                    continue;
                }
                if let Some(cell) = sh.cells.get_mut(c) {
                    cell.formula = Some(std::sync::Arc::new(Formula { array: f.array, ..Formula::from_expr(renamed(e)) }));
                }
            }
        }
        if taken.get() {
            return Err(EngineError::Other(format!("A formula that uses the table has a value of its own called {name}. Enter another name.")));
        }
        cx.structural = true;
        Ok(Json::Null)
    })
}

fn table_convert(s: &mut Session, p: &Json) -> Result<Json> {
    let (si, ti) = find_table(s, p)?;
    edit(s, |cx| {
        // Apply the table look as plain formatting, then drop the table.
        let wb = &mut cx.wb;
        let Some(t) = wb.sheet(si).and_then(|sh| sh.tables.get(ti)).cloned() else { return Ok(Json::Null) };
        let looks: Vec<(CellRef, Style)> = t.range.iter().map(|c| (c, crate::tables::table_cell_style(wb, si, &t, c))).collect();
        for (c, st) in looks {
            let id = wb.styles.intern(st);
            if let Some(sh) = wb.sheet_mut(si) {
                sh.set_style(c, id);
            }
        }
        // A PivotTable made from the table goes on with the cells it read.
        if let Ok((on, source)) = crate::pivot::resolve_source(wb, &t.name, si) {
            let cells = wb.sheet(on).map(|sh| crate::pivot::range_text(&sh.name, source)).unwrap_or_default();
            for i in 0..wb.sheets.len() {
                if let Some(sh) = wb.sheet_mut(i) {
                    sh.pivots.iter_mut().filter(|p| p.source.eq_ignore_ascii_case(&t.name)).for_each(|p| p.source.clone_from(&cells));
                }
            }
        }
        if let Some(sh) = wb.sheet_mut(si) {
            sh.tables.remove(ti);
        }
        cx.structural = true;
        Ok(Json::Null)
    })
}

// ---------------------------------------------------------------- charts

/// The chart kinds `chart.insert`, `chart.set` and `chart.changeType` take.
pub const CHART_KINDS: &str = "column, bar, line, pie, doughnut, area, scatter, bubble, radar, combo, histogram, waterfall, funnel, treemap, sunburst, boxWhisker, stock, or a kind drawing.describe reads (lineMarkers)";

/// The plot of chart kind `t` with `subtype` `sub`; a kind `drawing.describe` reads (`lineMarkers`)
/// names its plot alone. `None`: no such kind.
/// The subtypes chart kind `t` takes (any kind takes none, `""`).
fn chart_subtypes(t: &str) -> &'static [&'static str] {
    match t {
        "column" | "bar" => &["clustered", "stacked", "stacked100"],
        "line" => &["markers", "stacked", "stacked100"],
        "area" => &["stacked", "stacked100"],
        "scatter" => &["lines"],
        _ => &[],
    }
}

/// `subtype` checked against the kind's: one it does not take is refused with its list.
fn chart_subtype<'a>(cmd: &str, t: &str, p: &'a Json) -> Result<&'a str> {
    let sub = text_or_empty(cmd, p, "subtype")?;
    let takes = chart_subtypes(t);
    if sub.is_empty() || takes.contains(&sub) {
        return Ok(sub);
    }
    Err(bad(
        cmd,
        if takes.is_empty() {
            format!("a {t} chart has no subtype `{sub}`: leave `subtype` out")
        } else {
            format!("a {t} chart has no subtype `{sub}`: `subtype` is {}", takes.join(", "))
        },
    ))
}

pub fn chart_kind(t: &str, sub: &str) -> Option<Plot> {
    if !CHART_KIND_WORDS.contains(&t) {
        return kition_office_core::chart::ChartKind::parse(t).map(|kind| Plot::of_kind(&kind, Default::default(), None));
    }
    Some(match (t, sub) {
        ("column", "stacked") => Plot::StackedColumn,
        ("column", "stacked100") => Plot::PercentColumn,
        ("bar", "stacked") => Plot::StackedBar,
        ("bar", "stacked100") => Plot::PercentBar,
        ("bar", _) => Plot::Bar,
        ("line", "markers") => Plot::LineMarkers,
        ("line", "stacked") => Plot::StackedLine,
        ("line", "stacked100") => Plot::PercentLine,
        ("line", _) => Plot::Line,
        ("pie", _) => Plot::Pie,
        ("doughnut", _) => Plot::Doughnut,
        ("area", "stacked") => Plot::StackedArea,
        ("area", "stacked100") => Plot::PercentArea,
        ("area", _) => Plot::Area,
        ("scatter", "lines") => Plot::ScatterLines,
        ("scatter", _) => Plot::Scatter,
        ("bubble", _) => Plot::Bubble,
        ("radar", _) => Plot::Radar,
        ("histogram", _) => Plot::Histogram,
        ("waterfall", _) => Plot::Waterfall,
        ("funnel", _) => Plot::Funnel,
        ("treemap", _) => Plot::Treemap,
        ("sunburst", _) => Plot::Sunburst,
        ("boxWhisker", _) => Plot::BoxWhisker,
        ("stock", _) => Plot::Stock,
        ("combo", _) => Plot::Combo,
        _ => Plot::Column,
    })
}

/// The kind words [`chart_kind`] reads with a subtype.
const CHART_KIND_WORDS: [&str; 17] = [
    "column",
    "bar",
    "line",
    "pie",
    "doughnut",
    "area",
    "scatter",
    "bubble",
    "radar",
    "histogram",
    "waterfall",
    "funnel",
    "treemap",
    "sunburst",
    "boxWhisker",
    "stock",
    "combo",
];

/// Gives chart `c` the type `plot`: a combination gives each series a type of its own (the first
/// columns, the others lines, where they have none); another type is the chart's and its series'
/// (none keeps a type of its own or the secondary axis). A scatter or bubble chart's series take
/// their categories as their X values, another type's their X values as categories.
pub(crate) fn retype(c: &mut stored::Chart, plot: Plot) -> std::result::Result<(), chart_spec::Clash> {
    let before = c.clone();
    plot.set(c);
    if plot == Plot::Combo {
        for (i, s) in c.series.iter_mut().enumerate() {
            if s.kind.is_none() {
                s.kind = Some(if i == 0 { kition_office_core::chart::ChartKind::Column } else { kition_office_core::chart::ChartKind::Line });
            }
        }
        chart_spec::settle_types(c, &before)?;
    } else {
        for s in &mut c.series {
            s.kind = None;
            s.grouping = None;
            s.secondary = false;
        }
        if overlap_grouping(c) != overlap_grouping(&before) {
            c.overlap = None;
        }
    }
    let xy = plot.is_xy();
    for s in &mut c.series {
        if xy && s.x_values.is_none() {
            s.x_values = s.categories.take().map(stored::NumberData::Ref);
        } else if !xy
            && s.categories.is_none()
            && let Some(stored::NumberData::Ref(r)) = &s.x_values
        {
            s.categories = Some(r.clone());
            s.x_values = None;
        }
    }
    Ok(())
}

/// Builds series from a block (or blocks side by side, sharing their rows: `A1:A5,C1:D5`):
/// the first row holds the series names when its cells after the first are text, and
/// the first column the categories when it is text, when the corner cell is blank under a row of
/// names, when it holds dates, or (`scatter`) as the X values.
pub fn series_from_range(wb: &Workbook, sh: &Sheet, areas: &[RangeRef], by_rows: bool, scatter: bool) -> Vec<stored::Series> {
    let Some(first) = areas.first() else { return vec![] };
    let abs = |r: RangeRef| stored::CellRef::new(&absolute(&sh.name, r));
    let abs1 = |c: CellRef| {
        let q = kition_sheet_formula::quote_sheet(&sh.name);
        stored::CellRef::new(&format!("{q}!${}${}", kition_sheet_core::col_to_letters(c.col), c.row + 1))
    };
    // The block's columns, left to right across its areas (several areas: series in columns).
    let cols: Vec<u32> = areas.iter().flat_map(|a| a.start.col..=a.end.col).take(MAX_CHART_CELLS as usize).collect();
    let (r0, r1) = (first.start.row, first.end.row);
    let by_rows = by_rows && areas.len() == 1;
    let (Some(&c0), Some(&c_last)) = (cols.first(), cols.last()) else { return vec![] };
    let is_text = |c: CellRef| sh.value(c).is_text() || sh.value(c).is_empty();
    let header_row =
        r1 > r0 && cols.iter().any(|c| sh.value(CellRef::new(r0, *c)).is_text()) && cols.iter().skip(1).all(|c| is_text(CellRef::new(r0, *c)));
    let data_r0 = r0 + header_row as u32;
    let first_col_dates = (data_r0..=r1).filter(|row| !sh.value(CellRef::new(*row, c0)).is_empty()).all(|row| {
        let c = CellRef::new(row, c0);
        matches!(sh.value(c), kition_sheet_core::Value::Number(_))
            && kition_sheet_numfmt::NumberFormat::parse(wb.styles.get(sh.style_id(c)).num_fmt.as_str()).is_date()
    }) && (data_r0..=r1).any(|row| !sh.value(CellRef::new(row, c0)).is_empty());
    let corner_blank = header_row && sh.value(CellRef::new(r0, c0)).is_empty();
    let label_col = cols.len() > 1 && (scatter || corner_blank || first_col_dates || (data_r0..=r1).all(|row| is_text(CellRef::new(row, c0))));
    let data_cols: Vec<u32> = cols.iter().skip(label_col as usize).copied().collect();
    // A scatter chart's first column is its series' X values.
    let series = |name: Option<stored::CellRef>, categories: Option<stored::CellRef>, values: stored::CellRef| stored::Series {
        name: name.map(stored::SeriesName::Ref).unwrap_or_default(),
        x_values: categories.clone().filter(|_| scatter).map(stored::NumberData::Ref),
        categories: categories.filter(|_| !scatter),
        values: stored::NumberData::Ref(values),
        ..stored::Series::default()
    };
    if !by_rows {
        let categories = label_col.then(|| abs(RangeRef::new(CellRef::new(data_r0, c0), CellRef::new(r1, c0))));
        data_cols
            .iter()
            .map(|c| {
                series(
                    header_row.then(|| abs1(CellRef::new(r0, *c))),
                    categories.clone(),
                    abs(RangeRef::new(CellRef::new(data_r0, *c), CellRef::new(r1, *c))),
                )
            })
            .collect()
    } else {
        let Some(&dc0) = data_cols.first() else { return vec![] };
        (data_r0..=r1)
            .map(|row| {
                series(
                    label_col.then(|| abs1(CellRef::new(row, c0))),
                    header_row.then(|| abs(RangeRef::new(CellRef::new(r0, dc0), CellRef::new(r0, c_last)))),
                    abs(RangeRef::new(CellRef::new(row, dc0), CellRef::new(row, c_last))),
                )
            })
            .collect()
    }
}

/// `r` of the sheet `sheet` as a chart's reference writes it: `Sheet1!$B$2:$B$5`.
fn absolute(sheet: &str, r: RangeRef) -> String {
    let at = |c: CellRef| format!("${}${}", kition_sheet_core::col_to_letters(c.col), c.row + 1);
    format!("{}!{}:{}", kition_sheet_formula::quote_sheet(sheet), at(r.start), at(r.end))
}

/// The cells `chart` shows and whether each series is a row of them: its series' block, else the
/// range it was made from.
pub fn chart_cells(chart: &Chart) -> Option<(String, bool)> {
    let made_from = chart.source.as_ref().map(|s| (s.formula.clone(), chart.by_rows));
    match series_block(&chart.series) {
        // One value a series says no direction: the chart knows.
        Some((cells, _)) if made_from.as_ref().is_some_and(|(source, _)| *source == cells) => made_from,
        block => block.or(made_from),
    }
}

/// The series of `chart` once it shows the block `r` of `sh`. Cells that only end sooner or later
/// than those it shows leave it its series, each of them longer or shorter; other cells make
/// series as a new chart does, a scatter chart's with X values, and the one in a former one's place
/// takes its looks: its type, its axis, its paint, its trendlines. What was made for the numbers
/// themselves (the name typed for them, [`forget_points`], custom error amounts) it takes only
/// while it shows the same ones: values from the same cell on, in the same direction.
pub fn series_for(wb: &Workbook, sh: &Sheet, r: RangeRef, by_rows: bool, chart: &Chart) -> Vec<stored::Series> {
    if let Some(series) = series_ending_at(sh, r, by_rows, chart) {
        return series;
    }
    let was = &chart.series;
    let mut series = series_from_range(wb, sh, &[r], by_rows, was.iter().any(|s| s.x_values.is_some()));
    // A bubble chart's sizes are the line of cells after its values.
    if was.iter().any(|s| s.sizes.is_some()) {
        let sized = |pair: &[stored::Series]| {
            let (values, sizes) = (pair.first()?, pair.get(1));
            Some(stored::Series { sizes: sizes.map(|s| s.values.clone()), ..values.clone() })
        };
        series = series.chunks(2).filter_map(sized).collect();
    }
    let slices = matches!(Plot::of(chart), Plot::Pie | Plot::Doughnut | Plot::Treemap | Plot::Sunburst);
    let same = |new: Option<&stored::NumberData>, old: Option<&stored::NumberData>| {
        let at = new.and_then(|cells| line_start(cells, by_rows));
        at.is_some() && at == old.and_then(|cells| line_start(cells, chart.by_rows))
    };
    for (new, old) in series.iter_mut().zip(was) {
        let data = std::mem::replace(new, old.clone());
        let same_values = same(Some(&data.values), Some(&old.values));
        if !same_values {
            forget_points(new, slices);
            drop_custom_amounts(&mut new.error_bars, &mut new.more_error_bars);
        }
        if !same_values || !same(data.x_values.as_ref(), old.x_values.as_ref()) {
            drop_custom_amounts(&mut new.x_error_bars, &mut new.more_x_error_bars);
        }
        if !same_values || !matches!(&old.name, stored::SeriesName::Text(typed) if !typed.is_empty()) {
            new.name = data.name;
        }
        (new.values, new.categories, new.x_values, new.sizes) = (data.values, data.categories, data.x_values, data.sizes);
    }
    series
}

/// The sheet and the cell the line of cells `data` starts at, and whether it is a row; one cell
/// runs as its chart's series do (`by_rows`).
fn line_start(data: &stored::NumberData, by_rows: bool) -> Option<(String, CellRef, bool)> {
    let stored::NumberData::Ref(data) = data else { return None };
    let Ok(kition_sheet_formula::Expr::Ref(cells)) = kition_sheet_formula::parse(&data.formula) else { return None };
    let kition_sheet_formula::SheetSel::Named(sheet) = &cells.sheet else { return None };
    let range = cells.range();
    Some((sheet.to_lowercase(), range.start, if range.count() == 1 { by_rows } else { range.height() == 1 }))
}

/// Takes from `s` what was set for single points, by their number, and the names typed for its
/// trendlines. `slices`: the chart paints each point as others paint a series, so the paint stays
/// and only a slice pulled out goes back.
fn forget_points(s: &mut stored::Series, slices: bool) {
    if slices {
        s.points.iter_mut().for_each(|point| point.explosion = None);
    } else {
        s.points.clear();
    }
    s.totals.clear();
    if let Some(labels) = &mut s.labels {
        labels.format.deleted.clear();
        labels.format.points.clear();
    }
    s.trendline.iter_mut().chain(&mut s.more_trendlines).for_each(|line| line.name = None);
}

/// Takes from a series' sets of error bars those with an amount given for each point.
fn drop_custom_amounts(first: &mut Option<stored::ErrorBars>, more: &mut Vec<stored::ErrorBars>) {
    let mut kept = first.take().into_iter().chain(std::mem::take(more)).filter(|bars| bars.kind != chart_words::CUSTOM_ERROR_BARS);
    *first = kept.next();
    *more = kept.collect();
}

/// [`series_for`] when `r` differs from the cells `chart` shows at most in the end of each series.
fn series_ending_at(sh: &Sheet, r: RangeRef, by_rows: bool, chart: &Chart) -> Option<Vec<stored::Series>> {
    let (cells, rows) = chart_cells(chart)?;
    let (sheet, body) = split_sheet(&cells);
    let was = RangeRef::parse(body)?;
    let across = |r: RangeRef| (r.start, if by_rows { r.end.row } else { r.end.col });
    if rows != by_rows || across(was) != across(r) || !sheet?.eq_ignore_ascii_case(&sh.name) {
        return None;
    }
    let mut series = chart.series.clone();
    if was == r {
        return Some(series);
    }
    for reference in series_refs(&mut series) {
        let Ok(kition_sheet_formula::Expr::Ref(cells)) = kition_sheet_formula::parse(reference) else { return None };
        let on_sheet = matches!(&cells.sheet, kition_sheet_formula::SheetSel::Named(name) if name.eq_ignore_ascii_case(&sh.name));
        let mut cells = cells.range();
        // Names, and what ends before the block does, stay.
        let ends = if by_rows { cells.end.col == was.end.col } else { cells.end.row == was.end.row };
        if !on_sheet || !ends {
            continue;
        }
        if by_rows {
            cells.end.col = r.end.col;
        } else {
            cells.end.row = r.end.row;
        }
        if cells.end.col < cells.start.col || cells.end.row < cells.start.row {
            return None;
        }
        *reference = absolute(&sh.name, cells);
    }
    Some(series)
}

/// Most cells a chart's source block may span (bounds the series it builds).
const MAX_CHART_CELLS: u64 = 1_000_000;

/// The cells a chart is made of: the range given (several areas side by side, sharing their
/// rows, as `A1:A5,C1:D5`), else the selection, else the current region.
fn chart_areas(s: &Session, p: &Json) -> Result<Vec<RangeRef>> {
    if p.get("range").is_none() {
        return Ok(vec![block(s, p)?]);
    }
    let areas = target_ranges(s, p)?;
    let Some(first) = areas.first() else { return Err(bad("chart.insert", "no range")) };
    if areas.iter().any(|a| (a.start.row, a.end.row) != (first.start.row, first.end.row)) {
        return Err(bad("chart.insert", "the areas of a chart's range share their rows, side by side (A1:A5,C1:D5)"));
    }
    Ok(areas)
}

/// Series kinds a combination chart takes (`seriesKinds`), as `drawing.chart` names them.
fn combo_series_kind(name: &str) -> Result<kition_office_core::chart::ChartKind> {
    kition_office_core::chart::ChartKind::parse(name)
        .filter(|k| !k.is_pie() && *k != kition_office_core::chart::ChartKind::Radar)
        .ok_or_else(|| bad("chart.insert", format!("a combination's series are column, bar, line, lineMarkers, area or scatter, not `{name}`")))
}

fn insert_chart(s: &mut Session, p: &Json) -> Result<Json> {
    let areas = chart_areas(s, p)?;
    let Some(&r) = areas.first() else { return Err(bad("chart.insert", "no range")) };
    let cells: u64 = areas.iter().map(RangeRef::count).sum();
    if cells > MAX_CHART_CELLS {
        return Err(bad("chart.insert", "range too large for a chart"));
    }
    let sheet = target_sheet(s, p)?;
    on_call_sheet(s, p, "at", sheet)?;
    let d = s.doc()?;
    let sh = d.wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
    let mut t = str_param(p, "kind").unwrap_or("column").to_string();
    // Series run along the longer dimension (more rows → series in columns).
    let data_h = r.height();
    let data_w: u32 = areas.iter().map(RangeRef::width).sum();
    let by_rows = data_w > data_h + 1 && areas.len() == 1;
    if t == "auto" {
        t = if data_h > 12 && data_w <= 3 { "line".into() } else { "column".into() };
    }
    let kind = chart_kind(&t, chart_subtype("chart.insert", &t, p)?)
        .ok_or_else(|| bad("chart.insert", format!("unknown chart kind `{t}`: `kind` is one of {CHART_KINDS}")))?;
    let scatter = kind.is_xy();
    let mut series = series_from_range(&d.wb, sh, &areas, by_rows && !scatter, scatter);
    if series.is_empty() {
        return Err(EngineError::Other("Select data for the chart first.".into()));
    }
    // A combination: each series' type as given, else Clustered Column - Line (the first
    // series columns, the others lines); `secondary` puts series on the second value axis.
    let types: Option<Vec<String>> = match p.get("seriesKinds") {
        None | Some(Json::Null) => None,
        Some(Json::Array(list)) => Some(
            list.iter()
                .map(|v| v.as_str().map(str::to_string).ok_or_else(|| bad("chart.insert", "`seriesKinds` lists kind names")))
                .collect::<Result<_>>()?,
        ),
        Some(other) => return Err(bad("chart.insert", format!("`seriesKinds` lists a kind per series, got {other}"))),
    };
    let secondary: Vec<u64> = match p.get("secondary") {
        None | Some(Json::Null) => vec![],
        Some(Json::Array(list)) => {
            list.iter().map(|v| v.as_u64().ok_or_else(|| bad("chart.insert", "`secondary` lists series indexes from 0"))).collect::<Result<_>>()?
        }
        Some(other) => return Err(bad("chart.insert", format!("`secondary` lists series indexes from 0, got {other}"))),
    };
    if (types.is_some() || !secondary.is_empty()) && kind != Plot::Combo {
        return Err(bad("chart.insert", "`seriesKinds` and `secondary` are for kind: combo"));
    }
    // The chart's type is its first series'; in a combination each series has its own.
    let (mut chart_type, _) = kind.kind();
    if kind == Plot::Combo {
        for (i, se) in series.iter_mut().enumerate() {
            se.kind = Some(match types.as_ref().and_then(|t| t.get(i)) {
                Some(name) => combo_series_kind(name)?,
                None if i == 0 => kition_office_core::chart::ChartKind::Column,
                None => kition_office_core::chart::ChartKind::Line,
            });
            se.secondary = secondary.contains(&(i as u64));
        }
        if let Some(first) = series.first().and_then(|se| se.kind.clone()) {
            chart_type = first;
        }
    }
    let totals = totals_param("chart.insert", p, kind)?;
    let id = next_object_id(&d.wb)?;
    let at = cell_param(p, "at").unwrap_or_else(|| CellRef::new(r.start.row, r.end.col + 2));
    let title = str_param(p, "title").map(str::to_string).or_else(|| {
        if series.len() == 1 {
            match &series[0].name {
                stored::SeriesName::Ref(n) => Some(kition_sheet_calc::evaluate(&d.wb, sheet, at, &n.formula).display()),
                stored::SeriesName::Text(t) if !t.is_empty() => Some(t.clone()),
                stored::SeriesName::Text(_) => None,
            }
        } else {
            Some("Chart Title".into())
        }
    });
    if let (Some(totals), Some(first)) = (totals, series.first_mut()) {
        first.totals = totals;
    }
    let mut stored_chart = stored::Chart {
        title,
        series,
        legend: Some(if kind.is_pie() { kition_office_core::chart::LegendPos::Right } else { kition_office_core::chart::LegendPos::Bottom }),
        style: Some(1),
        source: Some(stored::CellRef::new(
            &areas.iter().map(|a| format!("{}!{}", kition_sheet_formula::quote_sheet(&sh.name), a.a1())).collect::<Vec<_>>().join(","),
        )),
        by_rows,
        ..stored::Chart::default()
    };
    if kind == Plot::Combo {
        stored_chart.kind = chart_type;
        chart_spec::check_axes(&stored_chart).map_err(|clash| bad("chart.insert", clash.says("chart.insert")))?;
    } else {
        kind.set(&mut stored_chart);
    }
    stored_chart.set_gridlines(!matches!(kind, Plot::Pie | Plot::Doughnut | Plot::Treemap | Plot::Sunburst | Plot::Funnel));
    let chart = Chart {
        id,
        anchor: Anchor {
            cell: at,
            dx: 0.0,
            dy: 0.0,
            width: chart_size_param("chart.insert", p, "width")?.unwrap_or(480.0),
            height: chart_size_param("chart.insert", p, "height")?.unwrap_or(288.0),
            mode: anchor_mode_param("chart.insert", p)?.unwrap_or_default(),
            one_cell: false,
        },
        chart: stored_chart,
    };
    edit(s, |cx| {
        cx.sheet_mut(sheet)?.charts.push(chart);
        Ok(json!({"id": id}))
    })
}

/// The width or the height `key` gives a chart, pixels.
fn chart_size_param(command: &str, p: &Json, key: &str) -> Result<Option<f32>> {
    given_f64(command, p, key)?.map(|size| lengths::chart_size(key, size).map_err(|e| bad(command, e))).transpose()
}

/// A waterfall's `totals`: the points set as totals, by index from 0.
fn totals_param(command: &str, p: &Json, kind: Plot) -> Result<Option<Vec<usize>>> {
    let list = match p.get("totals") {
        None | Some(Json::Null) => return Ok(None),
        Some(Json::Array(list)) => list,
        Some(other) => return Err(bad(command, format!("`totals` lists the points set as totals, by index from 0, got {other}"))),
    };
    if kind != Plot::Waterfall {
        return Err(bad(command, "`totals` is for a waterfall chart"));
    }
    let mut out: Vec<usize> = list
        .iter()
        .map(|v| {
            v.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .map(|n| n as usize)
                .ok_or_else(|| bad(command, format!("`totals`: not a point index: {v}")))
        })
        .collect::<Result<_>>()?;
    out.sort_unstable();
    out.dedup();
    Ok(Some(out))
}

fn find_chart(s: &Session, p: &Json) -> Result<(usize, usize)> {
    let d = s.doc()?;
    let sheet = d.wb.active_sheet;
    let sh = d.wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
    let idx = match id_param("chart", p, "chart")? {
        Some(id) => sh.charts.iter().position(|c| c.id == id),
        None => sh.charts.len().checked_sub(1),
    };
    idx.map(|i| (sheet, i)).ok_or_else(|| bad("chart", "no such chart on the active sheet"))
}

fn chart_set(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "chart.set";
    let (si, ci) = find_chart(s, p)?;
    // Every value in the form it is read in, checked before anything changes: a value in another
    // form is refused, never taken as absent.
    let kind = given_text(C, p, "kind")?.flatten();
    // Text, or null for none: checked here, read below.
    given_text(C, p, "title")?;
    let title = p.get("title");
    let legend = given_text(C, p, "legend")?.flatten();
    let data_labels = given_bool(C, p, "dataLabels")?;
    let gridlines = given_bool(C, p, "gridlines")?;
    let style = match p.get("style") {
        None | Some(Json::Null) => None,
        Some(v) => Some(
            v.as_i64()
                .or_else(|| v.as_f64().filter(|n| n.fract() == 0.0 && n.is_finite()).map(|n| n as i64))
                .ok_or_else(|| bad(C, format!("`style` is a chart style number, a whole number from 1 to 16, got {v}")))?,
        ),
    };
    let x_title = given_text(C, p, "xTitle")?;
    let y_title = given_text(C, p, "yTitle")?;
    let at = match given_text(C, p, "at")?.flatten() {
        Some(text) => Some(
            CellRef::parse(split_sheet(text).1)
                .ok_or_else(|| bad(C, format!("`at` is the chart's top-left cell in A1 notation, such as \"C3\", got `{text}`")))?,
        ),
        None => None,
    };
    on_call_sheet(s, p, "at", si)?;
    let (width, height) = (chart_size_param(C, p, "width")?, chart_size_param(C, p, "height")?);
    let (dx, dy) = (given_f64(C, p, "dx")?, given_f64(C, p, "dy")?);
    let stored_style = style.map(|n| n.clamp(1, 16) as u32);
    edit(s, |cx| {
        let sh = cx.sheet_mut(si)?;
        if sh.is_protected() {
            return Err(EngineError::Other(PROTECTED.into()));
        }
        let Some(anchor) = sh.charts.get(ci).map(|c| lengths::put(sh, c.anchor, at, dx, dy)) else { return Ok(Json::Null) };
        let Some(c) = sh.charts.get_mut(ci) else { return Ok(Json::Null) };
        c.anchor = anchor;
        if let Some(t) = kind {
            let unknown = || bad(C, format!("unknown chart kind `{t}`: `kind` is one of {CHART_KINDS}"));
            retype(c, chart_kind(t, chart_subtype(C, t, p)?).ok_or_else(unknown)?).map_err(|clash| bad(C, clash.says(C)))?;
        }
        if let Some(totals) = totals_param(C, p, Plot::of(c))?
            && let Some(first) = c.series.first_mut()
        {
            first.totals = totals;
        }
        if let Some(t) = title {
            c.title = t.as_str().map(str::to_string);
        }
        if let Some(l) = legend {
            use kition_office_core::chart::LegendPos;
            c.legend = match l {
                "none" => None,
                "top" => Some(LegendPos::Top),
                "left" => Some(LegendPos::Left),
                "right" => Some(LegendPos::Right),
                "bottom" => Some(LegendPos::Bottom),
                other => return Err(bad(C, format!("unknown legend `{other}`: `legend` is none, top, left, right or bottom"))),
            };
        }
        if let Some(v) = data_labels {
            c.labels.value = v;
        }
        if let Some(v) = gridlines {
            c.set_gridlines(v);
        }
        if let Some(v) = stored_style {
            c.style = Some(v);
        }
        if let Some(t) = x_title {
            c.set_x_title(t.map(str::to_string));
        }
        if let Some(t) = y_title {
            c.set_y_title(t.map(str::to_string));
        }
        if let Some(w) = width {
            c.anchor.width = w;
        }
        if let Some(h) = height {
            c.anchor.height = h;
        }
        // The style is clamped to 1 through 16, as the parameter says: the answer is the one stored.
        Ok(stored_style.map_or(Json::Null, |style| json!({ "style": style })))
    })
}

fn chart_switch(s: &mut Session, p: &Json) -> Result<Json> {
    let (si, ci) = find_chart(s, p)?;
    edit(s, |cx| {
        let Some(sh) = cx.wb.sheet(si) else { return Ok(Json::Null) };
        if sh.is_protected() {
            return Err(EngineError::Other(PROTECTED.into()));
        }
        let Some(c) = sh.charts.get(ci) else { return Ok(Json::Null) };
        // Charts read from a file have no source range: take the block their series span.
        let Some((src, by_rows)) = c.source.clone().map(|s| (s.formula, c.by_rows)).or_else(|| series_block(&c.series)) else {
            return Ok(Json::Null);
        };
        let xy = Plot::of(c).is_xy();
        let (sheet_name, body) = split_sheet(&src);
        let src_sheet = sheet_name.and_then(|n| cx.wb.sheet_index(&n)).unwrap_or(si);
        if body.contains(',') {
            return Err(bad("chart.switchRowColumn", "a chart of several areas keeps its series in columns"));
        }
        let Some(mut r) = RangeRef::parse(body) else { return Ok(Json::Null) };
        let Some(ssh) = cx.wb.sheet(src_sheet) else { return Ok(Json::Null) };
        // Whole-column/row references (common in files) span a million cells: clip the block's
        // far edges to the cells in use, then refuse anything still too large to chart.
        if let Some(used) = ssh.used_range() {
            r.end.row = r.end.row.min(used.end.row).max(r.start.row);
            r.end.col = r.end.col.min(used.end.col).max(r.start.col);
        }
        if r.count() > MAX_CHART_CELLS {
            return Err(bad("chart.switchRowColumn", "range too large for a chart"));
        }
        let by_rows = !by_rows;
        let mut series = series_from_range(&cx.wb, ssh, &[r], by_rows, false);
        // A scatter chart's labels are its X values.
        if xy {
            for se in &mut series {
                se.x_values = se.categories.take().map(stored::NumberData::Ref);
            }
        }
        if let Some(c) = cx.sheet_mut(si)?.charts.get_mut(ci) {
            c.source.get_or_insert(stored::CellRef::new(&src));
            c.by_rows = by_rows;
            c.series = series;
        }
        Ok(Json::Null)
    })
}

/// The block a chart's series come from, and whether each series is a row of it: the bounding
/// range of the series names, categories (X values) and values, when they're all references to
/// one sheet.
pub fn series_block(series: &[stored::Series]) -> Option<(String, bool)> {
    let mut sheet: Option<String> = None;
    let mut bounds: Option<RangeRef> = None;
    let mut rows = 0;
    for s in series {
        let stored::NumberData::Ref(values) = &s.values else { return None };
        let labels = match (&s.categories, &s.x_values) {
            (Some(c), _) => Some(c),
            (None, Some(stored::NumberData::Ref(x))) => Some(x),
            _ => None,
        };
        let name = match &s.name {
            stored::SeriesName::Ref(r) => Some(r),
            stored::SeriesName::Text(_) => None,
        };
        for (i, f) in [Some(values), labels, name].into_iter().flatten().enumerate() {
            let Ok(kition_sheet_formula::Expr::Ref(r)) = kition_sheet_formula::parse(&f.formula) else { return None };
            let kition_sheet_formula::SheetSel::Named(n) = &r.sheet else { return None };
            if !sheet.get_or_insert_with(|| n.clone()).eq_ignore_ascii_case(n) {
                return None;
            }
            let range = r.range();
            if i == 0 && range.height() == 1 && range.width() > 1 {
                rows += 1;
            }
            bounds = Some(bounds.map_or(range, |b| b.union(&range)));
        }
    }
    Some((format!("{}!{}", kition_sheet_formula::quote_sheet(&sheet?), bounds?.a1()), rows > 0 && rows == series.len()))
}

fn chart_delete(s: &mut Session, p: &Json) -> Result<Json> {
    let (si, ci) = find_chart(s, p)?;
    edit(s, |cx| {
        cx.sheet_mut(si)?.charts.remove(ci);
        Ok(Json::Null)
    })
}

fn insert_sparkline(s: &mut Session, p: &Json) -> Result<Json> {
    let src = str_param(p, "range").ok_or_else(|| bad("sparkline.insert", "missing `range`"))?.to_string();
    let loc = cell_param(p, "location").ok_or_else(|| bad("sparkline.insert", "missing `location`"))?;
    let kind = match str_param(p, "kind") {
        Some("column") => SparklineKind::Column,
        Some("winLoss") => SparklineKind::WinLoss,
        Some("line") | None => SparklineKind::Line,
        Some(other) => return Err(bad("sparkline.insert", format!("unknown sparkline kind `{other}`: `kind` is line, column or winLoss"))),
    };
    let markers = bool_param(p, "markers").unwrap_or(false);
    // The sheet `sheet` names, else the one `location` names, else the active one (`range`, the
    // data, may be on another sheet).
    let sheet = sheet_of(s, p, "location")?;
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        sh.sparklines.retain(|x| x.cell != loc);
        sh.sparklines.push(Sparkline { cell: loc, source: src.clone(), kind, color: Color::Theme(4, 0), markers });
        // A sparkline is known by its cell.
        Ok(json!({"id": cell_id(&cx.wb, sheet, loc), "location": loc.a1()}))
    })
}

struct PictureInput {
    data: Vec<u8>,
    cell_mime: Option<&'static str>,
}

fn picture_input(s: &mut Session, p: &Json) -> Result<Option<PictureInput>> {
    let placement = str_param(p, "placement").unwrap_or("overCells");
    if !matches!(placement, "cell" | "overCells") {
        return Err(bad("image.insert", "placement must be cell or overCells"));
    }
    let data = if let Some(b) = str_param(p, "base64") {
        crate::io::base64_decode(b).ok_or_else(|| bad("image.insert", "invalid base64"))?
    } else if let Some(path) = str_param(p, "path") {
        s.read_path(path)?
    } else {
        s.ui_requests.push(crate::UiRequest::Dialog("insertPicture".into(), json!({"placement": placement})));
        return Ok(None);
    };
    let cell_mime = if placement == "cell" {
        Some(validate_cell_picture(&data)?)
    } else {
        if data.len() > 64 * 1024 * 1024 {
            return Err(bad("image.insert", "image larger than 64 MB"));
        }
        None
    };
    Ok(Some(PictureInput { data, cell_mime }))
}

fn insert_picture(s: &mut Session, p: &Json) -> Result<Json> {
    let Some(input) = picture_input(s, p)? else { return ok() };
    let d = s.doc()?;
    let at = if input.cell_mime.is_some() {
        match str_param(p, "at") {
            Some(a) => CellRef::parse(a).ok_or_else(|| bad("image.insert", "invalid cell address"))?,
            None => d.selection.active,
        }
    } else {
        cell_param(p, "at").unwrap_or(d.selection.active)
    };
    insert_picture_input(s, p, input, at)
}

/// A wrapper with a fixed origin never takes the picture command's selection default.
pub(super) fn insert_picture_at(s: &mut Session, p: &Json, at: CellRef) -> Result<Json> {
    let Some(input) = picture_input(s, p)? else { return ok() };
    insert_picture_input(s, p, input, at)
}

fn insert_picture_input(s: &mut Session, p: &Json, input: PictureInput, at: CellRef) -> Result<Json> {
    let PictureInput { data, cell_mime } = input;
    let alt = given_text("image.insert", p, "altText")?.flatten().unwrap_or("");
    // The sheet `sheet` names, else the one `at` names, else the active one.
    let sheet = sheet_of(s, p, "at")?;
    if let Some(mime) = cell_mime {
        let d = s.doc()?;
        let sh = d.wb.sheet(sheet).ok_or(EngineError::NoDocument)?;
        let at = sh.merge_at(at).map(|r| r.start).unwrap_or(at);
        let style = sh.style_id(at);
        if sh.is_protected() && d.wb.styles.get(style).protection.locked {
            return Err(EngineError::Other("The cell you're trying to change is on a protected sheet.".into()));
        }
        let picture = CellPicture { data: data.into(), mime: mime.into(), alt: alt.into(), awaited: None };
        return edit(s, |cx| {
            cx.sheet_mut(sheet)?.set_picture(at, std::sync::Arc::new(picture));
            cx.touch(sheet, at);
            Ok(json!({"cell": at.a1(), "placement": "cell"}))
        });
    }
    let mime = str_param(p, "mime")
        .map(str::to_string)
        .unwrap_or_else(|| if data.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png".into() } else { "image/jpeg".into() });
    let (w, h) = crate::io::image_size(&data).unwrap_or((320, 240));
    let d = s.doc()?;
    let id = next_object_id(&d.wb)?;
    let scale = (640.0 / w.max(1) as f32).min(1.0);
    let img = Image {
        id,
        anchor: Anchor {
            cell: at,
            dx: 0.0,
            dy: 0.0,
            width: given_f64("image.insert", p, "width")?.map(|v| v as f32).unwrap_or(w as f32 * scale),
            height: given_f64("image.insert", p, "height")?.map(|v| v as f32).unwrap_or(h as f32 * scale),
            // Pictures are inserted as "Move but don't size with cells" (`editAs="oneCell"`).
            mode: anchor_mode_param("image.insert", p)?.unwrap_or(kition_sheet_model::AnchorMode::MoveOnly),
            one_cell: false,
        },
        data: data.into(),
        awaited: None,
        mime,
        alt: alt.into(),
        blip_ext: None,
        crop: Default::default(),
        adjust: Default::default(),
    };
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        let anchor = sh.whole_anchor(img.anchor);
        sh.images.push(Image { anchor, ..img });
        Ok(json!({"id": id}))
    })
}

/// Validate before mutating the workbook; header dimensions alone do not prove the pixels decode.
pub(super) fn validate_cell_picture(data: &[u8]) -> Result<&'static str> {
    if data.len() > 16 * 1024 * 1024 {
        return Err(bad("image.insert", "cell pictures must be at most 16 MiB"));
    }
    let format = image::guess_format(data).map_err(|_| bad("image.insert", "choose a valid PNG or JPEG picture"))?;
    let mime = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        _ => return Err(bad("image.insert", "cell pictures support PNG and JPEG")),
    };
    let (width, height) = image::ImageReader::with_format(std::io::Cursor::new(data), format)
        .into_dimensions()
        .map_err(|_| bad("image.insert", "invalid image dimensions"))?;
    if width == 0 || height == 0 || width > 8192 || height > 8192 || u64::from(width) * u64::from(height) > 16_000_000 {
        return Err(bad("image.insert", "cell pictures are limited to 8192 pixels per side and 16 million pixels"));
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|_| bad("image.insert", "picture cannot be decoded within the 64 MiB limit"))?;
    Ok(mime)
}

fn insert_shape(s: &mut Session, p: &Json) -> Result<Json> {
    // The command's words for the outline: a preset, an arrow being a line with an arrowhead.
    let (kind, preset, arrow) = match str_param(p, "kind").unwrap_or("rectangle") {
        "rectangle" => (ShapeKind::Shape, "rect", false),
        "roundedRectangle" => (ShapeKind::Shape, "roundRect", false),
        "ellipse" => (ShapeKind::Shape, "ellipse", false),
        "triangle" => (ShapeKind::Shape, "triangle", false),
        "line" => (ShapeKind::Shape, "line", false),
        "arrow" => (ShapeKind::Shape, "line", true),
        "textBox" => (ShapeKind::TextBox, "rect", false),
        other => {
            return Err(bad(
                "shape.insert",
                format!("unknown `kind` `{other}`: rectangle, roundedRectangle, ellipse, triangle, line, arrow or textBox"),
            ));
        }
    };
    let command = if kind == ShapeKind::TextBox { "textBox.insert" } else { "shape.insert" };
    let (text_box, line) = (kind == ShapeKind::TextBox, preset == "line" && !arrow);
    let d = s.doc()?;
    let id = next_object_id(&d.wb)?;
    let at = cell_param(p, "at").unwrap_or(d.selection.active);
    let fill = if text_box { stored::Color::rgb(stored::Rgb(255, 255, 255)) } else { stored::Color::theme(stored::SchemeSlot::Accent1) };
    let pen = if text_box { stored::Color::rgb(stored::Rgb(0x80, 0x80, 0x80)) } else { super::drawing::accent_pen() };
    let mut shape = Shape {
        id,
        kind,
        anchor: Anchor {
            cell: at,
            dx: 0.0,
            dy: 0.0,
            width: f64_param(p, "width").unwrap_or(144.0) as f32,
            height: f64_param(p, "height").unwrap_or(if preset == "line" { 0.0 } else { 96.0 }) as f32,
            mode: anchor_mode_param(command, p)?.unwrap_or_default(),
            one_cell: false,
        },
        geometry: stored::Geom::preset(preset),
        fill: stored::Fill::Solid(fill),
        stroke: stored::Line {
            fill: Some(stored::Fill::Solid(pen)),
            tail: arrow.then_some(stored::LineEnd { kind: stored::LineEndKind::Triangle, ..Default::default() }),
            ..Default::default()
        },
        // A shape's text is white, as in a newly inserted shape.
        style_refs: (!(text_box || line)).then(|| kition_sheet_xlsx::DEFAULT_SHAPE_STYLE.to_string()),
        ..Default::default()
    };
    // Its text in the kit's look (a shape's in its middle, centred: `Shape::kit_text`).
    shape.set_text(text_or_empty(command, p, "text")?);
    let sheet = sheet_of(s, p, "at")?;
    // Its own fill and stroke, as `drawing.insert` takes them.
    super::drawing::format_new(s.doc()?.wb.sheet(sheet).ok_or(EngineError::NoDocument)?, &mut shape, command, p)?;
    edit(s, |cx| {
        cx.sheet_mut(sheet)?.shapes.push(shape);
        Ok(json!({"id": id}))
    })
}

/// A text box holds at most as many characters as a cell.
const SHAPE_TEXT_MAX_CHARS: usize = 32_767;

fn shape_set_text(s: &mut Session, p: &Json) -> Result<Json> {
    let id =
        p.get("id").and_then(Json::as_u64).and_then(|id| u32::try_from(id).ok()).ok_or_else(|| bad("shape.setText", "`id` must be a text box id"))?;
    let text = str_param(p, "text").ok_or_else(|| bad("shape.setText", "`text` must be a string"))?;
    if text.chars().nth(SHAPE_TEXT_MAX_CHARS).is_some() {
        return Err(bad("shape.setText", "`text` is longer than 32,767 characters"));
    }
    let d = s.doc()?;
    let sheet = d.wb.active_sheet;
    let sh = d.wb.active().ok_or_else(|| bad("shape.setText", "no such text box"))?;
    let shape = sh.shapes.iter().find(|shape| shape.id == id).ok_or_else(|| bad("shape.setText", "no such text box"))?;
    if shape.kind != ShapeKind::TextBox {
        return Err(bad("shape.setText", "the shape is not a text box"));
    }
    // Sheet protection locks drawing objects (there is no "edit objects" allowance yet).
    if sh.is_protected() {
        return Err(EngineError::Other(PROTECTED.into()));
    }
    if shape.text.text() == text {
        return ok();
    }
    edit(s, |cx| {
        let shape = cx.sheet_mut(sheet)?.shapes.iter_mut().find(|shape| shape.id == id).ok_or_else(|| bad("shape.setText", "no such text box"))?;
        shape.set_text(text);
        Ok(Json::Null)
    })
}

fn delete_object(s: &mut Session, p: &Json) -> Result<Json> {
    let id = u32_param(p, "id").ok_or_else(|| bad("object.delete", "missing `id`"))?;
    let kind = word_param("object.delete", p, "kind", &[("shape", "shape"), ("chart", "chart"), ("image", "image")], "shape")?.to_string();
    let sheet = s.doc()?.wb.active_sheet;
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        match kind.as_str() {
            "chart" => sh.charts.retain(|c| c.id != id),
            "image" => sh.images.retain(|c| c.id != id),
            _ => sh.shapes.retain(|c| c.id != id),
        }
        Ok(Json::Null)
    })
}

fn move_object(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "object.move";
    let id = u32_param(p, "id").ok_or_else(|| bad(C, "missing `id`"))?;
    let kind = word_param(C, p, "kind", &[("shape", "shape"), ("chart", "chart"), ("image", "image")], "")?.to_string();
    let (width, height) = if kind == "chart" {
        (chart_size_param(C, p, "width")?, chart_size_param(C, p, "height")?)
    } else {
        // A level line has no height.
        let size = |key: &str, least: f64| f64_param(p, key).map(|v| v.clamp(least, lengths::to_px(10_000.0)) as f32);
        (size("width", 1.0), size("height", 0.0))
    };
    let sheet = s.doc()?.wb.active_sheet;
    on_call_sheet(s, p, "at", sheet)?;
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        let anchor = match kind.as_str() {
            "chart" => sh.charts.iter().find(|c| c.id == id).map(|c| c.anchor),
            "image" => sh.images.iter().find(|c| c.id == id).map(|c| c.anchor),
            "shape" => sh.shapes.iter().find(|c| c.id == id).map(|c| c.anchor),
            _ => None,
        };
        let Some(anchor) = anchor else {
            return Err(bad(
                C,
                format!("no {} {id} on this sheet (`kind` is chart, image or shape)", if kind.is_empty() { "object" } else { kind.as_str() }),
            ));
        };
        let mut moved = lengths::put(sh, anchor, cell_param(p, "at"), f64_param(p, "dx"), f64_param(p, "dy"));
        moved.width = width.unwrap_or(moved.width);
        moved.height = height.unwrap_or(moved.height);
        let slot = match kind.as_str() {
            "chart" => sh.charts.iter_mut().find(|c| c.id == id).map(|c| &mut c.anchor),
            "image" => sh.images.iter_mut().find(|c| c.id == id).map(|c| &mut c.anchor),
            _ => sh.shapes.iter_mut().find(|c| c.id == id).map(|c| &mut c.anchor),
        };
        if let Some(slot) = slot {
            *slot = moved;
        }
        Ok(Json::Null)
    })
}

/// Sets an object's anchor mode ("Move and size with cells" / "Move but don't size with
/// cells" / "Don't move or size with cells"), so it follows — or ignores — its rows and columns
/// when the sheet is sorted or edited structurally.
fn set_anchor_mode(s: &mut Session, p: &Json) -> Result<Json> {
    let id = u32_param(p, "id").ok_or_else(|| bad("object.setAnchorMode", "missing `id`"))?;
    let kind = text_or_empty("object.setAnchorMode", p, "kind")?.to_string();
    if !matches!(kind.as_str(), "chart" | "image" | "shape") {
        return Err(bad("object.setAnchorMode", "kind must be chart, image or shape"));
    }
    let mode = anchor_mode_param("object.setAnchorMode", p)?
        .ok_or_else(|| bad("object.setAnchorMode", "missing `mode`: moveAndSize, moveOnly or absolute"))?;
    let sheet = s.doc()?.wb.active_sheet;
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        // A picture stays as large as it shows: hidden rows and columns are in its size while it is sized with its cells.
        let picture = sh.images.iter().find(|image| kind == "image" && image.id == id && image.anchor.mode != mode).map(|image| {
            let (_, _, width, height) = sh.shown_box(&image.anchor);
            sh.whole_anchor(Anchor { mode, width: width as f32, height: height as f32, ..image.anchor })
        });
        let anchor = match kind.as_str() {
            "chart" => sh.charts.iter_mut().find(|c| c.id == id).map(|c| &mut c.anchor),
            "image" => sh.images.iter_mut().find(|c| c.id == id).map(|c| &mut c.anchor),
            _ => sh.shapes.iter_mut().find(|c| c.id == id).map(|c| &mut c.anchor),
        };
        let Some(a) = anchor else { return Err(bad("object.setAnchorMode", "no such object")) };
        *a = picture.unwrap_or(Anchor { mode, ..*a });
        Ok(json!({"mode": anchor_mode_name(mode)}))
    })
}

// ---------------------------------------------------------------- links & comments

fn insert_link(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let at = cell_param(p, "cell").unwrap_or(s.doc()?.selection.active);
    const C: &str = "link.insert";
    if given_bool(C, p, "remove")?.unwrap_or(false) {
        return edit(s, |cx| {
            cx.sheet_mut(sheet)?.hyperlinks.remove(&at);
            Ok(Json::Null)
        });
    }
    // A checkbox cell holds TRUE or FALSE: no link (Insert Link is greyed there).
    if crate::cmd::extra::is_checkbox(&s.doc()?.wb, sheet, at) {
        return Err(EngineError::Other("A checkbox cell can't hold a link.".into()));
    }
    // Space around an address is not of it, but the name of a sheet may begin with some.
    let wb = &s.doc()?.wb;
    let of_sheet = |t: &str| split_sheet(t.strip_prefix('#').unwrap_or(t)).0.is_some_and(|name| wb.sheet_index(&name).is_some());
    let Some(target) = given_text(C, p, "target")?.flatten().map(|t| if of_sheet(t) { t } else { t.trim_ascii() }.to_string()) else {
        s.ui_requests.push(crate::UiRequest::Dialog("insertLink".into(), json!({})));
        return ok();
    };
    let text = given_text(C, p, "text")?.flatten().map(str::to_string);
    let tooltip = given_text(C, p, "tooltip")?.flatten().map(str::to_string);
    edit(s, |cx| {
        let link_style = cx.wb.styles.derive(cx.wb.sheet(sheet).map(|sh| sh.style_id(at)).unwrap_or_default(), |st| {
            st.font.color = Color::Theme(10, 0);
            st.font.underline = Underline::Single;
        });
        let sh = cx.sheet_mut(sheet)?;
        if let Some(t) = text.clone().or_else(|| sh.value(at).is_empty().then(|| target.clone())) {
            sh.set_cell(at, Cell { value: kition_sheet_core::Value::text(t.as_str()), formula: None, style: link_style, rich: None });
        } else {
            sh.set_style(at, link_style);
        }
        sh.hyperlinks.insert(at, Hyperlink::new(target.clone(), tooltip.clone()));
        cx.touch(sheet, at);
        // A link is known by its cell.
        Ok(json!({"id": cell_id(&cx.wb, sheet, at), "cell": at.a1()}))
    })
}

// ---------------------------------------------------------------- comments

/// A cell with its sheet (`Sheet1!B4`, `'My Sheet'!B4`): how a sparkline and a link are known, and
/// where a thread is (`cell`).
pub fn cell_id(wb: &Workbook, sheet: usize, at: CellRef) -> String {
    let name = wb.sheet(sheet).map(|sh| sh.name.clone()).unwrap_or_default();
    format!("{}!{}", crate::formula::printer::quote_sheet(&name), at.a1())
}

/// The prefix of a thread's id, `thread:<id>`.
const THREAD: &str = "thread:";
/// The prefix of a comment's id, `comment:<id>`.
const COMMENT: &str = "comment:";

/// Where a thread is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// On a cell of a sheet, by the sheet's place in the workbook.
    Cell(usize, CellRef),
    /// On none, its cells deleted: its place among the workbook's lost threads
    /// ([`Workbook::lost_threads`]).
    Lost(usize),
}

impl On {
    pub fn thread(self, wb: &Workbook) -> Option<&Comment> {
        match self {
            On::Cell(sheet, at) => wb.sheet(sheet)?.comments.get(&at),
            On::Lost(place) => wb.lost_threads.get(place).map(|lost| &lost.comment),
        }
    }

    fn thread_mut(self, wb: &mut Workbook) -> Result<&mut Comment> {
        let found = match self {
            On::Cell(sheet, at) => wb.sheet_mut(sheet).and_then(|sheet| sheet.comments.get_mut(&at)),
            On::Lost(place) => wb.lost_threads.get_mut(place).map(|lost| &mut lost.comment),
        };
        found.ok_or_else(no_comment)
    }

    /// The cell it is on, or the one it was on, with its sheet.
    fn label(self, wb: &Workbook) -> String {
        match self {
            On::Cell(sheet, at) => cell_id(wb, sheet, at),
            On::Lost(place) => wb.lost_threads.get(place).map(|lost| lost.label.clone()).unwrap_or_default(),
        }
    }
}

/// The refusal of a command that names a cell without a comment.
fn no_comment() -> EngineError {
    EngineError::Other("There's no comment in this cell.".into())
}

/// A thread as the comment commands name it: where it is, its id (`thread:…`) and its comments'
/// (`comment:…`), the first comment's first.
pub struct Thread {
    pub on: On,
    pub id: String,
    pub comments: Vec<String>,
}

/// A thread on a cell ([`Thread`]): its sheet and cell, its id and its comments'.
pub struct NamedThread {
    pub sheet: usize,
    pub at: CellRef,
    pub id: String,
    pub comments: Vec<String>,
}

/// Every thread of the workbook in order ([`threads`], then the ones whose cells were deleted),
/// named as `comment.list`, the comment commands and the comments part name them: a comment by the
/// KDM object id derived from its own id ([`kition_sheet_model::comment_key`], the threaded
/// comment's GUID the file keeps), a thread by one derived from the id of the comment that opened
/// it ([`kition_sheet_model::thread_key`]), which it keeps when that comment is deleted. They are
/// the ids of the KDM state's `CommentThread` and `Comment` objects, so the embed's comment events
/// (`thread:<id>`, `comment:<id>`) name them alike. A comment whose id a comment before it has (a
/// file that names one twice) is named by one made from its place, so the workbook names each
/// comment once.
pub fn every_thread(wb: &Workbook) -> Vec<Thread> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let on_cells = threads(wb).into_iter().map(|(sheet, at)| On::Cell(sheet, at));
    for on in on_cells.chain((0..wb.lost_threads.len()).map(On::Lost)) {
        let Some(c) = on.thread(wb) else { continue };
        let place = match on {
            On::Cell(sheet, at) => format!("{}!{at}", wb.sheet(sheet).map_or(0, |sheet| sheet.sheet_id)),
            On::Lost(_) => on.label(wb),
        };
        let ids = std::iter::once(c.info.id.clone()).chain((0..c.replies.len()).map(|i| c.reply_info(i).id));
        let keys: Vec<String> = ids
            .enumerate()
            .map(|(n, id)| {
                let key = comment_key(&id, || format!("{place}/{n}"));
                if seen.insert(key.clone()) {
                    return key;
                }
                let again = comment_key("", || format!("{place}/{n}/again/{key}"));
                seen.insert(again.clone());
                again
            })
            .collect();
        let Some(first) = keys.first() else { continue };
        let key = if c.thread.is_empty() { thread_key(first) } else { c.thread.clone() };
        out.push(Thread { on, id: format!("{THREAD}{key}"), comments: keys.iter().map(|key| format!("{COMMENT}{key}")).collect() });
    }
    out
}

/// The threads of [`every_thread`] that are on a cell.
pub fn named_threads(wb: &Workbook) -> Vec<NamedThread> {
    every_thread(wb)
        .into_iter()
        .filter_map(|Thread { on, id, comments }| match on {
            On::Cell(sheet, at) => Some(NamedThread { sheet, at, id, comments }),
            On::Lost(_) => None,
        })
        .collect()
}

/// The thread at `on`, named ([`every_thread`]).
fn named_at(wb: &Workbook, on: On) -> Option<Thread> {
    every_thread(wb).into_iter().find(|t| t.on == on)
}

/// What `id` names (`thread:…` or `comment:…`, as `comment.list` gives them): where its thread is
/// and, for a comment, its place in the thread (0 the first, 1 its first reply, …).
fn named(wb: &Workbook, id: &str) -> Option<(On, Option<usize>)> {
    every_thread(wb).into_iter().find_map(|t| {
        if t.id == id {
            return Some((t.on, None));
        }
        t.comments.iter().position(|c| c == id).map(|n| (t.on, Some(n)))
    })
}

/// The cell, with its sheet (`Sheet1!B4`), of the thread `id` names or holds the comment `id`
/// names (`thread:…`, `comment:…`, as `comment.list` gives them); `None` for one whose cells were
/// deleted.
pub fn cell_named(wb: &Workbook, id: &str) -> Option<String> {
    match named(wb, id)?.0 {
        On::Cell(sheet, at) => Some(cell_id(wb, sheet, at)),
        On::Lost(_) => None,
    }
}

/// The call's cell, as `cell` names it: the cell of the thread `id` names (`thread:…`, as
/// `comment.list` gives it) and the anchor's sheet and cell (`anchor.page`, `anchor.label`) become
/// `cell`.
fn thread_params(s: &Session, p: &Json, cmd: &str) -> Result<Json> {
    let mut out = p.clone();
    let Some(map) = out.as_object_mut() else { return Ok(out) };
    if let Some(id) = p.get("id") {
        let cell = match thread_named(&s.doc()?.wb, id, false, cmd)?.0 {
            On::Cell(sheet, at) => cell_id(&s.doc()?.wb, sheet, at),
            On::Lost(_) => return Err(bad(cmd, "the cells of this thread were deleted: comment.move puts it on another cell")),
        };
        map.insert("cell".into(), json!(cell));
    } else if let Some(anchor) = p.get("anchor").filter(|_| cmd != "comment.move") {
        map.insert("cell".into(), json!(anchor_cell(anchor, cmd)?));
    }
    Ok(out)
}

/// What the parameter `id` names: a thread, or for `either` a comment too, with its place in it.
fn thread_named(wb: &Workbook, id: &Json, either: bool, cmd: &str) -> Result<(On, Option<usize>)> {
    let what = if either {
        "a thread's id (`thread:…`) or a comment's (`comment:…`), as comment.list gives them"
    } else {
        "a thread's id, `thread:…` as comment.list gives it"
    };
    let id = id.as_str().ok_or_else(|| bad(cmd, format!("`id` is {what}")))?;
    named(wb, id).filter(|(_, n)| either || n.is_none()).ok_or_else(|| bad(cmd, format!("no thread `{id}`: `id` is {what}")))
}

/// The thread a call acts on and the comment of it the call names (its place in the thread, 0 the
/// first): by `id` (a thread's; for `comment.edit` and `comment.delete` a comment's too) and
/// `comment` (a comment's id, or its place), wherever the thread is; else by its anchor's cell or
/// by `cell`, which any cell of a thread's range is; else the active cell.
fn addressed(s: &Session, p: &Json, cmd: &str) -> Result<(On, Option<usize>)> {
    let wb = &s.doc()?.wb;
    let either = matches!(cmd, "comment.edit" | "comment.delete");
    let mut found = match p.get("id") {
        Some(id) => Some(thread_named(wb, id, either, cmd)?),
        None => None,
    };
    let mut place = None;
    match p.get("comment").filter(|_| either) {
        Some(Json::String(comment)) if comment.starts_with(COMMENT) => {
            let (on, n) = named(wb, comment)
                .ok_or_else(|| bad(cmd, format!("no comment `{comment}`: `comment` is a comment's id, `comment:…` as comment.list gives it")))?;
            if found.is_some_and(|(thread, _)| thread != on) {
                return Err(bad(cmd, format!("the comment `{comment}` is not in the thread `id` names")));
            }
            found = Some((on, n));
        }
        Some(_) => place = comment_index(p, cmd)?,
        None => {}
    }
    if let Some((on, n)) = found {
        return Ok((on, n.or(place)));
    }
    let p = &thread_params(s, p, cmd)?;
    let sheet = target_sheet(s, p)?;
    let at = cell_param(p, "cell").unwrap_or(s.doc()?.selection.active);
    Ok((On::Cell(sheet, covering(s, sheet, at)?), place))
}

/// The cell an anchor names (CM-C3): `label` (`Sheet1!B4`, `B4`, a range's first cell) on the sheet
/// `page` names.
fn anchor_cell(anchor: &Json, cmd: &str) -> Result<String> {
    let label = str_param(anchor, "label")
        .ok_or_else(|| bad(cmd, "the anchor names its cell in `label`, such as {\"page\": \"Sheet1\", \"label\": \"B4\"}"))?;
    let (sheet, body) = split_sheet(label);
    let first = body.split(':').next().unwrap_or(body);
    CellRef::parse(first).ok_or_else(|| bad(cmd, format!("the anchor's label `{label}` is not a cell")))?;
    let sheet = sheet.or_else(|| str_param(anchor, "page").map(str::to_string));
    Ok(match sheet {
        Some(name) => format!("{}!{first}", crate::formula::printer::quote_sheet(&name)),
        None => first.to_string(),
    })
}

/// The range an `anchor`'s label names, when it names more than one cell (`Sheet1!B3:D7`).
fn anchor_range(p: &Json) -> Option<RangeRef> {
    let label = str_param(p.get("anchor")?, "label")?;
    let range = RangeRef::parse(split_sheet(label).1)?;
    (!range.is_single()).then_some(range)
}

/// The display name a comment is written with: the host's `name`, else `author` (CM-C5).
fn comment_author(p: &Json) -> String {
    str_param(p, "name").filter(|name| !name.is_empty()).or_else(|| str_param(p, "author")).unwrap_or("").to_string()
}

/// Whether the call is an agent's or the host's (an `agent` or `system` origin), who keep their
/// rights and name the writer themselves.
fn on_behalf(s: &Session) -> bool {
    matches!(s.origin().kind, kdm_model::kition_kit::kdm::OriginKind::Agent | kdm_model::kition_kit::kdm::OriginKind::System)
}

/// Who runs a comment command, by the one rule of every kit
/// (`kition_kit::comments::Caller::serving`), and what they may do. The person writes as the
/// identity the host gave the session, else as the local person; the agent of that person as
/// itself (`agent:<person>`), and so does the host.
fn caller(s: &Session) -> Caller {
    let person = person(s).map(|(_, name)| name).filter(|name| !name.trim().is_empty()).or_else(|| s.comment_name.clone());
    let caller = Caller::serving(&s.origin(), s.comment_role(), person.as_deref());
    match &s.comment_identity {
        Some((me, _)) if caller.person && !me.is_empty() => Caller { principal: me.clone(), ..caller },
        _ => caller,
    }
}

/// Who writes a comment: `(display name, principal)`. The person writes as themselves, the
/// identity the host gave the session, whatever `author` and `name` the call gives (decision D5);
/// where no one is known, the call names the writer (`name`, else `author`), and a call that names
/// none is the local person's. An agent and the host write under their own id, their name the one
/// they are known by. A writer without a name is shown by their id.
fn comment_writer(s: &Session, p: &Json) -> (String, String) {
    let caller = caller(s);
    let named = comment_author(p);
    match &s.comment_identity {
        Some((me, name)) if caller.person => (if name.is_empty() { me.clone() } else { name.clone() }, me.clone()),
        None if caller.person && !named.is_empty() => (named, String::new()),
        // The unnamed local writer's fallback id is already the display name.
        None if caller.person && caller.name.is_none() => (caller.principal, String::new()),
        _ => {
            let name = Some(named).filter(|name| !name.is_empty()).or(caller.name).unwrap_or_else(|| caller.principal.clone());
            (name, caller.principal)
        }
    }
}

/// The author of a comment as `comment.list` gives it: its writer's principal, else their name (a
/// comment read from a file is its writer's by name).
fn listed_author<'a>(name: &'a str, info: &'a CommentInfo) -> &'a str {
    if info.principal.is_empty() { name } else { &info.principal }
}

/// Whether `who` wrote a comment (`kition_kit::comments::is_own`): by its principal when it has
/// one, else a person's by name; an agent's by its id alone.
fn owns(who: &Caller, name: &str, info: &CommentInfo) -> bool {
    is_own(listed_author(name, info), Some(name), &who.principal, who.name.as_deref())
}

/// Whose comments are told apart: an agent and the host always change the text of their own
/// comments only, and so does the person the host named, editor or commenter (D4, KitCommon
/// CM-C12). `None`: a person no one knows, for whom nothing is checked.
fn checked(s: &Session) -> Option<Caller> {
    (on_behalf(s) || s.comment_identity.is_some()).then(|| caller(s))
}

/// Who may delete and move only their own threads and comments: one who may only comment (D4,
/// KitCommon CM-C12; resolving and reopening are anyone's who may comment); an editor any. `None`:
/// nothing checked.
fn thread_owner(s: &Session) -> Option<Caller> {
    checked(s).filter(|caller| caller.role == Role::Comment)
}

/// The person the host gave the session, their display name the editor's (`setCommentName`) when
/// the identity gives none: by it a comment read from a file is theirs (KitCommon CM-C12).
fn person(s: &Session) -> Option<(String, String)> {
    s.comment_identity.clone().map(|(me, name)| match (name.is_empty(), &s.comment_name) {
        (true, Some(given)) => (me, given.clone()),
        _ => (me, name),
    })
}

/// Refuses comment `place` (0 the first) of the thread at `on` to one who did not write it; `what`
/// is what they tried (`edit`, `delete`).
fn check_owner(who: Option<&Caller>, wb: &Workbook, on: On, place: usize, what: &str) -> Result<()> {
    let (Some(who), Some(c)) = (who, on.thread(wb)) else { return Ok(()) };
    let Some((name, info)) = writers(c).nth(place) else { return Ok(()) };
    if owns(who, &name, &info) {
        return Ok(());
    }
    if who.person {
        return Err(EngineError::Other(format!("Only its author may {what} this comment.")));
    }
    let id = named_at(wb, on).and_then(|thread| thread.comments.get(place).cloned()).unwrap_or_default();
    let does = if what == "edit" { "changes" } else { "deletes" };
    let author = listed_author(&name, &info);
    Err(EngineError::Other(format!("invalid-params: {id} is {author:?}'s: only its author {does} it; comment.reply answers it")))
}

/// Who wrote each comment of a thread: their name, and what else is known of it.
fn writers(c: &Comment) -> impl Iterator<Item = (String, CommentInfo)> + '_ {
    std::iter::once((c.author.clone(), c.info.clone())).chain(c.replies.iter().enumerate().map(|(i, (name, _))| (name.clone(), c.reply_info(i))))
}

/// Refuses a thread `who` did not write every comment of: one who may only comment deletes and
/// moves only such a thread (KitCommon CM-C12). `what` is what they tried (`delete`, `move`).
fn check_thread_owner(who: Option<&Caller>, wb: &Workbook, on: On, what: &str) -> Result<()> {
    let (Some(who), Some(c)) = (who, on.thread(wb)) else { return Ok(()) };
    let Some((place, (name, info))) = writers(c).enumerate().find(|(_, (name, info))| !owns(who, name, info)) else { return Ok(()) };
    if who.person {
        return Err(EngineError::Other(format!("Only its author may {what} this thread: someone else wrote a comment in it.")));
    }
    let thread = named_at(wb, on);
    let comment = thread.as_ref().and_then(|thread| thread.comments.get(place).cloned()).unwrap_or_default();
    Err(EngineError::Other(format!(
        "invalid-params: {} holds {comment}, {:?}'s: one who may only comment {what}s a thread only when its every comment is their own; only its author deletes that comment",
        thread.map(|thread| thread.id).unwrap_or_default(),
        listed_author(&name, &info)
    )))
}

/// Why a note takes no comment: a cell holds a note or a thread, and a note has no replies.
const NOTE_TAKES_NO_COMMENT: &str = "This cell has a note. A note has no replies and a cell holds a note or a comment, not both: convert the note to a comment first (comment.convertNotes).";

/// Why a commenter clears no comments in bulk (D4).
pub(crate) const BULK_CLEAR: &str = "Only an editor may delete the comments of a range: delete your own one by one.";

/// Why a thread takes no note: a cell holds a note or a thread.
const THREAD_TAKES_NO_NOTE: &str = "This cell has a comment. A cell holds a note or a comment, not both: delete the comment first to write a note.";

/// What a comment written now says besides its writer and text ([MS-XLSX] 2.6.208): its id and
/// when it was written. The id is made from the time and what the comment is, so the same steps
/// make the same ids.
fn written_now(wb: &Workbook, on: On, index: usize, author: &str, text: &str) -> CommentInfo {
    let created = kdm_model::kition_kit::comments::now();
    let seed = format!("{created}/{}/{index}/{author}/{text}", on.label(wb));
    CommentInfo { id: kition_sheet_model::guid(&seed), created, ..Default::default() }
}

fn comment_text(p: &Json, cmd: &str) -> Result<String> {
    Ok(str_param(p, "body").ok_or_else(|| bad(cmd, "missing `body`"))?.to_string())
}

/// Why a note takes no mentions: only a threaded comment names the people it mentions.
const NOTE_TAKES_NO_MENTIONS: &str = "A note mentions no one: only a comment (a thread) has mentions. Write the text without `mentions`, or convert the note to a comment first (comment.convertNotes).";

/// At most this many people are mentioned in one comment.
const MENTIONS_LIMIT: usize = 256;

/// A mention a call asks for: the person (the host's id of them), the name the text shows, and
/// where `@Name` is in the text, in UTF-16 units.
#[derive(Clone, Debug)]
struct Asked {
    person: String,
    name: String,
    start: u32,
    length: u32,
}

/// The characters of `text` from `start`, `length` long, counted in UTF-16 units; `None` when
/// they are not all in the text or cut a character in two.
fn utf16_slice(text: &str, start: u32, length: u32) -> Option<String> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let end = usize::try_from(start.checked_add(length)?).ok()?;
    String::from_utf16(units.get(usize::try_from(start).ok()?..end)?).ok()
}

/// The `mentions` a call gives for its `text` (`[{person, name, start, length}]`, `start` and
/// `length` in UTF-16 units over `@Name`, the `@` included); `None` when it gives none. Each must
/// cover `@` and its name in the text, and no two may overlap.
fn mentions_param(p: &Json, text: &str, cmd: &str) -> Result<Option<Vec<Asked>>> {
    let Some(v) = p.get("mentions") else { return Ok(None) };
    let all = v.as_array().ok_or_else(|| bad(cmd, "`mentions` is a list of {person, name, start, length}"))?;
    if all.len() > MENTIONS_LIMIT {
        return Err(bad(cmd, format!("a comment mentions at most {MENTIONS_LIMIT} people")));
    }
    let mut out = Vec::with_capacity(all.len());
    for (i, m) in all.iter().enumerate() {
        let field = |key: &str| m.get(key).and_then(Json::as_str).map(str::trim).filter(|s| !s.is_empty() && s.chars().count() <= 256);
        let number = |key: &str| m.get(key).and_then(Json::as_u64).and_then(|n| u32::try_from(n).ok());
        let (Some(person), Some(name), Some(start), Some(length)) = (field("person"), field("name"), number("start"), number("length")) else {
            return Err(bad(cmd, format!("`mentions[{i}]` needs `person`, `name`, `start` and `length` (UTF-16 units over \"@Name\")")));
        };
        let wanted = format!("@{name}");
        match utf16_slice(text, start, length) {
            // `@` and the name, letter case aside (KitCommon CM-C13).
            Some(found) if found.chars().flat_map(char::to_lowercase).eq(wanted.chars().flat_map(char::to_lowercase)) => {}
            found => {
                let found = found.map_or_else(|| "nothing (the range is outside the text)".to_owned(), |f| format!("`{f}`"));
                return Err(bad(
                    cmd,
                    format!("`mentions[{i}]` needs `{wanted}` at {start}..{}, found {found}", u64::from(start) + u64::from(length)),
                ));
            }
        }
        out.push(Asked { person: person.to_owned(), name: name.to_owned(), start, length });
    }
    let mut spans: Vec<(u32, u32)> = out.iter().map(|m| (m.start, m.start + m.length)).collect();
    spans.sort_unstable();
    if spans.windows(2).any(|w| matches!(w, [a, b] if b.0 < a.1)) {
        return Err(bad(cmd, "two mentions overlap"));
    }
    Ok(Some(out))
}

/// The workbook person a mention of `person` named `name` is: the one whose `userId` or `id` it
/// is, else a new one made for the mention (`providerId="PeoplePicker"`, [MS-XLSX] 2.3.7.1,
/// `userId` the host's id of the person).
fn mentioned_person(persons: &mut Vec<Person>, person: &str, name: &str) -> String {
    if let Some(p) = persons.iter().find(|p| p.user_id.as_deref() == Some(person) || p.id == person) {
        return p.id.clone();
    }
    let id = kition_sheet_model::guid(&format!("mention/{person}"));
    persons.push(Person {
        display_name: name.to_owned(),
        id: id.clone(),
        user_id: Some(person.to_owned()),
        provider_id: Some("PeoplePicker".to_owned()),
    });
    id
}

/// The mentions `asked` as a comment stores them, each with its person and an id of its own made
/// from `seed` (the comment's place and time).
fn to_mentions(persons: &mut Vec<Person>, asked: &[Asked], seed: &str) -> Vec<Mention> {
    asked
        .iter()
        .enumerate()
        .map(|(i, m)| Mention {
            person: mentioned_person(persons, &m.person, &m.name),
            id: kition_sheet_model::guid(&format!("{seed}/mention/{i}/{}", m.person)),
            start: m.start,
            length: m.length,
        })
        .collect()
}

/// The cell of the comment `at` names on `sheet`: `at` when it has a note or a thread, else the
/// cell of a thread whose range holds `at` (the first by rows), so any cell of a range finds it.
fn covering(s: &Session, sheet: usize, at: CellRef) -> Result<CellRef> {
    let Some(sh) = s.doc()?.wb.sheet(sheet) else { return Ok(at) };
    if sh.comments.contains_key(&at) {
        return Ok(at);
    }
    Ok(sh.comments.iter().find(|(_, c)| c.range.is_some_and(|r| r.contains(at))).map_or(at, |(cell, _)| *cell))
}

fn add_comment(s: &mut Session, p: &Json, threaded: bool) -> Result<Json> {
    let cmd = if threaded { "comment.add" } else { "comment.addNote" };
    if !threaded && p.get("mentions").is_some() {
        return Err(bad(cmd, NOTE_TAKES_NO_MENTIONS));
    }
    // An agent and the host say where the comment goes; the selection is the person's.
    let by_person = !on_behalf(s);
    // Neither a cell nor an anchor named: the comment is on the selection.
    let on_selection = ["cell", "anchor", "id"].iter().all(|key| p.get(*key).is_none());
    let p = &thread_params(s, p, cmd)?;
    let sheet = target_sheet(s, p)?;
    let d = s.doc()?;
    // A comment is on one cell: anchored on a selected range, it is on the range's active cell.
    let active =
        (by_person && sheet == d.wb.active_sheet && anchor_range(p).is_some_and(|r| r.contains(d.selection.active))).then_some(d.selection.active);
    let at = active.or_else(|| cell_param(p, "cell")).unwrap_or(d.selection.active);
    let selected = (on_selection && sheet == d.wb.active_sheet)
        .then(|| d.selection.ranges.iter().rev().find(|r| r.contains(d.selection.active)).copied())
        .flatten();
    // The person's comment on a cell of a thread's range goes to that thread, as one on the
    // thread's own cell does (any cell of a range finds its thread); a note is about its cell alone.
    let at = if threaded && by_person { covering(s, sheet, at)? } else { at };
    let on = On::Cell(sheet, at);
    // One command does one thing: an agent answers a thread with comment.reply.
    if threaded
        && !by_person
        && on.thread(&d.wb).is_some_and(|c| c.threaded)
        && let Some(thread) = named_at(&d.wb, on)
    {
        return Err(bad(
            cmd,
            format!("{} has the thread {}, and a cell holds one: comment.reply answers in it", cell_id(&d.wb, sheet, at), thread.id),
        ));
    }
    // A thread is about the range it is anchored on (the anchor's, else the selected one), kept
    // beside its cell; a note is about its cell alone.
    let range = anchor_range(p).or(selected).filter(|r| threaded && r.contains(at) && !r.is_single());
    let text = comment_text(p, cmd)?;
    let asked = mentions_param(p, &text, cmd)?;
    let (author, principal) = comment_writer(s, p);
    edit(s, |cx| {
        let index = on.thread(&cx.wb).map_or(0, |c| c.replies.len() + 1);
        let mut info = if threaded { written_now(&cx.wb, on, index, &author, &text) } else { CommentInfo::default() };
        info.principal = principal.clone();
        if let Some(asked) = &asked {
            let seed = format!("{}/{}", info.created, cell_id(&cx.wb, sheet, at));
            info.mentions = to_mentions(&mut cx.wb.persons, asked, &format!("{seed}/{index}"));
        }
        let comments = &mut cx.sheet_mut(sheet)?.comments;
        match comments.get_mut(&at) {
            // A cell holds a note or a thread, never both (one legacy comment per cell, ISO/IEC
            // 29500 18.7.3): a note takes no comment until it is converted.
            Some(c) if threaded && !c.threaded => Err(EngineError::Other(NOTE_TAKES_NO_COMMENT.into())),
            // and a thread takes no note: its comments would be lost.
            Some(c) if !threaded && c.threaded => Err(EngineError::Other(THREAD_TAKES_NO_NOTE.into())),
            // A thread on the cell already: the new comment is its reply.
            Some(c) if threaded => {
                c.push_reply(author.clone(), text.clone(), info);
                Ok(())
            }
            old => {
                // A note written again keeps its box.
                let shape = old.and_then(|c| c.shape.clone());
                let c = Comment { author: author.clone(), text: text.clone(), threaded, hidden: true, info, shape, range, ..Default::default() };
                comments.insert(at, c);
                Ok(())
            }
        }
    })?;
    let id = named_at(&s.doc()?.wb, on).map(|t| t.id).unwrap_or_default();
    Ok(json!({"id": id, "cell": at.a1()}))
}

fn reply_comment(s: &mut Session, p: &Json) -> Result<Json> {
    let (on, _) = addressed(s, p, "comment.reply")?;
    let text = comment_text(p, "comment.reply")?;
    let asked = mentions_param(p, &text, "comment.reply")?;
    let (author, principal) = comment_writer(s, p);
    edit(s, |cx| {
        let c = on.thread(&cx.wb).ok_or_else(no_comment)?;
        // A note has no replies: only a thread does.
        if !c.threaded {
            return Err(EngineError::Other(NOTE_TAKES_NO_COMMENT.into()));
        }
        let index = c.replies.len() + 1;
        let mut info = written_now(&cx.wb, on, index, &author, &text);
        info.principal = principal.clone();
        if let Some(asked) = &asked {
            let seed = format!("{}/{}/{index}", info.created, on.label(&cx.wb));
            info.mentions = to_mentions(&mut cx.wb.persons, asked, &seed);
        }
        on.thread_mut(&mut cx.wb)?.push_reply(author.clone(), text.clone(), info);
        Ok(())
    })?;
    // The thread's id and the new reply's, as comment.list names them (a new comment may get its
    // id when the edit is committed).
    let thread = named_at(&s.doc()?.wb, on).ok_or_else(no_comment)?;
    Ok(json!({"comment": thread.comments.last(), "id": thread.id}))
}

/// Which comment of a thread `comment` names by its place: 0 the first, 1 its first reply, …
fn comment_index(p: &Json, cmd: &str) -> Result<Option<usize>> {
    match p.get("comment") {
        None => Ok(None),
        Some(v) => v.as_u64().map(|n| n as usize).or_else(|| v.as_str().and_then(|place| place.parse().ok())).map(Some).ok_or_else(|| {
            bad(cmd, "`comment` is a comment's id (`comment:…` as comment.list gives it), or its place in its thread: \"0\" the first, \"1\" its first reply")
        }),
    }
}

fn edit_comment(s: &mut Session, p: &Json) -> Result<Json> {
    let (on, index) = addressed(s, p, "comment.edit")?;
    let index = index.unwrap_or(0);
    let text = comment_text(p, "comment.edit")?;
    // `mentions` replaces the comment's; without it the comment mentions no one (KitCommon CM-C13).
    let asked = mentions_param(p, &text, "comment.edit")?;
    let owner = checked(s);
    edit(s, |cx| {
        let c = on.thread(&cx.wb).ok_or_else(no_comment)?;
        // A comment's text is its author's to change (D4).
        check_owner(owner.as_ref(), &cx.wb, on, index, "edit")?;
        if !c.threaded && asked.as_ref().is_some_and(|asked| !asked.is_empty()) {
            return Err(EngineError::Other(NOTE_TAKES_NO_MENTIONS.into()));
        }
        if index > c.replies.len() {
            return Err(EngineError::Other(format!("The thread has no comment {index}.")));
        }
        let mentions = match asked.as_deref() {
            Some(asked) if !asked.is_empty() => {
                let seed = format!("{}/{}/{index}", kdm_model::kition_kit::comments::now(), on.label(&cx.wb));
                to_mentions(&mut cx.wb.persons, asked, &seed)
            }
            _ => Vec::new(),
        };
        let c = on.thread_mut(&mut cx.wb)?;
        match index {
            0 => {
                c.set_text(text.clone());
                c.info.mentions = mentions;
            }
            n => {
                c.replies.get_mut(n - 1).ok_or_else(|| EngineError::Other(format!("The thread has no comment {n}.")))?.1 = text.clone();
                c.reply_info.resize(c.replies.len(), CommentInfo::default());
                if let Some(info) = c.reply_info.get_mut(n - 1) {
                    info.mentions = mentions;
                }
                c.tidy();
            }
        }
        Ok(Json::Null)
    })
}

fn resolve_comment(s: &mut Session, p: &Json) -> Result<Json> {
    let (on, _) = addressed(s, p, "comment.resolve")?;
    let v = bool_param(p, "resolved").unwrap_or(true);
    edit(s, |cx| {
        // Anyone who may comment resolves and reopens any thread (KitCommon CM-C12).
        if on.thread(&cx.wb).is_some() {
            on.thread_mut(&mut cx.wb)?.resolved = v;
        }
        Ok(Json::Null)
    })
}

fn delete_comment(s: &mut Session, p: &Json) -> Result<Json> {
    // One thread or comment: by `id`, or by `comment` (its id, or its place in the thread of `cell`).
    if p.get("id").is_some() || p.get("comment").is_some() {
        let (on, index) = addressed(s, p, "comment.delete")?;
        let owner = thread_owner(s);
        return edit(s, |cx| {
            let replies = on.thread(&cx.wb).map_or(0, |c| c.replies.len());
            match index {
                // One comment: the rest of its thread stays, under the thread's id, also when it is
                // the one that opened it. The thread goes with its last.
                Some(n) if replies > 0 => {
                    if n > replies {
                        return Err(EngineError::Other(format!("The thread has no comment {n}.")));
                    }
                    // A commenter deletes only their own comments (D4).
                    check_owner(owner.as_ref(), &cx.wb, on, n, "delete")?;
                    let key = named_at(&cx.wb, on).and_then(|thread| thread.id.strip_prefix(THREAD).map(str::to_owned)).unwrap_or_default();
                    let c = on.thread_mut(&mut cx.wb)?;
                    match n {
                        0 => c.remove_first(key),
                        n => c.remove_reply(n - 1),
                    }
                }
                Some(n) if n > 0 => {
                    on.thread(&cx.wb).ok_or_else(no_comment)?;
                    return Err(EngineError::Other(format!("The thread has no comment {n}.")));
                }
                // The thread, which one who may only comment deletes only when every comment in it
                // is theirs (CM-C12).
                _ => {
                    check_thread_owner(owner.as_ref(), &cx.wb, on, "delete")?;
                    take_thread(&mut cx.wb, on);
                }
            }
            Ok(Json::Null)
        });
    }
    // Every thread of a range at once: an editor's (D4).
    if s.comment_only {
        return Err(EngineError::Other(BULK_CLEAR.into()));
    }
    let sheet = target_sheet(s, p)?;
    let ranges = target_ranges(s, p)?;
    // Rows a filter hides keep theirs, as with the other Clear commands; `cell` names the very comment.
    let by_cell = str_param(p, "range").is_none() && str_param(p, "cell").is_some();
    let left_out = if by_cell { Default::default() } else { super::data::left_out(&s.doc()?.wb, sheet, &ranges) };
    let stays = |c: &CellRef| left_out.contains(&c.row) || !ranges.iter().any(|r| r.contains(*c));
    // Cells without a comment: no step to undo.
    if s.doc()?.wb.sheet(sheet).is_some_and(|sheet| sheet.comments.keys().all(stays)) {
        return Ok(Json::Null);
    }
    edit(s, |cx| {
        cx.sheet_mut(sheet)?.comments.retain(|c, _| stays(c));
        Ok(Json::Null)
    })
}

/// Takes the thread at `on` out of the workbook.
fn take_thread(wb: &mut Workbook, on: On) -> Option<Comment> {
    match on {
        On::Cell(sheet, at) => wb.sheet_mut(sheet)?.comments.remove(&at),
        On::Lost(place) => (place < wb.lost_threads.len()).then(|| wb.lost_threads.remove(place).comment),
    }
}

/// Takes the threads on the cells `gone` of `sheet` off them, before the cells are deleted: a
/// thread stays in the workbook with what its cell was called and showed (KitCommon CM-C4). One
/// about a range of which cells are left moves to the first of them, so `gone` is all that goes
/// before any cell moves. A note goes with its cell.
pub(crate) fn lose_threads(wb: &mut Workbook, sheet: usize, gone: &[RangeRef]) {
    let Some(sh) = wb.sheet(sheet) else { return };
    let goes = |at: CellRef| gone.iter().any(|range| range.contains(at));
    let mut cells: Vec<CellRef> = sh.comments.iter().filter(|(at, c)| c.threaded && goes(**at)).map(|(at, _)| *at).collect();
    if cells.is_empty() {
        return;
    }
    cells.sort_unstable();
    for at in cells {
        let Some(c) = wb.sheet(sheet).and_then(|sh| sh.comments.get(&at)) else { continue };
        let left = c.range.and_then(|range| first_left(range, gone));
        let left = left.filter(|cell| wb.sheet(sheet).is_some_and(|sh| !sh.comments.contains_key(cell)));
        let (label, quote) = thread_place(wb, sheet, at, c);
        let Some(comment) = take_thread(wb, On::Cell(sheet, at)) else { continue };
        match left {
            Some(cell) => {
                if let Some(sh) = wb.sheet_mut(sheet) {
                    sh.comments.insert(cell, comment);
                }
            }
            None => wb.lost_threads.push(LostThread { label, quote, comment: Comment { range: None, ..comment } }),
        }
    }
    wb.sort_lost_threads();
}

/// The first cell of `range`, by rows, that is in none of `gone`.
fn first_left(range: RangeRef, gone: &[RangeRef]) -> Option<CellRef> {
    let mut at = range.start;
    // The last row that goes whole with the row of `at`: what takes that one's cells takes its own.
    let mut last = range.end.row;
    while at.row <= range.end.row {
        let Some(block) = gone.iter().find(|block| block.contains(at)) else { return Some(at) };
        last = last.min(block.end.row);
        at = if block.end.col < range.end.col {
            CellRef::new(at.row, block.end.col + 1)
        } else {
            let row = last + 1;
            last = range.end.row;
            CellRef::new(row, range.start.col)
        };
    }
    None
}

/// Where the thread `c` on `at` of `sheet` is: its cell or its range with its sheet, and what its
/// cell shows.
pub(crate) fn thread_place(wb: &Workbook, sheet: usize, at: CellRef, c: &Comment) -> (String, String) {
    let label = match (c.range, wb.sheet(sheet)) {
        (Some(range), Some(sh)) => format!("{}!{}", crate::formula::printer::quote_sheet(&sh.name), range.a1()),
        _ => cell_id(wb, sheet, at),
    };
    (label, wb.sheet(sheet).map(|sh| crate::display::cell_text(wb, sh, at)).unwrap_or_default())
}

fn move_comment(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "comment.move";
    let (on, _) = addressed(s, p, C)?;
    let to_ref = anchor_cell(p.get("anchor").ok_or_else(|| bad(C, "missing `anchor`"))?, C)?;
    let to_sheet = target_sheet(s, &json!({ "cell": to_ref }))?;
    let to = cell_param(&json!({ "cell": to_ref }), "cell").ok_or_else(|| bad(C, "the anchor names no cell"))?;
    let there = On::Cell(to_sheet, to);
    // The anchor of an agent, and any for a thread without a cell, is where the thread is after it:
    // the range it names, or its one cell. The person's thread takes its own range along.
    let exact = on_behalf(s) || matches!(on, On::Lost(_));
    let range = anchor_range(p);
    let placed = |c: Option<&Comment>| on == there && (!exact || c.is_some_and(|c| c.range == range));
    let wb = &s.doc()?.wb;
    if placed(on.thread(wb)) {
        return Ok(json!({"id": named_at(wb, on).map(|t| t.id), "cell": cell_id(wb, to_sheet, to)}));
    }
    let owner = thread_owner(s);
    let by_person = !on_behalf(s);
    edit(s, |cx| {
        // One who may only comment moves a thread only when every comment in it is theirs (CM-C12).
        check_thread_owner(owner.as_ref(), &cx.wb, on, "move")?;
        if on != there && there.thread(&cx.wb).is_some() {
            let held = named_at(&cx.wb, there).map(|thread| thread.id).unwrap_or_default();
            return Err(match by_person {
                true => EngineError::Other(format!("{} has a comment already.", to.a1())),
                false => bad(
                    C,
                    format!("{} has the comment {held} already, and a cell holds one: `anchor` names another cell", cell_id(&cx.wb, to_sheet, to)),
                ),
            });
        }
        let c = take_thread(&mut cx.wb, on).ok_or_else(no_comment)?;
        let c = match on {
            // A thread about a range takes it along, as far as it moves.
            On::Cell(_, at) if !exact => c.moved(i64::from(to.row) - i64::from(at.row), i64::from(to.col) - i64::from(at.col), true),
            _ => Comment { range: range.filter(|_| c.threaded), ..c },
        };
        cx.sheet_mut(to_sheet)?.comments.insert(to, c);
        Ok(())
    })?;
    let wb = &s.doc()?.wb;
    Ok(json!({"id": named_at(wb, there).map(|t| t.id), "cell": cell_id(wb, to_sheet, to)}))
}

/// `comment.convertNotes`: notes become threaded comments ([MS-XLSX] threaded comments), each
/// with the note's writer and text, dated now under a new id; a note's runs and box go (a thread
/// has neither). The notes of `cell` or `range`, else every note on the sheet.
fn convert_notes(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let ranges = if p.get("cell").is_some() || p.get("range").is_some() { Some(target_ranges(s, p)?) } else { None };
    edit(s, |cx| {
        let notes: Vec<CellRef> = cx
            .wb
            .sheet(sheet)
            .map(|sh| {
                sh.comments
                    .iter()
                    .filter(|(at, c)| !c.threaded && ranges.as_ref().is_none_or(|rs| rs.iter().any(|r| r.contains(**at))))
                    .map(|(at, _)| *at)
                    .collect()
            })
            .unwrap_or_default();
        let infos: Vec<CommentInfo> = notes
            .iter()
            .map(|at| {
                let c = cx.wb.sheet(sheet).and_then(|sh| sh.comments.get(at));
                written_now(&cx.wb, On::Cell(sheet, *at), 0, c.map_or("", |c| c.author.as_str()), c.map_or("", |c| c.text.as_str()))
            })
            .collect();
        let comments = &mut cx.sheet_mut(sheet)?.comments;
        for (at, info) in notes.iter().zip(infos) {
            if let Some(c) = comments.get_mut(at) {
                *c = Comment {
                    author: std::mem::take(&mut c.author),
                    text: std::mem::take(&mut c.text),
                    threaded: true,
                    hidden: true,
                    info,
                    ..Default::default()
                };
            }
        }
        Ok(json!({"converted": notes.len()}))
    })
}

fn show_note(s: &mut Session, p: &Json) -> Result<Json> {
    let p = &thread_params(s, p, "comment.showNote")?;
    let sheet = target_sheet(s, p)?;
    let at = cell_param(p, "cell").unwrap_or(s.doc()?.selection.active);
    edit(s, |cx| {
        if let Some(c) = cx.sheet_mut(sheet)?.comments.get_mut(&at) {
            c.hidden = !c.hidden;
        }
        Ok(Json::Null)
    })
}

/// Every thread of the workbook in order: sheet by sheet, by rows.
fn threads(wb: &Workbook) -> Vec<(usize, CellRef)> {
    let mut out = Vec::new();
    for (si, sheet) in wb.sheets.iter().enumerate() {
        let mut cells: Vec<CellRef> = sheet.comments.keys().copied().collect();
        cells.sort_by_key(|c| (c.row, c.col));
        out.extend(cells.into_iter().map(|c| (si, c)));
    }
    out
}

/// Every comment of the active workbook as a `mirror` comments part is matched with (Kit UI
/// protocol UI-R8, `kition_kit::comments::reconcile_own`): `{threads: [{comments: [{id, author,
/// name, body, mentions?}]}]}`, ids as `comment.list` gives them (`comment:…`, each comment's own
/// id the file keeps: [`every_thread`]), no anchors. A mentioned person
/// the workbook knows by name only (a file names people so, CM-C13) is that name.
pub fn comments_listed(s: &Session) -> Result<Json> {
    let d = s.doc()?;
    let wb = &d.wb;
    let mut comments = Vec::new();
    if d.plain_text.is_none() {
        for named in every_thread(wb) {
            let Some(c) = named.on.thread(wb) else { continue };
            let bodies = std::iter::once(&c.text).chain(c.replies.iter().map(|(_, body)| body));
            for (((who, info), body), id) in writers(c).zip(bodies).zip(&named.comments) {
                let mut comment = json!({"id": id, "author": listed_author(&who, &info), "name": who, "body": body});
                if !info.mentions.is_empty() {
                    let mentions: Vec<Json> = info
                        .mentions
                        .iter()
                        .map(|m| {
                            let name = wb.persons.iter().find(|p| p.id == m.person).map_or("", |p| p.display_name.as_str());
                            json!({"person": listed_person(&wb.persons, m), "name": name, "start": m.start, "length": m.length})
                        })
                        .collect();
                    comment["mentions"] = json!(mentions);
                }
                comments.push(comment);
            }
        }
    }
    Ok(json!({"threads": [{"comments": comments}]}))
}

/// Gives the comments of `wb` what a `mirror` comments part gives back (`restorations`, by the
/// ids [`comments_listed`] gives): a writer's principal, and the people a comment mentions by
/// their user ids (each mention then names the workbook's person made for that id, which a file is
/// written with by name only). Answers whether anything changed.
pub fn give_back_comments(wb: &mut Workbook, restorations: &[kdm_model::kition_kit::comments::Restoration]) -> bool {
    let places: std::collections::HashMap<String, (On, usize)> =
        every_thread(wb).into_iter().flat_map(|t| t.comments.into_iter().enumerate().map(move |(n, id)| (id, (t.on, n)))).collect();
    let mut changed = false;
    for restored in restorations {
        let Some(&(on, place)) = places.get(&restored.id) else { continue };
        let Some(c) = on.thread(wb).filter(|c| place <= c.replies.len()) else { continue };
        let held = if place == 0 { c.info.clone() } else { c.reply_info(place - 1) };
        // Each mention: the one held at that place when the part names the same person there as
        // `comments_listed` does, else one naming the workbook's person for the user id given.
        let mentions: Option<Vec<Mention>> = restored.mentions.as_ref().map(|mentions| {
            mentions
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    let (start, length) = (u32::try_from(m.start).unwrap_or(u32::MAX), u32::try_from(m.length).unwrap_or(u32::MAX));
                    let kept = held.mentions.get(i).filter(|h| h.start == start && h.length == length);
                    if let Some(h) = kept
                        && listed_person(&wb.persons, h) == m.person
                    {
                        return h.clone();
                    }
                    Mention {
                        person: mentioned_person(&mut wb.persons, &m.person, &m.name),
                        id: kept.map_or_else(|| kition_sheet_model::guid(&format!("{}/mention/{i}/{}", restored.id, m.person)), |h| h.id.clone()),
                        start,
                        length,
                    }
                })
                .collect()
        });
        let Ok(c) = on.thread_mut(wb) else { continue };
        let info = if place == 0 {
            &mut c.info
        } else {
            c.reply_info.resize(c.replies.len(), CommentInfo::default());
            &mut c.reply_info[place - 1]
        };
        if let Some(author) = restored.author.as_ref().filter(|author| **author != info.principal) {
            info.principal = author.clone();
            changed = true;
        }
        if let Some(mentions) = mentions.filter(|mentions| *mentions != info.mentions) {
            info.mentions = mentions;
            changed = true;
        }
    }
    changed
}

/// The person a mention names as [`comments_listed`] gives it: their user id, else their name.
fn listed_person(persons: &[Person], m: &Mention) -> String {
    let person = persons.iter().find(|p| p.id == m.person);
    let name = person.map_or("", |p| p.display_name.as_str());
    person.and_then(|p| p.user_id.clone()).filter(|user| !user.is_empty()).unwrap_or_else(|| name.to_owned())
}

/// `comment.list`: the threads in the shape of KitCommon section 3.1, each anchored on its cell
/// (`page` the sheet, `label` the cell with its sheet, `quote` what the cell shows). One whose cells
/// were deleted is `orphaned`, its anchor what the cell was. `author` keeps the threads with a
/// comment of that author, as `author` names them here.
fn list_comments(s: &mut Session, p: &Json) -> Result<Json> {
    let d = s.doc()?;
    // A workbook opened from a plain-text file has no comments (owner 2026-12-18).
    if d.plain_text.is_some() {
        return Ok(json!([]));
    }
    let wb = &d.wb;
    let resolved = bool_param(p, "resolved");
    let author = str_param(p, "author");
    let mut out = Vec::new();
    for named in every_thread(wb) {
        let Some(c) = named.on.thread(wb) else { continue };
        if resolved.is_some_and(|wanted| wanted != c.resolved) {
            continue;
        }
        if author.is_some_and(|wanted| !writers(c).any(|(name, info)| listed_author(&name, &info) == wanted)) {
            continue;
        }
        let (page, label, quote) = match named.on {
            On::Cell(si, at) => {
                let (label, quote) = thread_place(wb, si, at, c);
                (wb.sheet(si).map(|sheet| sheet.name.clone()), label, quote)
            }
            On::Lost(place) => {
                let Some(lost) = wb.lost_threads.get(place) else { continue };
                (split_sheet(&lost.label).0, lost.label.clone(), lost.quote.clone())
            }
        };
        let mut anchor = json!({"label": label});
        if let Some(page) = page {
            anchor["page"] = json!(page);
        }
        if !quote.is_empty() {
            anchor["quote"] = json!(quote);
        }
        // `author` the writer's principal when the session knew it, else their name (KitCommon 3.1);
        // `created` when the comment was written, if known (a note's time is not kept).
        let one = |n: usize, who: &str, info: &CommentInfo, body: &str| {
            let mut comment = json!({"id": named.comments.get(n), "author": listed_author(who, info), "body": body});
            // A writer no one named is known by their id alone.
            if info.principal.is_empty() || who != info.principal {
                comment["name"] = json!(who);
            }
            if !info.created.is_empty() {
                comment["created"] = json!(info.created);
            }
            if !info.mentions.is_empty() {
                comment["mentions"] = mentions_json(wb, &info.mentions);
            }
            comment
        };
        let mut comments = vec![one(0, &c.author, &c.info, &c.text)];
        comments.extend(c.replies.iter().enumerate().map(|(i, (who, body))| one(i + 1, who, &c.reply_info(i), body)));
        let mut thread = json!({"id": named.id, "anchor": anchor, "resolved": c.resolved, "note": !c.threaded, "comments": comments});
        // A note shown on the grid by itself (`comment.showNote`), not only on hover.
        if !c.threaded {
            thread["shown"] = json!(!c.hidden);
        }
        if matches!(named.on, On::Lost(_)) {
            thread["orphaned"] = json!(true);
        }
        out.push(thread);
    }
    Ok(Json::Array(out))
}

/// A comment's mentions as `comment.list` gives them: each person (the host's id of them, their
/// `userId`; else their id in the workbook), the name they have there, and where `@Name` is in the
/// text (`start`, `length`, in UTF-16 units).
fn mentions_json(wb: &Workbook, mentions: &[Mention]) -> Json {
    mentions
        .iter()
        .map(|m| {
            let person = wb.persons.iter().find(|p| p.id == m.person);
            json!({
                "person": person.and_then(|p| p.user_id.clone()).unwrap_or_else(|| m.person.clone()),
                "name": person.map_or("", |p| p.display_name.as_str()),
                "start": m.start,
                "length": m.length,
            })
        })
        .collect()
}

/// `comment.goto` (`step` 0), `comment.next` (1) and `comment.previous` (-1): selects a thread's
/// cell, on its sheet; a thread about a range selects the range, its cell active. A thread whose
/// cells were deleted selects nothing, and is answered without a `cell`.
fn goto_comment(s: &mut Session, p: &Json, step: i32) -> Result<Json> {
    let cmd = match step {
        0 => "comment.goto",
        1 => "comment.next",
        _ => "comment.previous",
    };
    let d = s.doc()?;
    let all = threads(&d.wb);
    // A thread whose cells were deleted has none to select, nor one to go on from.
    let lost = p.get("id").and_then(Json::as_str).filter(|id| matches!(named(&d.wb, id), Some((On::Lost(_), _))));
    if let Some(id) = lost.filter(|_| step == 0) {
        return Ok(json!({"id": id}));
    }
    let from = match p.get("id").filter(|_| lost.is_none()).or_else(|| p.get("cell").filter(|_| step == 0)) {
        Some(_) => {
            let q = thread_params(s, p, cmd)?;
            (target_sheet(s, &q)?, cell_param(&q, "cell").ok_or_else(|| bad(cmd, "`id` names no cell"))?)
        }
        None if step == 0 => return Err(bad(cmd, "missing `id` (or `cell`)")),
        None => (d.wb.active_sheet, d.selection.active),
    };
    let order = |(si, c): (usize, CellRef)| (si, c.row, c.col);
    let target = match step {
        // Any cell of a thread's range finds the thread.
        0 => {
            let from = (from.0, covering(s, from.0, from.1)?);
            all.iter().copied().find(|t| *t == from).ok_or_else(no_comment)?
        }
        1 => match all.iter().copied().find(|t| order(*t) > order(from)).or_else(|| all.first().copied()) {
            Some(t) => t,
            None => return Ok(json!({})),
        },
        _ => match all.iter().copied().rev().find(|t| order(*t) < order(from)).or_else(|| all.last().copied()) {
            Some(t) => t,
            None => return Ok(json!({})),
        },
    };
    let id = named_at(&d.wb, On::Cell(target.0, target.1)).map(|t| t.id);
    let cell = cell_id(&d.wb, target.0, target.1);
    // A thread about a range: the range is selected, its cell active.
    let range = d.wb.sheet(target.0).and_then(|sh| sh.comments.get(&target.1)).and_then(|c| c.range).filter(|r| r.contains(target.1));
    let dd = s.doc_mut()?;
    dd.wb_switch_sheet(target.0);
    dd.selection = match range {
        Some(range) => crate::Selection { active: target.1, anchor: target.1, ranges: vec![range] },
        None => crate::Selection::at(target.1),
    };
    Ok(json!({"id": id, "cell": cell}))
}

/// `view.comments`: the comments panel, which the editor frame holds; agents read and set it here.
fn show_comments(s: &mut Session, p: &Json) -> Result<Json> {
    s.prefs.comments_panel = bool_param(p, "value").unwrap_or(!s.prefs.comments_panel);
    Ok(json!({"value": s.prefs.comments_panel}))
}

/// `view.notes` (Review › Show All Notes): every note on the grid, the person's view; each note's
/// own shown or hidden state (`comment.showNote`) stays as the file has it.
fn show_all_notes(s: &mut Session, p: &Json) -> Result<Json> {
    s.prefs.notes_shown = bool_param(p, "value").unwrap_or(!s.prefs.notes_shown);
    Ok(json!({"value": s.prefs.notes_shown}))
}

/// Appends `char` to the text of `cell` (default the active cell) on the sheet `sheet` or the
/// cell's own sheet names (default the active one).
fn insert_symbol(s: &mut Session, p: &Json) -> Result<Json> {
    let ch = text_or_empty("symbol.insert", p, "char")?.to_string();
    let sheet = target_sheet(s, p)?;
    let d = s.doc()?;
    let at = cell_param(p, "cell").unwrap_or(d.selection.active);
    let cur = d.wb.sheet(sheet).and_then(|sh| sh.cell(at)).map(|c| c.input_text()).unwrap_or_default();
    let mut params = json!({"cell": at.a1(), "input": format!("{cur}{ch}")});
    if sheet != d.wb.active_sheet {
        params["sheet"] = json!(sheet);
    }
    s.execute("cell.set", params)
}

// ---------------------------------------------------------------- conditional formatting

/// The ready formats a formatted rule takes as `preset`.
const CF_PRESETS: &[&str] =
    &["lightRedFillDarkRedText", "lightRedFill", "redText", "yellowFillDarkYellowText", "greenFillDarkGreenText", "redBorder"];

fn preset_style(name: &str) -> Result<Style> {
    let mut s = Style::default();
    match name {
        "redText" => s.font.color = Color::rgb(0x9C, 0x00, 0x06),
        "yellowFillDarkYellowText" => {
            s.fill = Fill::solid(Color::rgb(0xFF, 0xEB, 0x9C));
            s.font.color = Color::rgb(0x9C, 0x57, 0x00);
        }
        "greenFillDarkGreenText" => {
            s.fill = Fill::solid(Color::rgb(0xC6, 0xEF, 0xCE));
            s.font.color = Color::rgb(0x00, 0x61, 0x00);
        }
        "lightRedFill" => s.fill = Fill::solid(Color::rgb(0xFF, 0xC7, 0xCE)),
        "redBorder" => {
            let l = BorderLine { style: BorderStyle::Thin, color: Color::rgb(0xC0, 0x00, 0x00) };
            s.borders = Borders { left: l, right: l, top: l, bottom: l, ..Default::default() };
        }
        "lightRedFillDarkRedText" => {
            s.fill = Fill::solid(Color::rgb(0xFF, 0xC7, 0xCE));
            s.font.color = Color::rgb(0x9C, 0x00, 0x06);
        }
        other => {
            return Err(bad("conditionalFormat.apply", format!("unknown preset `{other}`: `preset` is {}", CF_PRESETS.join(", "))));
        }
    }
    Ok(s)
}

/// The keys each rule type reads, besides `type` (and `style`/`preset` where it takes a format).
fn cf_rule_keys(kind: &str) -> Option<(&'static [&'static str], bool)> {
    Some(match kind {
        "cellValue" => (&["operator", "value", "secondValue"], true),
        "expression" => (&["formula"], true),
        "containsText" | "notContainsText" | "beginsWith" | "endsWith" => (&["text"], true),
        "blanks" | "noBlanks" | "errors" | "noErrors" | "duplicate" | "unique" => (&[], true),
        "top" => (&["count", "bottom", "percent"], true),
        "aboveAverage" => (&["below", "equal", "standardDeviations"], true),
        "timePeriod" => (&["period"], true),
        "colorScale" => (&["stops"], false),
        "dataBar" => (&["min", "max", "color", "gradient", "showValue"], false),
        "iconSet" => (&["set", "thresholds", "reverse", "showValue"], false),
        _ => return None,
    })
}

/// Icon sets as files name them, with their icon count.
const ICON_SETS: &[&str] = &[
    "3Arrows",
    "3ArrowsGray",
    "3Flags",
    "3TrafficLights1",
    "3TrafficLights2",
    "3Signs",
    "3Symbols",
    "3Symbols2",
    "3Stars",
    "3Triangles",
    "4Arrows",
    "4ArrowsGray",
    "4RedToBlack",
    "4Rating",
    "4TrafficLights",
    "5Arrows",
    "5ArrowsGray",
    "5Rating",
    "5Quarters",
    "5Boxes",
];

/// Refuses a rule's formula with a wrong argument count, which Excel cannot open.
fn check_cf_arguments(formula: &str) -> Result<()> {
    match kition_sheet_formula::parse(formula).ok().and_then(|e| kition_sheet_calc::argument_error(&e)) {
        Some(reason) => Err(bad("conditionalFormat.apply", reason)),
        None => Ok(()),
    }
}

fn add_cf(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "conditionalFormat.apply";
    let ranges = target_ranges(s, p)?;
    let sheet = target_sheet(s, p)?;
    let Some(rule) = p.get("rule") else {
        s.ui_requests.push(crate::UiRequest::Dialog("newFormattingRule".into(), json!({})));
        return ok();
    };
    let Some(given) = rule.as_object() else {
        return Err(bad(CMD, "`rule` is an object such as {kind: \"cellValue\", operator: \"lessThan\", value: 0}"));
    };
    let g = |k: &str| rule.get(k).and_then(Json::as_str).map(str::to_string);
    let Some(kind) = g("kind") else {
        return Err(bad(CMD, "`rule` names its `kind`, as manageRules reads it: {kind: \"cellValue\", operator: \"lessThan\", value: 0}"));
    };
    let Some((keys, formatted)) = cf_rule_keys(&kind) else {
        return Err(bad(
            CMD,
            format!(
                "unknown rule kind `{kind}`: `kind` is cellValue, expression, containsText, notContainsText, beginsWith, endsWith, blanks, noBlanks, errors, noErrors, duplicate, unique, top, aboveAverage, timePeriod, colorScale, dataBar or iconSet"
            ),
        ));
    };
    // A key the rule does not read is refused, not ignored (engine rule E7a).
    for key in given.keys() {
        let known = key == "kind" || keys.contains(&key.as_str()) || (formatted && (key == "style" || key == "preset"));
        if !known {
            let hint = match key.as_str() {
                "values" | "value1" | "value2" if kind == "cellValue" => " (cellValue takes `value` and, for between, `secondValue`)",
                "colors" if kind == "colorScale" => {
                    " (a colorScale takes `stops`: [{threshold: {kind: \"min\"}, color}, …, {threshold: {kind: \"max\"}, color}])"
                }
                "format" | "fill" | "font" if formatted => {
                    " (the format is `style`, for example {fill: {color: {rgb: \"#FFC7CE\"}}, font: {color: {rgb: \"#9C0006\"}}}, or a `preset`)"
                }
                "style" | "preset" => " (this rule kind draws its own colours)",
                _ => "",
            };
            let mut takes: Vec<&str> = keys.to_vec();
            if formatted {
                takes.extend(["style", "preset"]);
            }
            return Err(bad(CMD, format!("a {kind} rule does not read `{key}`{hint}; it takes kind, {}", takes.join(", "))));
        }
    }
    let style = Box::new(match rule.get("style") {
        Some(st) if st.is_object() => {
            let st = super::format::style_patch(CMD, st)?;
            let base = serde_json::to_value(Style::default()).map_err(|e| EngineError::Other(e.to_string()))?;
            serde_json::from_value(super::format::merge_json(base, &st)).map_err(|e| bad(CMD, e.to_string()))?
        }
        Some(_) => {
            return Err(bad(CMD, "`style` is an object such as {fill: {color: {rgb: \"#FFC7CE\"}}, font: {color: {rgb: \"#9C0006\"}, bold: true}}"));
        }
        None => preset_style(g("preset").as_deref().unwrap_or("lightRedFillDarkRedText"))?,
    });
    let value_kind = |v: &Json, default_type: &str| -> Result<CfValueKind> {
        // A threshold is the object manageRules reads, {kind, value?}; a bare number is not one.
        let Json::Object(o) = v else {
            return Err(bad(
                CMD,
                format!(
                    "a threshold is an object such as {{kind: \"{default_type}\", value: 0.5}} or {{kind: \"min\"}}, as manageRules reads it, got {v}"
                ),
            ));
        };
        let Some(t) = o.get("kind").and_then(Json::as_str) else {
            return Err(bad(CMD, format!("a threshold names its `kind` (min, max, number, percent, percentile or formula), got {v}")));
        };
        let val = o.get("value").unwrap_or(&Json::Null);
        let number = || val.as_f64().ok_or_else(|| bad(CMD, format!("a {t} threshold needs a number `value`, got {val}")));
        // A percent or percentile is a ratio, 0 to 1; the model keeps the file's 0 to 100.
        let ratio = || {
            let v = number()?;
            if (0.0..=1.0).contains(&v) {
                Ok(v * 100.0)
            } else {
                Err(bad(CMD, format!("a {t} threshold's `value` is a ratio from 0 to 1 (0.5 for 50%), got {val}")))
            }
        };
        Ok(match t {
            "min" => CfValueKind::Min,
            "max" => CfValueKind::Max,
            "percent" => CfValueKind::Percent(ratio()?),
            "percentile" => CfValueKind::Percentile(ratio()?),
            "formula" => match val.as_str() {
                Some(text) => {
                    check_cf_arguments(text)?;
                    CfValueKind::Formula(text.trim_start_matches('=').into())
                }
                None => return Err(bad(CMD, format!("a formula threshold's `value` is a text such as \"=B1\", got {val}"))),
            },
            "number" => CfValueKind::Number(number()?),
            other => return Err(bad(CMD, format!("unknown threshold kind `{other}`: `kind` is number, percent, percentile, formula, min or max"))),
        })
    };
    let rule = match kind.as_str() {
        "cellValue" => {
            let op = super::data::operator_param(CMD, g("operator").as_deref(), CfOperator::Greater)?;
            let a = rule.get("value").map(super::edit::json_to_input).ok_or_else(|| bad(CMD, "a cellValue rule needs `value`"))?;
            let b = rule.get("secondValue").map(super::edit::json_to_input);
            if matches!(op, CfOperator::Between | CfOperator::NotBetween) && b.is_none() {
                return Err(bad(CMD, "between and notBetween need `secondValue` as well as `value`"));
            }
            let quote = |v: String| kition_sheet_model::forms::operand::formula(&v);
            CfRule::CellIs { op, a: quote(a), b: b.map(quote), style }
        }
        "expression" => CfRule::Expression { formula: g("formula").unwrap_or_default().trim_start_matches('=').to_string(), style },
        "containsText" => CfRule::ContainsText { text: g("text").unwrap_or_default(), style },
        "notContainsText" => CfRule::NotContainsText { text: g("text").unwrap_or_default(), style },
        "beginsWith" => CfRule::BeginsWith { text: g("text").unwrap_or_default(), style },
        "endsWith" => CfRule::EndsWith { text: g("text").unwrap_or_default(), style },
        "blanks" => CfRule::Blanks { style },
        "noBlanks" => CfRule::NoBlanks { style },
        "errors" => CfRule::Errors { style },
        "noErrors" => CfRule::NoErrors { style },
        "duplicate" => CfRule::Duplicate { style },
        "unique" => CfRule::Unique { style },
        "top" => {
            let percent = rule.get("percent").and_then(Json::as_bool).unwrap_or(false);
            // `count` is how many cells, or with `percent` their share as a ratio, 0 to 1.
            let count = match rule.get("count") {
                None | Some(Json::Null) => {
                    if percent {
                        0.1
                    } else {
                        10.0
                    }
                }
                Some(v) => match v.as_f64() {
                    Some(r) if percent && (0.0..=1.0).contains(&r) => r,
                    Some(r) if !percent && r >= 0.0 && r.fract() == 0.0 && r <= f64::from(u32::MAX) => r,
                    _ if percent => {
                        return Err(bad(
                            CMD,
                            format!("a top rule's `count` with `percent: true` is a ratio from 0 to 1 (0.1 for the top 10%), got {v}"),
                        ));
                    }
                    _ => return Err(bad(CMD, format!("a top rule's `count` is a whole number of cells (10 for the top 10), got {v}"))),
                },
            };
            CfRule::Top10 { bottom: rule.get("bottom").and_then(Json::as_bool).unwrap_or(false), percent, count, style }
        }
        "aboveAverage" => {
            // `standardDeviations`: how many above (or below) the average, 0 to 3.
            let std_dev = match rule.get("standardDeviations") {
                None | Some(Json::Null) => 0,
                Some(v) => match v.as_u64() {
                    Some(n @ 0..=3) => n as u8,
                    _ => {
                        return Err(bad(
                            CMD,
                            format!(
                                "an aboveAverage rule's `standardDeviations` is a whole number of standard deviations, 0 to 3 (1 for one above the average), got {v}"
                            ),
                        ));
                    }
                },
            };
            CfRule::AboveAverage {
                below: rule.get("below").and_then(Json::as_bool).unwrap_or(false),
                equal: rule.get("equal").and_then(Json::as_bool).unwrap_or(false),
                std_dev,
                style,
            }
        }
        "timePeriod" => {
            const PERIODS: [&str; 10] =
                ["yesterday", "today", "tomorrow", "last7Days", "lastWeek", "thisWeek", "nextWeek", "lastMonth", "thisMonth", "nextMonth"];
            let period = word_param(CMD, rule, "period", &PERIODS.map(|name| (name, name)), "today")?;
            CfRule::TimePeriod { period: period.into(), style }
        }
        "colorScale" => {
            // The stops as `conditionalFormat.manageRules` reads them: [{threshold, color}];
            // left out: red, yellow and green at the lowest value, the 50th percentile and the
            // highest.
            let stops = match rule.get("stops") {
                None => vec![
                    (CfValueKind::Min, Color::rgb(0xF8, 0x69, 0x6B)),
                    (CfValueKind::Percentile(50.0), Color::rgb(0xFF, 0xEB, 0x84)),
                    (CfValueKind::Max, Color::rgb(0x63, 0xBE, 0x7B)),
                ],
                Some(Json::Array(list)) if (2..=3).contains(&list.len()) => list
                    .iter()
                    .map(|stop| {
                        let threshold = stop.get("threshold").ok_or_else(|| {
                            bad(CMD, format!("a colorScale stop is {{threshold: {{kind: \"min\"}}, color: {{rgb: \"#F8696B\"}}}}, got {stop}"))
                        })?;
                        let color = match stop.get("color") {
                            None => Color::Auto,
                            Some(c) => super::format::cell_colour(CMD, "stops[].color", c)?,
                        };
                        Ok((value_kind(threshold, "number")?, color))
                    })
                    .collect::<Result<Vec<_>>>()?,
                Some(other) => {
                    return Err(bad(CMD, format!("`stops` lists two or three {{threshold, color}}, lowest first, got {other}")));
                }
            };
            CfRule::ColorScale { stops }
        }
        "dataBar" => CfRule::DataBar {
            min: rule.get("min").map(|v| value_kind(v, "number")).transpose()?.unwrap_or(CfValueKind::Min),
            max: rule.get("max").map(|v| value_kind(v, "number")).transpose()?.unwrap_or(CfValueKind::Max),
            color: match rule.get("color") {
                None => Color::rgb(0x63, 0x8E, 0xC6),
                Some(c) => super::format::cell_colour(CMD, "color", c)?,
            },
            gradient: rule.get("gradient").and_then(Json::as_bool).unwrap_or(true),
            show_value: rule.get("showValue").and_then(Json::as_bool).unwrap_or(true),
        },
        "iconSet" => {
            let set = g("set").unwrap_or_else(|| "3TrafficLights1".into());
            let Some(set) = ICON_SETS.iter().find(|s| s.eq_ignore_ascii_case(&set)) else {
                return Err(bad(CMD, format!("unknown icon set `{set}`: use {}", ICON_SETS.join(", "))));
            };
            let count = crate::cf::icon_count(set);
            // One threshold per icon, the first (the lowest icon's) being the floor, as files
            // store them and `conditionalFormat.manageRules` reads them; by default percent of the
            // span from the lowest value to the highest (0, 33, 67 for three).
            let thresholds: Vec<CfValueKind> = match rule.get("thresholds") {
                Some(Json::Array(list)) if list.len() == count => list.iter().map(|v| value_kind(v, "percent")).collect::<Result<_>>()?,
                Some(other) => {
                    return Err(bad(
                        CMD,
                        format!(
                            "{set} has {count} icons, so `thresholds` lists {count} thresholds, the floor first ({{kind: \"percent\", value: 0}}), as manageRules reads them: got {other}"
                        ),
                    ));
                }
                None => std::iter::once(CfValueKind::Percent(0.0))
                    .chain((1..count).map(|i| CfValueKind::Percent((100.0 * i as f64 / count as f64).round())))
                    .collect(),
            };
            CfRule::IconSet {
                set: (*set).to_string(),
                thresholds,
                reverse: rule.get("reverse").and_then(Json::as_bool).unwrap_or(false),
                show_value: rule.get("showValue").and_then(Json::as_bool).unwrap_or(true),
            }
        }
        other => return Err(bad(CMD, format!("unknown rule kind `{other}`"))),
    };
    match &rule {
        CfRule::CellIs { a, b, .. } => std::iter::once(a).chain(b).try_for_each(|f| check_cf_arguments(f))?,
        CfRule::Expression { formula, .. } => check_cf_arguments(formula)?,
        _ => {}
    }
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        // New rules take precedence over older ones.
        for cf in sh.cond_formats.iter_mut() {
            cf.priority = cf.priority.checked_add(1).ok_or_else(|| bad(CMD, "conditional formatting priority space is exhausted"))?;
        }
        sh.cond_formats.insert(0, CondFormat { ranges: ranges.clone(), rule, priority: 1, stop_if_true: false, in_file: FileRule::default() });
        // The new rule is the first of manageRules' list (`index` 0, as delete and moveUp take it).
        Ok(json!({"index": 0, "rules": sh.cond_formats.len()}))
    })
}

fn clear_cf(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let whole = bool_param(p, "sheet").unwrap_or(false);
    let ranges = target_ranges(s, p)?;
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        if whole {
            sh.cond_formats.clear();
        } else {
            for cf in sh.cond_formats.iter_mut().filter(|cf| cf.ranges.iter().any(|r| ranges.iter().any(|cut| cut.intersects(r)))) {
                cf.cut_cells(&ranges);
            }
            sh.cond_formats.retain(|c| !c.ranges.is_empty());
        }
        Ok(Json::Null)
    })
}

/// The rules of a sheet, the one that wins over the others first ([`crate::cf::CfCache::look`]), and what changes that
/// order: each is named by its place in it.
fn manage_cf(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    if p.get("delete").is_none() && p.get("moveUp").is_none() && p.get("moveDown").is_none() {
        let mut rules: Vec<&CondFormat> = s.doc()?.wb.sheet(sheet).map(|sh| sh.cond_formats.iter().collect()).unwrap_or_default();
        rules.sort_by_key(|cf| cf.priority);
        let list: Vec<Json> = rules.iter().map(|c| json!({"ranges": c.ranges.iter().map(|r| r.a1()).collect::<Vec<_>>(), "rule": c.rule})).collect();
        return Ok(json!({"rules": list}));
    }
    edit(s, |cx| {
        let sh = cx.sheet_mut(sheet)?;
        // In the order listed, which the numbers given below then say. A file may have its rules in any order.
        sh.cond_formats.sort_by_key(|cf| cf.priority);
        if let Some(i) = u32_param(p, "delete").map(|v| v as usize)
            && i < sh.cond_formats.len()
        {
            sh.cond_formats.remove(i);
        }
        let n = sh.cond_formats.len();
        if let Some(i) = u32_param(p, "moveUp").map(|v| v as usize)
            && i > 0
            && i < n
        {
            sh.cond_formats.swap(i, i - 1);
        }
        if let Some(i) = u32_param(p, "moveDown").map(|v| v as usize)
            && i + 1 < n
        {
            sh.cond_formats.swap(i, i + 1);
        }
        for (k, cf) in sh.cond_formats.iter_mut().enumerate() {
            cf.priority = u32::try_from(k)
                .ok()
                .and_then(|priority| priority.checked_add(1))
                .ok_or_else(|| bad("conditionalFormat.manageRules", "conditional formatting priority space is exhausted"))?;
        }
        Ok(Json::Null)
    })
}

fn insert_icon(s: &mut Session, p: &Json) -> Result<Json> {
    let name = str_param(p, "name").unwrap_or("check").to_string();
    let size = f64_param(p, "size").unwrap_or(48.0).clamp(8.0, 1000.0) as f32;
    let d = s.doc()?;
    let id = next_object_id(&d.wb)?;
    let at = cell_param(p, "at").unwrap_or(d.selection.active);
    // Its colour, a colour object (`{"rgb": "#1F5FC9"}`, `{"theme": "accent1"}`); the text colour by default.
    let fill = match p.get("color").filter(|c| !c.is_null()) {
        Some(c) => {
            let c = kition_office_core::model::color_param(c).map_err(|e| bad("icon.insert", format!("`color`: {e}")))?;
            stored::Fill::Solid(stored::stored_colour(&c).map_err(|e| bad("icon.insert", format!("`color`: {}", e.0)))?)
        }
        None => Color::Theme(1, 0).stored().map_or(stored::Fill::None, stored::Fill::Solid),
    };
    let shape = Shape {
        id,
        kind: ShapeKind::Icon,
        anchor: Anchor {
            cell: at,
            dx: 4.0,
            dy: 4.0,
            width: size,
            height: size,
            mode: anchor_mode_param("icon.insert", p)?.unwrap_or_default(),
            one_cell: false,
        },
        fill,
        text: stored::TextBody::plain(&name),
        ..Default::default()
    };
    let sheet = sheet_of(s, p, "at")?;
    edit(s, |cx| {
        cx.sheet_mut(sheet)?.shapes.push(shape);
        Ok(json!({"id": id}))
    })
}

#[cfg(test)]
mod independent_read_tests {
    use kition_sheet_core::CellRef;
    use serde_json::json;

    use crate::Session;

    #[test]
    fn combined_conditional_format_delete_and_move_survives() {
        for movement in [json!({"moveUp":1}), json!({"moveDown":0})] {
            let mut session = Session::new();
            session.new_workbook();
            for range in ["A1", "B1"] {
                session.execute("conditionalFormat.apply", json!({"range":range,"rule":{"kind":"blanks"}})).unwrap();
            }
            let mut params = movement;
            params["delete"] = json!(0);
            let answer = session.execute("conditionalFormat.manageRules", params);
            assert!(answer.is_ok(), "combined deletion and movement must not panic: {answer:?}");
            let rules = session.execute("conditionalFormat.manageRules", json!({})).unwrap();
            assert_eq!(rules["rules"].as_array().map(Vec::len), Some(1));
        }
    }

    /// A top rule's share is a ratio: it formats that share of the cells, reads back as written,
    /// goes back to `conditionalFormat.apply` unchanged, and a percent written as 1 to 100 is
    /// refused with the ratio's spelling.
    #[test]
    fn a_top_share_is_a_ratio_that_reads_back_and_writes_back_unchanged() {
        let mut session = Session::new();
        session.new_workbook();
        session.execute("range.setValues", json!({"range": "A1", "values": [[1], [2], [3], [4], [5], [6], [7], [8]]})).unwrap();
        session.execute("conditionalFormat.apply", json!({"range": "A1:A8", "rule": {"kind": "top", "percent": true, "count": 0.25}})).unwrap();
        let read = session.execute("conditionalFormat.manageRules", json!({})).unwrap()["rules"][0]["rule"].clone();
        assert_eq!((&read["kind"], &read["percent"], &read["count"]), (&json!("top"), &json!(true), &json!(0.25)));
        // The top quarter of eight cells is the two highest.
        let formatted = |session: &Session| {
            let wb = &session.doc().unwrap().wb;
            let mut looks = crate::cf::CfCache::new();
            (0..8u32).filter(|row| looks.look(wb, 0, CellRef::new(*row, 0)).is_some()).collect::<Vec<_>>()
        };
        assert_eq!(formatted(&session), vec![6, 7]);
        session.execute("conditionalFormat.manageRules", json!({"delete": 0})).unwrap();
        let back = json!({"kind": read["kind"], "bottom": read["bottom"], "percent": read["percent"], "count": read["count"]});
        session.execute("conditionalFormat.apply", json!({"range": "A1:A8", "rule": back})).unwrap();
        let again = session.execute("conditionalFormat.manageRules", json!({})).unwrap()["rules"][0]["rule"].clone();
        assert_eq!(again, read);
        assert_eq!(formatted(&session), vec![6, 7]);
        let refused = session
            .execute("conditionalFormat.apply", json!({"range": "A1:A8", "rule": {"kind": "top", "percent": true, "count": 25}}))
            .unwrap_err()
            .to_string();
        assert!(refused.contains("`count`") && refused.contains("ratio from 0 to 1") && refused.contains("25"), "{refused}");
        let refused =
            session.execute("conditionalFormat.apply", json!({"range": "A1:A8", "rule": {"kind": "top", "count": 2.5}})).unwrap_err().to_string();
        assert!(refused.contains("whole number"), "{refused}");
    }
}
