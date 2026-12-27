//! The names a formula gives to values of its own (`LET(n, …)`, `LAMBDA(x, …)`). Files write each as
//! `_xlpm.n`, where it is given and wherever it is used; a formula has them as they were typed.

use crate::{Expr, FormulaLocale, parser, printer};

/// What files write before such a name.
const PREFIX: &str = "_xlpm.";

/// The name that a file writes as `written`.
pub(crate) fn name(written: &str) -> Option<&str> {
    let (prefix, name) = written.split_at_checked(PREFIX.len())?;
    (prefix.eq_ignore_ascii_case(PREFIX) && !name.is_empty()).then_some(name)
}

/// The formula `e` with the names it gives as they were typed. It is left as it is where it would be
/// another without the prefix: `a1` is a cell, and `rate` may be a name of the workbook beside
/// `_xlpm.rate`.
pub(crate) fn as_typed(e: Expr) -> Expr {
    let typed = named(e.clone(), &mut |name, of, _| if of.is_some() { bare(&name).to_owned() } else { name });
    match parser::read(&printer::print(&typed), FormulaLocale::En) {
        Ok((read, _)) if read == typed && uses(&typed) == uses(&e) => typed,
        _ => e,
    }
}

/// The formula `e` with the names it gives as a file writes them. One that would be a cell without
/// the prefix has it already. Where a name would be taken for one beside it, all get another.
pub fn as_written(e: Expr) -> Expr {
    if !gives(&e) {
        return e;
    }
    let written = |more: usize| {
        named(e.clone(), &mut |own, of, _| {
            if of.is_some() && (more > 0 || name(&own).is_none()) { format!("{}{own}", PREFIX.repeat(more.max(1))) } else { own }
        })
    };
    let (own, mut most) = (uses(&e), 0);
    named(e.clone(), &mut |name, _, _| {
        most = most.max((name.len() - bare(&name).len()) / PREFIX.len());
        name
    });
    // One with more of them than any name has is none of those.
    (0..=most).map(written).find(|written| uses(written) == own).unwrap_or_else(|| written(most + 1))
}

/// `e` with `new` for the workbook's name `old` (a table's), and not for a value of its own that is
/// called so. `None` where the formula gives `new` to one there.
pub fn rename(e: &Expr, old: &str, new: &str) -> Option<Expr> {
    let renamed = named(e.clone(), &mut |name, of, called| {
        if of.is_none() && called.is_none() && name.eq_ignore_ascii_case(old) { new.to_owned() } else { name }
    });
    (uses(&renamed) == uses(e)).then_some(renamed)
}

/// The names in `e` that are not its own: those of the workbook, and the functions it calls, each with
/// how many arguments it has where it is called as one. LET and LAMBDA, which give the names, are left
/// out where there are any.
pub fn of_others(e: &Expr) -> Vec<(String, Option<usize>)> {
    let mut out = Vec::new();
    if gives(e) {
        named(e.clone(), &mut |name, of, called| {
            if of.is_none() {
                out.push((name.clone(), called));
            }
            name
        });
    } else {
        e.walk(&mut |e| match e {
            Expr::Name(name) => out.push((name.clone(), None)),
            Expr::Call(name, args) => out.push((name.clone(), Some(args.len()))),
            _ => {}
        });
    }
    out
}

/// Whether the formula gives names.
fn gives(e: &Expr) -> bool {
    let mut gives = false;
    e.walk(&mut |e| gives |= matches!(e, Expr::Call(function, _) if function == "LET" || function == "LAMBDA"));
    gives
}

/// Which of the names a formula gives each of its names is, in their order.
fn uses(e: &Expr) -> Vec<Option<usize>> {
    let mut out = Vec::new();
    named(e.clone(), &mut |name, of, _| {
        out.push(of);
        name
    });
    out
}

/// `e` with each of its names as `say` has it. That is told which of those the formula gives it is,
/// where it is given and where it is used, or `None`; and with how many arguments it is called, where it
/// is called as a function is.
fn named(e: Expr, say: &mut dyn FnMut(String, Option<usize>, Option<usize>) -> String) -> Expr {
    Names { given: Vec::new(), count: 0, say }.expr(e)
}

struct Names<'a> {
    /// The names given where the walk is, each with its number.
    given: Vec<(String, usize)>,
    count: usize,
    say: &'a mut dyn FnMut(String, Option<usize>, Option<usize>) -> String,
}

impl Names<'_> {
    fn used(&mut self, name: String, called: Option<usize>) -> String {
        let of = self.given.iter().rev().find(|(given, _)| given.eq_ignore_ascii_case(&name)).map(|(_, number)| *number);
        (self.say)(name, of, called)
    }

    fn all(&mut self, list: Vec<Expr>) -> Vec<Expr> {
        list.into_iter().map(|e| self.expr(e)).collect()
    }

    fn expr(&mut self, e: Expr) -> Expr {
        match e {
            Expr::Name(name) => Expr::Name(self.used(name, None)),
            Expr::Array(rows) => Expr::Array(rows.into_iter().map(|row| self.all(row)).collect()),
            Expr::Unary(op, e) => Expr::Unary(op, Box::new(self.expr(*e))),
            Expr::Paren(e) => Expr::Paren(Box::new(self.expr(*e))),
            Expr::Binary(op, a, b) => {
                let a = self.expr(*a);
                Expr::Binary(op, Box::new(a), Box::new(self.expr(*b)))
            }
            Expr::Invoke(called, args) => {
                let called = self.expr(*called);
                Expr::Invoke(Box::new(called), self.all(args))
            }
            Expr::Call(function, args) if function == "LET" || function == "LAMBDA" => {
                let (before, last) = (self.given.len(), args.len().saturating_sub(1));
                // LET has a value after each name, which does not know the name yet.
                let (mut out, mut waits) = (Vec::with_capacity(args.len()), None);
                for (i, e) in args.into_iter().enumerate() {
                    match e {
                        Expr::Name(name) if i < last && (function == "LAMBDA" || i % 2 == 0) => {
                            let number = self.count;
                            self.count += 1;
                            out.push(Expr::Name((self.say)(name.clone(), Some(number), None)));
                            if function == "LET" { waits = Some((name, number)) } else { self.given.push((name, number)) }
                        }
                        e => {
                            out.push(self.expr(e));
                            self.given.extend(waits.take());
                        }
                    }
                }
                self.given.truncate(before);
                Expr::Call(function, out)
            }
            // A LAMBDA is called by the name LET gives it.
            Expr::Call(function, args) => {
                let function = self.used(function, Some(args.len()));
                Expr::Call(function, self.all(args))
            }
            other => other,
        }
    }
}

/// `written` without the prefix, however often it is there: a save put one before it each time.
fn bare(written: &str) -> &str {
    let mut bare = written;
    while let Some(name) = name(bare) {
        bare = name;
    }
    bare
}
