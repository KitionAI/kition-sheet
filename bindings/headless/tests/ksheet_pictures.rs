//! A `.ksheet` names its pictures and does not hold them (the host's store does), and a kit's
//! process has no store: a file that would name a picture only this process has is refused, never
//! written to lose it. A workbook that only names its pictures is edited and saved as ever.

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

#[test]
fn a_ksheet_that_would_lose_its_pictures_is_not_written() {
    let mut doc = SheetDocument::create("Plan.xlsx", 0, 0).unwrap();
    doc.execute("image.insert", json!({ "base64": PNG, "mime": "image/png", "at": "B2" })).unwrap();
    let xlsx = doc.save(Some("Plan.xlsx")).unwrap();
    // The editor's copy, its picture in the host's store.
    let stored = doc.bytes_as("Plan.ksheet").unwrap();

    kition_sheet_kit::serve_agents_only();
    let doc = SheetDocument::open("Plan.xlsx", &xlsx).unwrap();
    let error = doc.save(Some("Plan.ksheet")).unwrap_err();
    assert!(error.contains("1 of them would be lost"), "{error}");
    assert!(doc.save(Some("Plan.xlsx")).is_ok(), "the workbook that holds its picture is written");

    let mut named = SheetDocument::open("Plan.ksheet", &stored).unwrap();
    named.execute("cell.set", json!({ "cell": "A1", "input": "7" })).unwrap();
    assert!(named.save(Some("Plan.ksheet")).is_ok(), "the picture it names is in the store");
    let error = named.save(Some("Plan.xlsx")).unwrap_err();
    assert!(error.contains("missing 1 of its pictures"), "{error}");
}
