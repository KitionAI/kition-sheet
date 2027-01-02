//! Printing: Page Setup, pagination and PDF output (File › Print, File › Export › PDF).
//!
//! Sheets are paginated "down, then over" by default: the print area (or the used
//! range plus drawing objects and the columns text runs on into) is split into bands of rows and columns that fit the printable
//! area at the page scale, honouring manual breaks, repeated title rows/columns, headings, Fit
//! To and centring. Each page is drawn into a PDF with `kition-sheet-pdf`: fills, gridlines,
//! borders, formatted text (fonts mapped to the standard 14 PDF fonts), merged cells, wrapping,
//! overflow into empty neighbours, conditional formats, table styles, charts, images, shapes and
//! sparklines. Headers and footers support `&L`/`&C`/`&R` sections and the `&P &N &D &T &A &F &Z`
//! codes.

use std::collections::BTreeMap;

use kition_sheet_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef, Value};
use kition_sheet_formula::adjust::Axis;
use kition_sheet_formula::{BinOp, Expr, RefKind, Reference, SheetSel};
use kition_sheet_model::*;
use kition_sheet_pdf::{Font, Page, PdfDoc, Rgb, TextFont};
use serde_json::{Value as Json, json};

use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            noundo "file.print",
            "Print…",
            ["File"],
            Some("Cmd+P"),
            "{path?, pages?: \"1-3,5\" (sheets by position; the active sheet by default), cells?: \"A1:F40\" (active sheet), fitToPage?: bool} → {pages, bytes, base64} — the PDF the UI hands to the system print dialog",
            has_doc,
            print
        ),
        cmd!(
            query "file.printPreview",
            "Print Preview",
            ["File"],
            None,
            "{page? (1-based), pages?: \"1-3,5\" (sheets by position; the active sheet by default), cells?, fitToPage?} → {pages, pageList: [{page, sheet, range, rows, columns, scale, paper, orientation, width, height}]}",
            has_doc,
            print_preview
        ),
        cmd!(
            "page.pageSetup",
            "Page Setup…",
            ["Page Layout", "Page Setup"],
            None,
            "{sheet?, orientation?: portrait|landscape, paper?: a4|letter|legal|a3|a5|b4|b5|tabloid|ledger|executive, margins?: {left?, top?, right?, bottom?} (points, 72 to the inch), headerDistance?, footerDistance? (points from the page's edge), scale?: 0.1..4 (a fraction, 1 is 100%), fitTo?: {width, height} (pages; 0: as many as it takes) or null (print at scale), centerHorizontally?, centerVertically?, gridlines?, headings?, header?: \"&L&A&RPage &P of &N\", footer?, printArea?: \"A1:F50\" (\"\" clears), titleRows?: {first: 1, last: 2} (row numbers; null clears), titleColumns?: {first: \"A\", last: \"B\"} (null clears), rowBreaks?: [46, 91] (rows a page starts at), columnBreaks?: [\"K\"]} (the settings as sheet_query reads them, ranges and lines in A1) → the sheet's print settings, the other blocks of a print area of several in otherPrintAreas",
            has_doc,
            page_setup
        ),
    ]
}

/// Sheet geometry is in pixels at 96 dpi; PDF units are points.
const PX_TO_PT: f32 = 0.75;
/// Most pages one export produces.
pub const MAX_PAGES: usize = 2000;
/// Cells in a page block above which only stored cells are visited (not every grid position).
const DENSE_BLOCK: u64 = 60_000;

// ---------------------------------------------------------------- paper

/// Paper size in points (portrait) for a paper name; unknown names fall back to Letter.
pub fn paper_size(name: &str) -> (f32, f32) {
    known_paper(name).unwrap_or((612.0, 792.0))
}

fn known_paper(name: &str) -> Option<(f32, f32)> {
    let n = name.trim().to_ascii_lowercase().replace([' ', '-', '_'], "");
    Some(match n.as_str() {
        "letter" | "usletter" => (612.0, 792.0),
        "legal" | "uslegal" => (612.0, 1008.0),
        "a4" => (595.28, 841.89),
        "a3" => (841.89, 1190.55),
        "a5" => (419.53, 595.28),
        "tabloid" | "11x17" => (792.0, 1224.0),
        "ledger" => (1224.0, 792.0),
        "executive" => (522.0, 756.0),
        "b5" => (498.9, 708.66),
        "b4" => (708.66, 1000.63),
        _ => return None,
    })
}

// ---------------------------------------------------------------- layout

/// The pagination of one sheet.
#[derive(Clone, Debug)]
pub struct SheetLayout {
    pub sheet: usize,
    pub settings: PrintSettings,
    pub page_w: f32,
    pub page_h: f32,
    /// Left, right, top, bottom, header, footer margins in points.
    pub margins: [f32; 6],
    pub scale: f32,
    pub area: RangeRef,
    pub row_bands: Vec<(u32, u32)>,
    pub col_bands: Vec<(u32, u32)>,
    /// Pages in print order: (row band, column band).
    pub pages: Vec<(usize, usize)>,
    pub title_rows: Option<(u32, u32)>,
    pub title_cols: Option<(u32, u32)>,
    /// Heading sizes in sheet pixels (0 when headings are off).
    pub heading_w: f32,
    pub heading_h: f32,
}

impl SheetLayout {
    fn k(&self) -> f32 {
        PX_TO_PT * self.scale
    }
    fn avail(&self) -> (f32, f32) {
        let [l, r, t, b, ..] = self.margins;
        ((self.page_w - l - r).max(36.0), (self.page_h - t - b).max(36.0))
    }
}

/// Options shared by the print commands.
#[derive(Clone, Debug, Default)]
pub struct PrintOptions {
    /// The sheets to print, by index (`pages`); `None`: the active sheet.
    pub sheets: Option<Vec<usize>>,
    /// The cells to print (`cells`) instead of a sheet's print range, and the sheet they are on.
    pub cells: Option<(usize, RangeRef)>,
    pub fit_to_page: Option<bool>,
}

impl PrintOptions {
    pub(super) fn from_params(wb: &Workbook, p: &Json, cmd: &str) -> Result<PrintOptions> {
        let mut sheets = match str_param(p, "pages").map(str::trim).filter(|r| !r.is_empty()) {
            Some(pages) => Some(sheet_pages(wb, pages).map_err(|msg| bad(cmd, msg))?),
            None => None,
        };
        let cells = match str_param(p, "cells").map(str::trim).filter(|r| !r.is_empty()) {
            Some(r) => {
                let (name, body) = split_sheet(r);
                let range = RangeRef::parse(body).ok_or_else(|| bad(cmd, format!("not a range: `{r}`")))?;
                // The sheet the cells name (`Data!A1:F40`), else the one sheet chosen, else the active one.
                let sheet = match name {
                    Some(name) => {
                        let sheet = wb.sheet_index(&name).ok_or_else(|| bad(cmd, format!("no sheet named `{name}`")))?;
                        if sheets.as_ref().is_some_and(|chosen| !chosen.contains(&sheet)) {
                            return Err(bad(cmd, format!("`cells` are the sheet `{name}`'s, which is not one of those to print")));
                        }
                        sheets.get_or_insert_with(|| vec![sheet]);
                        sheet
                    }
                    None => match sheets.as_deref() {
                        Some([one]) => *one,
                        _ => wb.active_sheet,
                    },
                };
                Some((sheet, range))
            }
            None => None,
        };
        Ok(PrintOptions { sheets, cells, fit_to_page: bool_param(p, "fitToPage") })
    }
}

/// The sheets a `pages` range names (`1-3,5`: sheets by their position, from 1), in order, each
/// once; an error names what is wrong.
pub fn sheet_pages(wb: &Workbook, pages: &str) -> std::result::Result<Vec<usize>, String> {
    let count = wb.sheets.len();
    let mut out: Vec<usize> = Vec::new();
    for part in pages.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let number = |text: &str| text.trim().parse::<usize>().ok().filter(|n| (1..=count).contains(n));
        let (from, to) = match part.split_once('-') {
            Some((a, b)) => (number(a), number(b)),
            None => (number(part), number(part)),
        };
        let (Some(from), Some(to)) = (from, to) else {
            return Err(format!("`pages` takes sheet positions from 1 to {count}, such as 1-3,5, not `{part}`"));
        };
        for n in from.min(to)..=from.max(to) {
            if !out.contains(&(n - 1)) {
                out.push(n - 1);
            }
        }
    }
    if out.is_empty() {
        return Err(format!("`pages` names no sheet: `{pages}`"));
    }
    Ok(out)
}

/// The cells an object anchored at `a` lies over.
pub(crate) fn anchored_range(sh: &Sheet, a: &Anchor) -> RangeRef {
    cells_to(sh, a.cell, anchor_rect(sh, a))
}

/// The cells a picture anchored at `a` lies over, as far as it shows.
pub(crate) fn picture_range(sh: &Sheet, a: &Anchor) -> RangeRef {
    cells_to(sh, a.cell, sh.shown_box(a))
}

fn cells_to(sh: &Sheet, first: CellRef, (x, y, width, height): (f64, f64, f64, f64)) -> RangeRef {
    RangeRef::new(first, CellRef::new(sh.row_at(y + height), sh.col_at(x + width)))
}

/// The blocks of the print area of a sheet; of one given by a formula, those that it gives now.
pub fn print_areas_of(wb: &Workbook, si: usize) -> Vec<RangeRef> {
    match wb.sheet(si) {
        Some(sheet) if sheet.print.print_area.is_some() => sheet.print.print_areas(),
        Some(_) => blocks_given(wb, si, DefinedName::is_print_area),
        None => Vec::new(),
    }
}

/// The first block of the print area of a sheet.
pub fn print_area_of(wb: &Workbook, si: usize) -> Option<RangeRef> {
    print_areas_of(wb, si).first().copied()
}

/// The blocks of the sheet `si` that the formula of its hidden name `which` gives now.
fn blocks_given(wb: &Workbook, si: usize, which: fn(&DefinedName, usize) -> bool) -> Vec<RangeRef> {
    let Some(name) = wb.names.iter().find(|name| which(name, si)) else { return Vec::new() };
    let areas = kition_sheet_calc::evaluate_areas(wb, si, CellRef::default(), &name.formula);
    areas.into_iter().filter(|area| area.sheet == si).map(|area| area.range).collect()
}

/// Prints the sheet `si` in the blocks `areas`, in the place of the formula that gave its print area too.
pub(crate) fn set_print_areas(cx: &mut Ctx, si: usize, areas: impl IntoIterator<Item = RangeRef>) -> Result<()> {
    cx.sheet_mut(si)?.print.set_print_areas(areas);
    if cx.wb.names.iter().any(|name| name.is_print_area(si)) {
        cx.wb.names.retain(|name| !name.is_print_area(si));
    }
    Ok(())
}

/// The first and the last of the rows, or of the columns, that repeat on every page.
type Titles = Option<(u32, u32)>;

/// The rows and the columns that a sheet repeats on its pages: its own, else those that a formula gives
/// now.
fn print_titles_of(wb: &Workbook, si: usize) -> (Titles, Titles) {
    let own = wb.sheet(si).map(|sheet| (sheet.print.title_rows, sheet.print.title_cols)).unwrap_or_default();
    if own != (None, None) {
        return own;
    }
    let given = blocks_given(wb, si, DefinedName::is_print_titles);
    let rows = given.iter().find(|area| area.is_full_rows() && !area.is_full_cols()).map(|area| (area.start.row, area.end.row));
    let cols = given.iter().find(|area| area.is_full_cols() && !area.is_full_rows()).map(|area| (area.start.col, area.end.col));
    (rows, cols)
}

/// Repeats `rows` and `cols` on the pages of the sheet `si`, in the place of the formula that gave them
/// too; a side left out stays as it is. Those that the formula gives now are the formula's still, and
/// where one side is another now, the formula goes on giving the other one.
pub(crate) fn set_print_titles(cx: &mut Ctx, si: usize, rows: Option<Titles>, cols: Option<Titles>) -> Result<()> {
    let now = print_titles_of(&cx.wb, si);
    let titles = (rows.unwrap_or(now.0), cols.unwrap_or(now.1));
    if titles == now && titles != (None, None) {
        return Ok(());
    }
    let stays = |given: Option<Titles>, now: Titles| given.is_none_or(|given| given.is_some() && given == now);
    let kept = match (stays(rows, now.0), stays(cols, now.1)) {
        (true, false) => titles_beside(&cx.wb, si, Axis::Rows, titles.1)?,
        (false, true) => titles_beside(&cx.wb, si, Axis::Cols, titles.0)?,
        _ => None,
    };
    if let Some(formula) = kept {
        if let Some(name) = cx.wb.names.iter_mut().find(|name| name.is_print_titles(si)) {
            name.formula = formula;
        }
        return Ok(());
    }
    let print = &mut cx.sheet_mut(si)?.print;
    (print.title_rows, print.title_cols) = titles;
    if cx.wb.names.iter().any(|name| name.is_print_titles(si)) {
        cx.wb.names.retain(|name| !name.is_print_titles(si));
    }
    Ok(())
}

/// The formula that goes on giving the repeated rows (columns) of the sheet `si` as its own one does,
/// with `other` for the columns (rows); `None` where they are the same lines whatever the cells hold.
fn titles_beside(wb: &Workbook, si: usize, stays: Axis, other: Titles) -> Result<Option<String>> {
    let Some(name) = wb.names.iter().find(|name| name.is_print_titles(si)) else { return Ok(None) };
    let refused = || {
        let formula = &name.formula;
        bad(
            "page.pageSetup",
            format!(
                "one formula gives the rows and the columns that repeat (={formula}): give both `titleRows` and `titleColumns`, each {{first, last}} or null"
            ),
        )
    };
    let mut parts = Vec::new();
    union_parts(kition_sheet_formula::parse(name.formula.trim_start_matches('=')).map_err(|_| refused())?, &mut parts);
    let mut kept = Vec::new();
    for part in parts {
        let given = kition_sheet_calc::evaluate_areas(wb, si, CellRef::default(), &kition_sheet_formula::print(&part));
        // What gives no lines now may give those of either side later.
        let rows = given.iter().all(|area| area.range.is_full_rows() && !area.range.is_full_cols());
        let cols = given.iter().all(|area| area.range.is_full_cols() && !area.range.is_full_rows());
        match (rows, cols) {
            (true, false) if stays == Axis::Rows => kept.push(part),
            (false, true) if stays == Axis::Cols => kept.push(part),
            (true, false) | (false, true) => {}
            _ => return Err(refused()),
        }
    }
    if kept.iter().all(|part| matches!(part, Expr::Ref(_))) {
        return Ok(None);
    }
    let sheet = SheetSel::Named(wb.sheet(si).map(|sheet| sheet.name.clone()).unwrap_or_default());
    kept.extend(other.map(|(first, last)| {
        let kind = if stays == Axis::Rows { RefKind::Cols(first, true, last, true) } else { RefKind::Rows(first, true, last, true) };
        Expr::Ref(Reference { sheet, kind })
    }));
    let several = kept.len() > 1;
    let all = kept.into_iter().reduce(|all, part| Expr::Binary(BinOp::Union, Box::new(all), Box::new(part)));
    Ok(all.map(|all| kition_sheet_formula::print(&if several { Expr::Paren(Box::new(all)) } else { all })))
}

/// What stands between the commas of `formula`, in brackets or not.
fn union_parts(formula: Expr, parts: &mut Vec<Expr>) {
    match formula {
        Expr::Binary(BinOp::Union, one, other) => {
            union_parts(*one, parts);
            union_parts(*other, parts);
        }
        Expr::Paren(inside) => union_parts(*inside, parts),
        part => parts.push(part),
    }
}

/// The range a sheet prints: its print area, the first block of several, else the used range grown
/// to cover drawing objects. `None` when there is nothing to print.
pub fn print_range(wb: &Workbook, si: usize) -> Option<RangeRef> {
    let sh = wb.sheet(si)?;
    if let Some(a) = print_area_of(wb, si) {
        return Some(trim_full(sh, a));
    }
    let mut r = sh.used_range();
    let mut grow = |ar: RangeRef| r = Some(r.map_or(ar, |u| u.union(&ar)));
    for c in &sh.charts {
        grow(anchored_range(sh, &c.anchor));
    }
    for i in &sh.images {
        grow(picture_range(sh, &i.anchor));
    }
    for s in &sh.shapes {
        grow(anchored_range(sh, &s.anchor));
    }
    for d in &sh.diagrams {
        grow(anchored_range(sh, &d.anchor));
    }
    // Printing starts at the first used cell; keep the used range as is.
    r
}

/// Whole rows/columns are trimmed to the used range.
fn trim_full(sh: &Sheet, r: RangeRef) -> RangeRef {
    if !(r.is_full_cols() || r.is_full_rows()) {
        return r;
    }
    match sh.used_range() {
        Some(u) => r.intersection(&RangeRef::new(CellRef::new(0, 0), u.end)).unwrap_or(RangeRef::cell(r.start)),
        None => RangeRef::cell(r.start),
    }
}

/// Splits `start..=end` into bands whose sizes fit `avail(band_start)`; `breaks` force a new
/// band before a line. Stops after `cap` bands.
fn bands(start: u32, end: u32, size: impl Fn(u32) -> f32, avail: impl Fn(u32) -> f32, breaks: &[u32], cap: usize) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut cur = start;
    let mut used = 0.0f32;
    let mut room = avail(start);
    let mut line = start;
    loop {
        let sz = size(line);
        let manual = line > cur && breaks.binary_search(&line).is_ok();
        if line > cur && (manual || used + sz > room + 0.01) {
            out.push((cur, line - 1));
            if out.len() >= cap {
                return out;
            }
            cur = line;
            used = 0.0;
            room = avail(line);
        }
        used += sz;
        if line >= end {
            break;
        }
        line += 1;
    }
    out.push((cur, end));
    out
}

fn title_span(t: Option<(u32, u32)>, max: u32) -> Option<(u32, u32)> {
    let (a, b) = t?;
    let (a, b) = (a.min(b), a.max(b));
    if a >= max {
        return None;
    }
    // Repeated titles are capped (they must fit on a page anyway).
    Some((a, b.min(max - 1).min(a.saturating_add(499))))
}

/// Paginates one sheet. Cells asked for and a print area print as they are, each block of it on pages
/// of its own, and text is cut at their edge; else the range reaches over the columns text runs on into.
pub fn layout_sheet(wb: &Workbook, si: usize, opts: &PrintOptions, range_override: Option<RangeRef>) -> Vec<SheetLayout> {
    let Some(sh) = wb.sheet(si) else { return Vec::new() };
    let given = range_override.map_or_else(|| print_areas_of(wb, si), |range| vec![range]);
    if !given.is_empty() {
        return given.into_iter().take(MAX_PAGES).map(|area| layout_range(wb, sh, si, opts, trim_full(sh, area))).collect();
    }
    let area = print_range(wb, si).unwrap_or(RangeRef::cell(CellRef::new(0, 0)));
    let [in_grid, on_page] = text_ranges(wb, si, sh, area);
    let lay = layout_range(wb, sh, si, opts, in_grid);
    if on_page == in_grid {
        return vec![lay];
    }
    // The font text is set in here may be wider than the one the grid has for it. Text that ends
    // in its own cell there is shown whole too, unless that takes another page.
    let wider = layout_range(wb, sh, si, opts, on_page);
    vec![if wider.pages.len() <= lay.pages.len() { wider } else { lay }]
}

/// Paginates the cells `area` of a sheet.
fn layout_range(wb: &Workbook, sh: &Sheet, si: usize, opts: &PrintOptions, area: RangeRef) -> SheetLayout {
    let st = sh.print.clone();
    let (mut pw, mut ph) = paper_size(&st.paper);
    if st.orientation == Orientation::Landscape {
        std::mem::swap(&mut pw, &mut ph);
    }
    let inch = |i: usize| st.margins.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.5).clamp(0.0, 20.0) * 72.0;
    let mut margins = [inch(0), inch(1), inch(2), inch(3), inch(4), inch(5)];
    // Keep at least an inch of printable space.
    for (a, b, total) in [(0usize, 1usize, pw), (2, 3, ph)] {
        let sum = margins[a] + margins[b];
        if total - sum < 72.0 {
            let f = ((total - 72.0).max(0.0)) / sum.max(1.0);
            margins[a] *= f;
            margins[b] *= f;
        }
    }
    let titles = print_titles_of(wb, si);
    let title_rows = title_span(titles.0, MAX_ROWS);
    let title_cols = title_span(titles.1, MAX_COLS);
    let digits = format!("{}", area.end.row + 1).len() as f32;
    let (heading_w, heading_h) = if st.headings { (10.0 + 7.0 * digits, sh.default_row_height.clamp(10.0, 60.0)) } else { (0.0, 0.0) };
    let fit = match opts.fit_to_page {
        Some(true) => Some((1u16, 1u16)),
        Some(false) => None,
        None => st.fit_to.filter(|(w, h)| *w > 0 || *h > 0),
    };
    let mut lay = SheetLayout {
        sheet: si,
        settings: st.clone(),
        page_w: pw,
        page_h: ph,
        margins,
        scale: (st.scale.clamp(10, 400) as f32) / 100.0,
        area,
        row_bands: vec![],
        col_bands: vec![],
        pages: vec![],
        title_rows,
        title_cols,
        heading_w,
        heading_h,
    };
    let paginate = |lay: &mut SheetLayout, manual: bool| {
        let k = lay.k();
        let (aw, ah) = lay.avail();
        let (aw, ah) = (aw / k, ah / k);
        let rb: Vec<u32> = if manual { st.row_breaks.clone() } else { vec![] };
        let cb: Vec<u32> = if manual { st.col_breaks.clone() } else { vec![] };
        let (mut rb, mut cb) = (rb, cb);
        rb.sort_unstable();
        cb.sort_unstable();
        let title_h = |start: u32| -> f32 {
            match title_rows {
                Some((a, b)) if a < start => (a..=b.min(start - 1)).map(|r| sh.row_height(r)).sum(),
                _ => 0.0,
            }
        };
        let title_w = |start: u32| -> f32 {
            match title_cols {
                Some((a, b)) if a < start => (a..=b.min(start - 1)).map(|c| sh.col_width(c)).sum(),
                _ => 0.0,
            }
        };
        lay.row_bands = bands(area.start.row, area.end.row, |r| sh.row_height(r), |start| (ah - heading_h - title_h(start)).max(1.0), &rb, MAX_PAGES);
        lay.col_bands = bands(area.start.col, area.end.col, |c| sh.col_width(c), |start| (aw - heading_w - title_w(start)).max(1.0), &cb, MAX_PAGES);
        lay.pages.clear();
        'outer: for ci in 0..lay.col_bands.len() {
            for ri in 0..lay.row_bands.len() {
                if lay.pages.len() >= MAX_PAGES {
                    break 'outer;
                }
                lay.pages.push((ri, ci));
            }
        }
    };
    match fit {
        Some((fw, fh)) => {
            let total_w: f32 = (area.start.col..=area.end.col).map(|c| sh.col_width(c)).sum::<f32>() + heading_w;
            let total_h: f32 = if area.height() > 200_000 {
                f32::INFINITY
            } else {
                (area.start.row..=area.end.row).map(|r| sh.row_height(r)).sum::<f32>() + heading_h
            };
            let (aw, ah) = lay.avail();
            let sw = if fw > 0 { aw * fw as f32 / (total_w * PX_TO_PT).max(1.0) } else { f32::INFINITY };
            let sh_ = if fh > 0 { ah * fh as f32 / (total_h * PX_TO_PT).max(1.0) } else { f32::INFINITY };
            lay.scale = sw.min(sh_).min(1.0).clamp(0.1, 1.0);
            for _ in 0..40 {
                paginate(&mut lay, false);
                let ok_w = fw == 0 || lay.col_bands.len() <= fw as usize;
                let ok_h = fh == 0 || lay.row_bands.len() <= fh as usize;
                if (ok_w && ok_h) || lay.scale <= 0.1 {
                    break;
                }
                lay.scale = (lay.scale * 0.97).max(0.1);
            }
        }
        None => paginate(&mut lay, true),
    }
    lay
}

/// Lays out every sheet a print command covers.
pub fn layouts(wb: &Workbook, opts: &PrintOptions) -> Vec<SheetLayout> {
    let mut out = Vec::new();
    let mut pages = 0usize;
    let several = opts.sheets.as_ref().is_some_and(|list| list.len() > 1);
    let sheets: Vec<usize> = match &opts.sheets {
        Some(list) if several => list.iter().copied().filter(|i| wb.sheet(*i).is_some_and(|s| s.visibility == Visibility::Visible)).collect(),
        Some(list) => list.clone(),
        None => vec![wb.active_sheet],
    };
    for si in sheets {
        if pages >= MAX_PAGES {
            break;
        }
        let ovr = opts.cells.filter(|(sheet, _)| *sheet == si).map(|(_, range)| range);
        if several && ovr.is_none() && wb.sheet(si).is_some() && print_range(wb, si).is_none() {
            continue;
        }
        for mut l in layout_sheet(wb, si, opts, ovr) {
            l.pages.truncate(MAX_PAGES - pages);
            pages += l.pages.len();
            out.push(l);
            if pages >= MAX_PAGES {
                break;
            }
        }
    }
    if out.is_empty() && several {
        out.extend(layout_sheet(wb, wb.active_sheet, opts, None));
    }
    out
}

// ---------------------------------------------------------------- header / footer

/// Values for header/footer codes.
#[derive(Clone, Debug, Default)]
pub struct HfContext {
    pub page: usize,
    pub pages: usize,
    pub sheet: String,
    pub file: String,
    pub path: String,
    pub date: String,
    pub time: String,
}

/// One header/footer section: its text and whether `&B` made it bold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HfSection {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub size: Option<f32>,
}

/// Expands a header/footer string into its left, centre and right sections.
pub fn expand_header_footer(spec: &str, cx: &HfContext) -> [HfSection; 3] {
    let mut out: [HfSection; 3] = Default::default();
    let mut cur = 1usize;
    let chars: Vec<char> = spec.chars().take(10_000).collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c != '&' {
            if let Some(s) = out.get_mut(cur) {
                s.text.push(c);
            }
            i += 1;
            continue;
        }
        let Some(&code) = chars.get(i + 1) else { break };
        i += 2;
        let sec = &mut out[cur.min(2)];
        match code {
            'L' | 'l' => cur = 0,
            'C' | 'c' => cur = 1,
            'R' | 'r' => cur = 2,
            'P' | 'p' => {
                // &P, &P+n, &P-n
                let mut n = cx.page as i64;
                if let Some(&sign) = chars.get(i)
                    && (sign == '+' || sign == '-')
                {
                    let digits: String = chars[i + 1..].iter().take_while(|d| d.is_ascii_digit()).take(6).collect();
                    if let Ok(d) = digits.parse::<i64>() {
                        n = if sign == '+' { n + d } else { n - d };
                        i += 1 + digits.len();
                    }
                }
                sec.text.push_str(&n.to_string());
            }
            'N' | 'n' => sec.text.push_str(&cx.pages.to_string()),
            'D' | 'd' => sec.text.push_str(&cx.date),
            'T' | 't' => sec.text.push_str(&cx.time),
            'A' | 'a' => sec.text.push_str(&cx.sheet),
            'F' | 'f' => sec.text.push_str(&cx.file),
            'Z' | 'z' => sec.text.push_str(&cx.path),
            '&' => sec.text.push('&'),
            'B' | 'b' => sec.bold = !sec.bold,
            'I' | 'i' => sec.italic = !sec.italic,
            '"' => {
                // &"Font,Style": skip the font name; honour Bold/Italic in the style.
                let rest: String = chars[i..].iter().take_while(|c| **c != '"').collect();
                let lower = rest.to_ascii_lowercase();
                if lower.contains("bold") {
                    sec.bold = true;
                }
                if lower.contains("italic") || lower.contains("oblique") {
                    sec.italic = true;
                }
                i += rest.chars().count() + 1;
            }
            d if d.is_ascii_digit() => {
                let digits: String = std::iter::once(d).chain(chars[i..].iter().copied().take_while(|c| c.is_ascii_digit())).take(3).collect();
                i += digits.len() - 1;
                if let Ok(v) = digits.parse::<f32>() {
                    sec.size = Some(v.clamp(1.0, 409.0));
                }
            }
            // Underline, strike, super/subscript, colour, picture: not rendered.
            'K' | 'k' => {
                i = (i + 6).min(chars.len());
            }
            _ => {}
        }
    }
    out
}

// ---------------------------------------------------------------- drawing

fn rgb_of(c: Color, wb: &Workbook) -> Option<Rgb> {
    c.resolve(&wb.theme)
}

fn numfmt_rgb(c: kition_sheet_numfmt::FormatColor) -> Rgb {
    use kition_sheet_numfmt::FormatColor as F;
    match c {
        F::Black | F::Indexed(_) => [0, 0, 0],
        F::Blue => [0, 0, 255],
        F::Cyan => [0, 255, 255],
        F::Green => [0, 128, 0],
        F::Magenta => [255, 0, 255],
        F::Red => [255, 0, 0],
        F::White => [255, 255, 255],
        F::Yellow => [255, 255, 0],
    }
}

fn blend(fg: [u8; 4]) -> Rgb {
    let a = fg[3] as u16;
    let mix = |c: u8| ((c as u16 * a + 255 * (255 - a)) / 255) as u8;
    [mix(fg[0]), mix(fg[1]), mix(fg[2])]
}

/// The effective look of a cell: own style, table style, conditional formats.
struct Look {
    style: Style,
    fill: Option<Rgb>,
    cf: Option<crate::cf::CfLook>,
}

fn cell_look(wb: &Workbook, si: usize, sh: &Sheet, c: CellRef, cf: &mut Option<crate::cf::CfCache>) -> Look {
    let mut style = match sh.table_at(c) {
        Some(t) => crate::tables::table_cell_style(wb, si, t, c),
        None => wb.styles.get(sh.style_id(c)).clone(),
    };
    let cfl = cf.as_mut().and_then(|cache| cache.look(wb, si, c));
    if let Some(st) = cfl.as_ref().and_then(|l| l.style.as_ref()) {
        if st.fill.pattern != PatternType::None {
            style.fill = st.fill;
        }
        if st.font.color != Color::Auto {
            style.font.color = st.font.color;
        }
        style.font.bold |= st.font.bold;
        style.font.italic |= st.font.italic;
        style.font.strike |= st.font.strike;
        if st.font.underline != Underline::None {
            style.font.underline = st.font.underline;
        }
        for (dst, src) in [
            (&mut style.borders.left, st.borders.left),
            (&mut style.borders.right, st.borders.right),
            (&mut style.borders.top, st.borders.top),
            (&mut style.borders.bottom, st.borders.bottom),
        ] {
            if !src.is_none() {
                *dst = src;
            }
        }
    }
    let mut fill = match style.fill.pattern {
        PatternType::None => None,
        PatternType::Solid => rgb_of(style.fill.fg, wb),
        _ => {
            let fg = rgb_of(style.fill.fg, wb).unwrap_or([0, 0, 0]);
            let bg = rgb_of(style.fill.bg, wb).unwrap_or([255, 255, 255]);
            Some([0, 1, 2].map(|i| ((fg[i] as u16 + bg[i] as u16 * 3) / 4) as u8))
        }
    };
    if let Some(rgb) = cfl.as_ref().and_then(|l| l.scale_fill) {
        fill = Some(rgb);
    }
    Look { style, fill, cf: cfl }
}

/// What the text of charts, shapes and diagrams without a font of its own is set in: the theme's
/// body font when the host lends it, else Helvetica.
fn body_font(theme: &kition_sheet_model::Theme, bold: bool) -> TextFont {
    TextFont::named(if bold { Font::HelveticaBold } else { Font::Helvetica }, &theme.minor_font)
}

/// PDF measurement for chart layout, in the theme's body font.
struct PdfMeasure<'a>(&'a kition_sheet_model::Theme);

impl kition_sheet_chart::Measure for PdfMeasure<'_> {
    fn text_width(&self, text: &str, size: f32, bold: bool) -> f32 {
        kition_sheet_pdf::text_width(body_font(self.0, bold), size, text)
    }
}

/// Maps chart-space coordinates to the page.
#[derive(Clone, Copy)]
struct Xf {
    ox: f32,
    oy: f32,
    k: f32,
}

impl Xf {
    fn p(&self, x: f32, y: f32) -> (f32, f32) {
        (self.ox + x * self.k, self.oy + y * self.k)
    }
    fn pts(&self, pts: &[[f32; 2]]) -> Vec<[f32; 2]> {
        pts.iter().map(|q| [self.ox + q[0] * self.k, self.oy + q[1] * self.k]).collect()
    }
}

/// Draws chart primitives onto a page, their text in the body font of `theme`.
fn draw_prims(pg: &mut Page, theme: &kition_sheet_model::Theme, prims: &[kition_sheet_chart::Prim], xf: Xf) {
    use kition_sheet_chart::{HAlign as H, Prim, VAlign as V};
    let k = xf.k;
    for p in prims {
        match p {
            Prim::Rect { x, y, w, h, fill, stroke, .. } => {
                let (px, py) = xf.p(*x, *y);
                if let Some(f) = fill {
                    pg.fill_rect(px, py, w * k, h * k, blend(*f));
                }
                if let Some((c, lw)) = stroke {
                    pg.rect_stroke(px, py, w * k, h * k, (lw * k).max(0.1), blend(*c));
                }
            }
            Prim::Line { pts, color, width, dash } => {
                let d = if *dash { vec![3.0 * k, 2.0 * k] } else { vec![] };
                pg.polyline(&xf.pts(pts), (width * k).max(0.1), blend(*color), &d);
            }
            Prim::Polygon { pts, fill, stroke } => {
                pg.polygon(&xf.pts(pts), Some(blend(*fill)), stroke.map(|(c, w)| (blend(c), (w * k).max(0.1))));
            }
            Prim::Wedge { cx, cy, r_outer, r_inner, a0, a1, fill, stroke } => {
                let span = (a1 - a0).abs().min(std::f32::consts::TAU);
                let n = ((span / (std::f32::consts::PI / 36.0)).ceil() as usize).clamp(2, 400);
                let at = |a: f32, r: f32| [cx + r * a.sin(), cy - r * a.cos()];
                let mut pts: Vec<[f32; 2]> = (0..=n).map(|i| at(a0 + (a1 - a0) * i as f32 / n as f32, *r_outer)).collect();
                if *r_inner > 0.0 {
                    pts.extend((0..=n).rev().map(|i| at(a0 + (a1 - a0) * i as f32 / n as f32, *r_inner)));
                } else {
                    pts.push([*cx, *cy]);
                }
                pg.polygon(&xf.pts(&pts), Some(blend(*fill)), stroke.map(|(c, w)| (blend(c), (w * k).max(0.1))));
            }
            Prim::Circle { cx, cy, r, fill, stroke } => {
                let (px, py) = xf.p(*cx, *cy);
                pg.circle(px, py, r * k, fill.map(blend), stroke.map(|(c, w)| (blend(c), (w * k).max(0.1))));
            }
            Prim::Path { contours, paint } => {
                for c in contours {
                    pg.polygon(&xf.pts(c), Some(blend(paint.mean())), None);
                }
            }
            Prim::Text { x, y, text, size, color, bold, align, valign, rotation } => {
                let font = body_font(theme, *bold);
                let size = size * k;
                let w = kition_sheet_pdf::text_width(font, size, text);
                let dx = match align {
                    H::Left => 0.0,
                    H::Center => -w / 2.0,
                    H::Right => -w,
                };
                let dy = match valign {
                    V::Top => size * 0.78,
                    V::Middle => size * 0.35,
                    V::Bottom => -size * 0.21,
                };
                let (sn, cs) = if rotation.is_finite() { rotation.sin_cos() } else { (0.0, 1.0) };
                let (ax, ay) = xf.p(*x, *y);
                pg.text_rotated(ax + dx * cs - dy * sn, ay + dx * sn + dy * cs, size, font, blend(*color), text, *rotation);
            }
        }
    }
}

const PAD_PX: f32 = 2.0;

/// Word-wraps `text` to `width` points.
fn wrap_lines(text: &str, font: impl Into<TextFont>, size: f32, width: f32) -> Vec<String> {
    let font = font.into();
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if line.is_empty() || kition_sheet_pdf::text_width(font, size, &cand) <= width {
                line = cand;
            } else {
                out.push(std::mem::take(&mut line));
                line = word.to_string();
            }
            // Break a single over-long word by characters.
            while kition_sheet_pdf::text_width(font, size, &line) > width && line.chars().count() > 1 {
                let mut cut = String::new();
                let mut rest = String::new();
                for ch in line.chars() {
                    if rest.is_empty() && kition_sheet_pdf::text_width(font, size, &format!("{cut}{ch}")) <= width || cut.is_empty() {
                        cut.push(ch);
                    } else {
                        rest.push(ch);
                    }
                }
                if rest.is_empty() {
                    break;
                }
                out.push(cut);
                line = rest;
            }
            if out.len() > 2000 {
                return out;
            }
        }
        out.push(line);
    }
    out
}

/// Everything needed to draw one page block (a run of rows × a run of columns).
struct Block<'a> {
    wb: &'a Workbook,
    si: usize,
    sh: &'a Sheet,
    rows: (u32, u32),
    cols: (u32, u32),
    /// Page x of each column's left edge, plus the right edge of the last.
    xs: Vec<f32>,
    ys: Vec<f32>,
    k: f32,
    scale: f32,
    /// The cells the sheet prints, on this page and the others.
    area: RangeRef,
}

impl Block<'_> {
    fn x(&self, col: u32) -> f32 {
        if col >= self.cols.0 && col <= self.cols.1 + 1 {
            return self.xs.get((col - self.cols.0) as usize).copied().unwrap_or(0.0);
        }
        let x0 = self.xs.first().copied().unwrap_or(0.0);
        x0 + ((self.sh.col_left(col) - self.sh.col_left(self.cols.0)) as f32) * self.k
    }
    fn y(&self, row: u32) -> f32 {
        if row >= self.rows.0 && row <= self.rows.1 + 1 {
            return self.ys.get((row - self.rows.0) as usize).copied().unwrap_or(0.0);
        }
        let y0 = self.ys.first().copied().unwrap_or(0.0);
        y0 + ((self.sh.row_top(row) - self.sh.row_top(self.rows.0)) as f32) * self.k
    }
    fn rect(&self, r: RangeRef) -> (f32, f32, f32, f32) {
        let (x0, y0) = (self.x(r.start.col), self.y(r.start.row));
        (x0, y0, self.x(r.end.col.saturating_add(1)) - x0, self.y(r.end.row.saturating_add(1)) - y0)
    }
    fn range(&self) -> RangeRef {
        RangeRef::new(CellRef::new(self.rows.0, self.cols.0), CellRef::new(self.rows.1, self.cols.1))
    }
}

fn border_dash(style: BorderStyle, k: f32) -> Vec<f32> {
    let u = k.max(0.2);
    match style {
        BorderStyle::Dashed | BorderStyle::MediumDashed => vec![4.0 * u, 2.0 * u],
        BorderStyle::Dotted => vec![1.0 * u, 1.0 * u],
        BorderStyle::Hair => vec![0.75 * u, 0.75 * u],
        BorderStyle::DashDot | BorderStyle::MediumDashDot | BorderStyle::SlantDashDot => vec![4.0 * u, 1.5 * u, 1.0 * u, 1.5 * u],
        BorderStyle::DashDotDot | BorderStyle::MediumDashDotDot => vec![4.0 * u, 1.5 * u, 1.0 * u, 1.5 * u, 1.0 * u, 1.5 * u],
        _ => vec![],
    }
}

fn draw_border(pg: &mut Page, b: &BorderLine, wb: &Workbook, x0: f32, y0: f32, x1: f32, y1: f32, k: f32) {
    if b.is_none() {
        return;
    }
    let color = rgb_of(b.color, wb).unwrap_or([0, 0, 0]);
    if b.style == BorderStyle::Double {
        let off = 1.0 * k;
        let lw = (0.75 * k).max(0.2);
        let (dx, dy) = if (y0 - y1).abs() < 0.001 { (0.0, off) } else { (off, 0.0) };
        pg.stroke_line(x0 - dx, y0 - dy, x1 - dx, y1 - dy, lw, color);
        pg.stroke_line(x0 + dx, y0 + dy, x1 + dx, y1 + dy, lw, color);
        return;
    }
    let lw = (b.style.width() * k).clamp(0.25, 6.0);
    pg.stroke_line_dashed(x0, y0, x1, y1, lw, color, &border_dash(b.style, k));
}

/// What a cell's text is set in: its own font when the host lends it, else a standard font like it.
fn font_for(style: &Style) -> TextFont {
    let standard = Font::styled(Font::family_for(&style.font.name), style.font.bold, style.font.italic);
    TextFont::named(standard, &style.font.name)
}

/// Draws the cells of a block: fills, gridlines, data bars, borders and text.
fn draw_block(pg: &mut Page, b: &Block, gridlines: bool, cf: &mut Option<crate::cf::CfCache>) {
    let (bx, by) = (b.xs.first().copied().unwrap_or(0.0), b.ys.first().copied().unwrap_or(0.0));
    let (bw, bh) = (b.xs.last().copied().unwrap_or(bx) - bx, b.ys.last().copied().unwrap_or(by) - by);
    if bw <= 0.0 || bh <= 0.0 {
        return;
    }
    let block = b.range();
    let sh = b.sh;
    let merges: Vec<RangeRef> = sh.merges.iter().filter(|m| m.intersects(&block)).copied().collect();
    let covered = |c: CellRef| merges.iter().any(|m| m.contains(c));
    // Cells worth visiting.
    let cells: Vec<CellRef> = if block.count() <= DENSE_BLOCK {
        block.iter().filter(|c| !covered(*c)).collect()
    } else {
        let mut set: Vec<CellRef> = sh.cells.iter_range(block).map(|(c, _)| c).collect();
        set.extend(sh.spill.range(block.start..=block.end).map(|(c, _)| *c).filter(|c| block.contains(*c)));
        set.sort_unstable();
        set.dedup();
        set.retain(|c| !covered(*c));
        set
    };
    pg.save();
    pg.clip_rect(bx, by, bw, bh);
    if gridlines {
        // The sheet's gridline colour, else a light grey.
        let grey = sh.grid_color.map_or([0xB0, 0xB0, 0xB0], |c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        let lw = (0.35 * b.scale).clamp(0.1, 0.5);
        for x in &b.xs {
            pg.stroke_line(*x, by, *x, by + bh, lw, grey);
        }
        for y in &b.ys {
            pg.stroke_line(bx, *y, bx + bw, *y, lw, grey);
        }
    }
    // Cheap pre-filter: blank, unstyled cells outside tables and conditional formats draw nothing.
    let skip = |c: &CellRef| {
        sh.cond_formats.is_empty()
            && sh.value_ref(*c).is_none_or(|v| v.is_empty())
            && sh.style_id(*c) == StyleId::DEFAULT
            && (sh.tables.is_empty() || sh.table_at(*c).is_none())
    };
    let looks: Vec<(CellRef, Look)> = cells
        .iter()
        .filter(|c| !skip(c))
        .chain(merges.iter().map(|m| &m.start))
        .map(|c| (*c, cell_look(b.wb, b.si, sh, *c, cf)))
        .filter(|(c, l)| {
            l.fill.is_some()
                || l.cf.is_some()
                || merges.iter().any(|m| m.start == *c)
                || !sh.value(*c).is_empty()
                || l.style.borders != Borders::default()
        })
        .collect();
    let rect_of = |c: CellRef| -> (f32, f32, f32, f32, bool) {
        match merges.iter().find(|m| m.start == c) {
            Some(m) => {
                let (x, y, w, h) = b.rect(*m);
                (x, y, w, h, true)
            }
            None => {
                let (x, y, w, h) = b.rect(RangeRef::cell(c));
                (x, y, w, h, false)
            }
        }
    };
    // Fills (merged blocks hide the gridlines inside them).
    for (c, l) in &looks {
        let (x, y, w, h, merged) = rect_of(*c);
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        if let Some(f) = l.fill {
            pg.fill_rect(x, y, w, h, f);
        } else if merged && gridlines {
            pg.fill_rect(x, y, w, h, [255, 255, 255]);
        }
        if merged && gridlines {
            pg.rect_stroke(x, y, w, h, (0.35 * b.scale).clamp(0.1, 0.5), [0xB0, 0xB0, 0xB0]);
        }
        if let Some((frac, rgb, _)) = l.cf.as_ref().and_then(|cf| cf.bar) {
            let pad = 1.5 * b.k;
            let bwid = ((w - 2.0 * pad) * frac.clamp(0.0, 1.0)).max(0.0);
            pg.fill_rect(x + pad, y + pad, bwid, (h - 2.0 * pad).max(0.0), rgb);
        }
    }
    // Borders.
    for (c, l) in &looks {
        let (x, y, w, h, merged) = rect_of(*c);
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        let bd = &l.style.borders;
        let (right, bottom) = match merges.iter().find(|m| m.start == *c).filter(|_| merged) {
            Some(m) => (
                b.wb.styles.get(sh.style_id(CellRef::new(m.start.row, m.end.col))).borders.right,
                b.wb.styles.get(sh.style_id(CellRef::new(m.end.row, m.start.col))).borders.bottom,
            ),
            None => (bd.right, bd.bottom),
        };
        draw_border(pg, &bd.top, b.wb, x, y, x + w, y, b.k);
        draw_border(pg, &bottom, b.wb, x, y + h, x + w, y + h, b.k);
        draw_border(pg, &bd.left, b.wb, x, y, x, y + h, b.k);
        draw_border(pg, &right, b.wb, x + w, y, x + w, y + h, b.k);
        draw_border(pg, &bd.diag_down, b.wb, x, y, x + w, y + h, b.k);
        draw_border(pg, &bd.diag_up, b.wb, x, y + h, x + w, y, b.k);
    }
    // Text.
    for (c, l) in &looks {
        let (x, y, w, h, merged) = rect_of(*c);
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        if let Some(picture) = sh.cell_pictures.get(c) {
            draw_cell_picture(pg, &picture.data, (x, y, w, h), b.k);
        } else {
            draw_text(pg, b, *c, l, (x, y, w, h), merged, (bx, bx + bw));
        }
    }
    // Text that runs on into this block from a cell beside it, on another page.
    for c in beside(b) {
        let w = sh.col_width(c.col) * b.k;
        if w <= 0.0 || sh.cell_pictures.contains_key(&c) {
            continue;
        }
        let l = cell_look(b.wb, b.si, sh, c, cf);
        let Some(t) = CellText::of(b.wb, sh, c, &l, w, b.scale, b.k) else { continue };
        let [first, last] = t.columns(sh, c, &l.style, t.width, b.k);
        if first <= b.cols.1 && last >= b.cols.0 {
            draw_text(pg, b, c, &l, b.rect(RangeRef::cell(c)), false, (bx, bx + bw));
        }
    }
    pg.restore();
}

/// The cells whose text may run on into a block from beside it: in each of its rows, the nearest
/// cell with a value on either side, among the cells the sheet prints.
fn beside(b: &Block) -> Vec<CellRef> {
    let side = |from: u32, to: u32, nearest: fn(u32, u32) -> u32| {
        let cells = RangeRef::new(CellRef::new(b.rows.0, from), CellRef::new(b.rows.1, to));
        let mut found: BTreeMap<u32, u32> = BTreeMap::new();
        for c in filled(b.sh, cells) {
            found.entry(c.row).and_modify(|col| *col = nearest(*col, c.col)).or_insert(c.col);
        }
        found.into_iter().map(|(row, col)| CellRef::new(row, col))
    };
    let mut out = Vec::new();
    if b.cols.0 > b.area.start.col {
        out.extend(side(b.area.start.col, b.cols.0 - 1, u32::max));
    }
    if b.cols.1 < b.area.end.col {
        out.extend(side(b.cols.1 + 1, b.area.end.col, u32::min));
    }
    out
}

/// The cells of `range` that have a value, a formula's spilled ones too, in no order.
fn filled(sh: &Sheet, range: RangeRef) -> impl Iterator<Item = CellRef> + '_ {
    let stored = sh.cells.iter_range(range).filter(|(_, cell)| !cell.value.is_empty()).map(|(c, _)| c);
    let spilled = sh.spill.range(range.start..=range.end).filter(move |(c, value)| range.contains(**c) && !value.is_empty()).map(|(c, _)| *c);
    stored.chain(spilled)
}

/// The first and the last column of `first..=last` in which `row` has a value.
pub fn row_filled(sh: &Sheet, row: u32, first: u32, last: u32) -> Option<(u32, u32)> {
    if first > last {
        return None;
    }
    let cells = filled(sh, RangeRef::new(CellRef::new(row, first), CellRef::new(row, last)));
    cells.fold(None, |ends, c| Some(ends.map_or((c.col, c.col), |(first, last): (u32, u32)| (first.min(c.col), last.max(c.col)))))
}

/// The first and the last cell of each row of `area` that has a value: the only ones with empty cells
/// up to its edge, so the only ones whose text can run on past it.
pub fn row_ends(sh: &Sheet, area: RangeRef) -> Vec<CellRef> {
    let mut rows: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for c in filled(sh, area) {
        rows.entry(c.row).and_modify(|(first, last)| (*first, *last) = ((*first).min(c.col), (*last).max(c.col))).or_insert((c.col, c.col));
    }
    let mut ends = Vec::with_capacity(rows.len());
    for (row, (first, last)) in rows {
        ends.push(CellRef::new(row, first));
        if last != first {
            ends.push(CellRef::new(row, last));
        }
    }
    ends
}

/// `area` with the columns the text of its cells runs on into, as the grid measures the text and
/// as the page does.
fn text_ranges(wb: &Workbook, si: usize, sh: &Sheet, area: RangeRef) -> [RangeRef; 2] {
    let mut cf = if sh.cond_formats.is_empty() { None } else { Some(crate::cf::CfCache::new()) };
    let mut out = [area; 2];
    for c in row_ends(sh, area) {
        let w = sh.col_width(c.col);
        if w <= 0.0 || sh.row_height(c.row) <= 0.0 || matches!(sh.value_ref(c), Some(Value::Number(_))) || sh.cell_pictures.contains_key(&c) {
            continue;
        }
        let look = cell_look(wb, si, sh, c, &mut cf);
        let k = PX_TO_PT;
        let Some(t) = CellText::of(wb, sh, c, &look, w * k, 1.0, k) else { continue };
        let in_grid = crate::metrics::text_width(&t.text, &look.style.font) * k;
        for (range, width) in out.iter_mut().zip([in_grid, in_grid.max(t.width)]) {
            let [from, to] = t.columns(sh, c, &look.style, width, k);
            range.start.col = range.start.col.min(from);
            range.end.col = range.end.col.max(to);
        }
    }
    out
}

/// Cell pictures fit the current cell (or merged-cell) rectangle without changing aspect ratio.
fn draw_cell_picture(pg: &mut Page, data: &[u8], rect: (f32, f32, f32, f32), k: f32) {
    let (x, y, w, h) = rect;
    let pad = 2.0 * k;
    let (w, h) = ((w - 2.0 * pad).max(0.0), (h - 2.0 * pad).max(0.0));
    if w <= 0.0 || h <= 0.0 || data.len() > 16 * 1024 * 1024 {
        return;
    }
    let Some((iw, ih)) = crate::io::image_size(data) else { return };
    if iw == 0 || ih == 0 || iw > 8192 || ih > 8192 || u64::from(iw) * u64::from(ih) > 16_000_000 {
        return;
    }
    let Ok(mut reader) = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format() else { return };
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let Ok(image) = reader.decode() else { return };
    let image =
        image.thumbnail(((w / 72.0) * 150.0).ceil().clamp(1.0, 4000.0) as u32, ((h / 72.0) * 150.0).ceil().clamp(1.0, 4000.0) as u32).to_rgba8();
    let fit = (w / iw as f32).min(h / ih as f32);
    let (pw, ph) = (iw as f32 * fit, ih as f32 * fit);
    pg.image_rgba(x + pad + (w - pw) / 2.0, y + pad + (h - ph) / 2.0, pw, ph, image.as_raw(), image.width(), image.height());
}

/// Is a cell free for text to overflow into?
fn empty_for_overflow(sh: &Sheet, c: CellRef) -> bool {
    sh.value_ref(c).is_none_or(|v| v.is_empty()) && sh.merge_at(c).is_none()
}

/// A cell's text as it prints, before it is broken into lines and cut.
struct CellText {
    text: String,
    font: TextFont,
    /// In points, as `width` is.
    size: f32,
    width: f32,
    color: Rgb,
    align: HAlign,
    number: bool,
}

impl CellText {
    /// The text of `c` in a cell `w` points wide, at `scale` (`k` points to a sheet pixel); `None`
    /// when it shows none.
    fn of(wb: &Workbook, sh: &Sheet, c: CellRef, l: &Look, w: f32, scale: f32, k: f32) -> Option<CellText> {
        let v = sh.value(c);
        if v.is_empty() || l.cf.as_ref().is_some_and(|cf| cf.hide_value) {
            return None;
        }
        if !sh.show_zeros && v.as_f64() == Some(0.0) {
            return None;
        }
        let st = &l.style;
        let mut size = st.font.size.clamp(1.0, 409.0) * scale;
        let font = font_for(st);
        let avail = (w - 2.0 * PAD_PX * k - indent(st, k)).max(0.0);
        let code = st.num_fmt.as_str();
        let formatted = crate::display::format(&v, code, wb);
        let mut color = formatted.color.map(numfmt_rgb).or_else(|| rgb_of(st.font.color, wb)).unwrap_or([0, 0, 0]);
        if l.cf.as_ref().and_then(|x| x.style.as_ref()).is_some_and(|s| s.font.color != Color::Auto) {
            color = rgb_of(st.font.color, wb).unwrap_or(color);
        }
        let number = matches!(v, Value::Number(_));
        let wrap = st.align.wrap;
        let mut text = if sh.show_formulas {
            crate::display::cell_text(wb, sh, c)
        } else if code == "General"
            && let Value::Number(n) = v
        {
            let digit = kition_sheet_pdf::text_width(font, size, "0").max(0.1);
            let max_chars = (avail / digit).floor().max(1.0) as usize;
            kition_sheet_numfmt::format_general_fit(n, max_chars.min(11)).unwrap_or_else(|| "#".repeat(max_chars.min(255)))
        } else {
            crate::display::cell_text(wb, sh, c)
        };
        if !wrap {
            text = text.replace(['\n', '\r'], " ");
        }
        if text.is_empty() {
            return None;
        }
        let mut width = kition_sheet_pdf::text_width(font, size, &text);
        if st.align.shrink && !wrap && width > avail && width > 0.0 {
            size = (size * avail / width).max(1.0);
            width = kition_sheet_pdf::text_width(font, size, &text);
        }
        if number && !wrap && width > avail + 0.01 && !sh.show_formulas {
            let hash = kition_sheet_pdf::text_width(font, size, "#").max(0.1);
            text = "#".repeat(((avail / hash).floor().max(1.0) as usize).min(255));
            width = kition_sheet_pdf::text_width(font, size, &text);
        }
        let align = match st.align.h {
            HAlign::General => {
                if number {
                    HAlign::Right
                } else if matches!(v, Value::Bool(_) | Value::Error(_)) {
                    HAlign::Center
                } else {
                    HAlign::Left
                }
            }
            HAlign::CenterAcross | HAlign::Distributed => HAlign::Center,
            HAlign::Justify | HAlign::Fill => HAlign::Left,
            other => other,
        };
        Some(CellText { text, font, size, width, color, align, number })
    }

    /// The first and the last column the text of `c`, `width` points wide, is seen in: its own, and
    /// the empty ones beside it that the text reaches, as in the grid.
    fn columns(&self, sh: &Sheet, c: CellRef, st: &Style, width: f32, k: f32) -> [u32; 2] {
        let stays = self.number || st.checkbox || st.align.wrap || st.align.shrink || st.align.rotation != 0;
        if stays || matches!(st.align.h, HAlign::Fill | HAlign::Justify | HAlign::Distributed) {
            return [c.col; 2];
        }
        let w = sh.col_width(c.col) * k;
        let one_way = width + PAD_PX * k + indent(st, k) - w;
        let (left, right) = match self.align {
            HAlign::Right => (one_way, 0.0),
            HAlign::Center => ((width - w) / 2.0, (width - w) / 2.0),
            _ => (0.0, one_way),
        };
        if left.max(right) <= 0.0 || sh.merge_at(c).is_some() {
            return [c.col; 2];
        }
        [run_on(sh, c, -1, left, k).0, run_on(sh, c, 1, right, k).0]
    }
}

/// How far a cell's text is indented, at `k` points to a sheet pixel.
fn indent(st: &Style, k: f32) -> f32 {
    st.align.indent as f32 * 9.0 * k
}

/// How far text that needs `need` points beside `c` gets over the empty cells there, to the right
/// (`dir` 1) or the left (-1): the last column it reaches, and the width of those cells.
fn run_on(sh: &Sheet, c: CellRef, dir: i64, mut need: f32, k: f32) -> (u32, f32) {
    let mut reached = (c.col, 0.0);
    let mut col = c.col as i64 + dir;
    while need > 0.0 && col >= 0 && col < MAX_COLS as i64 {
        let next = CellRef::new(c.row, col as u32);
        if !empty_for_overflow(sh, next) {
            break;
        }
        let w = sh.col_width(next.col) * k;
        reached = (next.col, reached.1 + w);
        need -= w;
        col += dir;
        if reached.1 > 20_000.0 {
            break;
        }
    }
    reached
}

fn draw_text(pg: &mut Page, b: &Block, c: CellRef, l: &Look, rect: (f32, f32, f32, f32), merged: bool, limits: (f32, f32)) {
    let (x, y, w, h) = rect;
    let sh = b.sh;
    let Some(t) = CellText::of(b.wb, sh, c, l, w, b.scale, b.k) else { return };
    let CellText { text, font, size, width: tw, color, align: h_align, number: is_num } = t;
    let st = &l.style;
    let pad = PAD_PX * b.k;
    let indent = indent(st, b.k);
    let wrap = st.align.wrap;
    let rot = st.align.rotation;
    let rotated = rot != 0 && rot != 255;
    // Rotated text wraps along its own direction: upright (±90°) text to the row height.
    let lines: Vec<String> = match (wrap, rotated) {
        // The grid's line breaks (the ones row auto-fit counts).
        (true, false) => crate::text_layout::wrap_lines(&text, &st.font, (w / b.k - crate::text_layout::CELL_PADDING_PX - indent / b.k).max(1.0)),
        (true, true) if rot.abs() == 90 => wrap_lines(&text, font, size, (h - 2.0 * pad).max(size)),
        (true, true) => vec![text.lines().next().unwrap_or_default().to_string()],
        (false, _) => vec![text],
    };
    // Lines are as far apart, and stand in the cell, as in the grid. A double underline goes further
    // down than some faces do.
    let line_h = (kition_sheet_model::units::line_pitch_pt(st.font.size) as f32) * b.scale;
    let descent = crate::metrics::cjk_descent(&st.font.name).map_or_else(|| kition_sheet_pdf::descent(font, size), |em| em * size);
    let below = match st.font.underline {
        Underline::Double | Underline::DoubleAccounting => descent.max(size * 0.27),
        _ => descent,
    };
    let points = |length: f32| f64::from(length / b.scale);
    let first = kition_sheet_model::units::first_baseline_pt(st.align.v, points(h), lines.len(), st.font.size, points(below));
    let first_baseline = y + first as f32 * b.scale;
    // Overflow into empty neighbours (single-line text, not merged).
    let (mut clip_l, mut clip_r) = (x, x + w);
    if !wrap && !merged && !is_num && rot.abs() != 90 && tw + 2.0 * pad + indent > w {
        let need = tw + 2.0 * pad + indent - w;
        let grow = |dir: i64, need: f32| run_on(sh, c, dir, need, b.k).1;
        match h_align {
            HAlign::Right => clip_l -= grow(-1, need),
            HAlign::Center => {
                clip_l -= grow(-1, need / 2.0);
                clip_r += grow(1, need / 2.0);
            }
            _ => clip_r += grow(1, need),
        }
    }
    let clip_l = clip_l.max(limits.0);
    let clip_r = clip_r.min(limits.1);
    pg.save();
    pg.clip_rect(clip_l, y, (clip_r - clip_l).max(0.0), h);
    if rotated {
        // Rotated text: anchored at the bottom-left (upward) or top-left (downward) of the cell.
        // Wrapped lines stack rightward for upward text and leftward for downward text, so
        // downward text starts its first line far enough in for the last to end at the left pad.
        let deg = (rot as f32).clamp(-90.0, 90.0);
        let angle = -deg.to_radians();
        let last = lines.len().saturating_sub(1) as f32;
        for (i, t) in lines.iter().enumerate() {
            let i = i as f32;
            let (ox, oy) = if deg > 0.0 {
                (x + pad + size * 0.8 * deg.to_radians().sin() + i * line_h, y + h - pad)
            } else {
                (x + pad + (last - i) * line_h, y + pad + size * 0.8)
            };
            pg.text_rotated(ox, oy, size, font, color, t, angle);
        }
        pg.restore();
        return;
    }
    if rot == 255 {
        // Vertical stacked text.
        let chars: Vec<char> = lines.concat().chars().take(500).collect();
        let mut yy = y + pad + size * 0.8;
        for ch in chars {
            let s = ch.to_string();
            let cw = kition_sheet_pdf::text_width(font, size, &s);
            pg.text(x + (w - cw) / 2.0, yy, size, font, color, &s);
            yy += line_h;
            if yy > y + h + line_h {
                break;
            }
        }
        pg.restore();
        return;
    }
    for (i, line) in lines.iter().enumerate() {
        let lw = kition_sheet_pdf::text_width(font, size, line);
        let lx = match h_align {
            HAlign::Right => x + w - pad - lw - indent,
            HAlign::Center => x + (w - lw) / 2.0,
            _ => x + pad + indent,
        };
        let ly = first_baseline + i as f32 * line_h;
        if ly - size > y + h || ly < y - line_h {
            continue;
        }
        pg.text(lx, ly, size, font, color, line);
        if st.font.underline != Underline::None {
            let uw = (size * 0.06).max(0.2);
            pg.stroke_line(lx, ly + size * 0.12, lx + lw, ly + size * 0.12, uw, color);
            if matches!(st.font.underline, Underline::Double | Underline::DoubleAccounting) {
                pg.stroke_line(lx, ly + size * 0.24, lx + lw, ly + size * 0.24, uw, color);
            }
        }
        if st.font.strike {
            pg.stroke_line(lx, ly - size * 0.3, lx + lw, ly - size * 0.3, (size * 0.06).max(0.2), color);
        }
    }
    pg.restore();
}

/// Sheet pixel rectangle of an anchor.
fn anchor_rect(sh: &Sheet, a: &Anchor) -> (f64, f64, f64, f64) {
    (sh.col_left(a.cell.col) + a.dx as f64, sh.row_top(a.cell.row) + a.dy as f64, a.width.max(0.0) as f64, a.height.max(0.0) as f64)
}

/// Decodes an embedded picture to RGBA, downscaled to at most `max_w`×`max_h` pixels.
fn decode_image(data: &[u8], max_w: u32, max_h: u32) -> Option<(Vec<u8>, u32, u32)> {
    let (w, h) = crate::io::image_size(data)?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 60_000_000 {
        return None;
    }
    let img = image::load_from_memory(data).ok()?;
    let img = if img.width() > max_w.max(1) || img.height() > max_h.max(1) { img.thumbnail(max_w.max(1), max_h.max(1)) } else { img };
    let rgba = img.to_rgba8();
    let (pw, ph) = (rgba.width(), rgba.height());
    Some((rgba.into_raw(), pw, ph))
}

/// Draws a shape at `at` (page points) whose box is `size` sheet pixels, `k` points per pixel:
/// as vectors when every part is an opaque flat colour, else as an image with its transparency
/// (gradients, see-through fills and pens) at about 150 dpi; then its text.
fn draw_shape(pg: &mut Page, wb: &Workbook, shp: &Shape, at: (f32, f32, f32, f32), size: (f32, f32), k: f32) {
    use kition_sheet_chart::{Paint, Prim};
    let (x, y, _, _) = at;
    let prims = kition_sheet_chart::render_shape(shp, &wb.theme, size.0, size.1);
    let flat = prims.iter().all(|p| match p {
        Prim::Path { contours, paint } => contours.len() == 1 && matches!(paint, Paint::Solid(c) if c[3] == 255),
        Prim::Line { color, .. } => color[3] == 255,
        _ => true,
    });
    if flat {
        let prims: Vec<Prim> = prims
            .into_iter()
            .map(|p| match p {
                Prim::Path { mut contours, paint } => Prim::Polygon { pts: contours.pop().unwrap_or_default(), fill: paint.mean(), stroke: None },
                p => p,
            })
            .collect();
        draw_prims(pg, &wb.theme, &prims, Xf { ox: x, oy: y, k });
    } else {
        // The picture covers the shape's box turned about its centre, and the pen around it.
        let pad = 8.0 + size.0.max(size.1) * 0.5;
        let dpi = (150.0 / 72.0 * k).clamp(0.05, 8.0);
        let (pw, ph) = ((size.0 + 2.0 * pad) * dpi, (size.1 + 2.0 * pad) * dpi);
        if pw * ph <= 16.0e6 && pw >= 1.0 && ph >= 1.0 {
            let shifted: Vec<Prim> = prims.iter().map(|p| p.translated(pad, pad).scaled(dpi)).collect();
            let px = kition_sheet_chart::rasterize(&shifted, pw.ceil() as u32, ph.ceil() as u32, [255, 255, 255, 0]);
            let (iw, ih) = (pw.ceil() / dpi * k, ph.ceil() / dpi * k);
            pg.image_rgba(x - pad * k, y - pad * k, iw, ih, &px, pw.ceil() as u32, ph.ceil() as u32);
        }
    }
    let text = crate::shape_text::shape_text(shp);
    // Art text: its text bent by its warp, as filled outlines in the face the page draws it with.
    if let Some((preset, adjust)) = text.warp.as_ref().filter(|(name, _)| kition_office_core::warp::is_warp(name))
        && let Some(face) = crate::shape_text::face()
    {
        let measure = |_: &crate::shape_text::ShapeTextRun, size: f32, s: &str| crate::shape_text::text_width(face, size, s);
        let runs: Vec<([u8; 4], kition_office_core::kurbo::BezPath)> = crate::shape_text::layout(&text, size.0, size.1, &measure)
            .iter()
            .take(5000)
            .map(|piece| {
                let color = kition_sheet_chart::paint_rgba(&piece.run.color, &wb.theme).unwrap_or([0, 0, 0, 255]);
                (color, crate::shape_text::outline(face, piece.size, &piece.text, f64::from(piece.x), f64::from(piece.baseline), piece.run.italic))
            })
            .collect();
        let [left, top, w, h] = crate::shape_text::text_area(&text, size.0, size.1).map(f64::from);
        let margins = (left, top, w.max(1.0), h.max(1.0));
        let place =
            kition_office_core::kurbo::Affine::translate((f64::from(x), f64::from(y))) * kition_office_core::kurbo::Affine::scale(f64::from(k));
        for (color, contours) in crate::shape_text::warped_contours(&runs, margins, preset, adjust, place) {
            pg.fill_contours(&contours, blend(color));
        }
        return;
    }
    let font_of = |run: &crate::shape_text::ShapeTextRun| {
        let standard = Font::styled(run.font.as_deref().map_or(kition_sheet_pdf::Family::Sans, Font::family_for), run.bold, run.italic);
        TextFont::named(standard, crate::shape_text::family(run, &wb.theme))
    };
    let measure = |run: &crate::shape_text::ShapeTextRun, size: f32, s: &str| kition_sheet_pdf::text_width(font_of(run), size, s);
    for piece in crate::shape_text::layout(&text, size.0, size.1, &measure).iter().take(5000) {
        let color = kition_sheet_chart::paint_rgba(&piece.run.color, &wb.theme).map_or([0, 0, 0], blend);
        let (px, py, ps) = (x + piece.x * k, y + piece.baseline * k, piece.size * k);
        pg.text(px, py, ps, font_of(piece.run), color, &piece.text);
        let width = kition_sheet_pdf::text_width(font_of(piece.run), ps, &piece.text);
        if piece.run.underline {
            pg.stroke_line(px, py + ps * 0.12, px + width, py + ps * 0.12, (ps * 0.06).max(0.2), color);
        }
        if piece.run.strike {
            pg.stroke_line(px, py - ps * 0.3, px + width, py - ps * 0.3, (ps * 0.06).max(0.2), color);
        }
    }
}

/// Draws charts, pictures, shapes and sparklines overlapping the body block of a page.
fn draw_objects(pg: &mut Page, wb: &Workbook, si: usize, sh: &Sheet, b: &Block) {
    let block = b.range();
    let (sx0, sy0) = (sh.col_left(block.start.col), sh.row_top(block.start.row));
    let (sx1, sy1) = (sh.col_left(block.end.col.saturating_add(1)), sh.row_top(block.end.row.saturating_add(1)));
    let (bx, by) = (b.xs.first().copied().unwrap_or(0.0), b.ys.first().copied().unwrap_or(0.0));
    let (bw, bh) = (b.xs.last().copied().unwrap_or(bx) - bx, b.ys.last().copied().unwrap_or(by) - by);
    let visible = |r: (f64, f64, f64, f64)| r.2 > 0.0 && r.3 > 0.0 && r.0 < sx1 && r.0 + r.2 > sx0 && r.1 < sy1 && r.1 + r.3 > sy0;
    let place = |r: (f64, f64, f64, f64)| (bx + ((r.0 - sx0) as f32) * b.k, by + ((r.1 - sy0) as f32) * b.k, r.2 as f32 * b.k, r.3 as f32 * b.k);
    pg.save();
    pg.clip_rect(bx, by, bw, bh);
    for sp in &sh.sparklines {
        if !block.contains(sp.cell) {
            continue;
        }
        let vals: Vec<Option<f64>> = match kition_sheet_calc::evaluate(wb, si, sp.cell, &sp.source) {
            Value::Array(a) => a.iter().take(10_000).map(Value::as_f64).collect(),
            v => vec![v.as_f64()],
        };
        let color = rgb_of(sp.color, wb).unwrap_or([0x15, 0x60, 0x82]);
        let (x, y, w, h) = b.rect(RangeRef::cell(sp.cell));
        let (wpx, hpx) = (w / b.k, h / b.k);
        let prims = kition_sheet_chart::render_sparkline(sp.kind, &vals, [color[0], color[1], color[2], 255], sp.markers, wpx, hpx);
        draw_prims(pg, &wb.theme, &prims, Xf { ox: x, oy: y, k: b.k });
    }
    for im in &sh.images {
        let r = sh.shown_box(&im.anchor);
        if !visible(r) {
            continue;
        }
        let (x, y, w, h) = place(r);
        // About 150 dpi is plenty for print.
        let (mw, mh) = (((w / 72.0) * 150.0).ceil().clamp(1.0, 4000.0) as u32, ((h / 72.0) * 150.0).ceil().clamp(1.0, 4000.0) as u32);
        if let Some((px, pw, ph)) = decode_image(&im.data, mw, mh) {
            pg.image_rgba(x, y, w, h, &px, pw, ph);
        }
    }
    for shp in &sh.shapes {
        let r = anchor_rect(sh, &shp.anchor);
        // A straight line may have no width or no height.
        if !visible((r.0, r.1, r.2.max(1.0), r.3.max(1.0))) {
            continue;
        }
        let (x, y, w, h) = place(r);
        draw_shape(pg, wb, shp, (x, y, w, h), (r.2 as f32, r.3 as f32), b.k);
    }
    // Smart graphics: their kept drawing, without the prompts of empty nodes.
    for d in &sh.diagrams {
        let r = anchor_rect(sh, &d.anchor);
        if !visible(r) {
            continue;
        }
        let (x, y, _, _) = place(r);
        let drawing = kition_sheet_chart::render_diagram(d, &wb.theme, r.2 as f32, r.3 as f32, false);
        draw_prims(pg, &wb.theme, &drawing.prims, Xf { ox: x, oy: y, k: b.k });
        for ([ix, iy, iw, ih], i) in drawing.images {
            let Some(part) = d.drawing_parts.get(i) else { continue };
            let (w, h) = (iw * b.k, ih * b.k);
            let (mw, mh) = (((w / 72.0) * 150.0).ceil().clamp(1.0, 4000.0) as u32, ((h / 72.0) * 150.0).ceil().clamp(1.0, 4000.0) as u32);
            if let Some((px, pw, ph)) = decode_image(&part.data, mw, mh) {
                pg.image_rgba(x + ix * b.k, y + iy * b.k, w, h, &px, pw, ph);
            }
        }
    }
    for ch in &sh.charts {
        let r = anchor_rect(sh, &ch.anchor);
        if !visible(r) {
            continue;
        }
        let (x, y, _, _) = place(r);
        let data = kition_sheet_chart::resolve(wb, si, ch);
        let prims = kition_sheet_chart::render(ch, &data, r.2 as f32, r.3 as f32, &PdfMeasure(&wb.theme));
        draw_prims(pg, &wb.theme, &prims, Xf { ox: x, oy: y, k: b.k });
    }
    pg.restore();
}

fn draw_headings(pg: &mut Page, b: &Block, col_heads: bool, row_heads: bool, at: (f32, f32), size: (f32, f32)) {
    let fill = [0xF2, 0xF2, 0xF2];
    let line = [0xA0, 0xA0, 0xA0];
    let fsize = 9.0 * b.scale.max(0.1);
    let lw = (0.35 * b.scale).clamp(0.1, 0.5);
    if col_heads {
        let y = at.1;
        for col in b.cols.0..=b.cols.1 {
            let (x0, x1) = (b.x(col), b.x(col + 1));
            if x1 - x0 <= 0.0 {
                continue;
            }
            pg.fill_rect(x0, y, x1 - x0, size.1, fill);
            pg.rect_stroke(x0, y, x1 - x0, size.1, lw, line);
            let t = kition_sheet_core::col_to_letters(col);
            let tw = kition_sheet_pdf::text_width(Font::Helvetica, fsize, &t);
            pg.text(x0 + (x1 - x0 - tw) / 2.0, y + size.1 / 2.0 + fsize * 0.35, fsize, Font::Helvetica, [0x40, 0x40, 0x40], &t);
        }
    }
    if row_heads {
        let x = at.0;
        for row in b.rows.0..=b.rows.1 {
            let (y0, y1) = (b.y(row), b.y(row + 1));
            if y1 - y0 <= 0.0 {
                continue;
            }
            pg.fill_rect(x, y0, size.0, y1 - y0, fill);
            pg.rect_stroke(x, y0, size.0, y1 - y0, lw, line);
            let t = (row + 1).to_string();
            let tw = kition_sheet_pdf::text_width(Font::Helvetica, fsize, &t);
            pg.text(x + (size.0 - tw) / 2.0, y0 + (y1 - y0) / 2.0 + fsize * 0.35, fsize, Font::Helvetica, [0x40, 0x40, 0x40], &t);
        }
    }
}

/// Draws the page's header and footer in the font `family`.
fn draw_header_footer(pg: &mut Page, lay: &SheetLayout, cx: &HfContext, family: &str) {
    let [l, r, _, _, hm, fm] = lay.margins;
    let pw = lay.page_w;
    let ph = lay.page_h;
    for (spec, header) in [(&lay.settings.header, true), (&lay.settings.footer, false)] {
        if spec.is_empty() {
            continue;
        }
        let secs = expand_header_footer(spec, cx);
        for (i, sec) in secs.iter().enumerate() {
            if sec.text.trim().is_empty() {
                continue;
            }
            let size = sec.size.unwrap_or(10.0).clamp(1.0, 72.0);
            let font = TextFont::named(Font::styled(kition_sheet_pdf::Family::Sans, sec.bold, sec.italic), family);
            let lines: Vec<&str> = sec.text.split('\n').take(20).collect();
            let n = lines.len() as f32;
            for (j, line) in lines.iter().enumerate() {
                let lw = kition_sheet_pdf::text_width(font, size, line);
                let x = match i {
                    0 => l,
                    1 => (pw - lw) / 2.0,
                    _ => pw - r - lw,
                };
                let y = if header { hm + size * 0.8 + j as f32 * size * 1.2 } else { ph - fm - size * 0.22 - (n - 1.0 - j as f32) * size * 1.2 };
                pg.text(x, y, size, font, [0, 0, 0], line);
            }
        }
    }
}

/// Builds a block for rows × cols positioned at (x, y) on the page.
fn make_block<'a>(wb: &'a Workbook, si: usize, sh: &'a Sheet, rows: (u32, u32), cols: (u32, u32), x: f32, y: f32, lay: &SheetLayout) -> Block<'a> {
    let k = lay.k();
    let mut xs = Vec::with_capacity((cols.1 - cols.0 + 2) as usize);
    let mut acc = x;
    xs.push(acc);
    for c in cols.0..=cols.1 {
        acc += sh.col_width(c) * k;
        xs.push(acc);
    }
    let mut ys = Vec::with_capacity((rows.1 - rows.0 + 2) as usize);
    let mut acc = y;
    ys.push(acc);
    for r in rows.0..=rows.1 {
        acc += sh.row_height(r) * k;
        ys.push(acc);
    }
    Block { wb, si, sh, rows, cols, xs, ys, k, scale: lay.scale, area: lay.area }
}

/// Segments of a page along one axis: repeated titles (before the band) then the band.
fn segments(titles: Option<(u32, u32)>, band: (u32, u32)) -> Vec<(u32, u32)> {
    let mut v = Vec::new();
    if let Some((a, b)) = titles
        && a < band.0
    {
        v.push((a, b.min(band.0 - 1)));
    }
    v.push(band);
    v
}

fn seg_size(sh: &Sheet, seg: (u32, u32), rows: bool) -> f32 {
    if rows { (seg.0..=seg.1).map(|r| sh.row_height(r)).sum() } else { (seg.0..=seg.1).map(|c| sh.col_width(c)).sum() }
}

/// Renders laid-out sheets to a PDF.
pub fn render_pdf(wb: &Workbook, layouts: &[SheetLayout], file: &str, path: &str) -> (Vec<u8>, usize) {
    let mut doc = PdfDoc::new();
    doc.info.title = if wb.props.title.is_empty() { file.to_string() } else { wb.props.title.clone() };
    doc.info.author = wb.props.author.clone();
    let total: usize = layouts.iter().map(|l| l.pages.len()).sum();
    let now = kition_sheet_core::date::now_serial(wb.date_system);
    let date = crate::display::format(&Value::Number(now.floor()), "m/d/yyyy", wb).text;
    let time = crate::display::format(&Value::Number(now), "h:mm AM/PM", wb).text;
    let mut page_no = 0usize;
    for lay in layouts {
        let Some(sh) = wb.sheet(lay.sheet) else { continue };
        let mut cf = if sh.cond_formats.is_empty() { None } else { Some(crate::cf::CfCache::new()) };
        let k = lay.k();
        let (aw, ah) = lay.avail();
        for (ri, ci) in &lay.pages {
            page_no += 1;
            let (Some(rband), Some(cband)) = (lay.row_bands.get(*ri).copied(), lay.col_bands.get(*ci).copied()) else { continue };
            let rsegs = segments(lay.title_rows, rband);
            let csegs = segments(lay.title_cols, cband);
            let content_w = (lay.heading_w + csegs.iter().map(|s| seg_size(sh, *s, false)).sum::<f32>()) * k;
            let content_h = (lay.heading_h + rsegs.iter().map(|s| seg_size(sh, *s, true)).sum::<f32>()) * k;
            let ox = lay.margins[0] + if lay.settings.center_h { ((aw - content_w) / 2.0).max(0.0) } else { 0.0 };
            let oy = lay.margins[2] + if lay.settings.center_v { ((ah - content_h) / 2.0).max(0.0) } else { 0.0 };
            let pg = doc.add_page(lay.page_w, lay.page_h);
            let mut y = oy + lay.heading_h * k;
            let mut body: Option<Block> = None;
            for (rsi, rs) in rsegs.iter().enumerate() {
                let mut x = ox + lay.heading_w * k;
                for (csi, cs) in csegs.iter().enumerate() {
                    let b = make_block(wb, lay.sheet, sh, *rs, *cs, x, y, lay);
                    draw_block(pg, &b, lay.settings.gridlines, &mut cf);
                    if lay.settings.headings {
                        draw_headings(pg, &b, rsi == 0, csi == 0, (ox, oy), (lay.heading_w * k, lay.heading_h * k));
                    }
                    x += seg_size(sh, *cs, false) * k;
                    if rsi + 1 == rsegs.len() && csi + 1 == csegs.len() {
                        body = Some(b);
                    }
                }
                y += seg_size(sh, *rs, true) * k;
            }
            if let Some(b) = &body {
                draw_objects(pg, wb, lay.sheet, sh, b);
            }
            if lay.settings.headings {
                let fill = [0xF2, 0xF2, 0xF2];
                pg.fill_rect(ox, oy, lay.heading_w * k, lay.heading_h * k, fill);
                pg.rect_stroke(ox, oy, lay.heading_w * k, lay.heading_h * k, 0.3, [0xA0, 0xA0, 0xA0]);
            }
            let cx = HfContext {
                page: page_no,
                pages: total,
                sheet: sh.name.clone(),
                file: file.to_string(),
                path: path.to_string(),
                date: date.clone(),
                time: time.clone(),
            };
            draw_header_footer(pg, lay, &cx, &wb.styles.get(StyleId::DEFAULT).font.name);
        }
    }
    let n = doc.page_count();
    (doc.finish(), n)
}

// ---------------------------------------------------------------- commands

pub(super) fn build_pdf(s: &Session, p: &Json, cmd: &str) -> Result<(Vec<u8>, usize)> {
    let d = s.doc()?;
    let opts = PrintOptions::from_params(&d.wb, p, cmd)?;
    let lays = layouts(&d.wb, &opts);
    d.shows_its_pictures(&lays.iter().map(|lay| (lay.sheet, lay.area)).collect::<Vec<_>>())?;
    let path = d.path.clone().unwrap_or_default();
    Ok(render_pdf(&d.wb, &lays, &d.display_title(), &path))
}

fn print(s: &mut Session, p: &Json) -> Result<Json> {
    let (bytes, pages) = build_pdf(s, p, "file.print")?;
    let mut out = json!({"pages": pages, "bytes": bytes.len(), "base64": crate::io::base64_encode(&bytes)});
    if let Some(path) = str_param(p, "path").filter(|x| !x.is_empty()) {
        s.write_path(path, &bytes)?;
        out["path"] = json!(path);
    }
    Ok(out)
}

fn print_preview(s: &mut Session, p: &Json) -> Result<Json> {
    let d = s.doc()?;
    let opts = PrintOptions::from_params(&d.wb, p, "file.printPreview")?;
    let lays = layouts(&d.wb, &opts);
    let mut list = Vec::new();
    let mut n = 0usize;
    for lay in &lays {
        let name = d.wb.sheet(lay.sheet).map(|s| s.name.clone()).unwrap_or_default();
        for (ri, ci) in &lay.pages {
            n += 1;
            let (Some(rb), Some(cb)) = (lay.row_bands.get(*ri), lay.col_bands.get(*ci)) else { continue };
            let r = RangeRef::new(CellRef::new(rb.0, cb.0), CellRef::new(rb.1, cb.1));
            list.push(json!({
                "page": n,
                "sheet": name,
                "range": r.a1(),
                "rows": format!("{}:{}", rb.0 + 1, rb.1 + 1),
                "columns": format!("{}:{}", kition_sheet_core::col_to_letters(cb.0), kition_sheet_core::col_to_letters(cb.1)),
                "scale": (f64::from(lay.scale) * 1000.0).round() / 1000.0,
                "paper": lay.settings.paper,
                "orientation": if lay.settings.orientation == Orientation::Landscape { "landscape" } else { "portrait" },
                "width": lay.page_w,
                "height": lay.page_h,
            }));
        }
    }
    if let Some(page) = u32_param(p, "page") {
        let one =
            list.get((page as usize).saturating_sub(1)).cloned().ok_or_else(|| bad("file.printPreview", format!("there are only {n} pages")))?;
        return Ok(json!({"pages": n, "page": one}));
    }
    Ok(json!({"pages": n, "pageList": list}))
}

/// The page-setup parameters and what they set, named as the stored print settings are.
const PAGE_SETUP_KEYS: &[&str] = &[
    "sheet",
    // The step's `on` and a sheet-prefixed place name the sheet.
    "range",
    "cell",
    "orientation",
    "paper",
    "margins",
    "headerDistance",
    "footerDistance",
    "scale",
    "fitTo",
    "centerHorizontally",
    "centerVertically",
    "gridlines",
    "headings",
    "header",
    "footer",
    "printArea",
    "titleRows",
    "titleColumns",
    "rowBreaks",
    "columnBreaks",
];

/// The paper words `paper` takes, as stored, with the model's name for each.
pub(crate) const PAPERS: &[(&str, &str)] = &[
    ("a4", "A4"),
    ("letter", "Letter"),
    ("legal", "Legal"),
    ("a3", "A3"),
    ("a5", "A5"),
    ("b4", "B4"),
    ("b5", "B5"),
    ("tabloid", "Tabloid"),
    ("ledger", "Ledger"),
    ("executive", "Executive"),
];

/// A sheet's print settings as page.pageSetup takes them: the stored members, with ranges and
/// lines in A1 (rows as numbers from 1, columns as letters) and lengths in points.
/// `areas`, `titles`: its print area and its repeated lines ([`print_areas_of`], [`print_titles_of`]).
fn print_answer(pr: &PrintSettings, areas: &[RangeRef], titles: (Titles, Titles)) -> Json {
    let pt = |inches: f32| f64::from((inches * 72.0 * 100.0).round() / 100.0);
    let m = pr.margins;
    let paper = PAPERS
        .iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(&pr.paper))
        .map_or_else(|| pr.paper.to_ascii_lowercase(), |(word, _)| (*word).to_owned());
    let mut out = json!({
        "orientation": if pr.orientation == Orientation::Landscape { "landscape" } else { "portrait" },
        "paper": paper,
        "margins": {"left": pt(m[0]), "top": pt(m[2]), "right": pt(m[1]), "bottom": pt(m[3])},
        "headerDistance": pt(m[4]),
        "footerDistance": pt(m[5]),
        "scale": f64::from(pr.scale) / 100.0,
        "centerHorizontally": pr.center_h,
        "centerVertically": pr.center_v,
        "gridlines": pr.gridlines,
        "headings": pr.headings,
        "header": pr.header,
        "footer": pr.footer,
        "rowBreaks": pr.row_breaks.iter().map(|r| r + 1).collect::<Vec<_>>(),
        "columnBreaks": pr.col_breaks.iter().map(|c| kition_sheet_core::col_to_letters(*c)).collect::<Vec<_>>(),
    });
    if let Some((width, height)) = pr.fit_to {
        out["fitTo"] = json!({"width": width, "height": height});
    }
    if let Some((area, others)) = areas.split_first() {
        out["printArea"] = json!(area.a1());
        // The other blocks of an area of several: `printArea` given back as it was read keeps them.
        if !others.is_empty() {
            out["otherPrintAreas"] = json!(others.iter().map(RangeRef::a1).collect::<Vec<_>>());
        }
    }
    if let Some((first, last)) = titles.0 {
        out["titleRows"] = json!({"first": first + 1, "last": last + 1});
    }
    if let Some((first, last)) = titles.1 {
        out["titleColumns"] = json!({"first": kition_sheet_core::col_to_letters(first), "last": kition_sheet_core::col_to_letters(last)});
    }
    out
}

fn page_setup(s: &mut Session, p: &Json) -> Result<Json> {
    const CMD: &str = "page.pageSetup";
    if let Some(key) = p.as_object().and_then(|map| map.keys().find(|key| !PAGE_SETUP_KEYS.contains(&key.as_str()))) {
        let hint = match key.as_str() {
            "fitWidth" | "fitHeight" | "fitToPage" => " (fit with `fitTo: {width, height}`)",
            "centerH" | "centerV" => " (`centerHorizontally`, `centerVertically`)",
            "titleCols" => " (`titleColumns: {first: \"A\", last: \"B\"}`)",
            "colBreaks" => " (`columnBreaks`)",
            "left" | "right" | "top" | "bottom" => " (the margins are `margins: {left, top, right, bottom}`)",
            _ => "",
        };
        return Err(bad(CMD, format!("page.pageSetup has no `{key}`{hint}; it takes {}", PAGE_SETUP_KEYS.join(", "))));
    }
    let si = target_sheet(s, p)?;
    // Asked for the settings and given none, it changes nothing: no step to undo.
    if p.as_object().is_none_or(|given| given.keys().all(|key| matches!(key.as_str(), "sheet" | "range" | "cell"))) {
        return page_answer(s, si);
    }
    let orientation = match str_param(p, "orientation") {
        None => None,
        Some("portrait") => Some(Orientation::Portrait),
        Some("landscape") => Some(Orientation::Landscape),
        Some(o) => return Err(bad(CMD, format!("orientation must be portrait or landscape, not `{o}`"))),
    };
    let paper = match str_param(p, "paper") {
        None => None,
        Some(word) => Some(PAPERS.iter().find(|(known, _)| *known == word).map(|(_, name)| (*name).to_owned()).ok_or_else(|| {
            bad(CMD, format!("unknown paper `{word}`: `paper` is {}", PAPERS.iter().map(|(word, _)| *word).collect::<Vec<_>>().join(", ")))
        })?),
    };
    let points = |key: &str, v: &Json| -> Result<f32> {
        match v.as_f64() {
            // Points, as stored; the engine keeps inches (the file's unit).
            Some(v) if v.is_finite() && v >= 0.0 => Ok((v.min(1440.0) / 72.0) as f32),
            _ => Err(bad(CMD, format!("`{key}` is a non-negative number of points, got {v}"))),
        }
    };
    let mut margins: [Option<f32>; 6] = [None; 6];
    match p.get("margins") {
        None => {}
        Some(Json::Object(given)) => {
            for (key, value) in given {
                let slot = ["left", "right", "top", "bottom"]
                    .iter()
                    .position(|side| side == key)
                    .ok_or_else(|| bad(CMD, format!("`margins` has no `{key}`: it is {{left, top, right, bottom}}")))?;
                margins[slot] = Some(points(&format!("margins.{key}"), value)?);
            }
        }
        Some(other) => return Err(bad(CMD, format!("`margins` is {{left, top, right, bottom}} in points, got {other}"))),
    }
    for (slot, key) in [(4, "headerDistance"), (5, "footerDistance")] {
        if let Some(value) = p.get(key) {
            margins[slot] = Some(points(key, value)?);
        }
    }
    let line = |key: &str, rows: bool, v: &Json| -> Result<u32> {
        let index = if rows {
            v.as_u64().filter(|n| (1..=MAX_ROWS as u64).contains(n)).map(|n| n as u32 - 1)
        } else {
            v.as_str().and_then(|t| kition_sheet_core::letters_to_col(t.trim())).filter(|c| *c < MAX_COLS)
        };
        index.ok_or_else(|| {
            bad(
                CMD,
                if rows {
                    format!("`{key}` holds rows by number from 1, got {v}")
                } else {
                    format!("`{key}` holds columns by letter (\"K\"), got {v}")
                },
            )
        })
    };
    let titles = |key: &str, rows: bool| -> Result<Option<Option<(u32, u32)>>> {
        match p.get(key) {
            None => Ok(None),
            Some(Json::Null) => Ok(Some(None)),
            Some(Json::Object(pair)) if pair.len() == 2 && pair.contains_key("first") && pair.contains_key("last") => {
                let (first, last) = (line(key, rows, &pair["first"])?, line(key, rows, &pair["last"])?);
                Ok(Some(Some((first.min(last), first.max(last)))))
            }
            Some(other) => Err(bad(
                CMD,
                format!(
                    "`{key}` is {{first, last}} ({}) or null, got {other}",
                    if rows { "row numbers: {first: 1, last: 2}" } else { "column letters: {first: \"A\", last: \"B\"}" }
                ),
            )),
        }
    };
    let title_rows = titles("titleRows", true)?;
    let title_cols = titles("titleColumns", false)?;
    on_call_sheet(s, p, "printArea", si)?;
    let print_area = match p.get("printArea") {
        None => None,
        Some(Json::String(t)) if t.trim().is_empty() => Some(None),
        Some(Json::String(t)) => Some(Some(RangeRef::parse(split_sheet(t).1).ok_or_else(|| bad(CMD, format!("`printArea` is not a range: `{t}`")))?)),
        Some(_) => return Err(bad(CMD, "`printArea` is a range like \"A1:F50\" (\"\" clears it)")),
    };
    let breaks = |key: &str, rows: bool| -> Result<Option<Vec<u32>>> {
        let Some(given) = p.get(key) else { return Ok(None) };
        let list = given.as_array().ok_or_else(|| bad(CMD, format!("`{key}` is a list, got {given}")))?;
        let mut v = list.iter().map(|x| line(key, rows, x)).collect::<Result<Vec<u32>>>()?;
        v.retain(|at| *at >= 1);
        v.truncate(1026);
        v.sort_unstable();
        v.dedup();
        Ok(Some(v))
    };
    let row_breaks = breaks("rowBreaks", true)?;
    let col_breaks = breaks("columnBreaks", false)?;
    // A fraction, as stored; the engine keeps percent (the file's unit).
    let scale = f64_param(p, "scale").filter(|v| v.is_finite()).map(|v| (v * 100.0).clamp(10.0, 400.0).round() as u16);
    let fit_to = match p.get("fitTo") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(Json::Object(fit)) => {
            let pages = |key: &str| fit.get(key).and_then(Json::as_u64).map(|n| n.min(32767) as u16);
            match (pages("width"), pages("height"), fit.len()) {
                (Some(width), Some(height), 2) => Some(Some((width, height))),
                _ => {
                    return Err(bad(CMD, format!("`fitTo` is {{width, height}}, pages (0: as many as it takes), got {}", Json::Object(fit.clone()))));
                }
            }
        }
        Some(other) => return Err(bad(CMD, format!("`fitTo` is {{width, height}} or null, got {other}"))),
    };
    let header = str_param(p, "header").map(|t| t.chars().take(255).collect::<String>());
    let footer = str_param(p, "footer").map(|t| t.chars().take(255).collect::<String>());
    let area_now = print_area_of(&s.doc()?.wb, si);
    let flags = [("centerHorizontally", 0usize), ("centerVertically", 1), ("gridlines", 2), ("headings", 3)].map(|(k, i)| (i, bool_param(p, k)));
    edit(s, |cx| {
        let pr = &mut cx.sheet_mut(si)?.print;
        if let Some(o) = orientation {
            pr.orientation = o;
        }
        if let Some(pp) = &paper {
            pr.paper = pp.clone();
        }
        for (i, m) in margins.iter().enumerate() {
            if let (Some(v), Some(slot)) = (m, pr.margins.get_mut(i)) {
                *slot = *v;
            }
        }
        if let Some(sc) = scale {
            pr.scale = sc;
            pr.fit_to = None;
        }
        if let Some(fit) = fit_to {
            pr.fit_to = fit;
        }
        for (i, v) in flags {
            if let Some(v) = v {
                match i {
                    0 => pr.center_h = v,
                    1 => pr.center_v = v,
                    2 => pr.gridlines = v,
                    _ => pr.headings = v,
                }
            }
        }
        if let Some(h) = &header {
            pr.header = h.clone();
        }
        if let Some(f) = &footer {
            pr.footer = f.clone();
        }
        if let Some(b) = &row_breaks {
            pr.row_breaks = b.clone();
        }
        if let Some(b) = &col_breaks {
            pr.col_breaks = b.clone();
        }
        // The first block given back as it was read leaves the others of the file, and so do the cells
        // that a formula gives. Cleared, the formula goes too, whatever it gives now.
        if let Some(area) = print_area.filter(|area| area.is_none() || *area != area_now) {
            set_print_areas(cx, si, area)?;
        }
        if title_rows.is_some() || title_cols.is_some() {
            set_print_titles(cx, si, title_rows, title_cols)?;
        }
        Ok(())
    })?;
    page_answer(s, si)
}

/// The print settings of a sheet, as [`page_setup`] takes them.
fn page_answer(s: &Session, si: usize) -> Result<Json> {
    let wb = &s.doc()?.wb;
    let pr = wb.sheet(si).map(|sh| sh.print.clone()).unwrap_or_default();
    Ok(print_answer(&pr, &print_areas_of(wb, si), print_titles_of(wb, si)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn s() -> Session {
        let mut s = Session::new();
        s.new_workbook();
        s
    }
    /// The grid these cases count pages by: rows of 15 pt (20 px) and columns of 48 pt (64 px),
    /// not a new sheet's default sizes.
    fn pin_grid(s: &mut Session) {
        let wb = std::sync::Arc::make_mut(&mut s.doc_mut().unwrap().wb);
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.default_row_height = 20.0;
        sheet.default_col_width = 64.0;
    }
    fn pdf_of(s: &mut Session, mut p: Json) -> (Vec<u8>, u64) {
        p["format"] = json!("pdf");
        let r = s.execute("file.export", p).unwrap();
        let bytes = crate::io::base64_decode(r["data"].as_str().unwrap()).unwrap();
        (bytes, r["pages"].as_u64().unwrap())
    }
    /// Every sheet, as `pages` names them.
    fn all_pages(s: &Session) -> String {
        format!("1-{}", s.doc().unwrap().wb.sheets.len())
    }
    fn contains(hay: &[u8], needle: &str) -> bool {
        hay.windows(needle.len()).any(|w| w == needle.as_bytes())
    }

    #[test]
    fn page_count_300_rows_letter_portrait() {
        let mut s = s();
        pin_grid(&mut s);
        // Letter, as the case says (sheets print on A4 unless they say otherwise).
        s.execute("page.size", json!({"paper": "letter"})).unwrap();
        let rows: Vec<Vec<Json>> = (1..=300).map(|i| vec![json!(i)]).collect();
        s.execute("range.setValues", json!({"range": "A1", "values": rows})).unwrap();
        // 684pt of printable height / 15pt rows = 45 rows per page → 7 pages.
        let (pdf, pages) = pdf_of(&mut s, json!({}));
        assert_eq!(pages, 7);
        assert!(pdf.starts_with(b"%PDF-1.7"));
        assert!(contains(&pdf, "/Count 7"));
        let pv = s.execute("file.printPreview", json!({})).unwrap();
        assert_eq!(pv["pages"], 7);
        assert_eq!(pv["pageList"][0]["rows"], "1:45");
        assert_eq!(pv["pageList"][1]["rows"], "46:90");
        assert_eq!(s.execute("file.printPreview", json!({"page": 7})).unwrap()["page"]["rows"], "271:300");
        assert!(s.execute("file.printPreview", json!({"page": 8})).is_err());
        // Landscape: 504pt / 15 = 33 rows per page → 10 pages.
        s.execute("page.pageSetup", json!({"orientation": "landscape"})).unwrap();
        assert_eq!(pdf_of(&mut s, json!({})).1, 10);
        // Fit to one page.
        assert_eq!(pdf_of(&mut s, json!({"fitToPage": true})).1, 1);
        s.execute("page.pageSetup", json!({"fitTo": {"width": 1, "height": 2}, "orientation": "portrait"})).unwrap();
        assert_eq!(pdf_of(&mut s, json!({})).1, 2);
        // Manual break and repeated title rows.
        s.execute("page.pageSetup", json!({"scale": 1, "rowBreaks": [11], "titleRows": {"first": 1, "last": 1}})).unwrap();
        let pv = s.execute("file.printPreview", json!({})).unwrap();
        assert_eq!(pv["pageList"][0]["rows"], "1:10");
        // Title row takes one line on later pages: 44 body rows.
        assert_eq!(pv["pageList"][1]["rows"], "11:54");
    }

    #[test]
    fn art_text_prints_as_bent_outlines() {
        let mut s = s();
        s.execute("range.setValues", json!({"range": "A1", "values": [["x"]]})).unwrap();
        let id = s.execute("artText.insert", json!({ "text": "WARPED" })).unwrap()["id"].as_str().unwrap().to_string();
        let (flat, _) = pdf_of(&mut s, json!({}));
        assert!(contains(&flat, "WARPED"), "flat art text prints as text");
        s.execute("drawing.text", json!({ "ids": [id], "warp": "textArchUp" })).unwrap();
        let (bent, _) = pdf_of(&mut s, json!({}));
        assert!(!contains(&bent, "WARPED"), "bent art text prints as outlines, not text");
        assert!(bent.len() > flat.len() + 2000, "{} vs {}", bent.len(), flat.len());
    }

    #[test]
    fn wide_sheet_goes_down_then_over() {
        let mut s = s();
        pin_grid(&mut s);
        s.execute("page.size", json!({"paper": "letter"})).unwrap();
        let rows: Vec<Vec<Json>> = (0..60).map(|r| (0..15).map(|c| json!(r * 100 + c)).collect()).collect();
        s.execute("range.setValues", json!({"range": "A1", "values": rows})).unwrap();
        let pv = s.execute("file.printPreview", json!({})).unwrap();
        // 511.2pt / 48pt = 10 columns per page; 45 rows per page.
        assert_eq!(pv["pages"], 4);
        assert_eq!(pv["pageList"][0]["range"], "A1:J45");
        assert_eq!(pv["pageList"][1]["range"], "A46:J60");
        assert_eq!(pv["pageList"][2]["range"], "K1:O45");
    }

    #[test]
    fn pdf_contains_text_and_header_codes_expand() {
        let mut s = s();
        s.execute("range.setValues", json!({"range": "A1", "values": [["Quarterly Report", null], ["Total", 1234.5]]})).unwrap();
        s.execute("format.bold", json!({"range": "A1"})).unwrap();
        s.execute("page.pageSetup", json!({"header": "&LLeft &A&CMiddle&RPage &P of &N", "footer": "&C&F", "gridlines": true, "headings": true}))
            .unwrap();
        let (pdf, pages) = pdf_of(&mut s, json!({}));
        assert_eq!(pages, 1);
        assert!(contains(&pdf, "(Quarterly Report) Tj"));
        assert!(contains(&pdf, "(1234.5) Tj"));
        assert!(contains(&pdf, "(Left Sheet1) Tj"));
        assert!(contains(&pdf, "(Page 1 of 1) Tj"));
        assert!(contains(&pdf, "(Book1) Tj"));
        assert!(contains(&pdf, "/Helvetica-Bold"));
        let cx = HfContext {
            page: 3,
            pages: 9,
            sheet: "Data".into(),
            file: "b.xlsx".into(),
            date: "1/2/2026".into(),
            time: "9:00 AM".into(),
            ..Default::default()
        };
        let [l, c, r] = expand_header_footer("&L&\"Arial,Bold\"&A &D&C&14&BTitle && more&RP&P+1/&N &T", &cx);
        assert_eq!(l.text, "Data 1/2/2026");
        assert!(l.bold);
        assert_eq!(c.text, "Title & more");
        assert!(c.bold);
        assert_eq!(c.size, Some(14.0));
        assert_eq!(r.text, "P4/9 9:00 AM");
        assert_eq!(expand_header_footer("plain", &cx)[1].text, "plain");
        assert_eq!(expand_header_footer("&", &cx)[1].text, "");
    }

    #[test]
    fn export_writes_file() {
        let mut s = s();
        s.execute("cell.set", json!({"cell": "B2", "input": "hello"})).unwrap();
        let dir = std::env::temp_dir().join(format!("kition-sheet-print-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.pdf");
        let r = s.execute("file.print", json!({"path": path.to_str().unwrap()})).unwrap();
        assert_eq!(r["pages"], 1);
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(contains(&bytes, "(hello) Tj"));
        let _ = std::fs::remove_dir_all(&dir);
        let r = s.execute("file.print", json!({})).unwrap();
        assert!(r["base64"].as_str().unwrap().len() > 100);
    }

    #[test]
    fn rich_sheet_renders() {
        let mut s = Session::new();
        s.execute("file.new", json!({"sample": "sales"})).unwrap();
        s.execute("range.setValues", json!({"range": "H1", "values": [["A long piece of text that overflows into neighbours"]]})).unwrap();
        s.execute("cell.set", json!({"cell": "H3", "input": "Wrapped text across several lines in a narrow cell"})).unwrap();
        s.execute("format.wrapText", json!({"range": "H3"})).unwrap_or_default();
        s.execute("select.set", json!({"range": "J5:K6"})).unwrap();
        s.execute("cell.mergeCenter", json!({})).unwrap();
        s.execute("cell.set", json!({"cell": "J5", "input": "Merged"})).unwrap();
        s.execute("format.borders", json!({"range": "J5:K6", "preset": "outside", "style": "thick"})).unwrap_or_default();
        let all = all_pages(&s);
        let (pdf, pages) = pdf_of(&mut s, json!({"pages": all}));
        assert!(pages >= 1);
        assert!(contains(&pdf, "(Merged) Tj"));
        assert!(contains(&pdf, "(A long piece of text that overflows into neighbours) Tj"));
    }

    #[test]
    fn charts_and_images_are_drawn() {
        let mut s = s();
        s.execute("range.setValues", json!({"range": "A1", "values": [["Fruit", "Qty"], ["Apples", 3], ["Pears", 5]]})).unwrap();
        s.execute("chart.insert", json!({"range": "A1:B3", "kind": "pie"})).unwrap_or_default();
        s.execute("chart.insert", json!({"range": "A1:B3"})).unwrap_or_default();
        // A 2×2 PNG with transparency.
        let mut png = Vec::new();
        let img = image::RgbaImage::from_raw(2, 2, vec![255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 0, 0, 0, 0]).unwrap();
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let d = s.doc_mut().unwrap();
        let wb = std::sync::Arc::make_mut(&mut d.wb);
        let id = wb.next_object_id().unwrap();
        wb.sheet_mut(0).unwrap().images.push(Image {
            id,
            anchor: Anchor {
                cell: CellRef::new(5, 5),
                dx: 0.0,
                dy: 0.0,
                width: 40.0,
                height: 40.0,
                mode: kition_sheet_model::AnchorMode::MoveAndSize,
                one_cell: false,
            },
            data: png.into(),
            awaited: None,
            mime: "image/png".into(),
            alt: String::new(),
            blip_ext: None,
            crop: Default::default(),
            adjust: Default::default(),
        });
        let charts = s.doc().unwrap().wb.active().unwrap().charts.len();
        let (pdf, _) = pdf_of(&mut s, json!({}));
        assert!(contains(&pdf, "/Subtype /Image"));
        assert!(contains(&pdf, "/SMask"));
        if charts > 0 {
            assert!(contains(&pdf, "(Apples) Tj") || contains(&pdf, "(Qty) Tj"));
        }
    }

    #[test]
    fn shapes_draw_their_transparency_as_an_image_and_their_text_in_its_size() {
        let mut s = s();
        s.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
        let shape = |id: u32, col: u32| Shape {
            id,
            kind: ShapeKind::TextBox,
            anchor: Anchor { cell: CellRef::new(2, col), width: 120.0, height: 60.0, ..Default::default() },
            fill: kition_sheet_model::stored::Fill::Solid(kition_sheet_model::stored::Color::rgb(kition_sheet_model::stored::Rgb(0xFF, 0, 0))),
            text: kition_sheet_model::stored::TextBody {
                paragraphs: vec![kition_sheet_model::stored::Paragraph {
                    runs: vec![kition_sheet_model::stored::Run::with(
                        "Big",
                        kition_sheet_model::stored::RunProps { font_size: Some(18.0), ..Default::default() },
                    )],
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        let d = s.doc_mut().unwrap();
        std::sync::Arc::make_mut(&mut d.wb).sheet_mut(0).unwrap().shapes.push(shape(1, 1));
        let (pdf, _) = pdf_of(&mut s, json!({}));
        assert!(!contains(&pdf, "/Subtype /Image"), "an opaque shape is drawn as vectors");
        assert!(contains(&pdf, "(Big) Tj") && contains(&pdf, " 18 Tf"));
        let d = s.doc_mut().unwrap();
        std::sync::Arc::make_mut(&mut d.wb).sheet_mut(0).unwrap().shapes[0].fill = kition_sheet_model::stored::Fill::Solid(
            kition_sheet_model::stored::Color::rgb(kition_sheet_model::stored::Rgb(0xFF, 0, 0)).with_alpha(0.4),
        );
        let (pdf, _) = pdf_of(&mut s, json!({}));
        assert!(contains(&pdf, "/Subtype /Image") && contains(&pdf, "/SMask"), "a see-through shape keeps its transparency");
    }

    #[test]
    fn smartart_diagrams_print_their_drawing_without_prompts() {
        let mut s = s();
        s.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
        let drawing = r#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree><dsp:sp modelId="{S}"><dsp:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></dsp:spPr><dsp:txBody><a:bodyPr/><a:p><a:r><a:rPr sz="1400"/><a:t>Plan</a:t></a:r></a:p><a:p><a:endParaRPr sz="1400"/></a:p></dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>"#;
        let data = r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:ptLst><dgm:pt modelId="{B}"><dgm:prSet phldrT="[Text]" phldr="1"/></dgm:pt></dgm:ptLst><dgm:cxnLst><dgm:cxn modelId="{1}" type="presOf" srcId="{B}" destId="{S}" srcOrd="0" destOrd="1"/></dgm:cxnLst></dgm:dataModel>"#;
        let part = |role: &str, xml: &str| kition_sheet_model::DiagramPart {
            role: role.into(),
            rel_type: String::new(),
            content_type: String::new(),
            ext: "xml".into(),
            data: xml.as_bytes().to_vec().into(),
            awaited: None,
        };
        let diagram = kition_sheet_model::Diagram {
            id: 1,
            anchor: Anchor { cell: CellRef::new(2, 1), width: 240.0, height: 120.0, ..Default::default() },
            name: String::new(),
            parts: vec![part("data", data), part("drawing", drawing)],
            drawing_parts: vec![],
        };
        let d = s.doc_mut().unwrap();
        std::sync::Arc::make_mut(&mut d.wb).sheet_mut(0).unwrap().diagrams.push(diagram);
        let (pdf, _) = pdf_of(&mut s, json!({}));
        assert!(contains(&pdf, "(Plan) Tj") && contains(&pdf, " 14 Tf"), "the diagram's text at its size");
        assert!(!contains(&pdf, "[Text]"), "an empty node's prompt is not printed");
    }

    #[test]
    fn page_setup_edits_settings() {
        let mut s = s();
        let r = s
            .execute(
                "page.pageSetup",
                json!({"paper": "a4", "orientation": "landscape", "margins": {"left": 72, "top": 36, "right": 18}, "centerHorizontally": true, "printArea": "A1:D20", "titleRows": {"first": 1, "last": 2}, "titleColumns": {"first": "A", "last": "A"}, "columnBreaks": ["C"]}),
            )
            .unwrap();
        assert_eq!(r["paper"], "a4");
        // The print settings as stored: margins in points.
        assert_eq!(r["orientation"], "landscape");
        assert_eq!(r["margins"]["left"], 72.0);
        assert_eq!(r["margins"]["right"], 18.0);
        assert_eq!(r["margins"]["top"], 36.0);
        assert_eq!(r["centerHorizontally"], true);
        assert_eq!(r["titleRows"], json!({"first": 1, "last": 2}));
        assert_eq!(r["titleColumns"], json!({"first": "A", "last": "A"}));
        assert_eq!(r["columnBreaks"], json!(["C"]));
        // The answer goes back unchanged.
        let again = s.execute("page.pageSetup", r.clone()).unwrap();
        assert_eq!(again, r);
        // One way to say each setting: the file's short names are refused, naming the setting's.
        let refused = s.execute("page.pageSetup", json!({"fitWidth": 1})).unwrap_err().to_string();
        assert!(refused.contains("fitTo"), "{refused}");
        let refused = s.execute("page.pageSetup", json!({"titleRows": "1:2"})).unwrap_err().to_string();
        assert!(refused.contains("{first, last}"), "{refused}");
        let sh = s.doc().unwrap().wb.active().unwrap().print.clone();
        assert_eq!(sh.print_area, RangeRef::parse("A1:D20"));
        s.execute("page.pageSetup", json!({"printArea": ""})).unwrap();
        assert_eq!(s.doc().unwrap().wb.active().unwrap().print.print_area, None);
        assert!(s.execute("page.pageSetup", json!({"paper": "Napkin"})).is_err());
        assert!(s.execute("page.pageSetup", json!({"orientation": "sideways"})).is_err());
        // Undoable as one step.
        s.execute("edit.undo", json!({})).unwrap();
        assert!(s.doc().unwrap().wb.active().unwrap().print.print_area.is_some());
    }

    /// A window that shows the settings asks for them: Undo after it takes back what was done before.
    /// Case: `regressions/issue-page-setup-sends-what-changed`.
    #[test]
    fn asking_for_the_page_setup_is_no_step_to_undo() {
        let mut s = s();
        let set = s.execute("page.pageSetup", json!({"orientation": "landscape"})).unwrap();
        for asked in [json!({}), json!({"sheet": "Sheet1"})] {
            assert_eq!(s.execute("page.pageSetup", asked).unwrap(), set);
        }
        assert_eq!(s.doc().unwrap().undo.len(), 1);
    }

    /// The heights of the baselines of `text` on its pages, in points from their bottom.
    fn baselines(pdf: &[u8], text: &str) -> Vec<f32> {
        let pdf = String::from_utf8_lossy(pdf);
        let (mut y, mut out) = (0.0, Vec::new());
        for line in pdf.lines() {
            match line.split_whitespace().collect::<Vec<&str>>().as_slice() {
                [_, _, _, _, _, at, "Tm"] => y = at.parse().unwrap(),
                _ if line == format!("({text}) Tj") => out.push(y),
                _ => {}
            }
        }
        out
    }

    /// Text stands as far above the bottom of its cell in a new sheet's rows (14.25 pt) as in
    /// taller ones, and one line of text that may wrap as its neighbours do, as in the grid.
    #[test]
    fn text_stands_on_the_bottom_of_its_cell() {
        let mut s = s();
        s.execute("range.setValues", json!({"range": "A1", "values": [["short", "wraps", "yahei"], ["tall", "", ""]]})).unwrap();
        s.execute("format.fontName", json!({"range": "C1", "fontFamily": "微软雅黑"})).unwrap();
        s.execute("format.wrapText", json!({"range": "B1"})).unwrap();
        s.execute("row.setHeight", json!({"rows": "1:1", "height": 14.25})).unwrap();
        s.execute("row.setHeight", json!({"rows": "2:2", "height": 30})).unwrap();
        let (pdf, _) = pdf_of(&mut s, json!({}));
        let (short, wraps, tall) = (baselines(&pdf, "short"), baselines(&pdf, "wraps"), baselines(&pdf, "tall"));
        assert!((short[0] - tall[0] - 30.0).abs() < 0.1, "{short:?} in a short row, {tall:?} in a tall one 30 pt below");
        assert!((short[0] - wraps[0]).abs() < 0.1, "{short:?}, and {wraps:?} where the text may wrap");
        // A Chinese font hangs lower than the face that stands in for it: 0.34 em, not 0.212.
        let yahei = baselines(&pdf, "yahei");
        assert!((yahei[0] - short[0] - 11.0 * 0.128).abs() < 0.1, "{yahei:?} in 微软雅黑, {short:?} in Calibri");
    }

    /// The parts of `text`, in points from its start, that the clipping of each page leaves to be
    /// seen, read from the pages' content (a text's PDF holds all of it, seen or not).
    fn seen(pdf: &[u8], text: &str, width: f32) -> Vec<[f32; 2]> {
        let pdf = String::from_utf8_lossy(pdf);
        let (mut clips, mut x, mut out) = (vec![(f32::MIN, f32::MAX)], 0.0, Vec::new());
        for line in pdf.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let number = |i: usize| words[i].parse::<f32>().unwrap();
            match words.as_slice() {
                ["q"] => clips.push(*clips.last().unwrap()),
                ["Q"] => drop(clips.pop()),
                [.., "re", "W", "n"] => {
                    let clip = clips.last_mut().unwrap();
                    *clip = (clip.0.max(number(0)), clip.1.min(number(0) + number(2)));
                }
                [_, _, _, _, _, _, "Tm"] => x = number(4),
                _ if line == format!("({text}) Tj") => {
                    let (left, right) = *clips.last().unwrap();
                    out.push([left - x, right - x].map(|at| at.clamp(0.0, width)));
                }
                _ => {}
            }
        }
        out
    }

    /// Whether `parts` are `expected`, to a tenth of a point.
    fn close(parts: &[[f32; 2]], expected: &[[f32; 2]]) -> bool {
        parts.len() == expected.len() && parts.iter().flatten().zip(expected.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.1)
    }

    const TITLE: &str = "Quarterly results of every region, before and after the changes made in the spring";

    /// A new sheet of the grid these cases count by, on Letter paper, with [`TITLE`] in 11 pt
    /// Helvetica (300 to 500 points) in `cell`; and the title's width.
    fn titled(cell: &str) -> (Session, f32) {
        let mut s = s();
        pin_grid(&mut s);
        s.execute("page.size", json!({"paper": "letter"})).unwrap();
        s.execute("cell.set", json!({"cell": cell, "input": TITLE})).unwrap();
        s.execute("format.fontName", json!({"range": cell, "fontFamily": "Helvetica"})).unwrap();
        s.execute("format.fontSize", json!({"range": cell, "fontSize": 11})).unwrap();
        let width = kition_sheet_pdf::text_width(Font::Helvetica, 11.0, TITLE);
        assert!((300.0..500.0).contains(&width), "{width}");
        (s, width)
    }

    /// Case: `regressions/issue-pdf-cut-text`.
    #[test]
    fn text_past_the_last_used_column_prints_as_the_grid_shows_it() {
        let range = |s: &mut Session| s.execute("file.printPreview", json!({})).unwrap()["pageList"][0]["range"].clone();
        // From the first of two used columns, over the empty cells right of them.
        let (mut s, width) = titled("A1");
        s.execute("range.setValues", json!({"range": "A2", "values": [["Region", "Total"], ["North", 12]]})).unwrap();
        let (pdf, pages) = pdf_of(&mut s, json!({}));
        let parts = seen(&pdf, TITLE, width);
        assert!(pages == 1 && close(&parts, &[[0.0, width]]), "{parts:?} of {width}");
        let columns = ((width + 1.5) / 48.0).ceil() as u32;
        assert_eq!(range(&mut s), json!(format!("A1:{}3", kition_sheet_core::col_to_letters(columns - 1))));
        // Text its cell has room for takes no other column.
        s.execute("cell.set", json!({"cell": "A1", "input": "Region"})).unwrap();
        assert_eq!(range(&mut s), "A1:B3");

        // Right-aligned text goes left, centred text both ways.
        for align in ["format.alignRight", "format.alignCenter"] {
            let (mut s, width) = titled("J1");
            s.execute(align, json!({"range": "J1"})).unwrap();
            let parts = seen(&pdf_of(&mut s, json!({})).0, TITLE, width);
            assert!(close(&parts, &[[0.0, width]]), "{align}: {parts:?} of {width}");
        }

        // Over the edge of the page, with the rest on the next one: H, I and J are on the first.
        let (mut s, width) = titled("H1");
        s.execute("cell.set", json!({"cell": "A1", "input": "Region"})).unwrap();
        let (pdf, pages) = pdf_of(&mut s, json!({}));
        let parts = seen(&pdf, TITLE, width);
        assert!(pages == 2 && close(&parts, &[[0.0, 142.5], [142.5, width]]), "{pages} pages, {parts:?} of {width}");
    }

    #[test]
    fn a_print_area_and_a_full_neighbour_still_cut_text() {
        let (mut s, width) = titled("A1");
        let cut_at = |s: &mut Session, params: Json, at: f32| {
            let (pdf, pages) = pdf_of(s, params);
            let parts = seen(&pdf, TITLE, width);
            assert!(pages == 1 && close(&parts, &[[0.0, at]]), "{pages} pages, {parts:?} for {at}");
        };
        // Columns of 48 points, less the cell's padding.
        s.execute("page.pageSetup", json!({"printArea": "A1:C2"})).unwrap();
        cut_at(&mut s, json!({}), 142.5);
        s.execute("page.pageSetup", json!({"printArea": ""})).unwrap();
        cut_at(&mut s, json!({"cells": "A1:B1"}), 94.5);
        s.execute("cell.set", json!({"cell": "B1", "input": "Next"})).unwrap();
        cut_at(&mut s, json!({}), 46.5);
    }

    #[test]
    fn a_font_wider_on_the_page_than_in_the_grid_takes_no_page_of_its_own() {
        // Calibri prints in Helvetica, which is wider: the column fits the text in Calibri.
        let (mut s, width) = titled("A1");
        s.execute("format.fontName", json!({"range": "A1", "fontFamily": "Calibri"})).unwrap();
        s.execute("column.autofitWidth", json!({"cols": "A:A"})).unwrap();
        let fitted = s.doc().unwrap().wb.sheet(0).unwrap().col_width(0) * PX_TO_PT;
        assert!(fitted < width - 10.0, "{fitted} {width}");
        let (pdf, pages) = pdf_of(&mut s, json!({}));
        let parts = seen(&pdf, TITLE, width);
        assert!(pages == 1 && close(&parts, &[[0.0, width]]), "there is room on the page: {parts:?} of {width}");
        // The page is as wide as the column.
        let margin = (612.0 - fitted) / 2.0 - 1.0;
        s.execute("page.pageSetup", json!({"margins": {"left": margin, "right": margin}})).unwrap();
        assert_eq!(pdf_of(&mut s, json!({})).1, 1, "a page for the last letters alone");
    }

    #[test]
    fn hostile_settings_never_panic_and_cap_pages() {
        let mut s = s();
        s.execute("cell.set", json!({"cell": "XFD1048576", "input": "far"})).unwrap();
        s.execute("cell.set", json!({"cell": "A1", "input": "near"})).unwrap();
        s.execute("page.pageSetup", json!({"scale": 4, "margins": {"left": 1440, "right": 1440, "top": 1440, "bottom": 1440}})).unwrap();
        let pv = s.execute("file.printPreview", json!({})).unwrap();
        assert!(pv["pages"].as_u64().unwrap() <= MAX_PAGES as u64);
        assert_eq!(pv["pages"].as_u64().unwrap(), MAX_PAGES as u64);
        let r = s.execute("file.export", json!({"format": "pdf"})).unwrap();
        assert_eq!(r["pages"], MAX_PAGES);
        s.execute("page.pageSetup", json!({"fitTo": {"width": 1, "height": 1}, "titleRows": {"first": 1, "last": 1048576}, "titleColumns": {"first": "A", "last": "XFD"}, "headings": true}))
            .unwrap();
        let pv = s.execute("file.printPreview", json!({})).unwrap();
        assert!(pv["pages"].as_u64().unwrap() <= MAX_PAGES as u64);
        assert!(s.execute("file.export", json!({"format": "pdf", "cells": "A1:C3"})).is_ok());
        assert!(s.execute("file.export", json!({"format": "pdf", "cells": "nope"})).is_err());
        assert!(s.execute("file.export", json!({"format": "pdf", "pages": "some"})).is_err());
        // Empty workbook still prints one blank page.
        let mut e = Session::new();
        e.new_workbook();
        let r = e.execute("file.export", json!({"format": "pdf"})).unwrap();
        assert_eq!(r["pages"], 1);
        let all = all_pages(&e);
        let r = e.execute("file.export", json!({"format": "pdf", "pages": all})).unwrap();
        assert_eq!(r["pages"], 1);
        // Weird row sizes and huge fonts.
        s.execute("page.pageSetup", json!({"fitTo": null, "scale": 0.1, "printArea": "A1:B3", "titleRows": null, "titleColumns": null})).unwrap();
        s.execute("format.fontSize", json!({"range": "A1", "fontSize": 409})).unwrap_or_default();
        assert!(s.execute("file.export", json!({"format": "pdf"})).is_ok());
    }

    #[test]
    fn bands_unit() {
        let b = bands(0, 9, |_| 10.0, |_| 35.0, &[], 100);
        assert_eq!(b, vec![(0, 2), (3, 5), (6, 8), (9, 9)]);
        let b = bands(0, 9, |_| 10.0, |_| 35.0, &[5], 100);
        assert_eq!(b, vec![(0, 2), (3, 4), (5, 7), (8, 9)]);
        // A line larger than the page gets its own band.
        let b = bands(0, 2, |r| if r == 1 { 100.0 } else { 10.0 }, |_| 35.0, &[], 100);
        assert_eq!(b, vec![(0, 0), (1, 1), (2, 2)]);
        assert_eq!(bands(0, 1_000_000, |_| 10.0, |_| 5.0, &[], 3).len(), 3);
        let w = wrap_lines("the quick brown fox jumps", Font::Helvetica, 10.0, 50.0);
        assert!(w.len() >= 2);
        assert!(w.iter().all(|l| kition_sheet_pdf::text_width(Font::Helvetica, 10.0, l) <= 50.0 || !l.contains(' ')));
        let w = wrap_lines("Supercalifragilistic", Font::Helvetica, 10.0, 20.0);
        assert!(w.len() > 2);
    }

    #[test]
    fn rotated_wrapped_text_prints_rotated() {
        // Upright headers over narrow columns (mark sheets) combine rotation with Wrap Text.
        let mut s = s();
        let header = "Term 1 : Drama : Continuous Assessment";
        s.execute("range.setValues", json!({"range": "A1", "values": [[header, header]]})).unwrap();
        s.execute("format.wrapText", json!({"range": "A1:B1", "wrap": true})).unwrap();
        s.execute("format.orientation", json!({"range": "A1", "angle": "up"})).unwrap();
        s.execute("format.orientation", json!({"range": "B1", "angle": "down"})).unwrap();
        s.execute("column.setWidth", json!({"cols": "A:B", "width": 35.25})).unwrap();
        s.execute("row.setHeight", json!({"rows": "1:1", "height": 200.25})).unwrap();
        let (pdf, _) = pdf_of(&mut s, json!({}));
        let pdf = String::from_utf8_lossy(&pdf);
        // The page holds only these two cells, so every text block on it is a piece of a header.
        let blocks: Vec<&str> = pdf.split("BT\n").skip(1).filter(|b| b.contains(" Tj")).collect();
        let up = blocks.iter().filter(|b| b.contains("\n0 1 -1 0 ")).count();
        let down = blocks.iter().filter(|b| b.contains("\n0 -1 1 0 ")).count();
        // Every piece of both headers is rotated, each wrapped along the row height into a few long lines.
        assert_eq!(up + down, blocks.len(), "a header line printed flat: {blocks:?}");
        assert!((1..=3).contains(&up) && (1..=3).contains(&down), "up {up}, down {down}: {blocks:?}");
    }
}
