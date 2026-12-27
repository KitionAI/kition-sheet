//! Kition's optional identity part carries no workbook content or KDM state history: the object ids
//! of the sheets, their rows, columns, cells and drawings, and of the defined names, so a workbook
//! saved and opened again keeps them. Each sheet's ids are written with a fingerprint of the
//! worksheet part they were written beside, and the names' with one of the workbook part: when
//! another program changed a part (a row inserted moves every row after it), its fingerprint no
//! longer matches and its ids are dropped, so no id names the wrong row, cell or name.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use kition_sheet_core::{MAX_COLS, MAX_ROW_IDS};
use kition_sheet_model::{CellIdentity, SheetIdentities, Workbook};
use serde::{Deserialize, Serialize};

use crate::{
    IoError,
    names::Role,
    pivot::keeps_pivot,
    read::Ctx,
    sheet_write::writes_table,
    write::{Out, Rels},
    xml::El,
};

pub(crate) const PART: &str = "xl/kition/identities.json";
const REL: &str = "https://kition.ai/sheet/identities";
/// The most a part of ids is read with, and written: the ids of some 100,000 cells.
const MOST: usize = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct FileIdentities {
    /// The fingerprint of the workbook part the names' ids were written beside.
    #[serde(default)]
    workbook: String,
    sheets: BTreeMap<u32, FileSheet>,
    names: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct FileSheet {
    /// The fingerprint of the worksheet part the sheet's ids were written beside.
    #[serde(default)]
    fingerprint: String,
    ids: SheetIdentities,
}

/// A part's fingerprint: its length and a 64-bit FNV-1a hash of its bytes (it tells a part
/// another program rewrote, not one made to collide).
fn fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}-{}", bytes.len())
}

/// The part of `file`, no larger than it is read with: a workbook with more cells keeps the ids of its
/// sheets, rows and columns, and not the cells'; one with too many of these too, those of its tables
/// and drawings, and its sheets get others: the ids that rows and columns have by the sheet's and their
/// place are those of others by now. `None` where even they are too many.
fn part_of(file: &mut FileIdentities) -> Result<Option<Vec<u8>>, IoError> {
    let text = |file: &FileIdentities| serde_json::to_vec(file).map_err(|e| IoError::Format(e.to_string()));
    let less: [fn(&mut FileSheet); 2] = [
        |sheet| sheet.ids.cells.clear(),
        |sheet| {
            sheet.ids.axes = Default::default();
            sheet.ids.tombstones = Default::default();
            sheet.ids.object = format!("sheet:{}", fingerprint(format!("{} {}", sheet.ids.object, sheet.fingerprint).as_bytes()));
        },
    ];
    let mut bytes = text(file)?;
    for less in less {
        if bytes.len() > MOST {
            file.sheets.values_mut().for_each(less);
            bytes = text(file)?;
        }
    }
    Ok((bytes.len() <= MOST).then_some(bytes))
}

/// Writes the identity part. `sheet_parts` are the worksheet parts written for `wb`'s sheets, in
/// order, and `workbook_part` the workbook part.
pub(crate) fn write(wb: &Workbook, out: &mut Out, rels: &mut Rels, sheet_parts: &[String], workbook_part: &[u8]) -> Result<(), IoError> {
    let mut sheets = BTreeMap::new();
    for (index, (sheet, part)) in wb.sheets.iter().zip(sheet_parts).enumerate() {
        if sheet.identities.object.is_empty() {
            continue;
        }
        let Some(bytes) = out.part_bytes(part) else { continue };
        let mut ids = sheet.identities.clone();
        // Of the tables and pivot tables in this file, one id each: not of one that was there when
        // the ids were taken, nor of one written as plain cells.
        if !ids.tables.is_empty() {
            ids.tables = sheet.tables.iter().filter(|table| writes_table(table)).map(|table| table.id).collect();
        }
        if !ids.pivots.is_empty() {
            ids.pivots = sheet.pivots.iter().filter(|pivot| keeps_pivot(wb, index, pivot)).map(|pivot| pivot.id).collect();
        }
        sheets.insert(sheet.sheet_id, FileSheet { fingerprint: fingerprint(bytes), ids });
    }
    if !sheets.is_empty() {
        let mut file = FileIdentities { workbook: fingerprint(workbook_part), sheets, names: wb.identities.names.clone() };
        let Some(bytes) = part_of(&mut file)? else { return Ok(()) };
        rels.add_uri(REL, "kition/identities.json");
        out.part(PART, Some("application/vnd.kition.sheet.identities+json"), bytes);
        out.is(PART, Role::Identities);
    }
    Ok(())
}

/// The names a workbook part defines, in its order: each in lower case and with the sheet it holds
/// in. Not those a reader has as something else ([`crate::read`]).
fn defined(part: &[u8]) -> Option<Vec<(String, Option<u32>)>> {
    let root = crate::xml::parse(part).ok()?;
    let all = root.child("definedNames").map(|list| list.kids("definedName").collect::<Vec<_>>()).unwrap_or_default();
    let other = |name: &str, text: &str| match name {
        "_xlnm._filterdatabase" => true,
        "_xlnm.print_area" | "_xlnm.print_titles" => crate::read::printed_by_formula(&crate::fmla::from_file(text.trim())).is_none(),
        _ => name.starts_with("_xlchart."),
    };
    let named = |name: &El| {
        let called = name.attr("name")?.to_ascii_lowercase();
        (!other(&called, &name.text)).then(|| (called, name.attr_u32("localSheetId")))
    };
    Some(all.into_iter().filter_map(named).collect())
}

/// `ids`, those of the first names in the workbook part `written`, in the order the part `there` has
/// these names in. `None` where the one has others than the other.
fn in_order(ids: &[String], written: &[u8], there: &[u8]) -> Option<Vec<String>> {
    let (written, there) = (defined(written)?, defined(there)?);
    let by: HashMap<_, _> = written.iter().zip(ids).collect();
    let all: HashSet<_> = written.iter().collect();
    if !there.iter().all(|name| all.contains(name)) {
        return None;
    }
    let out: Vec<String> = there.iter().filter_map(|name| by.get(name).map(|id| (*id).clone())).collect();
    (out.len() == ids.len()).then_some(out)
}

/// The identity part `bytes` with the fingerprints of the parts as they went into the file: `part`
/// gives them, a sheet's by its id, the workbook's for `None`. The part was written beside the
/// workbook part `workbook`, whose names may stand in another order in the file.
pub(crate) fn beside<'a>(bytes: &[u8], workbook: &[u8], part: impl Fn(Option<u32>) -> Option<&'a [u8]>) -> Option<Vec<u8>> {
    let mut file = serde_json::from_slice::<FileIdentities>(bytes).ok()?;
    let there = part(None).unwrap_or_default();
    if there != workbook {
        file.names = in_order(&file.names, workbook, there).unwrap_or_default();
    }
    file.workbook = part(None).map(fingerprint).unwrap_or_default();
    for (id, sheet) in &mut file.sheets {
        sheet.fingerprint = part(Some(*id)).map(fingerprint).unwrap_or_default();
    }
    part_of(&mut file).ok().flatten()
}

/// Whether `ids` can be ids, each of one object: `seen` are those met before.
fn told_apart<'a>(ids: impl Iterator<Item = &'a String>, seen: &mut HashSet<String>) -> bool {
    let id = |id: &str| !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'-'));
    let mut all = true;
    ids.for_each(|one| all &= id(one) && seen.insert(one.clone()));
    all
}

/// `ids` as the ids of a sheet can be: of no more rows and columns than it has. A file had one more
/// where a column was inserted in a sheet with every column in use.
fn of_a_sheet(mut ids: SheetIdentities) -> SheetIdentities {
    for ((axis, gone), most) in ids.axes.iter_mut().zip(&mut ids.tombstones).zip([MAX_ROW_IDS as usize, MAX_COLS as usize]) {
        if axis.len() > most {
            axis.truncate(most);
            // Those before the last line that is left: the place of each is among all, with those gone.
            *gone = std::mem::take(gone).into_iter().enumerate().filter(|(before, (at, _))| at - before <= most).map(|(_, gone)| gone).collect();
        }
    }
    ids.cells.retain(|address, _| kition_sheet_core::CellRef::parse(address).is_some());
    ids
}

/// The numbers of tables, or of pivot tables, of which no two are one.
struct Numbers {
    seen: HashSet<u32>,
    /// Others that none of them may be.
    others: HashSet<u32>,
    /// The one after all there are, while there is one.
    next: Option<u32>,
}

impl Numbers {
    fn new(seen: HashSet<u32>, others: HashSet<u32>, most: u32) -> Self {
        Numbers { seen, others, next: most.checked_add(1) }
    }

    /// Numbers those that have none (0), and where the part `told` no number of them, those that have
    /// one of another's.
    fn give<'a>(&mut self, all: impl Iterator<Item = &'a mut u32>, told: bool) {
        for id in all {
            if *id == 0 || (!told && !self.seen.insert(*id)) {
                let first = || (1..=u32::MAX).find(|id| !self.seen.contains(id) && !self.others.contains(id));
                *id = self.next.or_else(first).unwrap_or_default();
                self.seen.insert(*id);
                self.next = self.next.and_then(|next| next.checked_add(1));
            }
        }
    }
}

/// Reads the identity part into `wb`: the ids of each sheet whose worksheet part (`sheet_parts`,
/// parallel to `wb.sheets`) still has the fingerprint they were written with, and the names' ids
/// while the workbook part (`workbook_part`) does. Ids another program's change made stale are
/// dropped (the objects get new ones), and so are those that cannot be ids of the workbook. They are
/// no content: whatever the part holds, the workbook opens.
pub(crate) fn read(wb: &mut Workbook, cx: &mut Ctx<'_>, sheet_parts: &[Option<String>], workbook_part: &str) {
    let pkg = &mut cx.pkg;
    if pkg.has(PART) {
        cx.names.set(Role::Identities, PART);
    }
    let Ok(Some(bytes)) = pkg.read_limited(PART, MOST as u64) else { return };
    let Ok(mut file) = serde_json::from_slice::<FileIdentities>(&bytes) else { return };
    let mut unchanged = |part: &str, written: &str| matches!(pkg.read(part), Ok(Some(bytes)) if fingerprint(&bytes) == written);
    let mut seen = HashSet::new();
    if unchanged(workbook_part, &file.workbook) && told_apart(file.names.iter(), &mut seen) {
        wb.identities.names = file.names;
    }
    let (mut table_ids, mut pivot_ids) = (HashSet::from([0]), HashSet::from([0]));
    for (sheet, part) in wb.sheets.iter_mut().zip(sheet_parts) {
        let (Some(part), Some(entry)) = (part, file.sheets.remove(&sheet.sheet_id)) else { continue };
        if !unchanged(part, &entry.fingerprint) {
            continue;
        }
        let mut ids = of_a_sheet(entry.ids);
        let [rows, cols] = &ids.axes;
        let gone = ids.tombstones.iter().flat_map(BTreeMap::values);
        let objects = [&ids.object].into_iter().chain(rows).chain(cols).chain(gone);
        let said = |cell: &CellIdentity| cell.by.as_ref().is_none_or(|by| by.len() <= 128) && cell.key.as_ref().is_none_or(|key| key.len() <= 512);
        if !told_apart(objects.chain(ids.cells.values().map(|cell| &cell.object)).chain(ids.drawings.values()), &mut seen)
            || !ids.cells.values().all(said)
        {
            continue;
        }
        let sheet = Arc::make_mut(sheet);
        for (stored, count, seen) in [(&mut ids.tables, sheet.tables.len(), &mut table_ids), (&mut ids.pivots, sheet.pivots.len(), &mut pivot_ids)] {
            // Not as many as the sheet has of them.
            if stored.len() != count {
                stored.clear();
            }
            // One that names two is the first's.
            stored.iter_mut().filter(|id| !seen.insert(**id)).for_each(|id| *id = 0);
        }
        for (table, id) in sheet.tables.iter_mut().zip(&ids.tables) {
            table.id = *id;
        }
        for (pivot, id) in sheet.pivots.iter_mut().zip(&ids.pivots) {
            pivot.id = *id;
        }
        sheet.identities = ids;
    }
    // Those without an id from here have a number of the file's, which one of the others may have now.
    let most = wb.sheets.iter().flat_map(|sheet| &sheet.pivots).map(|pivot| pivot.id).max().unwrap_or(0);
    let mut pivots = Numbers::new(pivot_ids, HashSet::new(), most);
    let objects: HashSet<u32> = wb.object_ids().collect();
    let most = objects.iter().copied().max().unwrap_or(0);
    let mut tables = Numbers::new(table_ids, objects, most);
    for sheet in wb.sheets.iter_mut().filter(|sheet| !sheet.tables.is_empty() || !sheet.pivots.is_empty()) {
        let sheet = Arc::make_mut(sheet);
        let ids = &mut sheet.identities;
        tables.give(sheet.tables.iter_mut().map(|table| &mut table.id), !ids.tables.is_empty());
        pivots.give(sheet.pivots.iter_mut().map(|pivot| &mut pivot.id), !ids.pivots.is_empty());
        for (stored, table) in ids.tables.iter_mut().zip(&sheet.tables) {
            *stored = table.id;
        }
        for (stored, pivot) in ids.pivots.iter_mut().zip(&sheet.pivots) {
            *stored = pivot.id;
        }
    }
}
