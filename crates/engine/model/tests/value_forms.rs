//! The JSON form of each of the model's own value types, pinned (KitModel M28, M29): a
//! representative value writes exactly the JSON written here by hand (member names in lower camel
//! case, words in lower camel case, a value of several shapes with its `kind`, nothing unset as
//! `null`, lengths in points, ratios as fractions) and reads back equal. This JSON is what a
//! `.ksheet`'s `content.json` and the KDM state hold, and what commands answer and take.
//!
//! A colour is the shared office colour (`kition_sheet_model::stored::Color`): `{"rgb": "#C00000"}`
//! or a theme slot by name with a tint as luminance transforms; automatic is left out.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_sheet_core::{CellRef, DateSystem, RangeRef};
use kition_sheet_model::style::Protection;
use kition_sheet_model::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// `value` writes `json` (compared as JSON values: member order aside, the same members, words
/// and numbers, an integer staying an integer) and reads back equal.
fn pins<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T, json: &str) {
    let expected: Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("the expected JSON does not parse: {e}\n{json}"));
    let written = serde_json::to_value(value).unwrap();
    assert_eq!(written, expected, "written:\n{}\nexpected:\n{json}", serde_json::to_string(&written).unwrap());
    let back: T = serde_json::from_value(expected).unwrap_or_else(|e| panic!("does not read back: {e}\n{json}"));
    assert_eq!(&back, value, "read back");
}

fn range(a1: &str) -> RangeRef {
    RangeRef::parse(a1).unwrap()
}

/// `Style::default()` as written.
const DEFAULT_STYLE: &str = r#"{"font":{"fontFamily":"Calibri","fontSize":11.0,"bold":false,"italic":false,"underline":"none","strikethrough":"none"},"fill":{"none":true},"borders":{"left":{"style":"none"},"right":{"style":"none"},"top":{"style":"none"},"bottom":{"style":"none"},"diagonalDown":{"style":"none"},"diagonalUp":{"style":"none"}},"align":{"horizontal":"general","vertical":"bottom","wrap":false,"shrink":false,"indentLevel":0,"rotation":0},"numberFormat":"General","protection":{"locked":true,"hidden":false}}"#;

#[test]
fn a_cell_style_and_its_parts() {
    pins(&Style::default(), DEFAULT_STYLE);
    let style = Style {
        font: Font {
            name: "Arial".into(),
            size: 12.5,
            bold: true,
            italic: false,
            underline: Underline::SingleAccounting,
            strike: false,
            color: Color::Auto,
            vert: VertAlign::Superscript,
            charset: Some(134),
            scheme: None,
        },
        fill: Fill { pattern: PatternType::DarkUp, fg: Color::Rgb(0xFF0000), bg: Color::Auto },
        borders: Borders {
            left: BorderLine { style: BorderStyle::MediumDashDot, color: Color::Auto },
            top: BorderLine::thin(),
            bottom: BorderLine { style: BorderStyle::Double, color: Color::Theme(4, -250) },
            horizontal: BorderLine { style: BorderStyle::Hair, color: Color::Auto },
            ..Borders::default()
        },
        align: Alignment { h: HAlign::CenterAcross, v: VAlign::Top, wrap: true, shrink: false, indent: 2, rotation: 45 },
        num_fmt: NumFmt::new("0.0%"),
        protection: Protection { locked: false, hidden: true },
        checkbox: true,
    };
    pins(
        &style,
        r##"{"font":{"fontFamily":"Arial","fontSize":12.5,"bold":true,"italic":false,"underline":"singleAccounting","strikethrough":"none","baseline":0.3,"charset":134},
            "fill":{"pattern":{"preset":"darkUpwardDiagonal","fg":{"rgb":"#FF0000"},"bg":{"auto":true}}},
            "borders":{"left":{"style":"mediumDashDot"},"right":{"style":"none"},"top":{"style":"thin"},
                       "bottom":{"style":"double","color":{"theme":"accent1","mods":[{"kind": "luminanceMultiply", "amount": 0.75}]}},"diagonalDown":{"style":"none"},"diagonalUp":{"style":"none"},
                       "horizontal":{"style":"hair"}},
            "align":{"horizontal":"centerAcross","vertical":"top","wrap":true,"shrink":false,"indentLevel":2,"rotation":-45},
            "numberFormat":"0.0%","protection":{"locked":false,"hidden":true},"checkbox":true}"##,
    );
    pins(&PatternType::Gray0625, r#""gray0625""#);
    pins(&BorderStyle::SlantDashDot, r#""slantDashDot""#);
    pins(&VAlign::Distributed, r#""distributed""#);
}

#[test]
fn a_rich_text_run() {
    let run = TextRun::new(
        "Hi",
        RunFont {
            bold: Some(true),
            underline: Some(Underline::DoubleAccounting),
            vert: Some(VertAlign::Subscript),
            size: Some(10.5),
            ..RunFont::default()
        },
    );
    pins(&run, r#"{"text":"Hi","font":{"fontSize":10.5,"bold":true,"underline":"doubleAccounting","baseline":-0.25}}"#);
}

#[test]
fn a_hyperlink_leaves_out_what_it_does_not_set() {
    pins(&Hyperlink::new("https://example.com".into(), None), r#"{"target":"https://example.com"}"#);
    let link = Hyperlink { target: "docs/report.xlsx".into(), tooltip: Some("site".into()), display: Some("Report".into()), external: true };
    pins(&link, r#"{"target":"docs/report.xlsx","tooltip":"site","display":"Report","external":true}"#);
}

#[test]
fn an_anchor_is_in_points() {
    // Kept in pixels at 96 dpi (4 px, 8 px, 100 px by 20 px), written in points.
    let anchor = Anchor { cell: CellRef::new(2, 3), dx: 4.0, dy: 8.0, width: 100.0, height: 20.0, mode: AnchorMode::MoveOnly, one_cell: true };
    pins(&anchor, r#"{"from":{"cell":{"row":2,"column":3},"dx":3.0,"dy":6.0},"width":75.0,"height":15.0,"mode":"moveOnly","oneCell":true}"#);
    pins(&AnchorMode::MoveAndSize, r#""moveAndSize""#);
    pins(&AnchorMode::Absolute, r#""absolute""#);
}

#[test]
fn a_shape_writes_its_kind_and_turn_in_degrees() {
    let shape = Shape {
        id: 5,
        kind: ShapeKind::Shape,
        anchor: Anchor { cell: CellRef::new(0, 1), dx: 0.0, dy: 0.0, width: 40.0, height: 4.0, mode: AnchorMode::MoveAndSize, one_cell: false },
        geometry: stored::Geom::Preset { preset: "roundRect".into(), adjust: [("adj".to_string(), 16667.0)].into() },
        groups: vec![2],
        rotation: 90.0,
        flip_h: true,
        ..Shape::default()
    };
    pins(
        &shape,
        r#"{"id":5,"kind":"shape","anchor":{"from":{"cell":{"row":0,"column":1},"dx":0.0,"dy":0.0},"width":30.0,"height":3.0,"mode":"moveAndSize"},
            "geometry":{"preset":"roundRect","adjust":{"adj":16667.0}},"groups":[2],"rotation":90.0,"flipH":true}"#,
    );
    // Its text is the shared text; left out when it has none.
    pins(
        &Shape { text: stored::TextBody::plain("Hi"), ..shape.clone() },
        r#"{"id":5,"kind":"shape","anchor":{"from":{"cell":{"row":0,"column":1},"dx":0.0,"dy":0.0},"width":30.0,"height":3.0,"mode":"moveAndSize"},
            "geometry":{"preset":"roundRect","adjust":{"adj":16667.0}},"text":{"paragraphs":[{"runs":[{"text":"Hi"}]}]},"groups":[2],"rotation":90.0,"flipH":true}"#,
    );
    pins(&ShapeKind::TextBox, r#""textBox""#);
    pins(&ShapeKind::Ink, r#""ink""#);
}

#[test]
fn an_image_and_a_smart_graphic() {
    let image = Image {
        id: 6,
        anchor: Anchor::default(),
        data: vec![1, 2, 3].into(),
        awaited: None,
        mime: "image/png".into(),
        alt: "logo".into(),
        blip_ext: Some("<a:ext/>".into()),
        crop: Default::default(),
        adjust: Default::default(),
    };
    pins(
        &image,
        r#"{"id":6,"anchor":{"from":{"cell":{"row":0,"column":0},"dx":0.0,"dy":0.0},"width":0.0,"height":0.0,"mode":"moveAndSize"},"data":"AQID","mime":"image/png","alt":"logo","blipExt":"<a:ext/>"}"#,
    );
    let diagram = Diagram {
        id: 7,
        anchor: Anchor::default(),
        name: "Diagram 1".into(),
        parts: vec![DiagramPart {
            role: "data".into(),
            rel_type: "http://example.com/rel".into(),
            content_type: "application/xml".into(),
            ext: "xml".into(),
            data: vec![1, 2, 3].into(),
            awaited: None,
        }],
        drawing_parts: vec![],
    };
    pins(
        &diagram,
        r#"{"id":7,"from":{"cell":{"row":0,"column":0},"dx":0.0,"dy":0.0},"width":0.0,"height":0.0,"mode":"moveAndSize","name":"Diagram 1",
            "parts":[{"role":"data","relationshipType":"http://example.com/rel","contentType":"application/xml","ext":"xml","data":"AQID"}]}"#,
    );
    // The relationship type is stored as `relationshipType`; the abbreviated name is not read.
    let abbreviated = r#"{"role":"data","relType":"http://example.com/rel","contentType":"application/xml","ext":"xml","data":"AQID"}"#;
    assert!(serde_json::from_str::<DiagramPart>(abbreviated).is_err(), "a part stored as `relType` is refused");
}

#[test]
fn a_form_control_writes_its_corners_in_points_and_its_kind_as_a_word() {
    let control = FormControl {
        vml: "<v:shape/>".into(),
        shape_type: String::new(),
        control: None,
        props: Some("<formControlPr/>".into()),
        shape_id: 1025,
        kind: "GBox".into(),
        from: (CellRef::new(1, 2), 3.0, 6.0),
        to: (CellRef::new(4, 5), 0.0, 12.0),
        checked: true,
        text: "Group".into(),
    };
    pins(
        &control,
        r#"{"vml":"<v:shape/>","props":"<formControlPr/>","shapeId":1025,"kind":"groupBox",
            "from":{"cell":{"row":1,"column":2},"dx":2.25,"dy":4.5},"to":{"cell":{"row":4,"column":5},"dx":0.0,"dy":9.0},"checked":true,"text":"Group"}"#,
    );
}

#[test]
fn a_comment_writes_its_replies_as_objects() {
    let comment = Comment {
        author: "Ann".into(),
        text: "fresh".into(),
        replies: vec![("Bo".into(), "yes".into())],
        threaded: true,
        resolved: false,
        hidden: true,
        ..Default::default()
    };
    pins(&comment, r#"{"author":"Ann","text":"fresh","replies":[{"author":"Bo","text":"yes"}],"threaded":true,"resolved":false,"hidden":true}"#);
}

#[test]
fn a_table_its_columns_and_its_filter() {
    let table = Table {
        id: 3,
        name: "Fruit".into(),
        range: range("H1:I4"),
        header_row: true,
        totals_row: true,
        columns: vec![
            TableColumn { name: "Name".into(), totals: TotalsFn::None, totals_label: Some("Total".into()), formula: None },
            TableColumn { name: "Qty".into(), totals: TotalsFn::CountNums, totals_label: None, formula: Some("[@Name]".into()) },
        ],
        style: "TableStyleMedium2".into(),
        banded_rows: true,
        banded_cols: false,
        first_col: false,
        last_col: true,
        filter_button: true,
        criteria: vec![(1, FilterCriterion::Values { values: vec!["a".into()], blanks: true })],
    };
    pins(
        &table,
        r#"{"id":3,"name":"Fruit","range":{"start":{"row":0,"column":7},"end":{"row":3,"column":8}},"headerRow":true,"totalRow":true,
            "columns":[{"name":"Name","totals":"none","totalsLabel":"Total"},{"name":"Qty","totals":"countNums","formula":"[@Name]"}],
            "style":"TableStyleMedium2","bandedRows":true,"bandedColumns":false,"firstColumn":false,"lastColumn":true,"filterButton":true,
            "criteria":[{"column":1,"criterion":{"kind":"values","values":["a"],"blanks":true}}]}"#,
    );
    pins(&TotalsFn::StdDev, r#""stdDev""#);
}

#[test]
fn a_filter_criterion_names_its_kind() {
    pins(
        &FilterCriterion::Custom { a: (">=".into(), "5".into()), b: Some(("<".into(), "9".into())), and: true },
        r#"{"kind":"custom","operator":">=","value":"5","secondOperator":"<","secondValue":"9","and":true}"#,
    );
    pins(
        &FilterCriterion::Custom { a: ("=".into(), "*abc*".into()), b: None, and: false },
        r#"{"kind":"custom","operator":"=","value":"*abc*","and":false}"#,
    );
    pins(&FilterCriterion::Top10 { bottom: true, percent: false, count: 3.0 }, r#"{"kind":"top","bottom":true,"percent":false,"count":3}"#);
    // With `percent`, the share is a ratio, 0 to 1.
    pins(&FilterCriterion::Top10 { bottom: false, percent: true, count: 0.25 }, r#"{"kind":"top","bottom":false,"percent":true,"count":0.25}"#);
    pins(&FilterCriterion::AboveAverage(false), r#"{"kind":"average","above":false}"#);
    pins(&FilterCriterion::FillColor(Color::Rgb(255)), r##"{"kind":"fillColor","color":{"rgb":"#0000FF"}}"##);
    pins(&FilterCriterion::FontColor(Color::Auto), r#"{"kind":"fontColor"}"#);
    let filter = AutoFilter {
        range: range("A1:C5"),
        criteria: vec![(0, FilterCriterion::AboveAverage(true))],
        extra: vec![ForeignAttr { name: "x14:a".into(), ns: "urn:x".into(), value: "1".into() }],
    };
    pins(
        &filter,
        r#"{"range":{"start":{"row":0,"column":0},"end":{"row":4,"column":2}},"criteria":[{"column":0,"criterion":{"kind":"average","above":true}}],
            "extra":[{"name":"x14:a","ns":"urn:x","value":"1"}]}"#,
    );
}

#[test]
fn a_conditional_format_names_its_rule_and_thresholds_by_kind() {
    let cf = CondFormat {
        ranges: vec![range("B2:B5")],
        rule: CfRule::CellIs { op: CfOperator::GreaterOrEqual, a: "$B$3".into(), b: None, style: Box::default() },
        priority: 1,
        stop_if_true: true,
        in_file: Default::default(),
    };
    pins(
        &cf,
        &format!(
            r#"{{"ranges":[{{"start":{{"row":1,"column":1}},"end":{{"row":4,"column":1}}}}],"rule":{{"kind":"cellValue","operator":"greaterThanOrEqual","value":"=$B$3","style":{DEFAULT_STYLE}}},"priority":1,"stopIfTrue":true}}"#
        ),
    );
    pins(
        &CfRule::ColorScale {
            stops: vec![(CfValueKind::Min, Color::Rgb(1)), (CfValueKind::Percentile(50.0), Color::Auto), (CfValueKind::Max, Color::Rgb(2))],
        },
        r##"{"kind":"colorScale","stops":[{"threshold":{"kind":"min"},"color":{"rgb":"#000001"}},{"threshold":{"kind":"percentile","value":0.5}},{"threshold":{"kind":"max"},"color":{"rgb":"#000002"}}]}"##,
    );
    pins(
        &CfRule::DataBar {
            min: CfValueKind::Formula("$B$2".into()),
            max: CfValueKind::Number(10.5),
            color: Color::Rgb(3),
            gradient: true,
            show_value: false,
        },
        r##"{"kind":"dataBar","min":{"kind":"formula","value":"$B$2"},"max":{"kind":"number","value":10.5},"color":{"rgb":"#000003"},"gradient":true,"showValue":false}"##,
    );
    pins(
        &CfRule::IconSet {
            set: "3Arrows".into(),
            thresholds: vec![CfValueKind::Percent(0.0), CfValueKind::Percent(33.0)],
            reverse: false,
            show_value: true,
        },
        r#"{"kind":"iconSet","set":"3Arrows","thresholds":[{"kind":"percent","value":0.0},{"kind":"percent","value":0.33}],"reverse":false,"showValue":true}"#,
    );
    pins(
        &CfRule::AboveAverage { below: true, equal: false, std_dev: 2, style: Box::default() },
        &format!(r#"{{"kind":"aboveAverage","below":true,"equal":false,"standardDeviations":2,"style":{DEFAULT_STYLE}}}"#),
    );
    pins(&CfRule::NoBlanks { style: Box::default() }, &format!(r#"{{"kind":"noBlanks","style":{DEFAULT_STYLE}}}"#));
    pins(
        &CfRule::Top10 { bottom: false, percent: true, count: 0.1, style: Box::default() },
        &format!(r#"{{"kind":"top","bottom":false,"percent":true,"count":0.1,"style":{DEFAULT_STYLE}}}"#),
    );
    pins(
        &CfRule::Top10 { bottom: true, percent: false, count: 3.0, style: Box::default() },
        &format!(r#"{{"kind":"top","bottom":true,"percent":false,"count":3,"style":{DEFAULT_STYLE}}}"#),
    );
}

#[test]
fn a_data_validation_uses_the_names_of_its_command() {
    let rule = Validation {
        ranges: vec![range("D2:D5")],
        kind: ValidationKind::Decimal,
        op: CfOperator::GreaterOrEqual,
        f1: "1".into(),
        f2: Some("9".into()),
        allow_blank: false,
        in_cell_dropdown: true,
        input_title: "In".into(),
        input_message: "msg".into(),
        show_input: true,
        error_title: "Err".into(),
        error_message: "bad".into(),
        error_style: ErrorStyle::Warning,
        show_error: false,
    };
    pins(
        &rule,
        r#"{"ranges":[{"start":{"row":1,"column":3},"end":{"row":4,"column":3}}],"kind":"decimal","operator":"greaterThanOrEqual","value":"1","secondValue":"9",
            "ignoreBlank":false,"dropdown":true,"inputTitle":"In","inputMessage":"msg","showInput":true,"errorTitle":"Err","errorMessage":"bad",
            "errorStyle":"warning","showError":false}"#,
    );
    pins(&ValidationKind::TextLength, r#""textLength""#);
}

#[test]
fn a_sparkline() {
    let sparkline =
        Sparkline { cell: CellRef::new(1, 6), source: "Data!B2:B5".into(), kind: SparklineKind::WinLoss, color: Color::Auto, markers: true };
    pins(&sparkline, r#"{"cell":{"row":1,"column":6},"source":"Data!B2:B5","kind":"winLoss","markers":true}"#);
}

#[test]
fn a_pivot_table() {
    let pivot = PivotTable {
        id: 1,
        name: "Pivot1".into(),
        source: "Data!$A$1:$B$5".into(),
        anchor: CellRef::new(1, 12),
        rows: vec![PivotField {
            source_col: "Region".into(),
            sort: PivotSort::Desc,
            date_group: PivotDateGroup::Quarters,
            collapsed_items: vec!["East".into()],
        }],
        values: vec![PivotValue {
            source_col: "Sales".into(),
            func: PivotFunc::StdDevP,
            name: "Sum of Sales".into(),
            show_as: PivotShowAs::PercentOfGrandTotal,
            number_format: None,
        }],
        filters: vec![PivotFilter { source_col: "Year".into(), selected: None }],
        layout: PivotLayout::Tabular,
        ..PivotTable::default()
    };
    pins(
        &pivot,
        r#"{"id":1,"name":"Pivot1","source":"Data!$A$1:$B$5","at":{"row":1,"column":12},
            "rows":[{"sourceColumn":"Region","sort":"desc","dateGrouping":"quarters","collapsedItems":["East"]}],"columns":[],
            "values":[{"sourceColumn":"Sales","function":"stdDevP","name":"Sum of Sales","showAs":"percentOfGrandTotal"}],
            "filters":[{"sourceColumn":"Year"}],"layout":"tabular","grandTotalsRows":true,"grandTotalsColumns":true,"subtotals":true,"subtotalsTop":true,
            "style":"PivotStyleLight16","showHeaders":true}"#,
    );
}

#[test]
fn a_defined_name() {
    let name = DefinedName { name: "Local".into(), scope: Some(1), formula: "Summary!$B$1".into(), comment: String::new(), hidden: true };
    pins(&name, r#"{"name":"Local","scope":1,"formula":"Summary!$B$1","comment":"","hidden":true}"#);
    let name = DefinedName { name: "Prices".into(), scope: None, formula: "Data!$B$2:$B$5".into(), comment: "the prices".into(), hidden: false };
    pins(&name, r#"{"name":"Prices","formula":"Data!$B$2:$B$5","comment":"the prices","hidden":false}"#);
}

#[test]
fn print_settings_are_in_points_and_fractions() {
    let print = PrintSettings {
        orientation: Orientation::Landscape,
        margins: [1.0, 0.5, 0.25, 2.0, 0.0, 0.125],
        print_area: Some(range("A1:B2")),
        title_rows: Some((0, 1)),
        scale: 85,
        fit_to: Some((1, 0)),
        gridlines: true,
        center_h: true,
        header: "&CData".into(),
        row_breaks: vec![9],
        ..PrintSettings::default()
    };
    pins(
        &print,
        r#"{"orientation":"landscape","paper":"A4","margins":[72.0,36.0,18.0,144.0,0.0,9.0],"printArea":{"start":{"row":0,"column":0},"end":{"row":1,"column":1}},
            "titleRows":[0,1],"scale":0.85,"fitTo":[1,0],"gridlines":true,"headings":false,"centerH":true,"centerV":false,"header":"&CData","footer":"",
            "rowBreaks":[9],"colBreaks":[]}"#,
    );
}

#[test]
fn margins_are_points_a_file_holds() {
    // The default margins (0.7, 0.75 and 0.3 inches) are not exact in an `f32`; their points are
    // whole EMU (M29), and read back they are the same margins.
    pins(
        &PrintSettings::default(),
        r#"{"orientation":"portrait","paper":"A4","margins":[50.4,50.4,54.0,54.0,21.6,21.6],"scale":1.0,"gridlines":false,"headings":false,
            "centerH":false,"centerV":false,"header":"","footer":"","rowBreaks":[],"colBreaks":[]}"#,
    );
}

#[test]
fn sheet_protection_and_line_info() {
    let protection = SheetProtection { password_hash: Some(42), select_locked: true, ..SheetProtection::default() };
    pins(
        &protection,
        r#"{"passwordHash":42,"selectLocked":true,"selectUnlocked":false,"formatCells":false,"formatColumns":false,"formatRows":false,"insertColumns":false,
            "insertRows":false,"deleteColumns":false,"deleteRows":false,"sort":false,"autoFilter":false}"#,
    );
    // A size kept in pixels (24 px) is written in points.
    let info = LineInfo { size: Some(24.0), hidden: true, filtered: false, outline: 2, collapsed: true, style: Some(StyleId(3)), custom: true };
    pins(&info, r#"{"size":18.0,"hidden":true,"outlineLevel":2,"collapsed":true,"style":3,"sizeSet":true}"#);
    let filtered = LineInfo { hidden: true, filtered: true, ..LineInfo::default() };
    pins(&filtered, r#"{"hidden":true,"filtered":true,"outlineLevel":0,"collapsed":false,"sizeSet":false}"#);
    pins(&LineInfo::default(), r#"{"hidden":false,"outlineLevel":0,"collapsed":false,"sizeSet":false}"#);
    pins(&Visibility::VeryHidden, r#""veryHidden""#);
}

#[test]
fn workbook_settings() {
    let calc = CalcSettings {
        mode: CalcMode::AutomaticExceptTables,
        iterative: true,
        max_iterations: 50,
        max_change: 0.01,
        precision_as_displayed: false,
        full_calc_on_load: true,
    };
    pins(
        &calc,
        r#"{"mode":"automaticExceptTables","iterative":true,"maxIterations":50,"maxChange":0.01,"precisionAsDisplayed":false,"fullCalcOnLoad":true}"#,
    );
    pins(&DateSystem::D1904, r#""1904""#);
    pins(&DateSystem::D1900, r#""1900""#);
    let info = CellStyleInfo {
        builtin: Some(3),
        custom_builtin: true,
        excludes: StyleParts { number_format: true, ..StyleParts::default() },
        ..CellStyleInfo::default()
    };
    pins(&info, r#"{"builtin":3,"customBuiltin":true,"excludes":{"numberFormat":true}}"#);
    // Twips and thousandths, written as points and a fraction.
    let view = WorkbookView {
        x: Some(240),
        y: Some(-20),
        width: Some(28800),
        height: Some(15),
        tab_ratio: Some(600),
        first_sheet: Some(1),
        visibility: Some("hidden".into()),
        show_horizontal_scroll: Some(false),
        ..WorkbookView::default()
    };
    pins(
        &view,
        r#"{"x":12.0,"y":-1.0,"width":1440.0,"height":0.75,"tabsWidth":0.6,"firstVisibleSheet":1,"visibility":"hidden","showHorizontalScroll":false}"#,
    );
    let version = FileVersion { app_name: "xl".into(), last_edited: "7".into(), rup_build: "27328".into(), ..FileVersion::default() };
    pins(&version, r#"{"appName":"xl","lastEdited":"7","rupBuild":"27328"}"#);
}

#[test]
fn table_styles_and_named_cell_styles() {
    let styles = TableStyles {
        default_table: Some("TableStyleMedium9".into()),
        default_pivot: None,
        styles: vec![TableStyleDef {
            name: "Mine".into(),
            table: Some(true),
            pivot: None,
            uid: None,
            elements: vec![TableStyleElement { kind: "wholeTable".into(), size: Some(2), style: Style::default() }],
        }],
    };
    pins(
        &styles,
        &format!(
            r#"{{"defaultTable":"TableStyleMedium9","styles":[{{"name":"Mine","table":true,"elements":[{{"kind":"wholeTable","size":2,"style":{DEFAULT_STYLE}}}]}}]}}"#
        ),
    );
    let named = vec![("Highlight".to_owned(), Style::default())];
    let written = kition_sheet_model::forms::named_styles::serialize(&named, serde_json::value::Serializer).unwrap();
    let expected: Value = serde_json::from_str(&format!(r#"[{{"name":"Highlight","style":{DEFAULT_STYLE}}}]"#)).unwrap();
    assert_eq!(written, expected);
    assert_eq!(kition_sheet_model::forms::named_styles::deserialize(expected).unwrap(), named);
}

#[test]
fn parts_kept_as_written() {
    let kept = KeptParts {
        parts: vec![KeptPart {
            name: "xl/vbaProject.bin".into(),
            content_type: "application/vnd.ms-office.vbaProject".into(),
            data: vec![1, 2, 3].into(),
            awaited: None,
            rels: vec![],
        }],
        package: vec![],
        workbook: vec![KeptRel { id: "rId9".into(), ty: "http://example.com/vbaProject".into(), target: "vbaProject.bin".into(), external: false }],
        workbook_xml: vec!["<x/>".into()],
        code_name: Some("ThisWorkbook".into()),
    };
    pins(
        &kept,
        r#"{"parts":[{"name":"xl/vbaProject.bin","contentType":"application/vnd.ms-office.vbaProject","data":"AQID"}],
            "workbook":[{"id":"rId9","relationshipType":"http://example.com/vbaProject","target":"vbaProject.bin"}],"workbookXml":["<x/>"],"codeName":"ThisWorkbook"}"#,
    );
    let sheet = SheetKept { printer_settings: Some("rId3".into()), code_name: Some("Sheet1".into()), ..SheetKept::default() };
    pins(&sheet, r#"{"printerSettings":"rId3","codeName":"Sheet1"}"#);
}

/// A cell colour's theme tint is SpreadsheetML's: the colour's HSL luminance `l` becomes
/// `l * (1 + t)` for a negative tint and `l * (1 - t) + t` for a positive one. DrawingML's
/// `luminanceMultiply` multiplies the luminance and `luminanceOffset` adds to it, so a tint `t` is exactly
/// `luminanceMultiply` 1 + t (darker) or `luminanceMultiply` 1 - t and `luminanceOffset` t (lighter): the colour
/// resolves as before and the `.xlsx` writes the same `tint` back. Every tint of every slot reads
/// back as itself.
#[test]
fn a_theme_tint_is_lum_mod_and_lum_off() {
    pins(
        &Color::Theme(1, 400),
        r#"{"theme":"dark1","mods":[{"kind": "luminanceMultiply", "amount": 0.6},{"kind": "luminanceOffset", "amount": 0.4}]}"#,
    );
    pins(&Color::Theme(11, -1000), r#"{"theme":"followedHyperlink","mods":[{"kind": "luminanceMultiply", "amount": 0.0}]}"#);
    pins(&Color::Theme(0, 0), r#"{"theme":"light1"}"#);
    for slot in 0..12u8 {
        for tint in -1000..=1000i16 {
            let c = Color::Theme(slot, tint);
            let stored = c.stored().unwrap();
            let lum_mod = stored.mods.iter().find_map(|m| if let kition_sheet_model::stored::ColorMod::LumMod(v) = m { Some(*v) } else { None });
            let lum_off = stored.mods.iter().find_map(|m| if let kition_sheet_model::stored::ColorMod::LumOff(v) = m { Some(*v) } else { None });
            match tint.cmp(&0) {
                std::cmp::Ordering::Less => assert_eq!((lum_mod, lum_off), (Some((1000 + i32::from(tint)) * 100), None)),
                std::cmp::Ordering::Equal => assert_eq!((lum_mod, lum_off), (None, None)),
                std::cmp::Ordering::Greater => assert_eq!((lum_mod, lum_off), (Some((1000 - i32::from(tint)) * 100), Some(i32::from(tint) * 100))),
            }
            assert_eq!(Color::from_stored(&stored), Some(c), "slot {slot}, tint {tint}");
        }
    }
    // Automatic is no colour: left out as a member, `{"auto": true}` where one is required.
    pins(&Color::Auto, r#"{"auto":true}"#);
}

/// The theme is the shared office theme: colours by slot name, the fonts' Latin faces, the part
/// as the file wrote it beside them.
#[test]
fn the_theme_is_the_shared_theme() {
    pins(
        &Theme::default(),
        r##"{"name":"Classic","colors":{"dark1":{"rgb":"#000000"},"light1":{"rgb":"#FFFFFF"},"dark2":{"rgb":"#0E2841"},"light2":{"rgb":"#E8E8E8"},"accent1":{"rgb":"#156082"},"accent2":{"rgb":"#E97132"},
            "accent3":{"rgb":"#196B24"},"accent4":{"rgb":"#0F9ED5"},"accent5":{"rgb":"#A02B93"},"accent6":{"rgb":"#4EA72E"},"hyperlink":{"rgb":"#467886"},"followedHyperlink":{"rgb":"#96607D"}},
            "fonts":{"major":{"latin":"Calibri"},"minor":{"latin":"Calibri"}}}"##,
    );
    let kept = Theme { raw: Some("<a:theme/>".into()), name: String::new(), ..Theme::default() };
    let written = serde_json::to_value(&kept).unwrap();
    assert_eq!(written["raw"], "<a:theme/>");
    assert!(written.get("name").is_none(), "an empty name is left out");
    assert_eq!(serde_json::from_value::<Theme>(written).unwrap(), kept);
}

/// A chart is the shared stored chart (`kition_sheet_model::stored::Chart`) beside its id and cell
/// anchor: its data as references (`{"ref": …}`), a series' colour and line width as the shared
/// series writes them, a combination's series with their own type.
#[test]
fn a_chart_is_the_shared_chart() {
    use kition_office_core::chart::{ChartKind, Grouping, LegendPos};
    let chart = Chart {
        id: 4,
        anchor: Anchor::default(),
        chart: stored::Chart {
            kind: ChartKind::Column,
            grouping: Grouping::PercentStacked,
            title: Some("Totals".into()),
            series: vec![stored::Series {
                name: stored::SeriesName::Ref(stored::CellRef::new("Data!$B$1")),
                values: stored::NumberData::Ref(stored::CellRef::new("Data!$B$2:$B$5")),
                categories: Some(stored::CellRef::new("Data!$A$2:$A$5")),
                fill: Some(stored::Fill::Solid(stored::Color::rgb(stored::Rgb(0xFF, 0, 0)))),
                stroke: stored::Line { width: Some(1.5), ..stored::Line::default() },
                kind: Some(ChartKind::LineMarkers),
                ..stored::Series::default()
            }],
            legend: Some(LegendPos::Right),
            labels: stored::DataLabels { value: true, ..stored::DataLabels::default() },
            axes: vec![
                stored::Axis { id: 1, kind: stored::AxisKind::Category, position: stored::AxisPos::Bottom, cross_axis: 2, ..stored::Axis::default() },
                stored::Axis {
                    id: 2,
                    kind: stored::AxisKind::Value,
                    position: stored::AxisPos::Left,
                    cross_axis: 1,
                    number_format: Some("0%".into()),
                    ..stored::Axis::default()
                },
            ],
            style: Some(2),
            source: Some(stored::CellRef::new("Data!$A$1:$B$5")),
            by_rows: true,
            ..stored::Chart::default()
        },
    };
    pins(
        &chart,
        r##"{"id":4,"anchor":{"from":{"cell":{"row":0,"column":0},"dx":0.0,"dy":0.0},"width":0.0,"height":0.0,"mode":"moveAndSize"},
            "kind":"column","grouping":"percentStacked","title":"Totals","categories":[],
            "series":[{"name":{"ref":"Data!$B$1"},"values":{"ref":"Data!$B$2:$B$5"},"categories":{"ref":"Data!$A$2:$A$5"},"color":{"rgb":"#FF0000"},"kind":"lineMarkers","lineWidth":1.5}],
            "legend":"right","labels":{"value":true},
            "axes":[{"id":1,"kind":"category","position":"bottom","crossAxis":2},{"id":2,"kind":"value","position":"left","numberFormat":"0%","crossAxis":1}],
            "style":2,"source":{"ref":"Data!$A$1:$B$5"},"byRows":true}"##,
    );
}

/// A cellValue rule's operands are kept as formula text and written as typed into a cell, so what
/// `conditionalFormat.apply` takes reads back unchanged; a text that would type as a number or a
/// formula keeps its quotes behind `=`.
#[test]
fn a_rules_operands_are_written_as_typed_into_a_cell() {
    use kition_sheet_model::forms::operand;
    for (formula, typed) in [
        ("5", "5"),
        ("-1.5", "-1.5"),
        ("\"abc\"", "abc"),
        ("\"a\"\"b\"", "a\"b"),
        ("\"5\"", "=\"5\""),
        ("\"=x\"", "=\"=x\""),
        ("$B$3", "=$B$3"),
        ("\"a\"&\"b\"", "=\"a\"&\"b\""),
    ] {
        assert_eq!((operand::input(formula), operand::formula(typed)), (typed.to_string(), formula.to_string()), "{formula}");
    }
}

/// Stacked text (one letter under another) is a text direction, not the file's rotation 255; a
/// rotation is degrees from -90 to 90.
#[test]
fn stacked_text_is_a_text_direction_not_a_rotation_code() {
    let stacked = Alignment { rotation: Alignment::STACKED, ..Alignment::default() };
    pins(
        &stacked,
        r#"{"horizontal":"general","vertical":"bottom","wrap":false,"shrink":false,"indentLevel":0,"rotation":0,"textDirection":"stacked"}"#,
    );
    let turned = Alignment { rotation: -45, ..Alignment::default() };
    pins(&turned, r#"{"horizontal":"general","vertical":"bottom","wrap":false,"shrink":false,"indentLevel":0,"rotation":45}"#);
    let code = serde_json::from_str::<Alignment>(
        r#"{"horizontal":"general","vertical":"bottom","wrap":false,"shrink":false,"indentLevel":0,"rotation":255}"#,
    );
    assert!(code.is_err_and(|e| e.to_string().contains("textDirection")));
}
