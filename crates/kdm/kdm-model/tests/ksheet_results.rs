//! `results.json` of a `.ksheet`: the results that a workbook in manual calculation shows.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::{SharedBlobs, new_kdm_state};
use kdm_model::ksheet;
use kition_sheet_core::{CellError, CellRef, Value};
use kition_sheet_model::{CalcMode, Cell, Formula, Workbook};

/// In manual calculation the file has the results that the workbook shows (`results.json`), for the
/// content beside them alone: with another content, and where the entry is no such thing, the
/// formulas are calculated. They are not an entry this build does not know, and a file of another
/// document made of the same workbook (`file.fork`) keeps them.
#[test]
fn the_results_of_manual_calculation_are_those_of_the_content_beside_them() {
    let at = |cell: &str| CellRef::parse(cell).unwrap();
    // A1 is 5; B1 shows a stale 7 of twice that, B2 an error, B3 a text and B4 TRUE.
    let shown = [("B1", Value::Number(7.0)), ("B2", Value::Error(CellError::NA)), ("B3", Value::text("old")), ("B4", Value::Bool(true))];
    let mut workbook = Workbook::new();
    workbook.calc.mode = CalcMode::Manual;
    let sheet = workbook.sheet_mut(0).unwrap();
    sheet.set_cell(at("A1"), Cell::value(Value::Number(5.0)));
    for (cell, value) in &shown {
        let mut held = Cell::value(value.clone());
        held.formula = Some(Formula::new("$A$1*2").into());
        sheet.set_cell(at(cell), held);
    }
    let blobs = SharedBlobs::default();
    let values = |bytes: &[u8]| {
        let read = ksheet::decode(bytes).unwrap();
        shown.each_ref().map(|(cell, _)| read.sheet(0).unwrap().value(at(cell)))
    };
    let held = shown.each_ref().map(|(_, value)| value.clone());
    let calculated = [10.0; 4].map(Value::Number);

    let (kdm_state, _) = new_kdm_state(&workbook, &blobs);
    let bytes = ksheet::save_workbook(&kdm_state, None, &workbook).unwrap();
    assert_eq!(values(&bytes), held);
    let opened = ksheet::open_file(&bytes).unwrap();
    assert_eq!(ksheet::save_workbook(&kdm_state, Some(&opened.base), &workbook).unwrap(), bytes, "saved again: the entry is there once");
    assert_eq!(ksheet::save_file(&kdm_state, Some(&opened.base)).unwrap(), bytes, "saved unchanged, without a workbook");
    assert_eq!(values(&ksheet::save_file(&kdm_state, None).unwrap()), calculated, "a file written without what was read has none");

    // A fork is another document with the same results; the KDM state of another workbook takes none.
    let (fork, _) = new_kdm_state(&workbook, &blobs);
    let forked = ksheet::replace_kdm_state(&bytes, &fork.snapshot().unwrap()).unwrap();
    assert_ne!(ksheet::open_file(&forked).unwrap().base.doc_id(), opened.base.doc_id());
    assert_eq!(values(&forked), held);
    workbook.sheet_mut(0).unwrap().set_cell(at("A1"), Cell::value(Value::Number(6.0)));
    let (other, _) = new_kdm_state(&workbook, &blobs);
    let replaced = ksheet::replace_kdm_state(&bytes, &other.snapshot().unwrap()).unwrap();
    assert_eq!(values(&replaced), [12.0; 4].map(Value::Number));

    // The entry beside another content, and one that does not read.
    let mut parts = kition_sheet_ksheet::read(&ksheet::encode(&other).unwrap()).unwrap();
    parts.extra = kition_sheet_ksheet::read(&bytes).unwrap().extra;
    assert_eq!(values(&kition_sheet_ksheet::write(&parts).unwrap()), [12.0; 4].map(Value::Number));
    let mut parts = kition_sheet_ksheet::read(&bytes).unwrap();
    parts.extra = vec![("results.json".into(), b"[]".to_vec())];
    assert_eq!(values(&kition_sheet_ksheet::write(&parts).unwrap()), calculated);
}
