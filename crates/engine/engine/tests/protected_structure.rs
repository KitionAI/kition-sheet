//! While the workbook's structure is protected its sheets stay as they are: none is added, deleted, moved, copied,
//! renamed, hidden or shown, by whatever command (`regressions/issue-protected-structure-names-and-hiding`).

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

const PROTECTED: &str = "The workbook is protected and cannot be changed.";

/// Every command that changes which sheets there are, their order, their names or which of them show.
fn commands() -> [(&'static str, Json); 13] {
    [
        ("sheet.insert", json!({})),
        ("sheet.delete", json!({"sheet": "Two"})),
        ("sheet.move", json!({"sheet": "Two", "to": 0})),
        ("sheet.move", json!({"sheet": "Two", "to": 0, "copy": true})),
        ("sheet.rename", json!({"sheet": "Two", "name": "Renamed"})),
        // Only the case of its letters.
        ("sheet.rename", json!({"sheet": "Two", "name": "TWO"})),
        ("sheet.hide", json!({"sheet": "Two"})),
        ("sheet.unhide", json!({"sheet": "Hidden"})),
        ("sheet.unhide", json!({"sheet": "Hidden", "activate": false})),
        // These put what they find on a sheet of its own.
        ("data.scenarioSummary", json!({"resultCells": "B3"})),
        ("pivot.insert", json!({"source": "Sheet1!A1:B3", "rows": ["Item"], "values": ["Units"]})),
        ("pivot.recommended", json!({"apply": 0})),
        ("table.summarizePivot", json!({"rows": ["Name"], "values": ["Count"]})),
    ]
}

/// Three sheets, one of them hidden; the first, in view, has figures, a table and a scenario.
fn workbook(protected: bool) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    for (command, params) in [
        ("range.setValues", json!({"range": "A1:B3", "values": [["Item", "Units"], ["a", 1], ["b", 2]]})),
        ("range.setValues", json!({"range": "E1:F3", "values": [["Name", "Count"], ["c", 3], ["d", 4]]})),
        ("table.insert", json!({"range": "E1:F3"})),
        ("data.scenarioAdd", json!({"name": "Best", "changing": "B2", "values": [5]})),
        ("sheet.insert", json!({"name": "Two"})),
        ("sheet.insert", json!({"name": "Hidden"})),
        ("sheet.hide", json!({"sheet": "Hidden"})),
        ("sheet.activate", json!({"sheet": "Sheet1"})),
    ] {
        s.execute(command, params).unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    if protected {
        s.execute("workbook.protect", json!({"protectedStructure": true})).unwrap();
    }
    s
}

/// `pivot.recommended` and `table.summarizePivot` work on what is selected.
fn select_for(s: &mut Session, command: &str) {
    let range = if command == "table.summarizePivot" { "E1" } else { "A1" };
    s.execute("select.set", json!({"range": range})).unwrap();
}

fn sheets(s: &Session) -> Vec<(String, String)> {
    s.doc().unwrap().wb.sheets.iter().map(|sheet| (sheet.name.clone(), format!("{:?}", sheet.visibility))).collect()
}

#[test]
fn a_protected_workbook_keeps_its_sheets_as_they_are() {
    for (command, params) in commands() {
        let mut open = workbook(false);
        select_for(&mut open, command);
        let was = sheets(&open);
        open.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
        assert_ne!(sheets(&open), was, "{command} {params} changes the sheets of a workbook that is open to it");

        let mut s = workbook(true);
        select_for(&mut s, command);
        let (before, steps) = (s.doc().unwrap().wb.clone(), s.doc().unwrap().undo.len());
        let refused = s.execute(command, params.clone()).map(|answer| answer.to_string());
        assert_eq!(refused.map_err(|e| e.to_string()), Err(PROTECTED.to_owned()), "{command} {params}");
        assert!(s.doc().unwrap().wb == before, "{command} {params} changed the workbook it was refused on");
        assert_eq!(s.doc().unwrap().undo.len(), steps, "{command} {params} left a step to undo");

        // Without the protection it goes through again.
        s.execute("workbook.protect", json!({"protectedStructure": false})).unwrap();
        s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}, no longer protected: {e}"));
        assert_eq!(sheets(&s), sheets(&open), "{command} {params}");
    }
}

/// The structure is which sheets there are, not what is on them.
#[test]
fn what_is_on_the_sheets_of_a_protected_workbook_is_changed_as_before() {
    for (command, params) in [
        ("cell.set", json!({"cell": "B2", "input": "7"})),
        ("sheet.tabColor", json!({"sheet": "Two", "color": {"rgb": "#FF0000"}})),
        ("sheet.activate", json!({"sheet": "Two"})),
        ("row.hide", json!({"rows": "2"})),
        ("data.scenarioShow", json!({"name": "Best"})),
        ("pivot.insert", json!({"source": "Sheet1!A1:B3", "rows": ["Item"], "values": ["Units"], "destination": "Sheet1!J1"})),
        // Nothing to change: the name it has.
        ("sheet.rename", json!({"sheet": "Two", "name": "Two"})),
    ] {
        let mut s = workbook(true);
        let was = sheets(&s);
        s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
        assert_eq!(sheets(&s), was, "{command} {params}");
    }
}
