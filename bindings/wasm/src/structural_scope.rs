//! Geometry shared by the editor and agent lease requests.
use super::*;

fn line_range(rows: bool, first: u32, last: u32) -> RangeRef {
    if rows { RangeRef::rows(first, last.min(MAX_ROWS - 1)) } else { RangeRef::cols(first, last.min(MAX_COLS - 1)) }
}

pub(super) fn rectangle(sid: &str, r: RangeRef) -> String {
    json!({"type":"range","sheet":sid,"rows":[r.start.row,r.end.row+1],"cols":[r.start.col,r.end.col+1]}).to_string()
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
        let union = |a: RangeRef, b: RangeRef| a.union(&b);
        let bounds = |rows, spans: Vec<(u32, u32)>| spans.into_iter().map(|(a, b)| line_range(rows, a, b)).reduce(union);
        let range = match command {
            "row.insert" | "column.insert" | "row.delete" | "column.delete" => {
                let rows = command.starts_with("row.");
                let blocks =
                    sheet::line_blocks(&self.session, params, if rows { Axis::Rows } else { Axis::Cols }, command.ends_with("insert")).ok()?;
                blocks.into_iter().map(|(at, n)| line_range(rows, at, at.saturating_add(n - 1))).reduce(union)?
            }
            "cell.insert" | "cell.delete" => match params["shift"].as_str().unwrap_or(if command == "cell.insert" { "down" } else { "up" }) {
                "row" | "entireRow" => RangeRef::rows(target.start.row, target.end.row),
                "column" | "entireColumn" => RangeRef::cols(target.start.col, target.end.col),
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
                bounds(rows, format::line_targets(&self.session, params, rows).ok()?)?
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
            "data.filter" => {
                if let Some(table) = sheet.table_at(state.selection.active) {
                    table.range
                } else if let Some(f) = &sheet.autofilter {
                    sheet.rows.iter().filter(|(_, v)| v.hidden).fold(f.range, |r, (row, _)| r.union(&RangeRef::rows(*row, *row)))
                } else {
                    data::data_range(&self.session, params).ok()?
                }
            }
            "data.filterBy" | "data.clearFilter" | "data.reapply" => {
                let selected = data::named_scope(&self.session, params).ok().flatten();
                data::filter_scopes(sheet)
                    .into_iter()
                    .filter(|f| {
                        let named = selected.as_ref().is_some_and(|s| s.table == f.table);
                        if command != "data.reapply" && selected.as_ref().is_some_and(|s| s.table.is_some()) {
                            named
                        } else {
                            named || f.table.is_none() || !f.criteria.is_empty()
                        }
                    })
                    .map(|f| RangeRef::rows((f.range.start.row + 1).min(f.range.end.row), f.range.end.row))
                    .reduce(union)?
            }
            "view.freezePanes" | "view.freezeTopRow" | "view.freezeFirstColumn" | "view.unfreezePanes" => {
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
            "edit.paste" | "edit.pasteSpecial" => edit::paste_area(&self.session, params, command == "edit.paste").ok()?,
            "edit.moveCells" => {
                let from = area("from").unwrap_or(selected);
                let to = area("to")?.start;
                from.union(&RangeRef::new(to, to.offset_clamped(i64::from(from.height() - 1), i64::from(from.width() - 1))))
            }
            "cell.mergeCenter" | "cell.mergeAcross" | "cell.merge" | "cell.unmerge" => {
                sheet.merges.iter().filter(|m| target.intersects(m)).fold(target, |r, m| r.union(m))
            }
            _ => return None,
        };
        Some(rectangle(sid, range))
    }
}
