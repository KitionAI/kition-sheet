//! Every command and parameter `kit.json` keeps for the person (`agent.editorOnly`) is refused to an
//! agent through the kits' MCP server's tools, and the refusal names the way an agent does it, the
//! entry's text (agent-interface standard section 4, "closed commands"); the file is as it was. A
//! command the engine does not have is refused as unknown (the kit's own check is an allow-list).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_sheet_kit::SheetDocument;
use serde_json::{Map, Value, json};

const NAME: &str = "Closed.xlsx";

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()
}

/// `agent.editorOnly`: each key with what an agent uses instead.
fn closed() -> Vec<(String, String)> {
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    manifest["agent"]["editorOnly"].as_object().unwrap().iter().map(|(key, instead)| (key.clone(), instead.as_str().unwrap().to_owned())).collect()
}

/// One `sheet_run` of one step as the agent: the refusal's code and message; the step must not run.
async fn refused(kits: &KitManager, command: &str, params: Value) -> (String, String) {
    let input = json!({ "path": NAME, "steps": [{ "command": command, "params": params }] });
    match tools::call_as(kits, "sheet_run", &input, CallOptions::default(), "closed-agent").await.unwrap() {
        Ok(output) => panic!("{command} ran for an agent: {}", output.output),
        Err(error) => {
            let structured = error.structured();
            (structured["error"]["code"].as_str().unwrap_or_default().to_owned(), error.message)
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_command_and_parameter_kept_for_a_person_is_refused_naming_the_kept_way() {
    let workspace = tempfile::tempdir().unwrap();
    let file = workspace.path().join(NAME);
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [["Kept", 1], ["Also", 2]] })).unwrap();
    std::fs::write(&file, doc.save(None).unwrap()).unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
    let before = std::fs::read(&file).unwrap();
    let closed = closed();
    assert!(closed.len() > 100, "the person's commands and parameters: {}", closed.len());
    // A workbook is made by the sheet_create tool and opened and closed by the server.
    for lifecycle in ["file.new", "file.open", "file.close"] {
        assert!(closed.iter().any(|(key, _)| key == lifecycle), "{lifecycle} is the editor's");
    }
    let mut wrong = Vec::new();
    for (key, instead) in &closed {
        let (command, params) = match key.split_once('#') {
            Some((command, parameter)) => (command, Value::Object(Map::from_iter([(parameter.to_owned(), json!(1))]))),
            None => (key.as_str(), json!({})),
        };
        let (code, message) = refused(&kits, command, params).await;
        if !message.contains(instead.as_str()) {
            wrong.push(format!("{key}: {code} {message:?} does not name {instead:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} entries:\n{}", wrong.len(), wrong.join("\n"));
    // A command the engine does not have is not offered either.
    let (code, message) = refused(&kits, "sheet.notInTheEngine", json!({})).await;
    assert_eq!(code, "unknown-command", "{message}");
    assert_eq!(std::fs::read(&file).unwrap(), before, "a refused call leaves the file as it was");
    kits.shutdown().await;
}

/// Paste Special reads a clipboard no parameter sets (agent-interface standard R5), so it is the
/// person's; what it does an agent does by the commands the refusal names: values without their
/// formulas, turned rows and columns, and a cell's format alone.
#[tokio::test(flavor = "multi_thread")]
async fn paste_special_is_the_persons_and_the_commands_it_names_do_its_work() {
    let workspace = tempfile::tempdir().unwrap();
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap();
    doc.execute("range.setValues", json!({ "range": "A1", "values": [[2, 3], ["=A1*10", "=B1*10"]] })).unwrap();
    doc.execute("format.set", json!({ "range": "A1", "style": { "font": { "bold": true }, "numberFormat": "0.00" } })).unwrap();
    std::fs::write(workspace.path().join(NAME), doc.save(None).unwrap()).unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
    let steps = json!([
        { "command": "edit.copy", "params": { "range": "A1:B2" } },
        { "command": "edit.pasteSpecial", "params": { "at": "D1", "what": "values" } }
    ]);
    let refused = tools::call_as(&kits, "sheet_run", &json!({ "path": NAME, "steps": steps }), CallOptions::default(), "closed-agent").await.unwrap();
    let message = refused.expect_err("edit.pasteSpecial is refused to an agent").message;
    for instead in ["range.setValues", "sheet.read", "format.set", "cell.get"] {
        assert!(message.contains(instead), "{message:?} names {instead}");
    }

    let run = async |command: &str, params: Value| {
        let input = json!({ "path": NAME, "steps": [{ "command": command, "params": params }] });
        let ran = tools::call_as(&kits, "sheet_run", &input, CallOptions::default(), "closed-agent").await.unwrap();
        ran.unwrap_or_else(|error| panic!("{command}: {}", error.message)).output["completed"][0]["result"].clone()
    };
    let read = run("sheet.read", json!({ "range": "A1:B2" })).await["values"].clone();
    let turned = json!([[read[0][0], read[1][0]], [read[0][1], read[1][1]]]);
    run("range.setValues", json!({ "range": "D1", "values": turned })).await;
    let style = run("cell.get", json!({ "cell": "A1" })).await["style"].clone();
    run("format.set", json!({ "range": "D1:E2", "style": style })).await;
    assert_eq!(run("sheet.read", json!({ "range": "D1:E2" })).await["values"], json!([[2.0, 20.0], [3.0, 30.0]]), "values, turned");
    let pasted = run("cell.get", json!({ "cell": "E2" })).await;
    assert_eq!(pasted["formula"], Value::Null, "no formula");
    assert_eq!(pasted["style"], style, "the format");
    kits.shutdown().await;
}

/// A command that answers a whole file, as base64 text, is the person's: an agent's copy is made by
/// `sheet_create` with `from`, and a PDF by `sheet_export`. Its answer took hundreds of thousands of
/// characters of what the agent can read.
#[test]
fn a_whole_file_is_never_answered_to_an_agent() {
    let closed = closed();
    for command in ["file.saveCopy", "file.print", "file.saveBytes"] {
        assert!(closed.iter().any(|(key, _)| key == command), "{command} is in agent.editorOnly");
    }
}
