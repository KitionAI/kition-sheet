//! What a readout answers goes back, unchanged, to the command that writes it, and then reads
//! the same: a cell's style (`cell.get` to `format.set`: font, fill, borders, alignment, number
//! format, protection), every kind of conditional format (`conditionalFormat.manageRules` to
//! `conditionalFormat.apply`, its `style` included) and comment threads (`comment.list` to
//! `comment.add`, `comment.addNote` and `comment.resolve`).

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

fn style(s: &mut Session, cell: &str) -> Json {
    s.execute("cell.get", json!({"cell": cell})).unwrap()["style"].clone()
}

#[test]
fn a_cells_style_read_goes_back_to_format_cells_unchanged() {
    let mut s = session();
    s.execute("cell.set", json!({"cell": "B2", "input": "1234.5"})).unwrap();
    s.execute(
        "format.set",
        json!({"range": "B2", "style": {
            "font": {"fontFamily": "Georgia", "fontSize": 13.5, "bold": true, "italic": true, "underline": "double", "strikethrough": "single", "color": {"theme": "accent2"}},
            "fill": {"pattern": {"preset": "largeGrid", "fg": { "rgb": "#FFC7CE" }, "bg": {"theme": "light2"}}},
            "align": {"horizontal": "center", "vertical": "top", "wrap": true, "indentLevel": 2, "rotation": 45},
            "numberFormat": "#,##0.00;[Red]-#,##0.00",
            "protection": {"locked": false, "hidden": true}
        }}),
    )
    .unwrap();
    s.execute("format.borders", json!({"range": "B2", "preset": "outside", "style": "mediumDashDot", "color": { "rgb": "#00B050" }})).unwrap();
    s.execute("format.borders", json!({"range": "B2", "preset": "diagonalUp", "style": "hair"})).unwrap();
    s.execute("format.superscript", json!({"range": "B2"})).unwrap();
    let read = style(&mut s, "B2");
    assert_ne!(read, style(&mut s, "Z99"), "the fixture is formatted");
    // Onto an unformatted cell, and back onto the cell itself once its formats are cleared.
    s.execute("format.set", json!({"range": "D4", "style": read})).unwrap();
    assert_eq!(style(&mut s, "D4"), read);
    s.execute("edit.clearFormats", json!({"range": "B2"})).unwrap();
    assert_eq!(style(&mut s, "B2"), style(&mut s, "Z99"), "cleared");
    s.execute("format.set", json!({"range": "B2", "style": read})).unwrap();
    assert_eq!(style(&mut s, "B2"), read);
}

fn rules(s: &mut Session) -> Json {
    s.execute("conditionalFormat.manageRules", json!({})).unwrap()["rules"].clone()
}

#[test]
fn every_conditional_format_rule_read_goes_back_to_apply_unchanged() {
    let mut s = session();
    s.execute("range.setValues", json!({"range": "A1", "values": [[1], [2], [3], [4], [5], [6]]})).unwrap();
    let formatted = json!({"fill": {"color": { "rgb": "#FFC7CE" }}, "font": {"color": {"theme": "accent2"}, "bold": true, "italic": true, "strikethrough": "single"}, "borders": {"bottom": {"style": "thin", "color": { "rgb": "#9C0006" }}}});
    let given = [
        json!({"kind": "cellValue", "operator": "between", "value": 2, "secondValue": "5", "style": formatted}),
        json!({"kind": "cellValue", "operator": "greaterThanOrEqual", "value": "=$B$1", "preset": "greenFillDarkGreenText"}),
        json!({"kind": "expression", "formula": "MOD(A1,2)=0", "style": formatted}),
        json!({"kind": "containsText", "text": "x", "preset": "redText"}),
        json!({"kind": "notContainsText", "text": "y", "preset": "yellowFillDarkYellowText"}),
        json!({"kind": "beginsWith", "text": "a", "preset": "redBorder"}),
        json!({"kind": "endsWith", "text": "z", "style": formatted}),
        json!({"kind": "blanks", "style": formatted}),
        json!({"kind": "noBlanks", "preset": "lightRedFill"}),
        json!({"kind": "errors", "style": formatted}),
        json!({"kind": "noErrors", "style": formatted}),
        json!({"kind": "duplicate", "style": formatted}),
        json!({"kind": "unique", "style": formatted}),
        json!({"kind": "top", "bottom": true, "percent": true, "count": 0.5, "style": formatted}),
        json!({"kind": "top", "count": 3, "style": formatted}),
        json!({"kind": "aboveAverage", "below": true, "style": formatted}),
        json!({"kind": "timePeriod", "period": "last7Days", "style": formatted}),
        json!({"kind": "colorScale", "stops": [{"threshold": {"kind": "min"}, "color": { "rgb": "#F8696B" }}, {"threshold": {"kind": "percentile", "value": 0.5}, "color": {"theme": "accent1"}}, {"threshold": {"kind": "max"}, "color": { "rgb": "#63BE7B" }}]}),
        json!({"kind": "colorScale", "stops": [{"threshold": {"kind": "min"}, "color": { "rgb": "#FFFFFF" }}, {"threshold": {"kind": "max"}, "color": { "rgb": "#5A8AC6" }}]}),
        json!({"kind": "dataBar", "min": {"kind": "number", "value": 1}, "max": {"kind": "percent", "value": 0.9}, "color": { "rgb": "#638EC6" }, "gradient": false, "showValue": false}),
        json!({"kind": "iconSet", "set": "3Arrows", "thresholds": [{"kind": "percent", "value": 0}, {"kind": "percentile", "value": 0.25}, {"kind": "formula", "value": "$B$2"}], "reverse": true, "showValue": false}),
    ];
    for rule in given {
        s.execute("conditionalFormat.clearRules", json!({"sheet": true})).unwrap();
        s.execute("conditionalFormat.apply", json!({"range": "A1:A6", "rule": rule})).unwrap();
        let read = rules(&mut s);
        assert_eq!(read.as_array().map(Vec::len), Some(1), "{rule}: {read}");
        let (ranges, back) = (read[0]["ranges"].clone(), read[0]["rule"].clone());
        s.execute("conditionalFormat.clearRules", json!({"sheet": true})).unwrap();
        s.execute("conditionalFormat.apply", json!({"range": ranges[0], "rule": back}))
            .unwrap_or_else(|e| panic!("{rule} read as {back} does not go back: {e}"));
        assert_eq!(rules(&mut s), read, "{rule}");
    }
}

fn threads(s: &mut Session) -> Json {
    s.execute("comment.list", json!({})).unwrap()
}

/// The threads as read, without each comment's `created` and the threads' and comments' ids: a
/// comment written again is written now, a second later when a second boundary falls inside the
/// test (comments-by-hand-1216, plan section 5.2 D1), and is a new comment, with an id of its own.
fn threads_without_times(s: &mut Session) -> Json {
    let mut read = threads(s);
    for thread in read.as_array_mut().unwrap() {
        thread.as_object_mut().unwrap().remove("id");
        for comment in thread["comments"].as_array_mut().unwrap() {
            comment.as_object_mut().unwrap().remove("created");
            comment.as_object_mut().unwrap().remove("id");
        }
    }
    read
}

#[test]
fn comment_threads_read_go_back_to_the_comment_commands_unchanged() {
    let mut s = session();
    s.execute("cell.set", json!({"cell": "B2", "input": "Price"})).unwrap();
    s.execute("comment.add", json!({"cell": "B2", "body": "Is this right?\nSecond line", "author": "Ann"})).unwrap();
    s.execute("comment.reply", json!({"cell": "B2", "body": "Yes", "author": "Bob"})).unwrap();
    s.execute("comment.resolve", json!({"cell": "B2"})).unwrap();
    s.execute("comment.addNote", json!({"cell": "D5", "body": "A note", "author": "Cy"})).unwrap();
    let read = threads(&mut s);
    assert_eq!(read.as_array().map(Vec::len), Some(2), "{read}");
    let read_without_times = threads_without_times(&mut s);
    s.execute("comment.delete", json!({"range": "A1:Z99"})).unwrap();
    assert_eq!(threads(&mut s), json!([]), "deleted");
    for thread in read.as_array().unwrap() {
        let command = if thread["note"] == json!(true) { "comment.addNote" } else { "comment.add" };
        for comment in thread["comments"].as_array().unwrap() {
            s.execute(command, json!({"anchor": thread["anchor"], "body": comment["body"], "author": comment["author"], "name": comment["name"]}))
                .unwrap();
        }
        if thread["resolved"] == json!(true) {
            s.execute("comment.resolve", json!({"anchor": thread["anchor"]})).unwrap();
        }
    }
    assert_eq!(threads_without_times(&mut s), read_without_times);
}
