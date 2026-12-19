//! Many comments (kition-plan office-comments-1214, section 5): a workbook of 2,000 threads, a
//! third with a reply and a quarter resolved, opens, makes its KDM state, lists its threads, finds every thread's
//! place for its marker, takes an ordinary edit, lists them again and saves, each within a
//! generous time (the times are printed; the weekly report keeps the real numbers).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::time::{Duration, Instant};

use kition_kit::KitDocument;
use kition_sheet_engine::core::CellRef;
use kition_sheet_engine::model::{Comment, Workbook};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const THREADS: u32 = 2000;
/// What each step may take on a shared machine: far above what it takes, so only a step that
/// grows with the square of the threads fails.
const BUDGET: Duration = Duration::from_secs(30);

fn workbook() -> Vec<u8> {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    for i in 0..THREADS {
        let mut c =
            Comment { author: format!("Writer {}", i % 7), text: format!("Check row {i}"), threaded: true, hidden: true, ..Comment::default() };
        if i % 3 == 0 {
            c.push_reply(format!("Writer {}", (i + 1) % 7), format!("Checked {i}"), Default::default());
        }
        c.resolved = i % 4 == 0;
        sheet.comments.insert(CellRef::new(i / 4, i % 4), c);
    }
    kition_sheet_engine::io::save_bytes(&wb, "Scale.xlsx").unwrap()
}

/// Runs `step`, prints how long it took and checks it within the budget.
#[allow(clippy::disallowed_methods)] // a native test: the clock is read off wasm
fn timed<T>(what: &str, step: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = step();
    let took = start.elapsed();
    println!("{what}: {took:?}");
    assert!(took < BUDGET, "{what} took {took:?}");
    out
}

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

#[test]
fn two_thousand_threads_open_list_mark_edit_and_save() {
    let bytes = workbook();
    let mut doc = timed("open", || SheetDocument::open("Scale.xlsx", &bytes).unwrap());
    // The workbook's KDM state, which holds each thread as objects, made as the editor makes it.
    timed("the KDM state", || run(&mut doc, "editor.commentAnchor", json!({})));
    let threads = timed("comment.list", || run(&mut doc, "comment.list", json!({})));
    let threads = threads.as_array().unwrap();
    assert_eq!(threads.len(), THREADS as usize);
    assert_eq!(threads.iter().filter(|t| t["resolved"] == json!(true)).count(), (THREADS / 4) as usize);
    assert_eq!(threads.iter().filter(|t| t["comments"].as_array().unwrap().len() == 2).count(), THREADS.div_ceil(3) as usize);
    // Every thread has its place for its marker: none is left out however many there are.
    let anchors: Vec<Value> = threads.iter().map(|t| t["anchor"].clone()).collect();
    let places = timed("editor.commentPlaces", || run(&mut doc, "editor.commentPlaces", json!({ "anchors": anchors })));
    let places = places["places"].as_array().unwrap();
    assert_eq!(places.len(), THREADS as usize);
    assert!(places.iter().all(|p| p["found"] == json!(true) && p.get("area").is_some()), "every thread is found");
    timed("an edit", || run(&mut doc, "cell.set", json!({ "cell": "F3", "input": "42" })));
    let again = timed("comment.list after the edit", || run(&mut doc, "comment.list", json!({})));
    assert_eq!(again.as_array().unwrap().len(), THREADS as usize);
    let saved = timed("save", || doc.save(None).unwrap());
    let reopened = SheetDocument::open("Scale.xlsx", &saved).unwrap();
    let mut reopened = reopened;
    assert_eq!(run(&mut reopened, "comment.list", json!({})).as_array().unwrap().len(), THREADS as usize);
}
