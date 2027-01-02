//! Parsing what people type into a cell (and numeric text in formulas).
//!
//! Recognises numbers with thousands separators, percentages, currency, scientific notation,
//! fractions (`1 1/2`), dates (`3/4/2026`, `2026-03-04`, `4-Mar-2026`, `Mar 4, 2026`), times
//! (`10:30`, `10:30:15 PM`) and date-times. Locale: en-US.

use std::borrow::Cow;

use crate::date::{DateSystem, MONTHS, current_year, serial_from_ymd, time_fraction};
use crate::value::{CellError, Value};

/// A parsed entry: its value and the number format it applies automatically.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub value: Value,
    pub format: Option<&'static str>,
}

/// Interprets typed cell input (not formulas). Text that isn't a number, date, boolean or error
/// stays text. A leading apostrophe forces text.
pub fn parse_input(s: &str, sys: DateSystem) -> Parsed {
    if s.is_empty() {
        return Parsed { value: Value::Empty, format: None };
    }
    if let Some(rest) = s.strip_prefix('\'') {
        return Parsed { value: Value::text(rest), format: None };
    }
    let t = s.trim();
    if t.eq_ignore_ascii_case("TRUE") {
        return Parsed { value: Value::Bool(true), format: None };
    }
    if t.eq_ignore_ascii_case("FALSE") {
        return Parsed { value: Value::Bool(false), format: None };
    }
    if let Some(e) = CellError::parse(t) {
        return Parsed { value: Value::Error(e), format: None };
    }
    if let Some((n, f)) = parse_numeric(half_width(t).trim(), sys) {
        return Parsed { value: Value::number(n), format: f };
    }
    Parsed { value: Value::text(s), format: None }
}

/// Decimal digits past the 15th significant one read as 0, as a spreadsheet keeps typed numbers
/// (`12345678901234567` is 12345678901234500, `1.0049999999999999` is 1.00499999999999). The
/// exponent of scientific notation is left alone.
pub fn truncate_to_15_digits(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut significant = 0usize;
    let mut exponent = false;
    for c in s.chars() {
        if matches!(c, 'e' | 'E') {
            exponent = true;
        }
        if !exponent && c.is_ascii_digit() && (significant > 0 || c != '0') {
            significant += 1;
            if significant > 15 {
                out.push('0');
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// Whether `s`, a field of a text file, only might be the date or the time [`parse_input`] reads in
/// it, and is the text it is: nobody typed it to have it read so. A date names its day, month and
/// year, the year in four digits or, after slashes or a month's name, in two; with dots (`1.2.2026`)
/// the day may come first. A time has its minutes in two digits. So `1-2`, `3/4`, `Mar-26`, `1-2-3`
/// and `16:9` stay what they are.
pub fn maybe_moment(s: &str, sys: DateSystem) -> bool {
    parse_input(s, sys).format.is_some_and(|format| format.contains(['y', 'd', 'h'])) && !whole_moment(half_width(s).trim())
}

fn whole_moment(t: &str) -> bool {
    let Some((before, after)) = t.split_once(':') else { return whole_date(t) };
    let two = |part: &str| part.split('.').next().is_some_and(|part| part.len() == 2);
    let clock = after.trim_end_matches(|c: char| c == ' ' || c.is_ascii_alphabetic());
    clock.split(':').all(two) && before.rsplit_once(' ').is_none_or(|(date, _)| whole_date(date.trim()))
}

fn whole_date(t: &str) -> bool {
    if t.contains('月') {
        return t.contains('年') && t.ends_with('日');
    }
    let parts: Vec<&str> = t.split(['/', '-', '.', ' ', ',']).filter(|part| !part.is_empty()).collect();
    let [first, _, last] = parts[..] else { return false };
    let named = parts.iter().any(|part| part.starts_with(char::is_alphabetic));
    first.len() == 4 || (!t.contains('.') && (last.len() == 4 || (last.len() == 2 && (named || t.contains('/')))))
}

/// Numeric text as arithmetic coerces it ("1,000", "50%", "$3", "1/2/2020", "10:00").
pub fn parse_number_text(s: &str) -> Option<f64> {
    parse_numeric(half_width(s).trim(), DateSystem::D1900).map(|(n, _)| n)
}

/// Text with the full-width forms of the Latin signs and digits (`１２３．５％`) as the plain ones,
/// which an input method types where the text around is Chinese or Japanese.
fn half_width(t: &str) -> Cow<'_, str> {
    if !t.contains(|c| matches!(c, '\u{ff01}'..='\u{ff5e}')) {
        return Cow::Borrowed(t);
    }
    let plain = |c: char| match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        c => c,
    };
    Cow::Owned(t.chars().map(plain).collect())
}

fn parse_numeric(t: &str, sys: DateSystem) -> Option<(f64, Option<&'static str>)> {
    if t.is_empty() {
        return None;
    }
    // Parenthesised negatives: (100) = -100.
    if let Some(inner) = t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        return parse_numeric(inner.trim(), sys).map(|(n, f)| (-n, f));
    }
    if let Some(r) = parse_plain(t) {
        return Some(r);
    }
    if let Some(r) = parse_fraction(t) {
        return Some((r, Some("# ?/?")));
    }
    if let Some(r) = parse_datetime(t, sys) {
        return Some(r);
    }
    None
}

/// Signs, currency, thousands separators, percent, exponent.
fn parse_plain(t: &str) -> Option<(f64, Option<&'static str>)> {
    let mut s = t;
    let mut neg = false;
    let mut currency = false;
    let mut percent = false;
    if let Some(r) = s.strip_prefix('-') {
        neg = true;
        s = r.trim_start();
    } else if let Some(r) = s.strip_prefix('+') {
        s = r.trim_start();
    }
    if let Some(r) = s.strip_prefix('$') {
        currency = true;
        s = r.trim_start();
        if !neg && let Some(r2) = s.strip_prefix('-') {
            neg = true;
            s = r2;
        }
    }
    if let Some(r) = s.strip_suffix('%') {
        percent = true;
        s = r.trim_end();
    } else if let Some(r) = s.strip_prefix('%') {
        // "%5" reads as 5%.
        percent = true;
        s = r.trim_start();
    }
    if s.is_empty() {
        return None;
    }
    let has_sep = s.contains(',');
    let digits: String = if has_sep {
        // Thousands separators must be in groups of three before the decimal point.
        let (int, frac) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
        let groups: Vec<&str> = int.split(',').collect();
        let first = groups.first()?;
        if first.is_empty() || first.len() > 3 || groups.iter().skip(1).any(|g| g.len() != 3) {
            return None;
        }
        let mut d = groups.concat();
        if let Some(f) = frac {
            d.push('.');
            d.push_str(f);
        }
        d
    } else {
        s.to_string()
    };
    let b = digits.as_bytes();
    if !b.iter().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return None;
    }
    if !b.first().is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
        return None;
    }
    let mut n: f64 = truncate_to_15_digits(&digits).parse().ok()?;
    if !n.is_finite() {
        return None;
    }
    let sci = digits.contains(['e', 'E']);
    if percent {
        n /= 100.0;
    }
    if neg {
        n = -n;
    }
    let fmt = if currency {
        Some(if digits.contains('.') { "\"$\"#,##0.00" } else { "\"$\"#,##0" })
    } else if percent {
        Some(if digits.contains('.') { "0.00%" } else { "0%" })
    } else if sci {
        Some("0.00E+00")
    } else if has_sep {
        Some(if digits.contains('.') { "#,##0.00" } else { "#,##0" })
    } else {
        None
    };
    Some((n, fmt))
}

/// `1/2` (only with a whole part, else it's a date), `1 1/2`, `0 3/4`.
fn parse_fraction(t: &str) -> Option<f64> {
    let (whole, frac) = t.split_once(' ')?;
    let neg = whole.starts_with('-');
    let w: f64 = whole.trim_start_matches('-').parse().ok()?;
    let (a, b) = frac.trim().split_once('/')?;
    let a: f64 = a.parse().ok()?;
    let b: f64 = b.parse().ok()?;
    if b == 0.0 || !w.is_finite() {
        return None;
    }
    let v = w + a / b;
    Some(if neg { -v } else { v })
}

fn month_from_name(s: &str) -> Option<u32> {
    let l = s.to_ascii_lowercase();
    if l.len() < 3 {
        return None;
    }
    MONTHS.iter().position(|m| m.to_ascii_lowercase().starts_with(&l)).map(|i| i as u32 + 1)
}

/// Time part: `h:mm`, `h:mm:ss`, `h:mm:ss.000`, `mm:ss.000`, `h AM`, with optional AM/PM. `A` and `P`
/// alone stand for AM and PM after a space or minutes (`3 a`, `3:00a`); `3A` is a code, not a time.
/// One of the parts may be past its end, as an amount of time is (`25:00`, `0:90`, `0:0:3600`).
fn parse_time(t: &str) -> Option<(f64, bool, bool)> {
    let t = t.trim();
    let lower = t.to_ascii_lowercase();
    let (body, ampm) = if let Some(b) = lower.strip_suffix("am").or_else(|| lower.strip_suffix('a')) {
        (b.trim().to_string(), Some(false))
    } else if let Some(b) = lower.strip_suffix("pm").or_else(|| lower.strip_suffix('p')) {
        (b.trim().to_string(), Some(true))
    } else {
        (lower.clone(), None)
    };
    let short_code = lower.strip_suffix(['a', 'p']).is_some_and(|hour| !hour.ends_with(' '));
    let parts: Vec<&str> = body.split(':').collect();
    if parts.len() == 1 && (ampm.is_none() || short_code) {
        return None;
    }
    if parts.len() > 3 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let last = parts.len() - 1;
    let digits = |(i, p): (usize, &&str)| p.bytes().all(|b| b.is_ascii_digit() || (b == b'.' && i == last && i > 0));
    if !parts.iter().enumerate().all(digits) {
        return None;
    }
    let mut at: Vec<f64> = parts.iter().map(|p| p.parse().ok()).collect::<Option<_>>()?;
    if ampm.is_none() && last == 1 && parts.get(1).is_some_and(|p| p.contains('.')) {
        at.insert(0, 0.0);
    }
    at.resize(3, 0.0);
    let [mut h, m, s] = at[..] else { return None };
    let past = [h >= 24.0, m >= 60.0, s >= 60.0].into_iter().filter(|past| *past).count();
    if past > usize::from(ampm.is_none()) || m >= 10000.0 || s >= 10000.0 {
        return None;
    }
    if let Some(pm) = ampm {
        if !(0.0..=12.0).contains(&h) {
            return None;
        }
        if h == 12.0 {
            h = 0.0;
        }
        if pm {
            h += 12.0;
        }
    } else if h >= 10000.0 {
        return None;
    }
    Some((time_fraction(h, m, s), parts.len() == 3, ampm.is_some()))
}

/// Chinese dates: `2026年11月10日`, `2026年11月` (the 1st), `11月10日` (this year).
fn parse_cjk_date(t: &str, sys: DateSystem) -> Option<(f64, &'static str)> {
    let num = |s: &str| if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && s.len() <= 4 { s.parse::<i64>().ok() } else { None };
    let (year, rest) = match t.split_once('年') {
        Some((y, r)) => (Some(num(y.trim())?), r.trim()),
        None => (None, t),
    };
    let (m, rest) = rest.split_once('月')?;
    let m = num(m.trim())?;
    let rest = rest.trim();
    match (year, rest) {
        (Some(y), "") => valid_ymd(sys, y, m, 1).map(|s| (s, "yyyy\"年\"m\"月\"")),
        (y, r) => {
            let d = num(r.strip_suffix('日')?.trim())?;
            match y {
                Some(y) => valid_ymd(sys, y, m, d).map(|s| (s, "yyyy\"年\"m\"月\"d\"日\"")),
                None => valid_ymd(sys, current_year(), m, d).map(|s| (s, "m\"月\"d\"日\"")),
            }
        }
    }
}

fn parse_date(t: &str, sys: DateSystem) -> Option<(f64, &'static str)> {
    let t = t.trim().trim_end_matches(',');
    if t.contains('月') {
        return parse_cjk_date(t, sys);
    }
    let num = |s: &str| s.trim().parse::<i64>().ok();
    // ISO yyyy-mm-dd or yyyy/mm/dd
    let seps: &[char] = &['/', '-', '.'];
    let parts: Vec<&str> = t.split(seps).collect();
    if parts.len() == 3 {
        let (a, b, c) = (parts[0].trim(), parts[1].trim(), parts[2].trim());
        if a.len() == 4
            && let (Some(y), Some(m), Some(d)) = (num(a), num(b), num(c))
        {
            return valid_ymd(sys, y, m, d).map(|s| (s, "yyyy-mm-dd"));
        }
        // With dots the year has four digits: `1.2.3` is a version or a section, not a date.
        if (c.len() == 4 || !t.contains('.'))
            && let (Some(m), Some(d), Some(y)) = (num(a), num(b), num(c))
        {
            let y = if c.len() <= 2 { if y < 30 { 2000 + y } else { 1900 + y } } else { y };
            return valid_ymd(sys, y, m, d).map(|s| (s, "m/d/yyyy"));
        }
        // 4-Mar-2026
        if let (Some(d), Some(m), Some(y)) = (num(a), month_from_name(b), num(c)) {
            let y = if c.len() <= 2 { if y < 30 { 2000 + y } else { 1900 + y } } else { y };
            return valid_ymd(sys, y, m as i64, d).map(|s| (s, "d-mmm-yy"));
        }
    }
    if parts.len() == 2 {
        let (a, b) = (parts[0].trim(), parts[1].trim());
        // m/d in the current year is ambiguous without a clock; the current year is
        // used. We accept d-mmm / mmm-d only with month names, and m/d → current year.
        if let (Some(m), Some(d)) = (num(a), num(b)) {
            let y = current_year();
            if (1..=12).contains(&m) && (1..=31).contains(&d) {
                return valid_ymd(sys, y, m, d).map(|s| (s, "d-mmm"));
            }
            // m/yyyy
            if (1..=12).contains(&m) && b.len() == 4 {
                return valid_ymd(sys, d, m, 1).map(|s| (s, "mmm-yy"));
            }
        }
        if let (Some(d), Some(m)) = (num(a), month_from_name(b)) {
            return valid_ymd(sys, current_year(), m as i64, d).map(|s| (s, "d-mmm"));
        }
        if let (Some(m), Some(y)) = (month_from_name(a), num(b)) {
            let y = if b.len() <= 2 { if y < 30 { 2000 + y } else { 1900 + y } } else { y };
            return valid_ymd(sys, y, m as i64, 1).map(|s| (s, "mmm-yy"));
        }
    }
    // "Mar 4, 2026" / "March 4 2026" / "4 March 2026"
    let words: Vec<&str> = t.split([' ', ',']).filter(|w| !w.is_empty()).collect();
    if words.len() == 3 {
        if let (Some(m), Some(d), Some(y)) = (month_from_name(words[0]), num(words[1]), num(words[2])) {
            return valid_ymd(sys, y, m as i64, d).map(|s| (s, "d-mmm-yy"));
        }
        if let (Some(d), Some(m), Some(y)) = (num(words[0]), month_from_name(words[1]), num(words[2])) {
            return valid_ymd(sys, y, m as i64, d).map(|s| (s, "d-mmm-yy"));
        }
    }
    None
}

fn valid_ymd(sys: DateSystem, y: i64, m: i64, d: i64) -> Option<f64> {
    // Typed dates before the date system's first year (or past 9999) stay text.
    let first = if sys == DateSystem::D1904 { 1904 } else { 1900 };
    if !(1..=12).contains(&m) || d < 1 || !(first..=9999).contains(&y) {
        return None;
    }
    let max = crate::date::days_in_month_in(sys, y as i32, m as u32) as i64;
    if d > max {
        return None;
    }
    serial_from_ymd(sys, y, m, d)
}

fn parse_datetime(t: &str, sys: DateSystem) -> Option<(f64, Option<&'static str>)> {
    if let Some((tf, secs, ampm)) = parse_time(t) {
        let f = match (secs, ampm) {
            (false, false) => "h:mm",
            (true, false) => "h:mm:ss",
            (false, true) => "h:mm AM/PM",
            (true, true) => "h:mm:ss AM/PM",
        };
        return Some((tf, Some(f)));
    }
    if let Some((d, f)) = parse_date(t, sys) {
        return Some((d, Some(f)));
    }
    // date + time: split at the last space(s) before a time-looking tail.
    for (i, _) in t.match_indices(' ') {
        let (a, b) = (t.get(..i)?, t.get(i + 1..)?);
        if let (Some((d, _)), Some((tf, _, _))) = (parse_date(a, sys), parse_time(b)) {
            return Some((d + tf, Some("m/d/yyyy h:mm")));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Parsed {
        parse_input(s, DateSystem::D1900)
    }

    #[test]
    fn numbers() {
        assert_eq!(p("42").value, Value::Number(42.0));
        assert_eq!(p("-3.5").value, Value::Number(-3.5));
        assert_eq!(p("1,234").format, Some("#,##0"));
        assert_eq!(p("1,234").value, Value::Number(1234.0));
        assert_eq!(p("1,23").value, Value::text("1,23"));
        assert_eq!(p("12%").value, Value::Number(0.12));
        assert_eq!(p("$1,200.50").value, Value::Number(1200.5));
        assert_eq!(p("$1,200.50").format, Some("\"$\"#,##0.00"));
        assert_eq!(p("(100)").value, Value::Number(-100.0));
        assert_eq!(p("1e3").value, Value::Number(1000.0));
        assert_eq!(p("1 1/2").value, Value::Number(1.5));
        assert_eq!(p(".5").value, Value::Number(0.5));
    }

    #[test]
    fn texts_and_specials() {
        assert_eq!(p("hello").value, Value::text("hello"));
        assert_eq!(p("'123").value, Value::text("123"));
        assert_eq!(p("true").value, Value::Bool(true));
        assert_eq!(p("#N/A").value, Value::Error(CellError::NA));
        assert_eq!(p("e").value, Value::text("e"));
        assert_eq!(p("-").value, Value::text("-"));
        assert_eq!(p("1.2.3.4").value, Value::text("1.2.3.4"));
    }

    /// Seat, unit and part codes, and version numbers, stay the text they were typed as.
    #[test]
    fn codes_that_only_look_like_times_or_dates_are_text() {
        for code in ["3A", "12a", "5P", "2p", "1.2.3", "2.3.1", "10.4.26"] {
            assert_eq!(p(code).value, Value::text(code), "{code}");
            assert_eq!(parse_number_text(code), None, "{code}");
        }
        // Times and dates written as such are still read.
        for time in ["3 a", "3 AM", "3am", "3:00a", "3:00 AM"] {
            assert_eq!(p(time).value, Value::Number(0.125), "{time}");
        }
        for date in ["10.7.2026", "2026.10.7", "10/7/26", "10-7-26"] {
            assert_eq!(p(date).value, Value::Number(46302.0), "{date}");
        }
    }

    #[test]
    fn dates_and_times() {
        assert_eq!(p("10/7/2026").value, Value::Number(46302.0));
        assert_eq!(p("2026-10-07").value, Value::Number(46302.0));
        assert_eq!(p("7-Oct-2026").value, Value::Number(46302.0));
        assert_eq!(p("Oct 7, 2026").value, Value::Number(46302.0));
        assert_eq!(p("2/30/2026").value, Value::text("2/30/2026"));
        assert_eq!(p("12:00").value, Value::Number(0.5));
        assert_eq!(p("6:00 PM").value, Value::Number(0.75));
        assert_eq!(p("12:00 AM").value, Value::Number(0.0));
        assert_eq!(p("10/7/2026 18:00").value, Value::Number(46302.75));
        assert_eq!(p("25:00").value, Value::Number(25.0 / 24.0));
        assert_eq!(p("2026年11月10日").value, Value::Number(46336.0));
        assert_eq!(p("2026年11月10日").format, Some("yyyy\"年\"m\"月\"d\"日\""));
        assert_eq!(p("2026年11月").value, Value::Number(46327.0));
        assert_eq!(p("2026年2月30日").value, Value::text("2026年2月30日"));
        assert_eq!(p("1899/12/31").value, Value::text("1899/12/31"));
        assert_eq!(p("12345678901234567").value, Value::Number(12345678901234500.0));
    }

    #[test]
    fn fictitious_1900_02_29() {
        // The 1900 system accepts 29 February 1900 (serial 60) and keeps 1 March 1900 at 61.
        assert_eq!(p("2/29/1900").value, Value::Number(60.0));
        assert_eq!(p("1900-02-29").value, Value::Number(60.0));
        assert_eq!(p("29-Feb-1900").value, Value::Number(60.0));
        assert_eq!(p("2/28/1900").value, Value::Number(59.0));
        assert_eq!(p("3/1/1900").value, Value::Number(61.0));
        assert_eq!(p("2/29/1901").value, Value::text("2/29/1901"));
        assert_eq!(p("2/30/1900").value, Value::text("2/30/1900"));
        // The 1904 system starts after it.
        assert_eq!(parse_input("2/29/1900", DateSystem::D1904).value, Value::text("2/29/1900"));
        assert_eq!(parse_input("2/29/1904", DateSystem::D1904).value, Value::Number(59.0));
    }
}
