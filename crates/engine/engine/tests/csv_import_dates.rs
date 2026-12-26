//! `data.fromTextCsv` puts a date in as the same day whichever day the workbook counts from.

use kition_sheet_core::DateSystem;
use kition_sheet_core::date::serial_from_ymd;
use kition_sheet_engine::{DocState, Session};
use kition_sheet_model::Workbook;
use serde_json::json;

#[test]
fn an_imported_date_is_the_same_day_in_both_date_systems() {
    for system in [DateSystem::D1900, DateSystem::D1904] {
        let mut wb = Workbook::new();
        wb.date_system = system;
        let mut s = Session::new();
        s.add_document(DocState::new(wb, None, "Accounts".into()));
        s.execute("data.fromTextCsv", json!({ "text": "Day,Paid\n2026-03-04,10", "sheet": "Bank" })).unwrap();
        let wb = &s.doc().unwrap().wb;
        let sheet = wb.sheet(wb.sheet_index("Bank").unwrap()).unwrap();
        let day = sheet.value(kition_sheet_core::CellRef::parse("A2").unwrap()).as_f64();
        assert_eq!(day, serial_from_ymd(system, 2026, 3, 4), "{system:?}");
    }
}
