//! Localized aliases accepted at user-entry boundaries; file syntax stays English.

use crate::given::{self, Kind};
use crate::{Expr, ParseError, parser};

/// Formula-entry syntax selected by the interface language. Other interface languages
/// currently use the canonical English function table until a translation table is supplied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormulaLocale {
    #[default]
    En,
    Es,
}

const SPANISH: &[(&str, &str)] = &[
    ("SUM", "SUMA"),
    ("AVERAGE", "PROMEDIO"),
    ("IF", "SI"),
    ("COUNT", "CONTAR"),
    ("SUMIF", "SUMAR.SI"),
    ("COUNTIF", "CONTAR.SI"),
    ("VLOOKUP", "BUSCARV"),
    ("TODAY", "HOY"),
    ("TRUE", "VERDADERO"),
    ("FALSE", "FALSO"),
];

impl FormulaLocale {
    pub fn list_separator(self) -> char {
        if self == Self::Es { ';' } else { ',' }
    }
    pub fn decimal_separator(self) -> char {
        if self == Self::Es { ',' } else { '.' }
    }
    pub fn array_column_separator(self) -> char {
        if self == Self::Es { '\\' } else { ',' }
    }
    pub fn function_name(self, canonical: &str) -> &str {
        if self == Self::Es {
            SPANISH.iter().find(|(en, _)| en.eq_ignore_ascii_case(canonical)).map(|(_, es)| *es).unwrap_or(canonical)
        } else {
            canonical
        }
    }
    pub fn canonical_name(self, localized: &str) -> &str {
        if self == Self::Es {
            SPANISH.iter().find(|(_, es)| es.eq_ignore_ascii_case(localized)).map(|(en, _)| *en).unwrap_or(localized)
        } else {
            localized
        }
    }
}

/// Parses UI input using the selected function table and separators. Existing names and
/// LET/LAMBDA bindings take precedence over aliases. File and API syntax uses [`crate::parse`].
pub fn parse_input(src: &str, locale: FormulaLocale, known_name: impl Fn(&str) -> bool) -> Result<Expr, ParseError> {
    let mut expr = parser::parse_syntax(src, locale)?;
    if locale == FormulaLocale::Es {
        normalize(&mut expr, &known_name, &mut Vec::new(), 0, false)?;
    }
    Ok(expr)
}

/// Prints canonical expressions for editing. Name collisions retain the canonical spelling
/// so displaying then committing a formula never changes a defined-name reference.
pub fn print_input(expr: &Expr, locale: FormulaLocale, known_name: impl Fn(&str) -> bool) -> Result<String, ParseError> {
    // Check before cloning/printing: a flat operator chain can produce a deep AST even
    // though the parser itself did not recurse deeply.
    let mut pending = vec![(expr, 0usize)];
    while let Some((node, depth)) = pending.pop() {
        if depth > parser::MAX_DEPTH {
            return Err(ParseError { msg: "formula is nested too deeply".into(), pos: 0 });
        }
        match node {
            Expr::Unary(_, child) | Expr::Paren(child) => pending.push((child, depth + 1)),
            Expr::Binary(_, left, right) => {
                pending.push((left, depth + 1));
                pending.push((right, depth + 1));
            }
            Expr::Call(_, args) => pending.extend(args.iter().map(|e| (e, depth + 1))),
            Expr::Invoke(callee, args) => {
                pending.push((callee, depth + 1));
                pending.extend(args.iter().map(|e| (e, depth + 1)));
            }
            Expr::Array(rows) => pending.extend(rows.iter().flatten().map(|e| (e, depth + 1))),
            _ => {}
        }
    }
    if locale == FormulaLocale::En {
        return Ok(crate::print(expr));
    }
    let mut expr = expr.clone();
    normalize(&mut expr, &known_name, &mut Vec::new(), 0, true)?;
    let canonical = crate::print(&expr);
    let tokens = crate::lexer::tokenize(&canonical).map_err(|e| ParseError { msg: e.msg, pos: e.pos })?;
    let mut out = String::new();
    let mut array_depth = 0usize;
    for token in tokens {
        use crate::lexer::Tok;
        let text = canonical.get(token.start..token.end).unwrap_or("");
        match token.tok {
            Tok::LBrace => {
                array_depth += 1;
                out.push_str(text);
            }
            Tok::RBrace => {
                array_depth = array_depth.saturating_sub(1);
                out.push_str(text);
            }
            Tok::Number(_) => out.push_str(&text.replace('.', &locale.decimal_separator().to_string())),
            Tok::Comma => out.push(if array_depth > 0 { locale.array_column_separator() } else { locale.list_separator() }),
            _ => out.push_str(text),
        }
    }
    Ok(out)
}

pub(crate) fn boolean_alias(name: &str) -> Option<bool> {
    if name.eq_ignore_ascii_case("VERDADERO") {
        Some(true)
    } else if name.eq_ignore_ascii_case("FALSO") {
        Some(false)
    } else {
        None
    }
}

/// The kind of what the formula gives `name` to.
fn own(bindings: &[(String, Kind)], name: &str) -> Option<Kind> {
    bindings.iter().rev().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, kind)| kind.clone())
}

/// A LAMBDA's parameters and body, `args`. Its parameters are given `handed`, as far as that is known.
fn normalize_lambda(
    args: &mut [Expr],
    handed: &[Kind],
    known_name: &impl Fn(&str) -> bool,
    bindings: &mut Vec<(String, Kind)>,
    depth: usize,
    display: bool,
) -> Result<(), ParseError> {
    let saved = bindings.len();
    if let Some((body, params)) = args.split_last_mut() {
        for (i, param) in params.iter().enumerate() {
            if let Expr::Name(name) | Expr::Optional(name) = param {
                bindings.push((name.clone(), handed.get(i).cloned().unwrap_or(Kind::Unknown)));
            }
        }
        normalize(body, known_name, bindings, depth + 1, display)?;
    }
    bindings.truncate(saved);
    Ok(())
}

/// `bindings`: the names the formula gives where `expr` stands, each with what it is given to.
fn normalize(
    expr: &mut Expr,
    known_name: &impl Fn(&str) -> bool,
    bindings: &mut Vec<(String, Kind)>,
    depth: usize,
    display: bool,
) -> Result<(), ParseError> {
    if depth > parser::MAX_DEPTH {
        return Err(ParseError { msg: "formula is nested too deeply".into(), pos: 0 });
    }
    let bound = |name: &str, bindings: &[(String, Kind)]| own(bindings, name).is_some() || known_name(name);
    let value_kind =
        |e: &Expr, bindings: &[(String, Kind)]| given::kind(e, &|name| own(bindings, name), &|name| known_name(name).then_some(Kind::Unknown));
    match expr {
        Expr::Bool(value) if display => {
            let alias = if *value { "VERDADERO" } else { "FALSO" };
            if !bound(alias, bindings) {
                *expr = Expr::Name(alias.into());
            }
        }
        Expr::Name(name) if !display && !bound(name, bindings) => {
            if let Some(value) = boolean_alias(name) {
                *expr = Expr::Bool(value);
            }
        }
        Expr::Call(name, args) if name == "LET" && args.len() >= 3 && !args.len().is_multiple_of(2) => {
            let saved = bindings.len();
            if let Some((body, pairs)) = args.split_last_mut() {
                for pair in pairs.chunks_mut(2) {
                    if let [declaration, value] = pair {
                        // The new name is not in scope in its own value expression.
                        normalize(value, known_name, bindings, depth + 1, display)?;
                        if let Expr::Name(name) = declaration {
                            let kind = value_kind(value, bindings);
                            bindings.push((name.clone(), kind));
                        }
                    }
                }
                normalize(body, known_name, bindings, depth + 1, display)?;
            }
            bindings.truncate(saved);
        }
        Expr::Call(name, args) if name == "LAMBDA" => normalize_lambda(args, &[], known_name, bindings, depth, display)?,
        Expr::Call(name, args) => {
            let alias = if display { FormulaLocale::Es.function_name(name) } else { FormulaLocale::Es.canonical_name(name) };
            // A name of the formula's that is no LAMBDA's leaves the function its name.
            let lambdas = |name: &str| own(bindings, name).is_some_and(|kind| kind.may_be_lambda());
            let called = |name: &str| lambdas(name) || known_name(name);
            // The function's own name would call that LAMBDA.
            if !display && lambdas(alias) && !called(name) {
                return Err(ParseError {
                    msg: format!("{name} cannot be called where the formula gives the name {alias} to what may be a LAMBDA"),
                    pos: 0,
                });
            }
            let handed = if lambdas(name) { None } else { given::handed(name, args, &|e| value_kind(e, bindings)) };
            if !called(name) && (!display || !called(alias)) {
                *name = alias.to_string();
            }
            let last = args.len().saturating_sub(1);
            for (i, arg) in args.iter_mut().enumerate() {
                match (arg, &handed) {
                    (Expr::Call(_, of), Some(handed)) if i == last => normalize_lambda(of, handed, known_name, bindings, depth + 1, display)?,
                    (arg, _) => normalize(arg, known_name, bindings, depth + 1, display)?,
                }
            }
        }
        Expr::Invoke(callee, args) => {
            match &mut **callee {
                Expr::Call(name, of) if name == "LAMBDA" => {
                    let left_out = std::iter::repeat_n(Kind::Plain, of.len());
                    let handed: Vec<Kind> = args.iter().map(|e| value_kind(e, bindings)).chain(left_out).collect();
                    normalize_lambda(of, &handed, known_name, bindings, depth + 1, display)?;
                }
                callee => normalize(callee, known_name, bindings, depth + 1, display)?,
            }
            for arg in args {
                normalize(arg, known_name, bindings, depth + 1, display)?;
            }
        }
        Expr::Unary(_, child) | Expr::Paren(child) => normalize(child, known_name, bindings, depth + 1, display)?,
        Expr::Binary(_, left, right) => {
            normalize(left, known_name, bindings, depth + 1, display)?;
            normalize(right, known_name, bindings, depth + 1, display)?;
        }
        Expr::Array(rows) if display => {
            for row in rows {
                for child in row {
                    normalize(child, known_name, bindings, depth + 1, display)?;
                }
            }
        }
        // Array elements have already been parsed as literals. Sheet/structured references
        // contain user-defined labels and must not be translated.
        _ => {}
    }
    Ok(())
}
