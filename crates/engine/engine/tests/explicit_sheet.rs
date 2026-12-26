//! A size command given its sheet sets the rows or columns of that sheet, not of the active one
//! (task card C4/C5/C6-sheet: no command depends on the active sheet when it is told where to act).
//! `row.setHeight` and `column.setWidth` take `sheet` (a name or a position from 0) or a sheet in
//! their `rows` / `cols` (`Data!2:3`), as the commands that take a range do; so do the commands that
//! hide, show and fit them, and `drawing.insert`.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// `Sheet1` (active) and `Data`.
fn two_sheets() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.insert", json!({ "name": "Data", "before": 9 }));
    run(&mut s, "sheet.activate", json!({ "sheet": "Sheet1" }));
    s
}

fn row(s: &Session, sheet: usize, row: u32) -> Option<f32> {
    s.doc().unwrap().wb.sheet(sheet).unwrap().rows.get(&row).and_then(|info| info.size)
}

fn col(s: &Session, sheet: usize, col: u32) -> Option<f32> {
    s.doc().unwrap().wb.sheet(sheet).unwrap().cols.get(&col).and_then(|info| info.size)
}

#[test]
fn row_height_sets_the_rows_of_the_sheet_it_names() {
    let mut s = two_sheets();
    run(&mut s, "row.setHeight", json!({ "sheet": "Data", "rows": "2", "height": 22.5 }));
    assert_eq!((row(&s, 1, 1), row(&s, 0, 1)), (Some(30.0), None), "Data's row 2 is 22.5 pt (30 px in the engine); Sheet1's is untouched");
    run(&mut s, "row.setHeight", json!({ "rows": "Data!4:5", "height": 9 }));
    assert_eq!((row(&s, 1, 3), row(&s, 1, 4), row(&s, 0, 3)), (Some(12.0), Some(12.0), None));
    assert_eq!(s.doc().unwrap().wb.active_sheet, 0, "the active sheet stays");
}

#[test]
fn column_width_sets_the_columns_of_the_sheet_it_names() {
    let mut s = two_sheets();
    run(&mut s, "column.setWidth", json!({ "sheet": 1, "cols": "C", "width": 67.5 }));
    assert_eq!((col(&s, 1, 2), col(&s, 0, 2)), (Some(90.0), None));
    run(&mut s, "column.setWidth", json!({ "cols": "'Data'!E:F", "width": 30 }));
    assert_eq!((col(&s, 1, 4), col(&s, 1, 5), col(&s, 0, 4)), (Some(40.0), Some(40.0), None));
}

#[test]
fn hiding_showing_and_fitting_act_on_the_sheet_they_name() {
    let mut s = two_sheets();
    let hidden = |s: &Session, sheet: usize| {
        let sheet = s.doc().unwrap().wb.sheet(sheet).unwrap();
        (sheet.rows.get(&3).is_some_and(|row| row.hidden), sheet.cols.get(&2).is_some_and(|col| col.hidden))
    };
    run(&mut s, "row.hide", json!({ "rows": "Data!3:5" }));
    run(&mut s, "column.hide", json!({ "cols": "Data!C" }));
    assert_eq!((hidden(&s, 0), hidden(&s, 1)), ((false, false), (true, true)));
    run(&mut s, "row.show", json!({ "rows": "Data!3:5" }));
    run(&mut s, "column.show", json!({ "cols": "Data!C" }));
    assert_eq!((hidden(&s, 0), hidden(&s, 1)), ((false, false), (false, false)));
    run(&mut s, "row.hide", json!({ "rows": "Data!4" }));
    run(&mut s, "row.autofitHeight", json!({ "rows": "Data!4" }));
    assert!(!hidden(&s, 1).0, "a row that is fitted shows");
    for sheet in ["Sheet1", "Data"] {
        run(&mut s, "cell.set", json!({ "cell": format!("{sheet}!C1"), "input": "wider than the column is" }));
    }
    run(&mut s, "sheet.activate", json!({ "sheet": "Sheet1" }));
    run(&mut s, "column.autofitWidth", json!({ "cols": "Data!C" }));
    assert!(col(&s, 1, 2).is_some_and(|width| width > 100.0) && col(&s, 0, 2).is_none(), "{:?} {:?}", col(&s, 1, 2), col(&s, 0, 2));
}

/// A chart is made of the cells of the sheet `sheet` or its range names, there; a picture goes to
/// the sheet named, at its place. Two names of two sheets are refused.
// regressions/issue-host-steps-refused
#[test]
fn a_chart_and_a_picture_go_on_the_sheet_they_name() {
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let mut s = two_sheets();
    for sheet in ["Sheet1", "Data"] {
        run(&mut s, "range.setValues", json!({ "sheet": sheet, "range": "A1", "values": [["Region", sheet], ["North", 1], ["South", 2]] }));
    }
    run(&mut s, "image.insert", json!({ "sheet": "Sheet1", "base64": PNG, "mime": "image/png", "at": "D1" }));
    let media = run(&mut s, "drawing.describe", json!({}))["objects"][0]["picture"]["media"].clone();
    let chart = |place: Json| {
        let mut params = json!({ "kind": "chart", "chart": { "kind": "column" } });
        params.as_object_mut().unwrap().extend(place.as_object().unwrap().clone());
        params
    };
    run(&mut s, "drawing.insert", chart(json!({ "sheet": "Data", "range": "A1:B3" })));
    run(&mut s, "drawing.insert", chart(json!({ "range": "Data!A1:B3", "frame": { "x": 300, "y": 90, "width": 200, "height": 120 } })));
    let frame = json!({ "x": 100, "y": 200, "width": 40, "height": 30 });
    run(&mut s, "drawing.insert", json!({ "sheet": "Data", "kind": "picture", "picture": { "media": media }, "frame": frame }));
    let wb = &s.doc().unwrap().wb;
    let (first, data) = (&wb.sheets[0], &wb.sheets[1]);
    assert_eq!((first.charts.len(), first.images.len(), data.charts.len(), data.images.len()), (0, 1, 2, 1));
    for chart in &data.charts {
        assert!(format!("{:?}", chart.series).contains("Data!"), "{:?}", chart.series);
    }
    let picture = &data.images[0].anchor;
    let left = data.col_left(picture.cell.col) + f64::from(picture.dx);
    assert!((left - 100.0 * 96.0 / 72.0).abs() < 0.01, "{picture:?}");
    assert_eq!(wb.active_sheet, 0, "the active sheet stays");
    let error = s.execute("drawing.insert", chart(json!({ "sheet": "Sheet1", "range": "Data!A1:B3" }))).unwrap_err().to_string();
    assert!(error.contains("different sheets"), "{error}");
}

#[test]
fn a_sheet_the_workbook_lacks_is_refused() {
    let mut s = two_sheets();
    let error = s.execute("row.setHeight", json!({ "sheet": "Nowhere", "rows": "2", "height": 22.5 })).unwrap_err().to_string();
    assert!(error.contains("Nowhere"), "{error}");
    let error = s.execute("column.setWidth", json!({ "cols": "Nowhere!C", "width": 22.5 })).unwrap_err().to_string();
    assert!(error.contains("Nowhere"), "{error}");
}

/// A row's height and a column's width are points both ways: `file.inspect` reads back the points
/// `row.setHeight` and `column.setWidth` wrote, and writing that read back changes nothing.
#[test]
fn sizes_read_back_in_the_points_they_were_written_in() {
    let mut s = two_sheets();
    run(&mut s, "row.setHeight", json!({ "rows": "2", "height": 22.5 }));
    run(&mut s, "column.setWidth", json!({ "cols": "C", "width": 67.5 }));
    let read = |s: &mut Session| {
        let sheet = run(s, "file.inspect", json!({}))["sheets"][0].clone();
        (sheet["rowHeights"]["2"].clone(), sheet["colWidths"]["C"].clone())
    };
    let first = read(&mut s);
    assert_eq!(first, (json!(22.5), json!(67.5)));
    run(&mut s, "row.setHeight", json!({ "rows": "2", "height": first.0 }));
    run(&mut s, "column.setWidth", json!({ "cols": "C", "width": first.1 }));
    assert_eq!(read(&mut s), first, "writing the read sizes back changes nothing");
    assert_eq!((row(&s, 0, 1), col(&s, 0, 2)), (Some(30.0), Some(90.0)), "the engine keeps pixels at 96 dpi");
}
