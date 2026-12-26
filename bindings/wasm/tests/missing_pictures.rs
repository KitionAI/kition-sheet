//! A copy that carries its own pictures (a workbook, a PDF, a picture of a sheet) is written only
//! when the workbook has those it shows: while some are named and not here, it is refused with how
//! many are missing, never written with empty ones. A file that carries none (a `.ksheet`, which
//! names them, and a `.csv`) is written all the same, and so is the workbook's own file.

use kition_kit::KitDocument;
use kition_kit::kdm::asset::sha256_hex;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
const MISSING: &str = "This workbook is missing 1 of its pictures and kept parts";

fn run(doc: &mut SheetDocument, id: &str, params: Value) -> Value {
    doc.execute(id, params).unwrap_or_else(|error| panic!("{id}: {error}"))
}

/// The bytes of [`PNG`].
fn png() -> Vec<u8> {
    kition_sheet_engine::io::base64_decode(PNG).unwrap_or_else(|| panic!("base64"))
}

/// A `.ksheet` with a picture on Sheet1 and none on Sheet2, opened where nobody has the picture.
fn without_its_picture() -> SheetDocument {
    let mut made = SheetDocument::create("Plan.xlsx", 0, 0).unwrap_or_else(|error| panic!("create: {error}"));
    run(&mut made, "cell.set", json!({ "cell": "A1", "input": "logo" }));
    run(&mut made, "image.insert", json!({ "base64": PNG, "mime": "image/png", "at": "B2" }));
    run(&mut made, "sheet.insert", json!({ "name": "Notes" }));
    run(&mut made, "cell.set", json!({ "cell": "Notes!A1", "input": "text" }));
    let file = made.bytes_as("Plan.ksheet").unwrap_or_else(|error| panic!("bytes_as: {error}"));
    SheetDocument::open("Plan.ksheet", &file).unwrap_or_else(|error| panic!("open: {error}"))
}

/// The id of the sheet `name`.
fn sheet(doc: &SheetDocument, name: &str) -> Value {
    let inspected = doc.inspect().unwrap_or_else(|error| panic!("inspect: {error}"));
    let sheets = inspected["workbook"]["sheets"].as_array().cloned().unwrap_or_default();
    sheets.iter().find(|sheet| sheet["name"] == name).map(|sheet| sheet["id"].clone()).unwrap_or_else(|| panic!("no sheet {name}: {inspected}"))
}

fn exported(doc: &mut SheetDocument, params: Value) -> Result<Value, String> {
    doc.execute("file.export", params)
}

#[test]
fn a_file_with_its_own_pictures_is_refused_while_one_is_missing() {
    let mut doc = without_its_picture();
    let refused = |what: &str, answer: Result<(), String>| {
        let error = answer.err().unwrap_or_else(|| panic!("{what} was written with an empty picture"));
        assert!(error.contains(MISSING), "{what}: {error}");
    };
    refused("a copy as .xlsx", doc.bytes_as("Plan.xlsx").map(drop));
    refused("a save as .xlsx", doc.save(Some("Plan.xlsx")).map(drop));
    refused("file.saveCopy", doc.execute("file.saveCopy", json!({})).map(drop));
    refused("file.saveBytes", doc.execute("file.saveBytes", json!({ "format": "xlsx" })).map(drop));
    let sheet1 = sheet(&doc, "Sheet1");
    // A template is of the whole workbook: it takes no sheet.
    for params in [json!({ "format": "pdf", "sheet": sheet1 }), json!({ "format": "png", "sheet": sheet1 }), json!({ "format": "xltx" })] {
        refused(&params.to_string(), exported(&mut doc, params.clone()).map(drop));
    }
    refused("file.print", doc.execute("file.print", json!({})).map(drop));
}

#[test]
fn a_file_that_shows_no_missing_picture_is_written() {
    let mut doc = without_its_picture();
    // The file that names it, the one that has no pictures, and a sheet without one.
    assert!(doc.save(Some("Plan.ksheet")).is_ok());
    assert!(doc.save(Some("Plan.csv")).is_ok());
    let notes = sheet(&doc, "Notes");
    for params in [
        json!({ "format": "csv" }),
        json!({ "format": "html" }),
        json!({ "format": "pdf", "sheet": notes }),
        json!({ "format": "png", "sheet": notes }),
        // Cells of its sheet the picture does not lie over.
        json!({ "format": "png", "cells": "A1:A1" }),
    ] {
        exported(&mut doc, params.clone()).unwrap_or_else(|error| panic!("{params}: {error}"));
    }
    // Given its bytes, everything is.
    let bytes = png();
    assert!(doc.add_asset(&sha256_hex(&bytes), &bytes).unwrap_or_else(|error| panic!("add_asset: {error}")));
    let file = doc.save(Some("Plan.xlsx")).unwrap_or_else(|error| panic!("save: {error}"));
    let mut back = SheetDocument::open("Plan.xlsx", &file).unwrap_or_else(|error| panic!("open: {error}"));
    assert_eq!(back.asset_bytes(&sha256_hex(&bytes)).unwrap_or_default(), bytes);
    for format in ["pdf", "png", "xltx"] {
        exported(&mut doc, json!({ "format": format })).unwrap_or_else(|error| panic!("{format}: {error}"));
    }
}

/// The workbook's own Excel file, opened with a document state that names a picture somebody added
/// and this session has not received: saved with everything else, as the cells typed must be.
#[test]
fn the_workbook_s_own_file_is_written_whatever_it_lacks() {
    use kition_sheet_engine::Session;
    let mut made = Session::new();
    made.new_workbook();
    made.execute("cell.set", json!({ "cell": "A1", "input": "logo" })).unwrap_or_else(|error| panic!("cell.set: {error}"));
    made.execute("image.insert", json!({ "base64": PNG, "mime": "image/png", "at": "B2" })).unwrap_or_else(|error| panic!("image.insert: {error}"));
    let snapshot = made.snapshot().unwrap_or_else(|error| panic!("snapshot: {error}"));

    let folder = std::env::temp_dir().join(format!("kition-sheet-own-file-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
    let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
    let mut session = Session::new();
    session.open_snapshot(&snapshot, Default::default()).unwrap_or_else(|error| panic!("open: {error}"));
    // Any other file is a copy.
    for command in ["file.save", "file.saveAs"] {
        let error = session.execute(command, json!({ "path": path("Copy.xlsx") })).err().unwrap_or_else(|| panic!("{command} wrote a copy"));
        assert!(error.to_string().contains(MISSING), "{command}: {error}");
        assert!(!folder.join("Copy.xlsx").exists());
    }
    session.doc_mut().unwrap_or_else(|error| panic!("{error}")).path = Some(path("Plan.xlsx"));
    session.execute("cell.set", json!({ "cell": "A2", "input": "typed" })).unwrap_or_else(|error| panic!("cell.set: {error}"));
    let answer = session.execute("file.save", json!({})).unwrap_or_else(|error| panic!("file.save: {error}"));
    assert_eq!(answer["missing"], 1, "{answer}");
    let file = std::fs::read(folder.join("Plan.xlsx")).unwrap_or_else(|error| panic!("{error}"));
    let mut back = SheetDocument::open("Plan.xlsx", &file).unwrap_or_else(|error| panic!("open: {error}"));
    assert_eq!(run(&mut back, "cell.get", json!({ "cell": "A2" }))["value"], "typed");
    std::fs::remove_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
}
