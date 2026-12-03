//! What the kit saves (`kit.json` `formats`): `.xlsx` is edited and saved; `.xlsm` opens to read
//! until its macros are written back (kit-data sheet.md Q2), like the other read-only formats.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_headless::KitInfo;

#[test]
fn xlsx_is_saved_and_xlsm_is_read_only() {
    let kit = KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_sheet_kit::EDITOR_STATE).unwrap();
    assert!(kit.saves.iter().any(|id| id == "xlsx"), "{:?}", kit.saves);
    assert!(!kit.saves.iter().any(|id| id == "xlsm"), "{:?}", kit.saves);
    assert!(kit.formats.iter().any(|(id, extensions)| id == "xlsm" && extensions == &["xlsm"]), "{:?}", kit.formats);
}
