//! Lookup and reference functions over evaluated arrays: VLOOKUP, HLOOKUP, LOOKUP, MATCH,
//! XLOOKUP, XMATCH, INDEX, ROWS, COLUMNS, TRANSPOSE, ADDRESS.
//!
//! Reference-only behaviour (INDEX returning a reference, OFFSET, ROW…) belongs to the host.

use std::borrow::Cow;
use std::cmp::Ordering;

use kition_sheet_core::{Array, CellError, Further, Value, col_to_letters, compare};

use crate::criteria::{has_wildcards, lookup_equal};
use crate::util::{R, arg, array_val, as_array, has, int, num, opt_bool, opt_int, opt_num, text, text_val};
use crate::{Arg, Ctx, FnSpec};

// ---------------------------------------------------------------------------------------------
// Search helpers

/// Lookup needle: the scalar to look for. Blank looks for 0; errors propagate.
fn needle(args: &[Arg], i: usize) -> R<Value> {
    match arg(args, i)?.value.scalar() {
        Value::Error(e) => Err(e),
        Value::Empty => Ok(Value::Number(0.0)),
        v => Ok(v),
    }
}

fn same_type(a: &Value, b: &Value) -> bool {
    matches!((a, b), (Value::Number(_), Value::Number(_)) | (Value::Text(_), Value::Text(_)) | (Value::Bool(_), Value::Bool(_)))
}

/// The values that are searched, a column or a row of an array, with those past the ones it holds, which are
/// all alike. They are read where they are: an array of values may be looked up one by one.
struct Hay<'a> {
    data: Cow<'a, [Value]>,
    first: usize,
    step: usize,
    /// How many are in `data`.
    held: usize,
    further: Option<(&'a Value, usize)>,
}

impl<'a> Hay<'a> {
    /// Of an array of one row or one column, `None` when it is 2-D.
    fn of(a: &'a Array) -> Option<Hay<'a>> {
        let down = match (a.all_rows(), a.all_cols()) {
            (_, 1) => true,
            (1, _) => false,
            _ => return None,
        };
        Some(Hay::line(a, down, 0))
    }

    /// The column (row) of an array with this number.
    fn line(a: &'a Array, down: bool, number: usize) -> Hay<'a> {
        let further = a.further.as_ref().filter(|f| f.down == down).and_then(|f| Some((f.line.get(number)?, f.count)));
        let (data, rows, cols) = if a.further.as_ref().is_some_and(|f| f.by_one) {
            let a = a.to_its_end();
            (Cow::Owned(a.data), a.rows, a.cols)
        } else {
            (Cow::Borrowed(a.data.as_slice()), a.rows, a.cols)
        };
        let (first, step, held) = if down { (number, cols, rows) } else { (number * cols, 1, cols) };
        Hay { data, first, step, held, further }
    }

    fn len(&self) -> usize {
        self.held + self.further.map_or(0, |(_, count)| count)
    }

    fn get(&self, i: usize) -> Option<&Value> {
        if i < self.held { self.data.get(self.first + i * self.step) } else { self.further.map(|(v, _)| v) }
    }

    /// The places to look at, the last first when `reverse`: of those that are alike the first (last) is enough.
    fn places(&self, reverse: bool) -> Box<dyn Iterator<Item = usize>> {
        let held = 0..self.held;
        let past = self.further.as_ref().map(|(_, count)| held.end + if reverse { count - 1 } else { 0 });
        if reverse { Box::new(past.into_iter().chain(held.rev())) } else { Box::new(held.chain(past)) }
    }
}

/// The entries of a [`Hay`] that are of the needle's type.
struct SameType<'h> {
    hay: &'h Hay<'h>,
    held: Vec<usize>,
    past: usize,
}

impl<'h> SameType<'h> {
    fn of(x: &Value, hay: &'h Hay<'h>) -> Self {
        let held = (0..hay.held).filter(|i| hay.get(*i).is_some_and(|v| same_type(x, v))).collect();
        let past = hay.further.as_ref().filter(|(v, _)| same_type(x, v)).map_or(0, |(_, count)| *count);
        SameType { hay, held, past }
    }
    fn len(&self) -> usize {
        self.held.len() + self.past
    }
    /// The place in the hay.
    fn place(&self, i: usize) -> Option<usize> {
        self.held.get(i).copied().or_else(|| (i < self.len()).then(|| self.hay.held + i - self.held.len()))
    }
    /// How many at the start pass, by a binary search.
    fn partition(&self, passes: impl Fn(&Value) -> bool) -> usize {
        let (mut lo, mut hi) = (0usize, self.len());
        while lo < hi {
            let mid = middle(lo, hi);
            if self.place(mid).and_then(|i| self.hay.get(i)).is_some_and(&passes) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

/// Exact search (first match, or last when `reverse`). Text needles match wildcards when `wild`.
fn find_exact(x: &Value, hay: &Hay, wild: bool, reverse: bool) -> Option<usize> {
    let wild = wild && matches!(x, Value::Text(t) if has_wildcards(t));
    hay.places(reverse).find(|i| hay.get(*i).is_some_and(|v| lookup_equal(x, v, wild)))
}

/// Binary search over the entries of the needle's type, assuming they are sorted ascending
/// (`desc = false`) or descending. Returns the position of the last entry that is `<= x`
/// (ascending) or `>= x` (descending): the approximate match.
fn bsearch_last(x: &Value, hay: &Hay, desc: bool) -> Option<usize> {
    let of = SameType::of(x, hay);
    let passes = |v: &Value| compare(v, x) != if desc { Ordering::Less } else { Ordering::Greater };
    of.place(of.partition(passes).checked_sub(1)?)
}

/// The place a binary search looks at next among `lo..hi`. Which of the two middle ones decides what
/// is found in data that is not in order.
fn middle(lo: usize, hi: usize) -> usize {
    lo + (hi - lo - 1) / 2
}

/// The last entry of descending data that is not below `x`, the first of them that equals it. It
/// stops at the first entry below `x`.
fn last_not_below(x: &Value, hay: &Hay) -> Option<usize> {
    let mut last = None;
    for i in hay.places(false) {
        let Some(v) = hay.get(i).filter(|v| same_type(x, v)) else { continue };
        match compare(v, x) {
            Ordering::Greater => last = hay.further.as_ref().filter(|_| i >= hay.held).map(|(_, count)| i + count - 1).or(Some(i)),
            Ordering::Equal => return Some(i),
            Ordering::Less => break,
        }
    }
    last
}

/// Binary search returning the first entry `>= x` (ascending) or `<= x` (descending).
fn bsearch_first(x: &Value, hay: &Hay, desc: bool) -> Option<usize> {
    let of = SameType::of(x, hay);
    let before = |v: &Value| compare(v, x) == if desc { Ordering::Greater } else { Ordering::Less };
    of.place(of.partition(before))
}

fn column(a: &Array, c: usize) -> Vec<Value> {
    (0..a.rows).map(|r| a.get(r, c).cloned().unwrap_or(Value::Empty)).collect()
}

fn row(a: &Array, r: usize) -> Vec<Value> {
    (0..a.cols).map(|c| a.get(r, c).cloned().unwrap_or(Value::Empty)).collect()
}

/// A looked-up cell value: blanks read as 0 like a reference to an empty cell.
fn cell_result(v: Value) -> Value {
    if matches!(v, Value::Empty) { Value::Number(0.0) } else { v }
}

// ---------------------------------------------------------------------------------------------
// VLOOKUP / HLOOKUP / LOOKUP / MATCH

fn vh_lookup(args: &[Arg], vertical: bool) -> R<Value> {
    let x = needle(args, 0)?;
    let table = as_array(&arg(args, 1)?.value);
    if let Value::Error(e) = &arg(args, 1)?.value {
        return Err(*e);
    }
    let idx = num(args, 2)?;
    let approx = opt_bool(args, 3, true)?;
    let (keys, len) = (Hay::line(&table, vertical, 0), if vertical { table.all_cols() } else { table.all_rows() });
    // The value is looked up first: a value that isn't there is #N/A whatever the column
    // number; a found one with a column number below 1 is #VALUE!, past the table #REF!.
    let pos = if approx { bsearch_last(&x, &keys, false) } else { find_exact(&x, &keys, true, false) };
    let pos = pos.ok_or(CellError::NA)?;
    if idx < 1.0 {
        return Err(CellError::Value);
    }
    let idx = if idx >= len as f64 + 1.0 { return Err(CellError::Ref) } else { idx.trunc() as usize - 1 };
    let v = if vertical { table.value_at(pos, idx) } else { table.value_at(idx, pos) };
    Ok(v.unwrap_or(Value::Empty))
}

fn vlookup(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    vh_lookup(a, true)
}

fn hlookup(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    vh_lookup(a, false)
}

fn lookup(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let x = needle(args, 0)?;
    let lv = &arg(args, 1)?.value;
    if let Value::Error(e) = lv {
        return Err(*e);
    }
    let la = as_array(lv);
    if args.len() >= 3 {
        let keys = Hay::of(&la).unwrap_or_else(|| Hay::line(&la, true, 0));
        let pos = bsearch_last(&x, &keys, false).ok_or(CellError::NA)?;
        let rv = &arg(args, 2)?.value;
        if let Value::Error(e) = rv {
            return Err(*e);
        }
        let ra = as_array(rv);
        let v = if ra.all_cols() == 1 {
            ra.value_at(pos, 0)
        } else if ra.all_rows() == 1 {
            ra.value_at(0, pos)
        } else if ra.all_rows() >= keys.len() {
            ra.value_at(pos, 0)
        } else {
            None
        };
        return v.map(cell_result).ok_or(CellError::NA);
    }
    // Array form: search the first row of a wide array, else the first column; return the
    // matching entry from the last row / column.
    if la.all_cols() > la.all_rows() {
        let pos = bsearch_last(&x, &Hay::line(&la, false, 0), false).ok_or(CellError::NA)?;
        Ok(cell_result(la.value_at(la.all_rows() - 1, pos).unwrap_or(Value::Empty)))
    } else {
        let pos = bsearch_last(&x, &Hay::line(&la, true, 0), false).ok_or(CellError::NA)?;
        Ok(cell_result(la.value_at(pos, la.all_cols() - 1).unwrap_or(Value::Empty)))
    }
}

fn match_fn(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let x = needle(args, 0)?;
    let av = &arg(args, 1)?.value;
    if let Value::Error(e) = av {
        return Err(*e);
    }
    let values = as_array(av);
    let hay = Hay::of(&values).ok_or(CellError::NA)?;
    let mt = opt_num(args, 2, 1.0)?;
    let pos = if mt == 0.0 {
        find_exact(&x, &hay, true, false)
    } else if mt > 0.0 {
        bsearch_last(&x, &hay, false)
    } else {
        last_not_below(&x, &hay)
    };
    pos.map(|p| Value::Number((p + 1) as f64)).ok_or(CellError::NA)
}

// ---------------------------------------------------------------------------------------------
// XLOOKUP / XMATCH

/// The value XLOOKUP and XMATCH look for. A blank, or none, looks for a blank cell.
fn sought(args: &[Arg]) -> R<Value> {
    match arg(args, 0)?.value.scalar() {
        Value::Error(e) => Err(e),
        v => Ok(v),
    }
}

/// The first blank, or the last. Blanks come after every value, so the next smaller one is the greatest.
fn find_blank(hay: &Hay, or_smaller: bool, reverse: bool) -> Option<usize> {
    let at = |i: usize| hay.get(i).unwrap_or(&Value::Empty);
    let blank = hay.places(reverse).find(|i| matches!(at(*i), Value::Empty));
    if blank.is_some() || !or_smaller {
        return blank;
    }
    let values = hay.places(reverse).filter(|i| !matches!(at(*i), Value::Error(_)));
    values.reduce(|best, i| if compare(at(i), at(best)) == Ordering::Greater { i } else { best })
}

/// Core XMATCH search: 0-based position in `hay`.
fn xsearch(x: &Value, hay: &Hay, match_mode: i64, search_mode: i64) -> R<Option<usize>> {
    if !matches!(match_mode, -1..=2) || !matches!(search_mode, -2 | -1 | 1 | 2) {
        return Err(CellError::Value);
    }
    if matches!(x, Value::Empty) {
        return Ok(find_blank(hay, match_mode == -1, search_mode < 0));
    }
    if search_mode.abs() == 2 {
        let desc = search_mode == -2;
        // Of several that equal it the first in ascending order, the last in descending order.
        let exact = if desc { bsearch_last(x, hay, true) } else { bsearch_first(x, hay, false) };
        if let Some(p) = exact.filter(|p| hay.get(*p).is_some_and(|v| compare(v, x) == Ordering::Equal)) {
            return Ok(Some(p));
        }
        return Ok(match match_mode {
            // Next smaller: last <= x (ascending) / first <= x (descending).
            -1 if desc => bsearch_first(x, hay, true),
            -1 => bsearch_last(x, hay, false),
            1 => exact,
            // Wildcards are not supported with binary search: it falls back to exact.
            _ => None,
        });
    }
    let reverse = search_mode == -1;
    if let Some(p) = find_exact(x, hay, match_mode == 2, reverse) {
        return Ok(Some(p));
    }
    if match_mode == 0 || match_mode == 2 {
        return Ok(None);
    }
    // Best candidate: the largest value below (mode -1) or smallest above (mode 1).
    let mut best: Option<usize> = None;
    for i in hay.places(reverse) {
        let Some(v) = hay.get(i) else { continue };
        if !same_type(x, v) {
            continue;
        }
        let o = compare(v, x);
        let candidate = if match_mode == -1 { o == Ordering::Less } else { o == Ordering::Greater };
        if !candidate {
            continue;
        }
        let better = match best.and_then(|b| hay.get(b)) {
            None => true,
            Some(bv) => {
                let c = compare(v, bv);
                if match_mode == -1 { c == Ordering::Greater } else { c == Ordering::Less }
            }
        };
        if better {
            best = Some(i);
        }
    }
    Ok(best)
}

fn xlookup(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let x = sought(args)?;
    let lv = &arg(args, 1)?.value;
    if let Value::Error(e) = lv {
        return Err(*e);
    }
    let rv = &arg(args, 2)?.value;
    if let Value::Error(e) = rv {
        return Err(*e);
    }
    let la = as_array(lv);
    let ra = as_array(rv);
    let hay = Hay::of(&la).ok_or(CellError::Value)?;
    // Orientation: a column lookup returns rows of the return array; a row lookup returns columns.
    let vertical = match &la.further {
        Some(f) if la.cols == 1 && la.rows == 1 => f.down,
        _ if la.rows == 1 && la.cols == 1 => ra.all_rows() == 1 || ra.all_cols() != 1,
        _ => la.cols == 1,
    };
    let known = [&ra, &la].iter().all(|a| a.further.as_ref().is_none_or(|f| f.is_known()));
    let size = |a: &Array| match (vertical, known) {
        (true, true) => a.all_rows(),
        (true, false) => a.rows,
        (false, true) => a.all_cols(),
        (false, false) => a.cols,
    };
    if size(&ra) != size(&la) {
        return Err(CellError::Value);
    }
    let mm = if has(args, 4) { opt_int(args, 4, 0)? } else { 0 };
    let sm = if has(args, 5) { opt_int(args, 5, 1)? } else { 1 };
    match xsearch(&x, &hay, mm, sm)? {
        Some(p) => {
            let found = if vertical {
                Array::row((0..ra.cols).map(|c| ra.value_at(p, c).unwrap_or(Value::Empty)).collect())
            } else {
                Array::column((0..ra.rows).map(|r| ra.value_at(r, p).unwrap_or(Value::Empty)).collect())
            };
            // The row (column) goes on as the array does.
            let further = ra.known_further().filter(|f| f.down != vertical);
            let further = further.map(|f| Box::new(Further { line: f.line.get(p).cloned().into_iter().collect(), ..f.clone() }));
            let found = Array { further, ..found };
            if found.data.len() == 1 && found.further.is_none() {
                return Ok(found.data.into_iter().next().unwrap_or(Value::Empty));
            }
            Ok(Value::from(found))
        }
        None => {
            if has(args, 3) {
                Ok(arg(args, 3)?.value.clone())
            } else {
                Err(CellError::NA)
            }
        }
    }
}

fn xmatch(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let x = sought(args)?;
    let lv = &arg(args, 1)?.value;
    if let Value::Error(e) = lv {
        return Err(*e);
    }
    let values = as_array(lv);
    let hay = Hay::of(&values).ok_or(CellError::Value)?;
    let mm = if has(args, 2) { int(args, 2)? } else { 0 };
    let sm = if has(args, 3) { int(args, 3)? } else { 1 };
    xsearch(&x, &hay, mm, sm)?.map(|p| Value::Number((p + 1) as f64)).ok_or(CellError::NA)
}

// ---------------------------------------------------------------------------------------------
// INDEX / ROWS / COLUMNS / TRANSPOSE / ADDRESS

fn index(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let av = &arg(args, 0)?.value;
    if let Value::Error(e) = av {
        return Err(*e);
    }
    let a = as_array(av);
    let r = if has(args, 1) { num(args, 1)? } else { 0.0 };
    let c = if has(args, 2) { num(args, 2)? } else { 0.0 };
    if has(args, 3) && num(args, 3)?.trunc() != 1.0 {
        return Err(CellError::Ref);
    }
    if r < 0.0 || c < 0.0 {
        return Err(CellError::Value);
    }
    let (mut r, mut c) = (r.trunc() as usize, c.trunc() as usize);
    // A single row with only one index: the index selects the column.
    if a.rows == 1 && args.len() == 2 && a.cols > 1 {
        c = r;
        r = 1;
    }
    if r > a.rows || c > a.cols {
        return Err(CellError::Ref);
    }
    match (r, c) {
        (0, 0) => Ok(Value::Array(std::sync::Arc::new(a.into_owned()))),
        (0, c) => {
            let v = column(&a, c - 1);
            if v.len() == 1 {
                return Ok(v.into_iter().next().unwrap_or(Value::Empty));
            }
            array_val(v.len(), 1, v)
        }
        (r, 0) => {
            let v = row(&a, r - 1);
            if v.len() == 1 {
                return Ok(v.into_iter().next().unwrap_or(Value::Empty));
            }
            array_val(1, v.len(), v)
        }
        (r, c) => a.get(r - 1, c - 1).cloned().ok_or(CellError::Ref),
    }
}

fn rows_fn(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    match &arg(args, 0)?.value {
        Value::Array(a) => Ok(Value::Number(a.rows as f64)),
        Value::Error(e) => Err(*e),
        _ => Ok(Value::Number(1.0)),
    }
}

fn columns_fn(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    match &arg(args, 0)?.value {
        Value::Array(a) => Ok(Value::Number(a.cols as f64)),
        Value::Error(e) => Err(*e),
        _ => Ok(Value::Number(1.0)),
    }
}

fn transpose(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    match &arg(args, 0)?.value {
        Value::Array(a) => Ok(Value::from(a.transpose())),
        v => Ok(v.clone()),
    }
}

fn quote_sheet(s: &str) -> String {
    if kition_sheet_core::sheet_name_needs_quotes(s) { format!("'{}'", s.replace('\'', "''")) } else { s.to_string() }
}

fn address(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let r = num(args, 0)?.trunc();
    let c = num(args, 1)?.trunc();
    let abs = if has(args, 2) { int(args, 2)? } else { 1 };
    let a1 = if has(args, 3) { opt_bool(args, 3, true)? } else { true };
    if !(1.0..=1_048_576.0).contains(&r) || !(1.0..=16_384.0).contains(&c) || !(1..=4).contains(&abs) {
        return Err(CellError::Value);
    }
    let (ri, ci) = (r as u32, c as u32);
    let (row_abs, col_abs) = match abs {
        1 => (true, true),
        2 => (true, false),
        3 => (false, true),
        _ => (false, false),
    };
    let cell = if a1 {
        format!("{}{}{}{}", if col_abs { "$" } else { "" }, col_to_letters(ci - 1), if row_abs { "$" } else { "" }, ri)
    } else {
        let rp = if row_abs { format!("R{ri}") } else { format!("R[{ri}]") };
        let cp = if col_abs { format!("C{ci}") } else { format!("C[{ci}]") };
        format!("{rp}{cp}")
    };
    if has(args, 4) {
        let sheet = text(args, 4)?;
        if sheet.is_empty() {
            return text_val(format!("!{cell}"));
        }
        return text_val(format!("{}!{cell}", quote_sheet(&sheet)));
    }
    text_val(cell)
}

const XL: &[bool] = &[true, false, false, false, false, false];
const VL: &[bool] = &[true, false, true, true];
const ML: &[bool] = &[true, false, true, true];
const IDX: &[bool] = &[false, true, true, true];

pub(crate) fn specs() -> Vec<FnSpec> {
    use crate::util::{A, S};
    vec![
        f!(
            "VLOOKUP",
            3,
            4,
            Lookup,
            VL,
            "VLOOKUP(lookup_value, table_array, col_index_num, [range_lookup])",
            "Finds a value in the first column of a table and returns the value in the same row of another column.",
            vlookup
        ),
        f!(
            "HLOOKUP",
            3,
            4,
            Lookup,
            VL,
            "HLOOKUP(lookup_value, table_array, row_index_num, [range_lookup])",
            "Finds a value in the first row of a table and returns the value in the same column of another row.",
            hlookup
        ),
        f!(
            "LOOKUP",
            2,
            3,
            Lookup,
            &[true, false, false],
            "LOOKUP(lookup_value, lookup_vector, [result_vector])",
            "Approximate lookup in a sorted vector or the first row/column of an array.",
            lookup
        ),
        f!(
            "MATCH",
            2,
            3,
            Lookup,
            &[true, false, true],
            "MATCH(lookup_value, lookup_array, [match_type])",
            "Returns the 1-based position of a value in a row or column.",
            match_fn
        ),
        f!(
            "XLOOKUP",
            3,
            6,
            Lookup,
            XL,
            "XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])",
            "Searches a row or column and returns the matching item, row or column from another array.",
            xlookup
        ),
        f!(
            "XMATCH",
            2,
            4,
            Lookup,
            ML,
            "XMATCH(lookup_value, lookup_array, [match_mode], [search_mode])",
            "Returns the position of a value in a row or column with flexible match and search modes.",
            xmatch
        ),
        f!(
            "INDEX",
            2,
            4,
            Lookup,
            IDX,
            "INDEX(array, row_num, [column_num], [area_num])",
            "Returns the element, row or column of an array at the given position.",
            index
        ),
        f!("ROWS", 1, 1, Lookup, A, "ROWS(array)", "Counts the rows in an array or range.", rows_fn),
        f!("COLUMNS", 1, 1, Lookup, A, "COLUMNS(array)", "Counts the columns in an array or range.", columns_fn),
        f!("TRANSPOSE", 1, 1, Lookup, A, "TRANSPOSE(array)", "Swaps the rows and columns of an array.", transpose),
        f!(
            "ADDRESS",
            2,
            5,
            Lookup,
            S,
            "ADDRESS(row_num, column_num, [abs_num], [a1], [sheet_text])",
            "Builds a cell address as text from row and column numbers.",
            address
        ),
    ]
}

#[cfg(test)]
mod tests {
    use kition_sheet_core::{CellError, Value};

    use crate::util::testutil::*;

    fn table() -> Value {
        arr(vec![
            vec![nv(1.0), tv("one"), nv(10.0)],
            vec![nv(2.0), tv("two"), nv(20.0)],
            vec![nv(3.0), tv("three"), nv(30.0)],
            vec![nv(5.0), tv("five"), Value::Empty],
        ])
    }

    fn names() -> Value {
        arr(vec![vec![tv("Apple"), nv(1.0)], vec![tv("Banana"), nv(2.0)], vec![tv("Cherry"), nv(3.0)]])
    }

    #[test]
    fn vlookup() {
        is_text(ev("VLOOKUP", vec![n(2.0), rf(table()), n(2.0)]), "two");
        is_text(ev("VLOOKUP", vec![n(4.0), rf(table()), n(2.0)]), "three");
        is_text(ev("VLOOKUP", vec![n(4.0), rf(table()), n(2.0), b(true)]), "three");
        is_text(ev("VLOOKUP", vec![n(99.0), rf(table()), n(2.0)]), "five");
        is_err(ev("VLOOKUP", vec![n(0.5), rf(table()), n(2.0)]), CellError::NA);
        is_err(ev("VLOOKUP", vec![n(4.0), rf(table()), n(2.0), b(false)]), CellError::NA);
        is_err(ev("VLOOKUP", vec![n(4.0), rf(table()), n(2.0), empty()]), CellError::NA);
        close(ev("VLOOKUP", vec![n(3.0), rf(table()), n(3.0), b(false)]), 30.0);
        // A blank cell is found blank: the cell of the formula shows 0, a text it is joined to nothing.
        assert_eq!(ev("VLOOKUP", vec![n(5.0), rf(table()), n(3.0), b(false)]), Value::Empty);
        is_err(ev("VLOOKUP", vec![n(3.0), rf(table()), n(4.0)]), CellError::Ref);
        is_err(ev("VLOOKUP", vec![n(3.0), rf(table()), n(0.0)]), CellError::Value);
        close(ev("VLOOKUP", vec![t("b*"), rf(names()), n(2.0), b(false)]), 2.0);
        close(ev("VLOOKUP", vec![t("cherry"), rf(names()), n(2.0), b(false)]), 3.0);
        close(ev("VLOOKUP", vec![t("?pple"), rf(names()), n(2.0), b(false)]), 1.0);
        close(ev("VLOOKUP", vec![t("Bz"), rf(names()), n(2.0)]), 2.0);
        is_err(ev("VLOOKUP", vec![e(CellError::Div0), rf(names()), n(2.0)]), CellError::Div0);
        // Lifting over the lookup value.
        let r = ev("VLOOKUP", vec![av(col(&[1.0, 3.0])), rf(table()), n(3.0), b(false)]);
        assert_eq!(rows_of(&r), vec![vec![nv(10.0)], vec![nv(30.0)]]);
    }

    #[test]
    fn hlookup() {
        let t2 = arr(vec![vec![nv(1.0), nv(2.0), nv(3.0)], vec![tv("a"), tv("b"), tv("c")]]);
        is_text(ev("HLOOKUP", vec![n(2.0), rf(t2.clone()), n(2.0), b(false)]), "b");
        is_text(ev("HLOOKUP", vec![n(2.5), rf(t2.clone()), n(2.0)]), "b");
        is_err(ev("HLOOKUP", vec![n(2.0), rf(t2), n(3.0)]), CellError::Ref);
    }

    #[test]
    fn lookup_fn() {
        close(ev("LOOKUP", vec![n(4.0), av(row(&[1.0, 3.0, 5.0])), av(row(&[10.0, 30.0, 50.0]))]), 30.0);
        close(ev("LOOKUP", vec![n(5.0), av(row(&[1.0, 3.0, 5.0])), av(col(&[10.0, 30.0, 50.0]))]), 50.0);
        is_err(ev("LOOKUP", vec![n(0.0), av(row(&[1.0, 3.0, 5.0]))]), CellError::NA);
        close(ev("LOOKUP", vec![n(2.5), rf(table())]), 20.0);
        let wide = arr(vec![vec![nv(1.0), nv(2.0), nv(3.0)], vec![tv("a"), tv("b"), tv("c")]]);
        is_text(ev("LOOKUP", vec![n(2.0), av(wide)]), "b");
        // Text mixed in is skipped.
        let mixed = arr(vec![vec![nv(1.0), tv("x"), nv(3.0), tv("y")]]);
        close(ev("LOOKUP", vec![n(9.0), av(mixed.clone()), av(row(&[1.0, 2.0, 3.0, 4.0]))]), 3.0);
        close(ev("LOOKUP", vec![t("zz"), av(mixed), av(row(&[1.0, 2.0, 3.0, 4.0]))]), 4.0);
    }

    #[test]
    fn match_fn() {
        let v = col(&[10.0, 20.0, 30.0, 40.0]);
        close(ev("MATCH", vec![n(30.0), rf(v.clone()), n(0.0)]), 3.0);
        close(ev("MATCH", vec![n(35.0), rf(v.clone())]), 3.0);
        close(ev("MATCH", vec![n(35.0), rf(v.clone()), n(1.0)]), 3.0);
        close(ev("MATCH", vec![n(100.0), rf(v.clone())]), 4.0);
        is_err(ev("MATCH", vec![n(5.0), rf(v.clone())]), CellError::NA);
        is_err(ev("MATCH", vec![n(35.0), rf(v), n(0.0)]), CellError::NA);
        let d = col(&[40.0, 30.0, 20.0, 10.0]);
        close(ev("MATCH", vec![n(25.0), rf(d.clone()), n(-1.0)]), 2.0);
        close(ev("MATCH", vec![n(40.0), rf(d.clone()), n(-1.0)]), 1.0);
        is_err(ev("MATCH", vec![n(50.0), rf(d), n(-1.0)]), CellError::NA);
        let s = arr(vec![vec![tv("apple"), tv("banana"), tv("cherry")]]);
        close(ev("MATCH", vec![t("B*"), av(s.clone()), n(0.0)]), 2.0);
        close(ev("MATCH", vec![t("CHERRY"), av(s.clone()), n(0.0)]), 3.0);
        close(ev("MATCH", vec![t("c"), av(s.clone())]), 2.0);
        is_err(ev("MATCH", vec![n(1.0), rf(table())]), CellError::NA);
        close(ev("MATCH", vec![b(true), av(arr(vec![vec![nv(1.0), Value::Bool(true)]])), n(0.0)]), 2.0);
    }

    #[test]
    fn xlookup() {
        let keys = col(&[1.0, 2.0, 3.0, 5.0]);
        let vals = col(&[10.0, 20.0, 30.0, 50.0]);
        close(ev("XLOOKUP", vec![n(3.0), rf(keys.clone()), rf(vals.clone())]), 30.0);
        is_err(ev("XLOOKUP", vec![n(4.0), rf(keys.clone()), rf(vals.clone())]), CellError::NA);
        is_text(ev("XLOOKUP", vec![n(4.0), rf(keys.clone()), rf(vals.clone()), t("none")]), "none");
        close(ev("XLOOKUP", vec![n(4.0), rf(keys.clone()), rf(vals.clone()), empty(), n(-1.0)]), 30.0);
        close(ev("XLOOKUP", vec![n(4.0), rf(keys.clone()), rf(vals.clone()), empty(), n(1.0)]), 50.0);
        is_err(ev("XLOOKUP", vec![n(6.0), rf(keys.clone()), rf(vals.clone()), empty(), n(1.0)]), CellError::NA);
        close(ev("XLOOKUP", vec![n(4.0), rf(keys.clone()), rf(vals.clone()), empty(), n(-1.0), n(2.0)]), 30.0);
        close(ev("XLOOKUP", vec![n(4.0), rf(keys.clone()), rf(vals.clone()), empty(), n(1.0), n(2.0)]), 50.0);
        close(ev("XLOOKUP", vec![n(5.0), rf(keys.clone()), rf(vals.clone()), empty(), n(0.0), n(2.0)]), 50.0);
        let dup = col(&[1.0, 2.0, 1.0]);
        let dv = col(&[10.0, 20.0, 30.0]);
        close(ev("XLOOKUP", vec![n(1.0), rf(dup.clone()), rf(dv.clone())]), 10.0);
        close(ev("XLOOKUP", vec![n(1.0), rf(dup), rf(dv), empty(), n(0.0), n(-1.0)]), 30.0);
        // Descending binary search.
        let desc = col(&[50.0, 30.0, 20.0, 10.0]);
        close(ev("XLOOKUP", vec![n(25.0), rf(desc.clone()), rf(col(&[1.0, 2.0, 3.0, 4.0])), empty(), n(-1.0), n(-2.0)]), 3.0);
        close(ev("XLOOKUP", vec![n(25.0), rf(desc), rf(col(&[1.0, 2.0, 3.0, 4.0])), empty(), n(1.0), n(-2.0)]), 2.0);
        // Wildcards only in mode 2.
        let names_col = arr(vec![vec![tv("Apple")], vec![tv("Banana")]]);
        is_err(ev("XLOOKUP", vec![t("b*"), rf(names_col.clone()), rf(col(&[1.0, 2.0]))]), CellError::NA);
        close(ev("XLOOKUP", vec![t("b*"), rf(names_col), rf(col(&[1.0, 2.0])), empty(), n(2.0)]), 2.0);
        // Returning a whole row.
        let r = ev("XLOOKUP", vec![n(2.0), rf(col(&[1.0, 2.0, 3.0])), rf(table_rows3())]);
        assert_eq!(rows_of(&r), vec![vec![nv(2.0), tv("two"), nv(20.0)]]);
        // Horizontal lookup returning a column.
        let hk = row(&[1.0, 2.0]);
        let hv = arr(vec![vec![tv("a"), tv("b")], vec![tv("c"), tv("d")]]);
        assert_eq!(rows_of(&ev("XLOOKUP", vec![n(2.0), av(hk.clone()), av(hv)])), vec![vec![tv("b")], vec![tv("d")]]);
        is_err(ev("XLOOKUP", vec![n(2.0), av(hk), av(col(&[1.0, 2.0, 3.0]))]), CellError::Value);
        is_err(ev("XLOOKUP", vec![n(2.0), rf(keys.clone()), rf(vals.clone()), empty(), n(3.0)]), CellError::Value);
        is_err(ev("XLOOKUP", vec![n(2.0), rf(table()), rf(vals)]), CellError::Value);
    }

    fn table_rows3() -> Value {
        arr(vec![vec![nv(1.0), tv("one"), nv(10.0)], vec![nv(2.0), tv("two"), nv(20.0)], vec![nv(3.0), tv("three"), nv(30.0)]])
    }

    #[test]
    fn xmatch() {
        let v = col(&[10.0, 20.0, 30.0]);
        close(ev("XMATCH", vec![n(20.0), rf(v.clone())]), 2.0);
        is_err(ev("XMATCH", vec![n(25.0), rf(v.clone())]), CellError::NA);
        close(ev("XMATCH", vec![n(25.0), rf(v.clone()), n(1.0)]), 3.0);
        close(ev("XMATCH", vec![n(25.0), rf(v.clone()), n(-1.0)]), 2.0);
        close(ev("XMATCH", vec![n(30.0), rf(v.clone()), n(0.0), n(2.0)]), 3.0);
        close(ev("XMATCH", vec![t("a?c"), av(arr(vec![vec![tv("xyz"), tv("abc")]])), n(2.0)]), 2.0);
        let r = ev("XMATCH", vec![av(row(&[30.0, 10.0])), rf(v)]);
        assert_eq!(rows_of(&r), vec![vec![nv(3.0), nv(1.0)]]);
    }

    #[test]
    fn index() {
        let t3 = table_rows3();
        is_text(ev("INDEX", vec![rf(t3.clone()), n(2.0), n(2.0)]), "two");
        close(ev("INDEX", vec![rf(t3.clone()), n(3.0), n(3.0)]), 30.0);
        assert_eq!(rows_of(&ev("INDEX", vec![rf(t3.clone()), n(0.0), n(3.0)])), vec![vec![nv(10.0)], vec![nv(20.0)], vec![nv(30.0)]]);
        assert_eq!(rows_of(&ev("INDEX", vec![rf(t3.clone()), n(1.0), n(0.0)])), vec![vec![nv(1.0), tv("one"), nv(10.0)]]);
        assert_eq!(rows_of(&ev("INDEX", vec![rf(t3.clone()), n(1.0)])), vec![vec![nv(1.0), tv("one"), nv(10.0)]]);
        is_err(ev("INDEX", vec![rf(t3.clone()), n(4.0), n(1.0)]), CellError::Ref);
        is_err(ev("INDEX", vec![rf(t3.clone()), n(1.0), n(4.0)]), CellError::Ref);
        is_err(ev("INDEX", vec![rf(t3), n(-1.0), n(1.0)]), CellError::Value);
        close(ev("INDEX", vec![av(row(&[5.0, 6.0, 7.0])), n(2.0)]), 6.0);
        close(ev("INDEX", vec![av(col(&[5.0, 6.0, 7.0])), n(3.0)]), 7.0);
        close(ev("INDEX", vec![n(9.0), n(1.0), n(1.0)]), 9.0);
        let r = ev("INDEX", vec![av(col(&[5.0, 6.0, 7.0])), av(row(&[3.0, 1.0]))]);
        assert_eq!(rows_of(&r), vec![vec![nv(7.0), nv(5.0)]]);
    }

    #[test]
    fn shape_and_address() {
        close(ev("ROWS", vec![rf(table())]), 4.0);
        close(ev("COLUMNS", vec![rf(table())]), 3.0);
        close(ev("ROWS", vec![n(1.0)]), 1.0);
        let tr = ev("TRANSPOSE", vec![av(row(&[1.0, 2.0, 3.0]))]);
        assert_eq!(rows_of(&tr), vec![vec![nv(1.0)], vec![nv(2.0)], vec![nv(3.0)]]);
        is_text(ev("ADDRESS", vec![n(1.0), n(1.0)]), "$A$1");
        is_text(ev("ADDRESS", vec![n(2.0), n(3.0), n(2.0)]), "C$2");
        is_text(ev("ADDRESS", vec![n(2.0), n(3.0), n(3.0)]), "$C2");
        is_text(ev("ADDRESS", vec![n(2.0), n(28.0), n(4.0)]), "AB2");
        is_text(ev("ADDRESS", vec![n(2.0), n(3.0), n(1.0), b(false)]), "R2C3");
        is_text(ev("ADDRESS", vec![n(2.0), n(3.0), n(4.0), b(false)]), "R[2]C[3]");
        is_text(ev("ADDRESS", vec![n(1.0), n(1.0), n(1.0), b(true), t("Sheet1")]), "Sheet1!$A$1");
        is_text(ev("ADDRESS", vec![n(1.0), n(1.0), n(1.0), b(true), t("My Sheet")]), "'My Sheet'!$A$1");
        is_text(ev("ADDRESS", vec![n(1048576.0), n(16384.0)]), "$XFD$1048576");
        is_err(ev("ADDRESS", vec![n(0.0), n(1.0)]), CellError::Value);
        is_err(ev("ADDRESS", vec![n(1.0), n(16385.0)]), CellError::Value);
        is_err(ev("ADDRESS", vec![n(1.0), n(1.0), n(5.0)]), CellError::Value);
    }
}
