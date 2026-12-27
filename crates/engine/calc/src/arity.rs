//! The argument counts Excel takes. It refuses a formula with another count as it is typed, and
//! cannot open a workbook that holds one.

use kition_sheet_formula::{Expr, given};

/// The most arguments a function call takes.
const MOST: usize = 255;

/// Why Excel would refuse `expr`: it calls a function with a number of arguments the function
/// does not take. `None` when every count is right.
pub fn argument_count_error(expr: &Expr) -> Option<String> {
    let mut error = None;
    expr.walk(&mut |part| {
        if let Expr::Call(name, args) = part
            && error.is_none()
            && matches!(name.as_str(), "LET" | "LAMBDA")
        {
            error = call_error(name, args.len());
        }
    });
    // A name that LET or LAMBDA gives may be a function's, and is called as what it was given there.
    error.or_else(|| given::of_others(expr).iter().find_map(|(name, called)| call_error(name, (*called)?)))
}

/// The fewest and the most arguments of `name`; `None` for a name that is no function's.
fn counts(name: &str) -> Option<(usize, usize)> {
    Some(match name {
        // The functions the evaluator implements itself and the library does not list.
        "AGGREGATE" => (3, MOST),
        "AREAS" | "FORMULATEXT" | "ISFORMULA" | "ISOMITTED" | "ISREF" => (1, 1),
        "BYCOL" | "BYROW" | "CELL" | "INDIRECT" => (1, 2),
        "COLUMN" | "ROW" | "SHEET" | "SHEETS" => (0, 1),
        "LAMBDA" => (1, MOST),
        "LET" => (3, MOST),
        "MAKEARRAY" | "REDUCE" | "SCAN" => (3, 3),
        "MAP" => (2, MOST),
        "OFFSET" => (3, 5),
        "SUBTOTAL" => (2, MOST),
        "TEXT" => (2, 2),
        // The evaluator takes IF without its values, as files have it.
        "IF" => (1, 3),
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
