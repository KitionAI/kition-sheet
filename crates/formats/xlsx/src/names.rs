//! What a workbook's file calls its parts, and which of the workbook's objects is in which part.
//!
//! A part of a package may have any name: the sheet shown first may be `sheet7.xml`, and the
//! pictures of two sheets one part. A workbook written over the file it was read from gives each
//! part the name the file has it by, and a new part one the file does not use, so that a part of
//! the new package with a name of the file's is that part of the file ([`crate::over`]). A workbook
//! written without its file has no names to follow: the writer numbers the parts as it comes to them.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use kition_sheet_model::{CellPicture, RichText, Sheet, Style, Workbook};

use crate::package::{normalize, split_dir};

/// What a part is to the workbook. Sheets are named by their ids (`Sheet::sheet_id`), charts,
/// pictures, smart graphics, tables and pivot tables by theirs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Role {
    Core,
    App,
    Custom,
    Workbook,
    Styles,
    Theme,
    Strings,
    Persons,
    Metadata,
    /// The feature property bags checkboxes hang on.
    Bags,
    Sheet(u32),
    Drawing(u32),
    /// A sheet's notes, their boxes with the form controls' ones, and its threaded comments.
    Notes(u32),
    Boxes(u32),
    Threads(u32),
    /// A form control's properties, by the relationship its element names.
    Control(u32, String),
    Picture(u32),
    Chart(u32),
    ChartStyle(u32),
    ChartColors(u32),
    /// A part of a smart graphic (`data`, `layout`…), and a picture in its drawing by relationship.
    Diagram(u32, &'static str),
    DiagramPicture(u32, String),
    Table(u32),
    Pivot(u32),
    PivotCache(u32),
    PivotRecords(u32),
    Identities,
    /// A part kept as the file had it ([`crate::kept`]), by the name it was kept under.
    Kept(String),
    /// Any other part the writer makes, by the name it gives it.
    Other(String),
}

impl Role {
    /// Whether the part is written byte for byte as it was read: another one is not that part.
    pub(crate) fn verbatim(&self) -> bool {
        matches!(self, Role::Picture(_) | Role::DiagramPicture(..) | Role::Kept(_))
    }

    /// A part of a smart graphic met before the graphic had its id.
    pub(crate) fn of_diagram(self, id: u32) -> Role {
        match self {
            Role::Diagram(_, part) => Role::Diagram(id, part),
            Role::DiagramPicture(_, rel) => Role::DiagramPicture(id, rel),
            role => role,
        }
    }
}

/// A part of one sheet, met before the sheet has its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OfSheet {
    Drawing,
    Notes,
    Boxes,
    Threads,
    Control(String),
}

impl OfSheet {
    pub(crate) fn role(self, sheet: u32) -> Role {
        match self {
            OfSheet::Drawing => Role::Drawing(sheet),
            OfSheet::Notes => Role::Notes(sheet),
            OfSheet::Boxes => Role::Boxes(sheet),
            OfSheet::Threads => Role::Threads(sheet),
            OfSheet::Control(id) => Role::Control(sheet, id),
        }
    }
}

/// A shared string: its text, and its runs when it has rich text.
pub(crate) type Item = (Arc<str>, Option<Arc<RichText>>);

/// The parts of the file a workbook was read from (or written to) and what the numbers in its
/// cells mean.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// The content type of the workbook part.
    pub(crate) main: String,
    parts: HashMap<Role, String>,
    /// The numbers the file knows its tables (`table id`) and pivot caches (`cacheId`) by.
    numbers: HashMap<Role, u32>,
    /// Every name in use, as [`normalize`] writes it.
    used: HashSet<String>,
    /// The highest table and cache numbers so far.
    last_table: u32,
    last_cache: u32,
    /// The pivot caches of the file no pivot table of the workbook has: (id, part).
    pub(crate) other_caches: Vec<(u32, String)>,
    pub(crate) chart_names: ChartNames,
    /// The cell formats (`cellXfs`) and differential formats (`dxfs`), in the file's order.
    pub(crate) formats: Vec<Style>,
    pub(crate) dxfs: Vec<Style>,
    /// The shared strings, in the file's order; `None` when they could not all be read.
    pub(crate) strings: Option<Vec<Item>>,
    /// The pictures the cells' value metadata (`vm`, from 1) stand for.
    pub(crate) pictures: Vec<Option<Arc<CellPicture>>>,
    /// Parts of the file that are not to go on in another, as [`normalize`] writes them.
    pub(crate) gone: BTreeSet<String>,
}

impl Names {
    /// The names of a package's parts.
    pub(crate) fn of_parts<'a>(names: impl IntoIterator<Item = &'a str>) -> Names {
        Names { used: names.into_iter().map(normalize).collect(), ..Names::default() }
    }

    /// The format of the file by its workbook part: `xlsx`, `xlsm`, `xltx` or `xltm`.
    pub fn format(&self) -> &'static str {
        let main = self.main.to_ascii_lowercase();
        match (main.contains("macroenabled"), main.contains("template")) {
            (false, false) => "xlsx",
            (false, true) => "xltx",
            (true, false) => "xlsm",
            (true, true) => "xltm",
        }
    }

    /// The part called `name` is `role`; of two parts of one role the first is it.
    pub(crate) fn set(&mut self, role: Role, name: &str) {
        self.used.insert(normalize(name));
        self.parts.entry(role).or_insert_with(|| name.trim_start_matches('/').to_owned());
    }

    pub(crate) fn get(&self, role: &Role) -> Option<&str> {
        self.parts.get(role).map(String::as_str)
    }

    /// The part `role` was in is no longer it: it is in `name` now.
    pub(crate) fn moved(&mut self, role: &Role, name: &str) {
        self.used.insert(normalize(name));
        self.parts.insert(role.clone(), name.to_owned());
    }

    fn free(&self, name: &str) -> bool {
        !self.used.contains(&normalize(name))
    }

    /// A name no part has: `like` itself, or that with another number at its end.
    pub(crate) fn fresh(&self, like: &str) -> String {
        if self.free(like) {
            return like.to_owned();
        }
        let (dir, file) = split_dir(like);
        let (stem, extension) = file.rsplit_once('.').map_or((file, String::new()), |(stem, extension)| (stem, format!(".{extension}")));
        let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        let dir = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        (1..=u32::MAX).map(|n| format!("{dir}{stem}{n}{extension}")).find(|name| self.free(name)).unwrap_or_else(|| like.to_owned())
    }

    /// A new part for `role`, called `like` or nearly so.
    pub(crate) fn add(&mut self, role: &Role, like: &str) -> String {
        let name = self.fresh(like);
        self.moved(role, &name);
        name
    }

    /// The name `like` for the new sheet `role`, where the sheet that had it is none of `live`.
    pub(crate) fn inherit(&mut self, role: &Role, like: &str, live: &HashSet<Role>) -> Option<String> {
        let like = normalize(like);
        let gone = |(had, name): &(&Role, &String)| matches!(had, Role::Sheet(_)) && !live.contains(*had) && normalize(name) == like;
        let gone = self.parts.iter().find(gone).filter(|_| matches!(role, Role::Sheet(_))).map(|(had, _)| had.clone())?;
        let name = self.parts.remove(&gone)?;
        self.parts.insert(role.clone(), name.clone());
        Some(name)
    }

    /// Notes the number the file knows a table or a pivot cache by.
    pub(crate) fn set_number(&mut self, role: Role, number: u32) {
        match role {
            Role::Table(_) => self.last_table = self.last_table.max(number),
            _ => self.last_cache = self.last_cache.max(number),
        }
        self.numbers.entry(role).or_insert(number);
    }

    /// The number of a table or a pivot cache: the file's, else one no other had.
    pub(crate) fn number(&mut self, role: &Role) -> u32 {
        if let Some(number) = self.numbers.get(role) {
            return *number;
        }
        let number = self.unused_number(matches!(role, Role::Table(_)));
        self.numbers.insert(role.clone(), number);
        number
    }

    /// A number no table (or no pivot cache) had.
    pub(crate) fn unused_number(&mut self, table: bool) -> u32 {
        let last = if table { &mut self.last_table } else { &mut self.last_cache };
        *last = last.saturating_add(1);
        *last
    }

    /// Forgets what each part was that `is_there` does not say is still in the file, and that a name
    /// was in use which is free again.
    pub(crate) fn retain(&mut self, is_there: impl Fn(&str) -> bool) {
        self.used.retain(|name| is_there(name));
        self.parts.retain(|_, name| is_there(name));
        self.other_caches.retain(|(_, name)| is_there(name));
    }

    /// Notes every pivot cache number of the file, and the caches no pivot table read has.
    pub(crate) fn set_caches(&mut self, caches: impl IntoIterator<Item = (u32, String)>) {
        let had: HashSet<String> =
            self.parts.iter().filter(|(role, _)| matches!(role, Role::PivotCache(_))).map(|(_, name)| normalize(name)).collect();
        for (id, part) in caches {
            self.last_cache = self.last_cache.max(id);
            if !had.contains(&normalize(&part)) {
                self.other_caches.push((id, part));
            }
        }
        self.other_caches.sort_unstable();
    }

    /// The parts of these roles, for [`crate::over`].
    pub(crate) fn of(&self, wanted: impl Fn(&Role) -> bool) -> BTreeSet<String> {
        self.parts.iter().filter(|(role, _)| wanted(role)).map(|(_, name)| normalize(name)).collect()
    }

    /// The same names for `is`, the workbook `was` with other numbers for its sheets and what is on
    /// them (one read from a KDM state that numbers them itself). `None` where the two do not have
    /// the same things in the same order.
    pub fn numbered_as(mut self, was: &Workbook, is: &Workbook) -> Option<Names> {
        let (old, new) = (objects(was), objects(is));
        if old == new {
            return Some(self);
        }
        // Two things of one kind may have changed places: only with their numbers can that be told.
        let one_order = |old: &Vec<u32>, new: &Vec<u32>| old.len() == new.len() && (old == new || !old.iter().any(|id| new.contains(id)));
        let fit = |(old, new): (&Objects, &Objects)| old.lists().into_iter().zip(new.lists()).all(|(old, new)| one_order(old, new));
        let named = |(was, is): (&Arc<Sheet>, &Arc<Sheet>)| was.name == is.name;
        // A number two of them had says nothing of which is which.
        let twice = (0..6).any(|kind| {
            let mut seen = HashSet::new();
            old.iter().filter_map(|on| on.lists().get(kind).copied()).flatten().any(|id| !seen.insert(*id))
        });
        if twice || old.len() != new.len() || !old.iter().zip(&new).all(fit) || !was.sheets.iter().zip(&is.sheets).all(named) {
            return None;
        }
        self.renumbered(&old, is);
        Some(self)
    }

    /// Follows each sheet and what is on it from the ids they had (`was`) to those they have in `wb`.
    pub(crate) fn renumbered(&mut self, was: &[Objects], wb: &Workbook) {
        let is = objects(wb);
        if was == is {
            return;
        }
        let follow = |of: fn(&Objects) -> &Vec<u32>| -> HashMap<u32, u32> {
            was.iter().zip(&is).flat_map(|(was, is)| of(was).iter().copied().zip(of(is).iter().copied())).collect()
        };
        let sheets = follow(|on| &on.sheet);
        let (tables, pivots) = (follow(|on| &on.tables), follow(|on| &on.pivots));
        let (charts, images, diagrams) = (follow(|on| &on.charts), follow(|on| &on.images), follow(|on| &on.diagrams));
        let now = |ids: &HashMap<u32, u32>, id: u32| ids.get(&id).copied().unwrap_or(id);
        let role = |role: Role| match role {
            Role::Sheet(id) => Role::Sheet(now(&sheets, id)),
            Role::Drawing(id) => Role::Drawing(now(&sheets, id)),
            Role::Notes(id) => Role::Notes(now(&sheets, id)),
            Role::Boxes(id) => Role::Boxes(now(&sheets, id)),
            Role::Threads(id) => Role::Threads(now(&sheets, id)),
            Role::Control(id, rel) => Role::Control(now(&sheets, id), rel),
            Role::Picture(id) => Role::Picture(now(&images, id)),
            Role::Chart(id) => Role::Chart(now(&charts, id)),
            Role::ChartStyle(id) => Role::ChartStyle(now(&charts, id)),
            Role::ChartColors(id) => Role::ChartColors(now(&charts, id)),
            Role::Diagram(id, part) => Role::Diagram(now(&diagrams, id), part),
            Role::DiagramPicture(id, rel) => Role::DiagramPicture(now(&diagrams, id), rel),
            Role::Table(id) => Role::Table(now(&tables, id)),
            Role::Pivot(id) => Role::Pivot(now(&pivots, id)),
            Role::PivotCache(id) => Role::PivotCache(now(&pivots, id)),
            Role::PivotRecords(id) => Role::PivotRecords(now(&pivots, id)),
            role => role,
        };
        self.parts = std::mem::take(&mut self.parts).into_iter().map(|(old, name)| (role(old), name)).collect();
        self.numbers = std::mem::take(&mut self.numbers).into_iter().map(|(old, number)| (role(old), number)).collect();
    }
}

/// The ids of a sheet and of what is on it that has parts of its own, in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Objects {
    sheet: Vec<u32>,
    tables: Vec<u32>,
    pivots: Vec<u32>,
    charts: Vec<u32>,
    images: Vec<u32>,
    diagrams: Vec<u32>,
}

impl Objects {
    fn lists(&self) -> [&Vec<u32>; 6] {
        [&self.sheet, &self.tables, &self.pivots, &self.charts, &self.images, &self.diagrams]
    }
}

/// The ids of each of `wb`'s sheets.
pub(crate) fn objects(wb: &Workbook) -> Vec<Objects> {
    let of = |sheet: &Arc<Sheet>| Objects {
        sheet: vec![sheet.sheet_id],
        tables: sheet.tables.iter().map(|table| table.id).collect(),
        pivots: sheet.pivots.iter().map(|pivot| pivot.id).collect(),
        charts: sheet.charts.iter().map(|chart| chart.id).collect(),
        images: sheet.images.iter().map(|image| image.id).collect(),
        diagrams: sheet.diagrams.iter().map(|diagram| diagram.id).collect(),
    };
    wb.sheets.iter().map(of).collect()
}

/// The hidden defined names (`_xlchart.v1.0`) through which newer charts (histogram, waterfall,
/// treemap…) name their data: a chart's part holds such a name, and the workbook part what it stands
/// for.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChartNames {
    /// Each name and its formula, as shown.
    list: Vec<(String, String)>,
    /// How many of them the file has: a formula one of those stands for takes its name.
    given: usize,
    /// Those of `list` the charts written name, and those the charts named when the file was read.
    used: HashSet<usize>,
    before: HashSet<usize>,
}

impl ChartNames {
    /// The names a file defines.
    pub(crate) fn of_file(list: Vec<(String, String)>) -> ChartNames {
        ChartNames { given: list.len(), list, ..ChartNames::default() }
    }

    /// The name that stands for `formula`.
    pub(crate) fn name(&mut self, formula: &str) -> String {
        let known = self.list.iter().take(self.given).position(|(_, of)| of == formula);
        let at = known.unwrap_or_else(|| {
            let taken = |name: &str| self.list.iter().take(self.given).any(|(own, _)| own.eq_ignore_ascii_case(name));
            let mut n = self.list.len() - self.given;
            let name = loop {
                let name = format!("{}{n}", crate::chartex::NAME_PREFIX);
                if !taken(&name) && !self.list.iter().skip(self.given).any(|(own, _)| *own == name) {
                    break name;
                }
                n += 1;
            };
            self.list.push((name, formula.to_owned()));
            self.list.len() - 1
        });
        self.used.insert(at);
        self.list.get(at).map(|(name, _)| name.clone()).unwrap_or_default()
    }

    /// Whether a formula was given a name the file does not have.
    pub(crate) fn added(&self) -> bool {
        self.list.len() > self.given
    }

    /// The names to define: all but those only a chart named that is gone or names other cells now.
    pub(crate) fn defined(&self) -> impl Iterator<Item = &(String, String)> {
        self.list.iter().enumerate().filter(|(at, _)| self.used.contains(at) || !self.before.contains(at)).map(|(_, name)| name)
    }

    /// For the writing of the workbook as it is, after the one as it was read.
    pub(crate) fn again(self) -> ChartNames {
        ChartNames { given: self.list.len(), list: self.list, before: self.used, used: HashSet::new() }
    }

    /// Those written, as the names of the file they are in.
    pub(crate) fn written(&self) -> ChartNames {
        ChartNames::of_file(self.defined().cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_part_takes_a_name_the_file_does_not_use() {
        let mut names = Names::of_parts(["xl/worksheets/sheet1.xml", "/xl/Worksheets/Sheet2.xml", "xl/styles.xml"]);
        assert_eq!(names.add(&Role::Sheet(9), "xl/worksheets/sheet1.xml"), "xl/worksheets/sheet3.xml");
        assert_eq!(names.add(&Role::Sheet(10), "xl/worksheets/sheet7.xml"), "xl/worksheets/sheet7.xml");
        assert_eq!(names.add(&Role::Styles, "xl/styles.xml"), "xl/styles1.xml");
        assert_eq!(names.get(&Role::Sheet(9)), Some("xl/worksheets/sheet3.xml"));
    }

    #[test]
    fn a_new_sheet_takes_the_part_of_one_that_is_gone() {
        let mut names = Names::of_parts(["xl/worksheets/sheet1.xml", "xl/worksheets/Sheet2.xml"]);
        names.set(Role::Sheet(4), "xl/worksheets/sheet1.xml");
        names.set(Role::Sheet(5), "xl/worksheets/Sheet2.xml");
        let live = HashSet::from([Role::Sheet(4), Role::Sheet(9)]);
        assert_eq!(names.inherit(&Role::Sheet(9), "xl/worksheets/sheet1.xml", &live), None, "that sheet is still there");
        assert_eq!(names.inherit(&Role::Styles, "xl/worksheets/sheet2.xml", &live), None);
        assert_eq!(names.inherit(&Role::Sheet(9), "xl/worksheets/sheet2.xml", &live).as_deref(), Some("xl/worksheets/Sheet2.xml"));
        assert_eq!((names.get(&Role::Sheet(5)), names.get(&Role::Sheet(9))), (None, Some("xl/worksheets/Sheet2.xml")));
        // A name is free again once no part has it.
        names.retain(|name| normalize(name) == "xl/worksheets/sheet1.xml");
        assert_eq!(names.add(&Role::Sheet(10), "xl/worksheets/sheet2.xml"), "xl/worksheets/sheet2.xml");
    }

    #[test]
    fn the_names_follow_a_workbook_that_numbers_its_sheets_otherwise() {
        let book = |ids: [u32; 2]| {
            let mut wb = Workbook::new();
            wb.sheets.push(Arc::new(Sheet::new("Second")));
            for (sheet, id) in wb.sheets.iter_mut().zip(ids) {
                Arc::make_mut(sheet).sheet_id = id;
            }
            wb
        };
        let mut names = Names::default();
        names.set(Role::Sheet(1), "xl/worksheets/a.xml");
        names.set(Role::Notes(2), "xl/comments1.xml");
        let followed = names.clone().numbered_as(&book([1, 2]), &book([7, 8])).unwrap();
        assert_eq!(followed.get(&Role::Sheet(7)), Some("xl/worksheets/a.xml"));
        assert_eq!(followed.get(&Role::Notes(8)), Some("xl/comments1.xml"));
        assert_eq!(followed.get(&Role::Sheet(1)), None);
        assert!(names.numbered_as(&book([1, 2]), &Workbook::new()).is_none(), "a sheet less");
    }

    #[test]
    fn a_table_keeps_its_number_and_a_new_one_takes_none_that_was() {
        let mut names = Names::default();
        names.set_number(Role::Table(4), 7);
        assert_eq!(names.number(&Role::Table(4)), 7);
        assert_eq!(names.number(&Role::Table(5)), 8);
        names.set_caches([(3, "xl/pivotCache/a.xml".to_owned())]);
        assert_eq!(names.number(&Role::PivotCache(1)), 4);
        assert_eq!(names.other_caches, [(3, "xl/pivotCache/a.xml".to_owned())]);
    }

    #[test]
    fn a_chart_keeps_the_name_of_its_cells() {
        let cells = |sheet: &str| format!("{sheet}!$A$1:$A$3");
        let mut names = ChartNames::of_file(vec![("_xlchart.v1.0".into(), cells("One")), ("_xlchart.v1.4".into(), cells("Two"))]);
        assert_eq!(names.name(&cells("Two")), "_xlchart.v1.4");
        assert_eq!(names.name(&cells("One")), "_xlchart.v1.0");
        let mut now = names.again();
        assert_eq!(now.name(&cells("Three")), "_xlchart.v1.1");
        assert_eq!(now.name(&cells("Two")), "_xlchart.v1.4");
        // The chart over `One` is gone, and so is its name.
        let defined: Vec<&str> = now.defined().map(|(name, _)| name.as_str()).collect();
        assert_eq!(defined, ["_xlchart.v1.4", "_xlchart.v1.1"]);
    }

    #[test]
    fn without_a_file_each_reference_has_a_name_of_its_own() {
        let mut names = ChartNames::default();
        assert_eq!([names.name("A!$A$1"), names.name("A!$A$1")], ["_xlchart.v1.0", "_xlchart.v1.1"]);
    }
}
