//! The identity part (`xl/kition/identities.json`) keeps a sheet's object ids only while its
//! worksheet part is the one they were saved beside, and the defined names' ids only while the
//! workbook part is (schema freeze, 2026-11-22): another program that changed a sheet under the
//! ids (a row inserted moves every row after it) makes Kition drop them rather than name the
//! wrong rows, cells or names.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::sync::Arc;

use kition_sheet_model::{CellIdentity, DefinedName, Sheet, SheetIdentities, Workbook};

use crate::{read_xlsx, write_xlsx};

fn identities(object: &str) -> SheetIdentities {
    SheetIdentities {
        object: object.into(),
        axes: [vec![format!("{object}-r0"), format!("{object}-r1")], vec![format!("{object}-c0")]],
        tombstones: [BTreeMap::from([(4, format!("{object}-gone"))]), Default::default()],
        ..Default::default()
    }
}

fn book() -> Workbook {
    let mut wb = Workbook::new();
    wb.sheets.push(Arc::new(Sheet::new("Second")));
    for (k, object) in ["sheet-a", "sheet-b"].into_iter().enumerate() {
        let sheet = wb.sheet_mut(k).unwrap();
        sheet.identities = identities(object);
        sheet.set_cell(kition_sheet_core::CellRef::new(0, 0), kition_sheet_model::Cell::value(kition_sheet_core::Value::Number(1.0)));
    }
    wb.number_sheets();
    wb.names = vec![DefinedName { name: "Total".into(), scope: None, formula: "Sheet1!$A$1".into(), comment: String::new(), hidden: false }];
    wb.identities.names = vec!["name-total".into()];
    wb
}

/// `bytes` with the part `name` passed through `change`, every other part as it was.
fn rewritten(bytes: &[u8], name: &str, change: impl Fn(String) -> String) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for k in 0..archive.len() {
        let mut file = archive.by_index(k).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        let part = file.name().to_owned();
        if part == name {
            data = change(String::from_utf8(data).unwrap()).into_bytes();
        }
        out.start_file(part, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn identities_survive_a_save_and_reopen() {
    let bytes = write_xlsx(&book()).unwrap();
    let (wb, _) = read_xlsx(&bytes).unwrap();
    assert_eq!(wb.sheets[0].identities, identities("sheet-a"));
    assert_eq!(wb.sheets[1].identities, identities("sheet-b"));
    assert_eq!(wb.identities.names, vec!["name-total".to_owned()]);
}

#[test]
fn a_sheet_another_program_changed_loses_its_identities_and_the_others_keep_theirs() {
    let bytes = write_xlsx(&book()).unwrap();
    // Another program inserts a row above the first sheet's data: its rows are not the ones the
    // ids were saved for.
    let changed =
        rewritten(&bytes, "xl/worksheets/sheet1.xml", |xml| xml.replace("<c r=\"A1\"", "<c r=\"A2\"").replace("<row r=\"1\"", "<row r=\"2\""));
    assert_ne!(changed, bytes);
    let (wb, _) = read_xlsx(&changed).unwrap();
    assert_eq!(wb.sheets[0].identities, SheetIdentities::default(), "the changed sheet's ids are dropped");
    assert_eq!(wb.sheets[1].identities, identities("sheet-b"), "the unchanged sheet keeps its ids");
    assert_eq!(wb.identities.names, vec!["name-total".to_owned()], "the workbook part is unchanged");
}

#[test]
fn names_another_program_changed_lose_their_identities() {
    let bytes = write_xlsx(&book()).unwrap();
    let changed = rewritten(&bytes, "xl/workbook.xml", |xml| {
        xml.replace("<definedName name=\"Total\"", "<definedName name=\"Added\">Sheet1!$A$1</definedName><definedName name=\"Total\"")
    });
    let (wb, _) = read_xlsx(&changed).unwrap();
    assert!(wb.identities.names.is_empty(), "a name added before the others: their ids are dropped");
    assert_eq!(wb.sheets[0].identities, identities("sheet-a"));
}

/// Ids of tables the sheet does not have name nothing: the workbook opens without them, and with the
/// rest. A build before 2026-12-26 wrote them for a table that had become cells.
#[test]
fn ids_of_other_tables_than_the_sheets_are_dropped() {
    let stale = |json: String| {
        let mut file: serde_json::Value = serde_json::from_str(&json).unwrap();
        for sheet in file["sheets"].as_object_mut().unwrap().values_mut() {
            sheet["ids"]["tables"] = serde_json::json!([5]);
            sheet["ids"]["pivots"] = serde_json::json!([6, 7]);
        }
        file.to_string()
    };
    let (wb, _) = read_xlsx(&rewritten(&write_xlsx(&book()).unwrap(), "xl/kition/identities.json", stale)).unwrap();
    assert_eq!(wb.sheets[0].identities, identities("sheet-a"));
    assert_eq!(wb.sheets[1].identities, identities("sheet-b"));
}

#[test]
fn a_sheet_has_ids_of_no_more_columns_than_it_can_have() {
    let columns = |count: usize| (0..count).map(|k| format!("sheet-a-c{k}")).collect::<Vec<_>>();
    let gone = |at: &[usize]| at.iter().map(|at| (*at, format!("sheet-a-gone{at}"))).collect::<BTreeMap<_, _>>();
    let cell = |object: &str| CellIdentity { object: object.into(), ..Default::default() };
    let mut wb = book();
    // A column was inserted where every column was in use: the last one was pushed out. One before
    // them all was deleted, one after the last of the sheet and one past that.
    let ids = &mut wb.sheet_mut(0).unwrap().identities;
    ids.axes[1] = columns(16_385);
    ids.tombstones[1] = gone(&[0, 16_385, 16_387]);
    ids.cells = [("XFD1".to_owned(), cell("last")), ("XFE1".to_owned(), cell("out"))].into();
    let (read, _) = read_xlsx(&write_xlsx(&wb).unwrap()).unwrap();
    let ids = &read.sheets[0].identities;
    assert_eq!(ids.axes[1], columns(16_384));
    assert_eq!(ids.tombstones[1], gone(&[0, 16_385]));
    assert_eq!(ids.cells, BTreeMap::from([("XFD1".to_owned(), cell("last"))]));
    assert_eq!((ids.axes[0].clone(), &ids.tombstones[0]), (identities("sheet-a").axes[0].clone(), &identities("sheet-a").tombstones[0]));
    assert_eq!(read.sheets[1].identities, identities("sheet-b"));
}

#[test]
fn ids_that_cannot_be_of_a_sheet_are_dropped_and_the_workbook_opens() {
    let mut wb = book();
    // An id for a pivot table where there is none, and one row's id for two.
    wb.sheet_mut(1).unwrap().identities.pivots = vec![7];
    let (read, _) = read_xlsx(&write_xlsx(&wb).unwrap()).unwrap();
    assert_eq!(read.sheets[1].identities, identities("sheet-b"));
    wb.sheet_mut(1).unwrap().identities.axes[0][1] = "sheet-a-r0".into();
    let (read, _) = read_xlsx(&write_xlsx(&wb).unwrap()).unwrap();
    assert_eq!(read.sheets[0].identities, identities("sheet-a"));
    assert_eq!(read.sheets[1].identities, SheetIdentities::default());
    // A part that holds no ids at all.
    let changed = rewritten(&write_xlsx(&wb).unwrap(), "xl/kition/identities.json", |_| "{".into());
    let (read, _) = read_xlsx(&changed).unwrap();
    assert_eq!(read.sheets[0].identities, SheetIdentities::default());
    assert_eq!(read.sheets[0].value(kition_sheet_core::CellRef::new(0, 0)), kition_sheet_core::Value::Number(1.0));
}

/// [`book`] with tables of these ids on its two sheets, which the part has too.
fn with_tables(ids: [&[u32]; 2]) -> Workbook {
    let mut wb = book();
    for (k, ids) in ids.into_iter().enumerate() {
        let sheet = wb.sheet_mut(k).unwrap();
        for (column, id) in ["C", "E"].into_iter().zip(ids) {
            sheet.tables.push(kition_sheet_model::Table {
                id: *id,
                name: format!("Table{k}{column}"),
                range: kition_sheet_core::RangeRef::parse(&format!("{column}1:{column}3")).unwrap(),
                header_row: true,
                totals_row: false,
                columns: vec![kition_sheet_model::TableColumn {
                    name: "Item".into(),
                    totals: kition_sheet_model::TotalsFn::None,
                    totals_label: None,
                    formula: None,
                }],
                style: String::new(),
                banded_rows: false,
                banded_cols: false,
                first_col: false,
                last_col: false,
                filter_button: false,
                criteria: Vec::new(),
            });
        }
        sheet.identities.tables = ids.to_vec();
    }
    wb
}

/// The ids of the tables of each sheet; the sheet's own say the same.
fn table_ids(wb: &Workbook) -> Vec<Vec<u32>> {
    let of = |sheet: &Arc<Sheet>| sheet.tables.iter().map(|table| table.id).collect::<Vec<_>>();
    let all: Vec<Vec<u32>> = wb.sheets.iter().map(of).collect();
    assert_eq!(wb.sheets.iter().map(|sheet| sheet.identities.tables.clone()).collect::<Vec<_>>(), all);
    all
}

#[test]
fn two_tables_never_have_one_id() {
    // An id for two is the first's, and all others stay whose they are.
    let cases: [([&[u32]; 2], [Vec<u32>; 2]); 3] =
        [([&[2], &[2]], [vec![2], vec![3]]), ([&[1], &[1, 2]], [vec![1], vec![3, 2]]), ([&[2, u32::MAX], &[2]], [vec![2, u32::MAX], vec![1]])];
    for (written, read) in cases {
        let bytes = write_xlsx(&with_tables(written)).unwrap();
        assert_eq!(table_ids(&read_xlsx(&bytes).unwrap().0), read);
    }
}

#[test]
fn a_workbook_with_more_cells_than_ids_fit_opens_again() {
    let mut wb = book();
    let ids = &mut wb.sheet_mut(0).unwrap().identities;
    let cell = |k: u32| CellIdentity { object: format!("sheet-a-cell{k}"), by: Some("x".repeat(128)), key: None };
    ids.cells = (0..120_000).map(|k| (kition_sheet_core::CellRef::new(k, 0).a1(), cell(k))).collect();
    let bytes = write_xlsx(&wb).unwrap();
    let (read, _) = read_xlsx(&bytes).unwrap();
    // The cells' ids are left out, and the others stay.
    assert_eq!(read.sheets[0].identities, identities("sheet-a"));
    assert_eq!(read.sheets[1].identities, identities("sheet-b"));
    // A file from before, with all of them.
    let larger = rewritten(&bytes, "xl/kition/identities.json", |text| text + &" ".repeat(16 << 20));
    let (read, _) = read_xlsx(&larger).unwrap();
    assert_eq!(read.sheets[0].identities, SheetIdentities::default());
    assert_eq!(read.sheets[0].value(kition_sheet_core::CellRef::new(0, 0)), kition_sheet_core::Value::Number(1.0));
}

#[test]
fn a_workbook_with_more_rows_than_ids_fit_keeps_those_of_its_tables() {
    let mut wb = with_tables([&[2], &[1]]);
    for (k, own) in ["a", "b"].into_iter().enumerate() {
        wb.sheet_mut(k).unwrap().identities.axes[0] = (0..70_000).map(|row| format!("{own}{row:0>127}")).collect();
    }
    let (read, _) = read_xlsx(&write_xlsx(&wb).unwrap()).unwrap();
    assert_eq!(table_ids(&read), [[2], [1]]);
    // Rows and columns get ids by the sheet's: with the one it had, those of others.
    let objects = [0, 1].map(|k| read.sheets[k].identities.object.clone());
    assert!(objects[0] != objects[1] && objects.iter().all(|id| !id.is_empty() && !["sheet-a", "sheet-b"].contains(&id.as_str())), "{objects:?}");
    for (k, (object, table)) in objects.into_iter().zip([2, 1]).enumerate() {
        assert_eq!(read.sheets[k].identities, SheetIdentities { object, tables: vec![table], ..Default::default() });
    }
}
