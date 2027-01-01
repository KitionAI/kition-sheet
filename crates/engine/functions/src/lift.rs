//! Automatic array lifting: a function given an array where it expects a scalar is applied to
//! each element, broadcasting single rows/columns like dynamic arrays.

use kition_sheet_core::{Together, Value};

use crate::util::MAX_CELLS;
use crate::{Arg, Ctx, FnSpec};

pub(crate) fn call_lifted(spec: &FnSpec, args: &[Arg], ctx: &mut dyn Ctx) -> Value {
    let scalars = || args.iter().enumerate().filter(|(i, _)| spec.is_scalar_arg(*i)).map(|(_, a)| &a.value);
    if !scalars().any(|v| matches!(v, Value::Array(_))) {
        return (spec.imp)(args, ctx);
    }
    let size = Together::of(scalars());
    // Each of its numbers is another.
    let size = if spec.name == "RANDBETWEEN" { size.to_its_end() } else { size };
    let mut cell_args: Vec<Arg> = args.to_vec();
    let all = size.array(MAX_CELLS as u64, |r, c| {
        for (i, a) in args.iter().enumerate() {
            if spec.is_scalar_arg(i)
                && let Value::Array(arr) = &a.value
                && let Some(slot) = cell_args.get_mut(i)
            {
                let v = arr.get_broadcast(r, c);
                slot.value = if let Value::Array(inner) = &v { inner.data.first().cloned().unwrap_or(Value::Empty) } else { v };
            }
        }
        match (spec.imp)(&cell_args, ctx) {
            Value::Array(a) => a.data.first().cloned().unwrap_or(Value::Empty),
            v => v,
        }
    });
    match all {
        Value::Array(a) if a.rows == 1 && a.cols == 1 && a.further.is_none() => a.data.first().cloned().unwrap_or(Value::Empty),
        all => all,
    }
}

#[cfg(test)]
mod tests {
    use kition_sheet_core::{CellError, Value};

    use crate::util::testutil::*;
    use crate::util::{R, num};
    use crate::{Arg, Ctx, FnSpec};

    fn add(a: &[Arg], _c: &mut dyn Ctx) -> R<Value> {
        Ok(Value::Number(num(a, 0)? + num(a, 1)?))
    }

    fn spec() -> FnSpec {
        f!("ADD2", 2, 2, MathTrig, &[true, true], "ADD2(a, b)", "Adds two numbers.", add)
    }

    #[test]
    fn broadcasts_row_and_column() {
        let s = spec();
        let out = crate::call(&s, &[av(row(&[1.0, 2.0, 3.0])), av(col(&[10.0, 20.0]))], &mut TestCtx::default());
        assert_eq!(rows_of(&out), vec![vec![nv(11.0), nv(12.0), nv(13.0)], vec![nv(21.0), nv(22.0), nv(23.0)]]);
    }

    #[test]
    fn mismatched_sizes_pad_with_na() {
        let s = spec();
        let out = crate::call(&s, &[av(row(&[1.0, 2.0, 3.0])), av(row(&[1.0, 1.0]))], &mut TestCtx::default());
        assert_eq!(rows_of(&out), vec![vec![nv(2.0), nv(3.0), Value::Error(CellError::NA)]]);
    }

    #[test]
    fn single_cell_unwraps_and_arity() {
        let s = spec();
        let out = crate::call(&s, &[rf(col(&[4.0])), n(1.0)], &mut TestCtx::default());
        assert_eq!(out, nv(5.0));
        is_err(crate::call(&s, &[n(1.0)], &mut TestCtx::default()), CellError::Value);
        let huge = crate::call(
            &s,
            &[av(kition_sheet_core::Array::filled(1, 100_000, nv(1.0)).into()), av(kition_sheet_core::Array::filled(100_000, 1, nv(1.0)).into())],
            &mut TestCtx::default(),
        );
        is_err(huge, CellError::Num);
    }
}
