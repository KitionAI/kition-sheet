//! `file.export`: File › Export… and the agent's `sheet_export` take the file's
//! bytes from the engine as base64 and hand them to the host, which writes the new file (Kit UI
//! protocol `host/write` mode `export`, KHP A41). The engine writes nothing and the workbook stays
//! as it was.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::time::{Duration, Instant};

use kition_kit::KitDocument;
use kition_kit::diagnostics::Severity;
use kition_kit::kdm::Origin;
use kition_sheet_engine::core::{CellRef, Value as CellValue};
use kition_sheet_engine::model::{Cell, KeptPart, KeptParts, KeptRel, LineInfo, Workbook};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

mod common;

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
            ("xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "file.export"),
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

/// The `.xlsx` that `file.export` answers, opened.
fn exported(doc: &mut SheetDocument) -> (SheetDocument, Value) {
    let answer = doc.execute("file.export", json!({ "format": "xlsx" })).unwrap();
    assert_eq!((answer["extension"].as_str(), answer["mime"].as_str()), (Some("xlsx"), Some(XLSX)), "{answer}");
    (SheetDocument::open("Out.xlsx", &bytes(&answer)).unwrap(), answer)
}

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// A `.ksheet` goes out as an Excel workbook, whole: opened again it has the same cells, formulas,
/// formats, merges, links, tables, objects and comments, and the answer has nothing to say of what
/// is left out. The workbook stays what it was.
#[test]
fn a_ksheet_is_exported_as_an_excel_workbook_that_opens_the_same() {
    let mut doc = SheetDocument::create("Sales.ksheet", 0, 0).unwrap();
    for (command, params) in [
        (
            "range.setValues",
            json!({ "range": "A1", "values": [["Region", "Q1", "Q2", "Total"], ["North", 1200, 1350.5, "=B2+C2"], ["South", 800, 950, "=SUM(B3:C3)"], ["2027-04-18", true, "<&>", ""]] }),
        ),
        (
            "format.set",
            json!({ "range": "A1:D1", "style": { "font": { "bold": true, "color": { "rgb": "#FFFFFF" } }, "fill": { "color": { "rgb": "#1F4E78" } }, "align": { "horizontal": "center" } } }),
        ),
        ("format.set", json!({ "range": "B2:D3", "style": { "numberFormat": "#,##0.00" } })),
        ("cell.merge", json!({ "range": "A6:C7" })),
        ("link.insert", json!({ "cell": "A9", "target": "https://example.com/" })),
        (
            "drawing.insert",
            json!({ "kind": "chart", "range": "A1:C3", "chart": { "kind": "column", "title": "Sales by region" }, "frame": { "x": 300, "y": 12, "width": 360, "height": 220.5 } }),
        ),
        (
            "drawing.insert",
            json!({ "kind": "shape", "geometry": { "preset": "ellipse" }, "frame": { "x": 24, "y": 240, "width": 96, "height": 30 }, "text": "Note" }),
        ),
        ("comment.add", json!({ "cell": "B2", "body": "Is this right?", "author": "Ann" })),
        ("comment.reply", json!({ "cell": "B2", "body": "Yes", "author": "Bo" })),
        ("sheet.insert", json!({ "name": "Costs" })),
        ("range.setValues", json!({ "range": "A1", "values": [["Item", "Cost"], ["Rent", 12], ["Food", "=Sheet1!B2"]] })),
        ("table.insert", json!({ "range": "A1:B3" })),
    ] {
        doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
    }
    // From the file, as the tools have it.
    let file = doc.save(Some("Sales.ksheet")).unwrap();
    let mut doc = SheetDocument::open("Sales.ksheet", &file).unwrap();
    let before = doc.save(Some("Sales.ksheet")).unwrap();
    let (mut out, answer) = exported(&mut doc);
    assert!(answer.get("note").is_none() && answer.get("sheet").is_none(), "{answer}");
    assert!(doc.save(Some("Sales.ksheet")).unwrap() == before, "the workbook is as it was");

    let cell = |doc: &mut SheetDocument, sheet: &str, at: &str| {
        let mut read = doc.execute("cell.get", json!({ "cell": format!("{sheet}!{at}") })).unwrap();
        // Compared below, without the ids each file gives them.
        read.as_object_mut().unwrap().remove("comment");
        read
    };
    for (sheet, columns, rows) in [("Sheet1", 'A'..='D', 9), ("Costs", 'A'..='B', 3)] {
        for at in columns.flat_map(|column| (1..=rows).map(move |row| format!("{column}{row}"))) {
            assert_eq!(cell(&mut out, sheet, &at), cell(&mut doc, sheet, &at), "{sheet}!{at}");
        }
    }
    assert_eq!(cell(&mut out, "Sheet1", "D3")["value"], json!(1750.0));
    let comments = |doc: &mut SheetDocument| -> Vec<Value> {
        let threads = doc.execute("comment.list", json!({})).unwrap();
        let said = |thread: &Value| thread["comments"].as_array().unwrap().iter().map(|one| json!([one["name"], one["body"]])).collect::<Value>();
        threads.as_array().unwrap().iter().map(|thread| json!([thread["anchor"]["label"], thread["resolved"], said(thread)])).collect()
    };
    assert_eq!(comments(&mut out), [json!(["Sheet1!B2", false, [["Ann", "Is this right?"], ["Bo", "Yes"]]])]);
    assert_eq!(comments(&mut out), comments(&mut doc));
    let objects = |doc: &mut SheetDocument| -> Vec<Value> {
        doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();
        let read = doc.execute("drawing.describe", json!({})).unwrap();
        let part = |object: &Value| json!([object["kind"], object["frame"], object["geometry"], object["chart"]["kind"], object["chart"]["title"]]);
        read["objects"].as_array().unwrap().iter().map(part).collect()
    };
    let drawn = objects(&mut out);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert_eq!(drawn, objects(&mut doc));
    let (theirs, ours) = (common::view(&mut out).unwrap(), common::view(&mut doc).unwrap());
    let tables = |wb: &Workbook| {
        wb.sheets.iter().flat_map(|sheet| sheet.tables.iter().map(|table| (table.name.clone(), table.range.a1()))).collect::<Vec<_>>()
    };
    assert_eq!(tables(&theirs).len(), 1);
    assert_eq!(tables(&theirs), tables(&ours));
}

/// Every Excel file made of a workbook names the objects it holds by the ids they have now: a row
/// that moved, but not a table that is cells again, nor a pivot table written as cells. An export
/// named what the file held as it was opened, and did not open.
#[test]
fn a_copy_names_what_it_holds_by_the_ids_of_now() {
    let values = json!([["Region", "Sales"], ["North", 120], ["South", 80]]);
    let mut doc = SheetDocument::create("Sales.xlsx", 0, 0).unwrap();
    for (command, params) in [
        ("range.setValues", json!({ "range": "A1", "values": values })),
        ("table.insert", json!({ "range": "A1:B3" })),
        ("sheet.insert", json!({ "name": "Data" })),
        ("range.setValues", json!({ "range": "A1", "values": values })),
        ("sheet.insert", json!({ "name": "Report" })),
        ("pivot.insert", json!({ "source": "Data!A1:B3", "destination": "Report!A1", "rows": ["Region"], "values": ["Sales"] })),
    ] {
        doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
    }
    let file = doc.save(None).unwrap();
    let ids = |how: &str, bytes: &[u8]| {
        let wb = kition_sheet_engine::io::open_bytes("Copy.xlsx", bytes).unwrap_or_else(|error| panic!("{how}: {error}")).0;
        ["Sheet1", "Report"].map(|name| wb.sheets.iter().find(|sheet| sheet.name == name).unwrap().identities.clone())
    };
    let was = ids("the file", &file);
    assert_eq!((was[0].tables.len(), was[1].pivots.len()), (1, 1));

    let mut doc = SheetDocument::open("Sales.xlsx", &file).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();
    doc.execute("select.set", json!({ "range": "A2" })).unwrap();
    for (command, params) in
        [("table.convertToRange", json!({})), ("row.insert", json!({ "rows": "1:1" })), ("sheet.delete", json!({ "sheet": "Data" }))]
    {
        doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
    }
    let export = bytes(&doc.execute("file.export", json!({ "format": "xlsx" })).unwrap());
    let copy = doc.save(Some("Copy.xlsx")).unwrap();
    let taken = doc.execute("file.saveBytes", json!({ "format": "xlsx" })).unwrap();
    let taken = kition_sheet_engine::io::base64_decode(taken["base64"].as_str().unwrap()).unwrap();
    let now = ids("a copy the editor writes", &copy);
    assert_eq!((now[0].tables.len(), now[1].pivots.len()), (0, 0), "neither is in the file");
    assert_eq!((&now[0].object, &now[0].axes[0][1]), (&was[0].object, &was[0].axes[0][0]), "the first row is the second");
    assert!(!now[0].cells.is_empty(), "who wrote each cell");
    assert_eq!(ids("file.export", &export), now);
    assert_eq!(ids("file.saveBytes", &taken), now);
}

/// The ids stand beside the sheets as they went into the file: beside one that is the opened file's
/// still, and beside one that was merged with it, where the second table is the only one now.
#[test]
fn a_copy_over_the_opened_file_names_what_each_sheet_holds() {
    let values = json!([["Region", "Sales"], ["North", 120], ["South", 80]]);
    let mut doc = SheetDocument::create("Sales.xlsx", 0, 0).unwrap();
    for (command, params) in [
        ("range.setValues", json!({ "range": "A1", "values": values })),
        ("range.setValues", json!({ "range": "D1", "values": values })),
        ("table.insert", json!({ "range": "A1:B3", "name": "First" })),
        ("table.insert", json!({ "range": "D1:E3", "name": "Second" })),
        ("sheet.insert", json!({ "name": "Other" })),
        ("range.setValues", json!({ "range": "A1", "values": values })),
        ("table.insert", json!({ "range": "A1:B3", "name": "Third" })),
    ] {
        doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
    }
    let file = doc.save(None).unwrap();
    let read = |bytes: &[u8]| kition_sheet_engine::io::open_bytes("Copy.xlsx", bytes).unwrap().0;
    let tables = |wb: &Workbook, sheet: &str| -> Vec<(u32, String)> {
        let sheet = wb.sheets.iter().find(|one| one.name == sheet).unwrap();
        assert_eq!(sheet.identities.tables, sheet.tables.iter().map(|table| table.id).collect::<Vec<_>>(), "{}", sheet.name);
        sheet.tables.iter().map(|table| (table.id, table.name.clone())).collect()
    };
    let was = read(&file);

    let mut doc = SheetDocument::open("Sales.xlsx", &file).unwrap();
    doc.execute("sheet.activate", json!({ "sheet": "Sheet1" })).unwrap();
    doc.execute("select.set", json!({ "range": "A2" })).unwrap();
    doc.execute("table.convertToRange", json!({})).unwrap();
    doc.execute("cell.set", json!({ "cell": "H1", "input": "new" })).unwrap();
    let export = bytes(&doc.execute("file.export", json!({ "format": "xlsx" })).unwrap());
    let now = read(&export);
    assert_eq!(tables(&now, "Other"), tables(&was, "Other"));
    assert_eq!(tables(&now, "Sheet1"), tables(&was, "Sheet1")[1..], "the second table is still that one");
    let ids = |wb: &Workbook| wb.sheets.iter().map(|sheet| sheet.identities.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&now), ids(&read(&doc.save(None).unwrap())), "as a save has them");
    for (now, was) in ids(&now).iter().zip(&ids(&was)) {
        assert_eq!((&now.object, &now.axes[0][0], &now.axes[1][0]), (&was.object, &was.axes[0][0], &was.axes[1][0]));
        assert!(!now.cells.is_empty(), "who wrote each cell");
    }
}

/// What an Excel workbook does not hold of the workbook is said in the answer's `note`: a pivot table
/// whose source is gone, macros (an `.xlsx` holds none), and what the file that was opened had and
/// the workbook does not.
#[test]
fn an_export_as_an_excel_workbook_says_what_it_leaves_out() {
    let note = |doc: &mut SheetDocument, format: &str| doc.execute("file.export", json!({ "format": format })).unwrap()["note"].clone();
    let mut doc = SheetDocument::create("Plan.ksheet", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["Region", "Sales"], ["North", 120], ["South", 80]] })).unwrap();
    doc.execute("sheet.insert", json!({ "name": "Report" })).unwrap();
    let pivot = json!({ "source": "Sheet1!A1:B3", "destination": "Report!A1", "rows": ["Region"], "values": ["Sales"] });
    doc.execute("pivot.insert", pivot).unwrap();
    assert_eq!(note(&mut doc, "xlsx"), Value::Null, "nothing is left out");
    doc.execute("sheet.delete", json!({ "sheet": "Sheet1" })).unwrap();
    for format in ["xlsx", "xltx"] {
        let told = note(&mut doc, format);
        assert!(told.as_str().is_some_and(|told| told.contains("on Report is saved as plain cells")), "{format}: {told}");
    }
    // An agent reads the note: its export tells the person nothing.
    let notice = doc.inspect().unwrap()["notice"].clone();
    assert!(notice["text"].as_str().is_some_and(|text| text.contains("on Report is saved as plain cells")), "{notice}");
    let told = doc.execute_as("file.export", json!({ "format": "xlsx" }), &Origin::agent("agent:test")).unwrap()["note"].clone();
    assert!(told.is_string() && doc.inspect().unwrap()["notice"] == notice, "{told}");

    let mut wb = Workbook::new();
    wb.kept = KeptParts {
        parts: vec![KeptPart {
            name: "xl/vbaProject.bin".into(),
            content_type: "application/vnd.ms-office.vbaProject".into(),
            data: vec![0xD0, 0xCF, 0x11, 0xE0, 1, 2, 3].into(),
            awaited: None,
            rels: vec![],
        }],
        workbook: vec![KeptRel {
            id: "rId42".into(),
            ty: "http://schemas.microsoft.com/office/2006/relationships/vbaProject".into(),
            target: "xl/vbaProject.bin".into(),
            external: false,
        }],
        ..KeptParts::default()
    };
    let mut with_macros = SheetDocument::open("Plan.xlsm", &kition_sheet_engine::io::save_bytes(&wb, "Plan.xlsm").unwrap()).unwrap();
    let told = note(&mut with_macros, "xlsx");
    assert!(told.as_str().is_some_and(|told| told.contains("macros are left out")), "{told}");
}

/// What the writer of the Excel file has no place for is named where it is: an error value of a cell
/// itself, an icon, the pen's pressure. What it has a place for is there: the bold letters of a
/// table's header, the opacity of a pen's colour.
#[test]
fn an_export_as_an_excel_workbook_names_what_it_converts() {
    let mut doc = SheetDocument::create("Plan.ksheet", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["Region", "Sales"], ["North", 120]] })).unwrap();
    doc.execute("table.insert", json!({ "range": "A1:B2", "header": true, "name": "Sales" })).unwrap();
    doc.execute("cell.formatText", json!({ "cell": "A1", "start": 0, "end": 3, "bold": true })).unwrap();
    doc.execute("range.setValues", json!({ "range": "D1", "values": [["#CIRC!"], ["#SPILL!"]] })).unwrap();
    doc.execute("icon.insert", json!({ "name": "check", "at": "F2" })).unwrap();
    let points = json!([[400, 100, 0.9], [460, 130, 0.4]]);
    let stroke = json!({ "points": points, "tool": "pencil", "width": 2, "color": { "rgb": "#1F5FC9", "alpha": 0.3 } });
    doc.execute("drawing.ink", json!({ "strokes": [stroke] })).unwrap();
    let (mut copy, answer) = exported(&mut doc);
    let note = answer["note"].as_str().unwrap_or_default();
    let said = [
        "An Excel file has no code for the error values of these cells, which are saved as others: Sheet1!D1 (#CIRC! → 0), Sheet1!D2 (#SPILL! → #VALUE!).",
        "Icons are saved as rectangles with their name as text: Sheet1 (drawing:",
        "Ink is saved without the pressure of the pen: Sheet1 (drawing:",
    ];
    for said in said {
        assert!(note.contains(said), "{said}: {note}");
    }
    assert_eq!(note.matches(": ").count(), said.len(), "nothing else: {note}");
    let (theirs, ours) = (common::view(&mut copy).unwrap(), common::view(&mut doc).unwrap());
    let header = |wb: &Workbook| wb.sheets[0].cells.get(CellRef::new(0, 0)).unwrap().runs().cloned();
    assert!(header(&ours).is_some_and(|runs| runs.runs.len() == 2) && header(&theirs) == header(&ours), "{:?}", header(&theirs));
    let ink = |wb: &Workbook| {
        let strokes = wb.sheets[0].shapes.iter().flat_map(|shape| &shape.ink);
        strokes.map(|stroke| (stroke.tool, stroke.color.clone(), stroke.width)).collect::<Vec<_>>()
    };
    assert!(ink(&ours).len() == 1 && ink(&theirs) == ink(&ours), "{:?}", ink(&theirs));
    // The person, whose dialog and menu show no note, is told, a line each.
    let notice = |doc: &SheetDocument| doc.inspect().unwrap()["notice"]["text"].as_str().unwrap_or_default().to_owned();
    let told = notice(&doc);
    assert!(told.starts_with("The Excel file does not hold all of this workbook:\n") && told.lines().count() == 4, "{told}");
    assert!(exported(&mut copy).1.get("note").is_none() && notice(&copy).is_empty(), "that file has all that is in it");
}

/// `sheet_check` says what a save as an Excel file changes, as the note of an export does, for a
/// workbook in a file of that kind and for no `.ksheet`.
#[test]
fn the_check_says_what_an_excel_file_has_otherwise() {
    let mut doc = SheetDocument::create("Figures.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "D1", "values": [["#SPILL!"], [4]] })).unwrap();
    doc.execute("icon.insert", json!({ "name": "check", "at": "F2" })).unwrap();
    let points = json!([[400, 100, 0.9], [460, 130, 0.4]]);
    doc.execute("drawing.ink", json!({ "strokes": [{ "points": points, "tool": "pen", "width": 2 }] })).unwrap();
    let told = |doc: &SheetDocument| {
        let told = doc.check().into_iter().filter(|told| told.code == "sheet.not-kept");
        told.map(|told| (told.severity, told.message)).collect::<Vec<_>>()
    };
    let found = told(&doc);
    let (_, answer) = exported(&mut doc);
    assert_eq!(found.iter().map(|(_, told)| told.as_str()).collect::<Vec<_>>().join(" "), answer["note"], "as the export says");
    assert_eq!(found.iter().map(|(severity, _)| *severity).collect::<Vec<_>>(), [Severity::Warning, Severity::Warning, Severity::Info]);
    // Saved and opened again, that is what the file has; and a .ksheet has all of it.
    let again = SheetDocument::open("Figures.xlsx", &doc.save(Some("Figures.xlsx")).unwrap()).unwrap();
    assert_eq!(told(&again), []);
    let own = SheetDocument::open("Figures.ksheet", &doc.save(Some("Figures.ksheet")).unwrap()).unwrap();
    assert_eq!(told(&own), []);
}

/// A filter on the text 12/01, and not on the date that looks like it, is in an Excel file one that shows
/// both: the check says so, in the sheet's filter and in a table's, and only where there is such a date.
#[test]
fn the_check_says_that_a_filter_will_show_dates_like_its_text() {
    for command in ["data.filter", "table.insert"] {
        let mut doc = SheetDocument::create("Figures.xlsx", 0, 0).unwrap();
        for (cell, input) in [("B1", "Due"), ("B2", "2026-12-01"), ("B3", "'12/01"), ("B4", "later"), ("C1", "Of"), ("C2", "1")] {
            doc.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
        }
        doc.execute("format.numberFormat", json!({ "range": "B2", "code": "mm/dd" })).unwrap();
        doc.execute(command, json!({ "range": "B1:C4" })).unwrap();
        for (text, told) in
            [("later", None), ("12/01", Some("Filters that show a text without the dates that look like it are saved as showing both: Sheet1!B1."))]
        {
            let criterion = json!({ "kind": "dates", "dates": [], "values": [text], "blanks": false });
            doc.execute("data.filterBy", json!({ "cell": "B1", "criterion": criterion })).unwrap();
            let found = doc.check().into_iter().filter(|told| told.code == "sheet.not-kept");
            assert_eq!(
                found.map(|told| (told.severity, told.message)).collect::<Vec<_>>(),
                told.map(|told| (Severity::Warning, told.to_owned())).into_iter().collect::<Vec<_>>(),
                "{command} {text}"
            );
        }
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

/// The width of the ink of `count` letters W at `cell` and how far it is without a gap, in a picture of
/// the sheet that holds them. `beside` cells hold a letter each.
fn letters(count: usize, cell: &str, align: &str, beside: &[&str]) -> (u32, u32) {
    let mut doc = SheetDocument::create("Letters.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": cell, "input": "W".repeat(count) })).unwrap();
    doc.execute(align, json!({ "range": cell })).unwrap();
    for cell in beside {
        doc.execute("cell.set", json!({ "cell": cell, "input": "." })).unwrap();
    }
    let (shown, _) = picture(&mut doc, json!({}));
    let is_dark = |x: u32| (20..36).any(|y| shown.get_pixel(x, y).0[..3].iter().all(|c| *c < 200));
    let (first, last) = ink(&shown, 0);
    // The letters stand closer than this to each other, a dot beside them farther from them.
    let parts: Vec<bool> = (first..=last).step_by(16).map(|from| (from..(from + 16).min(last + 1)).any(is_dark)).collect();
    let longest = parts.split(|dark| !dark).map(<[bool]>::len).max().unwrap_or(0) as u32 * 16;
    (last - first, longest)
}

/// A text far longer than one of those parts is in all it crosses, also in those whose first column is
/// far from its cell: to the right, to the left, and between two filled cells.
#[test]
fn a_text_longer_than_a_part_of_a_picture_is_in_each_it_crosses() {
    let (left, right) = ("format.alignLeft", "format.alignRight");
    let one = f64::from(letters(200, "A1", left, &[]).0 - letters(100, "A1", left, &[]).0) / 100.0;
    let long = (800.0 * one) as u32;
    assert!(long > 2 * 4096, "it reaches into the third part: {long}");
    for (cell, align) in [("A1", left), ("HA1", right)] {
        let (width, gapless) = letters(800, cell, align, &[]);
        assert!(width.abs_diff(long) < 64 && gapless.abs_diff(long) < 64, "{cell}: {width}, {gapless} without a gap, of {long}");
    }
    let (_, gapless) = letters(800, "B1", left, &["A1", "HA1"]);
    assert!(gapless.abs_diff(long) < 64, "{gapless} of {long}");
}

/// A picture of some cells shows nothing of the others: no text that runs on out of a cell beside
/// them, no fill. The line between them is one of theirs.
#[test]
fn a_picture_of_some_cells_shows_nothing_of_the_others() {
    let is_white = |doc: &mut SheetDocument, params: Value| {
        let (shown, range) = picture(doc, params);
        assert_eq!(range, "B2");
        shown.pixels().all(|px| px.0 == [255; 4])
    };
    for (cell, align) in [("A2", "format.alignLeft"), ("C2", "format.alignRight")] {
        let mut doc = SheetDocument::create("Beside.xlsx", 0, 0).unwrap();
        doc.execute("cell.set", json!({ "cell": cell, "input": LONG })).unwrap();
        doc.execute(align, json!({ "range": cell })).unwrap();
        for beside in ["A1:C1", "A2", "C2", "A3:C3"] {
            doc.execute("format.fillColor", json!({ "range": beside, "color": { "rgb": "#FFFF00" } })).unwrap();
        }
        assert!(is_white(&mut doc, json!({ "cells": "B2" })), "the text of {cell}");
        doc.execute("page.printArea", json!({ "range": "B2" })).unwrap();
        assert!(is_white(&mut doc, json!({})), "the text of {cell}, beside a print area");
        doc.execute("format.borders", json!({ "range": "A2", "preset": "right" })).unwrap();
        assert!(!is_white(&mut doc, json!({})), "the line between A2 and B2");
    }
}

/// A sheet too large for a picture is refused before its texts are measured: what that takes grew
/// with the square of the rows that have a height of their own.
#[test]
#[allow(clippy::disallowed_methods)] // a native test: the clock is read off wasm
fn a_sheet_too_large_for_a_picture_is_refused_at_once() {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    for row in 0..100_000 {
        sheet.rows.insert(row, LineInfo { size: Some(60.0), custom: true, ..LineInfo::default() });
        sheet.set_cell(CellRef::new(row, 0), Cell::value(CellValue::text("Region")));
        sheet.set_cell(CellRef::new(row, 1), Cell::value(CellValue::Number(120.0)));
    }
    let mut doc = SheetDocument::open("Tall.xlsx", &kition_sheet_engine::io::save_bytes(&wb, "Tall.xlsx").unwrap()).unwrap();
    let start = Instant::now();
    let Err(error) = doc.execute("file.export", json!({ "format": "png" })) else { panic!("not refused") };
    assert!(error.contains("too large to export as one picture"), "{error}");
    assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
}
