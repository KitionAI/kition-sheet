//! `file.render`, the agent's preview (`agent.render` in kit.json): a picture of a named sheet's
//! range with its row and column headings, a function of the workbook and the call alone. It never
//! reads or moves the active sheet, the selection, the zoom, the viewport or the cell being typed,
//! and the same call answers the same bytes (task card C4/C5/C6-sheet).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// `Data` (a small table) and `Notes` (other words), `Data` first in the workbook.
fn book() -> SheetDocument {
    let mut book = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    book.execute("sheet.rename", json!({ "name": "Data" })).unwrap();
    book.execute("range.setValues", json!({ "range": "A1", "values": [["Region", "Sales"], ["North", 120], ["South", 80], ["East", 95]] })).unwrap();
    book.execute("format.bold", json!({ "range": "A1:B1", "bold": true })).unwrap();
    book.execute("sheet.insert", json!({ "name": "Notes", "before": 9 })).unwrap();
    book.execute("range.setValues", json!({ "range": "A1", "values": [["Ship", "Friday"], ["Owner", "Lee"]] })).unwrap();
    book
}

fn render(book: &mut SheetDocument, params: Value) -> Value {
    book.execute("file.render", params.clone()).unwrap_or_else(|error| panic!("file.render {params}: {error}"))
}

fn png(answer: &Value) -> Vec<u8> {
    kition_sheet_engine_base64(answer["png"].as_str().unwrap())
}

fn kition_sheet_engine_base64(text: &str) -> Vec<u8> {
    // The PNG is base64 (standard alphabet, padded).
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in text.bytes().filter(|b| *b != b'=') {
        let value = ALPHABET.iter().position(|c| *c == byte).unwrap() as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

#[test]
fn it_answers_a_png_of_the_named_range_with_what_it_shows() {
    let mut book = book();
    let answer = render(&mut book, json!({ "target": { "id": "sheet:1", "range": "A1:B4" } }));
    let bytes = png(&answer);
    assert!(bytes.starts_with(b"\x89PNG"), "{answer}");
    assert_eq!(answer["mimeType"], "image/png");
    assert_eq!((answer["sheet"].clone(), answer["range"].clone()), (json!("Data"), json!("A1:B4")));
    assert_eq!(answer["sheetId"], book.inspect().unwrap()["workbook"]["sheets"][0]["id"].clone());
    assert_eq!(answer["scale"], json!(1.0));
    assert!(answer["pixelWidth"].as_u64().unwrap() > 100 && answer["pixelHeight"].as_u64().unwrap() > 60, "{answer}");
    assert_eq!(answer["capped"], json!(false));
}

#[test]
fn it_never_reads_or_moves_the_editor_and_answers_the_same_bytes() {
    let mut book = book();
    // Notes is active (it was inserted last); the call names Data.
    let call = json!({ "target": { "id": "sheet:1", "range": "A1:B4" }, "scale": 1.5 });
    let first = render(&mut book, call.clone());
    let (revision, dirty, state) = (book.revision(), book.dirty(), book.editor_state());
    assert_eq!(render(&mut book, call.clone()), first, "the same call answers the same bytes");
    assert_eq!((book.revision(), book.dirty(), book.editor_state()), (revision, dirty, state), "rendering changed the editor or the workbook");
    // Another active sheet, another selection, a zoom, a viewport and a cell being typed.
    book.execute("sheet.activate", json!({ "sheet": "Data" })).unwrap();
    book.execute("select.set", json!({ "range": "A2:B3" })).unwrap();
    book.execute("view.zoom", json!({ "zoom": 2 })).unwrap();
    book.execute("editor.viewport", json!({ "right": 4000, "bottom": 3000, "x": 300, "y": 200 })).unwrap();
    assert_eq!(render(&mut book, call), first, "the active sheet, the selection, the zoom or the viewport changed the picture");
}

#[test]
fn another_range_or_another_sheet_is_another_picture() {
    let mut book = book();
    let data = render(&mut book, json!({ "target": { "id": "sheet:1", "range": "A1:B4" } }));
    let part = render(&mut book, json!({ "target": { "id": "sheet:1", "range": "A2:B3" } }));
    let notes = render(&mut book, json!({ "target": { "id": "sheet:2", "range": "A1:B4" } }));
    assert_ne!(data["png"], part["png"]);
    assert_ne!(data["png"], notes["png"]);
    assert!(part["pixelHeight"].as_u64() < data["pixelHeight"].as_u64(), "two rows are shorter than four");
    // By tool id; without a sheet, the first sheet by workbook order, never the active one.
    let id = book.inspect().unwrap()["workbook"]["sheets"][1]["id"].clone();
    assert_eq!(render(&mut book, json!({ "target": { "id": id, "range": "A1:B4" } }))["png"], notes["png"]);
    let first = render(&mut book, json!({ "target": { "range": "A1:B4" } }));
    assert_eq!((first["sheet"].clone(), first["png"].clone()), (json!("Data"), data["png"].clone()), "Notes is active, Data is first");
    // Without a range, the sheet's used range.
    assert_eq!(render(&mut book, json!({ "target": { "id": "sheet:1" } }))["range"], "A1:B4");
}

#[test]
fn scale_and_max_size_set_the_pictures_size() {
    let mut book = book();
    let one = render(&mut book, json!({ "target": { "id": "sheet:1" } }));
    let two = render(&mut book, json!({ "target": { "id": "sheet:1" }, "scale": 2 }));
    let width = |answer: &Value| answer["pixelWidth"].as_u64().unwrap();
    assert!(width(&two).abs_diff(2 * width(&one)) <= 2, "{} vs {}", width(&two), width(&one));
    let small = render(&mut book, json!({ "target": { "id": "sheet:1" }, "scale": 2, "maxSize": 64 }));
    assert!(width(&small).max(small["pixelHeight"].as_u64().unwrap()) <= 64, "{small}");
    assert!(small["scale"].as_f64().unwrap() < 1.0, "{small}");
}

#[test]
fn a_used_range_beyond_the_cap_is_drawn_up_to_it_and_says_so() {
    let mut book = book();
    let rows: Vec<Value> = (0..400)
        .map(|r| json!([r, r * 2, r * 3, r * 4, r * 5, r * 6, r * 7, r * 8, r * 9, r * 10, r * 11, r * 12, r * 13, r * 14, r * 15]))
        .collect();
    book.execute("range.setValues", json!({ "range": "Notes!A1", "values": rows })).unwrap();
    let answer = render(&mut book, json!({ "target": { "id": "sheet:2" } }));
    assert_eq!(answer["capped"], json!(true), "{answer}");
    let max = answer["maxCells"].as_u64().unwrap();
    assert!(answer["cells"].as_u64().unwrap() <= max, "{answer}");
    assert_eq!(answer["usedRange"], "A1:O400");
    // A range asked for beyond the cap is refused, never drawn as another.
    let error = book.execute("file.render", json!({ "target": { "id": "sheet:2", "range": "A1:O400" } })).unwrap_err();
    assert!(error.contains("cells") && error.contains(&max.to_string()), "{error}");
}

#[test]
fn what_it_cannot_draw_is_refused_saying_what_it_takes() {
    let mut book = book();
    for (target, says) in [
        (json!({ "id": "Nowhere" }), "not a sheet's id"),
        (json!({ "part": "sheet:98" }), "no sheet has the id `sheet:98`"),
        (json!({ "part": "Nowhere" }), "`target.part` is `Nowhere`, not a sheet's id"),
        (json!({ "sheet": "Data" }), "`target.sheet`"),
        (json!({ "id": "sheet:1", "part": "sheet:1" }), "give one of them"),
        (json!({ "range": "A1", "cell": "A1" }), "give one of them"),
        (json!({ "part": "sheet:1", "cell": "B2:" }), "`target.cell` `B2:` is not a range"),
        (json!({ "path": "names.Rate" }), "`target.path`"),
        (json!({ "id": "sheet:99" }), "no sheet has the id `sheet:99`"),
        (json!({ "id": "sheet:1", "range": "B2:" }), "not a range"),
        (json!({ "id": "sheet:1", "range": "A1:XFE3" }), "not a range"),
        (json!({ "id": "sheet:1", "range": "Notes!A1" }), "names sheet `Notes`"),
        (json!({ "slide": 1 }), "`target.slide`"),
    ] {
        let error = book.execute("file.render", json!({ "target": target })).unwrap_err();
        assert!(error.contains(says), "{target}: {error}");
    }
    for (params, says) in [(json!({ "scale": 0 }), "`scale`"), (json!({ "scale": 9 }), "`scale`"), (json!({ "maxSize": 8 }), "`maxSize`")] {
        let error = book.execute("file.render", params.clone()).unwrap_err();
        assert!(error.contains(says), "{params}: {error}");
    }
}

/// A `sheet_check` diagnostic's target, taken as the check gives it: `{part, cell}` (the sheet's
/// id, a cell or range) draws what `{id, range}` of that sheet and cells draws; `{path}` (a
/// defined name) names nothing drawn and is refused, naming `target.path`.
#[test]
fn a_checks_target_draws_what_it_names() {
    let conformance = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance"));
    let mut fixtures: Vec<_> = std::fs::read_dir(conformance)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_name().unwrap().to_str().unwrap().starts_with("check-"))
        .collect();
    fixtures.sort();
    let (mut drawn, mut refused) = (0, 0);
    for fixture in fixtures {
        let name = fixture.file_name().unwrap().to_str().unwrap().to_owned();
        let mut book = SheetDocument::open(&name, &std::fs::read(&fixture).unwrap()).unwrap();
        for diagnostic in book.check() {
            let target = serde_json::to_value(&diagnostic.target).unwrap();
            let call = json!({ "target": target });
            if target.get("path").is_some() {
                let error = book.execute("file.render", call.clone()).unwrap_err();
                assert!(error.contains("`target.path`"), "{name} {}: {error}", diagnostic.code);
                refused += 1;
                continue;
            }
            let answer = render(&mut book, call);
            assert!(png(&answer).starts_with(b"\x89PNG"), "{name} {}", diagnostic.code);
            assert_eq!(target.get("part").is_some(), target.get("cell").is_some(), "{name} {}: a cell is named with its sheet", diagnostic.code);
            if let (Some(part), Some(cell)) = (target.get("part"), target.get("cell")) {
                assert_eq!(&answer["sheetId"], part, "{name} {}", diagnostic.code);
                let same = render(&mut book, json!({ "target": { "id": answer["sheetId"].clone(), "range": cell.clone() } }));
                assert_eq!(answer, same, "{name} {}: {{part, cell}} drew another picture than {{id, range}}", diagnostic.code);
                drawn += 1;
            }
        }
    }
    assert!(drawn > 0 && refused > 0, "drawn {drawn}, refused {refused}");
}

/// How many columns of pixels right of the row numbers have ink in the first row of the cells drawn.
fn ink(answer: &Value) -> usize {
    let picture = image::load_from_memory(&png(answer)).unwrap().to_rgba8();
    let is_dark = |x: u32, y: u32| picture.get_pixel(x, y).0[..3].iter().all(|c| *c < 200);
    (46..picture.width()).filter(|x| (22..40).any(|y| is_dark(*x, y))).count()
}

fn with_text(cell: &str, text: &str, align: &str) -> SheetDocument {
    let mut book = SheetDocument::create("Long.xlsx", 0, 0).unwrap();
    book.execute("cell.set", json!({ "cell": cell, "input": text })).unwrap();
    book.execute(align, json!({ "range": cell })).unwrap();
    book
}

/// The sheet as it is, without a range asked for, shows all of a text that runs on past the last used
/// column, or before the first: it was cut there.
#[test]
fn the_used_range_is_drawn_with_the_text_that_runs_on_past_it() {
    let text = "Total revenue for Q1 2026 in all regions";
    for (cell, align) in [("B1", "format.alignLeft"), ("H1", "format.alignRight"), ("H1", "format.alignCenter")] {
        let mut book = with_text(cell, text, align);
        let whole = render(&mut book, json!({ "target": { "range": "A1:P1" } }));
        let shown = render(&mut book, json!({}));
        assert_ne!(shown["range"], json!(cell), "{align}");
        assert_eq!((ink(&shown), &shown["capped"]), (ink(&whole), &json!(false)), "{align}: {}", shown["range"]);
        // A print area is for a page, and cells asked for are the cells asked for.
        book.execute("page.printArea", json!({ "range": cell })).unwrap();
        assert_eq!(render(&mut book, json!({}))["range"], shown["range"], "{align}");
        assert_eq!(render(&mut book, json!({ "target": { "range": cell } }))["range"], json!(cell), "{align}");
    }
    let mut book = with_text("A1", &"W".repeat(2000), "format.alignLeft");
    assert_eq!(render(&mut book, json!({}))["range"], json!("A1:AX1"), "at most 50 columns");
}

/// A text is drawn in cells however far from its own: those more than 20 columns away were empty.
#[test]
fn a_text_that_runs_on_reaches_cells_far_from_its_own() {
    let long = "W".repeat(800);
    for (cell, align, far, stop) in [("A1", "format.alignLeft", "BA1:BC1", "AY1"), ("GR1", "format.alignRight", "DV1:DX1", "DZ1")] {
        let mut book = with_text(cell, &long, align);
        let far = json!({ "target": { "range": far } });
        let drawn = ink(&render(&mut book, far.clone()));
        assert!(drawn > 150, "{align}: ink in {drawn} columns of pixels");
        // A value between them stops it.
        book.execute("cell.set", json!({ "cell": stop, "input": "." })).unwrap();
        assert_eq!(ink(&render(&mut book, far)), 0, "{align}");
    }
}
