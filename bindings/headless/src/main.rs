//! `kition-sheet`: the Sheet kit for Kition's agent. The same document the in-page editor runs
//! (`kition-sheet-kit`), served headless over the Kit Protocol by `kition-headless`, as the kit's
//! `kit.json` declares it, with the object model
//! (`model.describe`, `model.batch`) over the document's change exchange, and the identity a file
//! carries (`file.identity`, `file.fork`, `template.instantiate`, [`kition_sheet::SheetFiles`]): a `.ksheet`
//! holds the workbook's KDM state (its content), so a copy of it is the same document. An `.xlsx` is written from the
//! workbook and embeds no KDM state (its `xl/kition/identities.json` part holds object ids, no
//! history). It names the document it is a copy of in a custom XML part (`urn:kition:sheet:1`),
//! which `model.import` makes its KDM state under; `file.identity` reports no embedded KDM state for it
//! until kition-headless reads such a document id.

fn main() -> std::process::ExitCode {
    // This process serves agents: its catalogue lists what an agent calls, one way each.
    kition_sheet_kit::serve_agents_only();
    // Its fonts are files the kit brings, asked of the host once a workbook's text needs one, so a
    // workbook is measured, drawn and exported here as in the editor.
    kition_sheet_kit::fonts_from_package();
    let kit = match kition_sheet::kit() {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    let backend = kition_sheet::backend(&kit);
    kition_headless::serve_backend(&kit, backend)
}
