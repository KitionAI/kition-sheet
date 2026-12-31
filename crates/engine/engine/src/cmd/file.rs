//! File menu: new, open, save, close, export, properties.

use serde_json::{Value as Json, json};

use super::*;
use crate::DocState;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(noundo "file.new", "New Workbook", ["File"], Some("Cmd+N"), "{sample?: \"budget\"|\"sales\"|\"grades\"}", always, new_workbook),
        cmd!(noundo "file.open", "Open…", ["File"], Some("Cmd+O"), "{path} | {name, base64} (xlsx, xlsm, xlsb and ods data import, csv, tsv, txt, json)", always, open),
        cmd!(noundo "file.save", "Save", ["File"], Some("Cmd+S"), "{path?} (xlsx by default; .csv/.tsv/.json/.html by extension)", has_doc, save),
        cmd!(noundo "file.saveAs", "Save As…", ["File"], Some("Cmd+Shift+S"), "{path}", has_doc, save_as),
        cmd!(query "file.saveBytes", "Encode Workbook", [], None, "{format?: xlsx|csv|tsv|json|html} → {base64}", has_doc, save_bytes),
        cmd!(noundo "file.close", "Close", ["File"], Some("Cmd+W"), "{force?: bool}", has_doc, close),
        // File › Export… and the agent's `sheet_export` (kit.json `exports`, `agent.export`): the
        // file comes back as base64 and the host writes it as a new file, never the engine.
        cmd!(
            query "file.export",
            "Export…",
            ["File"],
            None,
            "{format: pdf|csv|html|png|xlsx|xltx, sheet?, pages?: \"1-3,5\", cells?: \"A1:F40\", scale?: 1..4, fitToPage?: bool, bom?: bool} → {format, extension, mime, bytes, data (base64), pages? (pdf)}; xlsx the whole workbook, xltx as a template, png a picture of the sheet's cells (the kit's renderer)",
            has_doc,
            export_file
        ),
        cmd!(noundo "file.saveCopy", "Save a Copy…", ["File"], None, "{path?} → {path, bytes} | {format, extension, mime, bytes, data (base64)} — the workbook in its own format (.xlsx); the open workbook stays where it is", has_doc, save_copy),
        cmd!(
            "file.properties",
            "Properties",
            ["File"],
            None,
            "{set?: {title?, subject?, author?, company?, keywords?, description?}} → {facts, metadata}",
            has_doc,
            properties
        ),
        cmd!(noundo "window.activate", "Switch Window", ["Window"], None, "{index}", has_doc, activate_window),
    ]
}

fn new_workbook(s: &mut Session, p: &Json) -> Result<Json> {
    let i = match str_param(p, "sample") {
        Some(name) => {
            let wb =
                crate::sample::build(name).ok_or_else(|| bad("file.new", format!("unknown sample `{name}`: `sample` is budget, sales or grades")))?;
            let title = crate::sample::title(name);
            s.add_document(DocState::new(wb, None, title))
        }
        None => s.new_workbook(),
    };
    Ok(json!({"index": i, "title": s.doc()?.display_title()}))
}

fn open(s: &mut Session, p: &Json) -> Result<Json> {
    let (name, bytes) = if let Some(b) = str_param(p, "base64") {
        (str_param(p, "name").unwrap_or("Book.xlsx").to_string(), crate::io::base64_decode(b).ok_or_else(|| bad("file.open", "invalid base64"))?)
    } else if let Some(path) = str_param(p, "path") {
        // Already open? Switch to it.
        if let Some(i) = s.documents().iter().position(|d| d.path.as_deref() == Some(path)) {
            s.set_active(i);
            return Ok(json!({"index": i, "alreadyOpen": true}));
        }
        (path.to_string(), s.read_path(path)?)
    } else {
        s.ui_requests.push(crate::UiRequest::Dialog("open".into(), json!({})));
        return ok();
    };
    // Kition Sheet's own file opens as its KDM state, with what else the file holds.
    let mut st = if crate::io::is_ksheet(&name, &bytes) {
        DocState::of_ksheet(&bytes, String::new()).map_err(|e| EngineError::Other(format!("'{name}': {e}")))?
    } else {
        DocState::of_file(&name, &bytes, String::new())?
    };
    let warnings = st.read.warnings.clone();
    let imported =
        matches!(crate::io::FileKind::from_path(&name), Some(crate::io::FileKind::Ods | crate::io::FileKind::Xlsb | crate::io::FileKind::Xls))
            || matches!(
                kition_sheet_xlsx::sniff(&bytes),
                kition_sheet_xlsx::Format::Ods | kition_sheet_xlsx::Format::Xlsb | kition_sheet_xlsx::Format::Xls
            );
    let title = if imported {
        format!("{} (imported).xlsx", std::path::Path::new(&name).file_stem().and_then(|n| n.to_str()).unwrap_or("Book"))
    } else {
        std::path::Path::new(&name).file_name().and_then(|n| n.to_str()).unwrap_or("Book").to_string()
    };
    // An import has no save target: ordinary Save must ask for a new destination.
    let path = str_param(p, "path").filter(|_| !imported).map(str::to_string);
    // Replace an untouched blank Book1.
    if s.documents().len() == 1
        && s.active().is_some_and(|d| d.path.is_none() && !d.is_dirty() && d.undo.is_empty() && d.wb.sheets.iter().all(|sh| sh.cells.is_empty()))
    {
        s.close_document(0);
    }
    st.path = path;
    st.title = title;
    let i = s.add_document(st);
    if !warnings.is_empty() {
        let mut message = warnings.iter().take(5).cloned().collect::<Vec<_>>().join("\n\n");
        if warnings.len() > 5 {
            message.push_str(&format!("\n\n{} additional import warnings.", warnings.len() - 5));
        }
        s.ui_requests.push(crate::UiRequest::Message(message));
    }
    let d = s.doc()?;
    Ok(
        json!({"index": i, "title": d.display_title(), "sheets": d.wb.sheets.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), "warnings": warnings}),
    )
}

fn save(s: &mut Session, p: &Json) -> Result<Json> {
    let path = match str_param(p, "path").map(str::to_string).or_else(|| s.active().and_then(|d| d.path.clone())) {
        Some(p) => p,
        None => {
            s.ui_requests.push(crate::UiRequest::Dialog("saveAs".into(), json!({})));
            return ok();
        }
    };
    let d = s.doc()?;
    // The workbook's own file is written whatever it still lacks, and the answer says how much; one of
    // another name or format is a copy.
    let own = d.ksheet.is_none() && d.path.as_deref() == Some(path.as_str());
    let missing = if own { d.missing_assets() } else { 0 };
    if !own {
        whole(d, &path)?;
    }
    crate::io::keeps_password(d, &path)?;
    let bytes = crate::io::file_bytes(d, &path)?;
    s.write_path(&path, &crate::io::locked(d, &path, bytes.clone())?)?;
    let kind = crate::io::FileKind::from_path(&path).unwrap_or(crate::io::FileKind::Xlsx);
    // Only a full-fidelity format clears the dirty flag and becomes the document's file.
    if matches!(kind, crate::io::FileKind::Xlsx | crate::io::FileKind::Json) {
        let d = s.doc_mut()?;
        d.gave(&bytes);
        d.mark_saved();
        d.path = Some(path.clone());
    }
    let mut out = json!({"path": path, "bytes": bytes.len()});
    if missing > 0 {
        out["missing"] = json!(missing);
    }
    Ok(out)
}

fn save_as(s: &mut Session, p: &Json) -> Result<Json> {
    if str_param(p, "path").is_none() {
        s.ui_requests.push(crate::UiRequest::Dialog("saveAs".into(), json!({})));
        return ok();
    }
    save(s, p)
}

/// A file named `name` that carries the pictures and kept parts itself is refused while some are
/// missing, with how many: it would lack them, and nothing would say so.
fn whole(d: &DocState, name: &str) -> Result<()> {
    if crate::io::carries_assets(Some(name)) {
        d.holds_its_assets()?;
    }
    Ok(())
}

/// The workbook as a file named `name` beside its own (a copy, a template, a sheet as text): the one
/// place such a file is made.
fn copy_bytes(d: &DocState, name: &str) -> Result<Vec<u8>> {
    whole(d, name)?;
    crate::io::locked(d, name, crate::io::copy_bytes(d, name)?)
}

fn save_bytes(s: &mut Session, p: &Json) -> Result<Json> {
    let fmt = str_param(p, "format").unwrap_or("xlsx");
    let d = s.doc()?;
    let bytes = copy_bytes(d, &format!("x.{fmt}"))?;
    let name = format!("{}.{fmt}", std::path::Path::new(&d.display_title()).file_stem().and_then(|x| x.to_str()).unwrap_or("Book"));
    Ok(json!({"name": name, "base64": crate::io::base64_encode(&bytes), "bytes": bytes.len()}))
}

/// The media type of an Excel workbook (`.xlsx`).
const XLSX_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// `file.saveCopy`: the workbook in the kit's own format, written to `path` (its extension: xlsx or
/// xlsm) or answered as base64 `data`; the open workbook keeps its file and its unsaved state.
fn save_copy(s: &mut Session, p: &Json) -> Result<Json> {
    match str_param(p, "path").filter(|path| !path.is_empty()) {
        Some(path) => {
            let lower = path.to_ascii_lowercase();
            if !(lower.ends_with(".xlsx") || lower.ends_with(".xlsm")) {
                return Err(bad("file.saveCopy", format!("a copy is a workbook (.xlsx or .xlsm), not `{path}`")));
            }
            let bytes = copy_bytes(s.doc()?, path)?;
            s.write_path(path, &bytes)?;
            Ok(json!({"path": path, "bytes": bytes.len()}))
        }
        None => {
            let bytes = copy_bytes(s.doc()?, "x.xlsx")?;
            Ok(json!({"format": "xlsx", "extension": "xlsx", "mime": XLSX_MIME, "bytes": bytes.len(), "data": crate::io::base64_encode(&bytes)}))
        }
    }
}

fn close(s: &mut Session, p: &Json) -> Result<Json> {
    let force = bool_param(p, "force").unwrap_or(false);
    let d = s.doc()?;
    if d.is_dirty() && !force {
        s.ui_requests.push(crate::UiRequest::Dialog("saveChanges".into(), json!({"title": d.display_title()})));
        return Ok(json!({"closed": false, "dirty": true}));
    }
    let i = s.active_index();
    s.close_document(i);
    Ok(json!({"closed": true}))
}

/// `file.export`: the workbook as PDF (as Print lays it out), one sheet as CSV or a web page, or
/// the workbook as an Excel workbook or a template, answered as base64 (`data`) without writing a
/// file or changing the workbook. `sheet` names one sheet and `pages` sheets by position (`1-3,5`); without them the
/// active sheet. A picture (`png`) is the editor's renderer's, in the kit's binding.
fn export_file(s: &mut Session, p: &Json) -> Result<Json> {
    let format =
        str_param(p, "format").ok_or_else(|| bad("file.export", "missing `format` (pdf, csv or html, or png, xlsx, xltx)"))?.to_ascii_lowercase();
    // A parameter that does not apply to the format is refused, not ignored (KitCommon CM-F3).
    let applies: &[&str] = match format.as_str() {
        "pdf" => &["sheet", "pages", "cells", "fitToPage"],
        "csv" => &["sheet", "pages", "bom"],
        "html" => &["sheet", "pages"],
        "png" => &["sheet", "pages", "cells", "scale"],
        _ => &[],
    };
    for key in ["sheet", "pages", "cells", "scale", "fitToPage", "bom"] {
        if p.get(key).is_some() && !applies.contains(&key) {
            return Err(bad("file.export", format!("`{key}` does not apply to {format}")));
        }
    }
    let (bytes, mime, pages) = match format.as_str() {
        "pdf" => {
            // The one sheet `sheet` names is its page of the workbook.
            let mut one = p.clone();
            if let Some(index) = named_sheet(&s.doc()?.wb, p)? {
                one["pages"] = json!((index + 1).to_string());
            }
            let (bytes, pages) = super::print::build_pdf(s, &one, "file.export")?;
            (bytes, "application/pdf", Some(pages))
        }
        "csv" | "html" => {
            let d = s.doc()?;
            let mut wb = (*d.wb).clone();
            wb.active_sheet = one_sheet(&wb, p)?;
            let mime = if format == "csv" { "text/csv" } else { "text/html" };
            let bytes = with_bom(crate::io::save_bytes(&wb, &format!("x.{format}"))?, format == "csv" && bool_param(p, "bom") == Some(true));
            (bytes, mime, None)
        }
        // The whole workbook as an Excel workbook, or as an Excel template (`.xltx`).
        "xlsx" => (copy_bytes(s.doc()?, "x.xlsx")?, XLSX_MIME, None),
        "xltx" => (copy_bytes(s.doc()?, "x.xltx")?, "application/vnd.openxmlformats-officedocument.spreadsheetml.template", None),
        other => return Err(bad("file.export", format!("`format` must be pdf, csv or html (or png, xlsx, xltx), not `{other}`"))),
    };
    let mut out = json!({"format": format, "extension": format, "mime": mime, "bytes": bytes.len(), "data": crate::io::base64_encode(&bytes)});
    if let Some(pages) = pages {
        out["pages"] = json!(pages);
    }
    Ok(out)
}

/// The sheet `file.export`'s `sheet` names, by its name (the kit's binding gives it for the id a
/// call writes). `sheet` and `pages` both choose sheets: together they are refused.
fn named_sheet(wb: &kition_sheet_model::Workbook, p: &Json) -> Result<Option<usize>> {
    let Some(name) = given_text("file.export", p, "sheet")?.flatten() else { return Ok(None) };
    if p.get("pages").is_some_and(|pages| !pages.is_null()) {
        return Err(bad("file.export", "`sheet` and `pages` both choose what to export: give one of them"));
    }
    wb.sheet_index(name).map(Some).ok_or_else(|| bad("file.export", format!("the workbook has no sheet named `{name}`")))
}

/// The one sheet a single-sheet format writes: the one `sheet` names, the one `pages` names (`2`),
/// else the active sheet.
pub fn one_sheet(wb: &kition_sheet_model::Workbook, p: &Json) -> Result<usize> {
    if let Some(index) = named_sheet(wb, p)? {
        return Ok(index);
    }
    let Some(pages) = str_param(p, "pages").map(str::trim).filter(|text| !text.is_empty()) else { return Ok(wb.active_sheet) };
    match super::print::sheet_pages(wb, pages).map_err(|msg| bad("file.export", msg))?.as_slice() {
        [one] => Ok(*one),
        _ => Err(bad("file.export", format!("this format holds one sheet: `pages` names one, not `{pages}`"))),
    }
}

/// CSV bytes with a UTF-8 byte-order mark in front when `bom` (what spreadsheet apps on Windows
/// need to read UTF-8 rather than the system's code page).
fn with_bom(bytes: Vec<u8>, bom: bool) -> Vec<u8> {
    if !bom || bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return bytes;
    }
    let mut out = Vec::with_capacity(bytes.len() + 3);
    out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    out.extend_from_slice(&bytes);
    out
}

/// The metadata a person may change, by key, as `file.properties` names them.
const METADATA: [&str; 6] = ["title", "subject", "author", "company", "keywords", "description"];

/// `file.properties`: the workbook's facts (sheets, cells with data, formulas, when it was made
/// and changed) and its metadata; with `set` (an object of changed metadata) it changes them.
fn properties(s: &mut Session, p: &Json) -> Result<Json> {
    if let Some(set) = p.get("set") {
        let set = set.as_object().ok_or_else(|| bad("file.properties", "`set` is an object of metadata such as {\"title\": \"Budget\"}"))?;
        for (key, value) in set {
            if !METADATA.contains(&key.as_str()) {
                return Err(bad("file.properties", format!("`set` takes {}, not `{key}`", METADATA.join(", "))));
            }
            if !value.is_string() {
                return Err(bad("file.properties", format!("`set.{key}` is text")));
            }
        }
        edit(s, |cx| {
            let pr = &mut cx.wb.props;
            for (k, slot) in [
                ("title", &mut pr.title),
                ("subject", &mut pr.subject),
                ("author", &mut pr.author),
                ("company", &mut pr.company),
                ("keywords", &mut pr.keywords),
                ("description", &mut pr.description),
            ] {
                if let Some(v) = set.get(k).and_then(Json::as_str) {
                    *slot = v.to_string();
                }
            }
            Ok(())
        })?;
    }
    let d = s.doc()?;
    let wb = &d.wb;
    let (mut cells, mut formulas) = (0usize, 0usize);
    for sheet in &wb.sheets {
        for (_, cell) in sheet.cells.iter() {
            cells += usize::from(!cell.value.is_empty() || cell.formula.is_some());
            formulas += usize::from(cell.formula.is_some());
        }
    }
    let pr = &wb.props;
    let mut facts = vec![
        json!({"key": "sheets", "label": "Sheets", "value": wb.sheets.len().to_string()}),
        json!({"key": "cells", "label": "Cells with data", "value": cells.to_string()}),
        json!({"key": "formulas", "label": "Formulas", "value": formulas.to_string()}),
    ];
    if !pr.created.is_empty() {
        facts.push(json!({"key": "created", "label": "Created", "value": pr.created}));
    }
    if !pr.modified.is_empty() {
        facts.push(json!({"key": "modified", "label": "Modified", "value": pr.modified}));
    }
    if !pr.last_modified_by.is_empty() {
        facts.push(json!({"key": "lastModifiedBy", "label": "Last modified by", "value": pr.last_modified_by}));
    }
    let metadata = json!({
        "title": pr.title, "subject": pr.subject, "author": pr.author,
        "company": pr.company, "keywords": pr.keywords, "description": pr.description,
    });
    Ok(json!({"facts": facts, "metadata": metadata}))
}

fn activate_window(s: &mut Session, p: &Json) -> Result<Json> {
    let i = u32_param(p, "index").ok_or_else(|| bad("window.activate", "missing `index`"))? as usize;
    if i >= s.documents().len() {
        return Err(bad("window.activate", "no such window"));
    }
    s.set_active(i);
    ok()
}
