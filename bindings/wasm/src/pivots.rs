//! What the editor's field panel reads of a pivot table: the one the active cell is in
//! (`inspect().pivotInfo`), and every item of a field (`editor.pivotItems`).

use std::collections::HashSet;

use kition_sheet_engine::core::CellRef;
use kition_sheet_engine::model::{PivotDateGroup, Sheet};
use kition_sheet_engine::pivot::{distinct_labels, read_source};
use serde_json::{Value as Json, json};

use crate::SheetDocument;

/// The most items of a field that are listed: as many as the engine tells apart.
const MAX_ITEMS: usize = 100_000;

/// The pivot table `cell` is in, its report filters' cells included; null outside them all.
pub(crate) fn info(sheet: &Sheet, cell: CellRef) -> Json {
    let found = sheet.pivots.iter().find(|pivot| pivot.last_range.map_or(pivot.anchor == cell, |range| range.contains(cell)));
    found.map_or(Json::Null, |pivot| {
        json!({
            "id": pivot.id,
            "name": pivot.name,
            "sheet": sheet.name,
            "range": pivot.last_range.map(|range| range.a1()),
            "source": pivot.source,
        })
    })
}

impl SheetDocument {
    /// `editor.pivotItems {pivot, field}`: `{items, selected}`, every item of the field as the table
    /// labels it (a grouped date's groups), in order, and those the table shows; `null` for all of them.
    pub(crate) fn pivot_items(&self, params: &Json) -> Result<Json, String> {
        let id = params.get("pivot").and_then(Json::as_u64).ok_or("`pivot` is a pivot table's id")?;
        let field = params.get("field").and_then(Json::as_str).ok_or("`field` is a source field's name")?;
        let wb = &self.doc_state()?.wb;
        let (index, pivot) = wb
            .sheets
            .iter()
            .enumerate()
            .find_map(|(index, sheet)| sheet.pivots.iter().find(|pivot| u64::from(pivot.id) == id).map(|pivot| (index, pivot)))
            .ok_or("There's no such pivot table.")?;
        let source = read_source(wb, &pivot.source, index)?;
        let column = source.col(field).ok_or_else(|| format!("no field `{field}` in the source data"))?;
        let axis = pivot.rows.iter().chain(&pivot.columns).find(|held| held.source_col.eq_ignore_ascii_case(field));
        let group = axis.map_or(PivotDateGroup::None, |held| held.date_group);
        // Numbers that are shown alike are one here: a filter names its items by what is shown.
        let mut listed = HashSet::new();
        let mut items = distinct_labels(wb, &source, column, group, MAX_ITEMS);
        items.retain(|item| listed.insert(item.to_lowercase()));
        let filter = pivot.filters.iter().find(|held| held.source_col.eq_ignore_ascii_case(field));
        Ok(json!({
            "items": items,
            "selected": filter.and_then(|held| held.selected.as_ref()),
        }))
    }
}
