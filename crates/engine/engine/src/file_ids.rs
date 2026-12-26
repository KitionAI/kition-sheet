//! The object ids an Excel file of a workbook carries (`kition_sheet_xlsx`'s identity part), as the
//! workbook is now: the one projection of its KDM state for every file made of it, its own, a copy
//! and an export. The ids the workbook was read with name what the file held then.

use std::collections::HashMap;
use std::sync::Arc;

use kdm_model::SheetSession;
use kdm_model::kition_kit::kdm::{KdmError, ObjectId};
use kdm_model::kition_kit::session::sha256_hex;
use kition_sheet_core::{CellRef, MAX_COLS, MAX_ROW_IDS};
use kition_sheet_model::{CellIdentity, SheetIdentities, Workbook};
use serde_json::json;

use crate::{EngineError, Result};

/// `wb`, the workbook that `kdm` holds, as a file of it holds it: with the ids its objects have there.
pub fn with_ids(wb: &Workbook, kdm: Option<&SheetSession>) -> Result<Workbook> {
    let error = |error: KdmError| EngineError::Other(error.to_string());
    let mut wb = wb.clone();
    let Some(kdm) = kdm else { return Ok(wb) };
    // The document the file is a copy of (Q5).
    wb.identities.document = Some(kdm.doc_id().to_string());
    wb.identities.names = kdm.model().ids().names.iter().map(ToString::to_string).collect();
    for (sheet, ids) in wb.sheets.iter_mut().zip(&kdm.model().ids().sheets) {
        let sheet = Arc::make_mut(sheet);
        // Of a sheet with every column in use, a column that is inserted pushes the last one out: a file
        // has ids for the lines a sheet can have.
        let most = [MAX_ROW_IDS as usize, MAX_COLS as usize];
        let (own_rows, own_cols) = (ids.rows.iter().take(most[0]), ids.cols.iter().take(most[1]));
        let rows: HashMap<_, _> = own_rows.clone().enumerate().map(|(index, id)| (id.as_str(), index as u32)).collect();
        let cols: HashMap<_, _> = own_cols.clone().enumerate().map(|(index, id)| (id.as_str(), index as u32)).collect();
        // The rows past those have ids by the sheet's and their place, which would be those that others had
        // before rows were inserted: such a sheet has another id in the file.
        let object = match ids.rows.get(most[0]) {
            Some(first) => format!("sheet:{}", sha256_hex(format!("{} {first}", ids.object).as_bytes())),
            None => ids.object.to_string(),
        };
        sheet.identities = SheetIdentities {
            object,
            axes: [own_rows.map(ToString::to_string).collect(), own_cols.map(ToString::to_string).collect()],
            tombstones: Default::default(),
            cells: Default::default(),
            tables: sheet.tables.iter().map(|table| table.id).collect(),
            pivots: sheet.pivots.iter().map(|pivot| pivot.id).collect(),
            drawings: sheet
                .shapes
                .iter()
                .map(|shape| shape.id)
                .zip(&ids.shapes)
                .chain(sheet.charts.iter().map(|chart| chart.id).zip(&ids.charts))
                .chain(sheet.images.iter().map(|image| image.id).zip(&ids.images))
                .map(|(id, object)| (id, object.to_string()))
                .collect(),
        };
        for ((field, gone), most) in ["rows", "columns"].iter().zip(&mut sheet.identities.tombstones).zip(most) {
            let mut live = 0;
            for (index, object) in kdm.kdm_state().list(&ids.object, field).map_err(error)?.iter().enumerate() {
                if kdm.kdm_state().get(object, "gone").ok() == Some(json!(true)) {
                    gone.insert(index, object.to_string());
                } else {
                    live += 1;
                }
                // Nothing stands before a line past the last one that has an id.
                if live > most {
                    break;
                }
            }
        }
        let entries = kdm.kdm_state().map_entries(&ids.object, "cells").map_err(error)?;
        let cells = entries.iter().filter_map(|(key, value)| {
            let object = value.as_str()?;
            let at = key.match_indices(':').find_map(|(i, _)| Some(CellRef::new(*rows.get(key.get(..i)?)?, *cols.get(key.get(i + 1..)?)?)))?;
            let id = ObjectId::from_string(object);
            let field = |name| kdm.kdm_state().get(&id, name).ok().and_then(|value| value.as_str().map(str::to_owned));
            Some((at.a1(), CellIdentity { object: object.to_owned(), by: field("by"), key: field("key") }))
        });
        // All at once: one by one they would come in no order.
        sheet.identities.cells = cells.collect();
    }
    Ok(wb)
}
