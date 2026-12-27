//! A call acts on the sheet its place names (`Data!B2:C9`, `Data!2:5`), whichever is in view, and a
//! call that names two sheets is refused. Every command that takes a place is here: a new one is
//! added to `calls`, or to `NOT_A_TARGET` with the reason.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use kition_sheet_engine::{DocState, Session, command_specs};
use kition_sheet_model::{Sheet, Workbook};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// What a call that names `Words` leaves.
enum Outcome {
    /// `Words` is changed.
    Changes,
    /// Neither sheet is; the answer holds this, which is only on `Words`.
    Answers(&'static str),
    /// A new sheet, in view, made of what `Words` holds.
    NewSheet(&'static str),
}
use Outcome::{Answers, Changes, NewSheet};

/// `Here`, in view, and `Words`, where `steps` were done.
fn book(steps: &[(&str, Json)]) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.rename", json!({ "name": "Here" }));
    let here = json!([["Region", "Sales", "Code"], ["Nord", 30, "z,9"], ["Ost", 10, "y,8"], ["Nord", 30, "z,9"], ["Sud", 20, "x,7"]]);
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": here }));
    run(&mut s, "sheet.insert", json!({ "name": "Words" }));
    let words = json!([["Region", "Sales", "Code"], ["South", 3, "b,1"], ["East", 1, "a,2"], ["South", 3, "b,1"], ["West", 2, "c,3"]]);
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": words }));
    for (command, params) in steps {
        run(&mut s, command, params.clone());
    }
    run(&mut s, "select.set", json!({ "range": "A1" }));
    run(&mut s, "sheet.activate", json!({ "sheet": "Here" }));
    s
}

type Call = (&'static str, Vec<(&'static str, Json)>, Json, Outcome);

fn calls() -> Vec<Call> {
    let filter = || ("data.filter", json!({ "range": "A1:C5" }));
    let filtered = || ("data.filterBy", json!({ "cell": "B1", "values": ["1"] }));
    let grouped = || ("data.group", json!({ "rows": "2:3" }));
    let table = || ("table.insert", json!({ "range": "A1:C5" }));
    let total = || ("cell.set", json!({ "cell": "E1", "input": "=SUM(B2:B5)" }));
    let thread = || ("comment.add", json!({ "cell": "A2", "body": "Which one?" }));
    let note = || ("comment.addNote", json!({ "cell": "A2", "body": "Which one?" }));
    let rule = json!({ "kind": "expression", "formula": "B2>0", "style": { "font": { "bold": true } } });
    let ruled = ("conditionalFormat.apply", json!({ "range": "B2:B5", "rule": rule.clone() }));
    let chart = json!({ "kind": "column" });
    let red = json!({ "rgb": "#C00000" });
    let mut calls: Vec<Call> = vec![
        ("data.sortAscending", vec![], json!({ "range": "Words!A1:C5", "column": "B" }), Changes),
        ("data.sortDescending", vec![], json!({ "range": "Words!A1:C5", "column": "A" }), Changes),
        ("data.sort", vec![], json!({ "range": "Words!A1:C5", "keys": [{ "column": "B" }] }), Changes),
        ("data.filter", vec![], json!({ "range": "Words!A1:C5" }), Changes),
        ("data.filterBy", vec![filter()], json!({ "cell": "Words!B1", "values": ["1"] }), Changes),
        ("data.clearFilter", vec![filter(), filtered()], json!({ "cell": "Words!B1" }), Changes),
        ("data.filterValues", vec![filter()], json!({ "cell": "Words!A1" }), Answers("West")),
        ("data.removeDuplicates", vec![], json!({ "range": "Words!A1:C5" }), Changes),
        ("data.textToColumns", vec![], json!({ "range": "Words!C2:C5", "delimiters": [","] }), Changes),
        ("data.validation", vec![], json!({ "range": "Words!B2:B5", "kind": "list", "value": "1,2,3" }), Changes),
        (
            "data.validate",
            vec![("data.validation", json!({ "range": "B2:B5", "kind": "list", "value": "1,2,3" }))],
            json!({ "cell": "Words!B2", "input": "9" }),
            Answers("\"ok\":false"),
        ),
        ("data.group", vec![], json!({ "rows": "Words!2:3" }), Changes),
        ("data.group", vec![], json!({ "cols": "Words!B" }), Changes),
        ("data.ungroup", vec![grouped()], json!({ "rows": "Words!2:3" }), Changes),
        ("data.hideDetail", vec![grouped()], json!({ "rows": "Words!2:3" }), Changes),
        ("data.showDetail", vec![grouped(), ("data.hideDetail", json!({ "rows": "2:3" }))], json!({ "rows": "Words!2:3" }), Changes),
        ("data.subtotal", vec![], json!({ "range": "Words!A1:C5", "groupBy": "A", "columns": ["B"] }), Changes),
        ("data.fromTableRange", vec![], json!({ "range": "Words!A1:C5" }), NewSheet("West")),
        ("drawing.insert", vec![], json!({ "kind": "chart", "range": "Words!A1:B5", "chart": chart }), Changes),
        ("chart.insert", vec![], json!({ "kind": "column", "range": "Words!A1:B5" }), Changes),
        ("chart.recommended", vec![], json!({ "range": "Words!A1:B5" }), Changes),
        ("cell.set", vec![], json!({ "cell": "Words!A2", "input": "x" }), Changes),
        ("cell.formatText", vec![], json!({ "cell": "Words!A2", "bold": true }), Changes),
        ("range.setValues", vec![], json!({ "range": "Words!A2", "values": [["x"]] }), Changes),
        ("range.fill", vec![], json!({ "range": "Words!A2:A3", "input": "x" }), Changes),
        ("edit.copy", vec![], json!({ "range": "Words!A2:B2" }), Answers("South")),
        ("edit.cut", vec![], json!({ "range": "Words!A2:B2" }), Answers("South")),
        ("edit.clearAll", vec![], json!({ "range": "Words!A2" }), Changes),
        ("edit.clearFormats", vec![("format.bold", json!({ "range": "A2", "bold": true }))], json!({ "range": "Words!A2" }), Changes),
        ("edit.clearContents", vec![], json!({ "range": "Words!A2" }), Changes),
        (
            "edit.clearHyperlinks",
            vec![("link.insert", json!({ "cell": "A2", "target": "https://example.com" }))],
            json!({ "range": "Words!A2" }),
            Changes,
        ),
        ("edit.fillDown", vec![], json!({ "range": "Words!A2:A3" }), Changes),
        ("edit.fillRight", vec![], json!({ "range": "Words!A2:B2" }), Changes),
        ("edit.fillUp", vec![], json!({ "range": "Words!A2:A3" }), Changes),
        ("edit.fillLeft", vec![], json!({ "range": "Words!A2:B2" }), Changes),
        ("edit.fillSeries", vec![], json!({ "range": "Words!B2:B5" }), Changes),
        ("edit.smartFill", vec![("cell.set", json!({ "cell": "D2", "input": "b" }))], json!({ "range": "Words!D2" }), Changes),
        ("table.insert", vec![], json!({ "range": "Words!A1:C5" }), Changes),
        ("table.formatAs", vec![], json!({ "range": "Words!A1:C5" }), Changes),
        ("table.resize", vec![table()], json!({ "range": "Words!A1:D5" }), Changes),
        ("checkbox.insert", vec![], json!({ "range": "Words!D2" }), Changes),
        ("cell.toggleCheckbox", vec![("checkbox.insert", json!({ "range": "D2" }))], json!({ "cell": "Words!D2" }), Changes),
        ("cell.lock", vec![], json!({ "range": "Words!A2", "locked": false }), Changes),
        ("cell.mergeCenter", vec![], json!({ "range": "Words!A2:B2" }), Changes),
        ("cell.mergeAcross", vec![], json!({ "range": "Words!A2:B2" }), Changes),
        ("cell.merge", vec![], json!({ "range": "Words!A2:B2" }), Changes),
        ("cell.unmerge", vec![("cell.merge", json!({ "range": "A2:B2" }))], json!({ "range": "Words!A2:B2" }), Changes),
        ("row.setHeight", vec![], json!({ "rows": "Words!2", "height": 30 }), Changes),
        ("row.autofitHeight", vec![("row.setHeight", json!({ "rows": "2", "height": 90 }))], json!({ "rows": "Words!2" }), Changes),
        ("row.hide", vec![], json!({ "rows": "Words!2:3" }), Changes),
        ("row.show", vec![("row.hide", json!({ "rows": "2:3" }))], json!({ "rows": "Words!2:3" }), Changes),
        ("column.setWidth", vec![], json!({ "cols": "Words!B", "width": 90 }), Changes),
        ("column.autofitWidth", vec![("column.setWidth", json!({ "cols": "B", "width": 300 }))], json!({ "cols": "Words!B" }), Changes),
        ("column.hide", vec![], json!({ "cols": "Words!B:C" }), Changes),
        ("column.show", vec![("column.hide", json!({ "cols": "B:C" }))], json!({ "cols": "Words!B:C" }), Changes),
        ("row.insert", vec![], json!({ "rows": "Words!2:2" }), Changes),
        ("row.delete", vec![], json!({ "rows": "Words!2:2" }), Changes),
        ("column.insert", vec![], json!({ "cols": "Words!B:B" }), Changes),
        ("column.delete", vec![], json!({ "cols": "Words!B:B" }), Changes),
        ("cell.insert", vec![], json!({ "range": "Words!A2" }), Changes),
        ("cell.delete", vec![], json!({ "range": "Words!A2" }), Changes),
        ("formula.autoSum", vec![], json!({ "range": "Words!B2:B6" }), Changes),
        ("formula.tracePrecedents", vec![total()], json!({ "cell": "Words!E1" }), Answers("B2:B5")),
        ("formula.traceDependents", vec![total()], json!({ "cell": "Words!B2" }), Answers("E1")),
        ("formula.evaluateFormula", vec![total()], json!({ "cell": "Words!E1" }), Answers("SUM(B2:B5)")),
        ("formula.evaluate", vec![], json!({ "cell": "Words!E1", "formula": "=A5" }), Answers("West")),
        ("name.addFromSelection", vec![], json!({ "range": "Words!A1:B5" }), Answers("created")),
        ("link.insert", vec![], json!({ "cell": "Words!A2", "target": "https://example.com" }), Changes),
        ("comment.add", vec![], json!({ "cell": "Words!A2", "body": "Which one?" }), Changes),
        ("comment.addNote", vec![], json!({ "cell": "Words!A2", "body": "Which one?" }), Changes),
        ("comment.reply", vec![thread()], json!({ "cell": "Words!A2", "body": "This one" }), Changes),
        ("comment.edit", vec![thread()], json!({ "cell": "Words!A2", "body": "This one" }), Changes),
        ("comment.resolve", vec![thread()], json!({ "cell": "Words!A2" }), Changes),
        ("comment.delete", vec![thread()], json!({ "cell": "Words!A2" }), Changes),
        ("comment.move", vec![thread()], json!({ "cell": "Words!A2", "anchor": { "label": "Words!C4" } }), Changes),
        ("comment.convertNotes", vec![note()], json!({ "range": "Words!A1:B5" }), Changes),
        ("comment.showNote", vec![note()], json!({ "cell": "Words!A2" }), Changes),
        ("symbol.insert", vec![], json!({ "cell": "Words!A2", "char": "+" }), Changes),
        ("conditionalFormat.apply", vec![], json!({ "range": "Words!B2:B5", "rule": rule }), Changes),
        ("conditionalFormat.clearRules", vec![ruled], json!({ "range": "Words!B2:B5" }), Changes),
        ("sheet.read", vec![], json!({ "range": "Words!A1:B5" }), Answers("West")),
        ("cell.get", vec![], json!({ "cell": "Words!A5" }), Answers("West")),
        ("spelling.change", vec![], json!({ "cell": "Words!A2", "word": "South", "to": "North" }), Changes),
        ("view.freezePanes", vec![], json!({ "cell": "Words!B2" }), Changes),
        ("view.freezeRows", vec![], json!({ "cell": "Words!A3" }), Changes),
        ("view.freezeColumns", vec![], json!({ "cell": "Words!C1" }), Changes),
        ("view.zoomToSelection", vec![], json!({ "range": "Words!A1:B2" }), Changes),
        ("page.printArea", vec![], json!({ "range": "Words!A1:B2" }), Changes),
        ("page.printTitles", vec![], json!({ "rows": "Words!1:1" }), Changes),
        ("page.printTitles", vec![], json!({ "cols": "Words!A:A" }), Changes),
        ("page.breaks", vec![], json!({ "cell": "Words!B3" }), Changes),
        ("style.apply", vec![], json!({ "range": "Words!A2", "name": "Good" }), Changes),
        ("format.drawBorder", vec![], json!({ "range": "Words!A2", "edge": "bottom" }), Changes),
        ("format.borders", vec![], json!({ "range": "Words!A2", "preset": "all" }), Changes),
        ("format.set", vec![], json!({ "range": "Words!A2", "style": { "font": { "bold": true } } }), Changes),
        ("format.numberFormat", vec![], json!({ "range": "Words!A2", "preset": "percentage" }), Changes),
        ("format.fontName", vec![], json!({ "range": "Words!A2", "fontFamily": "Arial" }), Changes),
        ("format.fontSize", vec![], json!({ "range": "Words!A2", "fontSize": 20 }), Changes),
        ("format.color", vec![], json!({ "range": "Words!A2", "color": red }), Changes),
        ("format.fillColor", vec![], json!({ "range": "Words!A2", "color": red }), Changes),
        ("format.orientation", vec![], json!({ "range": "Words!A2", "angle": 45 }), Changes),
        ("format.alignBottom", vec![("format.alignTop", json!({ "range": "A2" }))], json!({ "range": "Words!A2" }), Changes),
        ("format.decreaseIndent", vec![("format.increaseIndent", json!({ "range": "A2" }))], json!({ "range": "Words!A2" }), Changes),
    ];
    for command in [
        "format.bold",
        "format.italic",
        "format.underline",
        "format.doubleUnderline",
        "format.strikethrough",
        "format.superscript",
        "format.subscript",
        "format.increaseFontSize",
        "format.decreaseFontSize",
        "format.alignLeft",
        "format.alignCenter",
        "format.alignRight",
        "format.justify",
        "format.alignTop",
        "format.alignMiddle",
        "format.wrapText",
        "format.shrinkToFit",
        "format.increaseIndent",
        "format.accounting",
        "format.percent",
        "format.comma",
        "format.increaseDecimal",
        "format.decreaseDecimal",
    ] {
        calls.push((command, vec![], json!({ "range": "Words!A2" }), Changes));
    }
    calls
}

/// The commands with a `range`, `cell`, `rows` or `cols` that is not the place they act on.
const NOT_A_TARGET: &[(&str, &str)] = &[
    ("select.set", "goes to the sheet it names"),
    ("comment.goto", "goes to the sheet it names"),
    ("chart.selectData", "`range` is the cells a chart shows, on any sheet"),
    ("sparkline.insert", "`range` is the cells the sparkline shows, on any sheet; `location` is its place"),
    ("pivot.insert", "`rows` are fields"),
    ("pivot.grandTotals", "`rows` and `cols` are switches"),
    ("data.dataTable", "its ranges and cells each name their sheet"),
    ("data.advancedFilter", "its ranges each name their sheet"),
    ("file.inspect", "the kit answers it"),
    ("spelling.check", "reads the system's word list, which a test machine may lack"),
];

/// Whether a command's parameters, as its catalogue entry writes them, have `key`.
fn takes(params: &str, key: &str) -> bool {
    let given = params.split('→').next().unwrap_or(params);
    given.match_indices(key).any(|(at, _)| {
        let (before, after) = (&given[..at], &given[at + key.len()..]);
        ["{", ", ", "| "].iter().any(|b| before.ends_with(b)) && ["?", ":", ",", "}", " |", "|"].iter().any(|a| after.starts_with(a))
    })
}

#[test]
fn every_command_that_takes_a_place_is_tried() {
    let tried: BTreeSet<&str> = calls().iter().map(|(command, ..)| *command).chain(NOT_A_TARGET.iter().map(|(command, _)| *command)).collect();
    let missing: Vec<&str> = command_specs()
        .iter()
        .filter(|spec| ["range", "cell", "rows", "cols"].iter().any(|key| takes(spec.params, key)))
        .map(|spec| spec.id)
        .filter(|id| !tried.contains(id))
        .collect();
    assert!(missing.is_empty(), "add these to `calls`: {missing:?}");
}

#[test]
fn a_call_acts_on_the_sheet_its_place_names() {
    let mut wrong = Vec::new();
    for (command, steps, params, outcome) in calls() {
        let mut s = book(&steps);
        let before = s.doc().unwrap().wb.clone();
        let selection = s.doc().unwrap().selection.clone();
        let answer = match s.execute(command, params.clone()) {
            Ok(answer) => answer.to_string(),
            Err(error) => {
                wrong.push(format!("{command} {params}: {error}"));
                continue;
            }
        };
        let d = s.doc().unwrap();
        if d.wb.sheets[0] != before.sheets[0] {
            wrong.push(format!("{command} {params}: changed the sheet in view"));
        }
        match outcome {
            Changes if d.wb.sheets[1] == before.sheets[1] => wrong.push(format!("{command} {params}: changed nothing on Words")),
            Answers(text) if !answer.contains(text) => wrong.push(format!("{command} {params}: answered {answer}, without {text}")),
            NewSheet(text) => {
                let made = d.wb.active().map(|sheet| format!("{:?}", sheet.cells.iter().collect::<Vec<_>>())).unwrap_or_default();
                if !made.contains(text) {
                    wrong.push(format!("{command} {params}: the new sheet has no {text}: {made}"));
                }
                continue;
            }
            Changes | Answers(_) => {}
        }
        if d.wb.active_sheet != 0 || d.selection != selection {
            wrong.push(format!("{command} {params}: moved the view to sheet {} {:?}", d.wb.active_sheet, d.selection));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_call_that_names_two_sheets_is_refused() {
    let mut wrong = Vec::new();
    for (command, steps, mut params, _) in calls() {
        let mut s = book(&steps);
        let before = s.doc().unwrap().wb.clone();
        params["sheet"] = json!("Here");
        match s.execute(command, params.clone()) {
            Err(error) if error.to_string().contains("different sheets") => {}
            other => wrong.push(format!("{command} {params}: {other:?}")),
        }
        assert!(*s.doc().unwrap().wb == *before, "{command} {params}: changed the workbook");
        // Named twice alike it is one name, and one the workbook lacks is refused.
        params["sheet"] = json!("Words");
        if let Err(error) = book(&steps).execute(command, params.clone()) {
            wrong.push(format!("{command} {params}: {error}"));
        }
        let nowhere: Json = serde_json::from_str(&params.to_string().replace("Words", "Nowhere")).unwrap();
        match book(&steps).execute(command, nowhere.clone()) {
            Err(error) if error.to_string().contains("Nowhere") => {}
            other => wrong.push(format!("{command} {nowhere}: {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Undoing takes back what was done on the other sheet.
#[test]
fn undo_takes_back_a_sort_of_another_sheet() {
    let mut s = book(&[]);
    let before = s.doc().unwrap().wb.sheets[1].clone();
    run(&mut s, "data.sort", json!({ "range": "Words!A1:C5", "keys": [{ "column": "B" }] }));
    assert_ne!(s.doc().unwrap().wb.sheets[1].cells, before.cells);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc().unwrap().wb.sheets[1].cells, before.cells);
}

/// A place that has no sheet of its own is on the sheet the call acts on: another is refused, never
/// left out.
#[test]
fn a_place_beside_the_target_is_on_its_sheet() {
    let cases = [
        ("view.freezePanes", json!({ "cell": "C5", "top": "Words!B2" })),
        ("view.freezeTopRow", json!({ "top": "Words!A2" })),
        ("page.pageSetup", json!({ "printArea": "Words!A1:B2" })),
    ];
    for (command, params) in cases {
        let mut s = book(&[]);
        let before = s.doc().unwrap().wb.clone();
        let error = s.execute(command, params.clone()).expect_err(command).to_string();
        assert!(error.contains("Words"), "{command} {params}: {error}");
        assert!(*s.doc().unwrap().wb == *before, "{command} {params}: changed the workbook");
        let here: Json = serde_json::from_str(&params.to_string().replace("Words!", "Here!")).unwrap();
        run(&mut s, command, here);
    }
}

/// The cell that a new style is made of names its sheet, as every cell does.
#[test]
fn a_style_is_made_of_the_cell_of_the_sheet_it_names() {
    let mut s = book(&[]);
    run(&mut s, "format.bold", json!({ "range": "Words!A1", "bold": true }));
    for (name, from, bold) in [("There", "Words!A1", true), ("Here", "A1", false)] {
        run(&mut s, "style.add", json!({ "name": name, "fromCell": from }));
        let styles = &s.doc().unwrap().wb.cell_styles;
        assert_eq!(styles.iter().find(|(own, _)| own == name).unwrap().1.font.bold, bold, "{name}");
    }
    let error = s.execute("style.add", json!({ "name": "None", "fromCell": "Nowhere!A1" })).unwrap_err().to_string();
    assert!(error.contains("Nowhere"), "{error}");
}

/// A print of cells that name their sheet is of that sheet.
#[test]
fn a_print_of_named_cells_is_of_their_sheet() {
    let mut s = book(&[]);
    let pages = |s: &mut Session, params: Json| run(s, "file.printPreview", params)["pageList"].clone();
    for (params, sheet) in [
        (json!({ "cells": "Words!A2:B3" }), "Words"),
        (json!({ "cells": "A2:B3" }), "Here"),
        (json!({ "pages": "2", "cells": "A2:B3" }), "Words"),
        (json!({ "pages": "2", "cells": "Words!A2:B3" }), "Words"),
    ] {
        let list = pages(&mut s, params.clone());
        assert_eq!(
            (list[0]["sheet"].as_str(), list[0]["range"].as_str(), list.as_array().unwrap().len()),
            (Some(sheet), Some("A2:B3"), 1),
            "{params}"
        );
    }
    let error = s.execute("file.printPreview", json!({ "pages": "1", "cells": "Words!A2:B3" })).unwrap_err().to_string();
    assert!(error.contains("Words"), "{error}");
    let error = s.execute("file.printPreview", json!({ "cells": "Nowhere!A2:B3" })).unwrap_err().to_string();
    assert!(error.contains("Nowhere"), "{error}");
}

/// The name of a sheet of a file may begin with a tab or a space, which is then of a link's place on
/// it, and of no other address.
#[test]
fn a_link_leads_to_a_sheet_whose_name_begins_with_a_tab() {
    let mut wb = Workbook::new();
    wb.sheets.push(Sheet::new("\tWords").into());
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Plan".into()));
    for (target, kept) in [
        ("\tWords!B2", "\tWords!B2"),
        ("#'\tWords'!B2", "#'\tWords'!B2"),
        (" Sheet1!B2\n", "Sheet1!B2"),
        ("\thttps://example.com/a ", "https://example.com/a"),
    ] {
        run(&mut s, "link.insert", json!({ "cell": "A1", "target": target }));
        let links = &s.doc().unwrap().wb.sheet(0).unwrap().hyperlinks;
        assert_eq!(links.values().next().unwrap().target, kept);
    }
}
