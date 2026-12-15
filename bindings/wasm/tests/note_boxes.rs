//! A note's box on the grid is where the file places it (ECMA-376-4's VML note shape: its
//! `x:Anchor`, left column and offset, top row and offset, right column and offset, bottom row and
//! offset, the offsets in pixels): `editor.commentPlaces` answers its rectangle from the columns'
//! widths and the rows' heights, hidden ones adding nothing, and it moves with its cell when rows
//! and columns are inserted. Its fill and border colours and its text's runs (bold, italic,
//! colour, size, face) come with it, and the border colour is kept through a save. A note the file
//! gives no box keeps the default one beside its cell.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_engine::core::CellRef;
use kition_sheet_engine::model::{Comment, NoteShape, RichText, RunColor, RunFont, TextRun, Workbook};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn at(a1: &str) -> CellRef {
    CellRef::parse(a1).unwrap()
}

fn color(rgb: &str) -> Option<RunColor> {
    Some(RunColor { rgb: Some(rgb.into()), ..RunColor::default() })
}

/// A note on B2 whose box covers D2 (10 px in) to F6 (20 px across, 6 px down), and a note on H9
/// without a box of its own.
fn workbook() -> Vec<u8> {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    let writer = RunFont { bold: Some(true), color: color("FF1F3864"), size: Some(9.0), name: Some("Arial".into()), ..RunFont::default() };
    let plain = RunFont { size: Some(9.0), name: Some("Arial".into()), ..RunFont::default() };
    let stressed = RunFont { italic: Some(true), color: color("FFB00020"), size: Some(12.0), ..RunFont::default() };
    let note = Comment {
        author: "Cy Park".into(),
        text: "The total leaves out returns".into(),
        hidden: false,
        rich: Some(RichText {
            runs: vec![TextRun::new("Cy Park:", writer), TextRun::new("\nThe total leaves out ", plain), TextRun::new("returns", stressed)],
        }),
        shape: Some(NoteShape {
            anchor: [2, 10, 0, 4, 4, 20, 4, 6],
            style: "position:absolute;margin-left:120pt;margin-top:20pt;width:140pt;height:70pt".into(),
            fill: "#dbe8f5".into(),
            stroke: "#c00000".into(),
        }),
        ..Comment::default()
    };
    sheet.comments.insert(at("B2"), note);
    sheet.comments.insert(at("H9"), Comment { author: "Ann".into(), text: "A new note".into(), hidden: true, ..Comment::default() });
    kition_sheet_engine::io::save_bytes(&wb, "Notes.xlsx").unwrap()
}

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// What `editor.commentPlaces` answers for the workbook's own comment on `label`.
fn place(doc: &mut SheetDocument, label: &str) -> Value {
    run(doc, "editor.commentPlaces", json!({ "anchors": [{ "label": label }] }))["places"][0].clone()
}

/// The area of the cell `label`, in points: `(x, y, width, height)`.
fn area(doc: &mut SheetDocument, label: &str) -> [f64; 4] {
    let a = place(doc, label)["area"].clone();
    ["x", "y", "width", "height"].map(|k| a[k].as_f64().unwrap_or_else(|| panic!("{label}: no area")))
}

/// The box the anchor names, from the cells' own areas: each edge is its column's (row's) start
/// and the offset in pixels (0.75 pt each), no further than the column's (row's) end.
fn expected(doc: &mut SheetDocument, top_left: &str, bottom_right: &str, offsets: [f64; 4]) -> [f64; 4] {
    let [lx, ly, lw, lh] = area(doc, top_left);
    let [rx, ry, rw, rh] = area(doc, bottom_right);
    let edge = |start: f64, size: f64, px: f64| start + (px * 0.75).min(size);
    let (x0, y0) = (edge(lx, lw, offsets[0]), edge(ly, lh, offsets[1]));
    let (x1, y1) = (edge(rx, rw, offsets[2]), edge(ry, rh, offsets[3]));
    [x0, y0, x1 - x0, y1 - y0]
}

fn note_box(doc: &mut SheetDocument, label: &str) -> [f64; 4] {
    let b = place(doc, label)["note"]["box"].clone();
    ["x", "y", "width", "height"].map(|k| b[k].as_f64().unwrap_or_else(|| panic!("{label}: no box in {b}")))
}

fn close(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn a_notes_box_is_where_its_anchor_places_it_and_follows_widths_heights_and_hidden_columns() {
    let mut doc = SheetDocument::open("Notes.xlsx", &workbook()).unwrap();
    let offsets = [10.0, 4.0, 20.0, 6.0];
    let want = expected(&mut doc, "Sheet1!D2", "Sheet1!F6", offsets);
    assert!(close(note_box(&mut doc, "Sheet1!B2"), want), "{:?} != {want:?}", note_box(&mut doc, "Sheet1!B2"));
    // A wider column inside the box widens it; taller rows make it taller.
    let before = note_box(&mut doc, "Sheet1!B2");
    run(&mut doc, "column.setWidth", json!({ "cols": "E", "width": 120 }));
    run(&mut doc, "row.setHeight", json!({ "rows": "3:4", "height": 40 }));
    let after = note_box(&mut doc, "Sheet1!B2");
    assert!(after[2] > before[2] && after[3] > before[3], "{before:?} -> {after:?}");
    assert!(close(after, expected(&mut doc, "Sheet1!D2", "Sheet1!F6", offsets)));
    // A hidden column inside adds nothing; a hidden column at the edge takes its offset too.
    run(&mut doc, "column.hide", json!({ "cols": "E" }));
    assert!(close(note_box(&mut doc, "Sheet1!B2"), expected(&mut doc, "Sheet1!D2", "Sheet1!F6", offsets)));
    run(&mut doc, "column.hide", json!({ "cols": "F" }));
    let hidden_edge = note_box(&mut doc, "Sheet1!B2");
    let [fx, ..] = area(&mut doc, "Sheet1!F6");
    assert!((hidden_edge[0] + hidden_edge[2] - fx).abs() < 1e-6, "the right edge is where the hidden column F is: {hidden_edge:?}");
}

#[test]
fn a_notes_box_moves_with_its_cell() {
    let mut doc = SheetDocument::open("Notes.xlsx", &workbook()).unwrap();
    run(&mut doc, "row.insert", json!({ "rows": "1:1" }));
    run(&mut doc, "column.insert", json!({ "cols": "A:A" }));
    // The note is on C3 now, its box from E3 to G7.
    let want = expected(&mut doc, "Sheet1!E3", "Sheet1!G7", [10.0, 4.0, 20.0, 6.0]);
    assert!(close(note_box(&mut doc, "Sheet1!C3"), want));
    run(&mut doc, "row.delete", json!({ "rows": "3:3" }));
    // Its cell's row deleted, the note goes; the one without a box moved up.
    assert!(place(&mut doc, "Sheet1!C3")["note"].is_null());
    assert_eq!(place(&mut doc, "Sheet1!I9")["note"], json!({}), "a note without a box of its own: the default box");
}

#[test]
fn a_notes_box_brings_its_colours_and_runs_and_keeps_its_border_through_a_save() {
    let mut doc = SheetDocument::open("Notes.xlsx", &workbook()).unwrap();
    let note = place(&mut doc, "Sheet1!B2")["note"].clone();
    assert_eq!((note["fill"].clone(), note["stroke"].clone()), (json!("#dbe8f5"), json!("#c00000")));
    assert_eq!(
        note["runs"],
        json!([
            { "text": "Cy Park:", "bold": true, "color": "#1f3864", "size": 9.0, "font": "Arial" },
            { "text": "\nThe total leaves out ", "size": 9.0, "font": "Arial" },
            { "text": "returns", "italic": true, "color": "#b00020", "size": 12.0 },
        ])
    );
    assert_eq!(place(&mut doc, "Sheet1!H9")["note"], json!({}), "a new note: the default box, colours and text");
    // A thread's place carries no note.
    run(&mut doc, "comment.add", json!({ "cell": "J2", "body": "A thread", "author": "Bo" }));
    assert!(place(&mut doc, "Sheet1!J2").get("note").is_none());
    let mut saved = SheetDocument::open("Notes.xlsx", &doc.save(None).unwrap()).unwrap();
    assert_eq!(place(&mut saved, "Sheet1!B2")["note"]["stroke"], json!("#c00000"), "the border colour is kept in the file");
}
