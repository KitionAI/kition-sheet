//! Outline levels discover detail boundaries; cell values are unrelated.
use crate::{
    SheetDocument, ids,
    place::{merged, premise, window},
};
use kition_kit::Under;
use serde_json::{Value, json};

impl SheetDocument {
    pub(crate) fn outline_premises(&self, command: &str, params: &Value, si: usize) -> Result<Option<Under>, String> {
        if !matches!(command, "data.group" | "data.ungroup" | "data.hideDetail" | "data.showDetail") {
            return Ok(None);
        }
        let (rows, first, last) = kition_sheet_engine::cmd::data::outline_lines(&self.session, params).map_err(crate::engine_error)?;
        let state = self.doc_state()?;
        let Some(sheet) = state.wb.sheet(si) else { return Ok(None) };
        let Some(axes) = state.kdm().and_then(|kdm| kdm.model().ids().sheets.get(si)) else { return Ok(None) };
        let (map, lines, kind) = if rows { (&sheet.rows, &axes.rows, "row") } else { (&sheet.cols, &axes.cols, "column") };
        if last.saturating_sub(first) >= 100_000 || lines.get(last as usize).is_none() {
            return Ok(None);
        }
        let detail = matches!(command, "data.hideDetail" | "data.showDetail");
        let group = detail.then(|| kition_sheet_engine::cmd::data::detail_lines(map, first, last)).flatten();
        let (lo, hi) = group.unwrap_or((first, last));
        if hi.saturating_sub(lo) >= 100_000 {
            return Ok(None);
        }
        let sid = ids::sheet_tool_id(sheet);
        let mut under = Under::default();
        under.objects.push(json!(sid));
        under.premises.push(premise(sid.clone(), ["props.protection"]));
        let start = if group.is_some() { lo.saturating_sub(1) } else { first };
        let end = if group.is_some() { hi.saturating_add(1) } else { last };
        window(&mut under, &sid, if rows { "rows" } else { "columns" }, start as usize, end as usize + 1);
        for index in start..=end {
            let Some(raw) = lines.get(index as usize) else {
                // A new level beyond materialized axes changes the boundary window.
                continue;
            };
            let hidden = if detail {
                group.is_some() && index >= lo && index <= hi
            } else {
                command == "data.ungroup" && map.get(&index).is_none_or(|info| info.outline <= 1)
            };
            let mut fields = vec!["~outline"];
            if hidden {
                fields.push("~hidden");
            }
            under.premises.push(premise(format!("{kind}:{raw}"), fields).positions(["index"]));
        }
        merged(&mut under);
        Ok(Some(under))
    }
}
