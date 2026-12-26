//! What a worksheet and the workbook part are made of, for [`kition_office_core::merge`]: a sheet that
//! changed keeps what nobody changed in it. The orders are those of the schema (ECMA-376 part 1).
//!
//! Some of a sheet stands for more than the element it is in: a formula said in another cell, a rule
//! that has its other half among the extensions, all that names cells when rows moved. [`sheet`] says
//! those the way this kit does in the file's text, before anything is merged into it.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use kition_office_core::merge::{Grammar, Tag, elements_in};

/// The grammar of a part of the content type `content_type`; `None` where it is taken as a whole.
pub(crate) fn of(content_type: &str) -> Option<&'static Grammar> {
    let ours = content_type.contains("spreadsheetml") || content_type.starts_with("application/vnd.ms-excel");
    let known = content_type.ends_with(".worksheet+xml") || content_type.ends_with(".main+xml");
    (ours && known).then_some(&*GRAMMAR)
}

static GRAMMAR: LazyLock<Grammar> = LazyLock::new(|| {
    Grammar::new()
        .props("worksheet sheetPr pageSetUpPr sheetViews sheetView pane selection sheetFormatPr printOptions pageMargins pageSetup headerFooter extLst")
        .props("workbook workbookPr bookViews workbookView calcPr definedNames")
        .sorted("sheetData row", "r")
        .single("sheetPr pageSetUpPr printOptions pageSetup headerFooter")
        .last("extLst")
        .keys("sheetView", "workbookViewId")
        .keys("selection", "pane")
        .keys("definedName", "name localSheetId")
        .keys("ext", "uri")
        .order("worksheet", "sheetPr dimension sheetViews sheetFormatPr cols sheetData sheetCalcPr sheetProtection protectedRanges scenarios autoFilter sortState dataConsolidate customSheetViews mergeCells phoneticPr conditionalFormatting dataValidations hyperlinks printOptions pageMargins pageSetup headerFooter rowBreaks colBreaks customProperties cellWatches ignoredErrors smartTags drawing legacyDrawing legacyDrawingHF drawingHF picture oleObjects controls mc:AlternateContent webPublishItems tableParts extLst")
        .order("sheetPr", "tabColor outlinePr pageSetUpPr")
        .order("sheetView", "pane selection pivotSelection extLst")
        .order("headerFooter", "oddHeader oddFooter evenHeader evenFooter firstHeader firstFooter")
        .order("workbook", "fileVersion fileSharing workbookPr mc:AlternateContent xr:revisionPtr workbookProtection bookViews sheets functionGroups externalReferences definedNames calcPr oleSize customWorkbookViews pivotCaches smartTagPr smartTagTypes webPublishing fileRecoveryPr webPublishObjects extLst")
});

/// A part, with the elements in its root.
struct Part<'a> {
    text: &'a str,
    all: Vec<Tag<'a>>,
}

impl<'a> Part<'a> {
    fn of(text: &'a str, root: &str) -> Option<Part<'a>> {
        let inside = elements_in(text, 0..text.len()).iter().find(|tag| tag.name == root)?.inside();
        Some(Part { text, all: elements_in(text, inside) })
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

/// What is written in the place of pieces of a text.
#[derive(Default)]
struct Instead(Vec<(Range<usize>, String)>);

impl Instead {
    fn put(&mut self, at: Range<usize>, text: &str) {
        self.0.push((at, text.to_owned()));
    }
    /// All elements called `name` in the root of `file` are those of `base`.
    fn all(&mut self, file: &Part<'_>, base: &Part<'_>, name: &str) {
        let mut text = base.named(&base.all, name).concat();
        for tag in file.all.iter().filter(|tag| tag.name == name) {
            self.0.push((tag.whole(), std::mem::take(&mut text)));
        }
    }
    /// `text` with all of them.
    fn within(mut self, text: &str) -> String {
        self.0.sort_by_key(|(at, _)| at.start);
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for (at, new) in self.0 {
            out.push_str(text.get(done..at.start).unwrap_or_default());
            out.push_str(&new);
            done = at.end;
        }
        out.push_str(text.get(done..).unwrap_or_default());
        out
    }
}

/// The controls and the objects in a sheet, which are told apart by their order alone.
const FORMS: &str = "mc:AlternateContent";

/// A name without its prefix.
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The sheet of the file, the first of `texts`, so that what differs between the other two, the
/// writings of it as it was read and as it is, can be merged into it; `None` where it cannot.
/// `stays`: its rows and columns are where they were. Else all in it that names cells is what this
/// kit writes, and the rest is the file's still.
pub(crate) fn sheet(texts: [&str; 3], stays: bool) -> Option<String> {
    let [theirs, was, is] = texts.map(|text| Part::of(text, "worksheet"));
    let (theirs, was, is) = (theirs?, was?, is?);
    let same = |name: &str| was.named(&was.all, name) == is.named(&is.all, name);
    if !same(FORMS) && theirs.named(&theirs.all, FORMS).len() != was.named(&was.all, FORMS).len() {
        return None;
    }
    let mut instead = Instead::default();
    let stays = stays || (same("sheetData") && same("cols"));
    if stays {
        shared_formulas(&theirs, &was, &is, &mut instead)?;
    } else {
        for name in ["sheetData", "cols", "customSheetViews", "smartTags", "webPublishItems"] {
            instead.all(&theirs, &was, name);
        }
    }
    // The rules are numbered through all of them.
    let formats = same("conditionalFormatting");
    if !formats {
        instead.all(&theirs, &was, "conditionalFormatting");
    }
    panes(&theirs, &was, &is, &mut instead);
    if let Some(list) = theirs.first("extLst") {
        let validations = same("dataValidations");
        let own = was.first("extLst").map(|list| was.inside(list)).unwrap_or_default();
        let (mut all, mut any) = (Vec::new(), false);
        for ext in theirs.inside(list) {
            let inside = theirs.inside(&ext);
            let holds = |name: &str| inside.iter().any(|tag| local(tag.name) == name);
            // This kit writes the validations of the newer form with the others; what is there of the
            // rules is the other half of those that went.
            let goes = if holds("dataValidations") {
                !validations
            } else if holds("conditionalFormattings") {
                !(stays && formats)
            } else {
                !(stays || holds("slicerList") || holds("timelineRefs"))
            };
            let kept = if goes {
                own.iter().find(|one| one.attribute("uri") == ext.attribute("uri")).map(|one| was.said(one))
            } else {
                Some(theirs.said(&ext))
            };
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

/// Several cells may have one formula, which only the first of them says. Where that one changed, the
/// others say it themselves, as in `was`.
fn shared_formulas(theirs: &Part<'_>, was: &Part<'_>, is: &Part<'_>, instead: &mut Instead) -> Option<()> {
    let Some(data) = theirs.first("sheetData").filter(|data| theirs.said(data).contains("shared")) else { return Some(()) };
    // By their number: the cells that say one, and those that take it from there.
    let mut formulas: HashMap<&str, (Vec<&str>, Vec<(&str, Range<usize>)>)> = HashMap::new();
    for cell in theirs.inside(data).iter().flat_map(|row| theirs.inside(row)).filter(|cell| theirs.said(cell).contains("shared")) {
        let formula = theirs.inside(&cell).into_iter().find(|tag| tag.name == "f" && tag.attribute("t") == Some("shared"));
        let Some(formula) = formula else { continue };
        let (at, one) = (cell.attribute("r")?, formulas.entry(formula.attribute("si")?).or_default());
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
        let view = part.inside(part.first("sheetViews")?).into_iter().find(|view| view.attribute("workbookViewId") == Some("0"))?;
        Some((view, part.inside(&view)))
    }
    let (Some((own, theirs_in)), Some((view, was_in)), Some((_, is_in))) = (view(theirs), view(was), view(is)) else { return };
    let same = |name: &str| was.named(&was_in, name) == is.named(&is_in, name);
    let selected =
        |tags: &[Tag<'_>]| tags.iter().filter(|tag| tag.name == "selection").map(|tag| tag.attribute("pane").map(str::to_owned)).collect::<Vec<_>>();
    let known = selected(&theirs_in);
    let fits = same("pane") && (same("selection") || selected(&was_in).iter().all(|pane| known.contains(pane)));
    if !fits && !theirs_in.is_empty() {
        instead.put(own.inside(), was.text.get(view.inside()).unwrap_or_default());
    }
}

/// The same for the workbook part. A name that holds in one sheet says which by its place, so with
/// other sheets all names are this kit's.
pub(crate) fn workbook(texts: [&str; 3]) -> Option<String> {
    let [theirs, was, is] = texts.map(|text| Part::of(text, "workbook"));
    let (theirs, was, is) = (theirs?, was?, is?);
    let mut instead = Instead::default();
    if was.named(&was.all, "sheets") != is.named(&is.all, "sheets") {
        instead.all(&theirs, &was, "definedNames");
    }
    Some(instead.within(theirs.text))
}
