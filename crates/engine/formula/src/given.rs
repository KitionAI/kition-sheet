//! The names a formula gives to values of its own (`LET(n, …)`, `LAMBDA(x, …)`). Files write each as
//! `_xlpm.n`, where it is given and wherever it is used; a formula has them as they were typed. A
//! LAMBDA is called by the name it is given, also where a function is called so; the name of any other
//! value is only its own: `LET(count,3,COUNT(A1:A3)+count)` calls the function ([`Kind`]).

use crate::functions::is_function;
use crate::{Expr, FormulaLocale, UnOp, parser, printer};

/// What files write before such a name.
const PREFIX: &str = "_xlpm.";

/// The names of the workbook where a formula stands: the kind of the value of one, `None` for a name
/// it does not have ([`unknown`] where the workbook is not known).
pub type Names<'a> = &'a dyn Fn(&str) -> Option<Kind>;

/// [`Names`] for a formula whose workbook is not known: it may have any that is not a function's.
pub fn unknown(name: &str) -> Option<Kind> {
    (!is_function(name)).then_some(Kind::Unknown)
}

/// The name that a file writes as `written`.
pub(crate) fn name(written: &str) -> Option<&str> {
    let (prefix, name) = written.split_at_checked(PREFIX.len())?;
    (prefix.eq_ignore_ascii_case(PREFIX) && !name.is_empty()).then_some(name)
}

/// The formula `e` with the names it gives as they were typed. It is left as it is where it would be
/// another without the prefix: `a1` is a cell, and `rate` may be a name of the workbook beside
/// `_xlpm.rate`.
pub(crate) fn as_typed(e: Expr) -> Expr {
    let typed = named(e.clone(), &unknown, &mut |name, of, _| if of.is_some() { bare(&name).to_owned() } else { name });
    match parser::read(&printer::print(&typed), FormulaLocale::En) {
        Ok((read, _)) if read == typed && uses(&typed, &unknown) == uses(&e, &unknown) => typed,
        _ => e,
    }
}

/// The formula `e` with the names it gives as a file writes them. One that would be a cell without
/// the prefix has it already. Where a name would be taken for one beside it, all get another.
pub fn as_written(e: Expr, names: Names) -> Expr {
    if !gives(&e) {
        return e;
    }
    let written = |more: usize| {
        named(e.clone(), names, &mut |own, of, _| {
            if of.is_some() && (more > 0 || name(&own).is_none()) { format!("{}{own}", PREFIX.repeat(more.max(1))) } else { own }
        })
    };
    let (own, mut most) = (uses(&e, names), 0);
    named(e.clone(), names, &mut |name, _, _| {
        most = most.max((name.len() - bare(&name).len()) / PREFIX.len());
        name
    });
    // One with more of them than any name has is none of those.
    (0..=most).map(written).find(|written| uses(written, names) == own).unwrap_or_else(|| written(most + 1))
}

/// `e` with `new` for the workbook's name `old` (a table's), and not for a value of its own that is
/// called so. `None` where the formula gives `new` to one there.
pub fn rename(e: &Expr, old: &str, new: &str) -> Option<Expr> {
    rename_each(e, &|name| name.eq_ignore_ascii_case(old).then(|| new.to_owned()))
}

/// [`rename`] for several names in one step: `to` has the new name of one, `None` where it stays.
pub fn rename_each(e: &Expr, to: &dyn Fn(&str) -> Option<String>) -> Option<Expr> {
    let renamed = named(e.clone(), &unknown, &mut |name, of, called| if of.is_none() && called.is_none() { to(&name).unwrap_or(name) } else { name });
    (uses(&renamed, &unknown) == uses(e, &unknown)).then_some(renamed)
}

/// The names that `e` gives to values of its own, with each of their uses.
pub fn own(e: &Expr) -> Vec<String> {
    let mut out = Vec::new();
    if gives(e) {
        named(e.clone(), &unknown, &mut |name, of, _| {
            if of.is_some() {
                out.push(name.clone());
            }
            name
        });
    }
    out
}

/// The names in `e` that are not its own: those of the workbook, and the functions it calls, each with
/// how many arguments it has where it is called as one. LET and LAMBDA, which give the names, are left
/// out where there are any.
pub fn of_others(e: &Expr, names: Names) -> Vec<(String, Option<usize>)> {
    let mut out = Vec::new();
    if gives(e) {
        named(e.clone(), names, &mut |name, of, called| {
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

/// The texts that `e` gives the function `function` first, where it calls that function and not a
/// value of its own that is called so.
pub fn texts_given_to(e: &Expr, function: &str, names: Names) -> Vec<String> {
    // Not the name of a function.
    const OTHERS: &str = "\0";
    let own =
        gives(e).then(|| named(e.clone(), names, &mut |name, of, called| if called.is_some() && of.is_some() { OTHERS.to_owned() } else { name }));
    let mut out = Vec::new();
    own.as_ref().unwrap_or(e).walk(&mut |e| {
        if let Expr::Call(called, args) = e
            && called == function
            && let Some(Expr::Text(text)) = args.first()
        {
            out.push(text.to_string());
        }
    });
    out
}

/// Whether the formula gives names.
fn gives(e: &Expr) -> bool {
    let mut gives = false;
    e.walk(&mut |e| gives |= matches!(e, Expr::Call(function, _) if function == "LET" || function == "LAMBDA"));
    gives
}

/// Which of the names a formula gives each of its names is, in their order.
fn uses(e: &Expr, names: Names) -> Vec<Option<usize>> {
    let mut out = Vec::new();
    named(e.clone(), names, &mut |name, of, _| {
        out.push(of);
        name
    });
    out
}

/// `e` with each of its names as `say` has it. That is told which of those the formula gives it is,
/// where it is given and where it is used, or `None`; and with how many arguments it is called, where it
/// is called as a function is.
fn named(e: Expr, names: Names, say: &mut dyn FnMut(String, Option<usize>, Option<usize>) -> String) -> Expr {
    Walk { given: Vec::new(), count: 0, names, say }.expr(e)
}

/// Whether a value is a LAMBDA, as far as its formula says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It is none.
    Plain,
    /// It is one, and what it answers is this.
    Lambda(Box<Kind>),
    /// It may be one: a name that the workbook is not known to have, or what a LAMBDA is given.
    Unknown,
}

impl Kind {
    pub fn may_be_lambda(&self) -> bool {
        *self != Kind::Plain
    }

    /// What a call of it answers.
    fn called(self) -> Kind {
        match self {
            Kind::Lambda(answer) => *answer,
            other => other,
        }
    }

    /// The one or the other.
    fn or(self, other: Kind) -> Kind {
        match (self, other) {
            (Kind::Lambda(a), Kind::Lambda(b)) => Kind::Lambda(Box::new((*a).or(*b))),
            (Kind::Plain, Kind::Plain) => Kind::Plain,
            _ => Kind::Unknown,
        }
    }
}

/// The kind of the value of `e`. `own` has that of a name the formula gives where `e` stands, `names`
/// that of the workbook's. What a function of the program answers is no LAMBDA.
pub fn kind(e: &Expr, own: Names, names: Names) -> Kind {
    let of = |e: &Expr| kind(e, own, names);
    // Where the formula gives these names more.
    let within = |e: &Expr, given: &[(String, Kind)]| {
        let named = |name: &str| given.iter().rev().find(|(given, _)| given.eq_ignore_ascii_case(name)).map(|(_, kind)| kind.clone());
        kind(e, &|name| named(name).or_else(|| own(name)), names)
    };
    let one_of = |values: Vec<&Expr>| values.into_iter().map(of).reduce(Kind::or).unwrap_or(Kind::Plain);
    match e {
        Expr::Name(name) => own(name).or_else(|| names(name)).unwrap_or(Kind::Unknown),
        Expr::Paren(e) | Expr::Unary(UnOp::At, e) => of(e),
        Expr::Invoke(called, _) => of(called).called(),
        Expr::Call(function, args) => {
            let gives = matches!(function.as_str(), "LET" | "LAMBDA");
            if let Some(lambda) = own(function).filter(|kind| !gives && kind.may_be_lambda()) {
                return lambda.called();
            }
            match (function.as_str(), args.split_last()) {
                ("LAMBDA", Some((body, params))) => {
                    let given: Vec<_> =
                        params.iter().filter_map(|e| if let Expr::Name(n) = e { Some((n.clone(), Kind::Unknown)) } else { None }).collect();
                    Kind::Lambda(Box::new(within(body, &given)))
                }
                ("LET", Some((body, pairs))) => {
                    let mut given: Vec<(String, Kind)> = Vec::new();
                    for pair in pairs.as_chunks::<2>().0 {
                        if let [Expr::Name(name), value] = pair {
                            let value = within(value, &given);
                            given.push((name.clone(), value));
                        }
                    }
                    within(body, &given)
                }
                ("IF" | "CHOOSE", _) => one_of(args.iter().skip(1).collect()),
                ("IFERROR" | "IFNA", _) => one_of(args.iter().collect()),
                ("IFS", _) => one_of(args.iter().skip(1).step_by(2).collect()),
                // A result after each value, and what stands for all others.
                ("SWITCH", _) => {
                    let results = args.iter().enumerate().skip(2).filter(|(i, _)| i % 2 == 0 || i + 1 == args.len());
                    one_of(results.map(|(_, e)| e).collect())
                }
                _ => names(function).map_or(Kind::Plain, Kind::called),
            }
        }
        _ => Kind::Plain,
    }
}

/// What the LAMBDA that `function` is given last gets for each of its parameters: values of cells, and
/// for the first of REDUCE and SCAN what they start with. `None` where there is no such LAMBDA.
pub(crate) fn handed(function: &str, args: &[Expr], kind: &dyn Fn(&Expr) -> Kind) -> Option<Vec<Kind>> {
    let Some(Expr::Call(lambda, of)) = args.last() else { return None };
    let first = match function {
        _ if lambda != "LAMBDA" => return None,
        "MAP" | "BYROW" | "BYCOL" | "MAKEARRAY" => Kind::Plain,
        "REDUCE" | "SCAN" => args.first().map(kind)?,
        _ => return None,
    };
    Some(std::iter::once(first).chain(std::iter::repeat_n(Kind::Plain, of.len())).collect())
}

struct Walk<'a> {
    /// The names given where the walk is, each with its number and what it is given to.
    given: Vec<(String, usize, Kind)>,
    count: usize,
    names: Names<'a>,
    say: &'a mut dyn FnMut(String, Option<usize>, Option<usize>) -> String,
}

impl Walk<'_> {
    fn own(&self, name: &str) -> Option<&(String, usize, Kind)> {
        self.given.iter().rev().find(|(given, ..)| given.eq_ignore_ascii_case(name))
    }

    /// The kind of the value of `e`.
    fn kind(&self, e: &Expr) -> Kind {
        kind(e, &|name| self.own(name).map(|(.., kind)| kind.clone()), self.names)
    }

    /// `called` with the prefix is no function's name, whatever the value is.
    fn used(&mut self, used: String, called: Option<usize>) -> String {
        let own = |kind: &Kind| called.is_none() || kind.may_be_lambda() || name(&used).is_some();
        let of = self.own(&used).filter(|(.., kind)| own(kind)).map(|(_, number, _)| *number);
        (self.say)(used, of, called)
    }

    fn all(&mut self, list: Vec<Expr>) -> Vec<Expr> {
        list.into_iter().map(|e| self.expr(e)).collect()
    }

    /// LET or LAMBDA, whose parameters are given `handed`, as far as that is known.
    fn gives(&mut self, function: String, args: Vec<Expr>, handed: Vec<Kind>) -> Expr {
        let (before, last) = (self.given.len(), args.len().saturating_sub(1));
        // LET has a value after each name, which does not know the name yet.
        let (mut out, mut waits, mut handed) = (Vec::with_capacity(args.len()), None, handed.into_iter());
        for (i, e) in args.into_iter().enumerate() {
            match e {
                Expr::Name(name) if i < last && (function == "LAMBDA" || i % 2 == 0) => {
                    let number = self.count;
                    self.count += 1;
                    out.push(Expr::Name((self.say)(name.clone(), Some(number), None)));
                    if function == "LET" {
                        waits = Some((name, number));
                    } else {
                        self.given.push((name, number, handed.next().unwrap_or(Kind::Unknown)));
                    }
                }
                e => {
                    let given = waits.take().map(|(name, number)| (name, number, self.kind(&e)));
                    out.push(self.expr(e));
                    self.given.extend(given);
                }
            }
        }
        self.given.truncate(before);
        Expr::Call(function, out)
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
                let called = match *called {
                    Expr::Call(function, of) if function == "LAMBDA" => {
                        let handed = args.iter().map(|e| self.kind(e)).collect();
                        self.gives(function, of, handed)
                    }
                    called => self.expr(called),
                };
                Expr::Invoke(Box::new(called), self.all(args))
            }
            Expr::Call(function, args) if function == "LET" || function == "LAMBDA" => self.gives(function, args, Vec::new()),
            Expr::Call(function, mut args) => {
                let count = args.len();
                let own = self.own(&function).is_some_and(|(.., kind)| kind.may_be_lambda() || name(&function).is_some());
                let handed = if own { None } else { handed(&function, &args, &|e| self.kind(e)) };
                let lambda = if handed.is_some() { args.pop() } else { None };
                // A LAMBDA is called by the name LET gives it.
                let function = self.used(function, Some(count));
                let mut args = self.all(args);
                if let Some(Expr::Call(lambda, of)) = lambda {
                    args.push(self.gives(lambda, of, handed.unwrap_or_default()));
                }
                Expr::Call(function, args)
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
