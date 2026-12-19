//! What the kit saves (`kit.json` `formats`): `.ksheet` (its own, Q1), `.xlsx`, `.xlsm` with its macros (its VBA
//! project is written back as it was, kit-data sheet.md Q2 and Q4), and `.xltx` as a template (owner 2026-12-19); the
//! other formats are read.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_headless::KitInfo;

#[test]
fn xlsx_and_xlsm_are_saved_and_the_rest_read() {
    let kit = KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_sheet_kit::EDITOR_STATE).unwrap();
    assert_eq!(kit.saves, ["ksheet", "xlsx", "xlsm", "xltx"], "{:?}", kit.saves);
    assert!(kit.formats.iter().any(|(id, extensions)| id == "xlsm" && extensions == &["xlsm"]), "{:?}", kit.formats);
}
