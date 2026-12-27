//! What the worksheets, tables and drawings and the workbook part are made of, for
//! [`kition_office_core::merge`]: a sheet that changed keeps what nobody changed in it. The orders are
//! those of the schema (ECMA-376 part 1).
//!
//! Some of a sheet stands for more than the element it is in: a formula said in another cell, a rule
//! that has its other half among the extensions, all that names cells when rows moved. [`sheet`] says
//! those the way this kit does in the file's text, before anything is merged into it; [`table`] and
//! [`drawing`] do the same for theirs.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use kition_office_core::merge::{Grammar, Tag, elements_in};
use kition_sheet_core::{CellRef, MAX_COLS, RangeRef};
use kition_sheet_formula::adjust::{Axis, Became, Edit, adjust_range, follow};
use kition_sheet_formula::given;

use crate::xml::{esc, esc_attr, unescape};

mod sparklines;
pub(crate) use sparklines::sparklines;

/// The grammar of a part of the content type `content_type`; `None` where it is taken as a whole.
pub(crate) fn of(content_type: &str) -> Option<&'static Grammar> {
    if content_type == "application/vnd.openxmlformats-officedocument.drawing+xml" {
        return Some(&*DRAWING);
    }
    let ours = content_type.contains("spreadsheetml") || content_type.starts_with("application/vnd.ms-excel");
    let known = [".worksheet+xml", ".main+xml", ".table+xml"].iter().any(|kind| content_type.ends_with(kind));
    (ours && known).then_some(&*GRAMMAR)
}

static GRAMMAR: LazyLock<Grammar> = LazyLock::new(|| {
    Grammar::new()
        .props("worksheet sheetPr pageSetUpPr sheetViews sheetView pane selection sheetFormatPr printOptions pageMargins pageSetup headerFooter extLst")
        .props("workbook workbookPr bookViews workbookView calcPr definedNames")
        .props("autoFilter table tableColumns tableColumn tableStyleInfo")
        .sorted("sheetData row", "r")
        .values("definedName")
        .single("sheetPr pageSetUpPr printOptions pageSetup headerFooter")
        .last("extLst")
        // Either says how wide a column is that says nothing of it.
        .together("sheetFormatPr", "baseColWidth defaultColWidth")
        .keys("sheetView", "workbookViewId")
        .keys("selection", "pane")
        .keys("definedName", "name localSheetId")
        .keys("ext", "uri")
        .keys("filterColumn", "colId")
        .order("autoFilter", "filterColumn sortState extLst")
        .order("table", "autoFilter sortState tableColumns tableStyleInfo extLst")
        .order("tableColumn", "calculatedColumnFormula totalsRowFormula xmlColumnPr extLst")
        .order("worksheet", "sheetPr dimension sheetViews sheetFormatPr cols sheetData sheetCalcPr sheetProtection protectedRanges scenarios autoFilter sortState dataConsolidate customSheetViews mergeCells phoneticPr conditionalFormatting dataValidations hyperlinks printOptions pageMargins pageSetup headerFooter rowBreaks colBreaks customProperties cellWatches ignoredErrors smartTags drawing legacyDrawing legacyDrawingHF drawingHF picture oleObjects controls mc:AlternateContent webPublishItems tableParts extLst")
        .order("sheetPr", "tabColor outlinePr pageSetUpPr")
        .order("sheetView", "pane selection pivotSelection extLst")
        .order("headerFooter", "oddHeader oddFooter evenHeader evenFooter firstHeader firstFooter")
        .order("workbook", "fileVersion fileSharing workbookPr mc:AlternateContent xr:revisionPtr workbookProtection bookViews sheets functionGroups externalReferences definedNames calcPr oleSize customWorkbookViews pivotCaches smartTagPr smartTagTypes webPublishing fileRecoveryPr webPublishObjects extLst")
});

/// A group is taken whole: what is in it stands where the group's own measures say.
static DRAWING: LazyLock<Grammar> = LazyLock::new(|| {
    let anchors = "xdr:twoCellAnchor xdr:oneCellAnchor xdr:absoluteAnchor";
    let looks = "a:xfrm a:custGeom a:prstGeom a:noFill a:solidFill a:gradFill a:blipFill a:pattFill a:grpFill a:ln a:effectLst a:effectDag a:scene3d a:sp3d a:extLst";
    Grammar::drawing()
        .lists("xdr:txBody")
        .props("xdr:wsDr xdr:sp xdr:pic xdr:graphicFrame xdr:cxnSp")
        .props(anchors)
        .props("xdr:nvSpPr xdr:nvPicPr xdr:nvGraphicFramePr xdr:nvCxnSpPr xdr:cNvPr xdr:cNvSpPr xdr:cNvPicPr xdr:cNvCxnSpPr xdr:spPr xdr:blipFill a:blip")
        .objects("a:graphic")
        .ends("xdr:sp xdr:pic xdr:graphicFrame xdr:cxnSp xdr:grpSp")
        .single("xdr:nvSpPr xdr:nvPicPr xdr:nvGraphicFramePr xdr:nvCxnSpPr xdr:cNvPr xdr:spPr xdr:blipFill xdr:style xdr:txBody")
        // The kit has no names for them and counts: `Picture 2`.
        .volatile("xdr:cNvPr", "name")
        .identity("xdr:sp xdr:pic xdr:graphicFrame xdr:cxnSp xdr:grpSp mc:AlternateContent", "xdr:cNvPr", "id")
        .identity(anchors, "xdr:cNvPr", "id")
        .choice(anchors)
        .order(anchors, "xdr:pos xdr:from xdr:to xdr:ext xdr:sp xdr:grpSp xdr:graphicFrame xdr:cxnSp xdr:pic mc:AlternateContent xdr:clientData")
        .order("xdr:sp", "xdr:nvSpPr xdr:spPr xdr:style xdr:txBody")
        .order("xdr:cxnSp", "xdr:nvCxnSpPr xdr:spPr xdr:style")
        .order("xdr:pic", "xdr:nvPicPr xdr:blipFill xdr:spPr xdr:style")
        .order("xdr:graphicFrame", "xdr:nvGraphicFramePr xdr:xfrm a:graphic")
        .order("xdr:blipFill", "a:blip a:srcRect a:tile a:stretch")
        .order("xdr:spPr", looks)
});

/// A part, with the elements in its root.
struct Part<'a> {
    text: &'a str,
    root: Tag<'a>,
    all: Vec<Tag<'a>>,
}

impl<'a> Part<'a> {
    fn of(text: &'a str, root: &str) -> Option<Part<'a>> {
        let root = elements_in(text, 0..text.len()).into_iter().find(|tag| tag.name == root)?;
        Some(Part { text, root, all: elements_in(text, root.inside()) })
    }
    fn first(&self, name: &str) -> Option<&Tag<'a>> {
        self.all.iter().find(|tag| tag.name == name)
    }
    fn inside(&self, tag: &Tag<'a>) -> Vec<Tag<'a>> {
        elements_in(self.text, tag.inside())
    }
    fn said(&self, tag: &Tag<'a>) -> &'a str {
        self.text.get(tag.whole()).unwrap_or_default()
    }
    /// Where a piece of the text stands in it.
    fn place(&self, piece: &str) -> Range<usize> {
        let at = (piece.as_ptr() as usize).saturating_sub(self.text.as_ptr() as usize);
        at..at + piece.len()
    }
    /// The elements in `place` that have one of `names`, however deep.
    fn deep(&self, place: Range<usize>, names: &[&str]) -> Vec<Tag<'a>> {
        let (mut out, mut left) = (Vec::new(), vec![(place, 0)]);
        while let Some((place, depth)) = left.pop() {
            for tag in elements_in(self.text, place) {
                if names.contains(&tag.name) {
                    out.push(tag);
                }
                if depth < MAX_DEPTH {
                    left.push((tag.inside(), depth + 1));
                }
            }
        }
        out
    }
    /// How `tag` names cells, with all that is in it.
    fn naming(&self, tag: &Tag<'a>, depth: usize) -> Naming {
        let head = self.text.get(tag.whole().start..tag.inside().start).unwrap_or_default();
        let own = |(name, value): (&str, &str)| match may_name(value) && !name.starts_with("xmlns") && !name.starts_with("r:") {
            true if RANGES.contains(&name) || VIEWED.contains(&name) => Naming::Known,
            true => Naming::Other,
            false => Naming::None,
        };
        let children = self.inside(tag);
        let text = self.text.get(tag.inside()).filter(|text| children.is_empty() && may_name(text));
        let text = text.map(|_| if matches!(local(tag.name), "f" | "sqref") { Naming::Known } else { Naming::Other });
        let inside = children.iter().map(|child| if depth < MAX_DEPTH { self.naming(child, depth + 1) } else { Naming::Other });
        crate::xml::attributes(head).into_iter().map(own).chain(text).chain(inside).max().unwrap_or(Naming::None)
    }
    /// Those of `among` called `name`, as they are written.
    fn named(&self, among: &[Tag<'a>], name: &str) -> Vec<&'a str> {
        among.iter().filter(|tag| tag.name == name).map(|tag| self.said(tag)).collect()
    }
    /// The cells of a sheet whose places are `wanted`, as they are written.
    fn cells(&self, wanted: &HashSet<&str>) -> HashMap<&'a str, &'a str> {
        let rows = self.first("sheetData").map(|data| self.inside(data)).unwrap_or_default();
        let cells = rows.iter().flat_map(|row| self.inside(row));
        cells.filter_map(|cell| Some((cell.attribute("r").filter(|at| wanted.contains(at))?, self.said(&cell)))).collect()
    }
}

/// How deep in a part anything is looked for: a merge goes no deeper either.
const MAX_DEPTH: usize = 128;

/// Attributes that name cells wherever they stand, as [`Moves::follow`] takes them to be: a range, and the
/// cell that a view stands on.
const RANGES: [&str; 4] = ["ref", "sqref", "r", "sourceRef"];
const VIEWED: [&str; 2] = ["activeCell", "topLeftCell"];

/// Whether an element that this kit has no words for names cells.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Naming {
    /// Nothing in it can be a place: no number, and none of the signs of an address.
    None,
    /// Where [`Moves::follow`] looks for them, and nowhere else.
    Known,
    /// It has a number somewhere else, which may be that of a row.
    Other,
}

/// Whether `value`, an attribute's or a text, may name a cell. The number of an object is none.
fn may_name(value: &str) -> bool {
    let value = value.trim();
    let id = value.len() == 38 && value.starts_with('{') && value.ends_with('}');
    !id && value.contains(|c: char| c.is_ascii_digit() || matches!(c, ':' | '!' | '$'))
}

/// The three parts of a merge whose root is `root`: the file's, and this kit's as it was read and as
/// it is. `None` where one of them is no such part, or where the file has something under a prefix
/// that this kit writes without one: the two would stand beside each other.
fn three<'a>(texts: [&'a str; 3], root: &str) -> Option<[Part<'a>; 3]> {
    let [theirs, was, is] = texts.map(|text| Part::of(text, root));
    let (theirs, was, is) = (theirs?, was?, is?);
    let ours: HashSet<&str> = was.all.iter().chain(&is.all).map(|tag| tag.name).collect();
    let twice = theirs.all.iter().any(|tag| tag.name.contains(':') && ours.contains(local(tag.name)));
    (!twice).then_some([theirs, was, is])
}

/// What is written in the place of pieces of a text.
#[derive(Default)]
struct Instead(Vec<(Range<usize>, String)>);

impl Instead {
    fn put(&mut self, at: Range<usize>, text: &str) {
        self.0.push((at, text.to_owned()));
    }
    /// The value `said` of an attribute in `file` is `now`, whose escapes are for one in double quotes.
    fn value(&mut self, file: &Part<'_>, said: &str, now: &str) {
        let at = file.place(said);
        let single = at.start.checked_sub(1).and_then(|quote| file.text.as_bytes().get(quote)) == Some(&b'\'');
        self.put(at, &if single { now.replace('\'', "&apos;") } else { now.to_owned() });
    }
    /// All elements called `name` in the root of `file` are those of `base`.
    fn all(&mut self, file: &Part<'_>, base: &Part<'_>, name: &str) {
        let mut text = base.named(&base.all, name).concat();
        for tag in file.all.iter().filter(|tag| tag.name == name) {
            self.0.push((tag.whole(), std::mem::take(&mut text)));
        }
    }
    /// The number in `attribute` of an element of `file` is written as this kit does, without zeros
    /// before it.
    fn number(&mut self, file: &Part<'_>, tag: &Tag<'_>, attribute: &str) {
        let Some(said) = tag.attribute(attribute) else { return };
        if let Some(number) = number(said).map(|number| number.to_string()).filter(|number| number != said) {
            self.put(file.place(said), &number);
        }
    }
    /// `text` with all of them, but for those within another.
    fn within(self, text: &str) -> String {
        self.piece(text, 0..text.len())
    }
    /// The same of the piece of `text` at `place`, with those of them that are in it.
    fn piece(&self, text: &str, place: Range<usize>) -> String {
        let mut all: Vec<&(Range<usize>, String)> = self.0.iter().filter(|(at, _)| place.start <= at.start && at.end <= place.end).collect();
        all.sort_by_key(|(at, _)| at.start);
        let mut out = String::with_capacity(place.len());
        let mut done = place.start;
        for (at, new) in all {
            if at.start < done {
                continue;
            }
            out.push_str(text.get(done..at.start).unwrap_or_default());
            out.push_str(new);
            done = at.end;
        }
        out.push_str(text.get(done..place.end).unwrap_or_default());
        out
    }
}

/// The controls and the objects in a sheet, which are told apart by their order alone.
const FORMS: &str = "mc:AlternateContent";

/// A name without its prefix.
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn number(said: &str) -> Option<u32> {
    said.trim().parse().ok()
}

/// What went into the rows and columns of a sheet and out of them since the file.
#[derive(Clone, Copy)]
pub(crate) struct Moves<'a> {
    /// The name the sheet has in the file.
    pub(crate) sheet: &'a str,
    /// One after the other; `None` where it is not known.
    pub(crate) edits: Option<&'a [Edit]>,
    /// The sheets of the file, in its order.
    pub(crate) book: &'a [Became<'a>],
}

impl Moves<'_> {
    /// The same, knowing that the cells of the sheet are written as they were (`same`): then nothing
    /// moved but what is known to.
    fn seen(self, same: bool) -> Self {
        Moves { edits: self.edits.or(same.then_some(&[])), ..self }
    }
    fn none(self) -> bool {
        self.edits.is_some_and(<[Edit]>::is_empty)
    }
    /// Whether a formula of the sheet names what it did, of its own cells and of other sheets, as far as
    /// is known.
    pub(crate) fn still(self) -> bool {
        self.none() && self.book.iter().all(Became::same)
    }
    /// A list of ranges as they are now; `None` when all of their cells are gone.
    fn ranges(self, list: &str) -> Option<String> {
        if self.none() {
            return Some(list.to_owned());
        }
        let now = |said: &str| {
            let Some(range) = RangeRef::parse(said) else { return Some(said.to_owned()) };
            self.edits?.iter().try_fold(range, adjust_range).map(|range| range.a1())
        };
        let left: Vec<String> = list.split_whitespace().filter_map(now).collect();
        (!left.is_empty()).then(|| left.join(" "))
    }
    /// Whether a filter over the cells `to` is the one that the file has over `at`: its header is where
    /// the header of that one went. `None` where it is not known where that is.
    fn same_filter(self, at: &str, to: &str) -> Option<bool> {
        let (edits, at, to) = (self.edits?, RangeRef::parse(at)?, RangeRef::parse(to)?);
        let now = edits.iter().try_fold(at, adjust_range);
        Some(now.is_some_and(|now| (now.start, now.end.col) == (to.start, to.end.col)))
    }
    /// A cell that a view stands on: the one there now where it is gone.
    fn cell(self, said: &str) -> String {
        let Some(cell) = CellRef::parse(said) else { return said.to_owned() };
        let now = |cell: CellRef, edit: &Edit| match (adjust_range(RangeRef::cell(cell), edit), edit) {
            (Some(range), _) => range.start,
            (None, Edit::Delete { axis: Axis::Rows, at, .. }) => CellRef::new(*at, cell.col),
            (None, Edit::Delete { axis: Axis::Cols, at, .. }) => CellRef::new(cell.row, *at),
            _ => cell,
        };
        self.edits.unwrap_or_default().iter().fold(cell, now).a1()
    }
    /// A formula of the sheet, as it is written; `None` where it cannot be read, and so not followed.
    fn formula(self, said: &str) -> Option<String> {
        let Ok(read) = kition_sheet_formula::parse(&unescape(said)) else { return self.none().then(|| said.to_owned()) };
        self.edits?;
        let now = follow(read.clone(), self.sheet, self.book);
        Some(if now == read { said.to_owned() } else { esc(&crate::fmla::expr_to_file(now, &given::unknown)) })
    }
    /// Writes the formulas of `rule`, a rule of a conditional format, as they are now: those it asks,
    /// and those that are the limits of a scale, a bar or icons. One that cannot be followed stays.
    fn asks(self, part: &Part<'_>, rule: &Tag<'_>, instead: &mut Instead) {
        if self.edits.is_none() || self.still() {
            return;
        }
        for formula in part.deep(rule.inside(), &["formula", "xm:f"]) {
            let said = part.text.get(formula.inside()).unwrap_or_default();
            if let Some(now) = self.formula(said).filter(|now| now != said) {
                instead.put(formula.inside(), &now);
            }
        }
        for limit in part.deep(rule.inside(), &["cfvo"]).iter().filter(|limit| limit.attribute("type") == Some("formula")) {
            let Some(said) = limit.attribute("val") else { continue };
            if let Some(now) = self.formula(said).filter(|now| now != said) {
                instead.value(part, said, &esc_attr(&unescape(&now)));
            }
        }
    }

    /// Writes what `tag` names as it is now: the cells and the formulas in it, however deep. Whether
    /// anything of it is left.
    fn follow(self, part: &Part<'_>, tag: &Tag<'_>, depth: usize, instead: &mut Instead) -> bool {
        if self.edits.is_none() {
            return false;
        }
        if self.still() {
            return true;
        }
        let mut put = |at: Range<usize>, said: &str, now: String| {
            if now != said {
                instead.put(at, &now);
            }
        };
        for said in RANGES.iter().filter_map(|name| tag.attribute(name)) {
            let Some(now) = self.ranges(said) else { return false };
            put(part.place(said), said, now);
        }
        for said in VIEWED.iter().filter_map(|name| tag.attribute(name)) {
            put(part.place(said), said, self.cell(said));
        }
        let children = part.inside(tag);
        if children.is_empty() {
            let said = part.text.get(tag.inside()).unwrap_or_default();
            let now = match local(tag.name) {
                "sqref" => self.ranges(said),
                "f" => self.formula(said),
                _ => return true,
            };
            let Some(now) = now else { return false };
            put(tag.inside(), said, now);
        }
        for child in children.iter().filter(|_| depth < MAX_DEPTH) {
            if self.follow(part, child, depth + 1, instead) {
                continue;
            }
            // What has no cells and no formula any more goes with them.
            if matches!(local(child.name), "sqref" | "f") {
                return false;
            }
            instead.put(child.whole(), "");
        }
        true
    }
}

/// The sheet of the file, the first of `texts`, so that what differs between the other two, the
/// writings of it as it was read and as it is, can be merged into it; `None` where it cannot.
/// `moves`: what went in and out of its rows and columns. What names its cells follows them; where
/// nothing is known of them, it is what this kit writes, and the rest is the file's still.
pub(crate) fn sheet(texts: [&str; 3], moves: Moves<'_>) -> Option<String> {
    let [theirs, was, is] = three(texts, "worksheet")?;
    let same = |name: &str| was.named(&was.all, name) == is.named(&is.all, name);
    if !same(FORMS) && theirs.named(&theirs.all, FORMS).len() != was.named(&was.all, FORMS).len() {
        return None;
    }
    let mut instead = Instead::default();
    let cells = same("sheetData") && same("cols");
    let moves = moves.seen(cells);
    let stays = cells || moves.none();
    if stays {
        shared_formulas(&theirs, &was, &is, &mut instead)?;
    } else {
        for name in ["sheetData", "cols"] {
            instead.all(&theirs, &was, name);
        }
    }
    for tag in theirs.all.iter().filter(|tag| ["customSheetViews", "smartTags", "webPublishItems"].contains(&tag.name)) {
        if !moves.follow(&theirs, tag, 0, &mut instead) {
            instead.put(tag.whole(), "");
        }
    }
    // The rules are numbered through all of them; the file's come back into them ([`rules`]).
    if !same("conditionalFormatting") {
        instead.all(&theirs, &was, "conditionalFormatting");
    }
    pieces(&theirs, &was, &is, &mut instead);
    panes(&theirs, &was, &is, &mut instead);
    filter(&theirs, &was, &is, Some(moves), &mut instead);
    if let Some(list) = theirs.first("extLst") {
        let validations = same("dataValidations");
        let mut own = was.first("extLst").map(|list| was.inside(list)).unwrap_or_default();
        let (mut all, mut any) = (Vec::new(), false);
        for ext in theirs.inside(list) {
            let inside = theirs.inside(&ext);
            let holds = |name: &str| inside.iter().any(|tag| local(tag.name) == name);
            // This kit writes the validations of the newer form with the others; what is there of the
            // rules and of the sparklines is looked at once all is merged ([`rules`], [`sparklines`]).
            let anew = own.iter().position(|one| one.attribute("uri") == ext.attribute("uri"));
            let goes = if holds("dataValidations") {
                !validations
            } else if stays || ["conditionalFormattings", "sparklineGroups", "slicerList", "timelineRefs"].into_iter().any(holds) {
                false
            } else {
                // Others may name cells in a way of their own.
                let known = ["protectedRanges", "ignoredErrors"].into_iter().any(holds);
                match inside.iter().map(|tag| theirs.naming(tag, 0)).max() {
                    None | Some(Naming::None) => false,
                    Some(Naming::Other) if !known => true,
                    _ => !moves.follow(&theirs, &ext, 0, &mut instead),
                }
            };
            // One of this kit's stands in the place of one of the file's.
            let kept = if goes { anew.map(|at| was.said(&own.remove(at))) } else { Some(theirs.said(&ext)) };
            any |= kept.is_some();
            if goes {
                all.push((ext.whole(), kept.unwrap_or_default().to_owned()));
            }
        }
        if any {
            instead.0.extend(all);
        } else {
            instead.put(list.whole(), "");
        }
    }
    Some(instead.within(theirs.text))
}

/// A rule of a conditional format, in the element that says for which cells it is.
struct Rule<'a> {
    holder: Tag<'a>,
    rule: Tag<'a>,
}

impl<'a> Rule<'a> {
    /// Those of a sheet, in their order.
    fn all(part: &Part<'a>) -> Vec<Rule<'a>> {
        let holders = part.all.iter().filter(|tag| tag.name == "conditionalFormatting");
        holders
            .flat_map(|holder| part.inside(holder).into_iter().filter(|tag| tag.name == "cfRule").map(|rule| Rule { holder: *holder, rule }))
            .collect()
    }
    fn cells(&self) -> &'a str {
        self.holder.attribute("sqref").unwrap_or_default()
    }
    /// Its place among all: the lowest number decides.
    fn number(&self) -> u32 {
        self.rule.attribute("priority").and_then(number).unwrap_or_default()
    }
    /// It as it is written, with `number` for its own; with `moves`, its formulas as they are now.
    fn said(&self, part: &Part<'a>, number: &str, moves: Option<Moves<'_>>) -> String {
        let mut instead = Instead::default();
        if let Some(own) = self.rule.attribute("priority") {
            instead.put(part.place(own), number);
        }
        if let Some(moves) = moves {
            moves.asks(part, &self.rule, &mut instead);
        }
        instead.piece(part.text, self.rule.whole())
    }
}

/// `merged`, a sheet that [`sheet`] made ready and that was merged, with the rules of its conditional
/// formats as the file says them where nobody changed them, however the others did: a rule there says
/// more than this kit reads. The newer form of a rule, among the extensions, goes on with it: the
/// other half of one (a data bar's sign and border), or one that this kit does not read, which holds
/// for the cells it did, where these are now (`moves`). `sources`: which rule each was as the file was
/// read, for those of which it is known. `None` where nothing of it changes.
pub(crate) fn rules(merged: &str, texts: [&str; 3], moves: Moves<'_>, sources: &[Option<usize>]) -> Option<String> {
    let [theirs, was, is] = three(texts, "worksheet")?;
    let merged = Part::of(merged, "worksheet")?;
    let same = |name: &str| was.named(&was.all, name) == is.named(&is.all, name);
    let moves = moves.seen(same("sheetData") && same("cols"));
    let formats = same("conditionalFormatting") && (0..).zip(sources).all(|(at, source)| source.is_none_or(|source| source == at));
    if formats && moves.still() {
        return None;
    }
    let newer = Newer::of(&merged);
    // All was written anew.
    if newer.is_none() && Newer::of(&theirs).is_some() {
        return None;
    }
    let [own, before, after] = [&theirs, &was, &is].map(Rule::all);
    // Which of the file's each rule is, if it is one still.
    let mut left: Vec<usize> = if own.len() == before.len() { (0..own.len()).collect() } else { Vec::new() };
    let mut known: Vec<Option<usize>> = vec![None; after.len()];
    // A formula that names the cells it did, where these are now, is not another one.
    let was_said: Vec<_> = before.iter().map(|one| (one.cells(), [None, Some(moves)].map(|moves| one.said(&was, "", moves)))).collect();
    let is_said: Vec<_> = after.iter().map(|one| (one.cells(), one.said(&is, "", None))).collect();
    // Rules may look alike here and say another thing each in the file: first those of which it is
    // known which they were.
    for ((said, known), source) in is_said.iter().map(|(_, said)| said).zip(&mut known).zip(sources) {
        let Some(at) = source.and_then(|source| left.iter().position(|at| *at == source)) else { continue };
        let source = left.remove(at);
        *known = was_said.get(source).is_some_and(|(_, was)| was.contains(said)).then_some(source);
    }
    for with_cells in [true, false] {
        for ((cells, said), known) in is_said.iter().zip(&mut known).filter(|(_, known)| known.is_none()) {
            let alike = |at: &usize| was_said.get(*at).is_some_and(|(there, one)| one.contains(said) && (!with_cells || there == cells));
            *known = left.iter().position(alike).map(|at| left.remove(at));
        }
    }
    let of_file = |at: usize| known.get(at).copied().flatten();
    // The cells of a rule: as the file names them, where they are the same ones.
    let cells = |at: usize| -> &str {
        let Some(rule) = after.get(at) else { return "" };
        let own = of_file(at).and_then(|file| Some((before.get(file)?, own.get(file)?)));
        own.filter(|(was, _)| was.cells() == rule.cells()).map_or(rule.cells(), |(_, own)| own.cells())
    };
    let id = |rule: &Rule<'_>| theirs.deep(rule.rule.inside(), &["x14:id"]).first().and_then(|id| theirs.text.get(id.inside())).map(str::trim);
    let halves: HashMap<&str, usize> = own.iter().enumerate().filter_map(|(at, rule)| Some((id(rule)?, at))).collect();

    // In the order they are taken in, each with its number in the file. One that only the newer form
    // has comes after the last of the file's that it came after, or else before the first it came
    // before: a new rule before all of them is before it too.
    let mut order: Vec<(Option<u32>, Place)> =
        (0..after.len()).map(|at| (of_file(at).and_then(|at| own.get(at)).map(Rule::number), Place::Main(at))).collect();
    order.sort_by_key(|(_, place)| if let Place::Main(at) = place { after.get(*at).map(Rule::number) } else { None });
    let mut instead = Instead::default();
    if let Some(newer) = &newer {
        let mut any = false;
        for one in &newer.formats {
            let mut stay = false;
            let mut moved = None;
            let sqref = merged.inside(one).into_iter().find(|tag| local(tag.name) == "sqref");
            let there = sqref.and_then(|place| merged.text.get(place.inside())).and_then(|cells| moves.ranges(cells));
            for rule in merged.inside(one).iter().filter(|tag| local(tag.name) == "cfRule") {
                let half = rule.attribute("id").and_then(|id| halves.get(id));
                let keeps = match half {
                    Some(&half) => {
                        let at = known.iter().position(|known| *known == Some(half));
                        moved = moved.or(at.map(cells).filter(|cells| own.get(half).is_some_and(|own| own.cells() != *cells)));
                        if at.is_some() {
                            moves.asks(&merged, rule, &mut instead);
                        }
                        at.is_some()
                    }
                    None => there.is_some() && moves.follow(&merged, rule, 0, &mut instead),
                };
                if !keeps {
                    instead.put(rule.whole(), "");
                } else if let (None, Some(number)) = (half, rule.attribute("priority")) {
                    let own = self::number(number).unwrap_or_default();
                    let last = order.iter().rposition(|(number, _)| number.is_some_and(|number| number < own)).map(|at| at + 1);
                    let next = || order.iter().position(|(number, _)| number.is_some()).unwrap_or(order.len());
                    order.insert(last.unwrap_or_else(next), (Some(own), Place::Newer(merged.place(number))));
                }
                stay |= keeps;
            }
            if !stay {
                instead.put(one.whole(), "");
            } else if let (Some(cells), Some(place)) = (moved.or(there.as_deref()), sqref) {
                instead.put(place.inside(), cells);
            }
            any |= stay;
        }
        if !any {
            instead.put(if newer.alone { newer.list.whole() } else { newer.ext.whole() }, "");
        }
    }
    if formats {
        return Some(instead.within(merged.text));
    }
    let mut numbers = vec![String::new(); after.len()];
    let mut last = 0;
    for (own, place) in order {
        last = own.unwrap_or_default().max(last + 1);
        match place {
            Place::Main(at) => {
                if let Some(number) = numbers.get_mut(at) {
                    *number = last.to_string();
                }
            }
            Place::Newer(at) => instead.put(at, &last.to_string()),
        }
    }

    let mut text = String::new();
    let mut at = 0;
    while let Some(rule) = after.get(at) {
        let file = of_file(at).and_then(|file| Some((file, own.get(file)?)));
        // The rules of one element of the file that are together still.
        let holds = |at: usize| {
            file.zip(of_file(at).and_then(|file| own.get(file))).is_some_and(|((_, first), one)| one.holder.whole() == first.holder.whole())
        };
        let end = (at + 1..after.len()).find(|next| !holds(*next) || cells(*next) != cells(at)).unwrap_or(after.len());
        let whole = file.is_some_and(|(_, first)| {
            let all = (0..own.len()).filter(|at| own.get(*at).is_some_and(|one| one.holder.whole() == first.holder.whole()));
            (at..end).filter_map(of_file).collect::<BTreeSet<_>>() == all.collect()
        });
        match file {
            Some((_, first)) if whole => {
                let head = theirs.text.get(first.holder.whole().start..first.holder.inside().start).unwrap_or_default();
                text.push_str(&head.replacen(first.cells(), cells(at), 1));
            }
            file => {
                let pivot =
                    file.and_then(|(_, first)| first.holder.attribute("pivot")).map(|pivot| format!(" pivot=\"{pivot}\"")).unwrap_or_default();
                text.push_str(&format!("<conditionalFormatting{pivot} sqref=\"{}\">", cells(at)));
            }
        }
        for one in at..end {
            let number = numbers.get(one).map(String::as_str).unwrap_or_default();
            let own = of_file(one).and_then(|file| Some((own.get(file)?, was_said.get(file)?, is_said.get(one)?)));
            // One that did not change stays, also where its first cell is another one now.
            let own = own.map(|(own, (_, [was, _]), (_, is))| own.said(&theirs, number, (was != is).then_some(moves)));
            text.push_str(&own.unwrap_or_else(|| after.get(one).unwrap_or(rule).said(&is, number, None)));
        }
        text.push_str("</conditionalFormatting>");
        at = end;
    }
    for tag in merged.all.iter().filter(|tag| tag.name == "conditionalFormatting") {
        instead.put(tag.whole(), &std::mem::take(&mut text));
    }
    Some(instead.within(merged.text))
}

/// A rule in the order all of them are taken in.
enum Place {
    /// One of the sheet's own, by its place among them.
    Main(usize),
    /// One that only the newer form has: where its number stands.
    Newer(Range<usize>),
}

/// The rules of the newer form in a sheet.
struct Newer<'a> {
    list: Tag<'a>,
    ext: Tag<'a>,
    /// Nothing else is in the list.
    alone: bool,
    formats: Vec<Tag<'a>>,
}

impl<'a> Newer<'a> {
    fn of(part: &Part<'a>) -> Option<Newer<'a>> {
        let list = *part.first("extLst")?;
        let all = part.inside(&list);
        all.iter().find_map(|ext| {
            let formats = part.inside(ext).into_iter().find(|tag| local(tag.name) == "conditionalFormattings")?;
            Some(Newer { list, ext: *ext, alone: all.len() == 1, formats: part.inside(&formats) })
        })
    }
}

/// What a sheet has once may stand in several pieces in the file (`cols`): where it changed, all of
/// them are this kit's one.
fn pieces(theirs: &Part<'_>, was: &Part<'_>, is: &Part<'_>, instead: &mut Instead) {
    let names: BTreeSet<&str> = was.all.iter().chain(&is.all).map(|tag| tag.name).filter(|name| *name != FORMS && *name != "extLst").collect();
    for name in names {
        let (own, before) = (theirs.named(&theirs.all, name).len(), was.named(&was.all, name));
        if own > before.len().max(1) && before != is.named(&is.all, name) {
            instead.all(theirs, was, name);
        }
    }
}

/// Several cells may have one formula, which only the first of them says. Where that one changed, the
/// others say it themselves, as in `was`.
fn shared_formulas(theirs: &Part<'_>, was: &Part<'_>, is: &Part<'_>, instead: &mut Instead) -> Option<()> {
    let Some(data) = theirs.first("sheetData").filter(|data| theirs.said(data).contains("shared")) else { return Some(()) };
    // By their number: the cells that say one, and those that take it from there.
    let mut formulas: HashMap<u32, (Vec<&str>, Vec<(&str, Range<usize>)>)> = HashMap::new();
    for cell in theirs.inside(data).iter().flat_map(|row| theirs.inside(row)).filter(|cell| theirs.said(cell).contains("shared")) {
        let formula = theirs.inside(&cell).into_iter().find(|tag| tag.name == "f" && tag.attribute("t") == Some("shared"));
        let Some(formula) = formula else { continue };
        let (at, one) = (cell.attribute("r")?, formulas.entry(formula.attribute("si").and_then(number)?).or_default());
        if formula.inside().is_empty() {
            one.1.push((at, cell.whole()));
        } else {
            one.0.push(at);
        }
    }
    let first: HashSet<&str> = formulas.values().flat_map(|(first, _)| first.iter().copied()).collect();
    let (before, after) = (was.cells(&first), is.cells(&first));
    formulas.retain(|_, (first, _)| first.iter().any(|at| before.get(at) != after.get(at)));
    let others: HashSet<&str> = formulas.values().flat_map(|(_, others)| others.iter().map(|(at, _)| *at)).collect();
    let own = if others.is_empty() { HashMap::new() } else { was.cells(&others) };
    for (at, place) in formulas.into_values().flat_map(|(_, others)| others) {
        instead.put(place, own.get(at)?);
    }
    Some(())
}

/// The panes of a sheet and what is selected in each go together: where the panes changed, or the
/// file has them another way than this kit reads them, the file's are those of `was`.
fn panes(theirs: &Part<'_>, was: &Part<'_>, is: &Part<'_>, instead: &mut Instead) {
    fn view<'a>(part: &Part<'a>) -> Option<(Tag<'a>, Vec<Tag<'a>>)> {
        let view = part.inside(part.first("sheetViews")?).into_iter().find(|view| view.attribute("workbookViewId").and_then(number) == Some(0))?;
        Some((view, part.inside(&view)))
    }
    let (Some((own, theirs_in)), Some((view, was_in)), Some((_, is_in))) = (view(theirs), view(was), view(is)) else { return };
    instead.number(theirs, &own, "workbookViewId");
    let same = |name: &str| was.named(&was_in, name) == is.named(&is_in, name);
    let selected =
        |tags: &[Tag<'_>]| tags.iter().filter(|tag| tag.name == "selection").map(|tag| tag.attribute("pane").map(str::to_owned)).collect::<Vec<_>>();
    let known = selected(&theirs_in);
    let fits = same("pane") && (same("selection") || selected(&was_in).iter().all(|pane| known.contains(pane)));
    if !fits && !theirs_in.is_empty() {
        instead.put(own.inside(), was.text.get(view.inside()).unwrap_or_default());
    }
}

/// Where the cells of a filter moved, what it says of how they were sorted is no longer true; where it
/// has other columns, or is another filter, neither is what it says of these, by their place in it.
/// `moves`: a sheet's.
fn filter(theirs: &Part<'_>, was: &Part<'_>, is: &Part<'_>, moves: Option<Moves<'_>>, instead: &mut Instead) {
    let [Some(own), Some(before), Some(after)] = [theirs, was, is].map(|part| part.first("autoFilter")) else { return };
    let (at, to) = (before.attribute("ref").unwrap_or_default(), after.attribute("ref").unwrap_or_default());
    let columns = |range: &str| range.replace(|c: char| c.is_ascii_digit(), "");
    // One set where the first was before rows went in is another one too.
    if columns(at) != columns(to) || moves.and_then(|moves| moves.same_filter(at, to)) == Some(false) {
        return instead.put(own.whole(), was.said(before));
    }
    if at == to {
        return;
    }
    for sorted in theirs.inside(own).iter().filter(|tag| tag.name == "sortState") {
        instead.put(sorted.whole(), "");
    }
}

/// `merged`, the sheet or the table that was merged of `texts`, with the conditions of its filter that
/// this kit does not read: it writes a filter whose columns are others without them. Each is on its column
/// again, wherever that is now, if it is there and has no other one; another filter has none of them.
/// `moves`: a sheet's; a table's columns are told by their names. `None` where nothing is put back.
pub(crate) fn conditions(merged: &str, texts: [&str; 3], moves: Option<Moves<'_>>) -> Option<String> {
    fn columns<'a>(part: &Part<'a>) -> Option<Vec<(u32, Tag<'a>)>> {
        let of = part.inside(part.first("autoFilter")?).into_iter().filter(|tag| tag.name == "filterColumn");
        Some(of.filter_map(|tag| Some((tag.attribute("colId").and_then(number)?, tag))).collect())
    }
    fn names<'a>(part: &Part<'a>) -> Vec<&'a str> {
        let columns = part.first("tableColumns").map(|list| part.inside(list)).unwrap_or_default();
        columns.iter().map(|column| column.attribute("name").unwrap_or_default()).collect()
    }
    if !texts[0].contains("filterColumn") {
        return None;
    }
    let root = if moves.is_some() { "worksheet" } else { "table" };
    let [theirs, was, is] = three(texts, root)?;
    let merged = Part::of(merged, root)?;
    let filter = merged.first("autoFilter")?;
    let (own, over) = (theirs.first("autoFilter")?.attribute("ref")?, filter.attribute("ref")?);
    let (from, to) = (RangeRef::parse(own)?.start.col, RangeRef::parse(over)?);
    let same = |name: &str| was.named(&was.all, name) == is.named(&is.all, name);
    let moves = moves.map(|moves| moves.seen(same("sheetData") && same("cols")));
    if moves.and_then(|moves| moves.same_filter(own, over)) == Some(false) {
        return None;
    }
    let edits = match moves {
        Some(moves) => Some(moves.edits?),
        None => None,
    };
    let (before, after) = (names(&theirs), names(&is));
    let now = |at: u32| match edits {
        Some(edits) => {
            let column = from.checked_add(at).filter(|column| *column < MAX_COLS)?;
            let column = RangeRef::cols(column, column);
            let now = edits.iter().try_fold(column, adjust_range)?.start.col.checked_sub(to.start.col);
            now.filter(|at| *at < to.width())
        }
        None => {
            let name = before.get(at as usize)?;
            after.iter().position(|one| one == name).and_then(|at| u32::try_from(at).ok())
        }
    };
    let (read, there) = (columns(&was)?, columns(&merged)?);
    let taken: BTreeSet<u32> = there.iter().map(|(at, _)| *at).collect();
    let mut back: Vec<(u32, String)> = Vec::new();
    for (at, tag) in columns(&theirs)?.iter().filter(|(at, _)| !read.iter().any(|(one, _)| one == at)) {
        let Some(now) = now(*at).filter(|now| !taken.contains(now)) else { continue };
        let (said, place) = (theirs.said(tag), theirs.place(tag.attribute("colId")?));
        let (before, after) = said.split_at_checked(place.start - tag.whole().start)?;
        back.push((now, [before, &now.to_string(), after.get(place.len()..)?].concat()));
    }
    if back.is_empty() {
        return None;
    }
    let mut all: Vec<(u32, String)> = there.iter().map(|(at, tag)| (*at, merged.said(tag).to_owned())).chain(back).collect();
    all.sort_by_key(|(at, _)| *at);
    let others = merged.inside(filter).into_iter().filter(|tag| tag.name != "filterColumn").map(|tag| merged.said(&tag));
    let inside: String = all.iter().map(|(_, said)| said.as_str()).chain(others).collect();
    let head = merged.text.get(filter.whole().start..filter.inside().start)?;
    let head = head.strip_suffix("/>").map_or_else(|| head.to_owned(), |head| format!("{head}>"));
    let mut instead = Instead::default();
    instead.put(filter.whole(), &format!("{head}{inside}</autoFilter>"));
    Some(instead.within(merged.text))
}

/// What [`sheet`] does, for a table. What is said of its columns goes by their places, so with other
/// columns all of that is this kit's; `None` for one that is filled from outside, whose columns name the
/// fields.
pub(crate) fn table(texts: [&str; 3]) -> Option<String> {
    fn columns<'a>(part: &Part<'a>) -> Vec<Tag<'a>> {
        part.first("tableColumns").map(|list| part.inside(list)).unwrap_or_default()
    }
    let [theirs, was, is] = three(texts, "table")?;
    let named = |part: &Part<'_>| columns(part).iter().map(|column| column.attribute("name").unwrap_or_default().to_owned()).collect::<Vec<_>>();
    let (before, after) = (named(&was), named(&is));
    // One of another name is the same column, unless it is one of the others.
    let same = |(was, is): (&String, &String)| was == is || !(before.contains(is) || after.contains(was));
    let mut instead = Instead::default();
    if columns(&theirs).len() == before.len() && before.len() == after.len() && before.iter().zip(&after).all(same) {
        filter(&theirs, &was, &is, None, &mut instead);
    } else if theirs.root.attribute("tableType").is_some() {
        return None;
    } else {
        instead.all(&theirs, &was, "tableColumns");
        instead.all(&theirs, &was, "autoFilter");
    }
    if was.root.attribute("ref") != is.root.attribute("ref") {
        for sorted in theirs.all.iter().filter(|tag| tag.name == "sortState") {
            instead.put(sorted.whole(), "");
        }
    }
    Some(instead.within(theirs.text))
}

/// An object in a drawing.
struct Object<'a> {
    id: &'a str,
    /// What it is, by the names of the elements down to the one with its number.
    is: Vec<&'a str>,
    /// The column and the row of the cell it stands on.
    cell: Option<[&'a str; 2]>,
    /// The name of the cell a shape shows the text of.
    shows: Option<&'a str>,
}

/// The objects of a drawing, in their order; `None` where one has no number.
fn objects<'a>(part: &Part<'a>) -> Option<Vec<Object<'a>>> {
    let number = |anchor: &Tag<'a>| {
        let mut object = Object { id: "", is: Vec::new(), cell: None, shows: None };
        let mut at = *anchor;
        for _ in 0..6 {
            let inside = part.inside(&at);
            if let Some(number) = inside.iter().find(|tag| tag.name == "xdr:cNvPr") {
                object.id = number.attribute("id")?;
                return Some(object);
            }
            if let Some(from) = inside.iter().find(|tag| tag.name == "xdr:from") {
                let of = |name: &str| part.inside(from).iter().find(|tag| tag.name == name).and_then(|tag| part.text.get(tag.inside()));
                object.cell = of("xdr:col").zip(of("xdr:row")).map(|(col, row)| [col.trim(), row.trim()]);
            }
            at = *inside.iter().find(|tag| !["xdr:pos", "xdr:from", "xdr:to", "xdr:ext"].contains(&tag.name))?;
            object.is.push(at.name);
            object.shows = object.shows.or_else(|| at.attribute("textlink").filter(|cell| !cell.is_empty()));
        }
        None
    };
    part.all.iter().map(number).collect()
}

/// The numbers of the objects in `place` of a drawing, of those in groups too.
fn numbers(part: &Part<'_>, place: Range<usize>) -> HashSet<u32> {
    part.deep(place, &["xdr:cNvPr"]).iter().filter_map(|tag| tag.attribute("id").and_then(number)).collect()
}

/// The same for a drawing; `None` where the objects of the file cannot be told to be those this kit
/// read, or stand before and behind each other another way now. `stays`: the rows and columns of all
/// sheets are where they were, so a shape still shows the cell it did.
pub(crate) fn drawing(texts: [&str; 3], stays: impl Fn() -> bool) -> Option<String> {
    let [theirs, was, is] = three(texts, "xdr:wsDr")?;
    let (there, before, after) = (objects(&theirs)?, objects(&was)?, objects(&is)?);
    let ids = |list: &[Object<'_>]| list.iter().map(|object| object.id.to_owned()).collect::<Vec<_>>();
    let each_once = |ids: &[String]| ids.iter().collect::<HashSet<_>>().len() == ids.len();
    let (known, old, new) = (ids(&there), ids(&before), ids(&after));
    if ![&known, &old, &new].iter().all(|ids| each_once(ids)) {
        return None;
    }
    let read = |object: &Object<'_>| {
        there.iter().any(|own| own.id == object.id && own.is == object.is && own.cell.is_none_or(|cell| object.cell == Some(cell)))
    };
    let left = |ids: &[String], of: &[String]| ids.iter().filter(|id| of.contains(id)).cloned().collect::<Vec<_>>();
    if !before.iter().all(read) || left(&old, &new) != left(&new, &old) {
        return None;
    }
    let [own, had, has] = [&theirs, &was, &is].map(|part| numbers(part, part.root.inside()));
    // A new object may have the number of one in a group that this kit does not read.
    if has.difference(&had).any(|id| own.contains(id)) {
        return None;
    }
    let mut instead = Instead::default();
    // A connector does not hold on to what is no longer there.
    let mut gone: HashSet<u32> = had.difference(&has).copied().collect();
    for (anchor, _) in theirs.all.iter().zip(&known).filter(|(_, id)| old.contains(id) && !new.contains(id)) {
        gone.extend(numbers(&theirs, anchor.whole()));
    }
    if !gone.is_empty() {
        let ends = theirs.deep(theirs.root.inside(), &["a:stCxn", "a:endCxn"]);
        for end in ends.iter().filter(|end| end.attribute("id").and_then(number).is_some_and(|id| gone.contains(&id))) {
            instead.put(end.whole(), "");
        }
    }
    if there.iter().any(|object| object.shows.is_some()) && !stays() {
        for cell in there.iter().filter_map(|object| object.shows) {
            instead.put(theirs.place(cell), "");
        }
    }
    Some(instead.within(theirs.text))
}

/// The same for the workbook part. A name that holds in one sheet says which by its place, and a
/// formula names the sheets, so with other sheets all names are this kit's. `None` where the file has
/// a sheet this kit has none for, and the names changed.
pub(crate) fn workbook(texts: [&str; 3]) -> Option<String> {
    /// The names and numbers of the sheets.
    fn sheets<'a>(part: &Part<'a>) -> Vec<[Option<&'a str>; 2]> {
        let list = part.first("sheets").map(|list| part.inside(list)).unwrap_or_default();
        list.iter().map(|sheet| ["name", "sheetId"].map(|name| sheet.attribute(name))).collect()
    }
    let [theirs, was, is] = three(texts, "workbook")?;
    let same = |name: &str| was.named(&was.all, name) == is.named(&is.all, name);
    if sheets(&theirs).len() != sheets(&was).len() && !same("definedNames") {
        return None;
    }
    let mut instead = Instead::default();
    if sheets(&was) != sheets(&is) {
        instead.all(&theirs, &was, "definedNames");
    } else if let Some(names) = theirs.first("definedNames") {
        for name in theirs.inside(names) {
            instead.number(&theirs, &name, "localSheetId");
        }
    }
    Some(instead.within(theirs.text))
}
