//! Follow live changes from the selection that existed immediately before receive.
//! Materialized lines can be resolved against the rebased view. Implicit lines
//! use the submitted coordinates, including edits entirely beyond the used area.
use kition_kit::axis::{Axis, AxisMove, CellRect, MoveKind, move_rectangle};
use kition_sheet_engine::Selection;

use super::*;

pub(crate) struct GridPlace {
    sheet: String,
    selection: Selection,
    edit: Option<(String, CellRef)>,
}

impl GridPlace {
    pub(crate) fn capture(doc: &SheetDocument) -> Option<Self> {
        let kdm = doc.session.kdm().filter(|k| k.is_live())?;
        let state = doc.session.active()?;
        let sheet = |si| kdm.model().ids().sheets.get(si).map(|s: &kdm_model::SheetIds| s.object.as_str().to_owned());
        let edit = doc.editing.as_ref().and_then(|_| {
            let (si, cell) = doc.edit_home();
            Some((sheet(si)?, cell))
        });
        Some(Self { sheet: sheet(state.wb.active_sheet)?, selection: state.selection.clone(), edit })
    }

    pub(crate) fn apply(self, doc: &mut SheetDocument, moves: &[AxisMove]) {
        let speculative = doc.session.kdm().and_then(|k| k.display_moves()).map(<[_]>::to_vec);
        let moves = speculative.as_deref().unwrap_or(moves);
        let cell = |scope: &str, c| moved(scope, RangeRef::cell(c), moves).map(|r| r.start);
        let si = |doc: &SheetDocument, scope: &str| doc.session.kdm()?.model().ids().sheets.iter().position(|s| s.object.as_str() == scope);
        if si(doc, &self.sheet) == doc.session.active().map(|s| s.wb.active_sheet) {
            let active = cell(&self.sheet, self.selection.active).unwrap_or_default();
            let anchor = cell(&self.sheet, self.selection.anchor).unwrap_or(active);
            let mut ranges: Vec<_> = self.selection.ranges.into_iter().filter_map(|r| moved(&self.sheet, r, moves)).collect();
            if ranges.is_empty() {
                ranges.push(RangeRef::cell(active));
            }
            if let Some(state) = doc.session.active_mut() {
                state.selection = Selection { active, anchor, ranges };
            }
        }
        if let Some((scope, mut at)) = self.edit
            && doc.editing.is_some()
        {
            for m in moves.iter().filter(|m| m.scope == scope) {
                let i = if m.axis == Axis::Rows { at.row } else { at.col };
                if m.kind == MoveKind::Delete && i >= m.at && i - m.at < m.count {
                    doc.editing = None;
                    doc.edit_home = None;
                    doc.preedit = None;
                    doc.point = None;
                    doc.hint_pick = 0;
                    doc.notify("Another editor removed the object you were editing.");
                    return;
                }
                if let Some(r) = moved(&scope, RangeRef::cell(at), std::slice::from_ref(m)) {
                    at = r.start;
                }
            }
            if let Some(index) = si(doc, &scope) {
                doc.edit_home = Some((index, at));
            }
        }
    }
}

fn moved(sheet: &str, r: RangeRef, moves: &[AxisMove]) -> Option<RangeRef> {
    let mut rect = CellRect { scope: sheet.into(), rows: [r.start.row, r.end.row + 1], cols: [r.start.col, r.end.col + 1] };
    for m in moves {
        if (m.axis == Axis::Rows && r.is_full_cols()) || (m.axis == Axis::Columns && r.is_full_rows()) {
            continue;
        }
        rect = move_rectangle(&rect, m).ok()??;
    }
    Some(RangeRef::new(
        CellRef::new(rect.rows[0].min(MAX_ROWS - 1), rect.cols[0].min(MAX_COLS - 1)),
        CellRef::new((rect.rows[1] - 1).min(MAX_ROWS - 1), (rect.cols[1] - 1).min(MAX_COLS - 1)),
    ))
}
