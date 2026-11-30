//! Borders on whole columns and rows (case regressions/issue-borders-whole-column): Home › Borders › All Borders with a column
//! selected by its heading styled the column's 1,048,576 cells one by one, and the editor's engine
//! stopped answering. Whole lines now take line formats, as fills and fonts do: the cells the file
//! holds and the range's end cells get their own borders, and nothing else is stored per cell.

use kition_sheet_engine::Session;
use kition_sheet_engine::core::CellRef;
use kition_sheet_engine::model::BorderStyle;
use serde_json::json;

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

/// Top, bottom, left, right of a cell's borders.
fn edges(s: &Session, cell: &str) -> [BorderStyle; 4] {
    let d = s.doc().unwrap();
    let b = &d.wb.styles.get(d.wb.active().unwrap().style_id(CellRef::parse(cell).unwrap())).borders;
    [b.top.style, b.bottom.style, b.left.style, b.right.style]
}

fn cells(s: &Session) -> usize {
    s.doc().unwrap().wb.active().unwrap().cells.iter().count()
}

const T: BorderStyle = BorderStyle::Thin;
const N: BorderStyle = BorderStyle::None;

#[test]
fn all_borders_on_a_whole_column_is_a_line_format() {
    let mut s = session();
    s.execute("cell.set", json!({"cell": "M5", "input": "x"})).unwrap();
    let before = cells(&s);
    s.execute("select.set", json!({"range": "M:M"})).unwrap();
    s.execute("format.borders", json!({"preset": "all"})).unwrap();
    assert_eq!(edges(&s, "M5"), [T; 4], "the cell with a value");
    assert_eq!(edges(&s, "M700000"), [T; 4], "an empty cell, through the column's format");
    assert_eq!(edges(&s, "N5"), [N; 4], "the next column is untouched");
    assert!(cells(&s) <= before + 2, "no cell stored for each row ({} cells)", cells(&s));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(edges(&s, "M700000"), [N; 4], "one undo step");
    assert_eq!(edges(&s, "M5"), [N; 4]);
}

#[test]
fn outside_borders_on_whole_columns_and_rows_frame_the_range() {
    let mut s = session();
    s.execute("format.borders", json!({"range": "M:N", "preset": "outside"})).unwrap();
    assert_eq!(edges(&s, "M500"), [N, N, T, N], "the left column's left edge");
    assert_eq!(edges(&s, "N500"), [N, N, N, T], "the right column's right edge");
    assert_eq!(edges(&s, "M1"), [T, N, T, N], "the top end");
    assert_eq!(edges(&s, "N1048576"), [N, T, N, T], "the bottom end");
    s.execute("format.borders", json!({"range": "3:4", "preset": "inside"})).unwrap();
    assert_eq!(edges(&s, "C3"), [N, T, T, T], "inside a range of rows: between them and between the cells");
    assert_eq!(edges(&s, "A4"), [T, N, N, T], "the first column has no left edge inside");
    s.execute("format.borders", json!({"range": "M:N", "preset": "none"})).unwrap();
    assert_eq!(edges(&s, "M500"), [N; 4], "No Border takes the column's back off");
    assert_eq!(edges(&s, "M1"), [N, N, N, N]);
}

#[test]
fn all_borders_on_the_whole_sheet() {
    let mut s = session();
    s.execute("cell.set", json!({"cell": "B2", "input": "1"})).unwrap();
    s.execute("select.set", json!({"range": "A1:XFD1048576"})).unwrap();
    s.execute("format.borders", json!({"preset": "all"})).unwrap();
    assert_eq!(edges(&s, "B2"), [T; 4]);
    assert_eq!(edges(&s, "Z900"), [T; 4]);
}
