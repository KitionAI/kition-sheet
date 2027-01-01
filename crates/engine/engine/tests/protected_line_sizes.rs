//! On a protected sheet rows and columns take another size, or are hidden or shown, only where the protection lets
//! rows or columns be formatted (`regressions/issue-protected-sheet-line-sizes`).

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

const PROTECTED: &str = "The cell or chart you're trying to change is on a protected sheet.";

/// Every command that sizes, hides or shows rows or columns, and what lets it on a protected sheet.
fn commands() -> [(&'static str, Json, &'static str); 9] {
    [
        ("row.setHeight", json!({"rows": "3:4", "height": 30}), "formatRows"),
        ("row.autofitHeight", json!({"rows": "5"}), "formatRows"),
        ("row.hide", json!({"rows": "2"}), "formatRows"),
        ("row.show", json!({"rows": "8"}), "formatRows"),
        ("column.setWidth", json!({"cols": "C:D", "width": 90}), "formatColumns"),
        ("column.setDefaultWidth", json!({"width": 80}), "formatColumns"),
        ("column.autofitWidth", json!({"cols": "E"}), "formatColumns"),
        ("column.hide", json!({"cols": "B"}), "formatColumns"),
        ("column.show", json!({"cols": "H"}), "formatColumns"),
    ]
}

/// Words in E5, whose row and column have a size given by hand; row 8 and column H are hidden.
fn sheet(protection: Option<Json>) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    for (command, params) in [
        ("cell.set", json!({"cell": "E5", "input": "some words"})),
        ("row.setHeight", json!({"rows": "5", "height": 60})),
        ("column.setWidth", json!({"cols": "E", "width": 300})),
        ("row.hide", json!({"rows": "8"})),
        ("column.hide", json!({"cols": "H"})),
    ] {
        s.execute(command, params).unwrap();
    }
    if let Some(protection) = protection {
        s.execute("sheet.protect", protection).unwrap();
    }
    s
}

fn lines(s: &Session) -> String {
    let sheet = &s.doc().unwrap().wb.sheets[0];
    format!("{:?} {:?} {}", sheet.rows, sheet.cols, sheet.default_col_width)
}

#[test]
fn a_protected_sheet_keeps_the_sizes_of_its_rows_and_columns() {
    for (command, params, allows) in commands() {
        let mut open = sheet(None);
        let was = lines(&open);
        open.execute(command, params.clone()).unwrap();
        let changed = lines(&open);
        assert_ne!(changed, was, "{command}");

        let other = if allows == "formatRows" { "formatColumns" } else { "formatRows" };
        for protection in [json!({}), json!({ other: true, "formatCells": true })] {
            let mut s = sheet(Some(protection.clone()));
            let (before, steps) = (s.doc().unwrap().wb.clone(), s.doc().unwrap().undo.len());
            let refused = s.execute(command, params.clone()).map(drop).unwrap_err().to_string();
            assert_eq!(refused, PROTECTED, "{command} {protection}");
            assert!(s.doc().unwrap().wb == before && s.doc().unwrap().undo.len() == steps, "{command} {protection}");
            // Without the protection it is as on any sheet.
            s.execute("sheet.unprotect", json!({})).unwrap();
            s.execute(command, params.clone()).unwrap();
            assert_eq!(lines(&s), changed, "{command} {protection}, unprotected");
        }
        let mut s = sheet(Some(json!({ allows: true })));
        s.execute(command, params.clone()).unwrap();
        assert_eq!(lines(&s), changed, "{command} with {allows}");
    }
}

/// It is the protection of the sheet whose lines change that counts, not that of the one in view.
#[test]
fn the_sheet_of_the_lines_is_asked() {
    for (command, params, _) in commands().into_iter().filter(|(command, ..)| *command != "column.setDefaultWidth") {
        let mut s = sheet(Some(json!({})));
        s.execute("sheet.insert", json!({"name": "Open"})).unwrap();
        let there = |name: &str| {
            let mut params = params.clone();
            params["sheet"] = json!(name);
            params
        };
        assert_eq!(s.execute(command, there("Sheet1")).map(drop).unwrap_err().to_string(), PROTECTED, "{command}");
        s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
        s.execute(command, there("Open")).unwrap_or_else(|e| panic!("{command}: {e}"));
    }
}
