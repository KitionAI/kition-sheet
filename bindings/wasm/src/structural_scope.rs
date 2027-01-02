//! Geometry shared by the editor and agent lease requests.
use super::*;

fn line_range(rows: bool, first: u32, last: u32) -> RangeRef {
    if rows { RangeRef::rows(first, last.min(MAX_ROWS - 1)) } else { RangeRef::cols(first, last.min(MAX_COLS - 1)) }
}

pub(super) fn rectangle(sid: &str, r: RangeRef) -> String {
    json!({"type":"range","sheet":sid,"rows":[r.start.row,r.end.row+1],"cols":[r.start.col,r.end.col+1]}).to_string()
}

// Only the editor sees this collection. It acquires each ordinary host range
// before running the command and releases earlier grants if one is refused.
fn scopes(mut parts: Vec<String>) -> Option<String> {
    parts.sort_unstable();
    parts.dedup();
    match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(json!(parts).to_string()),
    }
}

pub(super) fn line_scopes(sid: &str, rows: bool, spans: impl IntoIterator<Item = (u32, u32)>) -> Option<String> {
    scopes(spans.into_iter().map(|(a, b)| rectangle(sid, line_range(rows, a, b))).collect())
}

impl SheetDocument {
    pub(super) fn structural_scope(&self, command: &str, params: &Json, si: usize, sid: &str) -> Option<String> {
        use kition_sheet_engine::cmd::{data, edit, format, sheet};
        use kition_sheet_engine::formula::adjust::Axis;
        let state = self.session.active()?;
        let sheet = state.wb.sheet(si)?;
        let selected = state.selection.current();
        let area = |key: &str| params[key].as_str().and_then(crate::place::area);
        let target = area("range").unwrap_or(selected);
        let range = match command {
            "row.insert" | "column.insert" | "row.delete" | "column.delete" => {
                let rows = command.starts_with("row.");
                let blocks =
                    sheet::line_blocks(&self.session, params, if rows { Axis::Rows } else { Axis::Cols }, command.ends_with("insert")).ok()?;
                return line_scopes(sid, rows, blocks.into_iter().map(|(at, n)| (at, at.saturating_add(n - 1))));
            }
            "cell.insert" | "cell.delete" => match params["shift"].as_str().unwrap_or(if command == "cell.insert" { "down" } else { "up" }) {
                "row" => RangeRef::rows(target.start.row, target.end.row),
                "column" => RangeRef::cols(target.start.col, target.end.col),
                "left" | "right" => RangeRef::new(target.start, CellRef::new(target.end.row, MAX_COLS - 1)),
                _ => RangeRef::new(target.start, CellRef::new(MAX_ROWS - 1, target.end.col)),
            },
            "row.setHeight"
            | "row.autofitHeight"
            | "row.hide"
            | "row.show"
            | "column.setWidth"
            | "column.autofitWidth"
            | "column.hide"
            | "column.show" => {
                let rows = command.starts_with("row.");
                return line_scopes(sid, rows, format::line_targets(&self.session, params, rows).ok()?);
            }
            "column.setDefaultWidth" => RangeRef::all(),
            "data.group" | "data.ungroup" | "data.showDetail" | "data.hideDetail" => {
                let (rows, mut a, mut b) = data::outline_lines(&self.session, params).ok()?;
                if command.ends_with("Detail") {
                    let info = if rows { &sheet.rows } else { &sheet.cols };
                    let level = info.range(a..=b).map(|(_, v)| v.outline).max().unwrap_or(0);
                    if level > 0 {
                        while a > 0 && info.get(&(a - 1)).is_some_and(|v| v.outline >= level) {
                            a -= 1;
                        }
                        while info.get(&(b + 1)).is_some_and(|v| v.outline >= level) {
                            b += 1;
                        }
                    }
                }
                line_range(rows, a, b)
            }
            "data.sort" | "data.sortAscending" | "data.sortDescending" => data::data_range(&self.session, params).ok()?,
            "data.advancedFilter" => {
                let list = area("range").unwrap_or_else(|| kition_sheet_engine::selection::current_region(sheet, state.selection.active));
                if let Some(dest) = params["copyTo"].as_str() {
                    let (dest_sheet, target) = kition_sheet_engine::cmd::whatif::parse_range(&state.wb, dest, command).ok()?;
                    let id = self.session.kdm()?.model().ids().sheets.get(dest_sheet)?.object.as_str();
                    let end = target.start.offset_clamped(i64::from(list.height() - 1), i64::from(list.width() - 1));
                    return Some(rectangle(id, RangeRef::new(target.start, end)));
                }
                RangeRef::rows((list.start.row + 1).min(list.end.row), list.end.row)
            }
            "data.filter" => {
                if let Some(table) = sheet.table_at(area("range").map_or(state.selection.active, |range| range.start)) {
                    table.range
                } else if let Some(f) = &sheet.autofilter {
                    let mut parts = vec![rectangle(sid, f.range)];
                    parts.extend(sheet.rows.iter().filter(|(_, v)| v.hidden).map(|(&row, _)| rectangle(sid, RangeRef::rows(row, row))));
                    return scopes(parts);
                } else {
                    data::data_range(&self.session, params).ok()?
                }
            }
            "data.filterBy" | "data.clearFilter" | "data.reapply" => {
                let selected = data::named_scope(&self.session, params).ok().flatten();
                let mut affected: Vec<_> = data::filter_scopes(sheet)
                    .into_iter()
                    .filter(|f| {
                        let named = selected.as_ref().is_some_and(|s| s.table == f.table);
                        if command != "data.reapply" && selected.as_ref().is_some_and(|s| s.table.is_some()) {
                            named
                        } else {
                            named || f.table.is_none() || !f.criteria.is_empty()
                        }
                    })
                    .map(|f| rectangle(sid, RangeRef::rows((f.range.start.row + 1).min(f.range.end.row), f.range.end.row)))
                    .collect();
                if command == "data.clearFilter" && selected.as_ref().is_none_or(|s| s.table.is_none()) {
                    affected.extend(data::left_filtered(sheet).into_iter().map(|(first, last)| rectangle(sid, RangeRef::rows(first, last))));
                }
                if command == "data.filterBy" && selected.is_none() {
                    let list = data::data_range(&self.session, &json!({})).ok()?;
                    affected.push(rectangle(sid, RangeRef::rows(list.start.row, list.end.row)));
                }
                return scopes(affected);
            }
            "view.freezeRows" | "view.freezeColumns" | "view.freezePanes" | "view.freezeTopRow" | "view.freezeFirstColumn" | "view.unfreezePanes" => {
                return Some(json!({"type":"item","sheet":sid,"id":format!("{sid}/frozen-panes")}).to_string());
            }
            "table.resize" => {
                let table = params["table"]
                    .as_str()
                    .and_then(|name| sheet.tables.iter().find(|t| t.name.eq_ignore_ascii_case(name)))
                    .or_else(|| sheet.table_at(state.selection.active))?;
                table.range.union(&target)
            }
            "edit.fillDown" | "edit.fillUp" | "edit.fillRight" | "edit.fillLeft" => {
                let mut r = if target.is_full_cols() || target.is_full_rows() { sheet.used_range()?.intersection(&target)? } else { target };
                match command {
                    "edit.fillDown" if r.height() > 1 => r.start.row += 1,
                    "edit.fillUp" if r.height() > 1 => r.end.row -= 1,
                    "edit.fillRight" if r.width() > 1 => r.start.col += 1,
                    "edit.fillLeft" if r.width() > 1 => r.end.col -= 1,
                    _ => {}
                }
                r
            }
            "edit.fillSeries" => {
                let mut dest = target;
                let across = params["direction"].as_str().map_or(target.width() > target.height(), |d| d == "rows");
                if across {
                    dest.start.col = dest.start.col.saturating_add(1).min(dest.end.col);
                } else {
                    dest.start.row = dest.start.row.saturating_add(1).min(dest.end.row);
                }
                dest
            }
            "edit.smartFill" => {
                let (first, last) = kition_sheet_engine::fill::smart_fill_rows(sheet, target.start);
                RangeRef::new(CellRef::new(first, target.start.col), CellRef::new(last, target.start.col))
            }
            "edit.autoFill" => {
                let src = area("source").unwrap_or(target);
                let dest = area("target")?;
                let mut r = dest;
                if src.start.col <= dest.start.col && src.end.col >= dest.end.col {
                    if src.start.row <= dest.start.row && src.end.row < dest.end.row {
                        r.start.row = r.start.row.max(src.end.row + 1);
                    }
                    if src.end.row >= dest.end.row && src.start.row > dest.start.row {
                        r.end.row = r.end.row.min(src.start.row - 1);
                    }
                }
                if src.start.row <= dest.start.row && src.end.row >= dest.end.row {
                    if src.start.col <= dest.start.col && src.end.col < dest.end.col {
                        r.start.col = r.start.col.max(src.end.col + 1);
                    }
                    if src.end.col >= dest.end.col && src.start.col > dest.start.col {
                        r.end.col = r.end.col.min(src.start.col - 1);
                    }
                }
                r
            }
            "edit.paste" | "edit.pasteSpecial" => {
                let sheets = &self.session.kdm()?.model().ids().sheets;
                let (areas, merges) = edit::paste_reach(&self.session, self.lease_clipboard(params), params, command == "edit.paste").ok()?;
                let mut parts = Vec::new();
                for (i, r) in &areas {
                    parts.push(rectangle(sheets.get(*i)?.object.as_str(), *r));
                }
                // A pasted merged area takes the place of whole areas, past the pasted cells too.
                if let Some((i, r)) = areas.first() {
                    let id = sheets.get(*i)?.object.as_str();
                    let gone = state.wb.sheet(*i)?.merges.iter().filter(|m| !r.contains_range(m) && merges.iter().any(|new| new.intersects(m)));
                    parts.extend(gone.map(|m| rectangle(id, *m)));
                }
                return scopes(parts);
            }
            "edit.moveCells" => {
                let from = area("from").unwrap_or(selected);
                // Whole rows land from the first column on, whole columns from the first row on.
                let mut to = area("to")?.start;
                if from.is_full_rows() {
                    to.col = 0;
                } else if from.is_full_cols() {
                    to.row = 0;
                }
                let mut dest = RangeRef::new(to, to.offset_clamped(i64::from(from.height() - 1), i64::from(from.width() - 1)));
                if let Some(insert) = params["insert"].as_str()
                    && !from.is_full_rows()
                    && !from.is_full_cols()
                {
                    if insert == "down" {
                        dest.end.row = MAX_ROWS - 1;
                    } else {
                        dest.end.col = MAX_COLS - 1;
                    }
                }
                let mut parts = vec![rectangle(sid, dest)];
                if params["copy"] != true {
                    parts.push(rectangle(sid, from));
                }
                // A merged area that comes along takes the place of whole areas, past the block's edge too.
                let gone = edit::replaced_merges(sheet, from, to, params["copy"] == true, params["insert"].as_str());
                let gone = gone.iter().filter(|m| !dest.contains_range(m));
                parts.extend(gone.map(|m| rectangle(sid, *m)));
                return scopes(parts);
            }
            "cell.mergeCenter" | "cell.mergeAcross" | "cell.merge" | "cell.unmerge" => {
                let ranges = kition_sheet_engine::cmd::target_ranges(&self.session, params).ok()?;
                let mut parts = Vec::new();
                for target in ranges {
                    parts.push(rectangle(sid, target));
                    parts.extend(sheet.merges.iter().filter(|m| target.intersects(m) && !target.contains_range(m)).map(|m| rectangle(sid, *m)));
                }
                return scopes(parts);
            }
            _ => return None,
        };
        Some(rectangle(sid, range))
    }
}
