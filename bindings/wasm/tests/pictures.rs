//! Pictures over the cells and in a cell, as the grid and the agent's preview draw them.
//! Case: `regressions/issue-pictures-not-drawn`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use image::{Rgba, RgbaImage};
use kition_kit::KitDocument;
use kition_kit::kdm::asset::sha256_hex;
use kition_sheet_engine::io::{base64_decode, base64_encode};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const RED: [u8; 3] = [200, 20, 20];
const BLUE: [u8; 3] = [20, 20, 200];
const GREEN: [u8; 3] = [20, 160, 20];

/// A PNG of `w` × `h` pixels, its left half `left` and its right half `right`.
fn halves(w: u32, h: u32, left: [u8; 3], right: [u8; 3]) -> Vec<u8> {
    let picture = RgbaImage::from_fn(w, h, |x, _| {
        let [r, g, b] = if x < w / 2 { left } else { right };
        Rgba([r, g, b, 255])
    });
    let mut bytes = Vec::new();
    picture.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    bytes
}

fn book() -> SheetDocument {
    SheetDocument::create("Pictures.xlsx", 0, 0).unwrap()
}

fn run(book: &mut SheetDocument, command: &str, params: Value) -> Value {
    book.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

/// 60 × 30 points, which are 80 × 40 pixels, at `at`.
fn insert(book: &mut SheetDocument, bytes: &[u8], at: &str) -> Value {
    run(book, "image.insert", json!({ "base64": base64_encode(bytes), "at": at, "width": 60, "height": 30 }))["id"].clone()
}

/// The sheet's first columns and rows, drawn.
fn drawn(book: &mut SheetDocument) -> RgbaImage {
    let answer = run(book, "file.render", json!({ "target": { "range": "A1:H12" } }));
    image::load_from_memory(&base64_decode(answer["png"].as_str().unwrap()).unwrap()).unwrap().to_rgba8()
}

/// The place `[left, top, width, height]` that a colour (to within a little) takes in a drawing.
fn place(drawing: &RgbaImage, colour: [u8; 3]) -> Option<[u32; 4]> {
    let like = |pixel: &Rgba<u8>| pixel.0.iter().zip(colour).all(|(a, b)| a.abs_diff(b) < 30);
    drawing.enumerate_pixels().filter(|(_, _, pixel)| like(pixel)).fold(None, |found: Option<[u32; 4]>, (x, y, _)| {
        let [left, top, w, h] = found.unwrap_or([x, y, 1, 1]);
        let (right, bottom) = ((left + w).max(x + 1), (top + h).max(y + 1));
        let (left, top) = (left.min(x), top.min(y));
        Some([left, top, right - left, bottom - top])
    })
}

#[test]
fn a_picture_is_drawn_over_the_cells_as_large_as_it_is() {
    let mut one = book();
    insert(&mut one, &halves(80, 40, RED, BLUE), "D3");
    let drawing = drawn(&mut one);
    let [x, y, w, h] = place(&drawing, RED).expect("the picture is drawn");
    assert_eq!((w, h), (40, 40));
    assert_eq!(place(&drawing, BLUE), Some([x + 40, y, 40, 40]));

    // A photograph of many pixels, drawn small, stands in the same place.
    let mut large = book();
    insert(&mut large, &halves(3000, 1500, RED, BLUE), "D3");
    let [lx, ly, lw, lh] = place(&drawn(&mut large), RED).expect("the picture is drawn");
    assert!(lx == x && ly == y && lh == 40 && lw.abs_diff(40) <= 1, "{lx} {ly} {lw} {lh}");

    // So does a shape of the same size there: both scroll, and stand beside frozen panes, as one.
    let mut shape = book();
    run(&mut shape, "shape.insert", json!({ "kind": "rectangle", "at": "D3", "width": 60, "height": 30 }));
    let blank = drawn(&mut book());
    let changed = |drawing: &RgbaImage| {
        let all = drawing.enumerate_pixels().filter(|(x, y, pixel)| blank.get_pixel(*x, *y) != *pixel).map(|(x, y, _)| (x, y));
        all.fold((u32::MAX, u32::MAX), |(left, top), (x, y)| (left.min(x), top.min(y)))
    };
    let (sx, sy) = changed(&drawn(&mut shape));
    assert!(sx.abs_diff(x) <= 1 && sy.abs_diff(y) <= 1, "shape at {sx} {sy}, picture at {x} {y}");
}

#[test]
fn pictures_stand_over_the_cells_under_the_shapes_and_in_their_own_order() {
    let mut book = book();
    run(&mut book, "range.setValues", json!({ "range": "D3", "values": [["Words under it"]] }));
    let first = insert(&mut book, &halves(80, 40, RED, RED), "D3");
    insert(&mut book, &halves(80, 40, BLUE, BLUE), "D3");
    let drawing = drawn(&mut book);
    assert_eq!(place(&drawing, RED), None, "the later one covers the first");
    assert_eq!(place(&drawing, BLUE).map(|[.., w, h]| (w, h)), Some((80, 40)));
    run(&mut book, "drawing.arrange", json!({ "ids": [first], "order": "front" }));
    let drawing = drawn(&mut book);
    assert_eq!((place(&drawing, BLUE), place(&drawing, RED).map(|[.., w, h]| (w, h))), (None, Some((80, 40))));
    // A shape stands over a picture, as in the saved file.
    run(&mut book, "shape.insert", json!({ "kind": "rectangle", "at": "D3", "width": 60, "height": 30, "fill": { "color": { "rgb": "#14A014" } } }));
    let drawing = drawn(&mut book);
    assert!(place(&drawing, GREEN).is_some_and(|[.., w, h]| w > 70 && h > 30) && place(&drawing, RED).is_none());
}

#[test]
fn a_picture_in_a_cell_is_whole_and_in_the_place_of_its_text() {
    let mut book = book();
    run(&mut book, "row.setHeight", json!({ "rows": "3", "height": 45 }));
    run(&mut book, "image.insert", json!({ "base64": base64_encode(&halves(80, 40, RED, BLUE)), "at": "D3", "placement": "cell" }));
    let drawing = drawn(&mut book);
    let (red, blue) = (place(&drawing, RED).expect("the picture is drawn"), place(&drawing, BLUE).expect("the picture is drawn"));
    let (w, h) = (blue[0] + blue[2] - red[0], red[3]);
    assert!(w > 50 && w.abs_diff(2 * h) <= 2, "{red:?} {blue:?}");
    // Nothing else is in the cell: #VALUE! is for the programs that show no pictures.
    let ink =
        (red[0]..red[0] + w).flat_map(|x| (red[1] - 8..red[1]).map(move |y| (x, y))).filter(|(x, y)| drawing.get_pixel(*x, *y).0[0] < 200).count();
    assert_eq!(ink, 0);
}

/// A frame with the picture's description, or its kind, stands for one that is not here yet or is not drawn.
#[test]
fn a_picture_that_cannot_be_drawn_shows_a_frame_until_it_can() {
    let bytes = halves(80, 40, RED, BLUE);
    let mut made = book();
    run(&mut made, "image.insert", json!({ "base64": base64_encode(&bytes), "at": "D3", "width": 60, "height": 30, "altText": "Logo" }));
    let complete = drawn(&mut made);
    let [x, y, ..] = place(&complete, RED).unwrap();
    // The dark pixels inside the frame: its description.
    let words = |drawing: &RgbaImage| {
        let inside = (x + 4..x + 76).flat_map(|x| (y + 4..y + 36).map(move |y| (x, y)));
        inside.filter(|(x, y)| drawing.get_pixel(*x, *y).0[..3].iter().all(|c| *c < 110)).count()
    };
    let framed = |drawing: &RgbaImage| {
        let grey = |x: u32, y: u32| drawing.get_pixel(x, y).0[..3] == [128, 128, 128];
        (0..80).all(|at| grey(x + at, y) && grey(x + at, y + 39)) && (0..40).all(|at| grey(x, y + at) && grey(x + 79, y + at))
    };

    // A workbook whose file names the picture, opened where its bytes are not here yet.
    let file = made.bytes_as("Pictures.ksheet").unwrap();
    let mut waiting = SheetDocument::open("Pictures.ksheet", &file).unwrap();
    let drawing = drawn(&mut waiting);
    assert!(framed(&drawing) && words(&drawing) > 10, "{} dark pixels", words(&drawing));
    // They come: it is drawn, with nothing else done.
    assert!(waiting.add_asset(&sha256_hex(&bytes), &bytes).unwrap());
    assert!(drawn(&mut waiting) == complete);

    // A kind that is not drawn says which it is.
    let mut other = book();
    let gif = [b"GIF89a".as_slice(), &[1, 0, 1, 0, 0, 0, 0, 59]].concat();
    run(&mut other, "image.insert", json!({ "base64": base64_encode(&gif), "mime": "image/gif", "at": "D3", "width": 60, "height": 30 }));
    let drawing = drawn(&mut other);
    assert!(framed(&drawing) && words(&drawing) > 10, "{} dark pixels", words(&drawing));
}
