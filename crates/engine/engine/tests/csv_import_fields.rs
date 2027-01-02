//! `data.fromTextCsv` keeps what a text file's fields say: a date, a time, a percentage and an amount
//! of money with the number format they are written in, and as text what only might be a number or a
//! date; a file's letters are read in the encoding it was saved in.
#![allow(clippy::unwrap_used, clippy::panic)]

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::{DocState, Session, io};
use kition_sheet_model::{Sheet, Workbook};
use serde_json::json;

/// The new sheet of an import.
fn imported(params: serde_json::Value, command: &str) -> (Workbook, Sheet) {
    let mut s = Session::new();
    s.add_document(DocState::new(Workbook::new(), None, "Accounts".into()));
    let made = s.execute(command, params).unwrap();
    let wb = (*s.doc().unwrap().wb).clone();
    let sheet = wb.sheet(wb.sheet_index(made["sheet"].as_str().unwrap()).unwrap()).unwrap().clone();
    (wb, sheet)
}

/// Each field of a one-column file under its header: what its cell holds and its number format.
fn fields(fields: &[&str]) -> Vec<(Value, String)> {
    let text = std::iter::once("Field").chain(fields.iter().copied()).collect::<Vec<_>>().join("\n");
    let (wb, sheet) = imported(json!({ "text": text }), "data.fromTextCsv");
    (1..=fields.len() as u32)
        .map(|row| {
            let at = CellRef::new(row, 0);
            (sheet.value(at), wb.styles.get(sheet.style_id(at)).num_fmt.as_str().to_string())
        })
        .collect()
}

#[test]
fn a_date_a_time_and_a_percentage_keep_their_formats() {
    let given = ["2026-03-04", "3/4/2026", "3/4/26", "4-Mar-26", "10:30", "9:05:07 PM", "3/4/2026 10:30", "12%", "12.5%", "$3.50", "12.5"];
    let formats: Vec<String> = fields(&given)
        .into_iter()
        .map(|(value, format)| {
            assert!(value.as_f64().is_some(), "{value:?} is a number");
            format
        })
        .collect();
    let expected =
        ["yyyy-mm-dd", "m/d/yyyy", "m/d/yyyy", "d-mmm-yy", "h:mm", "h:mm:ss AM/PM", "m/d/yyyy h:mm", "0%", "0.00%", "\"$\"#,##0.00", "General"];
    assert_eq!(formats, expected);
}

#[test]
fn what_only_might_be_a_number_or_a_date_stays_text() {
    let given = [
        "00123",
        "12345678901234567",
        "6222020000012345678",
        "1e5",
        "1-2",
        "3/4",
        "1-2-3",
        "01-02-03",
        "4-Mar",
        "Mar-26",
        "3/2026",
        "1.2.2026",
        "16:9",
        "1-2 10:30",
        "5 PM",
        "2026年11月",
    ];
    for (given, (value, format)) in given.iter().zip(fields(&given)) {
        assert_eq!((value, format.as_str()), (Value::text(*given), "General"), "{given}");
    }
}

#[test]
fn a_file_is_read_in_the_encoding_it_was_saved_in() {
    for (bytes, word) in [
        (b"Place,Visits\nCaf\xE9 M\xFCnchen,20\n".as_slice(), "Caf\u{e9} M\u{fc}nchen"),
        (b"Place,Visits\n\xB1\xB1\xBE\xA9,20\n", "\u{5317}\u{4eac}"),
        (b"\xFF\xFEP\0l\0a\0c\0e\0\n\0O\0s\0l\0o\0\n\0", "Oslo"),
    ] {
        let (_, sheet) = imported(json!({ "base64": io::base64_encode(bytes) }), "data.getData");
        assert_eq!(sheet.value(CellRef::new(1, 0)), Value::text(word));
    }
}
