//! Excel's limits on what a cell, a formula and a validation hold. Excel does not open a
//! workbook that passes one of them, so an edit that would write it is refused. Its characters
//! are UTF-16 units.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use kition_sheet_core::{CellError, CellRef, Value};
use kition_sheet_formula::Expr;
use kition_sheet_model::{Cell, CfRule, CfValueKind, Validation, ValidationKind, Workbook};

use crate::{EngineError, Result};

const CELL_CHARS: usize = 32_767;
/// A text value in a formula, a typed list of a validation, and a validation's titles and messages.
const TEXT_CHARS: usize = 255;
/// Functions inside the outermost one.
const NESTED_LEVELS: usize = 64;
/// As a file writes the formula, without the `=`.
const FORMULA_CHARS: usize = 8_192;
/// No shorter formula can pass a limit: the smallest one that does nests too deeply.
pub(crate) const SAFE_FORMULA_BYTES: usize = 190;

const CELL: &str = "a cell holds at most 32767 characters";
const LITERAL: &str = "a text value in a formula holds at most 255 characters";

fn longer(text: &str, max: usize) -> bool {
    text.len() > max && text.encode_utf16().count() > max
}

/// What Excel would not take of the formula `expr`, written `body` without the `=`.
fn formula(body: &str, expr: &Expr) -> Option<&'static str> {
    if body.len() <= SAFE_FORMULA_BYTES {
        return None;
    }
    let mut pending = vec![(expr, 0)];
    while let Some((node, level)) = pending.pop() {
        match node {
            Expr::Text(text) if longer(text, TEXT_CHARS) => return Some(LITERAL),
            Expr::Call(_, args) => {
                if level > NESTED_LEVELS {
                    return Some("a formula nests at most 64 levels of functions");
                }
                pending.extend(args.iter().map(|arg| (arg, level + 1)));
            }
            Expr::Unary(_, inner) | Expr::Paren(inner) => pending.push((inner, level)),
            Expr::Binary(_, left, right) => pending.extend([(&**left, level), (&**right, level)]),
            Expr::Invoke(callee, args) => {
                pending.push((callee, level));
                pending.extend(args.iter().map(|arg| (arg, level)));
            }
            Expr::Array(rows) => pending.extend(rows.iter().flatten().map(|item| (item, level))),
            _ => {}
        }
    }
    // Which of its names the workbook has makes a prefix more or less, not another length.
    let text = kition_sheet_xlsx::formula_file_text(body, &kition_sheet_formula::given::unknown);
    longer(&text, FORMULA_CHARS).then_some("a formula holds at most 8192 characters")
}

/// [`formula`] of a text not yet parsed: a name, a validation's bound, a conditional format's.
fn formula_text(text: &str) -> Option<&'static str> {
    let body = text.strip_prefix('=').unwrap_or(text);
    if body.len() <= SAFE_FORMULA_BYTES {
        return None;
    }
    formula(body, &kition_sheet_formula::parse(body).ok()?)
}

/// Whether the formula `source` reads cells or calls a function; a word or a number does not.
fn reads_cells(source: &str) -> bool {
    let Ok(expr) = kition_sheet_formula::parse(source.trim_start_matches('=')) else { return false };
    let mut reads = false;
    expr.walk(&mut |part| reads |= matches!(part, Expr::Ref(_) | Expr::Struct(_) | Expr::Call(..) | Expr::Invoke(..)));
    reads
}

fn validation(rule: &Validation) -> Option<&'static str> {
    if [&rule.input_title, &rule.input_message, &rule.error_title, &rule.error_message].iter().any(|text| longer(text, TEXT_CHARS)) {
        return Some("a validation's titles and messages hold at most 255 characters each");
    }
    std::iter::once(&rule.f1).chain(&rule.f2).find_map(|source| {
        // A list's source is the entries themselves unless it says where they are: what reads
        // no cell and calls nothing is what was typed, in quotes or not.
        if rule.kind == ValidationKind::List {
            let quoted = source.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).map(|entries| entries.replace("\"\"", "\""));
            if quoted.is_some() || !reads_cells(source) {
                return longer(quoted.as_deref().unwrap_or(source), TEXT_CHARS).then_some("a list typed into a rule holds at most 255 characters");
            }
        }
        formula_text(source)
    })
}

/// A conditional format's formulas (also those of a scale's, bar's or icon set's thresholds), and
/// the texts its rule puts into one.
fn conditional(rule: &CfRule) -> Option<&'static str> {
    let threshold = |value: &CfValueKind| match value {
        CfValueKind::Formula(text) => formula_text(text),
        _ => None,
    };
    match rule {
        CfRule::CellIs { a, b, .. } => std::iter::once(a).chain(b).find_map(|text| formula_text(text)),
        CfRule::Expression { formula, .. } => formula_text(formula),
        CfRule::ContainsText { text, .. }
        | CfRule::NotContainsText { text, .. }
        | CfRule::BeginsWith { text, .. }
        | CfRule::EndsWith { text, .. } => longer(text, TEXT_CHARS).then_some(LITERAL),
        CfRule::ColorScale { stops } => stops.iter().find_map(|(value, _)| threshold(value)),
        CfRule::DataBar { min, max, .. } => threshold(min).or_else(|| threshold(max)),
        CfRule::IconSet { thresholds, .. } => thresholds.iter().find_map(threshold),
        _ => None,
    }
}

/// What a cell holds past a limit: why, and what names that content wherever it is. A formula is
/// named without the cells it refers to, which a sort or a shift of cells rewrites.
fn cell_over(cell: &Cell) -> Option<(&'static str, String)> {
    match &cell.formula {
        Some(f) => {
            if f.text.len() <= SAFE_FORMULA_BYTES {
                return None;
            }
            let expr = f.expr_arc()?;
            formula(&f.text, &expr).map(|why| {
                let shape = (*expr).clone().map(&mut |x| match x {
                    // A reference that left the sheet is one too.
                    Expr::Ref(_) | Expr::Error(CellError::Ref) => Expr::Name("_".into()),
                    other => other,
                });
                (why, format!("={}", kition_sheet_formula::print(&shape)))
            })
        }
        None => match &cell.value {
            Value::Text(text) if longer(text, CELL_CHARS) => Some((CELL, text.to_string())),
            _ => None,
        },
    }
}

/// How many cells of `wb` hold each of `contents`.
fn cells_holding(wb: &Workbook, contents: &HashSet<&str>) -> HashMap<String, usize> {
    let mut count = HashMap::new();
    for sheet in &wb.sheets {
        for (_, cell) in sheet.cells.iter() {
            if let Some((_, content)) = cell_over(cell)
                && contents.contains(content.as_str())
            {
                *count.entry(content).or_insert(0) += 1;
            }
        }
    }
    count
}

/// Refuses a text that a cell does not take, for a command that writes it after other steps.
pub(crate) fn check_cell_text(text: &str) -> Result<()> {
    if longer(text, CELL_CHARS) { Err(EngineError::Other(CELL.into())) } else { Ok(()) }
}

/// Refuses an edit that wrote something past a limit: more cells holding such a content, or a
/// name, a validation or a conditional format the workbook did not have. What a workbook already
/// held does not block other edits. Not called for an edit that enters nothing
/// (`Ctx::moves_only`): it rewrites references, so what was there no longer reads as it did.
pub(crate) fn check_edit(old: &Workbook, new: &Workbook, changed: &[(usize, CellRef)]) -> Result<()> {
    let refuse = |place: String, why: &str| Err(EngineError::Other(format!("{place}: {why}")));
    let was = |id: u32| old.sheets.iter().find(|sheet| sheet.sheet_id == id);
    let mut past = Vec::new();
    for &(index, at) in changed {
        let Some(sheet) = new.sheet(index) else { continue };
        let Some(cell) = sheet.cells.get(at) else { continue };
        let before = was(sheet.sheet_id).and_then(|sheet| sheet.cells.get(at));
        let same = before.is_some_and(|before| match (&before.formula, &cell.formula) {
            (Some(a), Some(b)) => a.text == b.text,
            (None, None) => before.value == cell.value,
            _ => false,
        });
        if !same && let Some((why, content)) = cell_over(cell) {
            past.push((at, why, content));
        }
    }
    // What is past a limit is rare, so the workbooks are searched only for that.
    if !past.is_empty() {
        let contents = past.iter().map(|(_, _, content)| content.as_str()).collect();
        let (held, holds) = (cells_holding(old, &contents), cells_holding(new, &contents));
        if let Some((at, why, _)) = past.iter().find(|(_, _, content)| holds.get(content) > held.get(content)) {
            return refuse(at.a1(), why);
        }
    }
    // Hidden names are not defined by a person: the editor's own records.
    for name in new.names.iter().filter(|name| !name.hidden) {
        if let Some(why) = formula_text(&name.formula)
            && !old.names.iter().any(|o| o.formula == name.formula)
        {
            return refuse(name.name.clone(), why);
        }
    }
    for sheet in &new.sheets {
        if was(sheet.sheet_id).is_some_and(|before| Arc::ptr_eq(before, sheet)) {
            continue;
        }
        // A rule whose cells alone changed (split, moved, copied with its sheet) is not new.
        let rule = sheet.validations.iter().find_map(|rule| {
            let why = validation(rule)?;
            let mut rules = old.sheets.iter().flat_map(|s| &s.validations);
            (!rules.any(|o| Validation { ranges: rule.ranges.clone(), ..o.clone() } == *rule)).then_some(why)
        });
        let format = sheet.cond_formats.iter().find_map(|format| {
            let why = conditional(&format.rule)?;
            let mut formats = old.sheets.iter().flat_map(|s| &s.cond_formats);
            (!formats.any(|o| o.rule == format.rule)).then_some(why)
        });
        if let Some(why) = rule.or(format) {
            return refuse(sheet.name.clone(), why);
        }
    }
    Ok(())
}
