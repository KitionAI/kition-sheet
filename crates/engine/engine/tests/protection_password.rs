//! A protection's password is in the saved workbook: one set here as a file holds it, one the file
//! came with as it was, and none once the sheet or the workbook is no longer protected.

use kition_sheet_engine::Session;
use kition_sheet_model::SheetProtection;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "cell.set", json!({"cell": "A1", "input": "1"}));
    s
}

/// The workbook saved as `.xlsx` and opened again.
fn reopened(s: &Session) -> Session {
    let bytes = kition_sheet_engine::io::save_bytes(&s.doc().unwrap().wb, "Book.xlsx").unwrap();
    let (wb, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &bytes).unwrap();
    let mut s = Session::new();
    s.add_document(kition_sheet_engine::DocState::new(wb, None, "Book.xlsx".into()));
    s
}

fn protection(s: &Session) -> Option<SheetProtection> {
    s.doc().unwrap().wb.sheet(0).unwrap().protection.clone()
}

#[test]
fn a_password_set_here_is_asked_for_after_the_file_is_opened_again() {
    let mut s = session();
    run(&mut s, "sheet.protect", json!({"password": "password", "sort": true}));
    let mut s = reopened(&s);
    assert_eq!(protection(&s).unwrap().password_hash, Some(0x83AF), "the hash a file holds of it");
    assert!(protection(&s).unwrap().sort);
    for wrong in [json!({}), json!({"password": "Password"}), json!({"password": ""})] {
        assert!(s.execute("sheet.unprotect", wrong.clone()).is_err(), "{wrong}");
    }
    // Through a second save too.
    let mut s = reopened(&s);
    run(&mut s, "sheet.unprotect", json!({"password": "password"}));
    assert_eq!(protection(&reopened(&s)), None);
    // Protected again without one: none is left from before.
    run(&mut s, "sheet.protect", json!({}));
    assert_eq!(protection(&reopened(&s)).unwrap().password_hash, None);
}

#[test]
fn a_salted_password_stays_until_the_protection_is_changed_here() {
    let mut s = session();
    let element = r#"<sheetProtection algorithmName="SHA-512" hashValue="q8qX/w==" saltValue="xYz0AA==" spinCount="100000"/>"#;
    let mut wb = (*s.doc().unwrap().wb).clone();
    let sheet = wb.sheet_mut(0).unwrap();
    sheet.kept.xml.push(element.into());
    sheet.protection = Some(SheetProtection { password_hash: sheet.kept.password(), select_locked: true, ..Default::default() });
    s.doc_mut().unwrap().wb = std::sync::Arc::new(wb);
    // Editing and saving leaves it.
    run(&mut s, "sheet.insert", json!({"name": "Notes"}));
    let mut s = reopened(&reopened(&s));
    let sheet = s.doc().unwrap().wb.sheet(0).unwrap().clone();
    assert_eq!(sheet.kept.xml, [element]);
    assert_eq!(sheet.protection.unwrap().password_hash, sheet.kept.password());
    // Taken off and put on again with another, the new one is in the file.
    run(&mut s, "sheet.unprotect", json!({"sheet": 0}));
    run(&mut s, "sheet.protect", json!({"sheet": 0, "password": "password"}));
    let s = reopened(&s);
    assert_eq!(protection(&s).unwrap().password_hash, Some(0x83AF));
    assert!(s.doc().unwrap().wb.sheet(0).unwrap().kept.xml.is_empty());
}

#[test]
fn a_workbook_unprotected_here_does_not_get_its_old_password_back() {
    let mut s = session();
    let mut wb = (*s.doc().unwrap().wb).clone();
    let element = r#"<workbookProtection workbookPassword="CC1A" lockStructure="1"/>"#;
    wb.kept.workbook_xml.push(element.into());
    wb.protected_structure = true;
    s.doc_mut().unwrap().wb = std::sync::Arc::new(wb);
    let mut s = reopened(&s);
    assert_eq!(s.doc().unwrap().wb.kept.workbook_xml, [element]);
    run(&mut s, "workbook.protect", json!({"protectedStructure": false}));
    run(&mut s, "workbook.protect", json!({"protectedStructure": true}));
    let s = reopened(&s);
    assert!(s.doc().unwrap().wb.protected_structure);
    assert!(s.doc().unwrap().wb.kept.workbook_xml.is_empty());
}

/// The number an earlier version keeps in a `.ksheet` for a password: the upper 48 bits are those of
/// today's, the 16 below them others.
#[test]
fn a_password_an_earlier_version_set_still_opens() {
    for (password, number) in [("password", 13673201569219849307u64), ("Kition 2026", 2604328372393000374), ("密码", 12530167711443373798)] {
        let mut s = session();
        run(&mut s, "sheet.protect", json!({"password": password}));
        assert_eq!(protection(&s).unwrap().password_hash.unwrap() >> 16, number >> 16, "{password}");
        let mut wb = (*s.doc().unwrap().wb).clone();
        wb.sheet_mut(0).unwrap().protection.as_mut().unwrap().password_hash = Some(number);
        let mut s = Session::new();
        s.add_document(kition_sheet_engine::DocState::new(wb, None, "Book.ksheet".into()));
        let (snapshot, blobs) = (s.snapshot().unwrap(), s.blobs().unwrap());
        let mut s = Session::new();
        s.open_snapshot(&snapshot, blobs).unwrap();
        assert_eq!(protection(&s).unwrap().password_hash, Some(number));
        for wrong in [json!({}), json!({"password": "Password"}), json!({"password": ""})] {
            assert!(s.execute("sheet.unprotect", wrong.clone()).is_err(), "{wrong}");
        }
        run(&mut s, "sheet.unprotect", json!({"password": password}));
        assert_eq!(protection(&s), None);
    }
}

/// A file is given the 16 bits of a password or none, never other bits, which would lock the sheet
/// for good.
#[test]
fn bits_that_are_no_password_are_not_written() {
    let mut s = session();
    run(&mut s, "sheet.protect", json!({"password": "password"}));
    let mut wb = (*s.doc().unwrap().wb).clone();
    wb.sheet_mut(0).unwrap().protection.as_mut().unwrap().password_hash = Some(0x1234_5678_9ABC_1234);
    s.doc_mut().unwrap().wb = std::sync::Arc::new(wb);
    assert_eq!(protection(&reopened(&s)).unwrap().password_hash, None);
}
