//! A filter's conditions on dates: a period told from today or of any year (`dynamicFilter`), and the
//! years, months, days and times ticked in its list (`dateGroupItem`).

use std::io::Read;

use kition_sheet_model::{DatePeriod, DateSpan, FilterCriterion, Workbook};

use super::minimal;
use crate::sheet_read::PERIODS;
use crate::{read_xlsx, write_xlsx};

const DATA: &str = r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>"#;

fn filtered(condition: &str) -> Vec<u8> {
    let filter = format!(r#"<autoFilter ref="A1:B9"><filterColumn colId="1">{condition}</filterColumn></autoFilter>"#);
    minimal(&format!("{DATA}{filter}"), &[], "", "")
}

fn criteria(wb: &Workbook) -> Vec<(u32, FilterCriterion)> {
    wb.sheet(0).unwrap().autofilter.clone().unwrap().criteria
}

/// The sheet's text as it is written, after it is read back the same.
fn written(wb: &Workbook) -> String {
    let bytes = write_xlsx(wb).unwrap();
    assert_eq!(criteria(&read_xlsx(&bytes).unwrap().0), criteria(wb));
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    zip.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut text).unwrap();
    text
}

#[test]
fn every_period_is_read_and_written() {
    for (name, period) in PERIODS {
        let (wb, report) = read_xlsx(&filtered(&format!(r#"<dynamicFilter type="{name}" val="46357" maxVal="46388"/>"#))).unwrap();
        assert_eq!(criteria(&wb), [(1, FilterCriterion::TimePeriod(period))]);
        assert!(!report.warnings.iter().any(|told| told.contains("filter")), "{:?}", report.warnings);
        assert!(written(&wb).contains(&format!(r#"<dynamicFilter type="{name}"/>"#)), "{name}");
    }
    assert!(PERIODS.contains(&("Q1", DatePeriod::Quarter1)) && PERIODS.contains(&("M12", DatePeriod::December)));
}

#[test]
fn ticked_dates_are_read_as_far_as_they_are_grouped() {
    let items = concat!(
        r#"<filters blank="1" calendarType="gregorian"><filter val="none"/>"#,
        r#"<dateGroupItem year="2025" dateTimeGrouping="year"/>"#,
        r#"<dateGroupItem year="2026" month="12" dateTimeGrouping="month"/>"#,
        // A file may say more of the date than counts.
        r#"<dateGroupItem year="2026" month="11" day="3" hour="0" minute="0" second="0" dateTimeGrouping="day"/>"#,
        r#"<dateGroupItem year="2026" month="11" day="4" hour="9" minute="30" second="5" dateTimeGrouping="second"/></filters>"#,
    );
    let (wb, report) = read_xlsx(&filtered(items)).unwrap();
    let dates = ["2025", "2026-12", "2026-11-03", "2026-11-04T09:30:05"].map(|date| date.parse::<DateSpan>().unwrap()).to_vec();
    assert_eq!(criteria(&wb), [(1, FilterCriterion::Dates { dates, values: vec!["none".into()], blanks: true })]);
    assert!(!report.warnings.iter().any(|told| told.contains("filter")), "{:?}", report.warnings);
    let text = written(&wb);
    let said = concat!(
        r#"<filters blank="1"><filter val="none"/>"#,
        r#"<dateGroupItem year="2025" dateTimeGrouping="year"/>"#,
        r#"<dateGroupItem year="2026" month="12" dateTimeGrouping="month"/>"#,
        r#"<dateGroupItem year="2026" month="11" day="3" dateTimeGrouping="day"/>"#,
        r#"<dateGroupItem year="2026" month="11" day="4" hour="9" minute="30" second="5" dateTimeGrouping="second"/></filters>"#,
    );
    assert!(text.contains(said), "{text}");
}

/// The months of another calendar are not those of the cells' dates, and a period may be one the kit
/// does not know: neither is read as something else, and both are told.
#[test]
fn a_condition_that_cannot_be_read_right_is_told() {
    let of_hijri = r#"<filters calendarType="hijri"><dateGroupItem year="1448" month="7" dateTimeGrouping="month"/></filters>"#;
    let other = r#"<dynamicFilter type="nextDecade"/>"#;
    let told = "date filters in AutoFilters are not supported";
    for condition in [of_hijri, other] {
        let (wb, report) = read_xlsx(&filtered(condition)).unwrap();
        assert!(criteria(&wb).is_empty(), "{condition}");
        assert_eq!(report.losses().filter(|loss| *loss == told).count(), 1, "{:?}", report.warnings);
    }
    // Texts alone are the same in every calendar.
    let (wb, _) = read_xlsx(&filtered(r#"<filters calendarType="hijri"><filter val="none"/></filters>"#)).unwrap();
    assert_eq!(criteria(&wb), [(1, FilterCriterion::Values { values: vec!["none".into()], blanks: false })]);
}

#[test]
fn a_condition_by_icon_is_told() {
    let (wb, report) = read_xlsx(&filtered(r#"<iconFilter iconSet="3Arrows" iconId="0"/>"#)).unwrap();
    assert!(criteria(&wb).is_empty());
    assert_eq!(report.warnings.iter().filter(|told| *told == "icon filters in AutoFilters are not supported").count(), 1, "{:?}", report.warnings);
}

/// What a file has no more is told of each thing by itself: another one that is told alike does not
/// stand for it.
#[test]
fn a_condition_in_the_place_of_another_does_not_stand_for_it() {
    let read = |icons: &str| read_xlsx(&filtered(&format!(r#"<iconFilter iconSet="{icons}" iconId="0"/>"#))).unwrap().1;
    assert_eq!(read("3Arrows").lost_in(&read("3Arrows")), Vec::<&String>::new());
    assert_eq!(read("3Arrows").lost_in(&read("3Flags")), ["icon filters in AutoFilters are not supported"]);
}
