//! The seven comment commands as an agent runs them, in every kit alike (KitCommon CM-C2a), through
//! kition-sdk's shared contract (`kition_headless::comments_ready`) against the backend
//! `kition-sheet` serves: a thread on a cell, moved to a cell of another sheet, and `orphaned` once
//! its sheet is deleted; in an Excel workbook and in a `.ksheet`, which keep comments differently.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;

use kition_headless::comments_ready::{self, CommentPlace, CommentPlaces, Comments, Orphan, RunAsAgent, Selection};
use kition_kit::KitDocument;
use kition_kit::comments::CommentMembers;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// A cell of a sheet of the test's own, which is deleted, and one of the fixture's sheet.
fn places(run: &mut RunAsAgent<'_>) -> Result<CommentPlaces, String> {
    run("sheet.insert", json!({ "name": "Late orders" }))?;
    run("range.setValues", json!({ "range": "'Late orders'!B2", "values": [["Two weeks"]] }))?;
    let place = |label: &str, page: &str, quote: &str| CommentPlace {
        listed: json!({ "label": label, "page": page, "quote": quote }),
        ..CommentPlace::new(json!({ "label": label }))
    };
    Ok(CommentPlaces {
        anchor: place("'Late orders'!B2", "Late orders", "Two weeks"),
        elsewhere: place("Data!A3", "Data", "South"),
        orphan: Orphan::After(vec![("sheet.delete".to_owned(), json!({ "sheet": "Late orders" }))]),
    })
}

/// Selects the cell an anchor names, as the person does.
fn select(doc: &mut SheetDocument, anchor: &Value) -> Result<(), String> {
    doc.execute("select.set", json!({ "range": anchor["label"] })).map(drop)
}

fn passes(file: &'static str) {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let backend = || kition_sheet::backend(&kition_sheet::kit().unwrap());
    let comments =
        Comments { file, places, select: Selection::By(select), role: |doc: &mut SheetDocument, role| doc.set_comment_role(role), undoes: true };
    if let Err(failures) = comments_ready::check(kition_sheet::MANIFEST, repo, backend, comments) {
        panic!("{file}: {failures:#?}");
    }
}

#[test]
fn an_agents_comments_in_an_excel_workbook_are_as_in_every_kit() {
    passes("basic.xlsx");
}

#[test]
fn an_agents_comments_in_a_ksheet_are_as_in_every_kit() {
    passes("basic.ksheet");
}
