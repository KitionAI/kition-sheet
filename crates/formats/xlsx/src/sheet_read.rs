//! Reading worksheet parts.

use std::collections::HashMap;
use std::sync::Arc;

use kition_sheet_core::date::{serial_from_ymd, time_fraction};
use kition_sheet_core::{CellError, CellRef, DateSystem, MAX_COLS, MAX_ROWS, RangeRef, Value};
use kition_sheet_formula::Expr;
use kition_sheet_model::{
    AutoFilter, Cell, CfOperator, CfRule, CfValueKind, Comment, CommentInfo, CondFormat, DatePeriod, DateSpan, ErrorStyle, FileRule, FilterCriterion,
    Formula, Hyperlink, LineInfo, Orientation, RichText, RunFont, Sheet, SheetProtection, Sparkline, SparklineKind, Table, TableColumn, TextRun,
    TotalsFn, Validation, ValidationKind,
};

use crate::fmla::from_file;
use crate::names::{OfSheet, Role};
use crate::package::Rel;
use crate::read::Ctx;
use crate::styles::read_color;
use crate::tables::{col_width_to_px, paper_name, pt_to_px, px_to_pt};
use crate::xml::{self, El, num};
use crate::{IoError, Several};

struct Shared {
    anchor: CellRef,
    expr: Option<Expr>,
    text: String,
}

#[derive(Default)]
struct RowState {
    next_row: u32,
    shared: HashMap<u32, Shared>,
    /// Dynamic-array spill ranges and legacy array ranges: cached values inside them (other than
    /// the anchor) are not stored, so the formula can fill them again.
    dynamic: Vec<RangeRef>,
    dropped: u64,
    rows: u64,
}

/// Most cells one link is put on each of. One over more (whole columns) is put on those that hold
/// something, and that is said.
pub(crate) const MAX_LINK_CELLS: u64 = 10_000;
/// Most room the links of a workbook take, in bytes: each cell under a link has the link's texts to
/// itself, so a few links over ranges would be gigabytes. Room for a million cells with short links.
pub(crate) const LINK_ROOM: usize = 192 << 20;
/// What a link takes on each of its cells besides its texts.
const LINK_CELL: usize = 128;

pub fn read_sheet(cx: &mut Ctx<'_>, part: &str, name: &str) -> Result<Sheet, IoError> {
    let bytes = cx.pkg.read(part)?.ok_or_else(|| IoError::Format(format!("missing part {part}")))?;
    // Relationships that cannot be read fail the sheet as its own part does: without them its links,
    // pictures, notes, tables and pivot tables would be gone from the next save.
    let rels = cx.pkg.rels(part)?;
    let mut sheet = Sheet::new(name);
    sheet.default_col_width = crate::FILE_DEFAULT_COL_PX;
    sheet.default_row_height = crate::FILE_DEFAULT_ROW_PX;
    let mut st = RowState::default();
    let res = xml::parse_streaming(&bytes, &["row"], &mut |row| {
        read_row(cx, &mut sheet, &mut st, &row);
        Ok(())
    });
    let root = match res {
        Ok(r) => r,
        Err(e) => {
            cx.warn(format!("sheet \"{name}\" is damaged ({e}); kept {} rows", st.rows));
            El::default()
        }
    };
    if st.dropped > 0 {
        cx.warn(format!("sheet \"{name}\": {} cells or rows outside the 1,048,576 × 16,384 grid were dropped", st.dropped));
    }
    // Attributes other applications give the sheet's filter (their own namespaces).
    let filter_extra = if root.child("autoFilter").is_some() { xml::foreign_attrs(&bytes, "autoFilter") } else { vec![] };
    // Form controls' elements, as written (they come back verbatim on save).
    let control_elements = crate::controls::raw_elements(&String::from_utf8_lossy(&bytes), "control");
    let mut note_shapes = Vec::new();
    drop(bytes);

    let mut fit_to_page = false;
    for e in &root.children {
        match e.name.as_str() {
            "sheetPr" => {
                if let Some(t) = e.child("tabColor") {
                    sheet.tab_color = Some(read_color(t, &cx.palette));
                }
                fit_to_page = e.child("pageSetUpPr").is_some_and(|p| p.flag("fitToPage", false));
            }
            "sheetViews" => read_views(e, &mut sheet, &cx.palette),
            "sheetFormatPr" => {
                // Rows are sized from the font (one line of the default font) unless the sheet sets
                // its default row height.
                sheet.default_row_height = cx.auto_row_px;
                let px = e.attr_f64("defaultRowHeight").map_or(0.0, |h| pt_to_px(kition_sheet_model::units::file_row_height_pt(h)));
                if px > 0.0 && e.flag("customHeight", false) {
                    sheet.default_row_height = px;
                } else if px > 0.0 {
                    // What its rows measured where the file was made: it goes back as it is.
                    let ours = num(px_to_pt(cx.auto_row_px));
                    sheet.kept.xml.extend(e.attr("defaultRowHeight").filter(|h| *h != ours).map(crate::kept::measured_row));
                }
                if let Some(w) = e.attr_f64("defaultColWidth") {
                    let px = col_width_to_px(w, cx.char_px);
                    if px > 0.0 {
                        sheet.default_col_width = px;
                    }
                } else if let Some(b) = e.attr_f64("baseColWidth") {
                    let px = ((b.clamp(0.0, 255.0) * 7.0 + 5.0) / 8.0).ceil() * 8.0;
                    sheet.default_col_width = px as f32;
                }
                let level = |k: &str| e.attr_u32(k).map_or(0, |v| v.min(7) as u8);
                let levels = (level("outlineLevelRow"), level("outlineLevelCol"));
                if levels != (0, 0) {
                    sheet.outline_levels = Some(levels);
                }
            }
            "cols" => read_cols(cx, e, &mut sheet),
            "mergeCells" => {
                for m in e.kids("mergeCell") {
                    if let Some(r) = m.attr("ref").and_then(RangeRef::parse)
                        && !r.is_single()
                    {
                        sheet.merges.push(r);
                    }
                }
            }
            "conditionalFormatting" => read_cf(cx, e, &mut sheet),
            "dataValidations" => {
                for v in e.kids("dataValidation") {
                    if let Some(v) = read_validation(v) {
                        sheet.validations.push(v);
                    }
                }
            }
            "hyperlinks" => read_hyperlinks(cx, e, &rels, &mut sheet),
            "autoFilter" => {
                sheet.autofilter = read_autofilter(cx, e).map(|mut af| {
                    af.extra = filter_extra.clone();
                    af
                })
            }
            "printOptions" => {
                sheet.print.gridlines = e.flag("gridLines", false);
                sheet.print.headings = e.flag("headings", false);
                sheet.print.center_h = e.flag("horizontalCentered", false);
                sheet.print.center_v = e.flag("verticalCentered", false);
            }
            "pageMargins" => {
                let m = &mut sheet.print.margins;
                for (i, k) in ["left", "right", "top", "bottom", "header", "footer"].iter().enumerate() {
                    if let (Some(v), Some(slot)) = (e.attr_f64(k), m.get_mut(i)) {
                        *slot = v.clamp(0.0, 50.0) as f32;
                    }
                }
            }
            "pageSetup" => {
                if e.attr("orientation") == Some("landscape") {
                    sheet.print.orientation = Orientation::Landscape;
                }
                if let Some(p) = e.attr_u32("paperSize").and_then(paper_name) {
                    sheet.print.paper = p.to_string();
                }
                if let Some(s) = e.attr_u32("scale") {
                    sheet.print.scale = s.clamp(10, 400) as u16;
                }
                if fit_to_page || root.child("sheetPr").and_then(|p| p.child("pageSetUpPr")).is_some_and(|p| p.flag("fitToPage", false)) {
                    let w = e.attr_u32("fitToWidth").unwrap_or(1).min(32767) as u16;
                    let h = e.attr_u32("fitToHeight").unwrap_or(1).min(32767) as u16;
                    sheet.print.fit_to = Some((w, h));
                }
            }
            "headerFooter" => {
                sheet.print.header = e.child("oddHeader").map(|h| h.text.clone()).unwrap_or_default();
                sheet.print.footer = e.child("oddFooter").map(|h| h.text.clone()).unwrap_or_default();
            }
            "rowBreaks" => sheet.print.row_breaks = e.kids("brk").filter_map(|b| b.attr_u32("id")).filter(|&r| r > 0 && r < MAX_ROWS).collect(),
            "colBreaks" => sheet.print.col_breaks = e.kids("brk").filter_map(|b| b.attr_u32("id")).filter(|&c| c > 0 && c < MAX_COLS).collect(),
            "sheetProtection" if e.flag("sheet", false) => {
                if e.attr("password").is_some() || e.attr("hashValue").is_some() {
                    cx.note(format!("sheet \"{name}\" is protected with a password, which stays in the file"));
                }
                sheet.protection = Some(SheetProtection {
                    // A salted one is kept with the element ([`crate::kept`]).
                    password_hash: e.attr("password").and_then(|hash| u64::from_str_radix(hash, 16).ok()).filter(|hash| *hash <= 0xFFFF),
                    select_locked: !e.flag("selectLockedCells", false),
                    select_unlocked: !e.flag("selectUnlockedCells", false),
                    format_cells: !e.flag("formatCells", true),
                    format_columns: !e.flag("formatColumns", true),
                    format_rows: !e.flag("formatRows", true),
                    insert_columns: !e.flag("insertColumns", true),
                    insert_rows: !e.flag("insertRows", true),
                    delete_columns: !e.flag("deleteColumns", true),
                    delete_rows: !e.flag("deleteRows", true),
                    sort: !e.flag("sort", true),
                    autofilter: !e.flag("autoFilter", true),
                });
            }
            "drawing" => {
                if let Some(rel) = e.attr("id").and_then(|id| rels.iter().find(|r| r.id == id)) {
                    let target = rel.target.clone();
                    crate::drawing::read_drawing(cx, &target, &mut sheet)?;
                    cx.found.push((OfSheet::Drawing, target));
                }
            }
            "tableParts" => {
                for tp in e.kids("tablePart") {
                    if let Some(rel) = tp.attr("id").and_then(|id| rels.iter().find(|r| r.id == id)) {
                        let target = rel.target.clone();
                        if let Some(x) = cx.optional_xml(&target)?
                            && let Some(mut t) = read_table(&x)
                        {
                            t.id = cx.next_object_id();
                            cx.names.set(Role::Table(t.id), &target);
                            if let Some(number) = x.attr_u32("id") {
                                cx.names.set_number(Role::Table(t.id), number);
                            }
                            // The table's own filter: its header's criteria.
                            if let Some(af) = x.child("autoFilter")
                                && let Some(filter) = read_autofilter(cx, af)
                            {
                                t.criteria = filter.criteria;
                            }
                            sheet.tables.push(t);
                        }
                    }
                }
            }
            "extLst" => read_ext(cx, e, &root, &mut sheet),
            "oleObjects" => cx.note(format!("sheet \"{name}\": embedded objects are not supported")),
            "legacyDrawing" => {
                // Form controls live in the legacy drawing (with the notes, read from their own part).
                if let Some(rel) = e.attr("id").and_then(|id| rels.iter().find(|r| r.id == id)) {
                    let target = rel.target.clone();
                    if let Some(vml) = cx.optional_part(&target)? {
                        let vml = String::from_utf8_lossy(&vml).into_owned();
                        let mut parts = std::collections::HashMap::new();
                        for r in rels.iter().filter(|r| r.kind == "ctrlProp") {
                            if let Some(bytes) = cx.optional_part(&r.target)? {
                                parts.insert(r.id.clone(), String::from_utf8_lossy(&bytes).into_owned());
                                cx.found.push((OfSheet::Control(r.id.clone()), r.target.clone()));
                            }
                        }
                        sheet.form_controls = crate::controls::read(&vml, &control_elements, &|rid| parts.get(rid).cloned());
                        note_shapes = crate::controls::note_shapes(&vml);
                        cx.found.push((OfSheet::Boxes, target));
                    }
                }
            }
            _ => {}
        }
    }
    // Comments are related to the sheet without an element in it.
    for rel in rels.iter().filter(|r| r.kind == "comments") {
        if let Some(x) = cx.optional_xml(&rel.target)? {
            read_comments(&x, &mut sheet);
            cx.found.push((OfSheet::Notes, rel.target.clone()));
        }
    }
    // The notes the legacy drawing shows, and their boxes.
    for (cell, visible, shape) in note_shapes {
        if let Some(note) = sheet.comments.get_mut(&cell) {
            note.hidden = !visible;
            note.shape = shape;
        }
    }
    for rel in rels.iter().filter(|r| r.kind == "threadedComment") {
        if let Some(x) = cx.optional_xml(&rel.target)? {
            read_threaded(cx, &x, crate::threaded::part_number(&rel.target), &mut sheet);
            cx.found.push((OfSheet::Threads, rel.target.clone()));
        }
    }
    Ok(sheet)
}

fn read_views(e: &El, sheet: &mut Sheet, palette: &[u32]) {
    let Some(v) = e.child("sheetView") else { return };
    sheet.show_gridlines = v.flag("showGridLines", true);
    // A gridline colour other than the automatic one: an index into the palette (64 is automatic).
    if !v.flag("defaultGridColor", true) {
        sheet.grid_color = v.attr_u32("colorId").and_then(|id| palette.get(usize::try_from(id).ok()?).copied());
    }
    sheet.show_headings = v.flag("showRowColHeaders", true);
    sheet.show_formulas = v.flag("showFormulas", false);
    sheet.show_zeros = v.flag("showZeros", true);
    sheet.right_to_left = v.flag("rightToLeft", false);
    if let Some(z) = v.attr_u32("zoomScale") {
        sheet.zoom = z.clamp(10, 400) as u16;
    }
    if let Some(c) = v.attr("topLeftCell").and_then(CellRef::parse) {
        sheet.view_top_left = c;
    }
    let mut active_pane = None;
    if let Some(p) = v.child("pane") {
        if matches!(p.attr("state"), Some("frozen") | Some("frozenSplit")) {
            let cols = p.attr_f64("xSplit").unwrap_or(0.0).clamp(0.0, (MAX_COLS - 1) as f64) as u32;
            let rows = p.attr_f64("ySplit").unwrap_or(0.0).clamp(0.0, (MAX_ROWS - 1) as f64) as u32;
            if rows > 0 || cols > 0 {
                sheet.freeze = Some((rows, cols));
            }
        }
        active_pane = p.attr("activePane");
    }
    let sel = v.kids("selection").find(|s| s.attr("pane") == active_pane).or_else(|| v.kids("selection").last());
    if let Some(c) = sel.and_then(|s| s.attr("activeCell")).and_then(CellRef::parse) {
        sheet.view_active = c;
    }
}

fn read_cols(cx: &Ctx<'_>, e: &El, sheet: &mut Sheet) {
    for c in e.kids("col") {
        let (Some(min), Some(max)) = (c.attr_u32("min"), c.attr_u32("max")) else { continue };
        if min == 0 || min > MAX_COLS || max < min {
            continue;
        }
        let max = max.min(MAX_COLS);
        let mut info = LineInfo::default();
        // A width without `customWidth` that equals the default is just the default.
        if let Some(w) = c.attr_f64("width") {
            let px = col_width_to_px(w, cx.char_px);
            if c.flag("customWidth", false) || px != sheet.default_col_width {
                info.size = Some(px);
            }
        }
        info.hidden = c.flag("hidden", false);
        info.outline = c.attr_u32("outlineLevel").unwrap_or(0).min(7) as u8;
        info.collapsed = c.flag("collapsed", false);
        if let Some(s) = c.attr_u32("style") {
            let id = cx.style(Some(s));
            if id != kition_sheet_model::StyleId::DEFAULT {
                info.style = Some(id);
            }
        }
        // A width equal to the default with nothing else set is noise.
        if info == LineInfo::default() || (info.size == Some(sheet.default_col_width) && LineInfo { size: None, ..info } == LineInfo::default()) {
            continue;
        }
        for col in (min - 1)..max {
            sheet.cols.insert(col, info);
        }
    }
}

fn read_row(cx: &mut Ctx<'_>, sheet: &mut Sheet, st: &mut RowState, row: &El) {
    st.rows += 1;
    let r = match row.attr_u32("r") {
        Some(r) if r >= 1 => r - 1,
        Some(_) => {
            st.dropped += 1;
            return;
        }
        None => st.next_row,
    };
    if r >= MAX_ROWS {
        st.dropped += 1;
        return;
    }
    st.next_row = r + 1;
    let mut info = LineInfo::default();
    if let Some(ht) = row.attr_f64("ht").map(kition_sheet_model::units::file_row_height_pt) {
        info.custom = row.flag("customHeight", false);
        // Automatic heights equal to the default are noise.
        if info.custom || (pt_to_px(ht) - sheet.default_row_height).abs() > 0.5 {
            info.size = Some(pt_to_px(ht));
        }
    }
    info.hidden = row.flag("hidden", false);
    info.outline = row.attr_u32("outlineLevel").unwrap_or(0).min(7) as u8;
    info.collapsed = row.flag("collapsed", false);
    if row.flag("customFormat", false)
        && let Some(s) = row.attr_u32("s")
    {
        info.style = Some(cx.style(Some(s)));
    }
    if info != LineInfo::default() {
        sheet.rows.insert(r, info);
    }
    let mut next_col = 0u32;
    for c in row.kids("c") {
        let pos = match c.attr("r") {
            Some(a) => match CellRef::parse(a.trim()) {
                Some(p) => p,
                None => {
                    st.dropped += 1;
                    continue;
                }
            },
            None => CellRef::new(r, next_col),
        };
        if pos.col >= MAX_COLS || pos.row >= MAX_ROWS {
            st.dropped += 1;
            continue;
        }
        next_col = pos.col + 1;
        read_cell(cx, sheet, st, c, pos);
    }
}

fn read_cell(cx: &mut Ctx<'_>, sheet: &mut Sheet, st: &mut RowState, c: &El, pos: CellRef) {
    let style = cx.style(c.attr_u32("s"));
    let v = c.child("v").map(|v| v.text.as_str());
    let mut rich = None;
    let value = match c.attr("t").unwrap_or("n") {
        "s" => match v.and_then(|v| v.trim().parse::<usize>().ok()) {
            Some(i) => match cx.sst.get(i) {
                Some((s, runs)) => {
                    rich = runs.clone();
                    Value::Text(s.clone())
                }
                None => {
                    cx.warn("some cells refer to missing shared strings");
                    Value::Empty
                }
            },
            None => Value::Empty,
        },
        "str" => v.map(|v| Value::text(xml::decode_xstring(v))).unwrap_or(Value::Empty),
        "inlineStr" => match c.child("is") {
            Some(is) => {
                let (text, runs) = crate::rich::read_item(is);
                if is.child("rPh").is_some() {
                    cx.note(crate::read::PHONETIC);
                }
                rich = runs;
                Value::Text(text)
            }
            None => v.map(|v| Value::text(xml::decode_xstring(v))).unwrap_or(Value::Empty),
        },
        "b" => v.map(|v| Value::Bool(matches!(v.trim(), "1" | "true" | "TRUE"))).unwrap_or(Value::Empty),
        "e" => v.map(|v| Value::Error(CellError::parse(v.trim()).unwrap_or(CellError::Value))).unwrap_or(Value::Empty),
        "d" => match v.and_then(|v| parse_iso_datetime(v.trim(), cx.date_system)) {
            Some(n) => Value::number(n),
            None => {
                if let Some(v) = v
                    && !v.trim().is_empty()
                {
                    cx.warn("some date cells could not be read");
                }
                Value::Empty
            }
        },
        _ => match v.map(str::trim).filter(|v| !v.is_empty()) {
            Some(t) => match t.parse::<f64>() {
                Ok(n) if n.is_finite() => Value::Number(if n == 0.0 { 0.0 } else { n }),
                // A number cell holding text that is no number (`<v>.</v>`, as some writers
                // save it) shows that text: keep it as text rather than drop it.
                _ => {
                    cx.note("some number cells held text; kept as text");
                    Value::text(xml::decode_xstring(t))
                }
            },
            None => Value::Empty,
        },
    };
    let picture = c.attr("vm").and_then(|vm| {
        if vm == "0" {
            return None;
        }
        let picture = vm.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|n| cx.cell_pictures.get(n)).cloned().flatten();
        if picture.is_none() {
            cx.warn("some cells have unsupported or missing value metadata; kept their scalar fallback (cell pictures may be missing)");
        }
        picture
    });
    if let Some(picture) = picture {
        if c.child("f").is_some() {
            cx.warn("formula-generated cell pictures were imported as static pictures; their formulas were not retained");
        }
        sheet.set_picture(pos, picture);
        sheet.set_style(pos, style);
        return;
    }
    let dynamic = c.attr("cm").is_some();
    if dynamic {
        cx.dynamic.insert(pos);
    }
    let formula = c.child("f").and_then(|f| read_formula(cx, st, f, pos, dynamic));
    let filled = formula.is_none() && st.dynamic.iter().any(|r| r.contains(pos) && r.start != pos);
    let value = if filled {
        if !value.is_empty() {
            cx.report.spilled.push((sheet.name.clone(), pos, value));
        }
        Value::Empty
    } else {
        value
    };
    let rich = if formula.is_none() && matches!(value, Value::Text(_)) { rich } else { None };
    sheet.cells.set(pos, Cell { value, formula: formula.map(Arc::new), style, rich });
}

fn read_formula(cx: &mut Ctx<'_>, st: &mut RowState, f: &El, pos: CellRef, dynamic: bool) -> Option<Formula> {
    let text = f.text.trim();
    match f.attr("t").unwrap_or("normal") {
        "shared" => {
            let si = f.attr_u32("si")?;
            if !text.is_empty() {
                let expr = kition_sheet_formula::parse(text).ok();
                st.shared.insert(si, Shared { anchor: pos, expr, text: text.to_string() });
                Some(Formula::new(text))
            } else {
                let Some(sh) = st.shared.get(&si) else {
                    cx.warn("a shared formula refers to a missing master cell; kept the cached value");
                    return None;
                };
                Some(match &sh.expr {
                    Some(e) => {
                        let dr = pos.row as i64 - sh.anchor.row as i64;
                        let dc = pos.col as i64 - sh.anchor.col as i64;
                        Formula::from_expr(kition_sheet_formula::adjust::shift_relative(e.clone(), dr, dc))
                    }
                    None => Formula::new(&sh.text),
                })
            }
        }
        "array" => {
            if text.is_empty() {
                return None;
            }
            let mut fm = Formula::new(text);
            let range = f.attr("ref").and_then(RangeRef::parse).unwrap_or(RangeRef::cell(pos));
            if !range.is_single() {
                st.dynamic.push(range);
            }
            if !dynamic {
                fm.array = Some(range);
            }
            Some(fm)
        }
        "dataTable" => {
            cx.warn("what-if data tables are not supported; kept their values");
            None
        }
        _ => {
            if text.is_empty() {
                None
            } else {
                Some(Formula::new(text))
            }
        }
    }
}

/// `2024-03-15`, `2024-03-15T10:30:00Z`, `10:30:00` → serial.
pub fn parse_iso_datetime(s: &str, sys: DateSystem) -> Option<f64> {
    let s = s.trim_end_matches('Z');
    let (date, time) = match s.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None if s.contains(':') => ("", Some(s)),
        None => (s, None),
    };
    let mut serial = 0.0;
    if !date.is_empty() {
        let mut it = date.split('-');
        let y: i64 = it.next()?.parse().ok()?;
        let m: i64 = it.next()?.parse().ok()?;
        let d: i64 = it.next()?.parse().ok()?;
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return None;
        }
        serial = serial_from_ymd(sys, y, m, d)?;
    }
    if let Some(t) = time {
        // Drop a time-zone offset.
        let t = t.split(['+']).next().unwrap_or(t);
        let mut it = t.split(':');
        let h: f64 = it.next()?.parse().ok()?;
        let mi: f64 = it.next().unwrap_or("0").parse().ok()?;
        let se: f64 = it.next().unwrap_or("0").parse().ok()?;
        if !(0.0..24.0).contains(&h) || !(0.0..60.0).contains(&mi) || !(0.0..61.0).contains(&se) {
            return None;
        }
        serial += time_fraction(h, mi, se);
    }
    Some(serial)
}

pub fn parse_sqref(s: Option<&str>) -> Vec<RangeRef> {
    s.unwrap_or("").split_whitespace().filter_map(RangeRef::parse).take(10_000).collect()
}

fn cf_op(s: Option<&str>) -> CfOperator {
    match s.unwrap_or("between") {
        "notBetween" => CfOperator::NotBetween,
        "equal" => CfOperator::Equal,
        "notEqual" => CfOperator::NotEqual,
        "greaterThan" => CfOperator::Greater,
        "lessThan" => CfOperator::Less,
        "greaterThanOrEqual" => CfOperator::GreaterOrEqual,
        "lessThanOrEqual" => CfOperator::LessOrEqual,
        _ => CfOperator::Between,
    }
}

fn cfvo(e: &El) -> CfValueKind {
    let val = e.attr("val").unwrap_or("");
    let n = val.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    match e.attr("type").unwrap_or("num") {
        "min" | "autoMin" => CfValueKind::Min,
        "max" | "autoMax" => CfValueKind::Max,
        "percent" => n.map(CfValueKind::Percent).unwrap_or_else(|| CfValueKind::Formula(from_file(val))),
        "percentile" => n.map(CfValueKind::Percentile).unwrap_or_else(|| CfValueKind::Formula(from_file(val))),
        "formula" => CfValueKind::Formula(from_file(val)),
        _ => n.map(CfValueKind::Number).unwrap_or_else(|| CfValueKind::Formula(from_file(val))),
    }
}

/// `cfvo` elements: plain children, or x14 ones with the value in an `xm:f` child.
fn cfvos(e: &El) -> Vec<CfValueKind> {
    e.kids("cfvo")
        .map(|c| {
            if c.attr("val").is_none()
                && let Some(f) = c.child("f")
            {
                let mut c2 = c.clone();
                c2.attrs.push(("val".into(), f.text.clone()));
                return cfvo(&c2);
            }
            cfvo(c)
        })
        .collect()
}

fn read_cf(cx: &mut Ctx<'_>, e: &El, sheet: &mut Sheet) {
    let ranges = parse_sqref(e.attr("sqref"));
    if ranges.is_empty() {
        return;
    }
    for r in e.kids("cfRule") {
        let style = Box::new(r.attr_u32("dxfId").and_then(|i| cx.dxfs.get(i as usize)).cloned().unwrap_or_default());
        let formulas: Vec<String> = r.kids("formula").map(|f| from_file(f.text.trim())).collect();
        let f0 = formulas.first().cloned().unwrap_or_default();
        let text = r.attr("text").unwrap_or("").to_string();
        let rule = match r.attr("type").unwrap_or("") {
            "cellIs" => CfRule::CellIs { op: cf_op(r.attr("operator")), a: f0, b: formulas.get(1).cloned(), style },
            "expression" => CfRule::Expression { formula: f0, style },
            "containsText" => CfRule::ContainsText { text, style },
            "notContainsText" => CfRule::NotContainsText { text, style },
            "beginsWith" => CfRule::BeginsWith { text, style },
            "endsWith" => CfRule::EndsWith { text, style },
            "containsBlanks" => CfRule::Blanks { style },
            "notContainsBlanks" => CfRule::NoBlanks { style },
            "containsErrors" => CfRule::Errors { style },
            "notContainsErrors" => CfRule::NoErrors { style },
            "duplicateValues" => CfRule::Duplicate { style },
            "uniqueValues" => CfRule::Unique { style },
            "top10" => {
                // The file's `rank` is a count, or with `percent` a percent (1 to 100); the model
                // keeps that share as a ratio.
                let percent = r.flag("percent", false);
                let rank = f64::from(r.attr_u32("rank").unwrap_or(10));
                CfRule::Top10 { bottom: r.flag("bottom", false), percent, count: if percent { rank / 100.0 } else { rank }, style }
            }
            "aboveAverage" => CfRule::AboveAverage {
                below: !r.flag("aboveAverage", true),
                equal: r.flag("equalAverage", false),
                std_dev: r.attr_u32("stdDev").unwrap_or(0).min(3) as u8,
                style,
            },
            "timePeriod" => CfRule::TimePeriod { period: r.attr("timePeriod").unwrap_or("today").to_string(), style },
            "colorScale" => {
                let Some(cs) = r.child("colorScale") else { continue };
                let colors = cs.kids("color").map(|c| read_color(c, &cx.palette));
                CfRule::ColorScale { stops: cfvos(cs).into_iter().zip(colors).collect() }
            }
            "dataBar" => {
                let Some(db) = r.child("dataBar") else { continue };
                let v = cfvos(db);
                CfRule::DataBar {
                    min: v.first().cloned().unwrap_or(CfValueKind::Min),
                    max: v.get(1).cloned().unwrap_or(CfValueKind::Max),
                    color: db.child("color").map(|c| read_color(c, &cx.palette)).unwrap_or_default(),
                    gradient: true,
                    show_value: db.flag("showValue", true),
                }
            }
            "iconSet" => {
                let Some(is) = r.child("iconSet") else { continue };
                CfRule::IconSet {
                    set: is.attr("iconSet").unwrap_or("3TrafficLights1").to_string(),
                    thresholds: cfvos(is),
                    reverse: is.flag("reverse", false),
                    show_value: is.flag("showValue", true),
                }
            }
            other => {
                cx.warn(format!("conditional format type \"{other}\" is not supported"));
                continue;
            }
        };
        sheet.cond_formats.push(CondFormat {
            ranges: ranges.clone(),
            rule,
            priority: r.attr_u32("priority").unwrap_or(0),
            stop_if_true: r.flag("stopIfTrue", false),
            in_file: FileRule(Some((cx.report.sheet, sheet.cond_formats.len() as u32))),
        });
    }
}

/// A `dataValidation` (main namespace, or x14 with `xm:f` formulas and an `xm:sqref` child).
fn read_validation(v: &El) -> Option<Validation> {
    let sq = v.attr("sqref").map(str::to_string).or_else(|| v.child("sqref").map(|s| s.text.clone()));
    let ranges = parse_sqref(sq.as_deref());
    if ranges.is_empty() {
        return None;
    }
    let formula = |n: &str| -> Option<String> {
        let f = v.child(n)?;
        let t = f.child("f").map(|x| x.text.as_str()).unwrap_or(f.text.as_str()).trim();
        if t.is_empty() { None } else { Some(t.to_string()) }
    };
    let kind = match v.attr("type").unwrap_or("none") {
        "whole" => ValidationKind::Whole,
        "decimal" => ValidationKind::Decimal,
        "list" => ValidationKind::List,
        "date" => ValidationKind::Date,
        "time" => ValidationKind::Time,
        "textLength" => ValidationKind::TextLength,
        "custom" => ValidationKind::Custom,
        _ => ValidationKind::Any,
    };
    let mut f1 = formula("formula1").unwrap_or_default();
    if kind == ValidationKind::List && !f1.is_empty() && !f1.starts_with('"') {
        f1 = format!("={}", from_file(&f1));
    } else if !f1.starts_with('"') && !f1.is_empty() {
        f1 = from_file(&f1);
    }
    Some(Validation {
        ranges,
        kind,
        op: cf_op(v.attr("operator")),
        f1,
        f2: formula("formula2").map(|f| from_file(&f)),
        allow_blank: v.flag("allowBlank", false),
        // `showDropDown="1"` *hides* the in-cell list arrow.
        in_cell_dropdown: !v.flag("showDropDown", false),
        input_title: v.attr("promptTitle").unwrap_or("").to_string(),
        input_message: v.attr("prompt").unwrap_or("").to_string(),
        show_input: v.flag("showInputMessage", false),
        error_title: v.attr("errorTitle").unwrap_or("").to_string(),
        error_message: v.attr("error").unwrap_or("").to_string(),
        error_style: match v.attr("errorStyle") {
            Some("warning") => ErrorStyle::Warning,
            Some("information") => ErrorStyle::Information,
            _ => ErrorStyle::Stop,
        },
        show_error: v.flag("showErrorMessage", false),
    })
}

fn read_hyperlinks(cx: &mut Ctx<'_>, e: &El, rels: &[Rel], sheet: &mut Sheet) {
    let rels: HashMap<&str, &Rel> = rels.iter().rev().map(|r| (r.id.as_str(), r)).collect();
    for h in e.kids("hyperlink") {
        let Some(range) = h.attr("ref").and_then(RangeRef::parse) else { continue };
        let rel = h.attr("id").and_then(|id| rels.get(id));
        let mut target = rel.map(|r| r.target.clone()).unwrap_or_default();
        // A relationship target outside the package that does not look like an address (a
        // relative file path) stays a file link.
        let external = rel.is_some_and(|r| r.external && !target.is_empty() && !Hyperlink::looks_external(&target));
        if let Some(loc) = h.attr("location").filter(|l| !l.is_empty()) {
            if target.is_empty() {
                target = loc.trim_start_matches('#').to_string();
            } else {
                target = format!("{target}#{loc}");
            }
        }
        if target.is_empty() {
            continue;
        }
        // An in-workbook link's text is written as its location when it has none of its own.
        let display = h.attr("display").filter(|d| rel.is_some() || *d != target).map(str::to_string);
        let link = Hyperlink { target, tooltip: h.attr("tooltip").map(str::to_string), display, external };
        let texts = [Some(&link.target), link.tooltip.as_ref(), link.display.as_ref()];
        let each = LINK_CELL + texts.into_iter().flatten().map(String::len).sum::<usize>();
        let most = cx.link_room / each;
        if range.count() > MAX_LINK_CELLS.min(most as u64) {
            // The cells looked at are counted, whether they hold something or not.
            let stored: Vec<(CellRef, bool)> =
                sheet.cells.iter_range(range).take(most + 1).map(|(at, cell)| (at, !cell.value.is_empty() || cell.formula.is_some())).collect();
            if stored.len() > most {
                cx.link_room = 0;
                cx.warn(format!(
                    "sheet \"{}\": the link over {} and those after it were dropped: the links take too much room",
                    sheet.name,
                    range.a1()
                ));
                return;
            }
            let told = format!("sheet \"{}\": the link over {} is kept on its cells that hold something", sheet.name, range.a1());
            cx.skipped(told, Several::Link, link.target.as_str());
            cx.link_room -= each * stored.len();
            sheet.hyperlinks.extend(stored.into_iter().filter(|(_, holds)| *holds).map(|(at, _)| (at, link.clone())));
        } else {
            cx.link_room -= each * range.count() as usize;
            sheet.hyperlinks.extend(range.iter().map(|at| (at, link.clone())));
        }
    }
}

fn filter_op(s: Option<&str>) -> &'static str {
    match s.unwrap_or("equal") {
        "lessThan" => "<",
        "lessThanOrEqual" => "<=",
        "notEqual" => "<>",
        "greaterThanOrEqual" => ">=",
        "greaterThan" => ">",
        _ => "=",
    }
}

/// The periods of a `dynamicFilter`, as files name them.
pub(crate) const PERIODS: [(&str, DatePeriod); 32] = [
    ("yesterday", DatePeriod::Yesterday),
    ("today", DatePeriod::Today),
    ("tomorrow", DatePeriod::Tomorrow),
    ("lastWeek", DatePeriod::LastWeek),
    ("thisWeek", DatePeriod::ThisWeek),
    ("nextWeek", DatePeriod::NextWeek),
    ("lastMonth", DatePeriod::LastMonth),
    ("thisMonth", DatePeriod::ThisMonth),
    ("nextMonth", DatePeriod::NextMonth),
    ("lastQuarter", DatePeriod::LastQuarter),
    ("thisQuarter", DatePeriod::ThisQuarter),
    ("nextQuarter", DatePeriod::NextQuarter),
    ("lastYear", DatePeriod::LastYear),
    ("thisYear", DatePeriod::ThisYear),
    ("nextYear", DatePeriod::NextYear),
    ("yearToDate", DatePeriod::YearToDate),
    ("Q1", DatePeriod::Quarter1),
    ("Q2", DatePeriod::Quarter2),
    ("Q3", DatePeriod::Quarter3),
    ("Q4", DatePeriod::Quarter4),
    ("M1", DatePeriod::January),
    ("M2", DatePeriod::February),
    ("M3", DatePeriod::March),
    ("M4", DatePeriod::April),
    ("M5", DatePeriod::May),
    ("M6", DatePeriod::June),
    ("M7", DatePeriod::July),
    ("M8", DatePeriod::August),
    ("M9", DatePeriod::September),
    ("M10", DatePeriod::October),
    ("M11", DatePeriod::November),
    ("M12", DatePeriod::December),
];

/// The attributes of a `dateGroupItem`, in the order of a [`DateSpan`]'s parts; `dateTimeGrouping`
/// names the last one that counts.
pub(crate) const DATE_PARTS: [&str; 6] = ["year", "month", "day", "hour", "minute", "second"];

fn date_span(e: &El) -> Option<DateSpan> {
    let last = DATE_PARTS.iter().position(|part| e.attr("dateTimeGrouping") == Some(*part))?;
    let parts: Option<Vec<u32>> = DATE_PARTS.iter().take(last + 1).map(|part| e.attr_u32(part)).collect();
    DateSpan::new(&parts?)
}

pub fn read_autofilter(cx: &mut Ctx<'_>, e: &El) -> Option<AutoFilter> {
    let range = e.attr("ref").and_then(RangeRef::parse)?;
    let mut criteria = vec![];
    for fc in e.kids("filterColumn") {
        let Some(col) = fc.attr_u32("colId") else { continue };
        let crit = if let Some(f) = fc.child("filters") {
            // The years and months of another calendar are not those of the cells' dates.
            let calendar = f.attr("calendarType").filter(|name| *name != "none" && !name.starts_with("gregorian"));
            if calendar.is_some() && f.child("dateGroupItem").is_some() {
                cx.skipped("date filters in AutoFilters are not supported", Several::FilterCondition, told_by(fc));
                continue;
            }
            let values = f.kids("filter").filter_map(|x| x.attr("val")).map(str::to_string).collect();
            let blanks = f.flag("blank", false);
            let dates: Vec<DateSpan> = f.kids("dateGroupItem").filter_map(date_span).collect();
            if dates.is_empty() { FilterCriterion::Values { values, blanks } } else { FilterCriterion::Dates { dates, values, blanks } }
        } else if let Some(cf) = fc.child("customFilters") {
            let mut it = cf.kids("customFilter").map(|c| (filter_op(c.attr("operator")).to_string(), c.attr("val").unwrap_or("").to_string()));
            let Some(a) = it.next() else { continue };
            FilterCriterion::Custom { a, b: it.next(), and: cf.flag("and", false) }
        } else if let Some(t) = fc.child("top10") {
            // The file's `val` is a count, or with `percent` a percent (1 to 100); the model
            // keeps a share as a ratio, 0 to 1.
            let percent = t.flag("percent", false);
            let val = t.attr_f64("val").unwrap_or(10.0);
            let count = if percent { (val / 100.0).clamp(0.0, 1.0) } else { val.round().clamp(0.0, f64::from(u32::MAX)) };
            FilterCriterion::Top10 { bottom: !t.flag("top", true), percent, count }
        } else if let Some(d) = fc.child("dynamicFilter") {
            match d.attr("type").unwrap_or_default() {
                "aboveAverage" => FilterCriterion::AboveAverage(true),
                "belowAverage" => FilterCriterion::AboveAverage(false),
                name => match PERIODS.iter().find(|(file, _)| *file == name) {
                    Some((_, period)) => FilterCriterion::TimePeriod(*period),
                    None => {
                        cx.skipped("date filters in AutoFilters are not supported", Several::FilterCondition, told_by(fc));
                        continue;
                    }
                },
            }
        } else if let Some(c) = fc.child("colorFilter") {
            let Some(dxf) = c.attr_u32("dxfId").and_then(|i| cx.dxfs.get(i as usize)) else { continue };
            if c.flag("cellColor", true) { FilterCriterion::FillColor(dxf.fill.fg) } else { FilterCriterion::FontColor(dxf.font.color) }
        } else if fc.child("iconFilter").is_some() {
            cx.skipped("icon filters in AutoFilters are not supported", Several::FilterCondition, told_by(fc));
            continue;
        } else {
            continue;
        };
        criteria.push((col, crit));
    }
    Some(AutoFilter { range, criteria, extra: vec![] })
}

pub fn read_table(x: &El) -> Option<Table> {
    let range = x.attr("ref").and_then(RangeRef::parse)?;
    let name = x.attr("displayName").or_else(|| x.attr("name")).unwrap_or("Table").to_string();
    let header_row = x.attr_u32("headerRowCount").unwrap_or(1) > 0;
    let totals_row = x.attr_u32("totalsRowCount").unwrap_or(0) > 0;
    let columns = x
        .child("tableColumns")
        .map(|tc| {
            tc.kids("tableColumn")
                .map(|c| {
                    let totals = match c.attr("totalsRowFunction").unwrap_or("none") {
                        "average" => TotalsFn::Average,
                        "count" => TotalsFn::Count,
                        "countNums" => TotalsFn::CountNums,
                        "max" => TotalsFn::Max,
                        "min" => TotalsFn::Min,
                        "sum" => TotalsFn::Sum,
                        "stdDev" => TotalsFn::StdDev,
                        "var" => TotalsFn::Var,
                        "custom" => TotalsFn::Custom,
                        _ => TotalsFn::None,
                    };
                    let totals_label = if totals == TotalsFn::Custom {
                        c.child("totalsRowFormula").map(|f| from_file(f.text.trim()))
                    } else {
                        c.attr("totalsRowLabel").map(str::to_string)
                    };
                    TableColumn {
                        name: xml::decode_xstring(c.attr("name").unwrap_or("")),
                        totals,
                        totals_label,
                        formula: c.child("calculatedColumnFormula").map(|f| from_file(f.text.trim())),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let si = x.child("tableStyleInfo");
    Some(Table {
        id: x.attr_u32("id").unwrap_or(0),
        name,
        range,
        header_row,
        totals_row,
        columns,
        style: si.and_then(|s| s.attr("name")).unwrap_or("").to_string(),
        banded_rows: si.is_some_and(|s| s.flag("showRowStripes", false)),
        banded_cols: si.is_some_and(|s| s.flag("showColumnStripes", false)),
        first_col: si.is_some_and(|s| s.flag("showFirstColumn", false)),
        last_col: si.is_some_and(|s| s.flag("showLastColumn", false)),
        filter_button: x.child("autoFilter").is_some(),
        criteria: vec![],
    })
}

fn read_comments(x: &El, sheet: &mut Sheet) {
    let authors: Vec<String> = x.child("authors").map(|a| a.kids("author").map(|a| a.text.clone()).collect()).unwrap_or_default();
    let Some(list) = x.child("commentList") else { return };
    for c in list.kids("comment") {
        let Some(cell) = c.attr("ref").and_then(CellRef::parse) else { continue };
        let author = c.attr_u32("authorId").and_then(|i| authors.get(i as usize)).cloned().unwrap_or_default();
        let (full, rich) = c.child("text").map(crate::rich::read_item).unwrap_or_default();
        let mut text = full.to_string();
        let mut rich = rich.map(|r| (*r).clone());
        // A note in the file starts with a bold "Author:" line: the text leaves it out, the runs
        // keep it.
        if !author.is_empty()
            && let Some(rest) = full.strip_prefix(&format!("{author}:"))
        {
            text = rest.strip_prefix('\n').unwrap_or(rest).to_string();
            rich = rich.or_else(|| Some(RichText { runs: vec![TextRun::new(full.to_string(), RunFont::default())] }));
        }
        let info = CommentInfo { id: c.attr("uid").unwrap_or_default().to_owned(), ..Default::default() };
        sheet.comments.insert(cell, Comment { author, text, threaded: false, hidden: true, info, rich, ..Default::default() });
    }
}

fn read_threaded(cx: &Ctx<'_>, x: &El, part: Option<u32>, sheet: &mut Sheet) {
    let mut by_id: HashMap<String, CellRef> = HashMap::new();
    let mut replies: Vec<(String, String, String, &El)> = vec![];
    for t in x.kids("threadedComment") {
        let Some(cell) = t.attr("ref").and_then(CellRef::parse) else { continue };
        let author = t.attr("personId").and_then(|p| cx.persons.get(p)).cloned().unwrap_or_default();
        let text = t.child("text").map(|e| e.text.clone()).unwrap_or_default();
        match t.attr("parentId") {
            Some(p) => replies.push((p.to_string(), author, text, t)),
            None => {
                if let Some(id) = t.attr("id") {
                    by_id.insert(id.to_string(), cell);
                }
                let made = part.map(|n| crate::threaded::thread_id(n, cell));
                let info = crate::threaded::read_info(t, made.as_deref(), &author);
                let resolved = t.flag("done", false);
                let range = crate::threaded::read_range(t, cell);
                sheet.comments.insert(cell, Comment { author, text, threaded: true, resolved, hidden: true, info, range, ..Default::default() });
            }
        }
    }
    for (parent, author, text, t) in replies {
        if let Some(c) = by_id.get(&parent)
            && let Some(cm) = sheet.comments.get_mut(c)
        {
            let made = crate::threaded::made_reply_id(part, *c, cm.replies.len());
            let info = crate::threaded::read_info(t, made.as_deref(), &author);
            cm.push_reply(author, text, info);
        }
    }
}

/// What tells the element `el` from others of its name: all that it says, but not of which cells or
/// which column, nor in which order it is taken.
fn told_by(el: &El) -> String {
    fn bare(el: &El) -> El {
        let attrs = el.attrs.iter().filter(|(name, _)| !matches!(name.as_str(), "priority" | "ref" | "sqref" | "colId")).cloned().collect();
        El { name: el.name.clone(), attrs, children: el.children.iter().map(bare).collect(), text: String::new() }
    }
    crate::kept::written(&bare(el))
}

/// The conditional formats of the newer form in `list`. Some are the other half of a rule of the sheet
/// (`root`), a data bar's border; the others are rules of their own.
fn skip_newer_formats(cx: &mut Ctx<'_>, list: &El, root: &El, sheet: &str) {
    let rules = root.kids("conditionalFormatting").flat_map(|formats| formats.kids("cfRule"));
    let ids = rules.flat_map(|rule| rule.kids("extLst")).flat_map(|list| list.kids("ext")).flat_map(|ext| ext.kids("id"));
    let halves: std::collections::HashSet<&str> = ids.map(|id| id.text.trim()).collect();
    for formats in list.kids("conditionalFormatting") {
        let cells = formats.child("sqref").map_or("", |cells| cells.text.trim());
        for rule in formats.kids("cfRule") {
            let id = rule.attr("id");
            let told = if id.is_some_and(|id| halves.contains(id)) {
                format!("sheet \"{sheet}\": its conditional formats say more than Sheet shows")
            } else {
                format!("sheet \"{sheet}\": the conditional format of {cells} is of a newer form, which Sheet does not show")
            };
            cx.skipped(told, Several::ConditionalFormat, id.map_or_else(|| told_by(rule), str::to_owned));
        }
    }
}

/// What the sparklines of the group `group` say beside what this kit shows, as what tells it from others;
/// `None` where that is only how Sheet draws them anyway. The colours of marks that are not shown say
/// nothing.
fn more_of_sparklines(group: &El) -> Option<String> {
    let shown = |(name, value): &(String, String)| match name.as_str() {
        "type" | "markers" | "uid" => true,
        "displayEmptyCellsAs" => value == "gap",
        "minAxisType" | "maxAxisType" => value == "individual",
        "lineWeight" => value.trim().parse::<f64>().is_ok_and(|weight| weight == 0.75),
        _ => matches!(value.trim(), "0" | "false"),
    };
    let attrs: Vec<(String, String)> = group.attrs.iter().filter(|one| !shown(one)).cloned().collect();
    (!attrs.is_empty()).then(|| told_by(&El { name: group.name.clone(), attrs, ..El::default() }))
}

/// An extension of a sheet that Sheet does not show: `el`, in the one that calls itself `uri`. Slicers and
/// timelines are told of with their parts ([`crate::kept`]).
fn skip_extension(cx: &mut Ctx<'_>, uri: &str, el: &El, sheet: &str) {
    let what = match el.name.as_str() {
        "slicerList" | "timelineRefs" => return,
        "protectedRanges" => "ranges people may edit, in a newer form".to_owned(),
        "ignoredErrors" => "cells whose errors are passed over, in a newer form".to_owned(),
        "webExtensions" => "add-ins that belong to its cells".to_owned(),
        name => format!("more in the file ({name})"),
    };
    cx.report.unshown_of(format!("sheet \"{sheet}\" has {what}, which Sheet does not show"), Several::Extension, format!("{uri} {}", told_by(el)));
}

/// Worksheet extensions: x14 data validations and sparklines.
fn read_ext(cx: &mut Ctx<'_>, e: &El, root: &El, sheet: &mut Sheet) {
    for ext in e.kids("ext") {
        for c in &ext.children {
            match c.name.as_str() {
                "dataValidations" => {
                    for v in c.kids("dataValidation") {
                        if let Some(v) = read_validation(v) {
                            sheet.validations.push(v);
                        }
                    }
                }
                "sparklineGroups" => {
                    for g in c.kids("sparklineGroup") {
                        if let Some(which) = more_of_sparklines(g) {
                            let told = format!("sheet \"{}\": its sparklines say more than Sheet shows", sheet.name);
                            cx.report.unshown_of(told, Several::Sparklines, which);
                        }
                        let kind = match g.attr("type") {
                            Some("column") => SparklineKind::Column,
                            Some("stacked") => SparklineKind::WinLoss,
                            _ => SparklineKind::Line,
                        };
                        let color = g.child("colorSeries").map(|c| read_color(c, &cx.palette)).unwrap_or_default();
                        let markers = g.flag("markers", false);
                        for s in g.child("sparklines").map(|s| s.kids("sparkline").collect::<Vec<_>>()).unwrap_or_default() {
                            let source = s.child("f").map(|f| f.text.trim().to_string()).unwrap_or_default();
                            if let Some(cell) = s.child("sqref").and_then(|q| CellRef::parse(q.text.trim())) {
                                sheet.sparklines.push(Sparkline { cell, source, kind, color, markers });
                            }
                        }
                    }
                }
                "conditionalFormattings" => skip_newer_formats(cx, c, root, &sheet.name),
                _ => skip_extension(cx, ext.attr("uri").unwrap_or_default(), c, &sheet.name),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_dates() {
        assert_eq!(parse_iso_datetime("1900-01-01", DateSystem::D1900), Some(1.0));
        assert_eq!(parse_iso_datetime("2024-01-01T12:00:00Z", DateSystem::D1900), Some(45292.5));
        assert_eq!(parse_iso_datetime("1904-01-02", DateSystem::D1904), Some(1.0));
        assert_eq!(parse_iso_datetime("06:00:00", DateSystem::D1900), Some(0.25));
        assert_eq!(parse_iso_datetime("garbage", DateSystem::D1900), None);
        assert_eq!(parse_iso_datetime("2024-13-01", DateSystem::D1900), None);
    }
}
