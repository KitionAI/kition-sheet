//! A drop-down list's typed entries are one quoted text in the rule and in the saved file
//! (`"Yes,No"`): Excel refuses to open a workbook that holds them bare.

use std::io::Read as _;

use kition_sheet_engine::Session;
use kition_sheet_engine::io::{open_bytes, save_bytes};
use serde_json::json;

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

/// Gives G2 the list `value` and answers what the rule keeps.
fn list(s: &mut Session, value: &str) -> String {
    s.execute("data.validation", json!({"range": "G2", "kind": "list", "value": value})).unwrap();
    s.doc().unwrap().wb.sheet(0).unwrap().validations.last().unwrap().f1.clone()
}

/// The text of the saved file's `formula1`.
fn saved_formula(s: &Session) -> String {
    let bytes = save_bytes(&s.doc().unwrap().wb, "Book.xlsx").unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut xml).unwrap();
    let from = xml.find("<formula1>").unwrap() + "<formula1>".len();
    let to = xml.find("</formula1>").unwrap();
    xml[from..to].replace("&quot;", "\"").replace("&apos;", "'")
}

fn accepts(s: &mut Session, input: &str) -> bool {
    s.execute("data.validate", json!({"cell": "G2", "input": input})).unwrap()["ok"] == json!(true)
}

#[test]
fn a_typed_list_is_saved_as_quoted_text() {
    for (typed, quoted, entry) in [
        ("Yes,No", "\"Yes,No\"", "No"),
        ("a,b,c", "\"a,b,c\"", "b"),
        ("是,否", "\"是,否\"", "否"),
        ("1,2,3", "\"1,2,3\"", "2"),
        ("Open, In progress", "\"Open, In progress\"", "In progress"),
        ("Red Apple", "\"Red Apple\"", "Red Apple"),
        ("Yes", "\"Yes\"", "Yes"),
        ("12\" pipe,Other", "\"12\"\" pipe,Other\"", "12\" pipe"),
        ("\"Yes,No\"", "\"Yes,No\"", "Yes"),
    ] {
        let mut s = session();
        assert_eq!(list(&mut s, typed), quoted, "{typed}");
        assert_eq!(saved_formula(&s), quoted, "{typed}");
        assert!(accepts(&mut s, entry) && !accepts(&mut s, "Maybe"), "{typed}");
        let bytes = save_bytes(&s.doc().unwrap().wb, "Book.xlsx").unwrap();
        let (back, _) = open_bytes("Book.xlsx", &bytes).unwrap();
        assert_eq!(back.sheet(0).unwrap().validations[0].f1, quoted, "{typed}");
    }
}

#[test]
fn a_list_that_names_cells_stays_a_formula() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "A1:A3", "values": [["x"], ["y"], ["z"]]})).unwrap();
    s.execute("name.define", json!({"name": "Options", "refersTo": "=$A$1:$A$3"})).unwrap();
    for (typed, formula) in
        [("=$A$1:$A$3", "$A$1:$A$3"), ("$A$1:$A$3", "$A$1:$A$3"), ("Options", "Options"), ("=OFFSET($A$1,0,0,3,1)", "OFFSET($A$1,0,0,3,1)")]
    {
        assert_eq!(list(&mut s, typed), formula, "{typed}");
        assert_eq!(saved_formula(&s), formula, "{typed}");
    }
    list(&mut s, "Options");
    assert!(accepts(&mut s, "y") && !accepts(&mut s, "Options"));
    // The cells a function answers, not the pieces of the formula between its commas.
    list(&mut s, "=OFFSET($A$1,0,0,3,1)");
    assert!(accepts(&mut s, "y") && !accepts(&mut s, "0"));
}

/// A name that a sheet has for itself is given with the sheet, from any other one.
#[test]
fn a_list_that_names_a_name_of_another_sheet_stays_a_formula() {
    let mut s = session();
    for name in ["Lists", "Price list"] {
        s.execute("sheet.insert", json!({"name": name})).unwrap();
        s.execute("range.setValues", json!({"range": "A1:A2", "values": [["Red"], ["Blue"]]})).unwrap();
        s.execute("name.define", json!({"name": "Options", "refersTo": "=$A$1:$A$2", "scope": name})).unwrap();
    }
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    for (typed, kept) in [("Lists!Options", "Lists!Options"), ("'Price list'!Options", "'Price list'!Options")] {
        assert_eq!(list(&mut s, typed), kept);
        assert!(accepts(&mut s, "Blue") && !accepts(&mut s, typed), "{typed}");
    }
    // No name of this sheet, and none of a sheet that is not there.
    for typed in ["Options", "Colours!Options"] {
        assert_eq!(list(&mut s, typed), format!("\"{typed}\""));
    }
}

/// Excel takes 255 characters of typed entries, counted as UTF-16 units.
#[test]
fn a_typed_list_longer_than_excel_takes_is_refused() {
    let mut s = session();
    for longest in ["x".repeat(255), "是".repeat(255), "\"".repeat(255)] {
        list(&mut s, &longest);
    }
    let rules = s.doc().unwrap().wb.sheet(0).unwrap().validations.clone();
    for long in ["x".repeat(256), "😀".repeat(128), format!("\"{}\"", "x".repeat(256))] {
        let error = s.execute("data.validation", json!({"range": "G2", "kind": "list", "value": long})).unwrap_err().to_string();
        assert!(error.contains("255 characters"), "{error}");
    }
    let formula = format!("=\"{}\"", "x".repeat(256));
    let error = s.execute("data.validation", json!({"range": "G2", "kind": "list", "value": formula})).unwrap_err().to_string();
    assert!(error.contains("255 characters"), "{error}");
    assert_eq!(s.doc().unwrap().wb.sheet(0).unwrap().validations, rules, "a refused list changed the rules");
}
