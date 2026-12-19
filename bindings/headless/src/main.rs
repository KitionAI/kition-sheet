//! `kition-sheet`: the Sheet kit for Kition's agent. The same document the in-page editor runs
//! (`kition-sheet-kit`), served headless over the Kit Protocol by `kition-headless`, as the kit's
//! `kit.json` declares it, with the object model
//! (`model.describe`, `model.batch`) over the document's change exchange, and the identity a file
//! carries (`file.identity`, `file.fork`, [`SheetFiles`]): a `.ksheet` holds the workbook's
//! KDM state (its content), so a copy of it is the same document. An `.xlsx` is written from the
//! workbook and embeds no KDM state (its `xl/kition/identities.json` part holds object ids, no
//! history). It names the document it is a copy of in a custom XML part (`urn:kition:sheet:1`),
//! which `model.import` makes its KDM state under; `file.identity` reports no embedded KDM state for it
//! until kition-headless reads such a document id.

use std::sync::Arc;

use kition_headless::{FileIdentity, Headless, KitInfo};

/// The commands whose files an agent names: the host lends each, inside the workspace, and refuses
/// a path outside it (`x-khp-file`). A picture is inserted from a file, and CSV text is read from
/// one.
const SANDBOXED: &[&str] = &["drawing.insert", "data.fromTextCsv"];
/// `inspect()` keys about the editing session rather than the file.
const VOLATILE: &[&str] = kition_sheet_kit::EDITOR_STATE;

fn main() -> std::process::ExitCode {
    // This process serves agents: its catalogue lists what an agent calls, one way each.
    kition_sheet_kit::serve_agents_only();
    let kit = match KitInfo::from_manifest(include_str!("../../../kit.json"), SANDBOXED, VOLATILE) {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    // The comments part kept beside a workbook (an `.xlsx`'s writers' user ids), served to
    // `kition mcp` and `kition serve`.
    let backend = Headless::<kition_sheet_kit::SheetDocument>::with_kdm_state_port(kit.clone())
        .with_comment_members()
        .with_file_identity(FileIdentity::Embedded(Arc::new(SheetFiles)));
    kition_headless::serve_backend(&kit, backend)
}

/// Where a file of this kit keeps its document's identity: a `.ksheet` holds the KDM state's content
/// (`kition_sheet_kit::embedded_kdm_state`); any other file holds none and forks unchanged.
struct SheetFiles;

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
