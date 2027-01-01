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

/// What files write before the name of a parameter that a call may leave out, where the LAMBDA gives
/// it. It is used as `_xlpm.n`.
const OPTIONAL: &str = "_xlop.";

/// Whether `written` has one of the prefixes of files.
pub(crate) fn is_written(written: &str) -> bool {
    name(written).is_some() || optional_name(written).is_some()
}

/// The name of the parameter that a file writes as `_xlop.n`, as the formula uses it: `_xlpm.n`.
pub(crate) fn optional_name(written: &str) -> Option<String> {
    let (prefix, name) = written.split_at_checked(OPTIONAL.len())?;
    (prefix.eq_ignore_ascii_case(OPTIONAL) && !name.is_empty()).then(|| format!("{PREFIX}{name}"))
}

/// The parameter `own` that a call may leave out, as a formula has it: `[n]`, and `_xlop.n` with the
/// prefix of files.
pub(crate) fn optional_as_written(own: &str) -> String {
    name(own).map_or_else(|| format!("[{own}]"), |name| format!("{OPTIONAL}{name}"))
}

/// Whether `written` is how a file writes a name that a formula gives to a value of its own.
pub fn is_own(written: &str) -> bool {
    name(written).is_some()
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

/// Whether `e` calls one of the functions `one` is true for, or may: where a value of its own is called
/// so, a call is none of the function's only if that value is a LAMBDA as far as the formula says.
pub fn may_call(e: &Expr, one: &dyn Fn(&str) -> bool, names: Names) -> bool {
    let mut calls = false;
    let mut say = |name: String, of: Option<usize>, called: Option<usize>| {
        calls |= of.is_none() && called.is_some() && one(&name);
        name
    };
    let mut walk = Walk { given: Vec::new(), count: 0, names, say: &mut say, unsure: Vec::new() };
    walk.expr(e.clone());
    let unsure = walk.unsure;
    calls || unsure.iter().any(|name| one(name))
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
    Walk { given: Vec::new(), count: 0, names, say, unsure: Vec::new() }.expr(e)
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
    /// In what a LAMBDA answers: what is given for one of its parameters, by its place, or for one of a
    /// LAMBDA that it stands in, by how many LAMBDAs are between.
    Given(usize, usize),
    /// In the same: what a call of the first, which goes by what is given, answers with these; the last
    /// where the first is no LAMBDA and the call one of the function that is called so.
    Called(Box<Kind>, Vec<Kind>, Box<Kind>),
    /// In the same: one of these.
    OneOf(Vec<Kind>),
}

/// How much of a kind is looked at and kept: one with more to it is not known.
const MOST: usize = 400;

impl Kind {
    pub fn may_be_lambda(&self) -> bool {
        *self != Kind::Plain
    }

    /// What a call of it with `given` answers; `other` where it is no LAMBDA.
    fn called(self, given: &[Kind], other: Kind) -> Kind {
        let mut steps = MOST;
        self.answer(given, other, &mut steps).in_bounds()
    }

    fn answer(self, given: &[Kind], other: Kind, steps: &mut usize) -> Kind {
        match self {
            Kind::Plain => other,
            Kind::Unknown => Kind::Unknown,
            Kind::Lambda(answer) => answer.with(given, 0, steps),
            open => Kind::Called(Box::new(open), given.to_vec(), Box::new(other)),
        }
    }

    /// It with `given` for the parameters of the LAMBDA that is `depth` LAMBDAs around it. One that
    /// calls itself takes no more than `steps`.
    fn with(&self, given: &[Kind], depth: usize, steps: &mut usize) -> Kind {
        let Some(left) = steps.checked_sub(1) else { return Kind::Unknown };
        *steps = left;
        match self {
            Kind::Plain | Kind::Unknown => self.clone(),
            Kind::Lambda(answer) => Kind::Lambda(Box::new(answer.with(given, depth + 1, steps))),
            // A parameter that a call leaves out is no LAMBDA.
            Kind::Given(around, place) if *around == depth => given.get(*place).map_or(Kind::Plain, |kind| kind.within(depth, 0)),
            Kind::Given(around, place) => Kind::Given(if *around > depth { around - 1 } else { *around }, *place),
            Kind::Called(called, args, other) => {
                let args: Vec<Kind> = args.iter().map(|kind| kind.with(given, depth, steps)).collect();
                let other = other.with(given, depth, steps);
                called.with(given, depth, steps).answer(&args, other, steps)
            }
            Kind::OneOf(kinds) => kinds.iter().map(|kind| kind.with(given, depth, steps)).reduce(Kind::or).unwrap_or(Kind::Plain),
        }
    }

    /// It where it stands in `more` LAMBDAs more. `own`: how many LAMBDAs of the kind itself are around
    /// the part of it that is looked at.
    fn within(&self, more: usize, own: usize) -> Kind {
        let all = |kinds: &[Kind]| kinds.iter().map(|kind| kind.within(more, own)).collect::<Vec<_>>();
        match self {
            Kind::Plain | Kind::Unknown => self.clone(),
            Kind::Lambda(answer) => Kind::Lambda(Box::new(answer.within(more, own + 1))),
            Kind::Given(around, place) => Kind::Given(if *around >= own { around + more } else { *around }, *place),
            Kind::Called(called, args, other) => Kind::Called(Box::new(called.within(more, own)), all(args), Box::new(other.within(more, own))),
            Kind::OneOf(kinds) => Kind::OneOf(all(kinds)),
        }
    }

    /// The one or the other.
    fn or(self, other: Kind) -> Kind {
        match (self, other) {
            (Kind::Unknown, _) | (_, Kind::Unknown) => Kind::Unknown,
            (a, b) if a == b => a,
            (Kind::Lambda(a), Kind::Lambda(b)) => Kind::Lambda(Box::new((*a).or(*b))),
            (a, b) if a.goes_by_what_is_given() || b.goes_by_what_is_given() => {
                let each = |kind: Kind| match kind {
                    Kind::OneOf(kinds) => kinds,
                    kind => vec![kind],
                };
                let mut kinds = each(a);
                for kind in each(b) {
                    if !kinds.contains(&kind) {
                        kinds.push(kind);
                    }
                }
                Kind::OneOf(kinds).in_bounds()
            }
            _ => Kind::Unknown,
        }
    }

    fn goes_by_what_is_given(&self) -> bool {
        matches!(self, Kind::Given(..) | Kind::Called(..) | Kind::OneOf(_))
    }

    fn in_bounds(self) -> Kind {
        if self.size() > MOST { Kind::Unknown } else { self }
    }

    fn size(&self) -> usize {
        let all = |kinds: &[Kind]| kinds.iter().map(Kind::size).sum::<usize>();
        1 + match self {
            Kind::Plain | Kind::Unknown | Kind::Given(..) => 0,
            Kind::Lambda(answer) => answer.size(),
            Kind::Called(called, args, other) => called.size() + all(args) + other.size(),
            Kind::OneOf(kinds) => all(kinds),
        }
    }
}

/// The kind of the value of `e`. `own` has that of a name the formula gives where `e` stands, `names`
/// that of the workbook's. What a function of the program answers is no LAMBDA, but for those that
/// answer one of the values they are given.
pub fn kind(e: &Expr, own: Names, names: Names) -> Kind {
    let of = |e: &Expr| kind(e, own, names);
    let all = |list: &[Expr]| list.iter().map(of).collect::<Vec<_>>();
    match e {
        // The bare name of a function is none that a call can name.
        Expr::Name(name) => own(name).or_else(|| names(name)).unwrap_or(if is_function(name) { Kind::Plain } else { Kind::Unknown }),
        Expr::Paren(e) | Expr::Unary(UnOp::At, e) => of(e),
        Expr::Invoke(called, args) => of(called).called(&all(args), Kind::Plain),
        Expr::Call(function, args) => match (function.as_str(), args.split_last()) {
            ("LAMBDA", Some((body, params))) => {
                let place = |name: &str| {
                    params.iter().rposition(|param| matches!(param, Expr::Name(given) | Expr::Optional(given) if given.eq_ignore_ascii_case(name)))
                };
                let here = |name: &str| place(name).map(|place| Kind::Given(0, place)).or_else(|| own(name).map(|kind| kind.within(1, 0)));
                Kind::Lambda(Box::new(kind(body, &here, names)))
            }
            ("LET", Some((body, pairs))) => {
                let mut given: Vec<(&str, Kind)> = Vec::new();
                // Where the formula gives these names more.
                let within = |e: &Expr, given: &[(&str, Kind)]| {
                    let named = |name: &str| given.iter().rev().find(|(given, _)| given.eq_ignore_ascii_case(name)).map(|(_, kind)| kind.clone());
                    kind(e, &|name| named(name).or_else(|| own(name)), names)
                };
                for pair in pairs.as_chunks::<2>().0 {
                    if let [Expr::Name(name), value] = pair {
                        let value = within(value, &given);
                        given.push((name.as_str(), value));
                    }
                }
                within(body, &given)
            }
            _ => {
                let own = own(function).filter(Kind::may_be_lambda);
                let theirs = if gives_one_back(function) { None } else { names(function).filter(Kind::may_be_lambda) };
                if own.is_none() && theirs.is_none() && !gives_one_back(function) {
                    return Kind::Plain;
                }
                let args = all(args);
                let answer = match theirs {
                    Some(named) => named.called(&args, Kind::Plain),
                    None => given_back(function, &args),
                };
                match own {
                    Some(own) => own.called(&args, answer),
                    None => answer,
                }
            }
        },
        _ => Kind::Plain,
    }
}

/// Whether the program's function `function` answers one of the values it is given.
fn gives_one_back(function: &str) -> bool {
    matches!(function, "IF" | "CHOOSE" | "IFERROR" | "IFNA" | "IFS" | "SWITCH")
}

/// Whether the program's function `function` may answer the value at `place` of the `count` it is given.
pub fn may_give_back(function: &str, place: usize, count: usize) -> bool {
    match function {
        "IF" | "CHOOSE" => place > 0,
        "IFERROR" | "IFNA" => true,
        "IFS" => place % 2 == 1,
        // A result after each value, and what stands for all others.
        "SWITCH" => place > 1 && (place.is_multiple_of(2) || place + 1 == count),
        _ => false,
    }
}

/// The kind of what such a function answers, `args` being that of each value it is given: of any that it
/// may answer. No LAMBDA for another function.
fn given_back(function: &str, args: &[Kind]) -> Kind {
    args.iter()
        .enumerate()
        .filter(|(place, _)| may_give_back(function, *place, args.len()))
        .map(|(_, kind)| kind.clone())
        .reduce(Kind::or)
        .unwrap_or(Kind::Plain)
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
    /// The names called that are given here, but not surely to a LAMBDA.
    unsure: Vec<String>,
}

impl Walk<'_> {
    fn own(&self, name: &str) -> Option<&(String, usize, Kind)> {
        self.given.iter().rev().find(|(given, ..)| given.eq_ignore_ascii_case(name))
    }

    /// The kind of the value of `e`.
    fn kind(&self, e: &Expr) -> Kind {
        kind(e, &|name| self.own(name).map(|(.., kind)| kind.clone()), self.names)
    }

    /// Whether a call of `called` is one of a value of the formula's own that is of this kind. With the prefix it
    /// is no function's name, and neither is one that no function has.
    fn calls_own(called: &str, kind: &Kind) -> bool {
        kind.may_be_lambda() || name(called).is_some() || !is_function(called)
    }

    fn used(&mut self, used: String, called: Option<usize>) -> String {
        let given = self.own(&used).filter(|(.., kind)| called.is_none() || Self::calls_own(&used, kind));
        let unsure = called.is_some() && given.is_some_and(|(.., kind)| !matches!(kind, Kind::Lambda(_)));
        let of = given.map(|(_, number, _)| *number);
        if unsure {
            self.unsure.push(used.clone());
        }
        (self.say)(used, of, called)
    }

    fn all(&mut self, list: Vec<Expr>) -> Vec<Expr> {
        list.into_iter().map(|e| self.expr(e)).collect()
    }

    fn new_name(&mut self) -> usize {
        self.count += 1;
        self.count - 1
    }

    /// LET or LAMBDA, whose parameters are given `handed`, as far as that is known.
    fn gives(&mut self, function: String, args: Vec<Expr>, handed: Vec<Kind>) -> Expr {
        let (before, last) = (self.given.len(), args.len().saturating_sub(1));
        // LET has a value after each name, which does not know the name yet.
        let (mut out, mut waits, mut handed) = (Vec::with_capacity(args.len()), None, handed.into_iter());
        for (i, e) in args.into_iter().enumerate() {
            match e {
                Expr::Name(name) if i < last && (function == "LAMBDA" || i % 2 == 0) => {
                    let number = self.new_name();
                    out.push(Expr::Name((self.say)(name.clone(), Some(number), None)));
                    if function == "LET" {
                        waits = Some((name, number));
                    } else {
                        self.given.push((name, number, handed.next().unwrap_or(Kind::Unknown)));
                    }
                }
                Expr::Optional(name) => {
                    let number = self.new_name();
                    out.push(Expr::Optional((self.say)(name.clone(), Some(number), None)));
                    self.given.push((name, number, handed.next().unwrap_or(Kind::Unknown)));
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
                        // A parameter that the call leaves out is no LAMBDA.
                        let left_out = std::iter::repeat_n(Kind::Plain, of.len());
                        let handed = args.iter().map(|e| self.kind(e)).chain(left_out).collect();
                        self.gives(function, of, handed)
                    }
                    called => self.expr(called),
                };
                Expr::Invoke(Box::new(called), self.all(args))
            }
            Expr::Call(function, args) if function == "LET" || function == "LAMBDA" => self.gives(function, args, Vec::new()),
            Expr::Call(function, mut args) => {
                let count = args.len();
                let own = self.own(&function).is_some_and(|(.., kind)| Self::calls_own(&function, kind));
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
