//! Rich text cells through the KDM (plan K5): a cell's runs are marks on its `text` field, one key
//! per run property. A rich cell reads back with every property; two formattings of one run, one
//! after the other, both reach a peer; replacing the text with plain text unmarks it; and a 0.4.x
//! KDM state, whose schema lacks the newer mark keys (`fontClass`, `charset`, `scheme`, `extra`), reads
//! the cell with the marks it knows and its typing leaves the others in place.

mod common;

use std::sync::Arc;

use common::{Session, SharedBlobs, assert_kdm_state_clean, assert_same, assert_workbook_valid, at, edit, first, peer, rich_runs, sync};
use kition_kit::kdm::{ActorId, KdmState, ObjectId, Origin, Schema};
use kition_kit::session::{KitModel, TextRun as Marked};
use kition_sheet_core::Value;
use kition_sheet_model::{Cell, RichText, RunFont, StyleId, TextRun, Workbook};
use serde_json::json;

fn base() -> Workbook {
    let mut wb = Workbook::new();
    if let Some(s) = wb.sheet_mut(0) {
        s.set_cell(at("A1"), Cell::rich_text(rich_runs(), StyleId::DEFAULT));
        s.set_cell(at("A2"), Cell::value(Value::text("plain")));
    }
    wb
}

fn pair() -> (SharedBlobs, Session, Session) {
    let blobs = SharedBlobs::default();
    let a = first(&base(), &blobs);
    let b = peer(&a, 2, &blobs);
    (blobs, a, b)
}

fn assert_converged(a: &Session, b: &Session) {
    assert_eq!(a.state_hash().ok(), b.state_hash().ok(), "same KDM state state");
    assert_same("views", &a.model().workbook, &b.model().workbook);
    assert_workbook_valid(&a.model().workbook);
    assert_kdm_state_clean(a.kdm_state());
}

fn cell(s: &Session, a1: &str) -> Cell {
    s.model().workbook.sheets[0].cell(at(a1)).cloned().unwrap_or_else(|| panic!("no cell {a1}"))
}

fn runs(s: &Session, a1: &str) -> Vec<TextRun> {
    cell(s, a1).runs().map(|r| r.runs.clone()).unwrap_or_default()
}

fn font(runs: &[TextRun], at: usize) -> RunFont {
    runs.get(at).map(|r| r.font.clone()).unwrap_or_default()
}

/// Sets `a1`'s runs: `f` edits a copy of the cell's runs.
fn restyle(wb: &mut Workbook, a1: &str, f: impl FnOnce(&mut Vec<TextRun>)) {
    let sheet = wb.sheet_mut(0).unwrap_or_else(|| panic!("sheet"));
    let c = sheet.cells.get_mut(at(a1)).unwrap_or_else(|| panic!("cell {a1}"));
    let mut runs = c.rich.as_ref().map(|r| r.runs.clone()).unwrap_or_else(|| vec![TextRun::new(c.value.display(), RunFont::default())]);
    f(&mut runs);
    c.rich = RichText::new(runs).map(Arc::new);
}

/// Splits run `k` at character `at`, so the part after can be formatted on its own.
fn split(runs: &mut Vec<TextRun>, k: usize, at: usize) {
    let run = runs.remove(k);
    let (head, tail): (String, String) = (run.text.chars().take(at).collect(), run.text.chars().skip(at).collect());
    runs.insert(k, TextRun::new(tail, run.font.clone()));
    runs.insert(k, TextRun::new(head, run.font));
}

#[test]
fn a_rich_cell_reads_back_with_every_property() {
    let blobs = SharedBlobs::default();
    let s = first(&common::rich(), &blobs);
    let (read, _) = kdm_model::read_document(s.kdm_state(), &blobs).unwrap_or_else(|e| panic!("read: {e}"));
    assert_same("rich text round trip", &common::rich(), &read);
    let c = read.sheets[0].cell(at("E6")).unwrap_or_else(|| panic!("E6"));
    // A run's colour reads back as the colour it is (the stored shared colour), not the file's
    // spelling of it (an unrounded tint).
    let mut expected = rich_runs();
    for run in &mut expected.runs {
        run.font.color = run.font.color.as_ref().and_then(kition_sheet_model::RunColor::shared).map(kition_sheet_model::RunColor::from_shared);
    }
    assert_eq!(c.runs(), Some(&expected));

    // In the KDM state: one mark per property, the newer ones included.
    let s = first(&base(), &blobs);
    let marked = s.kdm_state().text_delta(&object_of(&s, "A1"), "text").unwrap_or_else(|e| panic!("delta: {e}"));
    assert_eq!(marked.len(), 3);
    let keys: Vec<&str> = marked[0].attributes.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["baseline", "bold", "charset", "color", "extra", "fontClass", "fontFamily", "fontSize", "italic", "strikethrough", "themeFont", "underline"],
        "every property of the first run"
    );
    assert_eq!(marked[0].attributes.get("extra"), Some(&json!({ "outline": true, "shadow": false, "condense": true, "extend": false })));
    assert!(marked[2].attributes.is_empty(), "the plain run");
}

fn object_of(s: &Session, a1: &str) -> ObjectId {
    let c = at(a1);
    let ids = s.model().ids();
    let sheet = &ids.sheets[0];
    let key = format!("{}:{}", sheet.rows[c.row as usize].as_str(), sheet.cols[c.col as usize].as_str());
    let v = s.kdm_state().map_get(&sheet.object, "cells", &key).unwrap_or_else(|e| panic!("cells: {e}"));
    ObjectId::from_string(v.as_str().unwrap_or_else(|| panic!("{a1} names a Cell object, not {v}")))
}

#[test]
fn formatting_one_run_twice_keeps_both_properties() {
    let (blobs, mut a, mut b) = pair();
    edit(&mut a, &blobs, |wb| {
        restyle(wb, "A1", |runs| runs[1].font.italic = Some(true));
        vec![]
    });
    edit(&mut a, &blobs, |wb| {
        restyle(wb, "A1", |runs| runs[1].font.strike = Some(true));
        vec![]
    });
    sync(&mut a, &mut b);
    assert_converged(&a, &b);
    let got = runs(&a, "A1");
    assert_eq!(font(&got, 1), RunFont { italic: Some(true), strike: Some(true), ..rich_runs().runs[1].font.clone() });
}

#[test]
fn plain_text_over_a_rich_cell_unmarks_it_and_new_runs_mark_a_plain_cell() {
    let (blobs, mut a, mut b) = pair();
    edit(&mut a, &blobs, |wb| {
        if let Some(s) = wb.sheet_mut(0) {
            s.set_cell(at("A1"), Cell::value(Value::text("Total due now")));
        }
        restyle(wb, "A2", |runs| {
            split(runs, 0, 2);
            runs[0].font.underline = Some(kition_sheet_model::Underline::Single);
        });
        vec![]
    });
    sync(&mut a, &mut b);
    assert_converged(&a, &b);
    assert_eq!(cell(&b, "A1").rich, None, "the text is plain again");
    assert_eq!(
        runs(&b, "A2"),
        vec![
            TextRun::new("pl", RunFont { underline: Some(kition_sheet_model::Underline::Single), ..RunFont::default() }),
            TextRun::new("ain", RunFont::default()),
        ]
    );
    let delta = b.kdm_state().text_delta(&object_of(&b, "A1"), "text").unwrap_or_else(|e| panic!("delta: {e}"));
    assert_eq!(delta, vec![Marked::new("Total due now")], "no mark left behind");
}

/// The `Cell` schema of Kition Sheet 0.4.x: no `fontClass`, `charset`, `themeFont` or `extra` marks,
/// the same schema version.
fn schema_0_4() -> Arc<Schema> {
    let mut raw: serde_json::Value = serde_json::from_str(include_str!("../model/schema.json")).unwrap_or_else(|e| panic!("schema: {e}"));
    let marks = raw["types"]["Cell"]["fields"]["text"]["marks"].as_object_mut().unwrap_or_else(|| panic!("marks"));
    for key in ["fontClass", "charset", "themeFont", "extra"] {
        assert!(marks.remove(key).is_some(), "{key} is declared");
    }
    Arc::new(Schema::parse(&raw.to_string()).unwrap_or_else(|e| panic!("0.4 schema: {e}")))
}

#[test]
fn a_0_4_peer_reads_rich_cells_and_its_typing_keeps_the_newer_marks() {
    let (_blobs, a, _) = pair();
    let actor = ActorId::from_u64(44).unwrap_or_else(|_| panic!("actor"));
    let snapshot = a.kdm_state().snapshot().unwrap_or_else(|e| panic!("snapshot: {e}"));
    let mut old = KdmState::load(schema_0_4(), &snapshot, actor).unwrap_or_else(|e| panic!("a 0.4 kit opens the KDM state: {e}"));
    assert_eq!(old.min_schema_version(), a.kdm_state().min_schema_version(), "no schema version raised");

    // It reads the marks it declares, and the text.
    let object = object_of(&a, "A1");
    let seen = old.text_delta(&object, "text").unwrap_or_else(|e| panic!("old delta: {e}"));
    assert_eq!(seen.iter().map(|r| r.insert.as_str()).collect::<String>(), "Total due now");
    assert!(seen[0].attributes.contains_key("bold") && !seen[0].attributes.contains_key("fontClass"), "{seen:?}");
    let (read, _) = kdm_model::read_document(&old, a.blobs()).unwrap_or_else(|e| panic!("old read: {e}"));
    let first = read.sheets[0].cell(at("A1")).and_then(Cell::runs).map(|r| r.runs[0].font.clone()).unwrap_or_default();
    let known = RunFont {
        family: None,
        charset: None,
        scheme: None,
        outline: None,
        shadow: None,
        condense: None,
        extend: None,
        // The colour as stored, the shared colour (the file's unrounded tint is not kept).
        color: rich_runs().runs[0].font.color.as_ref().and_then(kition_sheet_model::RunColor::shared).map(kition_sheet_model::RunColor::from_shared),
        ..rich_runs().runs[0].font.clone()
    };
    assert_eq!(first, known, "the properties it knows");

    // It types into the first run (a 0.4 bridge writes characters, then its own marks).
    old.transact(&Origin::person("user:old"), |tx| tx.text_insert(&object, "text", 5, " sum")).unwrap_or_else(|e| panic!("old typing: {e}"));
    let mut new = KdmState::load(kdm_model::SheetModel::schema(), &snapshot, ActorId::from_u64(45).unwrap_or_else(|_| panic!("actor")))
        .unwrap_or_else(|e| panic!("load: {e}"));
    new.import_changes(&old.export_changes(&new.version()).unwrap_or_else(|e| panic!("export: {e}"))).unwrap_or_else(|e| panic!("import: {e}"));
    let (read, _) = kdm_model::read_document(&new, a.blobs()).unwrap_or_else(|e| panic!("read: {e}"));
    let c = read.sheets[0].cell(at("A1")).unwrap_or_else(|| panic!("A1"));
    assert_eq!(c.value, Value::text("Total sum due now"));
    let got = c.runs().map(|r| r.runs.clone()).unwrap_or_default();
    // The colour as stored: the shared colour (the file's unrounded tint is not kept).
    let mut font = rich_runs().runs[0].font.clone();
    font.color = font.color.as_ref().and_then(kition_sheet_model::RunColor::shared).map(kition_sheet_model::RunColor::from_shared);
    assert_eq!(got[0], TextRun::new("Total sum ", font), "the newer marks cover the old peer's typing too");
}
