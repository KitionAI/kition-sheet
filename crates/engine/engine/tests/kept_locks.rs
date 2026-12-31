//! On a protected sheet no paste, fill, move or painted format unlocks a cell: a locked cell that takes the
//! format of an unlocked one stays locked, and its formula hidden. Only a command that sets the formats of the
//! cells it names, where the protection lets cells be formatted, unlocks them.

use kition_sheet_core::CellRef;
use kition_sheet_engine::{DocState, Origin, Session};
use kition_sheet_model::Workbook;
use serde_json::{Value as Json, json};

const REFUSED: &str = "on a protected sheet";

/// A workbook with `cells`, those of `unlocked` made bold and unlocked, protected with `allowed`.
fn protected(cells: &[(&str, &str)], unlocked: &[&str], allowed: Json) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    for (cell, input) in cells {
        run(&mut s, "cell.set", json!({"cell": cell, "input": input}));
    }
    for range in unlocked {
        run(&mut s, "format.set", json!({"range": range, "style": {"font": {"bold": true}, "protection": {"locked": false}}}));
    }
    run(&mut s, "sheet.protect", allowed);
    s
}

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// The command is refused because of the protection, and leaves the workbook as it is.
fn refused(s: &mut Session, command: &str, params: Json) {
    let before = s.doc().unwrap().wb.clone();
    let error = s.execute(command, params.clone()).expect_err(command).to_string();
    assert!(error.contains(REFUSED), "{command} {params}: {error}");
    assert_eq!(*s.doc().unwrap().wb, *before, "{command} {params} changed the workbook");
}

fn at(cell: &str) -> CellRef {
    CellRef::parse(cell).unwrap()
}

fn input(s: &Session, cell: &str) -> String {
    s.doc().unwrap().wb.active().unwrap().input_text(at(cell))
}

/// What the cell shows of its format: bold, locked, hidden.
fn format(s: &Session, cell: &str) -> (bool, bool, bool) {
    let wb = &s.doc().unwrap().wb;
    let style = wb.styles.get(wb.active().unwrap().style_id(at(cell)));
    (style.font.bold, style.protection.locked, style.protection.hidden)
}

const LOCKED: (bool, bool, bool) = (false, true, false);
const BOLD_LOCKED: (bool, bool, bool) = (true, true, false);
const BOLD_OPEN: (bool, bool, bool) = (true, false, false);

#[test]
fn a_paste_over_a_locked_cell_that_changes_no_content_keeps_its_lock() {
    let pastes = [
        ("edit.copy", "edit.paste", json!({"at": "B4"})),
        ("edit.cut", "edit.paste", json!({"at": "B4"})),
        ("edit.copy", "edit.pasteSpecial", json!({"at": "B4", "what": "allExceptBorders"})),
        ("edit.copy", "edit.pasteSpecial", json!({"at": "B4", "what": "formats"})),
        ("edit.copy", "edit.pasteSpecial", json!({"at": "B4", "skipBlanks": true})),
        ("edit.copy", "edit.pasteSpecial", json!({"at": "B4", "transpose": true})),
    ];
    for (take, command, params) in pastes {
        let mut s = protected(&[("B1", "5"), ("B4", "5")], &["B1"], json!({}));
        run(&mut s, take, json!({"range": "B1"}));
        run(&mut s, command, params.clone());
        assert_eq!((input(&s, "B4"), format(&s, "B4")), ("5".into(), BOLD_LOCKED), "{take} {command} {params}");
        refused(&mut s, "cell.set", json!({"cell": "B4", "input": "6"}));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!((input(&s, "B1"), format(&s, "B1"), format(&s, "B4")), ("5".into(), BOLD_OPEN, LOCKED), "undone: {take} {command} {params}");
    }
    // Another value is refused, and an unlocked cell takes it as before.
    let mut s = protected(&[("B1", "5"), ("B4", "6")], &["B1", "D1:D3"], json!({}));
    run(&mut s, "edit.copy", json!({"range": "B1"}));
    refused(&mut s, "edit.paste", json!({"at": "B4"}));
    run(&mut s, "edit.paste", json!({"at": "D2"}));
    run(&mut s, "cell.set", json!({"cell": "D2", "input": "7"}));
    assert_eq!((input(&s, "D2"), format(&s, "D2")), ("7".into(), BOLD_OPEN));
}

#[test]
fn blank_cells_that_are_pasted_filled_or_moved_unlock_nothing() {
    // C1 is blank and unlocked; so are the cells of D that take the block, but not those of E.
    let sheet = || protected(&[("B1", "5")], &["B1:C1", "D4:D6"], json!({}));
    let mut s = sheet();
    run(&mut s, "edit.copy", json!({"range": "B1:C1"}));
    run(&mut s, "edit.paste", json!({"at": "D4"}));
    assert_eq!((input(&s, "D4"), format(&s, "D4"), format(&s, "E4")), ("5".into(), BOLD_OPEN, BOLD_LOCKED), "pasted");
    refused(&mut s, "cell.set", json!({"cell": "E4", "input": "6"}));
    run(&mut s, "cell.set", json!({"cell": "D4", "input": "6"}));
    for copy in [false, true] {
        let mut s = sheet();
        run(&mut s, "edit.moveCells", json!({"from": "B1:C1", "to": "D4", "copy": copy}));
        assert_eq!((input(&s, "D4"), format(&s, "D4"), format(&s, "E4")), ("5".into(), BOLD_OPEN, BOLD_LOCKED), "dragged, copy {copy}");
        refused(&mut s, "cell.set", json!({"cell": "E4", "input": "6"}));
    }
    for (command, params) in [
        ("edit.fillDown", json!({"range": "C1:C3"})),
        ("edit.autoFill", json!({"source": "C1", "target": "C1:C3", "mode": "copy"})),
        ("edit.autoFill", json!({"source": "C1", "target": "C1:C3"})),
    ] {
        let mut s = sheet();
        run(&mut s, command, params.clone());
        assert_eq!((format(&s, "C1"), format(&s, "C2").1, format(&s, "C3").1), (BOLD_OPEN, true, true), "{command} {params}");
        refused(&mut s, "cell.set", json!({"cell": "C2", "input": "6"}));
    }
}

#[test]
fn a_fill_of_equal_values_unlocks_nothing_and_one_of_formats_alone_needs_the_permission() {
    let sheet = |allowed: Json| protected(&[("A1", "7"), ("A2", "7"), ("A3", "7")], &["A1", "C1:C3"], allowed);
    for (command, params) in
        [("edit.fillDown", json!({"range": "A1:A3"})), ("edit.autoFill", json!({"source": "A1", "target": "A1:A3", "mode": "copy"}))]
    {
        let mut s = sheet(json!({}));
        run(&mut s, command, params.clone());
        assert_eq!((format(&s, "A2"), format(&s, "A3")), (BOLD_LOCKED, BOLD_LOCKED), "{command} {params}");
        refused(&mut s, "cell.set", json!({"cell": "A2", "input": "6"}));
    }
    let formats = json!({"source": "A1", "target": "A1:B1", "mode": "formats"});
    let mut s = sheet(json!({}));
    refused(&mut s, "edit.autoFill", formats.clone());
    refused(&mut s, "cell.set", json!({"cell": "B1", "input": "6"}));
    // Among unlocked cells it needs none.
    run(&mut s, "edit.autoFill", json!({"source": "C1", "target": "C1:C3", "mode": "formats"}));
    // Where cells may be formatted, the format comes and the lock stays.
    let mut s = sheet(json!({"formatCells": true}));
    run(&mut s, "edit.autoFill", formats);
    assert_eq!(format(&s, "B1"), BOLD_LOCKED);
    refused(&mut s, "cell.set", json!({"cell": "B1", "input": "6"}));
}

#[test]
fn painted_and_cleared_formats_unlock_nothing_and_a_set_one_does() {
    let mut s = protected(&[("B1", "5"), ("B4", "6")], &["B1"], json!({"formatCells": true}));
    run(&mut s, "select.set", json!({"range": "B1"}));
    run(&mut s, "edit.formatPainter", json!({}));
    run(&mut s, "edit.formatPainter", json!({"apply": "B4"}));
    assert_eq!((input(&s, "B4"), format(&s, "B4")), ("6".into(), BOLD_LOCKED));
    refused(&mut s, "cell.set", json!({"cell": "B4", "input": "7"}));
    // Whole rows and columns: their own format, and so the blank cells in them.
    for lines in ["8:9", "F:G"] {
        run(&mut s, "select.set", json!({"range": "B1"}));
        run(&mut s, "edit.formatPainter", json!({}));
        run(&mut s, "edit.formatPainter", json!({"apply": lines}));
    }
    assert_eq!((format(&s, "C8"), format(&s, "F20"), format(&s, "F8")), (BOLD_LOCKED, BOLD_LOCKED, BOLD_LOCKED));
    refused(&mut s, "cell.set", json!({"cell": "C8", "input": "7"}));
    refused(&mut s, "cell.set", json!({"cell": "F20", "input": "7"}));
    // Named by a command that sets formats, the cell is unlocked.
    run(&mut s, "cell.lock", json!({"range": "B4", "locked": false}));
    run(&mut s, "cell.set", json!({"cell": "B4", "input": "7"}));
    run(&mut s, "format.set", json!({"range": "C8", "style": {"protection": {"locked": false}}}));
    run(&mut s, "cell.set", json!({"cell": "C8", "input": "7"}));

    // A locked cell in an unlocked column whose formats are cleared does not show the column's.
    for command in ["edit.clearFormats", "edit.clearAll"] {
        let mut s = protected(&[], &["B:B"], json!({}));
        run(&mut s, "sheet.unprotect", json!({}));
        run(&mut s, "cell.lock", json!({"range": "B2", "locked": true}));
        run(&mut s, "cell.set", json!({"cell": "D9", "input": "end"}));
        run(&mut s, "sheet.protect", json!({}));
        run(&mut s, command, json!({"range": "B2"}));
        assert!(format(&s, "B2").1, "{command}");
        refused(&mut s, "cell.set", json!({"cell": "B2", "input": "7"}));
        run(&mut s, "cell.set", json!({"cell": "B3", "input": "7"}));
    }
}

#[test]
fn a_hidden_formula_stays_hidden_under_pasted_and_cleared_formats() {
    for (command, params) in [("edit.pasteSpecial", json!({"at": "A1", "what": "formats"})), ("edit.clearFormats", json!({"range": "A1"}))] {
        let mut s = protected(&[("A1", "=1+1"), ("B1", "5")], &["B1"], json!({}));
        run(&mut s, "sheet.unprotect", json!({}));
        run(&mut s, "format.set", json!({"range": "A1", "style": {"protection": {"locked": true, "hidden": true}}}));
        run(&mut s, "sheet.protect", json!({}));
        run(&mut s, "edit.copy", json!({"range": "B1"}));
        run(&mut s, command, params.clone());
        let (_, locked, hidden) = format(&s, "A1");
        assert!(locked && hidden, "{command} {params}");
    }
}

/// Rows whose format is their own: a row moved by its header brings one that unlocks, and one of columns that
/// are unlocked in part keeps them so.
#[test]
fn a_row_format_that_lands_on_a_row_leaves_its_cells_as_open_as_they_were() {
    let mut s = protected(&[("A1", "x")], &["10:10"], json!({}));
    run(&mut s, "edit.moveCells", json!({"from": "10:10", "to": "A12"}));
    assert_eq!(format(&s, "C12"), BOLD_LOCKED);
    refused(&mut s, "cell.set", json!({"cell": "C12", "input": "7"}));

    let mut s = protected(&[("A1", "x")], &["C:C", "10:10"], json!({}));
    run(&mut s, "edit.moveCells", json!({"from": "10:10", "to": "A12"}));
    refused(&mut s, "cell.set", json!({"cell": "B12", "input": "7"}));
    run(&mut s, "cell.set", json!({"cell": "C12", "input": "7"}));
}

/// In a workbook whose plain format is unlocked, a column or a row is locked by the format of its own: a blank one
/// without any does not take it away, nor does moving it.
#[test]
fn a_column_or_a_row_without_a_format_takes_no_lock_away() {
    let sheet = || {
        let mut wb = Workbook::new();
        let mut plain = wb.styles.get(Default::default()).clone();
        plain.protection.locked = false;
        wb.styles.set_default(plain);
        let mut s = Session::new();
        s.add_document(DocState::new(wb, None, "Open".into()));
        run(&mut s, "cell.set", json!({"cell": "E1", "input": "x"}));
        run(&mut s, "cell.lock", json!({"range": "C:C", "locked": true}));
        run(&mut s, "cell.lock", json!({"range": "7:7", "locked": true}));
        run(&mut s, "sheet.protect", json!({}));
        s
    };
    for params in [
        json!({"from": "A:A", "to": "C1", "copy": true}),
        json!({"from": "A:A", "to": "C1"}),
        json!({"from": "C:C", "to": "H1"}),
        json!({"from": "3:3", "to": "A7", "copy": true}),
        json!({"from": "7:7", "to": "A9"}),
    ] {
        let mut s = sheet();
        refused(&mut s, "edit.moveCells", params);
        for cell in ["C9", "B7"] {
            refused(&mut s, "cell.set", json!({"cell": cell, "input": "6"}));
        }
        // Onto a column and a row that nothing locks they go, and there cells take entries.
        run(&mut s, "edit.moveCells", json!({"from": "A:A", "to": "G1", "copy": true}));
        run(&mut s, "edit.moveCells", json!({"from": "3:3", "to": "A4", "copy": true}));
        run(&mut s, "cell.set", json!({"cell": "G4", "input": "6"}));
    }
}

/// With manual calculation an edit calculates the formulas that it enters, also one that a locked cell holds already.
/// Undone, they have the results from before.
#[test]
fn a_formula_that_is_entered_over_itself_is_calculated() {
    let sheet = |protect: bool| {
        let mut s = protected(&[("A1", "1"), ("B1", "=$A$1*2"), ("B2", "=$A$1*2")], &[], json!({}));
        run(&mut s, "sheet.unprotect", json!({}));
        run(&mut s, "cell.lock", json!({"range": "A1:C1", "locked": false}));
        run(&mut s, "formula.calculationOptions", json!({"mode": "manual"}));
        if protect {
            run(&mut s, "sheet.protect", json!({}));
        }
        run(&mut s, "cell.set", json!({"cell": "A1", "input": "5"}));
        run(&mut s, "edit.copy", json!({"range": "B1"}));
        s
    };
    let shown = |s: &Session| ["B1", "B2"].map(|cell| s.doc().unwrap().wb.active().unwrap().value(at(cell)).display());
    let over_itself = ("edit.paste", json!({"at": "B1"}), ["10", "2"]);
    let over_locked = ("edit.paste", json!({"at": "B2"}), ["2", "10"]);
    let filled = ("edit.autoFill", json!({"source": "B1", "target": "B1:B2", "mode": "copy"}), ["2", "10"]);
    for (protect, (command, params, results)) in [(false, over_itself.clone()), (true, over_itself), (true, over_locked), (true, filled)] {
        let mut s = sheet(protect);
        assert_eq!(shown(&s), ["2", "2"]);
        run(&mut s, command, params.clone());
        assert_eq!(shown(&s), results, "{command} {params}");
        assert!(format(&s, "B2").1, "{command} {params}: B2 is locked");
        for entered in ["5", "1"] {
            run(&mut s, "edit.undo", json!({}));
            assert_eq!((shown(&s), input(&s, "A1")), (["2", "2"].map(String::from), entered.to_string()), "{command} {params}");
            assert!(format(&s, "B2").1, "{command} {params}: B2 is locked");
        }
    }
}

/// A paste of which only the lock was new to a locked cell is one step, as a paste of what a cell holds is one on
/// any sheet: undoing it takes back no other step, the person's own or the agent's.
#[test]
fn a_paste_that_changes_nothing_but_a_kept_lock_is_a_step_of_its_own() {
    let mut s = protected(&[("B1", "5"), ("B4", "5")], &[], json!({}));
    run(&mut s, "sheet.unprotect", json!({}));
    for range in ["B1", "D1:D3"] {
        run(&mut s, "cell.lock", json!({"range": range, "locked": false}));
    }
    run(&mut s, "sheet.protect", json!({}));
    let entered = |s: &Session| (["D1", "D2", "B4"].map(|cell| input(s, cell)), format(s, "B4"));
    let both = (["mine", "the agent's", "5"].map(String::from), LOCKED);
    let pasted = |s: &mut Session| {
        run(s, "cell.set", json!({"cell": "D1", "input": "mine"}));
        let steps = s.doc().unwrap().undo.len();
        run(s, "edit.copy", json!({"range": "B1"}));
        run(s, "edit.paste", json!({"at": "B4"}));
        assert_eq!(s.doc().unwrap().undo.len(), steps + 1);
    };
    // After the agent's entry, it is undone and redone, and then the person's entry is undone.
    s.execute_as("cell.set", json!({"cell": "D2", "input": "the agent's"}), &Origin::agent("test")).unwrap();
    pasted(&mut s);
    for command in ["edit.undo", "edit.redo", "edit.undo"] {
        run(&mut s, command, json!({}));
        assert_eq!(entered(&s), both, "{command}");
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(entered(&s), (["", "the agent's", "5"].map(String::from), LOCKED));
    // Before the agent's entry.
    s.execute_as("edit.undo", json!({}), &Origin::agent("test")).unwrap();
    pasted(&mut s);
    s.execute_as("cell.set", json!({"cell": "D2", "input": "the agent's"}), &Origin::agent("test")).unwrap();
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(entered(&s), both);
    refused(&mut s, "cell.set", json!({"cell": "B4", "input": "6"}));
}
