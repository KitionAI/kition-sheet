//! What a filter shows of a column of dates: spans of the calendar (a year, a month, a day …), and a
//! period told from today.

use std::fmt;
use std::str::FromStr;

use kition_sheet_core::date::{DateSystem, DateTime, datetime_from_serial};
use serde::{Deserialize, Serialize};

/// A year, or a month, day, hour, minute or second of one; written as ISO 8601 writes a date, as far
/// as it goes: `2026`, `2026-12`, `2026-12-26`, `2026-12-26T14`, `2026-12-26T14:30`,
/// `2026-12-26T14:30:05`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DateSpan {
    /// The year, then the month, day, hour, minute and second, as far as it goes.
    parts: Vec<u32>,
}

impl DateSpan {
    /// `parts`: the year, then as many of month, day, hour, minute and second as it goes; `None` where
    /// one of them is none.
    pub fn new(parts: &[u32]) -> Option<DateSpan> {
        const FROM_TO: [(u32, u32); 6] = [(0, 9999), (1, 12), (1, 31), (0, 23), (0, 59), (0, 59)];
        let real = parts.iter().zip(FROM_TO).all(|(part, (from, to))| (from..=to).contains(part));
        ((1..=FROM_TO.len()).contains(&parts.len()) && real).then(|| DateSpan { parts: parts.to_vec() })
    }

    /// The year, then the month, day, hour, minute and second, as far as it goes.
    pub fn parts(&self) -> &[u32] {
        &self.parts
    }

    pub fn holds(&self, at: &DateTime) -> bool {
        let Ok(year) = u32::try_from(at.year) else { return false };
        self.parts.iter().eq([year, at.month, at.day, at.hour, at.minute, at.second].iter().take(self.parts.len()))
    }
}

impl fmt::Display for DateSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (part, before) in self.parts.iter().zip(["", "-", "-", "T", ":", ":"]) {
            let width = if before.is_empty() { 4 } else { 2 };
            write!(f, "{before}{part:0width$}")?;
        }
        Ok(())
    }
}

impl From<DateSpan> for String {
    fn from(span: DateSpan) -> String {
        span.to_string()
    }
}

impl TryFrom<String> for DateSpan {
    type Error = String;
    fn try_from(text: String) -> Result<DateSpan, String> {
        text.parse()
    }
}

impl FromStr for DateSpan {
    type Err = String;
    fn from_str(text: &str) -> Result<DateSpan, String> {
        let digits: Vec<u32> = text.split(['-', 'T', ':']).filter_map(|part| part.parse().ok()).collect();
        // Read back as it is written, so what is another spelling of it is none.
        DateSpan::new(&digits)
            .filter(|span| span.to_string() == text)
            .ok_or_else(|| format!("`{text}` is no year, month, day or time of a day: `2026`, `2026-12`, `2026-12-26`, `2026-12-26T14:30`"))
    }
}

/// The dates of a period: told from today, or those of a quarter or a month of any year. A week begins
/// on Sunday.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DatePeriod {
    Yesterday,
    Today,
    Tomorrow,
    LastWeek,
    ThisWeek,
    NextWeek,
    LastMonth,
    ThisMonth,
    NextMonth,
    LastQuarter,
    ThisQuarter,
    NextQuarter,
    LastYear,
    ThisYear,
    NextYear,
    YearToDate,
    Quarter1,
    Quarter2,
    Quarter3,
    Quarter4,
    January,
    February,
    March,
    April,
    May,
    June,
    July,
    August,
    September,
    October,
    November,
    December,
}

impl DatePeriod {
    /// Whether the date of `serial` is in the period on the day of `today`, both serials of `system`.
    pub fn holds(self, system: DateSystem, serial: f64, today: f64) -> bool {
        use DatePeriod::*;
        let (day, today) = (serial.floor(), today.floor());
        let [Some(at), Some(now)] = [day, today].map(|serial| datetime_from_serial(system, serial)) else { return false };
        let days = |after: f64| day == today + after;
        let week = |after: f64| {
            let first = today - f64::from(now.weekday) + after * 7.0;
            first <= day && day < first + 7.0
        };
        // Months counted through the years, and the quarters of three of them.
        let months = |date: &DateTime| i64::from(date.year) * 12 + i64::from(date.month) - 1;
        let month = |after: i64| months(&at) == months(&now) + after;
        let quarter = |after: i64| months(&at).div_euclid(3) == months(&now).div_euclid(3) + after;
        let year = |after: i32| at.year == now.year + after;
        let quarter_is = |number: u32| at.month.div_ceil(3) == number;
        match self {
            Yesterday => days(-1.0),
            Today => days(0.0),
            Tomorrow => days(1.0),
            LastWeek => week(-1.0),
            ThisWeek => week(0.0),
            NextWeek => week(1.0),
            LastMonth => month(-1),
            ThisMonth => month(0),
            NextMonth => month(1),
            LastQuarter => quarter(-1),
            ThisQuarter => quarter(0),
            NextQuarter => quarter(1),
            LastYear => year(-1),
            ThisYear => year(0),
            NextYear => year(1),
            YearToDate => year(0) && day <= today,
            Quarter1 => quarter_is(1),
            Quarter2 => quarter_is(2),
            Quarter3 => quarter_is(3),
            Quarter4 => quarter_is(4),
            January => at.month == 1,
            February => at.month == 2,
            March => at.month == 3,
            April => at.month == 4,
            May => at.month == 5,
            June => at.month == 6,
            July => at.month == 7,
            August => at.month == 8,
            September => at.month == 9,
            October => at.month == 10,
            November => at.month == 11,
            December => at.month == 12,
        }
    }
}

#[cfg(test)]
mod tests {
    use kition_sheet_core::date::serial_from_ymd;

    use super::*;

    #[test]
    fn a_span_is_written_as_far_as_it_goes() {
        for text in ["2026", "2026-12", "2026-12-06", "2026-12-06T04", "2026-12-06T04:30", "2026-12-06T04:30:05"] {
            let span: DateSpan = text.parse().unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(span.to_string(), text);
        }
        for text in ["", "26", "2026-13", "2026-1", "2026-12-32", "2026-12-06 04", "2026-12-06T24", "2026-12-06T04:30:05Z", "12/6/2026"] {
            assert!(text.parse::<DateSpan>().is_err(), "{text}");
        }
        let at = DateTime { year: 2026, month: 12, day: 6, hour: 4, minute: 30, ..DateTime::default() };
        let holds = |text: &str| text.parse::<DateSpan>().is_ok_and(|span| span.holds(&at));
        assert!(holds("2026") && holds("2026-12") && holds("2026-12-06") && holds("2026-12-06T04:30"));
        assert!(!holds("2025") && !holds("2026-11") && !holds("2026-12-07") && !holds("2026-12-06T04:31"));
    }

    #[test]
    fn a_period_is_told_from_today() {
        use DatePeriod::*;
        for system in [DateSystem::D1900, DateSystem::D1904] {
            let serial = |year, month, day| serial_from_ymd(system, year, month, day).unwrap_or_else(|| panic!("a date"));
            // A Thursday.
            let today = serial(2026, 1, 15) + 0.6;
            for (period, first, last) in [
                (Yesterday, (2026, 1, 14), (2026, 1, 14)),
                (Today, (2026, 1, 15), (2026, 1, 15)),
                (Tomorrow, (2026, 1, 16), (2026, 1, 16)),
                (LastWeek, (2026, 1, 4), (2026, 1, 10)),
                (ThisWeek, (2026, 1, 11), (2026, 1, 17)),
                (NextWeek, (2026, 1, 18), (2026, 1, 24)),
                (LastMonth, (2025, 12, 1), (2025, 12, 31)),
                (ThisMonth, (2026, 1, 1), (2026, 1, 31)),
                (NextMonth, (2026, 2, 1), (2026, 2, 28)),
                (LastQuarter, (2025, 10, 1), (2025, 12, 31)),
                (ThisQuarter, (2026, 1, 1), (2026, 3, 31)),
                (NextQuarter, (2026, 4, 1), (2026, 6, 30)),
                (LastYear, (2025, 1, 1), (2025, 12, 31)),
                (ThisYear, (2026, 1, 1), (2026, 12, 31)),
                (NextYear, (2027, 1, 1), (2027, 12, 31)),
                (YearToDate, (2026, 1, 1), (2026, 1, 15)),
            ] {
                let [first, last] = [first, last].map(|(year, month, day)| serial(year, month, day));
                let holds = |at: f64| period.holds(system, at, today);
                assert!(holds(first) && holds(last) && holds(last + 0.99), "{period:?}");
                assert!(!holds(first - 1.0) && !holds(last + 1.0), "{period:?}");
            }
            // Of any year.
            let holds = |period: DatePeriod, month| period.holds(system, serial(1999, month, 10), today);
            assert!(holds(Quarter2, 4) && holds(Quarter2, 6) && !holds(Quarter2, 7) && holds(Quarter4, 12));
            assert!(holds(February, 2) && !holds(February, 3) && holds(December, 12));
        }
    }
}
