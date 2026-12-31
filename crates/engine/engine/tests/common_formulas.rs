//! The formulas people copy from one another: income tax, what an identity number says, sums over several
//! conditions, looking something up on another sheet. Each is typed as people write it, often in more than
//! one way, filled down, and saved and opened again. The expected results come from the rules themselves
//! (the tax bands added up one by one, the calendar), not from these formulas. The identity numbers are
//! made up: no place has the code 990000.

use kition_sheet_core::{CellRef, Value};
use kition_sheet_engine::Session;
use kition_sheet_engine::io::{open_bytes, save_bytes};
use kition_sheet_model::Workbook;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
}

/// Sheets with rows of cells as they are typed.
fn book(sheets: &[(&str, &[&[&str]])]) -> Session {
    let mut s = Session::new();
    s.new_workbook();
    for (i, (name, rows)) in sheets.iter().enumerate() {
        if i == 0 {
            run(&mut s, "sheet.rename", json!({"sheet": "Sheet1", "name": name}));
        } else {
            run(&mut s, "sheet.insert", json!({"name": name}));
        }
        for (r, row) in rows.iter().enumerate() {
            for (c, input) in row.iter().enumerate().filter(|(_, input)| !input.is_empty()) {
                run(&mut s, "cell.set", json!({"sheet": name, "cell": CellRef::new(r as u32, c as u32).to_string(), "input": input}));
            }
        }
    }
    s
}

fn shown(wb: &Workbook, sheet: &str, at: &str) -> String {
    match wb.sheet(wb.sheet_index(sheet).unwrap()).unwrap().value(CellRef::parse(at).unwrap()) {
        Value::Number(n) => kition_sheet_core::number_to_text(n),
        Value::Text(t) => t.to_string(),
        Value::Bool(b) => b.to_string().to_uppercase(),
        Value::Error(e) => e.as_str().into(),
        Value::Empty => String::new(),
        Value::Array(_) => "an array".into(),
    }
}

/// The values of cells one below the other, here and in the file saved and opened again.
fn down(s: &Session, sheet: &str, first: &str, count: usize) -> Vec<String> {
    let at = CellRef::parse(first).unwrap();
    let wb = &s.doc().unwrap().wb;
    let read =
        |wb: &Workbook| -> Vec<String> { (0..count as u32).map(|i| shown(wb, sheet, &CellRef::new(at.row + i, at.col).to_string())).collect() };
    let here = read(wb);
    let (mut opened, _) = open_bytes("book.xlsx", &save_bytes(wb, "book.xlsx").unwrap()).unwrap();
    assert_eq!(read(&opened), here, "in the file");
    kition_sheet_calc::Calc::new().recalc_all(&mut opened);
    assert_eq!(read(&opened), here, "opened and worked out");
    here
}

/// Column A holds `inputs` from row 2; each formula, written for row 2 and filled down, must give `expected`.
fn each(inputs: &[&str], formulas: &[&str], expected: &[&str]) {
    let rows: Vec<Vec<&str>> = std::iter::once(vec!["值"]).chain(inputs.iter().map(|x| vec![*x])).collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    let mut s = book(&[("表", &rows)]);
    run(&mut s, "cell.set", json!({"sheet": "表", "cell": "Z1", "input": "2026-12-31"}));
    for (i, formula) in formulas.iter().enumerate() {
        let column = char::from(b'C' + i as u8);
        run(&mut s, "cell.set", json!({"sheet": "表", "cell": format!("{column}2"), "input": formula}));
        run(&mut s, "edit.fillDown", json!({"range": format!("表!{column}2:{column}{}", inputs.len() + 1)}));
        assert_eq!(down(&s, "表", &format!("{column}2"), inputs.len()), expected, "{formula}");
    }
}

#[test]
fn income_tax_of_a_year() {
    let taxable = ["-5000", "0", "36000", "36000.01", "100000", "144000", "250000.5", "300000", "500000", "660000", "960000", "1200000"];
    let tax = ["0", "0", "1080", "1080", "7480", "11880", "33080.1", "43080", "97080", "145080", "250080", "358080"];
    each(
        &taxable,
        &[
            "=ROUND(MAX(A2*{0.03,0.1,0.2,0.25,0.3,0.35,0.45}-{0,2520,16920,31920,52920,85920,181920},0),2)",
            "=ROUND(MAX(A2*{3;10;20;25;30;35;45}%-{0;2520;16920;31920;52920;85920;181920},0),2)",
            "=ROUND(IFS(A2<=0,0,A2<=36000,A2*3%,A2<=144000,A2*10%-2520,A2<=300000,A2*20%-16920,A2<=420000,A2*25%-31920,A2<=660000,A2*30%-52920,A2<=960000,A2*35%-85920,TRUE,A2*45%-181920),2)",
            "=ROUND(IF(A2<=0,0,IF(A2<=36000,A2*0.03,IF(A2<=144000,A2*0.1-2520,IF(A2<=300000,A2*0.2-16920,IF(A2<=420000,A2*0.25-31920,IF(A2<=660000,A2*0.3-52920,IF(A2<=960000,A2*0.35-85920,A2*0.45-181920))))))),2)",
            "=ROUND(SUMPRODUCT((A2>{0,36000,144000,300000,420000,660000,960000})*(A2-{0,36000,144000,300000,420000,660000,960000})*{0.03,0.07,0.1,0.05,0.05,0.05,0.1}),2)",
        ],
        &tax,
    );
}

#[test]
fn tax_of_a_bonus_and_of_paid_work() {
    each(
        &["0", "12000", "36000", "36001", "144000", "144001", "300000", "420001", "960001"],
        &[
            "=ROUND(A2*LOOKUP(A2/12-0.001,{-1,3000,12000,25000,35000,55000,80000},{0.03,0.1,0.2,0.25,0.3,0.35,0.45})-LOOKUP(A2/12-0.001,{-1,3000,12000,25000,35000,55000,80000},{0,210,1410,2660,4410,7160,15160}),2)",
            "=LET(m,A2/12,i,MATCH(TRUE,m<={3000,12000,25000,35000,55000,80000,1E+99},0),ROUND(A2*INDEX({3,10,20,25,30,35,45},i)%-INDEX({0,210,1410,2660,4410,7160,15160},i),2))",
        ],
        &["0", "360", "1080", "3390.1", "14190", "27390.2", "58590", "121590.3", "416840.45"],
    );
    each(
        &["800", "801", "4000", "4000.5", "25000", "30000", "62500", "100000"],
        &["=LET(x,IF(A2<=4000,MAX(A2-800,0),A2*(1-20%)),ROUND(IFS(x<=20000,x*20%,x<=50000,x*30%-2000,TRUE,x*40%-7000),2))"],
        &["0", "0.2", "640", "640.08", "4000", "5200", "13000", "25000"],
    );
}

/// Each month's tax is that of the year so far, less what was held back in the months before.
#[test]
fn tax_held_back_each_month() {
    let mut s = book(&[(
        "工资",
        &[
            &["月份", "收入", "扣除", "本月个税"],
            &["1月", "30000", "4500"],
            &["2月", "30000", "4500"],
            &["3月", "30000", "4500"],
            &["4月", "8000", "4500"],
            &["5月", "4000", "4500"],
            &["6月", "60000", "4500"],
        ],
    )]);
    let formula = "=MAX(ROUND(MAX((SUM(B$2:B2)-SUM(C$2:C2)-5000*ROWS(B$2:B2))*{0.03,0.1,0.2,0.25,0.3,0.35,0.45}-{0,2520,16920,31920,52920,85920,181920},0),2)-SUM(D$1:D1),0)";
    run(&mut s, "cell.set", json!({"sheet": "工资", "cell": "D2", "input": formula}));
    run(&mut s, "edit.fillDown", json!({"range": "工资!D2:D7"}));
    assert_eq!(down(&s, "工资", "D2", 6), ["615", "965", "2050", "0", "0", "4350"]);
    // A raise in the first month reaches every month after it.
    run(&mut s, "cell.set", json!({"sheet": "工资", "cell": "B2", "input": "40000"}));
    assert_eq!(down(&s, "工资", "D2", 6), ["915", "1665", "2050", "0", "0", "4350"]);
}

#[test]
fn what_an_identity_number_says() {
    let people = [
        "'990000199003070013",
        "'990000200002290028",
        "'990000198512310033",
        "'990000199601011224",
        "'990000202612300050",
        "'990000194910018849",
        "'99000020080630777X",
    ];
    each(
        &people,
        &[
            "=TEXT(DATE(MID(A2,7,4),MID(A2,11,2),MID(A2,13,2)),\"yyyy-mm-dd\")",
            "=TEXT(--TEXT(MID(A2,7,8),\"0000-00-00\"),\"yyyy-mm-dd\")",
            "=TEXT(MID(A2,7,8),\"0-00-00\")",
        ],
        &["1990-03-07", "2000-02-29", "1985-12-31", "1996-01-01", "2026-12-30", "1949-10-01", "2008-06-30"],
    );
    each(
        &people,
        &["=--TEXT(MID(A2,7,8),\"0000-00-00\")", "=DATEVALUE(TEXT(MID(A2,7,8),\"0000-00-00\"))"],
        &["32939", "36585", "31412", "35065", "46386", "18172", "39629"],
    );
    each(
        &people,
        &["=DATEDIF(TEXT(MID(A2,7,8),\"0000-00-00\"),Z$1,\"Y\")", "=DATEDIF(DATE(MID(A2,7,4),MID(A2,11,2),MID(A2,13,2)),Z$1,\"y\")"],
        &["36", "26", "41", "30", "0", "77", "18"],
    );
    each(
        &people,
        &["=IF(MOD(MID(A2,17,1),2),\"男\",\"女\")", "=IF(ISODD(MID(A2,17,1)),\"男\",\"女\")", "=MID(\"女男\",MOD(MID(A2,17,1),2)+1,1)"],
        &["男", "女", "男", "女", "男", "女", "男"],
    );
    let last = "=MID(\"10X98765432\",MOD(SUMPRODUCT(MID(A2,ROW($1:$17),1)*2^(18-ROW($1:$17))),11)+1,1)=RIGHT(A2,1)";
    each(&people, &[last, "=LEN(A2)=18"], &["TRUE"; 7]);
    each(&["'990000199003070014", "'990000200002290038", "'99000020080630777x"], &[last], &["FALSE", "FALSE", "TRUE"]);
}

/// Eighteen digits are more than a number keeps: numbers that differ in the last of them only are told
/// apart as text.
#[test]
fn identity_numbers_that_differ_in_their_last_digits() {
    let people = ["'990000199003070013", "'990000199003070021", "'990000200002290028"];
    each(&people, &["=COUNTIF(A$2:A$4,A2&\"*\")", "=SUMPRODUCT(--(A$2:A$4=A2))"], &["1", "1", "1"]);
    each(&people, &["=MATCH(A2,A$2:A$4,0)"], &["1", "2", "3"]);
}

fn sales() -> Session {
    book(&[(
        "销售",
        &[
            &["日期", "地区", "产品", "金额", "", "2026-3-1"],
            &["2026-2-28", "华东", "打印机", "100"],
            &["2026-3-1", "华东", "打印机", "200"],
            &["2026-3-15", "华南", "扫描仪", "400"],
            &["2026-3-31", "华东", "复印机", "800"],
            &["2026-3-31 18:30", "华东", "相机", "1600"],
            &["2026-4-1", "华东", "打印机", "3200"],
            &["2026-3-9", "华东", "墨盒", "6400"],
            &["2026-3-9", "", "打印机", "12800"],
            &["2026-3-10", "华南", "打印机", "待定"],
            &["2026-3-12", "华南", "打印机", "25600"],
        ],
    )])
}

#[test]
fn sums_over_several_conditions() {
    let mut s = sales();
    for (formula, expected) in [
        // East, a machine, in March.
        ("=SUMIFS(D:D,B:B,\"华东\",C:C,\"*机\",A:A,\">=\"&F1,A:A,\"<\"&EDATE(F1,1))", "2600"),
        ("=SUMPRODUCT((B2:B11=\"华东\")*(RIGHT(C2:C11)=\"机\")*(TEXT(A2:A11,\"yyyymm\")=\"202603\"),D2:D11)", "2600"),
        ("=SUM(FILTER(D2:D11,(B2:B11=\"华东\")*(RIGHT(C2:C11)=\"机\")*(MONTH(A2:A11)=3)))", "2600"),
        ("=SUMPRODUCT(SUMIFS(D2:D11,B2:B11,{\"华东\",\"华南\"},C2:C11,\"打印机\"))", "29100"),
        ("=SUM(SUMIFS(D:D,B:B,{\"华东\";\"华南\"}))", "38300"),
        ("=SUMIF(B:B,\"华东\",D:D)", "12300"),
        ("=SUMIFS(D:D,B:B,\"\")", "12800"),
        ("=SUMIFS(D:D,B:B,\"<>\",D:D,\">0\")", "38300"),
        ("=SUMIFS(D:D,B:B,\"<>华东\")", "38800"),
        ("=COUNTIFS(B:B,\"华南\",C:C,\"打印机\")", "2"),
        ("=COUNTIFS(C:C,\"??机\",D:D,\">=200\")", "5"),
        ("=AVERAGEIFS(D:D,B:B,\"华南\",C:C,\"打印机\")", "25600"),
        ("=MAXIFS(D:D,B:B,\"华东\",C:C,\"打印机\")", "3200"),
        ("=MINIFS(D:D,A:A,\">\"&DATE(2026,3,1))", "400"),
        ("=SUMIFS(D:D,A:A,\"2026-3-9\")", "19200"),
        ("=SUMIFS(D:D,B:B,\"东北\")", "0"),
        ("=AVERAGEIFS(D:D,B:B,\"东北\")", "#DIV/0!"),
    ] {
        run(&mut s, "cell.set", json!({"sheet": "销售", "cell": "H1", "input": formula}));
        assert_eq!(down(&s, "销售", "H1", 1), [expected], "{formula}");
    }
    // A sale more is in the sum at once.
    run(
        &mut s,
        "cell.set",
        json!({"sheet": "销售", "cell": "H1", "input": "=SUMIFS(D:D,B:B,\"华东\",C:C,\"*机\",A:A,\">=\"&F1,A:A,\"<\"&EDATE(F1,1))"}),
    );
    for (cell, input) in [("A12", "2026-3-20"), ("B12", "华东"), ("C12", "碎纸机"), ("D12", "1")] {
        run(&mut s, "cell.set", json!({"sheet": "销售", "cell": cell, "input": input}));
    }
    assert_eq!(down(&s, "销售", "H1", 1), ["2601"]);
}

#[test]
fn looking_up_on_another_sheet() {
    let mut s = book(&[
        ("订单", &[&["编号"], &["A02"], &["a03"], &["A09"], &["7"], &["'7"], &["A0*"], &[""]]),
        (
            "价目表",
            &[
                &["编号", "名称", "单价"],
                &["A01", "钢笔", "12.5"],
                &["A02", "本子", "3"],
                &["A03", "尺子", "2.2"],
                &["7", "橡皮", "1"],
                &["A02", "本子（旧）", "9"],
            ],
        ),
        ("1月", &[&["项", "数"], &["甲", "10"], &["乙", "20"]]),
        ("2月", &[&["项", "数"], &["甲", "1"], &["乙", "2"]]),
        ("合计 3", &[&["项", "数"], &["甲", "100"], &["乙", "200"]]),
    ]);
    let prices = ["3", "2.2", "没有", "1", "没有", "12.5"];
    for formula in [
        "=IFERROR(VLOOKUP(A2,价目表!A:C,3,FALSE),\"没有\")",
        "=IFERROR(VLOOKUP(A2,价目表!$A$2:$C$6,3,0),\"没有\")",
        "=IFERROR(INDEX(价目表!C:C,MATCH(A2,价目表!A:A,0)),\"没有\")",
        "=IFNA(VLOOKUP($A2,价目表!$A:$C,MATCH(\"单价\",价目表!$1:$1,0),FALSE),\"没有\")",
        "=XLOOKUP(A2,价目表!A:A,价目表!C:C,\"没有\",2)",
    ] {
        run(&mut s, "cell.set", json!({"sheet": "订单", "cell": "C2", "input": formula}));
        run(&mut s, "edit.fillDown", json!({"range": "订单!C2:C7"}));
        assert_eq!(down(&s, "订单", "C2", 6), prices, "{formula}");
    }
    // The first of two that have the number, the last with the search turned round, and a name from its price.
    for (formula, expected) in [
        ("=VLOOKUP(\"A02\",价目表!A:B,2,FALSE)", "本子"),
        ("=XLOOKUP(\"A02\",价目表!A2:A6,价目表!B2:B6,,0,-1)", "本子（旧）"),
        ("=LOOKUP(1,0/(价目表!A2:A6=\"A02\"),价目表!B2:B6)", "本子（旧）"),
        ("=INDEX(价目表!B:B,MATCH(MAX(价目表!C:C),价目表!C:C,0))", "钢笔"),
        ("=TEXTJOIN(\"、\",TRUE,FILTER(价目表!B2:B6,价目表!A2:A6=\"A02\"))", "本子、本子（旧）"),
        ("=VLOOKUP(\"A05\",价目表!A:C,3,FALSE)", "#N/A"),
        ("=VLOOKUP(\"A02\",价目表!A:C,4,FALSE)", "#REF!"),
        ("=SUMPRODUCT(SUMIF(价目表!A2:A6,{\"A01\",\"A03\"},价目表!C2:C6))", "14.7"),
        ("=SUM('1月:合计 3'!B2:B3)", "333"),
        ("=SUM(INDIRECT(\"'\"&ROW(A2)&\"月'!B2:B3\"))", "3"),
        ("=SUM(INDIRECT(\"'合计 3'!B:B\"))", "300"),
        ("='合计 3'!B3-'1月'!B3", "180"),
        ("=VLOOKUP(\"乙\",INDIRECT(\"1月!A:B\"),2,0)", "20"),
        ("=SUM(INDIRECT(ROW(A2)&\"月!B2:B3\"))", "3"),
        ("=INDIRECT(\"1月!R2C2\",FALSE)", "10"),
        ("=INDIRECT(\"9月!B2\")", "#REF!"),
        ("=1月!B2+2月!B2", "11"),
        ("=SUM(1月:2月!B2:B3)", "33"),
    ] {
        run(&mut s, "cell.set", json!({"sheet": "订单", "cell": "E1", "input": formula}));
        assert_eq!(down(&s, "订单", "E1", 1), [expected], "{formula}");
    }
    // Another price, another name for its sheet.
    run(&mut s, "cell.set", json!({"sheet": "订单", "cell": "E1", "input": "=VLOOKUP(\"A02\",价目表!A:C,3,FALSE)*2"}));
    run(&mut s, "cell.set", json!({"sheet": "价目表", "cell": "C3", "input": "3.5"}));
    run(&mut s, "sheet.rename", json!({"sheet": "价目表", "name": "价目 2027"}));
    assert_eq!(down(&s, "订单", "E1", 1), ["7"]);
}
