//! Review tab: protection, spelling (basic), workbook statistics.

use kition_sheet_model::{SheetProtection, is_password_of, password_hash};
use serde_json::{Value as Json, json};

use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "sheet.protect",
            "Protect Sheet…",
            ["Review", "Protect"],
            None,
            "{password?, formatCells?, formatColumns?, formatRows?, insertRows?, insertColumns?, deleteRows?, deleteColumns?, sort?, autoFilter?}",
            has_doc,
            protect_sheet
        ),
        cmd!("sheet.unprotect", "Unprotect Sheet", ["Review", "Protect"], None, "{password?}", has_doc, unprotect_sheet),
        cmd!("workbook.protect", "Protect Workbook", ["Review", "Protect"], None, "{protectedStructure?: bool}", has_doc, protect_workbook),
        cmd!(query "workbook.statistics", "Workbook Statistics", ["Review", "Proofing"], None, "{}", has_doc, stats),
        cmd!(query "accessibility.check", "Check Accessibility", ["Review", "Accessibility"], None, "{} → issues", has_doc, accessibility),
    ]
}

fn protect_sheet(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let b = |k: &str| bool_param(p, k).unwrap_or(false);
    let prot = SheetProtection {
        password_hash: str_param(p, "password").filter(|x| !x.is_empty()).map(password_hash),
        select_locked: true,
        select_unlocked: true,
        format_cells: b("formatCells"),
        format_columns: b("formatColumns"),
        format_rows: b("formatRows"),
        insert_columns: b("insertColumns"),
        insert_rows: b("insertRows"),
        delete_columns: b("deleteColumns"),
        delete_rows: b("deleteRows"),
        sort: b("sort"),
        autofilter: b("autoFilter"),
    };
    edit(s, |cx| {
        cx.sheet_mut(sheet)?.protection = Some(prot.clone());
        Ok(Json::Null)
    })
}

fn unprotect_sheet(s: &mut Session, p: &Json) -> Result<Json> {
    let sheet = target_sheet(s, p)?;
    let d = s.doc()?;
    let sh = d.wb.sheet(sheet);
    let hash = sh.and_then(|sh| sh.protection.as_ref()).and_then(|pr| pr.password_hash);
    // One a file holds salted cannot be checked here.
    let checked = hash.filter(|h| sh.and_then(|sh| sh.kept.password()) != Some(*h));
    if let Some(h) = checked
        && !str_param(p, "password").is_some_and(|given| is_password_of(h, given))
    {
        return Err(EngineError::Other("The password you supplied is not correct.".into()));
    }
    edit(s, |cx| {
        cx.sheet_mut(sheet)?.protection = None;
        Ok(Json::Null)
    })
}

fn protect_workbook(s: &mut Session, p: &Json) -> Result<Json> {
    let cur = s.doc()?.wb.protected_structure;
    let on = bool_param(p, "protectedStructure").unwrap_or(!cur);
    edit(s, |cx| {
        cx.wb.protected_structure = on;
        if !on {
            cx.wb.kept.unprotect();
        }
        Ok(json!({"protectedStructure": on}))
    })
}

fn stats(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc()?;
    let sh = d.wb.active().ok_or(EngineError::NoDocument)?;
    let formulas = sh.cells.iter().filter(|(_, c)| c.formula.is_some()).count();
    let held = |sheet: &Sheet| sheet.cells.iter().filter(|(_, c)| !c.value.is_empty()).count();
    Ok(json!({
        "sheet": {"name": sh.name, "endOfSheet": sh.used_range().map(|r| r.end.a1()), "cellsWithData": held(sh), "tables": sh.tables.len(), "formulas": formulas, "charts": sh.charts.len(), "commentCount": sh.comments.len()},
        "workbook": {"sheets": d.wb.sheets.len(), "cellsWithData": d.wb.sheets.iter().map(|s| held(s)).sum::<usize>(), "tables": d.wb.sheets.iter().map(|s| s.tables.len()).sum::<usize>(), "charts": d.wb.sheets.iter().map(|s| s.charts.len()).sum::<usize>(), "names": d.wb.names.len()}
    }))
}

fn accessibility(s: &mut Session, _: &Json) -> Result<Json> {
    let d = s.doc()?;
    let mut issues = Vec::new();
    for sh in &d.wb.sheets {
        for im in &sh.images {
            if im.alt.is_empty() {
                issues.push(json!({"sheet": sh.name, "issue": "Missing alternative text", "object": format!("Picture {}", im.id)}));
            }
        }
        if !sh.merges.is_empty() {
            issues.push(json!({"sheet": sh.name, "issue": "Merged cells", "count": sh.merges.len()}));
        }
        // The name a new sheet is given: `Sheet3`, not `Sheet metal`.
        if sh.name.strip_prefix("Sheet").is_some_and(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())) {
            issues.push(json!({"sheet": sh.name, "issue": "Default sheet name"}));
        }
    }
    Ok(Json::Array(issues))
}
