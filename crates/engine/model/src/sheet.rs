//! Worksheets.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kition_sheet_core::{CellRef, RangeRef, Value};
use serde::{Deserialize, Serialize};

use crate::cell::{Cell, CellPicture};
use crate::features::*;
use crate::identities::SheetIdentities;
use crate::store::CellStore;
use crate::style::{Color, StyleId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Visibility {
    #[default]
    Visible,
    Hidden,
    VeryHidden,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub name: String,
    /// The workbook's own number for the sheet (`sheetId` in an `.xlsx`): unique in the workbook,
    /// from 1, and kept through renames, moves, saves and reopens, so the sheet can be named by it
    /// (task card C4/C5/C6-sheet). 0 until the workbook numbers it ([`crate::Workbook::number_sheets`]).
    #[serde(default)]
    pub sheet_id: u32,
    /// Saved row/column identities, in live axis order. Populated from the KDM state at save.
    #[serde(default)]
    pub identities: SheetIdentities,
    pub cells: CellStore,
    /// Static pictures are sparse rich content. Ordinary cells carry no picture pointer.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", with = "picture_map")]
    pub cell_pictures: BTreeMap<CellRef, Arc<CellPicture>>,
    /// Values spilled by dynamic-array formulas (maintained by calc), keyed by cell.
    #[serde(skip)]
    pub spill: BTreeMap<CellRef, Value>,
    /// Anchor → spill range.
    #[serde(skip)]
    pub spill_ranges: BTreeMap<CellRef, RangeRef>,
    /// Formula cells caught in a circular reference at the last calculation (maintained by calc).
    /// With iterative calculation off they show 0.
    #[serde(skip)]
    pub circular: BTreeSet<CellRef>,
    pub cols: BTreeMap<u32, LineInfo>,
    pub rows: BTreeMap<u32, LineInfo>,
    /// Default column width and row height in pixels at 96 dpi (written in points).
    #[serde(with = "crate::forms::px_pt")]
    pub default_col_width: f32,
    #[serde(with = "crate::forms::px_pt")]
    pub default_row_height: f32,
    pub merges: Vec<RangeRef>,
    /// Frozen rows and columns (top/left).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freeze: Option<(u32, u32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_color: Option<Color>,
    pub visibility: Visibility,
    pub show_gridlines: bool,
    /// The gridlines' colour (0xRRGGBB) when not the automatic grey (the gridline
    /// colour option, saved with the sheet's view).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_color: Option<u32>,
    pub show_headings: bool,
    pub show_formulas: bool,
    pub show_zeros: bool,
    pub right_to_left: bool,
    pub zoom: u16,
    pub cond_formats: Vec<CondFormat>,
    pub validations: Vec<Validation>,
    pub tables: Vec<Table>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autofilter: Option<AutoFilter>,
    #[serde(with = "crate::cellmap")]
    pub comments: BTreeMap<CellRef, Comment>,
    #[serde(with = "crate::cellmap")]
    pub hyperlinks: BTreeMap<CellRef, Hyperlink>,
    pub charts: Vec<Chart>,
    pub images: Vec<Image>,
    pub shapes: Vec<Shape>,
    /// Form controls, kept from the file (see [`FormControl`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub form_controls: Vec<FormControl>,
    /// Smart graphics, kept from the file (see [`Diagram`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagrams: Vec<Diagram>,
    pub sparklines: Vec<Sparkline>,
    /// Pivot tables whose output lives on this sheet.
    #[serde(default)]
    pub pivots: Vec<PivotTable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<SheetProtection>,
    pub print: PrintSettings,
    /// Last selection and scroll position, saved with the file.
    pub view_active: CellRef,
    pub view_top_left: CellRef,
    /// The outline levels the file reserves room for (`outlineLevelRow`, `outlineLevelCol`)
    /// beyond what its grouped rows and columns need; `None`: just what they need.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_levels: Option<(u8, u8)>,
    /// What leads from the sheet to parts of the file Sheet does not model (see [`crate::kept`]).
    #[serde(default, skip_serializing_if = "crate::SheetKept::is_empty")]
    pub kept: crate::SheetKept,
}

/// A new sheet's column width and row height, in pixels at 96 dpi
/// (51.75 pt by 14.25 pt).
pub const DEFAULT_COL_WIDTH: f32 = 69.0;
pub const DEFAULT_ROW_HEIGHT: f32 = 19.0;

impl Sheet {
    pub fn new(name: impl Into<String>) -> Sheet {
        Sheet {
            name: name.into(),
            sheet_id: 0,
            identities: Default::default(),
            cells: CellStore::new(),
            cell_pictures: BTreeMap::new(),
            spill: BTreeMap::new(),
            spill_ranges: BTreeMap::new(),
            circular: BTreeSet::new(),
            cols: BTreeMap::new(),
            rows: BTreeMap::new(),
            default_col_width: DEFAULT_COL_WIDTH,
            default_row_height: DEFAULT_ROW_HEIGHT,
            merges: vec![],
            freeze: None,
            tab_color: None,
            visibility: Visibility::Visible,
            show_gridlines: true,
            grid_color: None,
            show_headings: true,
            show_formulas: false,
            show_zeros: true,
            right_to_left: false,
            zoom: 100,
            cond_formats: vec![],
            validations: vec![],
            tables: vec![],
            autofilter: None,
            comments: BTreeMap::new(),
            hyperlinks: BTreeMap::new(),
            charts: vec![],
            images: vec![],
            shapes: vec![],
            form_controls: vec![],
            diagrams: vec![],
            sparklines: vec![],
            pivots: vec![],
            protection: None,
            print: PrintSettings::default(),
            view_active: CellRef::default(),
            view_top_left: CellRef::default(),
            outline_levels: None,
            kept: crate::SheetKept::default(),
        }
    }

    pub fn cell(&self, c: CellRef) -> Option<&Cell> {
        self.cells.get(c)
    }
    /// Displayed value of a cell: its own value, or a spilled value.
    pub fn value(&self, c: CellRef) -> Value {
        match self.cells.get(c) {
            Some(cell) if !cell.value.is_empty() || cell.formula.is_some() => cell.value.clone(),
            _ => self.spill.get(&c).cloned().unwrap_or(Value::Empty),
        }
    }
    pub fn value_ref(&self, c: CellRef) -> Option<&Value> {
        match self.cells.get(c) {
            Some(cell) if !cell.value.is_empty() || cell.formula.is_some() => Some(&cell.value),
            _ => self.spill.get(&c),
        }
    }
    pub fn style_id(&self, c: CellRef) -> StyleId {
        if let Some(cell) = self.cells.get(c) {
            return cell.style;
        }
        if let Some(s) = self.rows.get(&c.row).and_then(|r| r.style) {
            return s;
        }
        self.cols.get(&c.col).and_then(|r| r.style).unwrap_or_default()
    }
    pub fn set_value(&mut self, c: CellRef, v: Value) {
        let style = self.style_id(c);
        self.set_cell(c, Cell { value: v, formula: None, style, rich: None });
    }
    /// Replaces content, removing any picture at this address. Style-only edits use set_style.
    pub fn set_cell(&mut self, c: CellRef, cell: Cell) {
        self.cell_pictures.remove(&c);
        self.cells.set(c, cell);
    }
    pub fn remove_cell(&mut self, c: CellRef) -> Option<Cell> {
        self.cell_pictures.remove(&c);
        self.cells.remove(c)
    }
    /// Removes content in a range; returns scalar cells, with pictures removed from the side map.
    pub fn take_cells(&mut self, range: RangeRef) -> Vec<(CellRef, Cell)> {
        self.cell_pictures.retain(|c, _| !range.contains(*c));
        self.cells.take_range(range)
    }
    /// Pictures retain a scalar fallback for calculation and unsupported consumers.
    pub fn set_picture(&mut self, c: CellRef, picture: Arc<CellPicture>) {
        let style = self.style_id(c);
        self.cells.set(c, Cell { value: Value::Error(kition_sheet_core::CellError::Value), formula: None, style, rich: None });
        self.cell_pictures.insert(c, picture);
    }
    pub fn input_text(&self, c: CellRef) -> String {
        if self.cell_pictures.contains_key(&c) { String::new() } else { self.cell(c).map(Cell::input_text).unwrap_or_default() }
    }
    pub fn set_style(&mut self, c: CellRef, style: StyleId) {
        let mut cell = self.cells.get(c).cloned().unwrap_or_default();
        cell.style = style;
        self.cells.set(c, cell);
    }

    // ---- geometry

    pub fn col_width(&self, col: u32) -> f32 {
        match self.cols.get(&col) {
            Some(i) if i.hidden => 0.0,
            Some(LineInfo { size: Some(w), .. }) => *w,
            _ => self.default_col_width,
        }
    }
    pub fn row_height(&self, row: u32) -> f32 {
        match self.rows.get(&row) {
            Some(i) if i.hidden => 0.0,
            Some(LineInfo { size: Some(h), .. }) => *h,
            _ => self.default_row_height,
        }
    }
    pub fn is_row_hidden(&self, row: u32) -> bool {
        self.rows.get(&row).is_some_and(|r| r.hidden)
    }
    /// Whether a filter hid the row ([`LineInfo::filtered`]).
    pub fn is_row_filtered(&self, row: u32) -> bool {
        self.rows.get(&row).is_some_and(|r| r.hidden && r.filtered)
    }
    pub fn is_col_hidden(&self, col: u32) -> bool {
        self.cols.get(&col).is_some_and(|r| r.hidden)
    }
    /// Y offset (points) of the top of `row`.
    pub fn row_top(&self, row: u32) -> f64 {
        let mut y = row as f64 * self.default_row_height as f64;
        for (r, info) in self.rows.range(..row) {
            let _ = r;
            let h = if info.hidden { 0.0 } else { info.size.unwrap_or(self.default_row_height) };
            y += h as f64 - self.default_row_height as f64;
        }
        y
    }
    pub fn col_left(&self, col: u32) -> f64 {
        let mut x = col as f64 * self.default_col_width as f64;
        for (_, info) in self.cols.range(..col) {
            let w = if info.hidden { 0.0 } else { info.size.unwrap_or(self.default_col_width) };
            x += w as f64 - self.default_col_width as f64;
        }
        x
    }
    /// The sheet's rows and columns, none of them hidden: what a picture that is sized with its cells has its size on.
    pub fn all_shown(&self) -> Sheet {
        let shown = |lines: &BTreeMap<u32, LineInfo>| lines.iter().map(|(at, line)| (*at, LineInfo { hidden: false, ..*line })).collect();
        let (default_row_height, default_col_width) = (self.default_row_height, self.default_col_width);
        Sheet { rows: shown(&self.rows), cols: shown(&self.cols), default_row_height, default_col_width, ..Sheet::new("") }
    }
    /// Where a picture shows, points: its left and top edges, its width and its height. One that is sized with its cells is
    /// less by the hidden rows and columns it lies on, and nothing of it is left where all of them are.
    pub fn shown_box(&self, a: &Anchor) -> (f64, f64, f64, f64) {
        let (mut dx, mut dy) = (f64::from(a.dx), f64::from(a.dy));
        let (mut width, mut height) = (f64::from(a.width.max(0.0)), f64::from(a.height.max(0.0)));
        if a.mode == AnchorMode::MoveAndSize {
            (dx, width) = shown_span(&self.cols, self.default_col_width.into(), a.cell.col, dx, width);
            (dy, height) = shown_span(&self.rows, self.default_row_height.into(), a.cell.row, dy, height);
        }
        (self.col_left(a.cell.col) + dx, self.row_top(a.cell.row) + dy, width, height)
    }
    /// The anchor of a picture that shows as large as `a` says: when it is sized with its cells, its size is that and the
    /// hidden rows and columns in between.
    pub fn whole_anchor(&self, a: Anchor) -> Anchor {
        if a.mode != AnchorMode::MoveAndSize {
            return a;
        }
        let all = self.all_shown();
        let (x, y) = (self.col_left(a.cell.col) + f64::from(a.dx), self.row_top(a.cell.row) + f64::from(a.dy));
        let (col, row) = (self.col_at(x + f64::from(a.width.max(0.0))), self.row_at(y + f64::from(a.height.max(0.0))));
        let wide = |sheet: &Sheet| sheet.col_left(col) - sheet.col_left(a.cell.col);
        let high = |sheet: &Sheet| sheet.row_top(row) - sheet.row_top(a.cell.row);
        Anchor { width: a.width + (wide(&all) - wide(self)) as f32, height: a.height + (high(&all) - high(self)) as f32, ..a }
    }
    /// Row containing y (points from the top), clamped.
    pub fn row_at(&self, y: f64) -> u32 {
        line_at(y, self.default_row_height as f64, &self.rows, kition_sheet_core::MAX_ROWS)
    }
    pub fn col_at(&self, x: f64) -> u32 {
        line_at(x, self.default_col_width as f64, &self.cols, kition_sheet_core::MAX_COLS)
    }

    /// The merged range containing `c`, if any.
    pub fn merge_at(&self, c: CellRef) -> Option<RangeRef> {
        self.merges.iter().find(|m| m.contains(c)).copied()
    }
    pub fn table_at(&self, c: CellRef) -> Option<&Table> {
        self.tables.iter().find(|t| t.range.contains(c))
    }
    pub fn used_range(&self) -> Option<RangeRef> {
        let mut r = self.cells.used_range();
        // A cell can hold a picture and nothing else.
        for held in self.spill_ranges.values().copied().chain(self.cell_pictures.keys().map(|c| RangeRef::cell(*c))) {
            r = Some(r.map_or(held, |x| x.union(&held)));
        }
        r
    }
    /// The last row of `range` with something in it: a value, a formula, a spilled value or a picture.
    /// The array of the formula at `except` counts for nothing.
    pub fn last_row_in(&self, range: RangeRef, except: Option<CellRef>) -> Option<u32> {
        self.cells.last_row_in(range).into_iter().chain(self.held_in(range, except).map(|r| r.end.row)).max()
    }
    /// The last column of `range` with something in it.
    pub fn last_col_in(&self, range: RangeRef, except: Option<CellRef>) -> Option<u32> {
        self.cells.last_col_in(range).into_iter().chain(self.held_in(range, except).map(|r| r.end.col)).max()
    }
    /// The spilled values and pictures in `range`, as far as they are in it.
    fn held_in(&self, range: RangeRef, except: Option<CellRef>) -> impl Iterator<Item = RangeRef> + '_ {
        let arrays = self.spill_ranges.iter().filter(move |(at, _)| Some(**at) != except).map(|(_, r)| *r);
        arrays.chain(self.cell_pictures.keys().map(|c| RangeRef::cell(*c))).filter_map(move |r| r.intersection(&range))
    }
    pub fn is_protected(&self) -> bool {
        self.protection.is_some()
    }
}

/// Prefix sums over the custom-sized lines of an axis: O(log n) position ↔ line lookups even
/// when every row has an explicit height (common in imported files).
#[derive(Clone, Debug, Default)]
pub struct LineIndex {
    default: f64,
    max: u32,
    /// (line, start position of that line, its size), sorted by line.
    lines: Vec<(u32, f64, f64)>,
}

impl LineIndex {
    pub fn new(custom: &BTreeMap<u32, LineInfo>, default: f32, max: u32) -> LineIndex {
        let default = default as f64;
        let mut lines = Vec::with_capacity(custom.len());
        let mut pos = 0.0;
        let mut prev = 0u32;
        for (&line, info) in custom {
            pos += (line - prev) as f64 * default;
            let size = if info.hidden { 0.0 } else { info.size.map_or(default, |s| s as f64) };
            lines.push((line, pos, size));
            pos += size;
            prev = line + 1;
        }
        LineIndex { default, max, lines }
    }
    /// Start position of `line`.
    pub fn start(&self, line: u32) -> f64 {
        match self.lines.binary_search_by(|e| e.0.cmp(&line)) {
            Ok(i) => self.lines.get(i).map_or(0.0, |e| e.1),
            Err(0) => line as f64 * self.default,
            Err(i) => match self.lines.get(i - 1) {
                Some(&(l, p, s)) => p + s + (line - l - 1) as f64 * self.default,
                None => line as f64 * self.default,
            },
        }
    }
    /// The line containing `pos`.
    pub fn at(&self, pos: f64) -> u32 {
        if pos <= 0.0 {
            return 0;
        }
        // Last custom line starting at or before pos.
        let i = self.lines.partition_point(|e| e.1 <= pos);
        let (base_line, base_pos) = match i.checked_sub(1).and_then(|k| self.lines.get(k)) {
            Some(&(l, p, s)) => {
                if pos < p + s {
                    return l.min(self.max - 1);
                }
                (l + 1, p + s)
            }
            None => (0, 0.0),
        };
        if self.default <= 0.0 {
            return base_line.min(self.max - 1);
        }
        let k = ((pos - base_pos) / self.default).floor();
        let r = base_line as f64 + k;
        if r >= self.max as f64 { self.max - 1 } else { r as u32 }
    }
}

/// Inverse of the cumulative size along an axis with sparse custom sizes.
/// Of a length that starts `into` line `first` and is `length` long with every line shown: how far into the line it starts as
/// the lines show, and how long it is.
fn shown_span(lines: &BTreeMap<u32, LineInfo>, default: f64, first: u32, into: f64, length: f64) -> (f64, f64) {
    let end = into + length;
    let (mut next, mut top, mut lost) = (first, 0.0, 0.0);
    for (&line, info) in lines.range(first..) {
        top += f64::from(line - next) * default;
        if top >= end {
            break;
        }
        let size = info.size.map_or(default, f64::from);
        if info.hidden {
            lost += (end.min(top + size) - into.max(top)).max(0.0);
        }
        (next, top) = (line + 1, top + size);
    }
    (if lines.get(&first).is_some_and(|line| line.hidden) { 0.0 } else { into }, (length - lost).max(0.0))
}

fn line_at(pos: f64, default: f64, custom: &BTreeMap<u32, LineInfo>, max: u32) -> u32 {
    if pos <= 0.0 {
        return 0;
    }
    let mut start_pos = 0.0; // position of line `idx`
    let mut idx: u32 = 0;
    for (&line, info) in custom.iter() {
        // Lines idx..line have default size.
        let span = (line - idx) as f64 * default;
        if pos < start_pos + span {
            let k = ((pos - start_pos) / default).floor() as u32;
            return (idx + k).min(max - 1);
        }
        start_pos += span;
        let size = if info.hidden { 0.0 } else { info.size.map_or(default, |s| s as f64) };
        if pos < start_pos + size {
            return line.min(max - 1);
        }
        start_pos += size;
        idx = line + 1;
    }
    if default <= 0.0 {
        return idx.min(max - 1);
    }
    let k = ((pos - start_pos) / default).floor();
    let r = idx as f64 + k;
    if r >= max as f64 { max - 1 } else { r as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_index_matches_linear() {
        let mut s = Sheet::new("S");
        for r in (0..5000).step_by(3) {
            s.rows.insert(r, LineInfo { size: Some(10.0 + (r % 7) as f32), hidden: r % 11 == 0, ..Default::default() });
        }
        let idx = LineIndex::new(&s.rows, s.default_row_height, kition_sheet_core::MAX_ROWS);
        for r in [0u32, 1, 2, 3, 4, 100, 999, 4998, 5000, 6000] {
            assert!((idx.start(r) - s.row_top(r)).abs() < 1e-6, "start {r}");
        }
        for y in [0.0, 5.0, 33.3, 1000.0, 47_000.0, 90_000.0] {
            assert_eq!(idx.at(y), s.row_at(y), "at {y}");
        }
    }

    #[test]
    fn geometry() {
        let mut s = Sheet::new("S");
        // Rows 20 px tall and columns 64 px wide where none has its own size.
        s.default_row_height = 20.0;
        s.default_col_width = 64.0;
        assert_eq!(s.row_top(3), 60.0);
        s.rows.insert(1, LineInfo { size: Some(40.0), ..Default::default() });
        s.rows.insert(2, LineInfo { hidden: true, ..Default::default() });
        assert_eq!(s.row_top(1), 20.0);
        assert_eq!(s.row_top(2), 60.0);
        assert_eq!(s.row_top(3), 60.0);
        assert_eq!(s.row_top(4), 80.0);
        assert_eq!(s.row_at(10.0), 0);
        assert_eq!(s.row_at(30.0), 1);
        assert_eq!(s.row_at(59.0), 1);
        assert_eq!(s.row_at(61.0), 3);
        assert_eq!(s.row_at(85.0), 4);
        assert_eq!(s.col_at(1e12), kition_sheet_core::MAX_COLS - 1);
        assert_eq!(s.col_at(-5.0), 0);
        assert_eq!(s.col_left(2), 128.0);
    }
}

// CellRef is a struct, so encode the sparse map as entries for JSON as well as other formats.
mod picture_map {
    use super::*;
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(map: &BTreeMap<CellRef, Arc<CellPicture>>, serializer: S) -> Result<S::Ok, S::Error> {
        map.iter().collect::<Vec<_>>().serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeMap<CellRef, Arc<CellPicture>>, D::Error> {
        Ok(Vec::<(CellRef, Arc<CellPicture>)>::deserialize(deserializer)?.into_iter().collect())
    }
}
