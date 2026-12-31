//! Export-time implicit-intersection analysis, without evaluating the workbook.
//!
//! A range is harmless in SUM, but not in SQRT or arithmetic. Keep the result's shape separate
//! from affected operations inside it: SUM(range * range) returns a scalar yet needs array
//! evaluation. Legacy array-aware contexts such as SUMPRODUCT already preserve those operations.

use kition_sheet_core::CellRef;
use kition_sheet_formula::given::{self, Kind};
use kition_sheet_formula::{BinOp, Expr, SheetSel, StructItem, UnOp};
use kition_sheet_model::Workbook;

use crate::plain::{DEEPEST, MOST_PARTS, Takes, chain, of_each_cell, takes};

#[derive(Clone, Copy, Default)]
struct Shape {
    array: bool,
    affected: bool,
}

impl Shape {
    fn array() -> Self {
        Self { array: true, affected: false }
    }
}

/// Whether what `e` gives may be an array, and whether an ordinary formula would give another result.
pub(crate) fn scan(wb: &Workbook, sheet: usize, at: CellRef, e: &Expr) -> (bool, bool) {
    let mut scan = Scan { wb, at, remaining: MOST_PARTS, locals: Vec::new() };
    let shape = scan.expr(e, sheet, false, 0);
    (shape.array, shape.affected)
}

/// Whether a formula is written with the mark of a dynamic array.
#[cfg(test)]
pub(crate) fn needs_array(wb: &Workbook, sheet: usize, at: CellRef, formula: &kition_sheet_model::Formula) -> bool {
    formula.expr_arc().is_some() && crate::plain::write(wb, sheet, at, formula).is_none()
}

/// Whether a reference to a table may be of more than one cell.
pub(crate) fn struct_array(wb: &Workbook, sheet: usize, at: CellRef, e: &Expr) -> bool {
    scan(wb, sheet, at, e).0
}

struct Scan<'a> {
    wb: &'a Workbook,
    at: CellRef,
    remaining: usize,
    /// The names the formula gives, each with the shape and the kind of its value.
    locals: Vec<(String, Shape, Kind)>,
}

impl Scan<'_> {
    /// The shape of what the formula gives `name` to.
    fn local(&self, name: &str) -> Option<Shape> {
        self.locals.iter().rev().find(|(key, ..)| key.eq_ignore_ascii_case(name)).map(|(_, shape, _)| *shape)
    }

    /// The kind of what the formula gives `name` to.
    fn local_kind(&self, name: &str) -> Option<Kind> {
        self.locals.iter().rev().find(|(key, ..)| key.eq_ignore_ascii_case(name)).map(|(.., kind)| kind.clone())
    }

    /// The shape of what knows none of the names the formula gives: a name of the workbook, and the text
    /// of a reference.
    fn outside(&mut self, e: &Expr, sheet: usize, array_context: bool, depth: usize) -> Shape {
        let own = std::mem::take(&mut self.locals);
        let shape = self.expr(e, sheet, array_context, depth);
        self.locals = own;
        shape
    }

    fn expr(&mut self, e: &Expr, sheet: usize, array_context: bool, depth: usize) -> Shape {
        // Names can be cyclic, and a short chain of repeated names can expand exponentially.
        // Preserve array evaluation when analysis cannot safely finish.
        if depth >= DEEPEST || self.remaining == 0 {
            return Shape { array: true, affected: true };
        }
        self.remaining -= 1;
        match e {
            Expr::Ref(r) => Shape { array: !r.range().is_single() || matches!(r.sheet, SheetSel::Span(_, _)), affected: false },
            Expr::Array(rows) => Shape { array: rows.len() > 1 || rows.first().is_some_and(|r| r.len() > 1), affected: false },
            Expr::Name(n) => {
                if let Some(shape) = self.local(n) {
                    return shape;
                }
                let (scope, bare) = match n.rsplit_once('!') {
                    Some((s, name)) => (self.wb.sheet_index(&s.trim_matches('\'').replace("''", "'")).unwrap_or(sheet), name),
                    None => (sheet, n.as_str()),
                };
                if let Some(def) = self.wb.name(bare, scope) {
                    return match kition_sheet_formula::parse(def.formula.trim_start_matches('=')) {
                        Ok(expr) => self.outside(&expr, def.scope.unwrap_or(scope), array_context, depth + 1),
                        Err(_) => Shape::array(),
                    };
                }
                Shape { array: self.wb.table(bare).is_some(), affected: false }
            }
            Expr::Struct(r) => {
                let table = if r.table.is_empty() {
                    self.wb.sheet(sheet).and_then(|s| s.table_at(self.at))
                } else {
                    self.wb.table(&r.table).and_then(|(si, ti)| self.wb.sheet(si).and_then(|s| s.tables.get(ti)))
                };
                let one_row = r.specifiers.iter().any(|s| matches!(s, StructItem::ThisRow | StructItem::Headers | StructItem::Totals));
                let one_col = match (&r.col_start, &r.col_end) {
                    (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                    (Some(_), None) => true,
                    _ => table.is_some_and(|t| t.columns.len() == 1),
                };
                Shape { array: !(one_row && one_col), affected: false }
            }
            Expr::Paren(x) => self.expr(x, sheet, array_context, depth + 1),
            Expr::Unary(op, x) => {
                let child = self.expr(x, sheet, array_context, depth + 1);
                match op {
                    UnOp::At => Shape { array: false, affected: child.affected },
                    UnOp::Spill => Shape { array: true, affected: child.affected },
                    _ => Shape { array: child.array, affected: child.affected || (child.array && !array_context) },
                }
            }
            Expr::Binary(..) => {
                let (first, rest) = chain(e, &|_| true);
                let mut all = self.expr(first, sheet, array_context, depth + 1);
                for (_, op, b) in rest {
                    let b = self.expr(b, sheet, array_context, depth + 1);
                    let reference = matches!(op, BinOp::Range | BinOp::Union | BinOp::Intersect);
                    let array = reference || all.array || b.array;
                    all = Shape { array, affected: all.affected || b.affected || (!reference && array && !array_context) };
                }
                all
            }
            Expr::Call(name, args) => {
                let saved = self.locals.len();
                // Each that a LAMBDA is given is one value, as far as is known here.
                if name == "LAMBDA" {
                    let given = args
                        .iter()
                        .rev()
                        .skip(1)
                        .filter_map(|e| if let Expr::Name(n) = e { Some((n.clone(), Shape::default(), Kind::Unknown)) } else { None });
                    self.locals.extend(given);
                }
                let shape = self.call(name, args, sheet, array_context, depth + 1);
                self.locals.truncate(saved);
                shape
            }
            Expr::Invoke(_, _) => Shape { array: true, affected: false },
            _ => Shape::default(),
        }
    }

    fn call(&mut self, name: &str, args: &[Expr], sheet: usize, array_context: bool, depth: usize) -> Shape {
        if name == "LET"
            && args.len() >= 3
            && let Some((last, bindings)) = args.split_last()
        {
            let saved = self.locals.len();
            let mut affected = false;
            for pair in bindings.as_chunks::<2>().0 {
                if let [Expr::Name(n), value] = pair {
                    let shape = self.expr(value, sheet, array_context, depth);
                    affected |= shape.affected;
                    let kind = given::kind(value, &|name| self.local_kind(name), &|name| self.wb.name_kind(name, sheet));
                    self.locals.push((n.clone(), shape, kind));
                }
            }
            let mut result = self.expr(last, sheet, array_context, depth);
            result.affected |= affected;
            self.locals.truncate(saved);
            return result;
        }
        // A LAMBDA of the formula's own is not the function it is called like. Any other value of its
        // own is not what is called.
        let name = if self.local_kind(name).is_some_and(|kind| kind.may_be_lambda()) { "" } else { name };
        let mut affected = false;
        let mut lifted = false;
        let mut shapes = Vec::with_capacity(args.len().min(256));
        if args.len() > 255 {
            return Shape { array: true, affected: true };
        }
        for (i, arg) in args.iter().enumerate() {
            let context = array_context || takes(name, i) == Takes::Array || name == "TRANSPOSE";
            let shape = self.expr(arg, sheet, context, depth);
            affected |= shape.affected;
            if shape.array && scalar_arg(name, i) {
                lifted = true;
                affected |= !context;
            }
            shapes.push(shape);
        }
        let first_array = shapes.first().is_some_and(|s| s.array);
        let array = match name {
            "INDIRECT" => match args.first() {
                Some(Expr::Text(text)) if !matches!(args.get(1), Some(Expr::Bool(false))) => {
                    kition_sheet_formula::parse(text).map(|e| self.outside(&e, sheet, array_context, depth).array).unwrap_or(true)
                }
                _ => true,
            },
            "OFFSET" => {
                // Omitted dimensions retain the source reference's shape; unknown dimensions
                // might become multiple cells on a later calculation.
                if args.len() <= 3 { first_array } else { !args.get(3).is_some_and(one) || args.get(4).map_or(first_array, |e| !one(e)) }
            }
            "INDEX" => {
                let row = args.get(1);
                let col = args.get(2);
                !row.is_some_and(positive) || col.is_some_and(|e| !positive(e)) || (col.is_none() && !args.first().is_some_and(single_column))
            }
            _ if of_each_cell(name) => {
                affected |= first_array && !array_context;
                first_array
            }
            "IF" | "IFERROR" | "IFNA" | "IFS" | "SWITCH" | "CHOOSE" => shapes.iter().any(|s| s.array),
            "XLOOKUP" => {
                lifted
                    || match (args.get(1), args.get(2)) {
                        (Some(Expr::Ref(lookup)), Some(Expr::Ref(result))) => {
                            if lookup.range().width() == 1 {
                                result.range().width() > 1
                            } else {
                                result.range().height() > 1
                            }
                        }
                        _ => true,
                    }
            }
            "FILTER" | "SORT" | "SORTBY" | "UNIQUE" | "SEQUENCE" | "RANDARRAY" | "VSTACK" | "HSTACK" | "TOROW" | "TOCOL" | "WRAPROWS"
            | "WRAPCOLS" | "TAKE" | "DROP" | "CHOOSEROWS" | "CHOOSECOLS" | "EXPAND" | "GROUPBY" | "PIVOTBY" | "TRANSPOSE" | "MMULT" | "MINVERSE"
            | "FREQUENCY" | "LINEST" | "LOGEST" | "TREND" | "GROWTH" | "MODE.MULT" | "MUNIT" | "TEXTSPLIT" | "MAP" | "SCAN" | "BYROW" | "BYCOL"
            | "MAKEARRAY" | "ANCHORARRAY" => true,
            "REGEXEXTRACT" if all_matches(args) => true,
            _ => lifted || self.wb.name(name, sheet).is_some(),
        };
        Shape { array, affected }
    }
}

/// Whether REGEXEXTRACT is to give every match, or each group of the first.
pub(crate) fn all_matches(args: &[Expr]) -> bool {
    args.get(2).is_some_and(|mode| !matches!(mode, Expr::Missing | Expr::Number(0.0)))
}

fn positive(e: &Expr) -> bool {
    matches!(e, Expr::Number(n) if *n >= 1.0)
}

fn one(e: &Expr) -> bool {
    matches!(e, Expr::Number(n) if *n == 1.0)
}

fn single_column(e: &Expr) -> bool {
    matches!(e, Expr::Ref(r) if r.range().width() == 1)
}

/// Whether a parameter consumes a single value.
/// This is file-format policy, not a second evaluator: unknown results are never calculated.
fn scalar_arg(name: &str, i: usize) -> bool {
    match name {
        "TRANSPOSE" | "VSTACK" | "HSTACK" | "ANCHORARRAY" => false,
        "FILTER" | "SORTBY" => i > 1,
        "SORT" | "UNIQUE" | "TAKE" | "DROP" | "CHOOSECOLS" | "CHOOSEROWS" | "TOROW" | "TOCOL" | "WRAPROWS" | "WRAPCOLS" | "EXPAND" => i != 0,
        _ => matches!(takes(name, i), Takes::One | Takes::Branch),
    }
}
