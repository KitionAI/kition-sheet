//! A rule's formula is written for the first cell of its ranges, and each other cell reads it shifted;
//! also after the first cell went, or lost the rule.

use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_engine::cmd::data::list_items;
use kition_sheet_engine::{DocState, Session};
use kition_sheet_model::{Cell, CfOperator, Validation, ValidationKind, Workbook};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// Column A counts from 1 in `A1:A12`, and `D1:F12` holds three words of each row.
fn sheet() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let rows: Vec<Json> = (1..=12).map(|row| json!([row, null, null, format!("a{row}"), format!("b{row}"), format!("c{row}")])).collect();
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": rows }));
    s
}

fn takes(s: &mut Session, cell: &str, input: &str) -> bool {
    run(s, "data.validate", json!({ "cell": cell, "input": input }))["ok"] == json!(true)
}

/// The ranges and the first formula of the only validation.
fn rule(s: &Session) -> (String, String) {
    let rules = &s.doc().unwrap().wb.sheets[0].validations;
    assert_eq!(rules.len(), 1);
    (rules[0].ranges.iter().map(RangeRef::a1).collect::<Vec<_>>().join(","), rules[0].f1.clone())
}

#[test]
fn each_cell_is_checked_with_its_own_row() {
    for rule in [
        json!({ "kind": "custom", "value": "=B2=A2" }),
        json!({ "kind": "whole", "operator": "equal", "value": "=A2" }),
        json!({ "kind": "decimal", "operator": "between", "value": "=A2-0.5", "secondValue": "=$A2+0.5" }),
    ] {
        let mut s = sheet();
        let mut params = rule.clone();
        params["range"] = json!("B2:B9");
        run(&mut s, "data.validation", params);
        for row in 2..=9 {
            let cell = format!("B{row}");
            // A custom formula reads the cell itself, which holds the value by then.
            let mut ok = |input: String| {
                if rule["kind"] == "custom" {
                    run(&mut s, "cell.set", json!({ "cell": cell, "input": input }));
                }
                takes(&mut s, &cell, &input)
            };
            assert!(ok(row.to_string()), "{rule} {cell}");
            assert!(!ok((row + 1).to_string()), "{rule} {cell}");
        }
    }
    // The texts are as long as the row's number says.
    let mut s = sheet();
    run(&mut s, "data.validation", json!({ "range": "B2:B9", "kind": "textLength", "operator": "lessThanOrEqual", "value": "=A2" }));
    assert!(takes(&mut s, "B5", "12345") && !takes(&mut s, "B4", "12345"));
}

#[test]
fn a_list_offers_each_cell_the_words_of_its_row() {
    let mut s = sheet();
    run(&mut s, "data.validation", json!({ "range": "B2:B4,B8:B9", "kind": "list", "value": "=$D2:$F2" }));
    let offered = |s: &Session, cell: &str| {
        let wb = &s.doc().unwrap().wb;
        list_items(wb, 0, &wb.sheets[0].validations[0], CellRef::parse(cell).unwrap())
    };
    assert_eq!(offered(&s, "B2"), ["a2", "b2", "c2"]);
    assert_eq!(offered(&s, "B4"), ["a4", "b4", "c4"]);
    assert_eq!(offered(&s, "B9"), ["a9", "b9", "c9"]);
    assert!(takes(&mut s, "B8", "b8") && !takes(&mut s, "B8", "b2"));
    // Cells that the formula names with `$` are the same for all.
    run(&mut s, "data.validation", json!({ "range": "B2:B9", "kind": "list", "value": "=$D$1:$F$1" }));
    assert_eq!(offered(&s, "B7"), ["a1", "b1", "c1"]);
    // Typed entries are no formula.
    run(&mut s, "data.validation", json!({ "range": "B2:B9", "kind": "list", "value": "\"A1,A2\"" }));
    assert_eq!(offered(&s, "B7"), ["A1", "A2"]);
}

#[test]
fn a_rule_stays_right_when_its_first_cell_goes() {
    // What changes, then the rule's cells and its formula, and a cell with the number beside it.
    for (command, params, cells, formula, cell, beside) in [
        ("row.delete", json!({ "rows": "2:2" }), "B2:B8", "A2", "B2", "3"),
        ("row.delete", json!({ "rows": "1:3" }), "B1:B6", "A1", "B2", "5"),
        ("row.delete", json!({ "rows": "5:6" }), "B2:B7", "A2", "B5", "7"),
        ("cell.delete", json!({ "range": "A2:B3", "shift": "up" }), "B2:B7", "A2", "B2", "4"),
        ("data.validation", json!({ "range": "B2:B4", "clear": true }), "B5:B9", "A5", "B6", "6"),
        ("data.validation", json!({ "range": "B4", "clear": true }), "B2:B3,B5:B9", "A2", "B7", "7"),
        ("row.insert", json!({ "rows": "2:3" }), "B4:B11", "A4", "B4", "2"),
    ] {
        let mut s = sheet();
        run(&mut s, "data.validation", json!({ "range": "B2:B9", "kind": "whole", "operator": "equal", "value": "=A2" }));
        run(&mut s, command, params.clone());
        assert_eq!(rule(&s), (cells.to_string(), formula.to_string()), "{command} {params}");
        assert!(takes(&mut s, cell, beside), "{command} {params}");
        assert!(!takes(&mut s, cell, "100"), "{command} {params}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(rule(&s), ("B2:B9".to_string(), "A2".to_string()), "{command} {params} undone");
    }
}

/// Columns, a second bound, a first area that goes as a whole, and a first cell in whose place comes one
/// from outside the range.
#[test]
fn a_rule_over_columns_and_areas_stays_right() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": [[1, 2, 3, 4, 5, 6]] }));
    let between = |range: &str, first: &str| json!({ "range": range, "kind": "whole", "operator": "between", "value": format!("={first}"), "secondValue": format!("={first}+1") });
    run(&mut s, "data.validation", between("B2:E2", "B1"));
    run(&mut s, "column.delete", json!({ "cols": "B:C" }));
    let bounds = |s: &Session| {
        let rule = &s.doc().unwrap().wb.sheets[0].validations[0];
        (rule.ranges.iter().map(RangeRef::a1).collect::<Vec<_>>(), rule.f1.clone(), rule.f2.clone().unwrap())
    };
    assert_eq!(bounds(&s), (vec!["B2:C2".to_string()], "B1".to_string(), "B1+1".to_string()));
    assert!(takes(&mut s, "C2", "6") && !takes(&mut s, "C2", "4"));

    let mut s = sheet();
    run(&mut s, "data.validation", between("B2:B3,C6:C8", "A2"));
    run(&mut s, "row.delete", json!({ "rows": "2:3" }));
    assert_eq!(bounds(&s), (vec!["C4:C6".to_string()], "B4".to_string(), "B4+1".to_string()));

    let mut s = sheet();
    run(&mut s, "data.validation", json!({ "range": "A3:C3", "kind": "custom", "value": "=LEN(A3)<9" }));
    run(&mut s, "cell.delete", json!({ "range": "A3", "shift": "up" }));
    let (cells, formula) = rule(&s);
    assert_eq!((cells.as_str(), formula.as_str()), ("B3:C3", "LEN(B3)<9"));
}

/// The row goes in which the cell stands that the rule reads for its first cell, on its sheet and on
/// another one: the other cells go on reading theirs.
#[test]
fn a_rule_goes_on_reading_where_the_cell_of_its_first_one_went() {
    let mut s = sheet();
    run(&mut s, "data.validation", json!({ "range": "B2:B9", "kind": "whole", "operator": "equal", "value": "=A1" }));
    run(&mut s, "row.delete", json!({ "rows": "2:2" }));
    assert_eq!(rule(&s), ("B3:B8,B2".to_string(), "A2".to_string()));
    for (cell, above) in [("B2", "1"), ("B3", "3"), ("B8", "8")] {
        assert!(takes(&mut s, cell, above) && !takes(&mut s, cell, "100"), "{cell}");
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(rule(&s), ("B2:B9".to_string(), "A1".to_string()));

    let mut s = sheet();
    run(&mut s, "sheet.insert", json!({ "name": "Lists" }));
    let rows: Vec<Json> = (1..=12).map(|row| json!([row * 10])).collect();
    run(&mut s, "range.setValues", json!({ "range": "Lists!A1", "values": rows }));
    run(&mut s, "sheet.activate", json!({ "sheet": "Sheet1" }));
    run(&mut s, "data.validation", json!({ "range": "B2:B9", "kind": "whole", "operator": "equal", "value": "=Lists!A2" }));
    run(&mut s, "row.delete", json!({ "sheet": "Lists", "rows": "2:3" }));
    assert_eq!(rule(&s), ("B4:B9,B2:B3".to_string(), "Lists!A2".to_string()));
    assert!(takes(&mut s, "B4", "40") && takes(&mut s, "B9", "90") && !takes(&mut s, "B4", "20"));
}

#[test]
fn a_conditional_format_stays_right_when_its_first_cell_goes() {
    let mut s = sheet();
    let style = json!({ "font": { "bold": true } });
    for (range, rule) in [
        ("B2:B9", json!({ "kind": "expression", "formula": "$A2>4", "style": style })),
        ("C2:C9", json!({ "kind": "cellValue", "operator": "greaterThan", "value": "=$A2", "style": style })),
    ] {
        run(&mut s, "conditionalFormat.apply", json!({ "range": range, "rule": rule }));
    }
    run(&mut s, "range.fill", json!({ "range": "C2:C9", "input": "5" }));
    let bold = |s: &Session| {
        let wb = &s.doc().unwrap().wb;
        let mut rules = kition_sheet_engine::cf::CfCache::new();
        let mut look = |cell: &CellRef| rules.look(wb, 0, *cell).is_some_and(|look| look.style.is_some_and(|style| style.font.bold));
        RangeRef::parse("B1:C12").unwrap().iter().filter(|cell| look(cell)).map(|cell| cell.a1()).collect::<Vec<_>>()
    };
    assert_eq!(bold(&s), ["C2", "C3", "C4", "B5", "B6", "B7", "B8", "B9"]);
    run(&mut s, "row.delete", json!({ "rows": "2:3" }));
    assert_eq!(bold(&s), ["C2", "B3", "B4", "B5", "B6", "B7"]);
}

/// All validations of the first sheet: their cells and their first formula.
fn rules(s: &Session) -> Vec<(String, String)> {
    let rules = &s.doc().unwrap().wb.sheets[0].validations;
    rules.iter().map(|rule| (rule.ranges.iter().map(RangeRef::a1).collect::<Vec<_>>().join(","), rule.f1.clone())).collect()
}

fn told(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter().map(|(cells, formula)| ((*cells).to_string(), (*formula).to_string())).collect()
}

/// Cells go in or out in some columns: a cell that did not move reads what it did, and one that moved
/// goes on reading the cell that it read.
#[test]
fn a_rule_of_which_some_columns_move_reads_the_same_cells() {
    let filled = || {
        let mut s = sheet();
        let words: Vec<Json> = (1..=12).map(|row| json!([row, row * 10, row * 100])).collect();
        run(&mut s, "range.setValues", json!({ "range": "A1", "values": words }));
        s
    };
    let equal = |range: &str, value: &str| json!({ "range": range, "kind": "whole", "operator": "equal", "value": value });
    // The cell in the column beside is the one that still has what it reads.
    let mut s = filled();
    run(&mut s, "data.validation", equal("B2:C2", "=A2"));
    run(&mut s, "cell.delete", json!({ "range": "A2", "shift": "up" }));
    assert_eq!(rules(&s), told(&[("C2,B2", "B2")]));
    assert!(takes(&mut s, "C2", "20") && !takes(&mut s, "C2", "2"));

    for (range, value, command, params, after, reads) in [
        // B moves and C does not; both read column A, which does not.
        (
            "B2:C5",
            "=$A2",
            "cell.insert",
            json!({ "range": "B2", "shift": "down" }),
            told(&[("B3:B6", "$A2"), ("C2:C5", "$A2")]),
            [("B3", "2"), ("C2", "2"), ("C5", "5")],
        ),
        // Neither moves; what B reads does, and what C reads does not.
        (
            "B2:C5",
            "=A2",
            "cell.insert",
            json!({ "range": "A2", "shift": "down" }),
            told(&[("B2:B5", "A3"), ("C2:C5", "B2")]),
            [("B2", "2"), ("C2", "20"), ("C5", "50")],
        ),
        // The first cell of B loses what it reads: the next one says what B reads.
        (
            "B2:C5",
            "=A2",
            "cell.delete",
            json!({ "range": "A2", "shift": "up" }),
            told(&[("B3:B5,B2", "A2"), ("C2:C5", "B2")]),
            [("B3", "3"), ("C2", "20"), ("C5", "50")],
        ),
        // The same with rows.
        (
            "B2:C5",
            "=B$1",
            "cell.insert",
            json!({ "range": "B3", "shift": "right" }),
            told(&[("B2:C2", "B$1"), ("C3:D3", "B$1"), ("B4:C5", "B$1")]),
            [("C2", "100"), ("D3", "100"), ("B5", "10")],
        ),
        // Each reads its own cell, wherever this went.
        (
            "B2:C5",
            "=B2",
            "cell.insert",
            json!({ "range": "B2", "shift": "down" }),
            told(&[("B3:B6,C2:C5", "B3")]),
            [("B3", "20"), ("C2", "200"), ("C5", "500")],
        ),
    ] {
        let mut s = filled();
        run(&mut s, "data.validation", equal(range, value));
        let style = json!({ "font": { "bold": true } });
        run(&mut s, "conditionalFormat.apply", json!({ "range": range, "rule": { "kind": "expression", "formula": value, "style": style } }));
        run(&mut s, command, params.clone());
        assert_eq!(rules(&s), after, "{value} {command} {params}");
        let formats: Vec<_> = s.doc().unwrap().wb.sheets[0].cond_formats.iter().map(|rule| rule.ranges.clone()).collect();
        let cells: Vec<_> = s.doc().unwrap().wb.sheets[0].validations.iter().map(|rule| rule.ranges.clone()).collect();
        assert_eq!(formats, cells, "{value} {command} {params}");
        for (cell, number) in reads {
            assert!(takes(&mut s, cell, number) && !takes(&mut s, cell, "7"), "{value} {command} {params}: {cell}");
        }
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(rules(&s), told(&[(range, value.trim_start_matches('='))]), "{value} {command} {params}, undone");
    }

    // What the rule reads is on another sheet, and moves there.
    let mut s = filled();
    run(&mut s, "sheet.insert", json!({ "name": "Lists" }));
    let words: Vec<Json> = (1..=12).map(|row| json!([row * 3, row * 30])).collect();
    run(&mut s, "range.setValues", json!({ "range": "Lists!A1", "values": words }));
    run(&mut s, "sheet.activate", json!({ "sheet": "Sheet1" }));
    run(&mut s, "data.validation", equal("B2:C5", "=Lists!A2"));
    run(&mut s, "cell.insert", json!({ "range": "Lists!A2", "shift": "down" }));
    assert_eq!(rules(&s), told(&[("B2:B5", "Lists!A3"), ("C2:C5", "Lists!B2")]));
    assert!(takes(&mut s, "B2", "6") && takes(&mut s, "C2", "60") && takes(&mut s, "C5", "150"));
}

/// Of a rule in very many places, the last one is the only one that keeps what it reads.
#[test]
fn a_rule_in_many_places_is_written_for_the_one_that_reads_on() {
    let mut wb = Workbook::new();
    for row in 0..5 {
        wb.sheet_mut(0).unwrap().set_cell(CellRef::new(row, 0), Cell::value(Value::Number(f64::from(row) + 1.0)));
    }
    let places = std::iter::once(CellRef::new(1, 1)).chain((0..300).map(|n| CellRef::new(0, 3 + 2 * n))).chain([CellRef::new(3, 1)]);
    let ranges: Vec<RangeRef> = places.map(RangeRef::cell).collect();
    let equal = Validation { ranges, kind: ValidationKind::Whole, op: CfOperator::Equal, f1: "$A1".into(), ..Validation::default() };
    wb.sheet_mut(0).unwrap().validations.push(equal);
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Plan".into()));
    run(&mut s, "row.delete", json!({ "rows": "2:2" }));
    let after = rules(&s);
    assert_eq!((after.len(), after[0].1.as_str(), after[0].0.split(',').count()), (1, "$A2", 301));
    assert!(after[0].0.starts_with("B3,"), "{after:?}");
    assert!(takes(&mut s, "B3", "3") && !takes(&mut s, "B3", "2"));
}
