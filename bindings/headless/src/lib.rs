//! What the `kition-sheet` executable and its tests share: where a workbook's file keeps its
//! document's identity (`file.identity`, `file.fork`, `template.instantiate`).

use std::sync::Arc;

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
