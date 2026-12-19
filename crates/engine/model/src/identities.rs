//! File identities and provenance, separate from workbook content and KDM state history.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkbookIdentities {
    pub names: Vec<String>,
    /// The KDM document a `.ksheet` holds (its KDM state's own id), so the workbook it decodes to
    /// makes a KDM state of that document. Never written into an Excel package (document-data A1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetIdentities {
    pub object: String,
    pub axes: [Vec<String>; 2],
    #[serde(default)]
    pub tombstones: [BTreeMap<usize, String>; 2],
    pub cells: BTreeMap<String, CellIdentity>,
    pub drawings: BTreeMap<u32, String>,
    #[serde(default)]
    pub tables: Vec<u32>,
    #[serde(default)]
    pub pivots: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CellIdentity {
    pub object: String,
    pub by: Option<String>,
    pub key: Option<String>,
}
