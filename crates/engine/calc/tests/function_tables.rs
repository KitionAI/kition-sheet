//! What each function answers, argument by argument (`data/functions`), and what the language around
//! them does: operators, text read as numbers, the order of values, errors, references, arrays
//! (`data/language`).
//!
//! `data/fixture.tsv` holds the cells the formulas read (`@Sheet1!H1<TAB>n|s|b|f<TAB>value`, and
//! `@Name<TAB>name<TAB>refers-to`). Each `.tsv` of the two folders holds one case per line,
//! `=formula<TAB>expected[<TAB>~tolerance][<TAB># note]`: `n:<number>`, `s:<text>` (`\t`, `\n`,
//! `\\` escaped), `b:TRUE|FALSE`, `e:<error>`, or `refused` for a formula that is not taken when it
//! is entered. A formula is worked out as one typed below the data, in A101 of Sheet1; one that gives
//! an array is compared by its first value. Numbers are compared at the 15 digits a spreadsheet keeps.
//!
//! The expected results were worked out apart from this program; none is an answer of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use kition_sheet_calc::{Calc, argument_error, evaluate};
use kition_sheet_core::{CellRef, Value};
use kition_sheet_formula::Expr;
use kition_sheet_formula::functions::FUNCTIONS;
use kition_sheet_model::{Cell, DefinedName, Formula, Sheet, Workbook};

fn workbook() -> Workbook {
    let mut wb = Workbook::new();
    wb.sheets[0] = Sheet::new("Sheet1").into();
    wb.sheets.push(Sheet::new("Sheet2").into());
    for line in include_str!("data/fixture.tsv").lines() {
        let parts: Vec<&str> = line.strip_prefix('@').unwrap().splitn(3, '\t').collect();
        let [target, kind, value] = parts[..] else { panic!("{line}") };
        if kind == "name" {
            let formula = value.trim_start_matches('=').to_string();
            wb.names.push(DefinedName { name: target.into(), scope: None, formula, comment: String::new(), hidden: false });
            continue;
        }
        let (sheet, at) = target.split_once('!').unwrap();
        let cell = match kind {
            "n" => Cell::value(Value::Number(value.parse().unwrap())),
            "b" => Cell::value(Value::Bool(value.eq_ignore_ascii_case("TRUE"))),
            "s" => Cell::value(Value::from(value)),
            "f" => Cell::formula(Formula::new(value)),
            other => panic!("fixture kind {other}"),
        };
        let index = wb.sheet_index(sheet).unwrap();
        wb.sheet_mut(index).unwrap().cells.set(CellRef::parse(at).unwrap(), cell);
    }
    Calc::new().recalc_all(&mut wb);
    wb
}

/// What a cell shows of the formula, as the tables write it.
fn answer(wb: &Workbook, formula: &str) -> String {
    if let Ok(expr) = kition_sheet_formula::parse(formula.trim_start_matches('='))
        && argument_error(&expr).is_some()
    {
        return "refused".into();
    }
    match evaluate(wb, 0, CellRef::parse("A101").unwrap(), formula).scalar() {
        Value::Number(n) => format!("n:{n:?}"),
        Value::Text(t) => format!("s:{}", t.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")),
        Value::Bool(b) => format!("b:{}", if b { "TRUE" } else { "FALSE" }),
        Value::Error(e) => format!("e:{}", e.as_str()),
        // A formula that gives a blank cell shows 0.
        Value::Empty => "n:0".into(),
        Value::Array(_) => "array".into(),
    }
}

fn sig15(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() { x } else { format!("{x:.14e}").parse().unwrap() }
}

fn same(got: &str, want: &str, tolerance: f64) -> bool {
    match (got.strip_prefix("n:"), want.strip_prefix("n:")) {
        (Some(a), Some(b)) => {
            let (a, b): (f64, f64) = (a.parse().unwrap(), b.parse().unwrap());
            let (a, b) = (sig15(a), sig15(b));
            a == b || (a - b).abs() <= tolerance.max(1e-14) * a.abs().max(b.abs())
        }
        _ => got == want,
    }
}

/// The cases of every table of `folder`: where each stands, its formula, what is expected and how
/// closely.
fn cases(folder: &str) -> Vec<(String, String, String, f64)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(folder);
    let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    let mut all = Vec::new();
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        for (i, line) in std::fs::read_to_string(&file).unwrap().lines().enumerate() {
            if !line.starts_with('=') {
                assert!(line.is_empty() || line.starts_with('#'), "{name}:{} is no case: {line}", i + 1);
                continue;
            }
            let mut parts = line.split('\t');
            let (formula, expected) = (parts.next().unwrap(), parts.next().unwrap_or_else(|| panic!("{name}:{} has no result", i + 1)));
            let near = parts.next().and_then(|t| t.strip_prefix('~')).map_or(0.0, |t| t.parse().unwrap());
            all.push((format!("{name}:{}", i + 1), formula.to_string(), expected.to_string(), near));
        }
    }
    all
}

#[test]
fn every_formula_of_the_tables_gives_its_result() {
    let wb = workbook();
    // An audit: the formulas of another file, each with what the kit answers, into a third.
    if let (Ok(from), Ok(to)) = (std::env::var("FORMULA_TABLE"), std::env::var("FORMULA_TABLE_OUT")) {
        let mut out = String::new();
        for formula in std::fs::read_to_string(from).unwrap().lines().filter(|l| l.starts_with('=')).filter_map(|l| l.split('\t').next()) {
            writeln!(out, "{formula}\t{}", answer(&wb, formula)).unwrap();
        }
        std::fs::write(to, out).unwrap();
    }
    let cases = [cases("functions"), cases("language")].concat();
    let mut wrong = String::new();
    let mut count = 0;
    for (place, formula, expected, near) in &cases {
        let got = answer(&wb, formula);
        if !same(&got, expected, *near) {
            count += 1;
            writeln!(wrong, "{place}  {formula}  expected {expected}, got {got}").unwrap();
        }
    }
    assert!(count == 0, "{count} of {} formulas differ from their expected results:\n{wrong}", cases.len());
}

/// Functions that have no answer but an error: they need a connection the program does not make, or
/// are the error themselves.
const ONLY_ERRORS: &[&str] = &[
    "CUBEKPIMEMBER",
    "CUBEMEMBER",
    "CUBEMEMBERPROPERTY",
    "CUBERANKEDMEMBER",
    "CUBESET",
    "CUBESETCOUNT",
    "CUBEVALUE",
    "FILTERXML",
    "NA",
    "WEBSERVICE",
];

/// How many arguments a function takes at most.
fn most_arguments(name: &str) -> usize {
    match kition_sheet_functions::lookup(name) {
        Some(f) => f.max_args,
        // One that the evaluator works out itself: as many as a formula may give it.
        None => (0..=30).rev().find(|n| argument_error(&Expr::Call(name.into(), vec![Expr::Name("x".into()); *n])).is_none()).unwrap_or(0),
    }
}

/// Each function of the program has cases: one that answers, one that gives an error or is refused, one
/// more, and for each argument it takes at least two that give it something else. Of a function that
/// takes any number of them, the first two arguments.
#[test]
fn every_function_has_its_cases() {
    #[derive(Default)]
    struct Seen {
        answers: usize,
        errors: usize,
        /// What each argument was given.
        arguments: Vec<BTreeSet<String>>,
    }
    let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
    for (place, formula, expected, _) in cases("functions") {
        let expr = kition_sheet_formula::parse(formula.trim_start_matches('=')).unwrap_or_else(|e| panic!("{place}: {e}"));
        let mut called = BTreeSet::new();
        expr.walk(&mut |part| {
            if let Expr::Call(name, args) = part {
                called.insert(name.clone());
                if expected == "refused" {
                    return;
                }
                let given = &mut seen.entry(name.clone()).or_default().arguments;
                given.resize(given.len().max(args.len()), BTreeSet::new());
                given.iter_mut().zip(args).for_each(|(given, arg)| {
                    given.insert(kition_sheet_formula::print(arg));
                });
            }
        });
        for name in called {
            let seen = seen.entry(name).or_default();
            if expected == "refused" || expected.starts_with("e:") { seen.errors += 1 } else { seen.answers += 1 }
        }
    }
    let mut missing = String::new();
    for name in FUNCTIONS {
        let Some(seen) = seen.get(*name) else {
            writeln!(missing, "{name}: no case").unwrap();
            continue;
        };
        if ONLY_ERRORS.contains(name) {
            continue;
        }
        if seen.answers == 0 || seen.errors == 0 || seen.answers + seen.errors < 3 {
            writeln!(missing, "{name}: {} with an answer, {} with an error", seen.answers, seen.errors).unwrap();
        }
        let most = match most_arguments(name) {
            most if most > 20 => 2,
            most => most,
        };
        for i in 0..most {
            if seen.arguments.get(i).is_none_or(|given| given.len() < 2) {
                writeln!(missing, "{name}: argument {} is always the same", i + 1).unwrap();
            }
        }
    }
    assert!(missing.is_empty(), "functions without the cases they need in tests/data/functions:\n{missing}");
}
