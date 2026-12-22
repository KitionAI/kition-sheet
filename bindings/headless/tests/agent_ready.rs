//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-sheet` serves over the Kit Protocol
//! on the fixtures in `conformance/`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use serde_json::{Value, json};

/// Every phase of the shared check. `kit.json` claims `basic` until `conformance/expected/` holds
/// the previews `sheet_inspect` answers, so the claim alone is given here.
#[test]
fn passes_the_phases_of_the_shared_agent_ready_check() {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut manifest: Value = serde_json::from_str(kition_sheet::MANIFEST).unwrap();
    manifest["level"] = json!("agent-ready");
    let backend = || kition_sheet::backend(&kition_sheet::kit().unwrap());
    if let Err(failures) = kition_headless::agent_ready::check(&manifest.to_string(), repo, backend) {
        panic!("{failures:#?}");
    }
}
