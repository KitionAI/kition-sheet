//! What the `kition-sheet` executable and its tests share: the backend it serves, and
//! where a workbook's file keeps its document's identity (`file.identity`, `file.fork`,
//! `template.instantiate`).

use std::sync::Arc;

use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_sheet_kit::SheetDocument;

/// The kit's manifest.
pub const MANIFEST: &str = include_str!("../../../kit.json");
/// The commands whose files an agent names: the host lends each, inside the workspace, and refuses
/// a path outside it (`x-khp-file`). A picture is inserted from a file, and CSV text is read from
/// one.
const SANDBOXED: &[&str] = &["drawing.insert", "data.fromTextCsv"];

/// The kit as `kit.json` declares it, with the `inspect()` keys about the editing session rather
/// than the file, and the files it brings (`resources.lock.json`), which its host has for it.
pub fn kit() -> Result<KitInfo, String> {
    KitInfo::from_manifest(MANIFEST, SANDBOXED, kition_sheet_kit::EDITOR_STATE)
        .and_then(|kit| kit.with_resources(include_str!("../../../resources.lock.json")))
}

/// The backend the executable serves, with the comments part kept beside a workbook (an `.xlsx`'s
/// writers' user ids), served to `kition mcp` and `kition serve`.
pub fn backend(kit: &KitInfo) -> Headless<SheetDocument> {
    // The host reads the catalogue from the document before it runs a command.
    kition_sheet_kit::serve_agents_only();
    Headless::<SheetDocument>::with_kdm_state_port(kit.clone())
        .with_comment_members()
        .with_file_identity(FileIdentity::Embedded(Arc::new(SheetFiles)))
}

/// Where a file of this kit keeps its document's identity: a `.ksheet` holds the KDM state's content
/// (`kition_sheet_kit::embedded_kdm_state`); any other file holds none and forks unchanged.
pub struct SheetFiles;

fn unsupported(error: impl std::fmt::Display) -> kition_kit_server::RpcError {
    kition_kit_server::RpcError::kit_detail(kition_kit_server::ErrorReason::UnsupportedFormat, error.to_string())
}

impl kition_headless::EmbeddedKdmState for SheetFiles {
    fn schema(&self) -> Arc<kition_kit::kdm::Schema> {
        <kition_sheet_kit::kdm_model::SheetModel as kition_kit::session::KitModel>::schema()
    }

    fn kdm_state(&self, file: &[u8]) -> Result<Option<Vec<u8>>, kition_kit_server::RpcError> {
        kition_sheet_kit::embedded_kdm_state(file).map_err(unsupported)
    }

    fn replace(&self, file: &[u8], snapshot: &[u8]) -> Result<Vec<u8>, kition_kit_server::RpcError> {
        kition_sheet_kit::replace_kdm_state(file, snapshot).map_err(unsupported)
    }
}
