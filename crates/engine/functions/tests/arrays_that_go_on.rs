//! An array of a whole column holds the rows that have something in them and says with what it goes on. Every
//! function gives for it what it gives for the array with all of its rows.

use std::fmt::Write;

use kition_sheet_core::{Array, CellError, DateSystem, Further, Value};
use kition_sheet_functions::{Arg, Ctx, all, call};

struct Fixed;

impl Ctx for Fixed {
    fn date_system(&self) -> DateSystem {
        DateSystem::D1900
    }
    fn now_serial(&self) -> f64 {
        46_022.5
    }
    fn random(&mut self) -> f64 {
        0.5
    }
}

/// The next of a fixed row of numbers, below `n`.
fn pick(seed: &mut u64, n: usize) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % n as u64) as usize
}

fn value(seed: &mut u64) -> Value {
    match pick(seed, 16) {
        0 | 1 => Value::Empty,
        2 => Value::text("b"),
        3 => Value::text(""),
        4 => Value::Bool(true),
        5 => Value::Bool(false),
        6 => Value::Error(CellError::NA),
        n => Value::Number([0.0, 1.0, 2.0, 3.0, 5.0, 0.5, -1.0, 1.0, 2.0][n - 7]),
    }
}

/// What stands for blank cells in most formulas, and whatever else.
fn goes_on_with(seed: &mut u64) -> Value {
    match pick(seed, 6) {
        0 | 1 => Value::Empty,
        2 => Value::Number(0.0),
        3 => Value::Bool(pick(seed, 2) == 0),
        _ => value(seed),
    }
}

fn near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a == b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-3),
        (Value::Array(a), Value::Array(b)) => {
            let (a, b) = (a.to_its_end(), b.to_its_end());
            (a.rows, a.cols) == (b.rows, b.cols) && a.data.iter().zip(&b.data).all(|(a, b)| near(a, b))
        }
        // An array of one value and that value are the same.
        (Value::Array(a), one) | (one, Value::Array(a)) if a.all_rows() == 1 && a.all_cols() == 1 => a.data.first().is_some_and(|a| near(a, one)),
        _ => a == b,
    }
}

fn unknown(v: &Value) -> bool {
    matches!(v, Value::Array(a) if a.further.as_ref().is_some_and(|f| !f.is_known()))
}

#[test]
fn every_function_gives_the_same_for_an_array_that_goes_on_and_for_all_of_it() {
    let (mut wrong, mut compared) = (String::new(), 0);
    for spec in all().iter().filter(|spec| !spec.volatile) {
        let mut seed = spec.name.bytes().fold(0x9E37_79B9_7F4A_7C15_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)) | 1;
        let mut told = 0;
        for _ in 0..800 {
            let args = spec.min_args + pick(&mut seed, 1 + (spec.max_args - spec.min_args).min(3));
            let (held, count, down) = (1 + pick(&mut seed, 5), 1 + pick(&mut seed, 6), pick(&mut seed, 4) > 0);
            let mut short: Vec<Value> = Vec::new();
            for _ in 0..args {
                short.push(match pick(&mut seed, 5) {
                    0 | 1 => {
                        let wide = [1, 1, 1, 2, 3][pick(&mut seed, 5)];
                        // Of two sheets one may hold more rows than the other, of as many.
                        let all = held + count;
                        let held = if pick(&mut seed, 4) == 0 { 1 + pick(&mut seed, all - 1) } else { held };
                        let (rows, cols) = if down { (held, wide) } else { (wide, held) };
                        let data = (0..rows * cols).map(|_| value(&mut seed)).collect();
                        let a = Array::new(rows, cols, data).unwrap();
                        let count = if pick(&mut seed, 5) == 0 { 1 + pick(&mut seed, 6) } else { all - held };
                        Value::from(a.and_on(down, count, (0..wide).map(|_| goes_on_with(&mut seed)).collect()))
                    }
                    // `ROW(A:A)`, or `COLUMN(1:1)`.
                    2 if pick(&mut seed, 3) == 0 => {
                        let data: Vec<Value> = (1..=held).map(|n| Value::Number(n as f64)).collect();
                        let a = if down { Array::column(data) } else { Array::row(data) };
                        Value::from(Array { further: Some(Box::new(Further { down, count, line: Vec::new(), by_one: true })), ..a })
                    }
                    _ => value(&mut seed),
                });
            }
            if !short.iter().any(|v| matches!(v, Value::Array(_))) {
                continue;
            }
            let whole: Vec<Value> = short.iter().map(|v| if let Value::Array(a) = v { a.to_its_end().into() } else { v.clone() }).collect();
            let given = |values: &[Value]| -> Vec<Arg> {
                values.iter().map(|v| Arg { value: v.clone(), from_ref: matches!(v, Value::Array(_)), left_out: false }).collect()
            };
            let (a, b) = (call(spec, &given(&short), &mut Fixed), call(spec, &given(&whole), &mut Fixed));
            if unknown(&a) {
                continue;
            }
            compared += 1;
            if !near(&a, &b) && told < 2 {
                told += 1;
                let _ = writeln!(wrong, "{}\n  given {short:?}\n  got   {a:?}\n  whole {b:?}", spec.name);
            }
        }
    }
    assert!(compared > 20_000, "only {compared} were compared");
    assert!(wrong.is_empty(), "{wrong}");
}
