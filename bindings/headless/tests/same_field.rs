//! Same-field decision.
//! An absolute assignment holds the observed value it replaces, including removal.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use serde_json::{Value, json};

fn check(result: &Result<Value, Value>, before: &[u8], after: &[u8], label: &str, failures: &mut Vec<String>) {
    if !result.as_ref().is_err_and(|error| error["error"]["code"] == "conflict" && error["conflicts"].to_string().contains("changed")) {
        failures.push(format!("{label}: expected changed, got {result:?}"));
    }
    if before != after {
        failures.push(format!("WRONG_WRITE {label}: replaced colleague value"));
    }
}

#[tokio::test]
async fn scalar_chart_assignments_hold_every_replaced_field() {
    let mut failures = Vec::new();
    for (field, agent, colleague) in [
        ("title", json!("Agent"), json!("Colleague")),
        ("legend", json!("top"), json!("none")),
        ("dataLabels", json!(false), json!(true)),
        ("gridlines", json!(true), json!(false)),
        ("kind", json!("line"), json!("area")),
        ("style", json!(3), json!(8)),
        ("xTitle", json!("Agent"), json!("Colleague")),
        ("yTitle", json!("Agent"), json!("Colleague")),
        ("totals", json!([0]), json!([1])),
        ("at", json!("C3"), json!("D4")),
        ("width", json!(400), json!(350)),
        ("height", json!(300), json!(250)),
        ("dx", json!(4), json!(8)),
        ("dy", json!(4), json!(8)),
    ] {
        let fixture = Fixture::new();
        fixture.colleague(&[("chart.insert", json!({"range":"A1:C4","kind":if field == "totals" {"waterfall"} else {"column"},"title":"Original"}))]);
        let basis = fixture.basis().await;
        fixture.colleague(&[("chart.set", json!({"chart":"drawing:1",field:colleague}))]);
        let before = fixture.bytes();
        let result = fixture.run(basis, "chart.set", json!({"chart":"drawing:1",field:agent})).await;
        check(&result, &before, &fixture.bytes(), &format!("chart.set/{field}"), &mut failures);
        fixture.shutdown().await;
    }
    // Quick layouts are the editor's; an agent sets each element with drawing.chart.
    let fixture = Fixture::new();
    fixture.colleague(&[("chart.insert", json!({"range":"A1:C4","kind":"column","title":"Original"}))]);
    fixture.assert_withheld("chart.quickLayout", json!({"chart":"drawing:1","layout":1}), Some("drawing.chart")).await;
    fixture.shutdown().await;
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn cell_name_style_table_rule_and_view_assignments_hold_the_replaced_values() {
    let mut failures = Vec::new();
    for (command, agent, other_command, other) in [
        ("range.setValues", json!({"range":"B2","values":[["42"]]}), "range.setValues", json!({"range":"B2","values":[["99"]]})),
        ("range.setValues", json!({"range":"B2","values":[[42]]}), "range.setValues", json!({"range":"B2","values":[["99"]]})),
        ("edit.clearContents", json!({"range":"B2"}), "range.setValues", json!({"range":"B2","values":[["99"]]})),
        ("name.define", json!({"name":"Existing","refersTo":"=42"}), "name.define", json!({"name":"Existing","refersTo":"=99"})),
        ("name.delete", json!({"name":"Existing"}), "name.define", json!({"name":"Existing","refersTo":"=99"})),
        ("style.add", json!({"name":"ExistingStyle","fromCell":"B2"}), "style.add", json!({"name":"ExistingStyle","fromCell":"C2"})),
        (
            "table.newStyle",
            json!({"name":"ExistingTableStyle","replace":"ExistingTableStyle","elements":{"wholeTable":{"italic":true}}}),
            "table.newStyle",
            json!({"name":"ExistingTableStyle","replace":"ExistingTableStyle","elements":{"wholeTable":{"bold":true}}}),
        ),
        ("table.bandedRows", json!({"table":"Sales","bandedRows":true}), "table.bandedRows", json!({"table":"Sales","bandedRows":false})),
        ("table.bandedColumns", json!({"table":"Sales","bandedColumns":false}), "table.bandedColumns", json!({"table":"Sales","bandedColumns":true})),
        ("table.firstColumn", json!({"table":"Sales","firstColumn":false}), "table.firstColumn", json!({"table":"Sales","firstColumn":true})),
        ("table.lastColumn", json!({"table":"Sales","lastColumn":false}), "table.lastColumn", json!({"table":"Sales","lastColumn":true})),
        ("table.filterButton", json!({"table":"Sales","filterButton":true}), "table.filterButton", json!({"table":"Sales","filterButton":false})),
        (
            "data.validation",
            json!({"range":"B2","kind":"whole","value":"1","secondValue":"10"}),
            "data.validation",
            json!({"range":"B2","kind":"whole","value":"2","secondValue":"20"}),
        ),
        ("conditionalFormat.manageRules", json!({"delete":0}), "conditionalFormat.manageRules", json!({"moveDown":0})),
        ("view.gridlines", json!({"showGridlines":true}), "view.gridlines", json!({"showGridlines":false})),
        ("view.headings", json!({"showHeadings":true}), "view.headings", json!({"showHeadings":false})),
        ("view.zoom", json!({"zoom":1.1}), "view.zoom", json!({"zoom":1.5})),
    ] {
        let fixture = Fixture::new();
        fixture.colleague(&[
            ("name.define", json!({"name":"Existing","refersTo":"=1"})),
            ("format.fontSize", json!({"range":"C2","fontSize":24})),
            ("style.add", json!({"name":"ExistingStyle","fromCell":"B2"})),
            ("table.newStyle", json!({"name":"ExistingTableStyle","elements":{}})),
            ("table.insert", json!({"range":"A1:C4","name":"Sales","header":true})),
            ("conditionalFormat.apply", json!({"range":"B2","rule":{"kind":"blanks"}})),
            ("conditionalFormat.apply", json!({"range":"C3","rule":{"kind":"blanks"}})),
        ]);
        let basis = fixture.basis().await;
        let mut agent = agent.clone();
        if agent.get("table").is_some() {
            agent["table"] = json!(fixture.table("Sales"));
        }
        fixture.colleague(&[(other_command, other)]);
        let before = fixture.bytes();
        let result = fixture.run(basis, command, agent.clone()).await;
        check(&result, &before, &fixture.bytes(), &format!("{command} {agent}"), &mut failures);
        fixture.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let fixture = Fixture::new();
    fixture.assert_withheld("range.fill", json!({"range":"B2:B3","input":"42"}), Some("range.setValues")).await;
    for command in ["format.bold", "format.fontSize", "format.color", "format.numberFormat"] {
        fixture.assert_withheld(command, json!({"range":"B2"}), Some("format.set")).await;
    }
    for command in ["page.orientation", "page.headerFooter", "page.scaleToFit"] {
        fixture.assert_withheld(command, json!({}), Some("page.pageSetup")).await;
    }
    fixture.assert_withheld("theme.fonts", json!({"major":"Kition Mono"}), Some("theme.set")).await;
    fixture.shutdown().await;
}

#[tokio::test]
async fn custom_view_restore_holds_the_zoom_and_panes_it_replaces() {
    let mut failures = Vec::new();
    for change in ["zoom", "panes", "unrelated"] {
        let fixture = Fixture::new();
        fixture.colleague(&[("view.customViews", json!({"save":"Work"}))]);
        let basis = fixture.basis().await;
        fixture.colleague(&[match change {
            "zoom" => ("view.zoom", json!({"zoom":1.5})),
            "panes" => ("view.freezeRows", json!({"cell":"A5"})),
            _ => ("range.setValues", json!({"range":"Z20","values":[["colleague"]]})),
        }]);
        let before = fixture.bytes();
        let result = fixture.run(basis, "view.customViews", json!({"show":"Work"})).await;
        if change == "unrelated" {
            if result.is_err() {
                failures.push(format!("custom view/{change}: {result:?}"));
            }
        } else {
            check(&result, &before, &fixture.bytes(), &format!("custom view/{change}"), &mut failures);
        }
        fixture.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn object_deletion_holds_the_content_it_removes() {
    let mut failures = Vec::new();
    for command in ["drawing.delete"] {
        let fixture = Fixture::new();
        fixture.colleague(&[("chart.insert", json!({"range":"A1:C4","kind":"column","title":"Original"}))]);
        let basis = fixture.basis().await;
        fixture.colleague(&[("chart.set", json!({"chart":"drawing:1","title":"Colleague"}))]);
        let before = fixture.bytes();
        let params = match command {
            "chart.delete" => json!({"chart":"drawing:1"}),
            "object.delete" => json!({"kind":"chart","id":"drawing:1"}),
            _ => json!({"ids":["drawing:1"]}),
        };
        let result = fixture.run(basis, command, params).await;
        check(&result, &before, &fixture.bytes(), command, &mut failures);
        fixture.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let fixture = Fixture::new();
    fixture.colleague(&[("chart.insert", json!({"range":"A1:C4","kind":"column","title":"Original"}))]);
    fixture.assert_withheld("chart.delete", json!({"chart":"drawing:1"}), Some("drawing.delete")).await;
    fixture.assert_withheld("object.delete", json!({"kind":"chart","id":"drawing:1"}), Some("drawing.delete")).await;
    fixture.shutdown().await;
}

#[tokio::test]
async fn ink_conversion_holds_the_fill_it_replaces() {
    // same-field decision: conversion assigns fill from the line color.
    let mut failures = Vec::new();
    for explicit in [true, false] {
        let fixture = Fixture::new();
        fixture.colleague(&[("ink.stroke", json!({"points":[[20,20],[60,60]],"color":{"rgb":"#654321"}}))]);
        let basis = fixture.basis().await;
        // The stroke the conversion takes its pen from: an outside change of its width.
        let (observed, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &fixture.bytes()).unwrap();
        fixture.colleague_rewrite(|workbook| workbook.sheet_mut(0).unwrap().shapes[0].ink[0].width = 7.0);
        let (outside, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &fixture.bytes()).unwrap();
        assert_ne!(
            outside.sheet(0).unwrap().shapes[0].ink,
            observed.sheet(0).unwrap().shapes[0].ink,
            "the outside field must actually change in the saved file"
        );
        let before = fixture.bytes();
        let params = if explicit { json!({"id":"drawing:1"}) } else { json!({}) };
        let result = fixture.run(basis, "ink.toShape", params).await;
        check(&result, &before, &fixture.bytes(), &format!("ink conversion fill/{explicit}"), &mut failures);
        fixture.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn theme_font_assignment_preserves_the_other_font() {
    let fixture = Fixture::new();
    fixture.assert_withheld("theme.fonts", json!({"major":"Kition Serif"}), Some("theme.set")).await;
    fixture.shutdown().await;
}

/// An agent names a table by the id sheet_inspect lists, never by its name; table.insert answers
/// the new table's id.
#[tokio::test]
async fn an_agent_names_a_table_by_its_id() {
    let fixture = Fixture::new();
    fixture.colleague(&[("table.insert", json!({"range":"A1:C4","name":"Sales","header":true}))]);
    let sales = fixture.table("Sales");
    assert!(sales.starts_with("table:"), "{sales}");
    let basis = fixture.basis().await;
    let refused = fixture.run(basis.clone(), "table.bandedRows", json!({"table":"Sales","bandedRows":false})).await.expect_err("a name");
    assert!(refused.to_string().contains("such as \\\"table:") && refused.to_string().contains("tables[].id"), "{refused}");
    fixture.run(basis, "table.bandedRows", json!({"table":sales,"bandedRows":false})).await.expect("the id");
    let basis = fixture.basis().await;
    let made = fixture.run(basis, "table.insert", json!({"range":"F1:G3","name":"Other","header":true})).await.expect("insert");
    let answer = made.to_string();
    assert!(answer.contains(&fixture.table("Other")), "{answer}");
    fixture.shutdown().await;
}
