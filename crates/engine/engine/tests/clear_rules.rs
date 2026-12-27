//! Clearing the conditional formats of some cells takes these out of each rule, and the other cells
//! look as they did.

use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// The cells of `A1:C12` that a rule makes bold.
fn bold(s: &Session) -> Vec<String> {
    let wb = &s.doc().unwrap().wb;
    let mut rules = kition_sheet_engine::cf::CfCache::new();
    let cells = RangeRef::parse("A1:C12").unwrap();
    cells
        .iter()
        .filter(|cell| rules.look(wb, 0, *cell).is_some_and(|look| look.style.is_some_and(|style| style.font.bold)))
        .map(|cell| cell.a1())
        .collect()
}

fn sheet() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let rows: Vec<Json> = (1..=12).map(|row| json!([row, 13 - row, if row % 2 == 0 { "even" } else { "odd" }])).collect();
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": rows }));
    s
}

#[test]
fn a_rule_keeps_the_cells_that_are_not_cleared() {
    let style = json!({ "font": { "bold": true } });
    for rule in [
        json!({ "kind": "expression", "formula": "$C1=\"even\"", "style": style }),
        // Each cell is compared with the one in column B of its row.
        json!({ "kind": "cellValue", "operator": "greaterThan", "value": "=$B1", "style": style }),
        json!({ "kind": "cellValue", "operator": "between", "value": "=$B1-3", "secondValue": "=$B1+3", "style": style }),
    ] {
        for (clear, left) in [("A1", 1), ("A1:A4", 1), ("A6", 2), ("A12", 1), ("A5:B7", 2), ("A2,A9", 3)] {
            let mut s = sheet();
            run(&mut s, "conditionalFormat.apply", json!({ "range": "A1:A12", "rule": rule }));
            let before = bold(&s);
            assert!(before.len() > 2 && before.len() < 12, "{rule}: {before:?}");
            run(&mut s, "conditionalFormat.clearRules", json!({ "range": clear }));
            let gone: Vec<RangeRef> = clear.split(',').map(|range| RangeRef::parse(range).unwrap()).collect();
            let kept = |cell: &String| !gone.iter().any(|range| range.contains(CellRef::parse(cell).unwrap()));
            assert_eq!(bold(&s), before.iter().filter(|cell| kept(cell)).cloned().collect::<Vec<_>>(), "{rule} without {clear}");
            let rules = &s.doc().unwrap().wb.sheets[0].cond_formats;
            assert_eq!((rules.len(), rules[0].ranges.len()), (1, left), "{rule} without {clear}");
        }
    }
}

/// A rule may look at cells above its own, and the first cells of the sheet have none there: it is
/// written for a cell that has them, and the cells after it go on reading what they did.
#[test]
fn a_rule_that_looks_above_its_cells_still_finds_them() {
    for (range, formula, command, params, after) in [
        ("B3,B1,B4", "A2=3", "conditionalFormat.clearRules", json!({ "range": "B3" }), vec!["B4"]),
        ("B5:B9,C1:C9", "$A1>2", "conditionalFormat.clearRules", json!({ "range": "B5:B9" }), vec!["C7", "C8", "C9"]),
        ("B5:B9,C1:C9", "$A1>2", "column.delete", json!({ "cols": "B:B" }), vec!["B7", "B8", "B9"]),
    ] {
        let mut s = sheet();
        let rule = json!({ "kind": "expression", "formula": formula, "style": { "font": { "bold": true } } });
        run(&mut s, "conditionalFormat.apply", json!({ "range": range, "rule": rule }));
        run(&mut s, command, params.clone());
        assert_eq!(bold(&s), after, "{range} {formula}: {command} {params}");
    }
}

#[test]
fn a_rule_without_cells_goes_and_the_whole_sheet_can_be_cleared() {
    let mut s = sheet();
    let rule = json!({ "kind": "cellValue", "operator": "greaterThan", "value": 3, "style": { "font": { "bold": true } } });
    for range in ["A1:A12", "B1:B12"] {
        run(&mut s, "conditionalFormat.apply", json!({ "range": range, "rule": rule }));
    }
    run(&mut s, "conditionalFormat.clearRules", json!({ "range": "A1:A12" }));
    let ranges = |s: &Session| s.doc().unwrap().wb.sheets[0].cond_formats.iter().map(|cf| cf.ranges.clone()).collect::<Vec<_>>();
    assert_eq!(ranges(&s), [vec![RangeRef::parse("B1:B12").unwrap()]]);
    run(&mut s, "conditionalFormat.clearRules", json!({ "sheet": true }));
    assert!(ranges(&s).is_empty());
}
