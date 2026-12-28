//! What a file holds of its cells and the editor does not show (the ranges people may edit on a
//! protected sheet, scenarios, ignored errors, watched cells, the last sort, a consolidation) names
//! the same cells after rows, columns or cells came, went or moved, in the file that is saved: also
//! when two people moved them at the same time.

use std::io::{Read, Write};

use kdm_model::kition_kit::kdm::live_port::LiveRequest;
use kition_sheet_core::{CellRef, RangeRef, Value};
use kition_sheet_engine::io::{open_bytes, save_bytes};
use kition_sheet_engine::{DocState, Session, Version};
use kition_sheet_model::{Anchor, Diagram, FormControl};
use serde_json::{Value as Json, json};

const SHEET: &str = "xl/worksheets/sheet1.xml";

fn run(s: &mut Session, command: &str, params: Json) {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
}

/// The first worksheet of a saved workbook.
fn sheet_xml(file: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let mut xml = String::new();
    zip.by_name(SHEET).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

/// A workbook of the sheets `Plan`, whose part has `elements` after its cells, and `Data`; `open` is
/// in B5.
fn opened(elements: &str) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "sheet.rename", json!({"name": "Plan"}));
    run(&mut s, "cell.set", json!({"cell": "B5", "input": "open"}));
    run(&mut s, "sheet.insert", json!({"name": "Data"}));
    reopened(&patched(&saved(&s), |xml| xml.replace("</sheetData>", &format!("</sheetData>{elements}"))))
}

/// `file` with its first worksheet as `edit` gives it.
fn patched(file: &[u8], edit: impl Fn(String) -> String) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let mut part = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        part.read_to_end(&mut data).unwrap();
        if part.name() == SHEET {
            data = edit(String::from_utf8(data).unwrap()).into_bytes();
        }
        out.start_file(part.name(), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn reopened(file: &[u8]) -> Session {
    let (wb, _) = open_bytes("Plan.xlsx", file).unwrap();
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Plan.xlsx".into()));
    run(&mut s, "sheet.activate", json!({"sheet": "Plan"}));
    s
}

fn saved(s: &Session) -> Vec<u8> {
    save_bytes(&s.doc().unwrap().wb, "Plan.xlsx").unwrap()
}

/// The cells the saved file leaves open for editing.
fn open_cells(file: &[u8]) -> Option<String> {
    let xml = sheet_xml(file);
    let from = xml.split_once("<protectedRange ")?.1;
    Some(from.split_once("sqref=\"")?.1.split_once('"')?.0.to_owned())
}

#[test]
fn the_same_cells_are_open_for_editing_after_a_row_is_inserted_above_them() {
    let mut s = opened(
        r#"<sheetProtection sheet="1" insertRows="0"/><protectedRanges><protectedRange password="CC1A" sqref="B5:C6 E9" name="Input"/></protectedRanges>"#,
    );
    run(&mut s, "row.insert", json!({"rows": "2:2"}));
    let file = saved(&s);
    assert!(sheet_xml(&file).contains(r#"<protectedRange password="CC1A" sqref="B6:C7 E10" name="Input"/>"#), "{}", sheet_xml(&file));
    // Opened again, the cell the range starts at is the one that was open.
    let s = reopened(&file);
    let cells = open_cells(&saved(&s)).unwrap();
    let first = RangeRef::parse(cells.split(' ').next().unwrap()).unwrap().start;
    assert_eq!(s.doc().unwrap().wb.active().unwrap().value(first), Value::text("open"));
    assert!(s.doc().unwrap().wb.active().unwrap().value(CellRef::parse("B5").unwrap()).is_empty());
}

#[test]
fn the_ranges_people_may_edit_follow_every_change_of_the_grid() {
    let changes: [(&[(&str, Json)], Option<&str>); 13] = [
        (&[("row.insert", json!({"rows": "6:6"}))], Some("B5:C7")),
        (&[("row.insert", json!({"rows": "7:7"}))], Some("B5:C6")),
        (&[("row.delete", json!({"rows": "1:3"}))], Some("B2:C3")),
        (&[("row.delete", json!({"rows": "5:5"}))], Some("B5:C5")),
        (&[("row.delete", json!({"rows": "5:6"}))], None),
        (&[("column.insert", json!({"cols": "A:A"}))], Some("C5:D6")),
        (&[("column.delete", json!({"cols": "C:C"}))], Some("B5:B6")),
        // Some of the cells move: they are open where they are now, and nothing else is.
        (&[("cell.insert", json!({"range": "B2:B3", "shift": "down"}))], Some("C5:C6 B7:B8")),
        (&[("cell.delete", json!({"range": "B1", "shift": "up"}))], Some("C5:C6 B4:B5")),
        (&[("edit.moveCells", json!({"from": "B5", "to": "E1"}))], Some("B6:C6 C5 E1")),
        (&[("edit.moveCells", json!({"from": "A1:A2", "to": "B5"}))], Some("C5:C6")),
        (&[("edit.cut", json!({"range": "B5:C6"})), ("edit.paste", json!({"at": "E1"}))], Some("E1:F2")),
        (&[("edit.cut", json!({"range": "B5:C5"})), ("edit.paste", json!({"at": "Data!A1"}))], Some("B6:C6")),
    ];
    for (commands, open) in changes {
        let mut s = opened(r#"<protectedRanges><protectedRange sqref="B5:C6" name="Input"/></protectedRanges>"#);
        for (command, params) in commands {
            run(&mut s, command, params.clone());
        }
        assert_eq!(open_cells(&saved(&s)).as_deref(), open, "{commands:?}");
        // Undone, they are the file's again.
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(open_cells(&saved(&s)).as_deref(), Some("B5:C6"), "{commands:?}, undone");
    }
}

#[test]
fn what_else_names_cells_follows_them() {
    let mut s = opened(
        r#"<scenarios current="1" show="0" sqref="D8"><scenario name="Best" count="2"><inputCells r="B2" val="1"/><inputCells r="B5" val="2"/></scenario><scenario name="Worst" count="1"><inputCells r="B2" val="3"/></scenario></scenarios><sortState ref="B4:C6"><sortCondition ref="C4:C6"/></sortState><dataConsolidate function="sum"><dataRefs count="2"><dataRef ref="A2:B3" sheet="Data"/><dataRef name="Totals"/></dataRefs></dataConsolidate><cellWatches><cellWatch r="B2"/><cellWatch r="B5"/></cellWatches><ignoredErrors><ignoredError sqref="B2 B5:B6" numberStoredAsText="1"/></ignoredErrors>"#,
    );
    let holds = |s: &Session, wanted: &[&str]| {
        let xml = sheet_xml(&saved(s));
        for wanted in wanted {
            assert!(xml.contains(wanted), "{wanted} in {xml}");
        }
    };
    run(&mut s, "row.insert", json!({"rows": "1:1"}));
    holds(
        &s,
        &[
            r#"<scenarios current="1" show="0" sqref="D9"><scenario name="Best" count="2"><inputCells r="B3" val="1"/><inputCells r="B6" val="2"/></scenario>"#,
            r#"<sortState ref="B5:C7"><sortCondition ref="C5:C7"/></sortState>"#,
            r#"<cellWatches><cellWatch r="B3"/><cellWatch r="B6"/></cellWatches>"#,
            r#"<ignoredError sqref="B3 B6:B7" numberStoredAsText="1"/>"#,
            // Its cells are on the other sheet.
            r#"<dataRef ref="A2:B3" sheet="Data"/>"#,
        ],
    );
    // What names only cells that are gone goes, the rest stays.
    run(&mut s, "row.delete", json!({"rows": "3:3"}));
    holds(
        &s,
        &[
            r#"<scenarios sqref="D8"><scenario name="Best" count="1"><inputCells r="B5" val="2"/></scenario></scenarios>"#,
            r#"<cellWatches><cellWatch r="B5"/></cellWatches>"#,
            r#"<ignoredError sqref="B5:B6" numberStoredAsText="1"/>"#,
        ],
    );
    run(&mut s, "row.insert", json!({"sheet": "Data", "rows": "1:1"}));
    run(&mut s, "sheet.rename", json!({"sheet": "Data", "name": "Figures"}));
    holds(&s, &[r#"<dataRefs count="2"><dataRef ref="A3:B4" sheet="Figures"/><dataRef name="Totals"/></dataRefs>"#]);
    run(&mut s, "sheet.delete", json!({"sheet": "Figures"}));
    holds(&s, &[r#"<dataConsolidate function="sum"><dataRefs count="1"><dataRef name="Totals"/></dataRefs></dataConsolidate>"#]);
}

/// The document of `s` in the hands of two people who edit it live.
fn shared(s: &mut Session) -> [Session; 2] {
    let snapshot = s.snapshot().unwrap();
    [(); 2].map(|()| {
        let mut person = Session::new();
        person.open_snapshot(&snapshot, s.blobs_since(&Version::empty()).unwrap()).unwrap();
        live(&mut person, LiveRequest::Start(0));
        person
    })
}

fn live(s: &mut Session, request: LiveRequest) {
    request.through(|key| s.import_changes(key).map_err(|e| e.to_string()), str::to_owned).unwrap();
}

/// What each of two people did, sent and taken in by the other: `a`'s first, so `b`'s come after them.
fn exchange([a, b]: &mut [Session; 2]) {
    let send = |seq: u64, from: &mut Session, to: &mut Session| {
        let export = |key: &[u8]| from.export_changes(&Version::decode(key).unwrap()).map_err(|e| e.to_string());
        let did = LiveRequest::Export.through(export, str::to_owned).unwrap();
        live(from, LiveRequest::Accept(seq, did.clone()));
        live(to, LiveRequest::Receive(seq, did, None));
    };
    send(1, a, b);
    send(2, b, a);
}

/// `regressions/issue-default-row-height-kept`: the shared document has the default row height that the
/// file measured, so who has only that document writes a file with the same one.
#[test]
fn the_default_row_height_of_a_file_is_written_from_the_shared_document() {
    let measured = r#"<sheetFormatPr defaultRowHeight="14"/>"#;
    let file = patched(&saved(&opened("")), |xml| {
        let (before, rest) = xml.split_once("<sheetFormatPr").unwrap();
        format!("{before}{measured}{}", rest.split_once("/>").unwrap().1)
    });
    let mut people = shared(&mut reopened(&file));
    run(&mut people[0], "cell.set", json!({"sheet": "Plan", "cell": "A1", "input": "12345678"}));
    run(&mut people[1], "row.insert", json!({"sheet": "Plan", "rows": "3:3"}));
    exchange(&mut people);
    for person in &people {
        let xml = sheet_xml(&saved(person));
        assert!(xml.contains(measured) && xml.contains("12345678"), "{xml}");
    }
}

#[test]
fn what_two_people_insert_and_delete_at_once_both_moves_them() {
    let kept = r#"<protectedRanges><protectedRange sqref="B5:C6 E9" name="Input"/><protectedRange sqref="A4" name="Note"/></protectedRanges><scenarios><scenario name="Best" count="1"><inputCells r="B5" val="2"/></scenario></scenarios><dataConsolidate function="sum"><dataRefs count="1"><dataRef ref="A2:B3" sheet="Data"/></dataRefs></dataConsolidate>"#;
    // Read back from the shared document, what nobody moved is as the file had it.
    let mut people = shared(&mut opened(kept));
    for person in &people {
        assert_eq!(person.doc().unwrap().wb.sheets[0].kept.xml, opened(kept).doc().unwrap().wb.sheets[0].kept.xml);
    }
    run(&mut people[0], "row.insert", json!({"sheet": "Plan", "rows": "1:1"}));
    run(&mut people[0], "row.insert", json!({"sheet": "Data", "rows": "1:1"}));
    run(&mut people[1], "row.insert", json!({"sheet": "Plan", "rows": "2:3"}));
    run(&mut people[1], "column.insert", json!({"sheet": "Plan", "cols": "D:D"}));
    run(&mut people[1], "sheet.rename", json!({"sheet": "Data", "name": "Figures"}));
    exchange(&mut people);
    for person in &people {
        let xml = sheet_xml(&saved(person));
        for wanted in [
            r#"<protectedRange sqref="B8:C9 F12" name="Input"/><protectedRange sqref="A7" name="Note"/>"#,
            r#"<inputCells r="B8" val="2"/>"#,
            r#"<dataRef ref="A3:B4" sheet="Figures"/>"#,
        ] {
            assert!(xml.contains(wanted), "{wanted} in {xml}");
        }
    }
    // A range whose cells one of them deletes is not one of other cells, whoever wrote last.
    for first in [0, 1] {
        let mut people = shared(&mut opened(kept));
        run(&mut people[first], "row.delete", json!({"sheet": "Plan", "rows": "4:6"}));
        run(&mut people[1 - first], "row.insert", json!({"sheet": "Plan", "rows": "1:1"}));
        exchange(&mut people);
        for person in &people {
            let xml = sheet_xml(&saved(person));
            assert!(xml.contains(r#"<protectedRanges><protectedRange sqref="E7" name="Input"/></protectedRanges>"#), "{xml}");
            assert!(!xml.contains("<scenarios"), "{xml}");
        }
    }
}

#[test]
fn a_smart_graphic_moves_with_the_rows_two_people_insert_at_once() {
    let mut s = opened("");
    let mut wb = (*s.doc().unwrap().wb).clone();
    let anchor = Anchor { cell: CellRef::parse("C5").unwrap(), width: 200.0, height: 100.0, ..Anchor::default() };
    wb.sheet_mut(0).unwrap().diagrams.push(Diagram { id: 7, anchor, name: "Steps".into(), ..Diagram::default() });
    s = Session::new();
    s.add_document(DocState::new(wb, None, "Plan.xlsx".into()));
    let mut people = shared(&mut s);
    run(&mut people[0], "row.insert", json!({"sheet": "Plan", "rows": "1:1"}));
    run(&mut people[1], "row.insert", json!({"sheet": "Plan", "rows": "2:3"}));
    run(&mut people[1], "column.insert", json!({"sheet": "Plan", "cols": "A:A"}));
    exchange(&mut people);
    for person in &people {
        let diagram = &person.doc().unwrap().wb.sheets[0].diagrams[0];
        assert_eq!((diagram.anchor.cell.a1().as_str(), diagram.name.as_str()), ("D8", "Steps"));
    }
}

/// The sheet `Plan` with a list over B5:D7 as a file has it, which takes its words from `Data` and puts
/// the chosen one in E5; `flags` says how it goes with the cells.
fn with_control(flags: &str) -> Session {
    let mut wb = (*opened("").doc().unwrap().wb).clone();
    let at = |cell: &str| CellRef::parse(cell).unwrap();
    wb.sheet_mut(0).unwrap().form_controls.push(FormControl {
        vml: format!(
            r##"<v:shape id="_x0000_s1025" type="#_x0000_t201"><x:ClientData ObjectType="Drop">{flags}<x:Anchor>1, 8, 4, 4, 3, 16, 6, 10</x:Anchor><x:FmlaRange>Data!$A$1:$A$3</x:FmlaRange><x:FmlaLink>$E$5</x:FmlaLink></x:ClientData></v:shape>"##
        ),
        props: Some(r#"<formControlPr objectType="Drop" fmlaLink="$E$5" fmlaRange="Data!$A$1:$A$3"/>"#.into()),
        shape_id: 1025,
        kind: "Drop".into(),
        from: (at("B5"), 8.0, 4.0),
        to: (at("D7"), 16.0, 10.0),
        ..FormControl::default()
    });
    let mut s = Session::new();
    s.add_document(DocState::new(wb, None, "Plan.xlsx".into()));
    s
}

/// What is said of the control in the file: its place, the cells of its words and the one it is linked to.
fn control(s: &Session) -> [String; 3] {
    let control = &s.doc().unwrap().wb.sheets[0].form_controls[0];
    let said = |name: &str| control.vml.split_once(&format!("<x:{name}>")).unwrap().1.split_once('<').unwrap().0.to_owned();
    let all = ["Anchor", "FmlaRange", "FmlaLink"].map(said);
    let props = control.props.as_deref().unwrap();
    assert!(props.contains(&format!("fmlaLink=\"{}\" fmlaRange=\"{}\"", all[2], all[1])), "{props}");
    let [(from, x1, y1), (to, x2, y2)] = [control.from, control.to];
    let place = [from.col as f32, x1, from.row as f32, y1, to.col as f32, x2, to.row as f32, y2].map(|part| (part.round() as i64).to_string());
    assert_eq!(all[0], place.join(", "), "it is drawn where the file says");
    all
}

#[test]
fn a_form_control_goes_with_its_cells() {
    let after = |flags: &str, changes: &[(&str, Json)]| {
        let mut s = with_control(flags);
        for (command, params) in changes {
            run(&mut s, command, params.clone());
        }
        control(&s)
    };
    let said = |place: &str, words: &str, linked: &str| [place, words, linked].map(str::to_owned);
    let words = "Data!$A$1:$A$3";
    assert_eq!(after("", &[]), said("1, 8, 4, 4, 3, 16, 6, 10", words, "$E$5"));
    let above = ("row.insert", json!({"sheet": "Plan", "rows": "1:2"}));
    assert_eq!(after("", std::slice::from_ref(&above)), said("1, 8, 6, 4, 3, 16, 8, 10", words, "$E$7"));
    let left = ("column.insert", json!({"sheet": "Plan", "cols": "A:A"}));
    assert_eq!(after("", &[left]), said("2, 8, 4, 4, 4, 16, 6, 10", words, "$F$5"));
    // Rows that come under it make it longer, unless it keeps its size; both follow what they read.
    let under = ("row.insert", json!({"sheet": "Plan", "rows": "6:7"}));
    assert_eq!(after("", std::slice::from_ref(&under)), said("1, 8, 4, 4, 3, 16, 8, 10", words, "$E$5"));
    assert_eq!(after("<x:SizeWithCells/>", &[under]), said("1, 8, 4, 4, 3, 16, 6, 10", words, "$E$5"));
    // One that stays where it is still puts the choice in its cell.
    assert_eq!(after("<x:MoveWithCells/><x:SizeWithCells/>", std::slice::from_ref(&above)), said("1, 8, 4, 4, 3, 16, 6, 10", words, "$E$7"));
    // The row it begins in goes: it begins at the row that is there now.
    let first = ("row.delete", json!({"sheet": "Plan", "rows": "5:5"}));
    let [place, _, linked] = after("", &[first]);
    assert_eq!((place.as_str(), linked.as_str()), ("1, 8, 4, 0, 3, 16, 5, 10", "#REF!"));
    // The cells of its words are on another sheet.
    let there = [("row.insert", json!({"sheet": "Data", "rows": "1:1"})), ("sheet.rename", json!({"sheet": "Data", "name": "Words"}))];
    assert_eq!(after("", &there), said("1, 8, 4, 4, 3, 16, 6, 10", "Words!$A$2:$A$4", "$E$5"));
    // Undo takes it back with the rows.
    assert_eq!(after("", &[above, ("edit.undo", json!({}))]), after("", &[]));
}
