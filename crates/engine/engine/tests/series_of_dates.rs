//! Fill › Series with dates: each unit counts on from the first cell, and a series that would leave the dates there are
//! is refused with a reason, with no cell filled, however far its step goes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::time::{Duration, Instant};

use kition_sheet_core::date::{DateSystem, datetime_from_serial, serial_from_ymd};
use kition_sheet_core::{CellRef, Value as CellValue};
use kition_sheet_engine::Session;
use serde_json::{Value, json};

fn day(year: i64, month: i64, date: i64) -> f64 {
    serial_from_ymd(DateSystem::D1900, year, month, date).unwrap()
}

/// A sheet with `start` in A1, filled down `rows` cells.
fn filled(start: f64, rows: u32, params: Value) -> (Session, Result<Value, String>) {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.set", json!({ "cell": "A1", "input": start.to_string() })).unwrap();
    let mut given = json!({ "range": format!("A1:A{rows}"), "direction": "columns", "kind": "date" });
    given.as_object_mut().unwrap().extend(params.as_object().unwrap().clone());
    let done = s.execute("edit.fillSeries", given).map_err(|error| error.to_string());
    (s, done)
}

/// The numbers from A1 down to the first empty cell.
fn column(s: &Session) -> Vec<f64> {
    let sheet = s.doc().unwrap().wb.active().unwrap();
    let held = (0..).map(|row| sheet.value(CellRef::new(row, 0)));
    held.map_while(|value| if let CellValue::Number(n) = value { Some(n) } else { None }).collect()
}

#[test]
#[allow(clippy::disallowed_methods)] // a native test: the clock is read off wasm
fn a_series_that_leaves_the_dates_ends_with_a_reason() {
    let today = day(2027, 1, 1);
    for (rows, params) in [
        (3, json!({ "dateUnit": "weekday", "step": 3_000_000 })),
        (40_000, json!({ "dateUnit": "weekday", "step": -1 })),
        (40_000, json!({ "dateUnit": "weekday", "step": 1_000 })),
        (3, json!({ "dateUnit": "weekday", "step": 1e300 })),
        (3, json!({ "dateUnit": "day", "step": 3_000_000 })),
        (60_000, json!({ "dateUnit": "day", "step": -1 })),
        (20_000, json!({ "dateUnit": "month", "step": 12 })),
        (3, json!({ "dateUnit": "month", "step": -1e300 })),
        (300, json!({ "dateUnit": "year", "step": -1 })),
        (3, json!({ "dateUnit": "year", "step": 8_000 })),
    ] {
        let begun = Instant::now();
        let (s, done) = filled(today, rows, params.clone());
        assert!(begun.elapsed() < Duration::from_secs(20), "{params} took {:?}", begun.elapsed());
        let why = done.expect_err(&format!("{params} leaves the dates"));
        assert!(why.contains("goes past the first or the last date there is"), "{params}: {why}");
        assert_eq!(column(&s), [today], "{params}: nothing is filled");
    }
}

/// A stop value ends it at the last date before, also where the next one is past the dates.
#[test]
fn a_stop_value_ends_the_series_before_the_dates_do() {
    let last = day(9999, 12, 31);
    for unit in ["day", "weekday", "month", "year"] {
        let (s, done) = filled(day(9990, 1, 1), 40_000, json!({ "dateUnit": unit, "stop": last }));
        done.unwrap_or_else(|why| panic!("{unit}: {why}"));
        let filled = column(&s);
        assert!(filled.len() > 9 && filled[filled.len() - 1] <= last, "{unit}: {} cells", filled.len());
        assert!(filled.windows(2).all(|pair| pair[0] < pair[1]), "{unit}: each is a later date");
        let (s, done) = filled_back(unit);
        done.unwrap_or_else(|why| panic!("{unit}, back: {why}"));
        let filled = column(&s);
        assert!(filled.len() > 9 && filled.windows(2).all(|pair| pair[0] > pair[1]), "{unit}, back: each is an earlier date");
    }
}

fn filled_back(unit: &str) -> (Session, Result<Value, String>) {
    filled(day(1910, 12, 31), 40_000, json!({ "dateUnit": unit, "step": -1, "stop": day(1900, 1, 2) }))
}

/// Columns are filled each by itself: one that does not start with a date goes on by the step, and the dates beside it are
/// filled all the same.
#[test]
fn a_column_that_starts_with_no_date_does_not_stop_the_others() {
    let today = day(2027, 1, 1);
    let first = [("day", day(2027, 1, 2)), ("weekday", day(2027, 1, 4)), ("month", day(2027, 2, 1)), ("year", day(2028, 1, 1))];
    for (unit, next) in first {
        for other in [-200.0, 3_000_000.0] {
            let mut s = Session::new();
            s.new_workbook();
            s.execute("range.setValues", json!({ "range": "A1", "values": [[today, other, "text"]] })).unwrap();
            s.execute("edit.fillSeries", json!({ "range": "A1:C10", "direction": "columns", "kind": "date", "dateUnit": unit }))
                .unwrap_or_else(|why| panic!("{unit}, beside {other}: {why}"));
            let sheet = s.doc().unwrap().wb.active().unwrap();
            let at = |row, col| sheet.value(CellRef::new(row, col));
            assert_eq!(at(1, 0), CellValue::Number(next), "{unit}, beside {other}");
            assert!(matches!(at(9, 0), CellValue::Number(last) if last > next), "{unit}, beside {other}");
            for row in 0..10 {
                assert_eq!(at(row, 1), CellValue::Number(other + f64::from(row)), "{unit}, from {other}, row {row}");
            }
            assert_eq!(at(1, 2), CellValue::Empty, "{unit}: nothing goes on from text");
        }
    }
}

/// Weekdays, months and years are counted whole. A step that leaves none of them would put the same date in every cell, a
/// million of them down a column with a stop value: it is refused with a reason, and nothing is filled.
#[test]
fn a_step_of_less_than_one_month_is_refused_before_a_cell_is_filled() {
    let today = day(2027, 1, 1);
    for unit in ["weekday", "month", "year"] {
        for (step, stop) in [(0.5, day(2030, 1, 1)), (-0.5, day(2000, 1, 1))] {
            let (s, done) = filled(today, 1_048_576, json!({ "dateUnit": unit, "step": step, "stop": stop }));
            let why = done.expect_err(&format!("{step} by {unit}"));
            assert!(why.contains("Give a whole number"), "{step} by {unit}: {why}");
            assert_eq!(column(&s), [today], "{step} by {unit}: nothing is filled");
        }
        let (s, done) = filled(today, 3, json!({ "dateUnit": unit, "step": 1.5 }));
        done.unwrap();
        assert_eq!(column(&s).len(), 3, "1.5 by {unit} goes on as before");
    }
    let (s, done) = filled(today, 3, json!({ "dateUnit": "day", "step": 0.5 }));
    done.unwrap();
    assert_eq!(column(&s), [today, today + 0.5, today + 1.0], "half a day is a time");
}

/// Every step from every day of a week is as many weekdays on, as counted one by one.
#[test]
fn weekdays_are_counted_one_by_one_whatever_the_step() {
    for from in 0..7 {
        for step in (-23..=23).filter(|step| *step != 0) {
            let start = day(2027, 1, 1) + f64::from(from);
            let (s, done) = filled(start, 4, json!({ "dateUnit": "weekday", "step": step }));
            done.unwrap();
            let mut expected = vec![start];
            for _ in 0..3 {
                let mut date = *expected.last().unwrap();
                let mut left = i32::abs(step);
                while left > 0 {
                    date += f64::from(step.signum());
                    let weekday = datetime_from_serial(DateSystem::D1900, date).unwrap().weekday;
                    left -= i32::from(weekday != 0 && weekday != 6);
                }
                expected.push(date);
            }
            assert_eq!(column(&s), expected, "{step} weekdays from day {from}");
        }
    }
}
