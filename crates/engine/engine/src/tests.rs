use kition_sheet_core::{CellRef, RangeRef, Value};
use serde_json::json;

use crate::Session;
use kition_sheet_model::stored;

/// A chart series' data's reference (inline data has none).
fn reference(d: &stored::NumberData) -> &str {
    match d {
        stored::NumberData::Ref(r) => &r.formula,
        stored::NumberData::Values(_) => "",
    }
}

fn s() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

fn v(s: &Session, a: &str) -> Value {
    s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(a).unwrap())
}

#[test]
fn entering_empty_cells_preserves_whole_sheet_formatting() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "existing"})).unwrap();
    s.execute("select.set", json!({"range": "A1:XFD1048576"})).unwrap();
    s.execute("format.alignCenter", json!({})).unwrap();
    let border = kition_sheet_model::BorderLine { style: kition_sheet_model::BorderStyle::Thin, color: kition_sheet_model::Color::Auto };
    s.execute("format.set", json!({"style": {"borders": {"top": border, "bottom": border, "left": border, "right": border}}})).unwrap();
    let expected = {
        let d = s.doc().unwrap();
        d.wb.styles.get(d.wb.active().unwrap().style_id(CellRef::parse("B1").unwrap())).clone()
    };
    assert_eq!(expected.align.h, kition_sheet_model::HAlign::Center);
    for (cell, input) in [("A1", "edited"), ("B1", "new"), ("C1", "=1+2"), ("XFD1048576", "edge")] {
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
        let d = s.doc().unwrap();
        assert_eq!(d.wb.styles.get(d.wb.active().unwrap().style_id(CellRef::parse(cell).unwrap())), &expected, "{cell}");
    }
    s.execute("range.setValues", json!({"range": "D1", "values": [["text", 7, true]]})).unwrap();
    for cell in ["D1", "E1", "F1"] {
        let d = s.doc().unwrap();
        assert_eq!(d.wb.styles.get(d.wb.active().unwrap().style_id(CellRef::parse(cell).unwrap())), &expected, "{cell}");
    }
    s.execute("edit.undo", json!({})).unwrap();
    assert!(v(&s, "D1").is_empty());
    s.execute("edit.redo", json!({})).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.wb.styles.get(d.wb.active().unwrap().style_id(CellRef::parse("D1").unwrap())), &expected);
    assert_eq!(d.wb.active().unwrap().cells.len(), 7);
    let (reopened, _) = kition_sheet_xlsx::read_xlsx(&kition_sheet_xlsx::write_xlsx(&d.wb).unwrap()).unwrap();
    for cell in ["A1", "B1", "C1", "D1", "E1", "F1", "G1", "XFD1048576"] {
        assert_eq!(
            reopened.styles.get(reopened.active().unwrap().style_id(CellRef::parse(cell).unwrap())),
            &expected,
            "{cell} after XLSX round trip"
        );
    }
}

#[test]
fn entry_and_text_paste_use_inherited_formats_and_cell_overrides() {
    let mut s = s();
    s.execute("format.bold", json!({"range": "B:B", "bold": true})).unwrap();
    s.execute("format.set", json!({"range": "3:3", "style": {"numberFormat": "@", "font": {"italic": true}}})).unwrap();
    s.execute("format.color", json!({"range": "B3", "color": { "rgb": "#FF0000" }})).unwrap();
    let expected = {
        let d = s.doc().unwrap();
        d.wb.styles.get(d.wb.active().unwrap().style_id(CellRef::parse("B3").unwrap())).clone()
    };
    s.execute("cell.set", json!({"cell": "B3", "input": "=1+2"})).unwrap();
    s.execute("cell.set", json!({"cell": "C3", "input": "00123"})).unwrap();
    s.execute("edit.paste", json!({"at": "D3", "text": "=2+3\t00456"})).unwrap();
    assert_eq!(v(&s, "B3"), Value::text("=1+2"));
    assert_eq!(v(&s, "C3"), Value::text("00123"));
    assert_eq!(v(&s, "D3"), Value::text("=2+3"));
    assert_eq!(v(&s, "E3"), Value::text("00456"));
    s.execute("cell.set", json!({"cell": "B4", "input": "12%"})).unwrap();
    let d = s.doc().unwrap();
    let sh = d.wb.active().unwrap();
    assert_eq!(d.wb.styles.get(sh.style_id(CellRef::parse("B3").unwrap())), &expected);
    for cell in ["C3", "D3", "E3"] {
        let st = d.wb.styles.get(sh.style_id(CellRef::parse(cell).unwrap()));
        assert!(st.font.italic);
        assert!(!st.font.bold, "row style takes precedence over column style");
        assert_eq!(st.num_fmt.as_str(), "@");
    }
    let percent = d.wb.styles.get(sh.style_id(CellRef::parse("B4").unwrap()));
    assert!(percent.font.bold);
    assert_ne!(percent.num_fmt.as_str(), "General");
}

#[test]
fn values_only_copy_keeps_identifiers_distinct_through_xlsx_and_deduplication() {
    let mut s = s();
    let ids = ["0012", "12", "00001234567890123456", "1E3", "1234567890123456", "000", "00", "0012"];
    for (i, id) in ids.iter().enumerate() {
        s.execute("cell.set", json!({"cell":format!("A{}",i+1),"input":format!("'{id}")})).unwrap();
    }
    let rows = s.execute("sheet.read", json!({"range":"A1:A8"})).unwrap();
    s.execute("range.setValues", json!({"range":"B1","values":rows["values"]})).unwrap();
    let bytes = crate::io::save_bytes(&s.doc().unwrap().wb, "Codes.xlsx").unwrap();
    let (wb, _) = crate::io::open_bytes("Codes.xlsx", &bytes).unwrap();
    let sh = wb.active().unwrap();
    for (i, id) in ids.iter().enumerate() {
        let copied = sh.value(CellRef::new(i as u32, 1));
        // "12" is how the number 12 is written, so it is no code.
        assert_eq!(copied, if *id == "12" { Value::Number(12.0) } else { Value::text(*id) });
    }
    let result = s.execute("data.removeDuplicates", json!({"range":"B1:B8","columns":["B"],"header":false})).unwrap();
    assert_eq!(result, json!({"removed":1,"remaining":7}));
    assert_eq!(v(&s, "B1"), Value::text("0012"));
    assert_eq!(v(&s, "B2"), Value::Number(12.0));
    assert_eq!(v(&s, "B4"), Value::text("1E3"));
}

#[test]
fn values_only_copy_tells_each_code_by_itself() {
    let mut s = s();
    s.execute("range.setValues", json!({"range":"A1","values":[["12","42"],[12,3],["0012"],["1e3","=B1+B2"]]})).unwrap();
    // The codes below it do not change what "12" is.
    assert_eq!(v(&s, "A1"), Value::Number(12.0));
    assert_eq!(v(&s, "A2"), Value::Number(12.0));
    assert_eq!(v(&s, "A3"), Value::text("0012"));
    assert_eq!(v(&s, "A4"), Value::text("1e3"));
    assert_eq!(v(&s, "B1"), Value::Number(42.0));
    assert_eq!(v(&s, "B4"), Value::Number(45.0));
}

#[test]
fn values_only_copy_still_accepts_numeric_inputs_and_explicit_cell_formats() {
    let mut s = s();
    s.execute("format.set", json!({"range":"A2","style":{"numberFormat":"0000"}})).unwrap();
    s.execute(
        "range.setValues",
        json!({"range":"A1","values":[
            [12, "42", "0.25", "20%", "=A1+B1", true, null],
            ["0012", "0", "123456789012345", "2026-01-31", "1.5E-2", "1E+3"]
        ]}),
    )
    .unwrap();
    assert_eq!(v(&s, "A1"), Value::Number(12.0));
    assert_eq!(v(&s, "B1"), Value::Number(42.0));
    assert_eq!(v(&s, "C1"), Value::Number(0.25));
    assert_eq!(v(&s, "D1"), Value::Number(0.2));
    assert_eq!(v(&s, "E1"), Value::Number(54.0));
    assert_eq!(v(&s, "F1"), Value::Bool(true));
    assert_eq!(v(&s, "G1"), Value::Empty);
    assert_eq!(v(&s, "A2"), Value::Number(12.0));
    assert_eq!(v(&s, "B2"), Value::Number(0.0));
    assert_eq!(v(&s, "C2"), Value::Number(123456789012345.0));
    assert_eq!(v(&s, "D2"), ymd(2026, 1, 31));
    assert_eq!(v(&s, "E2"), Value::Number(0.015));
    assert_eq!(v(&s, "F2"), Value::Number(1000.0));
}

#[test]
fn enter_values_and_formulas() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "10"})).unwrap();
    s.execute("cell.set", json!({"cell": "A2", "input": "32"})).unwrap();
    s.execute("cell.set", json!({"cell": "A3", "input": "=sum(a1:a2"})).unwrap();
    assert_eq!(v(&s, "A3"), Value::Number(42.0));
    assert!(s.execute("cell.set", json!({"cell": "A4", "input": "=1+*2"})).is_err());
    s.execute("cell.set", json!({"cell": "B1", "input": "12%"})).unwrap();
    let d = s.doc().unwrap();
    let sh = d.wb.active().unwrap();
    assert_eq!(crate::display::cell_text(&d.wb, sh, CellRef::parse("B1").unwrap()), "12%");
}

#[test]
fn undo_redo() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "1"})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "2"})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(v(&s, "A1"), Value::Number(1.0));
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(v(&s, "A1"), Value::Number(2.0));
    assert!(s.doc().unwrap().is_dirty());
}

#[test]
fn shape_text_edit_undo_redo_and_noop() {
    let mut s = s();
    let id = s.execute("textBox.insert", json!({"at": "C4", "width": 210, "height": 90, "text": "Original"})).unwrap()["id"].clone();
    let original = s.doc().unwrap().wb.active().unwrap().shapes[0].clone();
    let mut changed = original.clone();
    changed.set_text("First line\n\nSecond line & <text>");
    let undo_len = s.doc().unwrap().undo.len();
    s.execute("shape.setText", json!({"id": id, "text": changed.text.text()})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().shapes[0], changed);
    assert_eq!(s.doc().unwrap().undo.len(), undo_len + 1);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().shapes[0], original);

    let before_noop = s.doc().unwrap().wb.clone();
    let revision = s.doc().unwrap().revision;
    s.execute("shape.setText", json!({"id": id, "text": "Original"})).unwrap();
    assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().wb, &before_noop));
    assert_eq!(s.doc().unwrap().revision, revision);
    assert_eq!(s.doc().unwrap().undo.len(), undo_len);
    assert_eq!(s.doc().unwrap().redo.len(), 1);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().shapes[0], changed);

    s.execute("shape.setText", json!({"id": id, "text": ""})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().shapes[0].text.text(), "");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().shapes[0], changed);
}

#[test]
fn shape_text_rejects_invalid_targets_and_params() {
    let mut s = s();
    let id = s.execute("textBox.insert", json!({"text": "Original"})).unwrap()["id"].clone();
    let rectangle = s.execute("shape.insert", json!({"kind": "rectangle", "text": "Rectangle"})).unwrap()["id"].clone();
    let before = s.doc().unwrap().wb.clone();
    let undo_len = s.doc().unwrap().undo.len();
    for params in [
        json!({}),
        json!({"id": id}),
        json!({"id": id, "text": 12}),
        json!({"id": "1", "text": "bad id"}),
        json!({"id": -1, "text": "bad id"}),
        json!({"id": 1.5, "text": "bad id"}),
        json!({"id": u64::from(u32::MAX) + 1, "text": "bad id"}),
        json!({"id": 999, "text": "unknown"}),
        json!({"id": rectangle, "text": "not a text box"}),
    ] {
        assert!(matches!(s.execute("shape.setText", params), Err(crate::EngineError::BadParams { .. })));
        assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().wb, &before));
        assert_eq!(s.doc().unwrap().undo.len(), undo_len);
    }
    s.execute("sheet.insert", json!({})).unwrap();
    assert!(matches!(s.execute("shape.setText", json!({"id": id, "text": "wrong sheet"})), Err(crate::EngineError::BadParams { .. })));
    assert_eq!(s.doc().unwrap().wb.sheet(0).unwrap().shapes[0].text.text(), "Original");
    assert!(s.doc().unwrap().wb.active().unwrap().shapes.is_empty());
}

#[test]
fn shape_text_respects_sheet_protection() {
    let mut s = s();
    let id = s.execute("textBox.insert", json!({"text": "Original"})).unwrap()["id"].clone();
    s.execute("sheet.protect", json!({})).unwrap();
    let before = s.doc().unwrap().wb.clone();
    let undo_len = s.doc().unwrap().undo.len();
    assert!(s.execute("shape.setText", json!({"id": id, "text": "Changed"})).is_err());
    assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().wb, &before));
    assert_eq!(s.doc().unwrap().undo.len(), undo_len);
    s.execute("sheet.unprotect", json!({})).unwrap();
    s.execute("shape.setText", json!({"id": id, "text": "Changed"})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().shapes[0].text.text(), "Changed");
}

#[test]
fn shape_text_is_capped_like_a_cell() {
    let mut s = s();
    let id = s.execute("textBox.insert", json!({"text": "Original"})).unwrap()["id"].clone();
    // The cap counts characters, not bytes.
    let longest = "é".repeat(32_767);
    s.execute("shape.setText", json!({"id": id, "text": longest})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().shapes[0].text.text().chars().count(), 32_767);
    let undo_len = s.doc().unwrap().undo.len();
    let too_long = "x".repeat(32_768);
    assert!(matches!(s.execute("shape.setText", json!({"id": id, "text": too_long})), Err(crate::EngineError::BadParams { .. })));
    assert_eq!(s.doc().unwrap().wb.active().unwrap().shapes[0].text.text().chars().count(), 32_767);
    assert_eq!(s.doc().unwrap().undo.len(), undo_len);
}

#[test]
fn shape_text_edit_survives_xlsx_roundtrip() {
    let mut s = s();
    s.execute("textBox.insert", json!({"text": "Imported"})).unwrap();
    let saved = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    s.execute("file.open", json!({"name": "text-box.xlsx", "base64": saved["base64"]})).unwrap();
    let id = s.doc().unwrap().wb.active().unwrap().shapes[0].id;
    let text = "Edited & <escaped>\n\nLast line\n";
    s.execute("shape.setText", json!({"id": id, "text": text})).unwrap();
    let saved = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    s.execute("file.open", json!({"name": "edited.xlsx", "base64": saved["base64"]})).unwrap();
    let shape = &s.doc().unwrap().wb.active().unwrap().shapes[0];
    assert_eq!(shape.kind, kition_sheet_model::ShapeKind::TextBox);
    assert_eq!(shape.text.text(), text);
}

#[test]
fn no_border_clears_only_shared_edges_and_undo_restores_them() {
    use kition_sheet_model::{BorderLine, Borders};

    for (range, neighbors) in [
        ("B2", &[("B1", "bottom"), ("B3", "top"), ("A2", "right"), ("C2", "left")][..]),
        (
            "B2:C3",
            &[("B1", "bottom"), ("C1", "bottom"), ("B4", "top"), ("C4", "top"), ("A2", "right"), ("A3", "right"), ("D2", "left"), ("D3", "left")][..],
        ),
    ] {
        let mut s = s();
        s.execute("range.setValues", json!({"range": "A1", "values": [[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12], [13, 14, 15, 16]]})).unwrap();
        s.execute("cell.set", json!({"cell": "D4", "input": "=SUM(A1:C1)"})).unwrap();
        s.execute("format.bold", json!({"range": "A1:D4", "bold": true})).unwrap();
        for preset in ["all", "diagonalDown"] {
            s.execute("format.borders", json!({"range": "A1:D4", "preset": preset, "style": "double", "color": { "rgb": "#CC3344" }})).unwrap();
        }
        let before: Vec<_> = RangeRef::parse("A1:D4").unwrap().iter().map(|c| s.execute("cell.get", json!({"cell": c.a1()})).unwrap()).collect();
        s.execute("format.borders", json!({"range": range, "preset": "none"})).unwrap();
        let selected = RangeRef::parse(range).unwrap();
        for original in &before {
            let address = original["cell"].as_str().unwrap();
            let mut expected = original.clone();
            if selected.contains(CellRef::parse(address).unwrap()) {
                expected["style"]["borders"] = json!(Borders::default());
            } else if let Some((_, edge)) = neighbors.iter().find(|(cell, _)| *cell == address) {
                expected["style"]["borders"][*edge] = json!(BorderLine::default());
            }
            assert_eq!(s.execute("cell.get", json!({"cell": address})).unwrap(), expected, "clearing {range}, cell {address}");
        }
        s.execute("edit.undo", json!({})).unwrap();
        for original in before {
            assert_eq!(s.execute("cell.get", json!({"cell": original["cell"]})).unwrap(), original);
        }
    }
}

#[test]
fn no_border_handles_sheet_corners_without_creating_out_of_bounds_cells() {
    for (range, corner, neighbors) in [
        ("A1:B2", "A1", [("B1", "left"), ("A2", "top")]),
        ("XFC1048575:XFD1048576", "XFD1048576", [("XFC1048576", "right"), ("XFD1048575", "bottom")]),
    ] {
        let mut s = s();
        s.execute("format.borders", json!({"range": range, "preset": "all"})).unwrap();
        s.execute("format.borders", json!({"range": corner, "preset": "none"})).unwrap();
        for (neighbor, edge) in neighbors {
            assert_eq!(s.execute("cell.get", json!({"cell": neighbor})).unwrap()["style"]["borders"][edge]["style"], "none");
        }
        let sh = s.doc().unwrap().wb.active().unwrap();
        assert!(sh.cells.iter().all(|(c, _)| c.is_valid()));
        assert!(sh.cells.iter().count() <= 4);
    }
}

#[test]
fn borders_respect_sheet_formatting_protection() {
    let mut s = s();
    s.execute("format.borders", json!({"range": "A1:B2", "preset": "all"})).unwrap();
    s.execute("sheet.protect", json!({})).unwrap();
    let before = s.doc().unwrap().wb.clone();
    let undo_count = s.doc().unwrap().undo.len();
    for preset in ["none", "left"] {
        assert!(s.execute("format.borders", json!({"range": "A1", "preset": preset})).is_err());
        assert_eq!(s.doc().unwrap().wb.styles, before.styles);
        assert_eq!(s.doc().unwrap().wb.active().unwrap().cells, before.active().unwrap().cells);
        assert_eq!(s.doc().unwrap().undo.len(), undo_count);
    }
    s.execute("sheet.protect", json!({"formatCells": true})).unwrap();
    s.execute("format.borders", json!({"range": "A1", "preset": "none"})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "B1"})).unwrap()["style"]["borders"]["left"]["style"], "none");
}

#[test]
fn copy_paste_shifts_formulas() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [[1, 2], [3, 4]]})).unwrap();
    s.execute("cell.set", json!({"cell": "C1", "input": "=A1+B1"})).unwrap();
    s.execute("edit.copy", json!({"range": "C1"})).unwrap();
    s.execute("select.set", json!({"range": "C2"})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    assert_eq!(v(&s, "C2"), Value::Number(7.0));
    s.execute("edit.cut", json!({"range": "A1"})).unwrap();
    s.execute("select.set", json!({"range": "E5"})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    assert_eq!(v(&s, "E5"), Value::Number(1.0));
    let f = s.execute("cell.get", json!({"cell": "C1"})).unwrap();
    assert_eq!(f["formula"], "=E5+B1");
}

#[test]
fn rich_clipboard_copies_selected_displayed_cells_and_styles() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "outside selection"})).unwrap();
    s.execute("range.setValues", json!({"range": "B2", "values": [[0.125, "<tag>&\"\nnext"], [0.25, "last"]]})).unwrap();
    s.execute("format.numberFormat", json!({"range": "B2:B3", "code": "0.0%"})).unwrap();
    s.execute("format.bold", json!({"range": "B2", "bold": true})).unwrap();
    s.execute("format.italic", json!({"range": "B2", "italic": true})).unwrap();
    s.execute("format.color", json!({"range": "B2", "color": { "rgb": "#123456" }})).unwrap();
    s.execute("format.fillColor", json!({"range": "B2", "color": { "rgb": "#FEDCBA" }})).unwrap();
    let copied = s.execute("edit.copy", json!({"range": "B2:C3", "html": true})).unwrap();
    let html = copied["html"].as_str().expect("copy publishes HTML as well as plain text");
    assert_eq!(copied["text"], "12.5%\t\"<tag>&\"\"\nnext\"\n25.0%\tlast\n");
    assert!(html.starts_with("<table "));
    assert!(html.ends_with("</table>"));
    assert_eq!(html.matches("<tr>").count(), 2);
    assert_eq!(html.matches("<td ").count(), 4);
    assert!(html.contains("&lt;tag&gt;&amp;&quot;<br>next"));
    for content in ["12.5%", "25.0%", "font-weight:bold;", "font-style:italic;", "color:#123456;", "background:#FEDCBA;", "text-align:right;"] {
        assert!(html.contains(content), "missing {content}");
    }
    assert!(!html.contains("outside selection"));
    assert!(!html.contains("<html"));

    let cut = s.execute("edit.cut", json!({"range": "B2:C3", "html": true})).unwrap();
    assert_eq!(cut["html"], copied["html"]);
    assert_eq!(cut["text"], copied["text"]);
    s.execute("edit.paste", json!({"at": "E5", "text": cut["text"]})).unwrap();
    assert_eq!(v(&s, "E5"), Value::Number(0.125));
    assert_eq!(v(&s, "B2"), Value::Empty);
}

#[test]
fn copy_and_cut_return_html_only_when_requested() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
    for cmd in ["edit.copy", "edit.cut"] {
        for params in [json!({"range": "A1"}), json!({"range": "A1", "html": false})] {
            let r = s.execute(cmd, params).unwrap();
            assert_eq!(r["text"], "x\n");
            assert!(r.get("html").is_none(), "{cmd} must not bloat programmatic responses with HTML");
        }
        let r = s.execute(cmd, json!({"range": "A1", "html": true})).unwrap();
        assert!(r["html"].as_str().is_some_and(|h| h.contains(">x</td>")));
    }
}

#[test]
fn rich_clipboard_clips_merges_and_skips_hidden_rows() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "B2", "input": "merged"})).unwrap();
    s.execute("cell.mergeCenter", json!({"range": "B2:D5"})).unwrap();
    s.execute("row.hide", json!({"rows": "3:3"})).unwrap();
    s.execute("cell.set", json!({"cell": "E4", "input": "side"})).unwrap();
    let copied = s.execute("edit.copy", json!({"range": "B2:C4", "html": true})).unwrap();
    let html = copied["html"].as_str().expect("merged copy publishes HTML");
    assert_eq!(copied["text"], "merged\t\n\t\n");
    assert_eq!(html.matches("<tr>").count(), 2);
    assert_eq!(html.matches("<td ").count(), 1);
    assert!(html.contains("rowspan=\"2\" colspan=\"2\""));
    assert!(html.contains(">merged</td>"));

    // A selection beginning inside a merge must keep its shape without copying
    // the original anchor's value from outside the selected rectangle.
    let copied = s.execute("edit.copy", json!({"range": "C3:E5", "html": true})).unwrap();
    let html = copied["html"].as_str().expect("partially selected merge publishes HTML");
    assert_eq!(html.matches("<tr>").count(), 2);
    assert_eq!(html.matches("<td ").count(), 3);
    assert!(html.contains("rowspan=\"2\" colspan=\"2\""));
    assert!(!html.contains("merged"));
    assert!(html.contains(">side</td>"));
}

#[test]
fn rich_clipboard_omits_html_for_large_ranges_without_truncating_text() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A10001", "input": "last cell"})).unwrap();
    let copied = s.execute("edit.copy", json!({"range": "A1:A10001", "html": true})).unwrap();
    assert!(copied.get("html").is_none(), "oversized HTML must be omitted, not partially copied");
    let text = copied["text"].as_str().unwrap();
    assert_eq!(text.lines().count(), 10_001);
    assert!(text.ends_with("last cell\n"));
    let copied = s.execute("edit.copy", json!({"range": "A10001", "html": true})).unwrap();
    assert!(copied["html"].as_str().is_some_and(|html| html.contains("last cell")));
}

#[test]
fn rich_clipboard_omits_html_when_escaping_exceeds_byte_budget() {
    let mut s = s();
    // A million characters with their tabs, in cells of no more than 32767 each.
    let mut row = vec!["&".repeat(32_767); 30];
    row.push("&".repeat(1_000_000 - 30 - 30 * 32_767));
    s.execute("range.setValues", json!({"range": "A1", "values": [row]})).unwrap();
    let copied = s.execute("edit.copy", json!({"range": "A1:AE1", "html": true})).unwrap();
    assert!(copied.get("html").is_none(), "an oversized escaped value must not produce partial HTML");
    assert_eq!(copied["text"].as_str().unwrap().len(), 1_000_001);
    assert!(copied["text"].as_str().unwrap().ends_with("&\n"));
}

#[test]
fn insert_delete_rows_adjust() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [[1], [2], [3]]})).unwrap();
    s.execute("cell.set", json!({"cell": "B1", "input": "=SUM(A1:A3)"})).unwrap();
    s.execute("row.insert", json!({"rows": "2:2"})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "B1"})).unwrap()["formula"], "=SUM(A1:A4)");
    s.execute("cell.set", json!({"cell": "A2", "input": "10"})).unwrap();
    assert_eq!(v(&s, "B1"), Value::Number(16.0));
    s.execute("row.delete", json!({"rows": "1:1"})).unwrap();
    assert_eq!(v(&s, "B1"), Value::Empty);
    assert_eq!(v(&s, "A1"), Value::Number(10.0));
}

#[test]
fn inserting_or_deleting_cells_cancels_copy_mode() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [[1], [2], [3]]})).unwrap();
    s.execute("edit.cut", json!({"range": "3:3"})).unwrap();
    s.execute("row.insert", json!({"rows": "3:3"})).unwrap();
    assert!(s.clipboard.is_none());
    // The cut data is now in row 4; a paste must not move the new blank row 3 instead.
    assert!(s.execute("edit.paste", json!({"at": "A10"})).is_err());
    assert_eq!(v(&s, "A4"), Value::Number(3.0));
    s.execute("edit.copy", json!({"range": "A:A"})).unwrap();
    s.execute("column.delete", json!({"cols": "B:B"})).unwrap();
    assert!(s.clipboard.is_none());
    s.execute("edit.copy", json!({"range": "A1"})).unwrap();
    s.execute("cell.insert", json!({"range": "A1", "shift": "down"})).unwrap();
    assert!(s.clipboard.is_none());
    s.execute("edit.copy", json!({"range": "A2"})).unwrap();
    s.execute("cell.delete", json!({"range": "A1", "shift": "up"})).unwrap();
    assert!(s.clipboard.is_none());
}

#[test]
fn fill_series() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [[1], [3]]})).unwrap();
    s.execute("edit.autoFill", json!({"source": "A1:A2", "target": "A1:A6"})).unwrap();
    assert_eq!(v(&s, "A6"), Value::Number(11.0));
    s.execute("cell.set", json!({"cell": "B1", "input": "Mon"})).unwrap();
    s.execute("edit.autoFill", json!({"source": "B1", "target": "B1:B3"})).unwrap();
    assert_eq!(v(&s, "B3"), Value::from("Wed"));
    s.execute("cell.set", json!({"cell": "C1", "input": "Item 9"})).unwrap();
    s.execute("edit.autoFill", json!({"source": "C1", "target": "C1:C2"})).unwrap();
    assert_eq!(v(&s, "C2"), Value::from("Item 10"));
}

/// The fill handle: `extend` counts a single number on, where
/// `series` copies it; the rest fills as `series`; `copy` repeats the source, round and round;
/// Chinese weekdays, months, quarters and the stems and branches go on in their order.
#[test]
fn fill_extend_counts_a_single_number_on() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "5"})).unwrap();
    s.execute("edit.autoFill", json!({"source": "A1", "target": "A1:A6", "mode": "extend"})).unwrap();
    assert_eq!((v(&s, "A2"), v(&s, "A6")), (Value::Number(6.0), Value::Number(10.0)));
    s.execute("edit.autoFill", json!({"source": "A1", "target": "A1:A3", "mode": "series"})).unwrap();
    assert_eq!(v(&s, "A3"), Value::Number(5.0), "series still copies a single number");
    s.execute("range.setValues", json!({"range": "B1", "values": [[1.5], [2]]})).unwrap();
    s.execute("edit.autoFill", json!({"source": "B1:B2", "target": "B1:B5", "mode": "copy"})).unwrap();
    assert_eq!((v(&s, "B3"), v(&s, "B4"), v(&s, "B5")), (Value::Number(1.5), Value::Number(2.0), Value::Number(1.5)));
    for (cell, input, third) in [
        ("C1", "Item1", "Item3"),
        ("D1", "x1y", "x3y"),
        ("E1", "Monday", "Wednesday"),
        ("F1", "abc", "abc"),
        ("G1", "星期一", "星期三"),
        ("H1", "十一月", "一月"),
        ("I1", "第三季度", "第一季度"),
        ("J1", "甲", "丙"),
    ] {
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
        let col = &cell[..1];
        s.execute("edit.autoFill", json!({"source": cell, "target": format!("{col}1:{col}3"), "mode": "extend"})).unwrap();
        assert_eq!(v(&s, &format!("{col}3")), Value::from(third), "{input}");
    }
    s.execute("cell.set", json!({"cell": "K1", "input": "2026-11-27"})).unwrap();
    s.execute("edit.autoFill", json!({"source": "K1", "target": "K1:K2", "mode": "extend"})).unwrap();
    let (Value::Number(a), Value::Number(b)) = (v(&s, "K1"), v(&s, "K2")) else { panic!("dates are numbers") };
    assert_eq!(b - a, 1.0, "a date goes on a day");
}

#[test]
fn insert_delete_cells_adjust() {
    let formula = |s: &mut Session, a: &str| s.execute("cell.get", json!({"cell": a})).unwrap()["formula"].clone();
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [[1], [2], [3], [4], [5]]})).unwrap();
    s.execute("cell.set", json!({"cell": "C1", "input": "=SUM(A1:A5)"})).unwrap();
    s.execute("cell.set", json!({"cell": "C2", "input": "=A4*10"})).unwrap();
    s.execute("cell.set", json!({"cell": "C3", "input": "=SUM(A1:B5)"})).unwrap();
    s.execute("name.define", json!({"name": "Fourth", "refersTo": "=Sheet1!$A$4"})).unwrap();
    s.execute(
        "conditionalFormat.apply",
        json!({"range": "A4:A5", "rule": {"kind": "cellValue", "operator": "greaterThan", "value": "3", "preset": "redText"}}),
    )
    .unwrap();
    s.execute("data.validation", json!({"range": "A5", "kind": "whole", "operator": "greaterThan", "value": "0"})).unwrap();
    s.execute("chart.insert", json!({"range": "A1:A5", "kind": "line"})).unwrap();
    // Insert A3 shifting down: ranges across the insertion grow, references below move.
    s.execute("cell.insert", json!({"range": "A3", "shift": "down"})).unwrap();
    assert_eq!(formula(&mut s, "C1"), "=SUM(A1:A6)");
    assert_eq!(formula(&mut s, "C2"), "=A5*10");
    assert_eq!(formula(&mut s, "C3"), "=SUM(A1:B5)");
    assert_eq!(v(&s, "C2"), Value::Number(40.0));
    let sh = s.doc().unwrap().wb.active().unwrap().clone();
    assert_eq!(s.doc().unwrap().wb.names[0].formula, "Sheet1!$A$5");
    assert_eq!(sh.cond_formats[0].ranges[0].a1(), "A5:A6");
    assert_eq!(sh.validations[0].ranges[0].a1(), "A6");
    assert_eq!(reference(&sh.charts[0].series[0].values), "Sheet1!$A$1:$A$6");
    // Delete A5 (the 4) shifting up: references to it become #REF!, those below move up.
    s.execute("cell.delete", json!({"range": "A5", "shift": "up"})).unwrap();
    assert_eq!(formula(&mut s, "C1"), "=SUM(A1:A5)");
    assert_eq!(formula(&mut s, "C2"), "=#REF!*10");
    assert_eq!(s.doc().unwrap().wb.names[0].formula, "#REF!");
    assert_eq!(v(&s, "C1"), Value::Number(11.0));
    let sh = s.doc().unwrap().wb.active().unwrap().clone();
    assert_eq!(sh.cond_formats[0].ranges[0].a1(), "A5");
    assert_eq!(sh.validations[0].ranges[0].a1(), "A5");
    assert_eq!(reference(&sh.charts[0].series[0].values), "Sheet1!$A$1:$A$5");
    // Shifting right and left.
    s.execute("range.setValues", json!({"range": "E1", "values": [[1, 2, 3]]})).unwrap();
    s.execute("cell.set", json!({"cell": "E3", "input": "=G1+SUM(E1:G1)"})).unwrap();
    s.execute("cell.insert", json!({"range": "F1", "shift": "right"})).unwrap();
    assert_eq!(formula(&mut s, "E3"), "=H1+SUM(E1:H1)");
    s.execute("cell.delete", json!({"range": "E1:F1", "shift": "left"})).unwrap();
    assert_eq!(formula(&mut s, "E3"), "=F1+SUM(E1:F1)");
    assert_eq!(v(&s, "E3"), Value::Number(8.0));
}

#[test]
fn sort_and_filter() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Name", "Score"], ["b", 2], ["c", 3], ["a", 1]]})).unwrap();
    s.execute("select.set", json!({"cell": "B2"})).unwrap();
    s.execute("data.sortDescending", json!({})).unwrap();
    assert_eq!(v(&s, "A2"), Value::from("c"));
    assert_eq!(v(&s, "A1"), Value::from("Name"));
    s.execute("data.filter", json!({})).unwrap();
    let r = s.execute("data.filterBy", json!({"column": "B", "custom": {"operator": ">", "value": "1"}})).unwrap();
    assert_eq!(r["hiddenRows"], 1);
}

/// A sheet with locked data in A1:B3, unlocked cells in D1:D3 and row 10, then protected.
fn protected(extra: serde_json::Value) -> Session {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [[1], [2], [3]]})).unwrap();
    s.execute("cell.set", json!({"cell": "B1", "input": "=A1+D1"})).unwrap();
    s.execute("range.setValues", json!({"range": "D1", "values": [[10], [20], [30]]})).unwrap();
    s.execute("cell.lock", json!({"range": "D1:D3", "locked": false})).unwrap();
    s.execute("cell.lock", json!({"range": "10:10", "locked": false})).unwrap();
    s.execute("sheet.protect", extra).unwrap();
    s
}

#[test]
fn protection_refuses_edits_of_locked_cells() {
    let refused = |s: &mut Session, id: &str, p: serde_json::Value| {
        let before = s.doc().unwrap().wb.clone();
        let e = s.execute(id, p).expect_err(id).to_string();
        assert!(e.contains("protected sheet"), "{id}: {e}");
        assert_eq!(*s.doc().unwrap().wb, *before, "{id} changed the workbook");
    };
    let mut s = protected(json!({}));
    refused(&mut s, "cell.set", json!({"cell": "A1", "input": "9"}));
    refused(&mut s, "edit.clearContents", json!({"range": "A1:A3"}));
    refused(&mut s, "edit.clearAll", json!({"range": "A1"}));
    refused(&mut s, "range.setValues", json!({"range": "A2", "values": [[9]]}));
    refused(&mut s, "range.fill", json!({"range": "A5:A6", "input": "x"}));
    refused(&mut s, "edit.fillDown", json!({"range": "A1:A3"}));
    refused(&mut s, "edit.fillRight", json!({"range": "A1:B1"}));
    refused(&mut s, "edit.fillUp", json!({"range": "A1:A3"}));
    refused(&mut s, "edit.fillLeft", json!({"range": "A1:B1"}));
    refused(&mut s, "edit.autoFill", json!({"source": "A1", "target": "A1:A5"}));
    s.execute("edit.copy", json!({"range": "D1"})).unwrap();
    refused(&mut s, "edit.paste", json!({"at": "A2"}));
    refused(&mut s, "edit.paste", json!({"at": "A2", "text": "x\ty"}));
    refused(&mut s, "row.delete", json!({"rows": "2:2"}));
    refused(&mut s, "column.delete", json!({"cols": "A:A"}));
    refused(&mut s, "row.insert", json!({"rows": "1:1"}));
    refused(&mut s, "cell.delete", json!({"range": "A1", "shift": "up"}));
    refused(&mut s, "cell.insert", json!({"range": "A1", "shift": "down"}));
    refused(&mut s, "edit.replace", json!({"text": "2", "replacement": "5", "all": true}));
    refused(&mut s, "data.goalSeek", json!({"set": "B1", "to": 50, "changing": "A1"}));
    // Unlocked cells stay editable.
    s.execute("edit.paste", json!({"at": "D2"})).unwrap();
    assert_eq!(v(&s, "D2"), Value::Number(10.0));
    s.execute("range.setValues", json!({"range": "D2", "values": [[5]]})).unwrap();
    s.execute("edit.fillDown", json!({"range": "D1:D3"})).unwrap();
    assert_eq!(v(&s, "D3"), Value::Number(10.0));
    s.execute("edit.clearContents", json!({"range": "D3"})).unwrap();
    assert_eq!(v(&s, "D3"), Value::Empty);
    s.execute("data.goalSeek", json!({"set": "B1", "to": 50, "changing": "D1"})).unwrap();
    assert!((v(&s, "B1").as_f64().unwrap() - 50.0).abs() < 0.001);
    s.execute("edit.replace", json!({"text": "49", "replacement": "48", "wholeCell": true, "all": true})).unwrap();
    assert_eq!(v(&s, "A1"), Value::Number(1.0));
}

#[test]
fn protection_allows_permitted_row_and_column_edits() {
    let mut s = protected(json!({"insertRows": true, "deleteRows": true, "insertColumns": true}));
    // Inserting shifts locked cells, which the protection allows.
    s.execute("row.insert", json!({"rows": "1:1"})).unwrap();
    assert_eq!(v(&s, "A2"), Value::Number(1.0));
    s.execute("column.insert", json!({"cols": "A:A"})).unwrap();
    // Deleting a row with locked cells isn't; deleting an unlocked row is.
    assert!(s.execute("row.delete", json!({"rows": "2:2"})).is_err());
    s.execute("row.delete", json!({"rows": "11:11"})).unwrap();
    assert!(s.execute("column.delete", json!({"cols": "Z:Z"})).is_err());
}

#[test]
fn hidden_formulas_stay_hidden_on_protected_sheets() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "=SEQUENCE(3)*7"})).unwrap();
    s.execute("cell.set", json!({"cell": "B1", "input": "=1+1"})).unwrap();
    s.execute("format.set", json!({"range": "A1", "style": {"protection": {"locked": true, "hidden": true}}})).unwrap();
    s.execute("formula.showFormulas", json!({"showFormulas": true})).unwrap();
    let text = |s: &Session, a: &str| {
        let d = s.doc().unwrap();
        let sh = d.wb.active().unwrap();
        crate::display::cell_text(&d.wb, sh, CellRef::parse(a).unwrap())
    };
    assert_eq!(text(&s, "A1"), "=SEQUENCE(3)*7");
    assert_eq!(s.execute("edit.find", json!({"text": "SEQUENCE", "all": true})).unwrap()["count"], 1);
    s.execute("sheet.protect", json!({})).unwrap();
    assert_eq!(text(&s, "A1"), "7");
    assert_eq!(text(&s, "B1"), "=1+1");
    let d = s.doc().unwrap();
    let sh = d.wb.active().unwrap();
    assert!(crate::display::formula_hidden(&d.wb, sh, CellRef::parse("A2").unwrap()));
    assert!(!crate::display::formula_hidden(&d.wb, sh, CellRef::parse("B1").unwrap()));
    assert!(s.execute("edit.find", json!({"text": "SEQUENCE", "all": true})).is_err());
    let r = s.execute("edit.find", json!({"text": "7", "all": true})).unwrap();
    assert_eq!(r["results"][0]["value"], "7");
}

#[test]
fn formatting_and_styles() {
    let mut s = s();
    s.execute("select.set", json!({"range": "A1:B2"})).unwrap();
    s.execute("format.bold", json!({})).unwrap();
    s.execute("format.fillColor", json!({"color": { "rgb": "#FFFF00" }})).unwrap();
    s.execute("cell.mergeCenter", json!({})).unwrap();
    let c = s.execute("cell.get", json!({"cell": "B2"})).unwrap();
    assert_eq!(c["style"]["font"]["bold"], true);
    assert_eq!(c["merge"], "A1:B2");
    s.execute("style.apply", json!({"range": "D1", "name": "Good"})).unwrap();
}

#[test]
fn redefining_a_built_in_cell_style_keeps_it_built_in_and_marks_it_changed() {
    let mut s = s();
    {
        let wb = std::sync::Arc::make_mut(&mut s.doc_mut().unwrap().wb);
        wb.cell_styles.push(("Good".into(), kition_sheet_model::Style::default()));
        wb.cell_style_info.insert("Good".into(), kition_sheet_model::CellStyleInfo { builtin: Some(26), ..Default::default() });
    }
    s.execute("format.bold", json!({})).unwrap();
    s.execute("style.add", json!({"name": "good"})).unwrap();
    s.execute("style.add", json!({"name": "Mine"})).unwrap();
    let wb = &s.doc().unwrap().wb;
    assert_eq!(
        wb.cell_style_info.get("good"),
        Some(&kition_sheet_model::CellStyleInfo { builtin: Some(26), custom_builtin: true, ..Default::default() })
    );
    assert!(!wb.cell_style_info.contains_key("Good") && !wb.cell_style_info.contains_key("Mine"));
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.cell_style_info.get("Good").map(|i| i.custom_builtin), Some(false));
}

#[test]
fn spill_references_roundtrip_through_xlsx() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "B1", "input": "=SEQUENCE(4)"})).unwrap();
    s.execute("cell.set", json!({"cell": "C1", "input": "=sum(b1#)"})).unwrap();
    s.execute("name.define", json!({"name": "Seq", "refersTo": "=Sheet1!$B$1#"})).unwrap();
    s.execute("cell.set", json!({"cell": "C2", "input": "=MAX(Seq)"})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "C1"})).unwrap()["formula"], "=SUM(B1#)");
    assert_eq!((v(&s, "C1"), v(&s, "C2")), (Value::Number(10.0), Value::Number(4.0)));
    let r = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    let b64 = r["base64"].as_str().unwrap().to_string();
    s.execute("file.open", json!({"name": "x.xlsx", "base64": b64})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "C1"})).unwrap()["formula"], "=SUM(B1#)");
    assert_eq!(s.doc().unwrap().wb.names[0].formula, "Sheet1!$B$1#");
    assert_eq!((v(&s, "C1"), v(&s, "C2")), (Value::Number(10.0), Value::Number(4.0)));
}

#[test]
fn tables_and_structured_refs() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Item", "Qty"], ["x", 2], ["y", 5]]})).unwrap();
    s.execute("table.insert", json!({"range": "A1:B3"})).unwrap();
    s.execute("cell.set", json!({"cell": "D1", "input": "=SUM(Table1[Qty])"})).unwrap();
    assert_eq!(v(&s, "D1"), Value::Number(7.0));
    s.execute("table.totalRow", json!({"totalRow": true, "table": "Table1"})).unwrap();
    assert_eq!(v(&s, "B4"), Value::Number(7.0));
}

#[test]
fn create_names_from_selection() {
    let names = |s: &Session| -> Vec<(String, String)> {
        let mut v: Vec<_> = s.doc().unwrap().wb.names.iter().map(|n| (n.name.clone(), n.formula.clone())).collect();
        v.sort();
        v
    };
    let named = |n: &str, f: &str| (n.to_string(), f.to_string());
    let mut s = s();
    s.execute(
        "range.setValues",
        json!({"range": "A1", "values": [["", "Jan", "Feb", ""], ["North", 1, 2, "N"], ["South", 3, 4, "S"], ["", "First", "Second", ""]]}),
    )
    .unwrap();
    s.execute("name.addFromSelection", json!({"range": "A1:D4", "top": false, "bottom": true, "right": true})).unwrap();
    assert_eq!(
        names(&s),
        [named("First", "Sheet1!$B$1:$B$3"), named("N", "Sheet1!$A$2:$C$2"), named("S", "Sheet1!$A$3:$C$3"), named("Second", "Sheet1!$C$1:$C$3")]
    );
    // Existing names are kept unless replacing is asked for.
    let r = s.execute("name.addFromSelection", json!({"range": "A1:C3", "top": true, "left": true})).unwrap();
    assert_eq!(r["created"], 4);
    let r = s.execute("name.addFromSelection", json!({"range": "B1:C3", "top": true})).unwrap();
    assert_eq!((r["created"].clone(), r["skipped"].clone()), (json!(0), json!(["Jan", "Feb"])));
    s.execute("cell.set", json!({"cell": "B1", "input": "N"})).unwrap();
    let r = s.execute("name.addFromSelection", json!({"range": "B1:B3", "replace": true})).unwrap();
    assert_eq!(r["created"], 1);
    assert!(names(&s).contains(&named("N", "Sheet1!$B$2:$B$3")));
    assert!(names(&s).contains(&named("North", "Sheet1!$B$2:$C$2")));
}

#[test]
fn names_that_look_like_references_are_refused() {
    let mut s = s();
    for bad in ["R1C1", "r2", "C3", "RC", "R", "c", "rc12", "A1", "XFD1048576", "1st"] {
        assert!(s.execute("name.define", json!({"name": bad, "refersTo": "=1"})).is_err(), "{bad}");
    }
    for good in ["R1C1X", "Rate", "RCx", "Rx", "_R1", "Cost"] {
        s.execute("name.define", json!({"name": good, "refersTo": "=1"})).unwrap();
    }
}

#[test]
fn lambda_names_keep_their_case_in_calls() {
    let mut s = s();
    s.execute("name.define", json!({"name": "Double", "refersTo": "=LAMBDA(x,x*2)"})).unwrap();
    s.execute("name.define", json!({"name": "Quad", "refersTo": "=LAMBDA(x,Double(Double(x)))"})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "=double(4)+Quad(1)+sum(1)"})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "A1"})).unwrap()["formula"], "=Double(4)+Quad(1)+SUM(1)");
    assert_eq!(v(&s, "A1"), Value::Number(13.0));
    let r = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    let b64 = r["base64"].as_str().unwrap().to_string();
    s.execute("file.open", json!({"name": "x.xlsx", "base64": b64})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "A1"})).unwrap()["formula"], "=Double(4)+Quad(1)+SUM(1)");
    let quad = s.doc().unwrap().wb.names.iter().find(|n| n.name == "Quad").unwrap().formula.clone();
    assert_eq!(quad, "LAMBDA(x,Double(Double(x)))");
    assert_eq!(v(&s, "A1"), Value::Number(13.0));
}

#[test]
fn sheets() {
    let mut s = s();
    s.execute("sheet.insert", json!({})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "5"})).unwrap();
    s.execute("sheet.rename", json!({"name": "Data"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "=Data!A1*2"})).unwrap();
    assert_eq!(v(&s, "A1"), Value::Number(10.0));
    s.execute("sheet.rename", json!({"sheet": "Data", "name": "My Data"})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "A1"})).unwrap()["formula"], "='My Data'!A1*2");
}

/// Renaming a sheet rewrites every reference to it, quoting the new name where a formula must
/// (a number, a space) and not where it need not (Chinese), so each formula keeps its value.
#[test]
fn renaming_a_sheet_rewrites_every_reference_to_it() {
    let mut s = s();
    s.execute("sheet.rename", json!({"name": "工作表1"})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "10"})).unwrap();
    s.execute("cell.set", json!({"cell": "A2", "input": "32"})).unwrap();
    s.execute("sheet.insert", json!({"name": "工作表2"})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "5"})).unwrap();
    s.execute("sheet.insert", json!({"name": "Results"})).unwrap();
    s.execute("name.define", json!({"name": "Base", "refersTo": "=工作表1!$A$1:$A$2"})).unwrap();
    for (cell, input) in [
        ("A1", "=工作表1!A1"),
        ("A2", "=SUM(工作表1:工作表2!A1)"),
        ("A3", "=SUM(Base)"),
        ("A4", "=工作表1!A1+工作表2!A1"),
        ("A5", "=INDIRECT(\"工作表1!A2\")"),
    ] {
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    s.execute("link.insert", json!({"cell": "B1", "target": "工作表1!A2", "text": "go"})).unwrap();
    let formula = |s: &mut Session, cell: &str| s.execute("cell.get", json!({"cell": cell, "sheet": "Results"})).unwrap()["formula"].clone();
    let values = |s: &Session| -> Vec<Value> {
        let wb = &s.doc().unwrap().wb;
        let sheet = wb.sheet(wb.sheet_index("Results").unwrap()).unwrap();
        ["A1", "A2", "A3", "A4", "A5"].iter().map(|a| sheet.value(CellRef::parse(a).unwrap())).collect()
    };
    let before = values(&s);
    assert_eq!(before, [10.0, 15.0, 42.0, 15.0, 32.0].map(Value::Number));

    // A number is quoted.
    s.execute("sheet.rename", json!({"sheet": "工作表1", "name": "2026"})).unwrap();
    assert_eq!(formula(&mut s, "A1"), "='2026'!A1");
    assert_eq!(formula(&mut s, "A2"), "=SUM('2026:工作表2'!A1)");
    assert_eq!(formula(&mut s, "A4"), "='2026'!A1+工作表2!A1");
    let base = s.doc().unwrap().wb.names.iter().find(|n| n.name == "Base").unwrap().formula.clone();
    assert_eq!(base, "'2026'!$A$1:$A$2");
    // A space is quoted; the quoted old name is found as well.
    s.execute("sheet.rename", json!({"sheet": "2026", "name": "Q1 Sales"})).unwrap();
    assert_eq!(formula(&mut s, "A1"), "='Q1 Sales'!A1");
    assert_eq!(formula(&mut s, "A2"), "=SUM('Q1 Sales:工作表2'!A1)");
    // Chinese needs no quotes.
    s.execute("sheet.rename", json!({"sheet": "Q1 Sales", "name": "一季度"})).unwrap();
    assert_eq!(formula(&mut s, "A1"), "=一季度!A1");
    assert_eq!(formula(&mut s, "A4"), "=一季度!A1+工作表2!A1");
    let base = s.doc().unwrap().wb.names.iter().find(|n| n.name == "Base").unwrap().formula.clone();
    assert_eq!(base, "一季度!$A$1:$A$2");
    // A sheet name inside text is text: INDIRECT's string is left alone (and now finds nothing).
    assert_eq!(formula(&mut s, "A5"), "=INDIRECT(\"工作表1!A2\")");
    let after = values(&s);
    assert_eq!(after[..4], before[..4], "each formula keeps its value");
    // The link to a place in the workbook follows the sheet too.
    let wb = &s.doc().unwrap().wb;
    let link = &wb.sheet(wb.sheet_index("Results").unwrap()).unwrap().hyperlinks[&CellRef::parse("B1").unwrap()];
    assert_eq!(link.target.trim_start_matches('#'), "一季度!A2");
    // The new name's references calculate: a change on the renamed sheet reaches them.
    s.execute("cell.set", json!({"cell": "一季度!A1", "input": "20"})).unwrap();
    let wb = &s.doc().unwrap().wb;
    assert_eq!(wb.sheet(wb.sheet_index("Results").unwrap()).unwrap().value(CellRef::parse("A1").unwrap()), Value::Number(20.0));
}

/// Renaming rewrites the conditional formats and validations that name the sheet.
#[test]
fn renaming_a_sheet_rewrites_rules_that_name_it() {
    let mut s = s();
    s.execute("sheet.insert", json!({"name": "Lists"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    let mut doc = s.doc().unwrap().wb.as_ref().clone();
    let sheet = std::sync::Arc::make_mut(doc.sheets.get_mut(0).unwrap());
    let range = kition_sheet_core::RangeRef::parse("A1:A3").unwrap();
    sheet.cond_formats.push(kition_sheet_model::CondFormat {
        ranges: vec![range],
        rule: kition_sheet_model::CfRule::Expression { formula: "A1>Lists!$B$1".into(), style: Box::default() },
        priority: 1,
        stop_if_true: false,
        in_file: Default::default(),
    });
    sheet.validations.push(kition_sheet_model::Validation {
        ranges: vec![range],
        kind: kition_sheet_model::ValidationKind::List,
        f1: "Lists!$A$1:$A$5".into(),
        ..Default::default()
    });
    s.doc_mut().unwrap().wb = std::sync::Arc::new(doc);
    s.execute("sheet.rename", json!({"sheet": "Lists", "name": "Pick List"})).unwrap();
    let wb = &s.doc().unwrap().wb;
    let sheet = wb.sheet(0).unwrap();
    match &sheet.cond_formats[0].rule {
        kition_sheet_model::CfRule::Expression { formula, .. } => assert_eq!(formula, "A1>'Pick List'!$B$1"),
        other => panic!("{other:?}"),
    }
    assert_eq!(sheet.validations[0].f1, "'Pick List'!$A$1:$A$5");
}

/// Moving a sheet (a tab dragged, or moved left or right) leaves the active sheet in view with
/// its selection, each sheet keeps the selection it remembers, references keep finding their
/// sheets by name, and Undo puts the order back.
#[test]
fn moving_a_sheet_keeps_the_active_sheet_and_each_selection() {
    let mut s = s();
    s.execute("sheet.rename", json!({"name": "工作表1"})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "10"})).unwrap();
    s.execute("select.set", json!({"range": "B10"})).unwrap();
    s.execute("sheet.insert", json!({"name": "工作表2"})).unwrap();
    s.execute("cell.set", json!({"cell": "B1", "input": "=工作表1!A1"})).unwrap();
    s.execute("sheet.insert", json!({"name": "工作表3"})).unwrap();
    s.execute("select.set", json!({"range": "B2:C4"})).unwrap();
    let order = |s: &Session| s.doc().unwrap().wb.sheets.iter().map(|sh| sh.name.clone()).collect::<Vec<_>>();
    let active = |s: &Session| s.doc().unwrap().wb.active().unwrap().name.clone();

    // Another sheet moves: 工作表3 stays active with B2:C4.
    s.execute("sheet.move", json!({"sheet": "工作表1", "to": 2})).unwrap();
    assert_eq!(order(&s), ["工作表2", "工作表3", "工作表1"]);
    assert_eq!(active(&s), "工作表3");
    assert_eq!(s.doc().unwrap().selection.a1(), "B2:C4");
    // Each sheet's selection went with it.
    s.execute("sheet.activate", json!({"sheet": "工作表1"})).unwrap();
    assert_eq!(s.doc().unwrap().selection.a1(), "B10");
    // The active sheet moves: it stays active.
    s.execute("sheet.move", json!({"sheet": "工作表1", "to": 0})).unwrap();
    assert_eq!(order(&s), ["工作表1", "工作表2", "工作表3"]);
    assert_eq!(active(&s), "工作表1");
    assert_eq!(s.doc().unwrap().selection.a1(), "B10");
    // A move to where the sheet is changes nothing and adds no undo step.
    let steps = s.doc().unwrap().undo.len();
    s.execute("sheet.move", json!({"sheet": "工作表1", "to": 0})).unwrap();
    assert_eq!(s.doc().unwrap().undo.len(), steps);
    // References find their sheet by name, whatever the order.
    s.execute("sheet.move", json!({"sheet": "工作表2", "to": 0})).unwrap();
    s.execute("cell.set", json!({"cell": "工作表1!A1", "input": "20"})).unwrap();
    let wb = &s.doc().unwrap().wb;
    assert_eq!(wb.sheet(wb.sheet_index("工作表2").unwrap()).unwrap().value(CellRef::parse("B1").unwrap()), Value::Number(20.0));
    // Undo the edit, then the move.
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(order(&s), ["工作表1", "工作表2", "工作表3"]);
    // Moving the workbook's only sheet does nothing.
    let mut one = self::s();
    one.execute("sheet.move", json!({"sheet": 0, "to": 3})).unwrap();
    assert_eq!(order(&one), ["Sheet1"]);
}

/// A new sheet opens at A1 and the sheet that was in view keeps its selection; a hidden sheet can
/// be deleted while a visible one is left; deleting the sheet in view shows its right-hand
/// neighbour, and deleting another sheet leaves the selection as it is.
#[test]
fn inserting_and_deleting_sheets_keep_each_selection() {
    let mut s = s();
    let names = |s: &Session| s.doc().unwrap().wb.sheets.iter().map(|sh| sh.name.clone()).collect::<Vec<_>>();
    let selection = |s: &Session| s.doc().unwrap().selection.a1();
    s.execute("select.set", json!({"range": "B10"})).unwrap();
    s.execute("sheet.insert", json!({})).unwrap();
    assert_eq!(selection(&s), "A1");
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    assert_eq!(selection(&s), "B10");
    s.execute("sheet.hide", json!({"sheet": "Sheet2"})).unwrap();
    s.execute("sheet.delete", json!({"sheet": "Sheet2"})).unwrap();
    assert_eq!(names(&s), ["Sheet1"]);
    assert!(s.execute("sheet.delete", json!({"sheet": "Sheet1"})).is_err(), "the last visible sheet stays");
    s.execute("sheet.insert", json!({"name": "B"})).unwrap();
    s.execute("sheet.insert", json!({"name": "C"})).unwrap();
    assert_eq!(names(&s), ["Sheet1", "B", "C"]);
    s.execute("select.set", json!({"range": "E5"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "B"})).unwrap();
    s.execute("sheet.delete", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "C");
    assert_eq!(selection(&s), "E5");
    s.execute("sheet.delete", json!({"sheet": "Sheet1"})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "C");
    assert_eq!(selection(&s), "E5");
}

/// Hiding the active sheet shows its neighbour on the right (else on the left), with that sheet's
/// selection.
#[test]
fn hiding_the_active_sheet_activates_its_neighbour() {
    let mut s = s();
    for name in ["Sheet2", "Sheet3", "Sheet4"] {
        s.execute("sheet.insert", json!({"name": name})).unwrap();
    }
    s.execute("sheet.activate", json!({"sheet": "Sheet3"})).unwrap();
    s.execute("select.set", json!({"range": "C5"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet4"})).unwrap();
    s.execute("sheet.hide", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "Sheet3");
    assert_eq!(s.doc().unwrap().selection.a1(), "C5");
    s.execute("sheet.activate", json!({"sheet": "Sheet2"})).unwrap();
    s.execute("sheet.hide", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "Sheet3");
    s.execute("sheet.unhide", json!({"sheet": "Sheet4"})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "Sheet4");
}

#[test]
fn sheet_operations_keep_names_on_their_sheets() {
    let names = |s: &Session| -> Vec<(String, Option<String>, String)> {
        let wb = &s.doc().unwrap().wb;
        let mut v: Vec<_> =
            wb.names.iter().map(|n| (n.name.clone(), n.scope.and_then(|i| wb.sheet(i)).map(|s| s.name.clone()), n.formula.clone())).collect();
        v.sort();
        v
    };
    let named = |n: &str, scope: Option<&str>, f: &str| (n.to_string(), scope.map(str::to_string), f.to_string());
    let mut s = s();
    s.execute("sheet.insert", json!({"name": "Data"})).unwrap();
    s.execute("sheet.insert", json!({"name": "Notes"})).unwrap();
    s.execute("name.define", json!({"name": "Rate", "refersTo": "=Data!$A$1", "scope": "Data"})).unwrap();
    s.execute("name.define", json!({"name": "Rate", "refersTo": "=Notes!$B$1", "scope": "Notes"})).unwrap();
    s.execute("name.define", json!({"name": "Total", "refersTo": "=Data!$C$1"})).unwrap();
    // Moving Data (index 1) to the end: its names go with it.
    s.execute("sheet.move", json!({"sheet": "Data", "to": 2})).unwrap();
    assert_eq!(names(&s), [named("Rate", Some("Data"), "Data!$A$1"), named("Rate", Some("Notes"), "Notes!$B$1"), named("Total", None, "Data!$C$1")]);
    // Copying Data to the front copies its sheet-level names, referring to the copy.
    s.execute("sheet.move", json!({"sheet": "Data", "to": 0, "copy": true})).unwrap();
    assert_eq!(s.doc().unwrap().wb.sheets[0].name, "Data(2)");
    assert_eq!(
        names(&s),
        [
            named("Rate", Some("Data"), "Data!$A$1"),
            named("Rate", Some("Data(2)"), "'Data(2)'!$A$1"),
            named("Rate", Some("Notes"), "Notes!$B$1"),
            named("Total", None, "Data!$C$1")
        ]
    );
    // Deleting Data removes its names; names referring to it become #REF!.
    s.execute("sheet.delete", json!({"sheet": "Data"})).unwrap();
    assert_eq!(
        names(&s),
        [named("Rate", Some("Data(2)"), "'Data(2)'!$A$1"), named("Rate", Some("Notes"), "Notes!$B$1"), named("Total", None, "#REF!")]
    );
    // Deleting a name in one scope keeps the others.
    s.execute("name.delete", json!({"name": "rate", "scope": "Notes"})).unwrap();
    assert_eq!(names(&s), [named("Rate", Some("Data(2)"), "'Data(2)'!$A$1"), named("Total", None, "#REF!")]);
    assert!(s.execute("name.delete", json!({"name": "Total", "scope": "Notes"})).is_err());
    s.execute("name.delete", json!({"name": "Total", "scope": "Workbook"})).unwrap();
    assert_eq!(names(&s).len(), 1);
}

#[test]
fn deleting_a_3d_span_end_sheet_keeps_the_rest() {
    let book = || {
        let mut s = s();
        for name in ["Sheet2", "Sheet3", "Results"] {
            s.execute("sheet.insert", json!({"name": name})).unwrap();
        }
        for (sheet, n) in [("Sheet1", 3), ("Sheet2", 5), ("Sheet3", 7)] {
            s.execute("sheet.activate", json!({"sheet": sheet})).unwrap();
            s.execute("cell.set", json!({"cell": "A1", "input": n.to_string()})).unwrap();
        }
        s.execute("sheet.activate", json!({"sheet": "Results"})).unwrap();
        s.execute("cell.set", json!({"cell": "A1", "input": "=SUM(Sheet1:Sheet3!A1)"})).unwrap();
        s.execute("cell.set", json!({"cell": "B1", "input": "=Sheet1!A1"})).unwrap();
        s
    };
    let gone = Value::Error(kition_sheet_core::CellError::Ref);
    for (deleted, total, direct) in [("Sheet1", 12.0, gone), ("Sheet3", 8.0, Value::Number(3.0)), ("Sheet2", 10.0, Value::Number(3.0))] {
        let mut s = book();
        s.execute("sheet.delete", json!({"sheet": deleted})).unwrap();
        s.execute("sheet.activate", json!({"sheet": "Results"})).unwrap();
        assert_eq!(v(&s, "A1"), Value::Number(total), "deleting {deleted}");
        assert_eq!(v(&s, "B1"), direct, "deleting {deleted}");
    }
}

#[test]
fn xlsx_roundtrip_through_engine() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["a", 1], ["b", 2]]})).unwrap();
    s.execute("cell.set", json!({"cell": "B3", "input": "=SUM(B1:B2)"})).unwrap();
    let r = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    let b64 = r["base64"].as_str().unwrap().to_string();
    s.execute("file.open", json!({"name": "x.xlsx", "base64": b64})).unwrap();
    assert_eq!(v(&s, "B3"), Value::Number(3.0));
}

fn ods_fixture() -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in [
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
        (
            "META-INF/manifest.xml",
            r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#,
        ),
        (
            "content.xml",
            r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2" office:version="1.3"><office:body><office:spreadsheet><table:table table:name="Data"><table:table-row><table:table-cell office:value-type="float" office:value="42" table:formula="of:=SUM([.B1:.B2])"/><table:table-cell office:value-type="string"><text:p>Original data</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#,
        ),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn ods_import_keeps_cached_values_and_reports_limits() {
    let bytes = ods_fixture();
    assert_eq!(kition_sheet_xlsx::sniff(&bytes), kition_sheet_xlsx::Format::Ods);
    for name in ["source.ods", "source.xlsx"] {
        let mut s = s();
        let r = s.execute("file.open", json!({"name": name, "base64": crate::io::base64_encode(&bytes)})).unwrap();
        assert!(!r["warnings"].as_array().unwrap().is_empty());
        assert!(s.take_ui_requests().iter().any(|r| matches!(r, crate::UiRequest::Message(_))));
        assert!(s.doc().unwrap().path.is_none());
        assert!(s.doc().unwrap().display_title().ends_with(".xlsx"));
        assert_eq!(v(&s, "A1"), Value::Number(42.0));
        assert_eq!(v(&s, "B1"), Value::from("Original data"));
        assert!(s.doc().unwrap().wb.active().unwrap().cell(CellRef::parse("A1").unwrap()).unwrap().formula.is_none());
        let saved = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
        s.execute("file.open", json!({"name": "imported.xlsx", "base64": saved["base64"]})).unwrap();
        assert_eq!(v(&s, "A1"), Value::Number(42.0));
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn ods_import_never_reuses_source_as_save_target() {
    #[allow(clippy::disallowed_methods)] // native-only test: a unique temp dir name
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("kition-sheet-ods-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let bytes = ods_fixture();
    for name in ["source.ods", "disguised.xlsx"] {
        let path = dir.join(name);
        std::fs::write(&path, &bytes).unwrap();
        let mut s = s();
        s.execute("file.open", json!({"path": path})).unwrap();
        s.take_ui_requests();
        s.execute("cell.set", json!({"cell": "A1", "input": "43"})).unwrap();
        s.execute("file.save", json!({})).unwrap();
        assert!(s.take_ui_requests().iter().any(|r| matches!(r, crate::UiRequest::Dialog(name, _) if name == "saveAs")));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(s.execute("file.saveAs", json!({"path": dir.join("source.ods")})).is_err());
        assert!(s.execute("file.saveBytes", json!({"format": "ods"})).is_err());
        let output = dir.join("converted.xlsx");
        s.execute("file.saveAs", json!({"path": output})).unwrap();
        assert!(!s.doc().unwrap().is_dirty());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        s.execute("file.open", json!({"name": "converted.xlsx", "base64": crate::io::base64_encode(&std::fs::read(output).unwrap())})).unwrap();
        assert_eq!(v(&s, "A1"), Value::Number(43.0));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn samples_build() {
    for (name, _) in crate::sample::SAMPLES {
        let wb = crate::sample::build(name).unwrap_or_else(|| panic!("sample {name}"));
        assert!(!wb.sheets[0].cells.is_empty());
    }
}

/// Original minimal BIFF12 records, built in source rather than a vendor workbook fixture.
fn xlsb_fixture() -> Vec<u8> {
    use std::io::{Cursor, Write};
    fn wide(s: &str) -> Vec<u8> {
        let units: Vec<_> = s.encode_utf16().collect();
        (units.len() as u32).to_le_bytes().into_iter().chain(units.into_iter().flat_map(u16::to_le_bytes)).collect()
    }
    fn record(out: &mut Vec<u8>, id: u16, payload: &[u8]) {
        if id < 128 {
            out.push(id as u8);
        } else {
            out.extend([(id as u8 & 127) | 128, (id >> 7) as u8]);
        }
        let mut size = payload.len();
        while size >= 128 {
            out.push((size as u8 & 127) | 128);
            size >>= 7;
        }
        out.push(size as u8);
        out.extend(payload);
    }
    let mut book = vec![];
    record(&mut book, 131, &[]); // BeginBook
    record(&mut book, 143, &[]); // BeginBundleShs
    let mut bundle = vec![0; 4]; // Visible
    bundle.extend(1u32.to_le_bytes());
    bundle.extend(wide("rId1"));
    bundle.extend(wide("Imported"));
    record(&mut book, 156, &bundle);
    record(&mut book, 144, &[]);
    record(&mut book, 132, &[]);
    let mut sheet = vec![];
    record(&mut sheet, 129, &[]); // BeginSheet
    record(&mut sheet, 145, &[]); // BeginSheetData
    record(&mut sheet, 0, &[0; 17]); // Row 0, no spans
    let mut numeric = vec![0; 8]; // A1, default style
    numeric.extend(42.0f64.to_le_bytes());
    numeric.extend([0; 2]); // Formula flags
    numeric.extend(3u32.to_le_bytes());
    numeric.extend([0x1e, 42, 0]); // PtgInt(42)
    numeric.extend(0u32.to_le_bytes());
    record(&mut sheet, 9, &numeric); // FmlaNum
    let mut text = 1u32.to_le_bytes().to_vec(); // B1
    text.extend(0u32.to_le_bytes());
    text.extend(wide("Original data"));
    record(&mut sheet, 6, &text);
    record(&mut sheet, 146, &[]);
    record(&mut sheet, 130, &[]);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let types = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/xl/workbook.bin" ContentType="application/vnd.ms-excel.sheet.binary.macroEnabled.main"/><Override PartName="/xl/worksheets/sheet1.bin" ContentType="application/vnd.ms-excel.worksheet"/></Types>"#;
    let rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.bin"/></Relationships>"#;
    let book_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/></Relationships>"#;
    for (name, data) in [
        ("[Content_Types].xml", types.as_slice()),
        ("_rels/.rels", rels.as_slice()),
        ("xl/_rels/workbook.bin.rels", book_rels.as_slice()),
        ("xl/workbook.bin", book.as_slice()),
        ("xl/worksheets/sheet1.bin", sheet.as_slice()),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn replacing_a_spilling_formula_clears_its_spill() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "=SEQUENCE(3)"})).unwrap();
    s.execute("cell.set", json!({"cell": "B1", "input": "=SUM(A1:A3)"})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "2"})).unwrap();
    assert_eq!((v(&s, "A2"), v(&s, "A3"), v(&s, "B1")), (Value::Empty, Value::Empty, Value::Number(2.0)));
    s.execute("cell.set", json!({"cell": "A1", "input": "=SEQUENCE(3)"})).unwrap();
    s.execute("edit.clearContents", json!({"range": "A1"})).unwrap();
    assert_eq!((v(&s, "A2"), v(&s, "B1")), (Value::Empty, Value::Number(0.0)));
}

#[test]
fn range_ending_in_index_recalculates() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "B6", "input": "=SUM(C3:INDEX(B9:C11,2,2))"})).unwrap();
    s.execute("cell.set", json!({"cell": "C5", "input": "2"})).unwrap();
    assert_eq!(v(&s, "B6"), Value::Number(2.0));
}

#[test]
fn structural_edits_move_spills_with_their_formula() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A5", "input": "=SEQUENCE(3)"})).unwrap();
    s.execute("row.delete", json!({"rows": "1:1"})).unwrap();
    let col = |s: &Session| (4..=7).map(|r| v(s, &format!("A{r}"))).collect::<Vec<_>>();
    assert_eq!(col(&s), [Value::Number(1.0), Value::Number(2.0), Value::Number(3.0), Value::Empty]);
    s.execute("row.delete", json!({"rows": "4:4"})).unwrap();
    assert_eq!(col(&s), [Value::Empty, Value::Empty, Value::Empty, Value::Empty]);
}

#[test]
fn clearing_a_distant_blocker_unblocks_the_spill() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "=SEQUENCE(100)"})).unwrap();
    s.execute("cell.set", json!({"cell": "A90", "input": "x"})).unwrap();
    assert_eq!(v(&s, "A1"), Value::Error(kition_sheet_core::CellError::Spill));
    s.execute("edit.clearContents", json!({"range": "A90"})).unwrap();
    assert_eq!((v(&s, "A1"), v(&s, "A100")), (Value::Number(1.0), Value::Number(100.0)));
}

#[test]
fn a_spill_that_goes_away_unblocks_another() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "F8", "input": "=SEQUENCE(5)"})).unwrap();
    s.execute("cell.set", json!({"cell": "E10", "input": "=SEQUENCE(1,3)"})).unwrap();
    assert_eq!(v(&s, "E10"), Value::Error(kition_sheet_core::CellError::Spill));
    // Blocking F8's array frees F10 for E10's.
    s.execute("cell.set", json!({"cell": "F9", "input": "0"})).unwrap();
    assert_eq!(v(&s, "F8"), Value::Error(kition_sheet_core::CellError::Spill));
    assert_eq!((v(&s, "E10"), v(&s, "G10")), (Value::Number(1.0), Value::Number(3.0)));
}

#[test]
fn an_array_reading_another_arrays_spill_is_updated() {
    // G5 is evaluated before D11 in the same pass, so it first reads D11's old spill.
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "1"})).unwrap();
    s.execute("cell.set", json!({"cell": "D11", "input": "=SEQUENCE(1,3,A1)"})).unwrap();
    s.execute("cell.set", json!({"cell": "G5", "input": "=UNIQUE(VSTACK(F9:F12,A1))"})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "10"})).unwrap();
    assert_eq!((v(&s, "G6"), v(&s, "G7")), (Value::Number(12.0), Value::Number(10.0)));
    s.execute("formula.calculateNow", json!({})).unwrap();
    assert_eq!((v(&s, "G6"), v(&s, "G7")), (Value::Number(12.0), Value::Number(10.0)));
}

#[test]
fn indirect_reads_a_spill_laid_out_in_the_same_pass() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "F5", "input": "=SEQUENCE(2,2,7)"})).unwrap();
    s.execute("row.insert", json!({"rows": "3:3"})).unwrap();
    s.execute("cell.set", json!({"cell": "E5", "input": "=INDIRECT(\"F7\")"})).unwrap();
    assert_eq!(v(&s, "E5"), Value::Number(9.0));
    s.execute("formula.calculateNow", json!({})).unwrap();
    assert_eq!(v(&s, "E5"), Value::Number(9.0));
}

#[test]
fn every_command_survives_empty_params() {
    let mut s = Session::new();
    s.execute("file.new", json!({"sample": "sales"})).unwrap();
    for spec in crate::command_specs() {
        if matches!(spec.id, "file.close" | "file.open" | "file.save" | "file.saveAs" | "image.insert") {
            continue;
        }
        let _ = s.execute(spec.id, json!({}));
        let _ = s.execute(spec.id, json!([1, 2]));
        let _ = s.execute(spec.id, json!({"range": "ZZZ999999999", "cell": "", "sheet": 99}));
    }
}

fn reopen(s: &mut Session) {
    let r = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    let b64 = r["base64"].as_str().unwrap().to_string();
    s.execute("file.open", json!({"name": "x.xlsx", "base64": b64})).unwrap();
}

fn chart_data(s: &mut Session) {
    s.execute(
        "range.setValues",
        json!({"range": "A1", "values": [["", "Open", "High", "Low", "Close"], ["Mon", 10, 14, 9, 12], ["Tue", 12, 15, 11, 14], ["Wed", 14, 16, 10, 11], ["Thu", 11, 13, 8, 9], ["Fri", 9, 12, 7, 11], ["Sat", 11, 15, 10, 14]]}),
    )
    .unwrap();
}

#[test]
fn every_chart_kind_survives_xlsx() {
    use kition_sheet_model::Plot;
    let kinds = [
        ("combo", Plot::Combo),
        ("stock", Plot::Stock),
        ("histogram", Plot::Histogram),
        ("boxWhisker", Plot::BoxWhisker),
        ("waterfall", Plot::Waterfall),
        ("funnel", Plot::Funnel),
        ("treemap", Plot::Treemap),
        ("sunburst", Plot::Sunburst),
        ("column", Plot::Column),
        ("line", Plot::Line),
        ("scatter", Plot::Scatter),
    ];
    for (t, kind) in kinds {
        let mut s = s();
        chart_data(&mut s);
        s.execute("chart.insert", json!({"kind": t, "range": "A1:E7", "title": "Week"})).unwrap();
        let before = s.doc().unwrap().wb.active().unwrap().charts[0].clone();
        assert_eq!(Plot::of(&before), kind);
        reopen(&mut s);
        assert!(s.doc().unwrap().wb.names.is_empty(), "{t}");
        let after = &s.doc().unwrap().wb.active().unwrap().charts[0];
        assert_eq!(Plot::of(after), kind, "{t}");
        assert_eq!(after.title.as_deref(), Some("Week"), "{t}");
        assert_eq!(after.series.len(), before.series.len(), "{t}");
        for (a, b) in after.series.iter().zip(&before.series) {
            assert_eq!((&a.name, &a.values, &a.fill), (&b.name, &b.values, &b.fill), "{t}");
            // A histogram bins its values; it has no categories in the file.
            if kind != Plot::Histogram {
                assert_eq!(a.categories, b.categories, "{t}");
            }
        }
    }
}

#[test]
fn whole_sheet_selection_stays_within_the_data() {
    // On an empty sheet with everything selected these filled or scanned every cell of the
    // sheet, running out of memory or time.
    let mut s = s();
    s.execute("edit.selectAll", json!({})).unwrap();
    for cmd in ["edit.fillDown", "edit.fillRight", "edit.fillUp", "edit.fillLeft", "data.removeDuplicates"] {
        s.execute(cmd, json!({})).unwrap();
    }
    s.execute("range.setValues", json!({"range": "A1", "values": [[1, 2], [3, 4], [5, 6]]})).unwrap();
    s.execute("select.set", json!({"range": "A1:XFD1048576"})).unwrap();
    s.execute("edit.fillUp", json!({})).unwrap();
    assert_eq!(v(&s, "A1"), Value::Number(5.0));
    assert!(s.execute("edit.fillDown", json!({"range": "A1:Z1000000"})).is_err(), "too large to fill");
    assert!(s.execute("edit.autoFill", json!({"source": "A1:XFD1048576", "target": "A1"})).is_err(), "too large to fill");
    s.execute("range.setValues", json!({"range": "D1", "values": [[1], [1], [2]]})).unwrap();
    let r = s.execute("data.removeDuplicates", json!({"range": "D:D", "header": false})).unwrap();
    assert_eq!((r["removed"].clone(), r["remaining"].clone()), (json!(1), json!(2)));
    assert!(s.execute("data.removeDuplicates", json!({"range": "A1:XFD1048576", "header": false})).is_ok());
}

#[test]
fn parity_counts() {
    let (done, total) = crate::catalog::parity();
    assert!(total > 250);
    assert!(done > 150, "parity {done}/{total}");
}

#[test]
fn switch_row_column_on_a_chart_read_from_a_file() {
    let mut s = s();
    s.execute(
        "range.setValues",
        json!({"range": "A1", "values": [["", "North", "South", "East", "West"], ["Mon", 10, 14, 9, 12], ["Tue", 12, 15, 11, 14], ["Wed", 14, 16, 10, 11], ["Thu", 11, 13, 8, 9], ["Fri", 9, 12, 7, 11], ["Sat", 11, 15, 10, 14]]}),
    )
    .unwrap();
    s.execute("chart.insert", json!({"kind": "column", "range": "A1:E7"})).unwrap();
    let r = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    let b64 = r["base64"].as_str().unwrap().to_string();
    s.execute("file.open", json!({"name": "x.xlsx", "base64": b64})).unwrap();
    let chart = |s: &Session| s.doc().unwrap().wb.active().unwrap().charts[0].clone();
    // Kition's own file keeps the source range in a chart extension.
    assert_eq!((chart(&s).source.clone(), chart(&s).series.len()), (Some(stored::CellRef::new("Sheet1!A1:E7")), 4));
    // A file without such an extension: the chart has only its series.
    {
        let c = &mut std::sync::Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap().charts[0];
        c.source = None;
        c.by_rows = false;
    }
    assert_eq!((chart(&s).source.clone(), chart(&s).series.len()), (None, 4));
    s.execute("chart.switchRowColumn", json!({})).unwrap();
    let c = chart(&s);
    assert!(c.by_rows);
    assert_eq!(c.source.as_ref().map(|r| r.formula.as_str()), Some("Sheet1!A1:E7"));
    assert_eq!(c.series.len(), 6);
    assert_eq!(c.series[0].name, stored::SeriesName::Ref(stored::CellRef::new("Sheet1!$A$2")));
    assert_eq!(c.series[0].categories.as_ref().map(|r| r.formula.as_str()), Some("Sheet1!$B$1:$E$1"));
    assert_eq!(reference(&c.series[0].values), "Sheet1!$B$2:$E$2");
    s.execute("chart.switchRowColumn", json!({})).unwrap();
    assert_eq!(chart(&s).series.len(), 4);
}

#[test]
fn switch_row_column_with_whole_column_refs_is_bounded() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["", "North", "South"], ["Mon", 10, 14], ["Tue", 12, 15], ["Wed", 14, 16]]}))
        .unwrap();
    s.execute("chart.insert", json!({"kind": "column", "range": "A1:C4"})).unwrap();
    // As read from a file: no source block, series over whole columns.
    let whole = |s: &mut Session| {
        let c = &mut std::sync::Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap().charts[0];
        c.source = None;
        c.by_rows = false;
        c.series.truncate(2);
        for (i, col) in ["B", "C"].iter().enumerate() {
            c.series[i].name = stored::SeriesName::default();
            c.series[i].categories = Some(stored::CellRef::new("Sheet1!$A:$A"));
            c.series[i].values = stored::NumberData::Ref(stored::CellRef::new(&format!("Sheet1!${col}:${col}")));
        }
    };
    whole(&mut s);
    s.execute("chart.switchRowColumn", json!({})).unwrap();
    let c = s.doc().unwrap().wb.active().unwrap().charts[0].clone();
    assert!(c.by_rows);
    // Clipped to the used rows, not a million series.
    assert_eq!(c.series.len(), 3);
    // A used range that is itself enormous is refused rather than charted.
    s.execute("cell.set", json!({"cell": "C1048576", "input": "1"})).unwrap();
    whole(&mut s);
    assert!(s.execute("chart.switchRowColumn", json!({})).is_err());
    assert_eq!(s.doc().unwrap().wb.active().unwrap().charts[0].series.len(), 2);
}

#[test]
fn ink_strokes_and_ink_to_shape() {
    let mut s = s();
    // A rough closed box.
    let pts: Vec<[f64; 2]> = vec![[100.0, 100.0], [200.0, 102.0], [201.0, 180.0], [99.0, 181.0], [101.0, 104.0]];
    s.execute("ink.stroke", json!({"points": pts})).unwrap();
    let sh = s.doc().unwrap().wb.active().unwrap().clone();
    assert_eq!(sh.shapes.len(), 1);
    assert_eq!(sh.shapes[0].kind, kition_sheet_model::ShapeKind::Ink);
    let r = s.execute("ink.toShape", json!({})).unwrap();
    assert_eq!((&r["kind"], &r["preset"]), (&json!("shape"), &json!("rect")));
    // An open stroke becomes a line.
    s.execute("ink.stroke", json!({"points": [[0.0, 0.0], [50.0, 10.0], [120.0, 30.0]]})).unwrap();
    assert_eq!(s.execute("ink.toShape", json!({})).unwrap()["preset"], "line");
    assert!(s.execute("ink.stroke", json!({"points": [[1.0, 1.0]]})).is_err());
}

#[test]
fn xlsb_import_keeps_cached_values_and_reports_limits() {
    let bytes = xlsb_fixture();
    assert_eq!(kition_sheet_xlsx::sniff(&bytes), kition_sheet_xlsx::Format::Xlsb);
    for name in ["source.xlsb", "source.xlsx"] {
        let mut s = s();
        let r = s.execute("file.open", json!({"name": name, "base64": crate::io::base64_encode(&bytes)})).unwrap();
        assert!(!r["warnings"].as_array().unwrap().is_empty());
        assert!(s.take_ui_requests().iter().any(|r| matches!(r, crate::UiRequest::Message(_))));
        assert!(s.doc().unwrap().path.is_none());
        assert!(s.doc().unwrap().display_title().ends_with(".xlsx"));
        assert_eq!(v(&s, "A1"), Value::Number(42.0));
        assert_eq!(v(&s, "B1"), Value::from("Original data"));
        assert!(s.doc().unwrap().wb.active().unwrap().cell(CellRef::parse("A1").unwrap()).unwrap().formula.is_none());
        s.execute("cell.set", json!({"cell": "B1", "input": "Changed"})).unwrap();
        assert_eq!(v(&s, "A1"), Value::Number(42.0)); // Imported formula caches are constants.
        let saved = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
        s.execute("file.open", json!({"name": "imported.xlsx", "base64": saved["base64"]})).unwrap();
        assert_eq!(v(&s, "A1"), Value::Number(42.0));
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn xlsb_import_never_reuses_source_as_save_target() {
    #[allow(clippy::disallowed_methods)] // native-only test: a unique temp dir name
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("kition-sheet-xlsb-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let bytes = xlsb_fixture();
    for name in ["source.xlsb", "disguised.xlsx"] {
        let path = dir.join(name);
        std::fs::write(&path, &bytes).unwrap();
        let mut s = s();
        s.execute("file.open", json!({"path": path})).unwrap();
        s.take_ui_requests();
        s.execute("cell.set", json!({"cell": "A1", "input": "43"})).unwrap();
        s.execute("file.save", json!({})).unwrap();
        assert!(s.take_ui_requests().iter().any(|r| matches!(r, crate::UiRequest::Dialog(name, _) if name == "saveAs")));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(s.execute("file.saveAs", json!({"path": dir.join("source.xlsb")})).is_err());
        assert!(s.execute("file.saveBytes", json!({"format": "xlsb"})).is_err());
        let output = dir.join("converted.xlsx");
        s.execute("file.saveAs", json!({"path": output})).unwrap();
        assert!(!s.doc().unwrap().is_dirty());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        s.execute("file.open", json!({"name": "converted.xlsx", "base64": crate::io::base64_encode(&std::fs::read(output).unwrap())})).unwrap();
        assert_eq!(v(&s, "A1"), Value::Number(43.0));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn malformed_xlsb_keeps_the_current_workbook() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "Keep me"})).unwrap();
    assert!(s.execute("file.open", json!({"name": "bad.xlsb", "base64": crate::io::base64_encode(b"not a workbook")})).is_err());
    assert_eq!(s.documents().len(), 1);
    assert_eq!(v(&s, "A1"), Value::from("Keep me"));
    assert!(s.doc().unwrap().is_dirty());
}

/// A 2×2 PNG, so objects can be injected into a workbook in tests.
fn tiny_png() -> Vec<u8> {
    let img = image::RgbaImage::from_raw(2, 2, vec![255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 0, 0, 0, 0]).unwrap();
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png
}

fn add_image(s: &mut Session, cell: &str, mode: kition_sheet_model::AnchorMode) -> u32 {
    let d = s.doc_mut().unwrap();
    let wb = std::sync::Arc::make_mut(&mut d.wb);
    let id = wb.next_object_id().unwrap();
    wb.sheet_mut(0).unwrap().images.push(kition_sheet_model::Image {
        id,
        anchor: kition_sheet_model::Anchor {
            cell: CellRef::parse(cell).unwrap(),
            dx: 0.0,
            dy: 0.0,
            width: 40.0,
            height: 40.0,
            mode,
            one_cell: false,
        },
        data: tiny_png().into(),
        awaited: None,
        mime: "image/png".into(),
        alt: String::new(),
        blip_ext: None,
        crop: Default::default(),
        adjust: Default::default(),
    });
    id
}

fn image_cell(s: &Session, id: u32) -> Option<CellRef> {
    s.doc().unwrap().wb.active().unwrap().images.iter().find(|i| i.id == id).map(|i| i.anchor.cell)
}

/// Images anchored in cells follow their row when the sheet is sorted.
#[test]
fn sort_moves_anchored_images_with_their_rows() {
    use kition_sheet_model::AnchorMode;
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Name", "Score"], ["b", 2], ["c", 3], ["a", 1]]})).unwrap();
    // One picture per data row, in its own row.
    let ib = add_image(&mut s, "A2", AnchorMode::MoveAndSize);
    let ic = add_image(&mut s, "A3", AnchorMode::MoveAndSize);
    let ia = add_image(&mut s, "A4", AnchorMode::MoveAndSize);
    s.execute("select.set", json!({"range": "A1:B4"})).unwrap();
    s.execute("data.sortAscending", json!({"header": true, "column": "A"})).unwrap();
    // Ascending by name: b, c, a → a, b, c. Each picture lands in its row's new home.
    assert_eq!(image_cell(&s, ib), Some(CellRef::parse("A3").unwrap()));
    assert_eq!(image_cell(&s, ic), Some(CellRef::parse("A4").unwrap()));
    assert_eq!(image_cell(&s, ia), Some(CellRef::parse("A2").unwrap()));
}

/// An `absolute`-pinned object stays exactly where it was drawn across a sort and a row delete.
#[test]
fn absolute_objects_ignore_sort_and_structural_edits() {
    use kition_sheet_model::AnchorMode;
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Name", "Score"], ["b", 2], ["c", 3], ["a", 1]]})).unwrap();
    let pinned = add_image(&mut s, "A3", AnchorMode::Absolute);
    s.execute("select.set", json!({"range": "A1:B4"})).unwrap();
    s.execute("data.sortAscending", json!({"header": true, "column": "A"})).unwrap();
    assert_eq!(image_cell(&s, pinned), Some(CellRef::parse("A3").unwrap()));
    s.execute("row.delete", json!({"rows": "2:2"})).unwrap();
    assert_eq!(image_cell(&s, pinned), Some(CellRef::parse("A3").unwrap()));
}

/// A "move but don't size" object follows its row across a sort but keeps its size.
#[test]
fn move_only_objects_follow_but_do_not_resize() {
    use kition_sheet_model::AnchorMode;
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Name", "N"], ["b", 2], ["a", 1]]})).unwrap();
    let id = add_image(&mut s, "A2", AnchorMode::MoveOnly);
    s.execute("select.set", json!({"range": "A1:B3"})).unwrap();
    s.execute("data.sortAscending", json!({"column": "A"})).unwrap();
    // "a" moved to row 2 and "b" to row 3, so the image follows from A2 to A3.
    assert_eq!(image_cell(&s, id), Some(CellRef::parse("A3").unwrap()));
    let a = s.doc().unwrap().wb.active().unwrap().images.iter().find(|i| i.id == id).unwrap().anchor;
    assert_eq!((a.width, a.height), (40.0, 40.0));
}

/// `object.setAnchorMode` changes how an object follows its cells.
#[test]
fn set_anchor_mode_changes_following() {
    use kition_sheet_model::AnchorMode;
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Name", "N"], ["b", 2], ["a", 1]]})).unwrap();
    let id = add_image(&mut s, "A2", AnchorMode::MoveAndSize);
    let r = s.execute("object.setAnchorMode", json!({"kind": "image", "id": id, "mode": "absolute"})).unwrap();
    assert_eq!(r["mode"], "absolute");
    s.execute("select.set", json!({"range": "A1:B3"})).unwrap();
    s.execute("data.sortAscending", json!({"column": "A"})).unwrap();
    // Pinned absolute: it stays put even though its row moved.
    assert_eq!(image_cell(&s, id), Some(CellRef::parse("A2").unwrap()));
    // A bad mode is rejected, not silently ignored.
    assert!(s.execute("object.setAnchorMode", json!({"kind": "image", "id": id, "mode": "sideways"})).is_err());
}

/// A sort moves only objects anchored inside the sorted block on both axes: a picture beside
/// the block (same rows, other columns) stays where it is.
#[test]
fn sort_leaves_objects_outside_the_block_alone() {
    use kition_sheet_model::AnchorMode;
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Name", "Score"], ["b", 2], ["c", 3], ["a", 1]]})).unwrap();
    let beside = add_image(&mut s, "Z3", AnchorMode::MoveAndSize);
    let inside = add_image(&mut s, "B3", AnchorMode::MoveAndSize);
    s.execute("select.set", json!({"range": "A1:B4"})).unwrap();
    s.execute("data.sortAscending", json!({"header": true, "column": "A"})).unwrap();
    assert_eq!(image_cell(&s, beside), Some(CellRef::parse("Z3").unwrap()));
    // "c" moved from row 3 to row 4, taking the picture in B3 with it.
    assert_eq!(image_cell(&s, inside), Some(CellRef::parse("B4").unwrap()));
}

/// Inserted pictures default to "Move but don't size with cells".
#[test]
fn inserted_pictures_move_but_do_not_size() {
    let mut s = s();
    let b64 = crate::io::base64_encode(&tiny_png());
    let id = s.execute("image.insert", json!({"base64": b64, "at": "C3"})).unwrap()["id"].as_u64().unwrap() as u32;
    let mode = |s: &Session| s.doc().unwrap().wb.active().unwrap().images.iter().find(|i| i.id == id).unwrap().anchor.mode;
    assert_eq!(mode(&s), kition_sheet_model::AnchorMode::MoveOnly);
    let b64 = crate::io::base64_encode(&tiny_png());
    let id2 = s.execute("image.insert", json!({"base64": b64, "mode": "absolute"})).unwrap()["id"].as_u64().unwrap() as u32;
    let m2 = s.doc().unwrap().wb.active().unwrap().images.iter().find(|i| i.id == id2).unwrap().anchor.mode;
    assert_eq!(m2, kition_sheet_model::AnchorMode::Absolute);
}

/// `object.setAnchorMode` needs a real object kind.
#[test]
fn set_anchor_mode_rejects_unknown_kind() {
    use kition_sheet_model::AnchorMode;
    let mut s = s();
    let id = add_image(&mut s, "A2", AnchorMode::MoveAndSize);
    for kind in [json!(""), json!("widget"), serde_json::Value::Null] {
        assert!(s.execute("object.setAnchorMode", json!({"kind": kind, "id": id, "mode": "absolute"})).is_err());
    }
    let mode = |s: &Session| s.doc().unwrap().wb.active().unwrap().images[0].anchor.mode;
    assert_eq!(mode(&s), AnchorMode::MoveAndSize);
    s.execute("object.setAnchorMode", json!({"kind": "image", "id": id, "mode": "moveOnly"})).unwrap();
    assert_eq!(mode(&s), AnchorMode::MoveOnly);
}

fn original_cell_picture() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(4, 2, |x, _| if x < 2 { image::Rgba([240, 60, 40, 255]) } else { image::Rgba([20, 100, 240, 128]) });
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png
}

fn insert_cell_picture(s: &mut Session, at: &str, alt: &str) {
    s.execute("image.insert", json!({"placement": "cell", "at": at, "base64": crate::io::base64_encode(&original_cell_picture()), "altText": alt}))
        .unwrap();
}

fn cell_picture(s: &Session, at: &str) -> Option<std::sync::Arc<kition_sheet_model::CellPicture>> {
    s.doc().unwrap().wb.active().unwrap().cell_pictures.get(&CellRef::parse(at).unwrap()).cloned()
}

#[test]
fn a_dragged_merged_area_replaces_the_one_it_lands_on() {
    let mut s = s();
    let merges = |s: &Session| {
        let mut all: Vec<String> = s.doc().unwrap().wb.active().unwrap().merges.iter().map(|m| m.a1()).collect();
        all.sort();
        all
    };
    s.execute("cell.merge", json!({"range": "C3:D3"})).unwrap();
    s.execute("cell.merge", json!({"range": "B2:C2"})).unwrap();
    s.execute("edit.moveCells", json!({"from": "A1:D2", "to": "A2"})).unwrap();
    assert_eq!(merges(&s), ["B3:C3"]);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(merges(&s), ["B2:C2", "C3:D3"]);

    // A whole row copied over another one brings its merged areas, past its last value too.
    s.execute("cell.set", json!({"cell": "A5", "value": "Title"})).unwrap();
    s.execute("cell.merge", json!({"range": "A5:C5"})).unwrap();
    s.execute("cell.merge", json!({"range": "B6:E6"})).unwrap();
    s.execute("edit.moveCells", json!({"from": "5:5", "to": "A6", "copy": true})).unwrap();
    assert_eq!(merges(&s), ["A5:C5", "A6:C6", "B2:C2", "C3:D3"]);
}

/// The copy of a whole row or column ended at the last value: a merged area past it was left out, and
/// one that it lands on stayed.
#[test]
fn whole_rows_and_columns_are_pasted_with_their_merged_areas() {
    let merges = |s: &Session| {
        let mut all: Vec<String> = s.doc().unwrap().wb.active().unwrap().merges.iter().map(|m| m.a1()).collect();
        all.sort();
        all
    };
    for (command, left) in [("edit.copy", vec!["A5:C5", "A6:C6"]), ("edit.cut", vec!["A6:C6"])] {
        let mut s = s();
        s.execute("cell.set", json!({"cell": "A5", "value": "Title"})).unwrap();
        s.execute("cell.merge", json!({"range": "A5:C5"})).unwrap();
        s.execute("cell.merge", json!({"range": "B6:E6"})).unwrap();
        s.execute(command, json!({"range": "5:5"})).unwrap();
        s.execute("edit.paste", json!({"at": "A6"})).unwrap();
        assert_eq!(merges(&s), left, "{command}");
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(merges(&s), ["A5:C5", "B6:E6"], "{command}");
    }
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "value": "Title"})).unwrap();
    s.execute("cell.merge", json!({"range": "A1:B4"})).unwrap();
    s.execute("edit.copy", json!({"range": "A:B"})).unwrap();
    s.execute("edit.paste", json!({"at": "D1"})).unwrap();
    assert_eq!(merges(&s), ["A1:B4", "D1:E4"]);
    // One far from the values makes the copy no larger.
    let copied = s.execute("edit.copy", json!({"range": "A:ZZ"})).unwrap()["range"].clone();
    s.execute("cell.merge", json!({"range": "AAA1048576:AAB1048576"})).unwrap();
    s.execute("cell.merge", json!({"range": "C1048576:D1048576"})).unwrap();
    assert_eq!(s.execute("edit.copy", json!({"range": "A:ZZ"})).unwrap()["range"], copied);
}

/// One as high as its whole column was left out, also from a copy pasted into another workbook. What
/// lies under it goes, as merging the cells does.
#[test]
fn a_column_merged_from_top_to_bottom_is_pasted_whole() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "value": "Title"})).unwrap();
    s.execute("cell.merge", json!({"range": "A1:A1048576"})).unwrap();
    s.execute("cell.set", json!({"cell": "C9", "value": "under"})).unwrap();
    let copied = s.execute("edit.copy", json!({"range": "A:A", "html": true})).unwrap();
    let merges = |s: &Session| s.doc().unwrap().wb.active().unwrap().merges.iter().map(|m| m.a1()).collect::<Vec<_>>();
    let both = [RangeRef::cols(0, 0).a1(), RangeRef::cols(2, 2).a1()];
    s.execute("edit.paste", json!({"at": "C1"})).unwrap();
    assert_eq!(merges(&s), both);
    let shown = |s: &Session, at: &str| s.doc().unwrap().wb.active().unwrap().input_text(CellRef::parse(at).unwrap());
    assert_eq!((shown(&s, "C1"), shown(&s, "C9")), ("Title".to_string(), String::new()));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!((merges(&s), shown(&s, "C9")), (vec![both[0].clone()], "under".to_string()));
    let mut other = self::s();
    other.execute("edit.paste", json!({"at": "C1", "text": copied["text"], "html": copied["html"]})).unwrap();
    assert_eq!(merges(&other), [both[1].clone()]);
}

/// A merged area that goes on past the last value of a copied or cut row.
#[test]
fn a_merged_area_past_the_last_value_is_neither_lost_nor_put_over_a_value() {
    let start = || {
        let mut s = s();
        s.execute("cell.set", json!({"cell": "A1", "value": 7})).unwrap();
        s.execute("cell.merge", json!({"range": "A1:B1"})).unwrap();
        s
    };
    let merges = |s: &Session| s.doc().unwrap().wb.active().unwrap().merges.iter().map(|m| m.a1()).collect::<Vec<_>>();
    let shown = |s: &Session, at: &str| s.doc().unwrap().wb.active().unwrap().input_text(CellRef::parse(at).unwrap());
    // It does not fit at the edge: the cut cells stay.
    let mut s = start();
    s.execute("edit.cut", json!({"range": "1:1"})).unwrap();
    assert!(s.execute("edit.paste", json!({"at": "XFD2"})).is_err());
    assert_eq!((merges(&s), shown(&s, "A1")), (vec!["A1:B1".to_string()], "7".to_string()));
    // A larger selection does not get the value twice, once under the merged area.
    let mut s = start();
    s.execute("edit.copy", json!({"range": "1:1"})).unwrap();
    s.execute("select.set", json!({"range": "C2:D2"})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    assert_eq!((merges(&s), shown(&s, "C2"), shown(&s, "D2")), (vec!["A1:B1".into(), "C2:D2".into()], "7".to_string(), String::new()));
    // Merged or written in since, the row is not what was cut: the paste is refused, and all stays.
    let mut s = start();
    s.execute("cell.merge", json!({"range": "D1:E1"})).unwrap();
    s.execute("edit.cut", json!({"range": "1:1"})).unwrap();
    let kept = s.clipboard.clone();
    s.execute("cell.merge", json!({"range": "G1:H1"})).unwrap();
    s.execute("cell.set", json!({"cell": "D1", "value": "later"})).unwrap();
    s.clipboard = kept;
    // Nor is it asked for more than the cell it names.
    let (areas, reached) = crate::cmd::edit::paste_reach(&s, s.clipboard.as_ref(), &json!({"at": "A2"}), true).unwrap();
    let names = |all: &[RangeRef]| all.iter().map(|m| m.a1()).collect::<Vec<_>>();
    assert!(reached.is_empty());
    assert_eq!(names(&areas.iter().map(|(_, area)| *area).collect::<Vec<_>>()), ["A2"]);
    let changed = "The cut cells have changed since they were cut. Cut them again.";
    assert_eq!(s.execute("edit.paste", json!({"at": "A2"})).unwrap_err().to_string(), changed);
    assert_eq!((merges(&s), shown(&s, "D1")), (vec!["A1:B1".into(), "D1:E1".into(), "G1:H1".into()], "later".to_string()));
    assert_eq!((shown(&s, "A1"), shown(&s, "A2")), ("7".to_string(), String::new()));
    // Copied down a selection, every row has its value and its merged area.
    for selected in ["C2:C4", "C2:D4"] {
        let mut s = start();
        s.execute("edit.copy", json!({"range": "1:1"})).unwrap();
        s.execute("select.set", json!({"range": selected})).unwrap();
        let (_, reached) = crate::cmd::edit::paste_reach(&s, s.clipboard.as_ref(), &json!({}), true).unwrap();
        assert_eq!(names(&reached), ["C2:D2", "C3:D3", "C4:D4"], "{selected}");
        s.execute("edit.paste", json!({})).unwrap();
        assert_eq!(merges(&s), ["A1:B1", "C2:D2", "C3:D3", "C4:D4"], "{selected}");
        assert_eq!(["C2", "C3", "C4", "D2", "D3", "D4"].map(|at| shown(&s, at)), ["7", "7", "7", "", "", ""], "{selected}");
    }
    // Nor is such a row repeated down or across a selection.
    let mut s = self::s();
    s.execute("cell.set", json!({"cell": "A1", "value": 7})).unwrap();
    s.execute("cell.merge", json!({"range": "D1:E1"})).unwrap();
    s.execute("edit.cut", json!({"range": "1:1"})).unwrap();
    let cut = s.clipboard.clone();
    s.execute("cell.set", json!({"cell": "D1", "value": "later"})).unwrap();
    s.clipboard = cut;
    s.execute("select.set", json!({"range": "A2:C2"})).unwrap();
    assert_eq!(s.execute("edit.paste", json!({})).unwrap_err().to_string(), changed);
    assert_eq!((merges(&s), ["A2", "B2", "C2"].map(|at| shown(&s, at))), (vec!["D1:E1".to_string()], ["", "", ""].map(String::from)));
    assert_eq!((shown(&s, "A1"), shown(&s, "D1")), ("7".to_string(), "later".to_string()));
    // Past a limit only the first repeat has the merged areas; the values are all there.
    let mut s = start();
    s.execute("edit.copy", json!({"range": "1:1"})).unwrap();
    s.execute("select.set", json!({"range": "C2:C60001"})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    assert_eq!((merges(&s), shown(&s, "C60001")), (vec!["A1:B1".into(), "C2:D2".into()], "7".to_string()));
    // Skipping blanks, a value that such an area would hide refuses the paste.
    for skip in [true, false] {
        let mut s = start();
        s.execute("cell.merge", json!({"range": "D1:E1"})).unwrap();
        s.execute("edit.copy", json!({"range": "1:1"})).unwrap();
        let kept_clip = s.clipboard.clone();
        s.execute("sheet.insert", json!({})).unwrap();
        s.execute("cell.set", json!({"cell": "D2", "value": "kept"})).unwrap();
        s.execute("cell.set", json!({"cell": "E2", "value": "under"})).unwrap();
        s.clipboard = kept_clip;
        let pasted = s.execute("edit.pasteSpecial", json!({"at": "A2", "skipBlanks": skip}));
        if skip {
            assert_eq!(pasted.unwrap_err().to_string(), "The merged cells D2:E2 would hide the value at E2. Choose another destination.");
            assert!(merges(&s).is_empty());
            assert_eq!((shown(&s, "A2"), shown(&s, "D2"), shown(&s, "E2")), (String::new(), "kept".to_string(), "under".to_string()));
        } else {
            pasted.unwrap();
            assert_eq!(merges(&s), ["A2:B2", "D2:E2"]);
            assert_eq!((shown(&s, "A2"), shown(&s, "D2"), shown(&s, "E2")), ("7".to_string(), String::new(), String::new()));
        }
    }
}

/// The merged areas of cut cells stayed where the cells had been.
#[test]
fn cut_cells_take_their_merged_areas_with_them() {
    for sheet in [None, Some("Sheet2")] {
        let mut s = s();
        s.execute("cell.set", json!({"cell": "A1", "value": "Title"})).unwrap();
        s.execute("cell.merge", json!({"range": "A1:B1"})).unwrap();
        s.execute("cell.merge", json!({"range": "B2:C2"})).unwrap();
        if sheet.is_some() {
            s.execute("sheet.insert", json!({})).unwrap();
            s.execute("sheet.activate", json!({"sheet": 0})).unwrap();
        }
        s.execute("edit.cut", json!({"range": "A1:B2"})).unwrap();
        let mut to = json!({"at": "D5"});
        if let Some(sheet) = sheet {
            to["sheet"] = json!(sheet);
        }
        s.execute("edit.paste", to).unwrap();
        let merges = |s: &Session, at: usize| s.doc().unwrap().wb.sheet(at).unwrap().merges.iter().map(|m| m.a1()).collect::<Vec<_>>();
        // The one that is cut in part only stays.
        if sheet.is_some() {
            assert_eq!((merges(&s, 0), merges(&s, 1)), (vec!["B2:C2".to_string()], vec!["D5:E5".to_string()]));
        } else {
            assert_eq!(merges(&s, 0), ["B2:C2", "D5:E5"]);
        }
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(merges(&s, 0), ["A1:B1", "B2:C2"]);
    }
}

#[test]
fn dragged_cells_take_their_pictures_and_merged_areas_once() {
    let alt = |s: &Session, at: &str| cell_picture(s, at).map(|p| p.alt.clone());
    for (to, landed) in [("A2", ["A2", "A3"]), ("D5", ["D5", "D6"])] {
        let mut s = s();
        insert_cell_picture(&mut s, "A1", "first");
        insert_cell_picture(&mut s, "A2", "second");
        s.execute("cell.merge", json!({"range": "B1:C1"})).unwrap();
        s.execute("edit.moveCells", json!({"from": "A1:C2", "to": to})).unwrap();
        assert_eq!(landed.map(|at| alt(&s, at)), [Some("first".to_string()), Some("second".to_string())], "{to}");
        assert_eq!(alt(&s, "A1"), None, "{to}");
        assert_eq!(s.doc().unwrap().wb.active().unwrap().cell_pictures.len(), 2, "{to}");
        assert_eq!(s.doc().unwrap().wb.active().unwrap().merges.len(), 1, "{to}");
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(["A1", "A2"].map(|at| alt(&s, at)), [Some("first".to_string()), Some("second".to_string())], "{to}");
    }
}

#[test]
fn cell_picture_insert_validates_content_preserves_style_and_replaces_with_undo() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "B2", "input": "old"})).unwrap();
    s.execute("format.bold", json!({"range": "B2"})).unwrap();
    for bytes in [b"not an image".as_slice(), b"GIF89a", &original_cell_picture()[..24]] {
        assert!(s.execute("image.insert", json!({"placement": "cell", "at": "B2", "base64": crate::io::base64_encode(bytes)})).is_err());
        assert_eq!(v(&s, "B2"), Value::from("old"));
    }
    insert_cell_picture(&mut s, "B2", "Original picture");
    assert_eq!(v(&s, "B2"), Value::Error(kition_sheet_core::CellError::Value));
    let state = s.execute("cell.get", json!({"cell": "B2"})).unwrap();
    assert_eq!(state["kind"], "picture");
    assert_eq!(state["text"], "#VALUE!");
    assert_eq!(state["input"], "");
    assert_eq!(state["picture"]["altText"], "Original picture");
    assert!(state["picture"].get("data").is_none());
    assert_eq!(state["style"]["font"]["bold"], true);
    assert!(s.doc().unwrap().wb.active().unwrap().images.is_empty());
    s.execute("cell.set", json!({"cell": "B2", "input": "=2+3"})).unwrap();
    assert!(cell_picture(&s, "B2").is_none());
    assert_eq!(v(&s, "B2"), Value::Number(5.0));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(cell_picture(&s, "B2").unwrap().alt, "Original picture");
    s.execute("range.setValues", json!({"range": "B2", "values": [[7]]})).unwrap();
    assert!(cell_picture(&s, "B2").is_none());
    let mut jpeg = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(2, 1, image::Rgb([60, 80, 100])))
        .write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
        .unwrap();
    s.execute("image.insert", json!({"placement": "cell", "at": "D2", "base64": crate::io::base64_encode(&jpeg), "mime": "wrong/client-mime"}))
        .unwrap();
    assert_eq!(cell_picture(&s, "D2").unwrap().mime, "image/jpeg");
}

#[test]
fn cell_picture_clipboard_clear_and_structural_edits_keep_complete_payload() {
    let mut s = s();
    insert_cell_picture(&mut s, "B2", "moves with the row");
    let original = cell_picture(&s, "B2").unwrap();
    s.execute("edit.copy", json!({"range": "B2"})).unwrap();
    s.execute("edit.pasteSpecial", json!({"what": "values", "at": "D2"})).unwrap();
    assert!(std::sync::Arc::ptr_eq(&original, &cell_picture(&s, "D2").unwrap()));
    s.execute("format.bold", json!({"range": "C1"})).unwrap();
    s.execute("edit.copy", json!({"range": "C1"})).unwrap();
    s.execute("edit.pasteSpecial", json!({"what": "formats", "at": "D2"})).unwrap();
    assert_eq!(cell_picture(&s, "D2").unwrap().alt, original.alt);
    s.execute("edit.clearFormats", json!({"range": "D2"})).unwrap();
    assert!(cell_picture(&s, "D2").is_some());
    s.execute("edit.clearContents", json!({"range": "D2"})).unwrap();
    assert!(cell_picture(&s, "D2").is_none());
    s.execute("cell.set", json!({"cell": "C1", "input": "3"})).unwrap();
    s.execute("edit.copy", json!({"range": "B2"})).unwrap();
    s.execute("edit.pasteSpecial", json!({"what": "values", "at": "C1", "operation": "add"})).unwrap();
    assert!(cell_picture(&s, "C1").is_none());
    assert_eq!(v(&s, "C1"), Value::Error(kition_sheet_core::CellError::Value));
    s.execute("row.insert", json!({"rows": "2:2"})).unwrap();
    s.execute("column.insert", json!({"cols": "B:B"})).unwrap();
    assert_eq!(cell_picture(&s, "C3").unwrap().alt, original.alt);
    s.execute("edit.cut", json!({"range": "C3"})).unwrap();
    s.execute("sheet.insert", json!({"name": "Destination"})).unwrap();
    s.execute("edit.paste", json!({"at": "E4"})).unwrap();
    assert_eq!(cell_picture(&s, "E4").unwrap().alt, original.alt);
    assert!(s.doc().unwrap().wb.sheet(0).unwrap().cell(CellRef::parse("C3").unwrap()).is_none());
    s.execute("column.delete", json!({"cols": "E:E"})).unwrap();
    assert!(cell_picture(&s, "E4").is_none());
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(cell_picture(&s, "E4").unwrap().data, original.data);
}

#[test]
fn cell_picture_follows_sort_filter_and_blocks_formula_spills() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Rank", "Picture"], [2], [1]]})).unwrap();
    insert_cell_picture(&mut s, "B2", "rank two");
    insert_cell_picture(&mut s, "B3", "rank one");
    s.execute("data.sort", json!({"range": "A1:B3", "header": true, "keys": [{"column": "A", "order": "asc"}]})).unwrap();
    assert_eq!(cell_picture(&s, "B2").unwrap().alt, "rank one");
    assert_eq!(cell_picture(&s, "B3").unwrap().alt, "rank two");
    s.execute("select.set", json!({"range": "A1:B3"})).unwrap();
    s.execute("data.filter", json!({})).unwrap();
    s.execute("data.filterBy", json!({"column": "A", "values": ["1"]})).unwrap();
    assert!(s.doc().unwrap().wb.active().unwrap().is_row_hidden(2));
    assert!(cell_picture(&s, "B3").is_some());
    insert_cell_picture(&mut s, "D2", "spill obstruction");
    s.execute("cell.set", json!({"cell": "D1", "input": "=SEQUENCE(2)"})).unwrap();
    assert_eq!(v(&s, "D1"), Value::Error(kition_sheet_core::CellError::Spill));
    s.execute("edit.clearContents", json!({"range": "D2"})).unwrap();
    assert_eq!(v(&s, "D1"), Value::Number(1.0));
    assert_eq!(v(&s, "D2"), Value::Number(2.0));
}

#[test]
fn cell_picture_json_save_retains_content_and_pdf_draws_without_error_text() {
    let mut s = s();
    insert_cell_picture(&mut s, "B2", "original pixels");
    let saved = s.execute("file.saveBytes", json!({"format": "json"})).unwrap();
    s.execute("file.open", json!({"name": "pictures.json", "base64": saved["base64"]})).unwrap();
    assert_eq!(cell_picture(&s, "B2").unwrap().data, original_cell_picture());
    let pdf = s.execute("file.export", json!({"format": "pdf", "cells": "A1:C3"})).unwrap();
    let data = crate::io::base64_decode(pdf["data"].as_str().unwrap()).unwrap();
    let pdf_text = String::from_utf8_lossy(&data);
    assert!(pdf_text.contains("/Subtype /Image"));
    assert!(!pdf_text.contains("(#VALUE!) Tj"));
    s.execute("row.hide", json!({"rows": "2:2"})).unwrap();
    let pdf = s.execute("file.export", json!({"format": "pdf", "cells": "A1:C3"})).unwrap();
    let data = crate::io::base64_decode(pdf["data"].as_str().unwrap()).unwrap();
    assert!(!String::from_utf8_lossy(&data).contains("/Subtype /Image"));
}

#[test]
fn cell_picture_side_map_follows_fill_shift_merge_and_undo() {
    let mut s = s();
    insert_cell_picture(&mut s, "B2", "shared pixels");
    let original = cell_picture(&s, "B2").unwrap();
    s.execute("edit.fillDown", json!({"range": "B2:B4"})).unwrap();
    for at in ["B2", "B3", "B4"] {
        assert!(std::sync::Arc::ptr_eq(&original, &cell_picture(&s, at).unwrap()));
    }
    s.execute("edit.autoFill", json!({"source": "A2", "target": "A2:B2", "mode": "formats"})).unwrap();
    assert!(cell_picture(&s, "B2").is_some());
    s.execute("edit.autoFill", json!({"source": "A3", "target": "A3:B3", "mode": "copy"})).unwrap();
    assert!(cell_picture(&s, "B3").is_none());
    s.execute("cell.insert", json!({"range": "B2", "shift": "down"})).unwrap();
    assert!(cell_picture(&s, "B2").is_none());
    assert!(cell_picture(&s, "B3").is_some());
    assert!(cell_picture(&s, "B5").is_some());
    s.execute("cell.delete", json!({"range": "B3", "shift": "up"})).unwrap();
    assert!(cell_picture(&s, "B3").is_none());
    assert!(cell_picture(&s, "B4").is_some());
    s.execute("cell.merge", json!({"range": "A4:B4"})).unwrap();
    assert!(cell_picture(&s, "B4").is_none());
    s.execute("edit.undo", json!({})).unwrap();
    assert!(cell_picture(&s, "B4").is_some());
    s.execute("edit.clearAll", json!({"range": "A1:C5"})).unwrap();
    assert!(s.doc().unwrap().wb.active().unwrap().cell_pictures.is_empty());
    insert_cell_picture(&mut s, "XFD1048576", "grid edge");
    assert!(s.execute("row.insert", json!({"rows": "1048576:1048576"})).is_err());
    assert_eq!(cell_picture(&s, "XFD1048576").unwrap().alt, "grid edge");
}

#[test]
fn cell_picture_cut_uses_live_source_after_edit() {
    for clear in [false, true] {
        let mut s = s();
        insert_cell_picture(&mut s, "B2", "original");
        s.execute("edit.cut", json!({"range": "B2"})).unwrap();
        if clear {
            s.execute("edit.clearContents", json!({"range": "B2"})).unwrap();
        } else {
            insert_cell_picture(&mut s, "B2", "replacement");
        }
        s.execute("edit.paste", json!({"at": "D2"})).unwrap();
        assert!(cell_picture(&s, "B2").is_none());
        if clear {
            assert!(cell_picture(&s, "D2").is_none());
            assert_eq!(v(&s, "D2"), Value::Empty);
        } else {
            assert_eq!(cell_picture(&s, "D2").unwrap().alt, "replacement");
            assert_eq!(v(&s, "D2"), Value::Error(kition_sheet_core::CellError::Value));
        }
    }
}

fn ymd(y: i64, m: i64, d: i64) -> Value {
    Value::Number(kition_sheet_core::date::serial_from_ymd(kition_sheet_core::DateSystem::D1900, y, m, d).unwrap())
}

fn series_date(seed: &str, range: &str, unit: &str) -> Session {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": seed})).unwrap();
    s.execute("edit.fillSeries", json!({"range": range, "direction": "columns", "kind": "date", "dateUnit": unit})).unwrap();
    s
}

#[test]
fn fill_series_month_clamps_to_month_end() {
    let s = series_date("2026-01-31", "A1:A4", "month");
    assert_eq!(v(&s, "A1"), ymd(2026, 1, 31));
    assert_eq!(v(&s, "A2"), ymd(2026, 2, 28));
    assert_eq!(v(&s, "A3"), ymd(2026, 3, 31));
    assert_eq!(v(&s, "A4"), ymd(2026, 4, 30));
    // Mid-month seeds are untouched.
    let s = series_date("2026-01-15", "A1:A4", "month");
    assert_eq!(v(&s, "A4"), ymd(2026, 4, 15));
}

#[test]
fn fill_series_month_leap_year() {
    let s = series_date("2028-01-31", "A1:A3", "month");
    assert_eq!(v(&s, "A2"), ymd(2028, 2, 29));
    assert_eq!(v(&s, "A3"), ymd(2028, 3, 31));
    let s = series_date("1996-01-31", "A1:A3", "month");
    assert_eq!(v(&s, "A2"), ymd(1996, 2, 29));
}

#[test]
fn fill_series_year_clamps_leap_day() {
    let s = series_date("2028-02-29", "A1:A5", "year");
    assert_eq!(v(&s, "A2"), ymd(2029, 2, 28));
    assert_eq!(v(&s, "A5"), ymd(2032, 2, 29));
}

#[test]
fn autofill_month_pattern_clamps_to_month_end() {
    let mut s = s();
    s.execute("range.setValues", json!({"range": "A1", "values": [["2026-01-31"], ["2026-03-31"]]})).unwrap();
    s.execute("edit.autoFill", json!({"source": "A1:A2", "target": "A1:A6"})).unwrap();
    assert_eq!(v(&s, "A3"), ymd(2026, 5, 31));
    assert_eq!(v(&s, "A4"), ymd(2026, 7, 31));
    assert_eq!(v(&s, "A5"), ymd(2026, 9, 30));
    assert_eq!(v(&s, "A6"), ymd(2026, 11, 30));
}

#[test]
fn notes_comments_and_links_survive_a_json_save() {
    let mut s = s();
    s.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
    s.execute("comment.addNote", json!({"cell": "A1", "body": "note", "author": "Example"})).unwrap();
    s.execute("comment.add", json!({"cell": "B2", "body": "comment", "author": "Example"})).unwrap();
    s.execute("link.insert", json!({"cell": "C3", "target": "Sheet1!A1", "tooltip": "jump"})).unwrap();
    let wb = &s.doc().unwrap().wb;
    let bytes = crate::io::save_bytes(wb, "book.json").unwrap();
    let (back, _) = crate::io::open_bytes("book.json", &bytes).unwrap();
    let (before, after) = (wb.active().unwrap(), back.active().unwrap());
    assert_eq!((before.comments.len(), before.hyperlinks.len()), (2, 1));
    assert_eq!(after.comments, before.comments);
    assert_eq!(after.hyperlinks, before.hyperlinks);
    assert_eq!(after.cells, before.cells);
}

/// Kition: every structural edit a command makes is logged on the document, in order, with the
/// sheet it ran on; content edits and failed commands log nothing; taking the log clears it.
/// `Session::execute` hands the log to the KDM bridge after every command (`kdm_bridge` tests
/// cover that), so the commands run here without that sync to watch the log build up.
#[test]
fn structural_edits_are_logged_for_the_kdm_bridge() {
    use kition_sheet_formula::adjust::{Axis, Edit};
    use kition_sheet_model::StructuralEdit;
    let s = s();
    let mut s = Unsynced(s);
    s.execute("cell.set", json!({"cell": "A1", "input": "=A5+1"})).unwrap();
    assert!(s.doc().unwrap().structural_edits().is_empty(), "a content edit is not structural");
    s.execute("row.insert", json!({"rows": "2:4"})).unwrap();
    s.execute("column.delete", json!({"cols": "C:D"})).unwrap();
    s.execute("cell.insert", json!({"range": "B2:B3", "shift": "down"})).unwrap();
    s.execute("cell.delete", json!({"range": "B2", "shift": "left"})).unwrap();
    let range = |a: &str| kition_sheet_core::RangeRef::parse(a).unwrap();
    assert_eq!(
        s.doc().unwrap().structural_edits(),
        &[
            StructuralEdit::new(0, Edit::Insert { axis: Axis::Rows, at: 1, count: 3 }),
            StructuralEdit::new(0, Edit::Delete { axis: Axis::Cols, at: 2, count: 2 }),
            StructuralEdit::new(0, Edit::InsertCells { axis: Axis::Rows, range: range("B2:B3") }),
            StructuralEdit::new(0, Edit::DeleteCells { axis: Axis::Cols, range: range("B2") }),
        ]
    );
    // The formula followed the insert.
    assert_eq!(s.doc().unwrap().wb.active().unwrap().input_text(CellRef::parse("A1").unwrap()), "=A8+1");
    let taken = s.doc_mut().unwrap().take_structural_edits();
    assert_eq!(taken.len(), 4);
    assert!(s.doc().unwrap().structural_edits().is_empty(), "taking the log clears it");

    // A refused insert logs nothing.
    s.execute("cell.set", json!({"cell": "A1048576", "input": "edge"})).unwrap();
    assert!(s.execute("row.insert", json!({"rows": "1:1"})).is_err());
    assert!(s.doc().unwrap().structural_edits().is_empty());

    // A cut and paste is a move; on another sheet, a move to that sheet.
    s.execute("cell.set", json!({"cell": "D4", "input": "moved"})).unwrap();
    s.execute("edit.cut", json!({"range": "D4"})).unwrap();
    s.execute("edit.paste", json!({"at": "F6"})).unwrap();
    assert_eq!(s.doc().unwrap().structural_edits(), &[StructuralEdit::new(0, Edit::Move { from: range("D4"), to_row: 5, to_col: 5 })]);
    s.doc_mut().unwrap().take_structural_edits();
    s.execute("edit.cut", json!({"range": "F6"})).unwrap();
    s.execute("sheet.insert", json!({"name": "Other"})).unwrap();
    s.execute("edit.paste", json!({"at": "B2"})).unwrap();
    assert_eq!(
        s.doc().unwrap().structural_edits(),
        &[StructuralEdit::new(0, Edit::MoveToSheet { from: range("F6"), to_sheet: "Other".into(), to_row: 1, to_col: 1 })]
    );
}

/// A session whose commands run without the KDM sync `Session::execute` does after each.
struct Unsynced(Session);

impl Unsynced {
    fn execute(&mut self, id: &str, params: serde_json::Value) -> crate::Result<serde_json::Value> {
        self.0.execute_command(id, params, false, None)
    }
}

impl std::ops::Deref for Unsynced {
    type Target = Session;
    fn deref(&self) -> &Session {
        &self.0
    }
}

impl std::ops::DerefMut for Unsynced {
    fn deref_mut(&mut self) -> &mut Session {
        &mut self.0
    }
}

/// A session on a workbook whose A1 is rich text: "Total " bold, "due" red, " now" plain.
fn rich_session() -> Session {
    use kition_sheet_model::{Cell, RichText, RunColor, RunFont, StyleId, TextRun};
    let red = RunFont { color: Some(RunColor { rgb: Some("FFFF0000".into()), ..RunColor::default() }), ..RunFont::default() };
    let runs = [
        TextRun::new("Total ", RunFont { bold: Some(true), ..RunFont::default() }),
        TextRun::new("due", red),
        TextRun::new(" now", RunFont::default()),
    ];
    let mut wb = kition_sheet_model::Workbook::new();
    wb.sheet_mut(0).unwrap().set_cell(CellRef::parse("A1").unwrap(), Cell::rich_text(RichText::new(runs).unwrap(), StyleId::DEFAULT));
    let mut s = Session::new();
    s.add_document(crate::DocState::new(wb, None, "Rich".into()));
    s
}

fn runs(s: &Session, a: &str) -> Vec<(String, kition_sheet_model::RunFont)> {
    let sheet = s.doc().unwrap().wb.active().unwrap();
    let cell = sheet.cell(CellRef::parse(a).unwrap()).unwrap();
    cell.runs().map(|r| r.runs.iter().map(|r| (r.text.clone(), r.font.clone())).collect()).unwrap_or_default()
}

#[test]
fn editing_a_rich_cell_keeps_its_runs_and_typing_takes_the_run_at_the_caret() {
    let mut s = rich_session();
    let before = runs(&s, "A1");
    s.execute("cell.set", json!({"cell": "A1", "input": "Total due!! now"})).unwrap();
    let after = runs(&s, "A1");
    assert_eq!(after.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["Total ", "due!!", " now"]);
    assert_eq!(after.iter().map(|(_, f)| f).collect::<Vec<_>>(), before.iter().map(|(_, f)| f).collect::<Vec<_>>());
    // Replace keeps the runs of what it does not change.
    s.execute("edit.replace", json!({"text": "now", "replacement": "today", "all": true})).unwrap();
    assert_eq!(runs(&s, "A1").last().map(|(t, _)| t.clone()), Some(" today".into()));
    assert_eq!(runs(&s, "A1")[0], before[0]);
    // Undo brings the runs back with the text.
    s.execute("edit.undo", json!({"steps": 2})).unwrap();
    assert_eq!(runs(&s, "A1"), before);
    // A formula or a number has no runs.
    s.execute("cell.set", json!({"cell": "A1", "input": "=1+1"})).unwrap();
    assert!(runs(&s, "A1").is_empty());
    assert!(s.doc().unwrap().wb.active().unwrap().cell(CellRef::parse("A1").unwrap()).unwrap().rich.is_none());
}

#[test]
fn formatting_a_rich_cell_formats_all_of_its_text() {
    let mut s = rich_session();
    s.execute("select.set", json!({"range": "A1"})).unwrap();
    // Bold on the cell: the first run no longer sets its own (it was bold already); italic
    // untouched by any run stays from the style.
    s.execute("format.bold", json!({"bold": true})).unwrap();
    s.execute("format.color", json!({"color": { "rgb": "#0000FF" }})).unwrap();
    let after = runs(&s, "A1");
    assert!(after.is_empty(), "every run property the cell's style now sets is gone: {after:?}");
    let sheet = s.doc().unwrap().wb.active().unwrap();
    assert_eq!(sheet.value(CellRef::parse("A1").unwrap()), Value::text("Total due now"));
}

#[test]
fn formatting_characters_of_a_cell_formats_just_them_and_undoes() {
    let mut s = rich_session();
    // "Total due now": bold "now" (characters 10..13), then italicise "due n" across runs.
    let answer = s.execute("cell.formatText", json!({"cell": "A1", "start": 10, "end": 13, "toggle": "bold"})).unwrap();
    assert_eq!((answer["start"].clone(), answer["end"].clone()), (json!(10), json!(13)));
    let bold = kition_sheet_model::RunFont { bold: Some(true), ..Default::default() };
    assert_eq!(runs(&s, "A1").last().cloned(), Some(("now".to_owned(), bold.clone())));
    s.execute("cell.formatText", json!({"cell": "A1", "start": 6, "end": 11, "italic": true, "fontSize": 14})).unwrap();
    let texts: Vec<String> = runs(&s, "A1").into_iter().map(|(t, _)| t).collect();
    assert_eq!(texts, ["Total ", "due", " ", "n", "ow"]);
    assert_eq!(runs(&s, "A1")[3].1, kition_sheet_model::RunFont { bold: Some(true), italic: Some(true), size: Some(14.0), ..Default::default() });
    // The text is what it was; cell.get reports the runs; undo takes the formatting back.
    assert_eq!(s.doc().unwrap().wb.active().unwrap().value(CellRef::parse("A1").unwrap()), Value::text("Total due now"));
    assert_eq!(s.execute("cell.get", json!({"cell": "A1"})).unwrap()["runs"].as_array().map(Vec::len), Some(5));
    s.execute("edit.undo", json!({"steps": 2})).unwrap();
    assert_eq!(runs(&s, "A1").into_iter().map(|(t, _)| t).collect::<Vec<_>>(), ["Total ", "due", " now"]);
    // A plain cell becomes rich; toggling the same characters again makes it plain.
    s.execute("cell.set", json!({"cell": "B2", "input": "plain"})).unwrap();
    s.execute("cell.formatText", json!({"cell": "B2", "start": 0, "end": 2, "toggle": "bold"})).unwrap();
    assert_eq!(runs(&s, "B2")[0], ("pl".to_owned(), bold));
    s.execute("cell.formatText", json!({"cell": "B2", "start": 0, "end": 2, "toggle": "bold"})).unwrap();
    assert!(s.doc().unwrap().wb.active().unwrap().cell(CellRef::parse("B2").unwrap()).unwrap().rich.is_none());
    // Numbers, formulas, empty cells and empty selections are refused.
    s.execute("cell.set", json!({"cell": "C3", "input": "12"})).unwrap();
    s.execute("cell.set", json!({"cell": "C4", "input": "=1&\"x\""})).unwrap();
    for (cell, start, end) in [("C3", 0, 1), ("C4", 0, 1), ("Z9", 0, 1), ("B2", 3, 3)] {
        assert!(s.execute("cell.formatText", json!({"cell": cell, "start": start, "end": end, "bold": true})).is_err(), "{cell}");
    }
}

#[test]
fn entering_a_cell_with_runs_keeps_them_when_they_spell_its_text() {
    let mut s = rich_session();
    let runs_in = json!([{"text": "ab", "font": {"bold": true}}, {"text": "c"}]);
    s.execute("cell.set", json!({"cell": "D1", "input": "abc", "runs": runs_in})).unwrap();
    assert_eq!(runs(&s, "D1").into_iter().map(|(t, f)| (t, f.bold)).collect::<Vec<_>>(), [("ab".to_owned(), Some(true)), ("c".to_owned(), None)]);
    // Runs that do not spell the text are ignored; a number takes none.
    s.execute("cell.set", json!({"cell": "D2", "input": "xyz", "runs": [{"text": "ab", "font": {"bold": true}}]})).unwrap();
    assert!(runs(&s, "D2").is_empty());
    s.execute("cell.set", json!({"cell": "D3", "input": "42", "runs": [{"text": "42", "font": {"bold": true}}]})).unwrap();
    assert!(s.doc().unwrap().wb.active().unwrap().cell(CellRef::parse("D3").unwrap()).unwrap().rich.is_none());
    assert!(s.execute("cell.set", json!({"cell": "D4", "input": "x", "runs": "bold"})).is_err());
}

/// A cell is written one way: a plain text as the string, an empty cell as null; `{runs}` is for a
/// text whose runs carry a font, and one that does not is refused naming the plain value.
#[test]
fn a_plain_or_empty_cell_written_as_runs_is_refused_naming_its_plain_value() {
    let mut s = rich_session();
    for (runs, plain) in [(json!([{"text": "ab"}, {"text": "c"}]), "\"abc\""), (json!([{"text": ""}]), "null"), (json!([]), "null")] {
        let error = s.execute("range.setValues", json!({"range": "E1", "values": [[{"runs": runs}]]})).unwrap_err().to_string();
        assert!(error.contains(&format!("write {plain}")) || error.contains(&format!("write the string {plain}")), "{runs}: {error}");
    }
    assert!(s.doc().unwrap().wb.active().unwrap().cell(CellRef::parse("E1").unwrap()).is_none(), "nothing was written");
    s.execute("range.setValues", json!({"range": "E1", "values": [[{"runs": [{"text": "a", "font": {"bold": true}}, {"text": "b"}]}]]})).unwrap();
    assert_eq!(runs(&s, "E1").len(), 2);
}

/// `range` is a reference in the sheet's reference grammar: a defined name names the cells of its
/// definition, on their sheet, as a formula reads it.
#[test]
fn a_range_may_be_a_defined_name() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("sheet.insert", json!({"name": "Data", "before": 9})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    s.execute("name.define", json!({"name": "Destination", "refersTo": "=Data!$B$7"})).unwrap();
    s.execute("name.define", json!({"name": "Block", "refersTo": "=Data!$C$2:$D$3"})).unwrap();
    s.execute("range.setValues", json!({"range": "Destination", "values": [[42]]})).unwrap();
    s.execute("range.setValues", json!({"range": "Block", "values": [[1, 2], [3, 4]]})).unwrap();
    let get = |s: &mut Session, cell: &str| s.execute("cell.get", json!({"sheet": "Data", "cell": cell})).unwrap()["value"].clone();
    assert_eq!(get(&mut s, "B7"), json!(42.0));
    assert_eq!((get(&mut s, "C2"), get(&mut s, "D3")), (json!(1.0), json!(4.0)));
    assert!(s.execute("cell.get", json!({"sheet": "Sheet1", "cell": "B7"})).unwrap()["value"].is_null(), "the active sheet is untouched");
    let unknown = s.execute("range.setValues", json!({"range": "Nowhere", "values": [[1]]})).unwrap_err().to_string();
    assert!(unknown.contains("not a range or a defined name"), "{unknown}");
}

/// A cell's runs read with cell.get go back to range.setValues unchanged: a run's colour reads as
/// the shared colour (`{"rgb": "#FF0000"}`), a file's legacy index as the colour it is, with no
/// second spelling beside it.
#[test]
fn runs_read_with_cell_get_write_back_unchanged() {
    use kition_sheet_model::{Cell, RichText, RunColor, RunFont, StyleId, TextRun};
    let mut s = rich_session();
    let red = RunFont { color: Some(RunColor { rgb: Some("FFFF0000".into()), ..RunColor::default() }), ..RunFont::default() };
    let indexed = RunFont { color: Some(RunColor { indexed: Some(12), ..RunColor::default() }), bold: Some(true), ..RunFont::default() };
    let rich = RichText::new([TextRun::new("ab", red), TextRun::new("cd", indexed)]).unwrap();
    let sheet = std::sync::Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap();
    sheet.set_cell(CellRef::parse("E1").unwrap(), Cell::rich_text(rich, StyleId::DEFAULT));
    let read = s.execute("cell.get", json!({"cell": "E1"})).unwrap()["runs"].clone();
    assert_eq!(read[0]["font"]["color"], json!({"rgb": "#FF0000"}), "{read}");
    assert_eq!(read[1]["font"]["color"], json!({"rgb": "#0000FF"}), "{read}");
    assert!(read[1]["font"].get("colorKept").is_none(), "{read}");
    for cell in ["E1", "E2"] {
        s.execute("range.setValues", json!({"range": cell, "values": [[{"runs": read}]]})).unwrap();
        assert_eq!(s.execute("cell.get", json!({"cell": cell})).unwrap()["runs"], read, "{cell}");
    }
}

/// A sheet's zoom read with file.inspect (a ratio, 1 is 100%) goes back to view.zoom unchanged:
/// the workbook stays as it was, and the sheet named by `sheet` (not the active one) takes it.
#[test]
fn a_zoom_read_with_inspect_writes_back_unchanged() {
    let mut s = s();
    s.execute("sheet.insert", json!({"name": "Two"})).unwrap();
    s.execute("view.zoom", json!({"zoom": 1.37, "sheet": 0})).unwrap();
    s.execute("view.zoom", json!({"zoom": 0.6, "sheet": "Two"})).unwrap();
    let active = s.doc().unwrap().wb.active_sheet;
    let read = s.execute("file.inspect", json!({})).unwrap()["sheets"].clone();
    assert_eq!((read[0]["zoom"].clone(), read[1]["zoom"].clone()), (json!(1.37), json!(0.6)), "{read}");
    let before = s.doc().unwrap().wb.clone();
    for (i, sheet) in read.as_array().unwrap().iter().enumerate() {
        let answer = s.execute("view.zoom", json!({"zoom": sheet["zoom"], "sheet": sheet["name"]})).unwrap();
        assert_eq!(answer["zoom"], sheet["zoom"], "sheet {i}");
    }
    assert!(*s.doc().unwrap().wb == *before, "writing back the zoom read changes nothing");
    assert_eq!(s.doc().unwrap().wb.active_sheet, active);
    assert_eq!(s.execute("file.inspect", json!({})).unwrap()["sheets"], read);
}

/// View, page and other sheet commands act on the sheet `sheet` names (and the cell or range
/// given), not on the active sheet or the selection; without them they act on the active sheet,
/// as before.
#[test]
fn sheet_commands_act_on_the_sheet_and_cell_their_parameters_name() {
    use kition_sheet_model::Orientation;
    let mut s = s();
    s.execute("sheet.insert", json!({"name": "Two"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    s.execute("select.set", json!({"range": "A1"})).unwrap();
    let sheet = |s: &Session, i: usize| s.doc().unwrap().wb.sheets[i].clone();
    s.execute("view.freezePanes", json!({"cell": "C4", "sheet": "Two"})).unwrap();
    assert_eq!((sheet(&s, 0).freeze, sheet(&s, 1).freeze), (None, Some((3, 2))));
    s.execute("view.unfreezePanes", json!({"sheet": "Two"})).unwrap();
    assert_eq!(sheet(&s, 1).freeze, None);
    s.execute("view.freezeTopRow", json!({"sheet": 1})).unwrap();
    assert_eq!((sheet(&s, 0).freeze, sheet(&s, 1).freeze), (None, Some((1, 0))));
    s.execute("view.gridlines", json!({"showGridlines": false, "sheet": "Two"})).unwrap();
    assert_eq!((sheet(&s, 0).show_gridlines, sheet(&s, 1).show_gridlines), (true, false));
    s.execute("page.orientation", json!({"orientation": "landscape", "sheet": "Two"})).unwrap();
    assert_eq!((sheet(&s, 0).print.orientation, sheet(&s, 1).print.orientation), (Orientation::Portrait, Orientation::Landscape));
    s.execute("page.printArea", json!({"range": "B2:C3", "sheet": "Two"})).unwrap();
    assert_eq!((sheet(&s, 0).print.print_area, sheet(&s, 1).print.print_area), (None, kition_sheet_core::RangeRef::parse("B2:C3")));
    s.execute("view.zoomToActual", json!({"sheet": "Two"})).unwrap();
    s.execute("view.zoomIn", json!({"sheet": "Two"})).unwrap();
    assert_eq!((sheet(&s, 0).zoom, sheet(&s, 1).zoom), (100, 110));
    // Zoom to a range: a wide range zooms out, whatever is selected.
    let answer = s.execute("view.zoomToSelection", json!({"range": "A1:Z100", "sheet": "Two", "viewWidth": 1200, "viewHeight": 700})).unwrap();
    assert!(answer["zoom"].as_f64().unwrap() < 1.0, "{answer}");
    assert_eq!(sheet(&s, 0).zoom, 100);
    // A symbol goes into the cell named, on the sheet named.
    s.execute("cell.set", json!({"cell": "B2", "input": "Price", "sheet": "Two"})).unwrap();
    s.execute("symbol.insert", json!({"char": "€", "cell": "B2", "sheet": "Two"})).unwrap();
    assert_eq!(s.execute("cell.get", json!({"cell": "Two!B2"})).unwrap()["input"], "Price€");
    assert!(sheet(&s, 0).cell(CellRef::parse("A1").unwrap()).is_none(), "the active cell is left alone");
    // Art text goes where `at` says.
    let id: u32 = s.execute("artText.insert", json!({"at": "D5", "text": "Hi"})).unwrap()["id"].as_str().unwrap().parse().unwrap();
    let shape = sheet(&s, 0).shapes.iter().find(|shape| shape.id == id).unwrap().clone();
    assert_eq!(shape.anchor.cell, CellRef::parse("D5").unwrap());
    // Without `sheet`, the active sheet, as before.
    s.execute("view.gridlines", json!({"showGridlines": false})).unwrap();
    assert!(!sheet(&s, 0).show_gridlines);
    assert_eq!(s.doc().unwrap().wb.active_sheet, 0, "no command moved to another sheet");
}

/// A copy is named `Sheet1(2)` (, then the next number free; a copy of a copy
/// counts on from the original; a long name is cut to keep 31 characters), lands right after its
/// sheet, becomes the active sheet at A1, and keeps the tab colour.
#[test]
fn copying_a_sheet_names_and_places_the_copy() {
    let mut s = s();
    let names = |s: &Session| s.doc().unwrap().wb.sheets.iter().map(|sh| sh.name.clone()).collect::<Vec<_>>();
    let copy = |s: &mut Session, sheet: &str| -> String {
        let i = s.doc().unwrap().wb.sheet_index(sheet).unwrap();
        let out = s.execute("sheet.move", json!({"sheet": sheet, "to": i + 1, "copy": true})).unwrap();
        out["name"].as_str().unwrap().to_string()
    };
    s.execute("sheet.insert", json!({"name": "Sheet2"})).unwrap();
    s.execute("sheet.insert", json!({"name": "Sheet3"})).unwrap();
    s.execute("sheet.tabColor", json!({"sheet": "Sheet3", "color": { "rgb": "#FF0000" }})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet3"})).unwrap();
    s.execute("select.set", json!({"range": "D4"})).unwrap();
    assert_eq!(copy(&mut s, "Sheet3"), "Sheet3(2)");
    assert_eq!(names(&s), ["Sheet1", "Sheet2", "Sheet3", "Sheet3(2)"]);
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "Sheet3(2)");
    assert_eq!(s.doc().unwrap().selection.a1(), "A1", "the copy opens at A1");
    assert_eq!(s.doc().unwrap().wb.sheets[3].tab_color, s.doc().unwrap().wb.sheets[2].tab_color);
    // Again: the next number, right after the sheet (before the first copy).
    assert_eq!(copy(&mut s, "Sheet3"), "Sheet3(3)");
    assert_eq!(names(&s), ["Sheet1", "Sheet2", "Sheet3", "Sheet3(3)", "Sheet3(2)"]);
    // A copy of a copy counts on from the original's name.
    assert_eq!(copy(&mut s, "Sheet3(2)"), "Sheet3(4)");
    // A renamed copy frees its number; a sheet that merely has a copy's name is not reused.
    s.execute("sheet.rename", json!({"sheet": "Sheet3(2)", "name": "备份A"})).unwrap();
    assert_eq!(copy(&mut s, "Sheet3"), "Sheet3(2)");
    // Chinese, spaces and symbols stay as they are; full-width brackets are part of the name.
    s.execute("sheet.insert", json!({"name": "2026-Q1 汇总 A（终版）"})).unwrap();
    assert_eq!(copy(&mut s, "2026-Q1 汇总 A（终版）"), "2026-Q1 汇总 A（终版）(2)");
    s.execute("sheet.insert", json!({"name": "工作表_1"})).unwrap();
    assert_eq!(copy(&mut s, "工作表_1"), "工作表_1(2)");
    assert_eq!(copy(&mut s, "工作表_1"), "工作表_1(3)");
    // A name at the 31-character limit is cut for the number.
    let long = "1234567890123456789012345678901";
    s.execute("sheet.insert", json!({"name": long})).unwrap();
    let copied = copy(&mut s, long);
    assert_eq!(copied, "1234567890123456789012345678(2)");
    assert_eq!(copied.chars().count(), 31);
    // The workbook's only sheet can be copied, and Undo takes the copy away.
    let mut one = self::s();
    one.execute("sheet.move", json!({"sheet": "Sheet1", "to": 1, "copy": true})).unwrap();
    assert_eq!(names(&one), ["Sheet1", "Sheet1(2)"]);
    one.execute("edit.undo", json!({})).unwrap();
    assert_eq!(names(&one), ["Sheet1"]);
    assert_eq!(one.doc().unwrap().wb.active().unwrap().name, "Sheet1");
}

/// A copy refers to itself where its sheet referred to itself, and to the other sheets as before:
/// cell formulas, sheet-qualified names, conditional formats, validations, chart series and
/// tables (renamed, with the formulas that name them); its objects get ids of their own; it and
/// its sheet change independently; and a 3-D span takes in a copy placed inside it.
#[test]
fn a_copied_sheet_refers_to_itself_and_keeps_other_references() {
    let mut s = s();
    s.execute("sheet.insert", json!({"name": "Data"})).unwrap();
    s.execute("sheet.insert", json!({"name": "Last"})).unwrap();
    s.execute("cell.set", json!({"cell": "Sheet1!A1", "input": "10"})).unwrap();
    s.execute("cell.set", json!({"cell": "Sheet1!F1", "input": "10"})).unwrap();
    s.execute("cell.set", json!({"cell": "Last!F1", "input": "100"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Data"})).unwrap();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Item", "Amount"], ["a", 3], ["b", 5]]})).unwrap();
    s.execute("table.insert", json!({"range": "A1:B3", "name": "Sales"})).unwrap();
    s.execute("name.define", json!({"name": "Rate", "refersTo": "=Data!$B$2", "scope": "Data"})).unwrap();
    for (cell, input) in [
        ("D1", "=Sheet1!A1"),
        ("D2", "=Data!B2*2"),
        ("D3", "=SUM(Sales[Amount])"),
        ("D4", "=Rate+1"),
        ("D5", "=SUM(Sheet1:Last!F1)"),
        ("D6", "=B2+B3"),
    ] {
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    s.execute("chart.insert", json!({"range": "A1:B3", "kind": "column", "at": "F2"})).unwrap();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFklEQVR4nGP4z8DAwMDAxMDAwMDAAAANHQEDasKb6QAAAABJRU5ErkJggg==";
    s.execute("image.insert", json!({"base64": png, "at": "H10", "width": 40, "height": 30})).unwrap();
    let mut doc = s.doc().unwrap().wb.as_ref().clone();
    let data = std::sync::Arc::make_mut(doc.sheets.get_mut(1).unwrap());
    let range = kition_sheet_core::RangeRef::parse("B2:B3").unwrap();
    data.cond_formats.push(kition_sheet_model::CondFormat {
        ranges: vec![range],
        rule: kition_sheet_model::CfRule::Expression { formula: "B2>Data!$B$3".into(), style: Box::default() },
        priority: 1,
        stop_if_true: false,
        in_file: Default::default(),
    });
    data.validations.push(kition_sheet_model::Validation {
        ranges: vec![range],
        kind: kition_sheet_model::ValidationKind::List,
        f1: "Data!$A$2:$A$3".into(),
        ..Default::default()
    });
    s.doc_mut().unwrap().wb = std::sync::Arc::new(doc);

    let out = s.execute("sheet.move", json!({"sheet": "Data", "to": 2, "copy": true})).unwrap();
    assert_eq!(out["name"], "Data(2)");
    let formula = |s: &mut Session, cell: &str| s.execute("cell.get", json!({"cell": cell})).unwrap()["formula"].clone();
    let value = |s: &mut Session, cell: &str| s.execute("cell.get", json!({"cell": cell})).unwrap()["value"].clone();
    assert_eq!(formula(&mut s, "'Data(2)'!D1"), "=Sheet1!A1", "another sheet stays");
    assert_eq!(formula(&mut s, "'Data(2)'!D2"), "='Data(2)'!B2*2", "the sheet itself is the copy");
    assert_eq!(formula(&mut s, "'Data(2)'!D3"), "=SUM(Sales2[Amount])", "the copy's own table");
    assert_eq!(formula(&mut s, "'Data(2)'!D5"), "=SUM(Sheet1:Last!F1)", "a 3-D span stays");
    assert_eq!(value(&mut s, "'Data(2)'!D3"), 8.0);
    assert_eq!(value(&mut s, "'Data(2)'!D4"), 4.0, "the copy's own sheet-level name");
    // Sheet1, Data, Data(2), Last: the span takes in the copy.
    assert_eq!(value(&mut s, "Data!D5"), 110.0);
    s.execute("cell.set", json!({"cell": "'Data(2)'!F1", "input": "1"})).unwrap();
    assert_eq!(value(&mut s, "Data!D5"), 111.0);
    // Independent: a change on one is not on the other.
    s.execute("cell.set", json!({"cell": "'Data(2)'!B2", "input": "30"})).unwrap();
    assert_eq!(value(&mut s, "'Data(2)'!D2"), 60.0);
    assert_eq!(value(&mut s, "Data!D2"), 6.0);
    assert_eq!(value(&mut s, "Data!B2"), 3.0);
    // Another sheet's value reaches the copy.
    s.execute("cell.set", json!({"cell": "Sheet1!A1", "input": "20"})).unwrap();
    assert_eq!(value(&mut s, "'Data(2)'!D1"), 20.0);

    let wb = &s.doc().unwrap().wb;
    let (source, copy) = (wb.sheet(1).unwrap(), wb.sheet(2).unwrap());
    assert_eq!(copy.tables[0].name, "Sales2");
    assert_eq!(source.tables[0].name, "Sales");
    match &copy.cond_formats[0].rule {
        kition_sheet_model::CfRule::Expression { formula, .. } => assert_eq!(formula, "B2>'Data(2)'!$B$3"),
        other => panic!("{other:?}"),
    }
    assert_eq!(copy.validations[0].f1, "'Data(2)'!$A$2:$A$3");
    let ours = reference(&copy.charts[0].series[0].values);
    assert!(ours.contains("'Data(2)'!"), "{ours}");
    let theirs = reference(&source.charts[0].series[0].values);
    assert!(theirs.contains("Data!") && !theirs.contains("Data(2)"), "{theirs}");
    let mut ids: Vec<u32> = wb
        .sheets
        .iter()
        .flat_map(|sh| sh.tables.iter().map(|t| t.id).chain(sh.charts.iter().map(|c| c.id)).chain(sh.images.iter().map(|i| i.id)))
        .collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "every object has an id of its own");
    assert_eq!(count, 6);
}

/// Deleting a sheet: formulas naming it show `#REF!` (and keep the rest of the formula), a name
/// qualified by it too, a copy and its source outlive each other, and Undo brings the sheet back
/// with its content; an array formula stays one through a rename.
#[test]
fn deleting_a_sheet_turns_references_to_it_into_ref_errors() {
    let mut s = s();
    for name in ["Sheet2", "Sheet3"] {
        s.execute("sheet.insert", json!({"name": name})).unwrap();
    }
    s.execute("cell.set", json!({"cell": "Sheet3!A1", "input": "4"})).unwrap();
    s.execute("name.define", json!({"name": "Rate", "refersTo": "=Sheet3!$A$1", "scope": "Sheet3"})).unwrap();
    s.execute("cell.set", json!({"cell": "Sheet2!B2", "input": "=Sheet3!A1*2"})).unwrap();
    s.execute("cell.set", json!({"cell": "Sheet2!B3", "input": "=Sheet3!Rate+1"})).unwrap();
    s.execute("cell.set", json!({"cell": "Sheet2!B4", "input": "=1+1"})).unwrap();
    let get = |s: &mut Session, cell: &str| s.execute("cell.get", json!({"cell": cell})).unwrap();
    assert_eq!(get(&mut s, "Sheet2!B2")["value"], 8.0);
    assert_eq!(get(&mut s, "Sheet2!B3")["value"], 5.0);
    // A copy of Sheet3 outlives it, and keeps a formula naming it.
    s.execute("cell.set", json!({"cell": "Sheet3!A2", "input": "=Sheet2!B4"})).unwrap();
    s.execute("sheet.move", json!({"sheet": "Sheet3", "to": 3, "copy": true})).unwrap();
    s.execute("sheet.delete", json!({"sheet": "Sheet3"})).unwrap();
    assert_eq!(get(&mut s, "Sheet2!B2")["formula"], "=#REF!*2");
    assert_eq!(get(&mut s, "Sheet2!B2")["value"]["error"], "#REF!");
    assert_eq!(get(&mut s, "Sheet2!B3")["formula"], "=#REF!+1");
    assert_eq!(get(&mut s, "Sheet2!B4")["formula"], "=1+1", "a formula not naming it keeps its text");
    assert_eq!(get(&mut s, "'Sheet3(2)'!A1")["value"], 4.0);
    assert_eq!(get(&mut s, "'Sheet3(2)'!A2")["value"], 2.0);
    s.execute("edit.undo", json!({})).unwrap();
    let names: Vec<String> = s.doc().unwrap().wb.sheets.iter().map(|sh| sh.name.clone()).collect();
    assert_eq!(names, ["Sheet1", "Sheet2", "Sheet3", "Sheet3(2)"]);
    assert_eq!(get(&mut s, "Sheet2!B2")["formula"], "=Sheet3!A1*2");
    assert_eq!(get(&mut s, "Sheet2!B2")["value"], 8.0);
    // An array formula is still one after the sheet it names is renamed.
    s.execute("range.setValues", json!({"range": "Sheet3!C1", "values": [[1], [2]]})).unwrap();
    s.execute("cell.set", json!({"cell": "Sheet1!A1", "input": "=SUM(Sheet3!C1:C2*2)", "array": true})).unwrap();
    let array = |s: &Session| {
        s.doc().unwrap().wb.sheet(0).unwrap().cells.get(CellRef::parse("A1").unwrap()).and_then(|c| c.formula.as_ref()).and_then(|f| f.array)
    };
    let before = array(&s);
    s.execute("sheet.rename", json!({"sheet": "Sheet3", "name": "Third"})).unwrap();
    assert_eq!(array(&s), before);
    assert_eq!(get(&mut s, "Sheet1!A1")["formula"], "=SUM(Third!C1:C2*2)");
}

/// A new sheet is named after the highest SheetN taken, so a deleted sheet's name does not come
/// back; the sheet list's Unhide can leave the sheet in view where it is.
#[test]
fn new_sheet_names_count_on_and_unhide_can_stay_put() {
    let mut s = s();
    for _ in 0..3 {
        s.execute("sheet.insert", json!({})).unwrap();
    }
    let names = |s: &Session| s.doc().unwrap().wb.sheets.iter().map(|sh| sh.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&s), ["Sheet1", "Sheet2", "Sheet3", "Sheet4"]);
    s.execute("sheet.delete", json!({"sheet": "Sheet2"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    let out = s.execute("sheet.insert", json!({})).unwrap();
    assert_eq!(out["name"], "Sheet5");
    assert_eq!(names(&s), ["Sheet1", "Sheet5", "Sheet3", "Sheet4"]);
    s.execute("sheet.hide", json!({"sheet": "Sheet3"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    s.execute("sheet.unhide", json!({"sheet": "Sheet3", "activate": false})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "Sheet1");
    s.execute("sheet.hide", json!({"sheet": "Sheet3"})).unwrap();
    s.execute("sheet.unhide", json!({"sheet": "Sheet3"})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active().unwrap().name, "Sheet3");
}

/// View › Show › Formula Bar is the person's view: showing and hiding it
/// toggles, leaves the workbook as it was (nothing to save, no undo step), and works without a
/// workbook and for a read-only one.
#[test]
fn the_formula_bar_shows_and_hides_without_changing_the_workbook() {
    let mut s = s();
    assert!(s.prefs.formula_bar);
    let dirty = |s: &Session| s.doc().unwrap().is_dirty();
    let undo = |s: &Session| s.doc().unwrap().undo.len();
    let before = undo(&s);
    assert_eq!(s.execute("view.formulaBar", json!({})).unwrap()["showFormulaBar"], false);
    assert!(!s.prefs.formula_bar);
    assert_eq!(s.execute("view.formulaBar", json!({})).unwrap()["showFormulaBar"], true);
    for _ in 0..5 {
        s.execute("view.formulaBar", json!({})).unwrap();
    }
    assert!(!s.prefs.formula_bar, "an odd number of toggles hides it");
    assert_eq!(
        s.execute("view.formulaBar", json!({"showFormulaBar": false})).unwrap()["showFormulaBar"],
        false,
        "`showFormulaBar` sets it, not toggles"
    );
    assert_eq!(s.execute("view.formulaBar", json!({"showFormulaBar": true})).unwrap()["showFormulaBar"], true);
    assert!(!dirty(&s));
    assert_eq!(undo(&s), before);
    // The gridlines are the sheet's and stay as they were.
    assert!(s.doc().unwrap().wb.active().unwrap().show_gridlines);
    assert!(Session::new().execute("view.formulaBar", json!({"showFormulaBar": false})).is_ok());
}

/// `name.addFromSelection`, `data.subtotal` and `page.background` work on the sheet `sheet`
/// names, the active sheet staying as it is; `data.subtotal` on another sheet asks for its range.
#[test]
fn makers_take_their_sheet_from_the_parameters() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("sheet.insert", json!({"name": "Data"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    let data = s.doc().unwrap().wb.sheet_index("Data").unwrap();
    s.execute("range.setValues", json!({"sheet": "Data", "range": "A1", "values": [["Region", "Sales"], ["North", 1], ["North", 2], ["South", 3]]}))
        .unwrap();
    let r = s.execute("name.addFromSelection", json!({"sheet": "Data", "range": "A1:B4", "top": true})).unwrap();
    assert_eq!(r["created"], 2);
    assert!(s.doc().unwrap().wb.names.iter().any(|n| n.name == "Sales" && n.formula == "Data!$B$2:$B$4"), "{:?}", s.doc().unwrap().wb.names);
    let e = s.execute("data.subtotal", json!({"sheet": "Data", "groupBy": "A", "columns": ["B"]})).unwrap_err().to_string();
    assert!(e.contains("`range`"), "{e}");
    let r = s.execute("data.subtotal", json!({"sheet": "Data", "range": "A1:B4", "groupBy": "A", "columns": ["B"]})).unwrap();
    assert_eq!(r["groups"], 2);
    let wb = &s.doc().unwrap().wb;
    assert_eq!(wb.active_sheet, 0);
    assert!(wb.sheets[0].used_range().is_none(), "the active sheet is left as it was");
    let labels: Vec<String> = (0..8).map(|row| wb.sheets[data].value(CellRef::new(row, 0)).display()).collect();
    assert!(labels.iter().any(|l| l == "North Total") && labels.iter().any(|l| l == "Grand Total"), "{labels:?}");
    s.execute("page.background", json!({"sheet": "Data", "base64": "AA=="})).unwrap();
    let backgrounds = |s: &Session, i: usize| s.doc().unwrap().wb.sheets[i].images.iter().filter(|x| x.alt == "Sheet background").count();
    assert_eq!((backgrounds(&s, 0), backgrounds(&s, data)), (0, 1));
    s.execute("page.background", json!({"sheet": "Data", "clear": true})).unwrap();
    assert_eq!(backgrounds(&s, data), 0);
}

/// A workbook that leaves its KDM state (one that refused a write) stays the document of the
/// `.ksheet` it was opened from, with the entries that file holds.
#[test]
fn a_ksheet_that_leaves_its_kdm_state_stays_its_document_with_its_entries() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.set", json!({"cell": "A1", "input": "kept"})).unwrap();
    let mut parts = kition_sheet_ksheet::read(&s.ksheet_bytes().unwrap()).unwrap();
    parts.extra.push(("later.json".into(), b"{}".to_vec()));
    let mut s = Session::new();
    s.open_ksheet(&kition_sheet_ksheet::write(&parts).unwrap()).unwrap();
    s.doc_mut().unwrap().detach_kdm();
    s.execute("cell.set", json!({"cell": "A2", "input": "more"})).unwrap();
    let saved = kition_sheet_ksheet::read(&s.ksheet_bytes().unwrap()).unwrap();
    assert_eq!((saved.meta.doc_id, saved.extra), (parts.meta.doc_id, parts.extra));
}

/// A `.ksheet` with an entry this build does not know, and that entry.
fn ksheet_with_an_entry() -> (Vec<u8>, kition_sheet_ksheet::Container) {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.set", json!({"cell": "A1", "input": "kept"})).unwrap();
    let mut parts = kition_sheet_ksheet::read(&s.ksheet_bytes().unwrap()).unwrap();
    parts.extra.push(("later.json".into(), b"{}".to_vec()));
    (kition_sheet_ksheet::write(&parts).unwrap(), parts)
}

/// `file.open` of a `.ksheet` opens its document, and a window opened on a window (which has made no
/// KDM state yet) is that document too: each saves the entries the file holds.
#[test]
fn a_ksheet_opened_by_command_and_in_a_second_window_keeps_its_entries() {
    let (bytes, parts) = ksheet_with_an_entry();
    let mut s = Session::new();
    s.new_workbook();
    let base64 = crate::io::base64_encode(&bytes);
    let opened = s.execute("file.open", json!({"name": "Plan.ksheet", "base64": base64})).unwrap();
    assert_eq!((opened["index"].clone(), s.documents().len()), (json!(0), 1), "in place of the untouched blank workbook");
    assert_eq!((s.doc().unwrap().title.as_str(), s.doc().unwrap().is_dirty()), ("Plan.ksheet", false));
    for window in ["the file", "a window", "a window on the window"] {
        let index = s.active_index();
        s.execute("cell.set", json!({"cell": "A2", "input": "more"})).unwrap();
        let saved = kition_sheet_ksheet::read(&s.ksheet_bytes().unwrap()).unwrap();
        assert_eq!((&saved.meta.doc_id, &saved.extra), (&parts.meta.doc_id, &parts.extra), "{window}");
        // Two windows in a row: the one between has no KDM state.
        s.set_active(index);
        s.execute("view.newWindow", json!({})).unwrap();
        s.execute("view.newWindow", json!({})).unwrap();
        assert!(s.doc().unwrap().kdm().is_none());
    }
    let error = s.execute("file.open", json!({"name": "Bad.ksheet", "base64": "AAAA"})).unwrap_err().to_string();
    assert!(error.contains("'Bad.ksheet'"), "{error}");
}

/// A `.ksheet` of another document than the stored KDM state's is refused before the session takes
/// the stored one: the workbook that was open stays the active one, alone.
#[test]
fn a_ksheet_of_another_document_than_the_stored_state_leaves_the_session_as_it_was() {
    let (bytes, _) = ksheet_with_an_entry();
    let mut other = Session::new();
    other.new_workbook();
    let stored = other.snapshot().unwrap();
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.set", json!({"cell": "A1", "input": "mine"})).unwrap();
    let error = s.open_with_kdm_state("Plan.ksheet", &bytes, &stored, Default::default()).unwrap_err().to_string();
    assert!(error.contains("the stored KDM state"), "{error}");
    assert_eq!((s.documents().len(), s.active_index()), (1, 0));
    assert_eq!(s.doc().unwrap().wb.sheets[0].value(CellRef::new(0, 0)).display(), "mine");
}
