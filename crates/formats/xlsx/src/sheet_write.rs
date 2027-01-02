//! Writing worksheet parts and the parts they own (tables, comments, drawings, charts).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use kition_sheet_core::{CellError, CellRef, RangeRef, Value};
use kition_sheet_formula::given::Names;
use kition_sheet_model::{
    AutoFilter, Cell, CfOperator, CfRule, CfValueKind, Color, CondFormat, DateSpan, ErrorStyle, FilterCriterion, Hyperlink, LineInfo, NoteShape,
    Orientation, Sheet, SparklineKind, Style, Table, TotalsFn, Validation, ValidationKind, Workbook, units,
};

use crate::IoError;
use crate::converted::Conversion;
use crate::drawing::{Obj, image_content_type, image_ext, write_diagram};
use crate::fmla::text_to_file;
use crate::names::Role;
use crate::sheet_read::{DATE_PARTS, MAX_LINK_CELLS, PERIODS};
use crate::styles::color_attrs;
use crate::tables::{paper_id, px_to_col_width, px_to_pt};
use crate::write::{CT_CHART, CT_COMMENTS, CT_DRAWING, CT_TABLE, NS_MAIN, NS_REL, Out, Rels, XML_DECL};
use crate::xml::{encode_xstring, esc, esc_attr, num};

fn sqref(ranges: &[RangeRef]) -> String {
    ranges.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ")
}

/// The links with the areas they are written over: cells beside or below one another with equal links
/// are one area, of no more cells than a link read is put on each of.
fn link_areas(links: &BTreeMap<CellRef, Hyperlink>) -> Vec<(RangeRef, &Hyperlink)> {
    let mut runs: Vec<(RangeRef, &Hyperlink)> = Vec::new();
    for (&at, link) in links {
        match runs.last_mut() {
            Some((run, same)) if run.end.row == at.row && run.end.col + 1 == at.col && *same == link && run.count() < MAX_LINK_CELLS => {
                run.end = at;
            }
            _ => runs.push((RangeRef::cell(at), link)),
        }
    }
    let mut areas: Vec<(RangeRef, &Hyperlink)> = Vec::new();
    // The last area over each pair of columns.
    let mut last: HashMap<(u32, u32), usize> = HashMap::new();
    for (run, link) in runs {
        let columns = (run.start.col, run.end.col);
        if let Some((area, same)) = last.get(&columns).and_then(|&i| areas.get_mut(i))
            && area.end.row + 1 == run.start.row
            && *same == link
            && area.count() + run.count() <= MAX_LINK_CELLS
        {
            area.end = run.end;
            continue;
        }
        last.insert(columns, areas.len());
        areas.push((run, link));
    }
    areas
}

fn cf_op_name(op: CfOperator) -> &'static str {
    match op {
        CfOperator::Between => "between",
        CfOperator::NotBetween => "notBetween",
        CfOperator::Equal => "equal",
        CfOperator::NotEqual => "notEqual",
        CfOperator::Greater => "greaterThan",
        CfOperator::Less => "lessThan",
        CfOperator::GreaterOrEqual => "greaterThanOrEqual",
        CfOperator::LessOrEqual => "lessThanOrEqual",
    }
}

/// Valid table name: letters, digits, `_` and `.`, starting with a letter or `_`.
fn table_name(name: &str, used: &mut HashSet<String>, n: u32) -> String {
    let mut s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '.' { c } else { '_' }).collect();
    if s.is_empty() || !s.starts_with(|c: char| c.is_alphabetic() || c == '_') || kition_sheet_core::CellRef::parse(&s).is_some() {
        s = format!("Table{n}");
    }
    let mut out = s.clone();
    let mut k = 2;
    while !used.insert(out.to_ascii_lowercase()) {
        out = format!("{s}{k}");
        k += 1;
    }
    out
}

/// Column names for a table: one per column of its range, unique and non-empty.
fn table_columns(t: &Table) -> Vec<String> {
    let w = t.range.width() as usize;
    let mut used = HashSet::new();
    (0..w)
        .map(|i| {
            let base = t
                .columns
                .get(i)
                .map(|c| c.name.replace(['\r', '\n'], " "))
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| format!("Column{}", i + 1));
            let mut name = base.clone();
            let mut k = 2;
            while !used.insert(name.to_lowercase()) {
                name = format!("{base}{k}");
                k += 1;
            }
            name
        })
        .collect()
}

/// Whether the file has table `t`: one needs a row under its header.
pub(crate) fn writes_table(t: &Table) -> bool {
    t.range.height() > t.header_row as u32 + t.totals_row as u32 || (t.header_row && !t.totals_row && t.range.height() >= 1)
}

/// The header cells of the table `t`, whose columns the file calls `names`, that are not their column's
/// name as plain text, which each is there.
fn headers_anew<'a>(sheet: &Sheet, t: &Table, names: &'a [String]) -> Vec<(CellRef, &'a String)> {
    let of = |(i, name): (usize, &'a String)| (CellRef::new(t.range.start.row, t.range.start.col + i as u32), name);
    let is_it = |at: CellRef, name: &String| {
        sheet.cells.get(at).is_some_and(|c| c.formula.is_none() && matches!(&c.value, Value::Text(text) if **text == **name))
    };
    names.iter().enumerate().filter(|_| t.header_row).map(of).filter(|(at, name)| !is_it(*at, name)).collect()
}

/// Whether the file has a table of `sheet` otherwise than the workbook.
pub(crate) fn converts_a_table(sheet: &Sheet) -> bool {
    sheet.tables.iter().any(|t| !writes_table(t) || !headers_anew(sheet, t, &table_columns(t)).is_empty())
}

/// The part of the sheet `si`, whose own id is `id`.
pub fn write_sheet(wb: &Workbook, si: usize, id: u32, selected: bool, out: &mut Out) -> Result<(String, Rels), IoError> {
    let mut rels = Rels::default();
    if let Some(sheet) = wb.sheet(si) {
        rels.reserve(sheet.kept.rels.iter().map(|r| r.id.as_str()));
    }
    let Some(sheet) = wb.sheet(si) else { return Ok((String::new(), rels)) };
    let names: Names = &|name| wb.name_kind(name, si);
    crate::converted::sheet(si, id);
    let char_px = kition_sheet_model::units::workbook_char_px(wb);

    // Table header cells must hold the column names as text: one that does stays as it is.
    let mut overrides: BTreeMap<CellRef, String> = BTreeMap::new();
    let (written, plain): (Vec<&Table>, Vec<&Table>) = sheet.tables.iter().partition(|t| writes_table(t));
    for t in plain {
        crate::converted::object(Conversion::Table, t.id, ());
    }
    let tables: Vec<(&Table, Vec<String>)> = written.into_iter().map(|t| (t, table_columns(t))).collect();
    for (t, cols) in &tables {
        for (at, name) in headers_anew(sheet, t, cols) {
            crate::converted::cell(Conversion::HeaderCell, at, (name, sheet.cells.get(at).map(|c| c.style)));
            overrides.insert(at, name.clone());
        }
    }
    // Dynamic-array spills: anchor → range, and the spilled values to cache.
    let dynamic: BTreeMap<CellRef, RangeRef> = sheet
        .spill_ranges
        .iter()
        .filter(|(a, r)| !r.is_single() && sheet.cells.get(**a).is_some_and(|c| c.formula.as_ref().is_some_and(|f| f.array.is_none())))
        .map(|(a, r)| (*a, *r))
        .collect();
    let mut extra: BTreeMap<CellRef, Value> = BTreeMap::new();
    // Values inside spills and legacy array ranges.
    for (a, r) in sheet.spill_ranges.iter().filter(|(_, r)| !r.is_single()) {
        for c in r.iter().take(1_000_000) {
            if c != *a
                && let Some(v) = sheet.spill.get(&c)
                && sheet.cells.get(c).is_none_or(|x| x.formula.is_none() && x.value.is_empty())
            {
                extra.insert(c, v.clone());
            }
        }
    }

    let mut s = format!("{XML_DECL}<worksheet xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_REL}\">");
    // sheetPr
    let fit = sheet.print.fit_to.is_some();
    if sheet.tab_color.is_some() || fit || sheet.kept.code_name.is_some() {
        s.push_str("<sheetPr");
        if let Some(code) = &sheet.kept.code_name {
            let _ = write!(s, " codeName=\"{}\"", esc_attr(code));
        }
        s.push('>');
        if let Some(c) = &sheet.tab_color {
            let _ = write!(s, "<tabColor {}/>", color_attrs(c));
        }
        if fit {
            s.push_str("<pageSetUpPr fitToPage=\"1\"/>");
        }
        s.push_str("</sheetPr>");
    }
    let mut used = sheet.cells.used_range();
    for c in extra.keys().chain(overrides.keys()) {
        let r = RangeRef::cell(*c);
        used = Some(used.map_or(r, |u| u.union(&r)));
    }
    let _ = write!(s, "<dimension ref=\"{}\"/>", used.map(|u| u.a1()).unwrap_or_else(|| "A1".into()));

    // sheetViews
    s.push_str("<sheetViews><sheetView");
    if selected {
        s.push_str(" tabSelected=\"1\"");
    }
    if !sheet.show_gridlines {
        s.push_str(" showGridLines=\"0\"");
    }
    // The gridline colour is an index into the legacy palette: the nearest of its colours.
    if let Some(color) = sheet.grid_color {
        let _ = write!(s, " defaultGridColor=\"0\" colorId=\"{}\"", nearest_indexed(color));
    }
    if !sheet.show_headings {
        s.push_str(" showRowColHeaders=\"0\"");
    }
    if sheet.show_formulas {
        s.push_str(" showFormulas=\"1\"");
    }
    if !sheet.show_zeros {
        s.push_str(" showZeros=\"0\"");
    }
    if sheet.right_to_left {
        s.push_str(" rightToLeft=\"1\"");
    }
    if sheet.zoom != 100 && (10..=400).contains(&sheet.zoom) {
        let _ = write!(s, " zoomScale=\"{0}\" zoomScaleNormal=\"{0}\"", sheet.zoom);
    }
    // With frozen panes this is the top-left pane's first cell (its columns or rows scrolled).
    if sheet.view_top_left != CellRef::default() {
        let _ = write!(s, " topLeftCell=\"{}\"", sheet.view_top_left.a1());
    }
    s.push_str(" workbookViewId=\"0\">");
    let active = sheet.view_active.a1();
    match sheet.freeze {
        Some((rows, cols)) if rows > 0 || cols > 0 => {
            let pane = match (rows > 0, cols > 0) {
                (true, true) => "bottomRight",
                (true, false) => "bottomLeft",
                _ => "topRight",
            };
            s.push_str("<pane");
            if cols > 0 {
                let _ = write!(s, " xSplit=\"{cols}\"");
            }
            if rows > 0 {
                let _ = write!(s, " ySplit=\"{rows}\"");
            }
            let _ = write!(
                s,
                " topLeftCell=\"{}\" activePane=\"{pane}\" state=\"frozen\"/>",
                // The scrolling pane's first cell: past the frozen rows and columns, which start at
                // the view's top-left cell (a freeze made in a scrolled view).
                CellRef::new(
                    sheet.view_top_left.row.saturating_add(rows).min(kition_sheet_core::MAX_ROWS - 1),
                    sheet.view_top_left.col.saturating_add(cols).min(kition_sheet_core::MAX_COLS - 1)
                )
                .a1()
            );
            let _ = write!(s, "<selection pane=\"{pane}\" activeCell=\"{active}\" sqref=\"{active}\"/>");
        }
        _ => {
            let _ = write!(s, "<selection activeCell=\"{active}\" sqref=\"{active}\"/>");
        }
    }
    s.push_str("</sheetView></sheetViews>");

    // sheetFormatPr
    // The levels the grouped lines need, or the room the file reserved when more.
    let (kept_rows, kept_cols) = sheet.outline_levels.unwrap_or((0, 0));
    let max_row_outline = sheet.rows.values().map(|r| r.outline).max().unwrap_or(0).max(kept_rows);
    let max_col_outline = sheet.cols.values().map(|r| r.outline).max().unwrap_or(0).max(kept_cols);
    // Only the sizes that are the sheet's own: one a reader gives a sheet that names none (64 pixels
    // wide; one line of the default font high) is left out, so a file that names none stays so.
    let automatic_row = (units::default_row_height_pt(wb.styles.get(kition_sheet_model::StyleId::DEFAULT).font.size) * units::PX_PER_PT) as f32;
    let own_width = sheet.default_col_width != crate::FILE_DEFAULT_COL_PX;
    let own_height = (sheet.default_row_height - automatic_row).abs() > 0.01;
    // One that the file states without calling it the sheet's own goes back as it was.
    let kept = if own_height { "" } else { crate::kept::element(&sheet.kept, "sheetFormatPr") };
    let measured = crate::kept::attributes(kept, &|name| name == "defaultRowHeight");
    let unnamed =
        !own_width && measured.is_empty() && sheet.default_row_height == crate::FILE_DEFAULT_ROW_PX && max_row_outline == 0 && max_col_outline == 0;
    if !unnamed {
        s.push_str("<sheetFormatPr");
        if own_width {
            let _ = write!(s, " defaultColWidth=\"{}\"", num(px_to_col_width(sheet.default_col_width, char_px)));
        }
        if measured.is_empty() {
            let height = num(px_to_pt(sheet.default_row_height));
            let _ = write!(s, " defaultRowHeight=\"{height}\"{}", if own_height { " customHeight=\"1\"" } else { "" });
        } else {
            s.push_str(&measured);
        }
        if max_row_outline > 0 {
            let _ = write!(s, " outlineLevelRow=\"{max_row_outline}\"");
        }
        if max_col_outline > 0 {
            let _ = write!(s, " outlineLevelCol=\"{max_col_outline}\"");
        }
        s.push_str("/>");
    }

    // cols: runs of identical settings.
    if !sheet.cols.is_empty() {
        s.push_str("<cols>");
        let mut run: Option<(u32, u32, LineInfo)> = None;
        let flush = |s: &mut String, r: (u32, u32, LineInfo), out: &mut Out| {
            let (a, b, i) = r;
            let w = i.size.unwrap_or(sheet.default_col_width);
            let _ = write!(s, "<col min=\"{}\" max=\"{}\" width=\"{}\"", a + 1, b + 1, num(px_to_col_width(w, char_px)));
            if let Some(st) = i.style {
                let _ = write!(s, " style=\"{}\"", out.xf(wb, st));
            }
            if i.hidden {
                s.push_str(" hidden=\"1\"");
            }
            if i.size.is_some() {
                s.push_str(" customWidth=\"1\"");
            }
            if i.outline > 0 {
                let _ = write!(s, " outlineLevel=\"{}\"", i.outline.min(7));
            }
            if i.collapsed {
                s.push_str(" collapsed=\"1\"");
            }
            s.push_str("/>");
        };
        for (&c, info) in &sheet.cols {
            if c >= kition_sheet_core::MAX_COLS {
                continue;
            }
            run = match run {
                Some((a, b, i)) if b + 1 == c && i == *info => Some((a, c, i)),
                Some(r) => {
                    flush(&mut s, r, out);
                    Some((c, c, *info))
                }
                None => Some((c, c, *info)),
            };
        }
        if let Some(r) = run {
            flush(&mut s, r, out);
        }
        s.push_str("</cols>");
    }

    // sheetData
    let mut keys: BTreeSet<CellRef> = sheet.cells.iter().map(|(c, _)| c).collect();
    keys.extend(sheet.cell_pictures.keys().copied());
    keys.extend(extra.keys().copied());
    keys.extend(overrides.keys().copied());
    let mut rows: BTreeMap<u32, Vec<CellRef>> = BTreeMap::new();
    for k in keys {
        rows.entry(k.row).or_default().push(k);
    }
    for r in sheet.rows.keys() {
        rows.entry(*r).or_default();
    }
    // `spans`: the columns holding cells in each block of 16 rows, as files hold them (an
    // optimisation hint readers may use to size a row before reading it).
    let mut spans: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for (r, cells) in &rows {
        for c in cells {
            let span = spans.entry(r / 16).or_insert((c.col, c.col));
            *span = (span.0.min(c.col), span.1.max(c.col));
        }
    }
    s.push_str("<sheetData>");
    for (r, cells) in &rows {
        let info = sheet.rows.get(r).copied().unwrap_or_default();
        if cells.is_empty() && info == LineInfo::default() {
            continue;
        }
        let _ = write!(s, "<row r=\"{}\"", r + 1);
        if let Some((a, b)) = spans.get(&(r / 16)) {
            let _ = write!(s, " spans=\"{}:{}\"", a + 1, b + 1);
        }
        if let Some(st) = info.style {
            let _ = write!(s, " s=\"{}\" customFormat=\"1\"", out.xf(wb, st));
        }
        if let Some(h) = info.size {
            let _ = write!(s, " ht=\"{}\"{}", num(px_to_pt(h)), if info.custom { " customHeight=\"1\"" } else { "" });
        }
        if info.hidden {
            s.push_str(" hidden=\"1\"");
        }
        if info.outline > 0 {
            let _ = write!(s, " outlineLevel=\"{}\"", info.outline.min(7));
        }
        if info.collapsed {
            s.push_str(" collapsed=\"1\"");
        }
        if cells.is_empty() {
            s.push_str("/>");
            continue;
        }
        s.push('>');
        for c in cells {
            let cell = sheet.cells.get(*c);
            let ov = overrides.get(c);
            let ex = extra.get(c);
            // An ordinary formula where one means the same, else one with the mark of a dynamic array.
            let formula = cell.and_then(|cell| cell.formula.as_ref()).filter(|f| f.array.is_none() && f.expr_arc().is_some());
            let spill = dynamic.get(c).copied();
            let plain = formula.filter(|_| spill.is_none()).and_then(|f| crate::plain::write(wb, si, *c, f));
            let array = spill.or_else(|| (formula.is_some() && plain.is_none()).then_some(RangeRef::cell(*c)));
            write_cell(&mut s, *c, cell, sheet.cell_pictures.get(c), ov, ex, (array.as_ref(), plain), wb, names, out);
        }
        s.push_str("</row>");
    }
    s.push_str("</sheetData>");

    // sheetProtection
    if let Some(p) = &sheet.protection {
        s.push_str("<sheetProtection");
        match p.password_hash {
            Some(hash) if sheet.kept.password() == Some(hash) => {
                s.push_str(&crate::kept::attributes(crate::kept::element(&sheet.kept, "sheetProtection"), &|_| true));
            }
            // The highest of a password's 16 bits is always set. Without it the bits are none of a
            // password: a `.ksheet` of an earlier version has other ones there.
            Some(hash) if hash <= 0xFFFF || hash & 0x8000 != 0 => {
                let _ = write!(s, " password=\"{:04X}\"", hash & 0xFFFF);
            }
            _ => {}
        }
        s.push_str(" sheet=\"1\" objects=\"1\" scenarios=\"1\"");
        for (attr, allowed) in [
            ("formatCells", p.format_cells),
            ("formatColumns", p.format_columns),
            ("formatRows", p.format_rows),
            ("insertColumns", p.insert_columns),
            ("insertRows", p.insert_rows),
            ("deleteColumns", p.delete_columns),
            ("deleteRows", p.delete_rows),
            ("sort", p.sort),
            ("autoFilter", p.autofilter),
        ] {
            if allowed {
                let _ = write!(s, " {attr}=\"0\"");
            }
        }
        if !p.select_locked {
            s.push_str(" selectLockedCells=\"1\"");
        }
        if !p.select_unlocked {
            s.push_str(" selectUnlockedCells=\"1\"");
        }
        s.push_str("/>");
    }
    s.push_str(crate::kept::element(&sheet.kept, "protectedRanges"));
    s.push_str(crate::kept::element(&sheet.kept, "scenarios"));
    // autoFilter (a sheet filter overlapping a table would be invalid).
    if let Some(af) = &sheet.autofilter
        && !sheet.tables.iter().any(|t| t.range.intersects(&af.range))
    {
        s.push_str(&autofilter_xml(af, out));
    }
    s.push_str(crate::kept::element(&sheet.kept, "sortState"));
    s.push_str(crate::kept::element(&sheet.kept, "dataConsolidate"));
    if !sheet.merges.is_empty() {
        let merges: Vec<&RangeRef> = sheet.merges.iter().filter(|m| !m.is_single()).collect();
        let _ = write!(s, "<mergeCells count=\"{}\">", merges.len());
        for m in merges {
            let _ = write!(s, "<mergeCell ref=\"{}\"/>", m.a1());
        }
        s.push_str("</mergeCells>");
    }
    // Conditional formats, priorities renumbered 1..n in priority order.
    let mut order: Vec<usize> = (0..sheet.cond_formats.len()).collect();
    order.sort_by_key(|&i| sheet.cond_formats.get(i).map(|c| c.priority).unwrap_or(0));
    let mut prio = vec![0u32; sheet.cond_formats.len()];
    for (rank, &i) in order.iter().enumerate() {
        if let Some(p) = prio.get_mut(i) {
            *p = rank as u32 + 1;
        }
    }
    for (i, cf) in sheet.cond_formats.iter().enumerate() {
        if cf.ranges.is_empty() {
            continue;
        }
        let _ = write!(
            s,
            "<conditionalFormatting sqref=\"{}\">{}</conditionalFormatting>",
            sqref(&cf.ranges),
            cf_rule_xml(cf, prio.get(i).copied().unwrap_or(1), names, out)
        );
    }
    let vals: Vec<&Validation> = sheet.validations.iter().filter(|v| !v.ranges.is_empty()).collect();
    if !vals.is_empty() {
        let _ = write!(s, "<dataValidations count=\"{}\">", vals.len());
        for v in vals {
            s.push_str(&validation_xml(v, names));
        }
        s.push_str("</dataValidations>");
    }
    if !sheet.hyperlinks.is_empty() {
        s.push_str("<hyperlinks>");
        // One relationship for each address.
        let mut ids: HashMap<&str, String> = HashMap::new();
        for (area, h) in link_areas(&sheet.hyperlinks) {
            // As the file has it: a space after an address is a part of it to its readers.
            let t = h.target.as_str();
            if t.trim().is_empty() {
                continue;
            }
            let _ = write!(s, "<hyperlink ref=\"{}\"", area.a1());
            if h.is_external() {
                let (url, loc) = match t.split_once('#') {
                    Some((u, l)) if !u.is_empty() => (u, Some(l)),
                    _ => (t, None),
                };
                let id = ids.entry(url).or_insert_with(|| rels.add_external("hyperlink", url));
                let _ = write!(s, " r:id=\"{id}\"");
                if let Some(l) = loc {
                    let _ = write!(s, " location=\"{}\"", esc_attr(l));
                }
                if let Some(d) = &h.display {
                    let _ = write!(s, " display=\"{}\"", esc_attr(d));
                }
            } else {
                let display = h.display.as_deref().unwrap_or(t.trim_start_matches('#'));
                let _ = write!(s, " location=\"{}\" display=\"{}\"", esc_attr(t.trim_start_matches('#')), esc_attr(display));
            }
            if let Some(tt) = &h.tooltip {
                let _ = write!(s, " tooltip=\"{}\"", esc_attr(tt));
            }
            s.push_str("/>");
        }
        s.push_str("</hyperlinks>");
    }
    // Printing.
    let p = &sheet.print;
    if p.gridlines || p.headings || p.center_h || p.center_v {
        s.push_str("<printOptions");
        for (a, v) in [("horizontalCentered", p.center_h), ("verticalCentered", p.center_v), ("headings", p.headings), ("gridLines", p.gridlines)] {
            if v {
                let _ = write!(s, " {a}=\"1\"");
            }
        }
        s.push_str("/>");
    }
    let m = |i: usize| num(p.margins.get(i).copied().unwrap_or(0.75) as f64);
    let _ =
        write!(s, "<pageMargins left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\" header=\"{}\" footer=\"{}\"/>", m(0), m(1), m(2), m(3), m(4), m(5));
    s.push_str("<pageSetup");
    // Always said: readers differ on the paper of a sheet without one (A4 or Letter).
    if let Some(id) = paper_id(&p.paper) {
        let _ = write!(s, " paperSize=\"{id}\"");
    }
    if p.scale != 100 && (10..=400).contains(&p.scale) {
        let _ = write!(s, " scale=\"{}\"", p.scale);
    }
    if let Some((w, h)) = p.fit_to {
        let _ = write!(s, " fitToWidth=\"{w}\" fitToHeight=\"{h}\"");
    }
    let _ = write!(s, " orientation=\"{}\"", if p.orientation == Orientation::Landscape { "landscape" } else { "portrait" });
    if let Some(id) = &sheet.kept.printer_settings {
        let _ = write!(s, " r:id=\"{}\"", esc_attr(id));
    }
    s.push_str("/>");
    // The even and the first pages' headers and footers are kept as the file had them.
    let pages = crate::kept::element(&sheet.kept, "headerFooter");
    if !p.header.is_empty() || !p.footer.is_empty() || !pages.is_empty() {
        let _ = write!(s, "<headerFooter{}>", crate::kept::attributes(pages, &|_| true));
        if !p.header.is_empty() {
            let _ = write!(s, "<oddHeader>{}</oddHeader>", esc(&p.header));
        }
        if !p.footer.is_empty() {
            let _ = write!(s, "<oddFooter>{}</oddFooter>", esc(&p.footer));
        }
        let pages = crate::xml::parse(pages.as_bytes()).unwrap_or_default();
        for name in ["evenHeader", "evenFooter", "firstHeader", "firstFooter"] {
            if let Some(el) = pages.child(name) {
                let _ = write!(s, "<{name}>{}</{name}>", esc(&el.text));
            }
        }
        s.push_str("</headerFooter>");
    }
    for (tag, list, max) in [("rowBreaks", &p.row_breaks, 16383u32), ("colBreaks", &p.col_breaks, 1048575)] {
        let list: Vec<u32> = list.iter().copied().filter(|&b| b > 0).collect();
        if !list.is_empty() {
            let _ = write!(s, "<{tag} count=\"{0}\" manualBreakCount=\"{0}\">", list.len());
            for b in list {
                let _ = write!(s, "<brk id=\"{b}\" max=\"{max}\" man=\"1\"/>");
            }
            let _ = write!(s, "</{tag}>");
        }
    }

    s.push_str(crate::kept::element(&sheet.kept, "cellWatches"));
    s.push_str(crate::kept::element(&sheet.kept, "ignoredErrors"));

    // Drawing: pictures, charts, shapes, smart graphics.
    if !sheet.images.is_empty() || !sheet.charts.is_empty() || !sheet.shapes.is_empty() || !sheet.diagrams.is_empty() {
        out.drawings += 1;
        let dn = out.drawings;
        let mut drels = Rels::default();
        let mut objs: Vec<Obj<'_>> = vec![];
        for img in &sheet.images {
            if img.data.is_empty() {
                crate::converted::object(Conversion::Picture, img.id, ());
                continue;
            }
            out.images += 1;
            let ext = image_ext(&img.mime, &img.data);
            let name = format!("xl/media/image{}.{ext}", out.images);
            out.default_type(ext, image_content_type(ext));
            out.part(&name, None, img.data.to_vec());
            out.is(&name, Role::Picture(img.id));
            let rid = drels.add("image", &format!("../media/image{}.{ext}", out.images));
            objs.push(Obj::Image(img, rid));
        }
        // Bottom to top as the sheet draws them: pictures, shapes, then charts.
        let mut chart_objs: Vec<Obj<'_>> = vec![];
        for ch in &sheet.charts {
            out.charts += 1;
            let rid = if crate::chartex::is_chartex(kition_sheet_model::Plot::of(ch)) {
                let n = out.charts;
                let xml = crate::chartex::write_chartex(wb, si, ch, &mut out.chart_names);
                // 1 is a new chart's, the look of a chart that has none.
                if let Some(style) = ch.style.filter(|style| *style != 1) {
                    crate::converted::object(Conversion::ChartStyle, ch.id, (style, &xml));
                }
                out.part(&format!("xl/charts/chartEx{n}.xml"), Some(crate::chartex::CT_CHARTEX), xml.into_bytes());
                out.is(&format!("xl/charts/chartEx{n}.xml"), Role::Chart(ch.id));
                // Readers expect a chartex part's style and colour parts.
                out.part(&format!("xl/charts/style{n}.xml"), Some(crate::chartex::CT_STYLE), crate::chartex::style_xml().into_bytes());
                out.part(&format!("xl/charts/colors{n}.xml"), Some(crate::chartex::CT_COLORS), crate::chartex::colors_xml().into_bytes());
                out.is(&format!("xl/charts/style{n}.xml"), Role::ChartStyle(ch.id));
                out.is(&format!("xl/charts/colors{n}.xml"), Role::ChartColors(ch.id));
                let mut crels = Rels::default();
                crels.add_uri(crate::chartex::REL_STYLE, &format!("style{n}.xml"));
                crels.add_uri(crate::chartex::REL_COLORS, &format!("colors{n}.xml"));
                out.part(&format!("xl/charts/_rels/chartEx{n}.xml.rels"), None, crels.xml().into_bytes());
                drels.add_uri(crate::chartex::REL_CHARTEX, &format!("../charts/chartEx{n}.xml"))
            } else {
                let name = format!("xl/charts/chart{}.xml", out.charts);
                out.part(&name, Some(CT_CHART), crate::chart::write_chart(wb, si, ch).into_bytes());
                out.is(&name, Role::Chart(ch.id));
                drels.add("chart", &format!("../charts/chart{}.xml", out.charts))
            };
            chart_objs.push(Obj::Chart(ch, rid));
        }
        for sh in &sheet.shapes {
            objs.push(Obj::Shape(sh));
        }
        for d in &sheet.diagrams {
            let ids = write_diagram(out, &mut drels, d);
            objs.push(Obj::Diagram(d, ids));
        }
        objs.append(&mut chart_objs);
        out.part(&format!("xl/drawings/drawing{dn}.xml"), Some(CT_DRAWING), crate::drawing::write_drawing(sheet, &objs).into_bytes());
        out.is(&format!("xl/drawings/drawing{dn}.xml"), Role::Drawing(id));
        if !drels.is_empty() {
            out.part(&format!("xl/drawings/_rels/drawing{dn}.xml.rels"), None, drels.xml().into_bytes());
        }
        let rid = rels.add("drawing", &format!("../drawings/drawing{dn}.xml"));
        let _ = write!(s, "<drawing r:id=\"{rid}\"/>");
    }
    // Notes (comments part + VML so readers show them) and form controls (their VML shapes, kept
    // as the file had them).
    if !sheet.comments.is_empty() || !sheet.form_controls.is_empty() {
        out.comments += 1;
        let at = out.comments;
        let threaded = sheet.comments.values().any(|c| c.threaded);
        let n = out.notes_number(id, threaded, at);
        if !sheet.comments.is_empty() {
            let part = format!("xl/comments{at}.xml");
            out.part(&part, Some(CT_COMMENTS), comments_xml(sheet, n).into_bytes());
            out.is(&part, Role::Notes(id));
            rels.add("comments", &format!("../comments{at}.xml"));
        }
        // Threaded comments: their own part, with the people who wrote them (`xl/persons`).
        if threaded {
            let part = format!("xl/threadedComments/threadedComment{at}.xml");
            out.part(&part, Some(crate::threaded::CT_THREADED), crate::threaded::threaded_xml(wb, sheet, n).into_bytes());
            out.is(&part, Role::Threads(id));
            rels.add_uri(crate::threaded::REL_THREADED, &format!("../threadedComments/threadedComment{at}.xml"));
        }
        out.default_type("vml", "application/vnd.openxmlformats-officedocument.vmlDrawing");
        out.part(&format!("xl/drawings/vmlDrawing{at}.vml"), None, vml_xml(sheet, n).into_bytes());
        out.is(&format!("xl/drawings/vmlDrawing{at}.vml"), Role::Boxes(id));
        let rid = rels.add("vmlDrawing", &format!("../drawings/vmlDrawing{at}.vml"));
        let _ = write!(s, "<legacyDrawing r:id=\"{rid}\"/>");
    }
    // A background picture and OLE objects, kept as the file had them (`crate::kept`).
    s.push_str(&crate::kept::after_drawings(&sheet.kept));
    // The form controls' elements and properties parts (the newer form), and ActiveX controls kept.
    let described: Vec<&kition_sheet_model::FormControl> = sheet.form_controls.iter().filter(|c| c.control.is_some()).collect();
    if !described.is_empty() || !sheet.kept.controls.is_empty() {
        s.push_str("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" Requires=\"x14\"><controls>");
        for c in described {
            let mut element = c.control.clone().unwrap_or_default();
            if let Some(props) = &c.props {
                out.ctrl_props += 1;
                let k = out.ctrl_props;
                out.part(
                    &format!("xl/ctrlProps/ctrlProp{k}.xml"),
                    Some("application/vnd.ms-excel.controlproperties+xml"),
                    props.clone().into_bytes(),
                );
                let rid = rels.add("ctrlProp", &format!("../ctrlProps/ctrlProp{k}.xml"));
                if let Some(old) = crate::controls::attr(&element, "id") {
                    out.is(&format!("xl/ctrlProps/ctrlProp{k}.xml"), Role::Control(id, old.clone()));
                    element = crate::controls::with_attr(&element, "id", &rid).unwrap_or(element);
                }
            }
            let _ = write!(s, "<mc:AlternateContent><mc:Choice Requires=\"x14\">{element}</mc:Choice></mc:AlternateContent>");
        }
        for element in &sheet.kept.controls {
            let _ = write!(s, "<mc:AlternateContent><mc:Choice Requires=\"x14\">{element}</mc:Choice></mc:AlternateContent>");
        }
        s.push_str("</controls></mc:Choice></mc:AlternateContent>");
    }
    // Tables.
    if !tables.is_empty() {
        let mut parts = String::new();
        let mut used_names: HashSet<String> = HashSet::new();
        for (t, cols) in &tables {
            out.tables += 1;
            let n = out.tables;
            let number = out.table_number(t.id);
            let name = table_name(&t.name, &mut used_names, number);
            // As the cells of a column have it.
            let column_formula = |i: usize, text: &str| {
                let at = CellRef::new(t.range.start.row + u32::from(t.header_row), t.range.start.col + i as u32);
                match crate::plain::write(wb, si, at, &kition_sheet_model::Formula::new(text)) {
                    Some(e) => crate::fmla::expr_to_file(e, names),
                    None => text_to_file(text, names),
                }
            };
            let xml = table_xml(t, cols, &name, number, names, &column_formula, out);
            out.part(&format!("xl/tables/table{n}.xml"), Some(CT_TABLE), xml.into_bytes());
            out.is(&format!("xl/tables/table{n}.xml"), Role::Table(t.id));
            let rid = rels.add("table", &format!("../tables/table{n}.xml"));
            let _ = write!(parts, "<tablePart r:id=\"{rid}\"/>");
        }
        let _ = write!(s, "<tableParts count=\"{}\">{parts}</tableParts>", tables.len());
    }
    // Sparklines (an x14 extension).
    if !sheet.sparklines.is_empty() {
        s.push_str("<extLst><ext uri=\"{05C60535-1F16-4fd2-B633-F4F36F0B64E0}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:sparklineGroups xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">");
        for sp in &sheet.sparklines {
            let ty = match sp.kind {
                SparklineKind::Line => "",
                SparklineKind::Column => " type=\"column\"",
                SparklineKind::WinLoss => " type=\"stacked\"",
            };
            let src =
                if sp.source.contains('!') { sp.source.clone() } else { format!("{}!{}", kition_sheet_formula::quote_sheet(&sheet.name), sp.source) };
            let color = if sp.color == Color::Auto { "rgb=\"FF376092\"".to_string() } else { color_attrs(&sp.color) };
            let _ = write!(
                s,
                "<x14:sparklineGroup displayEmptyCellsAs=\"gap\"{ty}{}><x14:colorSeries {color}/><x14:sparklines><x14:sparkline><xm:f>{}</xm:f><xm:sqref>{}</xm:sqref></x14:sparkline></x14:sparklines></x14:sparklineGroup>",
                if sp.markers { " markers=\"1\"" } else { "" },
                esc(&src),
                sp.cell.a1()
            );
        }
        s.push_str("</x14:sparklineGroups></ext></extLst>");
    }
    s.push_str("</worksheet>");
    Ok((s, rels))
}

/// The value a file holds for `value`: #SPILL! and #CALC! are not error codes of the file format
/// (readers refuse a file that caches them) and are #VALUE!, and a circular reference is 0.
pub(crate) fn in_file(value: Value) -> Value {
    match value {
        Value::Error(CellError::Circ) => Value::Number(0.0),
        Value::Error(CellError::Spill | CellError::Calc) => Value::Error(CellError::Value),
        v => v,
    }
}

fn write_cell(
    s: &mut String,
    c: CellRef,
    cell: Option<&Cell>,
    picture: Option<&std::sync::Arc<kition_sheet_model::CellPicture>>,
    ov: Option<&String>,
    extra: Option<&Value>,
    (dynamic, plain): (Option<&RangeRef>, Option<kition_sheet_formula::Expr>),
    wb: &Workbook,
    names: Names,
    out: &mut Out,
) {
    let style = cell.map(|x| out.xf(wb, x.style)).unwrap_or(0);
    let _ = write!(s, "<c r=\"{}\"", c.a1());
    if style != 0 {
        let _ = write!(s, " s=\"{style}\"");
    }
    match picture {
        // As a picture over the cells: one whose bytes are not there is left out.
        Some(picture) if picture.data.is_empty() => crate::converted::cell(Conversion::Picture, c, picture.media()),
        Some(picture) => {
            let vm = out.picture_number(picture);
            let _ = write!(s, " t=\"e\" vm=\"{vm}\"><v>#VALUE!</v></c>");
            return;
        }
        None => {}
    }
    let formula = if ov.is_some() { None } else { cell.and_then(|x| x.formula.as_ref()) };
    let value: Value = match (ov, extra) {
        (Some(t), _) => Value::text(t.as_str()),
        (None, Some(v)) => v.clone(),
        _ => cell.map(|x| x.value.scalar()).unwrap_or(Value::Empty),
    };
    let value = match value {
        Value::Array(a) => a.get(0, 0).cloned().unwrap_or(Value::Empty),
        v => v,
    };
    // A formula's is what it gave last; a cell's own value is another one in the file.
    if let Value::Error(error @ (CellError::Circ | CellError::Spill | CellError::Calc)) = value
        && formula.is_none()
        && extra.is_none()
    {
        crate::converted::cell(Conversion::ErrorValue, c, (style, error));
    }
    let value = in_file(value);
    // A non-spilling formula may still need array evaluation to avoid implicit intersection.
    if dynamic.is_some() && formula.is_some_and(|f| f.array.is_none()) {
        let _ = write!(s, " cm=\"{}\"", out.dynamic_number());
    }
    if let Some(f) = formula {
        let t = match &value {
            Value::Text(_) => " t=\"str\"",
            Value::Bool(_) => " t=\"b\"",
            Value::Error(_) => " t=\"e\"",
            _ => "",
        };
        s.push_str(t);
        s.push('>');
        let text = esc(&match plain {
            Some(plain) => crate::fmla::expr_to_file(plain, names),
            None => crate::fmla::to_file(f, names),
        });
        match (f.array, dynamic) {
            (Some(r), _) => {
                let _ = write!(s, "<f t=\"array\" ref=\"{}\">{text}</f>", r.a1());
            }
            (None, Some(r)) => {
                let _ = write!(s, "<f t=\"array\" ref=\"{}\">{text}</f>", r.a1());
            }
            _ => {
                let _ = write!(s, "<f>{text}</f>");
            }
        }
        match &value {
            Value::Number(n) => {
                let _ = write!(s, "<v>{}</v>", num(*n));
            }
            Value::Text(t) => {
                let _ = write!(s, "<v>{}</v>", esc(&encode_xstring(t)));
            }
            Value::Bool(b) => {
                let _ = write!(s, "<v>{}</v>", *b as u8);
            }
            Value::Error(e) => {
                let _ = write!(s, "<v>{}</v>", e.as_str());
            }
            _ => out.needs_calc = true,
        }
        s.push_str("</c>");
        return;
    }
    match &value {
        Value::Empty | Value::Array(_) => s.push_str("/>"),
        Value::Number(n) => {
            let _ = write!(s, "><v>{}</v></c>", num(*n));
        }
        Value::Text(t) => {
            let rich = cell.filter(|x| ov.is_none() && extra.is_none() && x.formula.is_none()).and_then(|x| x.rich.as_ref());
            let i = out.strings.index_rich(t, rich);
            let _ = write!(s, " t=\"s\"><v>{i}</v></c>");
        }
        Value::Bool(b) => {
            let _ = write!(s, " t=\"b\"><v>{}</v></c>", *b as u8);
        }
        Value::Error(e) => {
            let _ = write!(s, " t=\"e\"><v>{}</v></c>", e.as_str());
        }
    }
}

fn cfvo_xml(v: &CfValueKind, names: Names) -> String {
    match v {
        CfValueKind::Min => "<cfvo type=\"min\"/>".into(),
        CfValueKind::Max => "<cfvo type=\"max\"/>".into(),
        CfValueKind::Number(n) => format!("<cfvo type=\"num\" val=\"{}\"/>", num(*n)),
        CfValueKind::Percent(n) => format!("<cfvo type=\"percent\" val=\"{}\"/>", num(*n)),
        CfValueKind::Percentile(n) => format!("<cfvo type=\"percentile\" val=\"{}\"/>", num(*n)),
        CfValueKind::Formula(f) => format!("<cfvo type=\"formula\" val=\"{}\"/>", esc_attr(&text_to_file(f, names))),
    }
}

fn quote(t: &str) -> String {
    format!("\"{}\"", t.replace('"', "\"\""))
}

fn cf_rule_xml(cf: &CondFormat, priority: u32, names: Names, out: &mut Out) -> String {
    let tl = cf.ranges.first().map(|r| r.start.a1()).unwrap_or_else(|| "A1".into());
    let stop = if cf.stop_if_true { " stopIfTrue=\"1\"" } else { "" };
    let mut dxf = |st: &Style| out.dxf(st);
    let f = |x: &str| format!("<formula>{}</formula>", esc(&text_to_file(x, names)));
    let simple = |ty: &str, st: &Style, extra: &str, body: String, dxf: &mut dyn FnMut(&Style) -> u32| {
        format!("<cfRule type=\"{ty}\" dxfId=\"{}\" priority=\"{priority}\"{stop}{extra}>{body}</cfRule>", dxf(st))
    };
    match &cf.rule {
        CfRule::CellIs { op, a, b, style } => {
            let mut body = f(a);
            if let Some(b) = b {
                body.push_str(&f(b));
            }
            simple("cellIs", style, &format!(" operator=\"{}\"", cf_op_name(*op)), body, &mut dxf)
        }
        CfRule::Expression { formula, style } => simple("expression", style, "", f(formula), &mut dxf),
        CfRule::ContainsText { text, style } => simple(
            "containsText",
            style,
            &format!(" operator=\"containsText\" text=\"{}\"", esc_attr(text)),
            f(&format!("NOT(ISERROR(SEARCH({},{tl})))", quote(text))),
            &mut dxf,
        ),
        CfRule::NotContainsText { text, style } => simple(
            "notContainsText",
            style,
            &format!(" operator=\"notContains\" text=\"{}\"", esc_attr(text)),
            f(&format!("ISERROR(SEARCH({},{tl}))", quote(text))),
            &mut dxf,
        ),
        CfRule::BeginsWith { text, style } => simple(
            "beginsWith",
            style,
            &format!(" operator=\"beginsWith\" text=\"{}\"", esc_attr(text)),
            f(&format!("LEFT({tl},LEN({0}))={0}", quote(text))),
            &mut dxf,
        ),
        CfRule::EndsWith { text, style } => simple(
            "endsWith",
            style,
            &format!(" operator=\"endsWith\" text=\"{}\"", esc_attr(text)),
            f(&format!("RIGHT({tl},LEN({0}))={0}", quote(text))),
            &mut dxf,
        ),
        CfRule::Blanks { style } => simple("containsBlanks", style, "", f(&format!("LEN(TRIM({tl}))=0")), &mut dxf),
        CfRule::NoBlanks { style } => simple("notContainsBlanks", style, "", f(&format!("LEN(TRIM({tl}))>0")), &mut dxf),
        CfRule::Errors { style } => simple("containsErrors", style, "", f(&format!("ISERROR({tl})")), &mut dxf),
        CfRule::NoErrors { style } => simple("notContainsErrors", style, "", f(&format!("NOT(ISERROR({tl}))")), &mut dxf),
        CfRule::Duplicate { style } => simple("duplicateValues", style, "", String::new(), &mut dxf),
        CfRule::Unique { style } => simple("uniqueValues", style, "", String::new(), &mut dxf),
        CfRule::Top10 { bottom, percent, count, style } => {
            // The file's `rank` is a whole count, or with `percent` a whole percent (1 to 100).
            let rank = if *percent { (count * 100.0).round() } else { count.round() }.clamp(0.0, f64::from(u32::MAX)) as u32;
            let extra = format!("{}{} rank=\"{}\"", if *percent { " percent=\"1\"" } else { "" }, if *bottom { " bottom=\"1\"" } else { "" }, rank);
            simple("top10", style, &extra, String::new(), &mut dxf)
        }
        CfRule::AboveAverage { below, equal, std_dev, style } => {
            let mut extra = String::new();
            if *below {
                extra.push_str(" aboveAverage=\"0\"");
            }
            if *equal {
                extra.push_str(" equalAverage=\"1\"");
            }
            if *std_dev > 0 {
                let _ = write!(extra, " stdDev=\"{std_dev}\"");
            }
            simple("aboveAverage", style, &extra, String::new(), &mut dxf)
        }
        CfRule::TimePeriod { period, style } => {
            let d = format!("FLOOR({tl},1)");
            let body = match period.as_str() {
                "yesterday" => format!("{d}=TODAY()-1"),
                "tomorrow" => format!("{d}=TODAY()+1"),
                "last7Days" => format!("AND(TODAY()-{d}<=6,{d}<=TODAY())"),
                "thisMonth" => format!("AND(MONTH({tl})=MONTH(TODAY()),YEAR({tl})=YEAR(TODAY()))"),
                "lastMonth" => format!("AND(MONTH({tl})=MONTH(EDATE(TODAY(),0-1)),YEAR({tl})=YEAR(EDATE(TODAY(),0-1)))"),
                "nextMonth" => format!("AND(MONTH({tl})=MONTH(EDATE(TODAY(),0+1)),YEAR({tl})=YEAR(EDATE(TODAY(),0+1)))"),
                "thisWeek" => format!("AND(TODAY()-ROUNDDOWN({tl},0)<=WEEKDAY(TODAY())-1,ROUNDDOWN({tl},0)-TODAY()<=7-WEEKDAY(TODAY()))"),
                "lastWeek" => format!("AND(TODAY()-ROUNDDOWN({tl},0)>=(WEEKDAY(TODAY())),TODAY()-ROUNDDOWN({tl},0)<(WEEKDAY(TODAY())+7))"),
                "nextWeek" => format!("AND(ROUNDDOWN({tl},0)-TODAY()>(7-WEEKDAY(TODAY())),ROUNDDOWN({tl},0)-TODAY()<(15-WEEKDAY(TODAY())))"),
                _ => format!("{d}=TODAY()"),
            };
            simple("timePeriod", style, &format!(" timePeriod=\"{}\"", esc_attr(period)), f(&body), &mut dxf)
        }
        CfRule::ColorScale { stops } => {
            let mut b = String::from("<colorScale>");
            for (v, _) in stops {
                b.push_str(&cfvo_xml(v, names));
            }
            for (_, c) in stops {
                let _ = write!(b, "<color {}/>", color_attrs(c));
            }
            b.push_str("</colorScale>");
            format!("<cfRule type=\"colorScale\" priority=\"{priority}\"{stop}>{b}</cfRule>")
        }
        CfRule::DataBar { min, max, color, show_value, .. } => format!(
            "<cfRule type=\"dataBar\" priority=\"{priority}\"{stop}><dataBar{}>{}{}<color {}/></dataBar></cfRule>",
            if *show_value { "" } else { " showValue=\"0\"" },
            cfvo_xml(min, names),
            cfvo_xml(max, names),
            if *color == Color::Auto { "rgb=\"FF638EC6\"".to_string() } else { color_attrs(color) }
        ),
        CfRule::IconSet { set, thresholds, reverse, show_value } => {
            let mut b = format!("<iconSet iconSet=\"{}\"", esc_attr(set));
            if *reverse {
                b.push_str(" reverse=\"1\"");
            }
            if !*show_value {
                b.push_str(" showValue=\"0\"");
            }
            b.push('>');
            for t in thresholds {
                b.push_str(&cfvo_xml(t, names));
            }
            b.push_str("</iconSet>");
            format!("<cfRule type=\"iconSet\" priority=\"{priority}\"{stop}>{b}</cfRule>")
        }
    }
}

fn validation_formula(f: &str, names: Names) -> String {
    let f = f.trim();
    if f.starts_with('"') {
        return esc(f);
    }
    esc(&text_to_file(f.strip_prefix('=').unwrap_or(f), names))
}

fn validation_xml(v: &Validation, names: Names) -> String {
    let ty = match v.kind {
        ValidationKind::Any => "none",
        ValidationKind::Whole => "whole",
        ValidationKind::Decimal => "decimal",
        ValidationKind::List => "list",
        ValidationKind::Date => "date",
        ValidationKind::Time => "time",
        ValidationKind::TextLength => "textLength",
        ValidationKind::Custom => "custom",
    };
    let mut s = format!("<dataValidation type=\"{ty}\"");
    match v.error_style {
        ErrorStyle::Stop => {}
        ErrorStyle::Warning => s.push_str(" errorStyle=\"warning\""),
        ErrorStyle::Information => s.push_str(" errorStyle=\"information\""),
    }
    if v.op != CfOperator::Between && !matches!(v.kind, ValidationKind::List | ValidationKind::Custom | ValidationKind::Any) {
        let _ = write!(s, " operator=\"{}\"", cf_op_name(v.op));
    }
    if v.allow_blank {
        s.push_str(" allowBlank=\"1\"");
    }
    if !v.in_cell_dropdown {
        s.push_str(" showDropDown=\"1\"");
    }
    if v.show_input {
        s.push_str(" showInputMessage=\"1\"");
    }
    if v.show_error {
        s.push_str(" showErrorMessage=\"1\"");
    }
    for (a, t) in [("errorTitle", &v.error_title), ("error", &v.error_message), ("promptTitle", &v.input_title), ("prompt", &v.input_message)] {
        if !t.is_empty() {
            let _ = write!(s, " {a}=\"{}\"", esc_attr(t));
        }
    }
    let _ = write!(s, " sqref=\"{}\">", sqref(&v.ranges));
    if !v.f1.is_empty() {
        let _ = write!(s, "<formula1>{}</formula1>", validation_formula(&v.f1, names));
    }
    if let Some(f2) = v.f2.as_ref().filter(|f| !f.is_empty()) {
        let _ = write!(s, "<formula2>{}</formula2>", validation_formula(f2, names));
    }
    s.push_str("</dataValidation>");
    s
}

/// The value of a custom filter: a file says that a text begins with, ends with or contains `value` by
/// the wildcards about it.
fn filter_value<'a>(op: &str, value: &'a str) -> Cow<'a, str> {
    let literal = || value.replace('~', "~~").replace('*', "~*").replace('?', "~?");
    match op.trim() {
        "beginsWith" => format!("{}*", literal()).into(),
        "endsWith" => format!("*{}", literal()).into(),
        "contains" | "notContains" => format!("*{}*", literal()).into(),
        _ => value.into(),
    }
}

fn filter_operator(op: &str) -> &'static str {
    match op.trim() {
        "<" => " operator=\"lessThan\"",
        "<=" => " operator=\"lessThanOrEqual\"",
        "<>" | "notContains" => " operator=\"notEqual\"",
        ">=" => " operator=\"greaterThanOrEqual\"",
        ">" => " operator=\"greaterThan\"",
        _ => "",
    }
}

/// What a filter's column shows: `values` by their text, `dates` by year, month, day or time, `blanks`.
fn values_xml(s: &mut String, values: &[String], dates: &[DateSpan], blanks: bool) {
    let _ = write!(s, "<filters{}>", if blanks { " blank=\"1\"" } else { "" });
    for v in values {
        let _ = write!(s, "<filter val=\"{}\"/>", esc_attr(v));
    }
    for span in dates {
        s.push_str("<dateGroupItem");
        for (part, name) in span.parts().iter().zip(DATE_PARTS) {
            let _ = write!(s, " {name}=\"{part}\"");
        }
        let last = DATE_PARTS.get(span.parts().len() - 1).copied().unwrap_or_default();
        let _ = write!(s, " dateTimeGrouping=\"{last}\"/>");
    }
    s.push_str("</filters>");
}

fn autofilter_xml(af: &AutoFilter, out: &mut Out) -> String {
    let mut s = format!("<autoFilter ref=\"{}\"", af.range.a1());
    let mut declared: Vec<&str> = Vec::new();
    for a in &af.extra {
        let Some((prefix, _)) = a.name.split_once(':') else { continue };
        if !declared.contains(&prefix) {
            declared.push(prefix);
            let _ = write!(s, " xmlns:{prefix}=\"{}\"", esc_attr(&a.ns));
        }
        let _ = write!(s, " {}=\"{}\"", a.name, esc_attr(&a.value));
    }
    if af.criteria.is_empty() {
        s.push_str("/>");
        return s;
    }
    s.push('>');
    for (col, c) in &af.criteria {
        if crate::converted::shows_dates_too(c) {
            let header = CellRef::new(af.range.start.row, af.range.start.col.saturating_add(*col));
            crate::converted::cell(Conversion::DateText, header, format!("{c:?}"));
        }
        let _ = write!(s, "<filterColumn colId=\"{col}\">");
        match c {
            FilterCriterion::Values { values, blanks } => values_xml(&mut s, values, &[], *blanks),
            FilterCriterion::Dates { dates, values, blanks } => values_xml(&mut s, values, dates, *blanks),
            FilterCriterion::TimePeriod(period) => {
                let name = PERIODS.iter().find(|(_, one)| one == period).map(|(name, _)| *name).unwrap_or_default();
                let _ = write!(s, "<dynamicFilter type=\"{name}\"/>");
            }
            FilterCriterion::Custom { a, b, and } => {
                let _ = write!(s, "<customFilters{}>", if *and { " and=\"1\"" } else { "" });
                for (op, v) in std::iter::once(a).chain(b.iter()) {
                    let _ = write!(s, "<customFilter{} val=\"{}\"/>", filter_operator(op), esc_attr(&filter_value(op, v)));
                }
                s.push_str("</customFilters>");
            }
            FilterCriterion::Top10 { bottom, percent, count } => {
                // The file's `val` is a count, or with `percent` a percent (1 to 100).
                // Rounded to nine places, so 0.07 is written 7 and not 7.000000000000001.
                let count = if *percent { (count * 100.0 * 1e9).round() / 1e9 } else { *count };
                let _ =
                    write!(s, "<top10{}{} val=\"{count}\"/>", if *bottom { " top=\"0\"" } else { "" }, if *percent { " percent=\"1\"" } else { "" });
            }
            FilterCriterion::AboveAverage(above) => {
                let _ = write!(s, "<dynamicFilter type=\"{}\"/>", if *above { "aboveAverage" } else { "belowAverage" });
            }
            FilterCriterion::FillColor(c) => {
                let st = Style { fill: kition_sheet_model::Fill::solid(*c), ..Default::default() };
                let _ = write!(s, "<colorFilter dxfId=\"{}\"/>", out.dxf(&st));
            }
            FilterCriterion::FontColor(c) => {
                let mut st = Style::default();
                st.font.color = *c;
                let _ = write!(s, "<colorFilter dxfId=\"{}\" cellColor=\"0\"/>", out.dxf(&st));
            }
        }
        s.push_str("</filterColumn>");
    }
    s.push_str("</autoFilter>");
    s
}

fn table_xml(t: &Table, cols: &[String], name: &str, id: u32, names: Names, column_formula: &dyn Fn(usize, &str) -> String, out: &mut Out) -> String {
    let mut s =
        format!("{XML_DECL}<table xmlns=\"{NS_MAIN}\" id=\"{id}\" name=\"{0}\" displayName=\"{0}\" ref=\"{1}\"", esc_attr(name), t.range.a1());
    if !t.header_row {
        s.push_str(" headerRowCount=\"0\"");
    }
    if t.totals_row {
        s.push_str(" totalsRowCount=\"1\"");
    } else {
        s.push_str(" totalsRowShown=\"0\"");
    }
    s.push('>');
    if t.header_row && t.filter_button {
        let end_row = if t.totals_row { t.range.end.row.saturating_sub(1).max(t.range.start.row) } else { t.range.end.row };
        let r = RangeRef::new(t.range.start, CellRef::new(end_row, t.range.end.col));
        // The table's own filter criteria (its header's buttons), as a sheet filter writes them.
        s.push_str(&autofilter_xml(&AutoFilter { range: r, criteria: t.criteria.clone(), extra: vec![] }, out));
    }
    let _ = write!(s, "<tableColumns count=\"{}\">", cols.len());
    for (i, name) in cols.iter().enumerate() {
        let col = t.columns.get(i);
        let _ = write!(s, "<tableColumn id=\"{}\" name=\"{}\"", i + 1, esc_attr(&encode_xstring(name)));
        let totals = col.map(|c| c.totals).unwrap_or_default();
        if t.totals_row {
            let f = match totals {
                TotalsFn::None => None,
                TotalsFn::Average => Some("average"),
                TotalsFn::Count => Some("count"),
                TotalsFn::CountNums => Some("countNums"),
                TotalsFn::Max => Some("max"),
                TotalsFn::Min => Some("min"),
                TotalsFn::Sum => Some("sum"),
                TotalsFn::StdDev => Some("stdDev"),
                TotalsFn::Var => Some("var"),
                TotalsFn::Custom => Some("custom"),
            };
            if let Some(f) = f {
                let _ = write!(s, " totalsRowFunction=\"{f}\"");
            } else if let Some(l) = col.and_then(|c| c.totals_label.as_ref()) {
                let _ = write!(s, " totalsRowLabel=\"{}\"", esc_attr(l));
            }
        }
        let calc = col.and_then(|c| c.formula.as_ref()).filter(|f| !f.is_empty());
        let custom = if t.totals_row && totals == TotalsFn::Custom { col.and_then(|c| c.totals_label.as_ref()) } else { None };
        if calc.is_none() && custom.is_none() {
            s.push_str("/>");
            continue;
        }
        s.push('>');
        if let Some(f) = calc {
            let _ = write!(s, "<calculatedColumnFormula>{}</calculatedColumnFormula>", esc(&column_formula(i, f)));
        }
        if let Some(f) = custom {
            let _ = write!(s, "<totalsRowFormula>{}</totalsRowFormula>", esc(&text_to_file(f, names)));
        }
        s.push_str("</tableColumn>");
    }
    s.push_str("</tableColumns>");
    // A table with no style (Clear in the gallery) names none.
    let name = if t.style.is_empty() { String::new() } else { format!(" name=\"{}\"", esc_attr(&t.style)) };
    let _ = write!(
        s,
        "<tableStyleInfo{} showFirstColumn=\"{}\" showLastColumn=\"{}\" showRowStripes=\"{}\" showColumnStripes=\"{}\"/></table>",
        name, t.first_col as u8, t.last_col as u8, t.banded_rows as u8, t.banded_cols as u8
    );
    s
}

/// The comments part: notes as they are, and for each threaded comment the placeholder readers
/// without threaded comments show (its text, then its replies), whose author names the thread
/// (`tc=<id>`) and whose `xr:uid` is the thread's id. A note's `xr:uid` is written when the file
/// gave it one.
fn comments_xml(sheet: &Sheet, n: u32) -> String {
    let thread = |cell: &CellRef, c: &kition_sheet_model::Comment| crate::threaded::thread_id_of(c, n, *cell);
    let author_of = |cell: &CellRef, c: &kition_sheet_model::Comment| if c.threaded { format!("tc={}", thread(cell, c)) } else { c.author.clone() };
    let mut authors: Vec<String> = vec![];
    for (cell, c) in &sheet.comments {
        let author = author_of(cell, c);
        if !authors.contains(&author) {
            authors.push(author);
        }
    }
    let uid = |cell: &CellRef, c: &kition_sheet_model::Comment| if c.threaded { thread(cell, c) } else { c.info.id.clone() };
    let mut s = format!("{XML_DECL}<comments xmlns=\"{NS_MAIN}\"");
    if sheet.comments.iter().any(|(cell, c)| !uid(cell, c).is_empty()) {
        s.push_str(" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" mc:Ignorable=\"xr\" xmlns:xr=\"http://schemas.microsoft.com/office/spreadsheetml/2014/revision\"");
    }
    s.push_str("><authors>");
    for a in &authors {
        let _ = write!(s, "<author>{}</author>", esc(a));
    }
    s.push_str("</authors><commentList>");
    for (cell, c) in &sheet.comments {
        let author = author_of(cell, c);
        let aid = authors.iter().position(|a| *a == author).unwrap_or(0);
        let _ = write!(s, "<comment ref=\"{}\" authorId=\"{aid}\" shapeId=\"0\"", cell.a1());
        let uid = uid(cell, c);
        if !uid.is_empty() {
            let _ = write!(s, " xr:uid=\"{}\"", esc_attr(&uid));
        }
        s.push_str("><text>");
        if c.threaded {
            crate::rich::write_item(&mut s, &placeholder(c), None);
        } else {
            // The note's runs when they still end in its text (the writer's name line before it).
            match c.rich.as_ref().filter(|r| r.text().ends_with(c.text.as_str())) {
                Some(rich) => crate::rich::write_item(&mut s, &rich.text(), Some(rich)),
                None => crate::rich::write_item(&mut s, &c.text, None),
            }
        }
        s.push_str("</text></comment>");
    }
    s.push_str("</commentList></comments>");
    s
}

/// The text a thread's placeholder holds: the notice that it is a threaded comment, then its
/// comment and replies.
fn placeholder(c: &kition_sheet_model::Comment) -> String {
    let mut text = format!("{PLACEHOLDER}\nComment:\n    {}", c.text);
    for (_, reply) in &c.replies {
        let _ = write!(text, "\nReply:\n    {reply}");
    }
    text
}

/// The notice a thread's placeholder starts with, for readers without threaded comments.
const PLACEHOLDER: &str = "[Threaded comment]\n\nYour version of Excel allows you to read this threaded comment; however, any edits to it will get removed if the file is opened in a newer version of Excel. Learn more: https://go.microsoft.com/fwlink/?linkid=870924\n";

/// Legacy VML shapes readers use to display notes, and the form controls' shapes as the file had
/// them. Notes take a block of 1024 shape ids the controls do not use; each note's box is the one
/// the file gave it, moved with its cell, or the default box beside the cell.
fn vml_xml(sheet: &Sheet, n: u32) -> String {
    let (control_types, control_shapes, mut blocks) = crate::controls::vml_parts(&sheet.form_controls);
    let mut note_block = n.max(1);
    while blocks.contains(&note_block) {
        note_block += 1;
    }
    if !sheet.comments.is_empty() {
        blocks.push(note_block);
    }
    blocks.sort_unstable();
    let idmap: Vec<String> = blocks.iter().map(u32::to_string).collect();
    let mut s = format!(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{}\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>",
        idmap.join(",")
    );
    s.push_str(&control_types.replace("<v:shapetype id=\"_x0000_t202\"", "<v:shapetype id=\"_x0000_t202-kept\""));
    for (i, (cell, c)) in sheet.comments.iter().enumerate() {
        let id = u64::from(note_block) * 1024 + 1 + i as u64;
        let vis = if c.hidden { "hidden" } else { "visible" };
        let (rel, style, fill, stroke) = match &c.shape {
            Some(shape) => (shape.anchor, shape.style.as_str(), shape.fill.as_str(), shape.stroke.as_str()),
            None => (NoteShape::ANCHOR, NoteShape::STYLE, NoteShape::FILL, ""),
        };
        // The border's colour only when the file gave one (else VML's default).
        let stroke = if stroke.is_empty() { String::new() } else { format!(" strokecolor=\"{}\"", esc_attr(stroke)) };
        // Columns and rows from the cell's; offsets as they are.
        let anchor: Vec<String> = rel
            .iter()
            .enumerate()
            .map(|(k, v)| match k {
                0 | 4 => (i64::from(cell.col) + v).max(0),
                2 | 6 => (i64::from(cell.row) + v).max(0),
                _ => *v,
            })
            .map(|v| v.to_string())
            .collect();
        let _ = write!(
            s,
            "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t202\" style=\"{};z-index:{};visibility:{vis}\" fillcolor=\"{}\"{stroke} o:insetmode=\"auto\"><v:fill color2=\"{}\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{}</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{}</x:Row><x:Column>{}</x:Column>{}</x:ClientData></v:shape>",
            esc_attr(style),
            i + 1,
            esc_attr(fill),
            esc_attr(fill),
            anchor.join(", "),
            cell.row,
            cell.col,
            if c.hidden { "" } else { "<x:Visible/>" }
        );
    }
    s.push_str(&control_shapes);
    s.push_str("</xml>");
    s
}

/// The gridline colour a workbook file keeps for `rgb` (0xRRGGBB): gridlines take one of the legacy
/// palette's colours there, the nearest.
pub fn gridline_color(rgb: u32) -> u32 {
    crate::tables::INDEXED.get(nearest_indexed(rgb)).copied().unwrap_or(rgb)
}

/// The index (8 to 63) of the legacy palette colour nearest `rgb` (0xRRGGBB).
fn nearest_indexed(rgb: u32) -> usize {
    let parts = |c: u32| [(c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF].map(i64::from);
    let want = parts(rgb);
    (8..crate::tables::INDEXED.len())
        .min_by_key(|i| {
            let have = parts(crate::tables::INDEXED.get(*i).copied().unwrap_or_default());
            (0..3).map(|k| (have[k] - want[k]).pow(2)).sum::<i64>()
        })
        .unwrap_or(8)
}
