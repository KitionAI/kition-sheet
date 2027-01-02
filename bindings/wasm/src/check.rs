//! What [`KitDocument::check`](kition_kit::KitDocument::check) reports on a workbook (Kit
//! Standard 2.0 A21): formulas that end in an error or go round in a circle, defined names that
//! point nowhere, merged ranges that overlap or hide values, and formulas that read a single cell
//! beyond the data of its sheet. A target names the sheet by its id (`part`, `sheet:<id>`)
//! and the cell or range in A1 notation.
//!
//! Codes: `sheet.formula-error`, `sheet.circular-reference`, `sheet.broken-name`,
//! `sheet.overlapping-merges`, `sheet.merge-hides-data`,
//! `sheet.reference-outside-data`, `sheet.font-substituted`, `sheet.missing-glyph`, `sheet.not-kept`
//! (what the file held that the workbook does not, what a save puts in an Excel file otherwise than
//! the workbook has it, and pivot tables it leaves out), and
//! `sheet.truncated` when a code is found more often than
//! [`PER_CODE`] times.

use std::collections::BTreeMap;

use kition_kit::diagnostics::{Diagnostic, Severity, Target};
use kition_sheet_engine::DocState;
use kition_sheet_engine::cmd::data;
use kition_sheet_engine::core::{CellError, RangeRef, Value};
use kition_sheet_engine::formula::{Expr, RefKind, SheetSel, quote_sheet};
use kition_sheet_engine::io::{self, Conversion, Converted, Outcome, Place, ReadReport};
use kition_sheet_engine::model::{PivotTable, Sheet, Workbook};
use serde_json::json;

use crate::draw::Faces;
use crate::ids;

/// At most this many diagnostics of one code; the rest are counted in one `sheet.truncated`.
pub const PER_CODE: usize = 100;

/// What the file that a save of the workbook writes has otherwise than the workbook and the file that
/// was opened.
#[derive(Default)]
pub struct Saved {
    /// What the workbook does not have of the file that was opened, and the new one has no more.
    lost: Vec<String>,
    /// What the workbook does not have of it, where the new one could not be made to look for it.
    unknown: Vec<String>,
    /// What the workbook does not have of it, and the new one still has: a save writes what nobody
    /// changed as the file has it.
    kept: Vec<String>,
    /// What changes no cell and no page, and the new one has no more.
    gone: Vec<String>,
    /// What else is told of the file that was opened, for information.
    notes: Vec<String>,
    /// What an Excel file has otherwise than the workbook.
    converted: Vec<Converted>,
    /// Where the comments were whose cells were deleted.
    threads: Vec<String>,
}

impl Saved {
    /// Of a save of `state` now. Nothing is lost in a `.ksheet` nor of a file that nobody changed, and
    /// what a plain-text file leaves out is not asked for.
    pub fn of(state: &DocState) -> Saved {
        if state.ksheet.is_some() || state.plain_text.is_some() {
            return Saved::default();
        }
        Saved { threads: lost_threads(&state.wb), ..Saved::file(state) }
    }

    /// Of the Excel file a save of `state` writes now. It is written only where it may lack something.
    fn file(state: &DocState) -> Saved {
        if state.opened.holds(state) {
            return Saved { kept: state.read.losses().cloned().collect(), notes: state.read.notes.clone(), ..Saved::default() };
        }
        if state.read.warnings.is_empty() && !io::may_convert(&state.wb) {
            return Saved::default();
        }
        let name = format!("x.{}", state.opened.format().as_deref().unwrap_or("xlsx"));
        match io::converted(|| io::copy_bytes(state, &name)) {
            (Ok(bytes), converted) => Saved::written(&state.read, &bytes, converted),
            // Nobody can look into it; what it would have otherwise is told as of a file of its own.
            (Err(_), _) => Saved::not_looked_at(&state.read, io::converted(|| io::save_bytes(&state.wb, "x.xlsx")).1),
        }
    }

    /// Of a file that could not be written, or not be read again: it may lack anything `read` tells of.
    fn not_looked_at(read: &ReadReport, converted: Vec<Converted>) -> Saved {
        Saved { unknown: read.losses().cloned().collect(), notes: read.notes.clone(), converted, ..Saved::default() }
    }

    /// Of the Excel file `bytes`, written of a workbook whose file read as `read`, in which its writer
    /// `converted` something.
    pub fn written(read: &ReadReport, bytes: &[u8], converted: Vec<Converted>) -> Saved {
        if read.warnings.is_empty() {
            return Saved { converted, ..Saved::default() };
        }
        // What is still there is told of again by who reads that file.
        let Ok((_, now)) = io::open_reported("x.xlsx", bytes) else { return Saved::not_looked_at(read, converted) };
        let mut saved = Saved { converted, ..Saved::default() };
        for Outcome { told, lost, kept } in read.outcomes_in(&now) {
            // Of several that are told alike, how many it is.
            let some = |n: usize| {
                if n == lost + kept { told.clone() } else { format!("{} ({n} of {})", told.trim_end_matches('.'), lost + kept) }
            };
            let note = read.notes.contains(told);
            if lost > 0 {
                (if note { &mut saved.gone } else { &mut saved.lost }).push(some(lost));
            }
            if kept > 0 || lost == 0 {
                (if note { &mut saved.notes } else { &mut saved.kept }).push(some(kept));
            }
        }
        saved
    }

    /// What is lost of the file that was opened, a sentence each.
    pub fn lost(&self) -> impl Iterator<Item = &str> {
        self.lost.iter().map(|lost| lost.trim_end_matches('.'))
    }

    /// What may be lost of it, where nobody could look.
    pub fn unknown(&self) -> impl Iterator<Item = &str> {
        self.unknown.iter().map(|unknown| unknown.trim_end_matches('.'))
    }
}

/// Everything worth fixing in the workbook, errors first; `faces`: what the renderer draws text
/// with.
pub fn check(wb: &Workbook, saved: &Saved, faces: &Faces) -> Vec<Diagnostic> {
    check_with(wb, saved, faces, crate::draw::fonts_added())
}

/// [`check`], `added`: whether the host has added fonts (see [`fonts`]).
fn check_with(wb: &Workbook, saved: &Saved, faces: &Faces, added: bool) -> Vec<Diagnostic> {
    let mut found = Found::default();
    not_kept(wb, saved, &mut found);
    for sheet in &wb.sheets {
        formulas(wb, sheet, &mut found);
        merges(sheet, &mut found);
    }
    names(wb, &mut found);
    fonts(wb, faces, added, &mut found);
    found.finish()
}

/// What a save leaves out of the file or puts there otherwise (`sheet.not-kept`): what reading the
/// file left out and the save does too, the pivot tables whose source is gone, and what an Excel file
/// cannot have as the workbook has it. What the file keeps without the editor showing it, and what is
/// lost without a cell or a page changing, is for information.
fn not_kept(wb: &Workbook, saved: &Saved, found: &mut Found) {
    let mut push = |severity: Severity, told: String| found.push(Diagnostic::new("sheet.not-kept", severity, told));
    for lost in saved.lost() {
        push(Severity::Warning, format!("Not kept from the file that was opened: {lost}."));
    }
    for unknown in saved.unknown() {
        push(Severity::Warning, format!("May not be kept from the file that was opened: {unknown}."));
    }
    for gone in &saved.gone {
        push(Severity::Info, format!("Not kept from the file that was opened: {}.", gone.trim_end_matches('.')));
    }
    for (how, told) in conversions(wb, &saved.converted) {
        let slight = matches!(how, Conversion::InkPressure | Conversion::ChartStyle);
        push(if slight { Severity::Info } else { Severity::Warning }, told);
    }
    if let Some(told) = without_cells(&saved.threads) {
        push(Severity::Info, told);
    }
    for kept in &saved.kept {
        push(Severity::Info, format!("Not shown here, and kept in the file: {}.", kept.trim_end_matches('.')));
    }
    for note in &saved.notes {
        push(Severity::Info, format!("{}.", note.trim_end_matches('.')));
    }
    for (on, pivot, told) in plain_pivots(wb) {
        found.push(Diagnostic::new("sheet.not-kept", Severity::Warning, told).on(at(on, pivot.anchor.a1())));
    }
}

/// The pivot tables an Excel file holds as the cells of their reports only, each with its sheet and
/// what to say of it.
fn plain_pivots(wb: &Workbook) -> impl Iterator<Item = (&Sheet, &PivotTable, String)> {
    let pivots = wb.sheets.iter().enumerate().flat_map(|(index, sheet)| sheet.pivots.iter().map(move |pivot| (index, &**sheet, pivot)));
    pivots.filter(move |&(index, _, pivot)| !kition_sheet_engine::io::keeps_pivot(wb, index, pivot)).map(|(_, sheet, pivot)| {
        let told = format!(
            "The pivot table {} on {} is saved as plain cells: its source {} is not in the workbook, or is too large.",
            pivot.name, sheet.name, pivot.source
        );
        (sheet, pivot, told)
    })
}

/// What an Excel workbook made of this one (`file.export` to `.xlsx` or `.xltx`) does not hold, a line
/// each; none when the file holds all of it.
pub struct LeftOut(Vec<String>);

impl LeftOut {
    /// The `note` of the answer.
    pub fn note(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| self.0.join(" "))
    }

    /// What the person who exports it in the editor is told.
    pub fn notice(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| format!("The Excel file does not hold all of this workbook:\n{}", self.0.join("\n")))
    }
}

/// What the file of `format` that was `written` of the workbook does not hold.
pub fn left_out(wb: &Workbook, written: &Saved, format: &str) -> LeftOut {
    const TOLD: usize = 5;
    let mut lines: Vec<String> = Vec::new();
    if wb.kept.has_macros() {
        lines.push(format!("The workbook's macros are left out: a .{format} file holds none."));
    }
    lines.extend(plain_pivots(wb).map(|(_, _, told)| told));
    lines.extend(written.lost().map(|lost| format!("Left out, of the file that was opened: {lost}.")));
    lines.extend(written.unknown().map(|unknown| format!("May be left out, of the file that was opened: {unknown}.")));
    let more = lines.len().saturating_sub(TOLD);
    lines.truncate(TOLD);
    if more > 0 {
        lines.push(format!("And {more} more, which sheet_check lists."));
    }
    lines.extend(conversions(wb, &written.converted).into_iter().map(|(_, told)| told));
    lines.extend(without_cells(&lost_threads(wb)));
    LeftOut(lines)
}

/// Where the comments were whose cells were deleted.
fn lost_threads(wb: &Workbook) -> Vec<String> {
    wb.lost_threads.iter().map(|lost| lost.label.clone()).collect()
}

/// What an Excel file, whose comments are each on a cell, has of the comments that were at `places`.
fn without_cells(places: &[String]) -> Option<String> {
    const TOLD: usize = 5;
    let more = places.len().saturating_sub(TOLD);
    let more = if more > 0 { format!(", … (+{more})") } else { String::new() };
    let named = places.get(..TOLD).unwrap_or(places).join(", ");
    (!places.is_empty()).then(|| format!("Comments whose cells were deleted have no place in an Excel file: {named}{more}."))
}

/// What the writer of an Excel file had to put there otherwise than the workbook has it, a line for
/// each kind with the first of them.
fn conversions(wb: &Workbook, converted: &[Converted]) -> Vec<(Conversion, String)> {
    const TOLD: usize = 5;
    let place = |it: &Converted| {
        let sheet = wb.sheet(it.sheet)?;
        Some(match it.at {
            Place::Object(id) if it.how == Conversion::Table => {
                format!("{} ({})", sheet.name, sheet.tables.iter().find(|table| table.id == id)?.name)
            }
            Place::Object(id) => format!("{} (drawing:{id})", sheet.name),
            Place::Cell(cell) if it.how == Conversion::ErrorValue => {
                let Some(Value::Error(error)) = sheet.value_ref(cell) else { return None };
                let there = if *error == CellError::Circ { "0" } else { "#VALUE!" };
                format!("{}!{} ({} → {there})", sheet.name, cell.a1(), error.as_str())
            }
            Place::Cell(cell) if it.how == Conversion::DateText && !data::tells_text_from_dates(wb, it.sheet, cell) => return None,
            Place::Cell(cell) => format!("{}!{}", sheet.name, cell.a1()),
        })
    };
    let kinds = [
        (Conversion::ErrorValue, "An Excel file has no code for the error values of these cells, which are saved as others"),
        (Conversion::HeaderCell, "Table headers are saved as their column's name in plain text"),
        (Conversion::Table, "Tables without a row under their header are saved as plain cells"),
        (Conversion::Picture, "Pictures whose file is missing are left out"),
        (Conversion::Icon, "Icons are saved as rectangles with their name as text"),
        (Conversion::InkPressure, "Ink is saved without the pressure of the pen"),
        (Conversion::ChartStyle, "Charts are saved without their style number"),
        (Conversion::DateText, "Filters that show a text without the dates that look like it are saved as showing both"),
    ];
    let lines = kinds.into_iter().filter_map(|(how, said)| {
        let places: Vec<String> = converted.iter().filter(|it| it.how == how).filter_map(place).collect();
        let more = places.len().saturating_sub(TOLD);
        let more = if more > 0 { format!(", … (+{more})") } else { String::new() };
        (!places.is_empty()).then(|| (how, format!("{said}: {}{more}.", places.get(..TOLD).unwrap_or(&places).join(", "))))
    });
    lines.collect()
}

/// What the person who opened a file is told when a save of it may lose something: the first
/// losses, and how many more there are.
pub fn lost_notice(read: &ReadReport) -> Option<String> {
    const TOLD: usize = 3;
    let lost: Vec<&str> = read.losses().map(String::as_str).collect();
    let mut lines = vec![LOST];
    lines.extend(lost.iter().take(TOLD));
    let more = lost.len().saturating_sub(TOLD);
    let more = (more > 0).then(|| format!("and {more} more"));
    lines.extend(more.as_deref());
    (!lost.is_empty()).then(|| lines.join("\n"))
}

const LOST: &str = "Not all of this file is in the workbook that opened, and a save may leave it out. Keep a copy of the file if you need it:";

/// Fonts the renderer draws in another face (`sheet.font-substituted`: text takes other widths
/// than in its own font), and characters no face it has draws (`sheet.missing-glyph`: empty boxes).
/// A proprietary font drawn in the built-in face while the host has added no fonts at all is the
/// kit's own fallback, not reported; once the host adds fonts, a missing stand-in
/// is.
fn fonts(wb: &Workbook, faces: &Faces, added: bool, found: &mut Found) {
    // Per font name: how many cells use it and the first one.
    let mut used: BTreeMap<String, (usize, &Sheet, String)> = BTreeMap::new();
    let mut picked: BTreeMap<String, ab_glyph::FontArc> = BTreeMap::new();
    for sheet in &wb.sheets {
        for (cell, content) in sheet.cells.iter() {
            if content.value.is_empty() {
                continue;
            }
            let font = &wb.styles.get(content.style).font;
            let runs = content.runs();
            let mut names: Vec<&str> = vec![font.name.as_str()];
            if let Some(runs) = runs {
                names.extend(runs.runs.iter().filter_map(|run| run.font.name.as_deref()));
            }
            for name in &names {
                let entry = used.entry((*name).to_string()).or_insert_with(|| (0, sheet, cell.a1()));
                entry.0 += 1;
            }
            // Characters of text no face draws.
            let Value::Text(text) = &content.value else { continue };
            let mut missing: Vec<char> = Vec::new();
            let mut look = |name: &str, part: &str| {
                let face = picked.entry(name.to_string()).or_insert_with(|| faces.pick(name, false, false).face);
                for c in part.chars().filter(|c| !c.is_whitespace() && !kition_sheet_engine::pdf::is_unseen(*c)) {
                    if !crate::draw::draws(face, c) && !missing.contains(&c) && missing.len() < 20 {
                        missing.push(c);
                    }
                }
            };
            match runs {
                Some(runs) => {
                    for run in &runs.runs {
                        look(run.font.name.as_deref().unwrap_or(&font.name), &run.text);
                    }
                }
                None => look(&font.name, text),
            }
            if !missing.is_empty() {
                let chars: String = missing.iter().map(|c| format!("{c} (U+{:04X})", u32::from(*c))).collect::<Vec<_>>().join(", ");
                found.push(
                    Diagnostic::new(
                        "sheet.missing-glyph",
                        Severity::Warning,
                        format!(
                            "{}!{} has characters no font the renderer has draws; they show as empty boxes: {chars}. Add a font that has them.",
                            sheet.name,
                            cell.a1()
                        ),
                    )
                    .on(at(sheet, cell.a1())),
                );
            }
        }
    }
    for (name, (count, sheet, cell)) in used {
        let Some(substitute) = faces.substitute(&name) else { continue };
        if substitute.stand_in.is_some() && !added {
            continue;
        }
        let face = if substitute.mono { "monospace" } else { "sans" };
        let add = match substitute.stand_in {
            Some(open) => format!("add {}, its metric-compatible stand-in", capitalised(open)),
            None => format!("add a {name} font file"),
        };
        let cells = if count == 1 { "1 cell".to_string() } else { format!("{count} cells") };
        found.push(
            Diagnostic::new(
                "sheet.font-substituted",
                Severity::Info,
                format!("{name} ({cells}, first {}!{cell}) is drawn in the built-in {face} face, so its text takes other widths than in its own font: {add}.", sheet.name),
            )
            .on(at(sheet, cell)),
        );
    }
}

fn capitalised(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[derive(Default)]
struct Found {
    list: Vec<Diagnostic>,
    counts: BTreeMap<String, usize>,
}

impl Found {
    fn push(&mut self, diagnostic: Diagnostic) {
        let count = self.counts.entry(diagnostic.code.clone()).or_default();
        *count += 1;
        if *count <= PER_CODE {
            self.list.push(diagnostic);
        }
    }

    fn finish(mut self) -> Vec<Diagnostic> {
        for (code, count) in &self.counts {
            if *count > PER_CODE {
                self.list.push(Diagnostic::new(
                    "sheet.truncated",
                    Severity::Info,
                    format!("{} more `{code}` diagnostics are not listed.", count - PER_CODE),
                ));
            }
        }
        self.list.sort_by_key(|diagnostic| diagnostic.severity);
        self.list
    }
}

fn at(sheet: &Sheet, cell: String) -> Target {
    Target { part: Some(ids::sheet_tool_id(sheet)), cell: Some(cell), ..Target::default() }
}

/// Formula results that are errors, and single-cell references past the data of their sheet.
fn formulas(wb: &Workbook, sheet: &Sheet, found: &mut Found) {
    for (cell, content) in sheet.cells.iter() {
        let Some(formula) = &content.formula else { continue };
        // A circular reference shows 0, so calc remembers its cells.
        if sheet.circular.contains(&cell) && content.value != Value::Error(CellError::Circ) {
            let message = format!("{}!{} is part of a circular reference: ={}", sheet.name, cell.a1(), formula.text);
            found.push(Diagnostic::new("sheet.circular-reference", Severity::Error, message).on(at(sheet, cell.a1())));
        }
        if let Value::Error(error) = &content.value {
            let (code, severity) = match error {
                CellError::Circ => ("sheet.circular-reference", Severity::Error),
                CellError::NA => ("sheet.formula-error", Severity::Warning),
                _ => ("sheet.formula-error", Severity::Error),
            };
            let message = if *error == CellError::Circ {
                format!("{}!{} is part of a circular reference: ={}", sheet.name, cell.a1(), formula.text)
            } else {
                format!("{}!{} evaluates to {}: ={}", sheet.name, cell.a1(), error.as_str(), formula.text)
            };
            found.push(Diagnostic::new(code, severity, message).on(at(sheet, cell.a1())));
        }
        let Some(expr) = formula.expr_arc() else { continue };
        for reference in expr.references() {
            let RefKind::Cell(anchor) = &reference.kind else { continue };
            let target = match &reference.sheet {
                SheetSel::Current => Some(sheet),
                SheetSel::Named(name) => wb.sheet_index(name).and_then(|index| wb.sheets.get(index)).map(AsRef::as_ref),
                SheetSel::Span(..) => None,
            };
            let Some(target) = target else { continue };
            let referred = anchor.cell();
            let beyond = target.cells.used_range().is_none_or(|used| !used.contains(referred));
            if beyond && target.cells.get(referred).is_none_or(|cell| cell.value.is_empty() && cell.formula.is_none()) {
                found.push(
                    Diagnostic::new(
                        "sheet.reference-outside-data",
                        Severity::Warning,
                        format!("{}!{} reads {}!{}, an empty cell beyond the data of its sheet.", sheet.name, cell.a1(), target.name, referred.a1()),
                    )
                    .on(at(sheet, cell.a1())),
                );
            }
        }
    }
}

/// Merged ranges that overlap or hide values outside their top-left cell. (A merge of one cell never
/// reaches a workbook: the XLSX reader and writer leave it out.)
fn merges(sheet: &Sheet, found: &mut Found) {
    // The fix can run on its own, without the diagnostic's target or the sheet in view.
    let unmerge = |range: &RangeRef| json!({ "range": format!("{}!{}", quote_sheet(&sheet.name), range.a1()) });
    for (index, merge) in sheet.merges.iter().enumerate() {
        if let Some(other) = sheet.merges[index + 1..].iter().find(|other| other.intersects(merge)) {
            found.push(
                Diagnostic::new(
                    "sheet.overlapping-merges",
                    Severity::Error,
                    format!("{}!{} and {} are merged ranges that overlap.", sheet.name, merge.a1(), other.a1()),
                )
                .on(at(sheet, merge.a1()))
                .fix("cell.unmerge", Some(unmerge(other))),
            );
        }
        let hidden = sheet.cells.iter_range(*merge).filter(|(cell, content)| *cell != merge.start && !content.value.is_empty()).count();
        if hidden > 0 {
            found.push(
                Diagnostic::new(
                    "sheet.merge-hides-data",
                    Severity::Warning,
                    format!("{}!{} is merged over {hidden} more cells with values; only its top-left cell shows.", sheet.name, merge.a1()),
                )
                .on(at(sheet, merge.a1()))
                .fix("cell.unmerge", Some(unmerge(merge))),
            );
        }
    }
}

/// Defined names whose formula is `#REF!`, does not parse, names a sheet the workbook lacks, or
/// whose scope is a sheet that does not exist.
fn names(wb: &Workbook, found: &mut Found) {
    for name in &wb.names {
        let parsed = kition_sheet_engine::formula::parse(&name.formula);
        let missing_sheet = parsed.as_ref().ok().and_then(|expr| {
            expr.references()
                .into_iter()
                .find_map(|reference| reference.sheet_name().filter(|sheet| wb.sheet_index(sheet).is_none()).map(str::to_owned))
        });
        let refers_to_error = parsed.as_ref().is_ok_and(|expr| {
            let mut error = false;
            expr.walk(&mut |node| error |= matches!(node, Expr::Error(CellError::Ref)));
            error
        });
        let why = if name.scope.is_some_and(|scope| scope >= wb.sheets.len()) {
            Some("belongs to a sheet that no longer exists".to_owned())
        } else if parsed.is_err() {
            Some(format!("has a formula that does not parse: ={}", name.formula))
        } else if refers_to_error || name.formula.contains("#REF!") {
            Some(format!("refers to #REF!: ={}", name.formula))
        } else {
            missing_sheet.map(|sheet| format!("refers to a sheet named \"{sheet}\" that the workbook does not have"))
        };
        if let Some(why) = why {
            let on = name.scope.and_then(|scope| wb.sheets.get(scope));
            let scope = on.map(|sheet| sheet.name.clone());
            let mut diagnostic = Diagnostic::new("sheet.broken-name", Severity::Error, format!("The defined name {} {why}.", name.name)).fix(
                "name.delete",
                Some(match &scope {
                    Some(sheet) => json!({ "name": name.name, "scope": sheet }),
                    None => json!({ "name": name.name, "scope": "Workbook" }),
                }),
            );
            diagnostic.target =
                Target { path: Some(format!("names.{}", name.name)), part: on.map(|sheet| ids::sheet_tool_id(sheet)), ..Target::default() };
            found.push(diagnostic);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kition_sheet_engine::core::CellRef;
    use kition_sheet_engine::model::{Cell, CellPicture, DefinedName, Formula};

    use super::*;

    fn cell(a1: &str) -> CellRef {
        CellRef::parse(a1).unwrap_or_default()
    }

    fn book(edit: impl FnOnce(&mut Sheet, &mut Workbook)) -> Workbook {
        let mut wb = Workbook::default();
        let mut sheet = Sheet::new("Data");
        edit(&mut sheet, &mut wb);
        wb.sheets = vec![Arc::new(sheet)];
        wb
    }

    /// The check as a host that added no fonts sees it (other tests add fonts to the process).
    fn check(wb: &Workbook) -> Vec<Diagnostic> {
        super::check_with(wb, &super::Saved::default(), &Faces::load().unwrap(), false)
    }

    fn codes(found: &[Diagnostic]) -> Vec<&str> {
        found.iter().map(|diagnostic| diagnostic.code.as_str()).collect()
    }

    /// A file that cannot be read again may lack anything the opened one had: nobody knows what.
    #[test]
    fn a_file_that_cannot_be_looked_at_loses_nothing_for_certain() {
        let mut read = ReadReport::default();
        read.warnings = vec!["a loss.".into(), "a note".into()];
        read.notes = vec!["a note".into()];
        let saved = Saved::written(&read, b"no workbook", Vec::new());
        assert_eq!(
            (saved.lost().count(), saved.unknown().collect::<Vec<_>>(), saved.notes.as_slice()),
            (0, vec!["a loss"], ["a note".to_owned()].as_slice())
        );
        let told: Vec<(Severity, String)> = super::check_with(&book(|_, _| {}), &saved, &Faces::load().unwrap(), false)
            .into_iter()
            .map(|found| (found.severity, found.message))
            .collect();
        assert_eq!(
            told,
            [(Severity::Warning, "May not be kept from the file that was opened: a loss.".to_owned()), (Severity::Info, "a note.".to_owned())]
        );
        // Nor is it read again where there is nothing to look for.
        let saved = Saved::written(&ReadReport::default(), b"no workbook", Vec::new());
        assert_eq!((saved.lost().count(), saved.unknown().count()), (0, 0));
    }

    /// Of a workbook that cannot be written as an Excel file it is said all the same what such a file has
    /// otherwise: here a picture in a cell is no picture, or stands where a formula does.
    #[test]
    fn what_is_converted_is_told_where_no_file_can_be_written() {
        for formula in [false, true] {
            let wb = book(|sheet, _| {
                sheet.cells.set(cell("A1"), Cell::value(Value::Error(CellError::Spill)));
                let picture = CellPicture { data: vec![1, 2, 3].into(), mime: "image/png".into(), alt: String::new(), awaited: None };
                sheet.set_picture(cell("B2"), Arc::new(picture));
                if formula {
                    sheet.cells.set(cell("B2"), Cell::formula(Formula::new("=A3")));
                }
            });
            assert!(io::save_bytes(&wb, "x.xlsx").is_err());
            let state = DocState::new(wb, None, "Book.xlsx".into());
            let told = "An Excel file has no code for the error values of these cells, which are saved as others: Data!A1 (#SPILL! → #VALUE!).";
            assert_eq!(super::conversions(&state.wb, &Saved::of(&state).converted), [(Conversion::ErrorValue, told.to_owned())]);
        }
    }

    #[test]
    fn a_clean_workbook_has_nothing_to_report() {
        let wb = book(|sheet, _| {
            sheet.cells.set(cell("A1"), Cell::value(Value::Number(2.0)));
            let mut sum = Cell::formula(Formula::new("=A1*2"));
            sum.value = Value::Number(4.0);
            sheet.cells.set(cell("A2"), sum);
        });
        assert_eq!(check(&wb), []);
    }

    #[test]
    fn reports_formula_errors_and_circles_errors_first() {
        let wb = book(|sheet, _| {
            let mut div = Cell::formula(Formula::new("=1/0"));
            div.value = Value::Error(CellError::Div0);
            sheet.cells.set(cell("B2"), div);
            let mut circle = Cell::formula(Formula::new("=C3+1"));
            circle.value = Value::Error(CellError::Circ);
            sheet.cells.set(cell("C3"), circle);
            let mut lookup = Cell::formula(Formula::new("=NA()"));
            lookup.value = Value::Error(CellError::NA);
            sheet.cells.set(cell("D4"), lookup);
        });
        let found = check(&wb);
        assert_eq!(found.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).count(), 2, "{found:?}");
        assert_eq!(found.last().map(|diagnostic| diagnostic.severity), Some(Severity::Warning));
        let b2 = found.iter().find(|diagnostic| diagnostic.target.cell.as_deref() == Some("B2")).map(|diagnostic| diagnostic.code.as_str());
        assert_eq!(b2, Some("sheet.formula-error"));
        assert!(codes(&found).contains(&"sheet.circular-reference"));
        assert_eq!(found[0].target.part, Some(ids::sheet_tool_id(&wb.sheets[0])));
        assert!(kition_kit::diagnostics::check_diagnostics(&found).is_ok());
    }

    #[test]
    fn reports_references_past_the_data_but_not_ranges() {
        let wb = book(|sheet, _| {
            sheet.cells.set(cell("A1"), Cell::value(Value::Number(1.0)));
            let mut far = Cell::formula(Formula::new("=A1+Z900"));
            far.value = Value::Number(1.0);
            sheet.cells.set(cell("B1"), far);
            let mut sum = Cell::formula(Formula::new("=SUM(A1:A1000)"));
            sum.value = Value::Number(1.0);
            sheet.cells.set(cell("B2"), sum);
        });
        let found = check(&wb);
        assert_eq!(codes(&found), ["sheet.reference-outside-data"], "{found:?}");
        assert_eq!(found[0].target.cell.as_deref(), Some("B1"));
    }

    #[test]
    fn reports_overlapping_and_hiding_merges() {
        let wb = book(|sheet, _| {
            let range = |a: &str, b: &str| RangeRef::new(cell(a), cell(b));
            sheet.merges = vec![range("A1", "B2"), range("B2", "C3")];
            sheet.cells.set(cell("B1"), Cell::value(Value::Number(3.0)));
        });
        let found = check(&wb);
        let mut seen = codes(&found);
        seen.sort_unstable();
        assert_eq!(seen, ["sheet.merge-hides-data", "sheet.overlapping-merges"]);
        assert_eq!(found[0].fix.as_ref().map(|fix| fix.command.as_str()), Some("cell.unmerge"));
    }

    #[test]
    fn unmerge_fixes_name_the_reported_sheet() {
        let mut wb = book(|sheet, _| {
            sheet.merges.push(RangeRef::new(cell("A1"), cell("B1")));
        });
        let mut other = Sheet::new("May's Notes");
        other.merges = vec![RangeRef::new(cell("A1"), cell("B1")), RangeRef::new(cell("B1"), cell("C1"))];
        other.cells.set(cell("B1"), Cell::value(Value::Number(12.0)));
        wb.sheets.push(Arc::new(other));

        let found = check(&wb);
        assert_eq!(codes(&found), ["sheet.overlapping-merges", "sheet.merge-hides-data"]);
        for (diagnostic, range) in found.iter().zip(["'May''s Notes'!B1:C1", "'May''s Notes'!A1:B1"]) {
            let fix = diagnostic.fix.as_ref().unwrap();
            assert_eq!(fix.command, "cell.unmerge");
            assert_eq!(fix.params, Some(json!({ "range": range })));
        }
    }

    #[test]
    fn reports_names_that_point_nowhere() {
        let wb = book(|_, wb| {
            let name = |name: &str, formula: &str, scope: Option<usize>| DefinedName {
                name: name.into(),
                scope,
                formula: formula.into(),
                comment: String::new(),
                hidden: false,
            };
            wb.names = vec![
                name("Good", "Data!$A$1", None),
                name("Gone", "#REF!", None),
                name("Elsewhere", "Missing!$A$1", None),
                name("Orphan", "1", Some(4)),
            ];
        });
        let found = check(&wb);
        let broken: Vec<_> = found
            .iter()
            .filter(|diagnostic| diagnostic.code == "sheet.broken-name")
            .map(|diagnostic| diagnostic.target.path.clone().unwrap_or_default())
            .collect();
        assert_eq!(broken, ["names.Gone", "names.Elsewhere", "names.Orphan"]);
    }

    #[test]
    fn caps_each_code_and_says_how_many_more() {
        let wb = book(|sheet, _| {
            for row in 0..(PER_CODE as u32 + 5) {
                let mut error = Cell::formula(Formula::new("=1/0"));
                error.value = Value::Error(CellError::Div0);
                sheet.cells.set(CellRef::new(row, 0), error);
            }
        });
        let found = check(&wb);
        assert_eq!(found.len(), PER_CODE + 1);
        assert_eq!(found.last().map(|diagnostic| diagnostic.message.as_str()), Some("5 more `sheet.formula-error` diagnostics are not listed."));
    }
}
