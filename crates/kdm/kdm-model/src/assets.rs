//! Attachments as references (kit-assets standard, KitModel M30): the KDM state holds an asset
//! reference (`kition_kdm::asset::AssetRef`, `{"asset": "kition-asset:<sha256>", "mime": …}`)
//! and never the bytes of a picture, a picture in a cell, a smart graphic's part or a part kept
//! as the file had it. The bytes live in the host's asset store; this session keeps the ones it
//! has in its blob store, by the same hash, for the view and for saving files.
//!
//! - An `Image`'s `asset`: an asset reference, `{ "asset", "mime" }`.
//! - A `Cell`'s `picture`: an asset reference with the picture's own `alt` beside it.
//! - Inside the workbook's and the sheets' `props`, every part with `data` and `contentType`
//!   (the parts kept as written, a smart graphic's parts) is an asset reference: `asset` in place
//!   of `data`, `mime` in place of `contentType`, its other members (`name`, `role`, `relationshipType`,
//!   `ext`, `rels`) beside them.
//!
//! A reference whose bytes this session does not have yet reads as no bytes (an empty picture):
//! the editor asks the host for them and hands them in ([`crate::SheetSession::add_assets`]).

use kition_kit::kdm::asset::{AssetRef, asset_hash_of};
use kition_kit::session::{BlobSink, BlobSource, MemoryBlobs};
use kition_sheet_model::Workbook;
use serde_json::{Value, json};

/// Keeps `data` in `blobs` and answers its reference (with its size in bytes).
pub fn put(blobs: &mut dyn BlobSink, data: &[u8], mime: &str) -> AssetRef {
    let reference = blobs.put(data, mime);
    if reference.size.is_some() { reference } else { reference.with_size(data.len() as u64) }
}

/// The media id of a picture's bytes, as `drawing.describe` names it (`picture.media`): the asset
/// reference its bytes are stored under, `kition-asset:<sha256>`.
pub fn media_of(data: &[u8]) -> String {
    kition_kit::kdm::asset::asset_ref(&kition_kit::kdm::asset::sha256_hex(data))
}

/// An asset reference as stored.
pub fn value(reference: &AssetRef) -> Value {
    serde_json::to_value(reference).unwrap_or(Value::Null)
}

/// The bytes `reference` names, or none when this session does not have them (yet).
pub fn bytes(blobs: &dyn BlobSource, reference: Option<&str>) -> Vec<u8> {
    reference.and_then(asset_hash_of).and_then(|hash| blobs.get(hash)).map(|b| b.to_vec()).unwrap_or_default()
}

/// Every part in `v` with `data` (base64) and `contentType` becomes an asset reference: `asset`
/// in place of `data`, `mime` in place of `contentType`.
pub fn data_to_refs(v: &mut Value, blobs: &mut dyn BlobSink) {
    match v {
        Value::Object(map) => {
            if map.get("contentType").is_some_and(Value::is_string)
                && let Some(Value::String(data)) = map.get("data")
            {
                let bytes = kition_sheet_model::b64::decode(data).unwrap_or_default();
                let mime = map.get("contentType").and_then(Value::as_str).unwrap_or("application/octet-stream").to_owned();
                let reference = put(blobs, &bytes, &mime);
                map.remove("data");
                map.remove("contentType");
                map.insert("asset".into(), json!(reference.asset));
                map.insert("mime".into(), json!(reference.mime));
                if let Some(size) = reference.size {
                    map.insert("size".into(), json!(size));
                }
            }
            map.values_mut().for_each(|item| data_to_refs(item, blobs));
        }
        Value::Array(items) => items.iter_mut().for_each(|item| data_to_refs(item, blobs)),
        _ => {}
    }
}

/// The reverse of [`data_to_refs`]: `data` and `contentType` again, the data empty when the
/// bytes are not here yet.
pub fn refs_to_data(v: &mut Value, blobs: &dyn BlobSource) {
    match v {
        Value::Object(map) => {
            if map.get("mime").is_some_and(Value::is_string)
                && let Some(Value::String(reference)) = map.get("asset")
                && asset_hash_of(reference).is_some()
            {
                let data = bytes(blobs, Some(reference));
                let mime = map.remove("mime").unwrap_or(Value::Null);
                map.remove("asset");
                map.remove("size");
                map.insert("data".into(), json!(kition_sheet_model::b64::encode(&data)));
                map.insert("contentType".into(), mime);
            }
            map.values_mut().for_each(|item| refs_to_data(item, blobs));
        }
        Value::Array(items) => items.iter_mut().for_each(|item| refs_to_data(item, blobs)),
        _ => {}
    }
}

/// Every hash a value references.
pub fn hashes(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => {
            if let Some(hash) = asset_hash_of(s) {
                out.push(hash.to_owned());
            }
        }
        Value::Object(map) => map.values().for_each(|item| hashes(item, out)),
        Value::Array(items) => items.iter().for_each(|item| hashes(item, out)),
        _ => {}
    }
}

/// The bytes of every asset a workbook read from a file holds (its pictures, pictures in cells,
/// smart graphics' parts, parts kept as written), by hash: what a KDM state opened beside that file
/// can show and save before the host's store answers.
pub fn of_workbook(wb: &Workbook) -> MemoryBlobs {
    let mut out = MemoryBlobs::default();
    let mut add = |data: &[u8]| {
        if !data.is_empty() {
            out.put(data, "");
        }
    };
    for sheet in &wb.sheets {
        sheet.images.iter().for_each(|i| add(&i.data));
        sheet.cell_pictures.values().for_each(|p| add(&p.data));
        for d in &sheet.diagrams {
            d.parts.iter().chain(&d.drawing_parts).for_each(|p| add(&p.data));
        }
    }
    wb.kept.parts.iter().for_each(|p| add(&p.data));
    out
}
