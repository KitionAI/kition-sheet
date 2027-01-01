//! Dynamic-array functions: FILTER, SORT, SORTBY, UNIQUE, SEQUENCE, RANDARRAY, VSTACK, HSTACK,
//! TOROW, TOCOL, WRAPROWS, WRAPCOLS, TAKE, DROP, CHOOSEROWS, CHOOSECOLS, EXPAND, GROUPBY,
//! PIVOTBY.
//!
//! GROUPBY / PIVOTBY take their aggregation as a function name ("SUM", "AVERAGE"…) or a
//! SUBTOTAL-style code (1–11): the host resolves eta-reduced lambdas such as `SUM` to the name
//! text before calling. Custom LAMBDA aggregations are not supported here.

use std::cmp::Ordering;
use std::collections::HashMap;

use kition_sheet_core::{Array, CellError, Further, MAX_ROWS, Together, Value, sort_compare};

use crate::util::{A, MAX_CELLS, R, arg, array_val, as_array, ended, has, left_out, num, opt_bool, scalar, to_int};
use crate::{Arg, Ctx, FnSpec, VAR};

// ---------------------------------------------------------------------------------------------
// Helpers

/// Argument `i` as an owned array; error values propagate.
fn arr_arg(args: &[Arg], i: usize) -> R<Array> {
    let given = arg(args, i)?;
    if left_out(given) {
        return Err(CellError::Value);
    }
    if let Value::Error(e) = given.value {
        return Err(e);
    }
    Ok(as_array(&given.value).into_owned())
}

/// Whether an array is known to go on downwards, or to the right.
fn goes_on(a: &Array, down: bool) -> bool {
    a.known_further().is_some_and(|f| f.down == down)
}

/// What an array goes on with downwards: the values of each row, and how many rows. It no longer does.
fn take_rest(a: &mut Array) -> Option<(Vec<Value>, usize)> {
    let f = a.further.take_if(|f| f.down && f.count > 0 && !f.line.is_empty())?;
    Some((f.line, f.count))
}

/// An array with so many more rows that are alike.
fn with_rest(v: Value, rest: Option<(Vec<Value>, usize)>) -> Value {
    match (v, rest) {
        (Value::Array(mut a), Some((line, count))) if count > 0 => {
            std::sync::Arc::make_mut(&mut a).further = Some(Box::new(Further { down: true, count, line, by_one: false }));
            Value::Array(a)
        }
        (v, _) => v,
    }
}

/// An array of more rows than a sheet has is `#NUM!`.
fn fits_a_sheet(rows: usize) -> R<()> {
    if rows > MAX_ROWS as usize { Err(CellError::Num) } else { Ok(()) }
}

fn rows_of(a: &Array) -> Vec<Vec<Value>> {
    (0..a.rows).map(|r| (0..a.cols).map(|c| a.get(r, c).cloned().unwrap_or(Value::Empty)).collect()).collect()
}

/// Builds an array from rows (all rows padded to the widest with `pad`). Empty → `#CALC!`.
fn from_rows(rows: Vec<Vec<Value>>, pad: &Value) -> R<Value> {
    let h = rows.len();
    let w = rows.iter().map(Vec::len).max().unwrap_or(0);
    if h == 0 || w == 0 {
        return Err(CellError::Calc);
    }
    if h.saturating_mul(w) > MAX_CELLS {
        return Err(CellError::Num);
    }
    let mut data = Vec::with_capacity(h * w);
    for mut r in rows {
        r.resize(w, pad.clone());
        data.extend(r);
    }
    array_val(h, w, data)
}

/// An optional integer argument where a missing or blank argument means `None`.
fn opt_count(args: &[Arg], i: usize) -> R<Option<i64>> {
    if !has(args, i) {
        return Ok(None);
    }
    let n = num(args, i)?;
    if !n.is_finite() || n.abs() > 1e15 {
        return Err(CellError::Num);
    }
    Ok(Some(n.trunc() as i64))
}

/// Pad value for WRAPROWS/EXPAND…: `#N/A` when omitted.
fn pad_arg(args: &[Arg], i: usize) -> Value {
    match args.get(i) {
        Some(a) if has(args, i) => scalar(a),
        _ => Value::Error(CellError::NA),
    }
}

/// Hashable key for case-insensitive equality of values.
fn key_of(v: &Value) -> String {
    match v {
        Value::Empty => "e".into(),
        Value::Number(n) => format!("n{}", if *n == 0.0 { 0u64 } else { n.to_bits() }),
        Value::Text(t) => format!("t{}", t.to_lowercase()),
        Value::Bool(b) => format!("b{b}"),
        Value::Error(e) => format!("x{}", e.code()),
        Value::Array(a) => key_of(a.data.first().unwrap_or(&Value::Empty)),
    }
}

// Keep field boundaries independent of any character a text value can contain.
type RowKey = Vec<String>;

fn row_key(r: &[Value]) -> RowKey {
    r.iter().map(key_of).collect()
}

fn truthy(v: &Value) -> R<bool> {
    match v {
        Value::Error(e) => Err(*e),
        Value::Empty => Ok(false),
        Value::Text(_) => Err(CellError::Value),
        other => other.to_bool(),
    }
}

// ---------------------------------------------------------------------------------------------
// FILTER / SORT / SORTBY / UNIQUE

/// Whether an array goes on with numbers that go on by one.
fn by_one(a: &Array) -> bool {
    a.further.as_ref().is_some_and(|f| f.by_one)
}

/// An array and lists with one value for each of its rows, holding as many rows one as the other and going on together.
fn in_step(a: Array, lists: Vec<Array>) -> R<(Array, Vec<Array>)> {
    let down = |x: &Array| goes_on(x, true);
    let going = lists.iter().chain([&a]).filter(|x| down(x)).count();
    if going == 0 {
        return Ok((a, lists));
    }
    if going <= lists.len() {
        return Ok((ended(a)?, lists.into_iter().map(ended).collect::<R<_>>()?));
    }
    let held = lists.iter().map(|x| x.rows).fold(a.rows, usize::max);
    let hold = |x: Array| if x.rows < held { x.holding(held) } else { x };
    Ok((hold(a), lists.into_iter().map(hold).collect()))
}

/// Whether a list has one value for each row of an array, or else for each column; `#VALUE!` where for neither.
fn of_rows(list: &Array, a: &Array) -> R<bool> {
    let by_rows = list.all_cols() == 1 && list.all_rows() == a.all_rows();
    if by_rows || list.all_rows() == 1 && list.all_cols() == a.all_cols() { Ok(by_rows) } else { Err(CellError::Value) }
}

fn filter(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let (mut a, mut wanted) = (arr_arg(args, 0)?, arr_arg(args, 1)?);
    // The columns are the rows of the array turned.
    let by_rows = of_rows(&wanted, &a)?;
    if !by_rows {
        (a, wanted) = (a.transpose(), wanted.transpose());
    }
    if by_one(&a) && goes_on(&a, false) {
        a = ended(a)?;
    }
    if by_one(&wanted) {
        wanted = ended(wanted)?;
    }
    let (mut a, wanted) = in_step(a, vec![wanted])?;
    let wanted = wanted.first().ok_or(CellError::Value)?;
    let mut flags: Vec<bool> = wanted.data.iter().map(truthy).collect::<R<_>>()?;
    // Of the rows that are alike all are kept, or none.
    let all = wanted.known_further().and_then(|f| f.line.first()).map_or(Ok(false), truthy)?;
    if all && by_one(&a) {
        a = ended(a)?;
        flags.resize(a.rows, true);
    }
    let mut rest = take_rest(&mut a).filter(|_| all);
    // What each row goes on with to the right stays with it.
    let onwards = a.further.take().filter(|f| f.is_known() && !f.down);
    let mut next = Vec::new();
    let mut out: Vec<Vec<Value>> = Vec::new();
    for (i, row) in rows_of(&a).into_iter().enumerate().filter(|(i, _)| flags.get(*i).copied().unwrap_or(false)) {
        next.extend(onwards.as_ref().and_then(|f| f.line.get(i).cloned()));
        out.push(row);
    }
    if let (true, Some((line, count))) = (out.is_empty(), &mut rest) {
        out.push(line.clone());
        *count -= 1;
    }
    if out.is_empty() {
        return if has(args, 2) { Ok(arg(args, 2)?.value.clone()) } else { Err(CellError::Calc) };
    }
    let mut kept = with_rest(from_rows(out, &Value::Empty)?, rest);
    if let Some(f) = onwards {
        kept = as_array(&kept).into_owned().and_on(false, f.count, next).into();
    }
    Ok(if by_rows { kept } else { as_array(&kept).transpose().into() })
}

/// Compares two key vectors with per-key orders (1 ascending, -1 descending).
fn cmp_keys(a: &[Value], b: &[Value], orders: &[i64]) -> Ordering {
    for (i, ord) in orders.iter().enumerate() {
        let (Some(x), Some(y)) = (a.get(i), b.get(i)) else { continue };
        let o = sort_compare(x, y);
        let o = if *ord < 0 {
            // Blanks stay last even when descending.
            match (x, y) {
                (Value::Empty, Value::Empty) => Ordering::Equal,
                (Value::Empty, _) => Ordering::Greater,
                (_, Value::Empty) => Ordering::Less,
                _ => o.reverse(),
            }
        } else {
            o
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    Ordering::Equal
}

fn int_list(v: &Value) -> R<Vec<i64>> {
    let a = as_array(v);
    a.data
        .iter()
        .map(|x| {
            let n = x.to_number()?;
            if !n.is_finite() || n.abs() > 1e15 { Err(CellError::Value) } else { Ok(n.trunc() as i64) }
        })
        .collect()
}

/// Lines sorted by their keys, with what the array goes on with where that comes last. The keys are of a line with
/// one value of those that it goes on with to the right.
fn sorted_lines(
    mut a: Array,
    orders: &[i64],
    keys: impl Fn(usize, &[Value]) -> Vec<Value>,
    last: impl Fn(&[Value]) -> Option<Vec<Value>>,
) -> Option<Array> {
    let rest = take_rest(&mut a);
    let onwards = a.further.take().filter(|f| f.is_known() && !f.down);
    let line = |(i, mut r): (usize, Vec<Value>)| {
        r.extend(onwards.as_ref().and_then(|f| f.line.get(i).cloned()));
        (keys(i, &r), r)
    };
    let mut lines: Vec<(Vec<Value>, Vec<Value>)> = rows_of(&a).into_iter().enumerate().map(line).collect();
    lines.sort_by(|x, y| cmp_keys(&x.0, &y.0, orders));
    if let Some((line, _)) = &rest {
        let key = last(line)?;
        if lines.last().is_some_and(|l| cmp_keys(&l.0, &key, orders) == Ordering::Greater) {
            return None;
        }
    }
    let next = if onwards.is_some() { lines.iter_mut().filter_map(|(_, r)| r.pop()).collect() } else { Vec::new() };
    let sorted = Array::new(a.rows, a.cols, lines.into_iter().flat_map(|(_, r)| r).collect())?;
    if let Some(f) = onwards {
        return Some(sorted.and_on(false, f.count, next));
    }
    let sorted = with_rest(Value::from(sorted), rest);
    Some(as_array(&sorted).into_owned())
}

fn sort(args: &[Arg], ctx: &mut dyn Ctx) -> R<Value> {
    let a = arr_arg(args, 0)?;
    let by_col = opt_bool(args, 3, false)?;
    let a = if by_col { a.transpose() } else { a };
    let a = if by_one(&a) { ended(a)? } else { a };
    let idx = if has(args, 1) { int_list(&arg(args, 1)?.value)? } else { vec![1] };
    let ord = if has(args, 2) { int_list(&arg(args, 2)?.value)? } else { vec![1] };
    if idx.is_empty() || idx.iter().any(|&i| i < 1 || i as usize > a.all_cols()) || ord.iter().any(|&o| o != 1 && o != -1) {
        return Err(CellError::Value);
    }
    if ord.len() > 1 && ord.len() != idx.len() {
        return Err(CellError::Value);
    }
    let orders: Vec<i64> = (0..idx.len()).map(|i| *ord.get(i).or(ord.first()).unwrap_or(&1)).collect();
    let keys = |r: &[Value]| -> Vec<Value> { idx.iter().map(|&i| r.get(i as usize - 1).or(r.last()).cloned().unwrap_or(Value::Empty)).collect() };
    let sorted = |a: Array| sorted_lines(a, &orders, |_, r| keys(r), |line| Some(keys(line)));
    let out = match sorted(a.clone()) {
        Some(out) => out,
        // The rows that are alike come between others. The cells show those that hold something.
        None if ctx.shown() => sorted(Array { further: None, ..a }).ok_or(CellError::Calc)?,
        None => sorted(ended(a)?).ok_or(CellError::Calc)?,
    };
    Ok(Value::from(if by_col { out.transpose() } else { out }))
}

fn sortby(args: &[Arg], ctx: &mut dyn Ctx) -> R<Value> {
    let a = arr_arg(args, 0)?;
    let mut keys: Vec<Array> = Vec::new();
    let mut orders: Vec<i64> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        keys.push(arr_arg(args, i)?);
        let o = if has(args, i + 1) { num(args, i + 1)?.trunc() as i64 } else { 1 };
        if o != 1 && o != -1 {
            return Err(CellError::Value);
        }
        orders.push(o);
        i += 2;
    }
    let by_rows = of_rows(keys.first().ok_or(CellError::Value)?, &a)?;
    if keys.iter().any(|k| of_rows(k, &a) != Ok(by_rows)) {
        return Err(CellError::Value);
    }
    let whole = |x: Array| if by_one(&x) { ended(x) } else { Ok(x) };
    let turned = |x: Array| if by_rows { x } else { x.transpose() };
    let keys = keys.into_iter().map(|k| whole(turned(k))).collect::<R<Vec<_>>>()?;
    let (base, keys) = in_step(whole(turned(a))?, keys)?;
    let sorted = |base: Array, keys: &[Array]| {
        let key = |i: usize, _: &[Value]| keys.iter().map(|k| k.data.get(i).cloned().unwrap_or(Value::Empty)).collect();
        let last = |_: &[Value]| keys.iter().map(|k| k.further.as_ref()?.line.first().cloned()).collect();
        sorted_lines(base, &orders, key, last)
    };
    let out = match sorted(base.clone(), &keys) {
        Some(out) => out,
        None if ctx.shown() => sorted(Array { further: None, ..base }, &keys).ok_or(CellError::Calc)?,
        None => sorted(ended(base)?, &keys.into_iter().map(ended).collect::<R<Vec<_>>>()?).ok_or(CellError::Calc)?,
    };
    Ok(Value::from(if by_rows { out } else { out.transpose() }))
}

fn unique(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let a = arr_arg(args, 0)?;
    let by_col = opt_bool(args, 1, false)?;
    let once = opt_bool(args, 2, false)?;
    let mut base = if by_col { a.transpose() } else { a };
    if base.further.as_ref().is_some_and(|f| f.by_one) {
        base = ended(base)?;
    }
    let rest = take_rest(&mut base);
    let mut lines = rows_of(&base);
    // What each line goes on with is the end of it.
    let onwards = base.further.take().filter(|f| f.is_known());
    if let Some(f) = &onwards {
        lines.iter_mut().zip(&f.line).for_each(|(l, v)| l.push(v.clone()));
    }
    let mut counts: HashMap<RowKey, usize> = HashMap::new();
    for l in &lines {
        *counts.entry(row_key(l)).or_insert(0) += 1;
    }
    if let Some((line, count)) = rest {
        *counts.entry(row_key(&line)).or_insert(0) += count;
        lines.push(line);
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for l in lines {
        let k = row_key(&l);
        let c = counts.get(&k).copied().unwrap_or(0);
        if once && c != 1 {
            continue;
        }
        if seen.insert(k) {
            out.push(l);
        }
    }
    if out.is_empty() {
        return Err(CellError::Calc);
    }
    let further = onwards.map(|f| {
        let line = out.iter_mut().filter_map(Vec::pop).collect();
        Box::new(Further { line, ..*f })
    });
    let found = from_rows(out, &Value::Empty)?;
    let found = Array { further, ..as_array(&found).into_owned() };
    Ok(Value::from(if by_col { found.transpose() } else { found }))
}

// ---------------------------------------------------------------------------------------------
// SEQUENCE / RANDARRAY

/// Result dimensions for SEQUENCE/RANDARRAY: blank means 1; 0 → `#CALC!`; negative → `#VALUE!`.
fn dims(args: &[Arg], ri: usize, ci: usize) -> R<(usize, usize)> {
    let r = if has(args, ri) { num(args, ri)?.trunc() } else { 1.0 };
    let c = if has(args, ci) { num(args, ci)?.trunc() } else { 1.0 };
    if r < 0.0 || c < 0.0 || !r.is_finite() || !c.is_finite() {
        return Err(CellError::Value);
    }
    if r == 0.0 || c == 0.0 {
        return Err(CellError::Calc);
    }
    if r > 1_048_576.0 || c > 16_384.0 || r * c > MAX_CELLS as f64 {
        return Err(CellError::Num);
    }
    Ok((r as usize, c as usize))
}

fn sequence(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let (r, c) = dims(args, 0, 1)?;
    let start = if has(args, 2) { num(args, 2)? } else { 1.0 };
    let step = if has(args, 3) { num(args, 3)? } else { 1.0 };
    let data = (0..r * c).map(|i| Value::number(start + step * i as f64)).collect();
    array_val(r, c, data)
}

fn randarray(args: &[Arg], ctx: &mut dyn Ctx) -> R<Value> {
    let (r, c) = dims(args, 0, 1)?;
    let lo = if has(args, 2) { num(args, 2)? } else { 0.0 };
    let hi = if has(args, 3) { num(args, 3)? } else { 1.0 };
    let whole = if has(args, 4) { opt_bool(args, 4, false)? } else { false };
    if lo > hi {
        return Err(CellError::Value);
    }
    let mut data = Vec::with_capacity(r * c);
    if whole {
        let (lo, hi) = (lo.ceil(), hi.floor());
        if lo > hi {
            return Err(CellError::Value);
        }
        for _ in 0..r * c {
            let x = (lo + (ctx.random() * (hi - lo + 1.0)).floor()).min(hi);
            data.push(Value::number(x));
        }
    } else {
        for _ in 0..r * c {
            data.push(Value::number(lo + ctx.random() * (hi - lo)));
        }
    }
    array_val(r, c, data)
}

// ---------------------------------------------------------------------------------------------
// VSTACK / HSTACK / TOROW / TOCOL / WRAPROWS / WRAPCOLS

fn vstack(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let arrays = (0..args.len()).map(|i| arr_arg(args, i)).collect::<R<Vec<_>>>()?;
    if arrays.iter().any(|a| a.known_further().is_some()) {
        fits_a_sheet(arrays.iter().map(Array::all_rows).sum())?;
    }
    stacked(arrays)
}

/// Arrays one below the other. Those past the widest of a row are `#N/A`.
fn stacked(arrays: Vec<Array>) -> R<Value> {
    // To the right they go on together; downwards the next one comes after the end.
    let along = Together::across(arrays.iter());
    let mut rows = Vec::new();
    let mut line = Vec::new();
    let mut total = 0usize;
    for a in arrays {
        let a = if goes_on(&a, true) { ended(a)? } else { a };
        total = total.saturating_add(a.rows.saturating_mul(along.cols.max(1)));
        if total > MAX_CELLS {
            return Err(CellError::Num);
        }
        let at = |r: usize, c: usize| a.value_at(r, c).unwrap_or(Value::Error(CellError::NA));
        rows.extend((0..a.rows).map(|r| (0..along.cols).map(|c| at(r, c)).collect::<Vec<_>>()));
        line.extend((0..a.rows).map(|r| at(r, along.cols)));
    }
    let v = from_rows(rows, &Value::Error(CellError::NA))?;
    Ok(match along.on {
        Some((_, 0)) => Value::from(Array { further: Some(Further::unknown(false)), ..as_array(&v).into_owned() }),
        Some((_, count)) => {
            Value::from(Array { further: Some(Box::new(Further { down: false, count, line, by_one: false })), ..as_array(&v).into_owned() })
        }
        None => v,
    })
}

fn hstack(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let arrays = (0..args.len()).map(|i| Ok(arr_arg(args, i)?.transpose())).collect::<R<Vec<_>>>()?;
    Ok(as_array(&stacked(arrays)?).transpose().into())
}

/// Flattened values for TOROW/TOCOL with the ignore filter applied, as a column.
fn flat_filtered(args: &[Arg]) -> R<Array> {
    let mut a = arr_arg(args, 0)?;
    let ignore = if has(args, 1) { num(args, 1)?.trunc() as i64 } else { 0 };
    if !(0..=3).contains(&ignore) {
        return Err(CellError::Value);
    }
    let by_col = opt_bool(args, 2, false)?;
    let kept = |v: &Value| match v {
        Value::Empty => ignore & 1 == 0,
        Value::Error(_) => ignore & 2 == 0,
        _ => true,
    };
    let mut rest = None;
    if let Some(f) = a.known_further() {
        if !f.by_one && !f.line.iter().any(kept) {
            a.further = None;
        } else if !f.by_one && f.line.len() == 1 {
            rest = Some((f.line.clone(), f.count));
            a.further = None;
        } else {
            a = ended(a)?;
        }
    }
    let a = if by_col { a.transpose() } else { a };
    let mut data: Vec<Value> = a.data.into_iter().filter(kept).collect();
    if let (true, Some((line, count))) = (data.is_empty(), &mut rest) {
        data.append(&mut line.clone());
        *count -= 1;
    }
    if data.is_empty() {
        return Err(CellError::Calc);
    }
    let flat = with_rest(array_val(data.len(), 1, data)?, rest);
    Ok(as_array(&flat).into_owned())
}

/// Whether an argument goes on past the rows and columns it holds.
fn any_goes_on(args: &[Arg]) -> bool {
    args.iter().any(|a| matches!(&a.value, Value::Array(a) if a.known_further().is_some()))
}

fn torow(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    Ok(flat_filtered(args)?.transpose().into())
}

fn tocol(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let v = flat_filtered(args)?;
    if any_goes_on(args) {
        fits_a_sheet(v.all_rows())?;
    }
    Ok(v.into())
}

fn wrap(args: &[Arg], rows: bool, shown: bool) -> R<Value> {
    let a = arr_arg(args, 0)?;
    if a.all_rows() != 1 && a.all_cols() != 1 {
        return Err(CellError::Value);
    }
    let n = num(args, 1)?.trunc();
    if n < 1.0 || !n.is_finite() {
        return Err(CellError::Num);
    }
    let pad = pad_arg(args, 2);
    if rows && any_goes_on(args) {
        fits_a_sheet(a.all_cols().div_ceil(n as usize))?;
    }
    let a = if shown { a } else { ended(a)? };
    let len = a.data.len();
    let n = (n as usize).min(len.max(1));
    let lines = len.div_ceil(n);
    let mut out = Vec::with_capacity(lines);
    for l in 0..lines {
        let mut line: Vec<Value> = a.data.iter().skip(l * n).take(n).cloned().collect();
        line.resize(n, pad.clone());
        out.push(line);
    }
    let v = from_rows(out, &pad)?;
    if !rows && let Value::Array(arr) = &v {
        return Ok(Value::from(arr.transpose()));
    }
    Ok(v)
}

fn wraprows(args: &[Arg], ctx: &mut dyn Ctx) -> R<Value> {
    wrap(args, true, ctx.shown())
}

fn wrapcols(args: &[Arg], ctx: &mut dyn Ctx) -> R<Value> {
    wrap(args, false, ctx.shown())
}

// ---------------------------------------------------------------------------------------------
// TAKE / DROP / CHOOSEROWS / CHOOSECOLS / EXPAND

/// Range of kept indices for TAKE (`take = true`) or DROP along an axis of length `len`.
fn span(len: usize, n: Option<i64>, take: bool) -> R<(usize, usize)> {
    let Some(n) = n else { return Ok((0, len)) };
    let k = (n.unsigned_abs() as usize).min(len);
    if take {
        if n == 0 {
            return Err(CellError::Calc);
        }
        Ok(if n > 0 { (0, k) } else { (len - k, len) })
    } else {
        let r = if n >= 0 { (k, len) } else { (0, len - k) };
        if r.0 >= r.1 {
            return Err(CellError::Calc);
        }
        Ok(r)
    }
}

fn take_drop(args: &[Arg], take: bool) -> R<Value> {
    let a = arr_arg(args, 0)?;
    let rows = span(a.all_rows(), opt_count(args, 1)?, take)?;
    let cols = span(a.all_cols(), opt_count(args, 2)?, take)?;
    part_of(&a, rows, cols)
}

/// The rows and columns of an array from the first numbers up to the second.
fn part_of(a: &Array, (r0, r1): (usize, usize), (c0, c1): (usize, usize)) -> R<Value> {
    let on = a.known_further();
    // Of those that are alike one is enough.
    let held = |from: usize, to: usize, own: usize, goes: bool| if goes { to.min(own.max(from + 1)) } else { to };
    let (r2, c2) = (held(r0, r1, a.rows, on.is_some_and(|f| f.down)), held(c0, c1, a.cols, on.is_some_and(|f| !f.down)));
    let rows = (r0..r2).map(|r| (c0..c2).map(|c| a.value_at(r, c).unwrap_or(Value::Empty)).collect()).collect();
    let part = from_rows(rows, &Value::Empty)?;
    let further = on.filter(|_| r2 < r1 || c2 < c1).map(|f| {
        let (from, to, count) = if f.down { (c0, c2, r1 - r2) } else { (r0, r2, c1 - c2) };
        Box::new(Further { down: f.down, count, line: f.line.iter().take(to).skip(from).cloned().collect(), by_one: f.by_one })
    });
    Ok(Value::from(Array { further, ..as_array(&part).into_owned() }))
}

fn take_fn(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    take_drop(args, true)
}

fn drop_fn(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    take_drop(args, false)
}

fn choose_lines(args: &[Arg], rows: bool) -> R<Value> {
    let a = arr_arg(args, 0)?;
    let base = if rows { a } else { a.transpose() };
    let onwards = base.known_further().filter(|f| !f.down);
    let (mut out, mut line) = (Vec::new(), Vec::new());
    for i in 1..args.len() {
        for k in int_list(&arg(args, i)?.value)? {
            let len = base.all_rows() as i64;
            let idx = if k > 0 && k <= len {
                k - 1
            } else if k < 0 && -k <= len {
                len + k
            } else {
                return Err(CellError::Value);
            };
            out.push((0..base.cols).map(|c| base.value_at(idx as usize, c).unwrap_or(Value::Empty)).collect());
            line.extend(onwards.and_then(|f| f.line.get(idx as usize)).cloned());
            if out.len().saturating_mul(base.cols) > MAX_CELLS {
                return Err(CellError::Num);
            }
        }
    }
    let chosen = from_rows(out, &Value::Empty)?;
    let further = onwards.map(|f| Box::new(Further { line, ..f.clone() }));
    let chosen = Array { further, ..as_array(&chosen).into_owned() };
    Ok(Value::from(if rows { chosen } else { chosen.transpose() }))
}

fn chooserows(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    choose_lines(args, true)
}

fn choosecols(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    choose_lines(args, false)
}

fn expand(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let a = arr_arg(args, 0)?;
    let (rows, cols) = (a.all_rows(), a.all_cols());
    let r = opt_count(args, 1)?.unwrap_or(rows as i64);
    let c = opt_count(args, 2)?.unwrap_or(cols as i64);
    if r < rows as i64 || c < cols as i64 {
        return Err(CellError::Value);
    }
    if r > 1_048_576 || c > 16_384 || (r as usize).saturating_mul(c as usize) > MAX_CELLS {
        return Err(CellError::Num);
    }
    let pad = pad_arg(args, 3);
    let (r, c) = (r as usize, c as usize);
    // Where it is no longer than it was, the rows that are alike stay so.
    let rest = a.known_further().filter(|f| f.down && !f.by_one && r == rows).map(|f| {
        let mut line = f.line.clone();
        line.resize(c, pad.clone());
        (line, f.count)
    });
    let held = if rest.is_some() { a.rows } else { r };
    let data = (0..held * c).map(|i| a.value_at(i / c, i % c).unwrap_or_else(|| pad.clone())).collect();
    Ok(with_rest(array_val(held, c, data)?, rest))
}

// ---------------------------------------------------------------------------------------------
// GROUPBY / PIVOTBY

#[derive(Clone, Copy, Debug, PartialEq)]
enum Agg {
    Sum,
    Average,
    Count,
    CountA,
    Max,
    Min,
    Product,
    Median,
    StdevS,
    StdevP,
    VarS,
    VarP,
}

fn parse_agg(v: &Value) -> R<Agg> {
    match v {
        Value::Error(e) => Err(*e),
        Value::Number(n) => Ok(match n.trunc() as i64 {
            1 | 101 => Agg::Average,
            2 | 102 => Agg::Count,
            3 | 103 => Agg::CountA,
            4 | 104 => Agg::Max,
            5 | 105 => Agg::Min,
            6 | 106 => Agg::Product,
            7 | 107 => Agg::StdevS,
            8 | 108 => Agg::StdevP,
            9 | 109 => Agg::Sum,
            10 | 110 => Agg::VarS,
            11 | 111 => Agg::VarP,
            12 => Agg::Median,
            _ => return Err(CellError::Value),
        }),
        Value::Text(t) => {
            let u = t.trim().to_ascii_uppercase();
            let u = u.strip_prefix("_XLFN.").unwrap_or(&u).to_string();
            Ok(match u.as_str() {
                "SUM" => Agg::Sum,
                "AVERAGE" => Agg::Average,
                "COUNT" => Agg::Count,
                "COUNTA" => Agg::CountA,
                "MAX" => Agg::Max,
                "MIN" => Agg::Min,
                "PRODUCT" => Agg::Product,
                "MEDIAN" => Agg::Median,
                "STDEV.S" | "STDEV" => Agg::StdevS,
                "STDEV.P" | "STDEVP" => Agg::StdevP,
                "VAR.S" | "VAR" => Agg::VarS,
                "VAR.P" | "VARP" => Agg::VarP,
                _ => return Err(CellError::Value),
            })
        }
        Value::Array(a) if a.data.len() == 1 => parse_agg(a.data.first().unwrap_or(&Value::Empty)),
        _ => Err(CellError::Value),
    }
}

fn aggregate(f: Agg, vals: &[&Value]) -> Value {
    if f == Agg::CountA {
        return Value::Number(vals.iter().filter(|v| !matches!(v, Value::Empty)).count() as f64);
    }
    let mut xs = Vec::new();
    for v in vals {
        match v {
            Value::Number(n) => xs.push(*n),
            Value::Error(e) if f != Agg::Count => return Value::Error(*e),
            _ => {}
        }
    }
    let n = xs.len() as f64;
    let sum: f64 = xs.iter().sum();
    let var = |ddof: f64| -> Value {
        if n - ddof <= 0.0 {
            return Value::Error(CellError::Div0);
        }
        let m = sum / n;
        Value::number(xs.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - ddof))
    };
    match f {
        Agg::Sum => Value::number(sum),
        Agg::Count => Value::Number(n),
        Agg::Average => {
            if xs.is_empty() {
                Value::Error(CellError::Div0)
            } else {
                Value::number(sum / n)
            }
        }
        Agg::Max => Value::number(if xs.is_empty() { 0.0 } else { xs.iter().copied().fold(f64::NEG_INFINITY, f64::max) }),
        Agg::Min => Value::number(if xs.is_empty() { 0.0 } else { xs.iter().copied().fold(f64::INFINITY, f64::min) }),
        Agg::Product => Value::number(if xs.is_empty() { 0.0 } else { xs.iter().product() }),
        Agg::Median => {
            if xs.is_empty() {
                return Value::Error(CellError::Num);
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            let m = xs.len() / 2;
            let v = if xs.len() % 2 == 1 {
                xs.get(m).copied().unwrap_or(0.0)
            } else {
                (xs.get(m - 1).copied().unwrap_or(0.0) + xs.get(m).copied().unwrap_or(0.0)) / 2.0
            };
            Value::number(v)
        }
        Agg::VarS => var(1.0),
        Agg::VarP => var(0.0),
        Agg::StdevS => match var(1.0) {
            Value::Number(x) => Value::number(x.sqrt()),
            o => o,
        },
        Agg::StdevP => match var(0.0) {
            Value::Number(x) => Value::number(x.sqrt()),
            o => o,
        },
        Agg::CountA => Value::Number(0.0),
    }
}

/// Shared input preparation for GROUPBY/PIVOTBY.
struct Prepared {
    /// Header text for each row field (or generated) when headers are shown.
    field_headers: Vec<Value>,
    value_headers: Vec<Value>,
    show_headers: bool,
    /// Indices of data rows that pass the filter.
    rows: Vec<usize>,
}

/// field_headers: 0 none, 1 present but hidden, 2 generate, 3 present and shown; missing =
/// automatic: headers when a column of values begins with a text that no text follows, shown when the
/// rows or the columns are grouped by several fields, or the results of several functions stand beside
/// one another.
fn prepare(fields: &[&Array], values: &Array, results: &Results, fh: Option<i64>, filter: Option<&Array>) -> R<Prepared> {
    let n = values.rows;
    for f in fields {
        if f.rows != n {
            return Err(CellError::Value);
        }
    }
    let text = |r: usize, c: usize| matches!(values.get(r, c), Some(Value::Text(_)));
    let named = n > 1 && (0..values.cols).any(|c| text(0, c) && !text(1, c));
    let mode = match fh {
        Some(m @ 0..=3) => m,
        Some(_) => return Err(CellError::Value),
        None => {
            let several = fields.iter().any(|f| f.cols > 1) || results.over.len() > 1;
            match named {
                true if several => 3,
                true => 1,
                false => 0,
            }
        }
    };
    let has_hdr = mode == 1 || mode == 3;
    let show = mode >= 2;
    let mut field_headers = Vec::new();
    let mut k = 0;
    for f in fields {
        for c in 0..f.cols {
            k += 1;
            field_headers.push(if has_hdr { f.get(0, c).cloned().unwrap_or(Value::Empty) } else { Value::from(format!("Field {k}")) });
        }
    }
    let value_headers = (0..values.cols)
        .map(|c| if has_hdr { values.get(0, c).cloned().unwrap_or(Value::Empty) } else { Value::from(format!("Value {}", c + 1)) })
        .collect();
    let start = usize::from(has_hdr);
    if filter.is_some_and(|f| f.data.len() != 1 && f.data.len() != n) {
        return Err(CellError::Value);
    }
    let mut rows = Vec::new();
    for r in start..n {
        if let Some(fa) = filter {
            let v = fa.data.get(if fa.data.len() == 1 { 0 } else { r }).cloned().unwrap_or(Value::Empty);
            if !truthy(&v)? {
                continue;
            }
        }
        rows.push(r);
    }
    Ok(Prepared { field_headers, value_headers, show_headers: show, rows })
}

/// What stands in a cell of the answer that has nothing in it: a text of no letters.
fn nothing() -> Value {
    Value::from("")
}

/// A line of the answer: the data rows it is of, and how many fields it names. One that names not all of
/// them is a total.
#[derive(Clone)]
struct Line {
    rows: Vec<usize>,
    named: usize,
}

impl Line {
    fn label(&self, fields: &Array, field: usize) -> Value {
        if self.named == 0 && field == 0 {
            return Value::from("Total");
        }
        let of = self.rows.first().filter(|_| field < self.named);
        of.and_then(|r| fields.get(*r, field)).cloned().unwrap_or_else(nothing)
    }
}

/// How data is grouped by the rows, or by the columns, of the answer.
struct Grouping<'a> {
    fields: &'a Array,
    /// 0 for no totals, 1 for the one of all, 2 for those of the first field too, and so on; below 0
    /// they stand before what they are of.
    totals: i64,
    /// The columns to sort by, from 1: those of the fields, then those of the values. Below 0 downwards.
    sort: Vec<i64>,
    /// Each field is sorted by itself, not within the ones before it.
    table: bool,
}

impl<'a> Grouping<'a> {
    fn new(fields: &'a Array, args: &[Arg], totals: usize, sort: usize, table: bool) -> R<Grouping<'a>> {
        let sort = match opt_arr(args, sort)? {
            Some(sort) => sort.data.iter().map(|n| to_int(n.to_number()?)).collect::<R<_>>()?,
            None => vec![1],
        };
        Ok(Grouping { fields, totals: opt_count(args, totals)?.unwrap_or(1), sort, table })
    }

    /// The groups that differ in these fields.
    fn split(&self, rows: &[usize], fields: std::ops::Range<usize>) -> Vec<Vec<usize>> {
        let mut places: HashMap<RowKey, usize> = HashMap::new();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for r in rows {
            let key: Vec<Value> = fields.clone().map(|c| self.fields.get(*r, c).cloned().unwrap_or(Value::Empty)).collect();
            let place = *places.entry(row_key(&key)).or_insert(groups.len());
            match groups.get_mut(place) {
                Some(group) => group.push(*r),
                None => groups.push(vec![*r]),
            }
        }
        groups
    }

    /// Those of some data rows that are in the group a line is a part of: of all of them, the ones that
    /// have the line's fields but its last.
    fn in_the_group_of(&self, line: &Line, among: &[usize]) -> Vec<usize> {
        let Some(own) = line.rows.first().map(|r| self.group_key(line, *r)) else { return Vec::new() };
        among.iter().copied().filter(|r| self.group_key(line, *r) == own).collect()
    }

    /// What a data row has in the fields of the group that a line is a part of.
    fn group_key(&self, line: &Line, row: usize) -> RowKey {
        row_key(&(0..line.named.saturating_sub(1)).map(|c| self.fields.get(row, c).cloned().unwrap_or(Value::Empty)).collect::<Vec<_>>())
    }

    /// The number, in `groups`, of the group that a line is a part of.
    fn group_of(&self, line: &Line, groups: &mut HashMap<(usize, RowKey), usize>) -> usize {
        let key = line.rows.first().map(|r| self.group_key(line, *r)).unwrap_or_default();
        let next = groups.len();
        *groups.entry((line.named.saturating_sub(1), key)).or_insert(next)
    }

    /// The lines in their order, each of `cells` cells. `value` works out one of the results `of` a group for some
    /// data rows.
    fn lines(&self, rows: Vec<usize>, of: &[(usize, usize)], cells: usize, value: &mut dyn FnMut(&[usize], (usize, usize)) -> Value) -> R<Vec<Line>> {
        let (width, values) = (self.fields.cols, of.len());
        let column = |n: i64| n.unsigned_abs() as usize;
        let by_value = self.sort.iter().copied().find(|n| column(*n) > width);
        let wrong = |(i, n): (usize, &i64)| *n == 0 || column(*n) > width + values || self.sort.iter().skip(i + 1).any(|m| column(*m) == column(*n));
        if self.sort.iter().enumerate().any(wrong)
            || (by_value.is_some() && self.sort.len() > 1)
            || column(self.totals) > if self.table { 1 } else { width }
        {
            return Err(CellError::Value);
        }
        enum Step {
            Total(Line),
            Group(Line),
        }
        let mut out = Vec::new();
        let mut steps = vec![Step::Group(Line { rows, named: 0 })];
        while let Some(step) = steps.pop() {
            let line = match step {
                Step::Group(line) if line.named < width => line,
                Step::Total(line) | Step::Group(line) => {
                    out.push(line);
                    if out.len().saturating_mul(cells) > MAX_CELLS {
                        return Err(CellError::Num);
                    }
                    continue;
                }
            };
            let named = if self.table { width } else { line.named + 1 };
            let fields = line.named..named;
            // The fields to sort by first, then the others upwards.
            let mut orders: Vec<(usize, i64)> = self.sort.iter().map(|n| (column(*n) - 1, n.signum())).filter(|(c, _)| fields.contains(c)).collect();
            orders.extend(fields.clone().filter(|c| !self.sort.iter().any(|n| column(*n) == c + 1)).map(|c| (c, 1)));
            let mut groups: Vec<(Value, Vec<usize>)> = self
                .split(&line.rows, fields)
                .into_iter()
                .map(|rows| (by_value.and_then(|n| of.get(column(n) - 1 - width)).map_or(Value::Empty, |of| value(&rows, *of)), rows))
                .collect();
            let key = |rows: &[usize]| -> Vec<Value> {
                orders.iter().map(|(c, _)| rows.first().and_then(|r| self.fields.get(*r, *c)).cloned().unwrap_or(Value::Empty)).collect()
            };
            let signs: Vec<i64> = orders.iter().map(|(_, sign)| *sign).collect();
            groups.sort_by(|(a, x), (b, y)| {
                let values = cmp_keys(std::slice::from_ref(a), std::slice::from_ref(b), &[by_value.map_or(1, i64::signum)]);
                values.then_with(|| cmp_keys(&key(x), &key(y), &signs))
            });
            let total = column(self.totals) > line.named;
            if total && self.totals > 0 {
                steps.push(Step::Total(line.clone()));
            }
            steps.extend(groups.into_iter().rev().map(|(_, rows)| Step::Group(Line { rows, named })));
            if total && self.totals < 0 {
                steps.push(Step::Total(line));
            }
        }
        Ok(out)
    }
}

fn opt_arr(args: &[Arg], i: usize) -> R<Option<Array>> {
    if has(args, i) { Ok(Some(arr_arg(args, i)?)) } else { Ok(None) }
}

fn groupby(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let f = parse_agg(&arg(args, 2)?.value)?;
    groupby_by(args, None, &mut |_, vs, _| aggregate(f, vs))
}

/// What aggregates one value column of one group by the function of that number. The last argument
/// gives the column of values that they are a part of, for a function that takes two.
pub type Aggregate<'a> = dyn FnMut(usize, &[&Value], &mut dyn FnMut() -> Value) -> Value + 'a;

/// Functions given together, each with what names it in the answer: their results stand beside one
/// another, or each below the one before it.
pub struct Several {
    pub names: Vec<Vec<Value>>,
    pub down: bool,
}

/// GROUPBY with its `function` (argument 3, not read) given as `agg`: the evaluator's path for a LAMBDA
/// or a bare function name (`SUM`), or for `several` of them.
pub fn groupby_with(args: &[Arg], several: Option<&Several>, agg: &mut Aggregate) -> Value {
    groupby_by(args, several, agg).unwrap_or_else(Value::Error)
}

/// PIVOTBY with its `function` (argument 4, not read) given as `agg` (see [`groupby_with`]).
pub fn pivotby_with(args: &[Arg], several: Option<&Several>, agg: &mut Aggregate) -> Value {
    pivotby_by(args, several, agg).unwrap_or_else(Value::Error)
}

/// The results for a group, each of one function and one column of values, and where they stand.
struct Results<'a> {
    of: Vec<(usize, usize)>,
    /// How many stand beside one another: all, or one in each line of the group.
    wide: usize,
    /// What names the functions over their columns, or before their lines.
    over: &'a [Vec<Value>],
    before: &'a [Vec<Value>],
}

impl<'a> Results<'a> {
    /// One function is for every column of values, several are for the one there is, or each is for the
    /// column at its own place.
    fn new(several: Option<&'a Several>, columns: usize) -> R<Self> {
        let functions = several.map_or(1, |s| s.names.len());
        let of: Vec<(usize, usize)> = match (functions, columns) {
            (1, _) => (0..columns).map(|c| (0, c)).collect(),
            (_, 1) => (0..functions).map(|f| (f, 0)).collect(),
            _ if functions == columns => (0..functions).map(|f| (f, f)).collect(),
            _ => return Err(CellError::Value),
        };
        Ok(match several {
            Some(Several { names, down: true }) => Results { of, wide: 1, over: &[], before: names },
            Some(Several { names, down: false }) => Results { wide: of.len(), of, over: names, before: &[] },
            None => Results { wide: of.len(), of, over: &[], before: &[] },
        })
    }

    /// The lines of a group: what names each, and its results.
    fn lines(&self) -> impl Iterator<Item = (&[Value], &[(usize, usize)])> {
        self.of.chunks(self.wide.max(1)).map(|of| (of.first().and_then(|(f, _)| self.before.get(*f)).map_or(&[][..], Vec::as_slice), of))
    }

    /// The rows that name the function of each result.
    fn names(&self) -> Vec<Vec<Value>> {
        let name = |f: usize, row: usize| self.over.get(f).and_then(|names| names.get(row)).cloned().unwrap_or_else(nothing);
        (0..self.over.first().map_or(0, Vec::len)).map(|row| self.of.iter().map(|(f, _)| name(*f, row)).collect()).collect()
    }

    /// The names of the columns of values, over the results of a line.
    fn headers(&self, of_values: &[Value]) -> Vec<Value> {
        self.of.iter().take(self.wide).map(|(_, c)| of_values.get(*c).cloned().unwrap_or(Value::Empty)).collect()
    }

    /// The cells before those of the results.
    fn lead(&self, fields: &[Value]) -> Vec<Value> {
        fields.iter().cloned().chain(self.before.iter().take(1).flatten().map(|_| nothing())).collect()
    }

    /// How many cells name a line of the results, and how many lines there are of each group.
    fn named_by(&self) -> usize {
        self.before.first().map_or(0, Vec::len)
    }

    fn each(&self) -> usize {
        self.of.len().div_ceil(self.wide.max(1))
    }
}

/// `agg` for the function and the column of values of a result, and some data rows, which are a part of
/// `whole`; nothing for no rows.
fn worked_out(values: &Array, agg: &mut Aggregate, rows: &[usize], (f, c): (usize, usize), whole: &mut dyn FnMut() -> Value) -> Value {
    if rows.is_empty() {
        return nothing();
    }
    let of: Vec<&Value> = rows.iter().filter_map(|r| values.get(*r, c)).collect();
    agg(f, &of, whole)
}

/// The values of a column in some data rows.
fn in_rows(values: &Array, rows: &[usize], c: usize) -> Value {
    Array::column(rows.iter().filter_map(|r| values.get(*r, c)).cloned().collect()).into()
}

fn groupby_by(args: &[Arg], several: Option<&Several>, agg: &mut Aggregate) -> R<Value> {
    let rf = arr_arg(args, 0)?;
    let vals = arr_arg(args, 1)?;
    let fh = opt_count(args, 3)?;
    let filter = opt_arr(args, 6)?;
    let table = match opt_count(args, 7)?.unwrap_or(0) {
        0 => false,
        1 => true,
        _ => return Err(CellError::Value),
    };
    let grouping = Grouping::new(&rf, args, 4, 5, table)?;
    let results = Results::new(several, vals.cols)?;
    let p = prepare(&[&rf], &vals, &results, fh, filter.as_ref())?;
    if p.rows.is_empty() {
        return Err(CellError::Calc);
    }
    let mut all: Vec<Option<Value>> = vec![None; vals.cols];
    let mut of_all = |c: usize| all.get_mut(c).map_or(Value::Empty, |all| all.get_or_insert_with(|| in_rows(&vals, &p.rows, c)).clone());
    let mut value = |rows: &[usize], of: (usize, usize)| worked_out(&vals, agg, rows, of, &mut || of_all(of.1));
    let wide = rf.cols + results.named_by() + results.wide;
    let lines = grouping.lines(p.rows.clone(), &results.of, wide.saturating_mul(results.each()), &mut value)?;
    let mut out = Vec::with_capacity(lines.len() + 2);
    out.extend(results.names().into_iter().map(|names| [vec![nothing(); rf.cols], names].concat()));
    if p.show_headers {
        out.push([results.lead(&p.field_headers), results.headers(&p.value_headers)].concat());
    }
    for line in lines {
        for (name, of) in results.lines() {
            let labels = (0..rf.cols).map(|c| line.label(&rf, c)).chain(name.iter().cloned());
            out.push(labels.chain(of.iter().map(|of| value(&line.rows, *of))).collect());
        }
    }
    from_rows(out, &nothing())
}

fn pivotby(args: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let f = parse_agg(&arg(args, 3)?.value)?;
    pivotby_by(args, None, &mut |_, vs, _| aggregate(f, vs))
}

fn pivotby_by(args: &[Arg], several: Option<&Several>, agg: &mut Aggregate) -> R<Value> {
    let rf = arr_arg(args, 0)?;
    let cf = arr_arg(args, 1)?;
    let vals = arr_arg(args, 2)?;
    let fh = opt_count(args, 4)?;
    let filter = opt_arr(args, 9)?;
    let relative_to = opt_count(args, 10)?.unwrap_or(0);
    if !(0..=4).contains(&relative_to) {
        return Err(CellError::Value);
    }
    let (by_row, by_column) = (Grouping::new(&rf, args, 5, 6, false)?, Grouping::new(&cf, args, 7, 8, false)?);
    let results = Results::new(several, vals.cols)?;
    let p = prepare(&[&rf, &cf], &vals, &results, fh, filter.as_ref())?;
    if p.rows.is_empty() {
        return Err(CellError::Calc);
    }
    let mut all: Vec<Option<Value>> = vec![None; vals.cols];
    let mut of_all = |c: usize| all.get_mut(c).map_or(Value::Empty, |all| all.get_or_insert_with(|| in_rows(&vals, &p.rows, c)).clone());
    let mut value = |rows: &[usize], of: (usize, usize)| worked_out(&vals, agg, rows, of, &mut || of_all(of.1));
    let (named_by, names) = (rf.cols + results.named_by(), results.names());
    let rows = by_row.lines(p.rows.clone(), &results.of, (named_by + results.wide).saturating_mul(results.each()), &mut value)?;
    let cols = by_column.lines(p.rows.clone(), &results.of, results.wide, &mut value)?;
    let wide = cols.len().saturating_mul(results.wide).saturating_add(named_by);
    let high = rows.len().saturating_mul(results.each()).saturating_add(cf.cols + names.len() + 2);
    if high.saturating_mul(wide) > MAX_CELLS {
        return Err(CellError::Num);
    }
    let lead = || results.lead(&vec![nothing(); rf.cols]);
    let for_each_column = |cells: &[Value]| cols.iter().flat_map(|_| cells).cloned().collect::<Vec<_>>();
    let mut out: Vec<Vec<Value>> = Vec::with_capacity(rows.len() + cf.cols + 3);
    let (row_headers, column_headers) = p.field_headers.split_at(rf.cols.min(p.field_headers.len()));
    if p.show_headers {
        // The names of the fields of the columns stand over the first of them.
        let names: Vec<String> = column_headers.iter().map(|h| h.to_text()).collect::<R<_>>()?;
        out.push([lead(), vec![Value::from(names.join(","))]].concat());
    }
    for field in 0..cf.cols {
        let labels = cols.iter().flat_map(|line| std::iter::repeat_n(line.label(&cf, field), results.wide));
        out.push(lead().into_iter().chain(labels).collect());
    }
    out.extend(names.iter().map(|names| lead().into_iter().chain(for_each_column(names)).collect()));
    if p.show_headers {
        out.push(results.lead(row_headers).into_iter().chain(for_each_column(&results.headers(&p.value_headers))).collect());
    }
    // The columns each data row counts in.
    let mut counts_in: HashMap<usize, Vec<usize>> = HashMap::new();
    for (c, line) in cols.iter().enumerate() {
        line.rows.iter().for_each(|r| counts_in.entry(*r).or_default().push(c));
    }
    // What the values of a cell are a part of, for each group of its line and of its column, is put together once.
    let mut wholes: HashMap<(usize, usize, usize), Value> = HashMap::new();
    let (mut row_groups, mut column_groups) = (HashMap::new(), HashMap::new());
    let column_group: Vec<usize> = cols.iter().map(|line| by_column.group_of(line, &mut column_groups)).collect();
    for line in rows {
        if matches!(relative_to, 1 | 3) {
            wholes.clear();
        }
        let row_group = by_row.group_of(&line, &mut row_groups);
        let mut cells: Vec<Vec<usize>> = vec![Vec::new(); cols.len()];
        for r in &line.rows {
            for c in counts_in.get(r).into_iter().flatten() {
                if let Some(cell) = cells.get_mut(*c) {
                    cell.push(*r);
                }
            }
        }
        for (name, of) in results.lines() {
            let mut row: Vec<Value> = (0..rf.cols).map(|c| line.label(&rf, c)).chain(name.iter().cloned()).collect();
            for (at, (cell, column)) in cells.iter().zip(&cols).enumerate() {
                // What a value is a part of: its column, its row, everything, or its row or its column
                // among those of the group that its column or its row is in.
                let key = match relative_to {
                    0 => (0, at),
                    3 => (0, column_group.get(at).copied().unwrap_or(0)),
                    4 => (row_group, at),
                    _ => (0, 0),
                };
                let mut whole = |c: usize| {
                    let whole = wholes.entry((key.0, key.1, c)).or_insert_with(|| match relative_to {
                        0 => in_rows(&vals, &column.rows, c),
                        1 => in_rows(&vals, &line.rows, c),
                        2 => in_rows(&vals, &p.rows, c),
                        3 => in_rows(&vals, &by_column.in_the_group_of(column, &line.rows), c),
                        _ => in_rows(&vals, &by_row.in_the_group_of(&line, &column.rows), c),
                    });
                    whole.clone()
                };
                row.extend(of.iter().map(|of| worked_out(&vals, agg, cell, *of, &mut || whole(of.1))));
            }
            out.push(row);
        }
    }
    from_rows(out, &nothing())
}

pub(crate) fn specs() -> Vec<FnSpec> {
    vec![
        f!(
            "FILTER",
            2,
            3,
            Lookup,
            A,
            "FILTER(array, include, [if_empty])",
            "Keeps the rows or columns of an array whose include flag is TRUE.",
            filter
        ),
        f!(
            "SORT",
            1,
            4,
            Lookup,
            A,
            "SORT(array, [sort_index], [sort_order], [by_col])",
            "Sorts the rows (or columns) of an array by one or more of its columns.",
            sort
        ),
        f!(
            "SORTBY",
            2,
            VAR,
            Lookup,
            A,
            "SORTBY(array, by_array1, [sort_order1], ...)",
            "Sorts an array by the values of other arrays of matching size.",
            sortby
        ),
        f!("UNIQUE", 1, 3, Lookup, A, "UNIQUE(array, [by_col], [exactly_once])", "Returns the distinct rows or columns of an array.", unique),
        f!("SEQUENCE", 1, 4, MathTrig, A, "SEQUENCE(rows, [columns], [start], [step])", "Builds an array of evenly stepped numbers.", sequence),
        f!(volatile;
            "RANDARRAY",
            0,
            5,
            MathTrig,
            A,
            "RANDARRAY([rows], [columns], [min], [max], [whole_number])",
            "Builds an array of random numbers in a range.",
            randarray
        ),
        f!("VSTACK", 1, VAR, Lookup, A, "VSTACK(array1, [array2], ...)", "Stacks arrays on top of each other.", vstack),
        f!("HSTACK", 1, VAR, Lookup, A, "HSTACK(array1, [array2], ...)", "Places arrays side by side.", hstack),
        f!(
            "TOROW",
            1,
            3,
            Lookup,
            A,
            "TOROW(array, [ignore], [scan_by_column])",
            "Flattens an array into a single row, optionally skipping blanks or errors.",
            torow
        ),
        f!(
            "TOCOL",
            1,
            3,
            Lookup,
            A,
            "TOCOL(array, [ignore], [scan_by_column])",
            "Flattens an array into a single column, optionally skipping blanks or errors.",
            tocol
        ),
        f!(
            "WRAPROWS",
            2,
            3,
            Lookup,
            A,
            "WRAPROWS(vector, wrap_count, [pad_with])",
            "Breaks a row or column into rows of the given length.",
            wraprows
        ),
        f!(
            "WRAPCOLS",
            2,
            3,
            Lookup,
            A,
            "WRAPCOLS(vector, wrap_count, [pad_with])",
            "Breaks a row or column into columns of the given length.",
            wrapcols
        ),
        f!("TAKE", 2, 3, Lookup, A, "TAKE(array, rows, [columns])", "Keeps rows or columns from the start (or end) of an array.", take_fn),
        f!("DROP", 2, 3, Lookup, A, "DROP(array, rows, [columns])", "Removes rows or columns from the start (or end) of an array.", drop_fn),
        f!(
            "CHOOSEROWS",
            2,
            VAR,
            Lookup,
            A,
            "CHOOSEROWS(array, row_num1, [row_num2], ...)",
            "Picks rows of an array by position (negative counts from the end).",
            chooserows
        ),
        f!(
            "CHOOSECOLS",
            2,
            VAR,
            Lookup,
            A,
            "CHOOSECOLS(array, col_num1, [col_num2], ...)",
            "Picks columns of an array by position (negative counts from the end).",
            choosecols
        ),
        f!(
            "EXPAND",
            2,
            4,
            Lookup,
            A,
            "EXPAND(array, rows, [columns], [pad_with])",
            "Grows an array to the given size, filling new cells with a pad value.",
            expand
        ),
        f!(
            "GROUPBY",
            3,
            8,
            Lookup,
            A,
            "GROUPBY(row_fields, values, function, [field_headers], [total_depth], [sort_order], [filter_array], [field_relationship])",
            "Groups rows by key fields and aggregates the values of each group.",
            groupby
        ),
        f!(
            "PIVOTBY",
            4,
            11,
            Lookup,
            A,
            "PIVOTBY(row_fields, col_fields, values, function, [field_headers], [row_total_depth], [row_sort_order], [col_total_depth], [col_sort_order], [filter_array], [relative_to])",
            "Builds a summary table grouping values by row and column fields.",
            pivotby
        ),
    ]
}

#[cfg(test)]
mod tests {
    use kition_sheet_core::{CellError, Value};

    use crate::util::testutil::*;

    fn grid() -> Value {
        arr(vec![vec![tv("b"), nv(2.0), nv(20.0)], vec![tv("a"), nv(3.0), nv(10.0)], vec![tv("c"), nv(1.0), nv(30.0)]])
    }

    #[test]
    fn filter() {
        let inc = arr(vec![vec![Value::Bool(true)], vec![Value::Bool(false)], vec![Value::Bool(true)]]);
        let r = ev("FILTER", vec![rf(grid()), av(inc)]);
        assert_eq!(rows_of(&r), vec![vec![tv("b"), nv(2.0), nv(20.0)], vec![tv("c"), nv(1.0), nv(30.0)]]);
        let r = ev("FILTER", vec![rf(grid()), av(col(&[0.0, 1.0, 0.0]))]);
        assert_eq!(rows_of(&r), vec![vec![tv("a"), nv(3.0), nv(10.0)]]);
        let r = ev("FILTER", vec![rf(grid()), av(row(&[1.0, 0.0, 1.0]))]);
        assert_eq!(rows_of(&r).first().unwrap(), &vec![tv("b"), nv(20.0)]);
        is_err(ev("FILTER", vec![rf(grid()), av(col(&[0.0, 0.0, 0.0]))]), CellError::Calc);
        is_text(ev("FILTER", vec![rf(grid()), av(col(&[0.0, 0.0, 0.0])), t("none")]), "none");
        is_err(ev("FILTER", vec![rf(grid()), av(col(&[1.0, 0.0]))]), CellError::Value);
        let errinc = arr(vec![vec![nv(1.0)], vec![Value::Error(CellError::Div0)], vec![nv(1.0)]]);
        is_err(ev("FILTER", vec![rf(grid()), av(errinc)]), CellError::Div0);
    }

    #[test]
    fn sort() {
        let r = ev("SORT", vec![rf(grid())]);
        assert_eq!(rows_of(&r).iter().map(|l| l[0].clone()).collect::<Vec<_>>(), vec![tv("a"), tv("b"), tv("c")]);
        let r = ev("SORT", vec![rf(grid()), n(2.0), n(-1.0)]);
        assert_eq!(rows_of(&r).iter().map(|l| l[1].clone()).collect::<Vec<_>>(), vec![nv(3.0), nv(2.0), nv(1.0)]);
        let r = ev("SORT", vec![av(row(&[3.0, 1.0, 2.0])), n(1.0), n(1.0), b(true)]);
        assert_eq!(rows_of(&r), vec![vec![nv(1.0), nv(2.0), nv(3.0)]]);
        is_err(ev("SORT", vec![rf(grid()), n(4.0)]), CellError::Value);
        is_err(ev("SORT", vec![rf(grid()), n(1.0), n(2.0)]), CellError::Value);
        let mixed = arr(vec![vec![tv("x")], vec![nv(5.0)], vec![Value::Bool(true)], vec![nv(-1.0)]]);
        assert_eq!(rows_of(&ev("SORT", vec![av(mixed)])), vec![vec![nv(-1.0)], vec![nv(5.0)], vec![tv("x")], vec![Value::Bool(true)]]);
        // Multiple keys.
        let m = arr(vec![vec![nv(1.0), nv(2.0)], vec![nv(1.0), nv(1.0)], vec![nv(0.0), nv(5.0)]]);
        let r = ev("SORT", vec![av(m), av(row(&[1.0, 2.0])), av(row(&[1.0, -1.0]))]);
        assert_eq!(rows_of(&r), vec![vec![nv(0.0), nv(5.0)], vec![nv(1.0), nv(2.0)], vec![nv(1.0), nv(1.0)]]);
    }

    #[test]
    fn sortby() {
        let r = ev("SORTBY", vec![av(col(&[1.0, 2.0, 3.0])), av(col(&[30.0, 10.0, 20.0]))]);
        assert_eq!(rows_of(&r), vec![vec![nv(2.0)], vec![nv(3.0)], vec![nv(1.0)]]);
        let r = ev("SORTBY", vec![av(col(&[1.0, 2.0, 3.0])), av(col(&[30.0, 10.0, 20.0])), n(-1.0)]);
        assert_eq!(rows_of(&r), vec![vec![nv(1.0)], vec![nv(3.0)], vec![nv(2.0)]]);
        let r = ev("SORTBY", vec![av(row(&[1.0, 2.0])), av(row(&[2.0, 1.0]))]);
        assert_eq!(rows_of(&r), vec![vec![nv(2.0), nv(1.0)]]);
        is_err(ev("SORTBY", vec![av(col(&[1.0, 2.0, 3.0])), av(col(&[1.0, 2.0]))]), CellError::Value);
        is_err(ev("SORTBY", vec![av(col(&[1.0, 2.0])), av(col(&[1.0, 2.0])), n(0.0)]), CellError::Value);
    }

    #[test]
    fn unique() {
        let v = arr(vec![vec![tv("a")], vec![tv("B")], vec![tv("A")], vec![tv("c")], vec![tv("b")]]);
        assert_eq!(rows_of(&ev("UNIQUE", vec![av(v.clone())])), vec![vec![tv("a")], vec![tv("B")], vec![tv("c")]]);
        assert_eq!(rows_of(&ev("UNIQUE", vec![av(v.clone()), b(false), b(true)])), vec![vec![tv("c")]]);
        assert_eq!(rows_of(&ev("UNIQUE", vec![av(row(&[1.0, 2.0, 1.0])), b(true)])), vec![vec![nv(1.0), nv(2.0)]]);
        is_err(ev("UNIQUE", vec![av(col(&[1.0, 1.0])), b(false), b(true)]), CellError::Calc);
        let m = arr(vec![vec![nv(1.0), nv(2.0)], vec![nv(1.0), nv(2.0)], vec![nv(1.0), nv(3.0)]]);
        assert_eq!(rows_of(&ev("UNIQUE", vec![av(m)])).len(), 2);
    }

    #[test]
    fn sequence_and_rand() {
        assert_eq!(rows_of(&ev("SEQUENCE", vec![n(3.0)])), vec![vec![nv(1.0)], vec![nv(2.0)], vec![nv(3.0)]]);
        assert_eq!(rows_of(&ev("SEQUENCE", vec![n(2.0), n(2.0), n(0.0), n(5.0)])), vec![vec![nv(0.0), nv(5.0)], vec![nv(10.0), nv(15.0)]]);
        assert_eq!(rows_of(&ev("SEQUENCE", vec![empty(), n(3.0)])), vec![vec![nv(1.0), nv(2.0), nv(3.0)]]);
        is_err(ev("SEQUENCE", vec![n(0.0)]), CellError::Calc);
        is_err(ev("SEQUENCE", vec![n(-1.0)]), CellError::Value);
        is_err(ev("SEQUENCE", vec![n(1e6), n(1e6)]), CellError::Num);
        is_err(ev("SEQUENCE", vec![t("x")]), CellError::Value);
        let r = ev("RANDARRAY", vec![n(3.0), n(4.0), n(1.0), n(6.0), b(true)]);
        let rows = rows_of(&r);
        assert_eq!((rows.len(), rows[0].len()), (3, 4));
        for v in rows.iter().flatten() {
            let x = v.as_f64().unwrap();
            assert!((1.0..=6.0).contains(&x) && x.fract() == 0.0);
        }
        let x = ev("RANDARRAY", vec![]);
        assert!(x.as_f64().is_some_and(|x| (0.0..1.0).contains(&x)) || matches!(x, Value::Array(_)));
        is_err(ev("RANDARRAY", vec![n(1.0), n(1.0), n(5.0), n(1.0)]), CellError::Value);
        assert!(crate::lookup("RANDARRAY").unwrap().volatile);
    }

    #[test]
    fn stacking() {
        let r = ev("VSTACK", vec![av(row(&[1.0, 2.0])), av(row(&[3.0]))]);
        assert_eq!(rows_of(&r), vec![vec![nv(1.0), nv(2.0)], vec![nv(3.0), Value::Error(CellError::NA)]]);
        let r = ev("HSTACK", vec![av(col(&[1.0, 2.0])), n(3.0)]);
        assert_eq!(rows_of(&r), vec![vec![nv(1.0), nv(3.0)], vec![nv(2.0), Value::Error(CellError::NA)]]);
        let m = arr(vec![vec![nv(1.0), Value::Empty], vec![Value::Error(CellError::Div0), nv(4.0)]]);
        assert_eq!(rows_of(&ev("TOROW", vec![av(m.clone())])).first().unwrap().len(), 4);
        assert_eq!(rows_of(&ev("TOROW", vec![av(m.clone()), n(1.0)])), vec![vec![nv(1.0), Value::Error(CellError::Div0), nv(4.0)]]);
        assert_eq!(rows_of(&ev("TOCOL", vec![av(m.clone()), n(3.0)])), vec![vec![nv(1.0)], vec![nv(4.0)]]);
        assert_eq!(rows_of(&ev("TOCOL", vec![av(m.clone()), n(2.0), b(true)])), vec![vec![nv(1.0)], vec![Value::Empty], vec![nv(4.0)]]);
        is_err(ev("TOCOL", vec![av(m), n(4.0)]), CellError::Value);
        is_err(ev("TOROW", vec![av(arr(vec![vec![Value::Empty]])), n(1.0)]), CellError::Calc);
    }

    #[test]
    fn wrapping() {
        let r = ev("WRAPROWS", vec![av(row(&[1.0, 2.0, 3.0, 4.0, 5.0])), n(2.0)]);
        assert_eq!(rows_of(&r), vec![vec![nv(1.0), nv(2.0)], vec![nv(3.0), nv(4.0)], vec![nv(5.0), Value::Error(CellError::NA)]]);
        let r = ev("WRAPCOLS", vec![av(row(&[1.0, 2.0, 3.0])), n(2.0), n(0.0)]);
        assert_eq!(rows_of(&r), vec![vec![nv(1.0), nv(3.0)], vec![nv(2.0), nv(0.0)]]);
        is_err(ev("WRAPROWS", vec![rf(grid()), n(2.0)]), CellError::Value);
        is_err(ev("WRAPROWS", vec![av(row(&[1.0])), n(0.0)]), CellError::Num);
    }

    #[test]
    fn take_drop_choose_expand() {
        let r = ev("TAKE", vec![rf(grid()), n(2.0)]);
        assert_eq!(rows_of(&r).len(), 2);
        let r = ev("TAKE", vec![rf(grid()), n(-1.0), n(1.0)]);
        assert_eq!(rows_of(&r), vec![vec![tv("c")]]);
        let r = ev("TAKE", vec![rf(grid()), empty(), n(-1.0)]);
        assert_eq!(rows_of(&r), vec![vec![nv(20.0)], vec![nv(10.0)], vec![nv(30.0)]]);
        assert_eq!(rows_of(&ev("TAKE", vec![rf(grid()), n(10.0)])).len(), 3);
        is_err(ev("TAKE", vec![rf(grid()), n(0.0)]), CellError::Calc);
        let r = ev("DROP", vec![rf(grid()), n(1.0), n(2.0)]);
        assert_eq!(rows_of(&r), vec![vec![nv(10.0)], vec![nv(30.0)]]);
        let r = ev("DROP", vec![rf(grid()), n(-2.0)]);
        assert_eq!(rows_of(&r), vec![vec![tv("b"), nv(2.0), nv(20.0)]]);
        is_err(ev("DROP", vec![rf(grid()), n(3.0)]), CellError::Calc);
        let r = ev("CHOOSEROWS", vec![rf(grid()), n(3.0), n(-3.0)]);
        assert_eq!(rows_of(&r), vec![vec![tv("c"), nv(1.0), nv(30.0)], vec![tv("b"), nv(2.0), nv(20.0)]]);
        let r = ev("CHOOSECOLS", vec![rf(grid()), av(row(&[1.0, 3.0]))]);
        assert_eq!(rows_of(&r).first().unwrap(), &vec![tv("b"), nv(20.0)]);
        is_err(ev("CHOOSEROWS", vec![rf(grid()), n(4.0)]), CellError::Value);
        is_err(ev("CHOOSECOLS", vec![rf(grid()), n(0.0)]), CellError::Value);
        let r = ev("EXPAND", vec![av(row(&[1.0, 2.0])), n(2.0), empty(), n(0.0)]);
        assert_eq!(rows_of(&r), vec![vec![nv(1.0), nv(2.0)], vec![nv(0.0), nv(0.0)]]);
        let r = ev("EXPAND", vec![av(row(&[1.0])), n(1.0), n(2.0)]);
        assert_eq!(rows_of(&r), vec![vec![nv(1.0), Value::Error(CellError::NA)]]);
        is_err(ev("EXPAND", vec![rf(grid()), n(2.0)]), CellError::Value);
        is_err(ev("EXPAND", vec![av(row(&[1.0])), n(1e7), n(1e4)]), CellError::Num);
    }

    fn sales() -> (Value, Value, Value) {
        let region = arr(vec![vec![tv("Region")], vec![tv("East")], vec![tv("West")], vec![tv("East")], vec![tv("West")], vec![tv("North")]]);
        let item = arr(vec![vec![tv("Item")], vec![tv("A")], vec![tv("A")], vec![tv("B")], vec![tv("B")], vec![tv("A")]]);
        let amt = arr(vec![vec![tv("Amount")], vec![nv(10.0)], vec![nv(20.0)], vec![nv(5.0)], vec![nv(7.0)], vec![nv(1.0)]]);
        (region, item, amt)
    }

    #[test]
    fn groupby() {
        let (region, _, amt) = sales();
        let r = ev("GROUPBY", vec![rf(region.clone()), rf(amt.clone()), t("SUM"), n(3.0)]);
        let named = vec![
            vec![tv("Region"), tv("Amount")],
            vec![tv("East"), nv(15.0)],
            vec![tv("North"), nv(1.0)],
            vec![tv("West"), nv(27.0)],
            vec![tv("Total"), nv(43.0)],
        ];
        assert_eq!(rows_of(&r), named);
        // Nothing said of them, the names are known for what they are, and shown over several fields only.
        let r = ev("GROUPBY", vec![rf(region.clone()), rf(amt.clone()), t("SUM")]);
        assert_eq!(rows_of(&r), named[1..]);
        let r = ev("GROUPBY", vec![rf(region.clone()), rf(amt.clone()), n(2.0), n(1.0), n(0.0), n(-1.0)]);
        assert_eq!(rows_of(&r), vec![vec![tv("West"), nv(2.0)], vec![tv("North"), nv(1.0)], vec![tv("East"), nv(2.0)]]);
        let r = ev("GROUPBY", vec![rf(region.clone()), rf(amt.clone()), t("max"), n(1.0), n(0.0), n(-2.0)]);
        assert_eq!(rows_of(&r).first().unwrap(), &vec![tv("West"), nv(20.0)]);
        let filt = arr(vec![
            vec![Value::Empty],
            vec![Value::Bool(true)],
            vec![Value::Bool(false)],
            vec![Value::Bool(true)],
            vec![Value::Bool(true)],
            vec![Value::Bool(true)],
        ]);
        let r = ev("GROUPBY", vec![rf(region.clone()), rf(amt.clone()), t("AVERAGE"), n(1.0), n(0.0), n(1.0), av(filt)]);
        assert_eq!(rows_of(&r), vec![vec![tv("East"), nv(7.5)], vec![tv("North"), nv(1.0)], vec![tv("West"), nv(7.0)]]);
        is_err(ev("GROUPBY", vec![rf(region.clone()), rf(amt.clone()), t("BOGUS")]), CellError::Value);
        is_err(ev("GROUPBY", vec![rf(region), av(col(&[1.0])), t("SUM")]), CellError::Value);
    }

    #[test]
    fn pivotby() {
        let (region, item, amt) = sales();
        let r = ev("PIVOTBY", vec![rf(region), rf(item), rf(amt), t("SUM"), n(1.0)]);
        assert_eq!(
            rows_of(&r),
            vec![
                vec![Value::Empty, tv("A"), tv("B"), tv("Total")],
                vec![tv("East"), nv(10.0), nv(5.0), nv(15.0)],
                vec![tv("North"), nv(1.0), Value::Empty, nv(1.0)],
                vec![tv("West"), nv(20.0), nv(7.0), nv(27.0)],
                vec![tv("Total"), nv(31.0), nv(12.0), nv(43.0)],
            ]
        );
    }
}
