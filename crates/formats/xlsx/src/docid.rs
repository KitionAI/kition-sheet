//! An `.xlsx` carries no Kition identity (document-data A1): no document id is written into it.
//! Older builds wrote one in a custom XML part `customXml/item<N>.xml` with the root
//! `<kition xmlns="urn:kition:sheet:1"><docId>…</docId>`; such a part is not read, and it is not
//! kept, so the next save drops it. Other custom XML parts stay unread, so they are kept as
//! written ([`crate::kept`]). Object ids stay in `xl/kition/identities.json`.

use kition_sheet_model::Workbook;

use crate::IoError;
use crate::package::Rel;
use crate::read::Ctx;

/// The namespace of the custom XML part older builds wrote.
const NS: &str = "urn:kition:sheet:1";

/// Leaves another program's custom XML parts to be kept; Kition's old part is read as nothing, so
/// it is dropped. The workbook names no document from a file.
pub(crate) fn read(cx: &mut Ctx<'_>, _wb: &mut Workbook, wb_rels: &[Rel]) -> Result<(), IoError> {
    for rel in wb_rels.iter().filter(|r| r.kind == "customXml" && !r.external) {
        let ours = match cx.pkg.read_limited(&rel.target, 64 * 1024) {
            Ok(Some(bytes)) => {
                let declared = String::from_utf8_lossy(&bytes).contains(&format!("xmlns=\"{NS}\""));
                crate::xml::parse(&bytes).ok().is_some_and(|root| declared && root.name == "kition")
            }
            Ok(None) | Err(IoError::TooLarge(_)) => false,
            Err(e) => return Err(e),
        };
        if ours {
            cx.names.gone.insert(crate::package::normalize(&rel.target));
        } else {
            cx.pkg.forget(&rel.target);
        }
    }
    Ok(())
}
