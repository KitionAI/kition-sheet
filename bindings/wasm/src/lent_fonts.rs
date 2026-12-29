//! The fonts a workbook's text is drawn with: the families its host is asked to lend once it opened
//! and after each command that changed it (engine contract E9b; families, not faces: a family's bold
//! and italic come with it), and the files the kit brings that its text needs (E9c).

use std::collections::{HashMap, HashSet};

use kition_kit::fonts::FontUse;
use kition_sheet_engine::core::{CellRef, Value};
use kition_sheet_engine::model::{CellStore, Sheet, StyleId, Workbook};
use kition_sheet_engine::pdf::{Font, TextFont, text_width};
use kition_sheet_engine::shape_text;

use crate::draw::{Faces, Line};

/// What the number formats that write numbers and weekdays in Chinese write (`[DBNum1]`, `aaaa`),
/// which is not in the format's own code.
const CHINESE_NUMBERS: &str = "〇一二三四五六七八九十百千万亿零壹贰叁肆伍陆柒捌玖拾佰仟星期日年月";

/// What one workbook asked for so far. Each cell is looked at once, and again when it changes:
/// the question comes after every command, of a workbook that may have a million cells.
#[derive(Default)]
pub(crate) struct Used {
    /// The cells looked at, by their sheet's place and number. A copy shares its cells with the
    /// workbook, but for those changed since.
    cells: HashMap<(usize, u32), CellStore>,
    seen: HashSet<String>,
    families: Vec<FontUse>,
    texts: Vec<Text>,
}

/// The characters of the text set in one font and style.
struct Text {
    family: String,
    bold: bool,
    italic: bool,
    characters: Characters,
    /// Some of them came since the faces that draw them were last looked for.
    changed: bool,
}

/// A set of characters, a bit for each.
#[derive(Default)]
struct Characters(Vec<u64>);

impl Characters {
    fn insert(&mut self, c: char) -> bool {
        let (at, bit) = (u32::from(c) as usize / 64, 1_u64 << (u32::from(c) % 64));
        if self.0.len() <= at {
            self.0.resize(at + 1, 0);
        }
        let Some(word) = self.0.get_mut(at) else { return false };
        let new = *word & bit == 0;
        *word |= bit;
        new
    }

    fn text(&self) -> String {
        let bits = |(at, word): (usize, &u64)| {
            let word = *word;
            (0..64_u32).filter(move |bit| word & (1 << bit) != 0).filter_map(move |bit| char::from_u32(at as u32 * 64 + bit))
        };
        self.0.iter().enumerate().flat_map(bits).collect()
    }
}

impl Used {
    /// The families `workbook` uses, each once in any case, in the order found. One it no longer
    /// uses stays: a host is asked for a family once.
    pub(crate) fn families(&mut self, workbook: &Workbook) -> Vec<FontUse> {
        self.cells.retain(|(index, id), _| workbook.sheets.get(*index).is_some_and(|sheet| sheet.sheet_id == *id));
        // The texts of the styles met in this look: the cells of one share a place in `texts`.
        let mut styles = HashMap::new();
        for (index, sheet) in workbook.sheets.iter().enumerate() {
            let before = self.cells.insert((index, sheet.sheet_id), sheet.cells.clone());
            match &before {
                Some(before) => sheet.cells.diff(before).into_iter().for_each(|at| self.cell(workbook, sheet, at, &mut styles)),
                None => sheet.cells.iter().for_each(|(at, _)| self.cell(workbook, sheet, at, &mut styles)),
            }
            for shape in &sheet.shapes {
                for run in shape_text::shape_text(shape).paras.iter().flat_map(|para| &para.runs) {
                    let family = shape_text::family(run, &workbook.theme);
                    self.family(family);
                    self.text(family, run.bold, run.italic, &run.text);
                }
            }
            self.drawings(workbook, index, sheet, before.is_none());
            if !sheet.print.header.is_empty() || !sheet.print.footer.is_empty() {
                let family = &workbook.styles.get(StyleId::DEFAULT).font.name;
                self.family(family);
                for text in [&sheet.print.header, &sheet.print.footer, &sheet.name] {
                    self.text(family, false, false, text);
                }
            }
        }
        self.families.clone()
    }

    /// The files of the package that draw the workbook's text, on the grid and in a PDF, are asked for
    /// (`faces` and `kition_sheet_engine::pdf` note the file of a face text is measured in), all before
    /// the grid is first painted.
    pub(crate) fn want(&mut self, workbook: &Workbook, faces: &Faces) {
        if self.cells.is_empty() {
            self.families(workbook);
        }
        for text in &mut self.texts {
            if !std::mem::take(&mut text.changed) {
                continue;
            }
            let characters = text.characters.text();
            Line { font: &faces.pick(&text.family, text.bold, text.italic).face, size: 10.0, text: &characters }.width();
            text_width(TextFont::named(Font::styled(Font::family_for(&text.family), text.bold, text.italic), &text.family), 10.0, &characters);
        }
    }

    /// The fonts of a cell that shows something: its own, and those of its text's runs.
    fn cell(&mut self, workbook: &Workbook, sheet: &Sheet, at: CellRef, styles: &mut HashMap<StyleId, usize>) {
        let Some(cell) = sheet.cells.get(at).filter(|cell| !cell.value.is_empty()) else { return };
        let style = workbook.styles.get(cell.style);
        let text = match styles.get(&cell.style) {
            Some(text) => *text,
            None => {
                self.family(&style.font.name);
                let text = self.text(&style.font.name, style.font.bold, style.font.italic, &style.num_fmt.0);
                let code = style.num_fmt.0.to_ascii_lowercase();
                if code.contains("dbnum") || code.contains("aaa") {
                    self.characters(text, CHINESE_NUMBERS);
                }
                styles.insert(cell.style, text);
                text
            }
        };
        match (cell.runs(), &cell.value) {
            (Some(rich), _) => {
                for run in &rich.runs {
                    let font = run.font.resolve(&style.font);
                    self.family(&font.name);
                    self.text(&font.name, font.bold, font.italic, &run.text);
                }
            }
            (None, Value::Text(shown)) => self.characters(text, shown),
            _ => {}
        }
    }

    /// The text of `sheet`'s charts, diagrams and form controls. The cells a chart names are read when
    /// the sheet is `new`; what they hold later is found when the chart is drawn.
    fn drawings(&mut self, workbook: &Workbook, index: usize, sheet: &Sheet, new: bool) {
        let body = &workbook.theme.minor_font;
        for chart in &sheet.charts {
            let mut words = serde_json::to_string(&chart.chart).unwrap_or_default();
            if new {
                let data = kition_sheet_chart::resolve(workbook, index, chart);
                words.extend(data.categories.into_iter().chain(data.series.into_iter().map(|series| series.name)));
            }
            self.text(body, false, false, &words);
            self.text(body, true, false, &words);
        }
        for diagram in &sheet.diagrams {
            self.text(body, false, false, &String::from_utf8_lossy(diagram.part("drawing").map_or(&[], |part| &part.data)));
        }
        if !sheet.charts.is_empty() || !sheet.diagrams.is_empty() {
            self.family(body);
        }
        for control in &sheet.form_controls {
            // In the built-in face.
            self.text("", false, false, &control.text);
        }
    }

    /// Adds `text`, set in a font and style; answers its place in `texts`.
    fn text(&mut self, family: &str, bold: bool, italic: bool, text: &str) -> usize {
        let found = self.texts.iter().position(|text| (text.family.as_str(), text.bold, text.italic) == (family, bold, italic));
        let at = found.unwrap_or_else(|| {
            let mut characters = Characters::default();
            // The room a cell has is counted in digits, and numbers are written with them.
            for digit in '0'..='9' {
                characters.insert(digit);
            }
            self.texts.push(Text { family: family.to_owned(), bold, italic, characters, changed: true });
            self.texts.len() - 1
        });
        self.characters(at, text);
        at
    }

    /// Adds the characters of `text`: the page draws them until their font came.
    fn characters(&mut self, at: usize, text: &str) {
        let Some(known) = self.texts.get_mut(at) else { return };
        for c in text.chars().filter(|c| !c.is_control()) {
            known.changed |= known.characters.insert(c);
        }
    }

    fn family(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !self.seen.contains(name) {
            self.seen.insert(name.to_owned());
            if !self.families.iter().any(|used| used.font_family.eq_ignore_ascii_case(name)) {
                self.families.push(FontUse::family(name));
            }
        }
    }
}
