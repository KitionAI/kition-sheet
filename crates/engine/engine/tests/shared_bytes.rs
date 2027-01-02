//! Every undo step keeps a workbook, and every edit makes the next one: the bytes of its pictures, and of the parts kept
//! of its file, are one value in all of them. Each step held its own, the size of every picture of the sheet.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::Arc;

use kition_sheet_engine::{MemoryBlobs, Session, Version};
use kition_sheet_model::{CellPicture, Diagram, DiagramPart, KeptPart, KeptParts, Workbook};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// The start of a picture file and then `size` bytes: read only as far as what it is.
fn bytes(of: u8, size: usize) -> Vec<u8> {
    [&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'][..], &vec![of; size]].concat()
}

/// Where the bytes of a workbook are: its picture over the cells, its picture in a cell, a smart graphic's own picture and a
/// part kept of its file.
fn places(wb: &Workbook) -> [(usize, usize); 4] {
    let sheet = &wb.sheets[0];
    let in_a_cell = sheet.cell_pictures.values().next().unwrap();
    [&sheet.images[0].data[..], &in_a_cell.data[..], &sheet.diagrams[0].drawing_parts[0].data[..], &wb.kept.parts[0].data[..]]
        .map(|data| (data.as_ptr() as usize, data.len()))
}

/// The same in the workbook as it is and in all its steps back and forward.
fn in_every_step(s: &Session) -> BTreeSet<[(usize, usize); 4]> {
    let doc = s.doc().unwrap();
    doc.undo.iter().chain(&doc.redo).map(|step| &step.wb).chain([&doc.wb]).map(|wb| places(wb)).collect()
}

/// A workbook with one of each.
fn workbook() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    {
        let wb = Arc::make_mut(&mut s.doc_mut().unwrap().wb);
        let (role, content_type) = (String::from("rId1"), String::from("image/png"));
        let part = DiagramPart { role, content_type: content_type.clone(), data: bytes(3, 3000).into(), ..Default::default() };
        let kept = KeptPart { name: "xl/media/back.png".into(), content_type, data: bytes(4, 4000).into(), ..Default::default() };
        wb.kept = KeptParts { parts: vec![kept], ..Default::default() };
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.diagrams = vec![Diagram { id: 9, drawing_parts: vec![part], ..Default::default() }];
        let picture = CellPicture { data: bytes(2, 2000).into(), mime: "image/png".into(), alt: String::new(), awaited: None };
        sheet.cell_pictures.insert(kition_sheet_core::CellRef::new(1, 5), Arc::new(picture));
    }
    let picture = kition_sheet_engine::io::base64_encode(&bytes(1, 1000));
    run(&mut s, "image.insert", json!({"placement": "overCells", "at": "B2", "base64": picture}));
    // The steps before had none.
    s.doc_mut().unwrap().undo.clear();
    s
}

#[test]
fn every_step_has_the_same_bytes() {
    let mut s = workbook();
    let sizes = [1008, 2008, 3008, 4008];
    for row in 1..=5 {
        run(&mut s, "cell.set", json!({"cell": format!("A{row}"), "input": "1"}));
    }
    let picture = json!([s.doc().unwrap().wb.sheets[0].images[0].id.to_string()]);
    run(&mut s, "drawing.transform", json!({"ids": picture, "frame": {"x": 200, "y": 100}}));
    run(&mut s, "sheet.rename", json!({"name": "Plan"}));
    run(&mut s, "row.setHeight", json!({"rows": "3", "height": 30}));
    assert_eq!(s.doc().unwrap().undo.len(), 8);
    let held = in_every_step(&s);
    assert_eq!(held.len(), 1, "one place for all 8 steps: {held:?}");
    assert_eq!(held.first().unwrap().map(|(_, size)| size), sizes);
    // Back and forward, a workbook is read from the document, whose own store has the bytes once more: two places at most,
    // however often.
    for _ in 0..3 {
        for command in ["edit.undo", "edit.undo", "edit.undo", "edit.redo"] {
            run(&mut s, command, json!({}));
        }
        run(&mut s, "cell.set", json!({"cell": "A9", "input": "1"}));
    }
    let steps = in_every_step(&s);
    for part in 0..sizes.len() {
        let places = steps.iter().map(|places| places[part]).collect::<BTreeSet<_>>();
        assert!(places.len() <= 2 && places.iter().all(|(_, size)| *size == sizes[part]), "{places:?}");
    }
    // A copy of the sheet has those of the sheet.
    run(&mut s, "sheet.move", json!({"to": 1, "copy": true}));
    let places = s.doc().unwrap().wb.sheets.iter().map(|sheet| sheet.images[0].data.as_ptr() as usize).collect::<Vec<_>>();
    assert_eq!((places.len(), places[0]), (2, places[1]));
}

/// Sends `from`'s changes that `to` lacks.
fn send(from: &mut Session, to: &mut Session) {
    let since = to.version().unwrap();
    to.add_blobs(&from.blobs_since(&since).unwrap()).unwrap();
    let changes = from.export_changes(&since).unwrap();
    to.import_changes(&changes).unwrap();
}

/// A change of someone else that is more than cells has the workbook read again.
#[test]
fn a_workbook_read_again_has_the_same_bytes() {
    let mut first = workbook();
    let open = |s: &mut Session| {
        let mut person = Session::new();
        person.open_snapshot(&s.snapshot().unwrap(), s.blobs_since(&Version::empty()).unwrap()).unwrap();
        person
    };
    let (mut a, mut b) = (open(&mut first), open(&mut first));
    let held = in_every_step(&a);
    assert_eq!(held.len(), 1);
    for (row, name) in [(1, "One"), (2, "Two"), (3, "Three")] {
        run(&mut b, "sheet.rename", json!({"name": name}));
        send(&mut b, &mut a);
        assert_eq!(a.doc().unwrap().wb.sheets[0].name, name);
        run(&mut a, "cell.set", json!({"cell": format!("A{row}"), "input": "1"}));
        send(&mut a, &mut b);
    }
    assert!(!a.doc().unwrap().undo.is_empty());
    assert_eq!(in_every_step(&a), held, "one place in every step, whoever made the others");
    // The ones the session keeps for the host are these too.
    let kept: BTreeSet<usize> = a.doc().unwrap().kdm().unwrap().blobs().0.values().map(|bytes| bytes.as_ptr() as usize).collect();
    assert!(held.first().unwrap().iter().all(|(place, _)| kept.contains(place)));
    // Bytes that come later are one value as well.
    let mut late = Session::new();
    late.open_snapshot(&first.snapshot().unwrap(), MemoryBlobs::default()).unwrap();
    assert_eq!(in_every_step(&late).first().unwrap().map(|(_, size)| size), [0; 4]);
    assert!(late.add_assets(&first.blobs_since(&Version::empty()).unwrap()).unwrap());
    assert_eq!(in_every_step(&late).first().unwrap().map(|(_, size)| size), [1008, 2008, 3008, 4008]);
}
