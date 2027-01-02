//! Parts of a workbook file Sheet does not model, written back as they were (kit-data sheet.md
//! Q4, decision D9): the VBA project and its signature, custom XML, external workbook links,
//! connections, slicer and timeline caches, the data model, OLE objects, ActiveX controls, printer
//! settings, a thumbnail, and whatever else a later version of the format adds. A part is kept
//! with its content type and the relationships that lead to it, under their own ids, so markup
//! kept elsewhere (an extension list, `externalReferences`) still names it.
//!
//! Parts bound to cell positions (external links that formulas use, slicers on a table, query
//! tables, the data model) are kept too but not updated when rows or columns move: opening such a
//! workbook says so.

use kition_kdm::asset::AssetRef;
use serde::{Deserialize, Serialize};

use crate::SharedBytes;

/// A relationship to a kept part (or an external target), as the file had it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptRel {
    /// The relationship's id in its source part (`rId7`): markup names the part by it.
    pub id: String,
    /// The relationship type, a complete URI (written `relationshipType`).
    #[serde(rename = "relationshipType")]
    pub ty: String,
    /// The part's name in the package (`xl/vbaProject.bin`), or the external target as written.
    pub target: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub external: bool,
}

impl KeptRel {
    /// Whether it leads from the workbook to its VBA project or a macro sheet.
    pub fn is_macros(&self) -> bool {
        matches!(self.ty.rsplit('/').next(), Some("vbaProject" | "xlMacrosheet" | "xlIntlMacrosheet"))
    }
}

/// One part kept as written: its name, content type, bytes and own relationships.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptPart {
    /// The part's name in the package, without a leading `/` (`xl/vbaProject.bin`).
    pub name: String,
    pub content_type: String,
    #[serde(with = "crate::b64")]
    pub data: SharedBytes,
    /// The reference the bytes are stored under while they are not here ([`crate::CellPicture::awaited`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awaited: Option<AssetRef>,
    /// The part's own relationships (its `.rels` part, written again from these).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rels: Vec<KeptRel>,
}

/// The workbook's kept parts and what leads to them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptParts {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<KeptPart>,
    /// Relationships of the package (`_rels/.rels`) to kept parts (a thumbnail, say).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub package: Vec<KeptRel>,
    /// Relationships of the workbook part to kept parts (the VBA project, custom XML, …).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workbook: Vec<KeptRel>,
    /// Elements of the workbook part, as written: those naming kept parts by relationship id
    /// (`externalReferences`), a `workbookProtection` that holds more than a locked structure (its
    /// password); when the file has tabs that are no worksheets (chart, dialog and macro sheets),
    /// its `sheets` (a worksheet by its id alone) and the `definedNames` scoped to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workbook_xml: Vec<String>,
    /// The workbook's code name (`workbookPr codeName`), which its VBA project names it by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_name: Option<String>,
}

impl KeptParts {
    pub fn is_empty(&self) -> bool {
        *self == KeptParts::default()
    }

    /// Lets go of the protection the file had, with its password: the workbook is unprotected here.
    pub fn unprotect(&mut self) {
        self.workbook_xml.retain(|xml| !xml.starts_with("<workbookProtection"));
    }

    /// Whether the workbook keeps macros (an `.xlsm`'s): a VBA project, a macro sheet.
    pub fn has_macros(&self) -> bool {
        self.workbook.iter().any(KeptRel::is_macros)
    }
}

/// A sheet's relationships to kept parts and the elements of its part that name them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetKept {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rels: Vec<KeptRel>,
    /// Elements of the worksheet part, as written: those naming kept parts (a background `picture`,
    /// the `oleObjects`, in a markup-compatibility block when they use the 2010 vocabulary) and those
    /// the editor does not show (`protectedRanges`, `scenarios`, `sortState`, `dataConsolidate`,
    /// `cellWatches`, `ignoredErrors`, whose addresses follow their cells; the even and first pages'
    /// `headerFooter`, the salted password of a `sheetProtection`, the `defaultRowHeight` of a
    /// `sheetFormatPr` that does not call it the sheet's own).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub xml: Vec<String>,
    /// `control` elements of ActiveX controls (written in the sheet's `controls` with its form
    /// controls).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<String>,
    /// The relationship id of the sheet's printer settings (`pageSetup r:id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printer_settings: Option<String>,
    /// The sheet's code name (`sheetPr codeName`), which a VBA project names it by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_name: Option<String>,
}

impl SheetKept {
    pub fn is_empty(&self) -> bool {
        *self == SheetKept::default()
    }

    /// The hash a protection has while its password is the one its file held salted, whose element
    /// (`sheetProtection`) the sheet keeps: a save writes it back, and no password can be checked
    /// against it here.
    pub fn password(&self) -> Option<u64> {
        self.xml.iter().find(|xml| xml.starts_with("<sheetProtection")).map(|xml| crate::password_hash(xml))
    }
}
