//! Every receipt describes the model that the saved XLSX reopens as.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_kit::{
    KitDocument,
    kdm::{ActorId, KdmState, reread::diff_read_again},
    session::model::{Exchange, KdmStatePort, ModelErrorCode},
};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

fn state(doc: &mut SheetDocument) -> Value {
    let bytes = doc.model_export(&[]).unwrap();
    let raw = KdmState::load(doc.model_schema(), &bytes, ActorId::random()).unwrap().state_json().unwrap();
    let loads: Vec<_> = raw["objects"].as_object().unwrap().keys().map(|id| json!({"target":id})).collect();
    let loaded = Exchange::new().batch(doc, &json!({"load":loads}), true).unwrap();
    let objects: serde_json::Map<_, _> = loaded["loaded"]
        .as_array()
        .unwrap()
        .iter()
        .map(|object| {
            let mut fields = object["fields"].as_object().unwrap().clone();
            fields.insert("$type".into(), object["type"].clone());
            (object["id"].as_str().unwrap().to_owned(), Value::Object(fields))
        })
        .collect();
    json!({"objects":objects})
}

#[test]
fn in_memory_equals_saved_on_the_conformance_file_and_drawing_fixture() {
    let mut problems = Vec::new();
    let basic = include_bytes!("../../../conformance/basic.xlsx");
    for (command, params) in [
        ("cell.set", json!({"cell":"B7","input":"42"})),
        ("format.bold", json!({"range":"B7","bold":true})),
        ("sheet.rename", json!({"name":"Renamed"})),
        ("row.insert", json!({"rows":"2:2"})),
        ("drawing.insert", json!({"kind":"textBox","text":"A note","frame":{"x":12.123456,"y":24.654321,"width":50.123456,"height":30.654321}})),
    ] {
        let mut doc = SheetDocument::open("Book.xlsx", basic).unwrap();
        doc.execute(command, params).unwrap();
        let memory = state(&mut doc);
        let mut reopened = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        let saved = state(&mut reopened);
        let difference = diff_read_again(&doc.model_schema(), &memory, &saved).to_json();
        if difference != json!({"created":[],"changed":[],"moved":[],"deleted":[]}) {
            problems.push(format!("{command}: {difference}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_conformance_workbook_keeps_write_family_receipts_on_save() {
    let mut problems = Vec::new();
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let mut files: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "xlsx"))
        .collect();
    files.sort();
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        for (command, params) in [
            ("cell.set", json!({"cell":"B7","input":"42"})),
            ("cell.set", json!({"cell":"B7","input":"=SUM(B2:B6)"})),
            ("range.setValues", json!({"range":"X1:Y3","values":[["Item","Amount"],["First",12],["Second",24]]})),
            ("format.bold", json!({"range":"B7","bold":true})),
            ("format.numberFormat", json!({"range":"B7","code":"0.000"})),
            ("cell.formatText", json!({"cell":"X2","start":0,"end":3,"bold":true})),
            ("edit.fillDown", json!({"range":"X2:Y4"})),
            ("edit.moveCells", json!({"from":"X2:Y3","to":"X5"})),
            ("edit.replace", json!({"text":"First","replacement":"Updated","all":true})),
            ("edit.paste", json!({"at":"X5","text":"Label\tValue\nNew\t30"})),
            ("data.sort", json!({"range":"X1:Y3","header":true,"keys":[{"column":"Y","order":"desc"}]})),
            ("data.filter", json!({"range":"X1:Y3"})),
            ("data.removeDuplicates", json!({"range":"X1:Y3","header":true})),
            ("data.textToColumns", json!({"range":"X2:X3","delimiters":["i"],"destination":"X5"})),
            ("data.subtotal", json!({"range":"X1:Y3","groupBy":"X","columns":["Y"]})),
            ("data.consolidate", json!({"sources":["X1:Y3"],"destination":"X10","topRow":true,"leftColumn":true})),
            ("data.scenarioAdd", json!({"name":"Receipt scenario","changing":"Y2:Y3","values":[25,30]})),
            ("data.getData", json!({"text":"Item,Amount\nFirst,12\nSecond,24"})),
            ("file.properties", json!({"set":{"title":"Receipt title","author":"Kition"}})),
            ("formula.calculationOptions", json!({"mode":"manual","iterative":true,"maxIterations":200,"maxChange":0.01})),
            ("style.add", json!({"name":"ReceiptStyle","fromCell":"X2"})),
            ("table.newStyle", json!({"name":"ReceiptTableStyle","elements":{"headerRow":{"bold":true}}})),
            ("sheet.rename", json!({"name":"Renamed"})),
            ("sheet.insert", json!({"name":"Added"})),
            ("row.insert", json!({"rows":"2:2"})),
            ("column.insert", json!({"cols":"B:B"})),
            ("row.delete", json!({"rows":"2:2"})),
            ("column.delete", json!({"cols":"B:B"})),
            ("cell.insert", json!({"range":"X2:Y2","shift":"down"})),
            ("cell.delete", json!({"range":"X2:Y2","shift":"up"})),
            ("range.fill", json!({"range":"X5:Y6","input":"=B2+1"})),
            ("edit.clearContents", json!({"range":"X1:Y3"})),
            ("row.setHeight", json!({"rows":"7:7","height":14.342592})),
            ("column.setWidth", json!({"cols":"B:B","width":10.592592})),
            ("row.autofitHeight", json!({"rows":"2:3"})),
            ("column.autofitWidth", json!({"cols":"X:Y"})),
            ("row.hide", json!({"rows":"2:3"})),
            ("column.hide", json!({"cols":"X:Y"})),
            ("cell.merge", json!({"range":"X10:Y11"})),
            (
                "conditionalFormat.apply",
                json!({"range":"Y2:Y3","rule":{"kind":"cellValue","operator":"greaterThan","value":10,"preset":"greenFillDarkGreenText"}}),
            ),
            ("name.define", json!({"name":"ReceiptName","refersTo":"=B7"})),
            ("data.validation", json!({"range":"X5:Y6","kind":"whole","value":"1","secondValue":"10"})),
            ("data.group", json!({"rows":"5:6"})),
            ("sheet.protect", json!({})),
            ("workbook.protect", json!({"protectedStructure":true})),
            ("comment.addNote", json!({"cell":"X5","body":"Receipt note","author":"Kition"})),
            ("comment.add", json!({"cell":"X5","body":"Receipt comment","author":"Kition"})),
            ("link.insert", json!({"cell":"X5","target":"https://kition.ai","text":"Kition"})),
            ("spelling.change", json!({"cell":"X2","word":"First","to":"Updated"})),
            ("page.pageSetup", json!({"printArea":"X1:Y5","gridlines":true,"titleRows":{"first":1,"last":1},"header":"&LReceipt"})),
            ("theme.fonts", json!({"major":"Arial","minor":"Arial"})),
            ("view.gridlines", json!({"showGridlines":false})),
            ("view.customViews", json!({"save":"Receipt view"})),
            ("view.split", json!({})),
            ("formula.watchWindow", json!({"add":"Data!B7"})),
            ("sparkline.insert", json!({"range":"Y2:Y3","location":"Z2","kind":"line","markers":true})),
            ("checkbox.insert", json!({"range":"Y2:Y3"})),
            ("table.insert", json!({"range":"X1:Y3","header":true,"name":"ReceiptTable"})),
            ("pivot.insert", json!({"source":"X1:Y3","destination":"X10","rows":["Item"],"values":["Amount"]})),
            ("chart.insert", json!({"range":"X1:Y3","kind":"column"})),
            ("drawing.insert", json!({"kind":"textBox","text":"A note","frame":{"x":12.123456,"y":24.654321,"width":50.123456,"height":30.654321}})),
        ] {
            let mut doc = SheetDocument::open("Book.xlsx", &bytes).unwrap();
            doc.execute("range.setValues", json!({"range":"X1:Y3","values":[["Item","Amount"],["First",12],["Second",24]]})).unwrap();
            if let Err(error) = doc.execute(command, params) {
                problems.push(format!("{} {command}: {error}", path.display()));
                continue;
            }
            doc.model_export(&[]).unwrap_or_else(|error| panic!("{} {command}: {error}", path.display()));
            let memory = state(&mut doc);
            let mut reopened = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
            let difference = diff_read_again(&doc.model_schema(), &memory, &state(&mut reopened)).to_json();
            if difference != json!({"created":[],"changed":[],"moved":[],"deleted":[]}) {
                problems.push(format!("{} {command}: {difference}", path.display()));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn persisted_auxiliary_commands_declare_writes_and_survive_save() {
    for (command, params) in
        [("view.customViews", json!({"save":"Receipt view"})), ("view.split", json!({})), ("formula.watchWindow", json!({"add":"Sheet1!B7"}))]
    {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        assert!(doc.commands().iter().find(|spec| spec.id == command).unwrap().mutates, "{command} writes saved workbook data");
        doc.execute("select.set", json!({"range":"B7"})).unwrap();
        let before = state(&mut doc);
        doc.execute(command, params).unwrap();
        let memory = state(&mut doc);
        assert_ne!(memory, before, "{command} must report its saved change");
        let mut reopened = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        let difference = diff_read_again(&doc.model_schema(), &memory, &state(&mut reopened)).to_json();
        assert_eq!(difference, json!({"created":[],"changed":[],"moved":[],"deleted":[]}), "{command}: {difference}");
    }
}

#[test]
fn direct_cell_inputs_are_canonical_before_the_receipt() {
    for input in ["42", "=SUM(B2:B9)", "Receipt text"] {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        doc.execute("cell.set", json!({"cell":"B7","input":"7"})).unwrap();
        Exchange::new().batch(&mut doc, &json!({"ops":[{"op":"set","target":"cell:1!B7","field":"input","value":input}]}), false).unwrap();
        let memory = state(&mut doc);
        let mut reopened = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        let difference = diff_read_again(&doc.model_schema(), &memory, &state(&mut reopened)).to_json();
        assert_eq!(difference, json!({"created":[],"changed":[],"moved":[],"deleted":[]}), "{input}: {difference}");
    }
}

#[test]
fn defined_name_identity_survives_rename_and_reopen() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("name.define", json!({"name":"ReceiptRate","refersTo":"=0.2"})).unwrap();
    let memory = state(&mut doc);
    let id = memory["objects"].as_object().unwrap().iter().find(|(_, value)| value["$type"] == "Name").unwrap().0.to_owned();
    assert!(id.starts_with("name:"), "a defined name needs a stable tool id: {id}");
    Exchange::new().batch(&mut doc, &json!({"ops":[{"op":"set","target":id,"field":"name","value":"ReceiptTax"}]}), false).unwrap();
    let mut reopened = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    let saved = state(&mut reopened);
    assert_eq!(saved["objects"][&id]["name"], "ReceiptTax");
}

#[test]
fn direct_axis_and_sheet_writes_are_canonical_before_the_receipt() {
    let mut problems = Vec::new();
    for op in [
        json!({"op":"list.move","target":"sheet:1","field":"rows","from":3,"to":2}),
        json!({"op":"create","type":"Row","in":"sheet:1.rows","at":1,"fields":{}}),
        json!({"op":"create","type":"Column","in":"sheet:1.columns","at":1,"fields":{}}),
        json!({"op":"create","type":"Sheet","in":"root.sheets","at":1,"fields":{"name":"Added"}}),
        json!({"op":"set","target":"$row1","field":"gone","value":true}),
        json!({"op":"delete","target":"$col1"}),
        json!({"op":"set","target":"sheet:1","field":"name","value":"Notes"}),
    ] {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        doc.execute("range.setValues", json!({"range":"A1:B4","values":[["Item","Value"],["First",1],["Second",2],["Third",3]]})).unwrap();
        doc.execute("sheet.insert", json!({"name":"Notes","before":9})).unwrap();
        doc.execute("sheet.activate", json!({"sheet":0})).unwrap();
        let mut op = op;
        for (token, ty) in [("$row1", "Row"), ("$col1", "Column")] {
            if op["target"] == token {
                let before = state(&mut doc);
                let id =
                    before["objects"].as_object().unwrap().iter().find(|(_, value)| value["$type"] == ty && value["index"] == 1).unwrap().0.clone();
                op["target"] = json!(id);
            }
        }
        Exchange::new().batch(&mut doc, &json!({"ops":[op.clone()]}), false).unwrap();
        let memory = state(&mut doc);
        let mut reopened = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        let difference = diff_read_again(&doc.model_schema(), &memory, &state(&mut reopened)).to_json();
        if difference != json!({"created":[],"changed":[],"moved":[],"deleted":[]}) {
            problems.push(format!("{op}: {difference}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn an_image_without_content_is_refused_before_a_receipt() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let before = state(&mut doc);
    let result = Exchange::new().batch(&mut doc, &json!({"ops":[{"op":"create","type":"Image","in":"sheet:1.images","at":0,"fields":{}}]}), false);
    assert!(result.is_err(), "an image without bytes cannot survive save: {result:?}");
    assert_eq!(state(&mut doc), before);
}

#[test]
fn direct_name_creation_and_last_drawing_axis_deletion_survive_save() {
    let mut problems = Vec::new();
    for kind in ["name", "Row", "Column"] {
        let mut doc = fixture(1);
        let memory = state(&mut doc);
        let op = if kind == "name" {
            json!({"op":"create","type":"Name","in":"root.names","at":0,"fields":{"name":"Rate","formula":"0.2"}})
        } else {
            let id = memory["objects"].as_object().unwrap().iter().find(|(_, value)| value["$type"] == kind).unwrap().0.clone();
            json!({"op":"delete","target":id})
        };
        Exchange::new().batch(&mut doc, &json!({"ops":[op]}), false).unwrap();
        let memory = state(&mut doc);
        let mut reopened = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        let difference = diff_read_again(&doc.model_schema(), &memory, &state(&mut reopened)).to_json();
        if difference != json!({"created":[],"changed":[],"moved":[],"deleted":[]}) {
            problems.push(format!("{kind}: {difference}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn direct_fractional_dimensions_are_quantized_before_the_receipt() {
    let mut problems = Vec::new();
    for (target, field, value) in [
        ("drawing:1", "frame.from.dx", json!(12.123456789)),
        ("drawing:1", "frame.from.dy", json!(7.987654321)),
        ("drawing:1", "frame.width", json!(54.123456789)),
        ("sheet:1", "props.defaultColumnWidth", json!(54.123456789)),
        ("sheet:1", "props.defaultRowHeight", json!(19.123456789)),
        ("$row", "info", json!({"height":19.123456789,"hidden":false,"sizeSet":true,"outlineLevel":0,"collapsed":false})),
        ("$col", "info", json!({"width":54.123456789,"hidden":false,"sizeSet":false,"outlineLevel":0,"collapsed":false})),
    ] {
        let mut doc = fixture(1);
        let memory = state(&mut doc);
        let target = if let Some(axis) = target.strip_prefix('$') {
            let ty = if axis == "row" { "Row" } else { "Column" };
            memory["objects"].as_object().unwrap().iter().find(|(_, value)| value["$type"] == ty).unwrap().0.clone()
        } else {
            target.to_owned()
        };
        Exchange::new().batch(&mut doc, &json!({"ops":[{"op":"set","target":target,"field":field,"value":value}]}), false).unwrap();
        let memory = state(&mut doc);
        let mut reopened = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        let difference = diff_read_again(&doc.model_schema(), &memory, &state(&mut reopened)).to_json();
        if difference != json!({"created":[],"changed":[],"moved":[],"deleted":[]}) {
            problems.push(format!("{field}: {difference}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn fixture(count: usize) -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    for n in 0..count {
        doc.execute("drawing.insert", json!({"kind":"shape","frame":{"x":n * 60,"y":10,"width":50,"height":30}})).unwrap();
    }
    // Start from precisely what XLSX stores.
    SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap()
}

fn receipt(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    let before = state(doc);
    doc.execute(command, params).unwrap();
    let after = state(doc);
    let receipt = diff_read_again(&doc.model_schema(), &before, &after).to_json();
    let mut saved = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    let difference = diff_read_again(&doc.model_schema(), &after, &state(&mut saved)).to_json();
    assert_eq!(difference, json!({"created":[],"changed":[],"moved":[],"deleted":[]}), "{command}: {difference}");
    receipt
}

#[test]
fn sparse_metadata_clear_receipts_match_saved_reopen() {
    for command in ["edit.clearAll", "edit.clearFormats", "comment.delete", "edit.clearHyperlinks"] {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        doc.execute("cell.set", json!({"cell":"A1","input":"kept"})).unwrap();
        doc.execute("cell.set", json!({"cell":"B7","input":"linked"})).unwrap();
        doc.execute("link.insert", json!({"cell":"B7","target":"https://example.org"})).unwrap();
        doc.execute("comment.addNote", json!({"cell":"Z20","body":"sparse"})).unwrap();
        doc.execute("cell.mergeAcross", json!({"range":"Z20:AA21"})).unwrap();
        let mut doc = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        let changes = receipt(&mut doc, command, json!({"range":"B7,Z20:AA21"}));
        assert!(!changes["changed"].as_array().unwrap().is_empty() || !changes["deleted"].as_array().unwrap().is_empty(), "{command}: {changes}");
        assert_eq!(doc.execute("cell.get", json!({"cell":"A1"})).unwrap()["value"], "kept");
    }
}

#[test]
fn receipt_bytes_for_properties_moves_groups_and_many_objects() {
    measurements(receipt);
}

#[test]
fn receipt_bytes_even_when_the_saved_invariant_reports_a_defect() {
    measurements(|doc, command, params| {
        let before = state(doc);
        doc.execute(command, params).unwrap();
        diff_read_again(&doc.model_schema(), &before, &state(doc)).to_json()
    });
}

fn measurements(receipt: fn(&mut SheetDocument, &str, Value) -> Value) {
    let mut doc = fixture(1);
    for (label, command, params) in [
        ("one property", "drawing.format", json!({"ids":[1],"fill":{"color":{"rgb":"#C00000"}}})),
        ("one move", "drawing.transform", json!({"ids":[1],"dx":1.25})),
    ] {
        let changes = receipt(&mut doc, command, params);
        println!("receipt bytes {label}: {}", changes.to_string().len());
    }
    for count in [5, 200] {
        let mut doc = fixture(count);
        let ids: Vec<_> = (1..=count).collect();
        doc.execute("drawing.group", json!({"ids":ids})).unwrap();
        let group =
            doc.inspect().unwrap()["workbook"]["sheets"][0]["drawings"].as_array().unwrap().iter().find(|o| o["kind"] == "group").unwrap()["id"]
                .clone();
        let changes = receipt(&mut doc, "drawing.transform", json!({"ids":[group],"dx":1.25}));
        println!("receipt bytes parent with {count} children: {}", changes.to_string().len());
    }
    let mut doc = fixture(200);
    let ids: Vec<_> = (1..=200).collect();
    let changes = receipt(&mut doc, "drawing.transform", json!({"ids":ids,"dx":1.25}));
    println!("receipt bytes same offset on 200: {}", changes.to_string().len());
}

#[test]
fn owning_map_queries_name_their_references_by_tool_id() {
    let mut before = fixture(1);
    let answer = Exchange::new().batch(&mut before, &json!({"load":[{"target":"sheet:1","fields":["shapes"]}]}), true).unwrap();
    let shapes = answer["loaded"][0]["fields"]["shapes"].as_object().unwrap();
    assert_eq!(shapes.len(), 1);
    assert!(shapes.values().all(|value| value == "drawing:1"), "{answer}");
    assert!(state(&mut before)["objects"].get("drawing:1").is_some());
}

#[test]
fn saved_identity_references_do_not_churn_when_cells_are_omitted() {
    let mut before = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    before.execute("cell.set", json!({"cell":"B7","input":"7"})).unwrap();
    let bytes = before.save(None).unwrap();
    let mut a = state(&mut before);
    let mut after = SheetDocument::open("Book.xlsx", &bytes).unwrap();
    let mut b = state(&mut after);
    // kition-env::snapshot::named_ids follows list/tree/ref, but not owning maps.
    // Removing only their omitted Cell objects reproduces its otherwise unchanged reads.
    for state in [&mut a, &mut b] {
        state["objects"].as_object_mut().unwrap().retain(|_, object| object["$type"] != "Cell");
    }
    let difference = diff_read_again(&before.model_schema(), &a, &b).to_json();
    assert_eq!(difference, json!({"created":[],"changed":[],"moved":[],"deleted":[]}));
}

/// Each path a receipt names is one `set` writes: the values before, written at those paths,
/// give back the document as it was, and the values after give the edit again. Checked for a
/// cell's input and style, a sheet's name and filter and a validation. A comment's text, which only
/// the comment commands write, is refused as read-only and the document stays as it was. (A
/// reply is an item of an owning list, and a move of conditional formats changes the order of a
/// list, which `set` does not write as a value; neither is covered here.)
#[test]
fn the_paths_a_receipt_names_are_written_by_set() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({"range":"A1","values":[["n"],[1],[2],[3],[4]]})).unwrap();
    doc.execute("data.filter", json!({"range":"A1:A5"})).unwrap();
    doc.execute("data.validation", json!({"range":"C1:C4","kind":"whole","operator":"between","value":"1","secondValue":"9"})).unwrap();
    doc.execute(
        "conditionalFormat.apply",
        json!({"range":"A2:A5","rule":{"kind":"cellValue","operator":"greaterThan","value":2,"preset":"redText"}}),
    )
    .unwrap();
    doc.execute("comment.add", json!({"cell":"B2","body":"First","author":"Ann"})).unwrap();
    let steps = [
        ("cell.set", json!({"cell":"A2","input":"42"})),
        ("format.bold", json!({"range":"A2","bold":true})),
        ("format.fillColor", json!({"range":"A3","color":{"rgb":"#C00000"}})),
        ("sheet.rename", json!({"name":"Results"})),
        ("data.filterBy", json!({"column":"A","criterion":{"kind":"top","bottom":false,"percent":true,"count":0.5}})),
        ("data.validation", json!({"range":"C1:C4","kind":"decimal","operator":"lessThan","value":"5"})),
        ("comment.edit", json!({"cell":"B2","comment":"0","body":"First, edited"})),
    ];
    let schema = doc.model_schema();
    let mut problems = Vec::new();
    for (command, params) in steps {
        let mut exchange = Exchange::new();
        let version = exchange.kdm_state(&mut doc).unwrap().version();
        let before = state(&mut doc);
        doc.execute(command, params.clone()).unwrap();
        let after = state(&mut doc);
        let receipt = exchange.kdm_state(&mut doc).unwrap().changes_since(&version).unwrap().to_json();
        let changed = receipt["changed"].as_array().cloned().unwrap_or_default();
        if changed.is_empty() {
            problems.push(format!("{command}: the receipt names no change: {receipt}"));
            continue;
        }
        let writes = |side: &str| -> Value {
            let ops: Vec<Value> = changed
                .iter()
                .flat_map(|object| {
                    object["edits"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .map(move |edit| json!({"op":"set","target":object["id"],"field":edit["field"],"value":edit[side]}))
                })
                .collect();
            json!({ "ops": ops })
        };
        if command.starts_with("comment.") {
            for (side, text) in [("before", "First"), ("after", "First, edited")] {
                let ops = writes(side);
                // No `set` shows that the receipt is right here, so its field and value are read.
                let named: Vec<_> = ops["ops"].as_array().unwrap().iter().map(|op| (&op["field"], &op["value"])).collect();
                if named != [(&json!("body"), &json!(text))] {
                    problems.push(format!("{command}: the receipt's {side} values are {ops}"));
                }
                match exchange.batch(&mut doc, &ops, false) {
                    Err(error) if error.code == ModelErrorCode::ReadOnly && error.index == Some(0) => {}
                    other => problems.push(format!("{command}: the {side} values are not refused as read-only: {other:?}\n{ops}")),
                }
                let difference = diff_read_again(&schema, &after, &state(&mut doc)).to_json();
                if difference != json!({"created":[],"changed":[],"moved":[],"deleted":[]}) {
                    problems.push(format!("{command}: the refused {side} values at {ops} leave {difference}"));
                }
            }
            continue;
        }
        for (side, expected) in [("before", &before), ("after", &after)] {
            let ops = writes(side);
            if let Err(e) = exchange.batch(&mut doc, &ops, false) {
                problems.push(format!("{command}: the {side} values at the receipt's paths are refused: {e:?}\n{ops}"));
                break;
            }
            let difference = diff_read_again(&schema, expected, &state(&mut doc)).to_json();
            if difference != json!({"created":[],"changed":[],"moved":[],"deleted":[]}) {
                problems.push(format!("{command}: the {side} values at {ops} leave {difference}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// `set` writes a sheet's filter, validations and conditional formats, and refuses a value
/// that does not read as one, naming the member and the words it takes; nothing is written.
#[test]
fn set_refuses_a_filter_validation_or_rule_that_does_not_read() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({"range":"A1","values":[["n"],[1],[2],[3]]})).unwrap();
    doc.execute("data.filter", json!({"range":"A1:A4"})).unwrap();
    doc.execute("data.validation", json!({"range":"C1:C4","kind":"whole","operator":"between","value":"1","secondValue":"9"})).unwrap();
    doc.execute(
        "conditionalFormat.apply",
        json!({"range":"A2:A4","rule":{"kind":"cellValue","operator":"greaterThan","value":2,"preset":"redText"}}),
    )
    .unwrap();
    let before = state(&mut doc);
    for (field, value, says) in [
        ("autoFilter.criteria", json!([{"column":0,"criterion":{"kind":"best"}}]), "best"),
        ("validations.0.rule.operator", json!("greater"), "greaterThan"),
        ("conditionalFormats.0.rule.kind", json!("highlight"), "cellValue"),
    ] {
        let error =
            Exchange::new().batch(&mut doc, &json!({"ops":[{"op":"set","target":"sheet:1","field":field,"value":value}]}), false).expect_err(field);
        let text = format!("{error:?}");
        assert!(text.contains(field.split('.').next().unwrap()) && text.contains(says), "{field}: {text}");
        let difference = diff_read_again(&doc.model_schema(), &before, &state(&mut doc)).to_json();
        assert_eq!(difference, json!({"created":[],"changed":[],"moved":[],"deleted":[]}), "{field} wrote");
    }
    // A value that reads is written.
    Exchange::new()
        .batch(&mut doc, &json!({"ops":[{"op":"set","target":"sheet:1","field":"validations.0.rule.operator","value":"lessThan"}]}), false)
        .unwrap();
    doc.execute("cell.set", json!({"cell":"C1","input":"3"})).unwrap();
    assert_eq!(doc.execute("cell.get", json!({"cell":"C1"})).unwrap()["value"], json!(3.0));
}

/// `set` refuses a range that names no rows or columns of the sheet, an empty list of ranges and
/// a table moved over another table: each would be left out when the sheet is read. The error
/// names the member and how a range is written; nothing is written. The range a table reads with
/// is written back unchanged.
#[test]
fn set_refuses_a_range_that_does_not_read_or_a_table_over_another() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({"range":"A1","values":[["a","b","c","d","e"],[1,2,3,4,5],[6,7,8,9,10]]})).unwrap();
    doc.execute("table.insert", json!({"range":"A1:B3","name":"First"})).unwrap();
    doc.execute("table.insert", json!({"range":"D1:E3","name":"Second"})).unwrap();
    doc.execute("data.validation", json!({"range":"G1:G4","kind":"whole","operator":"between","value":"1","secondValue":"9"})).unwrap();
    doc.execute(
        "conditionalFormat.apply",
        json!({"range":"A2:A3","rule":{"kind":"cellValue","operator":"greaterThan","value":2,"preset":"redText"}}),
    )
    .unwrap();
    let before = state(&mut doc);
    let range_of = |name: &str| -> Value {
        let tables = before["objects"].as_object().unwrap().values().filter(|object| object["$type"] == "Table");
        tables.clone().find(|table| table["name"] == name).unwrap_or_else(|| panic!("no table {name}: {:?}", tables.collect::<Vec<_>>()))["range"]
            .clone()
    };
    let (own, other) = (range_of("First"), range_of("Second"));
    // The refusal names the path as `set` takes it: the target's tool id and its field.
    for (target, field, value, names, says) in [
        ("table:1:1", "range", json!("A1:B3"), "`table:1:1` field `range`", "range token"),
        ("sheet:1", "validations.0.ranges", json!(["nowhere"]), "`sheet:1` field `validations.0.ranges.0`", "range token"),
        ("sheet:1", "conditionalFormats.0.ranges", json!([]), "`sheet:1` field `conditionalFormats.0.ranges`", "range token"),
        ("table:1:1", "range", other, "`table:1:1` field `range`", "do not overlap"),
    ] {
        let error =
            Exchange::new().batch(&mut doc, &json!({"ops":[{"op":"set","target":target,"field":field,"value":value}]}), false).expect_err(names);
        let text = format!("{error:?}");
        assert!(text.contains(names) && text.contains(says), "{names}: {text}");
        let difference = diff_read_again(&doc.model_schema(), &before, &state(&mut doc)).to_json();
        assert_eq!(difference, json!({"created":[],"changed":[],"moved":[],"deleted":[]}), "{names} wrote");
    }
    Exchange::new().batch(&mut doc, &json!({"ops":[{"op":"set","target":"table:1:1","field":"range","value":own}]}), false).unwrap();
    let difference = diff_read_again(&doc.model_schema(), &before, &state(&mut doc)).to_json();
    assert_eq!(difference, json!({"created":[],"changed":[],"moved":[],"deleted":[]}));
}
