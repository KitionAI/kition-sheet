//! Text files: a page saved as `.xls` is read whatever its size and encoding, also with a broken
//! byte in it, and a sheet too wide and long to write as text is refused before the memory for it is
//! asked for, by what would be written.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use kition_sheet_engine::io::{open_bytes, save_bytes};
use kition_sheet_model::Workbook;
use serde_json::json;

fn text(wb: &Workbook, cell: &str) -> String {
    wb.sheet(0).unwrap().value(CellRef::parse(cell).unwrap()).display()
}

fn page(charset: &str, rows: usize) -> String {
    let rows: String = (1..=rows).map(|row| format!("<tr><td>第{row}行</td><td>{row}</td></tr>")).collect();
    format!("<html><head><meta charset=\"{charset}\"></head><body><TABLE>{rows}</TABLE></body></html>")
}

#[test]
fn a_long_page_named_xls_opens_as_its_table() {
    // Blanks before the page move its text until the first 64 KB end inside a character.
    let page = page("utf-8", 3000);
    let page = (0..64).map(|blanks| " ".repeat(blanks) + &page).find(|page| !page.is_char_boundary(65_536)).unwrap();
    let (wb, _) = open_bytes("导出.xls", page.as_bytes()).unwrap();
    assert_eq!((text(&wb, "A3000"), text(&wb, "B3000")), ("第3000行".into(), "3000".into()));
}

#[test]
fn a_page_in_a_chinese_encoding_named_xls_keeps_its_text() {
    // 第1行 in GBK.
    let mut bytes = b"<html><meta charset=gb2312><table><tr><td>".to_vec();
    bytes.extend_from_slice(&[0xB5, 0xDA, b'1', 0xD0, 0xD0]);
    bytes.extend_from_slice(b"</td><td>7</td></tr></table></html>");
    let (wb, _) = open_bytes("export.xls", &bytes).unwrap();
    assert_eq!((text(&wb, "A1"), wb.sheet(0).unwrap().value(CellRef::parse("B1").unwrap())), ("第1行".into(), Value::Number(7.0)));
}

#[test]
fn a_page_with_a_broken_byte_named_xls_keeps_the_rest() {
    let mut bytes = page("utf-8", 20).into_bytes();
    let cut = bytes.windows(3).position(|w| w == "第".as_bytes()).unwrap() + 2;
    bytes.remove(cut);
    let (wb, _) = open_bytes("export.xls", &bytes).unwrap();
    assert_eq!((text(&wb, "A1"), text(&wb, "A20")), ("\u{FFFD}1行".into(), "第20行".into()));
}

#[test]
fn a_page_is_measured_by_what_it_holds() {
    let page = |edits: &[(&str, serde_json::Value)]| {
        let mut s = Session::new();
        s.new_workbook();
        for (command, params) in edits {
            s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
        }
        save_bytes(&s.doc().unwrap().wb, "x.html").map(|bytes| String::from_utf8(bytes).unwrap())
    };
    let set = |cell: &str, input: &str| ("cell.set", json!({ "cell": cell, "input": input }));
    // Rows out of view are not written, and a merged area is one cell.
    let hidden = page(&[set("A1", "1"), set("XFD20000", "x"), ("row.hide", json!({ "rows": "2:19999" }))]).unwrap();
    assert_eq!((hidden.matches("<tr>").count(), hidden.matches("<td ").count()), (2, 2 * 16_384));
    let merged = page(&[set("A1", "1"), set("XFD20000", "x"), ("cell.merge", json!({ "range": "A1:XFC20000" }))]).unwrap();
    assert_eq!(merged.matches("<td ").count(), 20_001);
    assert!(merged.contains("rowspan=\"20000\" colspan=\"16383\"") && merged.contains(">x</td>"));
    // Every empty cell in view takes its element.
    let error = page(&[set("A1", "1"), set("XFD1000", "x")]).unwrap_err().to_string();
    assert!(error.contains("reaches from A1 to XFD1000: too large to write as text"), "{error}");
}

#[test]
fn a_sheet_too_sparse_for_text_is_refused() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.set", json!({ "cell": "A1", "input": "1" })).unwrap();
    s.execute("cell.set", json!({ "cell": "XFD300000", "input": "x" })).unwrap();
    for format in ["csv", "html"] {
        let error = s.execute("file.export", json!({ "format": format })).unwrap_err().to_string();
        assert!(error.contains("reaches from A1 to XFD300000: too large to write as text"), "{format}: {error}");
    }
    assert!(save_bytes(&s.doc().unwrap().wb, "x.tsv").is_err());
    // A long sheet is no sparse one.
    s.execute("edit.clearContents", json!({ "range": "XFD300000" })).unwrap();
    s.execute("cell.set", json!({ "cell": "C300000", "input": "x" })).unwrap();
    let csv = save_bytes(&s.doc().unwrap().wb, "x.csv").unwrap();
    assert!(csv.ends_with(b",,x\r\n") && csv.starts_with(b"1,,\r\n"));
}
