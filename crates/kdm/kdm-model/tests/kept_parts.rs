//! Parts of the file Sheet does not model (a VBA project, custom XML, printer settings…) travel
//! with the KDM state: a peer and a fresh read have them, and an edit of the workbook keeps them
//! (kit-data sheet.md Q4).

mod common;

use common::{SharedBlobs, edit, first, peer, rich, sync};
use kition_sheet_model::{KeptPart, KeptParts, KeptRel, SheetKept, Workbook};

fn with_kept() -> Workbook {
    let mut wb = rich();
    wb.kept = KeptParts {
        parts: vec![KeptPart {
            name: "xl/vbaProject.bin".into(),
            content_type: "application/vnd.ms-office.vbaProject".into(),
            data: vec![0xD0, 0xCF, 0x11, 0xE0, 0, 255].into(),
            awaited: None,
            rels: vec![],
        }],
        workbook: vec![KeptRel {
            id: "rId9".into(),
            ty: "http://schemas.microsoft.com/office/2006/relationships/vbaProject".into(),
            target: "xl/vbaProject.bin".into(),
            external: false,
        }],
        code_name: Some("ThisWorkbook".into()),
        ..KeptParts::default()
    };
    if let Some(sheet) = wb.sheet_mut(0) {
        sheet.kept = SheetKept { code_name: Some("Sheet1".into()), ..SheetKept::default() };
    }
    wb
}

#[test]
fn kept_parts_travel_with_the_kdm_state_and_survive_an_edit() {
    let blobs = SharedBlobs::default();
    let wb = with_kept();
    let mut a = first(&wb, &blobs);
    let mut b = peer(&a, 2, &blobs);
    assert_eq!(b.model().workbook.kept, wb.kept);
    assert_eq!(b.model().workbook.sheets[0].kept, wb.sheets[0].kept);
    edit(&mut a, &blobs, |wb| {
        if let Some(sheet) = wb.sheet_mut(0) {
            sheet.name = "Renamed".into();
        }
        vec![]
    });
    sync(&mut a, &mut b);
    assert_eq!(b.model().workbook.sheets[0].name, "Renamed");
    assert_eq!(b.model().workbook.kept, wb.kept);
    let (read, _) = kdm_model::read_document(a.kdm_state(), &blobs).unwrap_or_else(|e| panic!("read: {e}"));
    assert_eq!(read.kept, wb.kept);
    assert_eq!(read.sheets[0].kept, wb.sheets[0].kept);
}

/// A KDM state made from a workbook is of the document the workbook names (a `.ksheet`'s); an Excel
/// package names none (document-data A1), so one made from it is a new document.
#[test]
fn a_kdm_state_made_from_a_file_is_of_the_document_the_file_names() {
    let mut wb = rich();
    wb.identities.document = Some("0192f3a4-5b6c-7d8e-9f01-23456789abcd".into());
    let session = kdm_model::SheetSession::create(&wb).unwrap_or_else(|e| panic!("create: {e}"));
    assert_eq!(session.doc_id().to_string(), "0192f3a4-5b6c-7d8e-9f01-23456789abcd");
    let other = kdm_model::SheetSession::create(&rich()).unwrap_or_else(|e| panic!("create: {e}"));
    assert_ne!(other.doc_id(), session.doc_id());
}

/// Q7: smart graphics and form controls are in the KDM state: a peer that takes a change, and a
/// fresh read, have them, so saving after a co-edit keeps them. Q6: their parts' bytes are not in
/// the KDM state, only `kition-asset:` references.
#[test]
fn smart_graphics_and_form_controls_survive_a_co_edit_with_their_bytes_as_references() {
    use kition_sheet_model::{Anchor, Diagram, DiagramPart, FormControl};
    let blobs = SharedBlobs::default();
    let mut wb = rich();
    let png = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 1, 2, 3];
    if let Some(sheet) = wb.sheet_mut(0) {
        sheet.diagrams.push(Diagram {
            id: 900,
            anchor: Anchor { width: 120.0, height: 80.0, ..Anchor::default() },
            name: "Process".into(),
            parts: vec![DiagramPart {
                role: "data".into(),
                rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData".into(),
                content_type: "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml".into(),
                ext: "xml".into(),
                data: b"<dgm:dataModel/>".to_vec().into(),
                awaited: None,
            }],
            drawing_parts: vec![DiagramPart {
                role: "rId1".into(),
                rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image".into(),
                content_type: "image/png".into(),
                ext: "png".into(),
                data: png.clone().into(),
                awaited: None,
            }],
        });
        sheet.form_controls.push(FormControl {
            vml: "<v:shape id=\"_x0000_s1025\"><x:ClientData ObjectType=\"Checkbox\"/></v:shape>".into(),
            shape_type: String::new(),
            control: None,
            props: None,
            shape_id: 1025,
            kind: "Checkbox".into(),
            from: (common::at("B2"), 0.0, 0.0),
            to: (common::at("C3"), 0.0, 0.0),
            checked: true,
            text: "Agree".into(),
        });
    }
    let mut a = first(&wb, &blobs);
    let mut b = peer(&a, 2, &blobs);
    edit(&mut a, &blobs, |wb| {
        if let Some(sheet) = wb.sheet_mut(1) {
            sheet.name = "Other".into();
        }
        vec![]
    });
    sync(&mut a, &mut b);
    for workbook in [&a.model().workbook, &b.model().workbook] {
        assert_eq!(workbook.sheets[0].diagrams, wb.sheets[0].diagrams);
        assert_eq!(workbook.sheets[0].form_controls, wb.sheets[0].form_controls);
    }
    let (read, _) = kdm_model::read_document(a.kdm_state(), &blobs).unwrap_or_else(|e| panic!("read: {e}"));
    assert_eq!(read.sheets[0].diagrams, wb.sheets[0].diagrams);
    let sheet = a.kdm_state().list(&a.kdm_state().root_id().unwrap_or_else(|| panic!("root")), "sheets").unwrap_or_else(|e| panic!("{e}"))[0].clone();
    let props = a.kdm_state().get(&sheet, "props").unwrap_or_else(|e| panic!("{e}")).to_string();
    assert!(props.contains("kition-asset:") && !props.contains("\"data\":"), "{props}");
}

/// Q6: a picture is a `kition-asset:` reference in the KDM state; a session opened without its bytes
/// shows it empty and lists it to fetch, and the bytes handed in (checked against the hash) bring
/// it back.
#[test]
fn a_picture_is_a_reference_and_its_bytes_come_from_the_host() {
    use kition_sheet_model::{Anchor, Image};
    let png = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 9, 9, 9];
    let mut wb = rich();
    if let Some(sheet) = wb.sheet_mut(0) {
        sheet.images.push(Image {
            id: 77,
            anchor: Anchor { width: 40.0, height: 30.0, ..Anchor::default() },
            data: png.clone().into(),
            awaited: None,
            mime: "image/png".into(),
            alt: "Logo".into(),
            blip_ext: None,
            crop: Default::default(),
            adjust: Default::default(),
        });
    }
    let session = kdm_model::SheetSession::create(&wb).unwrap_or_else(|e| panic!("create: {e}"));
    let hash = kition_kit::session::sha256_hex(&png);
    assert!(session.assets().contains(&(hash.clone(), true)), "{:?}", session.assets());
    let kdm_state = session.kdm_state();
    let expected = serde_json::json!({ "asset": format!("kition-asset:{hash}"), "mime": "image/png", "size": png.len() });
    assert!(kdm_state.objects_of_type("Image").iter().any(|image| kdm_state.get(image, "asset").ok() == Some(expected.clone())));
    let snapshot = session.snapshot().unwrap_or_else(|e| panic!("snapshot: {e}"));
    let mut joined =
        kdm_model::SheetSession::open_snapshot(&snapshot, kition_kit::session::MemoryBlobs::default()).unwrap_or_else(|e| panic!("open: {e}"));
    let logo = |s: &kdm_model::SheetSession| s.workbook().sheets[0].images.iter().find(|i| i.id == 77).map(|i| i.data.to_vec());
    assert_eq!(logo(&joined), Some(vec![]));
    assert!(joined.assets().contains(&(hash.clone(), false)), "{:?}", joined.assets());
    let mut wrong = kition_kit::session::MemoryBlobs::default();
    wrong.0.insert(hash.clone(), std::sync::Arc::from(&b"other bytes"[..]));
    assert!(joined.add_assets(&wrong).is_err(), "bytes of another hash are refused");
    let mut right = kition_kit::session::MemoryBlobs::default();
    right.0.insert(hash.clone(), std::sync::Arc::from(png.as_slice()));
    assert!(joined.add_assets(&right).unwrap_or_else(|e| panic!("add: {e}")));
    assert_eq!(logo(&joined), Some(png));
    assert!(joined.assets().contains(&(hash, true)));
}
