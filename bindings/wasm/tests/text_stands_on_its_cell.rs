//! Where a cell's text stands in its cell, up and down. Text is at the bottom of its cell unless the
//! cell says otherwise: its face's descent above the gridline, as spreadsheet apps set it, in rows of
//! every height (regressions/issue-text-high-in-its-cell).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_kit::{HEADER_H, HEADER_W, SheetDocument};
use serde_json::{Value, json};

const SCALE: f64 = 4.0;
/// The height of a new sheet's rows, in points.
const NEW_ROW: f64 = 14.25;

/// A new workbook with `text` in A1, whose row is `height` points tall, after `commands`.
fn book(text: &str, height: f64, commands: &[(&str, Value)]) -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({ "cell": "A1", "input": text })).unwrap();
    for (command, params) in commands {
        doc.execute(command, params.clone()).unwrap();
    }
    if height != NEW_ROW {
        doc.execute("row.setHeight", json!({ "rows": "1:1", "height": height })).unwrap();
    }
    doc
}

/// The free space above and below the ink of A1 in its row of `height` points, in sheet pixels.
fn space(doc: &SheetDocument, height: f64) -> (f64, f64) {
    let (w, h) = ((60.0 * SCALE) as u32, (height * 96.0 / 72.0 * SCALE).round() as u32);
    let pixels = doc.render(HEADER_W, HEADER_H, SCALE, w, h).unwrap();
    let inked: Vec<u32> = (0..h).filter(|y| (0..w).any(|x| pixels[((y * w + x) * 4) as usize] < 100)).collect();
    let (first, last) = (*inked.first().unwrap(), *inked.last().unwrap());
    (f64::from(first) / SCALE, f64::from(h - 1 - last) / SCALE)
}

/// A new sheet's rows are lower than a line box of their text. Its letters stand by the descent of
/// their face, and half a pixel, above the cell's bottom; they stood 2 px higher.
#[test]
fn a_new_sheets_text_stands_on_its_cell_by_its_descent() {
    use ab_glyph::Font;
    // The face cells are drawn in while no font file is added; 11 pt is 14.67 px.
    let face = ab_glyph::FontArc::try_from_slice(kition_sheet_engine::fonts::UBUNTU_LIGHT).unwrap();
    let descent = f64::from(-face.descent_unscaled() / face.units_per_em().unwrap()) * 11.0 * 96.0 / 72.0;
    let (above, below) = space(&book("HHH", NEW_ROW, &[]), NEW_ROW);
    assert!((below - descent - 0.6).abs() < 0.3, "{below} px below the letters ({above} px above), their descent is {descent} px");
}

/// A Chinese font hangs lower than the Latin face its letters are drawn in: its text stands 0.34 em
/// above the cell's bottom, as in the font itself.
#[test]
fn text_in_a_chinese_font_stands_by_that_fonts_descent() {
    let commands = [("format.fontName", json!({ "range": "A1", "fontFamily": "微软雅黑" }))];
    for height in [NEW_ROW, 30.0] {
        let (_, below) = space(&book("HHH", height, &commands), height);
        assert!((below - 0.34 * 11.0 * 96.0 / 72.0 - 0.6).abs() < 0.3, "{below} px below the letters at {height} pt");
    }
}

#[test]
fn text_stands_as_far_from_the_bottom_in_a_row_of_every_height() {
    let (_, below) = space(&book("333", NEW_ROW, &[]), NEW_ROW);
    for height in [15.0, 16.0, 30.0, 60.0] {
        let (_, taller) = space(&book("333", height, &[]), height);
        assert!((taller - below).abs() < 0.3, "{taller} px below the digits at {height} pt, {below} px in a new row");
    }
}

/// A cell whose text may wrap is on one baseline with its neighbours while it shows one line.
#[test]
fn one_line_of_wrapped_text_stands_as_text_that_does_not_wrap() {
    for align in ["format.alignBottom", "format.alignMiddle"] {
        let plain = [(align, json!({ "range": "A1" }))];
        let wraps = [(align, json!({ "range": "A1" })), ("format.wrapText", json!({ "range": "A1", "wrap": true }))];
        let (_, plain) = space(&book("HHH", NEW_ROW, &plain), NEW_ROW);
        let (_, wrapped) = space(&book("HHH", NEW_ROW, &wraps), NEW_ROW);
        assert!((plain - wrapped).abs() < 0.3, "{align}: {plain} px below plain text, {wrapped} px below wrapped text");
    }
}

/// Lines that are taller together than their cell still start at its top.
#[test]
fn lines_taller_than_their_cell_start_at_its_top() {
    let above = |align: &str| {
        let commands = [("format.wrapText", json!({ "range": "A1", "wrap": true })), (align, json!({ "range": "A1" }))];
        space(&book("HHH\nHHH\nHHH", 30.0, &commands), 30.0).0
    };
    let top = above("format.alignTop");
    for align in ["format.alignBottom", "format.alignMiddle"] {
        let other = above(align);
        assert!((other - top).abs() < 0.3, "{align}: {other} px above the lines, {top} px at the top");
    }
}

/// Both lines of a double underline are in the cell, at every size of text.
#[test]
fn a_double_underline_is_whole() {
    for size in [6, 8, 9, 11, 14, 18, 20, 28] {
        for font in ["Calibri", "Arial", "Courier New"] {
            let commands = [
                ("format.fontName", json!({ "range": "A1", "fontFamily": font })),
                ("format.fontSize", json!({ "range": "A1", "fontSize": size })),
                ("format.doubleUnderline", json!({ "range": "A1" })),
            ];
            let height = f64::from(size) * 1.5;
            let doc = book("l l", height.ceil(), &commands);
            let (w, h) = (60u32, (height.ceil() * 96.0 / 72.0).round() as u32);
            let pixels = doc.render(HEADER_W, HEADER_H, 1.0, w, h).unwrap();
            let dark = |x: u32, y: u32| pixels[((y * w + x) * 4) as usize] < 100;
            // Between the letters only the lines under the text are inked.
            let lines = |x: u32| (1..h).filter(|y| dark(x, *y) && !dark(x, y - 1)).count();
            let between = (3..w).map(lines).filter(|count| *count == 2).count();
            assert!(between > 0, "{font} {size} pt: the second line is missing");
        }
    }
}
