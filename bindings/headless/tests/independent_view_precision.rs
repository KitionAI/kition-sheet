//! Lifecycle and spelling premises follow the values actually used.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
mod common;

use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_new_workbook_is_refused_naming_the_sheet_create_tool_and_the_file_is_unchanged() {
    let mut failures = Vec::new();
    for address in ["Sheet1!B2", "Sheet2!Z20"] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.colleague(&[("cell.set", json!({"cell":address,"input":"colleague"}))]);
        let before = f.bytes();
        let answer = f.run(basis, "file.new", json!({})).await;
        match answer {
            Ok(output) => failures.push(format!("{address}: file.new ran for an agent: {output}")),
            Err(error) => {
                if error["error"]["code"] != "unknown-command" || !error.to_string().contains("the sheet_create tool") {
                    failures.push(format!("{address}: file.new is refused naming the sheet_create tool: {error}"));
                }
                assert_eq!(f.bytes(), before, "a refused call leaves the file as the other writer left it");
            }
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_close_is_refused_naming_the_server_and_the_file_is_unchanged() {
    // The server opens and closes workbooks; an agent's close is the editor's command.
    let mut failures = Vec::new();
    for address in ["Sheet1!B2", "Sheet2!Z20"] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.colleague(&[("cell.set", json!({"cell":address,"input":"colleague"}))]);
        let before = f.bytes();
        let answer = f.run(basis, "file.close", json!({"force":true})).await;
        match answer {
            Ok(output) => failures.push(format!("{address}: file.close ran for an agent: {output}")),
            Err(error) => {
                if error["error"]["code"] != "unknown-command" || !error.to_string().contains("the server opens and closes workbooks itself") {
                    failures.push(format!("{address}: file.close is refused naming the server: {error}"));
                }
                assert_eq!(f.bytes(), before, "a refused close keeps the outside writer's file");
            }
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_open_is_refused_naming_the_tools_path_without_running() {
    let mut failures = Vec::new();
    for address in ["Sheet1!B2", "Sheet2!Z20"] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.colleague(&[("cell.set", json!({"cell":address,"input":"colleague"}))]);
        let before = f.bytes();
        let error = f.run(basis, "file.open", json!({"name":"Other.xlsx","base64":""})).await.expect_err("file commands are not offered to agents");
        let instead = "the tools' `path`: each sheet tool opens the workspace's workbook it names";
        if error["error"]["code"] != "unknown-command"
            || !error["error"]["message"].as_str().is_some_and(|message| message.contains(instead) && message.contains("Nothing was run"))
        {
            failures.push(format!("{address}: file.open must be refused naming the tools' path, without running: {error}"));
        }
        assert_eq!(f.bytes(), before);
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn supported_single_cell_spelling_holds_the_named_source_and_allows_another_rows_change() {
    let mut failures = Vec::new();
    for qualified in [false, true] {
        for related in [true, false] {
            let f = Fixture::new();
            let target = if qualified { "Sheet2!C3" } else { "C3" };
            f.colleague(&[("cell.set", json!({"cell":target,"input":"teh cost"}))]);
            let basis = f.basis().await;
            let changed = if related { target } else { "Sheet1!Z20" };
            f.colleague(&[("cell.set", json!({"cell":changed,"input":"colleague"}))]);
            let before = f.bytes();
            let answer = f.run(basis, "spelling.change", json!({"cell":target,"word":"teh","to":"the"})).await;
            if related {
                if !answer.as_ref().is_err_and(|error| error["error"]["code"] == "conflict") {
                    failures.push(format!("{target}: the source changed: {answer:?}"));
                } else {
                    assert_eq!(f.bytes(), before);
                }
            } else if let Err(error) = answer {
                failures.push(format!("{target}: Z20 is outside the source and fitted row: {error}"));
            } else {
                let mut saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
                assert_eq!(saved.execute("cell.get", json!({"cell":target})).unwrap()["value"], "the cost");
                assert_eq!(saved.execute("cell.get", json!({"cell":"Sheet1!Z20"})).unwrap()["value"], "colleague");
            }
            f.shutdown().await;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn supported_spelling_replacement_that_becomes_a_formula_holds_its_precedent() {
    let mut failures = Vec::new();
    for related in [true, false] {
        let f = Fixture::new();
        f.colleague(&[("cell.set", json!({"cell":"C3","input":"teh"})), ("cell.set", json!({"cell":"E10","input":"5"}))]);
        let basis = f.basis().await;
        let changed = if related { "E10" } else { "Z20" };
        f.colleague(&[("cell.set", json!({"cell":changed,"input":"9"}))]);
        let before = f.bytes();
        let answer = f.run(basis, "spelling.change", json!({"cell":"C3","word":"teh","to":"=E10+1"})).await;
        if related {
            if !answer.as_ref().is_err_and(|error| error["error"]["code"] == "conflict") {
                failures.push(format!("the replacement reads changed E10: {answer:?}"));
            } else {
                assert_eq!(f.bytes(), before);
            }
        } else if let Err(error) = answer {
            failures.push(format!("Z20 is unrelated to the composed formula: {error}"));
        } else {
            let mut saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
            assert_eq!(saved.execute("cell.get", json!({"cell":"C3"})).unwrap()["value"], 6.0);
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn an_agents_close_through_the_kit_is_refused_and_the_workbook_stays_open() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let refused = doc.execute_as("file.close", json!({"force":true}), &kition_sheet_engine::Origin::agent("c8-reader")).unwrap_err();
    assert!(refused.contains("the server opens and closes workbooks itself"), "{refused}");
    assert!(doc.inspect().is_ok(), "the workbook is still open");
}

#[tokio::test(flavor = "multi_thread")]
async fn supported_all_spelling_holds_source_membership_but_allows_other_sheet_inputs_and_unmatched_styles() {
    let mut failures = Vec::new();
    for qualified in [false, true] {
        for change in [
            "source",
            "new source",
            "deleted source",
            "other sheet",
            "unmatched style",
            "unmatched input",
            "new unmatched input",
            "deleted unmatched",
        ] {
            let f = Fixture::new();
            let sheet = if qualified { "Sheet2" } else { "Sheet1" };
            let other = if qualified { "Sheet1" } else { "Sheet2" };
            f.colleague(&[
                ("cell.set", json!({"cell":format!("{sheet}!C3"),"input":"teh cost"})),
                ("cell.set", json!({"cell":format!("{sheet}!D6"),"input":"teh price"})),
                ("cell.set", json!({"cell":format!("{sheet}!A1"),"input":"other"})),
            ]);
            let basis = f.basis().await;
            let related = matches!(change, "source" | "new source" | "deleted source");
            match change {
                "source" => f.colleague(&[("cell.set", json!({"cell":format!("{sheet}!C3"),"input":"colleague"}))]),
                "new source" => f.colleague(&[("cell.set", json!({"cell":format!("{sheet}!M19"),"input":"teh new"}))]),
                "deleted source" => f.colleague(&[("edit.clearAll", json!({"range":format!("{sheet}!C3")}))]),
                "other sheet" => f.colleague(&[("cell.set", json!({"cell":format!("{other}!Z20"),"input":"colleague"}))]),
                "unmatched style" => f.colleague(&[("format.color", json!({"range":format!("{sheet}!A1"),"color":{"rgb":"#123456"}}))]),
                "unmatched input" => f.colleague(&[("cell.set", json!({"cell":format!("{sheet}!A1"),"input":"ordinary"}))]),
                "new unmatched input" => f.colleague(&[("cell.set", json!({"cell":format!("{sheet}!M19"),"input":"ordinary"}))]),
                "deleted unmatched" => f.colleague(&[("edit.clearAll", json!({"range":format!("{sheet}!A1")}))]),
                _ => panic!("unknown fixture change"),
            }
            let before = f.bytes();
            let mut params = json!({"word":"teh","to":"the","all":true});
            if qualified {
                params["cell"] = json!("Sheet2!C3");
            }
            let answer = f.run(basis, "spelling.change", params).await;
            if related {
                if !answer.as_ref().is_err_and(|error| error["error"]["code"] == "conflict") {
                    failures.push(format!("{sheet} {change}: source scan changed: {answer:?}"));
                }
                assert_eq!(f.bytes(), before);
            } else if let Err(error) = answer {
                failures.push(format!("{sheet} {change}: unrelated input must apply: {error}"));
            } else {
                let mut saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
                for (cell, wanted) in [("C3", "the cost"), ("D6", "the price")] {
                    assert_eq!(saved.execute("cell.get", json!({"cell":format!("{sheet}!{cell}")})).unwrap()["value"], wanted);
                }
                if change == "other sheet" {
                    assert_eq!(saved.execute("cell.get", json!({"cell":format!("{other}!Z20")})).unwrap()["value"], "colleague");
                }
                if matches!(change, "unmatched input" | "new unmatched input") {
                    let cell = if change == "unmatched input" { "A1" } else { "M19" };
                    assert_eq!(saved.execute("cell.get", json!({"cell":format!("{sheet}!{cell}")})).unwrap()["value"], "ordinary");
                }
                if change == "deleted unmatched" {
                    assert!(saved.execute("cell.get", json!({"cell":format!("{sheet}!A1")})).unwrap()["value"].is_null());
                }
            }
            f.shutdown().await;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn supported_all_spelling_holds_formula_sources_in_another_sheet() {
    let mut failures = Vec::new();
    for related in [true, false] {
        let f = Fixture::new();
        f.colleague(&[("cell.set", json!({"cell":"C3","input":"teh"})), ("cell.set", json!({"cell":"Sheet2!E10","input":"5"}))]);
        let basis = f.basis().await;
        let changed = if related { "Sheet2!E10" } else { "Sheet2!Z20" };
        f.colleague(&[("cell.set", json!({"cell":changed,"input":"9"}))]);
        let before = f.bytes();
        let answer = f.run(basis, "spelling.change", json!({"word":"teh","to":"=Sheet2!E10+1","all":true})).await;
        if related {
            if !answer.as_ref().is_err_and(|error| error["error"]["code"] == "conflict") {
                failures.push(format!("the replacement reads changed Sheet2!E10: {answer:?}"));
            }
            assert_eq!(f.bytes(), before);
        } else if let Err(error) = answer {
            failures.push(format!("Sheet2!Z20 is unrelated to the replacement formula: {error}"));
        } else {
            let mut saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
            assert_eq!(saved.execute("cell.get", json!({"cell":"C3"})).unwrap()["value"], 6.0);
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn supported_all_spelling_preserves_wildcard_matching_and_malformed_formula_fallback() {
    let mut failures = Vec::new();
    for (word, to, wanted) in [("t?h", "the", "teh"), ("teh", "=(", "=(")] {
        let f = Fixture::new();
        f.colleague(&[("cell.set", json!({"cell":"C3","input":"teh"}))]);
        let basis = f.basis().await;
        f.colleague(&[("cell.set", json!({"cell":"Sheet2!Z20","input":"colleague"}))]);
        let answer = f.run(basis, "spelling.change", json!({"word":word,"to":to,"all":true})).await;
        match answer {
            Err(error) => failures.push(format!("{word:?} to {to:?}: other-sheet input must apply: {error}")),
            Ok(output) => {
                assert_eq!(output["completed"][0]["result"]["replaced"], 1, "{output}");
                let mut saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
                assert_eq!(saved.execute("cell.get", json!({"cell":"C3"})).unwrap()["value"], wanted);
                assert_eq!(saved.execute("cell.get", json!({"cell":"Sheet2!Z20"})).unwrap()["value"], "colleague");
            }
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn supported_cell_tool_id_spelling_targets_its_named_sheet_and_holds_that_source() {
    let mut failures = Vec::new();
    for change in ["none", "named source", "active sheet"] {
        let f = Fixture::new();
        f.colleague(&[("cell.set", json!({"cell":"Sheet1!C3","input":"teh active"})), ("cell.set", json!({"cell":"Sheet2!C3","input":"teh named"}))]);
        let basis = f.basis().await;
        if change == "named source" {
            f.colleague(&[("cell.set", json!({"cell":"Sheet2!C3","input":"colleague named"}))]);
        } else if change == "active sheet" {
            f.colleague(&[("cell.set", json!({"cell":"Sheet1!C3","input":"colleague active"}))]);
        }
        let before = f.bytes();
        let answer = f.run(basis, "spelling.change", json!({"cell":"cell:2!C3","word":"teh","to":"the"})).await;
        if change == "named source" {
            if !answer.as_ref().is_err_and(|error| error["error"]["code"] == "conflict") {
                failures.push(format!("cell:2!C3 changed after observation: {answer:?}"));
            }
            assert_eq!(f.bytes(), before);
        } else if let Err(error) = answer {
            failures.push(format!("{change}: valid cell:2!C3 must apply to Sheet2: {error}"));
        } else {
            let mut saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
            let named = saved.execute("cell.get", json!({"cell":"Sheet2!C3"})).unwrap()["value"].clone();
            let active = saved.execute("cell.get", json!({"cell":"Sheet1!C3"})).unwrap()["value"].clone();
            let expected_active = if change == "active sheet" { "colleague active" } else { "teh active" };
            if named != "the named" || active != expected_active {
                failures.push(format!("{change}: cell:2!C3 changed wrong sheet: Sheet2={named}, Sheet1={active}"));
            }
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn supported_all_spelling_holds_covering_header_membership_and_allows_unrelated_table_creation() {
    let mut failures = Vec::new();
    for related in [true, false] {
        let f = Fixture::new();
        f.colleague(&[("cell.set", json!({"cell":"C3","input":"teh cost"})), ("cell.set", json!({"cell":"D6","input":"teh price"}))]);
        let basis = f.basis().await;
        let range = if related { "C3:D7" } else { "Q15:R17" };
        f.colleague(&[("table.insert", json!({"range":range,"header":true,"name":"ColleagueTable"}))]);
        let before = f.bytes();
        let answer = f.run(basis, "spelling.change", json!({"word":"teh","to":"the","all":true})).await;
        if related {
            if !answer.as_ref().is_err_and(|error| error["error"]["code"] == "conflict") {
                failures.push(format!("C3 became a table header after observation: {answer:?}"));
            }
            assert_eq!(f.bytes(), before);
        } else if let Err(error) = answer {
            failures.push(format!("Q15:R17 is outside every spelling match: {error}"));
        } else {
            let mut saved = SheetDocument::open("Book.xlsx", &f.bytes()).unwrap();
            for (cell, wanted) in [("C3", "the cost"), ("D6", "the price")] {
                assert_eq!(saved.execute("cell.get", json!({"cell":cell})).unwrap()["value"], wanted);
            }
            let (workbook, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &f.bytes()).unwrap();
            assert!(workbook.sheets[0].tables.iter().any(|table| table.name == "ColleagueTable" && table.range.a1() == "Q15:R17"));
        }
        f.shutdown().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
