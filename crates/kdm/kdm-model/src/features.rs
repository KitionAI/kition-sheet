//! The `json` registers of the workbook, a sheet, a name and an image: what they hold, with every
//! position and formula in id form (see `codec`), and back.
//!
//! - Workbook `properties`: the document properties (KitCommon CM-P1, [`properties`]).
//! - Workbook `props`: date system, calculation settings, structure
//!   protection, the file's own colours (`palette`), the `styles` key of the file's own Normal
//!   style (`defaultStyle`: the style unstyled cells take; Kition's default when absent), the
//!   file's workbook window (`view`), the versions that wrote it (`fileVersion`), and which named
//!   cell styles are the format's built-in ones (`cellStyleInfo`, by name).
//! - Sheet `props`: default sizes, freeze panes (by count), tab colour, visibility, display
//!   switches, protection (the password hash as a string: it does not fit a JSON number), print
//!   settings (area, titles and breaks as line tokens), the elements kept of the file (their cells
//!   as range tokens, see `kept`) and its smart graphics (each at its place as an object's `frame`
//!   has it), and the info of rows and columns below the materialised part of the sheet
//!   (`farRows`, `farCols`, by index).
//! - A sheet's feature objects, each in its own list of the sheet so that two people's edits of
//!   different ones (or of different fields of one) both stay: `Merge`, `ConditionalFormat`,
//!   `Validation`, `Table` (with its `TableColumn`s), `Sparkline` and `Pivot`; and its filter, the
//!   `autoFilter` register. Every range and anchor is a position token, every formula in id form.
//! - A link's target in the workbook, in id form.
//!
//! Not stored (G4): the sheet's zoom, active cell and scroll position.

use kition_kit::kdm::asset::AssetRef;
use kition_kit::kdm::{KdmState, ObjectId, Tx};
use kition_sheet_core::RangeRef;
use kition_sheet_model::{
    AutoFilter, CfRule, CfValueKind, Chart, CondFormat, Diagram, FileRule, Hyperlink, Image, LineInfo, PivotTable, PrintSettings, SharedBytes, Sheet,
    SheetProtection, Sparkline, Table, TableColumn, TotalsFn, Validation, Workbook,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value as Json, json};

use crate::codec::{
    Decode, Encode, decode_cell, decode_formula, decode_line, decode_range, decode_text, encode_cell, encode_formula, encode_range, encode_text,
};
use crate::ids::FeatureIds;
use crate::lines::{Axis, LineAt, Use, span};
use crate::{KdmResult, kdm_err};
use kition_sheet_model::forms::{pt_to_px, px_to_pt};

pub(crate) fn to_json(v: &impl Serialize) -> KdmResult<Json> {
    serde_json::to_value(v).map_err(kdm_err)
}

pub(crate) fn from_json<T: DeserializeOwned>(v: Json) -> Option<T> {
    serde_json::from_value(v).ok()
}

fn field<T: DeserializeOwned>(v: &Json, key: &str) -> Option<T> {
    v.get(key).cloned().and_then(from_json)
}

fn set(v: &mut Json, key: &str, value: Json) {
    if let Some(map) = v.as_object_mut() {
        map.insert(key.to_owned(), value);
    }
}

// ---------------------------------------------------------------- workbook

/// The workbook's `props`; `default_style` is the `styles` key of a file's own Normal style.
pub(crate) fn workbook_props(wb: &Workbook, default_style: Option<&str>) -> KdmResult<Json> {
    let mut v = json!({
        "dateSystem": to_json(&wb.date_system)?,
        "calc": to_json(&wb.calc)?,
        "protectedStructure": wb.protected_structure,
    });
    // Additive: a reader that does not know it leaves it out.
    if let Some(palette) = &wb.palette {
        set(&mut v, "palette", to_json(palette)?);
    }
    if !wb.cell_style_info.is_empty() {
        set(&mut v, "cellStyleInfo", to_json(&wb.cell_style_info)?);
    }
    if let Some(view) = &wb.view {
        set(&mut v, "view", to_json(view)?);
    }
    if let Some(version) = &wb.file_version {
        set(&mut v, "fileVersion", to_json(version)?);
    }
    if !wb.table_styles.is_empty() {
        set(&mut v, "tableStyles", to_json(&wb.table_styles)?);
    }
    if !wb.extensions.is_empty() {
        set(&mut v, "extensions", to_json(&wb.extensions)?);
    }
    if !wb.kept.is_empty() {
        set(&mut v, "kept", to_json(&wb.kept)?);
    }
    if !wb.persons.is_empty() {
        set(&mut v, "persons", to_json(&wb.persons)?);
    }
    if let Some(key) = default_style {
        set(&mut v, "defaultStyle", Json::String(key.to_owned()));
    }
    Ok(v)
}

pub(crate) fn read_workbook_props(v: &Json, wb: &mut Workbook) {
    if let Some(x) = field(v, "dateSystem") {
        wb.date_system = x;
    }
    if let Some(x) = field(v, "calc") {
        wb.calc = x;
    }
    if let Some(x) = field(v, "protectedStructure") {
        wb.protected_structure = x;
    }
    wb.palette = field(v, "palette");
    wb.cell_style_info = field(v, "cellStyleInfo").unwrap_or_default();
    wb.view = field(v, "view");
    wb.file_version = field(v, "fileVersion");
    wb.table_styles = field(v, "tableStyles").unwrap_or_default();
    wb.extensions = field(v, "extensions").unwrap_or_default();
    wb.kept = field(v, "kept").unwrap_or_default();
    wb.persons = field(v, "persons").unwrap_or_default();
}

/// The workbook's `properties` register (KitCommon CM-P1): the shared document properties, with
/// the custom properties part as the file wrote it (`customXml`, the kit's own member) beside them.
pub(crate) fn properties(wb: &Workbook) -> KdmResult<Json> {
    let mut v = to_json(&wb.props)?;
    if let (Some(xml), Some(map)) = (&wb.custom_props_xml, v.as_object_mut()) {
        map.insert("customXml".into(), Json::String(xml.clone()));
    }
    Ok(v)
}

/// Reads the `properties` register into `wb`.
pub(crate) fn read_properties(v: &Json, wb: &mut Workbook) {
    let mut v = v.clone();
    wb.custom_props_xml = v.as_object_mut().and_then(|map| map.remove("customXml")).and_then(|x| x.as_str().map(str::to_owned));
    wb.props = from_json(v).unwrap_or_default();
}

// ---------------------------------------------------------------- lines

/// The member a line's size is stored under: a row's `height`, a column's `width`.
pub(crate) fn size_member(axis: Axis) -> &'static str {
    match axis {
        Axis::Rows => "height",
        Axis::Cols => "width",
    }
}

/// A row's or column's info (a row's `height` or a column's `width` in points), its style as a
/// `styles` key.
pub(crate) fn line_info<E: Encode + ?Sized>(e: &E, axis: Axis, info: &LineInfo) -> KdmResult<Json> {
    let mut v = to_json(info)?;
    if let Some(fields) = v.as_object_mut() {
        if let Some(size) = fields.remove("size") {
            fields.insert(size_member(axis).to_owned(), size);
        }
        fields.remove("style");
        if let Some(key) = info.style.and_then(|s| e.style_key(s)) {
            fields.insert("style".to_owned(), Json::String(key));
        }
    }
    Ok(v)
}

pub(crate) fn read_line_info<D: Decode + ?Sized>(d: &D, axis: Axis, v: &Json) -> Option<LineInfo> {
    if !v.is_object() {
        return None;
    }
    let style = v.get("style").and_then(Json::as_str).map(|k| d.style_id(k));
    let mut v = v.clone();
    if let Some(fields) = v.as_object_mut() {
        fields.remove("style");
        if let Some(size) = fields.remove(size_member(axis)) {
            fields.insert("size".to_owned(), size);
        }
    }
    let mut info: LineInfo = from_json(v)?;
    // A row in view was hidden by nothing.
    info.filtered &= info.hidden;
    info.style = style;
    Some(info)
}

// ---------------------------------------------------------------- sheet props

fn protection_value(p: &SheetProtection) -> KdmResult<Json> {
    let mut v = to_json(p)?;
    if let Some(hash) = p.password_hash {
        set(&mut v, "passwordHash", Json::String(hash.to_string()));
    }
    Ok(v)
}

fn read_protection(v: &Json) -> Option<SheetProtection> {
    if !v.is_object() {
        return None;
    }
    let hash = v.get("passwordHash").and_then(Json::as_str).and_then(|s| s.parse::<u64>().ok());
    let mut v = v.clone();
    if let Some(fields) = v.as_object_mut() {
        fields.remove("passwordHash");
    }
    let mut p: SheetProtection = from_json(v)?;
    p.password_hash = hash;
    Some(p)
}

/// Removes `key` from an object.
fn unset(v: &mut Json, key: &str) {
    if let Some(map) = v.as_object_mut() {
        map.remove(key);
    }
}

/// The members a sheet's print settings are stored under, by the model's (serde) name.
const PRINT_RENAMED: &[(&str, &str)] = &[("centerH", "centerHorizontally"), ("centerV", "centerVertically"), ("colBreaks", "columnBreaks")];

/// A paper name as stored: a plain lower-case word (`a4`, `letter`), the model's name (`A4`,
/// `Letter`) with its first letter lowered.
fn paper_word(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

/// The model's paper name for a stored word: its first letter raised (`a4` → `A4`).
fn paper_name(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The stored print settings from the model's: four named margins and the header's and
/// footer's distances beside them, `fitTo` and the title lines as named members, whole words.
fn print_stored(v: &mut Json) {
    if let Some(m) = v.get("margins").and_then(Json::as_array).cloned()
        && m.len() == 6
    {
        set(v, "margins", json!({ "left": m[0], "top": m[2], "right": m[1], "bottom": m[3] }));
        set(v, "headerDistance", m[4].clone());
        set(v, "footerDistance", m[5].clone());
    }
    if let Some(fit) = v.get("fitTo").and_then(Json::as_array).cloned()
        && fit.len() == 2
    {
        set(v, "fitTo", json!({ "width": fit[0], "height": fit[1] }));
    }
    if let Some(paper) = v.get("paper").and_then(Json::as_str).map(paper_word) {
        set(v, "paper", Json::String(paper));
    }
    for (old, new) in PRINT_RENAMED {
        if let Some(x) = v.as_object_mut().and_then(|o| o.remove(*old)) {
            set(v, new, x);
        }
    }
}

/// The model's print settings from the stored ones ([`print_stored`] backwards).
fn print_model(v: &mut Json) {
    if let Some(m) = v.get("margins").filter(|m| m.is_object()).cloned() {
        let n = |key: &str, from: &Json| from.get(key).and_then(Json::as_f64).unwrap_or(0.0);
        let margins = json!([n("left", &m), n("right", &m), n("top", &m), n("bottom", &m), n("headerDistance", v), n("footerDistance", v)]);
        set(v, "margins", margins);
    }
    unset(v, "headerDistance");
    unset(v, "footerDistance");
    if let Some(fit) = v.get("fitTo").filter(|f| f.is_object()).cloned() {
        set(v, "fitTo", json!([fit.get("width").cloned().unwrap_or(json!(0)), fit.get("height").cloned().unwrap_or(json!(0))]));
    }
    if let Some(paper) = v.get("paper").and_then(Json::as_str).map(paper_name) {
        set(v, "paper", Json::String(paper));
    }
    for (old, new) in PRINT_RENAMED {
        if let Some(x) = v.as_object_mut().and_then(|o| o.remove(*new)) {
            set(v, old, x);
        }
    }
}

fn print_value<E: Encode + ?Sized>(e: &mut E, s: usize, p: &PrintSettings) -> KdmResult<Json> {
    let mut v = to_json(p)?;
    print_stored(&mut v);
    match p.print_area {
        Some(r) => set(&mut v, "printArea", Json::String(encode_range(e, s, r, Use::Ref)?)),
        None => unset(&mut v, "printArea"),
    }
    unset(&mut v, "otherPrintAreas");
    if !p.other_print_areas.is_empty() {
        let areas = p.other_print_areas.iter().map(|area| encode_range(e, s, *area, Use::Ref)).collect::<KdmResult<Vec<String>>>()?;
        set(&mut v, "otherPrintAreas", json!(areas));
    }
    unset(&mut v, "titleCols");
    for (key, titles, axis) in [("titleRows", p.title_rows, Axis::Rows), ("titleColumns", p.title_cols, Axis::Cols)] {
        match titles {
            Some((a, b)) => set(&mut v, key, json!({ "first": e.line(s, axis, a, Use::Ref)?, "last": e.line(s, axis, b, Use::Ref)? })),
            None => unset(&mut v, key),
        }
    }
    for (key, breaks, axis) in [("rowBreaks", &p.row_breaks, Axis::Rows), ("columnBreaks", &p.col_breaks, Axis::Cols)] {
        let tokens = breaks.iter().map(|b| e.line(s, axis, *b, Use::Ref)).collect::<KdmResult<Vec<String>>>()?;
        set(&mut v, key, json!(tokens));
    }
    Ok(v)
}

fn read_print<D: Decode + ?Sized>(d: &D, s: usize, v: &Json) -> Option<PrintSettings> {
    if !v.is_object() {
        return None;
    }
    let mut v = v.clone();
    let area = v.get("printArea").and_then(Json::as_str).and_then(|t| decode_range(d, s, t));
    unset(&mut v, "printArea");
    let others = v.get("otherPrintAreas").and_then(Json::as_array);
    let others: Vec<RangeRef> = others.into_iter().flatten().filter_map(Json::as_str).filter_map(|t| decode_range(d, s, t)).collect();
    unset(&mut v, "otherPrintAreas");
    let mut titles = [None, None];
    for (k, (key, axis)) in [("titleRows", Axis::Rows), ("titleColumns", Axis::Cols)].into_iter().enumerate() {
        let pair = v.get(key).and_then(|a| Some((a.get("first")?.as_str()?.to_owned(), a.get("last")?.as_str()?.to_owned())));
        if let Some((a, b)) = pair
            && let Some(slot) = titles.get_mut(k)
        {
            *slot = span(d.line_at(s, axis, &a), d.line_at(s, axis, &b), axis.max());
        }
        unset(&mut v, key);
    }
    let mut breaks: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
    for (k, (key, axis)) in [("rowBreaks", Axis::Rows), ("columnBreaks", Axis::Cols)].into_iter().enumerate() {
        if let (Some(items), Some(slot)) = (v.get(key).and_then(Json::as_array), breaks.get_mut(k)) {
            *slot = items.iter().filter_map(Json::as_str).filter_map(|t| decode_line(d, s, axis, t)).collect();
        }
        set(&mut v, key, json!([]));
    }
    print_model(&mut v);
    let mut p: PrintSettings = from_json(v)?;
    p.set_print_areas(area.into_iter().chain(others));
    let [rows, cols] = titles;
    p.title_rows = rows;
    p.title_cols = cols;
    let [rb, cb] = breaks;
    p.row_breaks = rb;
    p.col_breaks = cb;
    Some(p)
}

/// A sheet's `props` register (its default column width and row height in points). `far` are
/// the infos of the rows and of the columns kept by index, each `{"index", "info"}`.
pub(crate) fn sheet_props<E: Encode + ?Sized>(e: &mut E, s: usize, sh: &Sheet, far: [&[(u32, Json)]; 2]) -> KdmResult<Json> {
    let print = print_value(e, s, &sh.print)?;
    let [far_rows, far_cols] = far;
    let mut v = json!({
        "defaultColumnWidth": px_to_pt(sh.default_col_width),
        "defaultRowHeight": px_to_pt(sh.default_row_height),
        "hidden": sh.visibility != kition_sheet_model::Visibility::Visible,
        "showGridlines": sh.show_gridlines,
        "showHeadings": sh.show_headings,
        "showFormulas": sh.show_formulas,
        "showZeros": sh.show_zeros,
        "rightToLeft": sh.right_to_left,
        "print": print,
        "farRows": far_rows.iter().map(|(i, v)| json!({ "index": i, "info": v })).collect::<Vec<_>>(),
        "farColumns": far_cols.iter().map(|(i, v)| json!({ "index": i, "info": v })).collect::<Vec<_>>(),
    });
    if sh.visibility == kition_sheet_model::Visibility::VeryHidden {
        set(&mut v, "lockedHidden", json!(true));
    }
    if let Some((rows, columns)) = sh.freeze {
        set(&mut v, "freeze", json!({ "rows": rows, "columns": columns }));
    }
    if let Some(color) = &sh.tab_color {
        set(&mut v, "tabColor", to_json(color)?);
    }
    if let Some(p) = &sh.protection {
        set(&mut v, "protection", protection_value(p)?);
    }
    // Additive: a reader that does not know it leaves it out.
    if let Some(levels) = sh.outline_levels {
        set(&mut v, "outlineLevels", json!({ "rows": levels.0, "columns": levels.1 }));
    }
    if let Some(color) = sh.grid_color {
        set(&mut v, "gridlineColor", to_json(&kition_sheet_model::Color::Rgb(color))?);
    }
    if !sh.kept.is_empty() {
        set(&mut v, "kept", crate::kept::stored(e, s, &sh.kept)?);
    }
    // Smart graphics and form controls, kept from the file (Q7); their parts as asset references.
    if !sh.diagrams.is_empty() {
        set(&mut v, "diagrams", Json::Array(sh.diagrams.iter().map(|diagram| diagram_value(e, s, diagram)).collect::<KdmResult<Vec<Json>>>()?));
    }
    if !sh.form_controls.is_empty() {
        set(&mut v, "formControls", to_json(&sh.form_controls)?);
    }
    Ok(v)
}

/// Reads a sheet's `props` into `sh` (a fresh sheet: what is missing keeps its default).
pub(crate) fn read_sheet_props<D: Decode + ?Sized>(d: &D, s: usize, v: &Json, sh: &mut Sheet) {
    if !v.is_object() {
        return;
    }
    if let Some(x) = v.get("defaultColumnWidth").and_then(Json::as_f64) {
        sh.default_col_width = pt_to_px(x);
    }
    if let Some(x) = v.get("defaultRowHeight").and_then(Json::as_f64) {
        sh.default_row_height = pt_to_px(x);
    }
    if let Some(x) = v.get("freeze") {
        sh.freeze = x
            .get("rows")
            .and_then(Json::as_u64)
            .zip(x.get("columns").and_then(Json::as_u64))
            .and_then(|(r, c)| Some((u32::try_from(r).ok()?, u32::try_from(c).ok()?)));
    }
    if let Some(x) = field(v, "tabColor") {
        sh.tab_color = x;
    }
    if let Some(hidden) = v.get("hidden").and_then(Json::as_bool) {
        sh.visibility = match (hidden, v.get("lockedHidden").and_then(Json::as_bool).unwrap_or(false)) {
            (false, _) => kition_sheet_model::Visibility::Visible,
            (true, false) => kition_sheet_model::Visibility::Hidden,
            (true, true) => kition_sheet_model::Visibility::VeryHidden,
        };
    }
    for (key, slot) in [
        ("showGridlines", &mut sh.show_gridlines),
        ("showHeadings", &mut sh.show_headings),
        ("showFormulas", &mut sh.show_formulas),
        ("showZeros", &mut sh.show_zeros),
        ("rightToLeft", &mut sh.right_to_left),
    ] {
        if let Some(x) = v.get(key).and_then(Json::as_bool) {
            *slot = x;
        }
    }
    sh.outline_levels =
        v.get("outlineLevels").and_then(|x| Some((u8::try_from(x.get("rows")?.as_u64()?).ok()?, u8::try_from(x.get("columns")?.as_u64()?).ok()?)));
    sh.kept = v.get("kept").map(|kept| crate::kept::read(d, s, kept)).unwrap_or_default();
    sh.diagrams = v.get("diagrams").and_then(Json::as_array).into_iter().flatten().filter_map(|diagram| read_diagram(d, s, diagram)).collect();
    sh.form_controls = field(v, "formControls").unwrap_or_default();
    sh.grid_color = match field::<kition_sheet_model::Color>(v, "gridlineColor") {
        Some(kition_sheet_model::Color::Rgb(c)) => Some(c & 0xFF_FFFF),
        _ => None,
    };
    sh.protection = v.get("protection").and_then(read_protection);
    if let Some(p) = v.get("print").and_then(|p| read_print(d, s, p)) {
        sh.print = p;
    }
    for (key, axis) in [("farRows", Axis::Rows), ("farColumns", Axis::Cols)] {
        let Some(items) = v.get(key).and_then(Json::as_array) else { continue };
        for item in items {
            let Some(i) = item.get("index").and_then(Json::as_u64).and_then(|i| u32::try_from(i).ok()).filter(|i| *i < axis.max()) else { continue };
            let Some(info) = item.get("info").and_then(|v| read_line_info(d, axis, v)) else { continue };
            match axis {
                Axis::Rows => sh.rows.insert(i, info),
                Axis::Cols => sh.cols.insert(i, info),
            };
        }
    }
}

// ---------------------------------------------------------------- features

/// Applies `f` to every formula string of a conditional format's rule.
fn rule_strings(rule: &mut CfRule, f: &mut dyn FnMut(&mut String) -> KdmResult<()>) -> KdmResult<()> {
    fn kind(k: &mut CfValueKind, f: &mut dyn FnMut(&mut String) -> KdmResult<()>) -> KdmResult<()> {
        if let CfValueKind::Formula(s) = k {
            f(s)?;
        }
        Ok(())
    }
    match rule {
        CfRule::CellIs { a, b, .. } => {
            f(a)?;
            if let Some(b) = b {
                f(b)?;
            }
        }
        CfRule::Expression { formula, .. } => f(formula)?,
        CfRule::ColorScale { stops } => {
            for (k, _) in stops.iter_mut() {
                kind(k, f)?;
            }
        }
        CfRule::DataBar { min, max, .. } => {
            kind(min, f)?;
            kind(max, f)?;
        }
        CfRule::IconSet { thresholds, .. } => {
            for k in thresholds.iter_mut() {
                kind(k, f)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn validation_strings(v: &mut Validation, f: &mut dyn FnMut(&mut String) -> KdmResult<()>) -> KdmResult<()> {
    f(&mut v.f1)?;
    if let Some(f2) = v.f2.as_mut() {
        f(f2)?;
    }
    Ok(())
}

/// Applies `f` to the formula of every reference a chart holds (`{"ref": …}`: its series' names,
/// values, categories, X values, sizes and custom error amounts, and its source range).
fn chart_strings(c: &mut Chart, f: &mut dyn FnMut(&mut String) -> KdmResult<()>) -> KdmResult<()> {
    for formula in c.refs_mut() {
        f(formula)?;
    }
    Ok(())
}

/// A chart with its ranges as position tokens, as stored.
pub(crate) fn chart_encoded<E: Encode + ?Sized>(e: &mut E, s: usize, c: &Chart) -> KdmResult<Chart> {
    encoded(e, s, c, chart_strings)
}

/// A stored chart with its ranges read back.
pub(crate) fn chart_decoded<D: Decode + ?Sized>(d: &D, s: usize, c: Chart) -> Chart {
    decoded(d, s, c, chart_strings)
}

/// Encodes every string `strings` visits.
fn encoded<E: Encode + ?Sized, T: Clone>(
    e: &mut E,
    s: usize,
    item: &T,
    strings: fn(&mut T, &mut dyn FnMut(&mut String) -> KdmResult<()>) -> KdmResult<()>,
) -> KdmResult<T> {
    let mut item = item.clone();
    strings(&mut item, &mut |t: &mut String| {
        *t = encode_text(e, t, Some(s))?;
        Ok(())
    })?;
    Ok(item)
}

/// Decodes every string `strings` visits.
fn decoded<D: Decode + ?Sized, T>(
    d: &D,
    s: usize,
    mut item: T,
    strings: fn(&mut T, &mut dyn FnMut(&mut String) -> KdmResult<()>) -> KdmResult<()>,
) -> T {
    let _ = strings(&mut item, &mut |t: &mut String| {
        *t = decode_text(d, t, Some(s));
        Ok(())
    });
    item
}

fn ranges<E: Encode + ?Sized>(e: &mut E, s: usize, ranges: &[RangeRef], purpose: Use) -> KdmResult<Json> {
    Ok(Json::Array(ranges.iter().map(|r| encode_range(e, s, *r, purpose).map(Json::String)).collect::<KdmResult<Vec<_>>>()?))
}

/// Where an object sits, as the members of its `frame`: `from` (the cell it
/// starts in, `{row, column}` by line references as separate JSON values so SDK reread pairing can
/// translate each id without interpreting text, and its offset `dx`, `dy` there), `width`,
/// `height`, `mode` and `oneCell`.
pub(crate) fn anchor_value<E: Encode + ?Sized>(e: &mut E, s: usize, a: &kition_sheet_model::Anchor) -> KdmResult<Json> {
    let mut v = to_json(a)?;
    if let Some(from) = v.get_mut("from") {
        set(from, "cell", json!({"row": e.line(s, Axis::Rows, a.cell.row, Use::Ref)?, "column": e.line(s, Axis::Cols, a.cell.col, Use::Ref)?}));
    }
    Ok(v)
}

/// The members [`anchor_value`] writes, which a frame holds beside its own.
pub(crate) const ANCHOR_MEMBERS: [&str; 5] = ["from", "width", "height", "mode", "oneCell"];

/// Puts an object's anchor members ([`anchor_value`]) into its frame `into`.
pub(crate) fn put_anchor(into: &mut Json, anchor: Json) {
    if let (Some(into), Json::Object(members)) = (into.as_object_mut(), anchor) {
        into.extend(members);
    }
}

/// Whether the frame `stored` holds is the frame `now`, as [`anchor_value`] writes it. A length was
/// written as the exact three quarters of its `f32` of pixels (99.99999618530273 for 100 points)
/// where [`object_pt`](kition_sheet_model::forms::object_pt) writes the short number of the same
/// pixels: writing the other form would be a change nobody made, and could win over another
/// person's move.
pub(crate) fn same_frame(stored: &Json, now: &Json) -> bool {
    let mut stored = stored.clone();
    for path in ["/from/dx", "/from/dy", "/width", "/height"] {
        if let (Some(length), Some(short)) = (stored.pointer_mut(path), now.pointer(path))
            && length.as_f64().zip(short.as_f64()).is_some_and(|(length, short)| length == px_to_pt(pt_to_px(short)))
        {
            *length = short.clone();
        }
    }
    crate::write::same_json(&stored, now)
}

/// An object anchor back from its frame; a cell that is gone (a row deleted
/// concurrently) is the sheet's corner.
pub(crate) fn read_anchor<D: Decode + ?Sized>(d: &D, s: usize, v: &Json) -> Option<kition_sheet_model::Anchor> {
    let mut v =
        Json::Object(v.as_object()?.iter().filter(|(k, _)| ANCHOR_MEMBERS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect());
    let from = v.get("from")?;
    let cell = from
        .get("cell")
        .and_then(|cell| {
            Some(kition_sheet_core::CellRef::new(
                decode_line(d, s, Axis::Rows, cell.get("row")?.as_str()?)?,
                decode_line(d, s, Axis::Cols, cell.get("column")?.as_str()?)?,
            ))
        })
        .or_else(|| from.get("cell").and_then(Json::as_str).and_then(|token| decode_cell(d, s, token)))
        .unwrap_or_default();
    let cell = to_json(&cell).ok()?;
    if let Some(from) = v.get_mut("from") {
        set(from, "cell", cell);
    }
    from_json(v)
}

/// A smart graphic with the cell it starts in by its row and column ([`anchor_value`]).
fn diagram_value<E: Encode + ?Sized>(e: &mut E, s: usize, diagram: &Diagram) -> KdmResult<Json> {
    let mut v = to_json(diagram)?;
    put_anchor(&mut v, anchor_value(e, s, &diagram.anchor)?);
    Ok(v)
}

fn read_diagram<D: Decode + ?Sized>(d: &D, s: usize, v: &Json) -> Option<Diagram> {
    let anchor = read_anchor(d, s, v)?;
    let mut v = v.clone();
    put_anchor(&mut v, to_json(&anchor).ok()?);
    from_json(v)
}

// ---------------------------------------------------------------- feature objects

/// What a reader needs of the store a sheet's feature objects are in: a KDM state, or a
/// transaction's view of one.
pub(crate) trait Store {
    /// A register field's value (`null` when the object or the field has none).
    fn field(&self, id: &ObjectId, field: &str) -> Json;
    /// A list field's items, each live object once, in order.
    fn items(&self, id: &ObjectId, field: &str) -> Vec<ObjectId>;
    /// Whether `id` is a live object of type `ty`.
    fn is(&self, id: &ObjectId, ty: &str) -> bool;
}

impl Store for KdmState {
    fn field(&self, id: &ObjectId, field: &str) -> Json {
        self.get(id, field).unwrap_or(Json::Null)
    }
    fn items(&self, id: &ObjectId, field: &str) -> Vec<ObjectId> {
        let mut seen = std::collections::HashSet::new();
        self.list(id, field).unwrap_or_default().into_iter().filter(|o| self.exists(o) && seen.insert(o.clone())).collect()
    }
    fn is(&self, id: &ObjectId, ty: &str) -> bool {
        self.object_type(id).ok().as_deref() == Some(ty)
    }
}

impl Store for Tx<'_> {
    fn field(&self, id: &ObjectId, field: &str) -> Json {
        self.get(id, field).unwrap_or(Json::Null)
    }
    fn items(&self, id: &ObjectId, field: &str) -> Vec<ObjectId> {
        let mut seen = std::collections::HashSet::new();
        self.list_items(id, field).unwrap_or_default().into_iter().filter(|o| self.exists(o) && seen.insert(o.clone())).collect()
    }
    fn is(&self, id: &ObjectId, ty: &str) -> bool {
        self.object_type(id).ok().as_deref() == Some(ty)
    }
}

/// The object types of a sheet's features and the `Sheet` list fields holding them.
pub(crate) const MERGE: &str = "Merge";
pub(crate) const COND_FORMAT: &str = "ConditionalFormat";
pub(crate) const VALIDATION: &str = "Validation";
pub(crate) const TABLE: &str = "Table";
pub(crate) const TABLE_COLUMN: &str = "TableColumn";
pub(crate) const SPARKLINE: &str = "Sparkline";
pub(crate) const PIVOT: &str = "Pivot";
/// Every list of feature objects a sheet has, with its object type.
pub(crate) const FEATURE_LISTS: [(&str, &str); 6] = [
    ("merges", MERGE),
    ("conditionalFormats", COND_FORMAT),
    ("validations", VALIDATION),
    ("tables", TABLE),
    ("sparklines", SPARKLINE),
    ("pivots", PIVOT),
];

/// `v` as an object's fields, without the members `drop`.
fn members(v: Json, drop: &[&str]) -> Map<String, Json> {
    let mut map = match v {
        Json::Object(map) => map,
        _ => Map::new(),
    };
    for key in drop {
        map.remove(*key);
    }
    map
}

fn object_of(fields: Vec<(&str, Json)>) -> Map<String, Json> {
    fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// A merged area's `Merge` fields: its range as a position token.
pub(crate) fn merge_fields<E: Encode + ?Sized>(e: &mut E, s: usize, r: RangeRef) -> KdmResult<Map<String, Json>> {
    Ok(object_of(vec![("range", Json::String(encode_range(e, s, r, Use::Content)?))]))
}

/// A conditional format's `ConditionalFormat` fields: its ranges as position tokens, its rule with every
/// formula in id form, its priority and whether it stops the rules after it.
pub(crate) fn cond_format_fields<E: Encode + ?Sized>(e: &mut E, s: usize, cf: &CondFormat) -> KdmResult<Map<String, Json>> {
    let mut rule = cf.rule.clone();
    rule_strings(&mut rule, &mut |t: &mut String| {
        *t = encode_text(e, t, Some(s))?;
        Ok(())
    })?;
    Ok(object_of(vec![
        ("ranges", ranges(e, s, &cf.ranges, Use::Ref)?),
        ("rule", to_json(&rule)?),
        ("priority", json!(cf.priority)),
        ("stopIfTrue", json!(cf.stop_if_true)),
    ]))
}

/// A data validation's `Validation` fields: its ranges as position tokens, and the rest of it
/// (its formulas in id form) as its `rule`.
pub(crate) fn validation_fields<E: Encode + ?Sized>(e: &mut E, s: usize, dv: &Validation) -> KdmResult<Map<String, Json>> {
    let rule = members(to_json(&encoded(e, s, dv, validation_strings)?)?, &["ranges"]);
    Ok(object_of(vec![("ranges", ranges(e, s, &dv.ranges, Use::Ref)?), ("rule", Json::Object(rule))]))
}

/// A sparkline's `Sparkline` fields: its cell as a position token, its source in id form, the rest
/// as its `props`.
pub(crate) fn sparkline_fields<E: Encode + ?Sized>(e: &mut E, s: usize, sp: &Sparkline) -> KdmResult<Map<String, Json>> {
    let source = encode_text(e, &sp.source, Some(s))?;
    let props = members(to_json(sp)?, &["cell", "source"]);
    Ok(object_of(vec![
        ("cell", Json::String(encode_cell(e, s, sp.cell, Use::Ref)?)),
        ("source", Json::String(source)),
        ("props", Json::Object(props)),
    ]))
}

/// A table's or pivot table's `key` (its tool id `table:<key>`, `pivot:<key>`): its sheet's id and
/// its own.
pub(crate) fn feature_key(sheet_id: u32, id: u32) -> String {
    format!("{sheet_id}:{id}")
}

/// The local id at the end of a `key` ([`feature_key`]).
fn id_of_key(key: &Json) -> Option<u32> {
    key.as_str()?.rsplit(':').next()?.parse().ok()
}

/// A table's `Table` fields: its key, name, range (a position token) and the rest of it but its
/// columns (`TableColumn` objects, [`table_column_fields`]) as its `props`.
pub(crate) fn table_fields<E: Encode + ?Sized>(e: &mut E, s: usize, sheet_id: u32, t: &Table) -> KdmResult<Map<String, Json>> {
    let props = members(to_json(t)?, &["id", "name", "range", "columns"]);
    Ok(object_of(vec![
        ("key", Json::String(feature_key(sheet_id, t.id))),
        ("name", Json::String(t.name.clone())),
        ("range", Json::String(encode_range(e, s, t.range, Use::Content)?)),
        ("props", Json::Object(props)),
    ]))
}

/// A table column's `TableColumn` fields: its name, and the rest of it (its calculated formula and
/// custom totals label in id form) as its `props`.
pub(crate) fn table_column_fields<E: Encode + ?Sized>(e: &mut E, s: usize, c: &TableColumn) -> KdmResult<Map<String, Json>> {
    let mut c = c.clone();
    if let Some(formula) = c.formula.as_mut() {
        *formula = encode_text(e, formula, Some(s))?;
    }
    if c.totals == TotalsFn::Custom
        && let Some(label) = c.totals_label.as_mut()
    {
        *label = encode_text(e, label, Some(s))?;
    }
    let name = Json::String(c.name.clone());
    Ok(object_of(vec![("name", name), ("props", Json::Object(members(to_json(&c)?, &["name"])))]))
}

/// A pivot table's `Pivot` fields: its key, name, top-left cell (`at`) and last range (position tokens),
/// its source in id form, and the rest of it as its `props`.
pub(crate) fn pivot_fields<E: Encode + ?Sized>(e: &mut E, s: usize, sheet_id: u32, p: &PivotTable) -> KdmResult<Map<String, Json>> {
    // A register set to null is unset (left out of the content).
    let last = match p.last_range {
        Some(r) => Json::String(encode_range(e, s, r, Use::Ref)?),
        None => Json::Null,
    };
    let props = members(to_json(p)?, &["id", "name", "source", "at", "lastRange"]);
    Ok(object_of(vec![
        ("key", Json::String(feature_key(sheet_id, p.id))),
        ("name", Json::String(p.name.clone())),
        ("at", Json::String(encode_cell(e, s, p.anchor, Use::Ref)?)),
        ("source", Json::String(encode_text(e, &p.source, Some(s))?)),
        ("lastRange", last),
        ("props", Json::Object(props)),
    ]))
}

/// A sheet's filter, as its `autoFilter` register holds it (its range a position token).
pub(crate) fn autofilter_value<E: Encode + ?Sized>(e: &mut E, s: usize, af: Option<&AutoFilter>) -> KdmResult<Json> {
    let Some(af) = af else { return Ok(Json::Null) };
    let mut v = to_json(af)?;
    set(&mut v, "range", Json::String(encode_range(e, s, af.range, Use::Content)?));
    Ok(v)
}

/// Whether a range token was written for a single cell (both ends of each axis the same line).
fn written_single(token: &str) -> bool {
    let Some((rows, cols)) = token.split_once(',') else { return false };
    let same = |axis: &str| axis.split_once(';').is_some_and(|(a, b)| a == b);
    same(rows) && same(cols)
}

/// A list of range tokens decoded, the ranges left empty dropped; `None` when no range is left.
fn read_ranges<D: Decode + ?Sized>(d: &D, s: usize, v: &Json) -> Option<Vec<RangeRef>> {
    let decoded: Vec<RangeRef> = v.as_array().into_iter().flatten().filter_map(Json::as_str).filter_map(|t| decode_range(d, s, t)).collect();
    (!decoded.is_empty()).then_some(decoded)
}

/// A string field's text.
fn text_of<S: Store + ?Sized>(store: &S, id: &ObjectId, field: &str) -> Option<String> {
    store.field(id, field).as_str().map(str::to_owned)
}

/// A merged area back. One that rows or columns deleted concurrently shrank to one cell is no
/// merge any more (the engine's rule); one that was written as one cell is kept as it was.
fn read_merge<D: Decode + ?Sized, S: Store + ?Sized>(store: &S, d: &D, s: usize, id: &ObjectId) -> Option<RangeRef> {
    let token = text_of(store, id, "range")?;
    decode_range(d, s, &token).filter(|m| !m.is_single() || written_single(&token))
}

fn read_cond_format<D: Decode + ?Sized, S: Store + ?Sized>(store: &S, d: &D, s: usize, id: &ObjectId) -> Option<CondFormat> {
    let ranges = read_ranges(d, s, &store.field(id, "ranges"))?;
    let mut rule: CfRule = from_json(store.field(id, "rule"))?;
    let _ = rule_strings(&mut rule, &mut |t: &mut String| {
        *t = decode_text(d, t, Some(s));
        Ok(())
    });
    let priority = store.field(id, "priority").as_u64().and_then(|p| u32::try_from(p).ok()).unwrap_or(0);
    let stop_if_true = store.field(id, "stopIfTrue").as_bool().unwrap_or(false);
    Some(CondFormat { ranges, rule, priority, stop_if_true, in_file: FileRule::default() })
}

fn read_validation<D: Decode + ?Sized, S: Store + ?Sized>(store: &S, d: &D, s: usize, id: &ObjectId) -> Option<Validation> {
    let ranges = read_ranges(d, s, &store.field(id, "ranges"))?;
    let mut rule = store.field(id, "rule");
    set(&mut rule, "ranges", to_json(&ranges).ok()?);
    from_json::<Validation>(rule).map(|dv| decoded(d, s, dv, validation_strings))
}

fn read_sparkline<D: Decode + ?Sized, S: Store + ?Sized>(store: &S, d: &D, s: usize, id: &ObjectId) -> Option<Sparkline> {
    let cell = decode_cell(d, s, &text_of(store, id, "cell")?)?;
    let source = decode_text(d, &text_of(store, id, "source").unwrap_or_default(), Some(s));
    let mut v = store.field(id, "props");
    set(&mut v, "cell", to_json(&cell).ok()?);
    set(&mut v, "source", Json::String(source));
    from_json(v)
}

fn read_table<D: Decode + ?Sized, S: Store + ?Sized>(store: &S, d: &D, s: usize, id: &ObjectId) -> Option<Table> {
    let range = decode_range(d, s, &text_of(store, id, "range")?)?;
    let mut columns = Vec::new();
    for column in store.items(id, "columns") {
        if !store.is(&column, TABLE_COLUMN) {
            continue;
        }
        let mut v = store.field(&column, "props");
        set(&mut v, "name", Json::String(text_of(store, &column, "name").unwrap_or_default()));
        let Some(mut c) = from_json::<TableColumn>(v) else { continue };
        if let Some(formula) = c.formula.as_mut() {
            *formula = decode_text(d, formula, Some(s));
        }
        if c.totals == TotalsFn::Custom
            && let Some(label) = c.totals_label.as_mut()
        {
            *label = decode_text(d, label, Some(s));
        }
        columns.push(c);
    }
    let mut v = store.field(id, "props");
    set(&mut v, "id", json!(id_of_key(&store.field(id, "key")).unwrap_or(0)));
    set(&mut v, "name", Json::String(text_of(store, id, "name").unwrap_or_default()));
    set(&mut v, "range", to_json(&range).ok()?);
    set(&mut v, "columns", to_json(&columns).ok()?);
    from_json(v)
}

fn read_pivot<D: Decode + ?Sized, S: Store + ?Sized>(store: &S, d: &D, s: usize, id: &ObjectId) -> Option<PivotTable> {
    let anchor = text_of(store, id, "at").and_then(|t| decode_cell(d, s, &t)).unwrap_or_default();
    let last = text_of(store, id, "lastRange").and_then(|t| decode_range(d, s, &t));
    let mut v = store.field(id, "props");
    set(&mut v, "id", json!(id_of_key(&store.field(id, "key")).unwrap_or(0)));
    set(&mut v, "name", Json::String(text_of(store, id, "name").unwrap_or_default()));
    set(&mut v, "at", to_json(&anchor).ok()?);
    set(&mut v, "source", Json::String(decode_text(d, &text_of(store, id, "source").unwrap_or_default(), Some(s))));
    if let Some(last) = last {
        set(&mut v, "lastRange", to_json(&last).ok()?);
    }
    from_json(v)
}

/// Checks that what a write left in sheet `sheet`'s conditional formats, validations and filter
/// reads as their values (a `set` of `conditionalFormats.0.rule.kind`, of `autoFilter.criteria`): one
/// that does not is refused with the member at fault and the words or form it takes, rather
/// than dropped when the sheet is read.
pub(crate) fn check_feature_values<S: Store + ?Sized>(store: &S, sheet: &ObjectId) -> KdmResult<()> {
    let refuse = |what: String, e: serde_json::Error| kdm_err(format!("{what} does not read: {e}"));
    for (i, id) in store.items(sheet, "conditionalFormats").iter().enumerate().filter(|(_, o)| store.is(o, COND_FORMAT)) {
        from_value_checked::<CfRule>(store.field(id, "rule"))
            .map_err(|e| refuse(format!("conditionalFormats.{i}.rule (as conditionalFormat.manageRules reads it)"), e))?;
    }
    for (i, id) in store.items(sheet, "validations").iter().enumerate().filter(|(_, o)| store.is(o, VALIDATION)) {
        let mut rule = store.field(id, "rule");
        set(&mut rule, "ranges", json!([]));
        from_value_checked::<Validation>(rule).map_err(|e| refuse(format!("validations.{i}.rule (as data.validation takes it)"), e))?;
    }
    let filter = store.field(sheet, "autoFilter");
    if let Json::Object(_) = filter {
        let mut filter = filter;
        set(&mut filter, "range", to_json(&RangeRef::parse("A1:A2").unwrap_or(RangeRef::cell(kition_sheet_core::CellRef::new(0, 0))))?);
        from_value_checked::<AutoFilter>(filter).map_err(|e| refuse("autoFilter (its criteria as data.filterValues reads them)".into(), e))?;
    }
    Ok(())
}

/// How a range token is written, for an error.
const RANGE_FORM: &str = "a range token is `r;r,c;c`: the line tokens of its first and last row and of its first and last column, \
     as the sheet lists them (`*` for every row or every column)";

/// Whether `token` is a range token naming lines of sheet `s`: `r;r,c;c` (`*` for a whole axis)
/// whose line tokens the sheet lists, live or deleted, or name by index (`#n`).
fn names_lines<D: Decode + ?Sized>(d: &D, s: usize, token: &str) -> bool {
    let Some((rows, cols)) = token.split_once(',') else { return false };
    [(Axis::Rows, rows), (Axis::Cols, cols)].into_iter().all(|(axis, span)| {
        span == "*" || span.split_once(';').is_some_and(|(a, b)| [a, b].into_iter().all(|t| d.line_at(s, axis, t) != LineAt::Missing))
    })
}

/// Checks that the ranges a write left in sheet `s`'s conditional formats, validations, tables
/// and filter read as ranges of the sheet, and that its tables do not overlap: what would be
/// dropped when the sheet is read (a `set` of a table's `range` to a token naming no row of the
/// sheet, or onto another table) is refused with the path `set` writes (`table:1:1` field
/// `range`, `sheet:1` field `validations.0.ranges.0`) and how a range is written.
/// `unread`: the objects the last read already left out (rows deleted under them, a table made
/// over another one concurrently), which stay as they are.
pub(crate) fn check_feature_ranges<D: Decode + ?Sized, S: Store + ?Sized>(
    store: &S,
    d: &D,
    s: usize,
    sheet: &ObjectId,
    unread: &std::collections::HashSet<ObjectId>,
) -> KdmResult<()> {
    // The paths as `set` takes them: a target's tool id and a field in it.
    let sheet_tool = format!("sheet:{}", store.field(sheet, "sheetId").as_u64().unwrap_or_default());
    let on_sheet = |field: String| format!("`{sheet_tool}` field `{field}`");
    let table_tool = |id: &ObjectId| format!("table:{}", text_of(store, id, "key").unwrap_or_else(|| id.to_string()));
    let malformed = |at: &str, token: &Json| kdm_err(format!("{at} is {token}, which names no range of this sheet; {RANGE_FORM}"));
    let range = |at: &str, token: &Json, id: &ObjectId| -> KdmResult<Option<RangeRef>> {
        let text = token.as_str().filter(|t| names_lines(d, s, t)).ok_or_else(|| malformed(at, token))?;
        let range = decode_range(d, s, text);
        if range.is_none() && !unread.contains(id) {
            return Err(kdm_err(format!("{at} is {token}, whose rows or columns are all deleted: nothing of it is left on the sheet; {RANGE_FORM}")));
        }
        Ok(range)
    };
    for (field, ty) in [("conditionalFormats", COND_FORMAT), ("validations", VALIDATION)] {
        for (i, id) in store.items(sheet, field).iter().enumerate().filter(|(_, o)| store.is(o, ty)) {
            let ranges = store.field(id, "ranges");
            let list = ranges.as_array().filter(|list| !list.is_empty()).ok_or_else(|| {
                kdm_err(format!("{} is {ranges}: it is a list of one or more range tokens; {RANGE_FORM}", on_sheet(format!("{field}.{i}.ranges"))))
            })?;
            for (j, token) in list.iter().enumerate() {
                range(&on_sheet(format!("{field}.{i}.ranges.{j}")), token, id)?;
            }
        }
    }
    // A table over one read before it is left out when the sheet is read.
    let mut tables: Vec<(String, RangeRef, String)> = Vec::new();
    for id in store.items(sheet, "tables").iter().filter(|o| store.is(o, TABLE)) {
        let tool = table_tool(id);
        let Some(at) = range(&format!("`{tool}` field `range`"), &store.field(id, "range"), id)? else { continue };
        let name = text_of(store, id, "name").unwrap_or_default();
        if let Some((other_tool, other, other_name)) = tables.iter().find(|(_, r, _)| r.intersects(&at)) {
            if unread.contains(id) {
                continue;
            }
            return Err(kdm_err(format!(
                "`{other_tool}` field `range` (table `{other_name}` on {}) and `{tool}` field `range` (table `{name}` on {}) overlap: \
                 tables do not overlap; give one of them a range clear of the other",
                other.a1(),
                at.a1()
            )));
        }
        tables.push((tool, at, name));
    }
    let filter = store.field(sheet, "autoFilter");
    if let Some(token) = filter.get("range")
        && !token.as_str().is_some_and(|t| names_lines(d, s, t))
    {
        return Err(malformed(&on_sheet("autoFilter.range".into()), token));
    }
    Ok(())
}

fn from_value_checked<T: DeserializeOwned>(v: Json) -> Result<T, serde_json::Error> {
    serde_json::from_value(v)
}

/// Reads sheet `sheet`'s feature objects and its filter into `sh`, in list order, and answers
/// the objects of what it read. What does not read (or has nothing left on the grid) is skipped,
/// as is a merged area or a table overlapping one read before it (made concurrently by two
/// people): the engine keeps them apart.
pub(crate) fn read_features<D: Decode + ?Sized, S: Store + ?Sized>(store: &S, d: &D, s: usize, sheet: &ObjectId, sh: &mut Sheet) -> FeatureIds {
    let of = |field: &str, ty: &str| -> Vec<ObjectId> { store.items(sheet, field).into_iter().filter(|o| store.is(o, ty)).collect() };
    let mut ids = FeatureIds::default();
    for id in of("merges", MERGE) {
        if let Some(m) = read_merge(store, d, s, &id)
            && !sh.merges.iter().any(|x| x.intersects(&m))
        {
            sh.merges.push(m);
            ids.merges.push(id);
        }
    }
    for id in of("conditionalFormats", COND_FORMAT) {
        if let Some(cf) = read_cond_format(store, d, s, &id) {
            sh.cond_formats.push(cf);
            ids.cond_formats.push(id);
        }
    }
    for id in of("validations", VALIDATION) {
        if let Some(dv) = read_validation(store, d, s, &id) {
            sh.validations.push(dv);
            ids.validations.push(id);
        }
    }
    for id in of("tables", TABLE) {
        if let Some(t) = read_table(store, d, s, &id)
            && !sh.tables.iter().any(|x| x.range.intersects(&t.range))
        {
            sh.tables.push(t);
            ids.tables.push(id);
        }
    }
    sh.autofilter = Some(store.field(sheet, "autoFilter")).filter(|v| v.is_object()).and_then(|item| {
        let r = item.get("range").and_then(Json::as_str).and_then(|t| decode_range(d, s, t))?;
        let mut item = item.clone();
        set(&mut item, "range", to_json(&r).ok()?);
        from_json::<AutoFilter>(item)
    });
    for id in of("sparklines", SPARKLINE) {
        if let Some(sp) = read_sparkline(store, d, s, &id) {
            sh.sparklines.push(sp);
            ids.sparklines.push(id);
        }
    }
    for id in of("pivots", PIVOT) {
        if let Some(p) = read_pivot(store, d, s, &id) {
            sh.pivots.push(p);
            ids.pivots.push(id);
        }
    }
    ids
}

// ---------------------------------------------------------------- links

/// A link's value in its sheet's `hyperlinks` map: `link`, the shared hyperlink
/// (`office.Hyperlink`), and `display`, the link's text as the file gave it (left out: the
/// cell's text). A link out of the workbook is `{kind: "url", url}`; a place in it is
/// `{kind: "place", sheet: "sheet:<id>", range}`, its cells in id form (`codec`), so it follows
/// the rows and columns inserted and deleted before them, as every stored range does, and the
/// sheet renamed. A place whose sheet the workbook does not have is a `url` no reader follows.
pub(crate) fn hyperlink_value<E: Encode + ?Sized>(e: &mut E, s: usize, h: &Hyperlink) -> KdmResult<Json> {
    let mut link = Map::new();
    // A place the file wrote behind a `#` keeps it in front of its range.
    let hash = if h.target.starts_with('#') { "#" } else { "" };
    let place = (!h.is_external()).then(|| h.target.strip_prefix('#').unwrap_or(&h.target)).and_then(|place| {
        let (sheet, body) = match place.rsplit_once('!') {
            Some((sheet, body)) => (e.sheet_index(&sheet.trim_matches('\'').replace("''", "'"))?, body),
            None => (s, place),
        };
        Some((sheet, body.to_owned()))
    });
    let mut written = None;
    if h.is_external() {
        link.insert("kind".into(), json!("url"));
        link.insert("url".into(), json!(h.target));
    } else {
        link.insert("kind".into(), json!("place"));
        // A place whose sheet the workbook does not have names no sheet (`sheet:0`).
        let found = place.and_then(|(sheet, body)| Some((e.sheet_number(sheet)?, sheet, body)));
        link.insert("sheet".into(), json!(format!("sheet:{}", found.as_ref().map_or(0, |(number, _, _)| *number))));
        if let Some((_, sheet, body)) = found.filter(|(_, _, body)| !body.is_empty()) {
            link.insert("range".into(), Json::String(format!("{hash}{}", encode_formula(e, &body, None, Some(sheet))?)));
        }
        // As written, read when its sheet is gone: the link keeps its text, as the engine does.
        written = Some(h.target.clone());
    }
    if let Some(tooltip) = h.tooltip.as_ref().filter(|t| !t.is_empty()) {
        link.insert("tooltip".into(), json!(tooltip));
    }
    let mut v = json!({ "link": link });
    if let Some(written) = written {
        set(&mut v, "written", json!(written));
    }
    if let Some(display) = &h.display {
        set(&mut v, "display", json!(display));
    }
    Ok(v)
}

/// A link back from its `hyperlinks` entry ([`hyperlink_value`]). A place whose sheet is gone
/// reads `#REF!`, as a reference to it does.
pub(crate) fn read_hyperlink<D: Decode + ?Sized>(d: &D, _s: usize, v: Json) -> Option<Hyperlink> {
    let link = v.get("link")?;
    let display = v.get("display").and_then(Json::as_str).map(str::to_owned);
    let tooltip = link.get("tooltip").and_then(Json::as_str).filter(|t| !t.is_empty()).map(str::to_owned);
    match link.get("kind")?.as_str()? {
        "url" => {
            let url = link.get("url")?.as_str()?.to_owned();
            let external = !Hyperlink::looks_external(&url);
            Some(Hyperlink { target: url, tooltip, display, external })
        }
        "place" => {
            let number = link.get("sheet")?.as_str()?.strip_prefix("sheet:")?.parse::<u32>().ok()?;
            let target = match (d.sheet_of_number(number), link.get("range").and_then(Json::as_str)) {
                (Some(sheet), range) => {
                    let name = kition_sheet_formula::printer::quote_sheet(d.sheet_name(sheet)?);
                    match range {
                        Some(range) => {
                            let (hash, range) = range.strip_prefix('#').map_or(("", range), |range| ("#", range));
                            format!("{hash}{name}!{}", decode_formula(d, range, Some(sheet)))
                        }
                        None => format!("{name}!"),
                    }
                }
                (None, _) => v.get("written").and_then(Json::as_str).unwrap_or("#REF!").to_owned(),
            };
            Some(Hyperlink { target, tooltip, display, external: false })
        }
        _ => None,
    }
}

// ---------------------------------------------------------------- images and names

/// An image's `props`: everything but its bytes (the `asset` field) and where it sits (its
/// `frame`, [`anchor_value`]).
pub(crate) fn image_props(img: &Image) -> KdmResult<Json> {
    // Its id is the object's `id` field, not a prop.
    let mut v = json!({ "mime": img.mime, "altText": img.alt });
    // Additive: a reader that does not know it leaves it out.
    if let Some(ext) = &img.blip_ext {
        set(&mut v, "blipExt", Json::String(ext.clone()));
    }
    // The shared picture members, left out when they change nothing.
    if !kition_sheet_model::forms::is_no_crop(&img.crop) {
        // Four sides by name (`office.Picture`'s crop), never a tuple.
        let crop = kition_sheet_model::stored::ratio_sides::serialize(&img.crop, serde_json::value::Serializer).map_err(kdm_err)?;
        set(&mut v, "crop", crop);
    }
    if !img.adjust.is_identity() {
        set(&mut v, "adjust", to_json(&img.adjust)?);
    }
    Ok(v)
}

/// An image from its `frame` (where it sits) and its `props` (the rest), and its bytes
/// ([`crate::assets::read`]).
pub(crate) fn read_image<D: Decode + ?Sized>(d: &D, s: usize, frame: &Json, v: &Json, (data, awaited): (SharedBytes, Option<AssetRef>)) -> Image {
    Image {
        id: field(v, "id").unwrap_or(0),
        anchor: read_anchor(d, s, frame).unwrap_or_default(),
        data,
        awaited,
        mime: field(v, "mime").unwrap_or_else(|| "image/png".to_owned()),
        alt: field(v, "altText").unwrap_or_default(),
        blip_ext: field(v, "blipExt"),
        crop: v.get("crop").and_then(|c| kition_sheet_model::stored::ratio_sides::deserialize(c.clone()).ok()).unwrap_or_default(),
        adjust: field(v, "adjust").unwrap_or_default(),
    }
}

/// A defined name's `props`: its comment and whether it is hidden.
pub(crate) fn name_props(n: &kition_sheet_model::DefinedName) -> Json {
    json!({ "comment": n.comment, "hidden": n.hidden })
}
