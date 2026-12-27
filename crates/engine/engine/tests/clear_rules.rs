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

/// The limits of a scale, a bar and of icons are formulas as others are: they name the cells they did
/// after rows and columns went in or out, by the new name of their sheet too, and an undo takes it back.
#[test]
fn limits_that_are_formulas_follow_their_cells() {
    let at = |formula: &str| json!({ "kind": "formula", "value": formula });
    for (rule, limits) in [
        (
            json!({ "kind": "colorScale", "stops": [{ "threshold": at("=$E$2"), "color": { "rgb": "#FF0000" } }, { "threshold": at("=Limits!$A$2"), "color": { "rgb": "#00FF00" } }] }),
            2,
        ),
        (json!({ "kind": "dataBar", "min": at("=$E$2"), "max": at("=Limits!$A$2") }), 2),
        (
            json!({ "kind": "iconSet", "set": "3TrafficLights1", "thresholds": [{ "kind": "percent", "value": 0 }, at("=$E$2"), at("=Limits!$A$2")] }),
            2,
        ),
    ] {
        let mut s = sheet();
        run(&mut s, "sheet.insert", json!({ "name": "Limits" }));
        run(&mut s, "sheet.activate", json!({ "sheet": "Sheet1" }));
        run(&mut s, "conditionalFormat.apply", json!({ "range": "A1:A12", "rule": rule }));
        let read = |s: &Session| -> Vec<String> {
            use kition_sheet_model::{CfRule, CfValueKind};
            let all: Vec<&CfValueKind> = match &s.doc().unwrap().wb.sheets[0].cond_formats[0].rule {
                CfRule::ColorScale { stops } => stops.iter().map(|(limit, _)| limit).collect(),
                CfRule::DataBar { min, max, .. } => vec![min, max],
                CfRule::IconSet { thresholds, .. } => thresholds.iter().collect(),
                other => panic!("{other:?}"),
            };
            all.into_iter().filter_map(|limit| if let CfValueKind::Formula(formula) = limit { Some(formula.clone()) } else { None }).collect()
        };
        assert_eq!((read(&s).len(), read(&s)), (limits, vec!["$E$2".to_owned(), "Limits!$A$2".to_owned()]), "{rule}");
        for (command, params, own, other) in [
            ("row.insert", json!({ "rows": "1:2" }), "$E$4", "Limits!$A$2"),
            ("column.delete", json!({ "cols": "B:C" }), "$C$4", "Limits!$A$2"),
            ("row.insert", json!({ "sheet": "Limits", "rows": "1:1" }), "$C$4", "Limits!$A$3"),
            ("sheet.rename", json!({ "sheet": "Limits", "name": "Marks" }), "$C$4", "Marks!$A$3"),
        ] {
            let before = read(&s);
            run(&mut s, command, params.clone());
            assert_eq!(read(&s), [own, other], "{rule}: {command} {params}");
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(read(&s), before, "{rule}: {command} undone");
            run(&mut s, "edit.redo", json!({}));
        }
    }
}

/// The row goes in which the cell stands that a rule reads for its first cell: the others go on reading
/// what they did.
#[test]
fn a_rule_goes_on_reading_where_rows_went() {
    for (range, formula, command, params, before, after) in [
        // For B3, now the first cell, the cell above and to the left went.
        ("B2:B5", "A1=3", "row.delete", json!({ "rows": "2:2" }), vec!["B4"], vec!["B3"]),
        // The first cell stays, and what it reads goes.
        ("B2:B5", "AND(A1>2,A3<7)", "row.delete", json!({ "rows": "3:3" }), vec!["B4", "B5"], vec!["B4"]),
        ("B2:B9", "SUM(A1:A1,A4:A4)=13", "row.delete", json!({ "rows": "1:4" }), vec!["B6"], vec!["B2"]),
        ("B2:B9", "$A1=6", "cell.delete", json!({ "range": "A2:B2", "shift": "up" }), vec!["B7"], vec!["B6"]),
        // Another area of it has cells that read theirs.
        ("B2,B7:B8", "A1=7", "row.delete", json!({ "rows": "1:1" }), vec!["B8"], vec!["B7"]),
    ] {
        let mut s = sheet();
        let rule = json!({ "kind": "expression", "formula": formula, "style": { "font": { "bold": true } } });
        run(&mut s, "conditionalFormat.apply", json!({ "range": range, "rule": rule }));
        let what = format!("{range} {formula}: {command} {params}");
        assert_eq!(bold(&s), before, "{what}, before");
        run(&mut s, command, params);
        assert_eq!(bold(&s), after, "{what}");
        let kept = format!("{:?}", s.doc().unwrap().wb.sheets[0].cond_formats);
        assert!(!kept.contains("#REF!"), "{what}: {kept}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(bold(&s), before, "{what}, undone");
    }
}

/// Cells put in or deleted move those below or beside them in their own columns or rows only: a rule and a
/// validation go with the cells that move, and stay on those that do not.
#[test]
fn a_rule_is_split_where_only_some_of_its_cells_move() {
    for (command, params, ranges) in [
        ("cell.delete", json!({ "range": "B3:B4", "shift": "up" }), "A1:A6 C1:C6 B1:B4"),
        ("cell.delete", json!({ "range": "A1", "shift": "up" }), "A1:A5 B1:C6"),
        ("cell.delete", json!({ "range": "B1:B9", "shift": "up" }), "A1:A6 C1:C6"),
        ("cell.delete", json!({ "range": "B2", "shift": "left" }), "A1:C1 A3:C6 A2:B2"),
        ("cell.insert", json!({ "range": "B3:B4", "shift": "down" }), "A1:A6 C1:C6 B1:B8"),
        ("cell.insert", json!({ "range": "B1", "shift": "right" }), "A1:D1 A2:C6"),
        // None of its cells move, or all of them do.
        ("cell.delete", json!({ "range": "B8", "shift": "up" }), "A1:C6"),
        ("cell.insert", json!({ "range": "E2", "shift": "right" }), "A1:C6"),
        ("cell.delete", json!({ "range": "A1:C2", "shift": "up" }), "A1:C4"),
    ] {
        let mut s = sheet();
        let rule = json!({ "kind": "expression", "formula": "LEN(A1)>0", "style": { "font": { "bold": true } } });
        run(&mut s, "conditionalFormat.apply", json!({ "range": "A1:C6", "rule": rule }));
        run(&mut s, "data.validation", json!({ "range": "A1:C6", "kind": "custom", "value": "=LEN(A1)<9" }));
        let on = |s: &Session| {
            let sheet = &s.doc().unwrap().wb.sheets[0];
            let text = |ranges: &[RangeRef]| ranges.iter().map(RangeRef::a1).collect::<Vec<_>>().join(" ");
            assert_eq!((sheet.cond_formats.len(), sheet.validations.len()), (1, 1), "{command} {params}");
            assert_eq!(sheet.validations[0].f1, "LEN(A1)<9", "{command} {params}");
            (text(&sheet.cond_formats[0].ranges), text(&sheet.validations[0].ranges))
        };
        run(&mut s, command, params.clone());
        assert_eq!(on(&s), (ranges.to_owned(), ranges.to_owned()), "{command} {params}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(on(&s), ("A1:C6".to_owned(), "A1:C6".to_owned()), "{command} {params}, undone");
    }
}
