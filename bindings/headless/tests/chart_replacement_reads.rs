//! Same-field decision protects replaced values.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod independent_common;

use independent_common::Fixture;
use kition_kit::KitDocument;
use serde_json::json;

#[tokio::test]
async fn replaced_chart_fields_and_preserved_defaults_refuse_outside_changes() {
    let mut wrong = Vec::new();
    for (command, params, other_command, other_params, required) in [
        (
            "chart.addElement",
            json!({"chart":"drawing:1","element":"legend","shown":false}),
            "chart.set",
            json!({"chart":"drawing:1","legend":"top"}),
            true,
        ),
        (
            "chart.addElement",
            json!({"chart":"drawing:1","element":"dataLabels","shown":false}),
            "chart.set",
            json!({"chart":"drawing:1","dataLabels":true}),
            true,
        ),
        (
            "chart.addElement",
            json!({"chart":"drawing:1","element":"gridlines","shown":true}),
            "chart.set",
            json!({"chart":"drawing:1","gridlines":false}),
            true,
        ),
        (
            "chart.addElement",
            json!({"chart":"drawing:1","element":"title","shown":false}),
            "chart.set",
            json!({"chart":"drawing:1","title":"Outside"}),
            true,
        ),
        (
            "chart.addElement",
            json!({"chart":"drawing:1","element":"axisTitles","shown":false}),
            "chart.set",
            json!({"chart":"drawing:1","xTitle":"Outside"}),
            true,
        ),
        ("chart.changeType", json!({"chart":"drawing:1","kind":"line"}), "chart.set", json!({"chart":"drawing:1","kind":"area"}), true),
        ("chart.selectData", json!({"chart":"drawing:1","range":"A1:C4"}), "chart.selectData", json!({"chart":"drawing:1","range":"A1:B4"}), true),
        ("chart.set", json!({"chart":"drawing:1","title":"Updated"}), "chart.set", json!({"chart":"drawing:1","title":"Outside"}), true),
        ("chart.set", json!({"chart":"drawing:1","legend":"bottom"}), "chart.set", json!({"chart":"drawing:1","legend":"none"}), true),
        ("chart.addElement", json!({"chart":"drawing:1","element":"title"}), "chart.set", json!({"chart":"drawing:1","title":"Outside"}), true),
        ("chart.addElement", json!({"chart":"drawing:1","element":"axisTitles"}), "chart.set", json!({"chart":"drawing:1","xTitle":"Outside"}), true),
        ("chart.selectData", json!({"chart":"drawing:1","range":"A1:C4"}), "cell.set", json!({"cell":"B2","input":"77"}), true),
    ] {
        let fixture = Fixture::new();
        fixture.colleague(&[("chart.insert", json!({"range":"A1:C4","kind":"column","title":"Original"}))]);
        let basis = fixture.basis().await;
        fixture.colleague(&[(other_command, other_params.clone())]);
        let outside = fixture.bytes();
        let result = fixture.run(basis, command, params.clone()).await;
        // same-field decision: replacing a value holds the observed value.
        if required {
            if !result.as_ref().is_err_and(|error| error["error"]["code"] == "conflict" && error["conflicts"].to_string().contains("changed")) {
                wrong.push(format!("{command} {params}: changed read must refuse: {result:?}"));
            }
            match &result {
                Err(_) => assert_eq!(fixture.bytes(), outside, "refusal must preserve the outside file"),
                Ok(_) if fixture.bytes() != outside => wrong.push(format!("WRONG_WRITE {command} {params}: overwrote colleague value")),
                Ok(_) => {}
            }
        } else if let Err(error) = result {
            wrong.push(format!("{command} {params}: replaced field must apply: {}", error["error"]["code"]));
        } else {
            let mut expected = kition_sheet_kit::SheetDocument::open("Book.xlsx", &outside).unwrap();
            expected.execute(command, params.clone()).unwrap();
            let mut expected = kition_sheet_kit::SheetDocument::open("Book.xlsx", &expected.save(None).unwrap()).unwrap();
            let expected = expected.execute("drawing.describe", json!({"ids":["drawing:1"]})).unwrap();
            let mut actual = kition_sheet_kit::SheetDocument::open("Book.xlsx", &fixture.bytes()).unwrap();
            let actual = actual.execute("drawing.describe", json!({"ids":["drawing:1"]})).unwrap();
            assert_eq!(actual["objects"][0]["chart"], expected["objects"][0]["chart"], "{command} {params}");
        }
        fixture.shutdown().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let fixture = Fixture::new();
    fixture.colleague(&[("chart.insert", json!({"range":"A1:C4","kind":"column","title":"Original"}))]);
    fixture.assert_withheld("chart.quickLayout", json!({"chart":"drawing:1","layout":2}), Some("drawing.chart")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn shape_colors_replace_the_previous_color_but_still_name_the_observed_shape() {
    let fixture = Fixture::new();
    fixture.assert_withheld("chart.shapeFill", json!({"kind":"shape","id":"drawing:2","color":{"rgb":"#ABCDEF"}}), Some("drawing.chart")).await;
    fixture.assert_withheld("chart.shapeOutline", json!({"kind":"shape","id":"drawing:2","color":{"rgb":"#ABCDEF"}}), Some("drawing.format")).await;
    fixture.shutdown().await;
}

/// chart.set, chart.changeType, chart.addElement and chart.move stay offered to an agent until the
/// owner decides the premise tests that run them as one (drawing.chart and drawing.transform are
/// the way the guide teaches): an agent's call runs and changes the chart.
#[tokio::test]
async fn chart_commands_drawing_replaces_stay_offered_to_an_agent_for_now() {
    let fixture = Fixture::new();
    fixture.colleague(&[("chart.insert", json!({"range":"A1:C4","kind":"column","title":"Original"}))]);
    for (command, params) in [
        ("chart.set", json!({"chart":"drawing:1","title":"Updated"})),
        ("chart.changeType", json!({"chart":"drawing:1","kind":"line"})),
        ("chart.addElement", json!({"chart":"drawing:1","element":"legend","shown":false})),
        ("chart.move", json!({"chart":"drawing:1","at":"F2"})),
    ] {
        let before = fixture.bytes();
        let basis = fixture.basis().await;
        let result = fixture.run(basis, command, params.clone()).await;
        assert!(result.is_ok(), "{command} {params}: {result:?}");
        assert_ne!(fixture.bytes(), before, "{command} {params} changes the chart");
    }
    fixture.shutdown().await;
}
