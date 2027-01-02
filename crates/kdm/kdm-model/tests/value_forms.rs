//! What a `.ksheet` stores follows the value rules (KitModel M28, M29): in the `content.json` of a
//! workbook using every feature, every member name is lower camel case, no word is one of the
//! model's old upper camel case spellings, nothing is `null`, and lengths are points, turns
//! degrees and ratios fractions.
//!
//! Nothing keeps an older form ([`OUT_OF_SCOPE`] is empty): a shape's member fields are the
//! shared drawing object's JSON (`kition_office_core::stored`), pinned member for member by
//! `a_shapes_members_are_the_shared_drawing_objects_json`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::{SharedBlobs, at, new_kdm_state, range, rich};
use kdm_model::ksheet;
use kition_sheet_model::{
    Anchor, CellStyleInfo, CfRule, CfValueKind, Color, CondFormat, Diagram, DiagramPart, Extensions, FileVersion, FilterCriterion, FormControl,
    KeptPart, KeptParts, KeptRel, Orientation, Palette, PivotField, PivotFilter, PivotSort, PivotValue, SheetKept, SparklineKind, Style,
    TableStyleDef, TableStyleElement, TableStyles, TotalsFn, ValidationKind, Workbook, WorkbookView,
};
use serde_json::Value;

/// What keeps an older form, named one by one: nothing.
const OUT_OF_SCOPE: Scope = Scope { fields: &[], workbook_props: &[] };

struct Scope {
    fields: &'static [(&'static str, &'static str)],
    workbook_props: &'static [&'static str],
}

/// The map fields whose keys are data (ids, hashes, cell keys), not member names.
const DATA_KEYED: &[&str] = &["styles", "cells", "hyperlinks", "shapes", "charts", "constraints", "cellStyleDefinitions", "cellStyleInfo", "custom"];

/// Members holding text a person or a file wrote (names, formulas, number formats), where any
/// word may appear.
const FREE_TEXT: &[&str] = &[
    "name",
    "numberFormat",
    "text",
    "insert",
    "input",
    "formula",
    "value",
    "secondValue",
    "label",
    "address",
    "comment",
    "title",
    "header",
    "footer",
    "paper",
    "style",
    "source",
    "sourceColumn",
    "target",
    "written",
    "tooltip",
    "display",
    "author",
    "body",
    "altText",
    "mime",
    "vml",
    "values",
    "customLists",
    "a",
    "b",
];

/// The model's words as they were written before the value rules (upper camel case).
const OLD_WORDS: &[&str] = &[
    // Cell style.
    "None",
    "Single",
    "Double",
    "SingleAccounting",
    "DoubleAccounting",
    "Baseline",
    "Superscript",
    "Subscript",
    "Solid",
    "Gray50",
    "Gray75",
    "Gray25",
    "Gray125",
    "Gray0625",
    "DarkHorizontal",
    "DarkVertical",
    "DarkDown",
    "DarkUp",
    "DarkGrid",
    "DarkTrellis",
    "LightHorizontal",
    "LightVertical",
    "LightDown",
    "LightUp",
    "LightGrid",
    "LightTrellis",
    "Thin",
    "Medium",
    "Thick",
    "Dashed",
    "Dotted",
    "Hair",
    "MediumDashed",
    "DashDot",
    "MediumDashDot",
    "DashDotDot",
    "MediumDashDotDot",
    "SlantDashDot",
    "General",
    "Left",
    "Center",
    "Right",
    "Fill",
    "Justify",
    "CenterAcross",
    "Distributed",
    "Top",
    "Bottom",
    // Tables, conditional formats, validation, filters.
    "Average",
    "Count",
    "CountNums",
    "Max",
    "Min",
    "Sum",
    "StdDev",
    "Var",
    "Custom",
    "Between",
    "NotBetween",
    "Equal",
    "NotEqual",
    "Greater",
    "Less",
    "GreaterOrEqual",
    "LessOrEqual",
    "Number",
    "Percent",
    "Percentile",
    "Formula",
    "CellIs",
    "Expression",
    "ContainsText",
    "NotContainsText",
    "BeginsWith",
    "EndsWith",
    "Blanks",
    "NoBlanks",
    "Errors",
    "NoErrors",
    "Duplicate",
    "Unique",
    "Top10",
    "AboveAverage",
    "TimePeriod",
    "ColorScale",
    "DataBar",
    "IconSet",
    "Any",
    "Whole",
    "Decimal",
    "List",
    "Date",
    "Time",
    "TextLength",
    "Stop",
    "Warning",
    "Information",
    "Values",
    "FillColor",
    "FontColor",
    // Drawing objects, sparklines, sheets, printing, pivots, calculation.
    "MoveAndSize",
    "MoveOnly",
    "Absolute",
    "Rectangle",
    "RoundedRectangle",
    "Ellipse",
    "Triangle",
    "Line",
    "Arrow",
    "TextBox",
    "Icon",
    "Ink",
    "Column",
    "WinLoss",
    "Visible",
    "Hidden",
    "VeryHidden",
    "Portrait",
    "Landscape",
    "Compact",
    "Outline",
    "Tabular",
    "Asc",
    "Desc",
    "Years",
    "Quarters",
    "Months",
    "Days",
    "Product",
    "CountNumbers",
    "StdDevP",
    "VarP",
    "Normal",
    "PercentOfGrandTotal",
    "PercentOfColumnTotal",
    "PercentOfRowTotal",
    "RunningTotal",
    "Rank",
    "Automatic",
    "AutomaticExceptTables",
    "Manual",
    "D1900",
    "D1904",
    // Colours.
    "Auto",
];

fn camel(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase()) && chars.all(|c| c.is_ascii_alphanumeric())
}

/// Checks `v`, the value of member `key`, at `path`; problems go to `out`.
fn walk(v: &Value, key: &str, path: &str, out: &mut Vec<String>) {
    match v {
        Value::Null => out.push(format!("{path}: null")),
        Value::String(s) if !FREE_TEXT.contains(&key) && OLD_WORDS.contains(&s.as_str()) => out.push(format!("{path}: the old word {s:?}")),
        Value::Array(items) => items.iter().enumerate().for_each(|(i, item)| walk(item, key, &format!("{path}[{i}]"), out)),
        Value::Object(map) => {
            let data = DATA_KEYED.contains(&key);
            for (k, item) in map {
                if !data && !camel(k) {
                    out.push(format!("{path}: member {k:?}"));
                }
                // An entry of a data-keyed map is a value like any other.
                walk(item, if data { "*" } else { k.as_str() }, &format!("{path}.{k}"), out);
            }
        }
        _ => {}
    }
}

/// The problems of a `content.json`.
fn problems(content: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in content.as_object().unwrap() {
        if !camel(k) {
            out.push(format!("header member {k:?}"));
        }
        if k != "objects" {
            walk(v, k, k, &mut out);
        }
    }
    for (id, object) in content["objects"].as_object().unwrap() {
        let ty = object["$type"].as_str().unwrap();
        for (field, value) in object.as_object().unwrap() {
            if field == "$type" || OUT_OF_SCOPE.fields.contains(&(ty, field.as_str())) {
                continue;
            }
            let path = format!("{ty} {id}.{field}");
            if !camel(field) {
                out.push(format!("{path}: field name"));
            }
            match (ty, field.as_str()) {
                ("Workbook", "props") => {
                    let mut props = value.clone();
                    for member in OUT_OF_SCOPE.workbook_props {
                        props.as_object_mut().unwrap().remove(*member);
                    }
                    walk(&props, field, &path, &mut out);
                }
                _ => walk(value, field, &path, &mut out),
            }
        }
    }
    out
}

/// `rich()` with every other kind of stored value: form controls, smart graphics, kept parts,
/// table styles, named-style info, the workbook window, filters and rules of every kind, a turned
/// and mirrored shape, print settings, protection and outline levels.
fn every_feature() -> Workbook {
    let mut wb = rich();
    wb.calc.mode = kition_sheet_model::CalcMode::AutomaticExceptTables;
    wb.props.custom.insert("Project".into(), kition_sheet_model::PropValue::Text("Phase 7".into()));
    wb.props.custom.insert("Reviewed".into(), kition_sheet_model::PropValue::Bool(true));
    wb.palette = Some(Palette { indexed: vec![0xFF0000], recent: vec![] });
    wb.cell_style_info.insert("Highlight".into(), CellStyleInfo { builtin: Some(3), custom_builtin: true, ..CellStyleInfo::default() });
    wb.view =
        Some(WorkbookView { x: Some(240), y: Some(-20), width: Some(28800), height: Some(15), tab_ratio: Some(600), ..WorkbookView::default() });
    wb.file_version = Some(FileVersion { app_name: "xl".into(), last_edited: "7".into(), ..FileVersion::default() });
    wb.table_styles = TableStyles {
        default_table: Some("Mine".into()),
        default_pivot: None,
        styles: vec![TableStyleDef {
            name: "Mine".into(),
            table: Some(true),
            pivot: None,
            uid: Some("{00000000-0000-0000-0000-000000000001}".into()),
            elements: vec![TableStyleElement { kind: "wholeTable".into(), size: Some(2), style: Style::default() }],
        }],
    };
    wb.extensions = Extensions { workbook: vec!["<ext uri=\"urn:x\"/>".into()], styles: vec![] };
    wb.kept = KeptParts {
        parts: vec![KeptPart {
            name: "xl/vbaProject.bin".into(),
            content_type: "application/vnd.ms-office.vbaProject".into(),
            data: vec![1, 2, 3].into(),
            awaited: None,
            rels: vec![],
        }],
        package: vec![],
        workbook: vec![KeptRel { id: "rId9".into(), ty: "http://example.com/vbaProject".into(), target: "vbaProject.bin".into(), external: false }],
        workbook_xml: vec![],
        code_name: Some("ThisWorkbook".into()),
    };
    let d = wb.sheet_mut(0).unwrap();
    d.form_controls = vec![FormControl {
        vml: "<v:shape/>".into(),
        shape_type: "<v:shapetype/>".into(),
        control: None,
        props: Some("<formControlPr/>".into()),
        shape_id: 1025,
        kind: "Checkbox".into(),
        from: (at("B20"), 3.0, 6.0),
        to: (at("C21"), 0.0, 12.0),
        checked: true,
        text: "Check 1".into(),
    }];
    d.diagrams = vec![Diagram {
        id: 20,
        anchor: Anchor { cell: at("P2"), dx: 0.0, dy: 0.0, width: 40.0, height: 40.0, mode: Default::default(), one_cell: false },
        name: "Diagram 1".into(),
        parts: vec![DiagramPart {
            role: "data".into(),
            rel_type: "http://example.com/diagramData".into(),
            content_type: "application/vnd.ms-office.drawingml.diagramData+xml".into(),
            ext: "xml".into(),
            data: b"<dgm:dataModel/>".to_vec().into(),
            awaited: None,
        }],
        drawing_parts: vec![],
    }];
    d.kept = SheetKept { code_name: Some("Sheet1".into()), ..SheetKept::default() };
    d.outline_levels = Some((2, 1));
    d.grid_color = Some(0x00FF00);
    d.print.orientation = Orientation::Landscape;
    d.print.margins = [0.5, 0.5, 1.0, 1.0, 0.25, 0.25];
    d.print.scale = 85;
    d.print.fit_to = Some((1, 0));
    d.print.title_cols = Some((0, 1));
    if let Some(table) = d.tables.first_mut() {
        table.columns[1].totals = TotalsFn::Sum;
        table.criteria = vec![(0, FilterCriterion::Custom { a: (">=".into(), "5".into()), b: None, and: true })];
    }
    if let Some(filter) = d.autofilter.as_mut() {
        filter.criteria = vec![
            (0, FilterCriterion::Values { values: vec!["Apples".into()], blanks: false }),
            (1, FilterCriterion::Top10 { bottom: false, percent: true, count: 0.1 }),
            (2, FilterCriterion::FillColor(Color::Rgb(0xFFFF00))),
        ];
    }
    d.cond_formats.push(CondFormat {
        ranges: vec![range("D2:D5")],
        rule: CfRule::ColorScale {
            stops: vec![(CfValueKind::Min, Color::Rgb(1)), (CfValueKind::Percentile(50.0), Color::Auto), (CfValueKind::Max, Color::Rgb(2))],
        },
        priority: 4,
        stop_if_true: false,
        in_file: Default::default(),
    });
    d.cond_formats.push(CondFormat {
        ranges: vec![range("E2:E5")],
        rule: CfRule::IconSet {
            set: "3Arrows".into(),
            thresholds: vec![CfValueKind::Percent(0.0), CfValueKind::Percent(33.0)],
            reverse: false,
            show_value: true,
        },
        priority: 5,
        stop_if_true: false,
        in_file: Default::default(),
    });
    if let Some(v) = d.validations.first_mut() {
        v.kind = ValidationKind::Decimal;
        v.f1 = "1".into();
        v.f2 = Some("9".into());
    }
    if let Some(sp) = d.sparklines.first_mut() {
        sp.kind = SparklineKind::WinLoss;
    }
    if let Some(p) = d.pivots.first_mut() {
        p.rows = vec![PivotField { source_col: "Item".into(), sort: PivotSort::Desc, ..PivotField::default() }];
        p.values = vec![PivotValue { source_col: "Amount".into(), name: "Sum of Amount".into(), ..PivotValue::default() }];
        p.filters = vec![PivotFilter { source_col: "Share".into(), selected: None }];
    }
    if let Some(shape) = d.shapes.first_mut() {
        shape.rotation = 90.0;
        shape.flip_h = true;
        shape.groups = vec![30];
    }
    wb
}

fn content_of(wb: &Workbook) -> Value {
    let blobs = SharedBlobs::default();
    let (kdm_state, _) = new_kdm_state(wb, &blobs);
    let bytes = ksheet::encode(&kdm_state).unwrap();
    let container = kition_sheet_ksheet::read(&bytes).unwrap();
    serde_json::from_slice(&container.content).unwrap()
}

/// The objects of type `ty`.
fn objects<'a>(content: &'a Value, ty: &str) -> Vec<&'a Value> {
    content["objects"].as_object().unwrap().values().filter(|o| o["$type"] == ty).collect()
}

#[test]
fn a_ksheet_holds_camel_case_names_and_words_no_null_and_points() {
    let content = content_of(&every_feature());
    let found = problems(&content);
    assert!(found.is_empty(), "content.json departs from the value rules:\n{}", found.join("\n"));

    // Every kind of object is there (the scan above saw them all).
    let kinds: BTreeMap<&str, usize> = content["objects"].as_object().unwrap().values().fold(BTreeMap::new(), |mut m, o| {
        *m.entry(o["$type"].as_str().unwrap()).or_default() += 1;
        m
    });
    for ty in [
        "Workbook",
        "Sheet",
        "Row",
        "Column",
        "Cell",
        "Name",
        "Merge",
        "ConditionalFormat",
        "Validation",
        "Table",
        "TableColumn",
        "Sparkline",
        "Pivot",
    ] {
        assert!(kinds.contains_key(ty), "no {ty} in {kinds:?}");
    }
    for ty in ["Shape", "Chart", "Image", "CommentThread", "Comment", "Style", "Group"] {
        assert!(kinds.contains_key(ty), "no {ty} in {kinds:?}");
    }

    // Units: a shape's anchor in points and its turn in degrees, sizes and margins in points,
    // the print scale and the window's tab share as fractions, the window in points.
    let shape = objects(&content, "Shape")[0];
    assert_eq!(shape["frame"]["rotation"].as_f64(), Some(90.0), "{}", shape["frame"]);
    assert_eq!(shape["frame"]["flipH"], Value::Bool(true));
    assert_eq!(shape["frame"]["width"].as_f64(), Some(60.0), "80 px is 60 pt");
    assert_eq!(shape["frame"]["height"].as_f64(), Some(30.0), "40 px is 30 pt");
    assert_eq!(shape["frame"]["mode"], "moveAndSize");
    assert_eq!(shape["kind"], "textBox");
    let image = objects(&content, "Image")[0];
    assert_eq!(image["frame"]["from"]["dx"].as_f64(), Some(0.75), "1 px is 0.75 pt");
    let sheet = objects(&content, "Sheet").into_iter().find(|s| s["hyperlinks"].as_object().is_some_and(|links| !links.is_empty())).unwrap();
    let props = &sheet["props"];
    assert_eq!(props["defaultColumnWidth"].as_f64(), Some(51.75), "a new sheet's column is 51.75 pt");
    assert_eq!(props["defaultRowHeight"].as_f64(), Some(14.25), "a new sheet's row is 14.25 pt");
    assert_eq!(props["print"]["margins"], serde_json::json!({"left": 36, "top": 72, "right": 36, "bottom": 72}));
    assert_eq!((props["print"]["headerDistance"].as_f64(), props["print"]["footerDistance"].as_f64()), (Some(18.0), Some(18.0)));
    assert_eq!(props["print"]["scale"].as_f64(), Some(0.85));
    assert_eq!(props["print"]["orientation"], "landscape");
    assert!(props["print"]["titleColumns"].is_object() && props["print"].get("titleRows").is_some() && props["print"].get("printArea").is_some());
    assert!(props["protection"]["passwordHash"].is_string(), "the hash is a string: it does not fit a JSON number");
    let far = &props["farRows"][0];
    assert_eq!(far["index"], 500_000);
    assert_eq!(far["info"]["height"].as_f64(), Some(7.125), "9.5 px is 7.125 pt");
    let control = &props["formControls"][0];
    assert_eq!(control["kind"], "checkbox");
    assert_eq!((control["from"]["dx"].as_f64(), control["from"]["dy"].as_f64()), (Some(2.25), Some(4.5)));
    assert!(props["diagrams"][0]["parts"][0]["asset"].as_str().is_some_and(|a| a.starts_with("kition-asset:")), "{}", props["diagrams"]);
    let row = objects(&content, "Row").into_iter().find(|r| r["info"]["sizeSet"] == Value::Bool(true)).unwrap();
    assert_eq!(row["info"]["height"].as_f64(), Some(21.0), "28 px is 21 pt");
    let workbook = objects(&content, "Workbook")[0];
    let view = &workbook["props"]["view"];
    assert_eq!(
        (view["x"].as_f64(), view["y"].as_f64(), view["width"].as_f64(), view["height"].as_f64()),
        (Some(12.0), Some(-1.0), Some(1440.0), Some(0.75))
    );
    assert_eq!(view["tabsWidth"].as_f64(), Some(0.6));
    assert_eq!(workbook["props"]["dateSystem"], "1900");
    assert_eq!(workbook["properties"], serde_json::json!({ "title": "Rich", "custom": { "Project": "Phase 7", "Reviewed": true } }));
    assert_eq!(workbook["props"]["calc"]["mode"], "automaticExceptTables");
    assert_eq!(workbook["cellStyles"][0]["name"], "Highlight");
    assert!(workbook["props"]["kept"]["parts"][0]["asset"].is_string());

    // Rules and filters name their kind.
    let rules: Vec<&Value> = objects(&content, "ConditionalFormat").into_iter().map(|c| &c["rule"]).collect();
    for kind in ["cellValue", "expression", "dataBar", "colorScale", "iconSet"] {
        assert!(rules.iter().any(|r| r["kind"] == kind), "no {kind} rule in {rules:?}");
    }
    let validation = objects(&content, "Validation")[0];
    assert_eq!((&validation["rule"]["kind"], &validation["rule"]["secondValue"]), (&Value::from("decimal"), &Value::from("9")));
    let filter = &sheet["autoFilter"]["criteria"];
    assert_eq!(filter[1]["criterion"]["kind"], "top");
    assert_eq!(filter[2]["criterion"]["kind"], "fillColor");
}

/// A cell's link is stored as the shared hyperlink (`office.Hyperlink`): a place in the workbook
/// is its sheet's part id and its cells, a web address a `url`; and reads back as the link.
#[test]
fn a_cells_link_is_stored_as_the_shared_hyperlink() {
    use kition_sheet_model::{Hyperlink, Sheet};
    let mut wb = Workbook::default();
    wb.sheets.push(std::sync::Arc::new(Sheet::new("Data")));
    wb.sheets.push(std::sync::Arc::new(Sheet::new("Other Sheet")));
    wb.number_sheets();
    let index = |wb: &Workbook, name: &str| wb.sheets.iter().position(|sheet| sheet.name == name).unwrap();
    let other = wb.sheets[index(&wb, "Other Sheet")].sheet_id;
    let at_data = index(&wb, "Data");
    let data = std::sync::Arc::make_mut(&mut wb.sheets[at_data]);
    data.hyperlinks.insert(at("A1"), Hyperlink::new("'Other Sheet'!B4:C5".into(), Some("Totals".into())));
    data.hyperlinks.insert(at("A2"), Hyperlink::new("https://example.com".into(), None));
    let blobs = SharedBlobs::default();
    let (stored_kdm_state, _) = new_kdm_state(&wb, &blobs);
    let links: Vec<Value> = stored_kdm_state
        .objects_of_type("Sheet")
        .iter()
        .flat_map(|sheet| stored_kdm_state.map_entries(sheet, "hyperlinks").unwrap())
        .map(|(_, value)| value)
        .collect();
    let place = links.iter().find(|l| l["link"]["kind"] == "place").unwrap_or_else(|| panic!("{links:?}"));
    assert_eq!(place["link"]["sheet"], format!("sheet:{other}"));
    assert_eq!(place["link"]["tooltip"], "Totals");
    assert!(place["link"]["range"].is_string(), "{place}");
    assert!(place["link"].get("target").is_none(), "{place}");
    let url = links.iter().find(|l| l["link"]["kind"] == "url").unwrap_or_else(|| panic!("{links:?}"));
    assert_eq!(url["link"], serde_json::json!({ "kind": "url", "url": "https://example.com" }));
    let blobs = SharedBlobs::default();
    let (kdm_state, _) = new_kdm_state(&wb, &blobs);
    let (read, _) = kdm_model::read_document(&kdm_state, &blobs).unwrap();
    let links = &read.sheets[at_data].hyperlinks;
    assert_eq!(links.get(&at("A1")).map(|h| h.target.as_str()), Some("'Other Sheet'!B4:C5"));
    assert_eq!(links.get(&at("A2")).map(|h| (h.target.as_str(), h.external)), Some(("https://example.com", false)));
}

/// A shape's member fields in `content.json` (all but its sheet, place, frame, text and key), by
/// its id.
fn members_of(content: &Value, id: u64) -> Value {
    let shape = objects(content, "Shape").into_iter().find(|s| s["id"] == id).unwrap_or_else(|| panic!("no shape {id}"));
    let mut members = shape.clone();
    if let Some(m) = members.as_object_mut() {
        for field in ["$type", "sheet", "z", "frame", "text", "key"] {
            m.remove(field);
        }
    }
    members
}

#[test]
fn a_shapes_members_are_the_shared_drawing_objects_json() {
    use kition_sheet_model::stored::{
        Color as Paint, ColorMod, CustomPath, Dash, DashPreset, Effects, Fill, Geom, Gradient, GradientStop, Line, LineEnd, LineEndKind, LineEndSize,
        RectAlign, Rgb, SchemeSlot, Shadow,
    };
    use kition_sheet_model::{InkStroke, InkTool, Shape, ShapeKind};
    let red = Paint::rgb(Rgb(0xC0, 0, 0));
    let mut wb = Workbook::new();
    wb.sheet_mut(0).unwrap().shapes = vec![
        // A gradient fill, a dashed pen with arrowheads, a shadow.
        Shape {
            id: 41,
            fill: Fill::Gradient(Gradient::linear(
                vec![
                    GradientStop { pos: 0.0, color: Paint::rgb(Rgb(0x44, 0x72, 0xC4)) },
                    GradientStop { pos: 1.0, color: Paint::theme(SchemeSlot::Accent1).with(ColorMod::LumMod(75_000)).with_alpha(0.5) },
                ],
                90.0,
            )),
            stroke: Line {
                width: Some(2.25),
                dash: Some(Dash::Preset(DashPreset::Dash)),
                head: Some(LineEnd { kind: LineEndKind::Oval, ..LineEnd::default() }),
                tail: Some(LineEnd { kind: LineEndKind::Triangle, width: LineEndSize::Large, length: LineEndSize::Small }),
                ..Line::solid(red.clone(), 2.25)
            },
            effects: Effects {
                shadow: Some(Shadow {
                    blur: 4.0,
                    distance: 3.0,
                    angle: 45.0,
                    align: Some(RectAlign::Center),
                    rotate_with_shape: false,
                    ..Shadow::new(Paint::rgb(Rgb(0, 0, 0)).with_alpha(0.4))
                }),
                ..Effects::default()
            },
            ..Shape::default()
        },
        // A preset with an adjust value.
        Shape {
            id: 42,
            geometry: Geom::Preset { preset: "roundRect".into(), adjust: [("adj".to_string(), 16667.0)].into() },
            fill: Fill::Solid(Paint::theme(SchemeSlot::Accent2)),
            ..Shape::default()
        },
        // Custom paths, without a pen.
        Shape {
            id: 43,
            geometry: Geom::Custom {
                paths: vec![
                    CustomPath { width: 200.0, height: 100.0, d: "M 0 100 L 100 0 L 200 100 Z".into(), filled: true, stroked: true, shade: None },
                    CustomPath { width: 200.0, height: 100.0, d: "M 0 0 L 200 100".into(), filled: false, stroked: true, shade: None },
                ],
                source: None,
            },
            stroke: Line::none(),
            ..Shape::default()
        },
        // An ink stroke: its points in points from the shape's corner.
        Shape {
            id: 44,
            kind: ShapeKind::Ink,
            ink: vec![InkStroke {
                tool: InkTool::Pen,
                color: Some(serde_json::from_value(serde_json::json!({ "rgb": "#C00000" })).unwrap()),
                width: 1.5,
                points: vec![[0.0, 0.0, 0.5], [7.5, 3.75, 0.5]],
            }],
            ..Shape::default()
        },
    ];
    // A whole number is written as an integer in `content.json` (KDM content encoding).
    let content = content_of(&wb);
    assert!(problems(&content).is_empty(), "{:?}", problems(&content));
    assert_eq!(
        members_of(&content, 41),
        serde_json::json!({
            "id": 41,
            "kind": "shape",
            "fill": { "gradient": {
                "stops": [
                    { "position": 0, "color": { "rgb": "#4472C4" } },
                    { "position": 1, "color": { "theme": "accent1", "alpha": 0.5, "mods": [{"kind": "luminanceMultiply", "amount": 0.75}] } }
                ],
                "angle": 90
            } },
            "stroke": {
                "color": { "rgb": "#C00000" },
                "width": 2.25,
                "dash": "dash",
                "head": { "kind": "oval" },
                "tail": { "kind": "triangle", "width": "large", "length": "small" }
            },
            "effects": { "shadow": {
                "color": { "rgb": "#000000", "alpha": 0.4 },
                "blur": 4,
                "distance": 3,
                "angle": 45,
                "align": "center",
                "rotateWithShape": false
            } }
        })
    );
    assert_eq!(
        members_of(&content, 42),
        serde_json::json!({ "id": 42, "kind": "shape", "geometry": { "preset": "roundRect", "adjust": { "adj": 16667 } }, "fill": { "color": { "theme": "accent2" } } })
    );
    assert_eq!(
        members_of(&content, 43),
        serde_json::json!({
            "id": 43,
            "kind": "shape",
            "geometry": { "paths": [
                { "width": 200, "height": 100, "d": "M 0 100 L 100 0 L 200 100 Z", "filled": true, "stroked": true },
                { "width": 200, "height": 100, "d": "M 0 0 L 200 100", "filled": false, "stroked": true }
            ] },
            "stroke": { "none": true }
        })
    );
    assert_eq!(
        members_of(&content, 44),
        serde_json::json!({
            "id": 44,
            "kind": "ink",
            "ink": [{ "tool": "pen", "color": { "rgb": "#C00000" }, "width": 1.5, "points": [[0, 0, 0.5], [7.5, 3.75, 0.5]] }]
        })
    );
    // And they read back as they were.
    let blobs = SharedBlobs::default();
    let session = common::first(&wb, &blobs);
    assert_eq!(session.model().workbook.sheet(0).unwrap().shapes, wb.sheet(0).unwrap().shapes);
}

/// A shape's text in `content.json`: its characters in the `text` field (paragraphs separated by
/// `\n`), each run property a mark under the shared name and value (`RunProps::to_marks`); the
/// frame (`TextBody::frame`) and the paragraphs' properties (`Paragraph::without_runs`) as
/// fields, and the file's text body as `textKept`. Plain text is a plain string and no entry.
#[test]
fn a_shapes_text_is_marked_characters_a_frame_and_paragraphs() {
    use kition_sheet_model::stored::{Align, Color as Paint, Fill, ParaProps, Paragraph, Rgb, Run, RunProps, TextBody, VerticalAlign};
    use kition_sheet_model::{Shape, ShapeKind};
    let kept = "<xdr:txBody><a:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"ctr\"/><a:lstStyle/><a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr lang=\"en-US\"/><a:t>Q3 </a:t></a:r><a:r><a:rPr lang=\"en-US\" sz=\"1800\" b=\"1\"><a:solidFill><a:srgbClr val=\"C00000\"/></a:solidFill></a:rPr><a:t>up</a:t></a:r></a:p><a:p><a:r><a:rPr lang=\"en-US\"/><a:t>next</a:t></a:r><a:endParaRPr lang=\"en-US\" sz=\"800\"/></a:p></xdr:txBody>";
    let mut wb = Workbook::new();
    wb.sheet_mut(0).unwrap().shapes = vec![
        Shape {
            id: 45,
            kind: ShapeKind::TextBox,
            text: TextBody {
                paragraphs: vec![
                    Paragraph {
                        props: ParaProps { align: Some(Align::Center), ..ParaProps::default() },
                        runs: vec![
                            Run::new("Q3 "),
                            Run::with(
                                "up",
                                RunProps {
                                    font_size: Some(18.0),
                                    bold: Some(true),
                                    fill: Some(Fill::Solid(Paint::rgb(Rgb(0xC0, 0, 0)))),
                                    ..RunProps::default()
                                },
                            ),
                        ],
                        ..Paragraph::default()
                    },
                    Paragraph {
                        runs: vec![Run::new("next")],
                        end_props: RunProps { font_size: Some(8.0), ..RunProps::default() },
                        ..Paragraph::default()
                    },
                ],
                vertical_align: Some(VerticalAlign::Center),
                insets: [Some(0.0); 4],
                wrap: Some(false),
                ..TextBody::default()
            },
            text_kept: Some(kept.into()),
            ..Shape::default()
        },
        Shape { id: 46, text: TextBody::plain("Hello\nworld"), ..Shape::default() },
        Shape { id: 47, kind: ShapeKind::TextBox, text: TextBody::plain(""), ..Shape::default() },
    ];
    let content = content_of(&wb);
    assert!(problems(&content).is_empty(), "{:?}", problems(&content));
    let shape = |id: u64| objects(&content, "Shape").into_iter().find(|s| s["id"] == id).unwrap().clone();
    let formatted = shape(45);
    assert_eq!(
        formatted["text"],
        serde_json::json!([
            { "insert": "Q3 " },
            { "attributes": { "bold": true, "color": { "rgb": "#C00000" }, "fontSize": 18 }, "insert": "up" },
            { "insert": "\nnext" }
        ])
    );
    assert_eq!(
        members_of(&content, 45),
        serde_json::json!({
            "id": 45,
            "kind": "textBox",
            "textFrame": { "verticalAlign": "center", "insets": { "left": 0, "top": 0, "right": 0, "bottom": 0 }, "wrap": false },
            "paragraphs": [{ "align": "center" }, { "endMarks": { "fontSize": 8 } }],
            "textKept": kept
        })
    );
    let plain = shape(46);
    assert_eq!((&plain["text"], &members_of(&content, 46)), (&serde_json::json!("Hello\nworld"), &serde_json::json!({ "id": 46, "kind": "shape" })));
    // One empty paragraph: no characters, so the paragraphs entry says there is one.
    let empty = shape(47);
    assert_eq!((empty.get("text"), &members_of(&content, 47)), (None, &serde_json::json!({ "id": 47, "kind": "textBox", "paragraphs": [{}] })));
    // And they read back as they were.
    let blobs = SharedBlobs::default();
    let session = common::first(&wb, &blobs);
    assert_eq!(session.model().workbook.sheet(0).unwrap().shapes, wb.sheet(0).unwrap().shapes);
}

/// A chart's `parts` in `content.json`: one entry per member of the shared chart
/// (`kition_office_core::stored::Chart`) and its id, its data as references (`{"ref": …}`) whose
/// formulas are in the KDM state's id form (the sheet's and its rows' and columns' object ids, so a
/// row inserted above the data moves them), and its anchor in its `frame`.
#[test]
fn a_charts_parts_are_the_shared_chart_with_references() {
    use kition_sheet_model::{Chart, ChartKind, LegendPos, stored};
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    sheet.name = "Data".into();
    sheet.charts = vec![Chart {
        id: 9,
        anchor: Anchor { cell: at("E2"), dx: 0.0, dy: 0.0, width: 400.0, height: 240.0, mode: Default::default(), one_cell: false },
        chart: stored::Chart {
            kind: ChartKind::Line,
            title: Some("Revenue".into()),
            series: vec![stored::Series {
                name: stored::SeriesName::Ref(stored::CellRef::new("Data!$B$1")),
                values: stored::NumberData::Ref(stored::CellRef::new("Data!$B$2:$B$5")),
                categories: Some(stored::CellRef::new("Data!$A$2:$A$5")),
                fill: Some(stored::Fill::Solid(stored::Color::rgb(stored::Rgb(0xC0, 0, 0)))),
                stroke: stored::Line { width: Some(1.5), ..stored::Line::default() },
                marker: Some("circle".into()),
                smooth: true,
                trendline: Some(stored::Trendline { kind: "linear".into(), forward: Some(1.0), ..stored::Trendline::default() }),
                ..stored::Series::default()
            }],
            legend: Some(LegendPos::Right),
            axes: vec![
                stored::Axis { id: 1, kind: stored::AxisKind::Category, position: stored::AxisPos::Bottom, cross_axis: 2, ..Default::default() },
                stored::Axis {
                    id: 2,
                    kind: stored::AxisKind::Value,
                    position: stored::AxisPos::Left,
                    cross_axis: 1,
                    major_gridlines: Some(stored::Line::default()),
                    ..Default::default()
                },
            ],
            style: Some(2),
            source: Some(stored::CellRef::new("Data!$A$1:$B$5")),
            ..stored::Chart::default()
        },
    }];
    let content = content_of(&wb);
    assert!(problems(&content).is_empty(), "{:?}", problems(&content));
    // The reference tokens: `⟦@<sheet>|c|$<row>,$<col>⟧` for a cell, `⟦@<sheet>|r|…;…⟧` for a range.
    let data = objects(&content, "Sheet").into_iter().find(|s| s["name"] == "Data").unwrap();
    let sheet_id = content["objects"].as_object().unwrap().iter().find(|(_, o)| *o == data).map(|(id, _)| id.clone()).unwrap();
    let row = |i: usize| data["rows"][i].as_str().unwrap().to_owned();
    let col = |i: usize| data["columns"][i].as_str().unwrap().to_owned();
    let cell = |r: usize, c: usize| format!("\u{27E6}@{sheet_id}|c|${},${}\u{27E7}", row(r), col(c));
    let range = |(r0, c0): (usize, usize), (r1, c1): (usize, usize)| {
        format!("\u{27E6}@{sheet_id}|r|${},${};${},${}\u{27E7}", row(r0), col(c0), row(r1), col(c1))
    };
    let chart = objects(&content, "Chart")[0];
    assert_eq!(
        chart["parts"],
        serde_json::json!({
            "id": 9,
            "kind": "line",
            "title": "Revenue",
            "categories": [],
            "series": [{
                "name": { "ref": cell(0, 1) },
                "values": { "ref": range((1, 1), (4, 1)) },
                "categories": { "ref": range((1, 0), (4, 0)) },
                "color": { "rgb": "#C00000" },
                "lineWidth": 1.5,
                "marker": "circle",
                "smooth": true,
                "trendline": { "kind": "linear", "forward": 1 }
            }],
            "legend": "right",
            "axes": [
                { "id": 1, "kind": "category", "position": "bottom", "crossAxis": 2 },
                { "id": 2, "kind": "value", "position": "left", "majorGridlines": {}, "crossAxis": 1 }
            ],
            "style": 2,
            "source": { "ref": range((0, 0), (4, 1)) }
        })
    );
    assert_eq!(chart["frame"]["width"].as_f64(), Some(300.0), "400 px is 300 pt");
    // And it reads back as it was.
    let blobs = SharedBlobs::default();
    let session = common::first(&wb, &blobs);
    assert_eq!(session.model().workbook.sheet(0).unwrap().charts, wb.sheet(0).unwrap().charts);
}

#[test]
fn the_scan_finds_what_breaks_the_rules() {
    let bad = serde_json::json!({ "kdm": 1, "objects": { "a": { "$type": "Sheet", "props": {
        "print_area": "A1", "orientation": "Landscape", "freeze": null, "tabColor": { "Rgb": 1 }
    } } } });
    let found = problems(&bad);
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(found.iter().any(|p| p.contains("\"Rgb\"")), "a colour in its old form: {found:?}");
    assert!(
        found.iter().any(|p| p.contains("print_area")) && found.iter().any(|p| p.contains("Landscape")) && found.iter().any(|p| p.contains("null"))
    );
}
