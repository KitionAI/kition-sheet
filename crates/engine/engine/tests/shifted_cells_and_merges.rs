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

/// Numbers in B2:C3 without a header, over what `setup` puts under them.
fn headerless(setup: &[(&str, Json)]) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range": "B2", "values": [[1, 2], [3, 4]]})).unwrap();
    for (command, params) in setup {
        s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
    }
    s
}

/// The workbook without the ids its objects have in the KDM state, which an undo leaves to that.
fn bare(s: &Session) -> kition_sheet_model::Workbook {
    let mut wb = (*s.doc().unwrap().wb).clone();
    wb.identities = Default::default();
    for sheet in &mut wb.sheets {
        std::sync::Arc::make_mut(sheet).identities = Default::default();
    }
    wb
}

/// Turns B2:C3 into a table with a header of its own: `is` holds what the workbook is then, also undone and
/// done again, and undone it is the workbook that was.
fn tabled(mut s: Session, is: impl Fn(&mut Session, bool)) {
    let before = bare(&s);
    is(&mut s, false);
    let made = s.execute("table.insert", json!({"range": "B2:C3", "header": false, "name": "Sales", "columnPrefix": "Field"})).unwrap();
    assert_eq!(made["range"], "B2:C4");
    is(&mut s, true);
    s.execute("edit.undo", json!({})).unwrap();
    assert!(bare(&s) == before, "undone");
    is(&mut s, false);
    s.execute("edit.redo", json!({})).unwrap();
    is(&mut s, true);
}

fn shown(s: &Session, cell: &str) -> String {
    s.doc().unwrap().wb.sheets[0].value(kition_sheet_core::CellRef::parse(cell).unwrap()).display()
}

fn formula(s: &Session, sheet: usize, cell: &str) -> String {
    let cell = kition_sheet_core::CellRef::parse(cell).unwrap();
    s.doc().unwrap().wb.sheets[sheet].cell(cell).and_then(|cell| cell.formula.as_ref()).map(|formula| formula.text.clone()).unwrap()
}

// A table made of cells without a header gets a header row, which goes in as `cell.insert` puts cells in: all that
// is under the cells moves down with its cells (`regressions/issue-table-without-header`).

#[test]
fn a_table_without_a_header_moves_the_merged_cells_under_it() {
    let s = headerless(&[
        ("cell.set", json!({"cell": "B6", "input": "Total"})),
        ("cell.merge", json!({"range": "B6:C7"})),
        ("cell.merge", json!({"range": "E6:F7"})),
    ]);
    tabled(s, |s, moved| {
        assert_eq!(merges(s), [if moved { "B7:C8" } else { "B6:C7" }, "E6:F7"]);
        assert_eq!(shown(s, if moved { "B7" } else { "B6" }), "Total");
    });
}

#[test]
fn a_table_without_a_header_moves_the_comments_of_its_cells_and_under_it() {
    let s = headerless(&[
        ("comment.addNote", json!({"cell": "C2", "body": "in the table"})),
        ("comment.add", json!({"cell": "B6", "body": "under it", "author": "Ann"})),
        ("comment.addNote", json!({"cell": "E6", "body": "beside"})),
    ]);
    tabled(s, |s, moved| {
        let on: Vec<(String, String)> = s.doc().unwrap().wb.sheets[0].comments.iter().map(|(at, c)| (at.a1(), c.text.clone())).collect();
        let at = if moved { ["C3", "B7"] } else { ["C2", "B6"] };
        for (cell, body) in [(at[0], "in the table"), (at[1], "under it"), ("E6", "beside")] {
            assert!(on.contains(&(cell.into(), body.into())), "{body} on {cell}: {on:?}");
        }
        assert_eq!(on.len(), 3, "{on:?}");
    });
}

#[test]
fn a_table_without_a_header_moves_the_links_under_it_and_those_that_go_there() {
    let s = headerless(&[
        ("link.insert", json!({"cell": "C6", "target": "https://example.org/guide", "text": "Guide"})),
        ("link.insert", json!({"cell": "E1", "target": "Sheet1!C6", "text": "To the guide"})),
    ]);
    tabled(s, |s, moved| {
        let links = &s.doc().unwrap().wb.sheets[0].hyperlinks;
        let on: Vec<(String, String)> = links.iter().map(|(at, link)| (at.a1(), link.target.clone())).collect();
        let at = if moved { "C7" } else { "C6" };
        assert!(on.contains(&(at.into(), "https://example.org/guide".into())), "{on:?}");
        assert!(on.contains(&("E1".into(), format!("Sheet1!{at}"))), "{on:?}");
        assert_eq!(on.len(), 2, "{on:?}");
    });
}

#[test]
fn a_table_without_a_header_moves_the_table_under_it() {
    let s = headerless(&[
        ("range.setValues", json!({"range": "B6", "values": [["Item", "Cost"], ["Tea", 5], ["Jam", 6]]})),
        ("table.insert", json!({"range": "B6:C8", "header": true, "name": "Costs"})),
        ("cell.set", json!({"cell": "E1", "input": "=SUM(Costs[Cost])"})),
    ]);
    tabled(s, |s, moved| {
        let costs = s.doc().unwrap().wb.sheets[0].tables.iter().find(|t| t.name == "Costs").unwrap().clone();
        assert_eq!(costs.range.a1(), if moved { "B7:C9" } else { "B6:C8" });
        assert_eq!(costs.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Item", "Cost"]);
        assert_eq!(shown(s, if moved { "C7" } else { "C6" }), "Cost", "the header stands over its column");
        assert_eq!(shown(s, "E1"), "11");
    });
}

#[test]
fn a_table_without_a_header_keeps_what_formulas_read() {
    let s = headerless(&[
        ("range.setValues", json!({"range": "B6", "values": [[10, 20]]})),
        ("cell.set", json!({"cell": "E1", "input": "=SUM(B2:C3)"})),
        ("cell.set", json!({"cell": "E2", "input": "=B6+$C$6"})),
        ("cell.set", json!({"cell": "C8", "input": "=C6*2"})),
        ("name.define", json!({"name": "Costs", "refersTo": "=Sheet1!$B$6:$C$6"})),
        ("cell.set", json!({"cell": "E3", "input": "=SUM(Costs)"})),
        ("sheet.insert", json!({"name": "Summary"})),
        ("cell.set", json!({"cell": "A1", "input": "=Sheet1!B6"})),
        ("sheet.activate", json!({"sheet": "Sheet1"})),
    ]);
    tabled(s, |s, moved| {
        let texts = [formula(s, 0, "E1"), formula(s, 0, "E2"), formula(s, 0, if moved { "C9" } else { "C8" }), formula(s, 1, "A1")];
        assert_eq!(texts, if moved { ["SUM(B3:C4)", "B7+$C$7", "C7*2", "Sheet1!B7"] } else { ["SUM(B2:C3)", "B6+$C$6", "C6*2", "Sheet1!B6"] });
        assert_eq!(["E1", "E2", "E3", if moved { "C9" } else { "C8" }].map(|cell| shown(s, cell)), ["10", "30", "30", "40"]);
    });
}

#[test]
fn a_table_without_a_header_moves_the_rules_under_it() {
    let s = headerless(&[
        ("data.validation", json!({"range": "B6:C7", "kind": "list", "value": "1,2,3"})),
        ("conditionalFormat.apply", json!({"range": "B6:C7", "rule": {"kind": "dataBar", "color": {"rgb": "#638EC6"}}})),
    ]);
    tabled(s, |s, moved| {
        let sheet = &s.doc().unwrap().wb.sheets[0];
        let on = |ranges: &[kition_sheet_core::RangeRef]| ranges.iter().map(|r| r.a1()).collect::<Vec<_>>();
        let cells = [if moved { "B7:C8" } else { "B6:C7" }];
        assert_eq!(
            (on(&sheet.validations[0].ranges), on(&sheet.cond_formats[0].ranges)),
            (cells.map(str::to_owned).into(), cells.map(str::to_owned).into())
        );
    });
}

/// Where a part of something would move, or go off the sheet, no table is made.
#[test]
fn a_table_without_a_header_tears_nothing_apart() {
    let costs = json!({"range": "C6", "values": [["Item", "Cost"], ["Tea", 5]]});
    let wider: [(&[(&str, Json)], &str); 3] = [
        (&[("cell.merge", json!({"range": "C6:D7"}))], "Only a part of the merged cells C6:D7 would move."),
        (
            &[("range.setValues", costs), ("table.insert", json!({"range": "C6:D7", "header": true, "name": "Costs"}))],
            "Only a part of the header of the table Costs would move.",
        ),
        (&[("cell.set", json!({"cell": "C1048576", "input": "last"}))], "cannot shift nonblank cells off of the worksheet"),
    ];
    for (setup, why) in wider {
        let mut s = headerless(setup);
        let (before, steps) = (s.doc().unwrap().wb.clone(), s.doc().unwrap().undo.len());
        let refused = s.execute("table.insert", json!({"range": "B2:C3", "header": false})).unwrap_err().to_string();
        assert!(refused.contains(why), "{refused}");
        assert!(s.doc().unwrap().wb == before && s.doc().unwrap().undo.len() == steps, "{why}");
        // With a header of its own nothing moves.
        s.execute("table.insert", json!({"range": "B2:C3", "header": true})).unwrap();
    }
    // The last rows of the sheet have no room for a header, filled or not.
    for last in [json!([[1], [2]]), json!([[1], [null]])] {
        let mut s = headerless(&[("range.setValues", json!({"range": "E1048575", "values": last}))]);
        let before = s.doc().unwrap().wb.clone();
        let refused = s.execute("table.insert", json!({"range": "E1048575:E1048576", "header": false})).unwrap_err().to_string();
        assert!(refused.contains("cannot shift nonblank cells off of the worksheet"), "{refused}");
        assert!(s.doc().unwrap().wb == before);
    }
}

/// What was cut or copied is not where it was, as after `cell.insert`.
#[test]
fn a_table_without_a_header_ends_copying() {
    let mut s = headerless(&[("cell.set", json!({"cell": "B6", "input": "x"})), ("edit.copy", json!({"range": "B6"}))]);
    s.execute("table.insert", json!({"range": "B2:C3", "header": false})).unwrap();
    assert!(s.clipboard.is_none());
}
