//! What a sheet keeps of its file without showing it (`SheetKept`, in the sheet's `props`): the ranges
//! people may edit on a protected sheet, scenarios, ignored errors, watched cells, the last sort, the
//! sources of a consolidation. They are the file's markup, but the cells they name are range tokens, as every
//! other position is (see `codec`), and a sheet they name is `⟦its object⟧`. So the rows and columns two people
//! insert or delete at once both move them; written as addresses, one of the two changes was lost.

use kition_sheet_core::RangeRef;
use kition_sheet_model::SheetKept;
use kition_sheet_xlsx::{KeptPlace, map_places};
use serde_json::Value as Json;

use crate::KdmResult;
use crate::codec::{CLOSE, Decode, Encode, OPEN, decode_range, encode_range};
use crate::features::{from_json, to_json};
use crate::lines::Use;

/// The stored form of what sheet `s` keeps.
pub(crate) fn stored<E: Encode + ?Sized>(e: &mut E, s: usize, kept: &SheetKept) -> KdmResult<Json> {
    let mut kept = kept.clone();
    let mut failed = None;
    map_places(&mut kept, &mut |place| {
        if let Err(error) = store(e, s, place) {
            failed.get_or_insert(error);
        }
    });
    failed.map_or_else(|| to_json(&kept), Err)
}

/// A place that names no cells of this workbook (another sheet than it has, no address) stays as it
/// is written.
fn store<E: Encode + ?Sized>(e: &mut E, s: usize, place: &mut KeptPlace) -> KdmResult<()> {
    let Some(on) = place.sheet.as_deref().map_or(Some(s), |name| e.sheet_index(name)) else { return Ok(()) };
    let Some(ranges) = place.cells.split_whitespace().map(RangeRef::parse).collect::<Option<Vec<RangeRef>>>() else { return Ok(()) };
    let tokens = ranges.into_iter().map(|range| encode_range(e, on, range, Use::Ref)).collect::<KdmResult<Vec<String>>>()?;
    place.cells = tokens.join(" ");
    if let (Some(sheet), Some(object)) = (&mut place.sheet, e.sheet_object(on)) {
        *sheet = format!("{OPEN}{object}{CLOSE}");
    }
    Ok(())
}

/// What sheet `s` keeps, from its stored form: at the places its cells have now, without what names
/// only cells that are gone.
pub(crate) fn read<D: Decode + ?Sized>(d: &D, s: usize, stored: &Json) -> SheetKept {
    let mut kept: SheetKept = from_json(stored.clone()).unwrap_or_default();
    map_places(&mut kept, &mut |place| {
        let mut on = Some(s);
        if let Some(sheet) = &mut place.sheet {
            let Some(object) = sheet.strip_prefix(OPEN).and_then(|rest| rest.strip_suffix(CLOSE)) else { return };
            on = d.sheet_of_object(object);
            if let Some(name) = on.and_then(|on| d.sheet_name(on)) {
                *sheet = name.to_owned();
            }
        }
        // A token has a comma, an address has none.
        let address = |token: &str| if token.contains(',') { Some(decode_range(d, on?, token)?.a1()) } else { Some(token.to_owned()) };
        place.cells = place.cells.split_whitespace().filter_map(address).collect::<Vec<String>>().join(" ");
    });
    kept
}
