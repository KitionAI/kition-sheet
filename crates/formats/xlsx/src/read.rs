//! Reading the workbook part and everything hanging off it.

use std::sync::Arc;

use kition_sheet_core::{DateSystem, RangeRef};
use kition_sheet_formula::{BinOp, Expr};
use kition_sheet_model::{CalcMode, CellPicture, DefinedName, FileVersion, Sheet, Style, StyleId, StyleTable, Visibility, Workbook, WorkbookView};

use crate::names::{ChartNames, Names, OfSheet, Role};
use crate::package::{Package, Rel};
use crate::styles::{StylesIn, read_styles};
use crate::xml::{self, El};
use crate::{IoError, ReadReport, Several};

/// State shared while reading one package.
pub struct Ctx<'a> {
    pub pkg: Package<'a>,
    pub report: ReadReport,
    /// Shared strings: each item's text and its rich text runs, if any.
    pub sst: Vec<(Arc<str>, Option<Arc<kition_sheet_model::RichText>>)>,
    /// Cell format index → model style.
    pub xf_map: Vec<StyleId>,
    pub dxfs: Vec<Style>,
    pub palette: Vec<u32>,
    pub date_system: DateSystem,
    pub styles: StyleTable,
    /// Threaded-comment person id → display name.
    pub persons: std::collections::HashMap<String, String>,
    /// The object ids given so far (charts, pictures, shapes and their groups, diagrams, tables):
    /// unique in the workbook.
    pub used_ids: std::collections::HashSet<u32>,
    /// The highest of them.
    pub max_id: u32,
    /// Custom number formats from the styles part, by id.
    pub num_fmts: std::collections::HashMap<u32, String>,
    /// Value metadata blocks, indexed by the worksheet's one-based `vm` attribute.
    pub cell_pictures: Vec<Option<Arc<CellPicture>>>,
    /// Pixels per character of column width (the workbook's character unit).
    pub char_px: f64,
    /// The height of a row of the default font, in px: what rows without a height of their own
    /// are, unless the sheet sets its default row height (`customHeight`).
    pub auto_row_px: f32,
    /// What is left for the links of the sheets to come ([`crate::sheet_read::LINK_ROOM`]).
    pub link_room: usize,
    /// What the file calls its parts, and what the numbers in its cells mean.
    pub(crate) names: Names,
    /// The parts of the sheet being read, which has its id when all are.
    pub(crate) found: Vec<(OfSheet, String)>,
    /// The cells of the sheet being read whose formulas have the mark of a dynamic array.
    pub(crate) dynamic: std::collections::HashSet<kition_sheet_core::CellRef>,
}

/// Phonetic guides over a text have no place in the model.
pub const PHONETIC: &str = "the phonetic guides (furigana) over some texts are not kept in the file";

impl Ctx<'_> {
    pub fn warn(&mut self, m: impl Into<String>) {
        self.report.warn(m);
    }
    /// The same of one of `several` things ([`ReadReport::skipped`]).
    pub fn skipped(&mut self, m: impl Into<String>, several: Several, which: impl Into<String>) {
        self.report.skipped(m, several, which);
    }
    /// A warning by which nothing that matters is lost ([`ReadReport::notes`]).
    pub fn note(&mut self, m: impl Into<String>) {
        self.report.note(m);
    }
    /// A fresh id for a chart, picture, shape or table.
    pub fn next_object_id(&mut self) -> u32 {
        self.object_id(None)
    }
    /// An id for a drawing object: the file's own (`cNvPr id`, `own`) when it is one (from 1) no
    /// object of the workbook has yet, so the object keeps it; else a fresh one. Files number each
    /// drawing part's objects on their own, so ids repeat across sheets: the later holder gets a
    /// new id, which a save writes.
    pub fn object_id(&mut self, own: Option<u32>) -> u32 {
        if let Some(own) = own.filter(|id| *id >= 1)
            && self.used_ids.insert(own)
        {
            self.max_id = self.max_id.max(own);
            return own;
        }
        loop {
            self.max_id = self.max_id.saturating_add(1);
            if self.used_ids.insert(self.max_id) || self.max_id == u32::MAX {
                return self.max_id;
            }
        }
    }
    pub fn style(&self, xf: Option<u32>) -> StyleId {
        xf.and_then(|i| self.xf_map.get(i as usize).copied()).unwrap_or_default()
    }
    /// Reads and parses an optional part: problems other than size limits become warnings.
    pub fn optional_xml(&mut self, part: &str) -> Result<Option<El>, IoError> {
        let read = self.pkg.read_xml(part);
        if matches!(read, Ok(None)) {
            self.warn(format!("missing part {part}"));
        }
        self.optional(part, read)
    }
    /// An optional part's bytes, likewise; one the package does not have is `None`.
    pub fn optional_part(&mut self, part: &str) -> Result<Option<Vec<u8>>, IoError> {
        let read = self.pkg.read(part);
        self.optional(part, read)
    }
    /// The relationships of a part, likewise: none when they cannot be read.
    pub fn optional_rels(&mut self, part: &str) -> Result<Vec<Rel>, IoError> {
        let read = self.pkg.rels(part).map(Some);
        Ok(self.optional(&format!("the relationships of {part}"), read)?.unwrap_or_default())
    }
    fn optional<T>(&mut self, what: &str, read: Result<Option<T>, IoError>) -> Result<Option<T>, IoError> {
        match read {
            Err(IoError::TooLarge(m)) => Err(IoError::TooLarge(m)),
            Err(e) => {
                self.warn(format!("skipped {what}: {e}"));
                Ok(None)
            }
            read => read,
        }
    }
}

pub fn find_rel<'r>(rels: &'r [Rel], kind: &str) -> Option<&'r Rel> {
    rels.iter().find(|r| r.kind == kind)
}

pub fn read_xlsx(bytes: &[u8]) -> Result<(Workbook, ReadReport, Names), IoError> {
    let pkg = Package::open(bytes)?;
    let names = Names::of_parts(pkg.part_names());
    let mut cx = Ctx {
        pkg,
        report: ReadReport::default(),
        sst: vec![],
        xf_map: vec![],
        dxfs: vec![],
        palette: crate::tables::INDEXED.to_vec(),
        date_system: DateSystem::D1900,
        styles: StyleTable::default(),
        persons: Default::default(),
        used_ids: Default::default(),
        max_id: 0,
        num_fmts: Default::default(),
        cell_pictures: vec![],
        char_px: kition_sheet_model::units::char_width_px(kition_sheet_model::DEFAULT_FONT, kition_sheet_model::DEFAULT_FONT_SIZE),
        auto_row_px: crate::FILE_DEFAULT_ROW_PX,
        link_room: crate::sheet_read::LINK_ROOM,
        names,
        found: vec![],
        dynamic: Default::default(),
    };
    let root_rels = cx.optional_rels("")?;
    let wb_part = find_rel(&root_rels, "officeDocument").map(|r| r.target.clone()).unwrap_or_else(|| "xl/workbook.xml".into());
    let wb_xml = match cx.pkg.read_xml(&wb_part)? {
        Some(x) => x,
        None => {
            if cx.pkg.has("xl/workbook.xml") && wb_part != "xl/workbook.xml" {
                cx.pkg.read_xml("xl/workbook.xml")?.ok_or_else(|| IoError::Format("no workbook part".into()))?
            } else if cx.pkg.has("content.xml") {
                return Err(IoError::Format("this is an OpenDocument file, not XLSX".into()));
            } else {
                return Err(IoError::Format("no workbook part".into()));
            }
        }
    };
    if wb_xml.name != "workbook" {
        return Err(IoError::Format(format!("unexpected root element <{}> in workbook part", wb_xml.name)));
    }
    let wb_rels = cx.pkg.rels(&wb_part)?;
    cx.names.main = crate::kept::ContentTypes::read(&mut cx.pkg).of(&wb_part);
    cx.names.set(Role::Workbook, &wb_part);
    for (kind, role) in [
        ("styles", Role::Styles),
        ("theme", Role::Theme),
        ("sharedStrings", Role::Strings),
        ("person", Role::Persons),
        ("sheetMetadata", Role::Metadata),
        ("FeaturePropertyBag", Role::Bags),
    ] {
        if let Some(rel) = find_rel(&wb_rels, kind).filter(|rel| !rel.external && cx.pkg.has(&rel.target)) {
            cx.names.set(role, &rel.target);
        }
    }
    for (kind, role) in [("core-properties", Role::Core), ("extended-properties", Role::App), ("custom-properties", Role::Custom)] {
        if let Some(rel) = find_rel(&root_rels, kind).filter(|rel| !rel.external && cx.pkg.has(&rel.target)) {
            cx.names.set(role, &rel.target);
        }
    }
    cx.cell_pictures = match crate::richdata::read(&mut cx, &wb_rels) {
        Ok(pictures) => pictures,
        Err(error) => {
            cx.warn(format!("cell-picture data could not be read ({error}); scalar fallbacks were retained"));
            vec![]
        }
    };
    let mut wb = Workbook::new();
    wb.sheets.clear();
    // Extensions of the workbook part Kition does not read, kept as written.
    let raw = match cx.pkg.read(&wb_part)? {
        Some(raw) => Some(raw),
        None => cx.pkg.read("xl/workbook.xml")?,
    };
    wb.extensions.workbook = root_extensions(raw.as_deref(), "workbook");

    // Styles and theme.
    if let Some(r) = find_rel(&wb_rels, "styles").cloned() {
        if let Some(x) = cx.optional_xml(&r.target)? {
            let StylesIn { mut xfs, dxfs, palette, colors, named, named_info, num_fmts, table_styles, xf_complements, .. } = read_styles(&x);
            // Checkbox cells: cell formats whose complement leads to a Checkbox bag.
            if xf_complements.iter().any(Option::is_some)
                && let Some(r) = find_rel(&wb_rels, "FeaturePropertyBag").cloned()
                && let Some(bags) = cx.optional_xml(&r.target)?
            {
                mark_checkboxes(&mut xfs, &xf_complements, &bags);
            }
            wb.extensions.styles = root_extensions(cx.pkg.read(&r.target)?.as_deref(), "styleSheet");
            wb.table_styles = table_styles;
            wb.palette = colors;
            cx.num_fmts = num_fmts;
            cx.names.formats.clone_from(&xfs);
            cx.names.dxfs.clone_from(&dxfs);
            // The first cell format is the file's Normal style: the default for unstyled cells.
            cx.xf_map = xfs
                .into_iter()
                .enumerate()
                .map(|(i, s)| {
                    if i == 0 {
                        cx.styles.set_default(s);
                        StyleId::DEFAULT
                    } else {
                        cx.styles.intern(s)
                    }
                })
                .collect();
            cx.dxfs = dxfs;
            cx.palette = palette;
            wb.cell_styles = named;
            wb.cell_style_info = named_info;
        }
    } else {
        cx.note("no styles part");
    }
    if let Some(r) = find_rel(&wb_rels, "theme").cloned()
        && let Some(x) = cx.optional_xml(&r.target)?
    {
        wb.theme = crate::theme::read_theme(&x);
        // Kept only when it holds more than the model writes back.
        wb.theme.raw = crate::theme::keepable(cx.pkg.read(&r.target)?.as_deref()).filter(|raw| *raw != crate::theme::write_theme(&wb.theme));
    }
    // The character unit and the automatic row height come from the Normal style's font.
    {
        let font = &cx.styles.get(StyleId::DEFAULT).font;
        let face = kition_sheet_model::units::face_name(font, &wb.theme).to_owned();
        cx.char_px = kition_sheet_model::units::char_width_px(&face, font.size);
        cx.auto_row_px = (kition_sheet_model::units::default_row_height_pt(font.size) * kition_sheet_model::units::PX_PER_PT) as f32;
    }
    // Shared strings, streamed item by item.
    if let Some(r) = find_rel(&wb_rels, "sharedStrings").cloned() {
        match cx.pkg.read(&r.target)? {
            Some(b) => {
                let mut sst = Vec::new();
                let mut phonetic = false;
                let res = xml::parse_streaming(&b, &["si"], &mut |si| {
                    phonetic |= si.child("rPh").is_some();
                    sst.push(crate::rich::read_item(&si));
                    Ok(())
                });
                match res {
                    Ok(_) => cx.names.strings = Some(sst.clone()),
                    Err(e) => cx.warn(format!("shared strings are damaged ({e}); kept {} strings", sst.len())),
                }
                if phonetic {
                    cx.note(PHONETIC);
                }
                cx.sst = sst;
            }
            None => cx.warn(format!("missing part {}", r.target)),
        }
    }

    if let Some(r) = find_rel(&wb_rels, "person").cloned()
        && let Ok(Some(x)) = cx.pkg.read_xml(&r.target)
    {
        for p in x.kids("person") {
            if let (Some(id), Some(n)) = (p.attr("id"), p.attr("displayName")) {
                cx.persons.insert(id.to_string(), n.to_string());
            }
        }
        wb.persons = crate::threaded::read_persons(&x);
    }

    // Workbook properties.
    if let Some(p) = wb_xml.child("workbookPr")
        && p.flag("date1904", false)
    {
        cx.date_system = DateSystem::D1904;
    }
    wb.date_system = cx.date_system;
    if let Some(c) = wb_xml.child("calcPr") {
        wb.calc.mode = match c.attr("calcMode") {
            Some("manual") => CalcMode::Manual,
            Some("autoNoTable") => CalcMode::AutomaticExceptTables,
            _ => CalcMode::Automatic,
        };
        wb.calc.iterative = c.flag("iterate", false);
        if let Some(n) = c.attr_u32("iterateCount") {
            wb.calc.max_iterations = n.clamp(1, 32767);
        }
        if let Some(d) = c.attr_f64("iterateDelta") {
            wb.calc.max_change = d.abs();
        }
        wb.calc.precision_as_displayed = !c.flag("fullPrecision", true);
        wb.calc.full_calc_on_load = c.flag("fullCalcOnLoad", false);
    }
    if let Some(p) = wb_xml.child("workbookProtection") {
        wb.protected_structure = p.flag("lockStructure", false);
    }
    let active_tab = wb_xml.path(&["bookViews", "workbookView"]).and_then(|v| v.attr_u32("activeTab")).unwrap_or(0) as usize;

    // Sheets. `file_to_model[i]` maps the i-th <sheet> to a model sheet index.
    let mut file_to_model: Vec<Option<usize>> = vec![];
    // Each model sheet's worksheet part (for the identity part's fingerprints).
    let mut sheet_parts: Vec<Option<String>> = vec![];
    // The other parts of each.
    let mut found: Vec<Vec<(OfSheet, String)>> = vec![];
    let mut dynamic: Vec<std::collections::HashSet<kition_sheet_core::CellRef>> = vec![];
    let mut pivot_caches = crate::pivot::CachesIn::new(&wb_xml, &wb_rels);
    let sheet_els: Vec<El> = wb_xml.child("sheets").map(|s| s.kids("sheet").cloned().collect()).unwrap_or_default();
    for (i, se) in sheet_els.iter().enumerate() {
        let name = se.attr("name").unwrap_or("").to_string();
        let rel = se.attr("id").and_then(|id| wb_rels.iter().find(|r| r.id == id)).cloned();
        let Some(rel) = rel else {
            cx.warn(format!("sheet \"{name}\" has no part; skipped"));
            file_to_model.push(None);
            continue;
        };
        if rel.kind != "worksheet" {
            cx.note(format!("sheet \"{name}\" is a {}: Sheet does not show it and keeps it in the file as it is", rel.kind));
            file_to_model.push(None);
            continue;
        }
        let name = unique_name(&wb, &name, i);
        cx.report.sheet = se.attr_u32("sheetId").unwrap_or(0);
        // A sheet that is there and cannot be read fails the open: shown empty, it would be saved
        // empty.
        let mut sheet = if cx.pkg.has(&rel.target) {
            crate::sheet_read::read_sheet(&mut cx, &rel.target, &name).map_err(|e| match e {
                IoError::TooLarge(m) => IoError::TooLarge(m),
                e => IoError::Format(format!("sheet \"{name}\" cannot be read: {e}")),
            })?
        } else {
            cx.warn(format!("sheet \"{name}\" is empty: its part {} is missing", rel.target));
            Sheet::new(name.clone())
        };
        match crate::pivot::read_pivots(&mut cx, &mut pivot_caches, &rel.target, &name) {
            Ok(p) => sheet.pivots = p,
            Err(IoError::TooLarge(m)) => return Err(IoError::TooLarge(m)),
            Err(e) => cx.warn(format!("Pivot tables on sheet \"{name}\" could not be read: {e}")),
        }
        // The sheet's own id; one that repeats another's is numbered afresh below.
        sheet.sheet_id = se.attr_u32("sheetId").unwrap_or(0);
        sheet.visibility = match se.attr("state") {
            Some("hidden") => Visibility::Hidden,
            Some("veryHidden") => Visibility::VeryHidden,
            _ => Visibility::Visible,
        };
        found.push(std::mem::take(&mut cx.found));
        dynamic.push(std::mem::take(&mut cx.dynamic));
        file_to_model.push(Some(wb.sheets.len()));
        sheet_parts.push(Some(rel.target.clone()));
        wb.sheets.push(Arc::new(sheet));
    }
    cx.report.sheet = 0;
    if wb.sheets.is_empty() {
        cx.note("the workbook has no worksheets; added an empty sheet");
        wb.sheets.push(Arc::new(Sheet::new("Sheet1")));
    }
    wb.number_sheets();
    for ((sheet, part), found) in wb.sheets.iter().zip(&sheet_parts).zip(found) {
        if let Some(part) = part.as_deref().filter(|part| cx.pkg.has(part)) {
            cx.names.set(Role::Sheet(sheet.sheet_id), part);
        }
        for (role, part) in found {
            cx.names.set(role.role(sheet.sheet_id), &part);
        }
    }
    cx.names.set_caches(pivot_caches.all());
    wb.active_sheet = file_to_model.get(active_tab).copied().flatten().unwrap_or(0);
    wb.view = wb_xml.path(&["bookViews", "workbookView"]).and_then(|v| read_workbook_view(v, &file_to_model));
    wb.file_version = wb_xml.child("fileVersion").and_then(read_file_version);

    // Defined names. Chartex parts refer to their data through hidden `_xlchart.*` names.
    let mut chart_names: Vec<(String, String)> = vec![];
    let mut as_named: Vec<(String, String)> = vec![];
    if let Some(dn) = wb_xml.child("definedNames") {
        for d in dn.kids("definedName") {
            let Some(name) = d.attr("name") else { continue };
            let scope = match d.attr_u32("localSheetId") {
                Some(i) => match file_to_model.get(i as usize).copied().flatten() {
                    Some(m) => Some(m),
                    None => continue,
                },
                None => None,
            };
            let text = d.text.trim();
            let lname = name.to_ascii_lowercase();
            if lname == "_xlnm._filterdatabase" {
                continue;
            }
            if lname.starts_with("_xlchart.") {
                let formula = crate::fmla::from_file(text);
                as_named.push((name.to_owned(), formula.clone()));
                chart_names.push((lname, formula));
                continue;
            }
            if lname == "_xlnm.print_area" || lname == "_xlnm.print_titles" {
                if let Some(si) = scope {
                    set_printed(&mut wb, si, lname == "_xlnm.print_titles", &crate::fmla::from_file(text));
                }
                continue;
            }
            wb.names.push(DefinedName {
                name: name.to_string(),
                scope,
                formula: crate::fmla::from_file(text),
                comment: d.attr("comment").unwrap_or("").to_string(),
                hidden: d.flag("hidden", false),
            });
        }
    }

    cx.names.chart_names = ChartNames::of_file(as_named);
    if !chart_names.is_empty() {
        let resolve = |f: &mut String| {
            if let Some((_, r)) = chart_names.iter().find(|(n, _)| f.eq_ignore_ascii_case(n)) {
                *f = r.clone();
            }
        };
        for sheet in wb.sheets.iter_mut().filter(|s| !s.charts.is_empty()) {
            for ch in Arc::make_mut(sheet).charts.iter_mut() {
                for f in ch.series_refs_mut() {
                    resolve(f);
                }
            }
        }
    }

    // Document properties.
    if let Some(r) = find_rel(&root_rels, "core-properties").cloned()
        && let Ok(Some(x)) = cx.pkg.read_xml(&r.target)
    {
        let get = |n: &str| x.child(n).map(|e| e.text.trim().to_string()).unwrap_or_default();
        wb.props.title = get("title");
        wb.props.subject = get("subject");
        wb.props.author = get("creator");
        wb.props.keywords = get("keywords");
        wb.props.description = get("description");
        wb.props.category = get("category");
        wb.props.last_modified_by = get("lastModifiedBy");
        wb.props.created = get("created");
        wb.props.modified = get("modified");
    }
    // Custom document properties, verbatim (they name no other part).
    if let Some(r) = find_rel(&root_rels, "custom-properties").cloned()
        && let Ok(Some(b)) = cx.pkg.read_limited(&r.target, 1 << 20)
        && let Ok(text) = String::from_utf8(b)
        && text.contains("Properties")
    {
        wb.props.custom = custom_properties(&text);
        wb.custom_props_xml = Some(text);
    }
    if let Some(r) = find_rel(&root_rels, "extended-properties").cloned()
        && let Ok(Some(x)) = cx.pkg.read_xml(&r.target)
    {
        wb.props.company = x.child("Company").map(|e| e.text.trim().to_string()).unwrap_or_default();
    }

    // Calls of LAMBDA names are spelled like the names (the parser upper-cases them).
    wb.apply_name_call_case();
    crate::plain::read_all(&mut wb, &dynamic);
    wb.styles = std::mem::take(&mut cx.styles);
    let numbered = crate::names::objects(&wb);
    crate::identities::read(&mut wb, &mut cx, &sheet_parts, &wb_part);
    cx.names.renumbered(&numbered, &wb);
    crate::docid::read(&mut cx, &mut wb, &wb_rels)?;
    // Last: what the reader read decides what is kept as written.
    let book = crate::kept::Book { part: &wb_part, xml: &wb_xml, rels: &wb_rels, tabs: &file_to_model, sheet_parts: &sheet_parts };
    crate::kept::read(&mut cx, &mut wb, &root_rels, &book)?;
    cx.names.pictures = std::mem::take(&mut cx.cell_pictures);
    Ok((wb, cx.report, cx.names))
}

/// The cell formats that lead to a Checkbox bag in `bags` are checkboxes.
fn mark_checkboxes(xfs: &mut [Style], complements: &[Option<u32>], bags: &El) {
    let boxes = crate::styles::checkbox_complements(bags);
    for (s, i) in xfs.iter_mut().zip(complements) {
        s.checkbox = i.is_some_and(|i| boxes.contains(&i));
    }
}

/// The cell formats and the differential formats of the styles part `styles`, in a file with the
/// feature property bags `bags`.
pub(crate) fn formats_of(styles: &[u8], bags: Option<&[u8]>) -> (Vec<Style>, Vec<Style>) {
    let mut read = read_styles(&xml::parse(styles).unwrap_or_default());
    if let Some(bags) = bags.and_then(|bags| xml::parse(bags).ok()) {
        mark_checkboxes(&mut read.xfs, &read.xf_complements, &bags);
    }
    (read.xfs, read.dxfs)
}

pub(crate) fn unique_name(wb: &Workbook, name: &str, i: usize) -> String {
    let mut base: String = name.chars().filter(|c| !matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']')).take(31).collect();
    if base.trim().is_empty() {
        base = format!("Sheet{}", i + 1);
    }
    if wb.sheet_index(&base).is_none() {
        return base;
    }
    (2..).map(|n| format!("{} ({n})", base.chars().take(25).collect::<String>())).find(|n| wb.sheet_index(n).is_none()).unwrap_or(base)
}

/// Strips a sheet qualifier (`'My Sheet'!$A$1` → `$A$1`).
fn strip_sheet(s: &str) -> &str {
    match s.rfind('!') {
        Some(i) => s.get(i + 1..).unwrap_or(""),
        None => s,
    }
}

/// The references of a list (`'Q1, Q2'!$A$1:$B$9,'Q1, Q2'!$D$1:$E$9`): a comma may be in a sheet's
/// name. An .xls has parentheses round each two of them.
fn references(text: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    let each = text.split(move |c| {
        quoted ^= c == '\'';
        c == ',' && !quoted
    });
    each.map(|one| one.trim().trim_matches(|c| c == '(' || c == ')'))
}

/// What the sheet `si` prints, or repeats on every page (`titles`), as the text of its hidden name says:
/// blocks, or a formula that gives them.
pub(crate) fn set_printed(wb: &mut Workbook, si: usize, titles: bool, text: &str) {
    if let Some(formula) = printed_by_formula(text) {
        let name = if titles { DefinedName::PRINT_TITLES } else { DefinedName::PRINT_AREA };
        wb.names.push(DefinedName { name: name.into(), scope: Some(si), formula, comment: String::new(), hidden: true });
    } else if let Some(sheet) = wb.sheet_mut(si) {
        if titles {
            (sheet.print.title_rows, sheet.print.title_cols) = parse_print_titles(text);
        } else {
            sheet.print.set_print_areas(parse_print_areas(text));
        }
    }
}

/// The formula of a print area or of repeated lines that are given by one, and not by their blocks:
/// `OFFSET(…)`, a name. One beside other blocks is in parentheses with them, as a formula has several.
pub(crate) fn printed_by_formula(text: &str) -> Option<String> {
    let mut finds = false;
    let all = format!("({text})");
    kition_sheet_formula::parse(&all).ok()?.walk(&mut |one| finds |= matches!(one, Expr::Call(..) | Expr::Name(_) | Expr::Struct(_)));
    finds.then(|| if kition_sheet_formula::parse(text).is_ok() { text.to_owned() } else { crate::fmla::from_file(&all) })
}

/// The formula `text` of [`printed_by_formula`] as a file has it: its blocks without parentheses.
pub(crate) fn printed_in_file(text: &str) -> &str {
    let several = matches!(kition_sheet_formula::parse(text), Ok(Expr::Paren(all)) if matches!(*all, Expr::Binary(BinOp::Union, ..)));
    let blocks = text.trim().strip_prefix('(').and_then(|text| text.strip_suffix(')'));
    blocks.filter(|_| several).unwrap_or(text)
}

/// The blocks of a print area.
pub fn parse_print_areas(text: &str) -> Vec<RangeRef> {
    references(text).take(10_000).filter_map(|block| RangeRef::parse(&strip_sheet(block).replace('$', ""))).collect()
}

pub fn parse_print_titles(text: &str) -> (Option<(u32, u32)>, Option<(u32, u32)>) {
    let mut rows = None;
    let mut cols = None;
    for part in references(text) {
        let p = strip_sheet(part).replace('$', "");
        let Some((a, b)) = p.split_once(':') else { continue };
        if let (Ok(r0), Ok(r1)) = (a.parse::<u32>(), b.parse::<u32>()) {
            if r0 >= 1 && r1 >= r0 && r1 <= kition_sheet_core::MAX_ROWS {
                rows = Some((r0 - 1, r1 - 1));
            }
        } else if let (Some(c0), Some(c1)) = (kition_sheet_core::letters_to_col(a), kition_sheet_core::letters_to_col(b))
            && c1 >= c0
        {
            cols = Some((c0, c1));
        }
    }
    (rows, cols)
}

/// The workbook window apart from its active tab; `None` when it names nothing else. The first
/// tab shown is mapped to the model's sheets (the first sheet read at or after it).
fn read_workbook_view(v: &El, file_to_model: &[Option<usize>]) -> Option<WorkbookView> {
    let first_sheet = v.attr_u32("firstSheet").and_then(|i| file_to_model.iter().skip(i as usize).find_map(|m| *m)).map(|i| i as u32);
    let view = WorkbookView {
        x: v.attr_i64("xWindow").and_then(|n| i32::try_from(n).ok()),
        y: v.attr_i64("yWindow").and_then(|n| i32::try_from(n).ok()),
        width: v.attr_u32("windowWidth"),
        height: v.attr_u32("windowHeight"),
        tab_ratio: v.attr_u32("tabRatio").map(|n| n.min(1000)),
        first_sheet,
        visibility: v.attr("visibility").filter(|s| matches!(*s, "visible" | "hidden" | "veryHidden")).map(str::to_owned),
        minimized: v.attr_bool("minimized"),
        show_horizontal_scroll: v.attr_bool("showHorizontalScroll"),
        show_vertical_scroll: v.attr_bool("showVerticalScroll"),
        show_sheet_tabs: v.attr_bool("showSheetTabs"),
        auto_filter_date_grouping: v.attr_bool("autoFilterDateGrouping"),
    };
    (view != WorkbookView::default()).then_some(view)
}

/// `fileVersion` as written; `None` when it holds nothing.
fn read_file_version(v: &El) -> Option<FileVersion> {
    let text = |k: &str| v.attr(k).unwrap_or_default().to_owned();
    let version = FileVersion {
        app_name: text("appName"),
        last_edited: text("lastEdited"),
        lowest_edited: text("lowestEdited"),
        rup_build: text("rupBuild"),
        code_name: text("codeName"),
    };
    (version != FileVersion::default()).then_some(version)
}

/// The `ext` items of a part's root extension list (`extLst` directly below `root`).
fn root_extensions(raw: Option<&[u8]>, root: &str) -> Vec<String> {
    let Some(raw) = raw else { return vec![] };
    crate::xml::extension_lists(raw)
        .into_iter()
        .filter(|l| l.path.len() == 1 && l.path.first().is_some_and(|n| n == root))
        .flat_map(|l| l.exts)
        .collect()
}

/// The custom document properties of a `docProps/custom.xml` part, by name: text, numbers,
/// booleans and dates (`vt:filetime`); a value of another type is left out (the part itself is
/// kept and written back while these still say what it says).
pub(crate) fn custom_properties(xml: &str) -> std::collections::BTreeMap<String, kition_sheet_model::PropValue> {
    use kition_sheet_model::PropValue;
    let mut out = std::collections::BTreeMap::new();
    let Ok(root) = xml::parse(xml.as_bytes()) else { return out };
    for p in root.kids("property") {
        let (Some(name), Some(v)) = (p.attr("name"), p.children.first()) else { continue };
        let text = v.text.trim();
        let value = match v.name.as_str() {
            "lpwstr" | "lpstr" | "bstr" => PropValue::Text(v.text.clone()),
            "i1" | "i2" | "i4" | "i8" | "int" | "ui1" | "ui2" | "ui4" | "ui8" | "uint" | "r4" | "r8" | "decimal" => match text.parse::<f64>() {
                Ok(n) if n.is_finite() => PropValue::Number(n),
                _ => continue,
            },
            "bool" => PropValue::Bool(matches!(text, "true" | "1")),
            "filetime" | "date" => PropValue::Date(text.to_owned()),
            _ => continue,
        };
        out.insert(name.to_owned(), value);
    }
    out
}
