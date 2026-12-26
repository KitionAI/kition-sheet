//! What a worksheet says by numbers: a cell's text is the number of a shared string, its look the
//! number of a cell format, a conditional format's look that of a differential format.
//!
//! A sheet nobody changed is written as its file has it ([`crate::over`]), so its numbers must go on
//! meaning what they mean in the file. A workbook written over its file therefore takes the file's
//! tables as they are and adds what is new at their ends: [`Strings`] and [`Formats`]. Written
//! without a file, a workbook has tables of its own, numbered as the writer comes to them.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use kition_office_core::xml::{self as tree, Document, Element, Node};
use kition_sheet_model::{Borders, CellStyleInfo, Fill, Font, RichText, Style};

use crate::names::Item;
use crate::styles;
use crate::xml::El;

/// The shared strings: one item per distinct text, and per distinct rich text (a rich text and the
/// same text plain are different items).
#[derive(Clone, Default)]
pub(crate) struct Strings {
    list: Vec<Item>,
    plain: HashMap<Arc<str>, u32>,
    /// Rich items by their text: the indexes of the items with that text.
    rich: HashMap<Arc<str>, Vec<u32>>,
    /// How many cells have one.
    pub(crate) count: u64,
    /// The items cells were given.
    used: HashSet<u32>,
    /// The file's own part, and how many items it has.
    file: Option<(Arc<Vec<u8>>, usize)>,
}

impl Strings {
    /// The strings of a file: `items` as they were read of its part `bytes`. `None` where that part
    /// is not one items can be added to: not all of it was read, or it is written in another way.
    pub(crate) fn of_file(bytes: Arc<Vec<u8>>, items: &[Item]) -> Option<Strings> {
        let text = std::str::from_utf8(&bytes).ok()?;
        if !text.trim_end().ends_with("</sst>") || spans(text)?.len() != items.len() {
            return None;
        }
        let mut out = Strings { list: items.to_vec(), ..Strings::default() };
        for (at, (text, rich)) in (0u32..).zip(items) {
            if rich.is_some() {
                out.rich.entry(text.clone()).or_default().push(at);
            } else {
                out.plain.entry(text.clone()).or_insert(at);
            }
        }
        out.file = Some((bytes, items.len()));
        Some(out)
    }

    /// The item of `text`, plain.
    pub(crate) fn index(&mut self, text: &str) -> u32 {
        self.count += 1;
        let at = match self.plain.get(text) {
            Some(at) => *at,
            None => {
                let text: Arc<str> = Arc::from(text);
                self.plain.insert(text.clone(), self.list.len() as u32);
                self.add(text, None)
            }
        };
        self.used.insert(at);
        at
    }

    /// The item of `text` with the runs `rich` (plain when `None` or when they do not spell `text`).
    pub(crate) fn index_rich(&mut self, text: &str, rich: Option<&Arc<RichText>>) -> u32 {
        let Some(rich) = rich.filter(|r| r.spells(text)) else { return self.index(text) };
        self.count += 1;
        let is =
            |at: &u32| self.list.get(*at as usize).and_then(|(_, own)| own.as_ref()).is_some_and(|own| Arc::ptr_eq(own, rich) || **own == **rich);
        let at = match self.rich.get(text).and_then(|items| items.iter().copied().find(is)) {
            Some(at) => at,
            None => {
                let text: Arc<str> = Arc::from(text);
                self.rich.entry(text.clone()).or_default().push(self.list.len() as u32);
                self.add(text, Some(rich.clone()))
            }
        };
        self.used.insert(at);
        at
    }

    fn add(&mut self, text: Arc<str>, rich: Option<Arc<RichText>>) -> u32 {
        self.list.push((text, rich));
        (self.list.len() - 1) as u32
    }

    /// The part: the file's with the new items at its end, else one of the items cells have.
    pub(crate) fn part(&self) -> Vec<u8> {
        let items = |from: usize| {
            let mut out = String::new();
            for (text, rich) in self.list.iter().skip(from) {
                out.push_str("<si>");
                crate::rich::write_item(&mut out, text, rich.as_deref());
                out.push_str("</si>");
            }
            out
        };
        if let Some((bytes, given)) = &self.file {
            if self.list.len() == *given {
                return bytes.to_vec();
            }
            let text = String::from_utf8_lossy(bytes);
            // After the last item: what the part is extended by stands behind them.
            let last = spans(&text).and_then(|items| items.last().map(|last| last.end));
            let end = last.or_else(|| text.find("<extLst")).or_else(|| text.rfind("</sst>")).unwrap_or(text.len());
            let (start, rest) = (text.get(..end).unwrap_or_default(), text.get(end..).unwrap_or_default());
            let start = counted(start, &[("uniqueCount", self.list.len() as u64), ("count", self.count)]);
            return format!("{start}{}{rest}", items(*given)).into_bytes();
        }
        format!(
            "{}<sst xmlns=\"{}\" count=\"{}\" uniqueCount=\"{}\">{}</sst>",
            crate::write::XML_DECL,
            crate::write::NS_MAIN,
            self.count,
            self.list.len(),
            items(0)
        )
        .into_bytes()
    }

    /// Whether anything was added to the file's.
    pub(crate) fn added(&self) -> bool {
        self.file.as_ref().is_some_and(|(_, given)| self.list.len() > *given)
    }

    /// The items, for the file this was written to.
    pub(crate) fn items(&self) -> &[Item] {
        &self.list
    }

    /// For the writing of the workbook as it is, after the one as it was read: the same items, and
    /// those the first writing used.
    pub(crate) fn again(mut self) -> (Strings, HashSet<u32>) {
        let used = std::mem::take(&mut self.used);
        self.count = 0;
        (self, used)
    }

    pub(crate) fn used(&self) -> &HashSet<u32> {
        &self.used
    }
}

/// `start`, the beginning of a part up to within its root element, with these attributes of that
/// element as given where it has them.
fn counted(start: &str, attributes: &[(&str, u64)]) -> String {
    let Some(at) = start.find("<sst") else { return start.to_owned() };
    let end = start.get(at..).and_then(|rest| rest.find('>')).map_or(start.len(), |end| at + end);
    let mut tag = start.get(at..end).unwrap_or_default().to_owned();
    for (name, value) in attributes {
        let named = format!(" {name}=");
        let Some(from) = tag.find(&named).map(|at| at + named.len()) else { continue };
        let Some(quote) = tag.get(from..).and_then(|rest| rest.chars().next()).filter(|c| matches!(c, '"' | '\'')) else { continue };
        let Some(to) = tag.get(from + 1..).and_then(|rest| rest.find(quote)).map(|to| from + 1 + to) else { continue };
        tag.replace_range(from + 1..to, &value.to_string());
    }
    format!("{}{tag}{}", start.get(..at).unwrap_or_default(), start.get(end..).unwrap_or_default())
}

/// Where each item (`si`) of a shared strings part is written. `None` where that cannot be told.
fn spans(text: &str) -> Option<Vec<std::ops::Range<usize>>> {
    // Markup in which `<si` would be no item.
    if text.contains("<!") {
        return None;
    }
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(start) = text.get(at..)?.find("<si").map(|found| at + found) {
        let next = *text.as_bytes().get(start + 3)?;
        let tag = start + text.get(start..)?.find('>')?;
        let end = match next {
            b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n' if text.as_bytes().get(tag - 1) == Some(&b'/') => tag + 1,
            b'>' | b' ' | b'\t' | b'\r' | b'\n' => tag + text.get(tag..)?.find("</si>")? + "</si>".len(),
            // An element of another name.
            _ => {
                at = tag;
                continue;
            }
        };
        out.push(start..end);
        at = end;
    }
    Some(out)
}

/// The part `bytes` with nothing in the items `gone`: a text nobody has any more is not left in the
/// file. `None` where the items cannot be told apart.
pub(crate) fn without_items(bytes: &[u8], gone: &HashSet<u32>) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (item, span) in (0u32..).zip(spans(text)?) {
        if gone.contains(&item) {
            out.push_str(text.get(at..span.start)?);
            out.push_str("<si><t/></si>");
            at = span.end;
        }
    }
    out.push_str(text.get(at..)?);
    Some(out.into_bytes())
}

/// `text` without its comments; `None` where one has no end.
fn without_comments(text: &str) -> Option<Cow<'_, str>> {
    if !text.contains("<!--") {
        return Some(Cow::Borrowed(text));
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("<!--") {
        out.push_str(before);
        rest = comment.split_once("-->")?.1;
    }
    out.push_str(rest);
    Some(Cow::Owned(out))
}

/// The shared strings the cells of a worksheet part have. `None` where that cannot be told.
pub(crate) fn strings_of(sheet: &[u8]) -> Option<HashSet<u32>> {
    let mut out = HashSet::new();
    let text = without_comments(std::str::from_utf8(sheet).ok()?)?;
    let mut rest = text.as_ref();
    // Markup in which `<c` would be no cell, or cells of another prefix.
    if rest.contains("<!") || (rest.contains(":sheetData") && !rest.contains("<sheetData")) {
        return None;
    }
    // A cell: `<c …>` with `t="s"`, then its `<v>`.
    while let Some(at) = rest.find("<c") {
        rest = rest.get(at + 2..)?;
        if !rest.starts_with([' ', '\t', '\r', '\n', '>']) {
            continue;
        }
        let end = rest.find('>')?;
        let tag = rest.get(..end)?;
        rest = rest.get(end + 1..)?;
        if tag.ends_with('/') || !(tag.contains("t=\"s\"") || tag.contains("t='s'") || tag.contains("t =") || tag.contains("= ")) {
            continue;
        }
        let cell = rest.get(..rest.find("</c>")?)?;
        if let Some(value) = cell.find("<v").and_then(|at| cell.get(at..)).and_then(|v| v.split_once('>')).map(|(_, v)| v)
            && let Ok(item) = value.split('<').next().unwrap_or_default().trim().parse::<u32>()
        {
            out.insert(item);
        }
    }
    Some(out)
}

/// The cell formats of a file with what a workbook written over it adds to them.
#[derive(Clone)]
pub(crate) struct Formats {
    bytes: Arc<Vec<u8>>,
    /// The part, for adding to it.
    part: Document,
    added: bool,
    /// The cell formats by the style they were read as; new ones by theirs.
    formats: HashMap<Style, u32>,
    fonts: HashMap<Font, u32>,
    fills: HashMap<Fill, u32>,
    borders: HashMap<Borders, u32>,
    /// The file's own number formats by their code.
    codes: HashMap<String, u32>,
    last_code: u32,
    dxfs: Vec<Style>,
    /// Every cell format in order: the file's, then the new ones.
    list: Vec<Style>,
    /// The named style plain cells have.
    normal: u32,
    /// What a cell format names to be a checkbox.
    checkbox: Option<u32>,
}

impl Formats {
    /// The formats of a file: its styles part `bytes`, its cell formats and differential formats as
    /// they were read. `None` where that part is not one formats can be added to. `bags`: the file
    /// has feature property bags of its own.
    pub(crate) fn of_file(bytes: Arc<Vec<u8>>, formats: &[Style], dxfs: &[Style], bags: bool) -> Option<Formats> {
        let text = std::str::from_utf8(&bytes).ok()?;
        let part = tree::parse(text.trim_start_matches('\u{feff}')).ok()?;
        let read = crate::xml::parse(&bytes).ok()?;
        // Another prefix, the strict form of the standard: its elements are not written like ours.
        if part.root.name != "styleSheet" || part.root.attr("xmlns") != Some(crate::write::NS_MAIN) {
            return None;
        }
        let styles = styles::read_styles(&read);
        if styles.xfs.len() != formats.len() || formats.is_empty() || styles.dxfs.len() != dxfs.len() {
            return None;
        }
        let mut out = Formats {
            bytes: bytes.clone(),
            added: false,
            formats: HashMap::new(),
            fonts: HashMap::new(),
            fills: HashMap::new(),
            borders: HashMap::new(),
            codes: HashMap::new(),
            last_code: styles.num_fmts.keys().copied().max().unwrap_or(0).max(163),
            dxfs: dxfs.to_vec(),
            list: formats.to_vec(),
            normal: read.child("cellXfs").and_then(|all| all.kids("xf").next()?.attr_u32("xfId")).unwrap_or(0),
            checkbox: None,
            part,
        };
        for (at, font) in (0u32..).zip(styles.fonts) {
            out.fonts.entry(font).or_insert(at);
        }
        // A gradient is read as its first colour: no plain fill is to become one.
        let gradients: Vec<bool> =
            read.child("fills").map(|all| all.kids("fill").map(|fill| fill.child("gradientFill").is_some()).collect()).unwrap_or_default();
        let gradient = |fill: u32| gradients.get(fill as usize).copied().unwrap_or(false);
        for (at, fill) in (0u32..).zip(styles.fills).filter(|(at, _)| !gradient(*at)) {
            out.fills.entry(fill).or_insert(at);
        }
        for (at, borders) in (0u32..).zip(styles.borders) {
            out.borders.entry(borders).or_insert(at);
        }
        let mut codes: Vec<_> = styles.num_fmts.into_iter().collect();
        codes.sort_unstable();
        for (id, code) in codes {
            out.codes.entry(code).or_insert(id);
        }
        // Of formats that read the same, one that says nothing more, else the first.
        let elements: Vec<&El> = read.child("cellXfs").map(|all| all.kids("xf").collect()).unwrap_or_default();
        let more = |at: usize| {
            elements.get(at).is_none_or(|xf| {
                let more = ["quotePrefix", "pivotButton"].iter().any(|flag| xf.flag(flag, false));
                let aligned =
                    xf.child("alignment").is_some_and(|a| ["readingOrder", "relativeIndent", "justifyLastLine"].iter().any(|k| a.attr(k).is_some()));
                more || aligned || xf.attr_u32("fillId").is_some_and(gradient)
            })
        };
        for plain in [true, false] {
            for (at, style) in formats.iter().enumerate().filter(|(at, _)| more(*at) != plain) {
                out.formats.entry(style.clone()).or_insert(at as u32);
            }
        }
        // Unstyled cells have the first format, whatever others read like it.
        if let Some(first) = formats.first() {
            out.formats.insert(first.clone(), 0);
        }
        out.checkbox = formats.iter().position(|style| style.checkbox).and_then(|at| styles.xf_complements.get(at).copied().flatten());
        if out.checkbox.is_none() && !bags {
            out.checkbox = Some(0);
        }
        Some(out)
    }

    /// Whether `style` can be written with the file's formats: a checkbox needs the bags it hangs on.
    pub(crate) fn fits(&self, style: &Style) -> bool {
        !style.checkbox || self.checkbox.is_some()
    }

    /// The number of the cell format `style`.
    pub(crate) fn format(&mut self, style: &Style) -> u32 {
        if let Some(at) = self.formats.get(style) {
            return *at;
        }
        let ids = self.ids(style);
        let xml = styles::format_xml(style, ids, self.normal, self.checkbox.unwrap_or(0));
        let at = self.add("cellXfs", &xml);
        self.formats.insert(style.clone(), at);
        self.list.push(style.clone());
        at
    }

    /// The numbers of the parts of `style`: its number format, font, fill and border.
    fn ids(&mut self, style: &Style) -> [u32; 4] {
        let font = match self.fonts.get(&style.font) {
            Some(at) => *at,
            None => {
                let at = self.add("fonts", &styles::font_xml(&style.font, false));
                self.fonts.insert(style.font.clone(), at);
                at
            }
        };
        let fill = match self.fills.get(&style.fill) {
            Some(at) => *at,
            None => {
                let at = self.add("fills", &styles::fill_xml(&style.fill, false));
                self.fills.insert(style.fill, at);
                at
            }
        };
        let border = match self.borders.get(&style.borders) {
            Some(at) => *at,
            None => {
                let at = self.add("borders", &styles::border_xml(&style.borders));
                self.borders.insert(style.borders, at);
                at
            }
        };
        [self.code(style.num_fmt.as_str()), font, fill, border]
    }

    /// The number of the differential format `style`.
    pub(crate) fn differential(&mut self, style: &Style) -> u32 {
        if let Some(at) = self.dxfs.iter().position(|own| own == style) {
            return at as u32;
        }
        let xml = styles::dxf_xml(style, &mut |code| self.code(code));
        self.dxfs.push(style.clone());
        self.add("dxfs", &xml)
    }

    /// The number of the number format `code`: the file's own, one every file has, or a new one.
    pub(crate) fn code(&mut self, code: &str) -> u32 {
        if let Some(id) = self.codes.get(code) {
            return *id;
        }
        let known = crate::tables::builtin_id(code).filter(|id| !self.codes.values().any(|own| own == id));
        if let Some(id) = known {
            return id;
        }
        self.last_code += 1;
        let id = self.last_code;
        self.codes.insert(code.to_owned(), id);
        self.add("numFmts", &styles::code_xml(id, code));
        id
    }

    /// Adds a named style after the others.
    pub(crate) fn name(&mut self, name: &str, style: &Style, info: Option<&CellStyleInfo>) {
        let ids = self.ids(style);
        let at = self.add("cellStyleXfs", &styles::named_format_xml(style, ids, info));
        self.add("cellStyles", &styles::cell_style_xml(name, at, info));
    }

    /// Adds an element to one of the part's lists; its number there.
    fn add(&mut self, list: &str, xml: &str) -> u32 {
        self.added = true;
        let Ok(element) = tree::parse(xml).map(|part| part.root) else { return 0 };
        if self.part.root.child(list).is_none() {
            let before = styles::LISTS.iter().position(|own| *own == list).and_then(|at| styles::LISTS.get(..at)).unwrap_or_default();
            self.part.root.put(Element::new(list), before);
        }
        let Some(list) = self.part.root.child_mut(list) else { return 0 };
        let at = list.elements().filter(|own| own.local() == element.local()).count();
        list.children.push(Node::Element(element));
        list.set_attr("count", &(at + 1).to_string());
        at as u32
    }

    pub(crate) fn part(&self) -> Vec<u8> {
        if !self.added {
            return self.bytes.to_vec();
        }
        let text = String::from_utf8_lossy(&self.bytes);
        // What stands before the root, as the file has it.
        let head = text.find("<styleSheet").and_then(|at| text.get(..at)).unwrap_or(crate::write::XML_DECL);
        let mut out = head.to_owned();
        let _ = write!(out, "{}", tree::write(&Document { prolog: Vec::new(), root: self.part.root.clone() }));
        out.into_bytes()
    }

    /// Whether anything was added to the file's.
    pub(crate) fn added(&self) -> bool {
        self.added
    }

    /// The cell formats and the differential formats, for the file this was written to.
    pub(crate) fn lists(&self) -> (Vec<Style>, Vec<Style>) {
        (self.list.clone(), self.dxfs.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::NS_MAIN;

    fn item(text: &str) -> Item {
        (Arc::from(text), None)
    }

    fn strings(text: &str, items: &[Item]) -> Option<Strings> {
        Strings::of_file(Arc::new(text.as_bytes().to_vec()), items)
    }

    #[test]
    fn a_new_text_goes_after_the_files_own() {
        let file = "<?xml version=\"1.0\"?>\r\n<sst xmlns=\"m\" count=\"9\" uniqueCount='2'><si><t>One</t><rPh sb=\"0\"/></si><si><t xml:space=\"preserve\"> Two</t></si></sst>\n";
        let mut table = strings(file, &[item("One"), item(" Two")]).unwrap();
        assert_eq!((table.index(" Two"), table.index("One")), (1, 0));
        assert_eq!(table.part(), file.as_bytes(), "nothing new");
        assert_eq!((table.index("Three"), table.index("Three")), (2, 2));
        let now = file.replace("count=\"9\"", "count=\"4\"").replace("'2'", "'3'").replace("</sst>", "<si><t>Three</t></si></sst>");
        assert_eq!(String::from_utf8(table.part()).unwrap(), now);
        assert_eq!(table.items().len(), 3);
    }

    #[test]
    fn strings_written_another_way_are_left_alone() {
        for (file, items) in [
            ("<x:sst xmlns:x=\"m\"><x:si><x:t>One</x:t></x:si></x:sst>", vec![item("One")]),
            ("<sst><si><t>One</t></si></sst>", vec![item("One"), item("Two")]),
            ("<sst><!-- <si> --><si><t>One</t></si></sst>", vec![item("One")]),
            ("<sst/>", vec![]),
        ] {
            assert!(strings(file, &items).is_none(), "{file}");
        }
    }

    #[test]
    fn a_text_nobody_has_any_more_leaves_the_file() {
        let file = b"<sst><si><t>One</t></si><si/><si ><r><t>T</t></r><r><t>wo</t></r></si><sig/></sst>";
        let out = without_items(file, &HashSet::from([0, 2])).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "<sst><si><t/></si><si/><si><t/></si><sig/></sst>");
        assert_eq!(without_items(file, &HashSet::new()).unwrap(), file);
    }

    #[test]
    fn the_strings_of_a_sheet_are_those_its_cells_have() {
        let sheet = "<cols><col min=\"1\"/></cols><row><c r=\"A1\" t=\"s\"><v>4</v></c><c r=\"B1\"><v>7</v></c><c r=\"C1\" t='s' s=\"3\"><f>A1</f><v> 9 </v></c><c r=\"D1\" t=\"s\"/><c r=\"E1\" t=\"str\"><v>8</v></c></row>";
        assert_eq!(strings_of(sheet.as_bytes()).unwrap(), HashSet::from([4, 9]));
        let commented = format!("<!-- by hand --><sheetData><!-- <c t=\"s\"><v>1</v></c> -->{sheet}</sheetData>");
        assert_eq!(strings_of(commented.as_bytes()).unwrap(), HashSet::from([4, 9]));
        for other in ["<x:worksheet><x:sheetData/></x:worksheet>", "<sheetData><![CDATA[<c>]]></sheetData>", "<sheetData/><!-- open"] {
            assert_eq!(strings_of(other.as_bytes()), None);
        }
    }

    const STYLES: &str = "<?xml version=\"1.0\"?>\r\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:v=\"v\" v:own=\"1\"><numFmts count=\"1\"><numFmt numFmtId=\"170\" formatCode=\"0.000\"/></numFmts><fonts count=\"1\" v:known=\"1\"><font><sz val=\"11\"/><name val=\"Arial\"/></font></fonts><fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><gradientFill><stop position=\"0\"><color rgb=\"FFFF0000\"/></stop></gradientFill></fill></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf/></cellStyleXfs><cellXfs count=\"3\"><xf xfId=\"0\"/><xf numFmtId=\"170\" quotePrefix=\"1\"/><xf numFmtId=\"170\"/></cellXfs></styleSheet>";

    fn formats(text: &str) -> Option<Formats> {
        let read = styles::read_styles(&crate::xml::parse(text.as_bytes()).unwrap());
        Formats::of_file(Arc::new(text.as_bytes().to_vec()), &read.xfs, &read.dxfs, false)
    }

    #[test]
    fn a_new_look_goes_after_the_files_own() {
        let mut table = formats(STYLES).unwrap();
        let plain = table.list[0].clone();
        assert_eq!(table.format(&plain), 0);
        let mut coded = plain.clone();
        coded.num_fmt = kition_sheet_model::NumFmt::new("0.000");
        assert_eq!(table.format(&coded), 2, "the one that says nothing more");
        assert_eq!(table.part(), STYLES.as_bytes(), "nothing new");
        // A plain red is not the gradient that is read as one.
        let mut red = plain;
        red.fill = Fill::solid(kition_sheet_model::Color::Rgb(0xFF_0000));
        red.num_fmt = kition_sheet_model::NumFmt::new("0.0000");
        assert_eq!((table.format(&red), table.format(&red)), (3, 3));
        assert_eq!(table.differential(&red), 0);
        let part = String::from_utf8(table.part()).unwrap();
        assert!(part.starts_with("<?xml version=\"1.0\"?>\r\n<styleSheet xmlns="), "{part}");
        for kept in ["v:own=\"1\"", "v:known=\"1\"", "<gradientFill>", "quotePrefix=\"1\""] {
            assert!(part.contains(kept), "{kept}: {part}");
        }
        let read = styles::read_styles(&crate::xml::parse(part.as_bytes()).unwrap());
        assert_eq!(read.xfs.len(), 4);
        assert_eq!(read.xfs[3], red);
        assert_eq!((read.dxfs.len(), read.fills.len()), (1, 4));
        assert_eq!(read.num_fmts.get(&171).map(String::as_str), Some("0.0000"));
        let order: Vec<&str> = styles::LISTS.iter().copied().filter(|list| part.contains(&format!("<{list} "))).collect();
        let places: Vec<_> = order.iter().map(|list| part.find(&format!("<{list} "))).collect();
        assert!(places.is_sorted(), "{order:?} {places:?}");
    }

    #[test]
    fn styles_written_another_way_are_left_alone() {
        assert!(formats(&STYLES.replace(NS_MAIN, "http://purl.oclc.org/ooxml/spreadsheetml/main")).is_none());
        assert!(
            formats(
                &STYLES.replace("<cellXfs count=\"3\"><xf xfId=\"0\"/><xf numFmtId=\"170\" quotePrefix=\"1\"/><xf numFmtId=\"170\"/></cellXfs>", "")
            )
            .is_none()
        );
    }
}
