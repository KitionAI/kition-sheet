//! A call acts on the sheet its place names (`Data!B2:C9`, `Data!2:5`), whichever is in view, and a
//! call that names two sheets is refused. Every command that takes a place is here: a new one is
//! added to `calls`, or to `NOT_A_TARGET` with the reason.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};

use kition_sheet_core::{CellRef, RangeRef};
use kition_sheet_engine::{DocState, Session, command_specs};
use kition_sheet_model::{Sheet, Workbook};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// What a call that names `Words` leaves.
enum Outcome {
    /// `Words` is changed, and of its cells none but those the call names.
    Changes,
    /// The same, for a command that writes or moves cells beside the ones it names: none but these.
    Reaches(&'static str),
    /// Neither sheet is; the answer holds this, which is only on `Words`.
    Answers(&'static str),
    /// A new sheet, in view, made of what `Words` holds.
    NewSheet(&'static str),
}
use Outcome::{Answers, Changes, NewSheet, Reaches};

/// `Here`, in view, `Words`, where `steps` were done, and `Other`. Each has cells under and beside
/// the ones that the calls name.
fn book(steps: &[(&str, Json)]) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.rename", json!({ "name": "Other" }));
    let other = json!([["Region", "Sales", "Code"], ["Lisbon", 5, "q,1"], ["Ghent", 4, "r,2"], ["Lisbon", 5, "q,1"], ["Turin", 6, "s,3"]]);
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": other }));
    run(&mut s, "sheet.insert", json!({ "name": "Here" }));
    let here = json!([["Region", "Sales", "Code"], ["Nord", 30, "z,9"], ["Ost", 10, "y,8"], ["Nord", 30, "z,9"], ["Sud", 20, "x,7"]]);
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": here }));
    run(&mut s, "sheet.insert", json!({ "name": "Words" }));
    let words = json!([["Region", "Sales", "Code"], ["South", 3, "b,1"], ["East", 1, "a,2"], ["South", 3, "b,1"], ["West", 2, "c,3"]]);
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": words }));
    for sheet in ["Other", "Here", "Words"] {
        run(&mut s, "sheet.activate", json!({ "sheet": sheet }));
        for beside in ["A7", "F3"] {
            run(&mut s, "cell.set", json!({ "cell": beside, "input": format!("{sheet} {beside}") }));
        }
        run(&mut s, "comment.addNote", json!({ "cell": "F3", "body": format!("About {sheet}") }));
    }
    for (command, params) in steps {
        run(&mut s, command, params.clone());
    }
    run(&mut s, "select.set", json!({ "range": "A1" }));
    run(&mut s, "sheet.move", json!({ "sheet": "Other", "to": 2 }));
    run(&mut s, "sheet.activate", json!({ "sheet": "Here" }));
    s
}

/// The place that a call names, after its sheet.
fn place(params: &Json) -> RangeRef {
    let named = ["range", "cell", "rows", "cols"].iter().find_map(|key| params[key].as_str()).unwrap();
    let cells = named.trim_start_matches("Words!");
    RangeRef::parse(cells).or_else(|| RangeRef::parse(&format!("{cells}:{cells}"))).unwrap()
}

/// The notes and threads of a sheet by their cells: what each says and how it is shown, without its
/// ids and times, which are new in every session.
fn comments(sheet: &Sheet) -> BTreeMap<CellRef, String> {
    let says = |c: &kition_sheet_model::Comment| {
        format!("{:?} {:?} {:?} {} {} {} {:?}", c.author, c.text, c.replies, c.threaded, c.resolved, c.hidden, c.range)
    };
    sheet.comments.iter().map(|(at, comment)| (*at, says(comment))).collect()
}

/// What a sheet shows: its cells, and what is known by cells.
fn shown(sheet: &Sheet) -> String {
    let cells: Vec<_> = sheet.cells.iter().collect();
    format!(
        "{cells:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        sheet.merges,
        sheet.rows,
        sheet.cols,
        sheet.cond_formats,
        sheet.validations,
        sheet.hyperlinks,
        sheet.autofilter,
        comments(sheet)
    )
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
        ("data.textToColumns", vec![], json!({ "range": "Words!C2:C5", "delimiters": [","] }), Reaches("C2:D5")),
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
        ("data.subtotal", vec![], json!({ "range": "Words!A1:C5", "groupBy": "A", "columns": ["B"] }), Reaches("A1:F12")),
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
        ("edit.smartFill", vec![("cell.set", json!({ "cell": "D2", "input": "b" }))], json!({ "range": "Words!D2" }), Reaches("D2:D5")),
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
        ("row.insert", vec![], json!({ "rows": "Words!2:2" }), Reaches("2:1048576")),
        ("row.delete", vec![], json!({ "rows": "Words!2:2" }), Reaches("2:1048576")),
        ("column.insert", vec![], json!({ "cols": "Words!B:B" }), Reaches("B:XFD")),
        ("column.delete", vec![], json!({ "cols": "Words!B:B" }), Reaches("B:XFD")),
        ("cell.insert", vec![], json!({ "range": "Words!A2" }), Reaches("A2:A1048576")),
        ("cell.delete", vec![], json!({ "range": "Words!A2" }), Reaches("A2:A1048576")),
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
        for (index, sheet) in [(0, "the sheet in view"), (2, "a third sheet")] {
            if d.wb.sheet_by_id(before.sheets[index].sheet_id).and_then(|at| d.wb.sheet(at)) != before.sheet(index) {
                wrong.push(format!("{command} {params}: changed {sheet}"));
            }
        }
        // The cells changed are those named, and what they became is what the command makes of them
        // with their sheet in view.
        let given = place(&params);
        let within = |reach: &str| if reach.is_empty() { given } else { RangeRef::parse(reach).unwrap() };
        let reach = match outcome {
            Changes => Some(within("")),
            Reaches(reach) => Some(within(reach)),
            Answers(_) | NewSheet(_) => None,
        };
        // A new tab can take the old position of Words.
        let words = d.wb.sheet_by_id(before.sheets[1].sheet_id).and_then(|at| d.wb.sheet(at)).unwrap();
        let changed = before.sheets[1].cells.diff(&words.cells);
        let outside: Vec<String> = changed.iter().filter(|cell| !reach.is_some_and(|reach| reach.contains(**cell))).map(|cell| cell.a1()).collect();
        if !outside.is_empty() {
            wrong.push(format!("{command} {params}: changed {} beside the cells named", outside.join(",")));
        }
        // Nor is a comment beside them changed, but on the cell that a thread moves to: that one has
        // the thread as it was, and the cell it was on has none.
        let (was, now) = (comments(&before.sheets[1]), comments(words));
        let to = params["anchor"]["label"].as_str().map(|label| CellRef::parse(label.trim_start_matches("Words!")).unwrap());
        let changed: BTreeSet<CellRef> = was.keys().chain(now.keys()).filter(|at| was.get(at) != now.get(at)).copied().collect();
        let outside: Vec<String> =
            changed.iter().filter(|at| to != Some(**at) && !reach.is_some_and(|reach| reach.contains(**at))).map(|at| at.a1()).collect();
        if !outside.is_empty() {
            wrong.push(format!("{command} {params}: changed the comments of {} beside the cells named", outside.join(",")));
        }
        if let Some(to) = to
            && (!was.contains_key(&given.start) || now.get(&to) != was.get(&given.start) || now.contains_key(&given.start))
        {
            wrong.push(format!("{command} {params}: the thread {:?} is not on {} alone: {now:?}", was.get(&given.start), to.a1()));
        }
        if !matches!(outcome, NewSheet(_)) {
            let mut there = book(&steps);
            run(&mut there, "sheet.activate", json!({ "sheet": "Words" }));
            let bare: Json = serde_json::from_str(&params.to_string().replace("Words!", "")).unwrap();
            run(&mut there, command, bare);
            if shown(words) != shown(&there.doc().unwrap().wb.sheets[1]) {
                wrong.push(format!("{command} {params}: is not what the call makes with Words in view"));
            }
        }
        match outcome {
            Changes | Reaches(_) if words == before.sheets[1].as_ref() => wrong.push(format!("{command} {params}: changed nothing on Words")),
            Answers(text) if !answer.contains(text) => wrong.push(format!("{command} {params}: answered {answer}, without {text}")),
            NewSheet(text) => {
                let made = d.wb.active().map(|sheet| format!("{:?}", sheet.cells.iter().collect::<Vec<_>>())).unwrap_or_default();
                if !made.contains(text) {
                    wrong.push(format!("{command} {params}: the new sheet has no {text}: {made}"));
                }
                continue;
            }
            Changes | Reaches(_) | Answers(_) => {}
        }
        if d.wb.active_sheet != 0 || d.selection != selection {
            wrong.push(format!("{command} {params}: moved the view to sheet {} {:?}", d.wb.active_sheet, d.selection));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A defined name brings its sheet: the call is the one that names the cells themselves.
#[test]
fn a_defined_name_brings_its_sheet() {
    let mut wrong = Vec::new();
    let mut tried = 0;
    for (command, steps, params, outcome) in calls() {
        let Some(cells) = params["range"].as_str().filter(|_| !matches!(outcome, NewSheet(_))) else { continue };
        tried += 1;
        let named = |refers_to: &str, range: &str| {
            let mut s = book(&steps);
            // On the sheet the call goes to, the name is another's.
            let name = |refers_to: String, scope: &str| json!({ "name": "Figures", "refersTo": refers_to, "scope": scope });
            run(&mut s, "name.define", name(refers_to.to_string(), "Here"));
            run(&mut s, "name.define", name("=Words!$F$3".to_string(), "Words"));
            let before = s.doc().unwrap().wb.clone();
            let mut call = params.clone();
            call["range"] = json!(range);
            let answer = s.execute(command, call).map_err(|error| error.to_string());
            let wb = &s.doc().unwrap().wb;
            (answer, wb.sheets[0] == before.sheets[0], wb.sheets[2] == before.sheets[2], shown(&wb.sheets[1]))
        };
        let refers_to = format!("=Words!{}", place(&params).a1());
        let (own, called) = (named(&refers_to, cells), named(&refers_to, "Figures"));
        if called != own {
            wrong.push(format!("{command} {params}: by its cells {own:?}\n by their name {called:?}"));
        }
    }
    assert!(tried > 60, "{tried}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Several areas are of one sheet, a comma and a `!` in its quoted name read as the name's.
#[test]
fn areas_of_two_sheets_are_refused() {
    let mut s = book(&[]);
    // A name that the call would be read as, when its quotes are not looked for.
    run(&mut s, "sheet.insert", json!({ "name": "Here!A1,Words" }));
    run(&mut s, "sheet.activate", json!({ "sheet": "Here" }));
    let before = s.doc().unwrap().wb.clone();
    for (command, params) in [
        ("range.fill", json!({ "range": "Here!A1,Words!B1", "input": "x" })),
        ("range.fill", json!({ "range": "A1,Words!B1", "input": "x" })),
        ("format.bold", json!({ "range": "Words!A1,Here!B1,Words!C1" })),
        ("row.hide", json!({ "rows": "Here!2,Words!4" })),
    ] {
        let error = s.execute(command, params.clone()).expect_err(command).to_string();
        assert!(error.contains("cells of two sheets"), "{command} {params}: {error}");
        assert!(*s.doc().unwrap().wb == *before, "{command} {params}: changed the workbook");
    }
    let changed = |s: &mut Session, range: &str| -> Vec<(String, Vec<String>)> {
        let before = s.doc().unwrap().wb.clone();
        run(s, "range.fill", json!({ "range": range, "input": "x" }));
        let after = &s.doc().unwrap().wb;
        let cells = |index: usize| before.sheets[index].cells.diff(&after.sheets[index].cells).iter().map(|cell| cell.a1()).collect::<Vec<_>>();
        (0..after.sheets.len()).map(|index| (after.sheets[index].name.clone(), cells(index))).filter(|(_, cells)| !cells.is_empty()).collect()
    };
    let on = |sheet: &str, cells: &[&str]| vec![(sheet.to_string(), cells.iter().map(ToString::to_string).collect())];
    assert_eq!(changed(&mut s, "'Here!A1,Words'!B1"), on("Here!A1,Words", &["B1"]));
    assert_eq!(changed(&mut s, "Words!A2,C2"), on("Words", &["A2", "C2"]));
    assert_eq!(changed(&mut s, "Words!A3, words!C3"), on("Words", &["A3", "C3"]));
    run(&mut s, "sheet.rename", json!({ "sheet": "Other", "name": "It's, all" }));
    assert_eq!(changed(&mut s, "'It''s, all'!A2,'It''s, all'!B4"), on("It's, all", &["A2", "B4"]));
}

/// Rows are never taken from columns, nor from what is no text: a call that did either took the
/// whole sheet, or the selection.
#[test]
fn rows_and_columns_are_named_in_their_own_words() {
    let mut s = book(&[]);
    let before = s.doc().unwrap().wb.clone();
    for (command, params) in [
        ("row.delete", json!({ "rows": "Words!B:B" })),
        ("row.delete", json!({ "rows": "B" })),
        ("row.delete", json!({ "range": "Words!B:B" })),
        // All columns are all rows too: they are columns, as they are written.
        ("row.delete", json!({ "rows": "Words!A:XFD" })),
        ("row.delete", json!({ "range": "$A:$XFD" })),
        ("column.delete", json!({ "cols": "Words!1:1048576" })),
        ("data.group", json!({ "rows": "A:XFD" })),
        // A whole column is one from its first cell to its last too, and a whole row.
        ("row.delete", json!({ "range": "Words!B1:B1048576" })),
        ("row.delete", json!({ "rows": "B1:$D$1048576" })),
        ("column.delete", json!({ "range": "A2:XFD2" })),
        ("column.delete", json!({ "cols": "Words!A2:XFD3" })),
        // Of several runs the last one was taken.
        ("row.delete", json!({ "rows": "Words!2:3,Words!5:6" })),
        ("row.delete", json!({ "rows": "2:3,5:6" })),
        ("column.delete", json!({ "cols": "Words!A:A,C:C" })),
        ("page.printTitles", json!({ "rows": "Here!1:2,Here!4:5" })),
        ("row.delete", json!({ "rows": 5 })),
        ("row.delete", json!({ "rows": ["2:3"] })),
        ("row.delete", json!({ "cols": "B:B" })),
        ("row.delete", json!({ "rows": "2:2", "count": "3" })),
        ("row.insert", json!({ "rows": "B:B" })),
        ("row.insert", json!({ "rows": 5 })),
        ("column.delete", json!({ "cols": "Words!2:3" })),
        ("column.delete", json!({ "cols": "2" })),
        ("column.delete", json!({ "range": "2:3" })),
        ("column.delete", json!({ "cols": 2 })),
        ("column.delete", json!({ "rows": "2:3" })),
        ("column.insert", json!({ "cols": "2:3" })),
        ("row.hide", json!({ "rows": "B:B" })),
        ("row.hide", json!({ "cols": "B:B" })),
        ("column.hide", json!({ "cols": "2:3" })),
        ("column.setWidth", json!({ "rows": "2:3", "width": 90 })),
        ("data.group", json!({ "rows": "B:B" })),
        ("page.printTitles", json!({ "rows": "B:B" })),
        ("page.printTitles", json!({ "cols": "2:3" })),
    ] {
        assert!(s.execute(command, params.clone()).is_err(), "{command} {params}");
        assert!(*s.doc().unwrap().wb == *before, "{command} {params}: changed the workbook");
    }
}

/// A table is found by its name on every sheet; a name that no table has is refused, and the region
/// in view stays.
#[test]
fn a_table_named_is_the_one_changed() {
    let table = ("table.insert", json!({ "range": "A1:C5", "name": "Sales" }));
    for (command, params, cells) in [
        ("table.removeDuplicates", json!({ "table": "Sales" }), "A4:C5"),
        ("table.resize", json!({ "table": "Sales", "range": "A1:D5" }), "D1"),
        ("table.resize", json!({ "table": "Sales", "range": "Words!A1:D5" }), "D1"),
    ] {
        let mut s = book(std::slice::from_ref(&table));
        let before = s.doc().unwrap().wb.clone();
        run(&mut s, command, params.clone());
        let after = s.doc().unwrap().wb.clone();
        assert!(after.sheets[0] == before.sheets[0] && after.sheets[2] == before.sheets[2], "{command} {params}");
        let changed = before.sheets[1].cells.diff(&after.sheets[1].cells).into_iter().map(RangeRef::cell).reduce(|a, b| a.union(&b));
        assert_eq!(changed.map(|range| range.a1()).as_deref(), Some(cells), "{command} {params}");
        assert_ne!(after.sheets[1].tables[0].range, before.sheets[1].tables[0].range, "{command} {params}");
        let refused = [("table", json!("Sails"), "Sails"), ("table", json!(7), "a table's name"), ("range", json!("Here!A1:C5"), "another sheet")];
        for (key, value, says) in refused {
            let mut other = params.clone();
            other[key] = value;
            let error = s.execute(command, other.clone()).expect_err(command).to_string();
            assert!(error.contains(says), "{command} {other}: {error}");
            assert!(*s.doc().unwrap().wb == *after, "{command} {other}: changed the workbook");
        }
    }
}

/// What a command starts from is the first cell it is given, not the active one of the sheet in view.
#[test]
fn a_format_is_stepped_from_the_cell_named() {
    let mut s = book(&[
        ("format.numberFormat", json!({ "range": "B2", "code": "0.0%" })),
        ("format.fontSize", json!({ "range": "B2", "fontSize": 20 })),
        ("format.bold", json!({ "range": "B2", "bold": true })),
        ("format.alignRight", json!({ "range": "B2" })),
    ]);
    let style = |s: &Session, cell: &str| {
        let wb = &s.doc().unwrap().wb;
        wb.styles.get(wb.sheets[1].style_id(kition_sheet_core::CellRef::parse(cell).unwrap())).clone()
    };
    run(&mut s, "format.increaseDecimal", json!({ "range": "Words!B2" }));
    assert_eq!(style(&s, "B2").num_fmt.as_str(), "0.00%");
    run(&mut s, "format.decreaseDecimal", json!({ "range": "Words!B2" }));
    assert_eq!(style(&s, "B2").num_fmt.as_str(), "0.0%");
    assert_eq!(run(&mut s, "format.increaseFontSize", json!({ "range": "Words!B2" })), json!({ "fontSize": 22.0 }));
    assert_eq!(run(&mut s, "format.bold", json!({ "range": "Words!B2" })), json!({ "bold": false }));
    run(&mut s, "format.alignRight", json!({ "range": "Words!B2" }));
    assert_eq!(style(&s, "B2").align.h, kition_sheet_model::HAlign::General);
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

/// A chart stays on its sheet, where `at` is a cell of it: the name of another sheet was left out, and
/// the chart went to that cell of its own.
#[test]
fn a_chart_is_put_at_a_cell_of_its_own_sheet() {
    let mut s = book(&[]);
    let chart = run(&mut s, "chart.insert", json!({ "range": "A1:C5", "at": "E2" }))["id"].clone();
    for (command, params) in [
        ("chart.insert", json!({ "range": "A1:C5", "at": "Words!H2" })),
        ("chart.set", json!({ "chart": chart, "at": "Words!H2" })),
        ("object.move", json!({ "kind": "chart", "id": chart, "at": "Words!H2" })),
    ] {
        let before = s.doc().unwrap().wb.clone();
        let error = s.execute(command, params.clone()).expect_err(command).to_string();
        assert!(error.contains("Words"), "{command} {params}: {error}");
        assert!(*s.doc().unwrap().wb == *before, "{command} {params}: changed the workbook");
        let here: Json = serde_json::from_str(&params.to_string().replace("Words!", "Here!")).unwrap();
        run(&mut s, command, here);
        let at = s.doc().unwrap().wb.active().unwrap().charts.last().unwrap().anchor.cell.a1();
        assert_eq!(at, "H2", "{command}");
    }
}

/// A filter goes on the cells named, not on the table the person is in.
#[test]
fn a_filter_is_on_the_cells_named_and_not_on_the_table_in_view() {
    let mut s = book(&[]);
    run(&mut s, "table.insert", json!({ "range": "A1:B5" }));
    run(&mut s, "range.setValues", json!({ "range": "G1", "values": [["City"], ["Bern"], ["Rome"]] }));
    run(&mut s, "select.set", json!({ "range": "A2" }));
    let sheet = |s: &Session| s.doc().unwrap().wb.active().unwrap().clone();
    assert!(sheet(&s).tables[0].filter_button);
    run(&mut s, "data.filter", json!({ "range": "G1:G3" }));
    let now = sheet(&s);
    assert_eq!(now.autofilter.map(|filter| filter.range.a1()), Some("G1:G3".to_owned()));
    assert!(now.tables[0].filter_button, "the table keeps its buttons");
    // Cells of a table are the table's.
    run(&mut s, "data.filter", json!({ "range": "A1:B5" }));
    assert!(!sheet(&s).tables[0].filter_button);
}

/// The cell that a new style is made of names its sheet, as every cell does.
///
/// It is no place beside a target, which `a_place_beside_the_target_is_on_its_sheet` refuses: the style
/// is the workbook's, so there is no other sheet that the call acts on. The declared calls of the
/// command have the form too (`fromCell: "Sheet2!B2"`).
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

/// What a command is refused for is looked at where the call acts, and not at what is selected: the
/// buttons, which act on the selection, stay grey for that.
#[test]
fn a_call_is_not_refused_for_what_is_selected() {
    let sheet = || {
        let mut s = Session::new();
        s.new_workbook();
        run(&mut s, "range.setValues", json!({ "range": "A1", "values": [["Item", "Cost"], ["Rent", 7], ["Food", 9]] }));
        s
    };
    let grey = |s: &Session, id: &str| s.commands().iter().any(|command| command.id == id && !command.enabled);

    let mut s = sheet();
    for (active, command, cells, size) in [
        ("A1", "format.increaseFontSize", "D1:D3", 12.0),
        ("A1", "format.increaseFontSize", "B1", 8.0),
        ("B1", "format.decreaseFontSize", "E1", 10.0),
        ("B1", "format.decreaseFontSize", "A1", 48.0),
    ] {
        for (cell, size) in [("A1", 72), ("B1", 6), ("D1:E3", 11)] {
            run(&mut s, "format.fontSize", json!({ "range": cell, "fontSize": size }));
        }
        run(&mut s, "select.set", json!({ "range": active }));
        assert!(grey(&s, command) && s.execute(command, json!({})).is_err(), "{command} on {active}");
        assert_eq!(run(&mut s, command, json!({ "range": cells })), json!({ "fontSize": size }), "{command} {cells} with {active} selected");
    }
    // The cell named is at the end of the list, and the one selected is not.
    run(&mut s, "format.fontSize", json!({ "range": "A1", "fontSize": 72 }));
    run(&mut s, "select.set", json!({ "range": "D1" }));
    assert!(!grey(&s, "format.increaseFontSize"));
    assert!(s.execute("format.increaseFontSize", json!({ "range": "A1" })).is_err());

    let mut s = sheet();
    run(&mut s, "table.insert", json!({ "range": "A1:B3" }));
    run(&mut s, "select.set", json!({ "range": "A2" }));
    assert!(grey(&s, "cell.merge") && s.execute("cell.merge", json!({})).is_err());
    run(&mut s, "cell.merge", json!({ "range": "D1:E2" }));
    run(&mut s, "select.set", json!({ "range": "D5" }));
    assert!(s.execute("cell.merge", json!({ "range": "A2:B2" })).is_err());

    let mut s = sheet();
    run(&mut s, "checkbox.insert", json!({ "range": "D1" }));
    run(&mut s, "select.set", json!({ "range": "D1" }));
    run(&mut s, "link.insert", json!({ "cell": "D2", "target": "https://example.com" }));
    assert!(grey(&s, "link.insert") && s.execute("link.insert", json!({ "cell": "D1", "target": "https://example.com" })).is_err());
    run(&mut s, "select.set", json!({ "range": "D4:D5,F1" }));
    assert!(grey(&s, "table.insert"));
    run(&mut s, "table.insert", json!({ "range": "A1:B3" }));
}

#[test]
fn undo_of_a_named_sort_keeps_the_view() {
    let mut s = book(&[]);
    run(&mut s, "select.set", json!({"range": "D6:E8"}));
    let view = s.editor_state().unwrap();
    let before = s.doc().unwrap().wb.sheets[1].clone();
    run(&mut s, "data.sort", json!({"range": "Words!A1:C5", "keys": [{"column": "B"}]}));
    for (command, sorted) in [("edit.undo", false), ("edit.redo", true)] {
        run(&mut s, command, json!({}));
        assert_eq!(s.editor_state().unwrap(), view, "{command}");
        assert_eq!(s.doc().unwrap().wb.sheets[1].cells != before.cells, sorted);
    }
}
