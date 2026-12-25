//! The `_xlpm.` prefix a file gives LET and LAMBDA parameter names is taken off a cell's formula
//! on reading, so a save writes it once.

use std::io::Read;

use kition_sheet_core::CellRef;

use super::minimal;
use crate::{read_xlsx, write_xlsx};

fn sheet_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut out).unwrap();
    out
}

#[test]
fn parameter_prefixes_stay_single_through_saves() {
    // A normal, a shared (master and follower) and an array formula, and one an earlier save
    // gave the prefix three times.
    let body = r#"<sheetData><row r="1"><c r="A1"><f>_xlfn.LET(_xlpm.x,2,_xlpm.x*3)</f></c><c r="B1"><f t="shared" ref="B1:B2" si="0">_xlfn.LET(_xlpm.y,A1,_xlpm.y+1)</f></c><c r="C1"><f t="array" ref="C1">_xlfn.LAMBDA(_xlpm.a,_xlpm.a+1)(2)</f></c><c r="D1"><f>_xlfn.LET(_xlpm._xlpm._xlpm.f,_xlfn.LAMBDA(_xlpm._xlpm._xlpm.n,_xlpm._xlpm._xlpm.n*2),_xlpm._xlpm._xlpm.f(3))</f></c></row><row r="2"><c r="B2"><f t="shared" si="0"/></c></row></sheetData>"#;
    let mut bytes = minimal(body, &[], "", "");
    for _ in 0..2 {
        let book = read_xlsx(&bytes).unwrap().0;
        let text = |a1: &str| book.sheets[0].cell(CellRef::parse(a1).unwrap()).unwrap().formula.as_ref().unwrap().text.clone();
        assert_eq!(
            [text("A1"), text("B1"), text("B2"), text("C1"), text("D1")],
            ["LET(x,2,x*3)", "LET(y,A1,y+1)", "LET(y,A2,y+1)", "LAMBDA(a,a+1)(2)", "LET(f,LAMBDA(n,n*2),F(3))"]
        );
        bytes = write_xlsx(&book).unwrap();
        let xml = sheet_xml(&bytes);
        assert!(xml.contains("_xlfn.LET(_xlpm.x,2,_xlpm.x*3)"), "{xml}");
        assert!(!xml.contains("_xlpm._xlpm."), "{xml}");
    }
}
