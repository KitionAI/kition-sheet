//! Database functions (DSUM, DCOUNT, DGET…): aggregate one field of the records of a table
//! that satisfy a criteria table.
//!
//! The database and the criteria are arrays whose first row holds column labels. Each criteria
//! row is a set of conditions that must all hold (AND); a record matches when any criteria row
//! holds (OR). An empty criteria cell matches anything. Plain text conditions match values that
//! begin with the text, as in an advanced filter.

use std::borrow::Cow;

use kition_sheet_core::{Array, CellError, Further, Value, compare_text};

use crate::criteria::Criterion;
use crate::util::{A, R, as_array, has, num_val, repeat};
use crate::{Arg, Ctx, FnSpec};

/// Whether `name` is a function of a database, its field and its criteria.
pub fn is_database(name: &str) -> bool {
    matches!(name, "DAVERAGE" | "DCOUNT" | "DCOUNTA" | "DGET" | "DMAX" | "DMIN" | "DPRODUCT" | "DSTDEV" | "DSTDEVP" | "DSUM" | "DVAR" | "DVARP")
}

/// The column of `db` that carries the label of a criteria column.
pub fn column_labelled(db: &Array, label: &Value) -> Option<usize> {
    match label {
        Value::Text(t) => find_column(db, t),
        Value::Number(n) => find_column(db, &kition_sheet_core::number_to_text(*n)),
        _ => None,
    }
}

/// Column index of a label in the header row.
fn find_column(db: &Array, label: &str) -> Option<usize> {
    let label = label.trim();
    (0..db.cols).find(|&c| match db.get(0, c) {
        Some(Value::Text(t)) => compare_text(t.trim(), label).is_eq(),
        Some(Value::Number(n)) => kition_sheet_core::number_to_text(*n) == label,
        _ => false,
    })
}

/// Resolves the field argument: a label or a 1-based column number. `None` when omitted.
fn field_index(db: &Array, a: &[Arg]) -> R<Option<usize>> {
    if !has(a, 1) {
        return Ok(None);
    }
    let v = a.get(1).map(|x| x.value.scalar()).unwrap_or(Value::Empty);
    match v {
        Value::Number(n) => {
            let i = n.trunc();
            if i < 1.0 || i > db.cols as f64 {
                return Err(CellError::Value);
            }
            Ok(Some(i as usize - 1))
        }
        Value::Text(t) => find_column(db, &t).map(Some).ok_or(CellError::Value),
        // TRUE is the first column.
        Value::Bool(true) => Ok(Some(0)),
        _ => Err(CellError::Value),
    }
}

/// One criteria cell as a matcher. Plain text becomes a "begins with" pattern.
fn cell_criterion(v: &Value) -> Option<Criterion> {
    match v {
        Value::Empty => None,
        Value::Text(t) if t.is_empty() => None,
        Value::Text(t) => {
            let s: &str = t;
            let has_op = s.starts_with(['=', '<', '>']);
            let plain_text = !has_op
                && kition_sheet_core::parse::parse_number_text(s).is_none()
                && !s.eq_ignore_ascii_case("TRUE")
                && !s.eq_ignore_ascii_case("FALSE")
                && CellError::parse(s).is_none();
            if plain_text && !s.ends_with('*') { Some(Criterion::parse(&Value::from(format!("{s}*")))) } else { Some(Criterion::parse(v)) }
        }
        other => Some(Criterion::parse(other)),
    }
}

/// Rows (1-based within the database, excluding the header) of matching records.
fn matching_records(db: &Array, crit: &Array) -> Vec<usize> {
    // Per criteria row: its conditions, each of a database column or, under a label that is no
    // column, settled for every record.
    enum Condition {
        Of(usize, Criterion),
        Settled(bool),
    }
    let mut rows: Vec<Vec<Condition>> = Vec::new();
    for r in 1..crit.rows {
        let mut conds = Vec::new();
        for c in 0..crit.cols {
            let Some(cell) = crit.get(r, c) else { continue };
            let Some(cr) = cell_criterion(cell) else { continue };
            conds.push(match crit.get(0, c).and_then(|label| column_labelled(db, label)) {
                Some(col) => Condition::Of(col, cr),
                None => Condition::Settled(match cell {
                    Value::Bool(b) => *b,
                    Value::Number(n) => *n != 0.0,
                    _ => false,
                }),
            });
        }
        rows.push(conds);
    }
    (1..db.rows)
        .filter(|&r| {
            rows.iter().any(|conds| {
                conds.iter().all(|condition| match condition {
                    Condition::Of(c, cr) => cr.matches(db.get(r, *c).unwrap_or(&Value::Empty)),
                    Condition::Settled(holds) => *holds,
                })
            })
        })
        .collect()
}

struct Selection<'a> {
    db: Cow<'a, Array>,
    field: Option<usize>,
    records: Vec<usize>,
    /// How many of the records match that are further down than those the database holds, which are all alike.
    below: usize,
}

impl Selection<'_> {
    /// What the records further down have in a field.
    fn value_below(&self, field: usize) -> &Value {
        self.db.further.as_ref().and_then(|f| f.line.get(field)).unwrap_or(&Value::Empty)
    }

    /// How many records match; with a field, those of them where the field `passes`.
    fn count(&self, passes: impl Fn(&Value) -> bool) -> usize {
        let Some(f) = self.field else { return self.records.len() + self.below };
        let held = self.records.iter().filter(|r| self.db.get(**r, f).is_some_and(&passes)).count();
        held + if passes(self.value_below(f)) { self.below } else { 0 }
    }
}

fn select(a: &[Arg]) -> R<Selection<'_>> {
    let dbv = &a.first().ok_or(CellError::Value)?.value;
    let critv = &a.get(2).ok_or(CellError::Value)?.value;
    if let Value::Error(e) = dbv {
        return Err(*e);
    }
    if let Value::Error(e) = critv {
        return Err(*e);
    }
    let db = as_array(dbv);
    // Of rows that are alike one is enough to match as all of them do.
    let crit = as_array(critv);
    let crit = match crit.known_further() {
        Some(f) if !f.by_one => {
            Cow::Owned(Array { further: f.down.then(|| Box::new(Further { count: 1, ..f.clone() })), ..crit.as_ref().clone() }.to_its_end())
        }
        _ => crit,
    };
    // The criteria are labels with at least one row of conditions below them.
    if crit.rows < 2 {
        return Err(CellError::Value);
    }
    let field = field_index(&db, a)?;
    let records = matching_records(&db, &crit);
    // The rows below those the database holds, mostly of blank cells, are records too.
    let below = db.known_further().filter(|f| f.down).map_or(0, |f| {
        let one = Array { rows: 2, cols: db.cols, data: db.data.iter().take(db.cols).chain(&f.line).cloned().collect(), further: None };
        if matching_records(&one, &crit).is_empty() { 0 } else { f.count }
    });
    Ok(Selection { db, field, records, below })
}

/// Numbers of the field among matching records (field required).
fn field_numbers(a: &[Arg]) -> R<Vec<f64>> {
    let s = select(a)?;
    let f = s.field.ok_or(CellError::Value)?;
    let mut numbers: Vec<f64> = s.records.iter().filter_map(|&r| s.db.get(r, f).and_then(Value::as_f64)).collect();
    if let Value::Number(n) = s.value_below(f) {
        repeat(&mut numbers, &[(*n, s.below)])?;
    }
    Ok(numbers)
}

fn dsum(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    num_val(kition_sheet_core::sum_numbers(&field_numbers(a)?))
}

fn daverage(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let v = field_numbers(a)?;
    if v.is_empty() {
        return Err(CellError::Div0);
    }
    num_val(v.iter().sum::<f64>() / v.len() as f64)
}

fn dcount(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    num_val(select(a)?.count(Value::is_number) as f64)
}

fn dcounta(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    num_val(select(a)?.count(|v| !v.is_empty()) as f64)
}

fn dget(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let s = select(a)?;
    let f = s.field.ok_or(CellError::Value)?;
    match s.records.as_slice() {
        [] if s.below == 1 => Ok(s.value_below(f).clone()),
        _ if s.below > 0 => Err(CellError::Num),
        [] => Err(CellError::Value),
        [r] => Ok(s.db.get(*r, f).cloned().unwrap_or(Value::Empty)),
        _ => Err(CellError::Num),
    }
}

fn dmax(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let v = field_numbers(a)?;
    num_val(v.iter().copied().reduce(f64::max).unwrap_or(0.0))
}

fn dmin(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let v = field_numbers(a)?;
    num_val(v.iter().copied().reduce(f64::min).unwrap_or(0.0))
}

fn dproduct(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    let v = field_numbers(a)?;
    if v.is_empty() {
        return num_val(0.0);
    }
    num_val(v.iter().product())
}

fn variance(v: &[f64], sample: bool) -> R<f64> {
    let n = v.len() as f64;
    let min = if sample { 2.0 } else { 1.0 };
    if n < min {
        return Err(CellError::Div0);
    }
    let mean = v.iter().sum::<f64>() / n;
    let ss: f64 = v.iter().map(|x| (x - mean) * (x - mean)).sum();
    Ok(ss / if sample { n - 1.0 } else { n })
}

fn dvar(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    num_val(variance(&field_numbers(a)?, true)?)
}

fn dvarp(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    num_val(variance(&field_numbers(a)?, false)?)
}

fn dstdev(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    num_val(variance(&field_numbers(a)?, true)?.sqrt())
}

fn dstdevp(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
    num_val(variance(&field_numbers(a)?, false)?.sqrt())
}

pub(crate) fn specs() -> Vec<FnSpec> {
    vec![
        f!("DSUM", 3, 3, Database, A, "DSUM(database, field, criteria)", "Adds the numbers in a field of the records that meet the criteria.", dsum),
        f!(
            "DAVERAGE",
            3,
            3,
            Database,
            A,
            "DAVERAGE(database, field, criteria)",
            "Averages the numbers in a field of the records that meet the criteria.",
            daverage
        ),
        f!(
            "DCOUNT",
            3,
            3,
            Database,
            A,
            "DCOUNT(database, [field], criteria)",
            "Counts numeric cells in a field of the matching records (or the matching records).",
            dcount
        ),
        f!(
            "DCOUNTA",
            3,
            3,
            Database,
            A,
            "DCOUNTA(database, [field], criteria)",
            "Counts non-blank cells in a field of the matching records (or the matching records).",
            dcounta
        ),
        f!(
            "DGET",
            3,
            3,
            Database,
            A,
            "DGET(database, field, criteria)",
            "Returns the field value of the single record that meets the criteria.",
            dget
        ),
        f!("DMAX", 3, 3, Database, A, "DMAX(database, field, criteria)", "Largest number in a field of the matching records.", dmax),
        f!("DMIN", 3, 3, Database, A, "DMIN(database, field, criteria)", "Smallest number in a field of the matching records.", dmin),
        f!(
            "DPRODUCT",
            3,
            3,
            Database,
            A,
            "DPRODUCT(database, field, criteria)",
            "Multiplies the numbers in a field of the matching records.",
            dproduct
        ),
        f!(
            "DSTDEV",
            3,
            3,
            Database,
            A,
            "DSTDEV(database, field, criteria)",
            "Sample standard deviation of a field over the matching records.",
            dstdev
        ),
        f!(
            "DSTDEVP",
            3,
            3,
            Database,
            A,
            "DSTDEVP(database, field, criteria)",
            "Population standard deviation of a field over the matching records.",
            dstdevp
        ),
        f!("DVAR", 3, 3, Database, A, "DVAR(database, field, criteria)", "Sample variance of a field over the matching records.", dvar),
        f!("DVARP", 3, 3, Database, A, "DVARP(database, field, criteria)", "Population variance of a field over the matching records.", dvarp),
    ]
}

#[cfg(test)]
mod tests {
    use crate::util::testutil::*;
    use kition_sheet_core::{CellError, Value};

    /// The classic orchard table.
    fn db() -> Value {
        arr(vec![
            vec![tv("Tree"), tv("Height"), tv("Age"), tv("Yield"), tv("Profit")],
            vec![tv("Apple"), nv(18.0), nv(20.0), nv(14.0), nv(105.0)],
            vec![tv("Pear"), nv(12.0), nv(12.0), nv(10.0), nv(96.0)],
            vec![tv("Cherry"), nv(13.0), nv(14.0), nv(9.0), nv(105.0)],
            vec![tv("Apple"), nv(14.0), nv(15.0), nv(10.0), nv(75.0)],
            vec![tv("Pear"), nv(9.0), nv(8.0), nv(8.0), nv(76.8)],
            vec![tv("Apple"), nv(8.0), nv(9.0), nv(6.0), nv(45.0)],
        ])
    }

    /// Apple with height > 10, OR any pear.
    fn crit() -> Value {
        arr(vec![
            vec![tv("Tree"), tv("Height"), tv("Age"), tv("Yield"), tv("Profit"), tv("Height")],
            vec![tv("=Apple"), tv(">10"), Value::Empty, Value::Empty, Value::Empty, tv("<16")],
            vec![tv("=Pear"), Value::Empty, Value::Empty, Value::Empty, Value::Empty, Value::Empty],
        ])
    }

    fn d(f: &str, field: crate::Arg) -> Value {
        ev(f, vec![rf(db()), field, rf(crit())])
    }

    #[test]
    fn orchard() {
        close(d("DCOUNT", t("Age")), 3.0);
        close(d("DCOUNTA", t("Profit")), 3.0);
        close(d("DMAX", t("Profit")), 96.0);
        close(d("DMIN", t("Profit")), 75.0);
        close(d("DSUM", t("Profit")), 247.8);
        close(d("DSUM", n(5.0)), 247.8);
        close(d("DPRODUCT", t("Yield")), 800.0);
        close(d("DAVERAGE", t("Yield")), 28.0 / 3.0);
        close_tol(d("DSTDEV", t("Yield")), 1.154700538, 1e-9);
        close_tol(d("DSTDEVP", t("Yield")), 0.942809042, 1e-9);
        close_tol(d("DVAR", t("Yield")), 1.333333333, 1e-9);
        close_tol(d("DVARP", t("Yield")), 0.888888889, 1e-9);
        close(d("DCOUNT", empty()), 3.0);
        is_err(d("DSUM", t("Nope")), CellError::Value);
        is_err(d("DSUM", n(9.0)), CellError::Value);
    }

    #[test]
    fn simple_criteria() {
        let c = |cells: Vec<Value>| arr(vec![vec![tv("Tree"), tv("Height")], cells]);
        close(ev("DSUM", vec![rf(db()), t("Profit"), rf(c(vec![tv("Apple"), Value::Empty]))]), 225.0);
        // Plain text matches values that begin with it.
        close(ev("DCOUNT", vec![rf(db()), t("Age"), rf(c(vec![tv("P"), Value::Empty]))]), 2.0);
        close(ev("DCOUNT", vec![rf(db()), t("Age"), rf(c(vec![tv("=P"), Value::Empty]))]), 0.0);
        close(ev("DSUM", vec![rf(db()), t("Yield"), rf(c(vec![Value::Empty, tv(">=13")]))]), 33.0);
        close(ev("DSUM", vec![rf(db()), t("Yield"), rf(c(vec![Value::Empty, nv(18.0)]))]), 14.0);
        close(ev("DSUM", vec![rf(db()), t("Yield"), rf(c(vec![Value::Empty, Value::Empty]))]), 57.0);
        close(ev("DSUM", vec![rf(db()), t("Yield"), rf(c(vec![tv("*e*"), tv("<10")]))]), 14.0);
        // Criteria need a row of conditions below their labels; a blank one matches every record.
        is_err(ev("DCOUNTA", vec![rf(db()), t("tree"), rf(arr(vec![vec![tv("Tree")]]))]), CellError::Value);
        close(ev("DCOUNTA", vec![rf(db()), t("tree"), rf(arr(vec![vec![tv("Tree")], vec![Value::Empty]]))]), 6.0);
        // Unknown criteria label never matches.
        close(ev("DCOUNT", vec![rf(db()), t("Age"), rf(arr(vec![vec![tv("Color")], vec![tv("red")]]))]), 0.0);
    }

    #[test]
    fn dget_and_empty() {
        let c = |tree: &str| arr(vec![vec![tv("Tree")], vec![tv(tree)]]);
        close(ev("DGET", vec![rf(db()), t("Yield"), rf(c("=Cherry"))]), 9.0);
        is_err(ev("DGET", vec![rf(db()), t("Yield"), rf(c("=Apple"))]), CellError::Num);
        is_err(ev("DGET", vec![rf(db()), t("Yield"), rf(c("=Plum"))]), CellError::Value);
        is_err(ev("DAVERAGE", vec![rf(db()), t("Yield"), rf(c("=Plum"))]), CellError::Div0);
        close(ev("DMAX", vec![rf(db()), t("Yield"), rf(c("=Plum"))]), 0.0);
        close(ev("DPRODUCT", vec![rf(db()), t("Yield"), rf(c("=Plum"))]), 0.0);
        is_err(ev("DSTDEV", vec![rf(db()), t("Yield"), rf(c("=Cherry"))]), CellError::Div0);
        close(ev("DSTDEVP", vec![rf(db()), t("Yield"), rf(c("=Cherry"))]), 0.0);
        is_err(ev("DSUM", vec![e(CellError::Ref), t("Yield"), rf(c("=Cherry"))]), CellError::Ref);
        close(ev("DCOUNTA", vec![rf(db()), empty(), rf(c("=Pear"))]), 2.0);
    }
}
