//! A picture that is sized with its cells has no place on hidden rows and columns: nothing of it is drawn there, and it is
//! whole again when they show. It was drawn in full, over the rows that were left.
//! Case: `regressions/issue-pictures-on-hidden-rows`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use image::{Rgba, RgbaImage};
use kition_kit::KitDocument;
use kition_sheet_engine::io::{base64_decode, base64_encode};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const RED: [u8; 3] = [200, 20, 20];
const BLUE: [u8; 3] = [20, 20, 200];
const GREEN: [u8; 3] = [20, 160, 20];

fn run(book: &mut SheetDocument, command: &str, params: Value) -> Value {
    book.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

/// A picture of one colour at `at`, points; `mode` says how it goes with its cells. Its id.
fn insert(book: &mut SheetDocument, [r, g, b]: [u8; 3], at: &str, [width, height]: [u32; 2], mode: &str) -> Value {
    let mut bytes = Vec::new();
    RgbaImage::from_pixel(16, 16, Rgba([r, g, b, 255])).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    let params = json!({ "base64": base64_encode(&bytes), "at": at, "width": width, "height": height, "mode": mode });
    run(book, "image.insert", params)["id"].clone()
}

/// The place `[left, top, width, height]` each colour takes in the first columns and rows, drawn in pixels.
fn places(book: &mut SheetDocument) -> [Option<[u32; 4]>; 3] {
    let answer = run(book, "file.render", json!({ "target": { "range": "A1:H12" } }));
    let drawing = image::load_from_memory(&base64_decode(answer["png"].as_str().unwrap()).unwrap()).unwrap().to_rgba8();
    [RED, BLUE, GREEN].map(|colour| {
        let like = |pixel: &Rgba<u8>| pixel.0.iter().zip(colour).all(|(a, b)| a.abs_diff(b) < 30);
        let found: Vec<(u32, u32)> = drawing.enumerate_pixels().filter(|(_, _, pixel)| like(pixel)).map(|(x, y, _)| (x, y)).collect();
        let (left, right) = (found.iter().map(|at| at.0).min()?, found.iter().map(|at| at.0).max()?);
        let (top, bottom) = (found.iter().map(|at| at.1).min()?, found.iter().map(|at| at.1).max()?);
        Some([left, top, right + 1 - left, bottom + 1 - top])
    })
}

/// The workbook as its .xlsx file has it.
fn reopened(book: &mut SheetDocument) -> SheetDocument {
    SheetDocument::open("Products.xlsx", &book.bytes_as("Products.xlsx").unwrap()).unwrap()
}

/// A list of products, each with its picture in its row, 60 × 30 points, which are 80 × 40 pixels.
fn products() -> SheetDocument {
    let mut book = SheetDocument::create("Products.xlsx", 0, 0).unwrap();
    let rows = json!([["Product", "Kind"], ["One", "a"], ["Two", "b"], ["Three", "a"], ["All", ""]]);
    run(&mut book, "range.setValues", json!({ "range": "A1:B5", "values": rows }));
    run(&mut book, "row.setHeight", json!({ "rows": "2:4", "height": 30 }));
    for (colour, at) in [(RED, "D2"), (BLUE, "D3"), (GREEN, "D4")] {
        insert(&mut book, colour, at, [60, 30], "moveAndSize");
    }
    book
}

#[test]
fn a_filtered_list_shows_the_pictures_of_its_rows() {
    let mut book = products();
    let all = places(&mut book);
    let [x, y, w, h] = all[0].unwrap();
    assert_eq!(((w, h), all), ((80, 40), [0, 1, 2].map(|row| Some([x, y + 40 * row, 80, 40]))));
    run(&mut book, "data.filter", json!({ "range": "A1:B4" }));
    run(&mut book, "data.filterBy", json!({ "column": "B", "values": ["a"] }));
    let filtered = [Some([x, y, 80, 40]), None, Some([x, y + 40, 80, 40])];
    assert_eq!(places(&mut book), filtered, "the second one's is not over the third");
    let mut saved = reopened(&mut book);
    assert_eq!(places(&mut saved), filtered, "nor in the file opened again");
    for book in [&mut book, &mut saved] {
        run(book, "data.clearFilter", json!({}));
        assert_eq!(places(book), all, "and it is whole when its row shows");
        run(book, "column.hide", json!({ "cols": "D:E" }));
        assert_eq!(places(book), [None; 3]);
        run(book, "column.show", json!({ "cols": "D:E" }));
        assert_eq!(places(book), all);
    }
}

#[test]
fn a_picture_over_several_rows_is_less_by_the_hidden_ones() {
    for (mode, sizes) in [("moveAndSize", true), ("moveOnly", false)] {
        let mut book = SheetDocument::create("Products.xlsx", 0, 0).unwrap();
        run(&mut book, "row.setHeight", json!({ "rows": "2:5", "height": 30 }));
        // From the middle of row 2 to the middle of row 4.
        let id = insert(&mut book, RED, "D2", [60, 60], mode);
        run(&mut book, "object.move", json!({ "kind": "image", "id": id, "dy": 15 }));
        let [x, y, w, h] = places(&mut book)[0].unwrap();
        assert_eq!((w, h), (80, 80));
        let hide = |book: &mut SheetDocument, rows: &str| {
            run(book, "row.hide", json!({ "rows": rows }));
            let place = places(book)[0];
            assert_eq!(places(&mut reopened(book))[0], place, "{mode}, {rows} hidden: the file opened again");
            run(book, "row.show", json!({ "rows": rows }));
            place
        };
        let height = |less: u32| if sizes { 80 - less } else { 80 };
        assert_eq!(hide(&mut book, "3"), Some([x, y, 80, height(40)]), "{mode}");
        assert_eq!(hide(&mut book, "4"), Some([x, y, 80, height(20)]), "{mode}");
        if sizes {
            assert_eq!(hide(&mut book, "2"), Some([x, y - 20, 80, 60]), "from the top of the next row");
            assert_eq!(hide(&mut book, "2:4"), None);
        }
        assert_eq!(places(&mut book)[0], Some([x, y, w, h]), "{mode}");
        // Told to go with its cells while a row under it is hidden, or not to, it stays as it shows.
        run(&mut book, "row.hide", json!({ "rows": "3" }));
        let shown = places(&mut book)[0];
        for other in ["moveOnly", "moveAndSize", "absolute"] {
            run(&mut book, "object.setAnchorMode", json!({ "kind": "image", "id": id, "mode": other }));
            assert_eq!(places(&mut book)[0], shown, "{mode} to {other}");
        }
    }
}

#[test]
fn rows_that_come_and_go_under_a_picture_change_it_by_their_own_height() {
    let mut book = SheetDocument::create("Products.xlsx", 0, 0).unwrap();
    run(&mut book, "row.setHeight", json!({ "rows": "2:6", "height": 30 }));
    insert(&mut book, RED, "D2", [60, 90], "moveAndSize");
    run(&mut book, "row.hide", json!({ "rows": "3" }));
    let [x, y, _, h] = places(&mut book)[0].unwrap();
    assert_eq!(h, 80);
    run(&mut book, "row.delete", json!({ "rows": "3" }));
    assert_eq!(places(&mut book)[0], Some([x, y, 80, 80]), "without the hidden row nothing else has changed");
    run(&mut book, "row.delete", json!({ "rows": "3" }));
    assert_eq!(places(&mut book)[0], Some([x, y, 80, 40]));
}
