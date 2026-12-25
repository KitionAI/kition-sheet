//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-sheet` serves over the Kit Protocol
//! on the fixtures in `conformance/`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

/// Every phase of the shared check.
#[test]
fn passes_the_phases_of_the_shared_agent_ready_check() {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    // The fonts of the kit's program, given to this process.
    kition_sheet_kit::fonts_from_package();
    kition_headless::give_resources::<kition_sheet_kit::SheetDocument>(repo).unwrap();
    let backend = || kition_sheet::backend(&kition_sheet::kit().unwrap());
    if let Err(failures) = kition_headless::agent_ready::check(kition_sheet::MANIFEST, repo, backend) {
        panic!("{failures:#?}");
    }
}
