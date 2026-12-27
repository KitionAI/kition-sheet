//! A sheet's features and comments are objects of their own (schema freeze, 2026-11-22): two
//! changes of different ones, or of different parts of one, made one after the other, both reach a
//! peer, and the KDM states end identical. One test per container field: the `Sheet`'s `merges`,
//! `conditionalFormats`, `validations`, `tables`, `sparklines`, `pivots` and `comments`, a `Table`'s
//! `columns`, a `Comment`'s `replies`. A draft merged in (data model 6.6) can still make two
//! merged areas overlap, and make a link while rows go in above its target.

mod common;

use common::{
    Session, SharedBlobs, assert_kdm_state_clean, assert_same, assert_workbook_valid, at, draft, edit, first, merge, peer, range, rich, sync,
};
use kition_sheet_model::{CfRule, Comment, CondFormat, PivotTable, Sheet, Sparkline, Table, TableColumn, Validation, ValidationKind, Workbook};

fn pair() -> (SharedBlobs, Session, Session) {
    let blobs = SharedBlobs::default();
    let a = first(&rich(), &blobs);
    let b = peer(&a, 2, &blobs);
    (blobs, a, b)
}

/// `a` changes the first sheet one way, then another; then `b` takes both changes.
fn both(f: impl FnOnce(&mut Sheet), g: impl FnOnce(&mut Sheet)) -> (Session, Session) {
    let (blobs, mut a, mut b) = pair();
    edit(&mut a, &blobs, |wb| {
        f(data(wb));
        vec![]
    });
    edit(&mut a, &blobs, |wb| {
        g(data(wb));
        vec![]
    });
    sync(&mut a, &mut b);
    assert_eq!(a.state_hash().ok(), b.state_hash().ok(), "the KDM states are identical");
    assert_same("views", &a.model().workbook, &b.model().workbook);
    assert_workbook_valid(&a.model().workbook);
    assert_kdm_state_clean(a.kdm_state());
    let (read, _) = kdm_model::read_document(a.kdm_state(), &blobs).unwrap_or_else(|e| panic!("read: {e}"));
    assert_same("a fresh read", &a.model().workbook, &read);
    (a, b)
}

fn data(wb: &mut Workbook) -> &mut Sheet {
    wb.sheet_mut(0).unwrap_or_else(|| panic!("Data"))
}

fn sheet(s: &Session) -> &Sheet {
    &s.model().workbook.sheets[0]
}

#[test]
fn merges_made_at_once_are_both_kept() {
    let (a, _) = both(|s| s.merges.push(range("E20:F21")), |s| s.merges.push(range("H30:I31")));
    let merges = &sheet(&a).merges;
    assert!(merges.contains(&range("A12:C13")) && merges.contains(&range("E20:F21")) && merges.contains(&range("H30:I31")), "{merges:?}");
}

#[test]
fn conditional_formats_added_and_edited_at_once_are_all_kept() {
    let added = CondFormat {
        ranges: vec![range("F2:F9")],
        rule: CfRule::Expression { formula: "F2>1".into(), style: Box::default() },
        priority: 4,
        stop_if_true: false,
        in_file: Default::default(),
    };
    let (a, _) = both(
        |s| s.cond_formats.push(added.clone()),
        |s| {
            s.cond_formats[0].ranges = vec![range("B2:B9")];
            s.cond_formats[1].stop_if_true = false;
        },
    );
    let cfs = &sheet(&a).cond_formats;
    assert_eq!(cfs.len(), 4, "{cfs:?}");
    assert!(cfs.contains(&added));
    assert_eq!(cfs[0].ranges, vec![range("B2:B9")]);
    assert!(!cfs[1].stop_if_true);
}

#[test]
fn one_conditional_format_edited_in_two_fields_at_once_keeps_both() {
    let (a, _) = both(|s| s.cond_formats[0].priority = 9, |s| s.cond_formats[0].ranges = vec![range("B2:B7")]);
    let cf = &sheet(&a).cond_formats[0];
    assert_eq!((cf.priority, cf.ranges.clone()), (9, vec![range("B2:B7")]));
}

#[test]
fn validations_added_at_once_are_both_kept() {
    let v = |a1: &str, f1: &str| Validation { ranges: vec![range(a1)], kind: ValidationKind::Whole, f1: f1.into(), ..Default::default() };
    let (a, _) = both(|s| s.validations.push(v("F2:F5", "1")), |s| s.validations.push(v("G2:G5", "2")));
    let all = &sheet(&a).validations;
    assert_eq!(all.len(), 3);
    assert!(all.contains(&v("F2:F5", "1")) && all.contains(&v("G2:G5", "2")));
}

fn table(id: u32, name: &str, a1: &str) -> Table {
    Table {
        id,
        name: name.into(),
        range: range(a1),
        header_row: true,
        totals_row: false,
        columns: vec![TableColumn { name: "One".into(), totals: Default::default(), totals_label: None, formula: None }],
        style: "TableStyleLight1".into(),
        banded_rows: true,
        banded_cols: false,
        first_col: false,
        last_col: false,
        filter_button: true,
        criteria: vec![],
    }
}

#[test]
fn a_table_added_while_another_is_renamed_keeps_both() {
    let (a, _) = both(|s| s.tables.push(table(9, "Added", "K20:K24")), |s| s.tables[0].name = "Renamed".into());
    let names: Vec<&str> = sheet(&a).tables.iter().map(|t| t.name.as_str()).collect();
    assert!(names.contains(&"Added") && names.contains(&"Renamed"), "{names:?}");
}

#[test]
fn two_columns_of_one_table_edited_at_once_keep_both_edits() {
    let (a, _) = both(|s| s.tables[0].columns[0].name = "Fruit name".into(), |s| s.tables[0].columns[1].formula = Some("[@Name]&\"?\"".into()));
    let columns = &sheet(&a).tables[0].columns;
    assert_eq!(columns[0].name, "Fruit name");
    assert_eq!(columns[1].formula.as_deref(), Some("[@Name]&\"?\""));
}

#[test]
fn sparklines_added_at_once_are_both_kept() {
    let line =
        |a1: &str| Sparkline { cell: at(a1), source: "Data!B2:B5".into(), kind: Default::default(), color: Default::default(), markers: false };
    let (a, _) = both(|s| s.sparklines.push(line("G3")), |s| s.sparklines.push(line("G4")));
    let all = &sheet(&a).sparklines;
    assert_eq!(all.len(), 3);
    assert!(all.contains(&line("G3")) && all.contains(&line("G4")));
}

#[test]
fn a_pivot_added_while_another_is_renamed_keeps_both() {
    let added = PivotTable { id: 2, name: "Pivot2".into(), source: "Data!$A$1:$B$5".into(), anchor: at("P2"), ..Default::default() };
    let (a, _) = both(|s| s.pivots.push(added.clone()), |s| s.pivots[0].name = "Renamed".into());
    let names: Vec<&str> = sheet(&a).pivots.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Renamed", "Pivot2"]);
}

fn note(author: &str, text: &str) -> Comment {
    Comment { author: author.into(), text: text.into(), replies: vec![], threaded: false, resolved: false, hidden: true, ..Default::default() }
}

#[test]
fn comments_added_at_once_on_two_cells_are_both_kept() {
    let (a, _) = both(|s| _ = s.comments.insert(at("C20"), note("Ann", "first")), |s| _ = s.comments.insert(at("D20"), note("Bo", "second")));
    let comments = &sheet(&a).comments;
    assert_eq!(comments.get(&at("C20")), Some(&note("Ann", "first")));
    assert_eq!(comments.get(&at("D20")), Some(&note("Bo", "second")));
}

#[test]
fn replies_added_at_once_and_a_resolve_are_all_kept() {
    let (a, _) = both(
        |s| {
            if let Some(c) = s.comments.get_mut(&at("A2")) {
                c.replies.push(("Cy".into(), "agreed".into()));
                c.resolved = true;
            }
        },
        |s| {
            if let Some(c) = s.comments.get_mut(&at("A2")) {
                c.replies.push(("Di".into(), "not yet".into()));
            }
        },
    );
    let c = sheet(&a).comments.get(&at("A2")).cloned().unwrap_or_else(|| panic!("A2 has its comment"));
    assert!(c.resolved);
    assert_eq!(c.replies.len(), 3, "{:?}", c.replies);
    assert_eq!(c.replies[0], ("Bo".to_owned(), "yes".to_owned()));
    assert!(c.replies.contains(&("Cy".into(), "agreed".into())) && c.replies.contains(&("Di".into(), "not yet".into())));
}

#[test]
fn a_reply_edited_while_another_is_added_keeps_both() {
    let (a, _) = both(
        |s| {
            if let Some(c) = s.comments.get_mut(&at("A2")) {
                c.replies[0].1 = "yes indeed".into();
            }
        },
        |s| {
            if let Some(c) = s.comments.get_mut(&at("A2")) {
                c.replies.push(("Di".into(), "fine".into()));
            }
        },
    );
    let replies = sheet(&a).comments.get(&at("A2")).map(|c| c.replies.clone()).unwrap_or_default();
    assert_eq!(replies, [("Bo".to_owned(), "yes indeed".to_owned()), ("Di".to_owned(), "fine".to_owned())]);
}

/// A draft merges cells while the person merged cells overlapping them: both `Merge` objects are
/// in the sheet's list (the document's first, D6), and the reader keeps the document's alone (the
/// engine keeps merged areas apart). A reopened snapshot and the saved file read the same. (Both
/// areas lie on lines the sheet has; two sides padding the sheet with the same new line are the
/// same change, rules D6 and D8, see `session.rs`.)
#[test]
fn overlapping_merges_made_in_a_draft_and_meanwhile_read_as_the_documents() {
    let (blobs, mut a, _) = pair();
    let before = sheet(&a).merges.clone();
    let (mut d, base) = draft(&a, 7, &blobs);
    edit(&mut d, &blobs, |wb| {
        data(wb).merges.push(range("B2:C3"));
        vec![]
    });
    edit(&mut a, &blobs, |wb| {
        data(wb).merges.push(range("C3:D4"));
        vec![]
    });
    merge(&mut a, &d, &base).unwrap_or_else(|error| panic!("merge: {error}"));
    let mut expected = before.clone();
    expected.push(range("C3:D4"));
    assert_eq!(sheet(&a).merges, expected, "the document's merged area stays, the draft's overlapping one is not read");
    let (read, _) = kdm_model::read_document(a.kdm_state(), &blobs).unwrap_or_else(|e| panic!("read: {e}"));
    assert_same("a fresh read", &a.model().workbook, &read);
    assert_kdm_state_clean(a.kdm_state());
    let reopened = peer(&a, 8, &blobs);
    assert_eq!(sheet(&reopened).merges, expected, "a reopened snapshot reads the same");
    let saved = a.export("Book.xlsx").unwrap_or_else(|e| panic!("export: {e}"));
    let opened = Session::import("Book.xlsx", &saved, Box::new(blobs.clone()), common::actor(9)).unwrap_or_else(|e| panic!("import: {e}"));
    assert_eq!(sheet(&opened).merges, expected, "the saved file holds the same merged areas");
}

/// A link to a place in the workbook made in a draft while the person inserted rows above its
/// cell and its target: merged, the link moved with its cell and names the moved target (the
/// KDM state holds the target by row and column objects).
#[test]
fn an_internal_link_made_in_a_draft_while_rows_are_inserted_above_its_target_follows_them() {
    let (blobs, mut a, _) = pair();
    let (mut d, base) = draft(&a, 7, &blobs);
    edit(&mut d, &blobs, |wb| {
        data(wb).hyperlinks.insert(at("A5"), kition_sheet_model::Hyperlink::new("Data!B4".into(), None));
        vec![]
    });
    edit(&mut a, &blobs, |wb| vec![common::insert_rows(wb, 0, 1, 2)]);
    merge(&mut a, &d, &base).unwrap_or_else(|error| panic!("merge: {error}"));
    assert_eq!(
        sheet(&a).hyperlinks.get(&at("A5")).map(|h| h.target.as_str()),
        Some("https://example.com"),
        "the person's link from A3 moved down too"
    );
    assert_eq!(
        sheet(&a).hyperlinks.get(&at("A7")).map(|h| h.target.as_str()),
        Some("Data!B6"),
        "the link moved with its cell and names the moved cell"
    );
    let (read, _) = kdm_model::read_document(a.kdm_state(), &blobs).unwrap_or_else(|e| panic!("read: {e}"));
    assert_same("a fresh read", &a.model().workbook, &read);
    assert_kdm_state_clean(a.kdm_state());
}
