//! Cells inserted or deleted beside merged ones and tables: a merged area and the header of a table move, grow
//! or shrink whole, and where only a part of one would move nothing is done
//! (`regressions/issue-cells-pushed-through-merges-and-tables`).

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn merged(ranges: &[&str]) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    for range in ranges {
        s.execute("cell.merge", json!({ "range": range })).unwrap();
    }
    s
}

fn merges(s: &Session) -> Vec<String> {
    let mut all: Vec<String> = s.doc().unwrap().wb.sheets[0].merges.iter().map(|m| m.a1()).collect();
    all.sort();
    all
}

#[test]
fn cells_that_would_move_a_part_of_a_merged_area_stay() {
    let part = [
        ("cell.insert", json!({"range": "B5:D8", "shift": "right"}), "D7:F10"),
        ("cell.insert", json!({"range": "D2", "shift": "down"}), "D7:F10"),
        ("cell.insert", json!({"range": "E8", "shift": "right"}), "D7:F10"),
        ("cell.insert", json!({"range": "E9:G9", "shift": "down"}), "D7:F10"),
        ("cell.delete", json!({"range": "A7:A9", "shift": "left"}), "B6:C8"),
        ("cell.delete", json!({"range": "E1:F3", "shift": "up"}), "D7:F10"),
        ("cell.delete", json!({"range": "C7", "shift": "up"}), "B6:C8"),
        ("cell.delete", json!({"range": "F10", "shift": "left"}), "D7:F10"),
        ("edit.moveCells", json!({"from": "H1:H2", "to": "E3", "insert": "down"}), "D7:F10"),
    ];
    for (command, params, split) in part {
        let mut s = merged(&["B6:C8", "D7:F10"]);
        s.execute("cell.set", json!({"cell": "H1", "input": "x"})).unwrap();
        let steps = s.doc().unwrap().undo.len();
        let refused = s.execute(command, params.clone()).unwrap_err().to_string();
        assert!(refused.contains(&format!("Only a part of the merged cells {split} would move.")), "{command} {params}: {refused}");
        assert_eq!(merges(&s), ["B6:C8", "D7:F10"], "{command} {params}");
        assert_eq!(s.doc().unwrap().undo.len(), steps, "{command} {params}");
    }
}

#[test]
fn a_merged_area_moves_grows_and_shrinks_whole() {
    let whole: [(&str, Json, &[&str]); 8] = [
        ("cell.insert", json!({"range": "A6:A10", "shift": "right"}), &["C6:D8", "E7:G10"]),
        ("cell.insert", json!({"range": "B1:C2", "shift": "down"}), &["B8:C10", "D7:F10"]),
        ("cell.insert", json!({"range": "D8:F8", "shift": "down"}), &["B6:C8", "D7:F11"]),
        ("cell.insert", json!({"range": "B9", "shift": "down"}), &["B6:C8", "D7:F10"]),
        ("cell.insert", json!({"range": "G7", "shift": "right"}), &["B6:C8", "D7:F10"]),
        ("cell.delete", json!({"range": "D1:F2", "shift": "up"}), &["B6:C8", "D5:F8"]),
        ("cell.delete", json!({"range": "A6:B10", "shift": "left"}), &["A6:A8", "B7:D10"]),
        ("cell.delete", json!({"range": "B6:C8", "shift": "up"}), &["D7:F10"]),
    ];
    for (command, params, after) in whole {
        let mut s = merged(&["B6:C8", "D7:F10"]);
        s.execute(command, params.clone()).unwrap();
        assert_eq!(merges(&s), after, "{command} {params}");
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(merges(&s), ["B6:C8", "D7:F10"], "{command} {params}, undone");
        s.execute("edit.redo", json!({})).unwrap();
        assert_eq!(merges(&s), after, "{command} {params}, done again");
    }
}

/// `n`, `m`, `k` above two rows of numbers, a table.
fn table() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    for (r, row) in [["n", "m", "k"], ["1", "2", "3"], ["4", "5", "6"]].iter().enumerate() {
        for (c, input) in row.iter().enumerate() {
            let cell = format!("{}{}", ["B", "C", "D"][c], r + 3);
            s.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
        }
    }
    s.execute("table.insert", json!({"range": "B3:D5", "header": true, "name": "Sales"})).unwrap();
    s
}

fn columns(s: &Session) -> (String, Vec<String>) {
    let t = &s.doc().unwrap().wb.sheets[0].tables[0];
    (t.range.a1(), t.columns.iter().map(|c| c.name.clone()).collect())
}

#[test]
fn a_table_keeps_its_header_whole() {
    for (command, range, shift) in [
        ("cell.insert", "C2", "down"),
        ("cell.insert", "C3", "down"),
        ("cell.insert", "A1:B1", "down"),
        ("cell.insert", "A3", "right"),
        ("cell.insert", "A2:A4", "right"),
        ("cell.delete", "C2", "up"),
        ("cell.delete", "C3", "up"),
        ("cell.delete", "D3", "left"),
    ] {
        let mut s = table();
        let refused = s.execute(command, json!({ "range": range, "shift": shift })).unwrap_err().to_string();
        assert!(refused.contains("Only a part of the header of the table Sales would move."), "{command} {range} {shift}: {refused}");
        assert_eq!(columns(&s), ("B3:D5".into(), vec!["n".into(), "m".into(), "k".into()]), "{command} {range} {shift}");
    }
    for (command, range, shift, lands) in [
        ("cell.insert", "B1:D1", "down", "B4:D6"),
        ("cell.insert", "A3:A5", "right", "C3:E5"),
        ("cell.insert", "B6", "down", "B3:D5"),
        ("cell.insert", "E4", "right", "B3:D5"),
        ("cell.insert", "B5:D5", "down", "B3:D6"),
        // Among the rows the values move, and the table stays.
        ("cell.insert", "C4", "down", "B3:D5"),
        ("cell.insert", "B5", "right", "B3:D5"),
        ("cell.delete", "C4", "up", "B3:D5"),
        ("cell.delete", "A1:E2", "up", "B1:D3"),
        ("cell.delete", "B4:D4", "up", "B3:D4"),
    ] {
        let mut s = table();
        s.execute(command, json!({ "range": range, "shift": shift })).unwrap();
        assert_eq!(columns(&s), (lands.into(), vec!["n".into(), "m".into(), "k".into()]), "{command} {range} {shift}");
    }
}

/// Cells put into a table through all its rows are a new column of it, and a column that goes takes what belongs
/// to it along: what the formulas name stays what it was.
#[test]
fn columns_of_a_table_come_and_go_with_their_cells() {
    for (command, range, shift, lands, now, k) in [
        ("cell.delete", "C3:C5", "left", "B3:C5", vec!["n", "k"], Some("9")),
        ("cell.delete", "B2:C6", "left", "B3:B5", vec!["k"], Some("9")),
        ("cell.delete", "D3:E5", "left", "B3:C5", vec!["n", "m"], None),
        ("cell.insert", "C3:C5", "right", "B3:E5", vec!["n", "Column2", "m", "k"], Some("9")),
        ("cell.insert", "B1:B9", "right", "C3:E5", vec!["n", "m", "k"], Some("9")),
    ] {
        let mut s = table();
        s.execute("cell.set", json!({"cell": "H11", "input": "=SUM(Sales[k])"})).unwrap();
        s.execute(command, json!({ "range": range, "shift": shift })).unwrap();
        assert_eq!(columns(&s), (lands.into(), now.iter().map(|name| name.to_string()).collect()), "{command} {range} {shift}");
        let shown = s.doc().unwrap().wb.sheets[0].value(kition_sheet_core::CellRef::parse("H11").unwrap()).display();
        assert_eq!(shown, k.unwrap_or("#REF!"), "{command} {range} {shift}");
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(columns(&s), ("B3:D5".into(), vec!["n".into(), "m".into(), "k".into()]), "{command} {range} {shift}, undone");
    }
}

#[test]
fn nothing_moves_into_a_table() {
    let mut s = table();
    s.execute("cell.merge", json!({"range": "E4:F4"})).unwrap();
    let refused = s.execute("cell.delete", json!({"range": "A4", "shift": "left"})).unwrap_err().to_string();
    assert!(refused.contains("The merged cells E4:F4 would move into the table Sales."), "{refused}");
    assert_eq!(merges(&s), ["E4:F4"]);
    // Right of it there is room.
    s.execute("cell.insert", json!({"range": "E4", "shift": "right"})).unwrap();
    assert_eq!(merges(&s), ["F4:G4"]);
    s.execute("cell.delete", json!({"range": "E4", "shift": "left"})).unwrap();
    assert_eq!(merges(&s), ["E4:F4"]);

    let mut s = table();
    for (cell, input) in [("F4", "a"), ("G4", "b"), ("F5", "1"), ("G5", "2")] {
        s.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
    }
    s.execute("table.insert", json!({"range": "F4:G5", "header": true, "name": "Costs"})).unwrap();
    let refused = s.execute("cell.delete", json!({"range": "B4:C5", "shift": "left"})).unwrap_err().to_string();
    assert!(refused.contains("The table Costs would move into the table Sales."), "{refused}");
    assert_eq!(s.doc().unwrap().wb.sheets[0].tables[1].range.a1(), "F4:G5");
}

/// What stands at the edge of the sheet is not pushed off it.
#[test]
fn nothing_is_pushed_off_the_sheet() {
    let off = "cannot shift nonblank cells off of the worksheet";
    for (merge, cell, range, shift) in
        [("XFD1:XFD2", "XFD1", "A1:A2", "right"), ("A1048576:B1048576", "A1048576", "A5:B5", "down"), ("XFC1:XFC2", "XFC1", "C1:D2", "right")]
    {
        let mut s = merged(&[merge]);
        let refused = s.execute("cell.insert", json!({ "range": range, "shift": shift })).unwrap_err().to_string();
        assert!(refused.contains(off), "{merge} {range}: {refused}");
        s.execute("cell.unmerge", json!({ "range": merge })).unwrap();
        // Blank cells have nothing to lose.
        s.execute("cell.insert", json!({ "range": range, "shift": shift })).unwrap();
        s.execute("edit.undo", json!({})).unwrap();
        s.execute("cell.set", json!({ "cell": cell, "input": "42" })).unwrap();
        let steps = s.doc().unwrap().undo.len();
        let refused = s.execute("cell.insert", json!({ "range": range, "shift": shift })).unwrap_err().to_string();
        assert!(refused.contains(off), "{cell} {range}: {refused}");
        assert_eq!(s.doc().unwrap().undo.len(), steps);
        assert_eq!(s.doc().unwrap().wb.sheets[0].value(kition_sheet_core::CellRef::parse(cell).unwrap()).display(), "42");
    }
}
