use super::*;
use crate::adjust::{Axis, Edit, adjust, rename_sheet, shift_relative};

fn rt(src: &str) -> String {
    print(&parse(src).unwrap_or_else(|e| panic!("{src}: {e}")))
}

#[test]
fn roundtrips() {
    for f in [
        "1+2*3",
        "SUM(A1:B2)",
        "SUM($A$1:B$2,C3)",
        "IF(A1>0,\"yes\",\"no\")",
        "-2^2",
        "A1%",
        "Sheet2!A1+'My Sheet'!$B$3",
        "SUM(Sheet1:Sheet3!A1)",
        "SUM(A:A)",
        "SUM(3:5)",
        "{1,2;3,4}",
        "{-1,\"a\",TRUE,#N/A}",
        "VLOOKUP(A1,Table1[#All],2,FALSE)",
        "Table1[Sales]",
        "Table1[@Sales]",
        "Table1[[#Headers],[A]:[C]]",
        "\"a\"\"b\"&C1",
        "SUM((A1:A3,C1:C3))",
        "A1:C3 B2:B5",
        "LAMBDA(x,x+1)(2)",
        "F(1,,3)",
        "@A1:A10",
        "A1<>B1",
        "A1<=B1",
        "#REF!+1",
        "1E+20",
        "MyName*2",
        "Sheet1!MyName",
        "SUM(A1:B2) ",
    ] {
        let p = rt(f);
        assert_eq!(p, f.trim(), "round trip of {f}");
    }
}

#[test]
fn normalises() {
    assert_eq!(rt("=sum(a1:b2)"), "SUM(A1:B2)");
    assert_eq!(rt("= 1 + 2"), "1+2");
    assert_eq!(rt("_xlfn.XLOOKUP(1,A:A,B:B)"), "XLOOKUP(1,A:A,B:B)");
    assert_eq!(rt("true"), "TRUE");
    assert_eq!(rt("'Sheet1'!A1"), "Sheet1!A1");
}

#[test]
fn the_names_let_and_lambda_give_are_read_without_the_files_prefix() {
    assert_eq!(rt("_xlfn.LET(_xlpm.n,2,_xlpm.n*3)"), "LET(n,2,n*3)");
    assert_eq!(rt("_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2),_xlpm.f(3))"), "LET(f,LAMBDA(x,x*2),F(3))");
    // A save put the prefix there once more, each time.
    assert_eq!(rt("LET(_xlpm._xlpm.n,2,LET(_xlpm.m,_xlpm._xlpm.n,_xlpm.m*_xlpm._xlpm.N))"), "LET(n,2,LET(m,n,m*N))");
    // A name of the workbook may be called so, and a name is given only where the formula says.
    assert_eq!(rt("_xlpm.rate*2"), "_xlpm.rate*2");
    assert_eq!(rt("LET(_xlpm.n,2,_xlpm.n)+_xlpm.n"), "LET(n,2,n)+_xlpm.n");
    assert_eq!(rt("LET(_xlpm.n,_xlpm.n,_xlpm.n)"), "LET(n,_xlpm.n,n)");
    // Beside a name of the workbook that is called the same: the other one without the prefix.
    for f in ["LET(_xlpm.rate,2,rate+_xlpm.rate)", "LET(_xlpm.a,1,LET(a,2,_xlpm.a+a))", "LET(_xlpm.f,LAMBDA(x,x),SUM(_xlpm.f(1),F(2)))"] {
        assert_eq!(parse(f).unwrap(), parse(&print(&parse(f).unwrap())).unwrap());
        assert!(rt(f).to_ascii_lowercase().contains("_xlpm."), "{}", rt(f));
    }
    // Without the prefix these are a cell and columns.
    assert_eq!(rt("LET(_xlpm.a1,2,_xlpm.a1+1)"), "LET(_xlpm.a1,2,_xlpm.a1+1)");
    assert_eq!(rt("LET(_xlpm.a,A1,_xlpm.b,B2,_xlpm.a:_xlpm.b)"), "LET(_xlpm.a,A1,_xlpm.b,B2,_xlpm.a:_xlpm.b)");
}

/// A parameter in square brackets may be left out. Files write it as `_xlop.y` where the LAMBDA has it
/// and as `_xlpm.y` where it is used.
#[test]
fn parameters_that_may_be_left_out() {
    for f in ["LAMBDA(x,[y],IF(ISOMITTED(y),x,x+y))(3)", "LAMBDA([a],[b],a&b)()", "LET(f,LAMBDA([n],n),F())", "LAMBDA([y],Sales[y]+[@y]+y)(1)"] {
        assert_eq!(rt(f), f);
    }
    assert!(matches!(parse("LAMBDA(x,[y],y)"), Ok(Expr::Call(_, args)) if args[1] == Expr::Optional("y".into())));
    assert_eq!(
        rt("_xlfn.LAMBDA(_xlpm.x,_xlop.y,IF(_xlfn.ISOMITTED(_xlpm.y),_xlpm.x,_xlpm.x+_xlpm.y))(3)"),
        "LAMBDA(x,[y],IF(ISOMITTED(y),x,x+y))(3)"
    );
    assert_eq!(rt("_xlfn.LAMBDA(_xlop.x,5)()"), "LAMBDA([x],5)()");
    // One that would be a cell keeps the prefix.
    assert_eq!(rt("LAMBDA(_xlop.a1,_xlpm.a1*2)(3)"), "LAMBDA(_xlop.a1,_xlpm.a1*2)(3)");
    let written = |f: &str| print(&crate::given::as_written(parse(f).unwrap(), &crate::given::unknown));
    assert_eq!(written("LAMBDA(x,[y],x+y)(1)"), "LAMBDA(_xlpm.x,_xlop.y,_xlpm.x+_xlpm.y)(1)");
    assert_eq!(written("LAMBDA([sum],SUM(1,sum))()"), "LAMBDA(_xlop.sum,SUM(1,_xlpm.sum))()");
    // They come last.
    for f in ["LAMBDA([x],y,x+y)(1,2)", "LAMBDA(a,[b],c,a)", "_xlfn.LAMBDA(_xlop.x,_xlpm.y,_xlpm.x)"] {
        assert!(parse(f).is_err(), "{f}");
    }
    // What is no name is none of them, and elsewhere the brackets have the column of a table.
    assert!(matches!(parse("LAMBDA([a b],1)"), Ok(Expr::Call(_, args)) if matches!(args[0], Expr::Struct(_))));
    assert!(matches!(parse("SUM([y],1)"), Ok(Expr::Call(_, args)) if matches!(args[0], Expr::Struct(_))));
    assert!(matches!(parse("LAMBDA(x,[y])"), Ok(Expr::Call(_, args)) if matches!(args[1], Expr::Struct(_))));
    // However deep brackets stand in brackets, they are no name, and it is soon said.
    let deep = format!("LAMBDA({}x{},1)", "[LAMBDA(".repeat(2000), ",1)]".repeat(2000));
    assert!(!matches!(parse(&deep), Ok(Expr::Call(_, args)) if matches!(args[0], Expr::Optional(_))));
    // A name of the workbook's is not one that a formula gives.
    let renamed = |f: &str| crate::given::rename(&parse(f).unwrap(), "Data", "Total").map(|e| print(&e));
    assert_eq!(renamed("LAMBDA([data],data)(Data)").unwrap(), "LAMBDA([data],data)(Total)");
}

/// Whether a call beside a value is of that value goes by what a LAMBDA answers with what it is given:
/// `Same(1)` is no LAMBDA, and `Same(LAMBDA(…))` is one.
#[test]
fn what_a_lambda_answers_goes_by_what_it_is_given() {
    use crate::given::{Kind, as_written, kind};
    let defined = [
        ("Same", "LAMBDA(x,x)"),
        ("Positive", "LAMBDA(x,IF(x>0,x,0))"),
        ("Total", "LAMBDA(sum,SUM(sum,1))"),
        ("Second", "LAMBDA(a,b,LAMBDA(x,b))"),
        ("Apply", "LAMBDA(f,x,f(x))"),
        ("Both", "LAMBDA(x,LET(y,x,LAMBDA(z,y)))"),
    ];
    let none = |_: &str| None;
    let names = |name: &str| {
        let (_, formula) = defined.iter().find(|(defined, _)| defined.eq_ignore_ascii_case(name))?;
        Some(kind(&parse(formula).unwrap(), &none, &none))
    };
    let written = |value: &str| {
        let written = print(&as_written(parse(&format!("LET(sum,{value},SUM(3))")).unwrap(), &names)).to_uppercase();
        assert!(written.starts_with("LET(_XLPM.SUM,"), "{written}");
        written.ends_with(",_XLPM.SUM(3))")
    };
    let calls = "LAMBDA(x,x(x))(LAMBDA(x,x(x)))";
    for value in [
        "Same(1)",
        "Same(Same(1))",
        "Positive(1)",
        "Total(1)",
        "Second(LAMBDA(x,x),2)(3)",
        "Apply(LAMBDA(a,a),1)",
        "Apply(Same,1)",
        "Both(1)(2)",
        "LET(f,LAMBDA(x,x),f(1))",
        "LAMBDA(f,f(1))(Same)",
    ] {
        assert!(!written(value), "{value} is a value, and SUM the function");
    }
    for value in [
        "Same",
        "Same(LAMBDA(x,x*2))",
        "Positive(LAMBDA(x,x*2))",
        "Second(1,LAMBDA(x,x))(3)",
        "Second(1,2)",
        "Apply(LAMBDA(a,LAMBDA(b,a)),1)",
        "Both(LAMBDA(x,x))(2)",
        "Unheard",
        // It has no end, and is looked at for a while only.
        calls,
    ] {
        assert!(written(value), "{value} may be a LAMBDA, which SUM calls");
    }
    // Each value has the one before twice: no more than so much is kept of one.
    let doubled: String = (0..60).map(|i| format!("a{i}_,g(a{0}_,a{0}_),", i - 1)).collect::<String>().replacen("g(a-1_,a-1_)", "x", 1);
    let deep = format!("LAMBDA(g,x,LET({doubled}a59_))");
    let deep = kind(&parse(&deep).unwrap(), &none, &none);
    assert!(matches!(deep, Kind::Lambda(_)) && format!("{deep:?}").len() < 20_000);
}

#[test]
fn a_name_of_the_workbook_is_renamed_and_not_one_the_formula_gives() {
    let renamed = |f: &str| crate::given::rename(&parse(f).unwrap(), "Data", "Total").map(|e| print(&e));
    assert_eq!(renamed("SUM(Data)+LET(data,2,data*3)+DATA(1)").unwrap(), "SUM(Total)+LET(data,2,data*3)+DATA(1)");
    assert_eq!(renamed("LET(data,data,LET(total,3,data+total))").unwrap(), "LET(data,Total,LET(total,3,data+total))");
    assert_eq!(renamed("LAMBDA(data,data)(Data)").unwrap(), "LAMBDA(data,data)(Total)");
    // There the formula has a value called so.
    assert_eq!(renamed("LET(total,3,SUM(Data)+total)"), None);
    // In one step, a name that becomes the next one's is not renamed twice.
    let next = |name: &str| ["A_1", "A_2"].iter().position(|n| n.eq_ignore_ascii_case(name)).map(|i| format!("A_{}", i + 2));
    assert_eq!(print(&crate::given::rename_each(&parse("ROWS(A_1)+ROWS(A_2)").unwrap(), &next).unwrap()), "ROWS(A_2)+ROWS(A_3)");
    assert_eq!(crate::given::own(&parse("LET(total,3,SUM(Data)+total)+LAMBDA(x,x)(1)").unwrap()), ["total", "total", "x", "x"]);
    assert!(crate::given::own(&parse("SUM(Data)").unwrap()).is_empty());
}

#[test]
fn spill_operator() {
    for f in ["A1#", "Sheet1!$D$1#", "SUM(B2#)", "'My Sheet'!A1#*2", "ROWS(A1#)+1", "IF(A1,#N/A,#REF!)"] {
        assert_eq!(rt(f), f);
    }
    assert!(matches!(parse("A1#").unwrap(), Expr::Unary(UnOp::Spill, _)));
    // Files spell it ANCHORARRAY.
    assert_eq!(rt("_xlfn.ANCHORARRAY(Sheet1!$D$1)"), "Sheet1!$D$1#");
    assert_eq!(rt("SUM(ANCHORARRAY(B2))"), "SUM(B2#)");
    // Only a cell can spill.
    assert!(parse("A1:B2#").is_err());
    assert!(parse("Name#").is_err());
    // Deleting the anchor's sheet leaves #REF!.
    assert_eq!(print(&crate::adjust::delete_sheet(parse("SUM(Data!A1#)").unwrap(), "Data", &[])), "SUM(#REF!)");
}

#[test]
fn delete_sheet_shrinks_3d_span() {
    let order: Vec<String> = ["Sheet1", "Sheet2", "Sheet3", "Results"].iter().map(|s| s.to_string()).collect();
    let del = |f: &str, n: &str| print(&crate::adjust::delete_sheet(parse(f).unwrap(), n, &order));
    assert_eq!(del("SUM(Sheet1:Sheet3!A1)", "Sheet1"), "SUM(Sheet2:Sheet3!A1)");
    assert_eq!(del("SUM(Sheet1:Sheet3!A1)", "Sheet3"), "SUM(Sheet1:Sheet2!A1)");
    assert_eq!(del("SUM(Sheet3:Sheet1!A1)", "Sheet1"), "SUM(Sheet3:Sheet2!A1)");
    assert_eq!(del("SUM(Sheet1:Sheet3!A1)", "Sheet2"), "SUM(Sheet1:Sheet3!A1)");
    assert_eq!(del("SUM(Sheet1:Sheet2!A1)", "Sheet1"), "SUM(Sheet2!A1)");
    assert_eq!(del("Sheet1!A1+Sheet3!A1", "Sheet1"), "#REF!+Sheet3!A1");
}

#[test]
fn precedence() {
    let e = parse("1+2*3").unwrap();
    assert!(matches!(e, Expr::Binary(BinOp::Add, _, _)));
    let e = parse("-2^2").unwrap();
    assert!(matches!(e, Expr::Binary(BinOp::Pow, _, _)));
    let e = parse("1&2=\"12\"").unwrap();
    assert!(matches!(e, Expr::Binary(BinOp::Eq, _, _)));
    let e = parse("2^3^2").unwrap(); // left associative: (2^3)^2
    if let Expr::Binary(BinOp::Pow, l, _) = e {
        assert!(matches!(*l, Expr::Binary(BinOp::Pow, _, _)));
    } else {
        panic!()
    }
}

#[test]
fn errors() {
    for bad in ["1+", "SUM(1,2", "(1", "{1,2;3}", "\"abc", "A1:", "1 2", "{A1}", ")", "Sheet1!", "#FOO!"] {
        assert!(parse(bad).is_err(), "{bad} should fail");
    }
}

/// An error names what was typed as it was typed, not how the parser holds it.
#[test]
fn errors_name_what_was_typed() {
    for (bad, message) in [
        (")", "unexpected `)`"),
        ("1 2", "unexpected `2`"),
        ("1 TRUE", "unexpected `TRUE`"),
        ("1 \"two\"", "unexpected `\"two\"`"),
        ("1 SUM(2)", "unexpected `SUM(`"),
        ("{1,A1}", "array constants may only contain constants, found `A1`"),
        ("(1;2)", "expected `)`, found `;`"),
        ("SUM(1", "expected `,` or `)`, found end of formula"),
        // Its number, its case and its quotes as they were typed.
        ("(1 2.50", "expected `)`, found `2.50`"),
        ("1 true", "unexpected `true`"),
        ("1 \"a \"\"b\"\"\"", "unexpected `\"a \"\"b\"\"\"`"),
        ("1 'My Sheet'!A1", "unexpected `'My Sheet'!`"),
        ("1 Sales[Count]", "unexpected `Sales`"),
    ] {
        assert_eq!(parse(bad).unwrap_err().msg, message, "{bad}");
    }
}

#[test]
fn no_panic_on_garbage() {
    let samples =
        ["(((((", "[[[", "'''", "!!!", "$$$", "=@@@", "A1:B2:C3:D4", "{,}", "{;}", "F(,,,,)", ":::", "1e", "1e+", ".", "..", "$A$", "XFD1048577"];
    for s in samples {
        let _ = parse(s);
    }
    let deep = "(".repeat(5000) + "1" + &")".repeat(5000);
    assert!(parse(&deep).is_err());
}

#[test]
fn references() {
    let e = parse("SUM(A1:B2)+Sheet2!C3*D4").unwrap();
    let refs: Vec<String> = e.references().iter().map(|r| printer::reference_a1(r)).collect();
    assert_eq!(refs, ["A1:B2", "Sheet2!C3", "D4"]);
}

#[test]
fn copy_shift() {
    let e = parse("A1+$A1+A$1+$A$1+SUM(B2:C3)").unwrap();
    assert_eq!(print(&shift_relative(e, 2, 1)), "B3+$A3+B$1+$A$1+SUM(C4:D5)");
    let e = parse("A1").unwrap();
    assert_eq!(print(&shift_relative(e, -1, 0)), "#REF!");
    let e = parse("SUM(A:A)").unwrap();
    assert_eq!(print(&shift_relative(e, 5, 1)), "SUM(B:B)");
}

#[test]
fn insert_delete() {
    let ins = Edit::Insert { axis: Axis::Rows, at: 2, count: 2 };
    let e = parse("A1+A3+SUM(A2:A5)+Other!A3").unwrap();
    assert_eq!(print(&adjust(e, "Sheet1", "Sheet1", &ins)), "A1+A5+SUM(A2:A7)+Other!A3");
    let del = Edit::Delete { axis: Axis::Rows, at: 2, count: 2 }; // rows 3-4
    let e = parse("A1+A3+SUM(A2:A5)+A6").unwrap();
    assert_eq!(print(&adjust(e, "Sheet1", "Sheet1", &del)), "A1+#REF!+SUM(A2:A3)+A4");
    let del = Edit::Delete { axis: Axis::Cols, at: 0, count: 1 };
    let e = parse("SUM(A1:C1)+B2").unwrap();
    assert_eq!(print(&adjust(e, "S", "S", &del)), "SUM(A1:B1)+A2");
    let e = parse("Sheet1!B2").unwrap();
    assert_eq!(print(&adjust(e, "Other", "Sheet1", &del)), "Sheet1!A2");
    let e = parse("SUM(A:A)").unwrap();
    assert_eq!(print(&adjust(e, "S", "S", &del)), "SUM(#REF!)");
}

#[test]
fn insert_delete_cells() {
    let range = |a: &str| kition_sheet_core::RangeRef::parse(a).unwrap();
    let adj = |f: &str, e: &Edit| print(&adjust(parse(f).unwrap(), "S", "S", e));
    // Insert A3:A4, shifting down: column A moves, other columns and wider ranges don't.
    let ins = Edit::InsertCells { axis: Axis::Rows, range: range("A3:A4") };
    assert_eq!(adj("SUM(A1:A5)+A2+A3+$A$9+B3+SUM(A1:B5)+SUM(A:A)", &ins), "SUM(A1:A7)+A2+A5+$A$11+B3+SUM(A1:B5)+SUM(A:A)");
    // Insert B2 shifting right.
    let ins = Edit::InsertCells { axis: Axis::Cols, range: range("B2") };
    assert_eq!(adj("A2+B2+C2+B3+SUM(A2:C2)", &ins), "A2+C2+D2+B3+SUM(A2:D2)");
    // Delete A3:A4 shifting up: references into it become #REF!, those below move up.
    let del = Edit::DeleteCells { axis: Axis::Rows, range: range("A3:A4") };
    assert_eq!(adj("A2+A3+A4+A5+B5+SUM(A1:A10)+SUM(A3:A4)+SUM(A1:B10)", &del), "A2+#REF!+#REF!+A3+B5+SUM(A1:A8)+SUM(#REF!)+SUM(A1:B10)");
    // Delete B1:C2 shifting left.
    let del = Edit::DeleteCells { axis: Axis::Cols, range: range("B1:C2") };
    assert_eq!(adj("A1+B1+D1+D2+D3+SUM(A1:E1)", &del), "A1+#REF!+B1+B2+D3+SUM(A1:C1)");
}

#[test]
fn moves_and_renames() {
    let mv = Edit::Move { from: kition_sheet_core::RangeRef::parse("A1:B2").unwrap(), to_row: 9, to_col: 3 };
    let e = parse("A1+B2+C3+SUM(A1:B2)").unwrap();
    assert_eq!(print(&adjust(e, "S", "S", &mv)), "D10+E11+C3+SUM(D10:E11)");
    let e = parse("Old!A1+'Old'!B2").unwrap();
    assert_eq!(print(&rename_sheet(e, "Old", "New Name")), "'New Name'!A1+'New Name'!B2");
}

#[test]
fn rename_sheet_updates_qualified_names() {
    let e = parse("Data!MyName+MyName+Other!MyName").unwrap();
    assert_eq!(print(&rename_sheet(e, "data", "Numbers")), "Numbers!MyName+MyName+Other!MyName");
    let e = parse("Data!MyName").unwrap();
    assert_eq!(print(&rename_sheet(e, "Data", "New Name")), "'New Name'!MyName");
}

#[test]
fn moves_between_sheets() {
    let mv = Edit::MoveToSheet { from: kition_sheet_core::RangeRef::parse("A1:B2").unwrap(), to_sheet: "New Name".into(), to_row: 9, to_col: 3 };
    for (host, input, expected) in [
        ("Source", "A1+$B$2+C3+SUM(A1:B2)", "'New Name'!D10+'New Name'!$E$11+C3+SUM('New Name'!D10:E11)"),
        ("Other", "A1+sOuRcE!$B2+Other!B2", "A1+'New Name'!$E11+Other!B2"),
        ("Source", "SUM(A1:C3)+SUM(Source:Other!A1)", "SUM(A1:C3)+SUM(Source:Other!A1)"),
    ] {
        assert_eq!(print(&adjust(parse(input).unwrap(), host, "Source", &mv)), expected);
    }
    let edge = Edit::MoveToSheet {
        from: kition_sheet_core::RangeRef::parse("A1:B2").unwrap(),
        to_sheet: "New Name".into(),
        to_row: kition_sheet_core::MAX_ROWS - 1,
        to_col: 3,
    };
    assert_eq!(print(&adjust(parse("B2").unwrap(), "Source", "Source", &edge)), "#REF!");
    for (from, input, row, col, expected) in [("A:A", "$A:$A", 0, 2, "Dest!$C:$C"), ("1:1", "$1:$1", 2, 0, "Dest!$3:$3")] {
        let mv = Edit::MoveToSheet { from: kition_sheet_core::RangeRef::parse(from).unwrap(), to_sheet: "Dest".into(), to_row: row, to_col: col };
        assert_eq!(print(&adjust(parse(input).unwrap(), "Source", "Source", &mv)), expected);
    }
}

#[test]
fn r1c1() {
    let e = parse("A1+$B$2+SUM(C:C)").unwrap();
    assert_eq!(print_r1c1(&e, kition_sheet_core::CellRef::new(1, 1)), "R[-1]C[-1]+R2C2+SUM(C[1])");
}

#[test]
fn spans() {
    let toks = lexer::tokenize("SUM(A1, B2)").unwrap();
    let a1 = toks.iter().find(|t| t.tok == lexer::Tok::Word("A1".into())).unwrap();
    assert_eq!((a1.start, a1.end), (4, 6));
}
