//! A workbook that opens only with a password (engine contract E25): it says so, opens with the
//! password, keeps it over edits, saves and a file read again, and is never written open to anybody.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::testing::check_password;
use kition_kit::{KitDocument, OpenError};
use kition_office_core::encryption::{decrypt, encrypt_with_spin_count};
use kition_sheet_engine::io::base64_decode;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const NAME: &str = "Salaries.xlsx";
const PASSWORD: &str = "open sesame 7";

fn set(doc: &mut SheetDocument, cell: &str, value: &str) {
    doc.execute("cell.set", json!({ "cell": cell, "input": value })).unwrap();
}

fn value(doc: &mut SheetDocument, cell: &str) -> Value {
    doc.execute("cell.get", json!({ "cell": cell })).unwrap()["value"].clone()
}

fn plain() -> Vec<u8> {
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap();
    set(&mut doc, "A1", "Ann");
    set(&mut doc, "B1", "4200");
    doc.save(None).unwrap()
}

/// A workbook another program protected with [`PASSWORD`].
fn encrypted() -> Vec<u8> {
    encrypt_with_spin_count(&plain(), PASSWORD, 1_000).unwrap()
}

fn opened(file: &[u8]) -> SheetDocument {
    SheetDocument::open_with_password(NAME, file, Some(PASSWORD)).unwrap()
}

/// The file opens with [`PASSWORD`], and without it says that it wants one.
fn stays_locked(file: &[u8]) -> SheetDocument {
    assert!(SheetDocument::file_encrypted(NAME, file));
    assert!(matches!(SheetDocument::open_with_password(NAME, file, None), Err(OpenError::PasswordRequired)));
    opened(file)
}

#[test]
fn a_file_asks_for_its_password_and_opens_with_it() {
    let file = encrypted();
    check_password::<SheetDocument>(NAME, &file, PASSWORD).unwrap();
    let mut doc = opened(&file);
    assert_eq!((value(&mut doc, "A1"), value(&mut doc, "B1")), (json!("Ann"), json!(4200.0)));
}

#[test]
fn a_file_without_a_password_opens_with_any() {
    let file = plain();
    assert!(!SheetDocument::file_encrypted(NAME, &file) && !SheetDocument::file_encrypted("old.csv", b"a,b\n1,2"));
    let mut doc = SheetDocument::open_with_password(NAME, &file, Some(PASSWORD)).unwrap();
    assert!(!doc.encrypted() && !doc.dirty());
    set(&mut doc, "A2", "Ben");
    assert!(!SheetDocument::file_encrypted(NAME, &doc.save(None).unwrap()), "a password nobody set is not the workbook's");
}

#[test]
fn an_edited_workbook_is_saved_under_its_password() {
    let mut doc = stays_locked(&encrypted());
    set(&mut doc, "A2", "Ben");
    let saved = doc.save(None).unwrap();
    doc.mark_saved();
    assert!(doc.encrypted() && !doc.dirty());
    let mut again = stays_locked(&saved);
    assert_eq!((value(&mut again, "A1"), value(&mut again, "A2")), (json!("Ann"), json!("Ben")));
    assert!(!format!("{}{}", again.inspect().unwrap(), again.execute("file.properties", json!({})).unwrap()).contains(PASSWORD));

    // Another program saved the file: read again, it is still under its password.
    set(&mut again, "A3", "Cleo");
    let theirs = again.save(None).unwrap();
    assert!(doc.reconcile_reread(&opened(&theirs)).unwrap());
    assert!(doc.encrypted() && !doc.dirty());
    assert_eq!(value(&mut stays_locked(&doc.save(None).unwrap()), "A3"), json!("Cleo"));
}

/// A file read again that has a password now, or none any more, is what the workbook is saved as; a save
/// that was under way with what it had before may still reach the file.
#[test]
fn a_file_read_again_brings_the_password_it_has() {
    let (locked, plain) = (encrypted(), plain());
    for (before, now, stays) in [(&plain, &locked, true), (&locked, &plain, false)] {
        let open = |file: &[u8]| SheetDocument::open_with_password(NAME, file, Some(PASSWORD)).unwrap();
        let mut doc = open(before);
        set(&mut doc, "A1", "Ann");
        doc.save(None).unwrap();
        assert!(doc.reconcile_reread(&open(now)).unwrap());
        assert_eq!(doc.encrypted(), stays);
        doc.mark_saved();
        assert!(doc.dirty(), "the file is the one of the save, under another password");
        assert_eq!(SheetDocument::file_encrypted(NAME, &doc.save(None).unwrap()), stays);
        doc.mark_saved();
        assert!(!doc.dirty());
    }
}

/// Everybody could read a file of a format that has no place for the password. A copy as an Excel
/// workbook has it.
#[test]
fn a_format_without_a_password_is_not_written() {
    let mut doc = opened(&encrypted());
    for name in ["Salaries.ksheet", "Salaries.csv", "Salaries.json", "Salaries.html"] {
        for refused in [doc.save(Some(name)).unwrap_err(), doc.bytes_as(name).unwrap_err()] {
            assert!(refused.contains("only with its password") && refused.contains(".xlsx") && !refused.contains(PASSWORD), "{name}: {refused}");
        }
    }
    stays_locked(&doc.save(Some("Copy.xlsx")).unwrap());
    stays_locked(&doc.bytes_as("Copy.xlsm").unwrap());
    for (command, params) in
        [("file.saveCopy", json!({})), ("file.export", json!({ "format": "xlsx" })), ("file.export", json!({ "format": "xltx" }))]
    {
        let answer = doc.execute(command, params).unwrap();
        stays_locked(&base64_decode(answer["data"].as_str().unwrap()).unwrap());
    }
}

/// What a host stored of the workbook would hold it in the clear (document data D21): none is taken for a
/// file that opens only with a password.
#[test]
fn a_stored_state_opens_no_encrypted_file() {
    let file = encrypted();
    let mut doc = opened(&file);
    let (snapshot, blobs) = (doc.snapshot().unwrap(), doc.blobs().unwrap());
    assert!(SheetDocument::open_with_kdm_state(NAME, &file, &snapshot, &blobs).is_err());
    assert!(SheetDocument::open_with_kdm_state_keeping(NAME, &file, &snapshot, &blobs, true).is_err());
}

/// An encrypted file that holds something else than a workbook says what it is.
#[test]
fn what_is_inside_is_told_once_it_is_open() {
    let file = encrypt_with_spin_count(b"%PDF-1.7 not a workbook", PASSWORD, 1_000).unwrap();
    assert_eq!(decrypt(&file, Some(PASSWORD)).unwrap(), b"%PDF-1.7 not a workbook");
    let Err(OpenError::Unreadable(why)) = SheetDocument::open_with_password(NAME, &file, Some(PASSWORD)) else { panic!("it opens") };
    assert!(why.contains("a PDF document"), "{why}");
}
