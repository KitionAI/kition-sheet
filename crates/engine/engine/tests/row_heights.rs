//! A row without a height that a person gave it is as high as its content needs, in the workbook
//! that is open as in the same one saved and opened again; an inserted row takes over a height only
//! when a person gave it.

use kition_sheet_engine::Session;
use kition_sheet_model::Workbook;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
}

/// The heights of the first 30 rows, in pixels.
fn heights(wb: &Workbook) -> Vec<f32> {
    let sheet = wb.active().unwrap();
    (0..30).map(|row| sheet.row_height(row)).collect()
}

fn open(s: &Session) -> Vec<f32> {
    heights(&s.doc().unwrap().wb)
}

/// The heights, which are those of the saved workbook opened again.
fn agreed(s: &Session, after: &str) -> Vec<f32> {
    let bytes = kition_sheet_xlsx::write_xlsx(&s.doc().unwrap().wb).unwrap();
    let (again, _) = kition_sheet_engine::io::open_bytes("Plan.xlsx", &bytes).unwrap();
    let open = open(s);
    assert_eq!(open, heights(&again), "{after}: the open workbook, and it opened again");
    open
}

const LONG: &str = "Deliver the revised plan to every department before the end of the quarter";

/// B3 holds a long wrapped text in a column wide enough for two lines or so.
fn wrapped() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "column.setWidth", json!({ "cols": "B:B", "width": 200 }));
    run(&mut s, "cell.set", json!({ "cell": "B3", "input": LONG }));
    run(&mut s, "format.wrapText", json!({ "range": "B3", "wrap": true }));
    let rows = agreed(&s, "wrapped");
    assert!(rows[2] > rows[1], "{rows:?}");
    s
}

#[test]
fn a_row_follows_the_width_of_a_column_with_wrapped_text() {
    let mut s = wrapped();
    let wide = open(&s);
    run(&mut s, "column.setWidth", json!({ "cols": "B:B", "width": 60 }));
    let narrow = agreed(&s, "narrower");
    assert!(narrow[2] > wide[2], "{wide:?} {narrow:?}");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(agreed(&s, "undone"), wide);
    run(&mut s, "column.setDefaultWidth", json!({ "width": 30 }));
    assert_eq!(agreed(&s, "a default that column B does not have"), wide);
    run(&mut s, "column.setWidth", json!({ "cols": "B:B", "width": 800 }));
    let fitted = agreed(&s, "as wide as the text");
    assert_eq!(fitted[2], fitted[1]);
}

#[test]
fn a_hidden_column_leaves_its_rows_as_they_are() {
    let mut s = wrapped();
    let shown = open(&s);
    run(&mut s, "column.hide", json!({ "cols": "B:B" }));
    assert_eq!(agreed(&s, "hidden"), shown);
    run(&mut s, "cell.set", json!({ "cell": "C3", "input": "done" }));
    assert_eq!(agreed(&s, "hidden, and typed beside"), shown);
}

#[test]
fn an_inserted_row_takes_over_only_a_height_that_was_set() {
    let mut s = wrapped();
    let before = open(&s);
    run(&mut s, "row.insert", json!({ "rows": "4:5" }));
    let rows = agreed(&s, "two rows below the high one");
    assert_eq!((rows[2], rows[3], rows[4]), (before[2], before[1], before[1]));
    run(&mut s, "row.setHeight", json!({ "rows": "3:3", "height": 60 }));
    run(&mut s, "row.insert", json!({ "rows": "4:4" }));
    let rows = agreed(&s, "a row below one with a height of its own");
    assert_eq!((rows[2], rows[3]), (80.0, 80.0));
    // The font is taken over with the row's format, and is as high in an empty cell.
    run(&mut s, "cell.set", json!({ "cell": "A10", "input": "Title" }));
    run(&mut s, "format.fontSize", json!({ "range": "A10", "fontSize": 28 }));
    run(&mut s, "row.insert", json!({ "rows": "11:11" }));
    let rows = agreed(&s, "a row below a large font");
    assert_eq!(rows[9], rows[10]);
}

#[test]
fn a_row_follows_what_is_moved_merged_and_calculated_in_it() {
    let mut s = wrapped();
    let high = open(&s)[2];
    run(&mut s, "column.insert", json!({ "cols": "A:A" }));
    assert_eq!(agreed(&s, "a column before it")[2], high);
    run(&mut s, "column.delete", json!({ "cols": "C:C" }));
    let low = agreed(&s, "its column deleted")[2];
    assert!(low < high);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "cell.merge", json!({ "range": "C3:C4" }));
    assert_eq!(agreed(&s, "a merged cell sizes no row")[2], low);
    run(&mut s, "row.delete", json!({ "rows": "4:4" }));
    assert_eq!(agreed(&s, "the other row of the merge deleted")[2], high);
    run(&mut s, "cell.insert", json!({ "range": "C3", "shift": "down" }));
    let rows = agreed(&s, "the cell moved down");
    assert_eq!((rows[2], rows[3]), (low, high));
    // A formula that says a longer text.
    run(&mut s, "cell.set", json!({ "cell": "C8", "input": "=A1" }));
    run(&mut s, "format.wrapText", json!({ "range": "C8", "wrap": true }));
    assert_eq!(agreed(&s, "a formula")[7], low);
    run(&mut s, "cell.set", json!({ "cell": "A1", "input": LONG }));
    assert!(agreed(&s, "what the formula reads")[7] > low);
}

#[test]
fn a_row_is_as_high_as_what_was_calculated_when_asked() {
    let mut s = wrapped();
    run(&mut s, "cell.set", json!({ "cell": "B8", "input": "=A1" }));
    run(&mut s, "format.wrapText", json!({ "range": "B8", "wrap": true }));
    let low = agreed(&s, "a formula")[7];
    run(&mut s, "formula.calculationOptions", json!({ "mode": "manual" }));
    run(&mut s, "cell.set", json!({ "cell": "A1", "input": LONG }));
    assert_eq!(agreed(&s, "not calculated yet")[7], low);
    run(&mut s, "formula.calculateNow", json!({}));
    assert!(agreed(&s, "calculated")[7] > low);
}

#[test]
fn large_text_left_alone_by_its_merge_sizes_its_row() {
    let mut s = wrapped();
    run(&mut s, "cell.set", json!({ "cell": "D10", "input": "Plan" }));
    run(&mut s, "format.set", json!({ "range": "D10", "style": { "font": { "fontSize": 30 } } }));
    let high = agreed(&s, "large text")[9];
    run(&mut s, "cell.merge", json!({ "range": "D10:D11" }));
    let low = agreed(&s, "merged")[9];
    assert!(low < high);
    run(&mut s, "row.delete", json!({ "rows": "11:11" }));
    assert_eq!(agreed(&s, "the other row of the merge deleted")[9], high);
}

/// Fitting the rows of a column takes the time of its rows: each looked through every merged area of
/// the sheet, and 60,000 of both were billions of looks.
#[test]
#[allow(clippy::disallowed_methods)]
fn merged_areas_elsewhere_do_not_slow_the_fitting_of_rows() {
    use kition_sheet_core::{CellRef, RangeRef, Value};
    use kition_sheet_model::{Cell, Style, StyleId};
    const ROWS: u32 = 60_000;
    let narrowed = |merged: bool| {
        let mut wb = Workbook::new();
        let style = wb.styles.derive(StyleId::DEFAULT, |style: &mut Style| style.align.wrap = true);
        let sheet = wb.sheet_mut(0).unwrap();
        for row in 0..ROWS {
            sheet.set_cell(CellRef::new(row, 1), Cell { value: Value::text("two words"), formula: None, style, rich: None });
        }
        if merged {
            sheet.merges = (0..ROWS).map(|row| RangeRef::new(CellRef::new(row, 5), CellRef::new(row, 6))).collect();
        }
        let mut s = Session::new();
        s.add_document(kition_sheet_engine::DocState::new(wb, None, "Plan".into()));
        let begun = std::time::Instant::now();
        run(&mut s, "column.setWidth", json!({ "cols": "B", "width": 30 }));
        let sheet = s.doc().unwrap().wb.active().unwrap();
        assert!(sheet.row_height(ROWS - 1) > sheet.default_row_height);
        begun.elapsed()
    };
    let (plain, merged) = (narrowed(false), narrowed(true));
    assert!(merged < plain * 4, "{plain:?} without merged areas, {merged:?} with them");
}
