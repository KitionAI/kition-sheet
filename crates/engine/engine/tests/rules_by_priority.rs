//! Manage Rules lists the conditional formats of a sheet as they take effect, the one that wins first, in whatever order
//! the file has them: a rule deleted or moved there leaves the colours of the cells it does not format as they were.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::io::{Cursor, Read, Write};

use kition_sheet_core::CellRef;
use kition_sheet_engine::cf::CfCache;
use kition_sheet_engine::io::{open_bytes, save_bytes};
use kition_sheet_engine::{Origin, Session};
use kition_sheet_model::{Color, Workbook};
use serde_json::{Value, json};

fn run(session: &mut Session, command: &str, params: Value) -> Value {
    session.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

/// 1 to 10 in A1:A10. Above 5 red is written first and above 1 green second, but green has the better priority.
/// A rule on C1:C3, which are no others' cells, is between them.
fn file() -> Vec<u8> {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({ "range": "A1", "values": (1..=10).map(|n| [n]).collect::<Vec<_>>() }));
    for (range, above, color) in [("A1:A10", "1", "#00FF00"), ("C1:C3", "0", "#0000FF"), ("A1:A10", "5", "#FF0000")] {
        let style = json!({ "fill": { "color": { "rgb": color } } });
        run(
            &mut s,
            "conditionalFormat.apply",
            json!({ "range": range, "rule": { "kind": "cellValue", "operator": "greaterThan", "value": above, "style": style } }),
        );
    }
    let written = save_bytes(&s.doc().unwrap().wb, "Rules.xlsx").unwrap();
    let mut from = zip::ZipArchive::new(Cursor::new(written)).unwrap();
    let mut to = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for at in 0..from.len() {
        let mut part = from.by_index(at).unwrap();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).unwrap();
        if part.name() == "xl/worksheets/sheet1.xml" {
            let text = String::from_utf8(bytes).unwrap();
            assert_eq!((text.matches("priority=\"1\"").count(), text.matches("priority=\"3\"").count()), (1, 1), "{text}");
            bytes = text.replace("priority=\"1\"", "priority=\"9\"").replace("priority=\"3\"", "priority=\"1\"").into_bytes();
        }
        to.start_file(part.name(), zip::write::SimpleFileOptions::default()).unwrap();
        to.write_all(&bytes).unwrap();
    }
    to.finish().unwrap().into_inner()
}

/// The colour that the rules give each of A1:A10: green, red or none.
fn colours(wb: &Workbook) -> String {
    let mut rules = CfCache::new();
    let fill = |row| rules.look(wb, 0, CellRef::new(row, 0)).and_then(|look| look.style).map(|style| style.fill.fg);
    let letter = |color| match color {
        None => '-',
        Some(Color::Rgb(0x00FF00)) => 'G',
        Some(Color::Rgb(0xFF0000)) => 'R',
        Some(other) => panic!("{other:?}"),
    };
    (0..10).map(fill).map(letter).collect()
}

/// The workbook of `file`, opened.
fn opened(file: &[u8]) -> Session {
    let mut s = Session::new();
    run(&mut s, "file.open", json!({ "name": "Rules.xlsx", "base64": kition_sheet_engine::io::base64_encode(file) }));
    s
}

/// The listed rules, each by its cells and the number it compares with.
fn listed(s: &mut Session) -> Vec<String> {
    let rules = run(s, "conditionalFormat.manageRules", json!({}));
    let text = |value: &Value| value.to_string().trim_matches('"').to_owned();
    rules["rules"].as_array().unwrap().iter().map(|rule| format!("{} > {}", text(&rule["ranges"][0]), text(&rule["rule"]["value"]))).collect()
}

const GREEN: &str = "A1:A10 > 1";
const OTHER: &str = "C1:C3 > 0";
const RED: &str = "A1:A10 > 5";

#[test]
fn the_rule_that_wins_is_listed_first_whatever_the_order_in_the_file() {
    let mut s = opened(&file());
    let stored: Vec<u32> = s.doc().unwrap().wb.sheets[0].cond_formats.iter().map(|rule| rule.priority).collect();
    assert_eq!(stored, [9, 2, 1], "the file has them in another order");
    assert_eq!(colours(&s.doc().unwrap().wb), "-GGGGGGGGG");
    assert_eq!(listed(&mut s), [GREEN, OTHER, RED]);
}

#[test]
fn a_rule_of_other_cells_is_deleted_and_moved_without_changing_these() {
    for (change, after) in [
        (json!({ "delete": 1 }), vec![GREEN, RED]),
        (json!({ "moveUp": 1 }), vec![OTHER, GREEN, RED]),
        (json!({ "moveDown": 1 }), vec![GREEN, RED, OTHER]),
    ] {
        for by in [Origin::person("bo"), Origin::agent("ada")] {
            let mut s = opened(&file());
            s.execute_as("conditionalFormat.manageRules", change.clone(), &by).unwrap();
            assert_eq!(listed(&mut s), after, "{change}");
            assert_eq!(colours(&s.doc().unwrap().wb), "-GGGGGGGGG", "{change}");
            let saved = save_bytes(&s.doc().unwrap().wb, "Rules.xlsx").unwrap();
            assert_eq!(colours(&open_bytes("Rules.xlsx", &saved).unwrap().0), "-GGGGGGGGG", "{change}, in the saved file");
            assert_eq!(listed(&mut opened(&saved)), after, "{change}, in the saved file");
        }
    }
}

#[test]
fn a_rule_moved_over_another_wins() {
    let mut s = opened(&file());
    for from in [2, 1] {
        run(&mut s, "conditionalFormat.manageRules", json!({ "moveUp": from }));
    }
    assert_eq!(listed(&mut s), [RED, GREEN, OTHER]);
    assert_eq!(colours(&s.doc().unwrap().wb), "-GGGGRRRRR");
}
