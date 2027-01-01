//! The arguments Excel takes: how many, and which are cells. It refuses a formula with others as it
//! is typed, and cannot open a workbook that holds one.

use kition_sheet_formula::{BinOp, Expr, UnOp, given};

/// The most arguments a function call takes.
const MOST: usize = 255;

/// Why Excel would refuse `expr`: it calls a function with a number of arguments the function
/// does not take, or gives it a value where it takes cells. `None` when every call is right.
pub fn argument_error(expr: &Expr) -> Option<String> {
    let mut error = None;
    expr.walk(&mut |part| {
        if let Expr::Call(name, args) = part
            && error.is_none()
            && matches!(name.as_str(), "LET" | "LAMBDA")
        {
            error = call_error(name, args.len()).or_else(|| parameter_error(name, args));
        }
    });
    // A name that LET or LAMBDA gives may be a function's, and is called as what it was given there.
    let functions = given::of_others(expr, &given::unknown);
    error.or_else(|| functions.iter().find_map(|(name, called)| call_error(name, (*called)?))).or_else(|| {
        let mut error = None;
        expr.walk(&mut |part| {
            if let Expr::Call(name, args) = part
                && error.is_none()
                && let Some(i) = args.iter().enumerate().position(|(i, arg)| takes_cells(name, i) && !may_be_cells(arg))
                && functions.iter().any(|(own, called)| own == name && called.is_some())
            {
                error = Some(format!("{name} takes a range of cells as argument {}, not a value", i + 1));
            }
        });
        error
    })
}

/// Why a LAMBDA is refused whose parameters are not all names.
fn parameter_error(name: &str, args: &[Expr]) -> Option<String> {
    let (_, params) = args.split_last().filter(|_| name == "LAMBDA")?;
    let at = params.iter().position(|param| !matches!(param, Expr::Name(_) | Expr::Optional(_)))?;
    Some(format!("LAMBDA takes the name of a parameter as argument {}", at + 1))
}

/// Whether argument `i` of the function `name`, counted from 0, has to be cells.
fn takes_cells(name: &str, i: usize) -> bool {
    match name {
        "AREAS" | "COLUMN" | "COUNTBLANK" | "COUNTIF" | "FORMULATEXT" | "ISFORMULA" | "OFFSET" | "ROW" => i == 0,
        "AVERAGEIF" | "SUMIF" => i != 1,
        "AVERAGEIFS" | "MAXIFS" | "MINIFS" | "SUMIFS" => i == 0 || i % 2 == 1,
        "COUNTIFS" => i.is_multiple_of(2),
        "RANK" | "RANK.AVG" | "RANK.EQ" => i == 1,
        "SUBTOTAL" => i > 0,
        _ => i == 0 && kition_sheet_functions::is_database(name),
    }
}

/// Whether `expr` may give cells: a reference does, and a name or a function that gives one does.
fn may_be_cells(expr: &Expr) -> bool {
    match expr {
        Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Array(_) | Expr::Missing | Expr::Optional(_) => false,
        Expr::Paren(inner) | Expr::Unary(UnOp::At, inner) => may_be_cells(inner),
        Expr::Unary(op, _) => *op == UnOp::Spill,
        Expr::Binary(op, ..) => matches!(op, BinOp::Range | BinOp::Union | BinOp::Intersect),
        // A reference that was deleted leaves its error.
        Expr::Error(_) | Expr::Ref(_) | Expr::Name(_) | Expr::Struct(_) | Expr::Call(..) | Expr::Invoke(..) => true,
    }
}

/// The fewest and the most arguments of `name`; `None` for a name that is no function's.
fn counts(name: &str) -> Option<(usize, usize)> {
    Some(match name {
        // The functions the evaluator implements itself and the library does not list.
        "AGGREGATE" => (3, MOST),
        "AREAS" | "FORMULATEXT" | "ISFORMULA" | "ISOMITTED" | "ISREF" => (1, 1),
        "BYCOL" | "BYROW" | "CELL" | "INDIRECT" => (1, 2),
        "COLUMN" | "ROW" | "SHEET" | "SHEETS" => (0, 1),
        // 253 parameters and what it works out.
        "LAMBDA" => (1, 254),
        "LET" => (3, MOST),
        "MAKEARRAY" | "REDUCE" | "SCAN" => (3, 3),
        "MAP" => (2, MOST),
        "OFFSET" => (3, 5),
        "TRIMRANGE" => (1, 3),
        "SUBTOTAL" => (2, MOST),
        "TEXT" => (2, 2),
        // Excel asks for more than the library's own evaluation does.
        "ACCRINTM" => (4, 5),
        "MIN" => (1, MOST),
        _ => {
            let spec = kition_sheet_functions::lookup(name)?;
            (spec.min_args, spec.max_args.min(MOST))
        }
    })
}

fn call_error(name: &str, given: usize) -> Option<String> {
    let (min, max) = counts(name)?;
    let arguments = |n: usize| if n == 1 { "1 argument".to_string() } else { format!("{n} arguments") };
    if given < min || given > max {
        let takes = match (min, max) {
            (0, 0) => "no arguments".to_string(),
            _ if min == max => arguments(min),
            _ if given > MOST => format!("at most {MOST} arguments"),
            (_, MOST) => format!("at least {}", arguments(min)),
            _ => format!("{min} to {max} arguments"),
        };
        return Some(format!("{name} takes {takes}, not {given}"));
    }
    // Ranges with their criteria, tests with their values, names with theirs.
    let paired = match name {
        "AVERAGEIFS" | "LET" | "MAXIFS" | "MINIFS" | "SUMIFS" => given % 2 == 1,
        "COUNTIFS" | "IFS" => given.is_multiple_of(2),
        "SORTBY" => given == 2 || given % 2 == 1,
        _ => true,
    };
    (!paired).then(|| format!("{name} takes its arguments in pairs: with {given}, one is missing its partner"))
}
