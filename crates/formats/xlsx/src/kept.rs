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
//! A tab that is no worksheet (a chart on a tab of its own, a dialog, an Excel 4 macro sheet) is
//! kept whole: its part with the drawing, charts and notes it leads to, and its `sheet` element.
//! `workbookXml` then holds the tabs as the file ordered them (`sheets`: a worksheet by its id
//! alone, a kept tab as written) and the names scoped to the kept tabs (`definedNames`, whose
//! `localSheetId` counts in that list). A file being written puts each kept tab after the worksheet
//! it followed ([`Tabs`]).
//!
//! Writing: the kept relationships are written with their ids (the writer's own ids avoid them),
//! the kept parts with their bytes; a kept part whose name the writer used for a part of its own
//! moves to `<folder>/kept/<name>` and the relationships to it follow. A kept part whose bytes are not
//! here is left out with what names it ([`with_the_parts_here`]).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use kition_sheet_core::RangeRef;
use kition_sheet_model::{KeptPart, KeptParts, KeptRel, SheetKept, Workbook};

use crate::IoError;
use crate::names::Role;
use crate::package::{Package, Rel, normalize, relative, split_dir};
use crate::read::Ctx;
use crate::write::{Out, Rels};
use crate::xml::{El, esc, esc_attr};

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

/// Of [`WRITTEN`], what belongs to one sheet: the writer makes these for the worksheets, and a tab
/// kept whole brings its own.
const OF_A_SHEET: &[&str] = &["drawing", "vmlDrawing", "comments", "threadedComment", "table", "ctrlProp"];

/// Kinds of kept parts that depend on cell positions: they are written back as they were, and not
/// updated when rows or columns move.
const BOUND: &[(&str, &str)] = &[
    ("chartsheet", "chart sheets"),
    ("dialogsheet", "dialog sheets"),
    ("xlMacrosheet", "macro sheets"),
    ("xlIntlMacrosheet", "macro sheets"),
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

/// Elements of a worksheet the editor does not show: they stay as the file had them, each in its
/// place among the elements the writer makes ([`element`]). They name cells, and follow them when
/// rows, columns or cells move ([`follow_cells`]).
const ELEMENTS: &[(&str, &str)] = &[
    ("protectedRanges", "ranges people may edit on a protected sheet"),
    ("scenarios", "scenarios"),
    ("sortState", ""),
    ("dataConsolidate", "a consolidation of other ranges"),
    ("cellWatches", "watched cells"),
    ("ignoredErrors", ""),
];

/// The elements of [`SheetKept::xml`] that the writer puts in their places; the others follow the
/// drawings.
const PLACED: &[&str] = &[
    "sheetFormatPr",
    "sheetProtection",
    "protectedRanges",
    "scenarios",
    "sortState",
    "dataConsolidate",
    "headerFooter",
    "cellWatches",
    "ignoredErrors",
];

/// The attributes that hold a protection's password salted.
const PASSWORD: &[&str] = &["algorithmName", "hashValue", "saltValue", "spinCount"];

/// The workbook's protection as its file had it, kept for its password and what else it locks.
const PROTECTION: &str = "<workbookProtection";

/// Most parts kept from one package.
const MAX_KEPT: usize = 10_000;

struct Keeper {
    /// Normalized names of the parts the reader read (before keeping anything).
    read: HashSet<String>,
    content_types: ContentTypes,
    parts: Vec<KeptPart>,
    kept: HashSet<String>,
    /// The parts that could not be read, and why.
    lost: Vec<String>,
}

/// Whose relationships are looked at.
#[derive(Clone, Copy)]
enum From<'a> {
    /// The package, a worksheet, a kept part.
    Part,
    /// The workbook; the ids of the relationships its tabs that are no worksheets name.
    Workbook(&'a HashSet<String>),
    /// A tab kept whole, or a part it leads to.
    Tab,
}

#[derive(Default)]
pub(crate) struct ContentTypes {
    defaults: HashMap<String, String>,
    overrides: HashMap<String, String>,
}

impl ContentTypes {
    pub(crate) fn read(pkg: &mut Package<'_>) -> ContentTypes {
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

    pub(crate) fn of(&self, part: &str) -> String {
        if let Some(ct) = self.overrides.get(&normalize(part)) {
            return ct.clone();
        }
        let ext = part.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        self.defaults.get(&ext).cloned().unwrap_or_else(|| "application/octet-stream".into())
    }
}

impl Keeper {
    /// The relationships of `rels` that lead to parts to keep (keeping those parts).
    fn keep_rels(&mut self, pkg: &mut Package<'_>, rels: &[Rel], externals: bool, from: From<'_>) -> Result<Vec<KeptRel>, IoError> {
        let mut out = Vec::new();
        for rel in rels {
            if rel.external {
                if externals {
                    out.push(KeptRel { id: rel.id.clone(), ty: rel.ty.clone(), target: rel.target.clone(), external: true });
                }
                continue;
            }
            let kind = rel.kind.as_str();
            let (tab, wanted) = match from {
                From::Part => (false, false),
                From::Workbook(tabs) => (tabs.contains(&rel.id), tabs.contains(&rel.id)),
                From::Tab => (true, !WRITTEN.contains(&kind) || OF_A_SHEET.contains(&kind)),
            };
            if !wanted && (tab || WRITTEN.contains(&kind) || self.read.contains(&normalize(&rel.target))) || !pkg.has(&rel.target) {
                continue;
            }
            let Some(name) = self.keep_part(pkg, &rel.target, if tab { From::Tab } else { From::Part })? else { continue };
            out.push(KeptRel { id: rel.id.clone(), ty: rel.ty.clone(), target: name, external: false });
        }
        Ok(out)
    }

    /// What was read of the part `name`; `None`, noted as lost, when it could not be.
    fn readable<T>(&mut self, name: &str, read: Result<T, IoError>) -> Result<Option<T>, IoError> {
        match read {
            Ok(read) => Ok(Some(read)),
            Err(IoError::TooLarge(m)) => Err(IoError::TooLarge(m)),
            Err(e) => {
                self.lost.push(format!("skipped {name}: {e}"));
                Ok(None)
            }
        }
    }

    /// Keeps a part and what its relationships lead to; its name as kept.
    fn keep_part(&mut self, pkg: &mut Package<'_>, part: &str, from: From<'_>) -> Result<Option<String>, IoError> {
        let Some(name) = pkg.spelled(part) else { return Ok(None) };
        if self.kept.contains(&normalize(&name)) {
            return Ok(Some(name));
        }
        if self.parts.len() >= MAX_KEPT {
            return Ok(None);
        }
        let Some(data) = self.readable(&name, pkg.read(&name).map(Option::unwrap_or_default))? else { return Ok(None) };
        self.kept.insert(normalize(&name));
        let at = self.parts.len();
        self.parts.push(KeptPart { name: name.clone(), content_type: self.content_types.of(&name), data: data.into(), awaited: None, rels: vec![] });
        let own = self.readable(&name, pkg.rels(&name))?.unwrap_or_default();
        let rels = self.keep_rels(pkg, &own, true, from)?;
        if let Some(p) = self.parts.get_mut(at) {
            p.rels = rels;
        }
        Ok(Some(name))
    }
}

/// The workbook part as the reader read it.
pub(crate) struct Book<'a> {
    pub part: &'a str,
    pub xml: &'a El,
    pub rels: &'a [Rel],
    /// The model sheet of each tab (`sheet` element); `None` for one the reader did not read.
    pub tabs: &'a [Option<usize>],
    /// Each model sheet's worksheet part.
    pub sheet_parts: &'a [Option<String>],
}

/// Keeps what the reader did not read (see the module docs).
pub(crate) fn read(cx: &mut Ctx<'_>, wb: &mut Workbook, root_rels: &[Rel], book: &Book<'_>) -> Result<(), IoError> {
    let (wb_part, wb_rels, sheet_parts) = (book.part, book.rels, book.sheet_parts);
    let read = cx.pkg.read_names.clone();
    let content_types = ContentTypes::read(&mut cx.pkg);
    let mut keeper = Keeper { read, content_types, parts: vec![], kept: HashSet::new(), lost: vec![] };
    let mut kept = KeptParts { package: keeper.keep_rels(&mut cx.pkg, root_rels, false, From::Part)?, ..KeptParts::default() };
    let sheets: Vec<&El> = book.xml.child("sheets").map(|s| s.kids("sheet").collect()).unwrap_or_default();
    let other_tabs: HashSet<String> =
        sheets.iter().zip(book.tabs).filter(|(_, own)| own.is_none()).filter_map(|(tab, _)| tab.attr("id").map(str::to_owned)).collect();
    kept.workbook = keeper.keep_rels(&mut cx.pkg, wb_rels, false, From::Workbook(&other_tabs))?;
    let raw = cx.pkg.read(wb_part)?.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let names = |rels: &[KeptRel]| rels.iter().map(|r| r.id.clone()).collect::<HashSet<String>>();
    let wb_ids = names(&kept.workbook);
    kept.workbook_xml = crate::controls::raw_elements(&raw, "externalReferences").into_iter().take(1).filter(|el| names_only(el, &wb_ids)).collect();
    kept.workbook_xml.extend(tabs_xml(wb, book, &sheets, &wb_ids));
    if let Some(protection) = book.xml.child("workbookProtection").filter(|p| p.attrs.iter().any(|(name, _)| name != "lockStructure")) {
        kept.workbook_xml.push(empty_element("workbookProtection", protection.attrs.iter()));
    }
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
        let mut sk = SheetKept { rels: keeper.keep_rels(&mut cx.pkg, &rels, false, From::Part)?, ..SheetKept::default() };
        let raw = cx.pkg.read(part)?.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        sk.code_name = crate::controls::raw_elements(&raw, "sheetPr").first().and_then(|e| crate::controls::attr(e, "codeName"));
        cx.report.sheet = wb.sheet(si).map_or(0, |s| s.sheet_id);
        sk.xml = own_elements(cx, &raw, wb.sheet(si).map_or("", |s| s.name.as_str()));
        cx.report.sheet = 0;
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
            if let (Some(protection), Some(password)) = (&mut sheet.protection, sk.password()) {
                protection.password_hash = Some(password);
            }
            sk.xml.append(&mut sheet.kept.xml);
            sheet.kept = sk;
        }
    }
    kept.parts = keeper.parts;
    keeper.lost.into_iter().for_each(|lost| cx.warn(lost));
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
        cx.note(format!("This workbook has {what}: Sheet keeps them as they are and does not update them when rows, columns or sheets change."));
    }
    wb.kept = kept;
    Ok(())
}

/// The elements of the worksheet part `raw` to write back in their places ([`PLACED`]).
fn own_elements(cx: &mut Ctx<'_>, raw: &str, sheet: &str) -> Vec<String> {
    // They all follow the cells.
    let after = ["sheetData>", "sheetData/>"].iter().filter_map(|end| raw.rfind(end).map(|i| i + end.len())).max();
    let mut out = Vec::new();
    for (name, element) in after.and_then(|at| raw.get(at..)).map(crate::xml::siblings).unwrap_or_default() {
        let parsed = || crate::xml::parse(crate::xml::unprefixed(element)?.as_bytes()).ok();
        match name {
            "sheetProtection" => {
                let Some(el) = parsed() else { continue };
                let password: Vec<&(String, String)> = el.attrs.iter().filter(|(name, _)| PASSWORD.contains(&name.as_str())).collect();
                if el.attr("hashValue").is_some() {
                    out.push(empty_element(name, password.into_iter()));
                }
            }
            // The header and footer of every page (or the odd ones) are the sheet's own.
            "headerFooter" => {
                let own = |el: &El| el.attrs.is_empty() && el.children.iter().all(|c| matches!(c.name.as_str(), "oddHeader" | "oddFooter"));
                match crate::xml::unprefixed(element) {
                    Some(element) if parsed().is_some_and(|el| !own(&el)) => out.push(element),
                    Some(_) => {}
                    None => cx.warn(format!(
                        "sheet \"{sheet}\": the headers and footers of its first and even pages are written in a way Sheet does not read"
                    )),
                }
            }
            "customSheetViews" => cx.report.unshown(format!("sheet \"{sheet}\" has custom views, which Sheet does not show")),
            "smartTags" => cx.report.unshown(format!("sheet \"{sheet}\" has cells with smart tags, which Sheet does not show")),
            "webPublishItems" => {
                cx.report.unshown(format!("sheet \"{sheet}\" has pieces that are published as web pages, which Sheet does not show"))
            }
            "legacyDrawingHF" => cx.warn(format!("sheet \"{sheet}\" has pictures in its headers and footers, which Sheet does not show")),
            _ => {
                let Some((_, what)) = ELEMENTS.iter().find(|(own, _)| *own == name) else { continue };
                match crate::xml::unprefixed(element) {
                    Some(element) => {
                        out.push(element);
                        if !what.is_empty() {
                            cx.note(format!(
                                "sheet \"{sheet}\" has {what}: Sheet does not show them and keeps them in the file, where they follow their cells"
                            ));
                        }
                    }
                    // How the rows were sorted last: they stay as they are.
                    None if name == "sortState" => {
                        cx.note(format!("sheet \"{sheet}\": how it was last sorted is written in a way Sheet does not read"))
                    }
                    None => cx.warn(format!("sheet \"{sheet}\": its {name} is written in a way Sheet does not read")),
                }
            }
        }
    }
    out
}

/// `<name a="1"/>` of the attributes.
fn empty_element<'a>(name: &str, attrs: impl Iterator<Item = &'a (String, String)>) -> String {
    let attrs: String = attrs.map(|(name, value)| format!(" {name}=\"{}\"", esc_attr(value))).collect();
    format!("<{name}{attrs}/>")
}

/// The default row height `height` of a file that does not call it the sheet's own (`customHeight`),
/// for the sheet to keep: here its rows are sized from the font.
pub(crate) fn measured_row(height: &str) -> String {
    empty_element("sheetFormatPr", [("defaultRowHeight".to_owned(), height.to_owned())].iter())
}

/// Whether `xml` is an element named `name`.
fn is_element(xml: &str, name: &str) -> bool {
    xml.strip_prefix('<').and_then(|xml| xml.strip_prefix(name)).is_some_and(|rest| rest.starts_with([' ', '>', '/', '\t', '\r', '\n']))
}

/// The element `name` the sheet keeps as its file had it, or nothing.
pub(crate) fn element<'a>(kept: &'a SheetKept, name: &str) -> &'a str {
    kept.xml.iter().find(|xml| is_element(xml, name)).map_or("", String::as_str)
}

/// What became of a sheet whose cells [`ELEMENTS`] name.
pub enum SheetChange<'a> {
    /// The cells of a range are now in the ranges this answers; none, when they are gone.
    Cells(&'a dyn Fn(RangeRef) -> Vec<RangeRef>),
    /// It has this name.
    Renamed(&'a str),
    Deleted,
}

/// Whether an element that the sheet keeps names cells, and so follows them ([`follow_cells`]).
pub fn names_cells(kept: &SheetKept) -> bool {
    kept.xml.iter().any(|xml| ELEMENTS.iter().any(|(name, _)| is_element(xml, name)))
}

/// Takes the change of the sheet named `changed` into the elements a sheet keeps as its file had
/// them; `own`: that is the sheet itself. An address follows its cells, and what names only cells
/// that are gone goes with them: none is left that names other cells than it did.
pub fn follow_cells(kept: &mut SheetKept, own: bool, changed: &str, change: &SheetChange<'_>) {
    kept.xml.retain_mut(|xml| {
        if !ELEMENTS.iter().any(|(name, _)| is_element(xml, name)) {
            return true;
        }
        // One that cannot be read cannot follow.
        let Ok(before) = crate::xml::parse(xml.as_bytes()) else { return false };
        let mut el = before.clone();
        let stays = follow_element(&mut el, own, changed, change);
        if stays && el != before {
            *xml = written(&el);
        }
        stays
    });
}

/// Where a kept element names cells: the addresses, and the sheet when it names one beside them.
pub struct KeptPlace {
    pub sheet: Option<String>,
    pub cells: String,
}

/// Gives `to` every place where the elements a sheet keeps name cells ([`ELEMENTS`]), to put another
/// spelling of it there; the rest of their text stays as it was. What is left without cells goes, as
/// in [`follow_cells`].
pub fn map_places(kept: &mut SheetKept, to: &mut dyn FnMut(&mut KeptPlace)) {
    let mut gone = false;
    for xml in kept.xml.iter_mut().filter(|xml| ELEMENTS.iter().any(|(name, _)| is_element(xml, name))) {
        let tags = crate::xml::map_tags(xml, &mut |tag| {
            // Names and values by turns.
            let mut pieces: Vec<String> = tag.split('"').map(str::to_owned).collect();
            let value = |wanted: &[&str]| {
                let named =
                    |piece: &String| piece.trim_end_matches('=').rsplit(char::is_whitespace).next().is_some_and(|name| wanted.contains(&name));
                pieces.iter().step_by(2).position(named).map(|turn| turn * 2 + 1).filter(|at| *at < pieces.len())
            };
            let (Some(cells), sheet) = (value(&["ref", "sqref", "r"]), value(&["sheet"])) else { return tag.to_owned() };
            let text = |at: usize| pieces.get(at).map(|value| crate::xml::unescape(value)).unwrap_or_default();
            let before = KeptPlace { sheet: sheet.map(text), cells: text(cells) };
            let mut place = KeptPlace { sheet: before.sheet.clone(), cells: before.cells.clone() };
            to(&mut place);
            gone |= place.cells.is_empty();
            let places = [(Some(cells), Some(before.cells), Some(place.cells)), (sheet, before.sheet, place.sheet)];
            for (at, before, now) in places {
                if before != now
                    && let Some((slot, now)) = at.and_then(|at| pieces.get_mut(at)).zip(now)
                {
                    *slot = esc_attr(&now);
                }
            }
            pieces.join("\"")
        });
        *xml = tags;
    }
    if gone {
        follow_cells(kept, true, "", &SheetChange::Cells(&|range| vec![range]));
    }
}

/// [`follow_cells`] for one element; whether it still says something.
fn follow_element(root: &mut El, own: bool, changed: &str, change: &SheetChange<'_>) -> bool {
    if root.name == "dataConsolidate" {
        for refs in &mut root.children {
            refs.children.retain_mut(|from| {
                if from.attr("ref") == Some("") {
                    return false;
                }
                // A source given by a name of the workbook has no cells here.
                let named = from.attr("sheet").map(|sheet| sheet.eq_ignore_ascii_case(changed));
                if from.attr("ref").is_none() || !named.unwrap_or(own) {
                    return true;
                }
                match change {
                    SheetChange::Cells(to) => follow_range(from, "ref", to),
                    SheetChange::Renamed(name) => {
                        from.attrs.iter_mut().filter(|(key, _)| key == "sheet").for_each(|(_, sheet)| *sheet = (*name).to_owned());
                        true
                    }
                    SheetChange::Deleted => false,
                }
            });
            recount(refs);
        }
        root.children.retain(|refs| !refs.children.is_empty());
        return true;
    }
    let SheetChange::Cells(to) = change else { return true };
    if !own {
        return true;
    }
    match root.name.as_str() {
        "sortState" => {
            root.children.retain_mut(|by| follow_range(by, "ref", to));
            follow_range(root, "ref", to)
        }
        "cellWatches" => {
            root.children.retain_mut(|watch| follow_range(watch, "r", to));
            !root.children.is_empty()
        }
        "scenarios" => {
            if !follow_ranges(root, "sqref", to) {
                root.attrs.retain(|(key, _)| key != "sqref");
            }
            let all = root.children.len();
            for scenario in &mut root.children {
                scenario.children.retain_mut(|input| follow_range(input, "r", to));
                recount(scenario);
            }
            root.children.retain(|scenario| !scenario.children.is_empty());
            // The one last shown is named by its place in the list.
            if root.children.len() != all {
                root.attrs.retain(|(key, _)| !matches!(key.as_str(), "current" | "show"));
            }
            !root.children.is_empty()
        }
        // The ranges people may edit, and those whose errors are ignored.
        _ => {
            root.children.retain_mut(|ranges| follow_ranges(ranges, "sqref", to));
            !root.children.is_empty()
        }
    }
}

/// The address `key` of `el` after `to`: of a range that parted, the one it had. Whether it names a cell.
fn follow_range(el: &mut El, key: &str, to: &dyn Fn(RangeRef) -> Vec<RangeRef>) -> bool {
    let Some((_, address)) = el.attrs.iter_mut().find(|(name, _)| name == key) else { return false };
    let Some(range) = RangeRef::parse(address) else { return false };
    match to(range).as_slice() {
        [] => return false,
        [one] if *one != range => *address = one.a1(),
        _ => {}
    }
    true
}

/// The list of addresses `key` of `el` after `to`. Whether it names a cell.
fn follow_ranges(el: &mut El, key: &str, to: &dyn Fn(RangeRef) -> Vec<RangeRef>) -> bool {
    let Some((_, list)) = el.attrs.iter_mut().find(|(name, _)| name == key) else { return false };
    let ranges: Vec<RangeRef> = list.split_whitespace().filter_map(RangeRef::parse).collect();
    let after: Vec<RangeRef> = ranges.iter().flat_map(|range| to(*range)).collect();
    if after != ranges {
        *list = after.iter().map(RangeRef::a1).collect::<Vec<_>>().join(" ");
    }
    !after.is_empty()
}

/// The `count` of an element that says how many it holds.
fn recount(el: &mut El) {
    let count = el.children.len().to_string();
    el.attrs.iter_mut().filter(|(key, _)| key == "count").for_each(|(_, value)| value.clone_from(&count));
}

/// An element of the worksheet's own vocabulary as markup.
pub(crate) fn written(el: &El) -> String {
    let open = empty_element(&el.name, el.attrs.iter());
    if el.children.is_empty() && el.text.is_empty() {
        return open;
    }
    let text = if el.children.is_empty() { esc(&el.text) } else { String::new() };
    let children: String = el.children.iter().map(written).collect();
    format!("{}>{text}{children}</{}>", open.trim_end_matches("/>"), el.name)
}

/// The elements the sheet keeps that follow its drawings.
pub(crate) fn after_drawings(kept: &SheetKept) -> String {
    kept.xml.iter().filter(|xml| !PLACED.iter().any(|name| is_element(xml, name))).map(String::as_str).collect()
}

/// The attributes of a kept element, with a space before each.
pub(crate) fn attributes(element: &str, wanted: &dyn Fn(&str) -> bool) -> String {
    let Ok(el) = crate::xml::parse(element.as_bytes()) else { return String::new() };
    el.attrs.iter().filter(|(name, _)| wanted(name)).map(|(name, value)| format!(" {name}=\"{}\"", esc_attr(value))).collect()
}

/// The workbook's `workbookProtection`: its structure locked or not as it is now, with the password
/// and the other locks its file had.
pub(crate) fn workbook_protection(wb: &Workbook) -> String {
    let kept = wb.kept.workbook_xml.iter().find(|xml| xml.starts_with(PROTECTION)).map_or("", String::as_str);
    let locks = |name: &str| crate::xml::parse(kept.as_bytes()).is_ok_and(|el| el.flag(name, false));
    if !wb.protected_structure && !locks("lockWindows") && !locks("lockRevision") {
        return String::new();
    }
    let structure = if wb.protected_structure { " lockStructure=\"1\"" } else { "" };
    format!("{PROTECTION}{}{structure}/>", attributes(kept, &|name| name != "lockStructure"))
}

/// The tabs that are no worksheets among the worksheets, and the names scoped to them, when the
/// workbook has any (see the module docs); `kept`: the ids of the relationships kept.
fn tabs_xml(wb: &Workbook, book: &Book<'_>, sheets: &[&El], kept: &HashSet<String>) -> Vec<String> {
    let mut list = String::new();
    // Each tab's place in the list, by its place in the file; only the kept ones' are asked for.
    let mut places: HashMap<u32, usize> = HashMap::new();
    let mut listed = 0;
    for (i, (tab, own)) in sheets.iter().zip(book.tabs).enumerate() {
        match (own.and_then(|own| wb.sheet(own)), tab.attr("id").filter(|id| kept.contains(*id))) {
            (Some(sheet), _) => list.push_str(&format!("<sheet sheetId=\"{}\"/>", sheet.sheet_id)),
            (None, Some(id)) => {
                list.push_str(&Tab::new(tab).xml(id));
                places.insert(i as u32, listed);
            }
            (None, None) => continue,
        }
        listed += 1;
    }
    if places.is_empty() {
        return vec![];
    }
    let mut out = vec![format!("{TABS}{list}</sheets>")];
    let scoped = book.xml.child("definedNames").map(|names| names.kids("definedName").collect::<Vec<_>>()).unwrap_or_default();
    let names: String = scoped.into_iter().filter_map(|name| scoped_name(name, *places.get(&name.attr_u32("localSheetId")?)?)).collect();
    if !names.is_empty() {
        out.push(format!("{NAMES}{names}</definedNames>"));
    }
    out
}

/// How the elements [`tabs_xml`] writes start.
const TABS: &str = "<sheets>";
const NAMES: &str = "<definedNames>";

/// A `definedName` as written, scoped to the tab at `place`.
fn scoped_name(name: &El, place: usize) -> Option<String> {
    let mut out = format!("<definedName name=\"{}\" localSheetId=\"{place}\"", esc_attr(name.attr("name")?));
    for (key, value) in name.attrs.iter().filter(|(key, _)| !matches!(key.as_str(), "name" | "localSheetId" | "space")) {
        out.push_str(&format!(" {key}=\"{}\"", esc_attr(value)));
    }
    out.push_str(&format!(">{}</definedName>", esc(&name.text)));
    Some(out)
}

/// A tab kept as written: what its `sheet` element says.
struct Tab {
    name: String,
    id: u32,
    state: Option<String>,
}

impl Tab {
    fn new(el: &El) -> Tab {
        Tab {
            name: el.attr("name").unwrap_or_default().to_owned(),
            id: el.attr_u32("sheetId").unwrap_or(0),
            state: el.attr("state").map(str::to_owned),
        }
    }

    fn shown(&self) -> bool {
        self.state.as_deref().is_none_or(|state| state == "visible")
    }

    /// The element, leading to its part by the relationship `rel`.
    fn xml(&self, rel: &str) -> String {
        let state = self.state.as_ref().map(|state| format!(" state=\"{}\"", esc_attr(state))).unwrap_or_default();
        format!("<sheet name=\"{}\" sheetId=\"{}\"{state} r:id=\"{}\"/>", esc_attr(&self.name), self.id, esc_attr(rel))
    }
}

/// Every tab of a workbook being written: its worksheets and, where they stood, the kept ones.
pub(crate) struct Tabs {
    /// The place of each worksheet among all the tabs.
    own: Vec<usize>,
    /// Each kept tab's place and element.
    kept: Vec<(usize, String)>,
    /// The place of the first kept tab that is shown.
    pub first_shown: Option<usize>,
    /// The names scoped to the kept tabs.
    pub names: String,
}

impl Tabs {
    /// `skip`: the parts left out of the file.
    pub(crate) fn new(wb: &Workbook, skip: &HashSet<String>) -> Tabs {
        let part =
            |start: &str| wb.kept.workbook_xml.iter().find(|xml| xml.starts_with(start)).and_then(|xml| crate::xml::parse(xml.as_bytes()).ok());
        let list = part(TABS).unwrap_or_default();
        let written = |id: &str| wb.kept.workbook.iter().any(|r| r.id == id && !skip.contains(&r.target));
        // Each kept tab after the worksheet it followed; without that one, after the one before it.
        let mut after: BTreeMap<Option<usize>, Vec<(u32, &El)>> = BTreeMap::new();
        let mut last = None;
        for (listed, el) in (0u32..).zip(list.kids("sheet")) {
            match el.attr("id") {
                None => last = el.attr_u32("sheetId").and_then(|id| wb.sheet_by_id(id)).or(last),
                Some(id) if written(id) => after.entry(last).or_default().push((listed, el)),
                Some(_) => {}
            }
        }
        let mut ids: HashSet<u32> = wb.numbered_sheet_ids().into_iter().collect();
        let mut names: HashSet<String> = wb.sheets.iter().map(|s| s.name.to_lowercase()).collect();
        let mut tabs = Tabs { own: Vec::with_capacity(wb.sheets.len()), kept: vec![], first_shown: None, names: String::new() };
        let mut places: HashMap<u32, usize> = HashMap::new();
        for own in std::iter::once(None).chain((0..wb.sheets.len()).map(Some)) {
            if own.is_some() {
                tabs.own.push(tabs.own.len() + tabs.kept.len());
            }
            for (listed, el) in after.remove(&own).unwrap_or_default() {
                let place = tabs.own.len() + tabs.kept.len();
                let mut tab = Tab::new(el);
                // A worksheet made since may have the tab's number or name: the tab takes another.
                if tab.id == 0 || !ids.insert(tab.id) {
                    tab.id = ids.iter().max().map_or(1, |id| id.saturating_add(1));
                    ids.insert(tab.id);
                }
                if !names.insert(tab.name.to_lowercase()) {
                    let base: String = tab.name.chars().take(25).collect();
                    tab.name = (2..).map(|n| format!("{base} ({n})")).find(|name| names.insert(name.to_lowercase())).unwrap_or(tab.name);
                }
                if tab.shown() && tabs.first_shown.is_none() {
                    tabs.first_shown = Some(place);
                }
                places.insert(listed, place);
                tabs.kept.push((place, tab.xml(el.attr("id").unwrap_or_default())));
            }
        }
        let scoped = part(NAMES).unwrap_or_default();
        tabs.names = scoped.kids("definedName").filter_map(|name| scoped_name(name, *places.get(&name.attr_u32("localSheetId")?)?)).collect();
        tabs
    }

    /// The place of the workbook's sheet `i` among all the tabs.
    pub(crate) fn place(&self, i: usize) -> usize {
        self.own.get(i).copied().unwrap_or(i)
    }

    /// Every tab's element in order; `own`: the worksheets'.
    pub(crate) fn xml(&self, own: &[String]) -> String {
        let mut all: BTreeMap<usize, &str> = self.kept.iter().map(|(place, xml)| (*place, xml.as_str())).collect();
        all.extend(own.iter().enumerate().map(|(i, xml)| (self.place(i), xml.as_str())));
        all.into_values().collect()
    }

    /// The elements of the workbook part kept as written, but its protection, its tabs and their names.
    pub(crate) fn others(wb: &Workbook) -> String {
        let own = [TABS, NAMES, PROTECTION];
        wb.kept.workbook_xml.iter().filter(|xml| !own.iter().any(|start| xml.starts_with(start))).map(String::as_str).collect()
    }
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
            out.part(&name, Some(&part.content_type), part.data.to_vec());
            out.is(&name, Role::Kept(part.name.clone()));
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

/// `wb` without the kept parts whose bytes are not here (a workbook opened from its KDM state names
/// parts its host's store has not given: their `data` is empty), without what cannot stand without
/// them (a chart sheet without its drawing) and without the markup that names them. An empty part in
/// their place would make the file one that other programs repair or refuse.
pub(crate) fn with_the_parts_here(wb: &Workbook) -> Cow<'_, Workbook> {
    let mut gone: HashSet<String> = wb.kept.parts.iter().filter(|part| part.data.is_empty()).map(|part| part.name.clone()).collect();
    if gone.is_empty() {
        return Cow::Borrowed(wb);
    }
    let names = |part: &KeptPart, id: &str| {
        let quoted = [format!("\"{id}\""), format!("'{id}'")];
        quoted.iter().any(|id| part.data.windows(id.len()).any(|at| at == id.as_bytes()))
    };
    loop {
        let broken: Vec<String> = wb
            .kept
            .parts
            .iter()
            .filter(|part| !gone.contains(&part.name) && part.rels.iter().any(|r| !r.external && gone.contains(&r.target) && names(part, &r.id)))
            .map(|part| part.name.clone())
            .collect();
        if broken.is_empty() {
            break;
        }
        gone.extend(broken);
    }
    // The relationships that led to them go, and what names one of those.
    let cut = |rels: &mut Vec<KeptRel>| -> HashSet<String> {
        let (lost, kept): (Vec<KeptRel>, Vec<KeptRel>) = std::mem::take(rels).into_iter().partition(|r| !r.external && gone.contains(&r.target));
        *rels = kept;
        lost.into_iter().map(|r| r.id).collect()
    };
    let named = |xml: &str, lost: &HashSet<String>| crate::xml::prefixed_values(xml, "r").iter().any(|id| lost.contains(id));
    let mut wb = wb.clone();
    let lost = cut(&mut wb.kept.workbook);
    // The kept tabs are left out one by one as the tabs are listed ([`Tabs::new`]).
    wb.kept.workbook_xml.retain(|xml| xml.starts_with(TABS) || !named(xml, &lost));
    wb.extensions.workbook.retain(|xml| !named(xml, &lost));
    cut(&mut wb.kept.package);
    wb.kept.parts.retain(|part| !gone.contains(&part.name));
    for part in &mut wb.kept.parts {
        cut(&mut part.rels);
    }
    for i in 0..wb.sheets.len() {
        if !wb.sheet(i).is_some_and(|sheet| sheet.kept.rels.iter().any(|r| !r.external && gone.contains(&r.target))) {
            continue;
        }
        let Some(sheet) = wb.sheet_mut(i) else { continue };
        let lost = cut(&mut sheet.kept.rels);
        sheet.kept.xml.retain(|xml| !named(xml, &lost));
        sheet.kept.controls.retain(|xml| !named(xml, &lost));
        sheet.kept.printer_settings = sheet.kept.printer_settings.take().filter(|id| !lost.contains(id));
    }
    // Nor do the parts stay that only those led to (a chart on the chart sheet left out).
    let mut todo: Vec<&KeptRel> =
        wb.kept.package.iter().chain(&wb.kept.workbook).chain(wb.sheets.iter().flat_map(|sheet| &sheet.kept.rels)).collect();
    let mut led_to: HashSet<String> = HashSet::new();
    while let Some(rel) = todo.pop() {
        if !rel.external && led_to.insert(rel.target.clone()) {
            todo.extend(wb.kept.parts.iter().filter(|part| part.name == rel.target).flat_map(|part| &part.rels));
        }
    }
    wb.kept.parts.retain(|part| led_to.contains(&part.name));
    Cow::Owned(wb)
}

/// The macro sheets and the VBA project, with what they lead to (left out of an `.xlsx`).
pub(crate) fn macro_parts(kept: &KeptParts) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut todo: Vec<String> = kept.workbook.iter().filter(|r| r.is_macros()).map(|r| r.target.clone()).collect();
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
