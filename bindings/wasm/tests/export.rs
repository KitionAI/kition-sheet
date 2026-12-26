//! `file.export`: File › Export… and the agent's `sheet_export` take the file's
//! bytes from the engine as base64 and hand them to the host, which writes the new file (Kit UI
//! protocol `host/write` mode `export`, KHP A41). The engine writes nothing and the workbook stays
//! as it was.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn book() -> SheetDocument {
    let mut doc = SheetDocument::create("Sales.xlsx", 64, 36).unwrap();
    for (cell, input) in [("A1", "Region"), ("B1", "Sales"), ("A2", "North"), ("B2", "12"), ("A3", "South <&>"), ("B3", "=B2*2")] {
        doc.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
    }
    doc.execute("sheet.insert", json!({ "name": "Second" })).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": "Second" })).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": "second" })).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();
    doc
}

fn bytes(answer: &Value) -> Vec<u8> {
    kition_sheet_engine::io::base64_decode(answer["data"].as_str().unwrap()).unwrap()
}

#[test]
fn exports_the_workbook_as_pdf_bytes_without_changing_it() {
    let mut doc = book();
    let (revision, dirty, saved) = (doc.revision(), doc.dirty(), doc.save(None).unwrap());
    let answer = doc.execute("file.export", json!({ "format": "pdf" })).unwrap();
    let pdf = bytes(&answer);
    assert!(pdf.starts_with(b"%PDF-"), "{:?}", &pdf[..8.min(pdf.len())]);
    assert_eq!(
        (answer["format"].as_str(), answer["extension"].as_str(), answer["mime"].as_str()),
        (Some("pdf"), Some("pdf"), Some("application/pdf"))
    );
    assert_eq!(answer["bytes"], pdf.len());
    assert_eq!(answer["pages"], 1);
    assert!(answer.get("path").is_none(), "the host names and writes the file");
    let all = doc.execute("file.export", json!({ "format": "pdf", "pages": "1-2" })).unwrap();
    assert_eq!(all["pages"], 2, "every sheet with something on it");
    assert_eq!((doc.revision(), doc.dirty()), (revision, dirty));
    assert_eq!(doc.save(None).unwrap(), saved);
}

#[test]
fn exports_a_sheet_as_csv_and_as_a_web_page() {
    let mut doc = book();
    let (revision, saved) = (doc.revision(), doc.save(None).unwrap());
    let csv = doc.execute("file.export", json!({ "format": "csv" })).unwrap();
    assert_eq!((csv["extension"].as_str(), csv["mime"].as_str()), (Some("csv"), Some("text/csv")));
    let text = String::from_utf8(bytes(&csv)).unwrap();
    assert!(text.starts_with("Region,Sales") && text.contains("North,12") && text.contains("24"), "{text}");
    let second = String::from_utf8(bytes(&doc.execute("file.export", json!({ "format": "csv", "pages": "2" })).unwrap())).unwrap();
    assert!(second.starts_with("second"), "{second}");
    let html = doc.execute("file.export", json!({ "format": "html" })).unwrap();
    assert_eq!((html["extension"].as_str(), html["mime"].as_str()), (Some("html"), Some("text/html")));
    let page = String::from_utf8(bytes(&html)).unwrap();
    assert!(page.contains("<table") && page.contains("South &lt;&amp;&gt;"), "{page}");
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.save(None).unwrap(), saved);
}

#[test]
fn refuses_a_format_or_sheet_it_cannot_write() {
    let mut doc = book();
    let error = doc.execute("file.export", json!({ "format": "xlsb" })).unwrap_err();
    assert!(error.contains("pdf, csv or html"), "{error}");
    assert!(doc.execute("file.export", json!({})).is_err(), "a format is required");
    assert!(doc.execute("file.export", json!({ "format": "csv", "pages": "9" })).is_err());
    assert!(doc.execute("file.export", json!({ "format": "pdf", "path": "/tmp/x.pdf" })).is_err(), "no file system");
}

/// kit.json declares what `file.export` writes, for the host's export check and the agent's
/// `sheet_export` (`exports`, `agent.export`).
#[test]
fn the_manifest_declares_the_exports() {
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    let exports: Vec<(&str, &str, &str)> = manifest["exports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["extension"].as_str().unwrap(), entry["mime"].as_str().unwrap(), entry["command"].as_str().unwrap()))
        .collect();
    assert_eq!(
        exports,
        [
            ("pdf", "application/pdf", "file.export"),
            ("csv", "text/csv", "file.export"),
            ("html", "text/html", "file.export"),
            // File › Export as Picture and as an Excel template.
            ("png", "image/png", "file.export"),
            ("xltx", "application/vnd.openxmlformats-officedocument.spreadsheetml.template", "file.export"),
        ]
    );
    assert_eq!(manifest["agent"]["export"], json!({ "command": "file.export", "data": "data" }));
    let mut doc = book();
    for (extension, mime, command) in exports {
        let answer = doc.execute(command, json!({ "format": extension })).unwrap();
        assert_eq!((answer["extension"].as_str(), answer["mime"].as_str()), (Some(extension), Some(mime)));
        assert!(!bytes(&answer).is_empty());
    }
}

const LONG: &str = "Total revenue for Q1 2026 in all regions";

/// The picture `file.export` makes with `params`: the image and the cells it shows.
fn picture(doc: &mut SheetDocument, mut params: Value) -> (image::RgbaImage, String) {
    params["format"] = json!("png");
    let answer = doc.execute("file.export", params).unwrap();
    (image::load_from_memory(&bytes(&answer)).unwrap().to_rgba8(), answer["range"].as_str().unwrap().to_owned())
}

/// The first and the last column of pixels with ink in it, from `from` on.
fn ink(picture: &image::RgbaImage, from: u32) -> (u32, u32) {
    let mut dark = (from..picture.width()).filter(|x| (0..picture.height()).any(|y| picture.get_pixel(*x, y).0[..3].iter().all(|c| *c < 200)));
    let first = dark.next().unwrap_or_else(|| panic!("nothing is drawn"));
    (first, dark.next_back().unwrap_or(first))
}

/// How wide the ink of `text` at `cell`, aligned by `align`, is in a picture whose column holds it all.
fn whole(cell: &str, align: &str, scale: u32) -> u32 {
    let mut doc = SheetDocument::create("Wide.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": cell, "input": LONG })).unwrap();
    doc.execute(align, json!({ "range": cell })).unwrap();
    doc.execute("column.setWidth", json!({ "cols": cell.trim_end_matches(char::is_numeric), "width": 400 })).unwrap();
    let (picture, range) = picture(&mut doc, json!({ "scale": scale }));
    assert_eq!(range, cell, "the text stays in its cell");
    let (first, last) = ink(&picture, 0);
    last - first
}

/// Export as Picture shows all of a text that runs on over the empty cells past the used range, as
/// the grid does: to the right, to the left of right-aligned text, both ways from centred text.
/// The picture was cut at the last used column.
#[test]
fn a_picture_shows_all_of_a_text_that_runs_on_over_empty_cells() {
    for (cell, align) in [("A1", "format.alignLeft"), ("H1", "format.alignRight"), ("H1", "format.alignCenter")] {
        let mut doc = SheetDocument::create("Runs on.xlsx", 0, 0).unwrap();
        doc.execute("cell.set", json!({ "cell": cell, "input": LONG })).unwrap();
        doc.execute(align, json!({ "range": cell })).unwrap();
        let (shown, range) = picture(&mut doc, json!({}));
        assert_ne!(range, cell, "{align}: the columns the text reaches are in the picture");
        let (first, last) = ink(&shown, 0);
        assert!((last - first).abs_diff(whole(cell, align, 1)) <= 2, "{align}: {} of {} pixels of the text", last - first, whole(cell, align, 1));
        // The empty margin stays round it.
        assert!(first >= 20 && last < shown.width() - 20, "{align}: {first} to {last} of {}", shown.width());
        // The cells asked for, and a print area, are shown as they are.
        let (_, asked) = picture(&mut doc, json!({ "cells": format!("{cell}:{cell}") }));
        assert_eq!(asked, cell);
        doc.execute("page.printArea", json!({ "range": cell })).unwrap();
        assert_eq!(picture(&mut doc, json!({})).1, cell, "{align}: a print area cuts it");
    }
    // A text that a filled cell stops, or a wrapped one, needs no more columns.
    let mut doc = SheetDocument::create("Stops.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [[LONG, "next"], [LONG, null]] })).unwrap();
    doc.execute("format.wrapText", json!({ "range": "A2" })).unwrap();
    assert_eq!(picture(&mut doc, json!({})).1, "A1:B2");
}

/// A picture is painted in parts of 4096 pixels: a text that crosses from one to the next is whole.
#[test]
fn a_text_across_the_parts_a_picture_is_painted_in_is_whole() {
    let mut doc = SheetDocument::create("Large.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": "x" })).unwrap();
    doc.execute("cell.set", json!({ "cell": "N1", "input": LONG })).unwrap();
    let (shown, _) = picture(&mut doc, json!({ "scale": 4 }));
    // Column N starts before the second part, the text ends in it.
    let start = 80 + (13.0 * f64::from(kition_sheet_engine::model::DEFAULT_COL_WIDTH) * 4.0) as u32;
    let (first, last) = ink(&shown, start);
    assert!(first < 4096 && last > 4096, "{first} to {last}");
    assert!((last - first).abs_diff(whole("A1", "format.alignLeft", 4)) <= 2, "{} of {}", last - first, whole("A1", "format.alignLeft", 4));
}
