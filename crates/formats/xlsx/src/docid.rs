//! The KDM document id an `.xlsx` carries (kit-data sheet.md Q5, decision D5): a custom XML part
//! `customXml/item<N>.xml` with the root `<kition xmlns="urn:kition:sheet:1"><docId>…</docId>`,
//! its properties part `customXml/itemProps<N>.xml` (a fixed item id), named by the workbook's
//! `customXml` relationship. Custom XML is where the format keeps a program's own data: other
//! applications neither show it nor drop it. Object ids stay in `xl/kition/identities.json`.

use kition_sheet_model::Workbook;

use crate::IoError;
use crate::package::Rel;
use crate::read::Ctx;
use crate::write::{Out, Rels, XML_DECL};

/// The namespace of Kition's custom XML part in a workbook.
pub const NS: &str = "urn:kition:sheet:1";
/// The item id of its properties part (fixed: one such part per workbook).
const ITEM_ID: &str = "{4B49544E-5348-4545-8054-000000000001}";
const CT_PROPS: &str = "application/vnd.openxmlformats-officedocument.customXmlProperties+xml";
const REL_PROPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps";

/// A document id as Kition writes them (a UUID's 36 characters).
fn valid(id: &str) -> bool {
    id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Reads the document id from the workbook's custom XML parts. Other custom XML parts stay
/// unread, so they are kept as written ([`crate::kept`]).
pub(crate) fn read(cx: &mut Ctx<'_>, wb: &mut Workbook, wb_rels: &[Rel]) -> Result<(), IoError> {
    for rel in wb_rels.iter().filter(|r| r.kind == "customXml" && !r.external) {
        let ours = match cx.pkg.read_limited(&rel.target, 64 * 1024) {
            Ok(Some(bytes)) => {
                let declared = String::from_utf8_lossy(&bytes).contains(&format!("xmlns=\"{NS}\""));
                crate::xml::parse(&bytes).ok().filter(|root| declared && root.name == "kition")
            }
            Ok(None) | Err(IoError::TooLarge(_)) => None,
            Err(e) => return Err(e),
        };
        let Some(root) = ours else {
            cx.pkg.forget(&rel.target);
            continue;
        };
        let id = root.child("docId").map(|d| d.text.trim().to_owned()).filter(|id| valid(id));
        if wb.identities.document.is_none() {
            wb.identities.document = id;
        }
    }
    Ok(())
}

/// Writes the document id's part, numbered after the custom XML parts the workbook keeps.
pub(crate) fn write(wb: &Workbook, out: &mut Out, wb_rels: &mut Rels) {
    let Some(id) = wb.identities.document.as_deref().filter(|id| valid(id)) else { return };
    let n =
        wb.kept.parts.iter().filter_map(|p| p.name.strip_prefix("customXml/item")?.strip_suffix(".xml")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
    out.part(&format!("customXml/item{n}.xml"), None, format!("{XML_DECL}<kition xmlns=\"{NS}\"><docId>{id}</docId></kition>").into_bytes());
    out.part(
        &format!("customXml/itemProps{n}.xml"),
        Some(CT_PROPS),
        format!("{XML_DECL}<ds:datastoreItem ds:itemID=\"{ITEM_ID}\" xmlns:ds=\"http://schemas.openxmlformats.org/officeDocument/2006/customXml\"><ds:schemaRefs><ds:schemaRef ds:uri=\"{NS}\"/></ds:schemaRefs></ds:datastoreItem>").into_bytes(),
    );
    let mut rels = Rels::default();
    rels.add_uri(REL_PROPS, &format!("itemProps{n}.xml"));
    out.part(&format!("customXml/_rels/item{n}.xml.rels"), None, rels.xml().into_bytes());
    wb_rels.add("customXml", &format!("../customXml/item{n}.xml"));
}
