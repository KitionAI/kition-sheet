//! What was typed into a row or a column put in comes back when the edits are done again, also where other
//! rows and columns were taken out before.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn cells(s: &Session) -> Vec<(CellRef, Value)> {
    let wb = &s.doc().unwrap().wb;
    wb.sheet(0).unwrap().cells.iter().filter(|(_, cell)| !cell.value.is_empty()).map(|(at, cell)| (at, cell.value.clone())).collect()
}

#[test]
fn an_edit_in_an_inserted_line_is_done_again_after_a_deleted_one() {
    let typed = |cell: &str, input: &str| ("cell.set", json!({"cell": cell, "input": input}));
    let edits: [Vec<(&str, Json)>; 4] = [
        vec![typed("C3", "6"), ("row.delete", json!({"rows": "2"})), ("column.insert", json!({"cols": "A"})), typed("A2", "10")],
        vec![
            typed("C3", "6"),
            ("column.delete", json!({"cols": "B"})),
            ("row.insert", json!({"rows": "1"})),
            typed("A1", "10"),
            typed("B1", "=A1*2"),
        ],
        vec![
            typed("B2", "1"),
            ("row.insert", json!({"rows": "2:3"})),
            typed("B2", "7"),
            ("row.delete", json!({"rows": "3"})),
            ("row.insert", json!({"rows": "2"})),
            typed("C2", "8"),
        ],
        vec![
            typed("A1", "1"),
            ("row.delete", json!({"rows": "1"})),
            ("row.insert", json!({"rows": "1"})),
            typed("A1", "2"),
            ("row.delete", json!({"rows": "1"})),
            typed("A1", "3"),
        ],
    ];
    for edits in edits {
        let mut s = Session::new();
        s.new_workbook();
        let mut states = vec![cells(&s)];
        for (command, params) in &edits {
            s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
            states.push(cells(&s));
        }
        // More than once: what the first round leaves must not differ either.
        for _ in 0..2 {
            for i in (0..edits.len()).rev() {
                s.execute("edit.undo", json!({})).unwrap();
                assert_eq!(cells(&s), states[i], "undone to step {i} of {edits:?}");
            }
            for (i, state) in states.iter().enumerate().skip(1) {
                s.execute("edit.redo", json!({})).unwrap();
                assert_eq!(cells(&s), *state, "done again to step {i} of {edits:?}");
            }
        }
    }
}
