//! Dependency graph and recalculation.
//!
//! The graph maps every formula cell to its static precedents (resolved areas). A reverse index
//! answers "which formulas read this cell?": single-cell precedents in a hash map, ranges as row
//! intervals per column (wide ranges per sheet), each an interval index so a lookup costs
//! O(log n + matches) however many ranges share the column. After an edit, the dirty set is the
//! transitive closure of dependents, evaluated in row order; a formula that reads one not evaluated
//! yet has it evaluated first, however long the chain ([`PassHost::settle`]). Cycles produce `#CIRC!`
//! unless iterative calculation is on.

use std::collections::{BTreeSet, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

/// A fast, non-cryptographic hasher for cell keys (FxHash-style multiply-rotate).
#[derive(Default, Clone, Copy)]
pub struct FxHasher(u64);

impl Hasher for FxHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn write_u32(&mut self, i: u32) {
        self.write_u64(i as u64);
    }
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }
}

type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<FxHasher>>;
type HashSet<K> = std::collections::HashSet<K, BuildHasherDefault<FxHasher>>;

use kition_sheet_core::date::now_serial;
use kition_sheet_core::{Array, CellError, CellRef, RangeRef, Value};
use kition_sheet_formula::{BinOp, Expr, UnOp};
use kition_sheet_model::{CalcMode, DefinedName, Workbook};

use crate::eval::{Area, Ev, Evaluator, Host, Long, gives_name, is_long, precedents, sheet_extent};

pub type Key = (usize, CellRef);

#[derive(Clone, Debug, Default)]
struct Node {
    areas: Vec<Area>,
    dynamic: bool,
}

/// Ranges wider than this many columns go to the per-sheet wide index instead of per-column ones.
const WIDE: u32 = 64;

/// Insertions an [`Intervals`] keeps aside (scanned by every query) before merging them in.
const PENDING: usize = 32;

/// Row intervals `[r0, r1]`, each with a payload, answering "which intervals overlap rows
/// `a..=b`?" in O(log n + k).
///
/// The intervals are sorted by start with an implicit segment tree of their largest end, so a query
/// only descends into subtrees that hold a match. Removals mark entries dead (re-inserting one
/// revives it); insertions wait in a small sorted set. [`Intervals::settle`] merges them and drops
/// dead entries once either grows, so mutations cost O(log n) amortised.
#[derive(Clone, Debug)]
struct Intervals<T> {
    /// Sorted, without duplicates.
    items: Vec<(u32, u32, T)>,
    dead: Vec<bool>,
    dead_count: usize,
    /// Segment tree over `items`: node `i` has children `2i` and `2i + 1`, leaves start at
    /// `max_end.len() / 2`. Each node holds the largest end below it (dead entries included).
    max_end: Vec<u32>,
    /// Inserted since the last merge.
    pending: BTreeSet<(u32, u32, T)>,
}

impl<T> Default for Intervals<T> {
    fn default() -> Self {
        Intervals { items: Vec::new(), dead: Vec::new(), dead_count: 0, max_end: Vec::new(), pending: BTreeSet::new() }
    }
}

impl<T: Copy + Ord> Intervals<T> {
    fn is_empty(&self) -> bool {
        self.items.len() == self.dead_count && self.pending.is_empty()
    }

    fn insert(&mut self, r0: u32, r1: u32, t: T) {
        let it = (r0, r1, t);
        if let Ok(i) = self.items.binary_search(&it) {
            if let Some(d) = self.dead.get_mut(i)
                && *d
            {
                *d = false;
                self.dead_count -= 1;
            }
            return;
        }
        self.pending.insert(it);
    }

    fn remove(&mut self, r0: u32, r1: u32, t: T) {
        let it = (r0, r1, t);
        if let Ok(i) = self.items.binary_search(&it) {
            if let Some(d) = self.dead.get_mut(i)
                && !*d
            {
                *d = true;
                self.dead_count += 1;
            }
            return;
        }
        self.pending.remove(&it);
    }

    /// Merges pending insertions and drops dead entries when there are enough of them.
    fn settle(&mut self) {
        if self.pending.len() <= PENDING && self.dead_count <= (self.items.len() / 2).max(PENDING) {
            return;
        }
        let mut all: Vec<(u32, u32, T)> = Vec::with_capacity(self.items.len() - self.dead_count + self.pending.len());
        all.extend(self.items.iter().zip(&self.dead).filter(|(_, d)| !**d).map(|(it, _)| *it));
        all.extend(std::mem::take(&mut self.pending));
        // Two sorted runs: the stable sort merges them in linear time.
        all.sort();
        all.dedup();
        let size = all.len().next_power_of_two();
        let mut max_end = vec![0; 2 * size];
        if let Some(leaves) = max_end.get_mut(size..) {
            for (slot, it) in leaves.iter_mut().zip(&all) {
                *slot = it.1;
            }
        }
        for i in (1..size).rev() {
            let m = max_end.get(2 * i).copied().unwrap_or(0).max(max_end.get(2 * i + 1).copied().unwrap_or(0));
            if let Some(slot) = max_end.get_mut(i) {
                *slot = m;
            }
        }
        self.dead = vec![false; all.len()];
        self.dead_count = 0;
        self.items = all;
        self.max_end = max_end;
    }

    /// Calls `f` for every interval overlapping rows `a..=b` (`r0 <= b && r1 >= a`). Returns the
    /// number of tree nodes visited.
    fn query(&self, a: u32, b: u32, f: &mut dyn FnMut(&T)) -> usize {
        for it in &self.pending {
            if it.0 <= b && it.1 >= a {
                f(&it.2);
            }
        }
        // Entries before `p` start at or before row `b`.
        let p = self.items.partition_point(|it| it.0 <= b);
        if p == 0 {
            return 0;
        }
        self.walk(1, 0, self.max_end.len() / 2, p, a, f)
    }

    fn walk(&self, node: usize, lo: usize, hi: usize, p: usize, a: u32, f: &mut dyn FnMut(&T)) -> usize {
        if lo >= p || self.max_end.get(node).is_none_or(|m| *m < a) {
            return 1;
        }
        if hi - lo <= 1 {
            if let (Some(it), Some(false)) = (self.items.get(lo), self.dead.get(lo))
                && it.1 >= a
            {
                f(&it.2);
            }
            return 1;
        }
        let mid = lo + (hi - lo) / 2;
        1 + self.walk(2 * node, lo, mid, p, a, f) + self.walk(2 * node + 1, mid, hi, p, a, f)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    nodes: HashMap<Key, Node>,
    /// single cell → dependents
    cell_deps: HashMap<Key, HashSet<Key>>,
    /// (sheet, col) → row intervals of the ranges (up to `WIDE` columns) that cover the column
    col_deps: HashMap<(usize, u32), Intervals<Key>>,
    /// sheet → row intervals of wider ranges, with their columns: (first, last, dependent)
    wide_deps: HashMap<usize, Intervals<(u32, u32, Key)>>,
    dynamic: HashSet<Key>,
    /// Range indexes changed since the last [`Graph::settle`].
    unsettled_cols: HashSet<(usize, u32)>,
    unsettled_wide: HashSet<usize>,
}

impl Graph {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Index entries of a formula's precedents, without duplicates: single cells, column
    /// intervals and wide ranges.
    fn entries(areas: &[Area]) -> (Vec<Key>, Vec<(usize, u32, u32, u32)>, Vec<(usize, RangeRef)>) {
        let (mut cells, mut cols, mut wide) = (Vec::new(), Vec::new(), Vec::new());
        for a in areas {
            if a.range.is_single() {
                cells.push((a.sheet, a.range.start));
            } else if a.range.width() > WIDE {
                wide.push((a.sheet, a.range));
            } else {
                for c in a.range.start.col..=a.range.end.col {
                    cols.push((a.sheet, c, a.range.start.row, a.range.end.row));
                }
            }
        }
        cells.sort_unstable();
        cells.dedup();
        cols.sort_unstable();
        cols.dedup();
        wide.sort_unstable_by_key(|(s, r)| (*s, r.start, r.end));
        wide.dedup();
        (cells, cols, wide)
    }

    fn insert(&mut self, k: Key, node: Node) {
        self.remove(k);
        let (cells, cols, wide) = Self::entries(&node.areas);
        for c in cells {
            self.cell_deps.entry(c).or_default().insert(k);
        }
        for (s, c, r0, r1) in cols {
            self.col_deps.entry((s, c)).or_default().insert(r0, r1, k);
            self.unsettled_cols.insert((s, c));
        }
        for (s, r) in wide {
            self.wide_deps.entry(s).or_default().insert(r.start.row, r.end.row, (r.start.col, r.end.col, k));
            self.unsettled_wide.insert(s);
        }
        if node.dynamic {
            self.dynamic.insert(k);
        }
        self.nodes.insert(k, node);
    }

    fn remove(&mut self, k: Key) {
        let Some(old) = self.nodes.remove(&k) else { return };
        let (cells, cols, wide) = Self::entries(&old.areas);
        for c in cells {
            if let Some(v) = self.cell_deps.get_mut(&c) {
                v.remove(&k);
                if v.is_empty() {
                    self.cell_deps.remove(&c);
                }
            }
        }
        for (s, c, r0, r1) in cols {
            if let Some(v) = self.col_deps.get_mut(&(s, c)) {
                v.remove(r0, r1, k);
                self.unsettled_cols.insert((s, c));
            }
        }
        for (s, r) in wide {
            if let Some(v) = self.wide_deps.get_mut(&s) {
                v.remove(r.start.row, r.end.row, (r.start.col, r.end.col, k));
                self.unsettled_wide.insert(s);
            }
        }
        self.dynamic.remove(&k);
    }

    /// Tidies the range indexes changed by `insert`/`remove` (queries stay correct without it,
    /// just slower).
    fn settle(&mut self) {
        for key in std::mem::take(&mut self.unsettled_cols) {
            if let Some(v) = self.col_deps.get_mut(&key) {
                v.settle();
                if v.is_empty() {
                    self.col_deps.remove(&key);
                }
            }
        }
        for key in std::mem::take(&mut self.unsettled_wide) {
            if let Some(v) = self.wide_deps.get_mut(&key) {
                v.settle();
                if v.is_empty() {
                    self.wide_deps.remove(&key);
                }
            }
        }
    }

    /// Formulas that read cell `c` of `sheet`.
    pub fn dependents(&self, sheet: usize, c: CellRef, out: &mut Vec<Key>) {
        if let Some(v) = self.cell_deps.get(&(sheet, c)) {
            out.extend(v.iter().copied());
        }
        if let Some(v) = self.col_deps.get(&(sheet, c.col)) {
            v.query(c.row, c.row, &mut |k| out.push(*k));
        }
        if let Some(v) = self.wide_deps.get(&sheet) {
            v.query(c.row, c.row, &mut |(c0, c1, k)| {
                if *c0 <= c.col && c.col <= *c1 {
                    out.push(*k);
                }
            });
        }
    }

    /// Formulas that read any cell of `range` (a formula can be listed more than once).
    pub fn dependents_of_range(&self, sheet: usize, range: RangeRef, out: &mut Vec<Key>) {
        if range.count() <= 4096 {
            for c in range.iter() {
                if let Some(v) = self.cell_deps.get(&(sheet, c)) {
                    out.extend(v.iter().copied());
                }
            }
        } else {
            for ((s, c), v) in &self.cell_deps {
                if *s == sheet && range.contains(*c) {
                    out.extend(v.iter().copied());
                }
            }
        }
        let (r0, r1) = (range.start.row, range.end.row);
        if (range.width() as usize) <= self.col_deps.len() {
            for col in range.start.col..=range.end.col {
                if let Some(v) = self.col_deps.get(&(sheet, col)) {
                    v.query(r0, r1, &mut |k| out.push(*k));
                }
            }
        } else {
            for ((s, col), v) in &self.col_deps {
                if *s == sheet && range.start.col <= *col && *col <= range.end.col {
                    v.query(r0, r1, &mut |k| out.push(*k));
                }
            }
        }
        if let Some(v) = self.wide_deps.get(&sheet) {
            v.query(r0, r1, &mut |(c0, c1, k)| {
                if *c0 <= range.end.col && range.start.col <= *c1 {
                    out.push(*k);
                }
            });
        }
    }

    /// The formulas whose cells are known only when they are calculated ([`looked_up`]).
    pub fn dynamic(&self) -> impl Iterator<Item = Key> + '_ {
        self.dynamic.iter().copied()
    }

    /// Precedent areas of a formula cell (for Trace Precedents).
    pub fn precedents_of(&self, k: Key) -> Vec<Area> {
        self.nodes.get(&k).map(|n| n.areas.clone()).unwrap_or_default()
    }
}

/// Calculation state kept beside a workbook.
#[derive(Clone, Debug)]
pub struct Calc {
    pub graph: Graph,
    rng: u64,
    /// Fixed "now" for deterministic tests; `None` = system clock.
    pub fixed_now: Option<f64>,
    /// Cells whose formulas have errors from cycles.
    pub circular: Vec<Key>,
    pub last_recalc_cells: usize,
}

impl Default for Calc {
    fn default() -> Self {
        Calc { graph: Graph::default(), rng: 0x9E37_79B9_7F4A_7C15, fixed_now: None, circular: vec![], last_recalc_cells: 0 }
    }
}

/// How deep formulas may be nested in one another while they are evaluated, in expressions entered
/// (a formula counts as [`FORMULA_NESTS`]): a formula met deeper is evaluated on its own first. The
/// stack a WebAssembly module has is 1 MB.
const MAX_NESTED: usize = 200;
const FORMULA_NESTS: usize = 4;

/// A formula met in a pass and not settled yet: it is being evaluated, waits for one it reads
/// ([`PassHost::settle`]), or is evaluated and part of a circle whose first formula is not.
#[derive(Clone, Copy)]
struct Met {
    /// Its number among the formulas met.
    number: u32,
    /// The least number of an unsettled formula it leads to.
    low: u32,
    /// Something it reads reads it.
    again: bool,
}

/// Arrays by the cells they take, to find those over a cell or a range among many.
#[derive(Default)]
struct Places {
    all: Vec<(Key, RangeRef)>,
    /// The arrays, by their number in `all`, in each block of cells they reach into.
    blocks: HashMap<(usize, u32, u32), Vec<usize>>,
    /// Those that reach into very many.
    large: Vec<usize>,
}

impl Places {
    /// The rows and the columns of a block.
    const BLOCK: (u32, u32) = (32, 8);

    /// Those that are laid out in a workbook.
    fn of(wb: &Workbook) -> Places {
        let mut all = Places::default();
        for (i, sheet) in wb.sheets.iter().enumerate() {
            sheet.spill_ranges.iter().for_each(|(at, r)| all.insert((i, *at), *r));
        }
        all
    }

    fn blocks(range: &RangeRef) -> (std::ops::RangeInclusive<u32>, std::ops::RangeInclusive<u32>, usize) {
        let rows = range.start.row / Self::BLOCK.0..=range.end.row / Self::BLOCK.0;
        let cols = range.start.col / Self::BLOCK.1..=range.end.col / Self::BLOCK.1;
        let count = (rows.end() - rows.start() + 1) as usize * (cols.end() - cols.start() + 1) as usize;
        (rows, cols, count)
    }

    fn insert(&mut self, k: Key, range: RangeRef) {
        let number = self.all.len();
        self.all.push((k, range));
        let (rows, cols, count) = Self::blocks(&range);
        if count > 256 {
            self.large.push(number);
            return;
        }
        for r in rows {
            for c in cols.clone() {
                self.blocks.entry((k.0, r, c)).or_default().push(number);
            }
        }
    }

    /// The arrays over a cell of `range`, the first formula by rows first.
    fn over(&self, sheet: usize, range: RangeRef) -> Vec<(Key, RangeRef)> {
        if self.all.is_empty() {
            return Vec::new();
        }
        let there = |(k, r): &(Key, RangeRef)| k.0 == sheet && r.intersects(&range);
        let (rows, cols, count) = Self::blocks(&range);
        let mut found: Vec<(Key, RangeRef)> = if count > self.all.len() {
            self.all.iter().filter(|x| there(x)).copied().collect()
        } else {
            let near = rows.flat_map(|r| cols.clone().map(move |c| (sheet, r, c))).filter_map(|block| self.blocks.get(&block)).flatten();
            near.chain(&self.large).filter_map(|i| self.all.get(*i)).filter(|x| there(x)).copied().collect()
        };
        found.sort_unstable_by_key(|(k, r)| (*k, r.end));
        found.dedup();
        found
    }
}

/// What the rounds of a calculation have found out about its arrays ([`Calc::run`]).
#[derive(Default)]
struct Found {
    /// Arrays whose cells are read as the round before left them.
    loose: HashSet<Key>,
    /// Which of two arrays that meet goes first where it is not the one that stands first by rows.
    first: HashSet<(Key, Key)>,
}

impl Found {
    /// Whether the array of `a` is laid out where it meets that of `b`.
    fn goes_first(&self, a: Key, b: Key) -> bool {
        self.first.contains(&(a, b)) || (a < b && !self.first.contains(&(b, a)))
    }
}

struct PassHost<'a> {
    wb: &'a Workbook,
    exprs: &'a HashMap<Key, std::sync::Arc<Expr>>,
    /// The formulas' references, where they are known.
    graph: Option<&'a Graph>,
    results: HashMap<Key, Value>,
    pending: HashSet<Key>,
    /// The formulas met and not settled, by their numbers in `line`.
    open: HashMap<Key, Met>,
    line: Vec<Key>,
    met: u32,
    /// The least number of an unsettled formula that the one being evaluated has led to.
    low: u32,
    /// The formula [`PassHost::settle`] evaluates now, and those that wait for one they read.
    first: Option<Key>,
    waits: HashSet<Key>,
    /// A formula met too deep, and what else the ranges being read then hold: the evaluation under
    /// way is given up, and gives no results, until these have their values.
    put_off: Vec<Key>,
    /// The formulas put off so far for a range that holds them.
    queued: HashSet<Key>,
    /// New spills found during the pass: anchor → array.
    spills: HashMap<Key, std::sync::Arc<Array>>,
    /// Where those are.
    new: Places,
    /// Where the arrays of this pass's formulas were until now: a cell there is read after its formula.
    laid: Places,
    /// Where all arrays were, once that is asked for.
    every: Option<Places>,
    found: Option<&'a Found>,
    /// The formula being evaluated, and those that read what their references do not say.
    now_at: Key,
    volatile: Vec<Key>,
    /// How far each sheet goes: the workbook doesn't change during a pass, and working it out walks
    /// every row, so once per sheet rather than once per range read.
    extents: HashMap<usize, (u32, u32)>,
    /// The last row and the last column of long references with something in them.
    last_rows: HashMap<(Area, Option<CellRef>), Option<u32>>,
    last_cols: HashMap<(Area, Option<CellRef>), Option<u32>>,
    /// What the random numbers of a calculation come from: a formula evaluated twice in it has the
    /// same ones.
    seed: u64,
    rng: u64,
    now: f64,
    /// The formulas in circular references.
    circles: Vec<Circle>,
    /// Which formula has read which while neither of them had its value.
    reads: Vec<(Key, Key)>,
    /// Expressions entered and not left yet (see [`MAX_NESTED`]).
    nested: usize,
    /// Iterative calculation: a formula met again while it is being evaluated reads the value it
    /// had at the previous iteration.
    iterate: bool,
}

/// The cells an array laid out at `anchor` takes, and whether they are cells of the sheet.
fn laid_out(anchor: CellRef, a: &Array) -> (RangeRef, bool) {
    let end =
        CellRef::new(anchor.row.saturating_add((a.rows as u32).saturating_sub(1)), anchor.col.saturating_add((a.cols as u32).saturating_sub(1)));
    (RangeRef::new(anchor, end), end.row < kition_sheet_core::MAX_ROWS && end.col < kition_sheet_core::MAX_COLS)
}

/// Whether something of the sheet's own stands where an array is to be laid out: other cells, merged
/// cells, or a table around its formula.
fn obstructed(sheet: &kition_sheet_model::Sheet, anchor: CellRef, range: RangeRef) -> bool {
    sheet.merges.iter().any(|m| m.intersects(&range))
        || sheet.tables.iter().any(|t| t.range.contains(anchor))
        || sheet.cells.iter_range(range).any(|(c, cell)| c != anchor && (!cell.value.is_empty() || cell.formula.is_some()))
}

/// Whether an array is over a cell of `range`. The cells are in the order of the rows, so those beside the range
/// are passed over where there are many.
fn is_over(spill: &std::collections::BTreeMap<CellRef, Value>, range: RangeRef) -> bool {
    let mut from = range.start;
    'rows: while from <= range.end {
        for (passed, (c, _)) in spill.range(from..=range.end).enumerate() {
            if range.contains(*c) {
                return true;
            }
            if passed >= 16 {
                from = CellRef::new(c.row + u32::from(c.col > range.end.col), range.start.col);
                continue 'rows;
            }
        }
        break;
    }
    false
}

/// Whether an array result at `k` can't spill: its area runs off the sheet, something of the sheet
/// stands in it, or the array of a formula before it (by rows) does. That of a formula after it gives
/// way, so where arrays meet depends on where their formulas are, not on which was entered first.
fn spill_blocked(host: &mut PassHost<'_>, (sheet, anchor): Key, a: &Array) -> bool {
    let Some(sh) = host.wb.sheet(sheet) else { return false };
    let (range, fits) = laid_out(anchor, a);
    if !fits || obstructed(sh, anchor, range) {
        return true;
    }
    let first = |o: CellRef| match host.found {
        Some(found) => found.goes_first((sheet, o), (sheet, anchor)),
        None => o < anchor,
    };
    if !is_over(&sh.spill, range) {
        return false;
    }
    let wb = host.wb;
    let every = host.every.get_or_insert_with(|| Places::of(wb));
    every.over(sheet, range).into_iter().filter(|(o, _)| o.1 != anchor && first(o.1)).any(|(o, _)| match host.results.contains_key(&o) {
        true => host.spills.get(&o).is_some_and(|a| laid_out(o.1, a).0.intersects(&range)),
        false => true,
    })
}

/// Formulas that lead to one another.
struct Circle {
    all: Vec<Key>,
    /// Which of them reads which.
    reads: Vec<(Key, Key)>,
}

impl Circle {
    /// The fewest of them that lead back to one another, the first by rows of several. Where arrays come and
    /// go, the others may be in the circle only while the array of one of these is laid out.
    fn tightest(&self) -> Vec<Key> {
        let mut reads: HashMap<Key, Vec<Key>> = HashMap::default();
        for (from, to) in &self.reads {
            reads.entry(*from).or_default().push(*to);
        }
        for to in reads.values_mut() {
            to.sort_unstable();
            to.dedup();
        }
        let mut starts = self.all.clone();
        starts.sort_unstable();
        let mut best: Option<Vec<Key>> = None;
        for start in starts {
            // The shortest way from `start` back to it.
            let mut came: HashMap<Key, Key> = HashMap::default();
            let mut queue = VecDeque::from([start]);
            'search: while let Some(at) = queue.pop_front() {
                for to in reads.get(&at).into_iter().flatten() {
                    if *to == start {
                        let mut way = vec![at];
                        while let Some(before) = way.last().and_then(|k| came.get(k)) {
                            way.push(*before);
                        }
                        if best.as_ref().is_none_or(|best| way.len() < best.len()) {
                            best = Some(way);
                        }
                        break 'search;
                    }
                    if !came.contains_key(to) {
                        came.insert(*to, at);
                        queue.push_back(*to);
                    }
                }
            }
        }
        best.unwrap_or_else(|| self.all.clone())
    }
}

/// What a pass over the formulas gives.
struct Passed {
    results: HashMap<Key, Value>,
    spills: HashMap<Key, std::sync::Arc<Array>>,
    circles: Vec<Circle>,
    /// Those that read what their references do not say.
    volatile: Vec<Key>,
}

impl<'a> PassHost<'a> {
    fn new(wb: &'a Workbook, exprs: &'a HashMap<Key, std::sync::Arc<Expr>>, now: f64) -> Self {
        PassHost {
            wb,
            exprs,
            graph: None,
            results: HashMap::with_capacity_and_hasher(exprs.len(), Default::default()),
            pending: HashSet::default(),
            open: HashMap::default(),
            line: vec![],
            met: 0,
            low: u32::MAX,
            first: None,
            waits: HashSet::default(),
            put_off: vec![],
            queued: HashSet::default(),
            spills: HashMap::default(),
            new: Places::default(),
            laid: Places::default(),
            every: None,
            found: None,
            now_at: (0, CellRef::default()),
            volatile: vec![],
            extents: HashMap::default(),
            last_rows: HashMap::default(),
            last_cols: HashMap::default(),
            seed: 0,
            rng: 0x1234_5678_9ABC_DEF0,
            now,
            circles: vec![],
            reads: vec![],
            nested: 0,
            iterate: false,
        }
    }

    /// Gives `k` its value, whatever it reads. A formula's precedents are evaluated as it reads them,
    /// nested in it; where that gets too deep the evaluation is given up, the formula met there is
    /// evaluated on its own, and then the first one again, which finds that value. So a chain of any
    /// length takes twice the work and no more stack than a short one.
    fn settle(&mut self, k: Key) {
        let mut waiting = vec![k];
        while let Some(&k) = waiting.last() {
            let done = self.results.contains_key(&k) || (self.open.contains_key(&k) && !self.waits.contains(&k));
            let Some(expr) = self.exprs.get(&k).filter(|_| !done).cloned() else {
                waiting.pop();
                continue;
            };
            self.waits.remove(&k);
            (self.first, self.low) = (Some(k), u32::MAX);
            self.work_out(k, &expr);
            if self.put_off.is_empty() {
                waiting.pop();
            } else {
                // Met again before it has its value, `k` is part of a circle.
                self.waits.insert(k);
                // The one met too deep first.
                waiting.extend(self.put_off.drain(..).rev());
            }
        }
    }

    /// The value of a formula that another one reads, or of any other cell.
    fn compute(&mut self, k: Key) -> Value {
        if let Some(v) = self.results.get(&k) {
            return v.clone();
        }
        if self.given_up() {
            return Value::Empty;
        }
        let Some(expr) = self.exprs.get(&k) else {
            return self.wb.sheet(k.0).map(|s| s.value(k.1)).unwrap_or_default();
        };
        if let Some(met) = self.open.get_mut(&k) {
            met.again = true;
            self.low = self.low.min(met.low);
            self.reads.push((self.now_at, k));
            // A circular reference is 0, for those that read it too.
            let before = || self.wb.sheet(k.0).map(|s| s.value(k.1)).filter(|v| !v.is_empty());
            return if self.iterate { before().unwrap_or(Value::Number(0.0)) } else { Value::Number(0.0) };
        }
        if self.nested > MAX_NESTED {
            self.put_off.push(k);
            return Value::Empty;
        }
        let expr = std::sync::Arc::clone(expr);
        let v = self.work_out(k, &expr);
        if self.open.contains_key(&k) {
            self.reads.push((self.now_at, k));
        }
        v
    }

    /// Evaluates `k`. The formulas that lead back to one another are found on the way as the strongly
    /// connected parts of what reads what (Tarjan), so which are in a circle does not depend on
    /// where the calculation starts.
    fn work_out(&mut self, k: Key, expr: &std::sync::Arc<Expr>) -> Value {
        let number = match self.open.get(&k) {
            Some(met) => met.number,
            None => {
                self.met += 1;
                self.open.insert(k, Met { number: self.met, low: self.met, again: false });
                self.line.push(k);
                self.met
            }
        };
        let known = self.reads.len();
        let outer = std::mem::replace(&mut self.low, number);
        let drawn = std::mem::replace(&mut self.rng, seeded(self.seed, k));
        self.nested += FORMULA_NESTS;
        let before = std::mem::replace(&mut self.now_at, k);
        let (v, read) = {
            let long = self.graph.and_then(|g| g.nodes.get(&k)).map(|node| Long::of(&node.areas, node.dynamic, expr));
            let filled = self.array_range(k);
            let mut ev = Evaluator::new(self, k.0, k.1);
            ev.long = long.unwrap_or_default();
            if let Some(range) = filled {
                ev.long.at_least(range);
            }
            let v = ev.value(expr);
            (v, ev.read)
        };
        self.now_at = before;
        self.nested -= FORMULA_NESTS;
        self.rng = drawn;
        let low = std::mem::replace(&mut self.low, outer);
        if self.given_up() {
            // It is met again, and so is what it led to and is not settled.
            self.forget_after(k);
            if self.first != Some(k) {
                self.line.pop();
                self.open.remove(&k);
            }
            return Value::Empty;
        }
        self.low = outer.min(low);
        if low < number && !self.iterate {
            if let Some(met) = self.open.get_mut(&k) {
                met.low = low;
            }
            return Value::Number(0.0);
        }
        let from = self.line.iter().rposition(|x| *x == k).unwrap_or(0);
        let part = self.line.split_off(from);
        let again = self.open.get(&k).is_some_and(|met| met.again);
        for k in &part {
            self.open.remove(k);
            self.pending.remove(k);
        }
        let mut reads = self.reads.split_off(known.min(self.reads.len()));
        if again {
            let within: HashSet<Key> = part.iter().copied().collect();
            reads.retain(|(from, to)| within.contains(from) && within.contains(to));
            self.circles.push(Circle { all: part.clone(), reads });
            if !self.iterate {
                self.results.extend(part.into_iter().map(|k| (k, Value::Number(0.0))));
                return Value::Number(0.0);
            }
        }
        let v = self.finished(k, expr, v, &read);
        self.results.insert(k, v.clone());
        v
    }

    /// Lets go of the unsettled formulas met after `k`.
    fn forget_after(&mut self, k: Key) {
        while let Some(last) = self.line.last().copied().filter(|last| *last != k) {
            self.line.pop();
            self.open.remove(&last);
        }
    }

    /// The range a legacy array formula was entered in, which it fills.
    fn array_range(&self, k: Key) -> Option<RangeRef> {
        self.wb.sheet(k.0)?.cell(k.1)?.formula.as_ref()?.array
    }

    /// The value of the cell of a formula that has read `read` and gives `v`, whose array is noted.
    fn finished(&mut self, k: Key, expr: &Expr, v: Value, read: &[RangeRef]) -> Value {
        let legacy = self.array_range(k);
        let v = match legacy {
            Some(range) => fit_to_range(v, range),
            None => {
                // The array of whole columns is as long as a column, however much of it is read.
                let array = matches!(v, Value::Array(_)) && k.1 != CellRef::default();
                let (rows, cols) = if array { crate::eval::endless(self.wb, k.0, expr) } else { (false, false) };
                if (rows && k.1.row > 0) || (cols && k.1.col > 0) {
                    return Value::Error(CellError::Spill);
                }
                v
            }
        };
        // A blank cell shows as 0 in a formula's result, inside an array as well (`=A1:A3`,
        // FILTER or SORT of a range with blanks). The labels of GROUPBY and PIVOTBY stay blank.
        let keep_blanks = gives_groups(expr);
        match v {
            Value::Array(a) => {
                let a = if keep_blanks || !a.data.iter().any(|x| matches!(x, Value::Empty)) {
                    a
                } else {
                    let data = a.data.iter().map(|x| if matches!(x, Value::Empty) { Value::Number(0.0) } else { x.clone() }).collect();
                    Array::new(a.rows, a.cols, data).map(std::sync::Arc::new).unwrap_or(a)
                };
                if a.rows > 1 || a.cols > 1 {
                    // Laid out over cells that the formula reads, it is a circular reference.
                    let over = laid_out(k.1, &a).0;
                    if legacy.is_none() && !self.iterate && read.iter().any(|r| r.intersects(&over)) {
                        self.circles.push(Circle { all: vec![k], reads: vec![] });
                        return Value::Number(0.0);
                    }
                    // An array that can't spill is #SPILL! for the formulas evaluated after it in this pass too.
                    if spill_blocked(self, k, &a) {
                        return Value::Error(CellError::Spill);
                    }
                    self.spills.insert(k, a.clone());
                    self.new.insert(k, over);
                }
                a.data.first().cloned().unwrap_or_default()
            }
            Value::Empty => Value::Number(0.0),
            v => v,
        }
    }

    /// Evaluates the formulas of this pass whose arrays were in `range`, and says where those were.
    fn lift(&mut self, sheet: usize, range: RangeRef) -> Vec<RangeRef> {
        let mut there = self.laid.over(sheet, range);
        if let Some(found) = self.found.filter(|found| !found.loose.is_empty()) {
            there.retain(|(k, _)| !found.loose.contains(k) || self.results.contains_key(k));
        }
        for (k, _) in &there {
            self.compute(*k);
        }
        there.into_iter().map(|(_, r)| r).collect()
    }
}

/// The first random number of a formula in a calculation.
fn seeded(seed: u64, (sheet, c): Key) -> u64 {
    let place = ((sheet as u64) << 40) ^ (u64::from(c.row) << 16) ^ u64::from(c.col);
    let mut x = seed ^ place.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (x ^ (x >> 31)) | 1
}

/// A legacy (Ctrl+Shift+Enter) array formula's result fitted to the range it was entered in: a single row or column repeats across the range, a single value fills it, cells
/// past the result show `#N/A`, and a result larger than the range is cut off.
fn fit_to_range(v: Value, range: RangeRef) -> Value {
    if range.count() > crate::eval::MAX_CELLS {
        return Value::Error(CellError::Num);
    }
    let (h, w) = (range.height() as usize, range.width() as usize);
    let Value::Array(a) = v else {
        return if h * w == 1 { v } else { Array::new(h, w, vec![v; h * w]).map(Value::from).unwrap_or(Value::Error(CellError::Value)) };
    };
    if h * w == 1 {
        return a.data.first().cloned().unwrap_or_default();
    }
    let mut data = Vec::with_capacity(h * w);
    for r in 0..h {
        for c in 0..w {
            let (r, c) = (if a.rows == 1 { 0 } else { r }, if a.cols == 1 { 0 } else { c });
            data.push(a.get(r, c).cloned().unwrap_or(Value::Error(CellError::NA)));
        }
    }
    Array::new(h, w, data).map(Value::from).unwrap_or(Value::Error(CellError::Value))
}

impl Host for PassHost<'_> {
    fn workbook(&self) -> &Workbook {
        self.wb
    }
    fn spill_range(&mut self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        let k = (sheet, anchor);
        if !(self.pending.contains(&k) || self.results.contains_key(&k)) {
            return self.wb.sheet(sheet)?.spill_ranges.get(&anchor).copied();
        }
        // Recalculated in this pass: its new array, unless something blocks it (#SPILL!).
        self.compute(k);
        self.spills.get(&k).map(|a| laid_out(anchor, a).0)
    }
    fn cell_value(&mut self, sheet: usize, c: CellRef) -> Value {
        let k = (sheet, c);
        if self.pending.contains(&k) || self.results.contains_key(&k) {
            return self.compute(k);
        }
        let was = !self.lift(sheet, RangeRef::cell(c)).is_empty();
        // A cell covered by a spill computed in this pass.
        if let Some((anchor, _)) = self.new.over(sheet, RangeRef::cell(c)).first()
            && let Some(arr) = self.spills.get(anchor)
        {
            return arr.get((c.row - anchor.1.row) as usize, (c.col - anchor.1.col) as usize).cloned().unwrap_or_default();
        }
        let Some(sh) = self.wb.sheet(sheet) else { return Value::Empty };
        if was { sh.cells.get(c).map(|cell| cell.value.clone()).unwrap_or_default() } else { sh.value(c) }
    }
    fn range_values(&mut self, sheet: usize, range: RangeRef) -> Vec<Value> {
        let (h, w) = (range.height() as usize, range.width() as usize);
        let mut out = vec![Value::Empty; h * w];
        // Read by an evaluation given up already, this range may not be one it needs.
        if self.given_up() {
            return out;
        }
        let Some(sh) = self.wb.sheet(sheet) else { return out };
        let were = self.lift(sheet, range);
        if self.given_up() {
            return out;
        }
        // Sparse walk: only stored cells; formula cells that are (or were) dirty go through
        // `compute`, constants are copied straight from the store.
        let mut formulas: Vec<(usize, CellRef)> = Vec::new();
        for (c, cell) in sh.cells.iter_range(range) {
            let i = (c.row - range.start.row) as usize * w + (c.col - range.start.col) as usize;
            if cell.formula.is_some() {
                formulas.push((i, c));
            } else if let Some(slot) = out.get_mut(i) {
                *slot = cell.value.clone();
            }
        }
        let place = |c: CellRef| (c.row - range.start.row) as usize * w + (c.col - range.start.col) as usize;
        // The cells of the arrays that are worked out in this pass.
        let mut lifted = vec![false; if were.is_empty() { 0 } else { h * w }];
        for r in were.iter().filter_map(|r| r.intersection(&range)) {
            for c in r.iter() {
                if let Some(there) = lifted.get_mut(place(c)) {
                    *there = true;
                }
            }
        }
        for (c, v) in sh.spill.range(range.start..=range.end) {
            if range.contains(*c)
                && lifted.get(place(*c)) != Some(&true)
                && let Some(slot) = out.get_mut(place(*c))
                && slot.is_empty()
            {
                *slot = v.clone();
            }
        }
        for &(i, c) in &formulas {
            let v = self.cell_value(sheet, c);
            if self.given_up() {
                // The rest of the range is evaluated before it is read again, so a range whose every
                // cell ends a long chain is read twice, not once for each of them.
                let rest = formulas.iter().map(|(_, c)| (sheet, *c)).filter(|k| self.pending.contains(k) && !self.open.contains_key(k));
                let rest: Vec<Key> = rest.filter(|k| self.queued.insert(*k)).collect();
                self.put_off.extend(rest);
                return out;
            }
            if let Some(slot) = out.get_mut(i) {
                *slot = v;
            }
        }
        // Where two meet, the first by rows is written last.
        for (anchor, over) in self.new.over(sheet, range).into_iter().rev() {
            let (Some(arr), Some(there)) = (self.spills.get(&anchor), over.intersection(&range)) else { continue };
            for c in there.iter().filter(|c| *c != anchor.1) {
                let i = (c.row - range.start.row) as usize * w + (c.col - range.start.col) as usize;
                if let Some(slot) = out.get_mut(i) {
                    *slot = arr.get((c.row - anchor.1.row) as usize, (c.col - anchor.1.col) as usize).cloned().unwrap_or_default();
                }
            }
        }
        out
    }
    fn note_volatile(&mut self) {
        self.volatile.push(self.now_at);
    }
    fn extent(&mut self, sheet: usize) -> (u32, u32) {
        let wb = self.wb;
        *self.extents.entry(sheet).or_insert_with(|| sheet_extent(wb, sheet))
    }
    fn last_row(&mut self, a: &Area, except: Option<CellRef>) -> Option<u32> {
        let wb = self.wb;
        *self.last_rows.entry((*a, except)).or_insert_with(|| wb.sheet(a.sheet).and_then(|s| s.last_row_in(a.range, except)))
    }
    fn last_col(&mut self, a: &Area, except: Option<CellRef>) -> Option<u32> {
        let wb = self.wb;
        *self.last_cols.entry((*a, except)).or_insert_with(|| wb.sheet(a.sheet).and_then(|s| s.last_col_in(a.range, except)))
    }
    fn enter(&mut self) {
        self.nested += 1;
    }
    fn leave(&mut self) {
        self.nested -= 1;
    }
    fn given_up(&self) -> bool {
        !self.put_off.is_empty()
    }
    fn now_serial(&self) -> f64 {
        self.now
    }
    fn random(&mut self) -> f64 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The formulas in circular references.
fn circles_of(wb: &Workbook) -> Vec<Key> {
    wb.sheets.iter().enumerate().flat_map(|(i, s)| s.circular.iter().map(move |c| (i, *c))).collect()
}

/// The formulas whose arrays are laid out.
fn arrays_of(wb: &Workbook) -> Vec<Key> {
    wb.sheets.iter().enumerate().flat_map(|(i, s)| s.spill_ranges.keys().map(move |c| (i, *c))).collect()
}

/// Which formulas a calculation may come to beside those it starts with.
enum Scope {
    /// Those that read the cells an array comes to or leaves, and so on.
    All,
    /// None.
    Alone,
    /// None: it stops where there are any, and answers them.
    Closed,
}

/// Takes the arrays off the sheets, and the marks of circular references.
fn take_arrays_off(wb: &mut Workbook) {
    for i in 0..wb.sheets.len() {
        if wb.sheet(i).is_some_and(|s| !s.spill_ranges.is_empty() || !s.spill.is_empty() || !s.circular.is_empty())
            && let Some(sh) = wb.sheet_mut(i)
        {
            sh.spill.clear();
            sh.spill_ranges.clear();
            sh.circular.clear();
        }
    }
}

impl Calc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a calculation: its time, and what its random numbers come from.
    fn begin(&mut self, wb: &Workbook) -> f64 {
        self.rng = seeded(self.rng, (0, CellRef::default()));
        self.fixed_now.unwrap_or_else(|| now_serial(wb.date_system))
    }

    /// Rebuilds the graph from scratch, for the values and the circular references the cells have.
    pub fn rebuild(&mut self, wb: &Workbook) {
        self.graph = Graph::default();
        for (si, sheet) in wb.sheets.iter().enumerate() {
            for (c, cell) in sheet.cells.iter() {
                if let Some(f) = &cell.formula
                    && let Some(e) = f.expr()
                {
                    let (areas, dynamic) = precedents(wb, si, c, &e);
                    self.graph.insert((si, c), Node { areas, dynamic });
                }
            }
        }
        self.graph.settle();
        if !wb.calc.iterative {
            self.circular = circles_of(wb);
        }
    }

    /// Recalculates every formula (F9 / Ctrl+Alt+F9, and after loading).
    pub fn recalc_all(&mut self, wb: &mut Workbook) {
        self.rebuild(wb);
        // Spills are laid out again from the formulas where they are now (a structural edit moves
        // or deletes the formulas, not the values they spilled).
        take_arrays_off(wb);
        let all: Vec<Key> = self.graph.nodes.keys().copied().collect();
        let now = self.begin(wb);
        self.run(wb, all, Scope::All, now);
    }

    /// Updates the graph for cells whose content changed and recalculates what depends on them.
    pub fn cells_changed(&mut self, wb: &mut Workbook, changed: &[Key]) {
        let (arrays_before, circles_before) = (arrays_of(wb), circles_of(wb));
        let mut cleared: Vec<(usize, RangeRef)> = Vec::new();
        for &k in changed {
            let formula = wb.sheet(k.0).and_then(|s| s.cell(k.1)).and_then(|c| c.formula.clone());
            match formula.and_then(|f| f.expr()) {
                Some(e) => {
                    let (areas, dynamic) = precedents(wb, k.0, k.1, &e);
                    self.graph.insert(k, Node { areas, dynamic });
                }
                None => {
                    self.graph.remove(k);
                    if let Some(sh) = wb.sheet_mut(k.0)
                        && sh.circular.contains(&k.1)
                    {
                        sh.circular.remove(&k.1);
                    }
                    // A formula replaced by a constant (or cleared) takes its spilled values with it.
                    if let Some(sh) = wb.sheet_mut(k.0)
                        && let Some(r) = sh.spill_ranges.remove(&k.1)
                    {
                        for c in r.iter() {
                            sh.spill.remove(&c);
                        }
                        cleared.push((k.0, r));
                    }
                    // A formula that doesn't parse evaluates to #NAME?.
                    if let Some(cell) = wb.sheet_mut(k.0).and_then(|s| s.cells.get_mut(k.1))
                        && cell.formula.is_some()
                    {
                        cell.value = Value::Error(CellError::Name);
                    }
                }
            }
        }
        self.graph.settle();
        if wb.calc.mode == CalcMode::Manual {
            // Only the edited formulas themselves are evaluated.
            self.calculate_alone(wb, changed.to_vec());
            return;
        }
        let mut seeds: Vec<Key> = changed.to_vec();
        // Where cells were emptied, up to its last row and column on each sheet.
        let mut emptied: HashMap<usize, CellRef> = HashMap::default();
        // Typing into (or clearing) a cell a dynamic array spills over re-evaluates the anchor, which
        // may now be blocked or unblocked.
        let arrays = Places::of(wb);
        for &k in changed {
            seeds.extend(arrays.over(k.0, RangeRef::cell(k.1)).into_iter().map(|(anchor, _)| anchor).filter(|anchor| *anchor != k));
            if wb.sheet(k.0).is_some_and(|sh| !sh.cells.has(k.1)) {
                further(&mut emptied, k.0, k.1);
            }
        }
        for (si, r) in &cleared {
            self.graph.dependents_of_range(*si, *r, &mut seeds);
            further(&mut emptied, *si, r.end);
        }
        self.blocked_before(wb, &emptied, &mut seeds);
        // An array in a circle has no place on the sheet, which shows nothing of what is in its way.
        for (si, sheet) in wb.sheets.iter().enumerate() {
            seeds.extend(sheet.circular.iter().map(|c| (si, *c)));
        }
        let now = self.begin(wb);
        if self.arrays_lead_to(wb, &arrays_before, &circles_before) {
            self.arrays_afresh(wb, seeds, now);
            return;
        }
        let t0 = prof_now();
        let dirty = self.dirty_closure(wb, &seeds);
        let t1 = prof_now();
        let n = dirty.len();
        self.run(wb, dirty, Scope::All, now);
        let (mut arrays, mut circles) = (arrays_of(wb), circles_of(wb));
        if arrays != arrays_before || circles != circles_before {
            arrays.extend(arrays_before);
            circles.extend(circles_before);
            if self.arrays_lead_to(wb, &arrays, &circles) {
                self.arrays_afresh(wb, seeds, now);
                return;
            }
        }
        if std::env::var_os("KITION_SHEET_PROFILE").is_some() {
            eprintln!("recalc: {} seeds, closure {} cells {:.1} ms, run {:.1} ms", seeds.len(), n, t1 - t0, prof_now() - t1);
        }
    }

    /// Whether an array has a part in one of these circular references. Which arrays are in a circle depends on
    /// the others, so what there is must then not depend on which of them happened to be on the sheets before.
    fn arrays_lead_to(&self, wb: &Workbook, arrays: &[Key], circles: &[Key]) -> bool {
        if arrays.is_empty() || circles.is_empty() || wb.calc.iterative {
            return false;
        }
        let circles: HashSet<&Key> = circles.iter().collect();
        self.dirty_closure(wb, arrays).iter().any(|k| circles.contains(k))
    }

    /// Recalculates what depends on `seeds`, on an array or on a circular reference as a calculation of
    /// the whole workbook does: with no array on the sheets and no circle known.
    fn arrays_afresh(&mut self, wb: &mut Workbook, mut seeds: Vec<Key>, now: f64) {
        seeds.extend(circles_of(wb));
        seeds.extend(arrays_of(wb));
        seeds.extend(self.graph.nodes.keys().filter(|(s, c)| wb.sheet(*s).is_some_and(|sh| sh.value(*c) == Value::Error(CellError::Spill))));
        // A formula that the arrays only reach on the way belongs to those to start with.
        for _ in 0..4 {
            let all = self.dirty_closure(wb, &seeds);
            take_arrays_off(wb);
            let more = self.run(wb, all.clone(), Scope::Closed, now);
            if more.is_empty() {
                return;
            }
            seeds = all;
            seeds.extend(more);
        }
        take_arrays_off(wb);
        self.run(wb, self.graph.nodes.keys().copied().collect(), Scope::All, now);
    }

    /// Evaluates the formulas of `cells` and no others, also not those that read an array they spill
    /// (manual calculation).
    pub(crate) fn calculate_alone(&mut self, wb: &mut Workbook, mut cells: Vec<Key>) {
        cells.retain(|k| self.graph.nodes.contains_key(k));
        let now = self.begin(wb);
        self.run(wb, cells, Scope::Alone, now);
    }

    /// The formulas of `seeds`, those that read them or the cells their arrays spill over, and so on.
    fn dirty_closure(&self, wb: &Workbook, seeds: &[Key]) -> Vec<Key> {
        let mut seen: HashSet<Key> = HashSet::default();
        let mut queue: VecDeque<Key> = VecDeque::new();
        let mut deps = Vec::new();
        for k in seeds {
            if self.graph.nodes.contains_key(k) {
                deps.push(*k);
            }
            self.graph.dependents(k.0, k.1, &mut deps);
        }
        deps.extend(self.graph.dynamic.iter().copied());
        loop {
            queue.extend(deps.drain(..).filter(|d| seen.insert(*d)));
            let Some(k) = queue.pop_front() else { break };
            self.graph.dependents(k.0, k.1, &mut deps);
            if let Some(r) = wb.sheet(k.0).and_then(|s| s.spill_ranges.get(&k.1)) {
                self.graph.dependents_of_range(k.0, *r, &mut deps);
            }
        }
        seen.into_iter().collect()
    }

    /// The formulas that are #SPILL! above and to the left of a cell of `emptied`: their arrays may
    /// have room now, at any distance.
    fn blocked_before(&self, wb: &Workbook, emptied: &HashMap<usize, CellRef>, out: &mut Vec<Key>) {
        if emptied.is_empty() {
            return;
        }
        let near = |(s, c): &Key| emptied.get(s).is_some_and(|end| c.row <= end.row && c.col <= end.col);
        let blocked = |(s, c): &Key| wb.sheet(*s).is_some_and(|sh| sh.value(*c) == Value::Error(CellError::Spill));
        out.extend(self.graph.nodes.keys().filter(|k| near(k) && blocked(k)));
    }

    /// One evaluation of the formulas in `exprs` (in `dirty`'s order): their values, the arrays
    /// they spill, and the cells found in circular references.
    fn pass(&self, wb: &Workbook, exprs: &HashMap<Key, std::sync::Arc<Expr>>, dirty: &[Key], found: &Found, (now, iterate): (f64, bool)) -> Passed {
        let mut host = PassHost::new(wb, exprs, now);
        host.graph = Some(&self.graph);
        host.seed = self.rng;
        host.iterate = iterate;
        host.pending = exprs.keys().copied().collect();
        host.found = Some(found);
        for (i, sheet) in wb.sheets.iter().enumerate() {
            for (at, r) in sheet.spill_ranges.iter().filter(|(at, _)| exprs.contains_key(&(i, **at))) {
                host.laid.insert((i, *at), *r);
            }
        }
        for k in dirty {
            host.settle(*k);
        }
        Passed { results: host.results, spills: host.spills, circles: host.circles, volatile: host.volatile }
    }

    /// Evaluates the dirty set and writes results (and spills) back, then what reads the cells that
    /// spilled, as far as the scope goes.
    fn run(&mut self, wb: &mut Workbook, mut dirty: Vec<Key>, scope: Scope, now: f64) -> Vec<Key> {
        let asked: Option<HashSet<Key>> = (!matches!(scope, Scope::All)).then(|| dirty.iter().copied().collect());
        // Arrays that read one another's cells come and go. The second time they do, each reads those of
        // the others as the round before left them, until nothing changes: it may be that none is then
        // over a cell that another one reads. Those that still are, or go on changing, are a circle.
        let mut left: HashSet<Key> = HashSet::default();
        let mut found = Found::default();
        let (mut tried, mut turns): (HashSet<Key>, usize) = Default::default();
        let mut circular: HashSet<Key> = HashSet::default();
        // How often an array gave way to another one.
        let mut lost: HashMap<(Key, Key), usize> = HashMap::default();
        // An array is known to those that read its cells once it is laid out, so each round goes one
        // array further. The end is for arrays that change one another without end.
        for _round in 0..200 {
            dirty.retain(|k| !circular.contains(k));
            turns += usize::from(!found.loose.is_empty());
            if dirty.is_empty() || turns > 24 {
                turns = 0;
                let loose: Vec<Key> = found.loose.drain().filter(|k| !circular.contains(k)).collect();
                tried.extend(&loose);
                dirty.extend(loose);
                dirty.sort_unstable();
                dirty.dedup();
            }
            if dirty.is_empty() {
                break;
            }
            // Row-major order is a good topological guess; on-demand evaluation fixes the rest.
            dirty.sort_by_key(|(s, c)| (*s, c.row, c.col));
            let mut exprs: HashMap<Key, std::sync::Arc<Expr>> = HashMap::with_capacity_and_hasher(dirty.len(), Default::default());
            for k in &dirty {
                if let Some(e) = wb.sheet(k.0).and_then(|s| s.cell(k.1)).and_then(|c| c.formula.as_ref()).and_then(|f| f.expr_arc()) {
                    exprs.insert(*k, e);
                }
            }
            let tp = prof_now();
            let iterative = wb.calc.iterative;
            let Passed { mut results, mut spills, circles: cycles, volatile } = self.pass(wb, &exprs, &dirty, &found, (now, iterative));
            self.graph.dynamic.extend(volatile.into_iter().filter(|k| self.graph.nodes.contains_key(k)));
            // Iterative calculation (File › Options › Formulas, `calcPr iterate`): a circular
            // reference is evaluated again from the values of the previous round, up to the
            // maximum number of iterations or until no value moves by more than the maximum change.
            if iterative && !cycles.is_empty() {
                let max_change = wb.calc.max_change.abs();
                for _ in 1..wb.calc.max_iterations.clamp(1, 32767) {
                    let mut delta = 0.0f64;
                    for (k, v) in &results {
                        let Some(cell) = wb.sheet_mut(k.0).and_then(|s| s.cells.get_mut(k.1)) else { continue };
                        delta = match (&cell.value, v) {
                            (Value::Number(a), Value::Number(b)) => delta.max((a - b).abs()),
                            (Value::Empty, Value::Number(b)) => delta.max(b.abs()),
                            (a, b) if a == b => delta,
                            _ => f64::INFINITY,
                        };
                        cell.value = v.clone();
                    }
                    if delta <= max_change {
                        break;
                    }
                    Passed { results, spills, .. } = self.pass(wb, &exprs, &dirty, &found, (now, true));
                }
            }
            if std::env::var_os("KITION_SHEET_PROFILE").is_some() {
                eprintln!("  eval {} formulas {:.1} ms", results.len(), prof_now() - tp);
            }
            let tw = prof_now();
            self.last_recalc_cells = results.len();
            let in_circles: HashSet<Key> = cycles.iter().filter(|_| !iterative).flat_map(|circle| &circle.all).copied().collect();
            if iterative {
                self.circular = cycles.iter().flat_map(|circle| &circle.all).copied().collect();
            }
            // Write back. A circular reference shows 0, its cells remembered for the warning and for
            // diagnostics.
            for (k, v) in results {
                let Some(sheet) = wb.sheet_mut(k.0) else { continue };
                if in_circles.contains(&k) {
                    sheet.circular.insert(k.1);
                } else {
                    sheet.circular.remove(&k.1);
                }
                if let Some(cell) = sheet.cells.get_mut(k.1)
                    && cell.value != v
                {
                    cell.value = v;
                }
            }
            let (mut again, gone) = self.lay_out(wb, &dirty, &spills, &mut found, &mut lost);
            for circle in cycles.iter().filter(|_| !iterative) {
                // Whichever array it was that left.
                if circle.all.iter().any(|k| tried.contains(k)) {
                    circular.extend(circle.tightest());
                    // The others are worked out with the zeros of these.
                    again.extend(circle.all.iter().filter(|k| !circular.contains(k)));
                } else if circle.all.iter().any(|k| gone.contains(k) && left.contains(k)) {
                    found.loose.extend(&circle.all);
                }
            }
            left.extend(gone.into_iter().filter(|k| in_circles.contains(k)));
            if std::env::var_os("KITION_SHEET_PROFILE").is_some() {
                eprintln!("  write-back {:.1} ms", prof_now() - tw);
            }
            again.sort_by_key(|(s, c)| (*s, c.row, c.col));
            again.dedup();
            dirty = if again.is_empty() { Vec::new() } else { self.dirty_closure(wb, &again) };
            if let Some(asked) = &asked {
                let more: Vec<Key> = dirty.iter().filter(|k| !asked.contains(k)).copied().collect();
                if matches!(scope, Scope::Closed) && !more.is_empty() {
                    return more;
                }
                dirty.retain(|k| asked.contains(k));
            }
        }
        if !wb.calc.iterative {
            self.circular = circles_of(wb);
        }
        Vec::new()
    }

    /// Lays out the arrays of the formulas in `dirty` (in order), and answers the formulas to evaluate
    /// again: those that read a cell an array is over now or no more, and those whose arrays gave way
    /// or have room now. And the formulas whose arrays went.
    fn lay_out(
        &self,
        wb: &mut Workbook,
        dirty: &[Key],
        spills: &HashMap<Key, std::sync::Arc<Array>>,
        found: &mut Found,
        lost: &mut HashMap<(Key, Key), usize>,
    ) -> (Vec<Key>, HashSet<Key>) {
        let mut again: Vec<Key> = Vec::new();
        let mut gone: HashSet<Key> = HashSet::default();
        let mut old: HashMap<Key, RangeRef> = HashMap::default();
        // What was in the cells of the arrays that others read before they are worked out again.
        let mut held: HashMap<Key, Vec<Value>> = HashMap::default();
        for k in dirty {
            if wb.sheet(k.0).is_some_and(|s| s.spill_ranges.contains_key(&k.1))
                && let Some(sheet) = wb.sheet_mut(k.0)
                && let Some(r) = sheet.spill_ranges.remove(&k.1)
            {
                let values: Vec<Value> = r.iter().filter_map(|c| sheet.spill.remove(&c)).collect();
                if found.loose.contains(k) {
                    held.insert(*k, values);
                }
                old.insert(*k, r);
            }
        }
        let mut freed: HashMap<usize, CellRef> = HashMap::default();
        let mut changed: Vec<(usize, RangeRef)> = Vec::new();
        let mut shorter: Vec<(usize, RangeRef)> = Vec::new();
        for k in dirty {
            let before = old.remove(k);
            let Some(arr) = spills.get(k) else {
                if let Some(r) = before {
                    further(&mut freed, k.0, r.end);
                    changed.push((k.0, r));
                    gone.insert(*k);
                }
                continue;
            };
            let Some(sheet) = wb.sheet(k.0) else { continue };
            let (range, fits) = laid_out(k.1, arr);
            let mut blocked = !fits || obstructed(sheet, k.1, range);
            let mut others: Vec<(CellRef, RangeRef)> = Vec::new();
            if !blocked && is_over(&sheet.spill, range) {
                others = sheet.spill_ranges.iter().filter(|(_, r)| r.intersects(&range)).map(|(o, r)| (*o, *r)).collect();
                for (o, r) in &others {
                    let o = (k.0, *o);
                    let (winner, loser, r) = if found.goes_first(o, *k) { (o, *k, range) } else { (*k, o, *r) };
                    let times = lost.entry((loser, winner)).or_default();
                    *times += 1;
                    // An array that takes the place of one it depends on takes away its own ground.
                    if *times > 1 && !found.first.contains(&(winner, loser)) && self.leads_to(wb, (loser, r), winner) {
                        found.first.insert((loser, winner));
                    }
                }
            }
            let Some(sheet) = wb.sheet_mut(k.0) else { continue };
            if !others.is_empty() {
                blocked = others.iter().any(|(o, _)| found.goes_first((k.0, *o), *k));
                for (o, r) in others.into_iter().filter(|_| !blocked) {
                    sheet.spill_ranges.remove(&o);
                    for c in r.iter() {
                        sheet.spill.remove(&c);
                    }
                    again.push((k.0, o));
                    further(&mut freed, k.0, r.end);
                    changed.push((k.0, r));
                }
            }
            if blocked {
                if let Some(cell) = sheet.cells.get_mut(k.1) {
                    cell.value = Value::Error(CellError::Spill);
                }
                // Those evaluated in this pass read the array.
                changed.push((k.0, range));
                if let Some(r) = before {
                    further(&mut freed, k.0, r.end);
                    changed.push((k.0, r));
                }
                continue;
            }
            for (i, c) in range.iter().enumerate().skip(1) {
                sheet.spill.insert(c, arr.data.get(i).cloned().unwrap_or_default());
            }
            sheet.spill_ranges.insert(k.1, range);
            // What reads the cells it was over has read it as it is now, or as it was.
            let same = |held: &Vec<Value>| before == Some(range) && held.iter().eq(arr.data.iter().skip(1));
            if !before.is_some_and(|r| r.contains(range.end)) || held.get(k).is_some_and(|held| !same(held)) {
                changed.push((k.0, range));
                changed.extend(before.filter(|_| held.contains_key(k)).map(|r| (k.0, r)));
            }
            if let Some(r) = before.filter(|r| !range.contains(r.end)) {
                further(&mut freed, k.0, r.end);
                shorter.push((k.0, r));
            }
        }
        for (sheet, r) in &changed {
            self.graph.dependents_of_range(*sheet, *r, &mut again);
        }
        // A long reference was read as far as the array went, which is less now.
        let mut far = Vec::new();
        for (sheet, r) in &shorter {
            self.graph.dependents_of_range(*sheet, *r, &mut far);
        }
        again.extend(far.into_iter().filter(|k| self.graph.nodes.get(k).is_some_and(|node| node.areas.iter().any(|a| is_long(&a.range)))));
        // Formulas with references only known while evaluating (INDIRECT, OFFSET) may have read it.
        if !changed.is_empty() || !shorter.is_empty() {
            again.extend(self.graph.dynamic.iter().copied());
        }
        self.blocked_before(wb, &freed, &mut again);
        (again, gone)
    }
}

impl Calc {
    /// Whether a formula reads another one, or its array in these cells, directly or through others.
    fn leads_to(&self, wb: &Workbook, (from, over): (Key, RangeRef), to: Key) -> bool {
        let mut seen: HashSet<Key> = HashSet::default();
        let mut next = Vec::new();
        self.graph.dependents_of_range(from.0, over, &mut next);
        while let Some(k) = next.pop() {
            if k == to {
                return true;
            }
            if seen.insert(k) {
                let over = wb.sheet(k.0).and_then(|s| s.spill_ranges.get(&k.1)).copied().unwrap_or(RangeRef::cell(k.1));
                self.graph.dependents_of_range(k.0, over, &mut next);
            }
        }
        false
    }
}

/// Whether what a formula shows is from GROUPBY or PIVOTBY.
fn gives_groups(e: &Expr) -> bool {
    match e {
        Expr::Paren(e) => gives_groups(e),
        Expr::Call(name, args) => match name.as_str() {
            "GROUPBY" | "PIVOTBY" => true,
            "LET" => args.last().is_some_and(gives_groups),
            _ => false,
        },
        _ => false,
    }
}

/// Keeps the last row and the last column of the cells given for each sheet.
fn further(ends: &mut HashMap<usize, CellRef>, sheet: usize, c: CellRef) {
    let end = ends.entry(sheet).or_insert(c);
    *end = CellRef::new(end.row.max(c.row), end.col.max(c.col));
}

/// Evaluates a formula in the context of a cell without storing it (conditional formats, data
/// validation, Evaluate Formula, Name Manager previews, the CLI `eval`).
pub fn evaluate(wb: &Workbook, sheet: usize, at: CellRef, formula: &str) -> Value {
    let body = formula.strip_prefix('=').unwrap_or(formula);
    let Ok(expr) = kition_sheet_formula::parse(body) else { return Value::Error(CellError::Name) };
    evaluate_expr(wb, sheet, at, &expr)
}

pub fn evaluate_expr(wb: &Workbook, sheet: usize, at: CellRef, expr: &Expr) -> Value {
    evaluated(wb, sheet, at, |ev| {
        let (areas, dynamic) = precedents(wb, sheet, at, expr);
        ev.long = Long::of(&areas, dynamic, expr);
        ev.value(expr)
    })
}

/// The blocks of cells a formula gives (`OFFSET(A1,0,0,COUNTA(A:A),5)`, `(A1:B9,Extra)`). One of
/// several that gives no cells, such as an error, is left out.
pub fn evaluate_areas(wb: &Workbook, sheet: usize, at: CellRef, formula: &str) -> Vec<Area> {
    let mut all = Vec::new();
    let Ok(expr) = kition_sheet_formula::parse(formula) else { return all };
    let mut rest: Vec<&Expr> = vec![&expr];
    while let Some(next) = rest.pop() {
        match next {
            Expr::Paren(inner) => rest.push(inner),
            Expr::Binary(BinOp::Union, first, second) => rest.extend([second.as_ref(), first.as_ref()]),
            one => {
                if let Ev::R(areas) = evaluated(wb, sheet, at, |ev| ev.eval(one)) {
                    all.extend(areas);
                }
            }
        }
    }
    all
}

/// The cells a formula reads through what [`precedents`] leaves to each calculation: names, references to tables,
/// INDIRECT, OFFSET and the cells an array fills (`D1#`), as the workbook has them now. A name, also one called as a
/// function (a LAMBDA), is followed to the cells its own formula reads.
pub fn looked_up(wb: &Workbook, sheet: usize, at: CellRef, expr: &Expr) -> Vec<Area> {
    let mut out = Vec::new();
    // Each definition once: names may name each other in a circle.
    let mut followed: Vec<*const DefinedName> = Vec::new();
    let mut rest: Vec<(usize, std::borrow::Cow<'_, Expr>)> = vec![(sheet, std::borrow::Cow::Borrowed(expr))];
    while let Some((sheet, expr)) = rest.pop() {
        expr.walk(&mut |part| {
            let found = match part {
                Expr::Name(name) => definition(wb, sheet, name),
                Expr::Call(name, _) if gives_name(name) => definition(wb, sheet, name),
                _ => None,
            };
            if let Some(found) = found {
                if !followed.iter().any(|one| std::ptr::eq(*one, found)) {
                    followed.push(found);
                    let scope = found.scope.unwrap_or(sheet);
                    if let Ok(formula) = kition_sheet_formula::parse(&found.formula) {
                        out.extend(precedents(wb, scope, at, &formula).0);
                        rest.push((scope, std::borrow::Cow::Owned(formula)));
                    }
                }
            } else if (matches!(part, Expr::Name(_) | Expr::Struct(_) | Expr::Unary(UnOp::Spill, _))
                || matches!(part, Expr::Call(name, _) if matches!(name.as_str(), "INDIRECT" | "OFFSET")))
                && let Ev::R(areas) = evaluated(wb, sheet, at, |ev| ev.eval(part))
            {
                out.extend(areas);
            }
        });
    }
    out
}

/// What the name `name` (`Rate`, `Data!Rate`) is defined as, as the formulas of the sheet `sheet` read it.
fn definition<'a>(wb: &'a Workbook, sheet: usize, name: &str) -> Option<&'a DefinedName> {
    match name.rsplit_once('!') {
        Some((on, name)) => wb.name(name, wb.sheet_index(&on.trim_matches('\'').replace("''", "'"))?),
        None => wb.name(name, sheet),
    }
}

fn evaluated<T>(wb: &Workbook, sheet: usize, at: CellRef, read: impl FnOnce(&mut Evaluator<'_>) -> T) -> T {
    let exprs = HashMap::default();
    let mut host = PassHost::new(wb, &exprs, now_serial(wb.date_system));
    read(&mut Evaluator::new(&mut host, sheet, at))
}

#[allow(clippy::disallowed_methods)] // the clock is read only off wasm
fn prof_now() -> f64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use kition_sheet_core::{CellRef, RangeRef, Value};
    use kition_sheet_model::{Cell, Formula, Workbook};

    use super::{Calc, Intervals, Key};

    /// xorshift64 for repeatable pseudo-random cases.
    fn rng(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    fn found(iv: &Intervals<u32>, a: u32, b: u32) -> Vec<u32> {
        let mut v = Vec::new();
        iv.query(a, b, &mut |t| v.push(*t));
        v.sort_unstable();
        v
    }

    #[test]
    fn intervals_match_a_linear_scan() {
        let mut iv: Intervals<u32> = Intervals::default();
        let mut model: Vec<(u32, u32, u32)> = Vec::new();
        let mut s = 0x9E37_79B9_7F4A_7C15;
        for step in 0..20_000u32 {
            let roll = rng(&mut s) % 10;
            if roll < 6 || model.is_empty() {
                let r0 = (rng(&mut s) % 500) as u32;
                let r1 = r0 + (rng(&mut s) % 40) as u32;
                if !model.contains(&(r0, r1, step)) {
                    iv.insert(r0, r1, step);
                    model.push((r0, r1, step));
                }
            } else {
                let i = (rng(&mut s) % model.len() as u64) as usize;
                let (r0, r1, t) = model.swap_remove(i);
                iv.remove(r0, r1, t);
                if roll == 9 {
                    // Removed and put back before the next merge.
                    iv.insert(r0, r1, t);
                    model.push((r0, r1, t));
                }
            }
            if rng(&mut s).is_multiple_of(50) {
                iv.settle();
            }
            if step.is_multiple_of(97) {
                let a = (rng(&mut s) % 560) as u32;
                let b = a + (rng(&mut s) % 30) as u32;
                let mut want: Vec<u32> = model.iter().filter(|(r0, r1, _)| *r0 <= b && *r1 >= a).map(|(_, _, t)| *t).collect();
                want.sort_unstable();
                assert_eq!(found(&iv, a, b), want, "rows {a}..={b} at step {step}");
            }
        }
        iv.settle();
        for row in 0..560 {
            let mut want: Vec<u32> = model.iter().filter(|(r0, r1, _)| *r0 <= row && row <= *r1).map(|(_, _, t)| *t).collect();
            want.sort_unstable();
            assert_eq!(found(&iv, row, row), want, "row {row}");
        }
        for (r0, r1, t) in std::mem::take(&mut model) {
            iv.remove(r0, r1, t);
        }
        iv.settle();
        assert!(iv.is_empty());
    }

    #[test]
    fn interval_queries_cost_log_n_plus_matches() {
        // 40k one-row ranges (like =SUM(E1:J1) down a column) and 1k ranges over everything:
        // a point query visits O(log n) tree nodes per match, not every range in the column.
        let n = 40_000u32;
        let mut iv: Intervals<u32> = Intervals::default();
        for r in 0..n {
            iv.insert(r, r, r);
        }
        for t in 0..1_000 {
            iv.insert(0, n, n + t);
        }
        iv.settle();
        let mut worst = 0;
        for row in (0..n).step_by(7) {
            let mut k = 0;
            let visited = iv.query(row, row, &mut |_| k += 1);
            assert_eq!(k, 1_001);
            worst = worst.max(visited);
        }
        // 1,001 matches in a tree of depth 16: well under 4 nodes per match plus the path.
        assert!(worst < 4 * 1_001 + 64, "visited {worst} nodes");
        let mut k = 0;
        let visited = iv.query(n + 1, n + 5, &mut |_| k += 1);
        assert_eq!(k, 0);
        assert!(visited < 64, "visited {visited} nodes for no match");
    }

    /// `rows` rows of six numbers (E:J) and `=SUM(E{r}:J{r})` in K.
    fn sum_rows(rows: u32) -> Workbook {
        let mut wb = Workbook::new();
        if let Some(sh) = wb.sheet_mut(0) {
            for r in 0..rows {
                for c in 4..10 {
                    sh.cells.set(CellRef::new(r, c), Cell::value(Value::Number(f64::from(r % 97 + c))));
                }
                sh.cells.set(CellRef::new(r, 10), Cell::formula(Formula::new(&format!("=SUM(E{0}:J{0})", r + 1))));
            }
        }
        wb
    }

    /// Opening (full recalc), changing every value of a column, and re-entering every formula.
    #[allow(clippy::disallowed_methods)] // a native-only timing test: the clock is read off wasm
    fn open_and_bulk_edit(rows: u32) -> Duration {
        let mut wb = sum_rows(rows);
        let mut calc = Calc::new();
        let t = Instant::now();
        calc.recalc_all(&mut wb);
        let values: Vec<Key> = (0..rows).map(|r| (0, CellRef::new(r, 4))).collect();
        if let Some(sh) = wb.sheet_mut(0) {
            for (_, c) in &values {
                sh.cells.set(*c, Cell::value(Value::Number(1.0)));
            }
        }
        calc.cells_changed(&mut wb, &values);
        let formulas: Vec<Key> = (0..rows).map(|r| (0, CellRef::new(r, 10))).collect();
        calc.cells_changed(&mut wb, &formulas);
        let elapsed = t.elapsed();
        let last = wb.sheet(0).map(|s| s.value(CellRef::new(rows - 1, 10)));
        let r = rows - 1;
        assert_eq!(last, Some(Value::Number(f64::from(1 + (5..10).map(|c| r % 97 + c).sum::<u32>()))));
        elapsed
    }

    #[test]
    fn range_formulas_recalc_and_bulk_edit_correctly() {
        // The values behind the timing test below, checked on every run.
        open_and_bulk_edit(500);
    }

    #[test]
    #[ignore = "timing-sensitive; run with --ignored in release"]
    #[allow(clippy::disallowed_methods)]
    fn recalc_with_range_formulas_scales_linearly() {
        // Each row's SUM reads a range in the same columns. Recalculating on open used to walk
        // every row per range read (the used range), and finding a cell's dependents scanned
        // every range in its column: 4x the rows took 16x the time. Linear is 4x; allow 8x.
        let best = |rows| (0..3).map(|_| open_and_bulk_edit(rows)).min().unwrap_or_default();
        let small = best(5_000);
        let large = best(20_000);
        assert!(large < small * 8 + Duration::from_millis(100), "5k rows {small:?}, 20k rows {large:?}");
    }

    #[test]
    fn range_dependents_after_edits() {
        // Formulas that read ranges, wide ranges and whole columns, found again after edits.
        let mut wb = Workbook::new();
        let mut calc = Calc::new();
        let set = |wb: &mut Workbook, calc: &mut Calc, at: &str, input: &str| {
            let c = CellRef::parse(at).unwrap();
            let cell = if input.starts_with('=') { Cell::formula(Formula::new(input)) } else { Cell::value(Value::Number(input.parse().unwrap())) };
            wb.sheet_mut(0).unwrap().cells.set(c, cell);
            calc.cells_changed(wb, &[(0, c)]);
        };
        let num = |wb: &Workbook, at: &str| {
            let v = wb.sheet(0).unwrap().value(CellRef::parse(at).unwrap());
            v.as_f64().unwrap_or_else(|| panic!("{at} = {v:?}"))
        };
        set(&mut wb, &mut calc, "A1", "1");
        set(&mut wb, &mut calc, "B2", "2");
        set(&mut wb, &mut calc, "CZ3", "3");
        set(&mut wb, &mut calc, "DA5", "=SUM(A1:B2)");
        set(&mut wb, &mut calc, "DA6", "=SUM(A1:CZ3)");
        set(&mut wb, &mut calc, "DA7", "=SUM(B:B)");
        set(&mut wb, &mut calc, "DA8", "=SUM(2:2)");
        assert_eq!((num(&wb, "DA5"), num(&wb, "DA6"), num(&wb, "DA7"), num(&wb, "DA8")), (3.0, 6.0, 2.0, 2.0));
        set(&mut wb, &mut calc, "B2", "20");
        assert_eq!((num(&wb, "DA5"), num(&wb, "DA6"), num(&wb, "DA7"), num(&wb, "DA8")), (21.0, 24.0, 20.0, 20.0));
        // Re-entering a formula with another range drops the old one.
        set(&mut wb, &mut calc, "DA5", "=SUM(A1:A2)");
        set(&mut wb, &mut calc, "B2", "5");
        assert_eq!(num(&wb, "DA5"), 1.0);
        let mut deps = Vec::new();
        calc.graph.dependents(0, CellRef::parse("B2").unwrap(), &mut deps);
        deps.sort_unstable();
        let at = |s: &str| (0, CellRef::parse(s).unwrap());
        assert_eq!(deps, vec![at("DA6"), at("DA7"), at("DA8")]);
        deps.clear();
        calc.graph.dependents_of_range(0, RangeRef::new(CellRef::parse("A1").unwrap(), CellRef::parse("A9").unwrap()), &mut deps);
        deps.sort_unstable();
        deps.dedup();
        assert_eq!(deps, vec![at("DA5"), at("DA6"), at("DA8")]);
        set(&mut wb, &mut calc, "CZ3", "30");
        assert_eq!(num(&wb, "DA6"), 36.0);
        // Ranges on another sheet.
        wb.sheets.push(std::sync::Arc::new(kition_sheet_model::Sheet::new("Data")));
        set(&mut wb, &mut calc, "DA9", "=SUM(Data!A1:A3)+SUM(Data!A:CZ)");
        assert_eq!(num(&wb, "DA9"), 0.0);
        wb.sheet_mut(1).unwrap().cells.set(CellRef::parse("A2").unwrap(), Cell::value(Value::Number(4.0)));
        calc.cells_changed(&mut wb, &[(1, CellRef::parse("A2").unwrap())]);
        assert_eq!(num(&wb, "DA9"), 8.0);
        deps.clear();
        calc.graph.dependents(1, CellRef::parse("A2").unwrap(), &mut deps);
        assert_eq!(deps, vec![at("DA9"), at("DA9")]);
    }
}
