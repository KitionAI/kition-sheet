//! Checkbox cells (cell controls): written as cell formats whose complement
//! names a Checkbox feature property bag, read back from the format's layout (bags in any order), and
//! not made up from other files (a complement without the bags, a form control's checkbox).

use std::io::Read;

use kition_sheet_core::{CellRef, Value};
use kition_sheet_model::*;

use super::minimal;
use crate::{read_xlsx, write_xlsx};

fn at(a: &str) -> CellRef {
    CellRef::parse(a).unwrap()
}

fn part(bytes: &[u8], name: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut file = zip.by_name(name).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    Some(text)
}

fn checkbox(wb: &Workbook, cell: &str) -> bool {
    let sheet = wb.sheet(0).unwrap();
    wb.styles.get(sheet.style_id(at(cell))).checkbox
}

#[test]
fn checkboxes_round_trip_as_xlsx_cell_controls() {
    let mut wb = Workbook::new();
    let boxed = wb.styles.derive(StyleId::DEFAULT, |s| {
        s.checkbox = true;
        s.align.h = HAlign::Center;
    });
    let red = wb.styles.derive(boxed, |s| s.font.color = Color::Rgb(0xFF0000));
    let sheet = wb.sheet_mut(0).unwrap();
    sheet.set_cell(at("A1"), Cell { value: Value::Bool(true), formula: None, style: boxed, rich: None });
    sheet.set_cell(at("A2"), Cell { value: Value::Bool(false), formula: None, style: boxed, rich: None });
    sheet.set_cell(at("A3"), Cell { value: Value::Bool(true), formula: None, style: red, rich: None });
    sheet.set_cell(at("B1"), Cell::value(Value::Bool(true)));
    let bytes = write_xlsx(&wb).unwrap();

    let bags = part(&bytes, "xl/featurePropertyBag/featurePropertyBag.xml").expect("the feature property bags are written");
    assert!(bags.contains(r#"<bag type="Checkbox"/>"#), "{bags}");
    let styles = part(&bytes, "xl/styles.xml").unwrap();
    assert!(styles.contains("<xfpb:xfComplement i=\"0\"/>"), "{styles}");
    let rels = part(&bytes, "xl/_rels/workbook.xml.rels").unwrap();
    assert!(rels.contains("relationships/FeaturePropertyBag") && rels.contains("featurePropertyBag/featurePropertyBag.xml"), "{rels}");
    let types = part(&bytes, "[Content_Types].xml").unwrap();
    assert!(types.contains("application/vnd.ms-excel.featurepropertybag+xml"), "{types}");
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml").unwrap();
    assert!(sheet.contains(r#"<c r="A1" s="#) && sheet.contains(r#"t="b"><v>1</v>"#), "{sheet}");

    let (back, _) = read_xlsx(&bytes).unwrap();
    for cell in ["A1", "A2", "A3"] {
        assert!(checkbox(&back, cell), "{cell} is a checkbox again");
    }
    assert!(!checkbox(&back, "B1"), "a plain TRUE is not");
    let s = back.sheet(0).unwrap();
    assert_eq!((s.value(at("A1")), s.value(at("A2"))), (Value::Bool(true), Value::Bool(false)));
    assert_eq!(back.styles.get(s.style_id(at("A3"))).font.color, Color::Rgb(0xFF0000), "the rest of the format stays");

    // A workbook without checkboxes writes no bags.
    let plain = write_xlsx(&Workbook::new()).unwrap();
    assert!(part(&plain, "xl/featurePropertyBag/featurePropertyBag.xml").is_none());
}

const STYLES: &str = r#"<?xml version="1.0"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:xfpb="http://schemas.microsoft.com/office/spreadsheetml/2022/featurepropertybag"><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/><xf numFmtId="0" fontId="0" fillId="0" borderId="0"><extLst><ext uri="{C7286773-470A-42A8-94C5-96B5CB345126}"><xfpb:xfComplement i="1"/></ext></extLst></xf><xf numFmtId="0" fontId="0" fillId="0" borderId="0"><extLst><ext uri="{C7286773-470A-42A8-94C5-96B5CB345126}"><xfpb:xfComplement i="0"/></ext></extLst></xf></cellXfs></styleSheet>"#;
const STYLES_REL: &str =
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#;
const FPB_REL: &str = r#"<Relationship Id="rId3" Type="http://schemas.microsoft.com/office/2022/11/relationships/FeaturePropertyBag" Target="featurePropertyBag/featurePropertyBag.xml"/>"#;
const CELLS: &str = r#"<sheetData><row r="1"><c r="A1" s="1" t="b"><v>1</v></c><c r="B1" s="2" t="b"><v>0</v></c></row></sheetData>"#;

#[test]
fn reads_feature_property_bags_in_any_order_and_only_checkboxes() {
    // The list maps complement 0 to a bag that leads nowhere near a checkbox, complement 1 to one
    // leading to the Checkbox bag (written last here).
    let bags = r#"<?xml version="1.0"?><FeaturePropertyBags xmlns="http://schemas.microsoft.com/office/spreadsheetml/2022/featurepropertybag"><bag type="XFComplements" extRef="XFComplementsMapperExtRef"><a k="MappedFeaturePropertyBags"><bagId>4</bagId><bagId>1</bagId></a></bag><bag type="XFComplement"><bagId k="XFControls">2</bagId></bag><bag type="XFControls"><bagId k="CellControl">3</bagId></bag><bag type="Checkbox"/><bag type="SomethingElse"/></FeaturePropertyBags>"#;
    let file =
        minimal(CELLS, &[("xl/styles.xml", STYLES), ("xl/featurePropertyBag/featurePropertyBag.xml", bags)], &format!("{STYLES_REL}{FPB_REL}"), "");
    let (wb, _) = read_xlsx(&file).unwrap();
    assert!(checkbox(&wb, "A1"), "complement 1 leads to the Checkbox bag");
    assert!(!checkbox(&wb, "B1"), "complement 0 does not");

    // A complement without the bags part is not a checkbox.
    let file = minimal(CELLS, &[("xl/styles.xml", STYLES)], STYLES_REL, "");
    let (wb, _) = read_xlsx(&file).unwrap();
    assert!(!checkbox(&wb, "A1") && !checkbox(&wb, "B1"));
    assert_eq!(wb.sheet(0).unwrap().value(at("A1")), Value::Bool(true));
}

/// INSC-C329: a form control's checkbox over A1 (a drawing, not the cell) is left behind; A1 keeps
/// its value and shows no checkbox.
#[test]
fn a_form_controls_checkbox_is_not_a_cell_checkbox() {
    let body = r#"<sheetData><row r="1"><c r="A1" t="b"><v>1</v></c></row></sheetData><legacyDrawing r:id="rId9"/><controls><control shapeId="1025" r:id="rId8" name="Check Box 1"/></controls>"#;
    let ctrl = r#"<?xml version="1.0"?><formControlPr xmlns="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" objectType="CheckBox" checked="Checked" fmlaLink="$A$1"/>"#;
    let file = minimal(body, &[("xl/ctrlProps/ctrlProp1.xml", ctrl)], "", "");
    let (wb, _) = read_xlsx(&file).unwrap();
    assert!(!checkbox(&wb, "A1"));
    assert_eq!(wb.sheet(0).unwrap().value(at("A1")), Value::Bool(true));
}

/// Form controls (a check box and a button over the cells) are kept: read with what drawing them
/// needs, and written back (their VML shapes, control elements and properties parts) beside the
/// notes, whose shapes take other ids.
#[test]
fn form_controls_are_kept_on_save() {
    let vml = r##"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout><v:shapetype id="_x0000_t201" coordsize="21600,21600" o:spt="201" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/></v:shapetype><v:shape id="_x0000_s1025" type="#_x0000_t201" style="position:absolute;margin-left:48pt;margin-top:15pt;width:96pt;height:18pt;z-index:1"><v:textbox><div style="text-align:left"><font face="Calibri" size="220">Agree &amp; sign<br></font></div></v:textbox><x:ClientData ObjectType="Checkbox"><x:Anchor>1, 0, 1, 0, 2, 32, 2, 4</x:Anchor><x:Checked>1</x:Checked><x:FmlaLink>$D$2</x:FmlaLink></x:ClientData></v:shape><v:shape id="_x0000_s1026" type="#_x0000_t201" style="position:absolute"><v:textbox><div>Run</div></v:textbox><x:ClientData ObjectType="Button"><x:Anchor>4, 0, 4, 0, 5, 10, 6, 0</x:Anchor></x:ClientData></v:shape></xml>"##;
    let body = r#"<sheetData><row r="1"><c r="A1" t="b"><v>1</v></c></row></sheetData><legacyDrawing r:id="rId9"/><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="x14"><controls><mc:AlternateContent><mc:Choice Requires="x14"><control shapeId="1025" r:id="rId8" name="Check Box 1"><controlPr defaultSize="0" autoFill="0" autoLine="0" autoPict="0"><anchor moveWithCells="1"><from><xdr:col xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">1</xdr:col></from></anchor></controlPr></control></mc:Choice></mc:AlternateContent></controls></mc:Choice></mc:AlternateContent>"#;
    let ctrl = r#"<?xml version="1.0"?><formControlPr xmlns="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" objectType="CheckBox" checked="Checked" fmlaLink="$D$2"/>"#;
    let sheet_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/ctrlProp" Target="../ctrlProps/ctrlProp1.xml"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/></Relationships>"#;
    let file = minimal(
        body,
        &[("xl/ctrlProps/ctrlProp1.xml", ctrl), ("xl/drawings/vmlDrawing1.vml", vml), ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels)],
        "",
        "",
    );
    let (mut wb, _) = read_xlsx(&file).unwrap();
    let controls = &wb.sheet(0).unwrap().form_controls;
    assert_eq!(controls.len(), 2);
    let check = &controls[0];
    assert_eq!((check.kind.as_str(), check.shape_id, check.checked, check.text.as_str()), ("Checkbox", 1025, true, "Agree & sign"));
    assert_eq!((check.from.0, check.to.0, check.to.1), (at("B2"), at("C3"), 32.0));
    assert!(check.control.as_deref().is_some_and(|c| c.contains("Check Box 1")) && check.props.as_deref().is_some_and(|p| p.contains("CheckBox")));
    assert_eq!((controls[1].kind.as_str(), controls[1].text.as_str(), controls[1].control.is_none()), ("Button", "Run", true));

    // A note beside them: its shape takes another block of ids.
    wb.sheet_mut(0).unwrap().comments.insert(
        at("A1"),
        Comment { author: "K".into(), text: "note".into(), replies: vec![], threaded: false, resolved: false, hidden: true, ..Default::default() },
    );
    let saved = write_xlsx(&wb).unwrap();
    let sheet = part(&saved, "xl/worksheets/sheet1.xml").unwrap();
    assert!(sheet.contains("<legacyDrawing r:id=") && sheet.contains("<controls>") && sheet.contains("name=\"Check Box 1\""), "{sheet}");
    let rels = part(&saved, "xl/worksheets/_rels/sheet1.xml.rels").unwrap();
    assert!(rels.contains("relationships/ctrlProp") && rels.contains("../ctrlProps/ctrlProp1.xml"), "{rels}");
    let vml_out = part(&saved, "xl/drawings/vmlDrawing1.vml").unwrap();
    assert!(vml_out.contains("_x0000_s1025") && vml_out.contains("_x0000_s2049") && vml_out.contains("data=\"1,2\""), "{vml_out}");
    assert!(part(&saved, "xl/ctrlProps/ctrlProp1.xml").is_some_and(|p| p.contains("CheckBox")));
    let types = part(&saved, "[Content_Types].xml").unwrap();
    assert!(types.contains("application/vnd.ms-excel.controlproperties+xml"));
    let (back, _) = read_xlsx(&saved).unwrap();
    let again = &back.sheet(0).unwrap().form_controls;
    assert_eq!(again.len(), 2);
    assert_eq!((again[0].kind.as_str(), again[0].checked, again[0].text.as_str()), ("Checkbox", true, "Agree & sign"));
    assert_eq!(back.sheet(0).unwrap().comments.len(), 1, "the note is read from its own part");
}

const NOTES_XML: &str = r#"<?xml version="1.0"?><comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><authors><author>K</author></authors><commentList><comment ref="A1" authorId="0"><text><t>note</t></text></comment></commentList></comments>"#;

const DRAWING_REL: &str = r#"<Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/>"#;

/// What the sheet's drawing says of the check box of [`controls_and_a_note`].
const CONTROL_SHAPE: &str = r#"<?xml version="1.0"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14"><xdr:twoCellAnchor editAs="oneCell"><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>38100</xdr:rowOff></xdr:from><xdr:to><xdr:col>2</xdr:col><xdr:colOff>304800</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>57150</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="1025" name="Check Box 1" hidden="1"><a:extLst><a:ext uri="{63B3BB69-23CF-44E3-9099-C40C66FF867C}"><a14:compatExt spid="_x0000_s1025"/></a:ext></a:extLst></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr/></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></mc:Choice><mc:Fallback/></mc:AlternateContent></xdr:wsDr>"#;

/// A sheet with a check box over B2:C3 linked to D2, a button over E5:F7, and a note on A1 in a box of its
/// own colour; what the controls and the boxes say is in the quotes `quote`. The box of the check box says
/// `flags` of how it goes with the cells. `drawn`: the sheet's drawing has a shape for it too.
pub(super) fn controls_and_a_note(quote: char, flags: &str, drawn: bool) -> Vec<u8> {
    let vml = format!(
        r##"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout><v:shapetype id="_x0000_t201" coordsize="21600,21600" o:spt="201" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/></v:shapetype><v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/></v:shapetype><v:shape id="_x0000_s1025" type="#_x0000_t201" style="position:absolute;z-index:1"><v:textbox><div>Paid<br></div></v:textbox><x:ClientData ObjectType="Checkbox">{flags}<x:Anchor>
    1, 0, 1, 4, 2, 32, 2, 6</x:Anchor><x:Checked>1</x:Checked><x:FmlaLink>$D$2</x:FmlaLink></x:ClientData></v:shape><v:shape id="_x0000_s1026" type="#_x0000_t201" style="position:absolute;z-index:2"><v:textbox><div>Run</div></v:textbox><x:ClientData ObjectType="Button"><x:Anchor>4, 0, 4, 0, 5, 10, 6, 0</x:Anchor></x:ClientData></v:shape><v:shape id="_x0000_s1027" type="#_x0000_t202" style="position:absolute;width:200pt;visibility:hidden" fillcolor="#ffcc99" o:insetmode="auto"><v:textbox><div></div></v:textbox><x:ClientData ObjectType="Note"><x:Anchor>1, 15, 0, 2, 5, 15, 9, 3</x:Anchor><x:Row>0</x:Row><x:Column>0</x:Column></x:ClientData></v:shape></xml>"##
    );
    let body = r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><legacyDrawing r:id="rId9"/><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" Requires="x14"><controls><mc:AlternateContent><mc:Choice Requires="x14"><control shapeId="1025" r:id="rId8" name="Check Box 1"><controlPr defaultSize="0" autoFill="0" linkedCell="D2"><anchor moveWithCells="1"><from><xdr:col xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">1</xdr:col><xdr:colOff xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">0</xdr:colOff><xdr:row xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">1</xdr:row><xdr:rowOff xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">38100</xdr:rowOff></from><to><xdr:col xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">2</xdr:col><xdr:colOff xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">304800</xdr:colOff><xdr:row xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">2</xdr:row><xdr:rowOff xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">57150</xdr:rowOff></to></anchor></controlPr></control></mc:Choice></mc:AlternateContent></controls></mc:Choice></mc:AlternateContent>"#;
    let ctrl = r#"<?xml version="1.0"?><formControlPr xmlns="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" objectType="CheckBox" checked="Checked" fmlaLink="$D$2"/>"#;
    let rels = concat!(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/ctrlProp" Target="../ctrlProps/ctrlProp1.xml"/>"#,
        r#"<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/>"#,
        r#"<Relationship Id="rId10" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/></Relationships>"#
    );
    let (body, rels) = if drawn {
        (
            body.replace("<legacyDrawing ", "<drawing r:id=\"rId7\"/><legacyDrawing "),
            rels.replace("<Relationship Id=\"rId8\"", &format!("{DRAWING_REL}<Relationship Id=\"rId8\"")),
        )
    } else {
        (body.to_owned(), rels.to_owned())
    };
    let [vml, body, ctrl, drawing] = [vml.as_str(), &body, ctrl, CONTROL_SHAPE].map(|text| text.replace('"', &quote.to_string()));
    let mut parts = vec![
        ("xl/ctrlProps/ctrlProp1.xml", ctrl.as_str()),
        ("xl/drawings/vmlDrawing1.vml", vml.as_str()),
        ("xl/comments1.xml", NOTES_XML),
        ("xl/worksheets/_rels/sheet1.xml.rels", rels.as_str()),
    ];
    if drawn {
        parts.push(("xl/drawings/drawing1.xml", drawing.as_str()));
    }
    minimal(&body, &parts, "", "")
}

/// Markup may have its values in either kind of quotes: the controls and the notes' boxes of a file with
/// single ones are the same, and a saved file leads from the control to its properties.
#[test]
fn controls_and_boxes_in_single_quotes_are_read_and_saved() {
    for drawn in [false, true] {
        controls_in_single_quotes(drawn);
    }
}

fn controls_in_single_quotes(drawn: bool) {
    let (plain, _) = read_xlsx(&controls_and_a_note('"', "", drawn)).unwrap();
    let (wb, _) = read_xlsx(&controls_and_a_note('\'', "", drawn)).unwrap();
    let (plain, sheet) = (plain.sheet(0).unwrap(), wb.sheet(0).unwrap());
    assert_eq!((plain.form_controls.len(), sheet.form_controls.len()), (2, 2));
    for (one, own) in sheet.form_controls.iter().zip(&plain.form_controls) {
        assert_eq!((&one.kind, one.shape_id, one.checked, &one.text), (&own.kind, own.shape_id, own.checked, &own.text));
        assert_eq!((one.from, one.to, one.props.is_some()), (own.from, own.to, own.props.is_some()));
        assert!(!one.shape_type.is_empty(), "the shape's type is found by its name");
    }
    assert_eq!(sheet.comments[&at("A1")].shape, plain.comments[&at("A1")].shape);
    assert_eq!(sheet.comments[&at("A1")].shape.as_ref().map(|shape| shape.fill.as_str()), Some("#ffcc99"));

    let (back, _) = read_xlsx(&write_xlsx(&wb).unwrap()).unwrap();
    let again = &back.sheet(0).unwrap().form_controls;
    assert_eq!((again.len(), again[0].kind.as_str()), (2, "Checkbox"));
    assert!(again[0].props.as_deref().is_some_and(|props| props.contains("CheckBox")), "the control leads to its properties");
}

/// How a control goes with its cells: the newer description says what it does with them, the drawing of
/// an older file what it does not.
#[test]
fn a_control_says_how_it_goes_with_its_cells() {
    let mode = |flags: &str, newer: bool| {
        let (wb, _) = read_xlsx(&controls_and_a_note('"', flags, true)).unwrap();
        let mut control = wb.sheet(0).unwrap().form_controls[0].clone();
        if !newer {
            control.control = None;
        }
        crate::control_mode(&control)
    };
    assert_eq!(mode("<x:MoveWithCells/>", true), AnchorMode::MoveOnly, "the newer description goes first");
    assert_eq!(mode("", false), AnchorMode::MoveAndSize);
    assert_eq!(mode("<x:SizeWithCells/>", false), AnchorMode::MoveOnly);
    assert_eq!(mode("<x:MoveWithCells/><x:SizeWithCells/>", false), AnchorMode::Absolute);
    assert_eq!(mode("<x:MoveWithCells>False</x:MoveWithCells>", false), AnchorMode::MoveAndSize);
}
