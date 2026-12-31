//! Formula text conversion between the model (canonical text, no `=`) and files (`_xlfn.`
//! prefixes for newer functions).

use kition_sheet_formula::Expr;
use kition_sheet_formula::given::{self, Names};
use kition_sheet_model::Formula;

/// Formula text for a file. `names` are the workbook's where the formula stands.
pub fn to_file(f: &Formula, names: Names) -> String {
    match f.expr() {
        Some(e) => expr_to_file(e, names),
        None => f.text.clone(),
    }
}

/// Arbitrary formula text (names, CF, validation) for a file. Unparseable text is kept.
pub fn text_to_file(text: &str, names: Names) -> String {
    let body = text.strip_prefix('=').unwrap_or(text);
    match kition_sheet_formula::parse(body) {
        Ok(e) => expr_to_file(e, names),
        Err(_) => body.to_string(),
    }
}

const ETA_PREFIX: &str = "_xleta.";

/// The argument of a function that takes a LAMBDA, where a bare function name (`SUM`) stands
/// for one (eta reduction), which files write as `_xleta.SUM`.
fn lambda_position(name: &str, count: usize) -> Option<usize> {
    match name {
        "GROUPBY" | "BYROW" | "BYCOL" => Some(if name == "GROUPBY" { 2 } else { 1 }),
        "PIVOTBY" => Some(3),
        "REDUCE" | "SCAN" | "MAKEARRAY" => Some(2),
        "MAP" => count.checked_sub(1),
        _ => None,
    }
}

/// The formula `e` for a file, with the prefixes and the functions it has there.
pub(crate) fn expr_to_file(e: Expr, names: Names) -> String {
    let e = given::as_written(e, names).map(&mut |x| match x {
        Expr::Call(name, mut args) => {
            if let Some(at) = lambda_position(&name, args.len())
                && let Some(Expr::Name(n)) = args.get_mut(at)
                && !n.contains('.')
            {
                *n = format!("{ETA_PREFIX}{}", n.to_ascii_uppercase());
            }
            match crate::tables::file_function_name(&name) {
                Some(n) => Expr::Call(n, args),
                None => Expr::Call(name, args),
            }
        }
        // Files have no `#` operator: they store `A1#` as `_xlfn.ANCHORARRAY(A1)`.
        Expr::Unary(kition_sheet_formula::UnOp::Spill, r) => Expr::Call("_xlfn.ANCHORARRAY".into(), vec![*r]),
        // Nor `@`: `@A1:A3` is `_xlfn.SINGLE(A1:A3)`.
        Expr::Unary(kition_sheet_formula::UnOp::At, x) => {
            let x = match *x {
                Expr::Paren(x) if !matches!(*x, Expr::Binary(kition_sheet_formula::BinOp::Union, ..)) => *x,
                x => x,
            };
            Expr::Call("_xlfn.SINGLE".into(), vec![x])
        }
        other => other,
    });
    kition_sheet_formula::print(&e)
}

/// Formula text read from a file → model text (the parser strips the prefixes).
pub fn from_file(text: &str) -> String {
    let body = text.strip_prefix('=').unwrap_or(text);
    match kition_sheet_formula::parse(body) {
        Ok(e) => kition_sheet_formula::print(&e),
        Err(_) => body.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A formula whose workbook is not known.
    fn to_file(f: &Formula) -> String {
        super::to_file(f, &given::unknown)
    }

    fn text_to_file(text: &str) -> String {
        super::text_to_file(text, &given::unknown)
    }

    #[test]
    fn spill_references() {
        assert_eq!(to_file(&Formula::new("SUM(Sheet1!$D$1#)+B2#")), "SUM(_xlfn.ANCHORARRAY(Sheet1!$D$1))+_xlfn.ANCHORARRAY(B2)");
        assert_eq!(text_to_file("=Sheet1!$D$1#"), "_xlfn.ANCHORARRAY(Sheet1!$D$1)");
        assert_eq!(from_file("SUM(_xlfn.ANCHORARRAY(Sheet1!$D$1))+_xlfn.ANCHORARRAY(B2)"), "SUM(Sheet1!$D$1#)+B2#");
    }

    #[test]
    fn one_cell_of_a_range() {
        assert_eq!(to_file(&Formula::new("SUM(@A1:A3,B1)")), "SUM(_xlfn.SINGLE(A1:A3),B1)");
        assert_eq!(to_file(&Formula::new("@(A1:A3*2)")), "_xlfn.SINGLE(A1:A3*2)");
        assert_eq!(to_file(&Formula::new("@Data[In]&@Rates")), "_xlfn.SINGLE(Data[In])&_xlfn.SINGLE(Rates)");
        // More than one area is one argument with brackets.
        assert_eq!(to_file(&Formula::new("@(A1:A3,C1:C3)")), "_xlfn.SINGLE((A1:A3,C1:C3))");
        for formula in ["SUM(@A1:A3,B1)", "@(A1:A3*2)", "@Data[In]&@Rates", "@(A1:A3,C1:C3)", "-@A1:A3", "@FILTER(A1:A3,B1:B3)"] {
            assert_eq!(from_file(&text_to_file(formula)), formula);
        }
        // The mark of one row in a reference to a table is not the operator.
        assert_eq!(text_to_file("Data[@In]*2"), "Data[@In]*2");
    }

    #[test]
    fn prefixes() {
        assert_eq!(to_file(&Formula::new("XLOOKUP(1,A:A,B:B)+SUM(A1)")), "_xlfn.XLOOKUP(1,A:A,B:B)+SUM(A1)");
        assert_eq!(to_file(&Formula::new("FILTER(A1:A3,B1:B3)")), "_xlfn._xlws.FILTER(A1:A3,B1:B3)");
        assert_eq!(from_file("_xlfn.XLOOKUP(1,A:A,B:B)"), "XLOOKUP(1,A:A,B:B)");
        // A bare function name standing for a LAMBDA.
        assert_eq!(to_file(&Formula::new("GROUPBY(A2:A6,C2:C6,SUM)")), "_xlfn.GROUPBY(A2:A6,C2:C6,_xleta.SUM)");
        assert_eq!(to_file(&Formula::new("BYROW(A1:C3,max)")), "_xlfn.BYROW(A1:C3,_xleta.MAX)");
        assert_eq!(from_file("_xlfn.GROUPBY(A2:A6,C2:C6,_xleta.SUM)"), "GROUPBY(A2:A6,C2:C6,SUM)");
        assert_eq!(from_file("_xlfn.PIVOTBY(A2:A6,B2:B6,C2:C6,_xlfn._xleta.AVERAGE)"), "PIVOTBY(A2:A6,B2:B6,C2:C6,AVERAGE)");
        assert_eq!(text_to_file("=IFS(A1>0,1)"), "_xlfn.IFS(A1>0,1)");
    }

    #[test]
    fn let_lambda_params() {
        assert_eq!(to_file(&Formula::new("LET(x,1,x+1)")), "_xlfn.LET(_xlpm.x,1,_xlpm.x+1)");
        assert_eq!(to_file(&Formula::new("LET(x,A1*2,y,x+1,x*y)")), "_xlfn.LET(_xlpm.x,A1*2,_xlpm.y,_xlpm.x+1,_xlpm.x*_xlpm.y)");
        assert_eq!(to_file(&Formula::new("LAMBDA(a,b,a^2+b)(3,4)")), "_xlfn.LAMBDA(_xlpm.a,_xlpm.b,_xlpm.a^2+_xlpm.b)(3,4)");
        // A name outside the scope stays a plain defined name.
        assert_eq!(to_file(&Formula::new("LET(x,1,x)+x")), "_xlfn.LET(_xlpm.x,1,_xlpm.x)+x");
        assert_eq!(from_file("_xlfn.LET(_xlpm.x,1,_xlpm.x+1)"), "LET(x,1,x+1)");
        assert_eq!(from_file("_xlfn.LAMBDA(_xlpm.a,_xlpm.a*2)(3)"), "LAMBDA(a,a*2)(3)");
        // One that would be a cell without the prefix has it, once; so may a name of the workbook.
        assert_eq!(from_file("_xlfn.LET(_xlpm.a1,1,_xlpm.a1+1)"), "LET(_xlpm.a1,1,_xlpm.a1+1)");
        assert_eq!(to_file(&Formula::new("LET(_xlpm.a1,1,_xlpm.a1+1)")), "_xlfn.LET(_xlpm.a1,1,_xlpm.a1+1)");
        assert_eq!(from_file("_xlpm.rate*2"), "_xlpm.rate*2");
        // Two that would be one without it, or with it, stay two.
        for file in ["_xlfn.LET(_xlpm.rate,2,rate+_xlpm.rate)", "_xlfn.LET(_xlpm._xlpm.rate,2,_xlpm.rate+_xlpm._xlpm.rate)"] {
            assert_eq!(to_file(&Formula::new(&from_file(file))), file);
        }
        assert_eq!(
            to_file(&Formula::new("LET(_xlpm.n,1,LET(n,2,_xlpm.n+n))")),
            "_xlfn.LET(_xlpm._xlpm.n,1,_xlfn.LET(_xlpm.n,2,_xlpm._xlpm.n+_xlpm.n))"
        );
        // However many of them the workbook's names have.
        let of = |count: usize| "_xlpm.".repeat(count) + "n";
        let formula = |own: &str| format!("LET({own},2,{own}+{}+{}+{}+{})", of(1), of(2), of(3), of(4));
        assert_eq!(from_file(&formula(&of(7))), formula("n"));
        assert_eq!(to_file(&Formula::new(&formula("n"))), format!("_xlfn.{}", formula(&of(5))));
        // A LET-bound LAMBDA called by name.
        assert_eq!(to_file(&Formula::new("LET(f,LAMBDA(x,x*2),f(3))")), "_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2),_xlpm.F(3))");
        assert_eq!(from_file("_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2),_xlpm.f(3))"), "LET(f,LAMBDA(x,x*2),F(3))");
    }

    /// Beside a value that is called like a function, a call is the function's, and has no prefix;
    /// beside a LAMBDA it is that one's.
    #[test]
    fn a_function_beside_a_value_called_like_it() {
        for (typed, file) in [
            ("LET(count,3,COUNT(A1:A3)+count)", "_xlfn.LET(_xlpm.count,3,COUNT(A1:A3)+_xlpm.count)"),
            ("LET(offset,1,SUM(OFFSET(A1,offset,0,2,1)*2))", "_xlfn.LET(_xlpm.offset,1,SUM(OFFSET(A1,_xlpm.offset,0,2,1)*2))"),
            ("LET(count,LET(a,1,a+1),COUNT(A1:A3)+count)", "_xlfn.LET(_xlpm.count,_xlfn.LET(_xlpm.a,1,_xlpm.a+1),COUNT(A1:A3)+_xlpm.count)"),
            ("LET(max,IF(Rate>1,Rate*2,3),MAX(max,4))", "_xlfn.LET(_xlpm.max,IF(Rate>1,Rate*2,3),MAX(_xlpm.max,4))"),
            (
                "LET(f,LAMBDA(x,x*2),count,F(3),COUNT(A1:A3)+count)",
                "_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2),_xlpm.count,_xlpm.F(3),COUNT(A1:A3)+_xlpm.count)",
            ),
            ("LAMBDA(count,COUNT(A1:A3)+count)(3)", "_xlfn.LAMBDA(_xlpm.count,COUNT(A1:A3)+_xlpm.count)(3)"),
            ("REDUCE(0,A1:A3,LAMBDA(sum,v,SUM(sum,v)))", "_xlfn.REDUCE(0,A1:A3,_xlfn.LAMBDA(_xlpm.sum,_xlpm.v,SUM(_xlpm.sum,_xlpm.v)))"),
            ("LET(sum,LAMBDA(x,x*2),SUM(3))", "_xlfn.LET(_xlpm.sum,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2),_xlpm.SUM(3))"),
            (
                "LET(f,LAMBDA(x,LAMBDA(y,x+y)),sum,F(1),SUM(2))",
                "_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlfn.LAMBDA(_xlpm.y,_xlpm.x+_xlpm.y)),_xlpm.sum,_xlpm.F(1),_xlpm.SUM(2))",
            ),
        ] {
            assert_eq!(to_file(&Formula::new(typed)), file);
            assert_eq!(from_file(file), typed);
        }
    }
}
