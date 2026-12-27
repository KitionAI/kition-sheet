//! What an agent reads of a workbook to write in it, in one answer (`content` of `file.inspect
//! {text: true}`, which `sheet_inspect` gives): the active sheet with its id, the values of its cells,
//! the formulas, the cells' formats, merged areas, validation rules, tables and drawing objects, and
//! `otherSheets` in the same form.
//!
//! Each value has the form the command that writes it takes: a cell's value `range.setValues` (a date
//! is its ISO text, `2027-04-18`), a format the `style` of `format.set`, with only the members that
//! are not the workbook's default, listed once in `formats` and named from there. A formula filled
//! over neighbouring cells is listed once, as its first cell has it.

use std::collections::{BTreeMap, HashMap};

use kition_sheet_engine::core::{CellRef, RangeRef, Value, col_to_letters};
use kition_sheet_engine::formula::{Expr, parse, printer::print_r1c1};
use kition_sheet_engine::model::{Sheet, StyleId, Validation, ValidationKind, Visibility, Workbook};
use kition_sheet_engine::{display, numfmt::NumberFormat};
use serde_json::{Map, Value as Json, json};

use crate::ids;

/// The most bytes of JSON the content takes, all its members together: about 10,000 tokens, less
/// than the 50,000 characters over which a client puts an answer in a file instead of showing it.
const LIMIT: usize = 42_000;
/// The rows and columns of a sheet listed unless a range is asked for, and the most one asked for has.
const ROWS: u32 = 100;
const COLUMNS: u32 = 60;
const ASKED: (u32, u32) = (5_000, 500);
/// The characters of a cell's text.
const TEXT: usize = 200;
/// The areas listed for one format, and the rules, names and objects of one kind.
const AREAS: usize = 60;
const LISTED: usize = 100;

/// The formats met so far, each listed once.
#[derive(Default)]
struct Formats {
    names: HashMap<StyleId, Option<String>>,
    list: Map<String, Json>,
    /// The characters the list takes.
    size: usize,
}

impl Formats {
    /// The name of `style`'s format; `None` when it is the workbook's default.
    fn name(&mut self, wb: &Workbook, style: StyleId) -> Option<String> {
        if let Some(name) = self.names.get(&style) {
            return name.clone();
        }
        let shown = |id: StyleId| {
            let mut style = serde_json::to_value(wb.styles.get(id)).unwrap_or_default();
            if let Some(members) = style.as_object_mut() {
                // Which cells of a protected sheet take a value is listed with the sheet.
                members.remove("protection");
            }
            style
        };
        let format = differing(&shown(StyleId::DEFAULT), shown(style));
        let name = format.map(|format| match self.list.iter().find(|(_, listed)| **listed == format) {
            Some((name, _)) => name.clone(),
            None => {
                let name = format!("f{}", self.list.len() + 1);
                self.size += format.to_string().len();
                self.list.insert(name.clone(), format);
                name
            }
        });
        self.names.insert(style, name.clone());
        name
    }
}

/// The members of `value` that `base` has otherwise; `None` when there is none.
fn differing(base: &Json, value: Json) -> Option<Json> {
    match value {
        // A colour or a line is one value, never a part of one.
        Json::Object(members) if base.is_object() && !["rgb", "theme", "auto", "style", "none"].iter().any(|own| members.contains_key(*own)) => {
            let kept: Map<String, Json> =
                members.into_iter().filter_map(|(name, member)| Some((name.clone(), differing(&base[name.as_str()], member)?))).collect();
            (!kept.is_empty()).then_some(Json::Object(kept))
        }
        value => (value != *base).then_some(value),
    }
}

/// `cells`, given row by row, as the fewest rectangles of one key this finds: the runs of a row,
/// joined with the same run of the row above.
fn areas<K: PartialEq + Clone>(cells: impl Iterator<Item = (CellRef, K)>) -> Vec<(RangeRef, K)> {
    let mut runs: Vec<(RangeRef, K)> = Vec::new();
    for (at, key) in cells {
        match runs.last_mut() {
            Some((run, last)) if *last == key && run.end.row == at.row && run.end.col + 1 == at.col => run.end.col = at.col,
            _ => runs.push((RangeRef::new(at, at), key)),
        }
    }
    let mut out: Vec<(RangeRef, K)> = Vec::new();
    // The areas that reach the row above, by their columns.
    let mut open: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for (run, key) in runs {
        let columns = (run.start.col, run.end.col);
        match open.get(&columns).copied().and_then(|i| out.get_mut(i)) {
            Some((area, last)) if *last == key && area.end.row + 1 == run.start.row => area.end.row = run.end.row,
            _ => {
                open.insert(columns, out.len());
                out.push((run, key));
            }
        }
    }
    out
}

fn cells_of(range: RangeRef) -> impl Iterator<Item = CellRef> {
    (range.start.row..=range.end.row).flat_map(move |row| (range.start.col..=range.end.col).map(move |col| CellRef::new(row, col)))
}

/// `areas` in A1, separated by commas as a `range` parameter takes them.
fn joined(areas: &[RangeRef]) -> String {
    let mut out: Vec<String> = areas.iter().take(AREAS).map(RangeRef::a1).collect();
    if areas.len() > AREAS {
        out.push("…".into());
    }
    out.join(",")
}

/// The value of cell `at` as `range.setValues` takes it, a text whole.
fn value(wb: &Workbook, sheet: &Sheet, at: CellRef) -> Json {
    match sheet.value(at) {
        Value::Empty => Json::Null,
        Value::Number(n) => {
            let code = wb.styles.get(sheet.style_id(at)).num_fmt.as_str();
            let as_shown = |code: &str| json!(display::format(&Value::Number(n), code, wb).text);
            if n >= 0.0 && code != "General" && NumberFormat::parse(code).is_date() {
                return match (n.fract() == 0.0, n < 1.0) {
                    // Hours past a day (`[h]:mm`) are no time of a day.
                    _ if code.contains('[') && code.to_ascii_lowercase().contains("[h") => as_shown(code),
                    (true, false) => as_shown("yyyy-mm-dd"),
                    (_, true) => as_shown("hh:mm:ss"),
                    (false, false) => as_shown("yyyy-mm-dd hh:mm:ss"),
                };
            }
            // Fifteen digits, as a cell shows it, without the noise of a sum.
            json!(format!("{n:.14e}").parse::<f64>().unwrap_or(n))
        }
        Value::Text(text) => json!(text.as_ref()),
        Value::Bool(b) => json!(b),
        Value::Error(error) => json!(error.as_str()),
        Value::Array(_) => json!(display::cell_text(wb, sheet, at)),
    }
}

/// A validation rule in the members `data.validation` takes, without those at their default.
fn validation(wb: &Workbook, sheet: usize, rule: &Validation) -> Option<Json> {
    let plain = serde_json::to_value(Validation::default()).ok()?;
    let Json::Object(mut members) = serde_json::to_value(rule).ok()? else { return None };
    // Whether a message is shown says nothing of a rule that has none.
    let silent = rule.input_title.is_empty() && rule.input_message.is_empty();
    members.retain(|name, member| name == "kind" || (name != "ranges" && *member != plain[name.as_str()] && !(silent && name == "showInput")));
    for (name, kept) in [("value", Some(&rule.f1)), ("secondValue", rule.f2.as_ref())] {
        if let Some(kept) = kept.filter(|kept| !kept.is_empty()) {
            members.insert(name.into(), bound(wb, sheet, rule.kind, kept));
        }
    }
    members.insert("range".into(), json!(joined(&rule.ranges)));
    Some(Json::Object(members))
}

/// The bound a rule of `kind` keeps as `kept`, as `data.validation` takes it: a number, a date or a
/// time in its text, a list's entries (`Yes,No`, in quotes where they would be taken for something
/// else), or a formula with its `=`.
fn bound(wb: &Workbook, sheet: usize, kind: ValidationKind, kept: &str) -> Json {
    let body = kept.trim().trim_start_matches('=');
    if kind == ValidationKind::List {
        if body.starts_with('"') {
            return json!(kition_sheet_engine::cmd::data::list_source_as_typed(wb, sheet, body));
        }
        let cells = kept.trim().starts_with('=')
            || body.contains('!')
            || parse(body).is_ok_and(|expr| match expr {
                Expr::Ref(_) | Expr::Struct(_) | Expr::Call(..) => true,
                Expr::Name(name) => wb.names.iter().any(|defined| defined.name.eq_ignore_ascii_case(&name)),
                _ => false,
            });
        return if cells { json!(format!("={body}")) } else { json!(body) };
    }
    let shown = |n: f64, code: &str| json!(display::format(&Value::Number(n), code, wb).text);
    match (body.parse::<f64>(), kind) {
        (Ok(n), ValidationKind::Date) if n >= 1.0 => shown(n, if n.fract() == 0.0 { "yyyy-mm-dd" } else { "yyyy-mm-dd hh:mm:ss" }),
        (Ok(n), ValidationKind::Time) if (0.0..1.0).contains(&n) => shown(n, "hh:mm:ss"),
        (Ok(n), _) if n.fract() == 0.0 && n.abs() < 1e15 => json!(n as i64),
        (Ok(n), _) => json!(n),
        _ => json!(format!("={body}")),
    }
}

/// What is drawn on `sheet`, each with its id, where it starts, and its words or its data.
fn drawings(sheet: &Sheet) -> Vec<Json> {
    let id = |id: u32| format!("drawing:{id}");
    let shapes = sheet.shapes.iter().map(|shape| {
        let mut out = json!({ "id": id(shape.id), "kind": "shape", "at": shape.anchor.cell.a1() });
        let lines = shape.text.paragraphs.iter().map(|line| line.runs.iter().map(|run| run.text.as_str()).collect::<String>());
        let text = lines.collect::<Vec<_>>().join("\n");
        if !text.trim().is_empty() {
            let length = text.chars().count();
            if length > TEXT {
                out["text"] = json!(format!("{}…", text.chars().take(TEXT).collect::<String>()));
                out["length"] = json!(length);
            } else {
                out["text"] = json!(text);
            }
        }
        out
    });
    let charts = sheet.charts.iter().map(|chart| {
        let values: Vec<Json> = chart.series.iter().take(20).filter_map(|series| serde_json::to_value(&series.values).ok()).collect();
        json!({ "id": id(chart.id), "kind": "chart", "at": chart.anchor.cell.a1(), "title": chart.title, "values": values })
    });
    let pictures = sheet.images.iter().map(|image| json!({ "id": id(image.id), "kind": "picture", "at": image.anchor.cell.a1() }));
    shapes.chain(charts).chain(pictures).take(LISTED).collect()
}

/// Sheet `sheet` with the cells of `range`, of all that is `asked` for; `named` when the agent named
/// that range, which then lists every cell, the empty ones too. If a list would be cut,
/// return a smaller last cell to try so the range and its continuation stay accurate. One cell cannot
/// be made smaller: of its rules the first ones are listed, and `more` says how many there are.
fn listed(wb: &Workbook, sheet: &Sheet, range: RangeRef, asked: RangeRef, named: bool, formats: &mut Formats) -> Result<Json, CellRef> {
    // Merges and rules need not be stored in cell order. Narrow the range, not the lists.
    let within = |area: &RangeRef| area.intersection(&range).is_some();
    let merges = sheet.merges.iter().filter(|area| within(area));
    let rules = sheet.validations.iter().filter(|rule| rule.ranges.iter().any(within));
    if range.count() > 1 && (merges.clone().nth(LISTED * 5).is_some() || rules.clone().nth(LISTED).is_some()) {
        let mut end = range.end;
        if range.height() > 1 {
            end.row -= range.height() / 2;
        } else {
            end.col -= range.width() / 2;
        }
        return Err(end);
    }
    // The cells whose text is cut, each with the characters it has.
    let mut lengths = Map::new();
    let mut cell = |at: CellRef| match value(wb, sheet, at) {
        Json::String(text) if !named && text.chars().nth(TEXT).is_some() => {
            lengths.insert(at.a1(), json!(text.chars().count()));
            json!(format!("{}…", text.chars().take(TEXT).collect::<String>()))
        }
        value => value,
    };
    let rows: Vec<Json> = (range.start.row..=range.end.row)
        .map(|row| {
            let mut out = vec![json!(row + 1)];
            out.extend((range.start.col..=range.end.col).map(|col| cell(CellRef::new(row, col))));
            // A row ends with its last value.
            while !named && out.len() > 1 && out.last().is_some_and(Json::is_null) {
                out.pop();
            }
            Json::Array(out)
        })
        .collect();
    let mut out = json!({
        "range": range.a1(),
        "columns": (range.start.col..=range.end.col).map(col_to_letters).collect::<Vec<_>>(),
        "rows": rows,
    });
    if !lengths.is_empty() {
        out["lengths"] = Json::Object(lengths);
    }
    let formula = |at: CellRef| sheet.cell(at).and_then(|cell| cell.formula.as_ref()).filter(|_| !display::formula_hidden(wb, sheet, at));
    // A formula and the ones filled from it read the same relative to their cells.
    let filled = areas(cells_of(range).filter_map(|at| {
        let formula = formula(at)?;
        let relative = match (&formula.expr, formula.array) {
            (Some(expr), None) => print_r1c1(expr, at),
            _ => format!("{} {}", at.a1(), formula.text),
        };
        Some((at, relative))
    }));
    // Areas are in order of their first cell. A row has at most ASKED.1 columns, so
    // at least one whole row fits. Re-listing also clips fills that cross the cut.
    if let Some((next, _)) = filled.get(LISTED * 5)
        && next.start.row > range.start.row
    {
        return Err(CellRef::new(next.start.row - 1, range.end.col));
    }
    let formulas: Map<String, Json> = filled
        .iter()
        .filter_map(|(area, _)| {
            let formula = formula(area.start)?;
            let text = json!(format!("={}", formula.text));
            Some(match formula.array {
                Some(array) => (area.start.a1(), json!({ "formula": text, "array": array.a1() })),
                None => (area.a1(), text),
            })
        })
        .collect();
    if !formulas.is_empty() {
        out["formulas"] = Json::Object(formulas);
    }
    let mut by_format: Vec<(String, Vec<RangeRef>)> = Vec::new();
    let formatted = areas(cells_of(range).map(|at| (at, formats.name(wb, sheet.style_id(at)))));
    for (area, name) in formatted {
        let Some(name) = name else { continue };
        match by_format.iter_mut().find(|(format, _)| *format == name) {
            Some((_, areas)) => areas.push(area),
            None => by_format.push((name, vec![area])),
        }
    }
    if !by_format.is_empty() {
        out["ranges"] = by_format.into_iter().map(|(format, areas)| json!({ "range": joined(&areas), "format": format })).collect();
    }
    let merges: Vec<String> = merges.map(RangeRef::a1).collect();
    if !merges.is_empty() {
        out["merges"] = json!(merges);
    }
    let index = wb.sheet_index(&sheet.name).unwrap_or_default();
    let covering = rules.clone().count();
    let mut rules: Vec<Json> = rules.take(LISTED).filter_map(|rule| validation(wb, index, rule)).collect();
    if range.count() == 1 {
        let mut room = LIMIT.saturating_sub(out.to_string().len());
        let fits = rules.iter().take_while(|rule| {
            let size = rule.to_string().len() + 1;
            let fits = size <= room;
            room = room.saturating_sub(size);
            fits
        });
        let fits = fits.count().max(1);
        rules.truncate(fits);
    }
    let listed = rules.len();
    if !rules.is_empty() {
        out["validations"] = json!(rules);
    }
    if sheet.is_protected() {
        let unlocked = areas(cells_of(range).filter(|at| !wb.styles.get(sheet.style_id(*at)).protection.locked).map(|at| (at, ())));
        out["protected"] = json!(true);
        out["unlocked"] = json!(joined(&unlocked.into_iter().map(|(area, ())| area).collect::<Vec<_>>()));
    }
    let mut left = Vec::new();
    if covering > listed {
        left.push(format!("the first {listed} of {covering} validation rules of {} shown: a cell has the first one that covers it", range.a1()));
    }
    if range != asked {
        left.push(more(sheet, Some(range), asked));
    }
    if !left.is_empty() {
        out["more"] = json!(left.join("; "));
    }
    Ok(out)
}

/// How to read what of `asked` is not in `shown`: the columns beside it, and the rows below.
fn more(sheet: &Sheet, shown: Option<RangeRef>, asked: RangeRef) -> String {
    let rest = shown.map_or_else(
        || vec![asked],
        |shown| {
            let beside = RangeRef::new(CellRef::new(asked.start.row, shown.end.col + 1), CellRef::new(shown.end.row, asked.end.col));
            let below = RangeRef::new(CellRef::new(shown.end.row + 1, asked.start.col), asked.end);
            let parts = [(shown.end.col < asked.end.col, beside), (shown.end.row < asked.end.row, below)];
            parts.into_iter().filter_map(|(cut, part)| cut.then_some(part)).collect()
        },
    );
    let id = ids::sheet_tool_id(sheet);
    let rest: Vec<String> = rest.iter().map(|range| format!("target {{\"id\": \"{id}\", \"range\": \"{}\"}}", range.a1())).collect();
    let shown = shown.map_or_else(|| "nothing".to_owned(), |shown| shown.a1());
    format!("{shown} of {} shown; the rest: {}", asked.a1(), rest.join(", then "))
}

/// Sheet `sheet` as an agent reads it: `range` of it, else what it uses, as far as `left` characters go.
fn read(wb: &Workbook, sheet: &Sheet, range: Option<RangeRef>, formats: &mut Formats, left: &mut usize) -> Map<String, Json> {
    let mut out = Map::from_iter([("id".to_owned(), json!(ids::sheet_tool_id(sheet))), ("name".to_owned(), json!(sheet.name))]);
    if sheet.visibility != Visibility::Visible {
        out.insert("hidden".into(), json!(true));
    }
    let tables: Vec<Json> = sheet
        .tables
        .iter()
        .take(LISTED)
        .map(|table| json!({ "id": ids::table_tool_id(sheet, table.id), "name": table.name, "range": table.range.a1() }))
        .collect();
    let pivots: Vec<Json> = sheet
        .pivots
        .iter()
        .take(LISTED)
        .map(|pivot| json!({ "id": ids::pivot_tool_id(sheet, pivot.id), "name": pivot.name, "at": pivot.anchor.a1() }))
        .collect();
    for (name, list) in [("tables", tables), ("pivots", pivots), ("drawings", drawings(sheet))] {
        if !list.is_empty() {
            out.insert(name.into(), json!(list));
        }
    }
    *left = left.saturating_sub(out.iter().map(|(name, member)| name.len() + 4 + member.to_string().len()).sum());
    let whole = |range: RangeRef| if range.is_full_cols() || range.is_full_rows() { sheet.used_range()?.intersection(&range) } else { Some(range) };
    let Some(asked) = range.map_or_else(|| sheet.used_range(), whole) else {
        out.insert("rows".into(), json!([]));
        return out;
    };
    // Nothing is left for the sheets after the ones that filled the answer.
    if *left == 0 {
        out.insert("range".into(), json!(asked.a1()));
        out.insert("more".into(), json!(more(sheet, None, asked)));
        return out;
    }
    let (rows, columns) = if range.is_some() { ASKED } else { (ROWS, COLUMNS) };
    let mut end = CellRef::new(asked.end.row.min(asked.start.row + rows - 1), asked.end.col.min(asked.start.col + columns - 1));
    let met = formats.size;
    loop {
        let shown = RangeRef::new(asked.start, end);
        let cells = match listed(wb, sheet, shown, asked, range.is_some(), formats) {
            Ok(cells) => cells,
            Err(smaller) => {
                end = smaller;
                continue;
            }
        };
        let size = cells.to_string().len() + formats.size - met;
        let rows = shown.height();
        if size <= *left || rows <= 5 {
            *left = left.saturating_sub(size);
            if let Json::Object(cells) = cells {
                out.extend(cells);
            }
            return out;
        }
        end.row = asked.start.row + (rows / 2).max(5) - 1;
    }
}

/// The workbook as an agent reads it (see the module docs): sheet `first`, and unless it is the
/// `only` one asked for, `otherSheets` and the workbook's `names`; of `first`, `range` when given.
pub(crate) fn content(wb: &Workbook, first: usize, only: bool, range: Option<RangeRef>) -> Json {
    let mut formats = Formats::default();
    let names = wb.names.iter().filter(|name| !only && !name.hidden).take(LISTED);
    let names: Map<String, Json> = names.map(|name| (name.name.clone(), json!(format!("={}", name.formula)))).collect();
    let mut left = LIMIT.saturating_sub(names.iter().map(|(name, refers)| name.len() + 4 + refers.to_string().len()).sum());
    let mut out = wb.sheets.get(first).map(|sheet| read(wb, sheet, range, &mut formats, &mut left)).unwrap_or_default();
    if !only {
        let others = wb.sheets.iter().enumerate().filter(|(index, _)| *index != first);
        let others: Vec<Json> = others.map(|(_, sheet)| Json::Object(read(wb, sheet, None, &mut formats, &mut left))).collect();
        if !others.is_empty() {
            out.insert("otherSheets".into(), json!(others));
        }
    }
    if !names.is_empty() {
        out.insert("names".into(), Json::Object(names));
    }
    // The formats of rows that were cut are named by nothing.
    let mut used = std::collections::HashSet::new();
    let others = out.get("otherSheets").and_then(Json::as_array).into_iter().flatten().map(|sheet| &sheet["ranges"]);
    for areas in out.get("ranges").into_iter().chain(others) {
        used.extend(areas.as_array().into_iter().flatten().filter_map(|area| area["format"].as_str().map(str::to_owned)));
    }
    formats.list.retain(|name, _| used.contains(name));
    out.insert("formats".into(), Json::Object(formats.list));
    Json::Object(out)
}
