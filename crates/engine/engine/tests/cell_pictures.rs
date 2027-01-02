//! Pictures in cells: rows are told apart by them, they go where their cells go, a locked one stays, and
//! one whose bytes the host has not given yet is still the picture it is wherever it is copied.

use std::sync::Arc;

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::io::{open_bytes, save_bytes};
use kition_sheet_engine::{DocState, MemoryBlobs, Session};
use kition_sheet_model::{CellPicture, Diagram, DiagramPart, KeptPart, KeptParts, Workbook};
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn at(cell: &str) -> CellRef {
    CellRef::parse(cell).unwrap()
}

fn value(s: &Session, cell: &str) -> Value {
    s.doc().unwrap().wb.active().unwrap().value(at(cell))
}

/// A 1 x 1 picture of one colour, as base64.
fn picture(colour: [u8; 3]) -> String {
    let mut png = Vec::new();
    let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1, 1, image::Rgb(colour)));
    image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    kition_sheet_engine::io::base64_encode(&png)
}

#[test]
fn rows_that_differ_by_their_picture_alone_are_no_duplicates() {
    // Rows 2 to 5: red, blue, red again (another alternative text), none.
    let pictured = || {
        let mut s = Session::new();
        s.new_workbook();
        let rows = json!([["Colour", "Kind"], [null, "Dot"], [null, "Dot"], [null, "Dot"], [null, "Dot"]]);
        run(&mut s, "range.setValues", json!({"range": "A1", "values": rows}));
        for (cell, colour, alt) in [("A2", [255, 0, 0], "First"), ("A3", [0, 0, 255], "Second"), ("A4", [255, 0, 0], "Third")] {
            run(&mut s, "image.insert", json!({"placement": "cell", "at": cell, "base64": picture(colour), "altText": alt}));
        }
        s
    };
    let shown = |s: &Session| -> Vec<Option<String>> {
        let pictures = &s.doc().unwrap().wb.active().unwrap().cell_pictures;
        ["A2", "A3", "A4", "A5"].map(|cell| pictures.get(&at(cell)).map(|picture| picture.alt.clone())).to_vec()
    };
    let named = |alt: &str| Some(alt.to_owned());
    let mut s = pictured();
    let answer = run(&mut s, "data.removeDuplicates", json!({"range": "A1:B5", "header": true}));
    assert_eq!(answer, json!({"removed": 1, "remaining": 3}), "the second red one");
    assert_eq!(shown(&s), [named("First"), named("Second"), None, None]);
    assert_eq!((value(&s, "B4"), value(&s, "B5")), (Value::Text("Dot".into()), Value::Empty));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(shown(&s), [named("First"), named("Second"), named("Third"), None]);
    // A column without the pictures compares as before.
    let answer = run(&mut s, "data.removeDuplicates", json!({"range": "A1:B5", "header": true, "columns": ["B"]}));
    assert_eq!(answer, json!({"removed": 3, "remaining": 1}));
}

/// The colour of the picture in each of `cells`: the one it was made with, or none.
fn colours(s: &Session, cells: &[&str]) -> Vec<Option<&'static str>> {
    let pictures = &s.doc().unwrap().wb.active().unwrap().cell_pictures;
    let named = [("red", [255, 0, 0]), ("blue", [0, 0, 255])].map(|(name, colour)| (name, picture(colour)));
    let of = |data: &[u8]| {
        let data = kition_sheet_engine::io::base64_encode(data);
        named.iter().find(|(_, picture)| *picture == data).map(|(name, _)| *name)
    };
    cells.iter().map(|cell| pictures.get(&at(cell)).and_then(|picture| of(&picture.data))).collect()
}

#[test]
fn unique_rows_of_the_advanced_filter_go_by_their_pictures_and_take_them_along() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({"range": "B1", "values": [["Kind"], ["Dot"], ["Dot"], ["Dot"]]}));
    for (cell, colour) in [("A2", [255, 0, 0]), ("A3", [255, 0, 0]), ("A4", [0, 0, 255]), ("D4", [255, 0, 0])] {
        run(&mut s, "image.insert", json!({"placement": "cell", "at": cell, "base64": picture(colour), "altText": "Dot"}));
    }
    run(&mut s, "cell.set", json!({"cell": "K1", "input": "Kind"}));
    let filter = json!({"range": "A1:B4", "criteria": "K1:K2", "unique": true, "copyTo": "D1"});
    assert_eq!(run(&mut s, "data.advancedFilter", filter)["matched"], json!(2));
    assert_eq!(colours(&s, &["D1", "D2", "D3", "D4"]), [None, Some("red"), Some("blue"), None]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(colours(&s, &["D2", "D3", "D4"]), [None, None, Some("red")]);
}

/// A picture whose bytes the host has not given yet is told apart by its reference, and is still the
/// same picture where its cell went once they are here: it was written as an empty one there.
#[test]
fn a_picture_that_has_not_loaded_stays_itself_where_its_cell_goes() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({"range": "B1", "values": [["Order"], [1], [1], [1], [3]]}));
    for (cell, colour) in [("A2", [255, 0, 0]), ("A3", [255, 0, 0]), ("A4", [0, 0, 255]), ("A5", [255, 0, 0])] {
        run(&mut s, "image.insert", json!({"placement": "cell", "at": cell, "base64": picture(colour), "altText": "Dot"}));
    }
    let snapshot = s.snapshot().unwrap();
    let bytes = s.doc().unwrap().kdm().unwrap().blobs().clone();
    let column = ["A2", "A3", "A4", "A5"];
    for (command, params, answer, expected) in [
        (
            "data.removeDuplicates",
            json!({"range": "A1:B5", "header": true}),
            Some(json!({"removed": 1, "remaining": 3})),
            [Some("red"), Some("blue"), Some("red"), None],
        ),
        (
            "data.sort",
            json!({"range": "A1:B5", "header": true, "keys": [{"column": "B", "order": "desc"}]}),
            None,
            [Some("red"), Some("red"), Some("red"), Some("blue")],
        ),
    ] {
        let mut bare = Session::new();
        bare.open_snapshot(&snapshot, kition_sheet_engine::MemoryBlobs::default()).unwrap();
        assert_eq!(colours(&bare, &column), [None; 4], "the pictures are not here");
        let answered = run(&mut bare, command, params);
        if let Some(answer) = answer {
            assert_eq!(answered, answer);
        }
        let mut there = Session::new();
        there.open_snapshot(&bare.snapshot().unwrap(), bytes.clone()).unwrap();
        assert_eq!(colours(&there, &column), expected, "{command}");
    }
}

/// A session on the workbook of `s` that the host has given no bytes to, and those bytes.
fn not_loaded(s: &mut Session) -> (Session, MemoryBlobs) {
    let snapshot = s.snapshot().unwrap();
    let mut bare = Session::new();
    bare.open_snapshot(&snapshot, MemoryBlobs::default()).unwrap();
    (bare, s.doc().unwrap().kdm().unwrap().blobs().clone())
}

/// `s` as it opens where every picture is at hand.
fn opened(s: &mut Session, bytes: &MemoryBlobs) -> Session {
    let mut there = Session::new();
    there.open_snapshot(&s.snapshot().unwrap(), bytes.clone()).unwrap();
    there
}

/// A workbook with a picture in A2 and the cell under it.
fn one_picture(colour: [u8; 3]) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "range.setValues", json!({"range": "B1", "values": [["Kind"], ["Dot"], ["Dot"]]}));
    run(&mut s, "image.insert", json!({"placement": "cell", "at": "A2", "base64": picture(colour), "altText": "Dot"}));
    s
}

#[test]
fn a_picture_copied_before_it_loaded_pastes_loaded() {
    let (mut s, bytes) = not_loaded(&mut one_picture([255, 0, 0]));
    run(&mut s, "edit.copy", json!({"range": "A2"}));
    assert!(s.add_assets(&bytes).unwrap());
    run(&mut s, "edit.paste", json!({"at": "A3"}));
    assert_eq!(colours(&s, &["A2", "A3"]), [Some("red"); 2]);
    let answer = run(&mut s, "data.removeDuplicates", json!({"range": "A1:B3", "header": true}));
    assert_eq!(answer, json!({"removed": 1, "remaining": 1}));
}

/// A picture that has loaded and one that has not are the same when their bytes are.
#[test]
fn a_loaded_picture_is_the_one_that_has_not_loaded() {
    let mut s = one_picture([255, 0, 0]);
    let (bare, _) = not_loaded(&mut s);
    let waits = bare.doc().unwrap().wb.active().unwrap().cell_pictures[&at("A2")].clone();
    let sheet = Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap();
    assert_eq!((waits.data.len(), waits.media()), (0, sheet.cell_pictures[&at("A2")].media()));
    sheet.set_picture(at("A3"), waits);
    let answer = run(&mut s, "data.removeDuplicates", json!({"range": "A1:B3", "header": true}));
    assert_eq!(answer, json!({"removed": 1, "remaining": 1}));
}

#[test]
fn a_copy_pastes_into_another_workbook_with_its_pictures() {
    let mut there = one_picture([255, 0, 0]);
    let (mut waiting, bytes) = not_loaded(&mut there);
    for (s, shown) in [(&mut there, Some("red")), (&mut waiting, None)] {
        let copied = run(s, "edit.copy", json!({"range": "A2:B2", "html": true}));
        let mut other = Session::new();
        other.new_workbook();
        run(&mut other, "edit.paste", json!({"at": "C3", "text": copied["text"], "html": copied["html"]}));
        assert_eq!((colours(&other, &["C3"]), value(&other, "D3")), (vec![shown], Value::Text("Dot".into())));
        assert_eq!(colours(&opened(&mut other, &bytes), &["C3"]), [Some("red")]);
    }
}

/// One picture that waits in several cells and is copied before it loads: pasted into another workbook of
/// the same window once its own has it, it shows there, and stays one picture.
#[test]
fn a_waiting_picture_shows_in_the_workbook_it_is_pasted_into() {
    let mut there = one_picture([255, 0, 0]);
    run(&mut there, "image.insert", json!({"placement": "cell", "at": "A3", "base64": picture([255, 0, 0]), "altText": "Dot"}));
    let (mut s, bytes) = not_loaded(&mut there);
    run(&mut s, "edit.copy", json!({"range": "A2:A3"}));
    assert!(s.add_assets(&bytes).unwrap());
    s.new_workbook();
    run(&mut s, "edit.paste", json!({"at": "C1"}));
    assert_eq!(colours(&s, &["C1", "C2"]), [Some("red"); 2]);
    let pictures = &s.doc().unwrap().wb.active().unwrap().cell_pictures;
    assert!(Arc::ptr_eq(&pictures[&at("C1")], &pictures[&at("C2")]), "one picture in two cells");
}

/// The same file inserted again while a picture waits for it: the host is not asked for bytes that are
/// here, so the picture that waited shows now too, and a file of the workbook has both.
#[test]
fn a_picture_inserted_again_shows_where_it_was_waited_for() {
    let mut there = one_picture([255, 0, 0]);
    run(&mut there, "image.insert", json!({"placement": "overCells", "at": "D2", "base64": picture([255, 0, 0])}));
    let (mut s, _) = not_loaded(&mut there);
    let over = |s: &Session| s.doc().unwrap().wb.active().unwrap().images[0].data.len();
    assert_eq!((colours(&s, &["A2"]), over(&s)), (vec![None], 0));
    run(&mut s, "image.insert", json!({"placement": "cell", "at": "A3", "base64": picture([255, 0, 0]), "altText": "Dot"}));
    assert_eq!(colours(&s, &["A2", "A3"]), [Some("red"); 2]);
    assert_eq!(over(&s), over(&there));
    assert_eq!(s.doc().unwrap().missing_assets(), 0);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(colours(&s, &["A2", "A3"]), [Some("red"), None]);
    assert!(!s.doc().unwrap().is_dirty(), "the workbook is again what its file holds");
}

/// The pictures of a workbook coming in from the host change nothing its file lacks.
#[test]
fn a_workbook_stays_saved_as_its_pictures_load() {
    let (mut s, bytes) = not_loaded(&mut one_picture([255, 0, 0]));
    assert!(!s.doc().unwrap().is_dirty());
    assert!(s.add_assets(&bytes).unwrap());
    assert_eq!((colours(&s, &["A2"]), s.doc().unwrap().is_dirty()), (vec![Some("red")], false));
    let (mut s, bytes) = not_loaded(&mut one_picture([255, 0, 0]));
    run(&mut s, "cell.set", json!({"cell": "B3", "input": "Dash"}));
    assert!(s.add_assets(&bytes).unwrap());
    assert!(s.doc().unwrap().is_dirty());
    run(&mut s, "edit.undo", json!({}));
    assert!(!s.doc().unwrap().is_dirty());
}

/// The only waiting picture deleted before it comes: an undo brings it back loaded, and the workbook is
/// again what its file holds.
#[test]
fn a_picture_that_came_while_it_was_deleted_is_the_files_again() {
    let (mut s, bytes) = not_loaded(&mut one_picture([255, 0, 0]));
    run(&mut s, "edit.clearContents", json!({"range": "A2"}));
    s.add_assets(&bytes).unwrap();
    assert!(s.doc().unwrap().is_dirty());
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((colours(&s, &["A2"]), s.doc().unwrap().is_dirty()), (vec![Some("red")], false));
}

/// An Excel file saved before a picture came was written without it: the workbook is unsaved once it has
/// come, and the next save writes it.
#[test]
fn an_excel_file_written_without_a_picture_is_not_the_workbook_that_has_it() {
    let (mut waiting, bytes) = not_loaded(&mut one_picture([255, 0, 0]));
    let copied = run(&mut waiting, "edit.copy", json!({"range": "A2", "html": true}));
    let file = save_bytes(&one_picture([0, 0, 255]).doc().unwrap().wb, "Own.xlsx").unwrap();
    let mut s = Session::new();
    s.add_document(DocState::new(open_bytes("Own.xlsx", &file).unwrap().0, None, "Own".into()));
    run(&mut s, "edit.paste", json!({"at": "C3", "text": copied["text"], "html": copied["html"]}));
    let save = |s: &mut Session| {
        let doc = s.doc_mut().unwrap();
        let file = kition_sheet_engine::io::file_bytes(doc, "Own.xlsx").unwrap();
        doc.gave(&file);
        doc.mark_saved();
        assert!(!doc.is_dirty());
        let mut read = Session::new();
        read.add_document(DocState::new(open_bytes("Own.xlsx", &file).unwrap().0, None, "Own".into()));
        colours(&read, &["A2", "C3"])
    };
    assert_eq!(save(&mut s), [Some("blue"), None]);
    assert!(s.add_assets(&bytes).unwrap());
    assert!(s.doc().unwrap().is_dirty(), "the file lacks the picture");
    run(&mut s, "cell.set", json!({"cell": "B3", "input": "Dash"}));
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc().unwrap().is_dirty());
    assert_eq!(save(&mut s), [Some("blue"), Some("red")]);
}

/// A waiting picture pasted into an Excel workbook that has the same one, as its first edit.
#[test]
fn a_waiting_picture_shows_where_the_workbook_has_it_already() {
    let file = save_bytes(&one_picture([255, 0, 0]).doc().unwrap().wb, "Own.xlsx").unwrap();
    let (mut waiting, _) = not_loaded(&mut one_picture([255, 0, 0]));
    let copied = run(&mut waiting, "edit.copy", json!({"range": "A2", "html": true}));
    let mut s = Session::new();
    s.add_document(DocState::new(open_bytes("Own.xlsx", &file).unwrap().0, None, "Own".into()));
    run(&mut s, "edit.paste", json!({"at": "C3", "text": copied["text"], "html": copied["html"]}));
    assert_eq!(colours(&s, &["A2", "C3"]), [Some("red"); 2]);
}

/// A host that keeps no attachments takes no picture from another workbook's copy either; the other cells
/// come, and the answer says how many pictures did not.
#[test]
fn a_host_without_attachments_is_pasted_no_picture() {
    let copied = run(&mut one_picture([255, 0, 0]), "edit.copy", json!({"range": "A2:B2", "html": true}));
    let paste = json!({"at": "C3", "text": copied["text"], "html": copied["html"]});
    let mut other = Session::new();
    other.new_workbook();
    other.set_keeps_assets(false);
    assert_eq!(run(&mut other, "edit.paste", paste.clone())["picturesLeftOut"], json!(1));
    assert!(other.doc().unwrap().wb.active().unwrap().cell_pictures.is_empty());
    assert_eq!((value(&other, "C3"), value(&other, "D3")), (Value::Empty, Value::Text("Dot".into())));
    other.set_keeps_assets(true);
    assert_eq!(run(&mut other, "edit.paste", paste)["picturesLeftOut"], Json::Null);
    assert_eq!(colours(&other, &["C3"]), [Some("red")]);
}

/// The other cells of a copy whose pictures are too large for the clipboard still come whole.
#[test]
fn a_copy_with_pictures_too_large_keeps_its_formulas() {
    let mut s = one_picture([255, 0, 0]);
    run(&mut s, "cell.set", json!({"cell": "B2", "input": "=1+2"}));
    let large = CellPicture { data: vec![7; 5 * 1024 * 1024].into(), mime: "image/png".into(), alt: String::new(), awaited: None };
    Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap().set_picture(at("A2"), Arc::new(large));
    let copied = run(&mut s, "edit.copy", json!({"range": "A2:B2", "html": true}));
    let mut other = Session::new();
    other.new_workbook();
    let pasted = run(&mut other, "edit.paste", json!({"at": "A1", "text": copied["text"], "html": copied["html"]}));
    assert_eq!(pasted["picturesLeftOut"], json!(1));
    assert_eq!(other.doc().unwrap().wb.active().unwrap().input_text(at("B1")), "=1+2");
    assert_eq!(value(&other, "A1"), Value::Empty, "nothing in the picture's place");
}

/// Pictures too large for the clipboard still tell one copy from another: a cut here is not what another
/// workbook copied since, whose picture stood in the same place, and nothing of this one moves.
#[test]
fn a_copy_of_another_large_picture_does_not_move_the_one_cut_here() {
    let with = |byte: u8, alt: &str| {
        let mut s = one_picture([255, 0, 0]);
        let large = CellPicture { data: vec![byte; 5 * 1024 * 1024].into(), mime: "image/png".into(), alt: alt.into(), awaited: None };
        Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap().set_picture(at("A2"), Arc::new(large));
        s
    };
    for mut other in [with(8, "One"), with(7, "Two")] {
        let mut s = with(7, "One");
        let cut = run(&mut s, "edit.cut", json!({"range": "A2:B2", "html": true}));
        let copied = run(&mut other, "edit.copy", json!({"range": "A2:B2", "html": true}));
        assert_eq!(cut["text"], copied["text"]);
        let pasted = run(&mut s, "edit.paste", json!({"at": "A5", "text": copied["text"], "html": copied["html"]}));
        assert_eq!(pasted["picturesLeftOut"], json!(1));
        let pictures = &s.doc().unwrap().wb.active().unwrap().cell_pictures;
        assert_eq!(pictures.keys().copied().collect::<Vec<_>>(), [at("A2")]);
        assert_eq!((value(&s, "B2"), value(&s, "B5")), (Value::Text("Dot".into()), Value::Text("Dot".into())));
    }
}

/// What another page's HTML gives as a picture and is none stays out.
#[test]
fn a_paste_takes_no_picture_that_is_none() {
    let mut s = one_picture([255, 0, 0]);
    let none = CellPicture { data: b"<svg/>".to_vec().into(), mime: "image/png".into(), alt: String::new(), awaited: None };
    Arc::make_mut(&mut s.doc_mut().unwrap().wb).sheet_mut(0).unwrap().set_picture(at("A2"), Arc::new(none));
    let copied = run(&mut s, "edit.copy", json!({"range": "A2", "html": true}));
    let mut other = Session::new();
    other.new_workbook();
    run(&mut other, "edit.paste", json!({"at": "A1", "text": copied["text"], "html": copied["html"]}));
    assert!(other.doc().unwrap().wb.active().unwrap().cell_pictures.is_empty());
}

/// A stored cell can hold a picture and no value: Remove Duplicates left out its column.
#[test]
fn a_column_of_pictures_alone_is_compared() {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    for (cell, text) in [("B1", "Kind"), ("B2", "Dot"), ("B3", "Dot")] {
        sheet.set_value(at(cell), Value::Text(text.into()));
    }
    for (cell, colour) in [("A2", [255, 0, 0]), ("A3", [0, 0, 255])] {
        let data = kition_sheet_engine::io::base64_decode(&picture(colour)).unwrap();
        sheet
            .cell_pictures
            .insert(at(cell), Arc::new(CellPicture { data: data.into(), mime: "image/png".into(), alt: String::new(), awaited: None }));
    }
    let stored = kdm_model::SheetSession::create(&wb).unwrap();
    let mut s = Session::new();
    s.open_snapshot(&stored.snapshot().unwrap(), stored.blobs().clone()).unwrap();
    assert_eq!((value(&s, "A2"), colours(&s, &["A2", "A3"])), (Value::Empty, vec![Some("red"), Some("blue")]));
    let answer = run(&mut s, "data.removeDuplicates", json!({"range": "A1:B3", "header": true}));
    assert_eq!(answer, json!({"removed": 0, "remaining": 2}));
}

/// A sheet copied, and the sheet and workbook settings changed, before the pictures over its cells and the
/// parts kept of its file have loaded: they were written as empty ones.
#[test]
fn pictures_and_kept_parts_that_have_not_loaded_stay_themselves() {
    let part =
        |data: &[u8]| DiagramPart { role: "data".into(), content_type: "application/xml".into(), data: data.to_vec().into(), ..Default::default() };
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "image.insert", json!({"placement": "overCells", "at": "B2", "base64": picture([255, 0, 0])}));
    {
        let wb = Arc::make_mut(&mut s.doc_mut().unwrap().wb);
        let kept = KeptPart {
            name: "xl/custom.bin".into(),
            content_type: "application/octet-stream".into(),
            data: vec![1, 2, 3].into(),
            ..Default::default()
        };
        wb.kept = KeptParts { parts: vec![kept], ..Default::default() };
        wb.sheet_mut(0).unwrap().diagrams =
            vec![Diagram { id: 9, parts: vec![part(b"<a/>")], drawing_parts: vec![part(b"<b/>")], ..Default::default() }];
    }
    let (mut bare, bytes) = not_loaded(&mut s);
    let held = |s: &Session| {
        let wb = &s.doc().unwrap().wb;
        let of = |sheet: &kition_sheet_model::Sheet| {
            let parts = sheet.diagrams.iter().flat_map(|d| d.parts.iter().chain(&d.drawing_parts)).map(|part| part.data.to_vec());
            sheet.images.iter().map(|image| image.data.to_vec()).chain(parts).collect::<Vec<_>>()
        };
        (wb.sheets.iter().map(|sheet| of(sheet)).collect::<Vec<_>>(), wb.kept.parts[0].data.to_vec())
    };
    let whole = held(&s);
    assert_eq!(held(&bare), (vec![vec![vec![]; 3]], vec![]), "nothing is here");
    let sheet = bare.doc().unwrap().wb.active().unwrap().name.clone();
    run(&mut bare, "sheet.move", json!({"sheet": sheet, "to": 1, "copy": true}));
    run(&mut bare, "workbook.protect", json!({}));
    assert_eq!(held(&opened(&mut bare, &bytes)), (vec![whole.0[0].clone(); 2], whole.1.clone()));
    assert!(bare.add_assets(&bytes).unwrap());
    assert_eq!(held(&bare), (vec![whole.0[0].clone(); 2], whole.1));
}

/// A picture over the cells is named by its bytes before they are here too, and is inserted again only once
/// they are.
#[test]
fn a_drawing_names_its_picture_before_it_has_loaded() {
    let mut s = Session::new();
    s.new_workbook();
    run(&mut s, "image.insert", json!({"placement": "overCells", "at": "B2", "base64": picture([255, 0, 0])}));
    let media = |s: &mut Session| run(s, "drawing.describe", json!({}))["objects"][0]["picture"]["media"].clone();
    let named = media(&mut s);
    let (mut bare, bytes) = not_loaded(&mut s);
    assert_eq!(media(&mut bare), named);
    let again = json!({"kind": "picture", "picture": {"media": named}});
    let error = bare.execute("drawing.insert", again.clone()).unwrap_err().to_string();
    assert!(error.contains("has not loaded yet"), "{error}");
    bare.add_assets(&bytes).unwrap();
    run(&mut bare, "drawing.insert", again);
    assert_eq!(bare.doc().unwrap().wb.active().unwrap().images.len(), 2);
}

#[test]
fn a_picture_in_a_locked_cell_is_not_replaced_on_a_protected_sheet() {
    let mut s = one_picture([255, 0, 0]);
    run(&mut s, "image.insert", json!({"placement": "cell", "at": "A3", "base64": picture([0, 0, 255]), "altText": "Dot"}));
    run(&mut s, "sheet.protect", json!({}));
    // Both cells hold the same value: they differ by the picture alone.
    run(&mut s, "edit.copy", json!({"range": "A3"}));
    let error = s.execute("edit.paste", json!({"at": "A2"})).unwrap_err().to_string();
    assert!(error.contains("protected"), "{error}");
    assert_eq!(colours(&s, &["A2"]), [Some("red")]);
    run(&mut s, "sheet.unprotect", json!({}));
    run(&mut s, "edit.paste", json!({"at": "A2"}));
    assert_eq!(colours(&s, &["A2"]), [Some("blue")]);
}
