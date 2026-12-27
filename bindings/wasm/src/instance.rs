//! A new workbook from a given one (`KitTemplates 1.0`, engine rule E23): the engine's two pure
//! functions the SDK runs in a page and headless, `fork_file` (TI1) and `instantiate_format` (TF2).
//!
//! - A `.ksheet` embeds the workbook's KDM state: its fork is a copy under a new internal id with no
//!   history, and a new workbook made from it leaves the state's comment threads out unless they are
//!   kept (the SDK's `session::fork_embedded` and `session::instantiate_embedded`).
//! - An Excel package (`.xlsx`, `.xlsm`, and the template formats `.xltx` and `.xltm`, which are
//!   written as `.xlsx`) carries no Kition id, so its fork is its bytes. A new workbook made from
//!   it is the workbook written again: the main part's content type is the workbook's (the
//!   package's `[Content_Types].xml` with it), the creation and modification times are `now`, the
//!   revision number starts again, the author and the title are the ones given (TI5), and its
//!   comments, notes and threaded comments with their people, are left out unless they are kept. A
//!   `.xltm`'s VBA project cannot go into an `.xlsx`: it is reported as `macros_dropped` (TF3).
//! - Every other file (`.csv`, and the formats the kit only reads) comes back as it is, since the
//!   kit cannot write it; one that holds comments (an `.xls` or `.xlt` with notes) is refused as
//!   `template_unsupported` unless its comments are kept, so none is carried silently (TI5).

use kition_kit::template::{InstantiateFormatParams, InstantiatedFormat, Lossy, TemplateError, TemplateProperties};

use crate::kdm_model;

/// The Excel packages a new workbook is written again from.
const EXCEL: [&str; 4] = ["xlsx", "xlsm", "xltx", "xltm"];

/// The file `bytes` (manifest format `format`) as a new workbook (TI1).
pub(crate) fn fork_file(bytes: &[u8], format: &str) -> Result<Vec<u8>, String> {
    if format != "ksheet" {
        return Ok(bytes.to_vec());
    }
    kition_kit::session::fork_embedded(
        bytes,
        <kdm_model::SheetModel as kition_kit::session::KitModel>::schema(),
        crate::embedded_kdm_state,
        crate::replace_kdm_state,
    )
}

/// The file `bytes` (manifest format `format`) as the new workbook `params` asks for (TF2).
pub(crate) fn instantiate_format(bytes: &[u8], format: &str, params: &InstantiateFormatParams) -> Result<InstantiatedFormat, TemplateError> {
    if format == "ksheet" {
        return kition_kit::session::instantiate_embedded(
            bytes,
            format,
            params,
            <kdm_model::SheetModel as kition_kit::session::KitModel>::schema(),
            crate::embedded_kdm_state,
            crate::replace_kdm_state,
        );
    }
    let written = params.instantiates_as.as_deref().unwrap_or(format);
    if !EXCEL.contains(&format) {
        if written != format {
            return Err(TemplateError::unsupported(format!("a .{format} file is not written as .{written}")));
        }
        // The kit only reads these formats: a file it cannot write keeps whatever it holds, so one
        // whose comments are to be left out is refused rather than given back with them (TI5).
        if params.comments.is_drop() && holds_comments(bytes, format)? {
            return Err(TemplateError::unsupported(format!(
                "this .{format} file holds comments, and the kit cannot write a .{format} file without them; keep them (comments: \"keep\") or save the template as .xlsx"
            )));
        }
        return Ok(InstantiatedFormat::unchanged(bytes, format));
    }
    if !matches!(written, "xlsx" | "xlsm") {
        return Err(TemplateError::unsupported(format!("a new workbook is written as .xlsx or .xlsm, not .{written}")));
    }
    let read = kition_sheet_engine::DocState::of_file(&format!("template.{format}"), bytes, String::new())
        .map_err(|error| TemplateError::invalid(error.to_string()))?;
    let mut wb = (*read.wb).clone();
    let mut lossy = Vec::new();
    if written == "xlsx" && wb.kept.has_macros() {
        lossy.push(Lossy {
            code: "macros_dropped".into(),
            detail: "The workbook's macros (its VBA project) are left out: an .xlsx workbook cannot hold them.".into(),
        });
    }
    // TI4: nothing of the template's past.
    wb.props.created = params.now.clone();
    wb.props.modified = params.now.clone();
    wb.props.revision = 0;
    wb.props.last_modified_by.clear();
    // TI5: the author and the title, where the core properties hold them.
    let mut properties = TemplateProperties::default();
    if let Some(author) = &params.properties.author {
        wb.props.author = author.clone();
        properties.author = Some(author.clone());
    }
    if let Some(title) = &params.properties.title {
        wb.props.title = title.clone();
        properties.title = Some(title.clone());
    }
    if params.comments.is_drop() {
        for sheet in &mut wb.sheets {
            if !sheet.comments.is_empty() {
                std::sync::Arc::make_mut(sheet).comments.clear();
            }
        }
        wb.lost_threads.clear();
        wb.persons.clear();
    }
    // What the new workbook does not change is as the template has it.
    let bytes = read.opened.new_from(&wb, &format!("instance.{written}")).map_err(|error| TemplateError::invalid(error.to_string()))?;
    let saved = crate::check::Saved::written(&read.read, &bytes, Vec::new());
    let said = saved.lost().map(|lost| format!("Not kept from the template: {lost}."));
    let said = said.chain(saved.unknown().map(|unknown| format!("May not be kept from the template: {unknown}.")));
    lossy.extend(said.map(|detail| Lossy { code: "content_not_kept".into(), detail }));
    Ok(InstantiatedFormat { bytes, format: written.to_owned(), lossy, properties })
}

/// Whether the file `bytes` (manifest format `format`, one the kit only reads) holds comments.
fn holds_comments(bytes: &[u8], format: &str) -> Result<bool, TemplateError> {
    let name = format!("template.{format}");
    if !kition_sheet_engine::io::reads_comments(&name, bytes) {
        return Ok(false);
    }
    let (wb, _warnings) = kition_sheet_engine::io::open_bytes(&name, bytes).map_err(|error| TemplateError::invalid(error.to_string()))?;
    Ok(wb.sheets.iter().any(|sheet| !sheet.comments.is_empty()))
}
