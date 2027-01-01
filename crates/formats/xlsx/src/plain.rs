//! What an ordinary cell formula of a file means: `<f>` with neither an array range nor the mark of a
//! dynamic one (`cm`).
//!
//! Such a formula takes one cell of a range wherever one value is wanted: the one in its own row or
//! column. Kition Sheet's formulas take every cell and spill, so where an ordinary formula takes one the
//! formula read has `@` (`=A1:A3*2` in the file is `=@A1:A3*2` here), and a formula whose every `@` is
//! one of those is written as an ordinary one again. Any other is written with the mark.
//!
//! Which arguments take a whole range, which work a whole array out by themselves and which want one
//! value is [`takes`]. An array that is no reference (a constant, what MMULT gives) is never reduced on
//! the way, only where it would be the cell's own value.

use std::collections::HashSet;
use std::sync::Arc;

use kition_sheet_core::CellRef;
use kition_sheet_formula::{BinOp, Expr, SheetSel, StructItem, UnOp};
use kition_sheet_model::{Formula, Workbook};

use crate::array_formula;

/// What an argument is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Takes {
    /// One value: a range is reduced to one cell, an array gives an array of results.
    One,
    /// A whole range. An operation in it still wants single values.
    Range,
    /// A whole array: an operation in it is worked out for each value.
    Array,
    /// What the function itself is to give, when this is the argument it chooses.
    Branch,
}

/// What the argument `i` (from 0) of a function takes, in an ordinary formula.
pub(crate) fn takes(name: &str, i: usize) -> Takes {
    let range = |yes: bool| if yes { Takes::Range } else { Takes::One };
    let array = |yes: bool| if yes { Takes::Array } else { Takes::One };
    match name {
        "SUMPRODUCT" | "MMULT" | "MINVERSE" | "MDETERM" | "FREQUENCY" | "ROWS" | "COLUMNS" | "SUMX2MY2" | "SUMX2PY2" | "SUMXMY2" | "CORREL"
        | "COVAR" | "COVARIANCE.P" | "COVARIANCE.S" | "PEARSON" | "RSQ" | "SLOPE" | "INTERCEPT" | "STEYX" | "CHITEST" | "CHISQ.TEST" | "FTEST"
        | "F.TEST" | "MODE" | "MODE.SNGL" | "MODE.MULT" => Takes::Array,
        "INDEX" | "IRR" | "MIRR" | "ARRAYTOTEXT" => array(i == 0),
        "LINEST" | "LOGEST" | "PROB" | "TTEST" | "T.TEST" | "XIRR" => array(i < 2),
        "TREND" | "GROWTH" => array(i < 3),
        "LOOKUP" | "XLOOKUP" | "FORECAST" | "FORECAST.LINEAR" | "XNPV" => array(i == 1 || i == 2),
        "XMATCH" => array(i == 1),
        "SERIESSUM" => array(i == 3),
        "AGGREGATE" if i == 2 => Takes::Array,
        "AGGREGATE" => range(i > 2),
        "SUM" | "AVERAGE" | "AVERAGEA" | "MIN" | "MINA" | "MAX" | "MAXA" | "COUNT" | "COUNTA" | "COUNTBLANK" | "PRODUCT" | "SUMSQ" | "PERCENTOF"
        | "MEDIAN" | "STDEV" | "STDEV.S" | "STDEV.P" | "STDEVA" | "STDEVP" | "STDEVPA" | "VAR" | "VAR.S" | "VAR.P" | "VARA" | "VARP" | "VARPA"
        | "AVEDEV" | "DEVSQ" | "GEOMEAN" | "HARMEAN" | "KURT" | "SKEW" | "SKEW.P" | "AND" | "OR" | "XOR" | "GCD" | "LCM" | "MULTINOMIAL"
        | "IMSUM" | "IMPRODUCT" | "CONCAT" | "ISREF" | "AREAS" | "ROW" | "COLUMN" | "N" | "T" | "FORMULATEXT" | "ISFORMULA" | "SHEET" | "SHEETS"
        | "PHONETIC" => Takes::Range,
        "DSUM" | "DAVERAGE" | "DCOUNT" | "DCOUNTA" | "DGET" | "DMAX" | "DMIN" | "DPRODUCT" | "DSTDEV" | "DSTDEVP" | "DVAR" | "DVARP" | "SUMIF"
        | "AVERAGEIF" => range(i != 1),
        "COUNTIF" | "LARGE" | "SMALL" | "PERCENTILE" | "PERCENTILE.INC" | "PERCENTILE.EXC" | "QUARTILE" | "QUARTILE.INC" | "QUARTILE.EXC"
        | "PERCENTRANK" | "PERCENTRANK.INC" | "PERCENTRANK.EXC" | "TRIMMEAN" | "ZTEST" | "Z.TEST" | "OFFSET" | "TRIMRANGE" => range(i == 0),
        "COUNTIFS" => range(i.is_multiple_of(2)),
        "SUMIFS" | "AVERAGEIFS" | "MINIFS" | "MAXIFS" => range(i == 0 || !i.is_multiple_of(2)),
        "RANK" | "RANK.EQ" | "RANK.AVG" | "MATCH" | "VLOOKUP" | "HLOOKUP" | "TEXTBEFORE" | "TEXTAFTER" | "FVSCHEDULE" | "CELL" | "GETPIVOTDATA" => {
            range(i == 1)
        }
        "NPV" | "SUBTOTAL" => range(i > 0),
        "TEXTJOIN" => range(i != 1),
        "NETWORKDAYS" | "WORKDAY" => range(i == 2),
        "NETWORKDAYS.INTL" | "WORKDAY.INTL" => range(i == 3),
        "FORECAST.ETS" | "FORECAST.ETS.CONFINT" => range(i == 1 || i == 2),
        "FORECAST.ETS.SEASONALITY" | "FORECAST.ETS.STAT" => range(i < 2),
        "IF" if i > 0 => Takes::Branch,
        "CHOOSE" if i > 0 => Takes::Branch,
        "IFS" if !i.is_multiple_of(2) => Takes::Branch,
        _ => Takes::One,
    }
}

/// Functions whose arguments stay single values even where the function stands in one that works out
/// arrays: `SUMPRODUCT(IF(A1:A3>1,1,0))` takes one cell of `A1:A3`, `SUMPRODUCT(ABS(A1:A3))` all.
fn alone(name: &str) -> bool {
    matches!(name, "IF" | "IFS" | "CHOOSE" | "VLOOKUP" | "HLOOKUP" | "XLOOKUP" | "HYPERLINK" | "INDEX" | "TRANSPOSE")
}

/// Functions that take a reference and tell something of each row, column or cell of it.
pub(crate) fn of_each_cell(name: &str) -> bool {
    matches!(name, "ROW" | "COLUMN" | "ISFORMULA")
}

/// Functions that came with formulas that spill. An ordinary formula has them only where another
/// program wrote it so; what stands in them is left as it is.
fn spilling(name: &str) -> bool {
    matches!(
        name,
        "LET"
            | "LAMBDA"
            | "MAP"
            | "REDUCE"
            | "SCAN"
            | "BYROW"
            | "BYCOL"
            | "MAKEARRAY"
            | "GROUPBY"
            | "PIVOTBY"
            | "FILTER"
            | "SORT"
            | "SORTBY"
            | "UNIQUE"
            | "SEQUENCE"
            | "RANDARRAY"
            | "VSTACK"
            | "HSTACK"
            | "TOROW"
            | "TOCOL"
            | "WRAPROWS"
            | "WRAPCOLS"
            | "TAKE"
            | "TRIMRANGE"
            | "DROP"
            | "CHOOSEROWS"
            | "CHOOSECOLS"
            | "EXPAND"
            | "TEXTSPLIT"
    )
}

/// What an expression gives.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gives {
    One,
    /// A reference to more than one cell, or one that may be.
    Range,
    /// Values that are no reference.
    Array,
}

/// What is wanted where an expression stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wants {
    One,
    Range,
    Array,
}

/// The formula an ordinary one of a file is here, when it is another one than its text.
pub(crate) fn read(wb: &Workbook, sheet: usize, at: CellRef, e: &Expr) -> Option<Expr> {
    Reading::new(wb, at).formula(e, sheet)
}

/// The text to write as an ordinary formula, or nothing where one would not mean the same.
pub(crate) fn write(wb: &Workbook, sheet: usize, at: CellRef, formula: &Formula) -> Option<Expr> {
    let e = formula.expr_arc()?;
    let mut reading = Reading::new(wb, at);
    let read = reading.formula(&e, sheet);
    if reading.added || reading.unsure {
        return None;
    }
    let mut marked = false;
    e.walk(&mut |x| marked |= matches!(x, Expr::Unary(UnOp::At, _)));
    if !marked {
        return Some((*e).clone());
    }
    let mut plain = (*e).clone().map(&mut |x| match x {
        Expr::Unary(UnOp::At, x) => match *x {
            // The brackets are the operator's.
            Expr::Paren(x) if matches!(*x, Expr::Binary(BinOp::Range | BinOp::Intersect, ..)) => *x,
            x => x,
        },
        x => x,
    });
    if let (Expr::Unary(UnOp::At, _), Expr::Paren(x)) = (&*e, &plain)
        && matches!(**x, Expr::Binary(..) | Expr::Unary(..))
        && !matches!(**x, Expr::Binary(BinOp::Range | BinOp::Union | BinOp::Intersect, ..))
    {
        plain = (**x).clone();
    }
    let again = Reading::new(wb, at).formula(&plain, sheet);
    (again.as_ref().unwrap_or(&plain) == read.as_ref().unwrap_or(&e)).then_some(plain)
}

/// How deep an expression is looked into. Functions stand in one another up to 64 deep, some with an
/// operation or brackets between them.
pub(crate) const DEEPEST: usize = 160;

/// How many parts are looked at: more than the longest formula has. Names can name each other, and a few
/// of them many times.
pub(crate) const MOST_PARTS: usize = 8192;

/// The first operand of a chain (`a+b-c`) and its operations in their order, each with what it adds. A
/// long formula has thousands, each inside the next.
pub(crate) fn chain<'a>(e: &'a Expr, goes_on: &dyn Fn(BinOp) -> bool) -> (&'a Expr, Vec<(&'a Expr, BinOp, &'a Expr)>) {
    let (mut first, mut rest) = (e, Vec::new());
    while let Expr::Binary(op, a, b) = first
        && goes_on(*op)
    {
        rest.push((first, *op, &**b));
        first = a;
    }
    rest.reverse();
    (first, rest)
}

/// Whether an operation gives a reference.
fn of_references(op: BinOp) -> bool {
    matches!(op, BinOp::Range | BinOp::Union | BinOp::Intersect)
}

/// `@` before an expression.
fn one_of(e: Expr) -> Expr {
    let e = match e {
        Expr::Binary(..) | Expr::Unary(UnOp::Neg | UnOp::Plus | UnOp::Percent, _) => Expr::Paren(Box::new(e)),
        e => e,
    };
    Expr::Unary(UnOp::At, Box::new(e))
}

/// What a part of a formula is here, when it is another one than in the file.
type Changed = Option<Expr>;

struct Reading<'a> {
    wb: &'a Workbook,
    at: CellRef,
    /// How many more parts are looked at.
    left: usize,
    /// An `@` was put in.
    added: bool,
    /// It is not known whether an ordinary formula means the same.
    unsure: bool,
}

impl Reading<'_> {
    fn new(wb: &Workbook, at: CellRef) -> Reading<'_> {
        Reading { wb, at, left: MOST_PARTS, added: false, unsure: false }
    }

    fn formula(&mut self, e: &Expr, sheet: usize) -> Changed {
        let (gives, changed) = self.part(e, sheet, Wants::One, 0);
        if gives == Gives::One {
            return changed;
        }
        // The value of a cell is the first of an array.
        self.added = true;
        Some(one_of(changed.unwrap_or_else(|| e.clone())))
    }

    /// One value of what may be more, where one is wanted.
    fn reduced(&mut self, e: &Expr, gives: Gives, changed: Changed, wants: Wants) -> (Gives, Changed) {
        if gives == Gives::Range && wants == Wants::One {
            self.added = true;
            return (Gives::One, Some(one_of(changed.unwrap_or_else(|| e.clone()))));
        }
        (gives, changed)
    }

    fn part(&mut self, e: &Expr, sheet: usize, wants: Wants, depth: usize) -> (Gives, Changed) {
        if depth >= DEEPEST || self.left == 0 {
            self.unsure = true;
            return (Gives::One, None);
        }
        self.left -= 1;
        // Operations want single values, except where arrays are worked out.
        let values = if wants == Wants::Array { Wants::Array } else { Wants::One };
        let ranges = if wants == Wants::Array { Wants::Array } else { Wants::Range };
        match e {
            Expr::Ref(r) => {
                let gives = if r.range().is_single() && !matches!(r.sheet, SheetSel::Span(..)) { Gives::One } else { Gives::Range };
                self.reduced(e, gives, None, wants)
            }
            Expr::Array(rows) => {
                let one = rows.len() == 1 && rows.first().is_some_and(|row| row.len() == 1);
                (if one { Gives::One } else { Gives::Array }, None)
            }
            Expr::Name(name) => {
                let gives = self.name(name, sheet, depth);
                self.reduced(e, gives, None, wants)
            }
            Expr::Struct(_) => {
                let one = !array_formula::struct_array(self.wb, sheet, self.at, e);
                self.reduced(e, if one { Gives::One } else { Gives::Range }, None, wants)
            }
            Expr::Paren(x) => {
                let (gives, changed) = self.part(x, sheet, ranges, depth + 1);
                self.reduced(e, gives, changed.map(|x| Expr::Paren(Box::new(x))), wants)
            }
            Expr::Unary(UnOp::At, x) => {
                let all = if matches!(&**x, Expr::Call(name, _) if of_each_cell(name)) { Wants::Array } else { ranges };
                let (gives, changed) = self.part(x, sheet, all, depth + 1);
                match gives {
                    // There is one: the sign says nothing.
                    Gives::One => (Gives::One, Some(changed.unwrap_or_else(|| (**x).clone()))),
                    _ => (Gives::One, changed.map(one_of)),
                }
            }
            Expr::Unary(UnOp::Spill, _) => self.reduced(e, Gives::Range, None, wants),
            Expr::Unary(op, x) => {
                let (gives, changed) = self.part(x, sheet, values, depth + 1);
                (values_of([gives]), changed.map(|x| Expr::Unary(*op, Box::new(x))))
            }
            Expr::Binary(op, ..) => {
                let reference = of_references(*op);
                let of = if reference { ranges } else { values };
                let (first, rest) = chain(e, &|op| of_references(op) == reference);
                let (mut gives, mut changed) = self.part(first, sheet, of, depth + 1);
                let mut before = first;
                for (whole, op, b) in rest {
                    let (second, y) = self.part(b, sheet, of, depth + 1);
                    if changed.is_some() || y.is_some() {
                        let a = changed.take().unwrap_or_else(|| before.clone());
                        changed = Some(Expr::Binary(op, Box::new(a), Box::new(y.unwrap_or_else(|| b.clone()))));
                    }
                    before = whole;
                    gives = values_of([gives, second]);
                }
                if reference { self.reduced(e, Gives::Range, changed, wants) } else { (gives, changed) }
            }
            Expr::Call(name, _) if spilling(name) || self.wb.name_kind(name, sheet).is_some_and(|kind| kind.may_be_lambda()) => self.whole(e, sheet),
            Expr::Invoke(..) => self.whole(e, sheet),
            Expr::Call(name, args) => self.call(e, name, args, sheet, wants, depth + 1),
            _ => (Gives::One, None),
        }
    }

    /// A part that is left as it is.
    fn whole(&mut self, e: &Expr, sheet: usize) -> (Gives, Changed) {
        let (array, affected) = array_formula::scan(self.wb, sheet, self.at, e);
        self.unsure |= affected;
        (if array { Gives::Array } else { Gives::One }, None)
    }

    /// What a name stands for. Its formula is worked out as an array.
    fn name(&mut self, name: &str, sheet: usize, depth: usize) -> Gives {
        let (scope, bare) = match name.rsplit_once('!') {
            Some((s, bare)) => (self.wb.sheet_index(&s.trim_matches('\'').replace("''", "'")).unwrap_or(sheet), bare),
            None => (sheet, name),
        };
        let Some(definition) = self.wb.name(bare, scope) else {
            return if self.wb.table(bare).is_some() { Gives::Range } else { Gives::One };
        };
        match kition_sheet_formula::parse(definition.formula.trim_start_matches('=')) {
            Ok(e) => self.part(&e, definition.scope.unwrap_or(scope), Wants::Array, depth + 1).0,
            Err(_) => {
                self.unsure = true;
                Gives::One
            }
        }
    }

    fn call(&mut self, e: &Expr, name: &str, args: &[Expr], sheet: usize, wants: Wants, depth: usize) -> (Gives, Changed) {
        let within = if wants == Wants::Array && !alone(name) { Wants::Array } else { Wants::One };
        let mut given = Vec::with_capacity(args.len());
        let mut changed: Vec<Changed> = Vec::with_capacity(args.len());
        // An array where one value is taken gives an array of results.
        let mut lifted = false;
        let mut chosen = Gives::One;
        for (i, arg) in args.iter().enumerate() {
            let takes = takes(name, i);
            let of = match takes {
                Takes::Array => Wants::Array,
                Takes::Range if within == Wants::Array => Wants::Array,
                Takes::Range => Wants::Range,
                Takes::One => within,
                Takes::Branch if wants == Wants::One => Wants::One,
                Takes::Branch => Wants::Range,
            };
            let (gives, x) = self.part(arg, sheet, of, depth);
            match takes {
                Takes::One => lifted |= gives != Gives::One,
                Takes::Branch if gives != Gives::One => chosen = gives,
                _ => {}
            }
            given.push(gives);
            changed.push(x);
        }
        let changed = changed
            .iter()
            .any(Option::is_some)
            .then(|| Expr::Call(name.to_string(), changed.into_iter().zip(args).map(|(x, arg)| x.unwrap_or_else(|| arg.clone())).collect()));
        let first = given.first().copied().unwrap_or(Gives::One);
        let gives = match name {
            _ if lifted => Gives::Array,
            "IF" | "IFS" | "CHOOSE" => chosen,
            "INDIRECT" => match args.first() {
                Some(Expr::Text(text)) if !matches!(args.get(1), Some(Expr::Bool(false))) => match kition_sheet_formula::parse(text) {
                    Ok(e) => self.part(&e, sheet, Wants::Array, depth).0,
                    Err(_) => Gives::One,
                },
                _ => Gives::Range,
            },
            "OFFSET" => {
                let size = |i: usize| match args.get(i) {
                    None | Some(Expr::Missing) => first == Gives::One,
                    Some(size) => matches!(size, Expr::Number(n) if *n == 1.0),
                };
                if size(3) && size(4) { Gives::One } else { Gives::Range }
            }
            "INDEX" => {
                let source = args.first();
                let (tall, wide) = source.map_or((true, true), |e| self.extent(e, sheet, depth));
                let row = args.get(1).is_some_and(at_least_one);
                let column = args.get(2).is_some_and(at_least_one);
                // One number is the place in a row or in a column, whichever the source is.
                let one = match args.get(2) {
                    None => row && !(tall && wide),
                    Some(_) => (row || !tall) && (column || !wide),
                };
                if one {
                    Gives::One
                } else if first == Gives::Array {
                    Gives::Array
                } else {
                    Gives::Range
                }
            }
            "XLOOKUP" => match (args.get(1), args.get(2)) {
                (Some(Expr::Ref(found)), Some(Expr::Ref(given))) => {
                    let (found, given) = (found.range(), given.range());
                    let one = if found.width() == 1 { given.width() == 1 } else { given.height() == 1 };
                    if one { Gives::One } else { Gives::Range }
                }
                _ => Gives::Range,
            },
            _ if of_each_cell(name) => {
                let (tall, wide) =
                    args.first().map_or((false, false), |e| if first == Gives::One { (false, false) } else { self.extent(e, sheet, depth) });
                let more = (name != "COLUMN" && tall) || (name != "ROW" && wide);
                // Even a function that takes a whole range is given the first only.
                if more && wants != Wants::Array {
                    self.added = true;
                    return (Gives::One, Some(one_of(changed.unwrap_or_else(|| e.clone()))));
                }
                if more { Gives::Array } else { Gives::One }
            }
            // One result for each value, and for each of an array of references.
            "N" | "T" | "SUBTOTAL" | "SUMIF" | "COUNTIF" | "AVERAGEIF" | "SUMIFS" | "COUNTIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS"
            | "COUNTBLANK"
                if given.contains(&Gives::Array) =>
            {
                Gives::Array
            }
            "REGEXEXTRACT" if array_formula::all_matches(args) => Gives::Array,
            "TREND" | "GROWTH" if given.get(2) == Some(&Gives::One) && !matches!(args.get(2), Some(Expr::Missing)) => Gives::One,
            "MMULT" | "MINVERSE" | "MUNIT" | "TRANSPOSE" | "FREQUENCY" | "LINEST" | "LOGEST" | "TREND" | "GROWTH" | "MODE.MULT" => Gives::Array,
            _ => Gives::One,
        };
        self.reduced(e, gives, changed, wants)
    }

    /// Whether what an expression gives may have more than one row, and more than one column.
    fn extent(&mut self, e: &Expr, sheet: usize, depth: usize) -> (bool, bool) {
        if depth >= DEEPEST || self.left == 0 {
            return (true, true);
        }
        self.left -= 1;
        match e {
            Expr::Ref(r) if !matches!(r.sheet, SheetSel::Span(..)) => (r.range().height() > 1, r.range().width() > 1),
            Expr::Array(rows) => (rows.len() > 1, rows.first().is_some_and(|row| row.len() > 1)),
            Expr::Paren(x) => self.extent(x, sheet, depth + 1),
            Expr::Struct(r) => {
                let row = r.specifiers.iter().any(|s| matches!(s, StructItem::ThisRow | StructItem::Headers | StructItem::Totals));
                let column = match (&r.col_start, &r.col_end) {
                    (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                    (Some(_), None) => true,
                    _ => false,
                };
                (!row, !column)
            }
            Expr::Name(name) if !name.contains('!') => {
                match self.wb.name(name, sheet).map(|n| (n.scope, kition_sheet_formula::parse(n.formula.trim_start_matches('=')))) {
                    Some((scope, Ok(e))) => self.extent(&e, scope.unwrap_or(sheet), depth + 1),
                    _ => (true, true),
                }
            }
            _ => (true, true),
        }
    }
}

fn values_of<const N: usize>(of: [Gives; N]) -> Gives {
    if of.iter().all(|g| *g == Gives::One) { Gives::One } else { Gives::Array }
}

/// Whether a number is certainly 1 or more: the place of a row or a column, and not 0 for all of them.
fn at_least_one(e: &Expr) -> bool {
    match e {
        Expr::Number(n) => *n >= 1.0,
        Expr::Paren(e) | Expr::Unary(UnOp::At | UnOp::Plus, e) => at_least_one(e),
        Expr::Binary(BinOp::Add, a, b) => (at_least_one(a) && not_below_zero(b)) || (not_below_zero(a) && at_least_one(b)),
        Expr::Binary(BinOp::Mul, a, b) => at_least_one(a) && at_least_one(b),
        Expr::Call(name, _) => matches!(name.as_str(), "MATCH" | "XMATCH" | "ROW" | "COLUMN" | "ROWS" | "COLUMNS" | "MONTH" | "WEEKNUM"),
        _ => false,
    }
}

fn not_below_zero(e: &Expr) -> bool {
    matches!(e, Expr::Number(n) if *n >= 0.0) || at_least_one(e)
}

/// Puts in place what the ordinary formulas of a file just read are here. `dynamic` are the cells of
/// each sheet whose formulas have the mark of a dynamic one.
pub(crate) fn read_all(wb: &mut Workbook, dynamic: &[HashSet<CellRef>]) {
    let none = HashSet::new();
    for si in 0..wb.sheets.len() {
        let marked = dynamic.get(si).unwrap_or(&none);
        let Some(sheet) = wb.sheet(si) else { continue };
        let cells: Vec<(CellRef, Formula)> = sheet
            .cells
            .iter()
            .filter_map(|(at, cell)| {
                let f = cell.formula.as_ref().filter(|f| f.array.is_none())?;
                let e = f.expr.as_ref().filter(|e| may_take_one(e) && !marked.contains(&at))?;
                Some((at, Formula::from_expr(read(wb, si, at, e)?)))
            })
            .collect();
        // A column's own formula is what its cells have.
        let mut columns: Vec<(usize, usize, String)> = Vec::new();
        for (ti, table) in sheet.tables.iter().enumerate() {
            for (ci, column) in table.columns.iter().enumerate() {
                let at = CellRef::new(table.range.start.row + u32::from(table.header_row), table.range.start.col + ci as u32);
                let e = column.formula.as_ref().and_then(|text| kition_sheet_formula::parse(text).ok());
                if let Some(e) = e.filter(|e| may_take_one(e) && !marked.contains(&at))
                    && let Some(e) = read(wb, si, at, &e)
                {
                    columns.push((ti, ci, kition_sheet_formula::print(&e)));
                }
            }
        }
        if cells.is_empty() && columns.is_empty() {
            continue;
        }
        let Some(sheet) = wb.sheets.get_mut(si).map(Arc::make_mut) else { continue };
        for (at, f) in cells {
            if let Some(cell) = sheet.cells.get_mut(at) {
                cell.formula = Some(Arc::new(f));
            }
        }
        for (ti, ci, text) in columns {
            if let Some(column) = sheet.tables.get_mut(ti).and_then(|t| t.columns.get_mut(ci)) {
                column.formula = Some(text);
            }
        }
    }
}

/// Whether a formula has anything that may be more than one value.
fn may_take_one(e: &Expr) -> bool {
    let mut may = false;
    e.walk(&mut |x| {
        may |= match x {
            Expr::Ref(r) => !r.range().is_single() || matches!(r.sheet, SheetSel::Span(..)),
            Expr::Array(_) | Expr::Name(_) | Expr::Struct(_) | Expr::Invoke(..) | Expr::Unary(UnOp::At | UnOp::Spill, _) => true,
            Expr::Call(name, _) => spilling(name) || matches!(name.as_str(), "INDIRECT" | "OFFSET" | "MUNIT" | "REGEXEXTRACT"),
            _ => false,
        }
    });
    may
}
