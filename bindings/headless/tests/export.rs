//! The agent's `sheet_export` (KHP A41, kit.json `agent.export`) on the headless kit: Kition runs
//! the manifest's export command as the agent on the document it opened, the command answers the
//! file as base64 in the field the manifest names, and Kition writes the new file. The kit writes
//! no file of its own.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::io::Read as _;
use std::path::{Path, PathBuf};

use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit::KitDocument;
use kition_kit_server::protocol::Origin;
use kition_kit_server::{KitBackend, OpenRequest};
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_sheet_kit::SheetDocument;
use serde_json::{Map, Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn decode(text: &str) -> Vec<u8> {
    let (mut out, mut buffer, mut bits) = (Vec::new(), 0u32, 0u32);
    for byte in text.trim_end_matches('=').bytes() {
        let value = BASE64.iter().position(|known| *known == byte).unwrap();
        buffer = (buffer << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    out
}

fn params(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// The content type an Excel file gives its workbook: whether it is a workbook, a template or no
/// Excel file at all.
fn workbook_type(package: &[u8]) -> Option<String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).ok()?;
    let mut types = String::new();
    archive.by_name("[Content_Types].xml").ok()?.read_to_string(&mut types).ok()?;
    let of_workbook = types.split('<').find(|element| element.contains("PartName=\"/xl/workbook.xml\""))?;
    Some(of_workbook.split_once("ContentType=\"")?.1.split('"').next()?.to_owned())
}

/// A CSV holds one sheet: the answer says which, and that it is empty while another holds data. A
/// tool names the sheet by its id, never by its position.
#[test]
fn an_export_names_its_sheet_and_says_when_it_is_empty() {
    let mut made = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    kition_kit::KitDocument::execute(&mut made, "data.fromTextCsv", json!({ "text": "Region,Sales\nNorth,12\n" })).unwrap();
    kition_kit::KitDocument::execute(&mut made, "sheet.activate", json!({ "sheet": 0 })).unwrap();
    let root = std::env::temp_dir().join(format!("kition-sheet-export-sheet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::write(root.join("Book.xlsx"), kition_kit::KitDocument::save(&made, None).unwrap()).unwrap();
    let mut kit = Headless::<SheetDocument>::new(KitInfo::from_manifest(MANIFEST, &[], kition_sheet_kit::EDITOR_STATE).unwrap());
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let id = kit.open(OpenRequest { file: &folder.file("Book.xlsx").unwrap(), read_only: false, create: None }).unwrap().id;
    let mut export = |given: Value| kit.execute(&id, "file.export", params(given), Origin::Agent).map(|done| done.result.unwrap());

    // Without a sheet: the active one, which is empty, and the answer says so.
    let empty = export(json!({ "format": "csv" })).unwrap();
    assert_eq!(empty["sheet"], "sheet:1", "{empty}");
    let note = empty["note"].as_str().unwrap_or_else(|| panic!("an empty sheet's file says so: {empty}"));
    assert!(note.contains("sheet:1") && note.contains("empty") && note.contains("sheet:2"), "{note}");

    // The second by the id the reads give; it holds data, so there is nothing to say.
    let second = export(json!({ "format": "csv", "sheet": "sheet:2" })).unwrap();
    assert_eq!(second["sheet"], "sheet:2", "{second}");
    assert!(second.get("note").is_none(), "{second}");
    assert!(String::from_utf8(decode(second["data"].as_str().unwrap())).unwrap().contains("North,12"), "{second}");
    for format in ["html", "png", "pdf"] {
        let answer = export(json!({ "format": format, "sheet": "sheet:2" })).unwrap();
        assert_eq!(answer["sheet"], "sheet:2", "{format}");
        assert!(answer.get("note").is_none(), "{format}: {}", answer["note"]);
    }

    // One form: not its position, not its name, and not two ways at once.
    for refused in [
        json!({ "format": "csv", "sheet": 1 }),
        json!({ "format": "csv", "sheet": "Sheet1" }),
        json!({ "format": "csv", "sheet": "sheet:9" }),
        json!({ "format": "csv", "pages": "2" }),
        json!({ "format": "pdf", "sheet": "sheet:2", "pages": "1-2" }),
        json!({ "format": "xltx", "sheet": "sheet:2" }),
    ] {
        assert!(export(refused.clone()).is_err(), "{refused}");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_agent_exports_every_declared_format_and_the_kit_writes_no_file() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let export = &manifest["agent"]["export"];
    let (command, data) = (export["command"].as_str().unwrap(), export["data"].as_str().unwrap());
    let root = std::env::temp_dir().join(format!("kition-sheet-agent-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::copy(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance/basic.xlsx")), root.join("basic.xlsx")).unwrap();
    let mut kit = Headless::<SheetDocument>::new(KitInfo::from_manifest(MANIFEST, &[], kition_sheet_kit::EDITOR_STATE).unwrap());
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let id = kit.open(OpenRequest { file: &folder.file("basic.xlsx").unwrap(), read_only: false, create: None }).unwrap().id;
    let heads = [
        ("pdf", b"%PDF-".as_slice()),
        ("csv", b"".as_slice()),
        ("html", b"<".as_slice()),
        ("png", b"\x89PNG".as_slice()),
        ("xlsx", b"PK".as_slice()),
        ("xltx", b"PK".as_slice()),
    ];
    let declared: Vec<&str> = manifest["exports"].as_array().unwrap().iter().map(|entry| entry["extension"].as_str().unwrap()).collect();
    assert_eq!(declared, heads.iter().map(|(extension, _)| *extension).collect::<Vec<_>>());
    for (extension, head) in heads {
        let answer = kit.execute(&id, command, params(json!({ "format": extension })), Origin::Agent).unwrap().result.unwrap();
        let bytes = decode(answer[data].as_str().unwrap());
        assert!(!bytes.is_empty() && bytes.starts_with(head), "{extension}: {:?}", &bytes[..bytes.len().min(8)]);
        let kind = [("xlsx", "sheet"), ("xltx", "template")].into_iter().find(|(excel, _)| *excel == extension);
        let expected = kind.map(|(_, kind)| format!("application/vnd.openxmlformats-officedocument.spreadsheetml.{kind}.main+xml"));
        assert_eq!(workbook_type(&bytes), expected, "{extension}");
    }
    let target = root.join("out.pdf");
    assert!(kit.execute(&id, command, params(json!({ "format": "pdf", "path": target.to_string_lossy() })), Origin::Agent).is_err());
    assert!(!target.exists());
    let _ = std::fs::remove_dir_all(root);
}

/// A `.ksheet` goes out as an `.xlsx` through `sheet_export`: a new file beside it that opens with the
/// same values, and the answer's `note` says what the file does not hold.
#[tokio::test(flavor = "multi_thread")]
async fn a_ksheet_is_exported_to_a_new_xlsx_and_the_answer_says_what_is_left_out() {
    let made = |steps: &[(&str, Value)]| {
        let mut doc = SheetDocument::create("Plan.ksheet", 0, 0).unwrap();
        for (command, params) in steps {
            doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command}: {error}"));
        }
        doc.save(Some("Plan.ksheet")).unwrap()
    };
    let values = ("range.setValues", json!({ "range": "A1", "values": [["Region", "Sales"], ["North", 120], ["South", "=B2*2"]] }));
    let pivot = json!({ "source": "Sheet1!A1:B3", "destination": "Report!A1", "rows": ["Region"], "values": ["Sales"] });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Plan.ksheet"), made(std::slice::from_ref(&values))).unwrap();
    let steps = [values, ("sheet.insert", json!({ "name": "Report" })), ("pivot.insert", pivot), ("sheet.delete", json!({ "sheet": "Sheet1" }))];
    std::fs::write(dir.path().join("Report.ksheet"), made(&steps)).unwrap();
    let kit = KitDefinition::from_manifest_text(MANIFEST).unwrap();
    let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"))))]);
    let export = async |from: &str, to: &str| {
        let input = json!({ "path": from, "to": to });
        match tools::call_as(&kits, "sheet_export", &input, CallOptions::default(), "export").await.unwrap() {
            Ok(output) => output.output,
            Err(error) => panic!("{input}: {}", error.structured()),
        }
    };

    let answer = export("Plan.ksheet", "Plan.xlsx").await;
    assert_eq!((&answer["files"][0]["path"], &answer["files"][0]["created"]), (&json!("Plan.xlsx"), &json!(true)), "{answer}");
    assert!(answer.get("note").is_none(), "{answer}");
    let mut out = SheetDocument::open("Plan.xlsx", &std::fs::read(dir.path().join("Plan.xlsx")).unwrap()).unwrap();
    let read = out.execute("cell.get", json!({ "cell": "B3" })).unwrap();
    assert_eq!((&read["value"], &read["formula"]), (&json!(240.0), &json!("=B2*2")), "{read}");

    let answer = export("Report.ksheet", "Report.xlsx").await;
    assert!(answer["note"].as_str().is_some_and(|note| note.contains("on Report is saved as plain cells")), "{answer}");
    kits.shutdown().await;
}
