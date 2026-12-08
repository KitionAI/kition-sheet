//! Format Cells (Home › Format › Format Cells…, Cmd/Ctrl+1, the cell menu), as the editor's dialog
//! runs it: formats, border presets and Merge Cells in one undo step; run
//! from a menu without them, it asks the editor for its dialog.

use kition_sheet_engine::core::CellRef;
use kition_sheet_engine::model::{BorderStyle, Color, HAlign};
use kition_sheet_engine::{Session, UiRequest};
use serde_json::json;

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

#[test]
fn format_cells_applies_formats_borders_and_merge_in_one_step() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "B2", "values": [[1234.5, "x"], [2, 3]]})).unwrap();
    s.execute("select.set", json!({"range": "B2:C3"})).unwrap();
    s.execute(
        "format.cells",
        json!({
            "style": {"numberFormat": "#,##0.00", "font": {"bold": true, "color": { "rgb": "#C00000" }}, "align": {"horizontal": "center"}, "fill": { "fg": { "rgb": "#FFF2CC" } }},
            "edges": [{"preset": "outside", "style": "medium", "color": { "rgb": "#1F4E79" }}, {"preset": "inside", "style": "thin"}],
        }),
    )
    .unwrap();
    let d = s.doc().unwrap();
    let sheet = d.wb.active().unwrap();
    let b2 = d.wb.styles.get(sheet.style_id(CellRef::parse("B2").unwrap())).clone();
    assert_eq!(b2.num_fmt.as_str(), "#,##0.00", "FC-X2");
    assert!(b2.font.bold && b2.font.color == Color::Rgb(0xC00000), "FC-X4");
    assert_eq!(b2.align.h, HAlign::Center, "FC-X3");
    assert_eq!(b2.borders.top.style, BorderStyle::Medium, "FC-X5: the outline");
    assert_eq!(b2.borders.right.style, BorderStyle::Thin, "FC-X5: inside");
    assert_eq!(b2.fill.fg, Color::Rgb(0xFFF2CC), "FC-X6");
    let undo = d.undo.len();
    s.execute("format.cells", json!({"range": "E5:F6", "merge": true})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().merges.len(), 1, "FC-X3: Merge Cells");
    assert_eq!(s.doc().unwrap().undo.len(), undo + 1);
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    let d = s.doc().unwrap();
    let b2 = d.wb.styles.get(d.wb.active().unwrap().style_id(CellRef::parse("B2").unwrap())).clone();
    assert!(!b2.font.bold && b2.borders.top.style == BorderStyle::None, "one undo step takes all of it back");
    // From a menu without values, the editor is asked for the dialog.
    s.take_ui_requests();
    s.execute("format.cells", json!({})).unwrap();
    assert_eq!(s.take_ui_requests(), vec![UiRequest::Dialog("formatCells".into(), json!({}))], "FC-X1");
}

/// A cell's format as `cell.get` reads it goes back to `format.cells` unchanged: given to another
/// cell it reads back the same, and given to its own cell it changes nothing. A member under a
/// name the format does not have is refused with the names it has.
#[test]
fn a_read_cell_format_writes_back_as_it_reads() {
    let mut s = session();
    s.execute("cell.set", json!({"cell": "B2", "input": "styled"})).unwrap();
    s.execute(
        "format.cells",
        json!({
            "range": "B2",
            "style": {
                "numberFormat": "0.0%",
                "font": {"fontFamily": "Georgia", "fontSize": 14.5, "bold": true, "italic": true, "underline": "double", "strikethrough": "single",
                         "color": {"theme": "accent2", "mods": [["lumMod", 0.75]]}, "verticalPosition": "superscript"},
                "fill": {"pattern": "solid", "fg": {"rgb": "#FFF2CC"}},
                "align": {"horizontal": "centerAcross", "vertical": "top", "wrap": true, "indent": 2, "rotation": 45},
                "protection": {"locked": false, "hidden": true},
            },
        }),
    )
    .unwrap();
    let read = s.execute("cell.get", json!({"cell": "B2"})).unwrap()["style"].clone();
    assert_eq!(read["font"]["fontFamily"], json!("Georgia"));
    assert_eq!(read["font"]["strikethrough"], json!("single"));
    assert_eq!(read["align"]["horizontal"], json!("centerAcross"));
    s.execute("format.cells", json!({"range": "D4", "style": read.clone()})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "D4"})).unwrap()["style"], read, "written elsewhere, it reads the same");
    s.execute("format.cells", json!({"range": "B2", "style": read.clone()})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "B2"})).unwrap()["style"], read, "written back, nothing changes");
    for (wrong, names) in [(json!({"align": {"h": "center"}}), "horizontal"), (json!({"font": {"size": 12}}), "fontSize")] {
        let e = s.execute("format.cells", json!({"range": "B2", "style": wrong})).unwrap_err().to_string();
        assert!(e.contains(names), "{wrong}: {e}");
    }
    let e = s.execute("format.cells", json!({"range": "B2", "style": {"font": {"strikethrough": "double"}}})).unwrap_err().to_string();
    assert!(e.contains("none") && e.contains("single"), "{e}");
}
