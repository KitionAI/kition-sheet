//! A PivotTable's place follows its report when rows, columns or cells are inserted, deleted or
//! moved, so deleting or refreshing it touches the report alone; a change that would split the
//! report is refused.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// Sales by region on `Data`, and its report on `Report` at C4 (C4:D7), with notes round it.
fn report() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.rename", json!({"name": "Data"}));
    let rows = json!([["Region", "Sales"], ["North", 1], ["South", 2], ["North", 3]]);
    run(&mut s, "range.setValues", json!({"range": "A1", "values": rows}));
    run(&mut s, "sheet.insert", json!({"name": "Report"}));
    run(&mut s, "pivot.insert", json!({"source": "Data!A1:B4", "destination": "Report!C4", "rows": ["Region"], "values": ["Sales"]}));
    for (cell, text) in [("C1", "above"), ("A4", "left"), ("F4", "right"), ("C9", "below")] {
        run(&mut s, "cell.set", json!({"cell": cell, "input": text}));
    }
    assert_eq!(place(&s), Some(("C4".to_owned(), "C4:D7".to_owned())));
    s
}

fn place(s: &Session) -> Option<(String, String)> {
    let pivot = s.doc().unwrap().wb.active().unwrap().pivots.first()?;
    Some((pivot.anchor.a1(), pivot.last_range.unwrap().a1()))
}

fn texts(s: &Session) -> Vec<(String, String)> {
    let sh = s.doc().unwrap().wb.active().unwrap();
    sh.cells.iter().filter(|(_, c)| !c.value.is_empty()).map(|(at, c)| (at.a1(), c.value.display())).collect()
}

fn text(s: &Session, cell: &str) -> String {
    s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(cell).unwrap()).display()
}

#[test]
fn the_place_follows_the_report_and_only_the_report_is_cleared() {
    for (command, params, to) in [
        ("row.delete", json!({"rows": "2:3"}), "C2:D5"),
        ("row.insert", json!({"rows": "1:2"}), "C6:D9"),
        ("row.insert", json!({"rows": "4:4"}), "C5:D8"),
        ("column.delete", json!({"cols": "B:B"}), "B4:C7"),
        ("column.insert", json!({"cols": "A:B"}), "E4:F7"),
        ("row.delete", json!({"rows": "8:8"}), "C4:D7"),
        ("column.insert", json!({"cols": "E:E"}), "C4:D7"),
        ("cell.insert", json!({"range": "B2:E2", "shift": "down"}), "C5:D8"),
        ("cell.delete", json!({"range": "A3:B8", "shift": "left"}), "A4:B7"),
        ("cell.insert", json!({"range": "E4:E7", "shift": "right"}), "C4:D7"),
        ("cell.insert", json!({"range": "F1:G1", "shift": "down"}), "C4:D7"),
        ("edit.moveCells", json!({"from": "B3:E8", "to": "G11"}), "H12:I15"),
        ("edit.moveCells", json!({"from": "4:7", "to": "A20"}), "C20:D23"),
        ("edit.moveCells", json!({"from": "C1", "to": "C2"}), "C4:D7"),
    ] {
        let mut s = report();
        run(&mut s, command, params.clone());
        let at = to.split(':').next().unwrap().to_owned();
        assert_eq!(place(&s), Some((at, to.to_owned())), "{command} {params}");
        // Refreshed, the report is written over itself.
        let before = texts(&s);
        run(&mut s, "pivot.refresh", json!({"pivot": 1}));
        assert_eq!(texts(&s), before, "{command} {params}");
        // Deleted, nothing but the report goes.
        let mut others: Vec<String> =
            before.iter().map(|(_, t)| t.clone()).filter(|t| ["above", "left", "right", "below"].contains(&t.as_str())).collect();
        others.sort();
        run(&mut s, "pivot.delete", json!({"pivot": 1}));
        let mut left: Vec<String> = texts(&s).into_iter().map(|(_, t)| t).collect();
        left.sort();
        assert_eq!(left, others, "{command} {params}");
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(place(&s), Some(("C4".to_owned(), "C4:D7".to_owned())), "{command} {params}");
    }
}

#[test]
fn deleting_every_row_or_column_of_the_report_deletes_the_pivot() {
    for (command, params) in
        [("row.delete", json!({"rows": "3:7"})), ("column.delete", json!({"cols": "C:D"})), ("cell.delete", json!({"range": "C4:D7", "shift": "up"}))]
    {
        let mut s = report();
        run(&mut s, command, params.clone());
        assert_eq!(place(&s), None, "{command} {params}");
        assert!(texts(&s).iter().all(|(_, t)| !t.contains("North")), "{command} {params}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!((place(&s), text(&s, "C5")), (Some(("C4".to_owned(), "C4:D7".to_owned())), "North".to_owned()));
    }
}

#[test]
fn a_change_that_splits_the_report_is_refused() {
    for (command, params) in [
        ("row.insert", json!({"rows": "5:5"})),
        ("row.delete", json!({"rows": "7:9"})),
        ("row.delete", json!({"rows": "2:4"})),
        ("row.delete", json!({"rows": "5:5"})),
        ("column.insert", json!({"cols": "D:D"})),
        ("column.delete", json!({"cols": "A:C"})),
        ("cell.insert", json!({"range": "C2:C2", "shift": "down"})),
        ("cell.insert", json!({"range": "A5:A5", "shift": "right"})),
        ("cell.delete", json!({"range": "D1:F1", "shift": "up"})),
        ("cell.delete", json!({"range": "C6:D9", "shift": "up"})),
        ("edit.moveCells", json!({"from": "C4:D5", "to": "H1"})),
    ] {
        let mut s = report();
        let before = texts(&s);
        let error = s.execute(command, params.clone()).err().unwrap_or_else(|| panic!("{command} {params} ran")).to_string();
        assert!(error.contains("PivotTable report"), "{command} {params}: {error}");
        assert_eq!((texts(&s), place(&s)), (before, Some(("C4".to_owned(), "C4:D7".to_owned()))), "{command} {params}");
        assert_eq!(s.doc().unwrap().wb.active().unwrap().value(CellRef::parse("D7").unwrap()), Value::Number(6.0));
    }
}
