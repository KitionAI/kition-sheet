//! A button the sheet has nothing for is grey: Show Detail and Hide Detail without a group, Ink to Shape without a pen
//! stroke. They used to be offered and then failed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// Which of the commands the editor offers.
fn offered(doc: &SheetDocument, commands: &[&'static str]) -> Vec<&'static str> {
    let off = doc.disabled_commands();
    commands.iter().copied().filter(|id| !off.iter().any(|command| command == id)).collect()
}

const DETAIL: [&str; 2] = ["data.showDetail", "data.hideDetail"];

#[test]
fn detail_is_offered_while_the_sheet_has_a_group() {
    let mut doc = SheetDocument::create("Groups.xlsx", 0, 0).unwrap();
    run(&mut doc, "range.setValues", json!({ "range": "A1", "values": [["Item", "Count"], ["Pens", 4], ["Ink", 2], ["Paper", 9]] }));
    run(&mut doc, "row.setHeight", json!({ "rows": "1:2", "height": 30 }));
    assert_eq!(offered(&doc, &DETAIL), [""; 0], "no row or column is in a group");

    for lines in [json!({ "rows": "2:3" }), json!({ "cols": "B:C" })] {
        run(&mut doc, "data.group", lines.clone());
        assert_eq!(offered(&doc, &DETAIL), DETAIL, "{lines}");
        // Another sheet has none.
        run(&mut doc, "sheet.insert", json!({}));
        assert_eq!(offered(&doc, &DETAIL), [""; 0]);
        run(&mut doc, "sheet.activate", json!({ "sheet": 0 }));
        // Hidden, the group can be shown again.
        run(&mut doc, "data.hideDetail", lines.clone());
        assert_eq!(offered(&doc, &DETAIL), DETAIL, "{lines}");
        run(&mut doc, "data.showDetail", lines.clone());
        run(&mut doc, "data.ungroup", lines);
        assert_eq!(offered(&doc, &DETAIL), [""; 0]);
    }
}

#[test]
fn ink_to_shape_is_offered_while_the_sheet_has_ink() {
    const COMMAND: [&str; 1] = ["ink.toShape"];
    let mut doc = SheetDocument::create("Ink.xlsx", 0, 0).unwrap();
    run(&mut doc, "shape.insert", json!({ "kind": "rectangle", "at": "D2" }));
    assert_eq!(offered(&doc, &COMMAND), [""; 0], "a shape is no pen stroke");
    run(&mut doc, "ink.stroke", json!({ "points": [[20, 20], [120, 24]] }));
    assert_eq!(offered(&doc, &COMMAND), COMMAND);
    run(&mut doc, "ink.toShape", json!({}));
    assert_eq!(offered(&doc, &COMMAND), [""; 0], "the stroke is a shape now");
}

/// An agent names the lines or the stroke it means and is told why one cannot be used: nothing is grey in its list.
#[test]
fn an_agent_is_offered_them_always() {
    let mut doc = SheetDocument::create("Agent.xlsx", 0, 0).unwrap();
    let commands = [DETAIL[0], DETAIL[1], "ink.toShape"];
    assert!(doc.agent_commands().iter().filter(|command| commands.contains(&command.id.as_str())).all(|command| command.enabled));
    let refused = doc.execute("data.hideDetail", json!({ "rows": "2:3" })).unwrap_err();
    assert!(refused.contains("in no group"), "{refused}");
}
