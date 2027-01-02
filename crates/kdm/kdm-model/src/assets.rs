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
use kition_kit::session::{BlobSink, BlobSource, MemoryBlobs, sha256_hex};
use kition_sheet_model::{CellPicture, SharedBytes, Workbook};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// Keeps `data` in `blobs` and answers its reference (with its size in bytes). Bytes that are not
/// here yet stay the ones they are, `awaited`: written as none, they never came back.
pub fn put(blobs: &mut dyn BlobSink, data: &[u8], mime: &str, awaited: Option<&AssetRef>) -> AssetRef {
    if let Some(reference) = awaited.filter(|_| data.is_empty()) {
        return reference.clone();
    }
    let reference = blobs.put(data, mime);
    if reference.size.is_some() { reference } else { reference.with_size(data.len() as u64) }
}

/// An asset reference as stored.
pub fn value(reference: &AssetRef) -> Value {
    serde_json::to_value(reference).unwrap_or(Value::Null)
}

/// The bytes the stored asset reference `v` names; when this session does not have them (yet), none
/// and that reference.
pub fn read(blobs: &dyn BlobSource, v: &Value) -> (SharedBytes, Option<AssetRef>) {
    match v.get("asset").and_then(Value::as_str).and_then(asset_hash_of).map(|hash| blobs.get(hash)) {
        Some(Some(bytes)) => (bytes.into(), None),
        Some(None) => (SharedBytes::default(), serde_json::from_value(v.clone()).ok()),
        None => (SharedBytes::default(), None),
    }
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
                let awaited: Option<AssetRef> = map.remove("awaited").and_then(|v| serde_json::from_value(v).ok());
                let reference = put(blobs, &bytes, &mime, awaited.as_ref());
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

/// The reverse of [`data_to_refs`]: `data` and `contentType` again, the data empty and the reference
/// beside it (`awaited`), whose bytes [`fill`] gives the workbook read from `v`.
pub fn refs_to_data(v: &mut Value) {
    let mime = v.get("mime").and_then(Value::as_str);
    let hash = v.get("asset").and_then(Value::as_str).and_then(asset_hash_of);
    let reference = mime.zip(hash).map(|(mime, hash)| serde_json::from_value(v.clone()).unwrap_or_else(|_| AssetRef::new(hash, mime)));
    match v {
        Value::Object(map) => {
            if let Some(reference) = reference {
                let mime = map.remove("mime").unwrap_or(Value::Null);
                map.remove("asset");
                map.remove("size");
                map.insert("data".into(), json!(""));
                map.insert("contentType".into(), mime);
                map.insert("awaited".into(), value(&reference));
                return;
            }
            map.values_mut().for_each(refs_to_data);
        }
        Value::Array(items) => items.iter_mut().for_each(refs_to_data),
        _ => {}
    }
}

/// Gives the pictures and parts of `wb` that wait for their bytes the ones `blobs` has now. Answers
/// whether it gave any. One picture in many cells stays one.
pub(crate) fn fill(wb: &mut Workbook, blobs: &dyn BlobSource) -> bool {
    let come = |data: &[u8], awaited: &Option<AssetRef>| blobs.get(awaited.as_ref().filter(|_| data.is_empty())?.hash()?);
    let mut filled = false;
    let mut give = |data: &mut SharedBytes, awaited: &mut Option<AssetRef>| {
        if let Some(bytes) = come(data, awaited) {
            (*data, *awaited, filled) = (bytes.into(), None, true);
        }
    };
    let mut pictures: HashMap<(String, String, String), Arc<CellPicture>> = HashMap::new();
    let mut in_cells = false;
    for sheet in &mut wb.sheets {
        let waits = sheet.images.iter().any(|i| come(&i.data, &i.awaited).is_some())
            || sheet.cell_pictures.values().any(|p| come(&p.data, &p.awaited).is_some())
            || sheet.diagrams.iter().flat_map(|d| d.parts.iter().chain(&d.drawing_parts)).any(|p| come(&p.data, &p.awaited).is_some());
        if !waits {
            continue;
        }
        let sheet = Arc::make_mut(sheet);
        sheet.images.iter_mut().for_each(|i| give(&mut i.data, &mut i.awaited));
        sheet.diagrams.iter_mut().flat_map(|d| d.parts.iter_mut().chain(&mut d.drawing_parts)).for_each(|p| give(&mut p.data, &mut p.awaited));
        for picture in sheet.cell_pictures.values_mut() {
            if let Some(bytes) = come(&picture.data, &picture.awaited) {
                let which = (picture.media(), picture.mime.clone(), picture.alt.clone());
                *picture = pictures.entry(which).or_insert_with(|| Arc::new(picture.arrived(bytes.into()))).clone();
                in_cells = true;
            }
        }
    }
    wb.kept.parts.iter_mut().for_each(|p| give(&mut p.data, &mut p.awaited));
    filled || in_cells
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
    let mut add = |data: &SharedBytes| {
        if !data.is_empty() {
            out.0.entry(sha256_hex(data)).or_insert_with(|| data.clone().into());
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
