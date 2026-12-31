//! A formula printed and read again is the same formula: made-up ones of every kind of part, nested in
//! one another. And no text, however broken, stops the parser.

use kition_sheet_formula::{Expr, parse, print};

struct Random(u64);

impl Random {
    /// A number from 0 to `n` - 1.
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }
    fn space(&mut self) -> &'static str {
        if self.below(12) == 0 { " " } else { "" }
    }
}

const NUMBERS: &[&str] = &["0", "1", "007", "3.50", ".5", "5.", "1E3", "1.5e-7", "1E+20", "123456789012345678", "0.1", "1E-10", "1E15", "1E300"];
const TEXTS: &[&str] = &["\"\"", "\"a\"\"b\"", "\"'\"", "\"中文 ，；\"", "\"=1+1\"", "\"#N/A\"", "\"😀\"", "\"{1,2}\"", "\" \""];
const ERRORS: &[&str] = &["#N/A", "#REF!", "#DIV/0!", "#VALUE!", "#NUM!", "#NAME?", "#NULL!"];
const NAMES: &[&str] = &["Rate", "_x", "单价", "a.b", "TRUEST", "R2D2x", "Sheet1!Local", "'My Sheet'!Local"];
const SHEETS: &[&str] =
    &["", "", "", "", "Sheet2!", "'My Sheet'!", "'It''s'!", "表格!", "'2026'!", "Sheet1:Sheet3!", "'A b:C d'!", "'A1'!", "1月!", "2026!", "1月:3月!"];
const CELLS: &[&str] = &["A1", "$B$2", "C$3", "$D4", "XFD1048576", "a1", "AA10"];
const RANGES: &[&str] = &["A1:B2", "$A$1:B$2", "A:C", "$A:A", "3:5", "$3:$5", "A1:A1", "b2:a1"];
const COLUMNS: &[&str] =
    &["Sales[Sales]", "Sales[]", "Sales[#All]", "Sales[@Sales]", "Sales[@[Net sales]]", "Sales[[#Headers],[A]:[C]]", "Sales[[A]:[C]]", "表1[数量]"];
const FUNCTIONS: &[&str] = &["SUM", "if", "Index", "T.DIST", "_xlfn.XLOOKUP", "NOSUCH", "LET", "TEXTJOIN"];
const OPERATORS: &[&str] = &["+", "-", "*", "/", "^", "&", "=", "<>", "<", ">", "<=", ">="];

fn reference(r: &mut Random) -> String {
    let sheet = r.one(SHEETS);
    match r.below(8) {
        0..=3 => format!("{sheet}{}", r.one(CELLS)),
        4..=6 => format!("{sheet}{}", r.one(RANGES)),
        // A range between references written each with its sheet.
        _ if sheet.contains(':') => format!("{sheet}A1"),
        _ => format!("{sheet}A1:{sheet}C3"),
    }
}

fn part(r: &mut Random, deep: usize) -> String {
    let (a, b) = (r.space(), r.space());
    if deep == 0 {
        return match r.below(12) {
            0..=2 => r.one(NUMBERS).to_string(),
            3 => r.one(TEXTS).to_string(),
            4 => r.one(&["TRUE", "FALSE", "true"]).to_string(),
            5 => r.one(ERRORS).to_string(),
            6 => r.one(NAMES).to_string(),
            7 => r.one(COLUMNS).to_string(),
            8 => {
                let row = |r: &mut Random| format!("{},{},{}", r.one(NUMBERS), r.one(TEXTS), r.one(&["-1", "+2.5", "TRUE", "#N/A"]));
                format!("{{{};{}}}", row(r), row(r))
            }
            _ => reference(r),
        };
    }
    let deep = deep - 1;
    match r.below(12) {
        0..=3 => format!("{}{a}{}{b}{}", part(r, deep), r.one(OPERATORS), part(r, deep)),
        4 => format!("{}{}", r.one(&["-", "+", "--", "@"]), part(r, deep)),
        5 => format!("{}%", part(r, deep)),
        6 => format!("({a}{}{b})", part(r, deep)),
        7 => format!("SUM(({},{}))", reference(r), reference(r)),
        8 => format!("SUM({} {})", reference(r), reference(r)),
        9 => format!("LAMBDA(x,{})({})", part(r, deep), part(r, deep)),
        _ => {
            let given: Vec<String> = (0..r.below(4)).map(|_| if r.below(6) == 0 { String::new() } else { part(r, deep) }).collect();
            format!("{}({a}{}{b})", r.one(FUNCTIONS), given.join(","))
        }
    }
}

#[test]
fn a_formula_printed_is_read_as_the_same_formula() {
    let mut read = 0;
    for seed in 1..=60_000u64 {
        let mut r = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let deep = r.below(4);
        let text = part(&mut r, deep);
        let Ok(expr) = parse(&text) else { continue };
        read += 1;
        let printed = print(&expr);
        let again = parse(&printed).unwrap_or_else(|e| panic!("{text}\nprinted {printed}\nis refused: {e}"));
        assert_eq!(again, expr, "{text}\nprinted {printed}");
        assert_eq!(print(&again), printed, "{text}");
    }
    // Nearly every one of them is a formula.
    assert!(read > 55_000, "only {read} were read");
}

/// Texts cut short, doubled and with signs in the wrong places are refused or read, never more.
#[test]
fn no_text_stops_the_parser() {
    const SIGNS: &[&str] =
        &["(", ")", "{", "}", "[", "]", ",", ";", ":", "!", "#", "'", "\"", "@", "%", " ", "$", "\u{3000}", "，", "😀", "\n", "\0"];
    for seed in 1..=60_000u64 {
        let mut r = Random(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let mut text: Vec<char> = part(&mut r, 2).chars().collect();
        for _ in 0..=r.below(4) {
            let at = r.below(text.len() + 1);
            match r.below(3) {
                0 => text.truncate(at),
                1 => {
                    text.splice(at..at, r.one(SIGNS).chars());
                }
                _ if at < text.len() => {
                    text.remove(at);
                }
                _ => {}
            }
        }
        let text: String = text.into_iter().collect();
        if let Ok(expr) = parse(&text) {
            let printed = print(&expr);
            assert!(parse(&printed).is_ok(), "{text:?} is read, but not as printed: {printed:?}");
        }
    }
}

/// `Sheet1!A1:Sheet1!B2` is the range of one sheet, and `Q1:Q4!A1` the cells of several.
#[test]
fn a_colon_between_cells_of_a_sheet_is_a_range() {
    let same = |a: &str, b: &str| assert_eq!(parse(a).unwrap(), parse(b).unwrap(), "{a} and {b}");
    same("SUM(Sheet1!A1:Sheet1!B2)", "SUM(Sheet1!A1:B2)");
    same("SUM('My Sheet'!A1:'my sheet'!B2)", "SUM('My Sheet'!A1:B2)");
    same("SUM(Sheet1!$A:Sheet1!$C)", "SUM(Sheet1!$A:$C)");
    same("SUM(Sheet1!3:Sheet1!5)", "SUM(Sheet1!3:5)");
    // A sheet's name is known by the `!` after it, whatever it begins with.
    same("1月!A1+2026!B2", "'1月'!A1+'2026'!B2");
    same("SUM(1月!3:5)", "SUM('1月'!3:5)");
    same("SUM(2026!A1:2026!B2)", "SUM('2026'!A1:B2)");
    assert_eq!(print(&parse("1月!A1").unwrap()), "'1月'!A1");
    // A name with `-` is no difference.
    assert!(parse("2019-01!A1").is_err());
    same("'2019-01'!A1-2019 - 01!A1", "'2019-01'!A1-2019-'01'!A1");
    assert!(matches!(parse("A1:Sheet1!B2").unwrap(), Expr::Binary(..)));
    assert!(matches!(parse("Sheet1!A1:Sheet2!B2").unwrap(), Expr::Binary(..)));
    for three in ["Sheet1:Sheet3!A1", "Q1:Q4!A1", "'Q1:Q4'!A1", "1月:3月!A1", "'1月:3月'!A1"] {
        assert!(matches!(parse(three).unwrap(), Expr::Ref(_)), "{three}");
    }
}
