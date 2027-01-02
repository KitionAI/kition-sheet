//! What the kit stores conforms to its schema (`KitModel` M31): a workbook using every feature the
//! KDM state stores, the same workbook after rows are inserted and deleted (its axis history), and
//! every `.xlsx` the repository commits, opened, each checked with
//! `kition_kdm::testing::conformance`: every object's type and field is declared, every value has
//! the described shape, and the schema leaves nothing undescribed.

mod common;

use std::path::{Path, PathBuf};

use common::{SharedBlobs, actor, at, delete_rows, edit, first, insert_rows, new_kdm_state, range, rich};
use kdm_model::SheetModel;
use kition_kit::kdm::KdmState;
use kition_kit::kdm::testing::conformance;
use kition_kit::session::KitModel;
use kition_sheet_core::{DateSystem, Value};
use kition_sheet_model::stored as st;
use kition_sheet_model::{
    Alignment, Anchor, AnchorMode, AutoFilter, BorderLine, BorderStyle, Cell, CellStyleInfo, CfOperator, CfRule, CfValueKind, Color, CondFormat,
    ConnectionEnd, Diagram, DiagramPart, ErrorStyle, Extensions, FileVersion, FilterCriterion, ForeignAttr, FormControl, GradientKept, GuideKept,
    HAlign, InkStroke, KeptPart, KeptParts, KeptRel, NumFmt, Orientation, Palette, PatternType, PivotField, PivotFilter, PivotValue, RunColor, Shape,
    ShapeConnection, ShapeKind, SheetKept, SparklineKind, Style, StyleId, StyleParts, TableStyleDef, TableStyleElement, TableStyles, TotalsFn,
    Underline, VAlign, Validation, ValidationKind, Workbook, WorkbookView,
};

/// Asserts that `kdm_state`'s content conforms: the schema describes every value, every type it
/// names resolves, and the content holds what it describes.
fn assert_conforms(what: &str, kdm_state: &KdmState) {
    let report = conformance(kdm_state).unwrap_or_else(|error| panic!("{what}: {error}"));
    assert!(report.is_clean(), "{what}:\n{report}");
}

fn rgb(v: u32) -> st::Color {
    st::Color::rgb(st::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// A cell format setting every part of a style.
fn fancy() -> Style {
    let mut s = Style::default();
    s.font.color = Color::rgb(200, 0, 0);
    s.font.charset = Some(1);
    s.font.scheme = Some("minor".into());
    s.font.underline = Underline::SingleAccounting;
    s.fill = kition_sheet_model::Fill { pattern: PatternType::Gray125, fg: Color::rgb(1, 2, 3), bg: Color::Theme(4, 200) };
    s.borders.left = BorderLine { style: BorderStyle::Thin, color: Color::rgb(0, 0, 0) };
    s.borders.diag_up = BorderLine { style: BorderStyle::Dashed, color: Color::Auto };
    s.borders.horizontal = BorderLine { style: BorderStyle::Hair, color: Color::Auto };
    s.align = Alignment { h: HAlign::CenterAcross, v: VAlign::Top, wrap: true, shrink: false, indent: 2, rotation: 45 };
    s.protection.hidden = true;
    s.checkbox = true;
    s.num_fmt = NumFmt::new("0.00");
    s
}

fn anchor(a1: &str) -> Anchor {
    Anchor { cell: at(a1), dx: 1.0, dy: 2.0, width: 60.0, height: 30.0, mode: AnchorMode::MoveOnly, one_cell: true }
}

/// Shapes using every member a shape stores: a preset shape with rich text (every run mark and a
/// field), groups, rotation and the kept members; an ink shape; a connector with one empty
/// paragraph.
fn shapes() -> Vec<Shape> {
    let marked = st::RunProps {
        font_family: Some("Arial".into()),
        font_family_east_asian: Some("SimSun".into()),
        font_family_complex_script: Some("Arial".into()),
        font_family_symbol: Some("Symbol".into()),
        font_size: Some(12.0),
        bold: Some(true),
        italic: Some(false),
        underline: Some(st::Underline::Double),
        underline_color: Some(rgb(0xFF0000)),
        strikethrough: Some(st::Strikethrough::Single),
        baseline: Some(0.3),
        caps: Some(st::Caps::Small),
        spacing: Some(1.5),
        kern: Some(10.0),
        fill: Some(st::Fill::Solid(rgb(0x445566))),
        stroke: Some(st::Line { width: Some(0.5), ..st::Line::default() }),
        highlight: Some(rgb(0xFFFF00)),
        link: Some(st::Hyperlink::url("https://kition.ai")),
        lang: Some("en-US".into()),
        effects: Some(st::Effects { soft_edge: Some(2.0), ..st::Effects::default() }),
        no_proof: Some(true),
    };
    let text = st::TextBody {
        paragraphs: vec![
            st::Paragraph {
                runs: vec![
                    st::Run::with("Rich", marked),
                    st::Run {
                        text: "3".into(),
                        kind: st::RunKind::Field { field: "slideNumber".into(), format: None },
                        props: st::RunProps::default(),
                    },
                ],
                ..st::Paragraph::default()
            },
            st::Paragraph { level: 1, runs: vec![st::Run::new("second")], ..st::Paragraph::default() },
        ],
        vertical_align: Some(st::VerticalAlign::Center),
        ..st::TextBody::default()
    };
    let stroke: InkStroke = serde_json::from_value(serde_json::json!({
        "tool": "highlighter", "color": { "rgb": "#112233" }, "width": 2.0, "points": [[0.0, 0.0, 0.5], [10.0, 5.0, 0.7]]
    }))
    .unwrap_or_else(|error| panic!("ink stroke: {error}"));
    let kept = Some(GradientKept { rot_with_shape_absent: true, scaled_absent: false });
    vec![
        Shape {
            id: 30,
            kind: ShapeKind::Shape,
            anchor: anchor("K20"),
            geometry: st::Geom::Preset { preset: "star5".into(), adjust: [("adj".to_string(), 19098.0)].into() },
            fill: st::Fill::Solid(rgb(0x4472C4).with_alpha(0.5)),
            stroke: st::Line {
                fill: Some(st::Fill::Solid(rgb(0))),
                width: Some(0.75),
                dash: Some(st::Dash::Preset(st::DashPreset::Solid)),
                ..st::Line::default()
            },
            effects: st::Effects { soft_edge: Some(3.0), ..st::Effects::default() },
            text,
            groups: vec![40],
            rotation: 45.0,
            flip_h: true,
            style_refs: Some("<xdr:style/>".into()),
            adjust_kept: vec![GuideKept { name: "adj".into(), fmla: "val 19098".into() }],
            gradient_kept: kept,
            stroke_gradient_kept: kept,
            ..Default::default()
        },
        Shape { id: 31, kind: ShapeKind::Ink, anchor: anchor("M20"), ink: vec![stroke], groups: vec![40], ..Default::default() },
        Shape {
            id: 32,
            anchor: anchor("O20"),
            connection: Some(ShapeConnection { start: Some(ConnectionEnd { id: 30, site: 1 }), end: Some(ConnectionEnd { id: 31, site: 3 }) }),
            text: st::TextBody { paragraphs: vec![st::Paragraph::default()], ..st::TextBody::default() },
            ..Default::default()
        },
    ]
}

/// [`rich`] with every feature it leaves out: each conditional format rule, filter criterion and
/// validation member, a pivot table's fields, the workbook's own colours, window, versions, table
/// styles, extensions and kept parts, a sheet's kept elements, smart graphic and form control, and
/// the shapes of [`shapes`].
fn every_feature() -> Workbook {
    let mut wb = rich();
    let fancy = fancy();
    let styled = wb.styles.derive(StyleId::DEFAULT, |s| *s = fancy.clone());
    wb.date_system = DateSystem::D1904;
    wb.calc.full_calc_on_load = true;
    wb.protected_structure = true;
    wb.theme.raw = Some("<a:theme name=\"Office\"/>".into());
    wb.palette = Some(Palette {
        indexed: vec![0x000000, 0xFFFFFF],
        recent: vec![RunColor { rgb: Some("FFC00000".into()), ..RunColor::default() }, RunColor { indexed: Some(10), ..RunColor::default() }],
    });
    wb.cell_styles.push(("Fancy".into(), fancy.clone()));
    wb.custom_lists.push(vec!["Low".into(), "Medium".into(), "High".into()]);
    wb.cell_style_info.insert(
        "Fancy".into(),
        CellStyleInfo {
            builtin: Some(3),
            level: Some(1),
            custom_builtin: true,
            hidden: true,
            excludes: StyleParts { font: true, ..StyleParts::default() },
        },
    );
    wb.view = Some(WorkbookView {
        x: Some(240),
        y: Some(120),
        width: Some(28800),
        height: Some(12000),
        tab_ratio: Some(600),
        first_sheet: Some(0),
        visibility: Some("visible".into()),
        show_sheet_tabs: Some(true),
        ..WorkbookView::default()
    });
    wb.file_version = Some(FileVersion { app_name: "xl".into(), last_edited: "7".into(), ..FileVersion::default() });
    wb.table_styles = TableStyles {
        default_table: Some("TableStyleMedium2".into()),
        default_pivot: Some("PivotStyleLight16".into()),
        styles: vec![TableStyleDef {
            name: "Mine".into(),
            table: Some(true),
            pivot: Some(false),
            uid: Some("{00000000-0000-0000-0000-000000000001}".into()),
            elements: vec![TableStyleElement { kind: "headerRow".into(), size: Some(1), style: fancy.clone() }],
        }],
    };
    wb.extensions = Extensions { workbook: vec!["<ext uri=\"{X}\"/>".into()], styles: vec!["<ext uri=\"{Y}\"/>".into()] };
    let rel = KeptRel { id: "rId9".into(), ty: "http://schemas.example/custom".into(), target: "custom.bin".into(), external: false };
    wb.kept = KeptParts {
        parts: vec![KeptPart {
            name: "xl/custom.bin".into(),
            content_type: "application/octet-stream".into(),
            data: vec![1, 2, 3].into(),
            awaited: None,
            rels: vec![rel.clone()],
        }],
        workbook: vec![rel.clone()],
        workbook_xml: vec!["<x/>".into()],
        code_name: Some("ThisWorkbook".into()),
        ..KeptParts::default()
    };
    let d = wb.sheet_mut(0).unwrap_or_else(|| panic!("Data"));
    d.set_cell(at("G10"), Cell { value: Value::Number(1.0), formula: None, style: styled, rich: None });
    let style = || Box::new(fancy.clone());
    let rules = vec![
        CfRule::CellIs { op: CfOperator::Between, a: "1".into(), b: Some("$B$5".into()), style: style() },
        CfRule::ContainsText { text: "a".into(), style: style() },
        CfRule::NotContainsText { text: "b".into(), style: style() },
        CfRule::BeginsWith { text: "c".into(), style: style() },
        CfRule::EndsWith { text: "d".into(), style: style() },
        CfRule::Blanks { style: style() },
        CfRule::NoBlanks { style: style() },
        CfRule::Errors { style: style() },
        CfRule::NoErrors { style: style() },
        CfRule::Duplicate { style: style() },
        CfRule::Unique { style: style() },
        CfRule::Top10 { bottom: true, percent: false, count: 3.0, style: style() },
        CfRule::AboveAverage { below: false, equal: true, std_dev: 1, style: style() },
        CfRule::TimePeriod { period: "today".into(), style: style() },
        CfRule::ColorScale {
            stops: vec![
                (CfValueKind::Min, Color::rgb(255, 0, 0)),
                (CfValueKind::Percentile(50.0), Color::rgb(255, 255, 0)),
                (CfValueKind::Max, Color::Auto),
            ],
        },
        CfRule::IconSet {
            set: "3Arrows".into(),
            thresholds: vec![CfValueKind::Percent(0.0), CfValueKind::Number(33.0), CfValueKind::Formula("$B$2".into())],
            reverse: true,
            show_value: false,
        },
    ];
    d.cond_formats.extend(rules.into_iter().zip(10..).map(|(rule, priority)| CondFormat {
        ranges: vec![range("A2:A5")],
        rule,
        priority,
        stop_if_true: false,
        in_file: Default::default(),
    }));
    d.validations.push(Validation {
        ranges: vec![range("E10:E12")],
        kind: ValidationKind::Whole,
        op: CfOperator::Between,
        f1: "1".into(),
        f2: Some("$B$2".into()),
        allow_blank: true,
        in_cell_dropdown: false,
        input_title: "In".into(),
        input_message: "Type a number".into(),
        show_input: true,
        error_title: "Out".into(),
        error_message: "Not a number".into(),
        error_style: ErrorStyle::Warning,
        show_error: true,
    });
    d.autofilter = Some(AutoFilter {
        range: range("A1:F5"),
        criteria: vec![
            (0, FilterCriterion::Values { values: vec!["Apples".into()], blanks: true }),
            (1, FilterCriterion::Custom { a: ("greaterThan".into(), "1".into()), b: Some(("lessThan".into(), "9".into())), and: true }),
            (2, FilterCriterion::Top10 { bottom: false, percent: true, count: 0.1 }),
            (3, FilterCriterion::AboveAverage(true)),
            (4, FilterCriterion::FillColor(Color::rgb(1, 2, 3))),
            (5, FilterCriterion::FontColor(Color::Theme(1, 0))),
        ],
        extra: vec![ForeignAttr { name: "uid".into(), ns: "http://schemas.example/rev".into(), value: "{1}".into() }],
    });
    if let Some(table) = d.tables.first_mut() {
        table.criteria = vec![(0, FilterCriterion::Values { values: vec!["Name".into()], blanks: false })];
        if let Some(column) = table.columns.first_mut() {
            column.totals = TotalsFn::Count;
        }
        if let Some(column) = table.columns.get_mut(1) {
            column.totals = TotalsFn::Custom;
            column.totals_label = Some("COUNTA(H2:H4)".into());
        }
    }
    if let Some(pivot) = d.pivots.first_mut() {
        pivot.rows = vec![PivotField { source_col: "Item".into(), collapsed_items: vec!["Figs".into()], ..PivotField::default() }];
        pivot.columns = vec![PivotField { source_col: "Share".into(), ..PivotField::default() }];
        pivot.values = vec![PivotValue {
            source_col: "Amount".into(),
            name: "Sum of Amount".into(),
            number_format: Some("0.0".into()),
            ..PivotValue::default()
        }];
        pivot.filters = vec![PivotFilter { source_col: "Item".into(), selected: Some(vec!["Apples".into()]) }];
    }
    if let Some(sparkline) = d.sparklines.first_mut() {
        sparkline.kind = SparklineKind::Column;
        sparkline.color = Color::rgb(0, 0, 200);
    }
    if let Some(image) = d.images.first_mut() {
        image.crop = [0.1, 0.0, 0.1, 0.0];
        image.blip_ext = Some("<a:extLst/>".into());
    }
    d.hyperlinks.insert(at("A4"), {
        let mut link = kition_sheet_model::Hyperlink::new("docs/report.xlsx".into(), Some("tip".into()));
        link.display = Some("Report".into());
        link.external = true;
        link
    });
    d.shapes.extend(shapes());
    d.outline_levels = Some((2, 1));
    d.grid_color = Some(0x808080);
    d.print.orientation = Orientation::Landscape;
    d.print.title_cols = Some((0, 1));
    d.print.col_breaks = vec![4];
    d.print.fit_to = Some((1, 2));
    d.kept = SheetKept { rels: vec![rel], xml: vec!["<x/>".into()], code_name: Some("Sheet1".into()), ..SheetKept::default() };
    d.diagrams = vec![Diagram {
        id: 41,
        anchor: anchor("Q2"),
        name: "Graphic".into(),
        parts: vec![DiagramPart {
            role: "data".into(),
            rel_type: "http://schemas.example/diagramData".into(),
            content_type: "application/vnd.ms-office.diagramData+xml".into(),
            ext: "xml".into(),
            data: b"<dgm:dataModel/>".to_vec().into(),
            awaited: None,
        }],
        ..Diagram::default()
    }];
    d.form_controls = vec![FormControl {
        vml: "<v:shape/>".into(),
        shape_type: "#_x0000_t201".into(),
        shape_id: 1025,
        kind: "Checkbox".into(),
        from: (at("B20"), 1.0, 2.0),
        to: (at("C21"), 3.0, 4.0),
        checked: true,
        text: "Done".into(),
        ..FormControl::default()
    }];
    wb
}

#[test]
fn a_workbook_with_every_feature_conforms_to_the_schema() {
    let blobs = SharedBlobs::default();
    let (kdm_state, _) = new_kdm_state(&every_feature(), &blobs);
    assert_conforms("every feature", &kdm_state);
}

#[test]
fn a_workbook_after_rows_are_inserted_and_deleted_conforms_to_the_schema() {
    let blobs = SharedBlobs::default();
    let mut session = first(&every_feature(), &blobs);
    edit(&mut session, &blobs, |wb| vec![insert_rows(wb, 0, 2, 3)]);
    edit(&mut session, &blobs, |wb| vec![delete_rows(wb, 0, 8, 1)]);
    assert_conforms("rows inserted and deleted", session.kdm_state());
}

/// A filter by date is stored as its period, or as the years, months and days ticked, and reads back.
#[test]
fn a_filter_by_date_conforms_to_the_schema() {
    use kition_sheet_model::{DatePeriod, DateSpan};
    let dates = ["2025", "2026-12", "2026-12-26T14:30"].map(|date| date.parse::<DateSpan>().unwrap()).to_vec();
    let criteria = vec![
        (0, FilterCriterion::TimePeriod(DatePeriod::LastQuarter)),
        (1, FilterCriterion::Dates { dates, values: vec!["none".into()], blanks: true }),
    ];
    let mut wb = every_feature();
    let filtered = wb.sheets.iter().position(|sheet| sheet.autofilter.is_some()).unwrap();
    let sheet = std::sync::Arc::make_mut(&mut wb.sheets[filtered]);
    sheet.autofilter = Some(AutoFilter { range: range("A1:F5"), criteria: criteria.clone(), extra: vec![] });
    sheet.tables[0].criteria = vec![(0, FilterCriterion::TimePeriod(DatePeriod::Quarter1))];
    let blobs = SharedBlobs::default();
    let (kdm_state, _) = new_kdm_state(&wb, &blobs);
    assert_conforms("a filter by date", &kdm_state);
    assert_eq!(
        serde_json::to_value(criteria.iter().map(|(_, criterion)| criterion).collect::<Vec<_>>()).unwrap(),
        serde_json::json!([
            { "kind": "timePeriod", "period": "lastQuarter" },
            { "kind": "dates", "dates": ["2025", "2026-12", "2026-12-26T14:30"], "values": ["none"], "blanks": true },
        ])
    );
    let opened = first(&wb, &blobs);
    assert_eq!(opened.model().workbook.sheets[filtered].autofilter.as_ref().unwrap().criteria, criteria);
}

/// Every `.xlsx` under `dir` and its subfolders.
fn workbooks(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            workbooks(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "xlsx") {
            out.push(path);
        }
    }
}

#[test]
fn every_committed_workbook_opens_as_content_that_conforms_to_the_schema() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files = Vec::new();
    for dir in ["conformance", "cases", "web/public/sample"] {
        workbooks(&root.join(dir), &mut files);
    }
    assert!(!files.is_empty(), "no committed workbooks under {}", root.display());
    for path in files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("workbook.xlsx").to_owned();
        let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut blobs = SharedBlobs::default();
        let kdm_state = SheetModel::import(&name, &bytes, &mut blobs, actor(1)).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_conforms(&path.display().to_string(), &kdm_state);
    }
}

/// The JSON block of `docs/format.md`'s "A minimal file" section.
fn minimal_file_on_the_format_page() -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/format.md");
    let page = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let section = page.split_once("## A minimal file").map_or("", |(_, rest)| rest);
    let block = section.split_once("```json\n").and_then(|(_, rest)| rest.split_once("\n```")).map(|(block, _)| block);
    let block = block.unwrap_or_else(|| panic!("docs/format.md: no ```json block under \"A minimal file\""));
    serde_json::from_str(block).unwrap_or_else(|error| panic!("docs/format.md: the minimal file is not JSON: {error}"))
}

/// Whether `id` is a minted document id (a UUID in lowercase hyphenated form).
fn is_minted(id: &str) -> bool {
    id.len() == 36
        && id
            .bytes()
            .enumerate()
            .all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_digit() || (b'a'..=b'f').contains(&b) })
}

/// The ids of `content`'s objects by type, for the types that have exactly one object.
fn ids_by_type(content: &serde_json::Value) -> std::collections::BTreeMap<String, Option<String>> {
    let mut out = std::collections::BTreeMap::new();
    for (id, object) in content.get("objects").and_then(serde_json::Value::as_object).into_iter().flatten() {
        let ty = object.get("$type").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        out.entry(ty).and_modify(|seen| *seen = None).or_insert_with(|| Some(id.clone()));
    }
    out
}

#[test]
fn the_minimal_file_on_the_format_page_is_what_the_kit_stores() {
    let mut wb = Workbook::new();
    common::put(&mut wb, 0, "A1", "42");
    let blobs = SharedBlobs::default();
    let (kdm_state, _) = new_kdm_state(&wb, &blobs);
    let file = kdm_model::ksheet::encode(&kdm_state).unwrap_or_else(|error| panic!("encode: {error}"));
    let content = kdm_model::ksheet::content(&file).unwrap_or_else(|error| panic!("content: {error}"));
    let stored: serde_json::Value = serde_json::from_slice(&content).unwrap_or_else(|error| panic!("content.json: {error}"));
    let page = minimal_file_on_the_format_page();
    // The kit mints new ids for every workbook: the page's stand for them, matched by type (each
    // type has one object here) and the document id by its member.
    let mut text = stored.to_string();
    let theirs = ids_by_type(&page);
    for (ty, ours) in ids_by_type(&stored) {
        if let (Some(ours), Some(Some(theirs))) = (ours, theirs.get(&ty))
            && ours != *theirs
        {
            text = text.replace(&ours, theirs);
        }
    }
    for (member, value) in stored.as_object().into_iter().flatten() {
        if let (Some(ours), Some(theirs)) = (value.as_str().filter(|v| is_minted(v)), page.get(member).and_then(serde_json::Value::as_str)) {
            text = text.replace(ours, theirs);
        }
    }
    let stored: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}"));
    let pretty = serde_json::to_string_pretty(&stored).unwrap_or_default();
    assert!(stored == page, "docs/format.md's minimal file is not what the kit stores; the kit stores:\n{pretty}");
    assert_conforms("the minimal file", &kdm_state);
}
