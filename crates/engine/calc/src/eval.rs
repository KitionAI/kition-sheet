//! The formula evaluator.
//!
//! Expressions evaluate to [`Ev`]: a value, a reference (one or more areas, kept unresolved so
//! `ROW`, `OFFSET`, `INDEX`, `:` and friends can work on references) or a lambda. Cell reads go
//! through [`Host`], which lets the recalculation engine evaluate dirty precedents on demand.

use std::sync::Arc;

use kition_sheet_core::{Array, CellError, CellRef, MAX_COLS, MAX_ROWS, RangeRef, Value, add_numbers, compare};
use kition_sheet_formula::{BinOp, Expr, RefKind, Reference, SheetSel, StructItem, StructRef, UnOp, given};
use kition_sheet_functions::{Arg, Ctx, FnSpec};
use kition_sheet_model::Workbook;

/// Largest array a reference may expand to.
pub const MAX_CELLS: u64 = 16_000_000;
/// References up to this many cells are read at their full size; larger ones (`A:A`, ranges
/// reserved for data to come such as `$A$2:$A$50000`) stop where nothing more is in them ([`Long`]),
/// so that formulas over them stay fast.
const FULL_SIZE_CELLS: u64 = 16_384;
const MAX_DEPTH: usize = 400;

/// A formula has the same text limit as a typed cell, in UTF-16 units.
const CELL_CHARS: usize = 32_767;

fn limit_text(value: &mut Value) {
    let over = |v: &Value| matches!(v, Value::Text(s) if s.len() > CELL_CHARS && s.encode_utf16().nth(CELL_CHARS).is_some());
    if over(value) {
        *value = Value::Error(CellError::Value);
    } else if let Value::Array(a) = value
        && a.data.iter().any(over)
    {
        for cell in &mut Arc::make_mut(a).data {
            if over(cell) {
                *cell = Value::Error(CellError::Value);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Area {
    pub sheet: usize,
    pub range: RangeRef,
}

#[derive(Clone, Debug)]
pub struct Lambda {
    pub params: Vec<String>,
    pub body: Expr,
    pub env: Vec<(String, Ev)>,
}

#[derive(Clone, Debug)]
pub enum Ev {
    V(Value),
    R(Vec<Area>),
    /// Several references, each by itself: `OFFSET(A1,{0;1;2},0)`.
    E(Arc<Each>),
    L(Arc<Lambda>),
    /// Nothing: what stands between the commas of `F(1,,2)`. A blank cell is `V(Value::Empty)`.
    Missing,
}

/// An array of references, or of the errors that stand for them.
#[derive(Clone, Debug)]
pub struct Each {
    rows: usize,
    cols: usize,
    data: Vec<Result<Area, CellError>>,
}

impl Each {
    /// The one at a place of a larger array, as [`Array::get_broadcast`] gives values.
    fn at(&self, r: usize, c: usize) -> Ev {
        let (r, c) = (if self.rows == 1 { 0 } else { r }, if self.cols == 1 { 0 } else { c });
        let one = if c < self.cols { self.data.get(r * self.cols + c).copied() } else { None };
        match one {
            Some(Ok(area)) => Ev::R(vec![area]),
            Some(Err(e)) => err(e),
            None => err(CellError::NA),
        }
    }
}

impl From<Value> for Ev {
    fn from(v: Value) -> Self {
        Ev::V(v)
    }
}

fn err(e: CellError) -> Ev {
    Ev::V(Value::Error(e))
}

/// What the evaluator needs from its surroundings.
pub trait Host {
    fn workbook(&self) -> &Workbook;
    /// The current value of a cell (evaluating it first if it is dirty).
    fn cell_value(&mut self, sheet: usize, c: CellRef) -> Value;
    fn now_serial(&self) -> f64;
    fn random(&mut self) -> f64;
    /// An expression is entered, and left: how deep the evaluation is nested.
    fn enter(&mut self) {}
    fn leave(&mut self) {}
    /// Whether the evaluation under way is given up: a cell it read has no value yet. Said apart
    /// from the values, so no function takes it for an error to catch or to leave out; what is
    /// answered from then on is dropped.
    fn given_up(&self) -> bool {
        false
    }
    /// Called when a volatile or dynamic-reference function is used.
    fn note_volatile(&mut self) {}
    /// The spill range of the dynamic array anchored at `anchor` (`None`: it doesn't spill).
    fn spill_range(&mut self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        self.workbook().sheet(sheet)?.spill_ranges.get(&anchor).copied()
    }
    /// Values of a block, row-major. Hosts can override with a sparse fast path.
    fn range_values(&mut self, sheet: usize, range: RangeRef) -> Vec<Value> {
        range.iter().map(|c| self.cell_value(sheet, c)).collect()
    }
    /// How many rows and columns of a sheet hold all that is in it, and a blank one after its cells
    /// ([`sheet_extent`], which walks every stored row). Hosts that keep the workbook unchanged while
    /// evaluating can remember it.
    fn extent(&mut self, sheet: usize) -> (u32, u32) {
        sheet_extent(self.workbook(), sheet)
    }
    /// The last row, and the last column, of an area with something in it. The array of the formula at
    /// `except` counts for nothing.
    fn last_row(&mut self, a: &Area, except: Option<CellRef>) -> Option<u32> {
        self.workbook().sheet(a.sheet).and_then(|s| s.last_row_in(a.range, except))
    }
    fn last_col(&mut self, a: &Area, except: Option<CellRef>) -> Option<u32> {
        self.workbook().sheet(a.sheet).and_then(|s| s.last_col_in(a.range, except))
    }
}

/// How many rows and columns of a sheet hold all that is in it, and a blank one after its cells. Those of
/// arrays have none after them, as an array of `INDIRECT("A:A")` would be longer at each calculation.
pub(crate) fn sheet_extent(wb: &Workbook, sheet: usize) -> (u32, u32) {
    let Some(sheet) = wb.sheet(sheet) else { return (0, 0) };
    let cells = sheet.cells.used_range().map_or((1, 1), |r| (r.end.row + 2, r.end.col + 2));
    sheet.used_range().map_or(cells, |r| (cells.0.max(r.end.row + 1), cells.1.max(r.end.col + 1)))
}

/// The long references of a formula ([`FULL_SIZE_CELLS`]), which are read as far as there is
/// something in them, and one blank cell further where there is one: `MATCH(TRUE,A:A="",0)`. All are read as far as the one with the most, so `A:A*Sheet2!B:B` has a pair
/// for every row, and one that is not long itself goes with those of its size
/// (`(A2:A9000="x")*B2:D9000`).
#[derive(Clone, Debug)]
pub struct Long {
    areas: Vec<Area>,
    /// The formula has references that are known only while it is evaluated.
    dynamic: bool,
    /// How many rows and columns are read at least: all whose places the formula asks for
    /// (`ROW(A1:A20000)`).
    least: (u32, u32),
    /// The formula reads what is in them, and does not only ask where they are.
    read: bool,
    /// How many rows and columns all are read.
    reach: Option<(u32, u32)>,
}

impl Default for Long {
    fn default() -> Self {
        Long { areas: Vec::new(), dynamic: true, least: (0, 0), read: true, reach: None }
    }
}

pub(crate) fn is_long(r: &RangeRef) -> bool {
    r.is_full_cols() || r.is_full_rows() || u64::from(r.height()) * u64::from(r.width()) > FULL_SIZE_CELLS
}

/// Whether a long reference goes on downwards, and to the right.
fn directions(r: &RangeRef) -> (bool, bool) {
    if r.is_full_cols() || r.is_full_rows() { (r.is_full_cols(), r.is_full_rows()) } else { (r.height() >= r.width(), r.height() < r.width()) }
}

impl Long {
    /// Of the references of the formula `e` ([`precedents`]).
    pub(crate) fn of(areas: &[Area], dynamic: bool, e: &Expr) -> Self {
        let mut long: Vec<Area> = areas.iter().filter(|a| is_long(&a.range)).copied().collect();
        if !long.is_empty() {
            let sizes: Vec<(Option<u32>, Option<u32>)> = long
                .iter()
                .map(|a| {
                    let (down, right) = directions(&a.range);
                    (down.then_some(a.range.height()), right.then_some(a.range.width()))
                })
                .collect();
            let goes = |r: &RangeRef| !r.is_single() && sizes.iter().any(|(h, w)| *h == Some(r.height()) || *w == Some(r.width()));
            long.extend(areas.iter().filter(|a| !is_long(&a.range) && goes(&a.range)).copied());
        }
        let (mut least, mut all, mut asked) = ((0, 0), 0, 0);
        if !long.is_empty() {
            e.walk(&mut |x| match x {
                Expr::Ref(r) if is_long(&r.range()) => all += 1,
                Expr::Call(name, args) if matches!(name.as_str(), "ROW" | "COLUMN") => {
                    let Some(Expr::Ref(r)) = args.first() else { return };
                    let r = r.range();
                    asked += usize::from(is_long(&r));
                    if is_long(&r) && !r.is_full_cols() && !r.is_full_rows() {
                        let (down, right) = directions(&r);
                        least = (least.0.max(if down { r.height() } else { 0 }), least.1.max(if right { r.width() } else { 0 }));
                    }
                }
                _ => {}
            });
        }
        Long { areas: long, dynamic, least, read: all != asked, reach: None }
    }
}

pub struct Evaluator<'h> {
    pub host: &'h mut dyn Host,
    pub sheet: usize,
    pub at: CellRef,
    /// The long references of the formula that is evaluated.
    pub long: Long,
    /// The cells of the sheet that the formula has read and that are not all above it or all to the
    /// left of it: where an array of it might lie.
    pub read: Vec<RangeRef>,
    env: Vec<(String, Ev)>,
    depth: usize,
}

struct FnCtx<'a, 'h> {
    ev: &'a mut Evaluator<'h>,
}

impl Ctx for FnCtx<'_, '_> {
    fn date_system(&self) -> kition_sheet_core::DateSystem {
        self.ev.host.workbook().date_system
    }
    fn now_serial(&self) -> f64 {
        self.ev.host.now_serial()
    }
    fn random(&mut self) -> f64 {
        self.ev.host.random()
    }
}

impl<'h> Evaluator<'h> {
    pub fn new(host: &'h mut dyn Host, sheet: usize, at: CellRef) -> Self {
        Evaluator { host, sheet, at, long: Long::default(), read: Vec::new(), env: Vec::new(), depth: 0 }
    }

    /// Evaluates to a value (references are dereferenced; multi-cell → array).
    pub fn value(&mut self, e: &Expr) -> Value {
        let ev = self.eval(e);
        let reference = matches!(ev, Ev::R(_));
        let mut value = self.deref(ev);
        if reference && self.depth == 0 {
            limit_text(&mut value);
        }
        value
    }

    fn resolve_sheet(&self, s: &SheetSel) -> Result<Vec<usize>, CellError> {
        let wb = self.host.workbook();
        match s {
            SheetSel::Current => Ok(vec![self.sheet]),
            SheetSel::Named(n) => wb.sheet_index(n).map(|i| vec![i]).ok_or(CellError::Ref),
            SheetSel::Span(a, b) => {
                let (i, j) = (wb.sheet_index(a).ok_or(CellError::Ref)?, wb.sheet_index(b).ok_or(CellError::Ref)?);
                Ok((i.min(j)..=i.max(j)).collect())
            }
        }
    }

    pub fn reference_areas(&self, r: &Reference) -> Result<Vec<Area>, CellError> {
        let range = r.range();
        Ok(self.resolve_sheet(&r.sheet)?.into_iter().map(|sheet| Area { sheet, range }).collect())
    }

    /// Dereferences: one cell → its value; a block → an array (trimmed to the used range);
    /// several areas → `#VALUE!`.
    pub fn deref(&mut self, ev: Ev) -> Value {
        match ev {
            Ev::V(v) => v,
            Ev::Missing => Value::Empty,
            Ev::L(_) => Value::Error(CellError::Calc),
            // The value of each that is one cell.
            Ev::E(each) => {
                let mut data = Vec::with_capacity(each.data.len());
                for one in &each.data {
                    data.push(match one {
                        Ok(a) if a.range.is_single() => self.cell(a.sheet, a.range.start),
                        Ok(_) => Value::Error(CellError::Value),
                        Err(e) => Value::Error(*e),
                    });
                }
                Array::new(each.rows, each.cols, data).map(Value::from).unwrap_or(Value::Error(CellError::Value))
            }
            Ev::R(areas) => match areas.as_slice() {
                [a] => self.area_value(a),
                _ => Value::Error(CellError::Value),
            },
        }
    }

    /// The value of a cell that the formula reads.
    fn cell(&mut self, sheet: usize, c: CellRef) -> Value {
        self.reads(sheet, RangeRef::cell(c));
        self.host.cell_value(sheet, c)
    }

    fn reads(&mut self, sheet: usize, range: RangeRef) {
        if sheet == self.sheet && range.end.row >= self.at.row && range.end.col >= self.at.col && self.read.last() != Some(&range) {
            self.read.push(range);
        }
    }

    pub fn area_value(&mut self, a: &Area) -> Value {
        if a.range.is_single() {
            return self.cell(a.sheet, a.range.start);
        }
        self.reads(a.sheet, a.range);
        // A reference keeps its size, so the array has its shape and its blanks count
        // (`=A1:A10`, `SUMPRODUCT(--(A1:A10=""))`).
        let range = self.trim(a);
        let (h, w) = (range.height() as usize, range.width() as usize);
        if (h as u64) * (w as u64) > MAX_CELLS {
            return Value::Error(CellError::Num);
        }
        let data = self.host.range_values(a.sheet, range);
        Array::new(h, w, data).map(Value::from).unwrap_or(Value::Error(CellError::Value))
    }

    /// As much of a long reference as is read (from its first cell, so positions stay right). Any other
    /// is read whole.
    pub fn trim(&mut self, a: &Area) -> RangeRef {
        let known = self.long.areas.contains(a);
        if (!known && !is_long(&a.range)) || self.host.workbook().sheet(a.sheet).is_none() {
            return a.range;
        }
        let (mut rows, mut cols) = match self.long.reach {
            Some(reach) => reach,
            None => {
                let mut all = self.long.least;
                for a in self.long.areas.clone() {
                    let (rows, cols) = self.reach(&a);
                    all = (all.0.max(rows), all.1.max(cols));
                }
                self.long.reach = Some(all);
                all
            }
        };
        if !known {
            let own = self.reach(a);
            (rows, cols) = (rows.max(own.0), cols.max(own.1));
        }
        let (start, end) = (a.range.start, a.range.end);
        let (down, right) = directions(&a.range);
        let up_to = |goes: bool, start: u32, end: u32, reach: u32| if goes { end.min(start.saturating_add(reach.max(1) - 1)) } else { end };
        RangeRef::new(start, CellRef::new(up_to(down, start.row, end.row, rows), up_to(right, start.col, end.col, cols)))
    }

    /// How many rows and columns of a long reference have something in them, on the sides it goes on,
    /// and one more.
    fn reach(&mut self, a: &Area) -> (u32, u32) {
        let (down, right) = directions(&a.range);
        let (rows, cols) = if self.long.dynamic {
            self.host.extent(a.sheet)
        } else {
            let blank = u32::from(self.long.read);
            let past = |last: Option<u32>| last.map_or(0, |last| last + 1 + blank);
            let own = (a.sheet == self.sheet && a.range.contains(self.at)).then_some(self.at);
            (if down { past(self.host.last_row(a, own)) } else { 0 }, if right { past(self.host.last_col(a, own)) } else { 0 })
        };
        (if down { rows.saturating_sub(a.range.start.row) } else { 0 }, if right { cols.saturating_sub(a.range.start.col) } else { 0 })
    }

    pub fn eval(&mut self, e: &Expr) -> Ev {
        if self.host.given_up() {
            return Ev::V(Value::Empty);
        }
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return err(CellError::Calc);
        }
        self.host.enter();
        let mut r = self.eval_inner(e);
        self.host.leave();
        self.depth -= 1;
        // An enclosing IFERROR can handle the error before the result reaches the cell.
        if let Ev::V(value) = &mut r {
            limit_text(value);
        }
        r
    }

    fn eval_inner(&mut self, e: &Expr) -> Ev {
        match e {
            Expr::Number(n) => Ev::V(Value::number(*n)),
            Expr::Text(t) => Ev::V(Value::Text(t.clone())),
            Expr::Bool(b) => Ev::V(Value::Bool(*b)),
            Expr::Error(x) => err(*x),
            Expr::Missing => Ev::Missing,
            Expr::Paren(x) => self.eval(x),
            Expr::Array(rows) => {
                let h = rows.len();
                let w = rows.first().map_or(0, Vec::len);
                let mut data = Vec::with_capacity(h * w);
                for row in rows {
                    for el in row {
                        let v = self.value(el);
                        data.push(v);
                    }
                }
                Ev::V(Array::new(h, w, data).map(Value::from).unwrap_or(Value::Error(CellError::Value)))
            }
            Expr::Ref(r) => match self.reference_areas(r) {
                Ok(a) => Ev::R(a),
                Err(x) => err(x),
            },
            Expr::Name(n) => self.name(n),
            Expr::Struct(s) => self.structured(s),
            Expr::Unary(op, x) => self.unary(*op, x),
            Expr::Binary(op, a, b) => self.binary(*op, a, b),
            Expr::Call(name, args) => self.call(name, args),
            Expr::Invoke(callee, args) => {
                let f = self.eval(callee);
                match f {
                    Ev::L(l) => self.apply_lambda(&l, args),
                    Ev::V(Value::Error(x)) => err(x),
                    _ => err(CellError::Value),
                }
            }
        }
    }

    fn name(&mut self, n: &str) -> Ev {
        if let Some((_, v)) = self.env.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(n)) {
            return v.clone();
        }
        let wb = self.host.workbook();
        // Sheet-qualified `Sheet1!Name`.
        let (scope_sheet, bare) = match n.split_once('!') {
            Some((s, b)) => match wb.sheet_index(s.trim_matches('\'')) {
                Some(i) => (i, b),
                None => return err(CellError::Name),
            },
            None => (self.sheet, n),
        };
        if let Some(def) = wb.name(bare, scope_sheet) {
            let text = def.formula.clone();
            let scope = def.scope.unwrap_or(self.sheet);
            return match kition_sheet_formula::parse(&text) {
                Ok(expr) => {
                    // Unqualified references in a name refer to the scope sheet, and it knows none of
                    // the names that the formula it stands in gives.
                    let saved = (std::mem::replace(&mut self.sheet, scope), std::mem::take(&mut self.env));
                    let r = self.eval(&expr);
                    (self.sheet, self.env) = saved;
                    r
                }
                Err(_) => err(CellError::Name),
            };
        }
        // A table name alone means its data body.
        if let Some((si, ti)) = wb.table(bare)
            && let Some(t) = wb.sheet(si).and_then(|s| s.tables.get(ti))
            && let Some(d) = t.data_range()
        {
            return Ev::R(vec![Area { sheet: si, range: d }]);
        }
        err(CellError::Name)
    }

    fn structured(&mut self, s: &StructRef) -> Ev {
        let wb = self.host.workbook();
        let found = if s.table.is_empty() {
            wb.sheet(self.sheet).and_then(|sh| sh.tables.iter().position(|t| t.range.contains(self.at)).map(|ti| (self.sheet, ti)))
        } else {
            wb.table(&s.table)
        };
        let Some((si, ti)) = found else { return err(CellError::Ref) };
        let Some(t) = wb.sheet(si).and_then(|sh| sh.tables.get(ti)) else { return err(CellError::Ref) };
        let mut r0 = t.range.start.row;
        let mut r1 = t.range.end.row;
        let data = t.data_range();
        let items = &s.specifiers;
        if items.is_empty() || items == &[StructItem::Data] {
            match data {
                Some(d) => {
                    r0 = d.start.row;
                    r1 = d.end.row;
                }
                None => return err(CellError::Ref),
            }
        } else if items.contains(&StructItem::ThisRow) {
            if self.at.row < t.range.start.row || self.at.row > t.range.end.row {
                return err(CellError::Value);
            }
            r0 = self.at.row;
            r1 = self.at.row;
        } else if !items.contains(&StructItem::All) {
            let has = |i: StructItem| items.contains(&i);
            let hdr = t.header_row.then_some(t.range.start.row);
            let tot = t.totals_row.then_some(t.range.end.row);
            let mut lo = u32::MAX;
            let mut hi = 0;
            let mut add = |a: u32, b: u32| {
                lo = lo.min(a);
                hi = hi.max(b);
            };
            if has(StructItem::Headers) {
                match hdr {
                    Some(h) => add(h, h),
                    None => return err(CellError::Ref),
                }
            }
            if has(StructItem::Data)
                && let Some(d) = data
            {
                add(d.start.row, d.end.row);
            }
            if has(StructItem::Totals) {
                match tot {
                    Some(h) => add(h, h),
                    None => return err(CellError::Ref),
                }
            }
            if lo > hi {
                return err(CellError::Ref);
            }
            r0 = lo;
            r1 = hi;
        }
        let (mut c0, mut c1) = (t.range.start.col, t.range.end.col);
        if let Some(a) = &s.col_start {
            let Some(i) = t.column_index(a) else { return err(CellError::Ref) };
            c0 = t.range.start.col + i as u32;
            c1 = c0;
            if let Some(b) = &s.col_end {
                let Some(j) = t.column_index(b) else { return err(CellError::Ref) };
                let cj = t.range.start.col + j as u32;
                c0 = c0.min(cj);
                c1 = c1.max(cj);
            }
        }
        Ev::R(vec![Area { sheet: si, range: RangeRef::new(CellRef::new(r0, c0), CellRef::new(r1, c1)) }])
    }

    fn unary(&mut self, op: UnOp, x: &Expr) -> Ev {
        if op == UnOp::Spill {
            return match self.eval(x) {
                Ev::R(areas) => match areas.as_slice() {
                    [a] if a.range.is_single() => match self.host.spill_range(a.sheet, a.range.start) {
                        Some(range) => Ev::R(vec![Area { sheet: a.sheet, range }]),
                        None => err(CellError::Ref),
                    },
                    _ => err(CellError::Ref),
                },
                Ev::V(Value::Error(e)) => err(e),
                _ => err(CellError::Ref),
            };
        }
        if op == UnOp::At {
            let ev = self.eval(x);
            return match ev {
                Ev::R(areas) => match areas.as_slice() {
                    [a] => match self.implicit_intersect(a) {
                        Some(c) => Ev::V(self.cell(a.sheet, c)),
                        None => err(CellError::Value),
                    },
                    _ => err(CellError::Value),
                },
                Ev::V(v) => Ev::V(v.scalar()),
                Ev::E(each) => match each.at(0, 0) {
                    Ev::R(areas) => match areas.first().and_then(|a| self.implicit_intersect(a).map(|c| (a.sheet, c))) {
                        Some((sheet, c)) => Ev::V(self.cell(sheet, c)),
                        None => err(CellError::Value),
                    },
                    other => other,
                },
                l => l,
            };
        }
        let v = self.value(x);
        Ev::V(map_unary(
            &v,
            &|n| match op {
                UnOp::Neg => Value::number(-n),
                UnOp::Plus => Value::number(n),
                UnOp::Percent => Value::number(n / 100.0),
                UnOp::At | UnOp::Spill => Value::number(n),
            },
            op == UnOp::Plus,
        ))
    }

    fn implicit_intersect(&self, a: &Area) -> Option<CellRef> {
        intersection(&a.range, self.at)
    }

    fn binary(&mut self, op: BinOp, a: &Expr, b: &Expr) -> Ev {
        match op {
            BinOp::Range => {
                let (x, y) = (self.eval(a), self.eval(b));
                let (Ev::R(xa), Ev::R(ya)) = (&x, &y) else {
                    if let Ev::V(Value::Error(e)) = x {
                        return err(e);
                    }
                    if let Ev::V(Value::Error(e)) = y {
                        return err(e);
                    }
                    return err(CellError::Value);
                };
                let all: Vec<&Area> = xa.iter().chain(ya.iter()).collect();
                let Some(first) = all.first() else { return err(CellError::Ref) };
                if all.iter().any(|ar| ar.sheet != first.sheet) {
                    return err(CellError::Value);
                }
                let mut r = first.range;
                for ar in &all {
                    r = r.union(&ar.range);
                }
                Ev::R(vec![Area { sheet: first.sheet, range: r }])
            }
            BinOp::Union => {
                let (x, y) = (self.eval(a), self.eval(b));
                match (x, y) {
                    (Ev::R(mut xa), Ev::R(ya)) => {
                        xa.extend(ya);
                        Ev::R(xa)
                    }
                    (Ev::V(Value::Error(e)), _) | (_, Ev::V(Value::Error(e))) => err(e),
                    _ => err(CellError::Value),
                }
            }
            BinOp::Intersect => {
                let (x, y) = (self.eval(a), self.eval(b));
                match (x, y) {
                    (Ev::R(xa), Ev::R(ya)) => {
                        let mut out = Vec::new();
                        for p in &xa {
                            for q in &ya {
                                if p.sheet == q.sheet
                                    && let Some(i) = p.range.intersection(&q.range)
                                {
                                    out.push(Area { sheet: p.sheet, range: i });
                                }
                            }
                        }
                        if out.is_empty() { err(CellError::Null) } else { Ev::R(out) }
                    }
                    (Ev::V(Value::Error(e)), _) | (_, Ev::V(Value::Error(e))) => err(e),
                    _ => err(CellError::Value),
                }
            }
            _ => {
                // `a+b+c+…` parses as a tree as deep as it has terms: its left side is worked out
                // term by term, not nested.
                let mut rest = vec![(op, b)];
                let mut first = a;
                while let Expr::Binary(op, a, b) = first
                    && !matches!(op, BinOp::Range | BinOp::Union | BinOp::Intersect)
                {
                    rest.push((*op, b));
                    first = a;
                }
                let mut x = self.value(first);
                for (op, b) in rest.into_iter().rev() {
                    let y = self.value(b);
                    x = binary_values(op, &x, &y);
                }
                Ev::V(x)
            }
        }
    }

    // ------------------------------------------------------------------ calls

    fn arg_ev(&mut self, args: &[Expr], i: usize) -> Option<Ev> {
        args.get(i).map(|e| self.eval(e))
    }
    fn arg_val(&mut self, args: &[Expr], i: usize) -> Option<Value> {
        args.get(i).map(|e| self.value(e))
    }
    fn arg_num(&mut self, args: &[Expr], i: usize, default: f64) -> Result<f64, CellError> {
        match args.get(i) {
            None | Some(Expr::Missing) => Ok(default),
            Some(e) => {
                let v = self.value(e);
                v.scalar().to_number()
            }
        }
    }

    fn call(&mut self, name: &str, args: &[Expr]) -> Ev {
        // A LAMBDA is called by the name LET gives it, also where a function is called so, but for the
        // two that give names.
        if !matches!(name, "LET" | "LAMBDA")
            && let Some((_, Ev::L(given))) = self.env.iter().rev().find(|(own, _)| own.eq_ignore_ascii_case(name))
        {
            let given = given.clone();
            return self.apply_lambda(&given, args);
        }
        match name {
            "IF" => {
                if args.is_empty() || args.len() > 3 {
                    return err(CellError::Value);
                }
                let c = self.arg_val(args, 0).unwrap_or_default();
                if let Value::Array(arr) = &c {
                    // Array condition: element-wise.
                    let t = self.arg_val(args, 1).unwrap_or(Value::Bool(true));
                    let f = if args.len() > 2 { self.arg_val(args, 2).unwrap_or(Value::Bool(false)) } else { Value::Bool(false) };
                    return Ev::V(zip3(arr, &t, &f, |c, t, f| match c.to_bool() {
                        Ok(true) => t.clone(),
                        Ok(false) => f.clone(),
                        Err(e) => Value::Error(e),
                    }));
                }
                match c.to_bool() {
                    Ok(true) => match args.get(1) {
                        Some(Expr::Missing) => Ev::V(Value::Number(0.0)),
                        Some(e) => self.eval(e),
                        None => Ev::V(Value::Bool(true)),
                    },
                    Ok(false) => match args.get(2) {
                        Some(Expr::Missing) => Ev::V(Value::Number(0.0)),
                        Some(e) => self.eval(e),
                        None => Ev::V(Value::Bool(false)),
                    },
                    Err(e) => err(e),
                }
            }
            "IFS" => {
                if args.len() < 2 || !args.len().is_multiple_of(2) {
                    return err(CellError::Value);
                }
                self.ifs(args)
            }
            "IFERROR" | "IFNA" => {
                if args.len() != 2 {
                    return err(CellError::Value);
                }
                let v = match self.arg_ev(args, 0).unwrap_or(Ev::V(Value::Empty)) {
                    v @ (Ev::E(_) | Ev::Missing) => Ev::V(self.deref(v)),
                    v => v,
                };
                let na_only = name == "IFNA";
                let catch = |v: &Value| v.as_error().is_some_and(|e| !na_only || e == CellError::NA);
                let val = match &v {
                    Ev::V(val) => val.clone(),
                    Ev::R(_) => self.deref(v.clone()),
                    _ => return v,
                };
                match &val {
                    e @ Value::Error(_) if catch(e) => self.eval(&args[1]),
                    Value::Array(a) if a.data.iter().any(catch) => {
                        // Each error has the other value of its own place.
                        let alt = self.arg_val(args, 1).unwrap_or_default();
                        Ev::V(zip2(&val, &alt, |x, alt| if catch(x) { alt.clone() } else { x.clone() }))
                    }
                    _ => v,
                }
            }
            "CHOOSE" => {
                if args.len() < 2 {
                    return err(CellError::Value);
                }
                let place = |v: &Value| match v.to_number() {
                    Ok(n) if n >= 1.0 && n < args.len() as f64 => Ok(n as usize),
                    Ok(_) => Err(CellError::Value),
                    Err(e) => Err(e),
                };
                match self.value(&args[0]) {
                    Value::Array(places) => {
                        // `CHOOSE({1,2},B1:B9,A1:A9)`: each place of the result is of the one chosen there.
                        let mut chosen: Vec<Option<Value>> = vec![None; args.len()];
                        for i in places.data.iter().filter_map(|v| place(v).ok()) {
                            if let (Some(None), Some(e)) = (chosen.get(i), args.get(i)) {
                                chosen[i] = Some(self.value(e));
                            }
                        }
                        let places = Value::Array(places);
                        let (rows, cols) = shape_of(chosen.iter().flatten().chain([&places]));
                        Ev::V(filled(rows, cols, |r, c| match place(&part(&places, r, c)) {
                            Ok(i) => chosen.get(i).and_then(Option::as_ref).map_or(Value::Error(CellError::Value), |v| part(v, r, c)),
                            Err(e) => Value::Error(e),
                        }))
                    }
                    v => match place(&v) {
                        Ok(i) => self.eval(&args[i]),
                        Err(e) => err(e),
                    },
                }
            }
            "SWITCH" => {
                if args.len() < 3 {
                    return err(CellError::Value);
                }
                let v = self.arg_val(args, 0).unwrap_or_default();
                self.switch(&v, &args[1..])
            }
            "ROW" | "COLUMN" => {
                let is_row = name == "ROW";
                if args.is_empty() || matches!(args.first(), Some(Expr::Missing)) {
                    return Ev::V(Value::number(if is_row { self.at.row + 1 } else { self.at.col + 1 } as f64));
                }
                match self.eval(&args[0]) {
                    Ev::E(each) => Ev::V(filled(each.rows, each.cols, |r, c| match each.at(r, c) {
                        Ev::R(a) => a.first().map_or(Value::Error(CellError::Ref), |a| {
                            Value::number(f64::from(if is_row { a.range.start.row } else { a.range.start.col }) + 1.0)
                        }),
                        Ev::V(v) => v,
                        _ => Value::Error(CellError::Value),
                    })),
                    Ev::R(a) => {
                        let Some(a) = a.first() else { return err(CellError::Ref) };
                        let full = a.range.is_full_cols() || a.range.is_full_rows();
                        let r = if full || self.long.areas.contains(a) { self.trim(a) } else { a.range };
                        if is_row {
                            let rows: Vec<Value> = (r.start.row..=r.end.row).map(|x| Value::number(x as f64 + 1.0)).collect();
                            if rows.len() == 1 { Ev::V(rows.into_iter().next().unwrap_or_default()) } else { Ev::V(Array::column(rows).into()) }
                        } else {
                            let cols: Vec<Value> = (r.start.col..=r.end.col).map(|x| Value::number(x as f64 + 1.0)).collect();
                            if cols.len() == 1 { Ev::V(cols.into_iter().next().unwrap_or_default()) } else { Ev::V(Array::row(cols).into()) }
                        }
                    }
                    Ev::V(Value::Error(e)) => err(e),
                    _ => err(CellError::Value),
                }
            }
            "ROWS" | "COLUMNS" => {
                if args.len() != 1 {
                    return err(CellError::Value);
                }
                let is_rows = name == "ROWS";
                match self.eval(&args[0]) {
                    Ev::R(a) => match a.as_slice() {
                        [a] => Ev::V(Value::number(if is_rows { a.range.height() } else { a.range.width() } as f64)),
                        _ => err(CellError::Ref),
                    },
                    Ev::V(Value::Array(arr)) => Ev::V(Value::number(if is_rows { arr.rows } else { arr.cols } as f64)),
                    Ev::V(Value::Error(e)) => err(e),
                    Ev::V(_) | Ev::Missing => Ev::V(Value::Number(1.0)),
                    Ev::E(each) => Ev::V(Value::number(if is_rows { each.rows } else { each.cols } as f64)),
                    Ev::L(_) => err(CellError::Value),
                }
            }
            "AREAS" => match args.first().map(|a| self.eval(a)) {
                Some(Ev::R(a)) => Ev::V(Value::number(a.len() as f64)),
                Some(Ev::V(Value::Error(e))) => err(e),
                _ => err(CellError::Value),
            },
            "ISREF" => Ev::V(Value::Bool(matches!(args.first().map(|a| self.eval(a)), Some(Ev::R(_) | Ev::E(_))))),
            // One for each cell.
            "ISFORMULA" => {
                let Some(Ev::R(a)) = args.first().map(|a| self.eval(a)) else { return err(CellError::NA) };
                let Some(a) = a.first() else { return err(CellError::NA) };
                let r = self.trim(a);
                if r.count() > MAX_CELLS {
                    return err(CellError::Num);
                }
                let sheet = self.host.workbook().sheet(a.sheet);
                let has = |at| Value::Bool(sheet.and_then(|s| s.cell(at)).is_some_and(|c| c.formula.is_some()));
                if r.is_single() {
                    return Ev::V(has(r.start));
                }
                Ev::V(filled(r.height() as usize, r.width() as usize, |row, col| {
                    has(CellRef::new(r.start.row + row as u32, r.start.col + col as u32))
                }))
            }
            "FORMULATEXT" => {
                let Some(Ev::R(a)) = args.first().map(|a| self.eval(a)) else { return err(CellError::NA) };
                let Some(a) = a.first() else { return err(CellError::NA) };
                match self.host.workbook().sheet(a.sheet).and_then(|s| s.cell(a.range.start)).and_then(|c| c.formula.clone()) {
                    Some(f) => Ev::V(Value::text(format!("={}", f.text))),
                    None => err(CellError::NA),
                }
            }
            "SHEET" | "SHEETS" => {
                let wb = self.host.workbook();
                if args.is_empty() {
                    return Ev::V(Value::number(if name == "SHEET" { self.sheet + 1 } else { wb.sheets.len() } as f64));
                }
                match self.eval(&args[0]) {
                    Ev::R(a) => {
                        if name == "SHEET" {
                            a.first().map_or(err(CellError::Ref), |a| Ev::V(Value::number(a.sheet as f64 + 1.0)))
                        } else {
                            let mut s: Vec<usize> = a.iter().map(|x| x.sheet).collect();
                            s.dedup();
                            Ev::V(Value::number(s.len() as f64))
                        }
                    }
                    Ev::V(Value::Text(t)) if name == "SHEET" => {
                        let wb = self.host.workbook();
                        wb.sheet_index(&t).map_or(err(CellError::NA), |i| Ev::V(Value::number(i as f64 + 1.0)))
                    }
                    _ => err(CellError::NA),
                }
            }
            "OFFSET" => self.offset(args),
            "INDIRECT" => self.indirect(args),
            "INDEX" => self.index(args),
            "CELL" => self.cell_info(args),
            "SUBTOTAL" | "AGGREGATE" => self.subtotal(name, args),
            "N" | "T" if args.len() == 1 => self.plain_part(name, &args[0]),
            "XLOOKUP" => self.xlookup(args),
            "TEXT" => {
                if args.len() != 2 {
                    return err(CellError::Value);
                }
                let v = self.arg_val(args, 0).unwrap_or_default();
                let f = self.arg_val(args, 1).unwrap_or_default();
                let sys = self.host.workbook().date_system;
                let one = |v: &Value, f: &Value| -> Value {
                    if let Value::Error(e) = v {
                        return Value::Error(*e);
                    }
                    let code = match f.to_text() {
                        Ok(c) => c,
                        Err(e) => return Value::Error(e),
                    };
                    match kition_sheet_numfmt::text_function(v, &code, sys) {
                        Ok(s) => Value::text(s),
                        Err(e) => Value::Error(e),
                    }
                };
                Ev::V(zip2(&v, &f, one))
            }
            "LET" => self.let_(args),
            "LAMBDA" => {
                if args.is_empty() {
                    return err(CellError::Value);
                }
                let mut params = Vec::new();
                for p in &args[..args.len() - 1] {
                    match p {
                        Expr::Name(n) => params.push(n.trim_start_matches('[').trim_end_matches(']').to_string()),
                        _ => return err(CellError::Value),
                    }
                }
                let Some(body) = args.last() else { return err(CellError::Value) };
                Ev::L(Arc::new(Lambda { params, body: body.clone(), env: self.env.clone() }))
            }
            "ISOMITTED" => {
                let r = matches!(args.first(), Some(Expr::Name(n)) if self.env.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(n)).is_some_and(|(_, v)| matches!(v, Ev::Missing)));
                Ev::V(Value::Bool(r))
            }
            "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY" => self.higher_order(name, args),
            "GROUPBY" | "PIVOTBY" => self.group_by(name, args),
            "NOW" | "TODAY" | "RAND" | "RANDBETWEEN" | "RANDARRAY" => {
                self.host.note_volatile();
                self.builtin(name, args)
            }
            _ => self.builtin(name, args),
        }
    }

    fn builtin(&mut self, name: &str, args: &[Expr]) -> Ev {
        let Some(spec) = kition_sheet_functions::lookup(name) else {
            // A defined name holding a LAMBDA, or a LET-bound lambda.
            if let Ev::L(l) = self.name(name) {
                return self.apply_lambda(&l, args);
            }
            return err(CellError::Name);
        };
        if args.len() < spec.min_args || args.len() > spec.max_args {
            return err(CellError::Value);
        }
        let mut given: Vec<Ev> = args.iter().map(|e| self.eval(e)).collect();
        // It has the text of one range.
        if name == "PHONETIC" && matches!(given.as_slice(), [Ev::R(areas)] if areas.len() > 1) {
            return err(CellError::NA);
        }
        if kition_sheet_functions::is_database(name) {
            given = self.with_computed_criteria(given);
        }
        self.builtin_of(spec, given)
    }

    /// A criteria formula under a label that is no column of the database is written for the first
    /// record and holds or not for each: `=T2>AVERAGE($T$2:$T$5)`. Its answers become a column of
    /// the database, and the criterion TRUE of that column.
    fn with_computed_criteria(&mut self, given: Vec<Ev>) -> Vec<Ev> {
        let [Ev::R(db), field, Ev::R(criteria)] = given.as_slice() else { return given };
        let ([db], [criteria]) = (db.as_slice(), criteria.as_slice()) else { return given };
        let (criteria, field) = (*criteria, field.clone());
        let Value::Array(conditions) = self.area_value(&criteria) else { return given };
        let computed: Vec<(usize, usize, Arc<Expr>)> = {
            let Some(sheet) = self.host.workbook().sheet(criteria.sheet) else { return given };
            (1..conditions.rows)
                .flat_map(|r| (0..conditions.cols).map(move |c| (r, c)))
                .filter_map(|(r, c)| {
                    let at = CellRef::new(criteria.range.start.row + r as u32, criteria.range.start.col + c as u32);
                    Some((r, c, sheet.cell(at)?.formula.as_ref()?.expr_arc()?))
                })
                .collect()
        };
        if computed.is_empty() {
            return given;
        }
        let Value::Array(table) = self.area_value(&db.clone()) else { return given };
        let labelled = |c: usize| conditions.get(0, c).is_some_and(|label| kition_sheet_functions::column_labelled(&table, label).is_some());
        let computed: Vec<_> = computed.into_iter().filter(|(_, c, _)| !labelled(*c)).collect();
        let past = matches!(self.deref(field.clone()).scalar(), Value::Number(n) if n >= table.cols as f64 + 1.0);
        if computed.is_empty() || past {
            return given;
        }
        // The records below the first are read through the formula, which no argument names.
        self.host.note_volatile();
        let label = |i: usize| Value::from(format!("\u{1}{i}"));
        let (mut records, mut wanted) = (vec![Vec::new(); table.rows], vec![Vec::new(); conditions.rows]);
        for (r, row) in wanted.iter_mut().enumerate() {
            row.extend((0..conditions.cols).map(|c| {
                let settled = computed.iter().any(|(at, of, _)| (*at, *of) == (r, c));
                if settled { Value::Empty } else { conditions.get(r, c).cloned().unwrap_or(Value::Empty) }
            }));
            row.extend(computed.iter().enumerate().map(|(i, (at, ..))| match r {
                0 => label(i),
                _ if r == *at => Value::Bool(true),
                _ => Value::Empty,
            }));
        }
        for (r, row) in records.iter_mut().enumerate() {
            row.extend((0..table.cols).map(|c| table.get(r, c).cloned().unwrap_or(Value::Empty)));
            for (i, (at, c, formula)) in computed.iter().enumerate() {
                if r == 0 {
                    row.push(label(i));
                    continue;
                }
                let formula = kition_sheet_formula::adjust::shift_relative(formula.as_ref().clone(), r as i64 - 1, 0);
                let place = CellRef::new(criteria.range.start.row + *at as u32, criteria.range.start.col + *c as u32);
                let saved =
                    (std::mem::replace(&mut self.sheet, criteria.sheet), std::mem::replace(&mut self.at, place), std::mem::take(&mut self.env));
                let holds = self.value(&formula).scalar().to_bool();
                (self.sheet, self.at, self.env) = saved;
                row.push(Value::Bool(holds.unwrap_or(false)));
            }
        }
        let array = |rows: Vec<Vec<Value>>| {
            let (h, w) = (rows.len(), rows.first().map_or(0, Vec::len));
            Ev::V(Array::new(h, w, rows.into_iter().flatten().collect()).map(Value::from).unwrap_or(Value::Error(CellError::Value)))
        };
        vec![array(records), field, array(wanted)]
    }

    /// A built-in function of evaluated arguments.
    fn builtin_of(&mut self, spec: &'static FnSpec, given: Vec<Ev>) -> Ev {
        if takes_ranges(spec.name) && given.iter().any(|ev| matches!(ev, Ev::E(_))) {
            return self.for_each(spec, &given);
        }
        let past = self.blanks_past(spec.name, &given);
        let mut evaluated = self.values_of(spec.name, given);
        let mut ctx = FnCtx { ev: self };
        let found = kition_sheet_functions::call(spec, &evaluated, &mut ctx);
        if past == 0 {
            return Ev::V(found);
        }
        // One blank cell counts or does not, and so do all of them.
        for (i, arg) in evaluated.iter_mut().enumerate() {
            if !is_criterion(spec.name, i) {
                arg.value = Value::Empty;
            }
        }
        let one = kition_sheet_functions::call(spec, &evaluated, &mut ctx);
        Ev::V(zip2(&found, &one, |found, one| match (found, one) {
            (Value::Number(found), Value::Number(one)) => Value::Number(found + one * past as f64),
            _ => found.clone(),
        }))
    }

    /// How many blank cells of long references a function that counts them is not given.
    fn blanks_past(&mut self, name: &str, given: &[Ev]) -> u64 {
        let ("COUNTBLANK" | "COUNTIF" | "COUNTIFS", Some(Ev::R(areas))) = (name, given.first()) else { return 0 };
        let [area] = areas.as_slice() else { return 0 };
        let area = *area;
        let size = |r: &RangeRef| u64::from(r.height()) * u64::from(r.width());
        size(&area.range) - size(&self.trim(&area))
    }

    /// SUMIF and its like of an array of ranges: one result for each, and for each criterion.
    fn for_each(&mut self, spec: &'static FnSpec, given: &[Ev]) -> Ev {
        let mut parts: Vec<Ev> = Vec::with_capacity(given.len());
        let (mut rows, mut cols) = (1, 1);
        let mut widen = |r: usize, c: usize| {
            rows = broadcast_dim(rows, r);
            cols = broadcast_dim(cols, c);
        };
        for (i, ev) in given.iter().enumerate() {
            parts.push(match ev {
                Ev::E(each) => {
                    widen(each.rows, each.cols);
                    ev.clone()
                }
                _ if is_criterion(spec.name, i) => {
                    let v = self.deref(ev.clone());
                    if let Value::Array(a) = &v {
                        widen(a.rows, a.cols);
                    }
                    Ev::V(v)
                }
                _ => ev.clone(),
            });
        }
        if (rows * cols) as u64 > MAX_CELLS {
            return err(CellError::Num);
        }
        let mut data = Vec::with_capacity(rows * cols);
        for r in 0..rows {
            for c in 0..cols {
                let one = parts
                    .iter()
                    .enumerate()
                    .map(|(i, ev)| match ev {
                        Ev::E(each) => each.at(r, c),
                        Ev::V(v) if is_criterion(spec.name, i) => Ev::V(part(v, r, c)),
                        _ => ev.clone(),
                    })
                    .collect::<Vec<_>>();
                // A reference that is none is the result there.
                data.push(
                    match one.iter().zip(&parts).find_map(|(ev, of)| match (ev, of) {
                        (Ev::V(e @ Value::Error(_)), Ev::E(_)) => Some(e.clone()),
                        _ => None,
                    }) {
                        Some(e) => e,
                        None => {
                            let result = self.builtin_of(spec, one);
                            self.deref(result).scalar()
                        }
                    },
                );
            }
        }
        Ev::V(Array::new(rows, cols, data).map(Value::from).unwrap_or(Value::Error(CellError::Value)))
    }

    /// The arguments of a built-in function, evaluated (argument `skip`, when given, is left
    /// empty: the caller reads it itself).
    fn evaluate_args(&mut self, name: &str, args: &[Expr], skip: Option<usize>) -> Vec<Arg> {
        let given = args.iter().enumerate().map(|(i, e)| if skip == Some(i) { Ev::V(Value::Empty) } else { self.eval(e) }).collect();
        self.values_of(name, given)
    }

    fn values_of(&mut self, name: &str, given: Vec<Ev>) -> Vec<Arg> {
        let mut evaluated = Vec::with_capacity(given.len());
        let count = given.len();
        // SUMIF/AVERAGEIF: the size of the criteria range (argument 1), which the sum range takes.
        let mut criteria_shape = None;
        for (i, mut ev) in given.into_iter().enumerate() {
            if resizes_sum_range(name, count) {
                if i == 0 {
                    criteria_shape = ev_shape(&ev);
                } else if i == 2
                    && let (Some((h, w)), Ev::R(areas)) = (criteria_shape, &ev)
                    && let [area] = areas.as_slice()
                {
                    ev = Ev::R(vec![Area { sheet: area.sheet, range: resized_sum_range(area.range, h, w) }]);
                }
            }
            let (from_ref, left_out) = (matches!(ev, Ev::R(_) | Ev::E(_)), matches!(ev, Ev::Missing));
            let value = match ev {
                Ev::R(areas) if areas.len() > 1 => {
                    // Multi-area references (unions): flatten into one row for aggregates.
                    let mut vals = Vec::new();
                    for ar in &areas {
                        match self.area_value(ar) {
                            Value::Array(a) => vals.extend(a.data.iter().cloned()),
                            v => vals.push(v),
                        }
                    }
                    Value::from(Array::row(vals))
                }
                ev => self.deref(ev),
            };
            evaluated.push(Arg { value, from_ref, left_out });
        }
        evaluated
    }

    /// GROUPBY and PIVOTBY. Their `function` is a LAMBDA or a bare function name (`SUM`, an
    /// eta-reduced LAMBDA, as files hold them), called with each group's values as a column;
    /// a function name in text (`"SUM"`) or a number is read by the function itself.
    fn group_by(&mut self, name: &str, args: &[Expr]) -> Ev {
        let at = if name == "GROUPBY" { 2 } else { 3 };
        let lambda = match args.get(at) {
            Some(e @ (Expr::Name(_) | Expr::Invoke(..))) => self.lambda_arg(Some(e), 1),
            Some(e @ Expr::Call(n, _)) if n == "LAMBDA" => self.lambda_arg(Some(e), 1),
            _ => None,
        };
        let Some(lambda) = lambda else { return self.builtin(name, args) };
        let Some(spec) = kition_sheet_functions::lookup(name) else { return err(CellError::Name) };
        if args.len() < spec.min_args || args.len() > spec.max_args {
            return err(CellError::Value);
        }
        // One that takes two is given the values that those of the group are a part of too.
        let ([param] | [param, _]) = lambda.params.as_slice() else { return err(CellError::Value) };
        let evaluated = self.evaluate_args(name, args, Some(at));
        let mut agg = |values: &[&Value], whole: &mut dyn FnMut() -> Value| -> Value {
            let mut bound = vec![(param.clone(), Ev::V(Array::column(values.iter().map(|v| (*v).clone()).collect()).into()))];
            bound.extend(lambda.params.get(1).map(|second| (second.clone(), Ev::V(whole()))));
            let r = self.call_lambda_values(&lambda, bound);
            self.deref(r).scalar()
        };
        Ev::V(if name == "GROUPBY" {
            kition_sheet_functions::groupby_with(&evaluated, &mut agg)
        } else {
            kition_sheet_functions::pivotby_with(&evaluated, &mut agg)
        })
    }

    pub fn apply_lambda(&mut self, l: &Lambda, args: &[Expr]) -> Ev {
        if args.len() > l.params.len() {
            return err(CellError::Value);
        }
        let mut bound = Vec::with_capacity(l.params.len());
        for (i, p) in l.params.iter().enumerate() {
            let v = match args.get(i) {
                None => Ev::Missing,
                Some(e) => self.eval(e),
            };
            bound.push((p.clone(), v));
        }
        self.call_lambda_values(l, bound)
    }

    fn call_lambda_values(&mut self, l: &Lambda, bound: Vec<(String, Ev)>) -> Ev {
        let saved = std::mem::replace(&mut self.env, l.env.clone());
        self.env.extend(bound);
        let r = self.eval(&l.body);
        self.env = saved;
        r
    }

    fn let_(&mut self, args: &[Expr]) -> Ev {
        if args.len() < 3 || args.len().is_multiple_of(2) {
            return err(CellError::Value);
        }
        let base = self.env.len();
        for pair in args[..args.len() - 1].chunks(2) {
            let [Expr::Name(n), v] = pair else {
                self.env.truncate(base);
                return err(CellError::Value);
            };
            let val = self.eval(v);
            self.env.push((n.clone(), val));
        }
        let r = match args.last() {
            Some(body) => self.eval(body),
            None => err(CellError::Value),
        };
        self.env.truncate(base);
        r
    }

    /// A LAMBDA argument: a LAMBDA, a name holding one, or a bare function name (`SUM`), which
    /// stands for the LAMBDA calling that function with `arity` arguments (eta reduction).
    fn lambda_arg(&mut self, e: Option<&Expr>, arity: usize) -> Option<Arc<Lambda>> {
        match e.map(|x| self.eval(x)) {
            Some(Ev::L(l)) => Some(l),
            Some(Ev::V(Value::Error(CellError::Name))) => match e {
                Some(Expr::Name(n)) => eta_lambda(n, arity),
                _ => None,
            },
            _ => None,
        }
    }

    fn higher_order(&mut self, name: &str, args: &[Expr]) -> Ev {
        let as_array = |v: Value| -> Arc<Array> {
            match v {
                Value::Array(a) => a,
                other => Arc::new(Array::scalar(other)),
            }
        };
        match name {
            "MAP" => {
                if args.len() < 2 {
                    return err(CellError::Value);
                }
                let Some(l) = self.lambda_arg(args.last(), args.len() - 1).filter(|l| l.params.len() == args.len() - 1) else {
                    return err(CellError::Value);
                };
                let arrays: Vec<Arc<Array>> = args[..args.len() - 1].iter().map(|a| as_array(self.value(a))).collect();
                let rows = arrays.iter().map(|a| a.rows).max().unwrap_or(1);
                let cols = arrays.iter().map(|a| a.cols).max().unwrap_or(1);
                if (rows * cols) as u64 > MAX_CELLS {
                    return err(CellError::Num);
                }
                let mut out = Vec::with_capacity(rows * cols);
                for r in 0..rows {
                    for c in 0..cols {
                        let bound = l
                            .params
                            .iter()
                            .zip(arrays.iter())
                            .map(|(p, a)| (p.clone(), Ev::V(a.get(r, c).cloned().unwrap_or(Value::Error(CellError::NA)))))
                            .collect();
                        let v = self.call_lambda_values(&l, bound);
                        out.push(self.deref(v).scalar());
                    }
                }
                Ev::V(Array::new(rows, cols, out).map(Value::from).unwrap_or(Value::Error(CellError::Calc)))
            }
            "REDUCE" | "SCAN" => {
                if args.len() != 3 {
                    return err(CellError::Value);
                }
                let mut acc = self.value(&args[0]);
                let arr = as_array(self.value(&args[1]));
                let Some(l) = self.lambda_arg(args.get(2), 2) else { return err(CellError::Value) };
                if l.params.len() != 2 {
                    return err(CellError::Value);
                }
                let mut scan = Vec::with_capacity(arr.data.len());
                for v in arr.data.iter() {
                    let bound = vec![(l.params[0].clone(), Ev::V(acc.clone())), (l.params[1].clone(), Ev::V(v.clone()))];
                    let r = self.call_lambda_values(&l, bound);
                    acc = self.deref(r);
                    if name == "SCAN" {
                        scan.push(acc.scalar());
                    }
                }
                if name == "SCAN" {
                    Ev::V(Array::new(arr.rows, arr.cols, scan).map(Value::from).unwrap_or(Value::Error(CellError::Calc)))
                } else {
                    Ev::V(acc)
                }
            }
            "BYROW" | "BYCOL" => {
                if args.len() != 2 {
                    return err(CellError::Value);
                }
                let arr = as_array(self.value(&args[0]));
                let Some(l) = self.lambda_arg(args.get(1), 1) else { return err(CellError::Value) };
                let [p] = l.params.as_slice() else { return err(CellError::Value) };
                let by_row = name == "BYROW";
                let n = if by_row { arr.rows } else { arr.cols };
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    let slice: Vec<Value> = if by_row {
                        (0..arr.cols).map(|c| arr.get(i, c).cloned().unwrap_or_default()).collect()
                    } else {
                        (0..arr.rows).map(|r| arr.get(r, i).cloned().unwrap_or_default()).collect()
                    };
                    let a = if by_row { Array::row(slice) } else { Array::column(slice) };
                    let r = self.call_lambda_values(&l, vec![(p.clone(), Ev::V(a.into()))]);
                    out.push(self.deref(r).scalar());
                }
                let a = if by_row { Array::column(out) } else { Array::row(out) };
                Ev::V(a.into())
            }
            "MAKEARRAY" => {
                if args.len() != 3 {
                    return err(CellError::Value);
                }
                let (rows, cols) = match (self.arg_num(args, 0, 0.0), self.arg_num(args, 1, 0.0)) {
                    (Ok(r), Ok(c)) => (r.trunc(), c.trunc()),
                    (Err(e), _) | (_, Err(e)) => return err(e),
                };
                if rows < 1.0 || cols < 1.0 || rows * cols > MAX_CELLS as f64 {
                    return err(CellError::Value);
                }
                let Some(l) = self.lambda_arg(args.get(2), 2) else { return err(CellError::Value) };
                if l.params.len() != 2 {
                    return err(CellError::Value);
                }
                let (rows, cols) = (rows as usize, cols as usize);
                let mut out = Vec::with_capacity(rows * cols);
                for r in 0..rows {
                    for c in 0..cols {
                        let bound = vec![
                            (l.params[0].clone(), Ev::V(Value::number(r as f64 + 1.0))),
                            (l.params[1].clone(), Ev::V(Value::number(c as f64 + 1.0))),
                        ];
                        let v = self.call_lambda_values(&l, bound);
                        out.push(self.deref(v).scalar());
                    }
                }
                Ev::V(Array::new(rows, cols, out).map(Value::from).unwrap_or(Value::Error(CellError::Calc)))
            }
            _ => err(CellError::Name),
        }
    }

    /// IFS. Where a condition is an array, so is the result: each place has the value of the first
    /// condition that holds there. Not nested in one another, conditions take no more stack than one.
    fn ifs(&mut self, args: &[Expr]) -> Ev {
        let mut arrays: Vec<(Arc<Array>, Value)> = Vec::new();
        let mut rest = args;
        let last = loop {
            let [condition, then, after @ ..] = rest else { break err(CellError::NA) };
            rest = after;
            match self.value(condition) {
                Value::Array(holds) => {
                    let then = self.value(then);
                    arrays.push((holds, then));
                }
                holds => match holds.to_bool() {
                    Ok(true) => break self.eval(then),
                    Ok(false) => {}
                    Err(e) => break err(e),
                },
            }
        };
        self.chosen(arrays, last, |c| c.to_bool())
    }

    /// SWITCH of a value, from the first of its cases on.
    fn switch(&mut self, v: &Value, cases: &[Expr]) -> Ev {
        if let Value::Error(e) = v {
            return err(*e);
        }
        let equal = |v: &Value, case: &Value| match (v, case) {
            (e @ Value::Error(_), _) | (_, e @ Value::Error(_)) => e.clone(),
            _ => Value::Bool(compare(v, case) == std::cmp::Ordering::Equal && same_kind(v, case)),
        };
        let mut arrays: Vec<(Arc<Array>, Value)> = Vec::new();
        let mut rest = cases;
        let last = loop {
            let (case, then) = match rest {
                [] => break err(CellError::NA),
                [other] => break self.eval(other),
                [case, then, after @ ..] => {
                    rest = after;
                    (case, then)
                }
            };
            match zip2(v, &self.value(case), equal) {
                Value::Bool(true) => break self.eval(then),
                Value::Array(holds) => {
                    let then = self.value(then);
                    arrays.push((holds, then));
                }
                Value::Error(e) => break err(e),
                _ => {}
            }
        };
        self.chosen(arrays, last, |c| match c {
            Value::Error(e) => Err(*e),
            c => Ok(matches!(c, Value::Bool(true))),
        })
    }

    /// The values that arrays of conditions choose, and `last` where none of them holds.
    fn chosen(&mut self, arrays: Vec<(Arc<Array>, Value)>, last: Ev, holds: impl Fn(&Value) -> Result<bool, CellError>) -> Ev {
        if arrays.is_empty() {
            return last;
        }
        let mut value = self.deref(last);
        for (conditions, then) in arrays.into_iter().rev() {
            value = zip3(&conditions, &then, &value, |c, t, f| match holds(c) {
                Ok(true) => t.clone(),
                Ok(false) => f.clone(),
                Err(e) => Value::Error(e),
            });
        }
        Ev::V(value)
    }

    /// N and T: of a reference its first cell, of an array each value.
    fn plain_part(&mut self, name: &str, arg: &Expr) -> Ev {
        let Some(spec) = kition_sheet_functions::lookup(name) else { return err(CellError::Name) };
        let one = |ev: &mut Self, value: Value, from_ref: bool| {
            let mut ctx = FnCtx { ev };
            kition_sheet_functions::call(spec, &[Arg { value, from_ref, left_out: false }], &mut ctx)
        };
        match self.eval(arg) {
            Ev::R(areas) => {
                let Some(a) = areas.first() else { return err(CellError::Ref) };
                let value = self.cell(a.sheet, a.range.start);
                Ev::V(one(self, value, true))
            }
            Ev::E(each) => {
                let mut data = Vec::with_capacity(each.data.len());
                for a in &each.data {
                    data.push(match a {
                        Ok(a) => {
                            let value = self.cell(a.sheet, a.range.start);
                            one(self, value, true)
                        }
                        Err(e) => Value::Error(*e),
                    });
                }
                Ev::V(Array::new(each.rows, each.cols, data).map(Value::from).unwrap_or(Value::Error(CellError::Value)))
            }
            Ev::V(Value::Array(a)) => {
                let data = a.data.iter().map(|v| one(self, v.clone(), false)).collect();
                Ev::V(Array::new(a.rows, a.cols, data).map(Value::from).unwrap_or(Value::Error(CellError::Value)))
            }
            other => {
                let value = self.deref(other);
                Ev::V(one(self, value, false))
            }
        }
    }

    /// XLOOKUP gives a reference where it finds one value in a range (`XLOOKUP(…):XLOOKUP(…)`).
    fn xlookup(&mut self, args: &[Expr]) -> Ev {
        let (Some(spec), Some(place)) = (kition_sheet_functions::lookup("XLOOKUP"), kition_sheet_functions::lookup("XMATCH")) else {
            return err(CellError::Name);
        };
        if args.len() < spec.min_args || args.len() > spec.max_args {
            return err(CellError::Value);
        }
        let given: Vec<Ev> = args.iter().map(|e| self.eval(e)).collect();
        let wanted = given.first().and_then(ev_shape);
        if let ([_, Ev::R(among), Ev::R(from), ..], Some((1, 1))) = (given.as_slice(), wanted)
            && let ([among], [from]) = (among.as_slice(), from.as_slice())
        {
            let (high, wide) = (among.range.height(), among.range.width());
            let row = wide == 1 && from.range.height() == high;
            if row || (high == 1 && from.range.width() == wide) {
                let from = *from;
                let mut asked = vec![given[0].clone(), given[1].clone()];
                asked.extend(given.iter().skip(4).cloned());
                let found = self.builtin_of(place, asked);
                return match self.deref(found) {
                    Value::Number(n) if n >= 1.0 => {
                        let (n, r) = (n as u32 - 1, from.range);
                        let range = if row {
                            RangeRef::new(CellRef::new(r.start.row + n, r.start.col), CellRef::new(r.start.row + n, r.end.col))
                        } else {
                            RangeRef::new(CellRef::new(r.start.row, r.start.col + n), CellRef::new(r.end.row, r.start.col + n))
                        };
                        Ev::R(vec![Area { sheet: from.sheet, range }])
                    }
                    Value::Error(CellError::NA) if !matches!(args.get(3), None | Some(Expr::Missing)) => {
                        given.into_iter().nth(3).unwrap_or(err(CellError::NA))
                    }
                    other => Ev::V(other),
                };
            }
        }
        self.builtin_of(spec, given)
    }

    fn offset(&mut self, args: &[Expr]) -> Ev {
        self.host.note_volatile();
        if args.len() < 3 || args.len() > 5 {
            return err(CellError::Value);
        }
        let base = match self.eval(&args[0]) {
            Ev::R(a) if a.len() == 1 => a[0],
            Ev::V(Value::Error(e)) => return err(e),
            _ => return err(CellError::Value),
        };
        let sizes = [0.0, 0.0, f64::from(base.range.height()), f64::from(base.range.width())];
        let mut given: Vec<Value> = Vec::with_capacity(4);
        for (i, size) in sizes.into_iter().enumerate() {
            given.push(match args.get(i + 1) {
                None | Some(Expr::Missing) => Value::Number(size),
                Some(e) => self.value(e),
            });
        }
        let one = |r: usize, c: usize| -> Result<Area, CellError> {
            let mut of = [0i64; 4];
            for (n, v) in of.iter_mut().zip(&given) {
                *n = part(v, r, c).to_number()?.trunc() as i64;
            }
            let [rows, cols, h, w] = of;
            if h == 0 || w == 0 {
                return Err(CellError::Ref);
            }
            let r0 = i64::from(base.range.start.row).saturating_add(rows);
            let c0 = i64::from(base.range.start.col).saturating_add(cols);
            let (r0, r1) = if h > 0 { (r0, r0.saturating_add(h - 1)) } else { (r0.saturating_add(h + 1), r0) };
            let (c0, c1) = if w > 0 { (c0, c0.saturating_add(w - 1)) } else { (c0.saturating_add(w + 1), c0) };
            if r0 < 0 || c0 < 0 || r1 >= i64::from(MAX_ROWS) || c1 >= i64::from(MAX_COLS) {
                return Err(CellError::Ref);
            }
            Ok(Area { sheet: base.sheet, range: RangeRef::new(CellRef::new(r0 as u32, c0 as u32), CellRef::new(r1 as u32, c1 as u32)) })
        };
        if given.iter().any(|v| matches!(v, Value::Array(_))) {
            let (rows, cols) = shape_of(&given);
            if (rows * cols) as u64 > MAX_CELLS {
                return err(CellError::Num);
            }
            let data = (0..rows * cols).map(|i| one(i / cols, i % cols)).collect();
            return Ev::E(Arc::new(Each { rows, cols, data }));
        }
        match one(0, 0) {
            Ok(area) => Ev::R(vec![area]),
            Err(e) => err(e),
        }
    }

    fn indirect(&mut self, args: &[Expr]) -> Ev {
        self.host.note_volatile();
        if args.is_empty() || args.len() > 2 {
            return err(CellError::Value);
        }
        let text = self.value(&args[0]);
        let a1 = match args.get(1).map(|e| self.value(e).scalar().to_bool()) {
            None => true,
            Some(Ok(a1)) => a1,
            Some(Err(e)) => return err(e),
        };
        if let Value::Array(texts) = &text {
            let mut data = Vec::with_capacity(texts.data.len());
            for text in texts.data.iter() {
                data.push(match self.reference_in(text, a1) {
                    Ev::R(areas) => match areas.as_slice() {
                        [area] => Ok(*area),
                        _ => Err(CellError::Ref),
                    },
                    Ev::V(Value::Error(e)) => Err(e),
                    _ => Err(CellError::Ref),
                });
            }
            return Ev::E(Arc::new(Each { rows: texts.rows, cols: texts.cols, data }));
        }
        self.reference_in(&text, a1)
    }

    /// The reference that a text says.
    fn reference_in(&mut self, text: &Value, a1: bool) -> Ev {
        let text = match text.to_text() {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        let text = text.trim();
        let cells = if a1 { None } else { r1c1_to_a1(text, self.at) };
        // `C8` is column 8 in the one way of writing and a cell in the other; names are the same in both.
        let e = match kition_sheet_formula::parse(cells.as_deref().unwrap_or(text)) {
            Ok(e @ Expr::Ref(_)) if (a1 || cells.is_some()) && !text.starts_with('=') => e,
            Ok(e @ (Expr::Name(_) | Expr::Struct(_))) if !text.starts_with('=') => e,
            _ => return err(CellError::Ref),
        };
        // The text knows none of the names that the formula gives.
        let given = std::mem::take(&mut self.env);
        let found = self.eval(&e);
        self.env = given;
        if matches!(found, Ev::R(_)) { found } else { err(CellError::Ref) }
    }

    fn index(&mut self, args: &[Expr]) -> Ev {
        if args.is_empty() || args.len() > 4 {
            return err(CellError::Value);
        }
        let src = match self.eval(&args[0]) {
            src @ (Ev::E(_) | Ev::Missing) => Ev::V(self.deref(src)),
            src => src,
        };
        let mut number = |i: usize, default: f64| match args.get(i) {
            None | Some(Expr::Missing) => Value::Number(default),
            Some(e) => self.value(e),
        };
        let (row, col, area) = (number(1, 0.0), number(2, 0.0), number(3, 1.0));
        let whole = |v: &Value| v.to_number().map(|n| n.trunc() as i64);
        if matches!(row, Value::Array(_)) || matches!(col, Value::Array(_)) {
            let (rows, cols) = shape_of([&row, &col]);
            if (rows * cols) as u64 > MAX_CELLS {
                return err(CellError::Num);
            }
            let mut data = Vec::with_capacity(rows * cols);
            for i in 0..rows * cols {
                let at = |v: &Value| whole(&part(v, i / cols, i % cols));
                data.push(match (at(&row), at(&col), whole(&area.scalar())) {
                    (Ok(row), Ok(col), Ok(area)) => match self.index_of(&src, row, col, area, args.len()) {
                        Ev::R(areas) => areas.first().map_or(Value::Error(CellError::Ref), |a| self.cell(a.sheet, a.range.start)),
                        other => self.deref(other).scalar(),
                    },
                    (Err(e), ..) | (_, Err(e), _) | (.., Err(e)) => Value::Error(e),
                });
            }
            return Ev::V(Array::new(rows, cols, data).map(Value::from).unwrap_or(Value::Error(CellError::Value)));
        }
        match (whole(&row), whole(&col), whole(&area.scalar())) {
            (Ok(row), Ok(col), Ok(area)) => self.index_of(&src, row, col, area, args.len()),
            (Err(e), ..) | (_, Err(e), _) | (.., Err(e)) => err(e),
        }
    }

    /// The part of a source at a row and a column (0 for all of them). `count` arguments were given.
    fn index_of(&mut self, src: &Ev, row: i64, col: i64, area_n: i64, count: usize) -> Ev {
        if row < 0 || col < 0 || area_n < 1 {
            return err(CellError::Value);
        }
        match src {
            Ev::R(areas) => {
                let Some(a) = areas.get((area_n - 1) as usize).copied() else { return err(CellError::Ref) };
                let r = a.range;
                // A single row or column with one index picks along it.
                let (row, col) = if count == 2 && r.height() == 1 { (1, row) } else { (row, col) };
                if row as u64 > r.height() as u64 || col as u64 > r.width() as u64 {
                    return err(CellError::Ref);
                }
                let (r0, r1) = if row == 0 { (r.start.row, r.end.row) } else { (r.start.row + row as u32 - 1, r.start.row + row as u32 - 1) };
                let (c0, c1) = if col == 0 { (r.start.col, r.end.col) } else { (r.start.col + col as u32 - 1, r.start.col + col as u32 - 1) };
                Ev::R(vec![Area { sheet: a.sheet, range: RangeRef::new(CellRef::new(r0, c0), CellRef::new(r1, c1)) }])
            }
            // An array is one area.
            Ev::V(Value::Array(_)) if area_n > 1 => err(CellError::Ref),
            Ev::V(Value::Array(arr)) => {
                let (row, col) = if count == 2 && arr.rows == 1 { (1, row) } else { (row, col) };
                if row as usize > arr.rows || col as usize > arr.cols {
                    return err(CellError::Ref);
                }
                match (row, col) {
                    (0, 0) => Ev::V(Value::Array(arr.clone())),
                    (0, c) => Ev::V(Array::column((0..arr.rows).map(|r| arr.get(r, c as usize - 1).cloned().unwrap_or_default()).collect()).into()),
                    (r, 0) => Ev::V(Array::row((0..arr.cols).map(|c| arr.get(r as usize - 1, c).cloned().unwrap_or_default()).collect()).into()),
                    (r, c) => Ev::V(arr.get(r as usize - 1, c as usize - 1).cloned().unwrap_or(Value::Error(CellError::Ref))),
                }
            }
            Ev::V(Value::Error(e)) => err(*e),
            Ev::V(v) => {
                if row <= 1 && col <= 1 && area_n <= 1 {
                    Ev::V(v.clone())
                } else {
                    err(CellError::Ref)
                }
            }
            Ev::E(_) | Ev::L(_) | Ev::Missing => err(CellError::Value),
        }
    }

    fn cell_info(&mut self, args: &[Expr]) -> Ev {
        let kind = match self.arg_val(args, 0).map(|v| v.scalar().to_text()) {
            Some(Ok(t)) => t.to_ascii_lowercase(),
            Some(Err(e)) => return err(e),
            None => return err(CellError::Value),
        };
        let area = match args.get(1).map(|a| self.eval(a)) {
            Some(Ev::R(a)) => a.first().copied(),
            None => Some(Area { sheet: self.sheet, range: RangeRef::cell(self.at) }),
            _ => return err(CellError::Value),
        };
        let Some(a) = area else { return err(CellError::Ref) };
        let c = a.range.start;
        let wb = self.host.workbook();
        let sheet = wb.sheet(a.sheet);
        match kind.as_str() {
            "address" => Ev::V(Value::text(format!("${}${}", kition_sheet_core::col_to_letters(c.col), c.row + 1))),
            "row" => Ev::V(Value::number(c.row as f64 + 1.0)),
            "col" => Ev::V(Value::number(c.col as f64 + 1.0)),
            "contents" => Ev::V(self.cell(a.sheet, c)),
            "type" => {
                let v = self.cell(a.sheet, c);
                Ev::V(Value::text(match v {
                    Value::Empty => "b",
                    Value::Text(_) => "l",
                    _ => "v",
                }))
            }
            "width" => Ev::V(Value::number(sheet.map_or(8.43, |s| (s.col_width(c.col) as f64 / 7.0 * 100.0).round() / 100.0).round())),
            "filename" => Ev::V(Value::text(String::new())),
            "sheetname" => Ev::V(Value::text(sheet.map(|s| s.name.clone()).unwrap_or_default())),
            "protect" => Ev::V(Value::number(if sheet.is_some_and(|s| wb.styles.get(s.style_id(c)).protection.locked) { 1.0 } else { 0.0 })),
            "format" => {
                let code = sheet.map(|s| wb.styles.get(s.style_id(c)).num_fmt.as_str().to_string()).unwrap_or_default();
                Ev::V(Value::text(cell_format_code(&code)))
            }
            "color" | "parentheses" => Ev::V(Value::Number(0.0)),
            "prefix" => Ev::V(Value::text("")),
            _ => err(CellError::Value),
        }
    }

    fn subtotal(&mut self, name: &str, args: &[Expr]) -> Ev {
        if args.len() < 2 {
            return err(CellError::Value);
        }
        let whole = name == "AGGREGATE";
        let code = self.value(&args[0]);
        let options = if whole { self.value(&args[1]) } else { Value::Number(0.0) };
        let of: Vec<Ev> = args.iter().skip(if whole { 2 } else { 1 }).map(|e| self.eval(e)).collect();
        // One total for each function number, each place asked for and each of an array of references.
        let (mut rows, mut cols) = shape_of([&code, &options]);
        for ev in &of {
            if let Ev::E(each) = ev {
                (rows, cols) = (broadcast_dim(rows, each.rows), broadcast_dim(cols, each.cols));
            }
        }
        let k = match (whole, of.get(1)) {
            (true, Some(k)) => Some(self.deref(k.clone())),
            _ => None,
        };
        let ranked = |v: &Value| v.to_number().is_ok_and(|n| n >= 14.0);
        let any_ranked = match &code {
            Value::Array(a) => a.data.iter().any(ranked),
            v => ranked(v),
        };
        if let Some(Value::Array(k)) = k.as_ref().filter(|_| any_ranked) {
            (rows, cols) = (broadcast_dim(rows, k.rows), broadcast_dim(cols, k.cols));
        }
        if (rows * cols) as u64 > MAX_CELLS {
            return err(CellError::Num);
        }
        let mut data = Vec::with_capacity(rows * cols);
        for i in 0..rows * cols {
            let (r, c) = (i / cols, i % cols);
            let at: Vec<Ev> = of.iter().map(|ev| if let Ev::E(each) = ev { each.at(r, c) } else { ev.clone() }).collect();
            let k = k.as_ref().map(|k| part(k, r, c));
            data.push(self.total(name, &part(&code, r, c), &part(&options, r, c), k.as_ref(), &at));
        }
        if let ([_], Some(one)) = (data.as_slice(), data.first()) {
            return Ev::V(one.clone());
        }
        Ev::V(Array::new(rows, cols, data).map(Value::from).unwrap_or(Value::Error(CellError::Value)))
    }

    /// One total of these references: `code` is the function, `k` the argument of LARGE and those after it.
    fn total(&mut self, name: &str, code: &Value, options: &Value, k: Option<&Value>, of: &[Ev]) -> Value {
        let whole = |v: &Value| v.to_number().and_then(|n| if n < 0.0 { Err(CellError::Value) } else { Ok(n.trunc() as u32) });
        let (code, options) = match (whole(code), whole(options)) {
            (Ok(code), Ok(options)) => (code, options),
            (Err(e), _) | (_, Err(e)) => return Value::Error(e),
        };
        let (func, options) = match name {
            "AGGREGATE" => (code, options),
            _ if code > 100 => (code - 100, 5),
            _ => (code, 0),
        };
        if !(1..=19).contains(&func) || options > 7 || (name == "SUBTOTAL" && func > 11) {
            return Value::Error(CellError::Value);
        }
        // Only the functions that take a place (LARGE and those after it) work on an array.
        if func < 14 && of.iter().any(|ev| matches!(ev, Ev::V(v) if !v.is_error()) || matches!(ev, Ev::Missing)) {
            return Value::Error(CellError::Value);
        }
        let skip_hidden = matches!(options, 1 | 3 | 5 | 7);
        let skip_errors = matches!(options, 2 | 3 | 6 | 7);
        // Unlike AGGREGATE option 5, SUBTOTAL 101..111 still excludes nested totals.
        let skip_nested = name == "SUBTOTAL" || options <= 3;
        let mut values = Vec::new();
        let ranked = name == "AGGREGATE" && func >= 14;
        let refs = if ranked { &of[..1.min(of.len())] } else { of };
        for ev in refs {
            match ev {
                Ev::R(areas) => {
                    for a in areas {
                        self.reads(a.sheet, a.range);
                        let range = self.trim(a);
                        for c in range.iter() {
                            if name == "SUBTOTAL"
                                && !skip_hidden
                                && self.host.workbook().sheet(a.sheet).is_some_and(|sh| sh.filtered_rows.contains(&c.row) && sh.is_row_hidden(c.row))
                            {
                                continue;
                            }
                            let (hidden, nested) = {
                                let wb = self.host.workbook();
                                let s = wb.sheet(a.sheet);
                                let hidden = skip_hidden && s.is_some_and(|s| s.is_row_hidden(c.row));
                                let nested = skip_nested
                                    && s.and_then(|s| s.cell(c))
                                        .and_then(|cell| cell.formula.as_ref())
                                        .and_then(|f| f.expr_arc())
                                        .is_some_and(|e| is_total(&e));
                                (hidden, nested)
                            };
                            if hidden || nested {
                                continue;
                            }
                            let v = self.cell(a.sheet, c);
                            if skip_errors && v.is_error() {
                                continue;
                            }
                            values.push(v);
                        }
                    }
                }
                Ev::V(Value::Array(a)) => values.extend(a.data.iter().filter(|v| !(skip_errors && v.is_error())).cloned()),
                Ev::V(v) => values.push(v.clone()),
                Ev::Missing => values.push(Value::Empty),
                Ev::E(_) | Ev::L(_) => return Value::Error(CellError::Value),
            }
        }
        match k.filter(|_| ranked) {
            Some(k) => kition_sheet_functions::aggregate_values_k(func, &values, k),
            None => kition_sheet_functions::aggregate_values(func, &values),
        }
    }
}

/// CELL("format") code for a number format.
fn cell_format_code(code: &str) -> String {
    let c = code.to_ascii_lowercase();
    if c == "general" {
        return "G".into();
    }
    if c.contains('%') {
        return format!("P{}", decimals(&c));
    }
    if c.contains('e') && c.contains('0') {
        return format!("S{}", decimals(&c));
    }
    if c.contains('$') {
        return format!("C{}", decimals(&c));
    }
    if c.contains('y') || c.contains('d') {
        return "D1".into();
    }
    if c.contains('h') {
        return "D9".into();
    }
    if c.contains(',') {
        return format!(",{}", decimals(&c));
    }
    format!("F{}", decimals(&c))
}

fn decimals(c: &str) -> usize {
    c.split_once('.').map_or(0, |(_, d)| d.chars().take_while(|ch| *ch == '0').count())
}

fn same_kind(a: &Value, b: &Value) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b) || (a.is_empty() || b.is_empty())
}

/// Converts an R1C1 reference text to A1 (for INDIRECT(…, FALSE)): cells, whole rows (`R3`) and whole
/// columns (`C8`).
pub fn r1c1_to_a1(s: &str, at: CellRef) -> Option<String> {
    // `Sheet1!R1C1:Sheet1!R3C1` names its sheet twice.
    let named = |text: &str| text.rsplit_once('!').map(|(sheet, _)| sheet.trim_matches('\'').to_lowercase());
    let once = s.split_once(':').filter(|(from, to)| named(from).is_some() && named(from) == named(to));
    let once = once.and_then(|(from, to)| Some(format!("{from}:{}", to.rsplit_once('!')?.1)));
    let s = once.as_deref().unwrap_or(s);
    let (sheet, body) = s.rfind('!').map_or(("", s), |i| s.split_at(i + 1));
    // The number of a row or a column, from 1, and whether it is one of its own.
    let number = |text: &str, base: u32| -> Option<(u32, bool)> {
        if text.is_empty() {
            return Some((base + 1, false));
        }
        if let Some(away) = text.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            let n = i64::from(base).checked_add(away.parse().ok()?)?.checked_add(1)?;
            return u32::try_from(n).ok().filter(|n| *n > 0).map(|n| (n, false));
        }
        let own = text.bytes().all(|b| b.is_ascii_digit()).then(|| text.parse().ok()).flatten();
        own.filter(|n| *n > 0).map(|n| (n, true))
    };
    let sign = |own: bool| if own { "$" } else { "" };
    let part = |text: &str| -> Option<(Option<String>, Option<String>)> {
        let text = text.to_ascii_uppercase();
        let (row, column) = match (text.strip_prefix('R'), text.strip_prefix('C')) {
            (Some(rest), _) => rest.split_once('C').map_or((Some(rest), None), |(row, column)| (Some(row), Some(column))),
            (_, column) => (None, column),
        };
        let row = row.map(|text| number(text, at.row).map(|(n, own)| format!("{}{n}", sign(own))));
        let column = column.map(|text| number(text, at.col).map(|(n, own)| format!("{}{}", sign(own), kition_sheet_core::col_to_letters(n - 1))));
        match (row, column) {
            (None, None) | (Some(None), _) | (_, Some(None)) => None,
            (row, column) => Some((row.flatten(), column.flatten())),
        }
    };
    let (from, to) = body.split_once(':').unwrap_or((body, body));
    let whole = match (part(from)?, part(to)?) {
        ((Some(r0), Some(c0)), (Some(r1), Some(c1))) if body.contains(':') => format!("{c0}{r0}:{c1}{r1}"),
        ((Some(row), Some(column)), _) if !body.contains(':') => format!("{column}{row}"),
        ((Some(from), None), (Some(to), None)) | ((None, Some(from)), (None, Some(to))) => format!("{from}:{to}"),
        _ => return None,
    };
    Some(format!("{sheet}{whole}"))
}

// ---------------------------------------------------------------- operators

fn map_unary(v: &Value, f: &dyn Fn(f64) -> Value, plus: bool) -> Value {
    match v {
        Value::Array(a) => Value::from(Array { rows: a.rows, cols: a.cols, data: a.data.iter().map(|x| map_unary(x, f, plus)).collect() }),
        Value::Error(e) => Value::Error(*e),
        Value::Text(_) | Value::Bool(_) if plus => v.clone(),
        other => match other.to_number() {
            Ok(n) => f(n),
            Err(e) => Value::Error(e),
        },
    }
}

/// Element-wise combination with array broadcasting.
pub fn zip2(a: &Value, b: &Value, f: impl Fn(&Value, &Value) -> Value) -> Value {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            let rows = broadcast_dim(x.rows, y.rows);
            let cols = broadcast_dim(x.cols, y.cols);
            let mut data = Vec::with_capacity(rows * cols);
            for r in 0..rows {
                for c in 0..cols {
                    data.push(f(&x.get_broadcast(r, c), &y.get_broadcast(r, c)));
                }
            }
            Value::from(Array { rows, cols, data })
        }
        (Value::Array(x), s) => Value::from(Array { rows: x.rows, cols: x.cols, data: x.data.iter().map(|v| f(v, s)).collect() }),
        (s, Value::Array(y)) => Value::from(Array { rows: y.rows, cols: y.cols, data: y.data.iter().map(|v| f(s, v)).collect() }),
        (x, y) => f(x, y),
    }
}

/// The value at a place of a larger array: a single value is the same everywhere.
fn part(v: &Value, r: usize, c: usize) -> Value {
    match v {
        Value::Array(a) => a.get_broadcast(r, c),
        v => v.clone(),
    }
}

/// The size of the array that values of these sizes give together.
fn shape_of<'v>(values: impl IntoIterator<Item = &'v Value>) -> (usize, usize) {
    values.into_iter().fold((1, 1), |(rows, cols), v| match v {
        Value::Array(a) => (broadcast_dim(rows, a.rows), broadcast_dim(cols, a.cols)),
        _ => (rows, cols),
    })
}

fn filled(rows: usize, cols: usize, mut at: impl FnMut(usize, usize) -> Value) -> Value {
    let data = (0..rows * cols).map(|i| at(i / cols, i % cols)).collect();
    Array::new(rows, cols, data).map(Value::from).unwrap_or(Value::Error(CellError::Value))
}

/// Functions that take a range as a range, and so each of an array of them.
fn takes_ranges(name: &str) -> bool {
    matches!(name, "SUMIF" | "COUNTIF" | "AVERAGEIF" | "SUMIFS" | "COUNTIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" | "COUNTBLANK")
}

/// Whether the argument `i` of one of those is a criterion.
fn is_criterion(name: &str, i: usize) -> bool {
    match name {
        "SUMIF" | "COUNTIF" | "AVERAGEIF" => i == 1,
        "COUNTIFS" => !i.is_multiple_of(2),
        "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => i > 0 && i.is_multiple_of(2),
        _ => false,
    }
}

fn broadcast_dim(a: usize, b: usize) -> usize {
    if a == 1 {
        b
    } else if b == 1 {
        a
    } else {
        a.max(b)
    }
}

fn zip3(c: &Array, t: &Value, f: &Value, g: impl Fn(&Value, &Value, &Value) -> Value) -> Value {
    let dims = |v: &Value| if let Value::Array(a) = v { (a.rows, a.cols) } else { (1, 1) };
    let (tr, tc) = dims(t);
    let (fr, fc) = dims(f);
    let rows = broadcast_dim(broadcast_dim(c.rows, tr), fr);
    let cols = broadcast_dim(broadcast_dim(c.cols, tc), fc);
    let get = |v: &Value, r: usize, col: usize| if let Value::Array(a) = v { a.get_broadcast(r, col) } else { v.clone() };
    let mut data = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        for col in 0..cols {
            data.push(g(&c.get_broadcast(r, col), &get(t, r, col), &get(f, r, col)));
        }
    }
    Value::from(Array { rows, cols, data })
}

pub fn binary_values(op: BinOp, x: &Value, y: &Value) -> Value {
    zip2(x, y, |a, b| binary_scalar(op, a, b))
}

fn binary_scalar(op: BinOp, a: &Value, b: &Value) -> Value {
    if let Value::Error(e) = a {
        return Value::Error(*e);
    }
    if let Value::Error(e) = b {
        return Value::Error(*e);
    }
    let num = |f: fn(f64, f64) -> Value| match (a.to_number(), b.to_number()) {
        (Ok(x), Ok(y)) => f(x, y),
        (Err(e), _) | (_, Err(e)) => Value::Error(e),
    };
    use std::cmp::Ordering::*;
    match op {
        BinOp::Add => num(|x, y| Value::number(add_numbers(x, y))),
        BinOp::Sub => num(|x, y| Value::number(add_numbers(x, -y))),
        BinOp::Mul => num(|x, y| Value::number(x * y)),
        BinOp::Div => num(|x, y| if y == 0.0 { Value::Error(CellError::Div0) } else { Value::number(x / y) }),
        BinOp::Pow => num(|x, y| match kition_sheet_functions::power_of(x, y) {
            Ok(r) => Value::number(r),
            Err(e) => Value::Error(e),
        }),
        BinOp::Concat => match (a.to_text(), b.to_text()) {
            (Ok(x), Ok(y)) => {
                if x.len() + y.len() > CELL_CHARS && x.encode_utf16().chain(y.encode_utf16()).nth(CELL_CHARS).is_some() {
                    Value::Error(CellError::Value)
                } else {
                    Value::text(x + &y)
                }
            }
            (Err(e), _) | (_, Err(e)) => Value::Error(e),
        },
        BinOp::Eq => Value::Bool(compare(a, b) == Equal),
        BinOp::Ne => Value::Bool(compare(a, b) != Equal),
        BinOp::Lt => Value::Bool(compare(a, b) == Less),
        BinOp::Gt => Value::Bool(compare(a, b) == Greater),
        BinOp::Le => Value::Bool(compare(a, b) != Greater),
        BinOp::Ge => Value::Bool(compare(a, b) != Less),
        BinOp::Range | BinOp::Union | BinOp::Intersect => Value::Error(CellError::Value),
    }
}

/// SUMIF and AVERAGEIF with a sum range: the sum range is sized like the criteria range.
fn resizes_sum_range(name: &str, args: usize) -> bool {
    args == 3 && matches!(name, "SUMIF" | "AVERAGEIF")
}

/// Height and width of a single-area reference or an array argument.
fn ev_shape(ev: &Ev) -> Option<(u32, u32)> {
    match ev {
        Ev::R(areas) => match areas.as_slice() {
            [a] => Some((a.range.height(), a.range.width())),
            _ => None,
        },
        Ev::V(Value::Array(a)) => Some((u32::try_from(a.rows).unwrap_or(u32::MAX), u32::try_from(a.cols).unwrap_or(u32::MAX))),
        Ev::V(_) | Ev::Missing => Some((1, 1)),
        Ev::E(_) | Ev::L(_) => None,
    }
}

/// The range SUMIF/AVERAGEIF add up: from the sum range's top-left cell, as many rows and columns
/// as the criteria range (`height` × `width`), cut off at the sheet's edge.
pub fn resized_sum_range(sum: RangeRef, height: u32, width: u32) -> RangeRef {
    let row = sum.start.row.saturating_add(height.saturating_sub(1)).min(MAX_ROWS - 1);
    let col = sum.start.col.saturating_add(width.saturating_sub(1)).min(MAX_COLS - 1);
    RangeRef::new(sum.start, CellRef::new(row, col))
}

/// Whether what an expression gives goes on to the last row of the sheet, and to its last column, as
/// whole columns and rows do. Where that is not certain it does not.
pub(crate) fn endless(wb: &Workbook, sheet: usize, e: &Expr) -> (bool, bool) {
    endless_in(wb, sheet, e, 0)
}

fn endless_in(wb: &Workbook, sheet: usize, e: &Expr, depth: usize) -> (bool, bool) {
    if depth > 32 {
        return (false, false);
    }
    let of = |e: &Expr| endless_in(wb, sheet, e, depth + 1);
    let any = |of: &mut dyn Iterator<Item = (bool, bool)>| of.fold((false, false), |a, b| (a.0 || b.0, a.1 || b.1));
    match e {
        Expr::Ref(r) if !matches!(r.sheet, SheetSel::Span(..)) => (r.range().is_full_cols(), r.range().is_full_rows()),
        Expr::Paren(x) | Expr::Unary(UnOp::Neg | UnOp::Plus | UnOp::Percent, x) => of(x),
        Expr::Binary(op, a, b) if !matches!(op, BinOp::Range | BinOp::Union | BinOp::Intersect) => any(&mut [of(a), of(b)].into_iter()),
        Expr::Name(name) if !name.contains('!') => match wb.name(name, sheet) {
            Some(n) => match kition_sheet_formula::parse(n.formula.trim_start_matches('=')) {
                Ok(e) => endless_in(wb, n.scope.unwrap_or(sheet), &e, depth + 1),
                Err(_) => (false, false),
            },
            None => (false, false),
        },
        Expr::Call(name, args) => {
            let first = args.first().map_or((false, false), of);
            match name.as_str() {
                "IF" | "IFS" | "IFERROR" | "IFNA" | "CHOOSE" | "SWITCH" => {
                    // One of the others may be what it gives.
                    let short = |e: &Expr| match e {
                        Expr::Ref(r) => !r.range().is_single() && !r.range().is_full_cols() && !r.range().is_full_rows(),
                        Expr::Array(_) => true,
                        _ => false,
                    };
                    if args.iter().any(short) { (false, false) } else { any(&mut args.iter().map(of)) }
                }
                "SORT" | "SORTBY" => first,
                "TRANSPOSE" => (first.1, first.0),
                "UNIQUE" if args.len() == 1 => (false, first.1),
                "FILTER" => {
                    let by = args.get(1).map_or((false, false), of);
                    (first.0 && !by.0, first.1 && !by.1)
                }
                "HSTACK" | "VSTACK" => any(&mut args.iter().map(of)),
                "ROW" => (first.0, false),
                "COLUMN" => (false, first.1),
                "CHOOSECOLS" | "BYROW" => (first.0, false),
                "CHOOSEROWS" | "BYCOL" => (false, first.1),
                _ => match kition_sheet_functions::lookup(name) {
                    Some(spec) => any(&mut args.iter().enumerate().filter(|(i, _)| spec.is_scalar_arg(*i)).map(|(_, e)| of(e))),
                    None => (false, false),
                },
            }
        }
        _ => (false, false),
    }
}

/// The cell of a row or a column that stands in the column or the row of `at`.
fn intersection(r: &RangeRef, at: CellRef) -> Option<CellRef> {
    if r.is_single() {
        return Some(r.start);
    }
    if r.width() == 1 && r.start.row <= at.row && at.row <= r.end.row {
        return Some(CellRef::new(at.row, r.start.col));
    }
    if r.height() == 1 && r.start.col <= at.col && at.col <= r.end.col {
        return Some(CellRef::new(r.start.row, at.col));
    }
    None
}

/// Collects the static references of an expression with their sheets resolved; `dynamic` is
/// set when the formula uses INDIRECT/OFFSET/names/tables whose targets can change. The formula is
/// that of the cell `at`: of a row or a column after `@` it reads one cell.
pub fn precedents(wb: &Workbook, sheet: usize, at: CellRef, e: &Expr) -> (Vec<Area>, bool) {
    let mut out = Vec::new();
    // References told already, by what stands before them.
    let mut told: Vec<*const Expr> = Vec::new();
    let mut dynamic = false;
    let push = |out: &mut Vec<Area>, r: &Reference, range: RangeRef| match &r.sheet {
        SheetSel::Current => out.push(Area { sheet, range }),
        SheetSel::Named(n) => {
            if let Some(i) = wb.sheet_index(n) {
                out.push(Area { sheet: i, range });
            }
        }
        SheetSel::Span(a, b) => {
            if let (Some(i), Some(j)) = (wb.sheet_index(a), wb.sheet_index(b)) {
                for s in i.min(j)..=i.max(j) {
                    out.push(Area { sheet: s, range });
                }
            }
        }
    };
    e.walk(&mut |x| match x {
        Expr::Ref(_) if told.iter().any(|one| std::ptr::eq(*one, x)) => {}
        Expr::Ref(r) => push(&mut out, r, r.range()),
        Expr::Unary(UnOp::At, inner) => {
            let mut inner = &**inner;
            while let Expr::Paren(x) = inner {
                inner = x;
            }
            if let Expr::Ref(r) = inner
                && !matches!(r.sheet, SheetSel::Span(..))
            {
                told.push(inner);
                if let Some(c) = intersection(&r.range(), at) {
                    push(&mut out, r, RangeRef::cell(c));
                }
            }
        }
        // The cells SUMIF/AVERAGEIF really read from the sum range (see `resized_sum_range`); when
        // the criteria range's size isn't known statically, recalculate the formula every time.
        Expr::Call(n, args) if resizes_sum_range(n, args.len()) => match (args.first(), args.get(2)) {
            (Some(Expr::Ref(c)), Some(Expr::Ref(s))) => {
                let (crit, sum) = (c.range(), s.range());
                push(&mut out, s, resized_sum_range(sum, crit.height(), crit.width()));
            }
            (_, Some(Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Error(_) | Expr::Array(_) | Expr::Missing)) => {}
            _ => dynamic = true,
        },
        Expr::Call(n, _)
            if matches!(n.as_str(), "INDIRECT" | "OFFSET" | "NOW" | "TODAY" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "CELL" | "INFO") =>
        {
            dynamic = true
        }
        Expr::Name(_) | Expr::Struct(_) => dynamic = true,
        Expr::Call(n, _) if kition_sheet_functions::lookup(n).is_none() && !is_special(n) => dynamic = true,
        // A range ending in a function's result (`A1:INDEX(B1:B9,n)`) covers the cells between
        // the references inside it, not only those references.
        Expr::Binary(BinOp::Range, a, b) if !matches!((&**a, &**b), (Expr::Ref(_), Expr::Ref(_))) => {
            let mut inner = precedents(wb, sheet, at, a).0;
            inner.extend(precedents(wb, sheet, at, b).0);
            let mut boxes: Vec<Area> = Vec::new();
            for area in inner {
                match boxes.iter_mut().find(|x| x.sheet == area.sheet) {
                    Some(x) => x.range = x.range.union(&area.range),
                    None => boxes.push(area),
                }
            }
            out.extend(boxes);
        }
        _ => {}
    });
    (out, dynamic)
}

/// Whether a formula totals cells: it calls SUBTOTAL or AGGREGATE, and not just a LAMBDA of its own
/// that it gives that name.
fn is_total(e: &Expr) -> bool {
    let total = |name: &str| matches!(name, "SUBTOTAL" | "AGGREGATE");
    e.functions().into_iter().any(total) && given::may_call(e, &total, &given::unknown)
}

fn is_special(n: &str) -> bool {
    matches!(
        n,
        "IF" | "IFS"
            | "IFERROR"
            | "IFNA"
            | "CHOOSE"
            | "SWITCH"
            | "ROW"
            | "COLUMN"
            | "ROWS"
            | "COLUMNS"
            | "AREAS"
            | "ISREF"
            | "ISFORMULA"
            | "FORMULATEXT"
            | "SHEET"
            | "SHEETS"
            | "OFFSET"
            | "INDIRECT"
            | "INDEX"
            | "CELL"
            | "SUBTOTAL"
            | "AGGREGATE"
            | "TEXT"
            | "LET"
            | "LAMBDA"
            | "ISOMITTED"
            | "MAP"
            | "REDUCE"
            | "SCAN"
            | "BYROW"
            | "BYCOL"
            | "MAKEARRAY"
    )
}

/// Names of functions the evaluator implements itself (merged into the function list for UI).
pub const SPECIAL_FUNCTIONS: &[&str] = &[
    "IF",
    "IFS",
    "IFERROR",
    "IFNA",
    "CHOOSE",
    "SWITCH",
    "ROW",
    "COLUMN",
    "ROWS",
    "COLUMNS",
    "AREAS",
    "ISREF",
    "ISFORMULA",
    "FORMULATEXT",
    "SHEET",
    "SHEETS",
    "OFFSET",
    "INDIRECT",
    "INDEX",
    "CELL",
    "SUBTOTAL",
    "AGGREGATE",
    "TEXT",
    "LET",
    "LAMBDA",
    "ISOMITTED",
    "MAP",
    "REDUCE",
    "SCAN",
    "BYROW",
    "BYCOL",
    "MAKEARRAY",
];

/// The LAMBDA a bare function name stands for where a LAMBDA is expected (`BYROW(A1:C3, SUM)`):
/// it calls the function with its `arity` parameters.
fn eta_lambda(name: &str, arity: usize) -> Option<Arc<Lambda>> {
    let upper = name.to_ascii_uppercase();
    if !is_known_function(&upper) || arity == 0 || arity > 16 {
        return None;
    }
    let params: Vec<String> = (1..=arity).map(|i| format!("_eta{i}")).collect();
    let body = Expr::Call(upper, params.iter().map(|p| Expr::Name(p.clone())).collect());
    Some(Arc::new(Lambda { params, body, env: Vec::new() }))
}

pub fn is_known_function(n: &str) -> bool {
    is_special(&n.to_ascii_uppercase()) || kition_sheet_functions::lookup(n).is_some()
}

#[allow(dead_code)]
fn unused(_: RefKind) {}
