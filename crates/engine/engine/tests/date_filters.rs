//! A filter shows the dates of a period (today, this month, a quarter or a month of any year) or those
//! ticked by year, month or day, in the sheet's filter and in a table's; its condition stays with its
//! column as columns come and go.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) -> Json {
    s.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// 名称 and 日期 on A1:B7: three days of 2026, one of 2025, a text and an empty cell.
fn dated() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    let dates = ["日期", "2026-12-26", "2026-11-03", "2025-12-01", "2026-04-30", "later", ""];
    for (row, date) in dates.iter().enumerate() {
        let name = if row == 0 { "名称".to_owned() } else { format!("n{row}") };
        run(&mut s, "cell.set", json!({"cell": format!("A{}", row + 1), "input": name}));
        if !date.is_empty() {
            run(&mut s, "cell.set", json!({"cell": format!("B{}", row + 1), "input": date}));
        }
    }
    s
}

fn hidden(s: &Session) -> Vec<u32> {
    let sh = s.doc().unwrap().wb.active().unwrap();
    (1..=9).filter(|r| sh.is_row_hidden(r - 1)).collect()
}

/// The texts of the column's list that show.
fn ticked(answer: &Json) -> Vec<String> {
    let values = answer["values"].as_array().unwrap().iter();
    values.filter(|v| v["checked"] == json!(true)).map(|v| v["text"].as_str().unwrap().to_owned()).collect()
}

/// The sheet's filter, or a table with a filter of its own.
fn on_both(check: impl Fn(Session)) {
    for command in ["data.filter", "table.insert"] {
        let mut s = dated();
        run(&mut s, command, json!({"range": "A1:B7"}));
        check(s);
    }
}

#[test]
fn a_period_of_any_year_shows_its_dates() {
    on_both(|mut s| {
        run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": "december"}}));
        assert_eq!(hidden(&s), [3, 5, 6, 7]);
        let answer = run(&mut s, "data.filterValues", json!({"cell": "B1"}));
        assert_eq!(answer["criterion"], json!({"kind": "timePeriod", "period": "december"}));
        assert_eq!((answer["kind"].as_str(), ticked(&answer).len()), (Some("date"), 2), "{answer}");
        assert_eq!(answer["blanks"]["checked"], json!(false));
        run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": "quarter2"}}));
        assert_eq!(hidden(&s), [2, 3, 4, 6, 7]);
        // Another column's condition adds to it, and does not undo it when it goes.
        run(&mut s, "data.filterBy", json!({"cell": "A1", "criterion": {"kind": "values", "values": ["n1"], "blanks": false}}));
        assert_eq!(hidden(&s), [2, 3, 4, 5, 6, 7]);
        run(&mut s, "data.filterBy", json!({"cell": "A1", "clear": true}));
        assert_eq!(hidden(&s), [2, 3, 4, 6, 7]);
        run(&mut s, "data.filterBy", json!({"cell": "B1", "clear": true}));
        assert!(hidden(&s).is_empty());
    });
}

/// Runs the test `name` in a process of its own whose clock says `now`: the clock is read once.
fn on_that_day(name: &str, now: &str) {
    let run = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", name]).env("SOURCE_DATE_EPOCH", now).output().unwrap();
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&run.stderr));
}

/// The cells and the filter read one clock, which the test sets to noon of Wednesday 2026-12-30.
#[test]
fn a_period_is_told_from_today() {
    const NOON: &str = "1798632000";
    if std::env::var("SOURCE_DATE_EPOCH").as_deref() != Ok(NOON) {
        return on_that_day("a_period_is_told_from_today", NOON);
    }
    let mut s = dated();
    for (cell, input) in [("B2", "=TODAY()"), ("B3", "=TODAY()-1"), ("B4", "=TODAY()+1"), ("B5", "=TODAY()+0.5")] {
        run(&mut s, "cell.set", json!({"cell": cell, "input": input}));
    }
    assert_eq!(run(&mut s, "cell.get", json!({"cell": "B2"}))["value"].as_f64(), Some(46386.0), "2026-12-30");
    run(&mut s, "data.filter", json!({"range": "A1:B7"}));
    for (period, rows) in [("today", vec![3, 4, 6, 7]), ("yesterday", vec![2, 4, 5, 6, 7]), ("tomorrow", vec![2, 3, 5, 6, 7])] {
        run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": period}}));
        assert_eq!(hidden(&s), rows, "{period}");
    }
}

/// A date that is typed is told from today as one that a formula gives.
#[test]
fn a_typed_date_is_told_from_today() {
    const NOON: &str = "1798632000";
    if std::env::var("SOURCE_DATE_EPOCH").as_deref() != Ok(NOON) {
        return on_that_day("a_typed_date_is_told_from_today", NOON);
    }
    let mut s = dated();
    run(&mut s, "cell.set", json!({"cell": "B6", "input": "2026-12-31"}));
    run(&mut s, "data.filter", json!({"range": "A1:B7"}));
    for (period, rows) in [("today", vec![2, 3, 4, 5, 6, 7]), ("tomorrow", vec![2, 3, 4, 5, 7])] {
        run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": period}}));
        assert_eq!(hidden(&s), rows, "{period}");
    }
}

/// 12/01 of two years, shown alike: the list tells them apart by their `date`, and the condition
/// `dates` shows the one ticked. A date whose text is its own needs none.
#[test]
fn dates_that_show_the_same_text_are_told_apart() {
    let mut s = dated();
    run(&mut s, "cell.set", json!({"cell": "B3", "input": "2026-12-01"}));
    run(&mut s, "format.numberFormat", json!({"range": "B2:B5", "code": "mm/dd"}));
    run(&mut s, "data.filter", json!({"range": "A1:B7"}));
    let list = |s: &mut Session| -> Vec<(String, Json, bool)> {
        let answer = run(s, "data.filterValues", json!({"cell": "B1"}));
        let values = answer["values"].as_array().unwrap().iter();
        values.map(|v| (v["text"].as_str().unwrap().to_owned(), v["date"].clone(), v["checked"] == json!(true))).collect()
    };
    let named = |text: &str, date: Json, checked: bool| (text.to_owned(), date, checked);
    run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "dates", "dates": ["2025"], "values": [], "blanks": false}}));
    assert_eq!(hidden(&s), [2, 3, 5, 6, 7]);
    let read = [
        named("12/01", json!("2025-12-01"), true),
        named("04/30", Json::Null, false),
        named("12/01", json!("2026-12-01"), false),
        named("12/26", Json::Null, false),
        named("later", Json::Null, false),
    ];
    assert_eq!(list(&mut s), read);
    // The date as the list gives it is what the condition takes.
    run(
        &mut s,
        "data.filterBy",
        json!({"cell": "B1", "criterion": {"kind": "dates", "dates": ["2026-12-01"], "values": ["04/30"], "blanks": false}}),
    );
    assert_eq!(hidden(&s), [2, 4, 6, 7]);
    // With a time of day among them, all of them are told to the second.
    run(&mut s, "cell.set", json!({"cell": "B4", "input": "=DATE(2026,12,1)+0.5"}));
    run(&mut s, "format.numberFormat", json!({"range": "B4", "code": "mm/dd"}));
    let dates: Vec<Json> = list(&mut s).into_iter().map(|(_, date, _)| date).filter(|date| !date.is_null()).collect();
    assert_eq!(dates, [json!("2026-12-01T00:00:00"), json!("2026-12-01T12:00:00")]);
}

/// 12/01 of two years beside the text 12/01: a date shows when it is ticked by its date, and the text
/// when it is ticked as one, each without the others.
#[test]
fn a_text_that_dates_show_too_is_ticked_by_itself() {
    on_both(|mut s| {
        run(&mut s, "cell.set", json!({"cell": "B3", "input": "2026-12-01"}));
        run(&mut s, "cell.set", json!({"cell": "B6", "input": "'12/01"}));
        run(&mut s, "format.numberFormat", json!({"range": "B2:B5", "code": "mm/dd"}));
        // 12/26, 12/01 of 2026, 12/01 of 2025, 04/30, the text 12/01 and an empty cell.
        let by = |dates: Json, values: Json| json!({"cell": "B1", "criterion": {"kind": "dates", "dates": dates, "values": values, "blanks": false}});
        for (dates, values, rows) in [
            (json!(["2026-12-01"]), json!(["12/01"]), vec![2, 4, 5, 7]),
            (json!([]), json!(["12/01"]), vec![2, 3, 4, 5, 7]),
            (json!(["2025-12-01"]), json!([]), vec![2, 3, 5, 6, 7]),
            (json!(["2026-12-01", "2025"]), json!(["04/30"]), vec![2, 6, 7]),
        ] {
            run(&mut s, "data.filterBy", by(dates.clone(), values.clone()));
            assert_eq!(hidden(&s), rows, "{dates} {values}");
            let answer = run(&mut s, "data.filterValues", json!({"cell": "B1"}));
            let shown: Vec<&Json> = answer["values"].as_array().unwrap().iter().filter(|value| value["checked"] == json!(true)).collect();
            assert_eq!(shown.len(), 6 - rows.len(), "{dates} {values}: {shown:?}");
            // The condition as it was read is taken back as it is.
            run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": answer["criterion"]}));
            assert_eq!(hidden(&s), rows, "{dates} {values}, again");
        }
        // One date beside the text is told apart as two dates are.
        run(&mut s, "cell.set", json!({"cell": "B4", "input": "2025-11-03"}));
        let answer = run(&mut s, "data.filterValues", json!({"cell": "B1"}));
        let of = |text: &str| {
            answer["values"].as_array().unwrap().iter().filter(|value| value["text"] == json!(text)).map(|v| v["date"].clone()).collect::<Vec<_>>()
        };
        assert_eq!((of("12/01"), of("04/30")), (vec![json!("2026-12-01"), Json::Null], vec![Json::Null]), "{answer}");
    });
}

#[test]
fn dates_are_ticked_by_year_month_and_day() {
    on_both(|mut s| {
        let by = |dates: Json, values: Json, blanks: bool| json!({"cell": "B1", "criterion": {"kind": "dates", "dates": dates, "values": values, "blanks": blanks}});
        run(&mut s, "data.filterBy", by(json!(["2026"]), json!([]), false));
        assert_eq!(hidden(&s), [4, 6, 7]);
        run(&mut s, "data.filterBy", by(json!(["2025", "2026-11"]), json!(["later"]), true));
        assert_eq!(hidden(&s), [2, 5]);
        let answer = run(&mut s, "data.filterValues", json!({"cell": "B1"}));
        assert_eq!((ticked(&answer).len(), &answer["blanks"]["checked"]), (3, &json!(true)), "{answer}");
        assert_eq!(answer["criterion"]["dates"], json!(["2025", "2026-11"]));
        run(&mut s, "data.filterBy", by(json!(["2026-12-26"]), json!([]), false));
        assert_eq!(hidden(&s), [3, 4, 5, 6, 7]);
        // The condition as it was read is taken back as it is.
        let again = run(&mut s, "data.filterValues", json!({"cell": "B1"}))["criterion"].clone();
        run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": again}));
        assert_eq!(hidden(&s), [3, 4, 5, 6, 7]);
    });
}

#[test]
fn what_is_no_date_and_no_period_is_refused() {
    let mut s = dated();
    run(&mut s, "data.filter", json!({"range": "A1:B7"}));
    for criterion in [
        json!({"kind": "timePeriod", "period": "thisDecade"}),
        json!({"kind": "timePeriod"}),
        json!({"kind": "dates", "dates": ["26/12/2026"]}),
        json!({"kind": "dates", "dates": [2026]}),
    ] {
        let told = s.execute("data.filterBy", json!({"cell": "B1", "criterion": criterion})).unwrap_err().to_string();
        assert!(told.contains("dates, timePeriod"), "{told}");
    }
    assert!(hidden(&s).is_empty());
}

#[test]
fn a_condition_stays_with_its_column() {
    on_both(|mut s| {
        run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": "december"}}));
        run(&mut s, "column.insert", json!({"cols": "B:C"}));
        let answer = run(&mut s, "data.filterValues", json!({"cell": "D1"}));
        assert_eq!(answer["criterion"]["period"], json!("december"), "{answer}");
        assert_eq!(run(&mut s, "data.filterValues", json!({"cell": "B1"}))["criterion"], Json::Null);
        run(&mut s, "column.delete", json!({"cols": "A:B"}));
        assert_eq!(run(&mut s, "data.filterValues", json!({"cell": "B1"}))["criterion"]["period"], json!("december"));
        assert_eq!(hidden(&s), [3, 5, 6, 7], "the same rows are left out");
        // The column goes, and its condition with it: nothing says any more why those rows would be left out.
        run(&mut s, "column.delete", json!({"cols": "B:B"}));
        assert!(hidden(&s).is_empty());
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(hidden(&s), [3, 5, 6, 7]);
        assert_eq!(run(&mut s, "data.filterValues", json!({"cell": "B1"}))["criterion"]["period"], json!("december"));
    });
}

#[test]
fn deleting_all_filtered_columns_releases_the_rows() {
    on_both(|mut s| {
        run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": "december"}}));
        run(&mut s, "row.hide", json!({"rows": "2:2"}));
        run(&mut s, "row.hide", json!({"rows": "9:9"}));
        assert_eq!(hidden(&s), [2, 3, 5, 6, 7, 9]);
        run(&mut s, "column.delete", json!({"cols": "A:B"}));
        assert_eq!(hidden(&s), [2, 9]);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(hidden(&s), [2, 3, 5, 6, 7, 9]);
    });
}

#[test]
fn turning_off_a_filter_leaves_rows_outside_it_hidden() {
    let mut s = dated();
    run(&mut s, "data.filter", json!({"range": "A1:B7"}));
    run(&mut s, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": "december"}}));
    run(&mut s, "row.hide", json!({"rows": "9:9"}));
    run(&mut s, "data.filter", json!({"range": "A1:B7"}));
    assert_eq!(hidden(&s), [9]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(hidden(&s), [3, 5, 6, 7, 9]);
}
