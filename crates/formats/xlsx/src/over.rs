//! Writing a workbook over the file it was read from: what nobody changed is as the file has it.
//!
//! The package is written twice, from the workbook as it was read and from the workbook as it is,
//! and each part that is the same in both is the file's, with what Kition does not read of it
//! ([`kition_office_core::original`]). Two things make a part of the new package comparable with
//! the file's: it is called what the file calls it ([`Names`]), and the numbers in it mean what they
//! mean in the file. The shared strings and the cell formats of the file therefore stay as they are,
//! and new ones go to their ends ([`crate::numbers`]); tables, pivot caches and the names of newer
//! charts keep their numbers; the metadata that cells with pictures and spilling formulas point at
//! goes on as it is.
//!
//! In a sheet that did change, what nobody changed is the file's too: it is merged from the three
//! ([`crate::grammar`], [`kition_office_core::merge`]).
//!
//! Where a table of the file cannot go on (its styles were changed, its strings are written another
//! way), Kition writes its own and every sheet with it: a sheet never points into another table than
//! the one it was written for.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use kition_office_core::original::{self, File, Limits, Parts, Rules};
use kition_office_core::xml::{self as tree, Element, Node};
use kition_sheet_core::{CellError, Value};
use kition_sheet_formula::adjust::{Became, Edit};
use kition_sheet_model::{Cell, CellPicture, Sheet, StyleId, Workbook, rules_exchanged};

use crate::IoError;
use crate::grammar::{self, Moves};
use crate::names::{Item, Names, Role};
use crate::numbers::{self, Formats, Strings};
use crate::package::{MAX_ENTRIES, MAX_TOTAL, normalize, relative, resolve, split_dir};
use crate::sheet_write::in_file;
use crate::write::{Out, Rels, XML_DECL, main_type, rank, write_parts};
use crate::xml::{El, esc_attr};

const UNPACKED: Limits = Limits { total: MAX_TOTAL, parts: MAX_ENTRIES };

/// Whether two files that read as the same workbook also keep the same that Sheet does not show, such as
/// a rule that only an extension has: all of their parts are the same but for the ids this kit gives its
/// objects and the times the file was made and changed.
pub fn keep_alike(one: &[u8], other: &[u8]) -> bool {
    const PROPERTIES: &str = "docProps/core.xml";
    let without = |text: &str, name: &str| match (text.find(&format!("<{name}")), text.find(&format!("</{name}>"))) {
        (Some(from), Some(to)) if from < to => [text.get(..from), text.get(to..)].into_iter().flatten().collect(),
        _ => text.to_owned(),
    };
    let parts = |file: &[u8]| {
        let mut parts = Parts::unpack(file, UNPACKED).ok()?;
        parts.take(crate::identities::PART);
        if let Some(text) = parts.get(PROPERTIES).map(|bytes| String::from_utf8_lossy(bytes).into_owned()) {
            let timeless = ["dcterms:created", "dcterms:modified"].iter().fold(text, |text, name| without(&text, name));
            parts.put(PROPERTIES, timeless.into_bytes());
        }
        Some(parts)
    };
    one == other || parts(one).zip(parts(other)).is_some_and(|(one, other)| one.alike(&other))
}

/// What is wrong once anything changed: the order of calculation names cells, and the small picture
/// shows the first page.
const NEVER: &[&str] = &["calcChain", "thumbnail"];

/// What only a workbook with macros has.
const MACROS: &[&str] = &["vbaProject", "vbaProjectSignature", "xlMacrosheet", "xlIntlMacrosheet"];

const CONTENT_TYPES: &str = "[Content_Types].xml";

/// What says cells of other sheets among a sheet's extensions: the rules of conditional formats of the
/// newer form, and the dates that sparklines are drawn by.
const NEWER: [&str; 2] = ["conditionalFormattings", "sparklineGroups"];

/// The relationships of a workbook to the parts its cells' metadata is in.
const METADATA: &[&str] =
    &["sheetMetadata", "rdRichValue", "rdRichValueStructure", "rdRichValueTypes", "rdRichValueWebImage", "richValueRel", "rdarray", "richStyles"];

/// What the package being written goes by: the file's names and numbers ([`Out::over`]).
#[derive(Default)]
pub(crate) struct Over {
    pub(crate) names: Names,
    /// The cell formats of the file and the new ones; `None` where the workbook writes its own.
    pub(crate) formats: Option<Formats>,
    /// The number of each style's cell format.
    xfs: Vec<Option<u32>>,
    /// The named styles the file has.
    named: BTreeSet<String>,
    /// The cells' metadata, where the file's goes on.
    pub(crate) metadata: Option<Metadata>,
    /// The file's feature property bags go on.
    pub(crate) bags: bool,
    /// Relationships of the workbook (type, part) that go on as the file has them.
    pub(crate) parts: Vec<(String, String)>,
    /// The numbers tables and pivot caches were given in this writing.
    given: HashSet<(bool, u32)>,
    /// Those the ids of notes were made from.
    notes: HashSet<u32>,
    /// The parts another sheet has now than in the file.
    other: BTreeSet<String>,
}

/// The cells' metadata in a file.
#[derive(Clone)]
pub(crate) struct Metadata {
    pictures: Vec<Option<Arc<CellPicture>>>,
    /// That of a formula whose results spill.
    pub(crate) dynamic: Option<u32>,
}

impl Metadata {
    /// The number (`vm`, from 1) that stands for `picture`.
    pub(crate) fn picture(&self, picture: &Arc<CellPicture>) -> Option<u32> {
        let at = self.pictures.iter().position(|own| own.as_ref().is_some_and(|own| Arc::ptr_eq(own, picture) || own == picture))?;
        u32::try_from(at + 1).ok()
    }
}

impl Over {
    /// The number of the cell format of the style `id`; `None` where the workbook writes its own.
    pub(crate) fn xf(&mut self, wb: &Workbook, id: StyleId) -> Option<u32> {
        let formats = self.formats.as_mut()?;
        let at = id.0 as usize;
        if let Some(Some(xf)) = self.xfs.get(at) {
            return Some(*xf);
        }
        let xf = formats.format(wb.styles.get(id));
        if at < wb.styles.len() {
            if self.xfs.len() <= at {
                self.xfs.resize(at + 1, None);
            }
            if let Some(slot) = self.xfs.get_mut(at) {
                *slot = Some(xf);
            }
        }
        Some(xf)
    }

    /// The styles part, with the named styles that are new and the number formats `codes` in it, and
    /// the numbers of those; `None` where the workbook writes its own.
    pub(crate) fn styles(&mut self, wb: &Workbook, codes: &[String]) -> Option<(Vec<u8>, HashMap<String, u32>)> {
        let formats = self.formats.as_mut()?;
        for (name, style) in &wb.cell_styles {
            if !name.is_empty() && name != "Normal" && self.named.insert(name.clone()) {
                formats.name(name, style, wb.cell_style_info.get(name));
            }
        }
        let ids = codes.iter().map(|code| (code.clone(), formats.code(code))).collect();
        Some((formats.part(), ids))
    }

    /// The number of a table or a pivot cache: the file's, unless another has it here already.
    pub(crate) fn number(&mut self, role: &Role) -> u32 {
        let table = matches!(role, Role::Table(_));
        let own = self.names.number(role);
        if self.given.insert((table, own)) {
            return own;
        }
        let other = self.names.unused_number(table);
        self.given.insert((table, other));
        other
    }

    /// The number the ids of a sheet's notes are made from: that of its part in the file. A thread's
    /// is in the name of its part, by which a reader makes the ids again.
    pub(crate) fn notes_number(&mut self, sheet: u32, threaded: bool) -> u32 {
        let digits = |name: &str| {
            let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
            stem.get(stem.trim_end_matches(|c: char| c.is_ascii_digit()).len()..).and_then(|digits| digits.parse::<u32>().ok())
        };
        let own = |role: Role| self.names.get(&role).and_then(digits);
        let threads = own(Role::Threads(sheet));
        let own = threads.or_else(|| if threaded { None } else { own(Role::Notes(sheet)).or_else(|| own(Role::Boxes(sheet))) });
        let number = own.filter(|number| threads.is_some() || !self.notes.contains(number)).unwrap_or_else(|| {
            if threaded {
                digits(&self.names.add(&Role::Threads(sheet), "xl/threadedComments/threadedComment1.xml")).unwrap_or(sheet)
            } else {
                (1..=u32::MAX).find(|number| !self.notes.contains(number)).unwrap_or(sheet)
            }
        });
        self.notes.insert(number);
        number
    }

    /// For the writing of the workbook as it is, after the one as it was read.
    fn again(self) -> Over {
        Over { xfs: Vec::new(), given: HashSet::new(), notes: HashSet::new(), ..self }
    }
}

/// `wb` as a file in `format` (`xlsx`, `xlsm`, `xltx`, `xltm`), over the one it was read from:
/// `file`, whose parts are called `names` and which reads as `base`. With it, what the new file calls
/// its parts; nothing where the file is of a form that cannot be written over, and the workbook was
/// written alone. The object ids a workbook carries ([`crate::identities`]) are no change of it by
/// themselves: where all else is the same, `moved` is asked whether the workbook's are others than
/// who opens the file gives its objects, and only then does the file get them. `moves`: what went in
/// and out of the rows and columns of the sheet of this number since the file, one edit after the
/// other, so that what the file says of a row holds for that row still; `None` where it is not known.
pub fn write_over<K>(
    wb: &Workbook,
    base: &Workbook,
    file: &File<K>,
    names: &Names,
    format: &str,
    moved: &dyn Fn() -> bool,
    moves: &dyn Fn(u32) -> Option<Vec<Edit>>,
) -> Result<(Vec<u8>, Option<Names>), IoError> {
    written(wb, base, file, names, format, Some((moved, moves)))
}

/// A new workbook `wb` made from the file that reads as `base`: its sheets, charts and pictures are
/// the file's where they are the same, and what tells of the file itself (its properties) is `wb`'s
/// alone.
pub fn write_from<K>(wb: &Workbook, base: &Workbook, file: &File<K>, names: &Names, format: &str) -> Result<Vec<u8>, IoError> {
    written(wb, base, file, names, format, None).map(|(bytes, _)| bytes)
}

/// What [`write_over`] is told of the ids and of the rows and columns.
type Told<'a> = (&'a dyn Fn() -> bool, &'a dyn Fn(u32) -> Option<Vec<Edit>>);

/// [`write_over`]; [`write_from`] where `told` is `None`.
fn written<K>(
    wb: &Workbook,
    base: &Workbook,
    file: &File<K>,
    names: &Names,
    format: &str,
    told: Option<Told<'_>>,
) -> Result<(Vec<u8>, Option<Names>), IoError> {
    let new = told.is_none();
    let same = file.format == format && !new;
    let original = Parts::unpack(&file.bytes, UNPACKED).ok().filter(|parts| !strict(parts) && names.get(&Role::Workbook).is_some());
    let Some(original) = original else { return Ok((crate::write::write_package(wb, format)?, None)) };

    let (own, macros) = main_type(&file.format);
    let theirs = if names.main.ends_with("main+xml") { names.main.as_str() } else { own };
    let (main, more) = if same { (theirs, macros) } else { main_type(format) };
    let plain = plainly_named(&original, names);
    let compared = told_apart(base, wb);
    let mut spills = false;
    let (before, now, used, mut out, tables) = loop {
        let mut tables = Tables::of(&plain, names, base, wb, !spills);
        let first = write_parts(&compared, theirs, macros, tables.out(names))?;
        let (before, first) = placed(first, &original)?;
        let named = first.chart_names.added();
        let mut second = Out { chart_names: first.chart_names.again(), over: first.over.map(Over::again), ..Out::default() };
        let used;
        (second.strings, used) = first.strings.again();
        let (now, second) = placed(write_parts(wb, main, more, second)?, &original)?;
        let over = second.over.as_ref();
        // A formula that spills, in a file whose metadata has none: that metadata cannot go on.
        if second.dynamic_arrays && over.is_some_and(|over| over.metadata.is_some()) {
            spills = true;
            continue;
        }
        // A chart that changed names its cells as the workbook part does.
        let charts = over.map(|over| over.names.of(|role| matches!(role, Role::Chart(_)))).unwrap_or_default();
        tables.own_names = named && charts.iter().any(|chart| before.get(chart) != now.get(chart));
        break (before, now, used, second, tables);
    };
    let called = out.over.take().unwrap_or_default();
    let mut aside = names.gone.clone();
    aside.extend(called.names.get(&Role::Identities).map(normalize));
    let holder = called.names.get(&Role::Workbook).unwrap_or_default();
    let (mut before, bare) = (without(&before, holder, &aside), without(&now, holder, &aside));
    let of_file = |sheet: u32| base.sheets.iter().find(|one| one.sheet_id == sheet);
    let sources = |sheet: u32| of_file(sheet).zip(wb.sheets.iter().find(|one| one.sheet_id == sheet)).map(|(was, is)| sources(was, is));
    let exchanged = |sheet: u32| {
        let both = of_file(sheet).zip(wb.sheets.iter().find(|one| one.sheet_id == sheet));
        both.is_some_and(|(was, is)| !Arc::ptr_eq(was, is) && rules_exchanged(&was.cond_formats, &is.cond_formats))
    };
    let edited = new || edited(&before, &bare, &called.names) || wb.sheets.iter().any(|sheet| exchanged(sheet.sheet_id));
    let ids = edited || told.is_some_and(|(moved, _)| moved());
    if same && !ids && before.alike(&bare) {
        return Ok((file.bytes.to_vec(), Some(names.clone())));
    }
    let mut own = if edited { tables.own(&out, &called) } else { BTreeSet::new() };
    own.extend(called.other.iter().cloned());
    if new {
        own.extend(called.names.of(|role| matches!(role, Role::Core | Role::App | Role::Custom)));
        if before.get(holder) != now.get(holder) {
            own.insert(normalize(holder));
        }
    }
    let macros: &[&str] = if more { &[] } else { MACROS };
    let never = [if edited { NEVER } else { &[] }, macros].concat();
    let mut theirs = original.clone();
    let known: HashMap<u32, Vec<Edit>> =
        told.map(|(_, moves)| wb.sheets.iter().filter_map(|sheet| Some((sheet.sheet_id, moves(sheet.sheet_id)?))).collect()).unwrap_or_default();
    let stays = |sheet: u32| known.get(&sheet).is_some_and(Vec::is_empty);
    let lines = |sheet: u32| known.get(&sheet).map(Vec::as_slice);
    let became = |sheet: &'_ Arc<Sheet>| wb.sheets.iter().find(|one| one.sheet_id == sheet.sheet_id).map(|now| now.name.as_str());
    let book: Vec<Became<'_>> =
        base.sheets.iter().map(|sheet| Became { was: &sheet.name, now: became(sheet), edits: lines(sheet.sheet_id) }).collect();
    let moves = |sheet: u32| Moves { sheet: of_file(sheet).map_or("", |sheet| &sheet.name), edits: lines(sheet), book: &book };
    // The rules and the sparklines of a sheet as it is written, with what only the file says of them.
    let extended = |text: &str, texts: [&str; 3], sheet: u32| {
        let ruled = grammar::rules(text, texts, moves(sheet), &sources(sheet).unwrap_or_default());
        grammar::sparklines(ruled.as_deref().unwrap_or(text), texts, moves(sheet)).or(ruled)
    };
    let of_sheet = |sheet: &Arc<Sheet>| {
        let tables = sheet.tables.iter().map(|table| Role::Table(table.id));
        [Role::Sheet(sheet.sheet_id), Role::Drawing(sheet.sheet_id)].into_iter().chain(tables).collect::<Vec<_>>()
    };
    let mut merged: Vec<(Option<u32>, &str)> = Vec::new();
    for role in wb.sheets.iter().flat_map(of_sheet).chain([Role::Workbook]) {
        let Some(name) = called.names.get(&role) else { continue };
        let text = |parts: &Parts| parts.get(name).cloned();
        let (Some(file), Some(was), Some(is)) = (text(&plain), text(&before), text(&bare)) else { continue };
        if own.contains(&normalize(name)) {
            continue;
        }
        let texts = [&file, &was, &is].map(|bytes| std::str::from_utf8(bytes).unwrap_or_default());
        if was == is {
            // What only the newer form has reads the cells of other sheets where they are now, and rules
            // that look alike may be in another order.
            if let Role::Sheet(sheet) = role
                && (exchanged(sheet) || !moves(sheet).still() && NEWER.iter().any(|name| texts[0].contains(name)))
                && let Some(text) = extended(texts[0], texts, sheet).filter(|text| text != texts[0])
            {
                theirs.put(name, text.into_bytes());
            }
            continue;
        }
        let ready = match role {
            Role::Sheet(sheet) => grammar::sheet(texts, moves(sheet)),
            Role::Drawing(_) => grammar::drawing(texts, || wb.sheets.iter().all(|sheet| stays(sheet.sheet_id))),
            Role::Table(_) => grammar::table(texts),
            _ => grammar::workbook(texts),
        };
        match ready {
            Some(text) => {
                theirs.put(name, text.into_bytes());
                match role {
                    Role::Sheet(sheet) => merged.push((Some(sheet), name)),
                    Role::Table(_) => merged.push((None, name)),
                    _ => {}
                }
            }
            None => {
                own.insert(normalize(name));
            }
        }
    }
    for sheet in wb.sheets.iter().map(|sheet| sheet.sheet_id) {
        // Ready as they are: what of them is this kit's is in them already.
        for (name, text) in noted(&called.names, sheet, [&original, &before, &bare]) {
            if let Some(now) = bare.get(&name).filter(|_| !own.contains(&normalize(&name))) {
                before.put(&name, now.to_vec());
                theirs.put(&name, text.into_bytes());
            }
        }
    }
    for sheet in &wb.sheets {
        let Some((name, was)) = called.names.get(&Role::Drawing(sheet.sheet_id)).zip(of_file(sheet.sheet_id)) else { continue };
        let drawing = theirs.get(name).and_then(|bytes| std::str::from_utf8(bytes).ok());
        if let Some(text) = drawing.and_then(|xml| crate::controls::placed_in_drawing(xml, &was.form_controls, &sheet.form_controls)) {
            theirs.put(name, text.into_bytes());
        }
    }
    // The cells of these sheets are this kit's, also those nobody changed.
    for (id, name) in wb.sheets.iter().filter_map(|sheet| Some((sheet.sheet_id, called.names.get(&Role::Sheet(sheet.sheet_id))?))) {
        if own.contains(&normalize(name)) || !stays(id) && before.get(name) != bare.get(name) {
            crate::converted::anew(id);
        }
    }
    if ids && aside.iter().any(|part| theirs.get(part).is_some()) {
        theirs = without(&theirs, holder, &aside);
    }
    let put = |own: &BTreeSet<String>| {
        let rules = Rules { never: &never, own, grammar: grammar::of };
        original::over(&theirs, &before, if ids { &now } else { &bare }, &rules)
    };
    let mut parts = put(&own);
    // A file whose words are all in its cells has no table of them: this kit's goes in with the first
    // cell that names one.
    if let Some(table) = called.names.get(&Role::Strings)
        && parts.get(table).is_none()
        && names_strings(&parts)
    {
        own.insert(normalize(table));
        parts = put(&own);
    }
    for (sheet, name) in merged {
        let texts = [&plain, &before, &bare].map(|parts| parts.get(name).and_then(|bytes| std::str::from_utf8(bytes).ok()).unwrap_or_default());
        let again = |parts: &Parts, write: &dyn Fn(&str) -> Option<String>| write(std::str::from_utf8(parts.get(name)?).ok()?);
        if let Some(text) = again(&parts, &|merged| grammar::conditions(merged, texts, sheet.map(moves))) {
            parts.put(name, text.into_bytes());
        }
        let Some(sheet) = sheet else { continue };
        if let Some(text) = again(&parts, &|merged| extended(merged, texts, sheet)) {
            parts.put(name, text.into_bytes());
        }
    }
    let blank = blanked(&mut parts, &called.names, &used, out.strings.used());
    if ids && let Some(identities) = called.names.get(&Role::Identities) {
        let part = |sheet: Option<u32>| parts.get(called.names.get(&sheet.map_or(Role::Workbook, Role::Sheet))?).map(|bytes| bytes.as_slice());
        let names = now.get(holder).map(|bytes| bytes.as_slice()).unwrap_or_default();
        if let Some(bytes) = parts.get(identities).and_then(|bytes| crate::identities::beside(bytes, names, part)) {
            parts.put(identities, bytes);
        }
    }

    if same && !edited && parts.alike(&original) {
        return Ok((file.bytes.to_vec(), Some(names.clone())));
    }

    // What the next save goes by.
    let written = |role: &Role| called.names.get(role).and_then(|name| parts.get(name));
    let theirs = |role: &Role| called.names.get(role).is_none_or(|name| parts.get(name) == original.get(name));
    let mut next = called.names.clone();
    if !theirs(&Role::Strings) {
        let gone = |(at, item): (u32, &Item)| if blank.contains(&at) { (Arc::from(""), None) } else { item.clone() };
        next.strings = Some((0u32..).zip(out.strings.items()).map(gone).collect());
    }
    if !theirs(&Role::Styles) {
        (next.formats, next.dxfs) = match &called.formats {
            Some(formats) => formats.lists(),
            None => written(&Role::Styles)
                .map(|styles| crate::read::formats_of(styles, written(&Role::Bags).map(|bags| bags.as_slice())))
                .unwrap_or_default(),
        };
    }
    if !theirs(&Role::Workbook) {
        next.chart_names = out.chart_names.written();
    }
    if called.metadata.is_none() {
        next.pictures = out.cell_pictures.pictures.iter().cloned().map(Some).collect();
        if let Some(own) = next.get(&Role::Other("xl/metadata.xml".to_owned())).map(str::to_owned) {
            next.moved(&Role::Metadata, &own);
        }
    }
    next.retain(|name| parts.get(name).is_some());
    main.clone_into(&mut next.main);
    let bytes = parts.pack().map_err(|e| IoError::Zip(e.to_string()))?;
    Ok((bytes, Some(next)))
}

/// Which of the conditional formats of `was` each of `is` is, of those a sheet is written with and that
/// say which they were in the file.
fn sources(was: &Sheet, is: &Sheet) -> Vec<Option<usize>> {
    let written = |sheet: &Sheet| sheet.cond_formats.iter().filter(|one| !one.ranges.is_empty()).map(|one| one.in_file.0).collect::<Vec<_>>();
    let before = written(was);
    written(is).into_iter().map(|one| one.and_then(|_| before.iter().position(|own| *own == one))).collect()
}

/// The part with the notes of a sheet and the one with their boxes, by their names, where they changed
/// and can be merged ([`crate::notes`]).
fn noted(names: &Names, sheet: u32, parts: [&Parts; 3]) -> Vec<(String, String)> {
    let texts = |name: &str| -> Option<[&str; 3]> {
        let [theirs, was, is] = parts.map(|parts| parts.get(name).and_then(|bytes| std::str::from_utf8(bytes).ok()));
        Some([theirs?, was?, is?])
    };
    let mut out = Vec::new();
    let mut moved = Vec::new();
    // Form controls have boxes too, on a sheet without notes.
    if let Some(name) = names.get(&Role::Notes(sheet)) {
        let Some(notes) = texts(name) else { return out };
        let Some((text, now)) = crate::notes::notes(notes) else { return out };
        if notes[1] != notes[2] {
            out.push((name.to_owned(), text));
        }
        moved = now;
    }
    if let Some((name, boxes)) = names.get(&Role::Boxes(sheet)).and_then(|name| Some((name, texts(name)?)))
        && boxes[1] != boxes[2]
        && let Some(text) = crate::notes::note_boxes(boxes, &moved)
    {
        out.push((name.to_owned(), text));
    }
    out
}

/// `base` as it is written to be compared with `wb`. An error the format has no code for is written as
/// another one ([`crate::sheet_write::in_file`]), so a cell whose error became another one could be
/// written the same as before and would keep the file's: its error is one here that it is not now.
fn told_apart<'a>(base: &'a Workbook, wb: &Workbook) -> Cow<'a, Workbook> {
    let coded = |value: &Value| matches!(value, Value::Error(CellError::Circ | CellError::Spill | CellError::Calc));
    let mut compared = Cow::Borrowed(base);
    for (index, sheet) in base.sheets.iter().enumerate() {
        let Some(now) = wb.sheets.iter().find(|now| now.sheet_id == sheet.sheet_id).filter(|now| !Arc::ptr_eq(now, sheet)) else { continue };
        for (at, cell) in sheet.cells.iter().filter(|(_, cell)| coded(&cell.value)) {
            let is = now.value(at).scalar();
            if is != cell.value
                && in_file(is) == in_file(cell.value.clone())
                && let Some(compared) = compared.to_mut().sheet_mut(index)
            {
                compared.set_cell(at, Cell { value: Value::Error(CellError::Null), ..cell.clone() });
            }
        }
    }
    compared
}

/// Whether `wb` is still `base`; a sheet that is the same one is not looked into.
pub fn unchanged(base: &Workbook, wb: &Workbook) -> bool {
    let alike = |(a, b): (&Arc<Sheet>, &Arc<Sheet>)| Arc::ptr_eq(a, b) || a == b && !rules_exchanged(&a.cond_formats, &b.cond_formats);
    base.sheets.len() == wb.sheets.len() && base.sheets.iter().zip(&wb.sheets).all(alike) && {
        let bare = |wb: &Workbook| Workbook { sheets: Vec::new(), ..wb.clone() };
        bare(base) == bare(wb)
    }
}

/// Whether the package is of the strict form of the standard, whose parts are not written like ours.
fn strict(parts: &Parts) -> bool {
    relationships(parts, "").iter().any(|rel| rel.ty.contains("purl.oclc.org"))
}

/// The file's parts, those of the workbook with the names of the elements as this kit writes them:
/// some programs give all of them a prefix (`x:row`). What none of the changes touches is still the
/// file's own.
fn plainly_named(original: &Parts, names: &Names) -> Parts {
    let mut out = original.clone();
    let of_workbook = |role: &Role| matches!(role, Role::Workbook | Role::Styles | Role::Strings | Role::Sheet(_) | Role::Table(_));
    for name in names.of(of_workbook).iter().filter_map(|name| original.spelled(name)) {
        if let Some(text) = original.get(name).and_then(|bytes| std::str::from_utf8(bytes).ok()).and_then(crate::xml::without_prefix) {
            out.put(name, text.into_bytes());
        }
    }
    out
}

/// Whether the two writings differ in more than the workbook's properties.
fn edited(before: &Parts, now: &Parts, names: &Names) -> bool {
    let of_properties = names.of(|role| matches!(role, Role::Core | Role::App | Role::Custom));
    let own = |name: &str| of_properties.contains(&normalize(name)) || name == CONTENT_TYPES || name == "_rels/.rels";
    before.names().chain(now.names()).any(|name| !own(name) && before.get(name) != now.get(name))
}

/// `parts` without those called `gone`, which only the part `holder` leads to.
fn without(parts: &Parts, holder: &str, gone: &BTreeSet<String>) -> Parts {
    let mut out = parts.clone();
    for name in gone {
        out.take(name);
        out.take(&relationships_of(name));
    }
    let (dir, _) = split_dir(holder);
    let leads = |el: &Element| el.attr("Target").is_some_and(|target| gone.contains(&normalize(&resolve(dir, target))));
    let tells = |el: &Element| el.attr("PartName").is_some_and(|name| gone.contains(&normalize(name)));
    let lists: [(String, &dyn Fn(&Element) -> bool); 2] = [(relationships_of(holder), &leads), (CONTENT_TYPES.to_owned(), &tells)];
    for (name, is_gone) in lists {
        let list = out.get(&name).and_then(|bytes| std::str::from_utf8(bytes).ok()).and_then(|text| tree::parse(text).ok());
        let Some(mut list) = list else { continue };
        list.root.children.retain(|node| !matches!(node, Node::Element(el) if is_gone(el)));
        out.put(&name, tree::write(&list).into_bytes());
    }
    out
}

/// The tables of the file that the numbers in its cells point into, those that go on.
struct Tables {
    /// What the writing goes by, until it is taken.
    over: Over,
    strings: Strings,
    /// Which of them the workbook writes itself, with all that points into them.
    own_formats: bool,
    own_strings: bool,
    own_metadata: bool,
    /// The workbook as it was read named cells for its charts that the file has no name for.
    own_names: bool,
}

impl Tables {
    /// Those of the file `original`, for writing `base` and `wb`; `metadata`: its metadata may go on.
    fn of(original: &Parts, names: &Names, base: &Workbook, wb: &Workbook, metadata: bool) -> Tables {
        let bytes = |role: &Role| names.get(role).and_then(|name| original.get(name)).cloned();
        let bags = names.get(&Role::Bags).is_some();
        let formats = bytes(&Role::Styles)
            .filter(|_| same_styles(base, wb))
            .and_then(|bytes| Formats::of_file(bytes, &names.formats, &names.dxfs, bags))
            .filter(|formats| wb.styles.iter().all(|(_, style)| formats.fits(style)));
        let strings = match bytes(&Role::Strings) {
            Some(bytes) => names.strings.as_ref().and_then(|items| Strings::of_file(bytes, items)),
            None => Some(Strings::default()),
        };
        let root = bytes(&Role::Metadata).filter(|_| metadata).and_then(|bytes| crate::xml::parse(&bytes).ok());
        let metadata = root.map(|root| Metadata { pictures: names.pictures.clone(), dynamic: crate::richdata::dynamic_number(&root) });
        // One new to the file has no metadata there, and one that is gone is not to stay in it.
        let pictures = |wb: &Workbook| wb.sheets.iter().flat_map(|sheet| sheet.cell_pictures.values().cloned()).collect::<Vec<_>>();
        let (had, has) = (pictures(base), pictures(wb));
        let goes_on = |file: &Metadata| has.iter().all(|one| file.picture(one).is_some()) && had.iter().all(|one| has.contains(one));
        let metadata = metadata.filter(goes_on);
        let hang = |kinds: &[&str]| -> Vec<(String, String)> {
            let all = relationships(original, names.get(&Role::Workbook).unwrap_or_default());
            let own = |rel: &Related| !rel.external && original.get(&rel.target).is_some() && kinds.iter().any(|kind| rel.is(kind));
            all.into_iter().filter(own).map(|rel| (rel.ty, rel.target)).collect()
        };
        let bags = bags && formats.is_some();
        let mut parts = if metadata.is_some() { hang(METADATA) } else { Vec::new() };
        if bags {
            parts.extend(hang(&["FeaturePropertyBag"]));
        }
        Tables {
            own_formats: formats.is_none(),
            own_strings: strings.is_none(),
            own_metadata: metadata.is_none() && names.get(&Role::Metadata).is_some(),
            own_names: false,
            strings: strings.unwrap_or_default(),
            over: Over { formats, named: base.cell_styles.iter().map(|(name, _)| name.clone()).collect(), metadata, bags, parts, ..Over::default() },
        }
    }

    /// A package to write by them.
    fn out(&mut self, names: &Names) -> Out {
        let over = Over { names: names.clone(), ..std::mem::take(&mut self.over) };
        Out { strings: std::mem::take(&mut self.strings), chart_names: names.chart_names.clone(), over: Some(over), ..Out::default() }
    }

    /// The parts that must be Kition's own: a table it writes itself or added to, and all that
    /// points into one it writes itself.
    fn own(&self, out: &Out, over: &Over) -> BTreeSet<String> {
        let mut own = BTreeSet::new();
        let mut add = |wanted: &dyn Fn(&Role) -> bool| own.extend(over.names.of(wanted));
        if self.own_formats {
            add(&|role| matches!(role, Role::Styles | Role::Sheet(_) | Role::Table(_) | Role::Pivot(_)));
        }
        if self.own_strings {
            add(&|role| matches!(role, Role::Strings | Role::Sheet(_)));
        }
        if self.own_metadata {
            add(&|role| matches!(role, Role::Workbook | Role::Sheet(_)));
        }
        if self.own_names {
            add(&|role| *role == Role::Workbook);
        }
        if out.strings.added() {
            add(&|role| *role == Role::Strings);
        }
        if over.formats.as_ref().is_some_and(Formats::added) {
            add(&|role| *role == Role::Styles);
        }
        own
    }
}

/// Whether the styles of `wb` are those of `base` but for named ones after the others: only then can
/// the file's go on.
fn same_styles(base: &Workbook, wb: &Workbook) -> bool {
    let named = |wb: &Workbook, name: &str| {
        let style = wb.cell_styles.iter().find(|(own, _)| own == name).map(|(_, style)| style.clone());
        (style, wb.cell_style_info.get(name).cloned())
    };
    base.styles.get(StyleId::DEFAULT) == wb.styles.get(StyleId::DEFAULT)
        && base.table_styles == wb.table_styles
        && base.palette == wb.palette
        && base.extensions.styles == wb.extensions.styles
        && base.cell_styles.iter().all(|(name, _)| named(base, name) == named(wb, name))
}

/// A relationship of a part of the file.
struct Related {
    ty: String,
    /// The part it leads to, or the address outside the package.
    target: String,
    external: bool,
}

impl Related {
    fn is(&self, kind: &str) -> bool {
        self.ty.rsplit('/').next().is_some_and(|own| own.eq_ignore_ascii_case(kind))
    }
}

/// The name of the part with the relationships of `part`.
fn relationships_of(part: &str) -> String {
    let (dir, file) = split_dir(part);
    if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") }
}

/// The part whose relationships the part `name` holds; `None` for a part that holds none.
fn owner_of(name: &str) -> Option<String> {
    let (dir, file) = split_dir(name);
    let file = file.strip_suffix(".rels")?;
    let dir = dir.strip_suffix("_rels")?.trim_end_matches('/');
    Some(if dir.is_empty() { file.to_owned() } else { format!("{dir}/{file}") })
}

fn relationships(parts: &Parts, part: &str) -> Vec<Related> {
    let root = parts.get(&relationships_of(part)).and_then(|bytes| crate::xml::parse(bytes).ok()).unwrap_or_default();
    let (dir, _) = split_dir(part);
    let one = |rel: &El| {
        let external = rel.attr("TargetMode").is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
        let target = rel.attr("Target")?;
        let target = if external { target.to_owned() } else { resolve(dir, target) };
        Some(Related { ty: rel.attr("Type")?.to_owned(), target, external })
    };
    root.kids("Relationship").filter_map(one).collect()
}

/// `parts` and all they lead to in the package.
fn led_to(package: &Parts, parts: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut queue: Vec<String> = parts.collect();
    while let Some(part) = queue.pop() {
        let Some(name) = package.spelled(&part).filter(|_| seen.insert(normalize(&part))) else { continue };
        out.push(name.to_owned());
        queue.extend(relationships(package, &part).into_iter().filter(|rel| !rel.external).map(|rel| rel.target));
    }
    out
}

/// What the table of content types says its parts are.
struct Types {
    defaults: HashMap<String, String>,
    overrides: HashMap<String, String>,
}

impl Types {
    fn read(parts: &Parts) -> Types {
        let root = parts.get(CONTENT_TYPES).and_then(|bytes| crate::xml::parse(bytes).ok()).unwrap_or_default();
        let all = |kind: &str, named: &str| -> HashMap<String, String> {
            root.kids(kind).filter_map(|el| Some((normalize(el.attr(named)?), el.attr("ContentType")?.to_owned()))).collect()
        };
        Types { defaults: all("Default", "Extension"), overrides: all("Override", "PartName") }
    }

    fn of(&self, name: &str) -> Option<&String> {
        self.overrides.get(&normalize(name)).or_else(|| self.defaults.get(&extension(name)))
    }
}

fn extension(name: &str) -> String {
    split_dir(name).1.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default()
}

/// The parts written into `out`, each called what the file `original` calls it, and `out` without
/// them. A new part takes a name no part has; a picture that is another one now is a new part.
fn placed(mut out: Out, original: &Parts) -> Result<(Parts, Out), IoError> {
    let mut over = out.over.take().unwrap_or_default();
    let names = &mut over.names;
    let types = Types::read(original);
    let live: HashSet<Role> = out.roles.values().cloned().collect();
    // What each part is called now, by what the writer called it.
    let mut is: HashMap<String, String> = HashMap::new();
    let mut put: Vec<(String, original::Bytes, String)> = Vec::new();
    let mut given: HashMap<String, original::Bytes> = HashMap::new();
    for (name, part) in std::mem::take(&mut out.copies) {
        is.insert(name, original.spelled(&part).unwrap_or(&part).to_owned());
    }
    let copied = led_to(original, is.values().cloned());
    for part in &copied {
        let Some(bytes) = original.get(part) else { continue };
        given.insert(normalize(part), bytes.clone());
        put.push((part.clone(), bytes.clone(), types.of(part).map_or("application/octet-stream", String::as_str).to_owned()));
    }
    let overrides: HashMap<String, String> = std::mem::take(&mut out.overrides).into_iter().map(|(name, kind)| (normalize(&name), kind)).collect();
    let mut related = Vec::new();
    let mut merged = HashSet::new();
    for (as_written, bytes) in std::mem::take(&mut out.parts) {
        if as_written.ends_with(".rels") {
            related.push((as_written, bytes));
            continue;
        }
        let content_type = overrides.get(&normalize(&as_written)).or_else(|| out.defaults.get(&extension(&as_written))).cloned().unwrap_or_default();
        let role = out.roles.get(&as_written).cloned().unwrap_or_else(|| Role::Other(as_written.clone()));
        let like = if let Role::Kept(name) = &role { name.clone() } else { as_written.clone() };
        let theirs = |name: &str| original.get(name).is_some_and(|own| **own == bytes);
        let known = names.get(&role).map(str::to_owned).or_else(|| (matches!(role, Role::Kept(_)) && theirs(&like)).then(|| like.clone()));
        let name = match known {
            Some(name) => match given.get(&normalize(&name)) {
                Some(own) if role.verbatim() && **own == bytes => {
                    merged.insert(as_written.clone());
                    is.insert(as_written, name);
                    continue;
                }
                None if !role.verbatim() || original.get(&name).is_none() || theirs(&name) => name,
                None => names.add(&role, &like),
                // Two objects are one part in the file: the second gets a part of its own.
                Some(_) => {
                    let other = Role::Other(as_written.clone());
                    let known = names.get(&other).map(str::to_owned).filter(|name| !given.contains_key(&normalize(name)));
                    known.unwrap_or_else(|| names.add(&other, &like))
                }
            },
            None => match names.inherit(&role, &like, &live) {
                Some(name) => {
                    over.other.insert(normalize(&name));
                    name
                }
                None => names.add(&role, &like),
            },
        };
        let bytes = Arc::new(bytes);
        given.insert(normalize(&name), bytes.clone());
        is.insert(as_written, name.clone());
        put.push((name, bytes, content_type));
    }
    let mut defaults = std::mem::take(&mut out.defaults);
    let mut table = String::new();
    for (name, _, content_type) in &put {
        let extension = extension(name);
        // What the file says of all parts of an extension goes on; Kition says it of its own by name.
        if types.defaults.get(&extension) == Some(content_type) {
            defaults.entry(extension.clone()).or_insert_with(|| content_type.clone());
        }
        if defaults.get(&extension) != Some(content_type) || extension.is_empty() {
            let _ = write!(table, "<Override PartName=\"/{}\" ContentType=\"{}\"/>", esc_attr(name), esc_attr(content_type));
        }
    }
    let defaults: String = defaults
        .iter()
        .filter(|(extension, _)| !extension.is_empty())
        .map(|(extension, kind)| format!("<Default Extension=\"{}\" ContentType=\"{}\"/>", esc_attr(extension), esc_attr(kind)))
        .collect();
    let mut all: Vec<(String, original::Bytes)> = put.into_iter().map(|(name, bytes, _)| (name, bytes)).collect();
    // Their relationships, to the parts as they are called now.
    let called: HashMap<String, String> = is.iter().map(|(as_written, name)| (normalize(as_written), name.clone())).collect();
    for (as_written, bytes) in related {
        let Some(owner) = owner_of(&as_written).filter(|owner| !merged.contains(owner)) else { continue };
        let owner_is = if owner.is_empty() { "" } else { called.get(&normalize(&owner)).map_or(owner.as_str(), String::as_str) };
        let ((from, _), (to, _)) = (split_dir(&owner), split_dir(owner_is));
        let mut rels = Rels::default();
        for rel in crate::xml::parse(&bytes)?.kids("Relationship") {
            let (Some(id), Some(ty), Some(target)) = (rel.attr("Id"), rel.attr("Type"), rel.attr("Target")) else { continue };
            let external = rel.attr("TargetMode").is_some();
            let target = if external {
                target.to_owned()
            } else {
                let part = resolve(from, target);
                relative(to, called.get(&normalize(&part)).unwrap_or(&part))
            };
            rels.add_kept(id, ty, &target, external);
        }
        all.push((relationships_of(owner_is), Arc::new(rels.xml().into_bytes())));
    }
    for part in &copied {
        let name = relationships_of(part);
        if let Some(bytes) = original.get(&name) {
            all.push((original.spelled(&name).unwrap_or(&name).to_owned(), bytes.clone()));
        }
    }
    all.sort_by_key(|(name, _)| rank(name));
    let mut parts = Parts::default();
    let table = format!("{XML_DECL}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">{defaults}{table}</Types>");
    parts.put(CONTENT_TYPES, table.into_bytes());
    for (name, bytes) in all {
        parts.put(&name, bytes);
    }
    out.over = Some(over);
    Ok((parts, out))
}

/// Whether a cell names a shared string, as far as that can be told.
fn names_strings(parts: &Parts) -> bool {
    sheets_of(parts).any(|(_, sheet)| numbers::strings_of(sheet).is_none_or(|items| !items.is_empty()))
}

/// The parts of a package that hold cells.
fn sheets_of(parts: &Parts) -> impl Iterator<Item = (&str, &[u8])> {
    let holds = |bytes: &[u8]| bytes.windows(b"sheetData".len()).any(|at| at == b"sheetData");
    parts.names().filter_map(move |name| parts.get(name).map(|bytes| (name, bytes.as_slice())).filter(|(_, bytes)| holds(bytes)))
}

/// Empties the shared strings that only the workbook as it was read had (`before`, and not `now`): a
/// text someone took out is not left in the file. The numbers of those emptied.
fn blanked(parts: &mut Parts, names: &Names, before: &HashSet<u32>, now: &HashSet<u32>) -> HashSet<u32> {
    let mut gone: HashSet<u32> = before.difference(now).copied().collect();
    let Some((name, strings)) = names.get(&Role::Strings).and_then(|name| Some((name.to_owned(), parts.get(name)?.clone()))) else {
        return HashSet::new();
    };
    for (_, sheet) in sheets_of(parts).filter(|(part, _)| *part != name) {
        if gone.is_empty() {
            return gone;
        }
        match numbers::strings_of(sheet) {
            Some(own) => gone.retain(|at| !own.contains(at)),
            None => return HashSet::new(),
        }
    }
    match numbers::without_items(&strings, &gone).filter(|_| !gone.is_empty()) {
        Some(bytes) => {
            parts.put(&name, bytes);
            gone
        }
        None => HashSet::new(),
    }
}
