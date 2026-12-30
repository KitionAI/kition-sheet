//! A command never answers OK for something it did not do (strict-1216): a parameter given in a
//! form the command does not read (a list where an object is read, an object where a boolean is, a
//! number where a cell is) is refused before anything changes, naming the parameter, what was given
//! and the form to send. A parameter left out still takes its default.

use kition_sheet_engine::Session;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

/// The workbook as it is, to see that a refused call changed nothing.
fn state(s: &Session) -> kition_sheet_engine::model::Workbook {
    (*s.doc().unwrap().wb).clone()
}

/// Runs `command` and expects it refused, saying `says`, with the workbook as it was.
fn refused(s: &mut Session, command: &str, params: Value, says: &str) {
    let before = state(s);
    let error = s.execute(command, params.clone()).expect_err(&format!("{command} {params} was not refused")).to_string();
    assert!(error.contains(says), "{command} {params}: {error}");
    assert_eq!(state(s), before, "{command} {params} changed the workbook before it was refused");
}

fn chart(s: &mut Session) {
    s.execute("range.setValues", json!({"range": "A1:B3", "values": [["x", "y"], ["a", 1], ["b", 2]]})).unwrap();
    s.execute("chart.insert", json!({"range": "A1:B3", "kind": "column"})).unwrap();
}

#[test]
fn chart_set_refuses_a_value_it_would_not_set() {
    let mut s = session();
    chart(&mut s);
    refused(&mut s, "chart.set", json!({"dataLabels": {"value": true}}), "`dataLabels` is true or false");
    refused(&mut s, "chart.set", json!({"gridlines": "no"}), "`gridlines` is true or false");
    refused(&mut s, "chart.set", json!({"title": 5}), "`title` is text");
    refused(&mut s, "chart.set", json!({"xTitle": ["a"]}), "`xTitle` is text");
    refused(&mut s, "chart.set", json!({"style": "3"}), "`style`");
    refused(&mut s, "chart.set", json!({"width": "300"}), "`width` is a number");
    refused(&mut s, "chart.set", json!({"width": 5}), "`width` is points from 20 to 10000");
    refused(&mut s, "chart.set", json!({"at": "nowhere"}), "`at`");
    refused(&mut s, "chart.set", json!({"at": 3}), "`at`");
    // The forms it reads still set what they say.
    s.execute("chart.set", json!({"dataLabels": true, "gridlines": false, "title": "Sales"})).unwrap();
    let described = s.execute("drawing.describe", json!({})).unwrap();
    let chart = &described["objects"][0]["chart"];
    assert_eq!(chart["title"], "Sales", "{described}");
    // The style is clamped to 1 through 16, as its parameter says, and the answer is the one stored.
    assert_eq!(s.execute("chart.set", json!({"style": 40})).unwrap(), json!({"style": 16}));
}

#[test]
fn format_set_refuses_a_list_where_the_style_has_an_object() {
    let mut s = session();
    refused(&mut s, "format.set", json!({"range": "B1", "style": {"align": ["center", "top", true, false, 0, 45]}}), "`style.align` is an object");
    refused(&mut s, "format.set", json!({"range": "B1", "style": {"font": {"bold": true}, "borders": [1, 2]}}), "`style.borders`");
    refused(&mut s, "format.set", json!({"range": "B1", "style": [{"font": {"bold": true}}]}), "`style` is a partial Style object");
    // Colours keep their own lists (a theme colour's modifications).
    s.execute(
        "format.set",
        json!({"range": "B1", "style": {"font": {"color": {"theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}]}}}}),
    )
    .unwrap();
}

#[test]
fn format_set_refuses_edges_and_merge_it_cannot_read() {
    let mut s = session();
    refused(&mut s, "format.set", json!({"range": "A1:B2", "edges": {"preset": "outside"}}), "`edges` is a list of border presets");
    refused(&mut s, "format.set", json!({"range": "A1:B2", "edges": ["outside"]}), "`edges[0]` is an object");
    refused(&mut s, "format.set", json!({"range": "A1:B2", "edges": [{"preset": "outside", "weight": "thick"}]}), "`edges[0].weight`");
    refused(&mut s, "format.set", json!({"range": "A1:B2", "merge": "yes"}), "`merge` is true or false");
    refused(&mut s, "format.set", json!({"range": "A1:B2", "style": {"font": {"bold": true}}, "merge": 1}), "`merge` is true or false");
}

#[test]
fn a_switch_given_as_text_is_refused_not_flipped() {
    let mut s = session();
    refused(&mut s, "format.bold", json!({"range": "A1", "bold": "true"}), "`bold` is true or false");
    refused(&mut s, "format.underline", json!({"range": "A1", "underline": 1}), "`underline` is true or false");
    let error = s.execute("format.italic", json!({"range": "A1", "italic": "no"})).unwrap_err().to_string();
    assert!(error.contains("`format.italic`"), "the refusal names the command: {error}");
}

#[test]
fn an_angle_outside_the_range_is_refused_not_clamped() {
    let mut s = session();
    refused(&mut s, "format.orientation", json!({"range": "A1", "angle": 135}), "from -90 to 90");
    refused(&mut s, "format.orientation", json!({"range": "A1", "angle": -91}), "from -90 to 90");
    s.execute("format.orientation", json!({"range": "A1", "angle": 90})).unwrap();
}

#[test]
fn a_function_category_that_is_no_category_is_refused() {
    let mut s = session();
    let error = s.execute("formula.moreFunctions", json!({"category": 7})).unwrap_err().to_string();
    assert!(error.contains("`category` is text"), "{error}");
    let error = s.execute("formula.functions", json!({"category": "Bogus"})).unwrap_err().to_string();
    assert!(error.contains("unknown category"), "{error}");
    // Left out, More Functions lists the statistical ones.
    let listed = s.execute("formula.moreFunctions", json!({})).unwrap();
    assert!(listed.as_array().is_some_and(|list| !list.is_empty() && list.iter().all(|f| f["category"] == "statistical")), "{listed}");
}

#[test]
fn where_a_call_acts_in_another_form_is_refused_not_taken_as_the_selection() {
    let mut s = session();
    refused(&mut s, "format.bold", json!({"range": 5, "bold": true}), "`range` is cells in A1 notation");
    refused(&mut s, "format.bold", json!({"cell": ["A1"], "bold": true}), "`cell` is cells in A1 notation");
    refused(&mut s, "format.bold", json!({"range": "A1", "sheet": {"name": "Sheet1"}, "bold": true}), "`sheet` is a sheet's name");
    refused(&mut s, "format.bold", json!({"range": "A1", "sheet": true, "bold": true}), "`sheet` is a sheet's name");
    refused(&mut s, "format.bold", json!({"range": "A1", "sheet": -1, "bold": true}), "`sheet` is a sheet's name");
    // clearRules takes `sheet: true` (every rule of the sheet).
    s.execute("conditionalFormat.clearRules", json!({"sheet": true})).unwrap();
}

#[test]
fn a_link_or_a_picture_refuses_text_in_another_form() {
    let mut s = session();
    refused(&mut s, "link.insert", json!({"cell": "A1", "target": "https://example.com", "text": 5}), "`text` is text");
    refused(&mut s, "link.insert", json!({"cell": "A1", "target": "https://example.com", "tooltip": {"text": "x"}}), "`tooltip` is text");
    refused(&mut s, "link.insert", json!({"cell": "A1", "target": "https://example.com", "remove": "yes"}), "`remove` is true or false");
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgAAACAAFUok9dAAAAAElFTkSuQmCC";
    refused(&mut s, "image.insert", json!({"base64": png, "at": "B2", "altText": 5}), "`altText` is text");
    refused(&mut s, "image.insert", json!({"base64": png, "at": "B2", "width": "40"}), "`width` is a number");
}

#[test]
fn a_sort_column_outside_the_range_is_refused_not_clamped() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "A1:B3", "values": [["x", "y"], ["b", 1], ["a", 2]]})).unwrap();
    refused(&mut s, "data.sortAscending", json!({"range": "A1:B3", "column": "D"}), "`column` is a column of A1:B3");
    refused(&mut s, "data.sortDescending", json!({"range": "A1:B3", "column": 5}), "`column` is a column of A1:B3");
    refused(&mut s, "data.sortDescending", json!({"range": "A1:B3", "column": true}), "`column`");
    s.execute("data.sortAscending", json!({"range": "A1:B3", "column": "A"})).unwrap();
}

/// The rule `data.validation` keeps for `range`: its two bounds.
fn bounds(s: &mut Session, params: Value) -> (String, Option<String>) {
    s.execute("data.validation", params).unwrap();
    let rule = state(s).sheet(0).unwrap().validations.last().unwrap().clone();
    (rule.f1, rule.f2)
}

/// A validation rule's bounds are the same written as numbers and as text, and the input they allow
/// passes: a number was dropped, so the rule refused every input.
#[test]
fn a_rules_bounds_are_the_same_as_numbers_and_as_text() {
    let mut s = session();
    let between = |low: Value, high: Value| json!({"range": "B2:B4", "kind": "decimal", "operator": "between", "value": low, "secondValue": high});
    let as_text = bounds(&mut s, between(json!("0"), json!("100")));
    assert_eq!(bounds(&mut s, between(json!(0), json!(100))), as_text);
    assert_eq!(bounds(&mut s, between(json!(0.0), json!(100.0))), as_text);
    assert_eq!(as_text, ("0".to_owned(), Some("100".to_owned())));
    let allows =
        |s: &mut Session, cell: &str, input: &str| s.execute("data.validate", json!({"cell": cell, "input": input})).unwrap()["ok"] == json!(true);
    assert!(allows(&mut s, "B2", "85") && !allows(&mut s, "B2", "101"));
    let one = |bound: Value| json!({"range": "C2", "kind": "whole", "operator": "greaterThan", "value": bound});
    assert_eq!(bounds(&mut s, one(json!(5))), bounds(&mut s, one(json!("5"))));
    assert!(allows(&mut s, "C2", "9") && !allows(&mut s, "C2", "4"));
    assert_eq!(bounds(&mut s, one(json!(-1.5))).0, "-1.5");
    // A date is read as a cell reads it, not as a subtraction; a formula stays one.
    bounds(&mut s, json!({"range": "D2", "kind": "date", "operator": "greaterThanOrEqual", "value": "2026-01-31"}));
    assert!(allows(&mut s, "D2", "2026-02-01") && !allows(&mut s, "D2", "2026-01-30"));
    assert_eq!(bounds(&mut s, json!({"range": "D3", "kind": "date", "operator": "equal", "value": "=DATE(2026,1,31)"})).0, "DATE(2026,1,31)");
    s.execute("range.setValues", json!({"range": "F1", "values": [[10]]})).unwrap();
    assert_eq!(bounds(&mut s, one(json!("=F1"))).0, "F1");
    assert!(allows(&mut s, "C2", "11") && !allows(&mut s, "C2", "9"));
}

/// A bound that is missing or that cannot be read is refused: the rule would refuse every input.
#[test]
fn a_validation_bound_missing_or_unread_is_refused() {
    let mut s = session();
    let rule = |more: Value| {
        let mut params = json!({"range": "B2"});
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        params
    };
    for kind in ["whole", "decimal", "date", "time", "textLength", "list", "custom"] {
        refused(&mut s, "data.validation", rule(json!({"kind": kind})), "missing `value`");
        refused(&mut s, "data.validation", rule(json!({"kind": kind, "value": " "})), "missing `value`");
    }
    refused(&mut s, "data.validation", rule(json!({"kind": "decimal", "value": 0})), "missing `secondValue`");
    refused(&mut s, "data.validation", rule(json!({"kind": "decimal", "operator": "notBetween", "value": 0})), "missing `secondValue`");
    for unread in [json!(true), json!([0]), json!("5 to 10"), json!("many"), json!("\"ten\"")] {
        refused(&mut s, "data.validation", rule(json!({"kind": "decimal", "operator": "lessThan", "value": unread})), "`value` is a number");
    }
    refused(&mut s, "data.validation", rule(json!({"kind": "custom", "value": "=B2>"})), "`value` is a formula");
    refused(&mut s, "data.validation", rule(json!({"kind": "list", "value": "Yes,No", "errorMessage": 5})), "`errorMessage` is text");
    // `any` checks nothing, so it needs no bound.
    s.execute("data.validation", rule(json!({"kind": "any", "inputMessage": "A number"}))).unwrap();
}

/// A text parameter given as another type is refused, never read as empty.
#[test]
fn a_text_parameter_given_as_a_number_is_refused() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "A1:A2", "values": [["7 days"], ["x"]]})).unwrap();
    refused(&mut s, "range.fill", json!({"range": "A1:A2", "input": 5}), "`input` is text");
    refused(&mut s, "edit.replace", json!({"text": "7", "replacement": 8, "all": true}), "`replacement` is text");
    refused(&mut s, "edit.find", json!({"text": 7}), "`text` is text");
    refused(&mut s, "name.define", json!({"name": "Rate", "refersTo": "=A1", "comment": 5}), "`comment` is text");
    refused(&mut s, "data.validate", json!({"cell": "A1", "input": 85}), "`input` is text");
    refused(&mut s, "shape.insert", json!({"at": "C3", "text": 5}), "`text` is text");
    refused(&mut s, "symbol.insert", json!({"cell": "A1", "char": 5}), "`char` is text");
    refused(
        &mut s,
        "conditionalFormat.apply",
        json!({"range": "A1:A2", "rule": {"kind": "dataBar", "min": {"kind": "formula", "value": 5}}}),
        "a formula threshold's `value` is a text",
    );
}

/// A person's merge over part of another takes that one apart (the editor asks first), and the
/// answer says so; cells that hold nothing are not listed as cleared.
#[test]
fn a_merge_answers_the_cells_it_cleared_and_the_merges_it_took_apart() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "F1:H1", "values": [["T", null, "Keep"]]})).unwrap();
    let nothing = s.execute("cell.merge", json!({"range": "F1:G1"})).unwrap();
    assert_eq!(nothing, json!({"cleared": [], "clearedCount": 0, "unmerged": []}));
    let taken = s.execute("cell.merge", json!({"range": "G1:H1"})).unwrap();
    assert_eq!(taken, json!({"cleared": ["H1"], "clearedCount": 1, "unmerged": ["F1:G1"]}));
    // The same range again changes nothing and says so.
    let again = s.execute("cell.merge", json!({"range": "G1:H1"})).unwrap();
    assert_eq!(again, json!({"cleared": [], "clearedCount": 0, "unmerged": []}));
}

/// The default column width has one unit, points: what `column.setDefaultWidth` is given is what
/// `file.inspect` reads. One the sheet cannot have is refused, not cut down.
#[test]
fn the_default_column_width_is_set_and_read_in_points() {
    let mut s = session();
    s.execute("column.setDefaultWidth", json!({"width": 60})).unwrap();
    let read = s.execute("file.inspect", json!({})).unwrap();
    assert_eq!(read["sheets"][0]["defaultColumnWidth"].as_f64(), Some(60.0), "{read}");
    refused(&mut s, "column.setDefaultWidth", json!({"width": 2000}), "1350");
    refused(&mut s, "column.setDefaultWidth", json!({"width": -1}), "1350");
}

/// Text to Columns puts its result where it is told to, on another sheet too, or nowhere: a place that
/// names no cell was taken as the start of the range, and wrote over the text that it split.
///
/// A place on another sheet was refused here for a day. It is not one that names no cell: the declared
/// calls of the command have had it all along (`destination: "Sheet3!B2"`, in the declarations that
/// `kition-sheet-kit` holds apart), and it says plainly which cells are written.
#[test]
fn text_to_columns_refuses_what_it_does_not_read() {
    const COMMAND: &str = "data.textToColumns";
    let mut s = session();
    s.execute("sheet.insert", json!({"name": "Words"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    s.execute("range.setValues", json!({"range": "A1", "values": [["a,b,c"], ["d,e"]]})).unwrap();
    let with = |key: &str, given: Value| {
        let mut params = json!({"range": "A1:A2", "delimiters": [","]});
        params[key] = given;
        params
    };
    refused(&mut s, COMMAND, with("destination", json!("over there")), "`destination` is a cell such as B3");
    refused(&mut s, COMMAND, with("destination", json!(3)), "`destination` is a cell such as B3");
    refused(&mut s, COMMAND, with("destination", json!("Nowhere!B1")), "no sheet named `Nowhere`");
    refused(&mut s, COMMAND, with("destination", json!("XFC1")), "does not fit on the sheet");
    refused(&mut s, COMMAND, with("delimiters", json!(",")), "`delimiters` is a list");
    refused(&mut s, COMMAND, with("delimiters", json!([", "])), "`delimiters` takes one character");
    refused(&mut s, COMMAND, with("delimiters", json!([])), "`delimiters`");
    refused(&mut s, COMMAND, with("other", json!("||")), "`other` takes one character");
    refused(&mut s, COMMAND, with("textQualifier", json!("")), "`textQualifier` takes one character");
    refused(&mut s, COMMAND, with("fixedWidths", json!([2, 0])), "each a whole number from 1");
    refused(&mut s, COMMAND, with("fixedWidths", json!([])), "`fixedWidths`");
    s.execute(COMMAND, with("destination", json!("Sheet1!C1"))).unwrap();
    let read = |s: &Session, range: &str| -> Vec<String> {
        let sheet = s.doc().unwrap().wb.active().unwrap();
        kition_sheet_core::RangeRef::parse(range).unwrap().iter().map(|cell| sheet.value(cell).display()).collect()
    };
    assert_eq!(read(&s, "A1:E2"), ["a,b,c", "", "a", "b", "c", "d,e", "", "d", "e", ""]);
    // On the sheet the place names, and the text and what is beside it stay.
    s.execute(COMMAND, with("destination", json!("Words!B1"))).unwrap();
    assert_eq!(read(&s, "A1:E1"), ["a,b,c", "", "a", "b", "c"]);
    s.execute("sheet.activate", json!({"sheet": "Words"})).unwrap();
    assert_eq!(read(&s, "A1:D2"), ["", "a", "b", "c", "", "d", "e", ""]);
    s.execute("sheet.activate", json!({"sheet": "Sheet1"})).unwrap();
    // Each width is counted from the end of the one before.
    s.execute("cell.set", json!({"cell": "A4", "input": "20261226Rent"})).unwrap();
    s.execute(COMMAND, json!({"range": "A4", "fixedWidths": [4, 2, 2], "destination": "B4"})).unwrap();
    assert_eq!(read(&s, "B4:E4"), ["2026", "12", "26", "Rent"]);
}

/// A freeze's `top` and a selection's `active` that name no cell are refused too.
#[test]
fn a_place_beside_the_range_names_a_cell() {
    let mut s = session();
    refused(&mut s, "view.freezePanes", json!({"cell": "B5", "top": "row 3"}), "`top` is a cell such as B3");
    refused(&mut s, "select.set", json!({"range": "B2:C4", "active": 7}), "`active` is a cell such as B3");
}

/// A part that begins like a formula and is none stays the text it was: the cell was emptied, with
/// what was in it, and the command said that all was well.
#[test]
fn a_split_part_that_is_no_formula_is_text() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "A1:D1", "values": [["ok,=1+,=1+2", "old", "older", "beside"]]})).unwrap();
    s.execute("data.textToColumns", json!({"range": "A1", "delimiters": [","]})).unwrap();
    let sheet = s.doc().unwrap().wb.active().unwrap();
    let read = |cell: &str| sheet.cell(kition_sheet_core::CellRef::parse(cell).unwrap()).unwrap();
    assert_eq!((read("A1").value.display(), read("B1").value.display()), ("ok".into(), "=1+".into()));
    assert!(read("B1").formula.is_none() && read("C1").formula.is_some());
    assert_eq!((read("C1").value.display(), read("D1").value.display()), ("3".into(), "beside".into()));
}

/// The values of a range named are for its cells: more of them wrote the cells beside it. From one
/// cell they take as many as they are, and none is left out at the edge of the sheet.
#[test]
fn values_stay_in_the_range_named() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "A1", "values": [["a", "b", "beside"], ["under", "e", "f"]]})).unwrap();
    for values in [json!([["x", "y", "z"]]), json!([["x", "y"], ["z"]]), json!([["x"], ["y"]])] {
        refused(&mut s, "range.setValues", json!({"range": "A1:B1", "values": values}), "more than A1:B1 has");
    }
    // Of several areas the values took the first, and the cells beside it.
    refused(&mut s, "range.setValues", json!({"range": "A1,C1", "values": [["x", "y", "z"]]}), "for one range");
    refused(&mut s, "range.setValues", json!({"range": "Sheet1!A1,C1", "values": [["x"]]}), "for one range");
    refused(&mut s, "range.setValues", json!({"range": "XFD1", "values": [["x", "y"]]}), "do not fit on the sheet from XFD1");
    refused(&mut s, "range.setValues", json!({"range": "A1048576", "values": ["x", "y"]}), "do not fit on the sheet from A1048576");
    for (range, values, cells) in
        [("A1:B1", json!([["x", "y"]]), 2), ("A1:C2", json!([["x"], ["y", "z"]]), 3), ("B1", json!([["x", "y"], ["z", "w"]]), 4)]
    {
        assert_eq!(s.execute("range.setValues", json!({"range": range, "values": values})).unwrap(), json!({"cells": cells}), "{range}");
    }
}

/// What an object of the kind cannot hold is refused and named, and nothing is drawn: a chart's data
/// asks for `kind: "chart"`, and a chart and a picture take no text and no look of a shape.
#[test]
fn what_a_kind_does_not_hold_is_refused_and_nothing_is_drawn() {
    let mut s = session();
    let frame = json!({"x": 20, "y": 20, "width": 200, "height": 100});
    let chart = json!({"kind": "pie", "title": "Share", "categories": ["A", "B"], "series": [{"name": "S", "values": [1, 2]}]});
    let words = json!({"paragraphs": [{"runs": [{"text": "Sales"}]}]});
    let white = json!({"color": {"rgb": "#FFFFFF"}});
    refused(&mut s, "drawing.insert", json!({"chart": chart, "frame": frame}), "`chart` is for `kind: \"chart\"`");
    refused(&mut s, "drawing.insert", json!({"kind": "shape", "chart": chart, "frame": frame}), "`chart` is for `kind: \"chart\"`");
    refused(&mut s, "drawing.insert", json!({"kind": "chart", "chart": chart, "text": words, "frame": frame}), "`chart.title`");
    refused(&mut s, "drawing.insert", json!({"kind": "chart", "chart": chart, "fill": white, "frame": frame}), "a chart takes no `fill`");
    refused(&mut s, "drawing.insert", json!({"kind": "picture", "picture": {"path": "a.png"}, "text": words}), "`picture.description`");
    assert_eq!(s.execute("drawing.describe", json!({})).unwrap()["objects"], json!([]));
}

/// A table on a sheet is made of cells, not a drawing object: `drawing.insert` takes none, with or
/// without a frame and whatever its `table` holds, and names the command that makes one.
#[test]
fn a_table_is_made_of_cells_and_never_drawn_as_a_shape() {
    let mut s = session();
    let frame = json!({"x": 20, "y": 20, "width": 200, "height": 100});
    let tables = [None, Some(json!({"cells": [["Item", "Amount"], ["Pear", "3"]]})), Some(json!("Sales")), Some(Value::Null)];
    for table in tables {
        for framed in [false, true] {
            let mut params = json!({"kind": "table"});
            if framed {
                params["frame"] = frame.clone();
            }
            if let Some(table) = &table {
                params["table"] = table.clone();
            }
            refused(&mut s, "drawing.insert", params, "table.insert");
        }
    }
    // Nor is one given without its kind made a plain shape.
    refused(&mut s, "drawing.insert", json!({"frame": frame, "table": {"cells": [["Item"], ["Pear"]]}}), "table.insert");
    assert_eq!(s.execute("drawing.describe", json!({})).unwrap()["objects"], json!([]));
    s.execute("drawing.insert", json!({"frame": frame, "text": "Total"})).unwrap();
}
