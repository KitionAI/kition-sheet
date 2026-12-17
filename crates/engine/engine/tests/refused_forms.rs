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
