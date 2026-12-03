//! Parts of the file Sheet does not model (a VBA project, custom XML, printer settings…) travel
//! with the replica: a peer and a fresh read have them, and an edit of the workbook keeps them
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
            data: vec![0xD0, 0xCF, 0x11, 0xE0, 0, 255],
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
fn kept_parts_travel_with_the_replica_and_survive_an_edit() {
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
    let (read, _) = kdm_model::read_document(a.replica(), &blobs).unwrap_or_else(|e| panic!("read: {e}"));
    assert_eq!(read.kept, wb.kept);
    assert_eq!(read.sheets[0].kept, wb.sheets[0].kept);
}
