//! Alignment holds geometry through anchor conversion, not shape edges.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "independent_common/mod.rs"]
// The native headless fixture deliberately backdates an outside file's mtime.
#[allow(clippy::disallowed_methods)]
mod common;
use common::Fixture;
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

#[test]
fn alignment_compares_newly_materialized_column_sizes_against_implicit_defaults() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({"cell":"D12","input":"source"})).unwrap();
    for frame in [json!({"x":128,"y":40,"width":300,"height":240}), json!({"x":256,"y":80,"width":60,"height":40})] {
        doc.execute("drawing.insert", json!({"kind":"shape","frame":frame})).unwrap();
    }
    doc.version().unwrap();
    let before = doc.derived(&[json!("axis:all")], &["contents".into()]).unwrap();
    let before = before.iter().find(|value| value.id == "axis:all").unwrap().values["contents"].clone();
    let mut outside = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    outside.execute("column.setWidth", json!({"cols":"F","width":30})).unwrap();
    doc.reconcile_reread(&SheetDocument::open("Book.xlsx", &outside.save(None).unwrap()).unwrap()).unwrap();
    let under = doc
        .under_step("arrange.align", &json!({"kind":"shape","ids":["drawing:1","drawing:2"],"horizontal":"right"}), &Default::default())
        .unwrap()
        .unwrap();
    let changed = under.content.iter().any(|content| {
        content.region["axis"].as_str().is_some_and(|id| id.starts_with("column:"))
            && doc
                .content_at(&kition_kit::ContentAsk { premise: content.clone(), before: before.clone(), step: Default::default() }, &NoBlobs)
                .unwrap()
                == Some(true)
    });
    assert!(changed, "a newly materialized column must compare against its implicit size: {under:?}");
}

struct NoBlobs;
impl kition_kit::HistoricalBlobs for NoBlobs {
    fn read(&self, _hash: &str, _offset: usize, _length: usize) -> Result<Vec<u8>, String> {
        Err("alignment geometry reads no blobs".into())
    }
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn alignment_ignores_axes_beyond_anchor_conversions_and_retains_source_geometry() {
    let fixture = Fixture::new();
    fixture.assert_withheld("arrange.align", json!({"ids":["drawing:1","drawing:2"],"horizontal":"left"}), Some("drawing.transform")).await;
    fixture.shutdown().await;
}

/// The editor's command is not offered to agents (one way per thing): an agent's call is refused,
/// naming the command to use, and the file is as it was.
#[tokio::test]
async fn alignment_holds_result_anchor_prefixes_beyond_the_source_anchors() {
    let fixture = Fixture::new();
    fixture
        .assert_withheld("arrange.align", json!({"kind":"shape","ids":["drawing:1","drawing:2"],"horizontal":"right"}), Some("drawing.transform"))
        .await;
    fixture.shutdown().await;
}
