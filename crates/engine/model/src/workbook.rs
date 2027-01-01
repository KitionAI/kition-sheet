//! Workbooks.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use kition_sheet_core::DateSystem;
use kition_sheet_formula::Expr;
use kition_sheet_formula::given::{self, Kind};
use serde::{Deserialize, Serialize};

use crate::cell::Formula;
use crate::sheet::Sheet;
use crate::style::{StyleTable, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CalcMode {
    #[default]
    Automatic,
    AutomaticExceptTables,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcSettings {
    pub mode: CalcMode,
    pub iterative: bool,
    pub max_iterations: u32,
    pub max_change: f64,
    /// Use precision as displayed.
    pub precision_as_displayed: bool,
    /// Recalculate every formula when the file is next opened (`fullCalcOnLoad`), as the file
    /// asked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full_calc_on_load: bool,
}

impl Default for CalcSettings {
    fn default() -> Self {
        CalcSettings {
            mode: CalcMode::Automatic,
            iterative: false,
            max_iterations: 100,
            max_change: 0.001,
            precision_as_displayed: false,
            full_calc_on_load: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinedName {
    pub name: String,
    /// `None` = workbook scope; otherwise the sheet index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<usize>,
    /// Formula text without `=` (`Sheet1!$A$1:$A$10`, `0.07`, `LAMBDA(x,x*2)`).
    pub formula: String,
    pub comment: String,
    pub hidden: bool,
}

impl DefinedName {
    /// The name that a print area given by a formula has in its sheet, hidden, as in an Excel file; one
    /// of blocks is the sheet's ([`crate::PrintSettings::print_areas`]).
    pub const PRINT_AREA: &'static str = "_xlnm.Print_Area";
    /// The same for the repeated rows and columns that a formula gives.
    pub const PRINT_TITLES: &'static str = "_xlnm.Print_Titles";

    /// Whether this is the print area of the sheet `sheet`.
    pub fn is_print_area(&self, sheet: usize) -> bool {
        self.scope == Some(sheet) && self.name.eq_ignore_ascii_case(Self::PRINT_AREA)
    }
    /// Whether these are the repeated rows and columns of the sheet `sheet`.
    pub fn is_print_titles(&self, sheet: usize) -> bool {
        self.scope == Some(sheet) && self.name.eq_ignore_ascii_case(Self::PRINT_TITLES)
    }
}

/// The document properties (KitCommon CM-P1): the shared office type, stored in the workbook's
/// `properties` register.
pub use crate::stored::{DocProps, PropValue};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workbook {
    pub sheets: Vec<Arc<Sheet>>,
    pub names: Vec<DefinedName>,
    #[serde(default)]
    pub identities: crate::identities::WorkbookIdentities,
    pub styles: StyleTable,
    pub theme: Theme,
    pub date_system: DateSystem,
    pub calc: CalcSettings,
    pub active_sheet: usize,
    pub props: DocProps,
    /// The custom document properties part (`docProps/custom.xml`) as the file wrote it, written
    /// back while `props.custom` still says what it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_props_xml: Option<String>,
    /// Workbook structure protection.
    pub protected_structure: bool,
    /// Custom fill lists (Options › Custom Lists) beyond the built-in ones.
    pub custom_lists: Vec<Vec<String>>,
    /// Named cell styles (Cell Styles gallery): name → style; written `[{"name", "style"}]`.
    #[serde(with = "crate::forms::named_styles")]
    pub cell_styles: Vec<(String, crate::style::Style)>,
    /// The colours a file's style part lists of its own (`styles.xml` `<colors>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<Palette>,
    /// What the file says of its named cell styles beyond their formats, by name (see
    /// `CellStyleInfo`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cell_style_info: BTreeMap<String, CellStyleInfo>,
    /// The workbook window as the file gave it (`bookViews/workbookView`, without the active
    /// sheet, which is `active_sheet`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<WorkbookView>,
    /// The application versions that wrote the file (`fileVersion`), kept as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_version: Option<FileVersion>,
    /// The table and pivot table styles the file defines (`tableStyles`).
    #[serde(default, skip_serializing_if = "TableStyles::is_empty")]
    pub table_styles: TableStyles,
    /// Extensions of the workbook and style parts Kition does not read, kept as written.
    #[serde(default, skip_serializing_if = "Extensions::is_empty")]
    pub extensions: Extensions,
    /// Parts of the file Sheet does not model, written back as they were (see [`crate::kept`]).
    #[serde(default, skip_serializing_if = "crate::KeptParts::is_empty")]
    pub kept: crate::KeptParts,
    /// The persons of the threaded comments part as the file listed them (`xl/persons`), each
    /// kept with its `userId` and `providerId`; a person the writer would make for a name (the
    /// writer's own, [`crate::Person`] for a name with `providerId="None"`) is not listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub persons: Vec<crate::Person>,
    /// The threads whose cells were deleted, oldest first ([`Workbook::sort_lost_threads`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost_threads: Vec<crate::LostThread>,
}

/// The table styles of a workbook (SpreadsheetML `tableStyles`): the styles the file defines and
/// the defaults it names for new tables and pivot tables.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStyles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_table: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_pivot: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<TableStyleDef>,
}

impl TableStyles {
    pub fn is_empty(&self) -> bool {
        *self == TableStyles::default()
    }
}

/// A table or pivot table style a file defines (`tableStyle`), as written: its name, whether it is
/// offered for tables and for pivot tables (absent: both), its revision id, and its elements.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStyleDef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<bool>,
    /// `xr9:uid`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<TableStyleElement>,
}

/// A part of a table and how a table style formats it (`tableStyleElement`): the part
/// (`wholeTable`, `headerRow`, `firstRowStripe`, …), the stripe size, and the format.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStyleElement {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    pub style: crate::style::Style,
}

/// Extension lists (`extLst`) of the workbook and style parts that Kition does not read, kept as
/// written: each item is one `ext` element, declaring the namespaces it uses (calculation
/// features, slicer styles, …). Extensions naming other parts are not kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extensions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workbook: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<String>,
}

impl Extensions {
    pub fn is_empty(&self) -> bool {
        self.workbook.is_empty() && self.styles.is_empty()
    }
}

/// A named cell style's place among the format's built-in styles (SpreadsheetML `cellStyle`): which
/// one it is (`builtinId`; applications show it under their own language's name, whatever name
/// the file gives it), the outline level of the row and column level styles (`iLevel`), whether
/// its format was changed from the built-in one (`customBuiltin`), and whether the gallery hides
/// it (`hidden`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellStyleInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub custom_builtin: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// The formats the style leaves out (`applyX="0"` on its `cellStyleXfs` entry: the
    /// "Style includes" boxes cleared); applying the style leaves a cell's own.
    #[serde(default, skip_serializing_if = "StyleParts::is_empty")]
    pub excludes: StyleParts,
}

/// A set of the parts of a cell format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleParts {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub number_format: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub font: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fill: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub border: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alignment: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub protection: bool,
}

impl StyleParts {
    pub fn is_empty(&self) -> bool {
        *self == StyleParts::default()
    }
}

/// The workbook window (SpreadsheetML `workbookView`): its place and size on screen (twips;
/// written in points), the share of the window the sheet tabs take (thousandths; written as a
/// fraction), the first tab shown, and its switches. Every field is optional: absent means the
/// application's default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbookView {
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::forms::opt_twips_pt_i32")]
    pub x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::forms::opt_twips_pt_i32")]
    pub y: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::forms::opt_twips_pt_u32")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::forms::opt_twips_pt_u32")]
    pub height: Option<u32>,
    /// Tab bar width, per mille of the window width (written `tabsWidth`, a ratio; the file's
    /// `tabRatio`, default 600).
    #[serde(default, rename = "tabsWidth", skip_serializing_if = "Option::is_none", with = "crate::forms::opt_per_mille_fraction")]
    pub tab_ratio: Option<u32>,
    /// The first sheet tab shown in the tab bar (written `firstVisibleSheet`, a sheet index).
    #[serde(default, rename = "firstVisibleSheet", skip_serializing_if = "Option::is_none")]
    pub first_sheet: Option<u32>,
    /// `visible`, `hidden` or `veryHidden`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimized: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_horizontal_scroll: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_vertical_scroll: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_sheet_tabs: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_filter_date_grouping: Option<bool>,
}

/// The versions of the applications that wrote a file (SpreadsheetML `fileVersion`), as written.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileVersion {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_edited: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lowest_edited: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rup_build: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code_name: String,
}

/// A workbook's own colours: the legacy indexed palette it replaces and the recently used colours
/// (SpreadsheetML `<colors>`, `<indexedColors>` and `<mruColors>`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    /// The indexed colours, `0xRRGGBB` each, replacing the built-in 64 (empty: the built-in ones).
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::forms::rgb_list")]
    pub indexed: Vec<u32>,
    /// The recently used colours; stored as `[{"color"}]`, the shared colour (the file's own
    /// spelling is the codec's).
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::forms::recent_colors")]
    pub recent: Vec<crate::rich::RunColor>,
}

impl Default for Workbook {
    fn default() -> Self {
        Workbook::new()
    }
}

impl Workbook {
    /// A new workbook with one sheet, "Sheet1".
    pub fn new() -> Workbook {
        let mut first = Sheet::new("Sheet1");
        first.sheet_id = 1;
        Workbook {
            sheets: vec![Arc::new(first)],
            names: vec![],
            identities: Default::default(),
            styles: StyleTable::default(),
            theme: Theme::default(),
            date_system: DateSystem::D1900,
            calc: CalcSettings::default(),
            active_sheet: 0,
            props: DocProps::default(),
            custom_props_xml: None,
            protected_structure: false,
            custom_lists: vec![],
            cell_styles: vec![],
            palette: None,
            cell_style_info: BTreeMap::new(),
            view: None,
            file_version: None,
            table_styles: TableStyles::default(),
            extensions: Extensions::default(),
            kept: crate::KeptParts::default(),
            persons: Vec::new(),
            lost_threads: Vec::new(),
        }
    }
    pub fn sheet(&self, i: usize) -> Option<&Sheet> {
        self.sheets.get(i).map(|s| s.as_ref())
    }
    pub fn sheet_mut(&mut self, i: usize) -> Option<&mut Sheet> {
        self.sheets.get_mut(i).map(Arc::make_mut)
    }
    pub fn sheet_index(&self, name: &str) -> Option<usize> {
        self.sheets.iter().position(|s| s.name.eq_ignore_ascii_case(name))
    }
    /// The index of the sheet whose id ([`Sheet::sheet_id`]) is `id`.
    pub fn sheet_by_id(&self, id: u32) -> Option<usize> {
        if id == 0 {
            return None;
        }
        self.sheets.iter().position(|s| s.sheet_id == id)
    }
    /// Each sheet's id as [`Workbook::number_sheets`] would leave it, without changing the
    /// workbook: what a writer saves.
    pub fn numbered_sheet_ids(&self) -> Vec<u32> {
        let mut seen = std::collections::HashSet::new();
        let mut next = self.sheets.iter().map(|s| s.sheet_id).max().unwrap_or(0);
        self.sheets
            .iter()
            .map(|sheet| {
                if sheet.sheet_id != 0 && seen.insert(sheet.sheet_id) {
                    return sheet.sheet_id;
                }
                next = next.saturating_add(1);
                seen.insert(next);
                next
            })
            .collect()
    }
    /// Gives every sheet without an id (0), or with the id of a sheet before it, a fresh one: the
    /// next number after the highest the workbook has. Sheets that have their own keep it (and
    /// their `Arc` is left as it is).
    pub fn number_sheets(&mut self) {
        let ids = self.numbered_sheet_ids();
        for (sheet, id) in self.sheets.iter_mut().zip(ids) {
            if sheet.sheet_id != id {
                Arc::make_mut(sheet).sheet_id = id;
            }
        }
    }
    /// Gives every threaded comment that has no id (a copy), and every comment or note whose id a
    /// comment before it has (a file that names one twice), an id of its own, made from where it is
    /// and what it says: the comment commands, the comments part and the KDM state name a comment
    /// by its id ([`crate::comment_key`]), which the file keeps. A note without one is named by its
    /// place, as the file keeps no id for it.
    pub fn number_comments(&mut self) {
        let mut seen: std::collections::HashSet<String> = self.lost_threads.iter().flat_map(|lost| lost.comment.ids()).collect();
        for sheet in &mut self.sheets {
            let mut cells: Vec<kition_sheet_core::CellRef> = sheet.comments.keys().copied().collect();
            cells.sort_by_key(|c| (c.row, c.col));
            for at in cells {
                let Some(c) = sheet.comments.get(&at) else { continue };
                let said = std::iter::once((&c.author, &c.text, c.info.id.clone()))
                    .chain(c.replies.iter().enumerate().map(|(i, (who, text))| (who, text, c.reply_info(i).id)));
                let mut fresh = Vec::new();
                for (n, (who, text, id)) in said.enumerate() {
                    if (id.is_empty() && c.threaded) || (!id.is_empty() && !seen.insert(id.clone())) {
                        let made = crate::guid(&format!("comment/{}!{}/{n}/{id}/{who}/{text}", sheet.name, at.a1()));
                        seen.insert(made.clone());
                        fresh.push((n, made));
                    }
                }
                if fresh.is_empty() {
                    continue;
                }
                let Some(c) = Arc::make_mut(sheet).comments.get_mut(&at) else { continue };
                c.reply_info.resize(c.replies.len(), crate::CommentInfo::default());
                for (n, id) in fresh {
                    match n {
                        0 => c.info.id = id,
                        n => {
                            if let Some(info) = c.reply_info.get_mut(n - 1) {
                                info.id = id;
                            }
                        }
                    }
                }
                c.tidy();
            }
        }
    }
    /// Puts the threads without a cell in the order they were started: a thread's, its first
    /// comment's time and id.
    pub fn sort_lost_threads(&mut self) {
        self.lost_threads.sort_by(|a, b| {
            let key = |lost: &crate::LostThread| (lost.comment.info.created.clone(), lost.comment.info.id.clone());
            key(a).cmp(&key(b))
        });
    }
    pub fn active(&self) -> Option<&Sheet> {
        self.sheet(self.active_sheet)
    }
    /// A fresh sheet name `SheetN` not in use.
    /// The name of a new sheet: `Sheet` and the number after the highest one taken (after Sheet1 to
    /// Sheet4 with Sheet2 deleted, Sheet5), so a deleted sheet's name does not come back.
    pub fn next_sheet_name(&self) -> String {
        let highest = self
            .sheets
            .iter()
            .filter_map(|s| {
                let (head, n) = s.name.split_at_checked(5)?;
                if !head.eq_ignore_ascii_case("Sheet") || n.is_empty() || n.len() > 6 || n.starts_with('0') || !n.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                n.parse::<u32>().ok()
            })
            .max()
            .unwrap_or(0);
        (highest.saturating_add(1)..).map(|n| format!("Sheet{n}")).find(|n| self.sheet_index(n).is_none()).unwrap_or_else(|| "Sheet".into())
    }
    /// Validates a sheet name: 1–31 chars, none of `: \ / ? * [ ]`, not starting or
    /// ending with `'`, unique (case-insensitive) unless it is `except`'s own name.
    pub fn check_sheet_name(&self, name: &str, except: Option<usize>) -> Result<(), String> {
        let n = name.chars().count();
        if n == 0 {
            return Err("A sheet name can't be blank.".into());
        }
        if n > 31 {
            return Err("A sheet name can't be longer than 31 characters.".into());
        }
        if name.chars().any(|c| matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']')) {
            return Err("A sheet name can't contain any of these characters: : \\ / ? * [ ]".into());
        }
        if name.starts_with('\'') || name.ends_with('\'') {
            return Err("A sheet name can't begin or end with an apostrophe.".into());
        }
        if name.eq_ignore_ascii_case("History") {
            return Err("\"History\" is a reserved name.".into());
        }
        if let Some(i) = self.sheet_index(name)
            && Some(i) != except
        {
            return Err("That name is already taken. Try a different one.".into());
        }
        Ok(())
    }
    /// Finds a defined name visible from `sheet`: sheet scope first, then workbook scope.
    pub fn name(&self, name: &str, sheet: usize) -> Option<&DefinedName> {
        self.names
            .iter()
            .find(|n| n.scope == Some(sheet) && n.name.eq_ignore_ascii_case(name))
            .or_else(|| self.names.iter().find(|n| n.scope.is_none() && n.name.eq_ignore_ascii_case(name)))
    }
    /// Whether the name `name` (`Rate`, `Data!Rate`), as the formulas of the sheet `sheet` read it, is a
    /// LAMBDA's, as far as the definitions say; `None` where there is no such name.
    pub fn name_kind(&self, name: &str, sheet: usize) -> Option<Kind> {
        self.kind_within(name, sheet, &RefCell::default(), 8)
    }
    /// [`Workbook::name_kind`], with those of the names that were looked at on the way: names may name
    /// each other in a circle, and each the same ones many times. No more than `depth` in a row.
    fn kind_within(&self, name: &str, sheet: usize, known: &RefCell<HashMap<(*const DefinedName, usize), Kind>>, depth: usize) -> Option<Kind> {
        let (sheet, name) = match name.rsplit_once('!') {
            Some((on, name)) => (self.sheet_index(&on.trim_matches('\'').replace("''", "'"))?, name),
            None => (sheet, name),
        };
        let Some(definition) = self.name(name, sheet) else {
            // That of a table is its cells.
            return self.table(name).map(|_| Kind::Plain);
        };
        let on = definition.scope.unwrap_or(sheet);
        let key = (std::ptr::from_ref(definition), on);
        if let Some(kind) = known.borrow().get(&key) {
            return Some(kind.clone());
        }
        // Where it is named again on the way to its own.
        known.borrow_mut().insert(key, Kind::Unknown);
        let depth = depth.checked_sub(1);
        let (Some(depth), Ok(value)) = (depth, kition_sheet_formula::parse(definition.formula.trim_start_matches('='))) else {
            return Some(Kind::Unknown);
        };
        let kind = given::kind(&value, &|_| None, &|name| self.kind_within(name, on, known, depth));
        known.borrow_mut().insert(key, kind.clone());
        Some(kind)
    }
    /// Spells calls of LAMBDA names the way the names are defined (`Double(4)`, where the
    /// parser gives `DOUBLE(4)`: it upper-cases function names, as built-in ones are shown).
    pub fn name_call_case(&self, e: Expr) -> Expr {
        spell_calls(e, &self.lambda_names())
    }
    /// [`Workbook::name_call_case`] for every cell formula and defined name (after reading a
    /// file).
    pub fn apply_name_call_case(&mut self) {
        let lambdas = self.lambda_names();
        if lambdas.is_empty() {
            return;
        }
        for sheet in self.sheets.iter_mut() {
            let fixed: Vec<_> = sheet
                .cells
                .iter()
                .filter_map(|(c, cell)| {
                    let f = cell.formula.as_ref()?;
                    let e = f.expr()?;
                    let ne = spell_calls(e.clone(), &lambdas);
                    (ne != e).then(|| (c, Formula { array: f.array, ..Formula::from_expr(ne) }))
                })
                .collect();
            if fixed.is_empty() {
                continue;
            }
            let sheet = Arc::make_mut(sheet);
            for (c, f) in fixed {
                if let Some(cell) = sheet.cells.get_mut(c) {
                    cell.formula = Some(Arc::new(f));
                }
            }
        }
        for n in self.names.iter_mut() {
            if let Ok(e) = kition_sheet_formula::parse(&n.formula) {
                let ne = spell_calls(e.clone(), &lambdas);
                if ne != e {
                    n.formula = kition_sheet_formula::print(&ne);
                }
            }
        }
    }
    /// Names of the defined names holding a LAMBDA (callable like functions).
    fn lambda_names(&self) -> Vec<String> {
        let is_lambda = |f: &str| f.trim_start_matches('=').trim_start().get(..7).is_some_and(|p| p.eq_ignore_ascii_case("LAMBDA("));
        self.names.iter().filter(|n| is_lambda(&n.formula)).map(|n| n.name.clone()).collect()
    }
    /// Table by name across sheets: (sheet index, table index).
    pub fn table(&self, name: &str) -> Option<(usize, usize)> {
        for (si, s) in self.sheets.iter().enumerate() {
            if let Some(ti) = s.tables.iter().position(|t| t.name.eq_ignore_ascii_case(name)) {
                return Some((si, ti));
            }
        }
        None
    }
    /// The ids of its charts, pictures, shapes with their groups, tables and diagrams: they are of one
    /// kind.
    pub fn object_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.sheets.iter().flat_map(|sheet| {
            let shapes = sheet.shapes.iter().flat_map(|shape| shape.groups.iter().copied().chain([shape.id]));
            let drawn = sheet.charts.iter().map(|chart| chart.id).chain(sheet.images.iter().map(|image| image.id)).chain(shapes);
            drawn.chain(sheet.tables.iter().map(|table| table.id)).chain(sheet.diagrams.iter().map(|diagram| diagram.id))
        })
    }
    /// The next free object ID, or `None` when an imported ID exhausts the namespace.
    pub fn next_object_id(&self) -> Option<u32> {
        self.object_ids().max().unwrap_or(0).checked_add(1)
    }
}

/// Calls of the names in `lambdas` spelled as the names are.
fn spell_calls(e: Expr, lambdas: &[String]) -> Expr {
    if lambdas.is_empty() {
        return e;
    }
    e.map(&mut |x| match x {
        Expr::Call(n, args) => match lambdas.iter().find(|l| l.eq_ignore_ascii_case(&n)) {
            Some(l) => Expr::Call(l.clone(), args),
            None => Expr::Call(n, args),
        },
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_names() {
        let wb = Workbook::new();
        assert_eq!(wb.next_sheet_name(), "Sheet2");
        assert!(wb.check_sheet_name("sheet1", None).is_err());
        assert!(wb.check_sheet_name("sheet1", Some(0)).is_ok());
        assert!(wb.check_sheet_name("a/b", None).is_err());
        assert!(wb.check_sheet_name(&"x".repeat(32), None).is_err());
        assert!(wb.check_sheet_name("Budget 2026", None).is_ok());
    }

    /// Names that name each other, each the next one sixteen times: what each is is found once.
    #[test]
    fn a_name_is_looked_at_once_however_often_it_is_named() {
        let mut wb = Workbook::new();
        let mut name = |name: &str, formula: &str| {
            wb.names.push(DefinedName { name: name.into(), scope: None, formula: formula.into(), comment: String::new(), hidden: false });
        };
        let choose = |name: &str| format!("CHOOSE(1{})", format!(",{name}").repeat(16));
        for i in 0..7 {
            name(&format!("Step_{i}"), &choose(&format!("Step_{}", i + 1)));
        }
        name("Step_7", "LAMBDA(x,x)");
        name("Loop", &choose("Loop"));
        name("There", &choose("Back"));
        name("Back", &choose("There"));
        assert!(matches!(wb.name_kind("Step_0", 0), Some(Kind::Lambda(_))));
        for circle in ["Loop", "There", "Back"] {
            assert_eq!(wb.name_kind(circle, 0), Some(Kind::Unknown), "{circle}");
        }
        assert_eq!(wb.name_kind("Nobody", 0), None);
    }

    /// A table's name is its cells, also where a function is called so.
    #[test]
    fn the_name_of_a_table_is_no_lambda() {
        let mut wb = Workbook::new();
        assert_eq!(wb.name_kind("rate", 0), None);
        let table = serde_json::json!({
            "id": 1, "name": "Rate", "range": kition_sheet_core::RangeRef::parse("A1:B3").unwrap(), "headerRow": true, "totalRow": false,
            "columns": [{ "name": "a", "totals": "none" }, { "name": "b", "totals": "none" }], "style": "", "bandedRows": false, "bandedColumns": false,
            "firstColumn": false, "lastColumn": false, "filterButton": true
        });
        wb.sheet_mut(0).unwrap().tables.push(serde_json::from_value(table).unwrap());
        assert_eq!(wb.name_kind("rate", 0), Some(Kind::Plain));
    }
}
