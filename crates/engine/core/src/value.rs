//! Cell values and their coercion and comparison rules.

use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Spreadsheet error values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CellError {
    Null,
    Div0,
    Value,
    Ref,
    Name,
    Num,
    NA,
    GettingData,
    Spill,
    Calc,
    /// Circular reference that could not be resolved (shown as 0; kept explicit here).
    Circ,
}

impl CellError {
    pub const ALL: [CellError; 10] = [
        CellError::Null,
        CellError::Div0,
        CellError::Value,
        CellError::Ref,
        CellError::Name,
        CellError::Num,
        CellError::NA,
        CellError::GettingData,
        CellError::Spill,
        CellError::Calc,
    ];
    pub fn as_str(&self) -> &'static str {
        match self {
            CellError::Null => "#NULL!",
            CellError::Div0 => "#DIV/0!",
            CellError::Value => "#VALUE!",
            CellError::Ref => "#REF!",
            CellError::Name => "#NAME?",
            CellError::Num => "#NUM!",
            CellError::NA => "#N/A",
            CellError::GettingData => "#GETTING_DATA",
            CellError::Spill => "#SPILL!",
            CellError::Calc => "#CALC!",
            CellError::Circ => "#CIRC!",
        }
    }
    /// `ERROR.TYPE` number.
    pub fn code(&self) -> u32 {
        match self {
            CellError::Null => 1,
            CellError::Div0 => 2,
            CellError::Value => 3,
            CellError::Ref => 4,
            CellError::Name => 5,
            CellError::Num => 6,
            CellError::NA => 7,
            CellError::GettingData => 8,
            CellError::Spill => 9,
            CellError::Calc => 14,
            CellError::Circ => 15,
        }
    }
    pub fn parse(s: &str) -> Option<CellError> {
        let u = s.to_ascii_uppercase();
        CellError::ALL.iter().chain([CellError::Circ].iter()).find(|e| e.as_str() == u).copied()
    }
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A 2-D array of values (row-major). Always at least 1×1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Array {
    pub rows: usize,
    pub cols: usize,
    pub data: Vec<Value>,
    /// What the array goes on with past `data`, while a formula is worked out. What does not ask for it
    /// has the array as it is in `data`.
    #[serde(skip)]
    pub further: Option<Box<Further>>,
}

/// The rows (columns) past those an array holds, all alike. Of a whole column a formula reads what has
/// something in it; this is what it makes of the blank cells below.
#[derive(Clone, Debug, PartialEq)]
pub struct Further {
    /// Rows further down, or else columns further to the right.
    pub down: bool,
    /// How many there are; 0 where that is not known.
    pub count: usize,
    /// The values of each of them. None where they are not known, or not alike.
    pub line: Vec<Value>,
    /// They are numbers that go on by one from the last: `ROW(A:A)`.
    pub by_one: bool,
}

impl Further {
    /// That it goes on, with what and how far is not known.
    pub fn unknown(down: bool) -> Box<Further> {
        Box::new(Further { down, count: 0, line: Vec::new(), by_one: false })
    }

    /// Whether the values are known.
    pub fn is_known(&self) -> bool {
        self.count > 0 && (self.by_one || !self.line.is_empty())
    }
}

/// The size of what arrays give that are taken together, place by place, and how much of it is worked out
/// by itself: past that, all rows (columns) are alike.
#[derive(Clone, Copy, Debug)]
pub struct Together {
    pub rows: usize,
    pub cols: usize,
    /// Whether it goes on downwards, or else to the right, and with how many more; 0 where what comes is not
    /// known.
    pub on: Option<(bool, usize)>,
}

/// [`Together`] in one direction.
struct Along {
    held: usize,
    all: usize,
    known: bool,
}

impl Along {
    fn of(arrays: &[&Array], down: bool) -> Along {
        let (mut held, mut all, mut known) = (1, 1, true);
        let sizes: Vec<(usize, usize)> = arrays
            .iter()
            .filter_map(|a| {
                let own = if down { a.rows } else { a.cols };
                match a.further.as_ref().filter(|f| f.down == down) {
                    // It is the same everywhere.
                    None if own == 1 => None,
                    None => Some((own, own)),
                    Some(f) => {
                        known &= !f.line.is_empty();
                        Some((own, own.saturating_add(if f.line.is_empty() { 0 } else { f.count })))
                    }
                }
            })
            .collect();
        for (own, whole) in &sizes {
            (held, all) = (held.max(*own), all.max(*whole));
        }
        if known {
            // One that ends before the others has #N/A from there on.
            held = sizes.iter().map(|(_, whole)| *whole).filter(|whole| *whole < all).fold(held, usize::max);
        }
        Along { held, all, known }
    }

    fn goes_on(&self) -> bool {
        !self.known || self.all > self.held
    }

    /// How many come after those that are worked out.
    fn more(&self) -> usize {
        if self.known { self.all - self.held } else { 0 }
    }
}

impl Together {
    pub fn of<'v>(values: impl IntoIterator<Item = &'v Value>) -> Together {
        let arrays: Vec<&Array> = values.into_iter().filter_map(|v| if let Value::Array(a) = v { Some(a.as_ref()) } else { None }).collect();
        let (down, right) = (Along::of(&arrays, true), Along::of(&arrays, false));
        // An array goes on in one direction. Where these do in both, one is worked out to its end.
        let below = Together { rows: down.held, cols: if right.known { right.all } else { right.held }, on: Some((true, down.more())) };
        let beside = Together { rows: if down.known { down.all } else { down.held }, cols: right.held, on: Some((false, right.more())) };
        match (down.goes_on(), right.goes_on()) {
            (false, false) => Together { rows: down.held, cols: right.held, on: None },
            (true, false) => below,
            (false, true) => beside,
            _ if !down.known => below,
            _ if !right.known || beside.cells() < below.cells() => beside,
            _ => below,
        }
    }

    /// How arrays that lie one below the other go to the right: how many columns are worked out, and with how many
    /// more they go on.
    pub fn across<'a>(arrays: impl Iterator<Item = &'a Array>) -> Together {
        let arrays: Vec<&Array> = arrays.collect();
        let along = Along::of(&arrays, false);
        Together { rows: 1, cols: along.held, on: along.goes_on().then(|| (false, along.more())) }
    }

    /// All of it, with nothing after.
    #[must_use]
    pub fn to_its_end(self) -> Together {
        let (down, right) = self.on.map_or((0, 0), |(down, more)| if down { (more, 0) } else { (0, more) });
        Together { rows: self.rows + down, cols: self.cols + right, on: None }
    }

    pub fn cells(&self) -> u64 {
        self.rows as u64 * self.cols as u64
    }

    /// The array with what `at` gives for each place; #NUM! where more than `most` are worked out.
    pub fn array(self, most: u64, mut at: impl FnMut(usize, usize) -> Value) -> Value {
        let (rows, cols) = (self.rows.max(1), self.cols.max(1));
        if self.cells() > most {
            return Value::Error(CellError::Num);
        }
        let data = (0..rows * cols).map(|i| at(i / cols, i % cols)).collect();
        let further = self.on.map(|(down, count)| {
            let line = match (count, down) {
                (0, _) => Vec::new(),
                (_, true) => (0..cols).map(|c| at(rows, c)).collect(),
                (_, false) => (0..rows).map(|r| at(r, cols)).collect(),
            };
            Box::new(Further { down, count, line, by_one: false })
        });
        Value::from(Array { rows, cols, data, further })
    }
}

impl Array {
    pub fn new(rows: usize, cols: usize, data: Vec<Value>) -> Option<Array> {
        if rows == 0 || cols == 0 || rows.checked_mul(cols)? != data.len() {
            return None;
        }
        Some(Array { rows, cols, data, further: None })
    }
    pub fn filled(rows: usize, cols: usize, v: Value) -> Array {
        let (rows, cols) = (rows.max(1), cols.max(1));
        Array { rows, cols, data: vec![v; rows.saturating_mul(cols)], further: None }
    }
    pub fn scalar(v: Value) -> Array {
        Array { rows: 1, cols: 1, data: vec![v], further: None }
    }
    pub fn column(v: Vec<Value>) -> Array {
        if v.is_empty() {
            return Array::scalar(Value::Error(CellError::Calc));
        }
        Array { rows: v.len(), cols: 1, data: v, further: None }
    }
    pub fn row(v: Vec<Value>) -> Array {
        if v.is_empty() {
            return Array::scalar(Value::Error(CellError::Calc));
        }
        Array { rows: 1, cols: v.len(), data: v, further: None }
    }
    pub fn get(&self, r: usize, c: usize) -> Option<&Value> {
        if r >= self.rows || c >= self.cols {
            return None;
        }
        self.data.get(r * self.cols + c)
    }
    /// The broadcasting read: a 1-row or 1-column array repeats along that axis; outside the
    /// array is `#N/A`.
    pub fn get_broadcast(&self, r: usize, c: usize) -> Value {
        let rr = if self.all_rows() == 1 { 0 } else { r };
        let cc = if self.all_cols() == 1 { 0 } else { c };
        self.value_at(rr, cc).unwrap_or(Value::Error(CellError::NA))
    }
    /// The value at a place past those in `data`.
    pub fn get_further(&self, r: usize, c: usize) -> Option<&Value> {
        let f = self.further.as_ref()?;
        let (along, across, held, size) = if f.down { (r, c, self.rows, self.cols) } else { (c, r, self.cols, self.rows) };
        if across >= size || along < held || along - held >= f.count { None } else { f.line.get(across) }
    }
    /// The value at a place, also past those in `data`; none where it is not known.
    pub fn value_at(&self, r: usize, c: usize) -> Option<Value> {
        if let Some(v) = self.get(r, c).or_else(|| self.get_further(r, c)) {
            return Some(v.clone());
        }
        let f = self.further.as_ref().filter(|f| f.by_one)?;
        let (past, last) =
            if f.down { (r.checked_sub(self.rows)?, self.get(self.rows - 1, c)?) } else { (c.checked_sub(self.cols)?, self.get(r, self.cols - 1)?) };
        match last {
            Value::Number(last) if past < f.count => Some(Value::Number(last + past as f64 + 1.0)),
            _ => None,
        }
    }
    /// The first row (column) past those in `data`; empty where there is none or it is not known.
    pub fn next_line(&self) -> Vec<Value> {
        match self.known_further() {
            Some(f) if f.down => (0..self.cols).filter_map(|c| self.value_at(self.rows, c)).collect(),
            Some(_) => (0..self.rows).filter_map(|r| self.value_at(r, self.cols)).collect(),
            None => Vec::new(),
        }
    }
    /// What it goes on with, where that is known.
    pub fn known_further(&self) -> Option<&Further> {
        self.further.as_deref().filter(|f| f.is_known())
    }
    /// The array, going on with more rows (columns) that are all alike.
    #[must_use]
    pub fn and_on(self, down: bool, count: usize, line: Vec<Value>) -> Array {
        let further = (count > 0).then(|| Box::new(Further { down, count, line, by_one: false }));
        Array { further, ..self }
    }
    /// The array with all of its rows and columns, as far as they are known.
    #[must_use]
    pub fn to_its_end(&self) -> Array {
        self.holding(usize::MAX)
    }
    /// The array with so many of its rows (columns) in `data`, those that it goes on with among them.
    #[must_use]
    pub fn holding(&self, lines: usize) -> Array {
        let Some(f) = self.known_further() else { return self.clone() };
        let held = if f.down { self.rows } else { self.cols };
        let more = lines.saturating_sub(held).min(f.count);
        let (rows, cols) = if f.down { (self.rows + more, self.cols) } else { (self.rows, self.cols + more) };
        let data = (0..rows * cols).map(|i| self.value_at(i / cols, i % cols).unwrap_or_default()).collect();
        let further = (more < f.count).then(|| Box::new(Further { count: f.count - more, ..f.clone() }));
        Array { rows, cols, data, further }
    }
    /// One of its columns.
    pub fn column_at(&self, c: usize) -> Option<Array> {
        if c < self.cols {
            let data = (0..self.rows).map(|r| self.get(r, c).cloned().unwrap_or_default()).collect();
            let mut one = Array::new(self.rows, 1, data)?;
            one.further = self.further.as_ref().filter(|f| f.down).map(|f| {
                let line = f.line.get(c).cloned().into_iter().collect();
                Box::new(Further { down: true, count: f.count, line, by_one: f.by_one })
            });
            return Some(one);
        }
        self.get_further(0, c)?;
        self.further.as_ref().and_then(|f| Array::new(self.rows, 1, f.line.clone()))
    }
    /// One of its rows.
    pub fn row_at(&self, r: usize) -> Option<Array> {
        if r < self.rows {
            let data = (0..self.cols).map(|c| self.get(r, c).cloned().unwrap_or_default()).collect();
            let mut one = Array::new(1, self.cols, data)?;
            one.further = self.further.as_ref().filter(|f| !f.down).map(|f| {
                let line = f.line.get(r).cloned().into_iter().collect();
                Box::new(Further { down: false, count: f.count, line, by_one: f.by_one })
            });
            return Some(one);
        }
        self.get_further(r, 0)?;
        self.further.as_ref().and_then(|f| Array::new(1, self.cols, f.line.clone()))
    }
    /// How many rows there are with those past `data`.
    pub fn all_rows(&self) -> usize {
        self.rows + self.further.as_ref().filter(|f| f.down).map_or(0, |f| f.count)
    }
    /// How many columns there are with those past `data`.
    pub fn all_cols(&self) -> usize {
        self.cols + self.further.as_ref().filter(|f| !f.down).map_or(0, |f| f.count)
    }
    /// Notes that it may go on as `source` does, which it was made of row by row (column by column), with what
    /// is not known.
    pub fn goes_on_like(&mut self, source: &Array) {
        if let (None, Some(f)) = (&self.further, &source.further) {
            let (own, held) = if f.down { (self.rows, source.rows) } else { (self.cols, source.cols) };
            if own == held && own > 1 {
                self.further = Some(Further::unknown(f.down));
            }
        }
    }
    pub fn transpose(&self) -> Array {
        let mut data = Vec::with_capacity(self.data.len());
        for c in 0..self.cols {
            for r in 0..self.rows {
                data.push(self.get(r, c).cloned().unwrap_or(Value::Empty));
            }
        }
        let further = self.further.as_ref().map(|f| Box::new(Further { down: !f.down, ..(**f).clone() }));
        Array { rows: self.cols, cols: self.rows, data, further }
    }
    pub fn iter(&self) -> impl Iterator<Item = &Value> {
        self.data.iter()
    }
}

/// A cell value or an intermediate formula result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "t", content = "v")]
pub enum Value {
    #[default]
    Empty,
    Number(f64),
    Text(Arc<str>),
    Bool(bool),
    Error(CellError),
    Array(Arc<Array>),
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::number(v)
    }
}
impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Text(Arc::from(v))
    }
}
impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Text(Arc::from(v))
    }
}
impl From<CellError> for Value {
    fn from(v: CellError) -> Self {
        Value::Error(v)
    }
}
impl From<Array> for Value {
    fn from(a: Array) -> Self {
        Value::Array(Arc::new(a))
    }
}

impl Value {
    /// A number, or `#NUM!` when it is NaN or infinite (a cell never holds those).
    pub fn number(v: f64) -> Value {
        if v.is_finite() { Value::Number(if v == 0.0 { 0.0 } else { v }) } else { Value::Error(CellError::Num) }
    }
    pub fn text(s: impl Into<Arc<str>>) -> Value {
        Value::Text(s.into())
    }
    pub fn is_empty(&self) -> bool {
        matches!(self, Value::Empty)
    }
    pub fn is_error(&self) -> bool {
        matches!(self, Value::Error(_))
    }
    pub fn is_number(&self) -> bool {
        matches!(self, Value::Number(_))
    }
    pub fn is_text(&self) -> bool {
        matches!(self, Value::Text(_))
    }
    pub fn as_error(&self) -> Option<CellError> {
        if let Value::Error(e) = self { Some(*e) } else { None }
    }
    pub fn as_f64(&self) -> Option<f64> {
        if let Value::Number(n) = self { Some(*n) } else { None }
    }
    pub fn as_text(&self) -> Option<&str> {
        if let Value::Text(t) = self { Some(t) } else { None }
    }
    /// Top-left element of an array, the value itself otherwise.
    pub fn scalar(&self) -> Value {
        match self {
            Value::Array(a) => a.data.first().cloned().unwrap_or(Value::Empty),
            v => v.clone(),
        }
    }

    /// Coercion to a number as arithmetic does it: empty = 0, TRUE = 1, numeric text parses
    /// (including dates, times, percentages and currency), other text = `#VALUE!`.
    pub fn to_number(&self) -> Result<f64, CellError> {
        match self {
            Value::Empty => Ok(0.0),
            Value::Number(n) => Ok(*n),
            Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
            Value::Text(t) => crate::parse::parse_number_text(t).ok_or(CellError::Value),
            Value::Error(e) => Err(*e),
            Value::Array(a) => a.data.first().map(|v| v.to_number()).unwrap_or(Ok(0.0)),
        }
    }
    /// Coercion to text as `&` does it.
    pub fn to_text(&self) -> Result<String, CellError> {
        match self {
            Value::Empty => Ok(String::new()),
            Value::Number(n) => Ok(number_to_text(*n)),
            Value::Bool(b) => Ok(if *b { "TRUE".into() } else { "FALSE".into() }),
            Value::Text(t) => Ok(t.to_string()),
            Value::Error(e) => Err(*e),
            Value::Array(a) => a.data.first().map(|v| v.to_text()).unwrap_or(Ok(String::new())),
        }
    }
    /// Coercion to a boolean as `IF` does it.
    pub fn to_bool(&self) -> Result<bool, CellError> {
        match self {
            Value::Empty => Ok(false),
            Value::Number(n) => Ok(*n != 0.0),
            Value::Bool(b) => Ok(*b),
            Value::Text(t) => {
                if t.eq_ignore_ascii_case("TRUE") {
                    Ok(true)
                } else if t.eq_ignore_ascii_case("FALSE") {
                    Ok(false)
                } else {
                    Err(CellError::Value)
                }
            }
            Value::Error(e) => Err(*e),
            Value::Array(a) => a.data.first().map(|v| v.to_bool()).unwrap_or(Ok(false)),
        }
    }
    /// Display text with General formatting (for logs, CSV and tests).
    pub fn display(&self) -> String {
        match self {
            Value::Error(e) => e.as_str().to_string(),
            v => v.to_text().unwrap_or_default(),
        }
    }
    /// Type rank for comparison and sorting: numbers < text < booleans < errors; empty sorts last.
    fn rank(&self) -> u8 {
        match self {
            Value::Number(_) => 0,
            Value::Text(_) => 1,
            Value::Bool(_) => 2,
            Value::Error(_) => 3,
            Value::Empty => 4,
            Value::Array(_) => 5,
        }
    }
}

/// The comparison for `=`, `<`… operators. Text compares case-insensitively; empty acts as
/// 0, "" or FALSE depending on the other side. Errors are handled by the caller.
pub fn compare(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Empty, Value::Empty) => Ordering::Equal,
        (Value::Empty, Value::Number(n)) => compare_numbers(0.0, *n),
        (Value::Number(n), Value::Empty) => compare_numbers(*n, 0.0),
        (Value::Empty, Value::Text(t)) => "".cmp(&t.to_lowercase() as &str),
        (Value::Text(t), Value::Empty) => (t.to_lowercase() as String).as_str().cmp(""),
        (Value::Empty, Value::Bool(b)) => false.cmp(b),
        (Value::Bool(b), Value::Empty) => b.cmp(&false),
        (Value::Number(x), Value::Number(y)) => compare_numbers(*x, *y),
        (Value::Text(x), Value::Text(y)) => compare_text(x, y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Error(x), Value::Error(y)) => x.code().cmp(&y.code()),
        _ => a.rank().cmp(&b.rank()),
    }
}

/// Compares numbers: both are rounded to 15 significant digits first, so binary
/// noise such as `0.1+0.2` versus `0.3` counts as equal.
pub fn compare_numbers(a: f64, b: f64) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    // Numbers further apart than the 15th digit can't round together, and rounding keeps their
    // order: skip the text round trip (this is on the sort and lookup hot path).
    if (a - b).abs() > a.abs().max(b.abs()) * 1e-13 {
        return a.partial_cmp(&b).unwrap_or(Ordering::Equal);
    }
    round15(a).partial_cmp(&round15(b)).unwrap_or(Ordering::Equal)
}

/// A number rounded to the 15 significant digits a spreadsheet keeps.
pub fn round15(x: f64) -> f64 {
    if !x.is_finite() || x == 0.0 { x } else { format!("{x:.14e}").parse().unwrap_or(x) }
}

/// `a + b` as a spreadsheet adds: a result that is only binary noise next to `a` (less than 8 times
/// its last binary digit) is exactly 0, so `0.1+0.2-0.3` is 0 and `1+1E-15-1` is 0 while `1+2E-15-1`
/// keeps its value (the rule for a final subtraction).
pub fn add_numbers(a: f64, b: f64) -> f64 {
    let r = a + b;
    // The power of two that `a` has, without its other digits.
    let power = f64::from_bits(a.to_bits() & f64::INFINITY.to_bits());
    if r != 0.0 && r.is_finite() && power.is_finite() && r.abs() < power * NOISE { 0.0 } else { r }
}

/// 2^-49: how close to cancelling an addition must come to count as exactly zero.
const NOISE: f64 = 1.0 / 562_949_953_421_312.0;

/// Sums numbers with [`add_numbers`] at each step.
pub fn sum_numbers<'a>(xs: impl IntoIterator<Item = &'a f64>) -> f64 {
    xs.into_iter().fold(0.0, |acc, x| add_numbers(acc, *x))
}

/// The order of text, whatever its case: spaces and signs, then digits, then letters, then other
/// scripts by their code points. Hyphens and apostrophes only settle the order of texts that are
/// otherwise the same (`coop`, `co-op`, `coops`).
pub fn compare_text(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().flat_map(char::to_lowercase).filter(|c| !aside(*c));
    let mut bi = b.chars().flat_map(char::to_lowercase).filter(|c| !aside(*c));
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => break,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x != y => return place(x).cmp(&place(y)),
            _ => {}
        }
    }
    if !a.contains(aside) && !b.contains(aside) {
        return Ordering::Equal;
    }
    // Each of the signs set aside, with how many characters come before it.
    let set_aside = |s: &str| {
        let mut before = 0;
        let each = s.chars().filter_map(|c| {
            before += usize::from(!aside(c));
            aside(c).then_some((before, c))
        });
        each.collect::<Vec<_>>()
    };
    set_aside(a).cmp(&set_aside(b))
}

/// Signs that count only between texts otherwise the same.
fn aside(c: char) -> bool {
    matches!(c, '-' | '\'')
}

/// Where a lowercase character stands among the others, each with a place of its own.
fn place(c: char) -> u32 {
    const SIGNS: &str = " !\"#$%&()*,./:;?@[\\]^_`{|}~+<=>";
    match c {
        '0'..='9' | 'a'..='z' => 256 + c as u32,
        c if !c.is_ascii() => 512 + c as u32,
        // Control characters come before everything.
        c => SIGNS.find(c).map_or(c as u32, |i| 128 + i as u32),
    }
}

/// Sorting order used by Sort (ascending): numbers, text, booleans, errors, then blanks last.
pub fn sort_compare(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Empty, Value::Empty) => Ordering::Equal,
        (Value::Empty, _) => Ordering::Greater,
        (_, Value::Empty) => Ordering::Less,
        (Value::Error(_), Value::Error(_)) => Ordering::Equal,
        _ => compare(a, b),
    }
}

/// Number → text the way `&`, CONCAT, LEN and other text functions convert it:
/// 15 significant digits; whole numbers up to 1E+19 are written out in full (digits past the
/// 15th as zeros), smaller numbers as decimals while that takes at most 18 decimal places, and
/// anything else in scientific notation (`1.5E+19`, `1E-20`).
pub fn number_to_text(n: f64) -> String {
    if n == 0.0 || !n.is_finite() {
        return "0".into();
    }
    let s = format!("{:.14e}", n.abs());
    let Some((mant, exp)) = s.split_once('e') else { return s };
    let e: i32 = exp.parse().unwrap_or(0);
    let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let sign = if n < 0.0 { "-" } else { "" };
    let nd = digits.len() as i32;
    let fixed = if e >= 0 { n.abs() <= 1e19 } else { -e + nd - 1 <= 18 };
    if !fixed {
        let mant = if nd > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits.to_string() };
        return format!("{sign}{mant}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
    }
    if e >= 0 {
        let int_len = (e + 1) as usize;
        if digits.len() <= int_len {
            format!("{sign}{digits}{}", "0".repeat(int_len - digits.len()))
        } else {
            format!("{sign}{}.{}", &digits[..int_len], &digits[int_len..])
        }
    } else {
        format!("{sign}0.{}{digits}", "0".repeat((-e - 1) as usize))
    }
}

/// Removes trailing zeros (and a trailing point) from a decimal string.
pub fn trim_decimal(s: &str) -> String {
    if s.contains('.') {
        let t = s.trim_end_matches('0').trim_end_matches('.');
        if t == "-0" { "0".into() } else { t.to_string() }
    } else {
        s.to_string()
    }
}

/// Scientific text like `1.23456789012346E+15` with up to `sig` significant digits.
pub fn sci_text(n: f64, sig: usize) -> String {
    let s = format!("{:.*e}", sig.saturating_sub(1), n);
    let Some((mant, exp)) = s.split_once('e') else { return s };
    let mant = trim_decimal(mant);
    let e: i32 = exp.parse().unwrap_or(0);
    format!("{}E{}{:02}", mant, if e < 0 { '-' } else { '+' }, e.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_text() {
        assert_eq!(number_to_text(1.0), "1");
        assert_eq!(number_to_text(-2.5), "-2.5");
        assert_eq!(number_to_text(0.1 + 0.2), "0.3");
        assert_eq!(number_to_text(123456789012345.0), "123456789012345");
        assert_eq!(number_to_text(1e15), "1000000000000000");
        assert_eq!(number_to_text(1234567890123456.0), "1234567890123460");
        assert_eq!(number_to_text(0.0001), "0.0001");
        assert_eq!(number_to_text(1e-10), "0.0000000001");
        assert_eq!(number_to_text(1e19), "10000000000000000000");
        assert_eq!(number_to_text(1.5e19), "1.5E+19");
        assert_eq!(number_to_text(-1.5e-16), "-0.00000000000000015");
        assert_eq!(number_to_text(1.23456789012345e-5), "1.23456789012345E-05");
        assert_eq!(number_to_text(1e-20), "1E-20");
        assert_eq!(number_to_text(1.0 / 3.0), "0.333333333333333");
    }

    #[test]
    fn coercion() {
        assert_eq!(Value::from("12").to_number(), Ok(12.0));
        assert_eq!(Value::from(" 1,234.5 ").to_number(), Ok(1234.5));
        assert_eq!(Value::from("50%").to_number(), Ok(0.5));
        assert_eq!(Value::from("abc").to_number(), Err(CellError::Value));
        assert_eq!(Value::Bool(true).to_number(), Ok(1.0));
        assert_eq!(Value::Empty.to_text(), Ok(String::new()));
        assert_eq!(Value::from("true").to_bool(), Ok(true));
        assert!(Value::number(f64::NAN).is_error());
    }

    #[test]
    fn comparisons() {
        assert_eq!(compare(&Value::from("abc"), &Value::from("ABC")), Ordering::Equal);
        assert_eq!(compare(&Value::Number(5.0), &Value::from("1")), Ordering::Less);
        assert_eq!(compare(&Value::from("z"), &Value::Bool(false)), Ordering::Less);
        assert_eq!(compare(&Value::Empty, &Value::Number(0.0)), Ordering::Equal);
        assert_eq!(sort_compare(&Value::Empty, &Value::Number(1.0)), Ordering::Greater);
    }

    #[test]
    fn errors() {
        for e in CellError::ALL {
            assert_eq!(CellError::parse(e.as_str()), Some(e));
        }
        assert_eq!(CellError::parse("#div/0!"), Some(CellError::Div0));
    }

    #[test]
    fn numbers_compare_at_15_significant_digits() {
        let num = Value::Number;
        assert_eq!(compare(&num(0.1 + 0.2), &num(0.3)), Ordering::Equal);
        assert_eq!(compare(&num(1.1 * 3.0), &num(3.3)), Ordering::Equal);
        assert_eq!(compare(&num(1.0), &num(1.0 + 1e-16)), Ordering::Equal);
        assert_ne!(compare(&num(0.1 + 0.2), &num(0.3)), Ordering::Greater);
        assert_eq!(compare(&num(1.0), &num(1.00000000000001)), Ordering::Less);
        assert_eq!(compare(&num(1.0), &num(2.0)), Ordering::Less);
    }

    #[test]
    fn arrays() {
        let a = Array::new(2, 2, vec![1.0.into(), 2.0.into(), 3.0.into(), 4.0.into()]).unwrap();
        assert_eq!(a.transpose().get(0, 1), Some(&Value::Number(3.0)));
        assert!(Array::new(2, 2, vec![]).is_none());
        let row = Array::row(vec![1.0.into(), 2.0.into()]);
        assert_eq!(row.get_broadcast(5, 1), Value::Number(2.0));
    }
}
