//! Parts Sheet does not model, written back as they were (kit-data sheet.md Q4, decision D9).
//!
//! Reading: every part the reader never read that a relationship of the package, the workbook or
//! a worksheet leads to is kept with its content type, its own relationships (and the parts they
//! lead to), under the relationships' own ids. Markup of the workbook and worksheet parts that
//! names those ids is kept beside them (`externalReferences`, `oleObjects`, ActiveX `control`
//! elements, a background `picture`, the printer settings' `pageSetup r:id`, extensions naming
//! kept parts). Parts the writer makes itself (sheets, styles, theme, shared strings, drawings,
//! tables, comments, pivot tables…) and the calculation chain are never kept.
//!
//! Writing: the kept relationships are written with their ids (the writer's own ids avoid them),
//! the kept parts with their bytes; a kept part whose name the writer used for a part of its own
//! moves to `<folder>/kept/<name>` and the relationships to it follow.

use std::collections::{BTreeMap, HashMap, HashSet};

use kition_sheet_model::{KeptPart, KeptParts, KeptRel, SheetKept, Workbook};

use crate::IoError;
use crate::package::{Package, Rel, normalize, relative, split_dir};
use crate::read::Ctx;
use crate::write::{Out, Rels};

/// Relationship kinds whose parts the writer makes again (or that must not survive an edit).
const WRITTEN: &[&str] = &[
    "officeDocument",
    "core-properties",
    "extended-properties",
    "custom-properties",
    "worksheet",
    "chartsheet",
    "dialogsheet",
    "xlMacrosheet",
    "xlIntlMacrosheet",
    "styles",
    "theme",
    "sharedStrings",
    "sheetMetadata",
    "pivotCacheDefinition",
    "pivotTable",
    "calcChain",
    "FeaturePropertyBag",
    "person",
    "threadedComment",
    "rdRichValue",
    "rdrichvalue",
    "rdRichValueStructure",
    "rdrichvaluestructure",
    "rdRichValueTypes",
    "rdRichValueWebImage",
    "richValueRel",
    "drawing",
    "vmlDrawing",
    "comments",
    "table",
    "hyperlink",
    "ctrlProp",
    "identities",
    "revisionHeaders",
    "usernames",
];

/// Kinds of kept parts that depend on cell positions: they are written back as they were, and not
/// updated when rows or columns move.
const BOUND: &[(&str, &str)] = &[
    ("externalLink", "links to other workbooks"),
    ("connections", "data connections"),
    ("slicerCache", "slicers"),
    ("slicer", "slicers"),
    ("timelineCache", "timelines"),
    ("timeline", "timelines"),
    ("queryTable", "query tables"),
    ("powerPivotData", "data model parts"),
    ("model", "data model parts"),
];

/// Most parts kept from one package.
const MAX_KEPT: usize = 10_000;

struct Keeper {
    /// Normalized names of the parts the reader read (before keeping anything).
    read: HashSet<String>,
    content_types: ContentTypes,
    parts: Vec<KeptPart>,
    kept: HashSet<String>,
}

#[derive(Default)]
struct ContentTypes {
    defaults: HashMap<String, String>,
    overrides: HashMap<String, String>,
}

impl ContentTypes {
    fn read(pkg: &mut Package<'_>) -> ContentTypes {
        let mut out = ContentTypes::default();
        let Ok(Some(root)) = pkg.read_xml("[Content_Types].xml") else { return out };
        for d in root.kids("Default") {
            if let (Some(ext), Some(ct)) = (d.attr("Extension"), d.attr("ContentType")) {
                out.defaults.insert(ext.to_ascii_lowercase(), ct.to_owned());
            }
        }
        for o in root.kids("Override") {
            if let (Some(part), Some(ct)) = (o.attr("PartName"), o.attr("ContentType")) {
                out.overrides.insert(normalize(part), ct.to_owned());
            }
        }
        out
    }

    fn of(&self, part: &str) -> String {
        if let Some(ct) = self.overrides.get(&normalize(part)) {
            return ct.clone();
        }
        let ext = part.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        self.defaults.get(&ext).cloned().unwrap_or_else(|| "application/octet-stream".into())
    }
}

impl Keeper {
    /// The relationships of `rels` that lead to parts to keep (keeping those parts).
    fn keep_rels(&mut self, pkg: &mut Package<'_>, rels: &[Rel], externals: bool) -> Result<Vec<KeptRel>, IoError> {
        let mut out = Vec::new();
        for rel in rels {
            if rel.external {
                if externals {
                    out.push(KeptRel { id: rel.id.clone(), ty: rel.ty.clone(), target: rel.target.clone(), external: true });
                }
                continue;
            }
            if WRITTEN.contains(&rel.kind.as_str()) || self.read.contains(&normalize(&rel.target)) || !pkg.has(&rel.target) {
                continue;
            }
            let Some(name) = self.keep_part(pkg, &rel.target)? else { continue };
            out.push(KeptRel { id: rel.id.clone(), ty: rel.ty.clone(), target: name, external: false });
        }
        Ok(out)
    }

    /// Keeps a part and what its relationships lead to; its name as kept.
    fn keep_part(&mut self, pkg: &mut Package<'_>, part: &str) -> Result<Option<String>, IoError> {
        let Some(name) = pkg.spelled(part) else { return Ok(None) };
        if self.kept.contains(&normalize(&name)) {
            return Ok(Some(name));
        }
        if self.parts.len() >= MAX_KEPT {
            return Ok(None);
        }
        let Some(data) = pkg.read(&name)? else { return Ok(None) };
        self.kept.insert(normalize(&name));
        let at = self.parts.len();
        self.parts.push(KeptPart { name: name.clone(), content_type: self.content_types.of(&name), data, rels: vec![] });
        let own = pkg.rels(&name)?;
        let rels = self.keep_rels(pkg, &own, true)?;
        if let Some(p) = self.parts.get_mut(at) {
            p.rels = rels;
        }
        Ok(Some(name))
    }
}

/// Keeps what the reader did not read (see the module docs). `sheet_parts`: each model sheet's
/// worksheet part.
pub(crate) fn read(
    cx: &mut Ctx<'_>,
    wb: &mut Workbook,
    root_rels: &[Rel],
    wb_part: &str,
    wb_rels: &[Rel],
    sheet_parts: &[Option<String>],
) -> Result<(), IoError> {
    let read = cx.pkg.read_names.clone();
    let content_types = ContentTypes::read(&mut cx.pkg);
    let mut keeper = Keeper { read, content_types, parts: vec![], kept: HashSet::new() };
    let mut kept = KeptParts { package: keeper.keep_rels(&mut cx.pkg, root_rels, false)?, ..KeptParts::default() };
    kept.workbook = keeper.keep_rels(&mut cx.pkg, wb_rels, false)?;
    let raw = cx.pkg.read(wb_part)?.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let names = |rels: &[KeptRel]| rels.iter().map(|r| r.id.clone()).collect::<HashSet<String>>();
    let wb_ids = names(&kept.workbook);
    kept.workbook_xml = crate::controls::raw_elements(&raw, "externalReferences").into_iter().take(1).filter(|el| names_only(el, &wb_ids)).collect();
    kept.code_name = workbook_code_name(&raw);
    // Extensions of the workbook naming kept parts (slicer and timeline caches, the data model).
    if !wb_ids.is_empty() {
        wb.extensions.workbook = crate::xml::extension_lists_keeping(raw.as_bytes(), &|ids| ids.iter().all(|id| wb_ids.contains(id)))
            .into_iter()
            .filter(|l| l.path.len() == 1 && l.path.first().is_some_and(|n| n == "workbook"))
            .flat_map(|l| l.exts)
            .collect();
    }
    for (si, part) in sheet_parts.iter().enumerate() {
        let Some(part) = part else { continue };
        let rels = cx.pkg.rels(part)?;
        let mut sk = SheetKept { rels: keeper.keep_rels(&mut cx.pkg, &rels, false)?, ..SheetKept::default() };
        let raw = cx.pkg.read(part)?.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        sk.code_name = crate::controls::raw_elements(&raw, "sheetPr").first().and_then(|e| crate::controls::attr(e, "codeName"));
        let ids = names(&sk.rels);
        if !ids.is_empty() {
            sk.printer_settings = crate::controls::raw_elements(&raw, "pageSetup")
                .first()
                .and_then(|e| crate::controls::attr(e, "id"))
                .filter(|id| sk.rels.iter().any(|r| &r.id == id && r.ty.ends_with("/printerSettings")));
            for name in ["picture", "oleObjects"] {
                if let Some(el) = crate::controls::raw_elements(&raw, name).into_iter().next().filter(|el| names_only(el, &ids)) {
                    sk.xml.push(if el.contains("objectPr") { x14_choice(&el) } else { el });
                }
            }
            // ActiveX controls (form controls are modelled and written by the sheet).
            let modelled: HashSet<String> = wb
                .sheet(si)
                .map(|s| s.form_controls.iter().filter_map(|c| c.control.as_deref().and_then(|c| crate::controls::attr(c, "id"))).collect())
                .unwrap_or_default();
            for control in crate::controls::raw_elements(&raw, "control") {
                if crate::controls::attr(&control, "id").is_some_and(|id| !modelled.contains(&id)) && names_only(&control, &ids) {
                    sk.controls.push(control);
                }
            }
        }
        if let Some(sheet) = wb.sheet_mut(si) {
            sheet.kept = sk;
        }
    }
    kept.parts = keeper.parts;
    let mut bound: Vec<&str> = Vec::new();
    for part in &kept.parts {
        let kind = |r: &KeptRel| r.ty.rsplit('/').next().unwrap_or("").to_owned();
        let kinds = kept
            .workbook
            .iter()
            .chain(&kept.package)
            .chain(wb.sheets.iter().flat_map(|s| s.kept.rels.iter()))
            .chain(kept.parts.iter().flat_map(|p| p.rels.iter()));
        for rel in kinds.filter(|r| r.target == part.name) {
            if let Some((_, what)) = BOUND.iter().find(|(k, _)| *k == kind(rel))
                && !bound.contains(what)
            {
                bound.push(what);
            }
        }
    }
    for what in bound {
        cx.warn(format!("This workbook has {what}: Sheet keeps them as they are and does not update them when rows, columns or sheets change."));
    }
    wb.kept = kept;
    Ok(())
}

/// Whether every relationship id the element names (`r:id`, `r:embed`, …) is one of `ids`.
fn names_only(el: &str, ids: &HashSet<String>) -> bool {
    let named = crate::xml::prefixed_values(el, "r");
    named.iter().all(|id| ids.contains(id))
}

/// An element of the 2010 vocabulary, for readers that know it.
fn x14_choice(el: &str) -> String {
    format!(
        "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" Requires=\"x14\">{el}</mc:Choice></mc:AlternateContent>"
    )
}

fn workbook_code_name(raw: &str) -> Option<String> {
    crate::controls::raw_elements(raw, "workbookPr").first().and_then(|e| crate::controls::attr(e, "codeName"))
}

/// Where each kept part goes in a package being written: its own name, or `<folder>/kept/<name>`
/// when the writer made a part of that name.
pub(crate) struct Placement {
    names: BTreeMap<String, String>,
}

impl Placement {
    pub(crate) fn new(kept: &KeptParts, out: &Out) -> Placement {
        let taken: HashSet<String> = out.part_names().map(normalize).collect();
        let mut used: HashSet<String> = taken.clone();
        let mut names = BTreeMap::new();
        for part in &kept.parts {
            let mut name = part.name.clone();
            if taken.contains(&normalize(&name)) {
                let (dir, file) = split_dir(&part.name);
                let base = if dir.is_empty() { "kept".to_owned() } else { format!("{dir}/kept") };
                name = format!("{base}/{file}");
                let mut n = 2;
                while used.contains(&normalize(&name)) {
                    name = format!("{base}/{n}-{file}");
                    n += 1;
                }
            }
            used.insert(normalize(&name));
            names.insert(part.name.clone(), name);
        }
        Placement { names }
    }

    fn of<'a>(&'a self, name: &'a str) -> &'a str {
        self.names.get(name).map_or(name, String::as_str)
    }

    /// Adds the kept relationships to the relationships of a part in `dir`.
    pub(crate) fn add_rels(&self, rels: &mut Rels, dir: &str, kept: &[KeptRel]) {
        for r in kept {
            if r.external {
                rels.add_kept(&r.id, &r.ty, &r.target, true);
            } else {
                rels.add_kept(&r.id, &r.ty, &relative(dir, self.of(&r.target)), false);
            }
        }
    }

    /// Writes the kept parts but `skip` and their relationships.
    pub(crate) fn write_parts(&self, kept: &KeptParts, out: &mut Out, skip: &HashSet<String>) {
        for part in kept.parts.iter().filter(|p| !skip.contains(&p.name)) {
            let name = self.of(&part.name).to_owned();
            out.part(&name, Some(&part.content_type), part.data.clone());
            if !part.rels.is_empty() {
                let (dir, file) = split_dir(&name);
                let mut rels = Rels::default();
                self.add_rels(&mut rels, dir, &part.rels);
                let rels_name = if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") };
                out.part(&rels_name, None, rels.xml().into_bytes());
            }
        }
    }
}

/// The kept parts only the VBA project leads to (left out of an `.xlsx`).
pub(crate) fn macro_parts(kept: &KeptParts) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut todo: Vec<String> = kept.workbook.iter().filter(|r| r.ty.ends_with("/vbaProject")).map(|r| r.target.clone()).collect();
    while let Some(name) = todo.pop() {
        if !out.insert(name.clone()) {
            continue;
        }
        if let Some(part) = kept.parts.iter().find(|p| p.name == name) {
            todo.extend(part.rels.iter().filter(|r| !r.external).map(|r| r.target.clone()));
        }
    }
    out
}
