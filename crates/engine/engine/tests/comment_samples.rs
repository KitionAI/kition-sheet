//! The comment sample generator (`cargo run -p kition-sheet-engine --example comment-samples`)
//! keeps working: its scenario matrix is whole, and a few of its scenarios, played in-process,
//! save files that open again with the same comments (places, kinds, states, writers, texts, ids
//! and times).

#[path = "../examples/comment-samples/scenarios.rs"]
mod scenarios;
#[path = "../examples/comment-samples/spec.rs"]
mod spec;

use scenarios::{SCENARIOS, check, comments, play};

fn scenario(name: &str) -> &'static scenarios::Scenario {
    SCENARIOS.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no scenario {name}"))
}

#[test]
fn the_matrix_names_each_scenario_once() {
    let mut names: Vec<&str> = SCENARIOS.iter().map(|s| s.name).collect();
    names.sort_unstable();
    let count = names.len();
    names.dedup();
    assert_eq!(names.len(), count, "a scenario name twice: {names:?}");
    for name in [
        "note-one",
        "note-rich-runs",
        "note-shown",
        "thread-one",
        "thread-3-replies",
        "thread-resolved",
        "thread-mentions",
        "notes-and-threads",
        "several-sheets",
        "after-sort",
        "after-cut-paste",
        "after-copy-paste",
        "after-insert-rows-columns",
        "after-delete-rows-columns",
        "after-sheet-copy-rename-delete",
        "after-convert-notes",
        "text-cjk",
        "text-emoji",
        "text-rtl",
        "text-xml-special",
        "body-10000-chars",
        "scale-2000-threads-2000-notes",
        "role-commenter",
        "role-editor",
        "roundtrip-spec-threads",
        "roundtrip-spec-notes",
        "mention-only-person",
        "range-thread",
        "range-after-row-insert-delete",
        "range-after-sort",
    ] {
        scenario(name);
    }
}

#[test]
fn sampled_scenarios_reopen_with_the_same_comments() {
    for name in [
        "note-one",
        "note-rich-runs",
        "thread-3-replies",
        "several-sheets",
        "after-sort",
        "after-cut-paste",
        "after-copy-paste",
        "thread-mentions",
        "range-thread",
        "range-after-row-insert-delete",
        "text-xml-special",
        "role-commenter",
        "roundtrip-spec-threads",
    ] {
        let (s, bytes) = play(scenario(name)).unwrap_or_else(|e| panic!("{e}"));
        assert!(!comments(&s.doc().unwrap().file_workbook()).is_empty(), "{name}: the scenario left comments");
        check(&s, &bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn a_round_trip_adds_one_reply_and_one_note() {
    let (s, _) = play(scenario("roundtrip-spec-threads")).unwrap();
    let lines = comments(&s.doc().unwrap().file_workbook());
    assert!(lines.contains(&r#"  [3] "Kition Reviewer": "Checked again after opening""#.to_owned()), "{lines:#?}");
    assert!(lines.iter().any(|l| l.contains("A note added after opening")), "{lines:#?}");
    // The file's thread keeps its writers and state.
    assert!(lines.contains(&"Review!B2 thread resolved=true".to_owned()), "{lines:#?}");
    assert!(lines.contains(&r#"  [1] "Bo Chen": "@Ann Lee from the March orders""#.to_owned()), "{lines:#?}");
}
