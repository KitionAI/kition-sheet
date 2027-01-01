//! Shared argument coercion and collection helpers.

use std::borrow::Cow;
use std::sync::Arc;

use kition_sheet_core::{Array, CellError, Together, Value};

use crate::Arg;

pub(crate) type R<T> = Result<T, CellError>;

/// Largest array a function may build.
pub(crate) const MAX_CELLS: usize = 10_000_000;
/// Longest text a cell can hold.
pub(crate) const MAX_TEXT: usize = 32_767;

/// Scalar-position lifting tables.
pub(crate) const S: &[bool] = &[true];
/// No lifting (all positions take arrays / ranges).
pub(crate) const A: &[bool] = &[false];

/// Turns an implementation result into a cell value: errors become error values, non-finite
/// numbers become `#NUM!`, text longer than 32,767 characters becomes `#VALUE!`.
pub(crate) fn finish(r: R<Value>) -> Value {
    match r {
        Ok(Value::Number(n)) => Value::number(n),
        Ok(Value::Text(t)) if t.len() > MAX_TEXT && t.chars().count() > MAX_TEXT => Value::Error(CellError::Value),
        Ok(v) => v,
        Err(e) => Value::Error(e),
    }
}

/// A finite number or `#NUM!`.
pub(crate) fn num_val(n: f64) -> R<Value> {
    if n.is_finite() { Ok(Value::Number(if n == 0.0 { 0.0 } else { n })) } else { Err(CellError::Num) }
}

pub(crate) fn text_val(s: impl Into<Arc<str>>) -> R<Value> {
    Ok(Value::Text(s.into()))
}

/// Scalar value of an argument (top-left element for arrays).
pub(crate) fn scalar(a: &Arg) -> Value {
    a.value.scalar()
}

/// Argument `i`, or `#VALUE!` when it is missing.
pub(crate) fn arg(args: &[Arg], i: usize) -> R<&Arg> {
    args.get(i).ok_or(CellError::Value)
}

/// Whether argument `i` was supplied (present and not an empty literal like `F(1,)`).
pub(crate) fn has(args: &[Arg], i: usize) -> bool {
    args.get(i).is_some_and(|a| !a.left_out)
}

/// Whether an argument was left out between its commas (`F(1,,2)`); a blank cell was not.
pub(crate) fn left_out(a: &Arg) -> bool {
    a.left_out
}

/// Number coercion for a scalar parameter: empty = 0, TRUE = 1, numeric text parses.
pub(crate) fn num(args: &[Arg], i: usize) -> R<f64> {
    let a = arg(args, i)?;
    scalar(a).to_number()
}

/// Optional number: `default` when missing, otherwise coerced (an explicit empty is 0).
pub(crate) fn opt_num(args: &[Arg], i: usize, default: f64) -> R<f64> {
    match args.get(i) {
        None => Ok(default),
        Some(a) => scalar(a).to_number(),
    }
}

/// Integer coercion (truncates toward zero). Values beyond ±2^53 give `#NUM!`.
pub(crate) fn int(args: &[Arg], i: usize) -> R<i64> {
    to_int(num(args, i)?)
}

pub(crate) fn opt_int(args: &[Arg], i: usize, default: i64) -> R<i64> {
    match args.get(i) {
        None => Ok(default),
        Some(_) => int(args, i),
    }
}

pub(crate) fn to_int(n: f64) -> R<i64> {
    if !n.is_finite() || n.abs() > 9.007_199_254_740_992e15 {
        return Err(CellError::Num);
    }
    Ok(n.trunc() as i64)
}

/// Text coercion for a scalar parameter.
pub(crate) fn text(args: &[Arg], i: usize) -> R<String> {
    let a = arg(args, i)?;
    scalar(a).to_text()
}

/// Boolean coercion for a scalar parameter.
pub(crate) fn boolean(args: &[Arg], i: usize) -> R<bool> {
    let a = arg(args, i)?;
    scalar(a).to_bool()
}

pub(crate) fn opt_bool(args: &[Arg], i: usize, default: bool) -> R<bool> {
    match args.get(i) {
        None => Ok(default),
        Some(a) => scalar(a).to_bool(),
    }
}

/// The value viewed as an array (scalars become 1×1).
pub(crate) fn as_array(v: &Value) -> Cow<'_, Array> {
    match v {
        Value::Array(a) => Cow::Borrowed(a.as_ref()),
        other => Cow::Owned(Array::scalar(other.clone())),
    }
}

/// Wraps an array result. Rejects empty and oversized arrays.
pub(crate) fn array_val(rows: usize, cols: usize, data: Vec<Value>) -> R<Value> {
    if rows.checked_mul(cols).is_none_or(|n| n > MAX_CELLS) {
        return Err(CellError::Num);
    }
    Array::new(rows, cols, data).map(Value::from).ok_or(CellError::Calc)
}

/// Checks that a requested result size is acceptable.
pub(crate) fn check_size(rows: f64, cols: f64) -> R<(usize, usize)> {
    if rows.is_nan() || cols.is_nan() || rows < 1.0 || cols < 1.0 || !rows.is_finite() || !cols.is_finite() {
        return Err(CellError::Value);
    }
    let (r, c) = (rows as usize, cols as usize);
    if r > 1_048_576 || c > 16_384 || r.saturating_mul(c) > MAX_CELLS {
        return Err(CellError::Num);
    }
    Ok((r, c))
}

/// Every value of every argument, flattened row-major (scalars as themselves).
pub(crate) fn flatten(args: &[Arg]) -> Vec<Value> {
    let mut out = Vec::new();
    for a in args {
        match &a.value {
            Value::Array(arr) => out.extend(arr.data.iter().cloned()),
            v => out.push(v.clone()),
        }
    }
    out
}

/// Numbers for aggregate functions (SUM, AVERAGE, MIN, STDEV…): inside references and arrays
/// only numbers count (text, booleans and blanks are skipped); direct scalar arguments are
/// coerced ("3" → 3, TRUE → 1, one left out between its commas → 0, other text → `#VALUE!`).
/// Errors propagate.
pub(crate) fn numbers(args: &[Arg]) -> R<Vec<f64>> {
    let mut out = Vec::new();
    for one in args {
        // Row by row, which says what comes first of several (MODE).
        let wide = |a: &Array| a.rows > 1 && a.known_further().is_some_and(|f| !f.down && f.line.iter().any(|v| matches!(v, Value::Number(_))));
        let whole = match &one.value {
            Value::Array(a) if wide(a) => Some(Arg { value: ended(Array::clone(a))?.into(), ..one.clone() }),
            _ => None,
        };
        let (numbers, further) = numbers_and_further(std::slice::from_ref(whole.as_ref().unwrap_or(one)))?;
        out.extend(numbers);
        repeat(&mut out, &further)?;
    }
    Ok(out)
}

/// The number of a value in an array, where only numbers count.
pub(crate) fn plain_number(v: &Value) -> R<Option<f64>> {
    match v {
        Value::Number(n) => Ok(Some(*n)),
        Value::Error(e) => Err(*e),
        _ => Ok(None),
    }
}

/// An array with all of its rows and columns, to take it as one that holds them all; `#NUM!` where they are too
/// many.
pub(crate) fn ended(a: Array) -> R<Array> {
    if a.known_further().is_none() {
        return Ok(a);
    }
    if a.all_rows().saturating_mul(a.all_cols()) > MAX_CELLS {
        return Err(CellError::Num);
    }
    Ok(a.to_its_end())
}

/// The numbers of the rows that an array goes on with ([`kition_sheet_core::Further`]), each with how many
/// times it is there.
pub(crate) fn further_numbers(arr: &Array, number: impl Fn(&Value) -> R<Option<f64>>, out: &mut Vec<(f64, usize)>) -> R<()> {
    let Some(f) = &arr.further else { return Ok(()) };
    if f.by_one {
        for v in arr.next_line().iter() {
            let Some(first) = number(v)? else { continue };
            out.extend((0..f.count).map(|i| (first + i as f64, 1)));
        }
        return Ok(());
    }
    for v in &f.line {
        out.extend(number(v)?.map(|n| (n, f.count)));
    }
    Ok(())
}

/// How many values of an array pass, those of the rows it goes on with among them.
pub(crate) fn count_of(arr: &Array, passes: impl Fn(&Value) -> bool) -> usize {
    let count = |values: &[Value]| values.iter().filter(|v| passes(v)).count();
    count(&arr.data) + arr.known_further().map_or(0, |f| count(&f.line) * f.count)
}

/// Puts each number in as many times as it is there.
pub(crate) fn repeat(out: &mut Vec<f64>, further: &[(f64, usize)]) -> R<()> {
    if further.iter().map(|(_, times)| *times as u64).sum::<u64>() > MAX_CELLS as u64 {
        return Err(CellError::Num);
    }
    for (n, times) in further {
        out.resize(out.len() + times, *n);
    }
    Ok(())
}

/// What is added for the numbers of the arguments, in their order, and how many they are: those that an array
/// goes on with are added at once. `gather` is [`numbers_and_further`] or the like.
pub(crate) fn summands(args: &[Arg], gather: impl Fn(&[Arg]) -> R<(Vec<f64>, Vec<(f64, usize)>)>) -> R<(Vec<f64>, u64)> {
    let (mut all, mut count) = (Vec::new(), 0);
    for one in args {
        let (numbers, further) = gather(std::slice::from_ref(one))?;
        count += numbers.len() as u64 + further.iter().map(|(_, times)| *times as u64).sum::<u64>();
        all.extend(numbers);
        all.extend(further.iter().map(|(x, times)| x * *times as f64));
    }
    Ok((all, count))
}

/// Arrays of one size with as much of each worked out as of the others, so that the same place of their data is
/// the same place of them, and they go on alike. `None` where they are not of one size. `counts` says which
/// numbers count for something where the other arrays have any value.
pub(crate) fn level<'a>(arrays: Vec<Cow<'a, Array>>, counts: fn(f64) -> bool) -> R<Option<Vec<Cow<'a, Array>>>> {
    let same = |size: fn(&Array) -> (usize, usize)| {
        let mut sizes = arrays.iter().map(|a| size(a));
        let first = sizes.next();
        sizes.all(|size| Some(size) == first)
    };
    let known = arrays.iter().all(|a| a.further.as_ref().is_none_or(|f| f.is_known()));
    if !known || arrays.iter().all(|a| a.further.is_none()) {
        return Ok(same(|a| (a.rows, a.cols)).then_some(arrays));
    }
    if !same(|a| (a.all_rows(), a.all_cols())) {
        return Ok(None);
    }
    if arrays.iter().any(|a| a.further.as_ref().is_some_and(|f| f.by_one)) {
        let on = |a: &Array, down: bool| a.further.as_ref().is_some_and(|f| f.down == down);
        if nothing_further(&arrays, counts) && [true, false].into_iter().any(|down| arrays.iter().all(|a| on(a, down))) {
            let held = |a: &Array| if on(a, true) { a.rows } else { a.cols };
            let most = arrays.iter().map(|a| held(a)).max().unwrap_or(0);
            return Ok(Some(arrays.into_iter().map(|a| if held(&a) < most { Cow::Owned(a.holding(most)) } else { a }).collect()));
        }
        return arrays.into_iter().map(|a| ended(a.into_owned()).map(Cow::Owned)).collect::<R<Vec<_>>>().map(Some);
    }
    if same(|a| (a.rows, a.cols)) {
        return Ok(Some(arrays));
    }
    let values: Vec<Value> = arrays.iter().map(|a| Value::from(a.as_ref().clone())).collect();
    let size = Together::of(&values);
    if arrays.iter().all(|a| (a.rows, a.cols) == (size.rows, size.cols)) {
        return Ok(Some(arrays));
    }
    let whole = values.iter().map(|v| {
        let Value::Array(a) = v else { return Err(CellError::Value) };
        match size.array(MAX_CELLS as u64, |r, c| a.get_broadcast(r, c)) {
            Value::Array(a) => Ok(Cow::Owned(Array::clone(&a))),
            Value::Error(e) => Err(e),
            _ => Err(CellError::Value),
        }
    });
    whole.collect::<R<Vec<_>>>().map(Some)
}

/// Whether nothing comes of what arrays go on with that are multiplied or paired: there is no error, and at each
/// place one of them has no number that `counts`. Beside blank cells, or FALSE, `ROW(A:A)` need not be written out.
fn nothing_further(arrays: &[Cow<Array>], counts: fn(f64) -> bool) -> bool {
    let lines: Vec<&[Value]> = arrays.iter().filter_map(|a| a.further.as_ref()).filter(|f| !f.by_one).map(|f| f.line.as_slice()).collect();
    let places = lines.first().map_or(0, |line| line.len());
    let none = |i: usize| lines.iter().any(|line| !matches!(line.get(i), Some(Value::Number(n)) if counts(*n)));
    places > 0 && !lines.iter().any(|line| line.iter().any(Value::is_error)) && (0..places).all(none)
}

/// Two arrays whose values are taken in pairs, [`level`]; #N/A where one has more than the other.
pub(crate) fn pair<'a>(x: &'a Value, y: &'a Value) -> R<[Cow<'a, Array>; 2]> {
    let (x, y) = (as_array(x), as_array(y));
    // A row and a column with as many values are pairs too.
    if x.further.is_none() && y.further.is_none() {
        return if x.data.len() == y.data.len() { Ok([x, y]) } else { Err(CellError::NA) };
    }
    let known = x.known_further().or(y.known_further()).is_some();
    if known && x.all_rows() != y.all_rows() && x.all_rows() * x.all_cols() == y.all_rows() * y.all_cols() {
        return Ok([Cow::Owned(ended(x.into_owned())?), Cow::Owned(ended(y.into_owned())?)]);
    }
    level(vec![x, y], |_| true)?.and_then(|both| both.try_into().ok()).ok_or(CellError::NA)
}

/// The pairs of values of [`pair`], with how many times each is there.
pub(crate) fn in_pairs<'a>(x: &'a Array, y: &'a Array) -> impl Iterator<Item = (&'a Value, &'a Value, usize)> {
    let further = x.further.iter().zip(&y.further).flat_map(|(x, y)| x.line.iter().zip(&y.line).map(|(a, b)| (a, b, x.count)));
    x.data.iter().zip(&y.data).map(|(a, b)| (a, b, 1)).chain(further)
}

/// [`numbers`], with those an array goes on with apart.
pub(crate) fn numbers_and_further(args: &[Arg]) -> R<(Vec<f64>, Vec<(f64, usize)>)> {
    let (mut out, mut further) = (Vec::new(), Vec::new());
    for a in args {
        match &a.value {
            Value::Array(arr) => {
                for v in arr.iter() {
                    out.extend(plain_number(v)?);
                }
                further_numbers(arr, plain_number, &mut further)?;
            }
            Value::Error(e) => return Err(*e),
            Value::Number(n) => out.push(*n),
            _ if a.from_ref => {}
            Value::Empty if !a.left_out => {}
            v => out.push(v.to_number()?),
        }
    }
    Ok((out, further))
}

/// Numbers for the "A" aggregates (AVERAGEA, MAXA, STDEVA…): inside references and arrays text
/// counts as 0 and booleans as 1/0, blanks are skipped; direct arguments coerce as in
/// [`numbers`].
pub(crate) fn numbers_a(args: &[Arg]) -> R<Vec<f64>> {
    let (mut out, further) = numbers_a_and_further(args)?;
    repeat(&mut out, &further)?;
    Ok(out)
}

/// [`numbers_a`], with those an array goes on with apart.
pub(crate) fn numbers_a_and_further(args: &[Arg]) -> R<(Vec<f64>, Vec<(f64, usize)>)> {
    let number = |v: &Value| match v {
        Value::Number(n) => Ok(Some(*n)),
        Value::Bool(b) => Ok(Some(f64::from(u8::from(*b)))),
        Value::Text(_) => Ok(Some(0.0)),
        Value::Error(e) => Err(*e),
        _ => Ok(None),
    };
    let (mut out, mut further) = (Vec::new(), Vec::new());
    for a in args {
        match &a.value {
            Value::Array(arr) => {
                for v in arr.iter() {
                    out.extend(number(v)?);
                }
                further_numbers(arr, number, &mut further)?;
            }
            Value::Error(e) => return Err(*e),
            Value::Empty if !a.left_out => {}
            Value::Text(_) if a.from_ref => out.push(0.0),
            v => out.push(v.to_number()?),
        }
    }
    Ok((out, further))
}

/// Numbers of a single array-like argument where only numbers count (text, booleans, blanks
/// skipped), errors propagate. Used for data arrays of statistical functions.
pub(crate) fn array_numbers(v: &Value) -> R<Vec<f64>> {
    let mut out = Vec::new();
    match v {
        Value::Array(arr) => {
            for x in arr.iter() {
                match x {
                    Value::Number(n) => out.push(*n),
                    Value::Error(e) => return Err(*e),
                    _ => {}
                }
            }
        }
        Value::Number(n) => out.push(*n),
        Value::Error(e) => return Err(*e),
        Value::Empty => {}
        other => out.push(other.to_number()?),
    }
    Ok(out)
}

/// Rounds half away from zero at `digits` decimals using the 15-significant-digit decimal
/// representation of `x`, so ROUND(2.675, 2) = 2.68.
pub(crate) fn round_half_away(x: f64, digits: i32) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let digits = digits.clamp(-400, 400) as i64;
    let s = format!("{:.14e}", x.abs());
    let Some((mant, exp)) = s.split_once('e') else { return x };
    let Ok(e) = exp.parse::<i64>() else { return x };
    let mut d: Vec<u8> = mant.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    // value = 0.d1d2…d15 × 10^(e+1); keep the first `keep` digits.
    let keep = e + 1 + digits;
    if keep >= d.len() as i64 {
        // Nothing to round off, but still keep only 15 significant digits, which drops binary noise
        // such as 0.1 + 0.2 = 0.30000000000000004.
        return to_sig_digits(x, d.len());
    }
    if keep < 0 {
        return 0.0;
    }
    let keep = keep as usize;
    let round_up = d.get(keep).is_some_and(|&v| v >= 5);
    d.truncate(keep);
    let mut exp10 = e + 1;
    if round_up {
        let mut i = keep;
        loop {
            if i == 0 {
                d.insert(0, 1);
                exp10 += 1;
                break;
            }
            i -= 1;
            if let Some(v) = d.get_mut(i) {
                if *v == 9 {
                    *v = 0;
                } else {
                    *v += 1;
                    break;
                }
            }
        }
    }
    if d.is_empty() {
        return 0.0;
    }
    let digits_str: String = d.iter().map(|v| char::from(b'0' + v)).collect();
    let text = format!("0.{digits_str}e{exp10}");
    let r: f64 = text.parse().unwrap_or(x);
    if x < 0.0 { -r } else { r }
}

/// `x` rounded to `sig` significant decimal digits (via decimal formatting).
pub(crate) fn to_sig_digits(x: f64, sig: usize) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let s = format!("{:.*e}", sig.saturating_sub(1).min(30), x);
    s.parse().unwrap_or(x)
}

#[cfg(test)]
pub(crate) mod testutil {
    use kition_sheet_core::{Array, CellError, DateSystem, Value};

    use crate::{Arg, Ctx};

    /// Fixed clock (2026-10-07 12:00) and a deterministic random generator.
    pub struct TestCtx {
        pub state: u64,
        pub sys: DateSystem,
    }
    impl Default for TestCtx {
        fn default() -> Self {
            TestCtx { state: 0x2545_F491_4F6C_DD1D, sys: DateSystem::D1900 }
        }
    }
    impl Ctx for TestCtx {
        fn date_system(&self) -> DateSystem {
            self.sys
        }
        fn now_serial(&self) -> f64 {
            46302.5
        }
        fn random(&mut self) -> f64 {
            self.state ^= self.state << 13;
            self.state ^= self.state >> 7;
            self.state ^= self.state << 17;
            (self.state >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Calls a registered function by name with literal arguments.
    pub fn ev(name: &str, args: Vec<Arg>) -> Value {
        let spec = crate::lookup(name).unwrap_or_else(|| panic!("function {name} not registered"));
        crate::call(spec, &args, &mut TestCtx::default())
    }
    /// Literal number argument.
    pub fn n(x: f64) -> Arg {
        Arg::val(x)
    }
    /// Literal text argument.
    pub fn t(s: &str) -> Arg {
        Arg::val(s)
    }
    /// Literal boolean argument.
    pub fn b(x: bool) -> Arg {
        Arg::val(x)
    }
    /// Literal error argument.
    pub fn e(x: CellError) -> Arg {
        Arg::val(x)
    }
    /// Empty literal argument (as in `F(1,)`).
    pub fn empty() -> Arg {
        Arg { left_out: true, ..Arg::val(Value::Empty) }
    }
    /// Array value from rows of values.
    pub fn arr(rows: Vec<Vec<Value>>) -> Value {
        let r = rows.len();
        let c = rows.first().map_or(0, |x| x.len());
        Value::from(Array::new(r, c, rows.into_iter().flatten().collect()).expect("rectangular"))
    }
    /// Column of numbers as an array value.
    pub fn col(xs: &[f64]) -> Value {
        arr(xs.iter().map(|x| vec![Value::Number(*x)]).collect())
    }
    /// Row of numbers as an array value.
    pub fn row(xs: &[f64]) -> Value {
        arr(vec![xs.iter().map(|x| Value::Number(*x)).collect()])
    }
    /// Range argument (from a reference).
    pub fn rf(v: Value) -> Arg {
        Arg::reference(v)
    }
    /// Array-constant argument.
    pub fn av(v: Value) -> Arg {
        Arg::val(v)
    }
    pub fn tv(s: &str) -> Value {
        Value::from(s)
    }
    pub fn nv(x: f64) -> Value {
        Value::Number(x)
    }
    /// Asserts a numeric result within 1e-9 relative (or absolute near zero) tolerance.
    #[track_caller]
    pub fn close(v: Value, expected: f64) {
        match v {
            Value::Number(x) => {
                let tol = 1e-9 * expected.abs().max(1.0);
                assert!((x - expected).abs() <= tol, "got {x}, expected {expected}");
            }
            other => panic!("expected number {expected}, got {other:?}"),
        }
    }
    /// Like [`close`] with a custom relative tolerance.
    #[track_caller]
    pub fn close_tol(v: Value, expected: f64, tol: f64) {
        match v {
            Value::Number(x) => {
                let t = tol * expected.abs().max(1.0);
                assert!((x - expected).abs() <= t, "got {x}, expected {expected}");
            }
            other => panic!("expected number {expected}, got {other:?}"),
        }
    }
    #[track_caller]
    pub fn is_err(v: Value, err: CellError) {
        assert_eq!(v, Value::Error(err));
    }
    #[track_caller]
    pub fn is_text(v: Value, s: &str) {
        assert_eq!(v, Value::from(s));
    }
    /// Array result as rows of values.
    #[track_caller]
    pub fn rows_of(v: &Value) -> Vec<Vec<Value>> {
        match v {
            Value::Array(a) => (0..a.rows).map(|r| (0..a.cols).map(|c| a.get(r, c).cloned().unwrap_or(Value::Empty)).collect()).collect(),
            other => vec![vec![other.clone()]],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding() {
        assert_eq!(round_half_away(2.675, 2), 2.68);
        assert_eq!(round_half_away(-2.5, 0), -3.0);
        assert_eq!(round_half_away(1234.5678, -2), 1200.0);
        assert_eq!(round_half_away(0.285, 2), 0.29);
        assert_eq!(round_half_away(1.005, 2), 1.01);
        assert_eq!(round_half_away(0.1 + 0.2, 15), 0.3);
        assert_eq!(round_half_away(0.1 + 0.2, 20), 0.3);
    }

    #[test]
    fn aggregate_numbers() {
        let arr = Value::from(Array::new(1, 4, vec![Value::Number(1.0), Value::from("2"), Value::Bool(true), Value::Empty]).unwrap());
        assert_eq!(numbers(&[Arg::reference(arr.clone())]).unwrap(), vec![1.0]);
        assert_eq!(numbers_a(&[Arg::reference(arr)]).unwrap(), vec![1.0, 0.0, 1.0]);
        assert_eq!(numbers(&[Arg::val("3"), Arg::val(true)]).unwrap(), vec![3.0, 1.0]);
        assert_eq!(numbers(&[Arg::val("x")]), Err(CellError::Value));
        assert_eq!(numbers(&[Arg::reference("x")]).unwrap(), Vec::<f64>::new());
    }
}
