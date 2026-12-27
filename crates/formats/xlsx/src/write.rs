//! Writing a workbook as an XLSX package.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::sync::Arc;

use kition_sheet_core::RangeRef;
use kition_sheet_formula::quote_sheet;
use kition_sheet_model::{CalcMode, PrintSettings, Style, StyleId, Visibility, Workbook};

use crate::IoError;
use crate::names::{ChartNames, Role};
use crate::numbers::Strings;
use crate::over::Over;
use crate::package::{ZipOut, relative};
use crate::xml::{esc, esc_attr};

pub const NS_MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
pub const NS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

pub const CT_WORKSHEET: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
pub const CT_DRAWING: &str = "application/vnd.openxmlformats-officedocument.drawing+xml";
pub const CT_CHART: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
pub const CT_TABLE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml";
pub const CT_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml";

/// A part's relationships.
#[derive(Default)]
pub struct Rels {
    items: Vec<(String, String, String, bool)>,
    /// The ids of `items`.
    given: std::collections::HashSet<String>,
    /// Ids kept relationships will take ([`crate::kept`]): new ids avoid them.
    reserved: std::collections::HashSet<String>,
}

impl Rels {
    /// Keeps `ids` for kept relationships added later ([`Rels::add_kept`]).
    pub fn reserve<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        self.reserved.extend(ids.into_iter().map(str::to_owned));
    }

    /// A new id: `rId<n>` after the relationships so far, one no other takes or is kept for.
    fn fresh(&self) -> String {
        let mut n = self.items.len() + 1;
        loop {
            let id = format!("rId{n}");
            if !self.reserved.contains(&id) && !self.given.contains(&id) {
                return id;
            }
            n += 1;
        }
    }

    fn push(&mut self, id: &str, ty: &str, target: &str, external: bool) {
        self.given.insert(id.to_owned());
        self.items.push((id.to_owned(), ty.to_owned(), target.to_owned(), external));
    }

    /// Adds a kept relationship under its own id (see [`crate::kept`]).
    pub fn add_kept(&mut self, id: &str, ty: &str, target: &str, external: bool) {
        if !self.given.contains(id) {
            self.push(id, ty, target, external);
        }
    }

    /// Adds a relationship of type `kind` (last segment, e.g. `worksheet`); returns its id.
    pub fn add(&mut self, kind: &str, target: &str) -> String {
        let id = self.fresh();
        let ty = match kind {
            "core-properties" => "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties".to_string(),
            k => format!("{NS_REL}/{k}"),
        };
        self.push(&id, &ty, target, false);
        id
    }
    pub fn add_external(&mut self, kind: &str, target: &str) -> String {
        let id = self.fresh();
        self.push(&id, &format!("{NS_REL}/{kind}"), target, true);
        id
    }
    /// Adds an extension relationship with its complete namespace URI.
    pub fn add_uri(&mut self, ty: &str, target: &str) -> String {
        let id = self.fresh();
        self.push(&id, ty, target, false);
        id
    }
    /// Adds a relationship with a given id (a copied part's own, which its markup names).
    pub fn add_as(&mut self, id: &str, ty: &str, target: &str) {
        self.push(id, ty, target, false);
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn xml(&self) -> String {
        let mut s = format!("{XML_DECL}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (id, ty, target, ext) in &self.items {
            let _ = write!(
                s,
                "<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"{}/>",
                esc_attr(id),
                esc_attr(ty),
                esc_attr(target),
                if *ext { " TargetMode=\"External\"" } else { "" }
            );
        }
        s.push_str("</Relationships>");
        s
    }
}

/// Package being assembled.
#[derive(Default)]
pub struct Out {
    pub(crate) parts: Vec<(String, Vec<u8>)>,
    pub(crate) overrides: Vec<(String, String)>,
    pub(crate) defaults: BTreeMap<String, String>,
    /// What each part is to the workbook, by the name it has here.
    pub(crate) roles: HashMap<String, Role>,
    /// The parts of the file that go in as they are: the name each has here, and the file's.
    pub(crate) copies: Vec<(String, String)>,
    pub(crate) dxfs: Vec<Style>,
    pub(crate) strings: Strings,
    pub images: u32,
    pub charts: u32,
    /// The hidden names (`_xlchart.v1.N`) through which chartex parts name their data.
    pub(crate) chart_names: ChartNames,
    pub drawings: u32,
    /// Smart graphics written so far.
    pub diagrams: u32,
    pub tables: u32,
    pub comments: u32,
    /// Form controls' properties parts written so far.
    pub ctrl_props: u32,
    pub(crate) table_id: u32,
    pub dynamic_arrays: bool,
    pub needs_calc: bool,
    pub cell_pictures: crate::richdata::PicturesOut,
    /// For a package written over a file: what that says.
    pub(crate) over: Option<Over>,
}

impl Out {
    /// The bytes of a part written so far.
    pub(crate) fn part_bytes(&self, name: &str) -> Option<&[u8]> {
        self.parts.iter().find(|(n, _)| n == name).map(|(_, data)| data.as_slice())
    }
    /// The names of the parts written so far.
    pub(crate) fn part_names(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().map(|(n, _)| n.as_str())
    }
    pub fn part(&mut self, name: &str, content_type: Option<&str>, data: Vec<u8>) {
        if let Some(ct) = content_type {
            self.overrides.push((format!("/{name}"), ct.to_string()));
        }
        self.parts.push((name.to_string(), data));
    }
    /// The part called `name` is `role`.
    pub(crate) fn is(&mut self, name: &str, role: Role) {
        self.roles.insert(name.to_owned(), role);
    }
    /// A part of the file as it is, with what it leads to; its name here.
    pub(crate) fn copy(&mut self, part: &str) -> String {
        let name = format!("xl/copy{}.part", self.copies.len() + 1);
        self.copies.push((name.clone(), part.to_owned()));
        name
    }
    pub fn default_type(&mut self, ext: &str, ct: &str) {
        self.defaults.entry(ext.to_string()).or_insert_with(|| ct.to_string());
    }

    /// The number of the cell format of the style `id`: its own, or that of the file's formats.
    pub(crate) fn xf(&mut self, wb: &Workbook, id: StyleId) -> u32 {
        match self.over.as_mut().and_then(|over| over.xf(wb, id)) {
            Some(xf) => xf,
            None if id.0 < wb.styles.len() as u32 => id.0,
            None => 0,
        }
    }
    /// The number of the differential format `style`.
    pub(crate) fn dxf(&mut self, style: &Style) -> u32 {
        match self.over.as_mut().and_then(|over| over.formats.as_mut()) {
            Some(formats) => formats.differential(style),
            None => crate::styles::dxf_id(&mut self.dxfs, style),
        }
    }
    /// The number of the table `id` of the workbook.
    pub(crate) fn table_number(&mut self, id: u32) -> u32 {
        self.table_id += 1;
        self.over.as_mut().map_or(self.table_id, |over| over.number(&Role::Table(id)))
    }
    /// The number the ids of the notes of the sheet `sheet` are made from, `n` where no file has them.
    pub(crate) fn notes_number(&mut self, sheet: u32, threaded: bool, n: u32) -> u32 {
        self.over.as_mut().map_or(n, |over| over.notes_number(sheet, threaded))
    }
    /// The value metadata of the picture in a cell.
    pub(crate) fn picture_number(&mut self, picture: &Arc<kition_sheet_model::CellPicture>) -> u32 {
        let own = self.over.as_ref().and_then(|over| over.metadata.as_ref()).and_then(|file| file.picture(picture));
        own.unwrap_or_else(|| self.cell_pictures.index(picture))
    }
    /// The cell metadata of a formula whose results spill.
    pub(crate) fn dynamic_number(&mut self) -> u32 {
        if let Some(own) = self.over.as_ref().and_then(|over| over.metadata.as_ref()).and_then(|file| file.dynamic) {
            return own;
        }
        self.dynamic_arrays = true;
        1
    }
}

/// `$A$1:$D$20` (or `$1:$3` / `$A:$C`).
pub fn abs_range(r: &RangeRef) -> String {
    let c = |col: u32| kition_sheet_core::col_to_letters(col);
    if r.is_full_rows() && !r.is_full_cols() {
        return format!("${}:${}", r.start.row + 1, r.end.row + 1);
    }
    if r.is_full_cols() && !r.is_full_rows() {
        return format!("${}:${}", c(r.start.col), c(r.end.col));
    }
    if r.is_single() {
        return format!("${}${}", c(r.start.col), r.start.row + 1);
    }
    format!("${}${}:${}${}", c(r.start.col), r.start.row + 1, c(r.end.col), r.end.row + 1)
}

pub fn write_xlsx(wb: &Workbook) -> Result<Vec<u8>, IoError> {
    write_package(wb, "xlsx")
}

/// The workbook as a macro-enabled workbook (`.xlsm`): with its VBA project, when it keeps one.
pub fn write_xlsm(wb: &Workbook) -> Result<Vec<u8>, IoError> {
    write_package(wb, "xlsm")
}

/// The workbook as an Excel template (`.xltx`): the same package with the template's main part.
pub fn write_xltx(wb: &Workbook) -> Result<Vec<u8>, IoError> {
    write_package(wb, "xltx")
}

/// The content type of the workbook part of a file in `format`, and whether that holds macros.
pub(crate) fn main_type(format: &str) -> (&'static str, bool) {
    match format {
        "xlsm" => ("application/vnd.ms-excel.sheet.macroEnabled.main+xml", true),
        "xltm" => ("application/vnd.ms-excel.template.macroEnabled.main+xml", true),
        "xltx" => ("application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml", false),
        _ => ("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml", false),
    }
}

pub(crate) fn write_package(wb: &Workbook, format: &str) -> Result<Vec<u8>, IoError> {
    let (main, macros) = main_type(format);
    packed(write_parts(wb, main, macros, Out::default())?)
}

/// The parts of the package `wb` is, with the workbook part of the content type `main`. `macros`:
/// the VBA project and the macro sheets the workbook keeps go into it (an `.xlsm`); otherwise they
/// and what only they lead to are left out.
pub(crate) fn write_parts(wb: &Workbook, main: &str, macros: bool, mut out: Out) -> Result<Out, IoError> {
    crate::converted::workbook();
    if wb.sheets.is_empty() {
        return Err(IoError::Format("a workbook needs at least one sheet".into()));
    }
    out.default_type("rels", "application/vnd.openxmlformats-package.relationships+xml");
    out.default_type("xml", "application/xml");

    let here = crate::kept::with_the_parts_here(wb);
    let wb = here.as_ref();
    // Which sheet is active (must be visible), and at least one visible sheet.
    let skip = if macros { Default::default() } else { crate::kept::macro_parts(&wb.kept) };
    // The worksheets among the tabs kept as the file had them (chart, dialog and macro sheets).
    let tabs = crate::kept::Tabs::new(wb, &skip);
    let any_visible = tabs.first_shown.is_some() || wb.sheets.iter().any(|s| s.visibility == Visibility::Visible);
    let active = if wb.sheets.get(wb.active_sheet).is_some_and(|s| s.visibility == Visibility::Visible) {
        Some(wb.active_sheet)
    } else {
        // None: only a kept tab is shown.
        wb.sheets.iter().position(|s| s.visibility == Visibility::Visible).or((!any_visible).then_some(0))
    };
    let active_tab = active.map(|i| tabs.place(i)).or(tabs.first_shown).unwrap_or(0);

    let mut wb_rels = Rels::default();
    wb_rels.reserve(wb.kept.workbook.iter().map(|r| r.id.as_str()));
    // Each sheet's relationships, written once the kept parts have their places.
    let mut sheet_rels = Vec::with_capacity(wb.sheets.len());
    let mut sheet_parts = Vec::with_capacity(wb.sheets.len());
    let mut pivots = crate::pivot::PivotWriter::default();
    let mut sheets_xml = Vec::with_capacity(wb.sheets.len());
    // Each sheet's own id (`Sheet::sheet_id`), so it survives the file.
    let sheet_ids = wb.numbered_sheet_ids();
    for (i, sheet) in wb.sheets.iter().enumerate() {
        let id = sheet_ids.get(i).copied().unwrap_or(1);
        let (xml, mut rels) = crate::sheet_write::write_sheet(wb, i, id, active == Some(i), &mut out)?;
        pivots.add_sheet(wb, i, &mut out, &mut rels);
        let name = format!("xl/worksheets/sheet{}.xml", i + 1);
        out.part(&name, Some(CT_WORKSHEET), xml.into_bytes());
        out.is(&name, Role::Sheet(id));
        sheet_parts.push(name);
        sheet_rels.push(rels);
        let rid = wb_rels.add("worksheet", &format!("worksheets/sheet{}.xml", i + 1));
        let state = match sheet.visibility {
            Visibility::Visible => "",
            _ if !any_visible && active == Some(i) => "",
            Visibility::Hidden => " state=\"hidden\"",
            Visibility::VeryHidden => " state=\"veryHidden\"",
        };
        let name: String = sheet.name.chars().take(31).collect();
        sheets_xml.push(format!("<sheet name=\"{}\" sheetId=\"{id}\"{state} r:id=\"{rid}\"/>", esc_attr(&name)));
    }
    // Asked once the sheets are written: what they have otherwise is known then ([`crate::converted`]).
    if wb.sheets.iter().any(|sheet| sheet.cell_pictures.keys().any(|c| sheet.cell(*c).is_some_and(|cell| cell.formula.is_some()))) {
        return Err(IoError::Format("a static cell picture cannot also contain a formula".into()));
    }

    // Defined names, then print areas and titles.
    let mut names = String::new();
    let mut seen = std::collections::HashSet::new();
    for n in &wb.names {
        if n.name.is_empty() || !seen.insert((n.name.to_ascii_lowercase(), n.scope)) {
            continue;
        }
        if let Some(sc) = n.scope
            && sc >= wb.sheets.len()
        {
            continue;
        }
        let print_area = n.scope.is_some_and(|sheet| n.is_print_area(sheet));
        let printed = print_area || n.scope.is_some_and(|sheet| n.is_print_titles(sheet));
        // What the sheet itself says of it is written below.
        let own = |print: &PrintSettings| if print_area { print.print_area.is_some() } else { print.title_rows.or(print.title_cols).is_some() };
        if printed && n.scope.and_then(|sheet| wb.sheet(sheet)).is_some_and(|sheet| own(&sheet.print)) {
            continue;
        }
        let _ = write!(names, "<definedName name=\"{}\"", esc_attr(&n.name));
        if let Some(sc) = n.scope {
            let _ = write!(names, " localSheetId=\"{}\"", tabs.place(sc));
        }
        if n.hidden && !printed {
            names.push_str(" hidden=\"1\"");
        }
        if !n.comment.is_empty() {
            let _ = write!(names, " comment=\"{}\"", esc_attr(&n.comment));
        }
        let of = |name: &str| wb.name_kind(name, n.scope.unwrap_or(usize::MAX));
        let formula = crate::fmla::text_to_file(&n.formula, &of);
        let _ = write!(names, ">{}</definedName>", esc(if printed { crate::read::printed_in_file(&formula) } else { &formula }));
    }
    for (name, f) in out.chart_names.defined() {
        let _ = write!(
            names,
            "<definedName name=\"{}\" hidden=\"1\">{}</definedName>",
            esc_attr(name),
            esc(&crate::fmla::text_to_file(f, &kition_sheet_formula::given::unknown))
        );
    }
    for (i, sheet) in wb.sheets.iter().enumerate() {
        let q = quote_sheet(&sheet.name);
        let i = tabs.place(i);
        // The sheet's filter range, named (hidden) beside the `autoFilter`.
        if let Some(af) = &sheet.autofilter {
            let _ = write!(
                names,
                "<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"{i}\" hidden=\"1\">{}!{}</definedName>",
                esc(&q),
                abs_range(&af.range)
            );
        }
        let areas: Vec<String> = sheet.print.print_areas().iter().map(|area| format!("{q}!{}", abs_range(area))).collect();
        if !areas.is_empty() {
            let _ = write!(names, "<definedName name=\"_xlnm.Print_Area\" localSheetId=\"{i}\">{}</definedName>", esc(&areas.join(",")));
        }
        let mut titles = vec![];
        if let Some((c0, c1)) = sheet.print.title_cols {
            titles.push(format!("{q}!{}", abs_range(&RangeRef::cols(c0.min(c1), c0.max(c1)))));
        }
        if let Some((r0, r1)) = sheet.print.title_rows {
            titles.push(format!("{q}!{}", abs_range(&RangeRef::rows(r0.min(r1), r0.max(r1)))));
        }
        if !titles.is_empty() {
            let _ = write!(names, "<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{i}\">{}</definedName>", esc(&titles.join(",")));
        }
    }

    names.push_str(&tabs.names);

    let mut w = format!("{XML_DECL}<workbook xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_REL}\">");
    if let Some(v) = &wb.file_version {
        w.push_str(&file_version_xml(v));
    }
    w.push_str("<workbookPr");
    if let Some(code) = &wb.kept.code_name {
        let _ = write!(w, " codeName=\"{}\"", esc_attr(code));
    }
    w.push_str(if wb.date_system == kition_sheet_core::DateSystem::D1904 { " date1904=\"1\"/>" } else { "/>" });
    w.push_str(&crate::kept::workbook_protection(wb));
    let first_tab = wb.view.as_ref().and_then(|v| v.first_sheet).map(|f| f as usize).filter(|&f| f < wb.sheets.len()).map(|f| tabs.place(f));
    let _ =
        write!(w, "<bookViews>{}</bookViews><sheets>{}</sheets>", workbook_view_xml(wb.view.as_ref(), active_tab, first_tab), tabs.xml(&sheets_xml));
    // Links to other workbooks, kept as written (the relationships they name are kept).
    w.push_str(&crate::kept::Tabs::others(wb));
    if !names.is_empty() {
        let _ = write!(w, "<definedNames>{names}</definedNames>");
    }
    w.push_str("<calcPr calcId=\"191029\"");
    match wb.calc.mode {
        CalcMode::Automatic => {}
        CalcMode::Manual => w.push_str(" calcMode=\"manual\""),
        CalcMode::AutomaticExceptTables => w.push_str(" calcMode=\"autoNoTable\""),
    }
    if wb.calc.iterative {
        let _ = write!(w, " iterate=\"1\" iterateCount=\"{}\" iterateDelta=\"{}\"", wb.calc.max_iterations, crate::xml::num(wb.calc.max_change));
    }
    if wb.calc.precision_as_displayed {
        w.push_str(" fullPrecision=\"0\"");
    }
    if out.needs_calc || wb.calc.full_calc_on_load {
        w.push_str(" fullCalcOnLoad=\"1\"");
    }
    w.push_str("/>");
    // The caches of the file that no pivot table read has: one that was not read may.
    let others = out.over.as_ref().map(|over| over.names.other_caches.clone()).unwrap_or_default();
    let others: Vec<(u32, String)> = others.into_iter().map(|(number, part)| (number, relative("xl", &out.copy(&part)))).collect();
    w.push_str(&pivots.workbook_xml(&mut wb_rels, &others));
    if !wb.extensions.workbook.is_empty() {
        let _ = write!(w, "<extLst>{}</extLst>", wb.extensions.workbook.concat());
    }
    w.push_str("</workbook>");

    // Workbook-level parts.
    let codes = pivots.number_formats(wb);
    let (styles, fmt_ids) = match out.over.as_mut().and_then(|over| over.styles(wb, &codes)) {
        Some(styles) => styles,
        None => {
            let (styles, ids) = crate::styles::write_styles(wb, &out.dxfs, &codes);
            (styles.into_bytes(), ids)
        }
    };
    pivots.finish(wb, &mut out, &|code: &str| fmt_ids.get(code).copied().or_else(|| crate::tables::builtin_id(code)));
    out.part("xl/styles.xml", Some("application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"), styles);
    out.is("xl/styles.xml", Role::Styles);
    wb_rels.add("styles", "styles.xml");
    // What hangs on the workbook and goes on as the file has it.
    for (ty, part) in out.over.as_ref().map(|over| over.parts.clone()).unwrap_or_default() {
        let copy = out.copy(&part);
        wb_rels.add_uri(&ty, &relative("xl", &copy));
    }
    // Checkboxes (cell controls): the feature property bags their cell formats point at.
    if wb.styles.iter().any(|(_, st)| st.checkbox) && !out.over.as_ref().is_some_and(|over| over.bags) {
        let bags =
            format!("{XML_DECL}<FeaturePropertyBags xmlns=\"{}\">{}</FeaturePropertyBags>", crate::styles::NS_FPB, crate::styles::FPB_CHECKBOX);
        out.part("xl/featurePropertyBag/featurePropertyBag.xml", Some(crate::styles::CT_FPB), bags.into_bytes());
        out.is("xl/featurePropertyBag/featurePropertyBag.xml", Role::Bags);
        wb_rels.add_uri(crate::styles::REL_FPB, "featurePropertyBag/featurePropertyBag.xml");
    }
    out.part(
        "xl/theme/theme1.xml",
        Some("application/vnd.openxmlformats-officedocument.theme+xml"),
        crate::theme::theme_part(&wb.theme).into_bytes(),
    );
    out.is("xl/theme/theme1.xml", Role::Theme);
    wb_rels.add("theme", "theme/theme1.xml");
    let strings = out.strings.part();
    out.part("xl/sharedStrings.xml", Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"), strings);
    out.is("xl/sharedStrings.xml", Role::Strings);
    wb_rels.add("sharedStrings", "sharedStrings.xml");
    if out.over.as_ref().is_some_and(|over| over.metadata.is_some()) {
        // The file's own goes on.
    } else if !out.cell_pictures.is_empty() {
        crate::richdata::write(&mut out, &mut wb_rels)?;
    } else if out.dynamic_arrays {
        out.part(
            "xl/metadata.xml",
            Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml"),
            METADATA.as_bytes().to_vec(),
        );
        wb_rels.add("sheetMetadata", "metadata.xml");
    }
    crate::identities::write(wb, &mut out, &mut wb_rels, &sheet_parts, w.as_bytes())?;
    // The people who wrote threaded comments.
    if let Some(persons) = crate::threaded::persons_xml(wb) {
        out.part("xl/persons/person.xml", Some(crate::threaded::CT_PERSON), persons.into_bytes());
        out.is("xl/persons/person.xml", Role::Persons);
        wb_rels.add_uri(crate::threaded::REL_PERSON, "persons/person.xml");
    }
    out.part("xl/workbook.xml", Some(main), w.into_bytes());
    out.is("xl/workbook.xml", Role::Workbook);

    // Document properties.
    let p = &wb.props;
    let mut core = format!(
        "{XML_DECL}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">"
    );
    for (tag, v) in [
        ("dc:title", &p.title),
        ("dc:subject", &p.subject),
        ("dc:creator", &p.author),
        ("cp:keywords", &p.keywords),
        ("dc:description", &p.description),
        ("cp:lastModifiedBy", &p.last_modified_by),
        ("cp:category", &p.category),
    ] {
        if !v.is_empty() {
            let _ = write!(core, "<{tag}>{}</{tag}>", esc(v));
        }
    }
    for (tag, v) in [("dcterms:created", &p.created), ("dcterms:modified", &p.modified)] {
        if !v.is_empty() {
            let _ = write!(core, "<{tag} xsi:type=\"dcterms:W3CDTF\">{}</{tag}>", esc(v));
        }
    }
    core.push_str("</cp:coreProperties>");
    out.part("docProps/core.xml", Some("application/vnd.openxmlformats-package.core-properties+xml"), core.into_bytes());
    out.is("docProps/core.xml", Role::Core);
    let mut app = String::from(XML_DECL);
    app.push_str("<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\"><Application>Kition Sheet</Application>");
    // What the workbook holds, as the format summarises it: its worksheets by name.
    let n = wb.sheets.len();
    let _ = write!(
        app,
        "<HeadingPairs><vt:vector size=\"2\" baseType=\"variant\"><vt:variant><vt:lpstr>Worksheets</vt:lpstr></vt:variant><vt:variant><vt:i4>{n}</vt:i4></vt:variant></vt:vector></HeadingPairs><TitlesOfParts><vt:vector size=\"{n}\" baseType=\"lpstr\">"
    );
    for sheet in &wb.sheets {
        let _ = write!(app, "<vt:lpstr>{}</vt:lpstr>", esc(&sheet.name));
    }
    app.push_str("</vt:vector></TitlesOfParts>");
    if !p.company.is_empty() {
        let _ = write!(app, "<Company>{}</Company>", esc(&p.company));
    }
    app.push_str("</Properties>");
    out.part("docProps/app.xml", Some("application/vnd.openxmlformats-officedocument.extended-properties+xml"), app.into_bytes());
    out.is("docProps/app.xml", Role::App);
    let mut root = Rels::default();
    root.reserve(wb.kept.package.iter().map(|r| r.id.as_str()));
    root.add("officeDocument", "xl/workbook.xml");
    root.add("core-properties", "docProps/core.xml");
    root.add("extended-properties", "docProps/app.xml");
    // The part as the file wrote it while the properties still say what it says; else written.
    let kept = wb.custom_props_xml.as_deref().filter(|c| !c.is_empty() && crate::read::custom_properties(c) == p.custom);
    let custom = match kept {
        Some(xml) => Some(xml.to_owned()),
        None => (!p.custom.is_empty()).then(|| custom_properties_xml(&p.custom)),
    };
    if let Some(custom) = custom {
        out.part("docProps/custom.xml", Some("application/vnd.openxmlformats-officedocument.custom-properties+xml"), custom.into_bytes());
        out.is("docProps/custom.xml", Role::Custom);
        root.add("custom-properties", "docProps/custom.xml");
    }

    // The parts kept as the file had them, and every relationship (kept ones under their ids).
    let place = crate::kept::Placement::new(&wb.kept, &out);
    let leads_to_skipped = |r: &kition_sheet_model::KeptRel| !r.external && skip.contains(&r.target);
    for (i, (mut rels, sheet)) in sheet_rels.into_iter().zip(&wb.sheets).enumerate() {
        let kept: Vec<_> = sheet.kept.rels.iter().filter(|r| !leads_to_skipped(r)).cloned().collect();
        place.add_rels(&mut rels, "xl/worksheets", &kept);
        if !rels.is_empty() {
            out.part(&format!("xl/worksheets/_rels/sheet{}.xml.rels", i + 1), None, rels.xml().into_bytes());
        }
    }
    let kept: Vec<_> = wb.kept.workbook.iter().filter(|r| !leads_to_skipped(r)).cloned().collect();
    place.add_rels(&mut wb_rels, "xl", &kept);
    out.part("xl/_rels/workbook.xml.rels", None, wb_rels.xml().into_bytes());
    let kept: Vec<_> = wb.kept.package.iter().filter(|r| !leads_to_skipped(r)).cloned().collect();
    place.add_rels(&mut root, "", &kept);
    out.part("_rels/.rels", None, root.xml().into_bytes());
    place.write_parts(&wb.kept, &mut out, &skip);
    Ok(out)
}

/// The package of these parts.
fn packed(mut out: Out) -> Result<Vec<u8>, IoError> {
    // Content types first, then the parts in creation order.
    let mut ct = format!("{XML_DECL}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">");
    for (ext, t) in &out.defaults {
        let _ = write!(ct, "<Default Extension=\"{ext}\" ContentType=\"{t}\"/>");
    }
    for (part, t) in &out.overrides {
        let _ = write!(ct, "<Override PartName=\"{}\" ContentType=\"{t}\"/>", esc_attr(part));
    }
    ct.push_str("</Types>");
    let mut zip = ZipOut::new();
    zip.add("[Content_Types].xml", ct.as_bytes())?;
    let mut parts = std::mem::take(&mut out.parts);
    parts.sort_by_key(|(n, _)| rank(n));
    for (name, data) in &parts {
        zip.add(name, data)?;
    }
    zip.finish()
}

/// The place of the part `name` among all: relationships, properties, the workbook, the rest.
pub(crate) fn rank(name: &str) -> u8 {
    match name {
        "_rels/.rels" => 0,
        name if name.starts_with("docProps/") => 1,
        "xl/workbook.xml" => 2,
        "xl/_rels/workbook.xml.rels" => 3,
        _ => 4,
    }
}

/// Cell metadata declaring dynamic-array formulas (MS-XLSX `XLDAPR`).
const METADATA: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:xda=\"http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray\"><metadataTypes count=\"1\"><metadataType name=\"XLDAPR\" minSupportedVersion=\"120000\" copy=\"1\" pasteAll=\"1\" pasteValues=\"1\" merge=\"1\" splitFirst=\"1\" rowColShift=\"1\" clearFormats=\"1\" clearComments=\"1\" assign=\"1\" coerce=\"1\" cellMeta=\"1\"/></metadataTypes><futureMetadata name=\"XLDAPR\" count=\"1\"><bk><extLst><ext uri=\"{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}\"><xda:dynamicArrayProperties fDynamic=\"1\" fCollapsed=\"0\"/></ext></extLst></bk></futureMetadata><cellMetadata count=\"1\"><bk><rc t=\"1\" v=\"0\"/></bk></cellMetadata></metadata>";

/// `fileVersion` as the file gave it.
fn file_version_xml(v: &kition_sheet_model::FileVersion) -> String {
    let mut s = String::from("<fileVersion");
    for (name, value) in [
        ("appName", &v.app_name),
        ("lastEdited", &v.last_edited),
        ("lowestEdited", &v.lowest_edited),
        ("rupBuild", &v.rup_build),
        ("codeName", &v.code_name),
    ] {
        if !value.is_empty() {
            let _ = write!(s, " {name}=\"{}\"", esc_attr(value));
        }
    }
    s.push_str("/>");
    s
}

/// The workbook window: the file's own place, size and switches, the active tab and the `first`
/// tab shown, which is at or before the active one.
fn workbook_view_xml(view: Option<&kition_sheet_model::WorkbookView>, active: usize, first: Option<usize>) -> String {
    let mut s = String::from("<workbookView");
    if let Some(v) = view {
        let flag = |s: &mut String, name: &str, value: Option<bool>| {
            if let Some(b) = value {
                let _ = write!(s, " {name}=\"{}\"", b as u8);
            }
        };
        if let Some(vis) = v.visibility.as_deref().filter(|x| matches!(*x, "visible" | "hidden" | "veryHidden")) {
            let _ = write!(s, " visibility=\"{vis}\"");
        }
        flag(&mut s, "minimized", v.minimized);
        flag(&mut s, "showHorizontalScroll", v.show_horizontal_scroll);
        flag(&mut s, "showVerticalScroll", v.show_vertical_scroll);
        flag(&mut s, "showSheetTabs", v.show_sheet_tabs);
        for (name, value) in [
            ("xWindow", v.x.map(i64::from)),
            ("yWindow", v.y.map(i64::from)),
            ("windowWidth", v.width.map(i64::from)),
            ("windowHeight", v.height.map(i64::from)),
        ] {
            if let Some(n) = value {
                let _ = write!(s, " {name}=\"{n}\"");
            }
        }
        if let Some(r) = v.tab_ratio {
            let _ = write!(s, " tabRatio=\"{}\"", r.min(1000));
        }
        if let Some(first) = first {
            let _ = write!(s, " firstSheet=\"{}\"", first.min(active));
        }
    }
    let _ = write!(s, " activeTab=\"{active}\"");
    if let Some(b) = view.and_then(|v| v.auto_filter_date_grouping) {
        let _ = write!(s, " autoFilterDateGrouping=\"{}\"", b as u8);
    }
    s.push_str("/>");
    s
}

/// A `docProps/custom.xml` part for custom document properties.
fn custom_properties_xml(props: &BTreeMap<String, kition_sheet_model::PropValue>) -> String {
    use kition_sheet_model::PropValue;
    let mut xml = format!(
        "{XML_DECL}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">"
    );
    for (pid, (name, value)) in (2..).zip(props) {
        let _ = write!(xml, "<property fmtid=\"{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}\" pid=\"{pid}\" name=\"{}\">", esc_attr(name));
        let _ = match value {
            PropValue::Text(text) => write!(xml, "<vt:lpwstr>{}</vt:lpwstr>", esc(text)),
            PropValue::Number(n) => write!(xml, "<vt:r8>{n}</vt:r8>"),
            PropValue::Bool(b) => write!(xml, "<vt:bool>{b}</vt:bool>"),
            PropValue::Date(date) => write!(xml, "<vt:filetime>{}</vt:filetime>", esc(date)),
        };
        xml.push_str("</property>");
    }
    xml.push_str("</Properties>");
    xml
}
