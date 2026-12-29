//! Cells.

use std::sync::Arc;

use kition_kdm::asset::{AssetRef, asset_ref, sha256_hex};
use kition_sheet_core::{RangeRef, Value};
use kition_sheet_formula::Expr;
use serde::{Deserialize, Serialize};

use crate::rich::RichText;
use crate::style::StyleId;

/// A parsed formula. `text` is the canonical formula text without the leading `=`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Formula {
    pub text: String,
    #[serde(skip)]
    pub expr: Option<Arc<Expr>>,
    /// Legacy array formula (Ctrl+Shift+Enter) covering this range; the formula lives in the
    /// top-left cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub array: Option<RangeRef>,
}

impl Formula {
    /// Parses `text` (with or without `=`). Unparseable formulas keep their text and evaluate to
    /// `#NAME?`.
    pub fn new(text: &str) -> Formula {
        let body = text.strip_prefix('=').unwrap_or(text);
        match kition_sheet_formula::parse(body) {
            Ok(e) => Formula { text: kition_sheet_formula::print(&e), expr: Some(Arc::new(e)), array: None },
            Err(_) => Formula { text: body.to_string(), expr: None, array: None },
        }
    }
    pub fn from_expr(e: Expr) -> Formula {
        Formula { text: kition_sheet_formula::print(&e), expr: Some(Arc::new(e)), array: None }
    }
    /// The parsed expression, re-parsing after deserialization.
    pub fn expr(&self) -> Option<Expr> {
        self.expr.as_deref().cloned().or_else(|| kition_sheet_formula::parse(&self.text).ok())
    }
    /// The parsed expression without copying it (re-parses after deserialization).
    pub fn expr_arc(&self) -> Option<Arc<Expr>> {
        self.expr.clone().or_else(|| kition_sheet_formula::parse(&self.text).ok().map(Arc::new))
    }
}

/// A static picture stored as cell content, independent of floating drawing anchors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellPicture {
    /// Encoded PNG/JPEG bytes, base64 in JSON. Sheet entries share the payload through Arc.
    #[serde(with = "crate::b64")]
    pub data: Vec<u8>,
    pub mime: String,
    pub alt: String,
    /// The reference the bytes are stored under while `data` is empty because the host has not given
    /// them yet: which picture this is, wherever its cell goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awaited: Option<AssetRef>,
}

impl CellPicture {
    /// Which picture this is: the reference its bytes are, or are to be, stored under.
    pub fn media(&self) -> String {
        media_of(&self.data, self.awaited.as_ref())
    }

    /// This picture with the bytes it waited for.
    pub fn arrived(&self, data: Vec<u8>) -> Self {
        Self { data, mime: self.mime.clone(), alt: self.alt.clone(), awaited: None }
    }

    /// Whether two cells hold the same picture, or none.
    pub fn same(a: Option<&Arc<CellPicture>>, b: Option<&Arc<CellPicture>>) -> bool {
        matches!((a, b), (Some(a), Some(b)) if Arc::ptr_eq(a, b)) || a == b
    }
}

/// The reference `data` is stored under: `awaited` while the bytes are not here.
pub(crate) fn media_of(data: &[u8], awaited: Option<&AssetRef>) -> String {
    match awaited {
        Some(reference) if data.is_empty() => reference.asset.clone(),
        _ => asset_ref(&sha256_hex(data)),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Constant value, or the cached result of the formula.
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<Arc<Formula>>,
    pub style: StyleId,
    /// Rich text runs of a text value (see [`RichText`]): only read while the cell holds no
    /// formula and the runs spell its text ([`Cell::runs`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich: Option<Arc<RichText>>,
}

impl Cell {
    pub fn value(v: Value) -> Cell {
        Cell { value: v, formula: None, style: StyleId::DEFAULT, rich: None }
    }
    pub fn formula(f: Formula) -> Cell {
        Cell { value: Value::Empty, formula: Some(Arc::new(f)), style: StyleId::DEFAULT, rich: None }
    }
    /// A text cell with rich text runs (plain when the runs set nothing).
    pub fn rich_text(rich: RichText, style: StyleId) -> Cell {
        let text = rich.text();
        let rich = RichText::new(rich.runs).map(Arc::new);
        Cell { value: Value::Text(Arc::from(text)), formula: None, style, rich }
    }
    /// The runs of a rich text cell: `None` unless the cell holds text (no formula) that its
    /// runs spell.
    pub fn runs(&self) -> Option<&RichText> {
        let rich = self.rich.as_deref()?;
        match (&self.formula, &self.value) {
            (None, Value::Text(t)) if rich.spells(t) => Some(rich),
            _ => None,
        }
    }
    /// No value, no formula and the default style: storing it is pointless.
    pub fn is_blank(&self) -> bool {
        self.value.is_empty() && self.formula.is_none() && self.style == StyleId::DEFAULT
    }
    /// What the formula bar shows.
    pub fn input_text(&self) -> String {
        if let Some(f) = &self.formula {
            return format!("={}", f.text);
        }
        match &self.value {
            Value::Text(t) => {
                // Text that would parse as something else is shown plainly, without its
                // apostrophe.
                t.to_string()
            }
            v => v.display(),
        }
    }
    /// What the formula bar shows when not editing: [`input_text`](Self::input_text), with a
    /// legacy array formula in braces (`{=A1:A2*2}`).
    pub fn bar_text(&self) -> String {
        match &self.formula {
            Some(f) if f.array.is_some() => format!("{{={}}}", f.text),
            _ => self.input_text(),
        }
    }
}
