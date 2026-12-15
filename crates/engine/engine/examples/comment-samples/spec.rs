//! Hand-written packages whose comment parts are written from the specifications (ISO/IEC 29500-1
//! 18.7 comments, 29500-4 the VML note shape, [MS-XLSX] 2.1.17 and 2.6.203 to 2.6.212 threaded
//! comments and persons). The generator opens each in Kition Sheet, adds to it and saves it: what
//! it writes is Kition's output; these packages are never written out themselves.

use std::io::Write;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const DOC_RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const THREADED_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";

fn zip(parts: &[(&str, String)]) -> Result<Vec<u8>, String> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).map_err(|e| e.to_string())?;
        z.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}

fn content_types(threads: bool) -> String {
    let threaded = if threads {
        r#"<Override PartName="/xl/threadedComments/threadedComment1.xml" ContentType="application/vnd.ms-excel.threadedcomments+xml"/><Override PartName="/xl/persons/person.xml" ContentType="application/vnd.ms-excel.person+xml"/>"#
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/comments1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"/>{threaded}</Types>"#
    )
}

/// A one-sheet package named `sheet`, with the comment parts given.
fn package(sheet: &str, rows: &str, comments: String, vml: String, threads: Option<(String, String)>) -> Result<Vec<u8>, String> {
    let person_rel = if threads.is_some() {
        r#"<Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2017/10/relationships/person" Target="persons/person.xml"/>"#
    } else {
        ""
    };
    let threaded_rel = if threads.is_some() {
        r#"<Relationship Id="rId3" Type="http://schemas.microsoft.com/office/2017/10/relationships/threadedComment" Target="../threadedComments/threadedComment1.xml"/>"#
    } else {
        ""
    };
    let mut parts = vec![
        ("[Content_Types].xml", content_types(threads.is_some())),
        (
            "_rels/.rels",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_RELS}"><Relationship Id="rId1" Type="{DOC_RELS}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{MAIN}" xmlns:r="{DOC_RELS}"><sheets><sheet name="{sheet}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_RELS}"><Relationship Id="rId1" Type="{DOC_RELS}/worksheet" Target="worksheets/sheet1.xml"/>{person_rel}</Relationships>"#
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{MAIN}" xmlns:r="{DOC_RELS}"><sheetData>{rows}</sheetData><legacyDrawing r:id="rId2"/></worksheet>"#
            ),
        ),
        (
            "xl/worksheets/_rels/sheet1.xml.rels",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_RELS}"><Relationship Id="rId1" Type="{DOC_RELS}/comments" Target="../comments1.xml"/><Relationship Id="rId2" Type="{DOC_RELS}/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/>{threaded_rel}</Relationships>"#
            ),
        ),
        ("xl/comments1.xml", comments),
        ("xl/drawings/vmlDrawing1.vml", vml),
    ];
    if let Some((threaded, persons)) = threads {
        parts.push(("xl/threadedComments/threadedComment1.xml", threaded));
        parts.push(("xl/persons/person.xml", persons));
    }
    zip(&parts)
}

/// A note's VML shape on `(row, column)` (0-based), shown or hidden, with its box and its border
/// colour when one is given.
fn shape(n: usize, row: u32, column: u32, visible: bool, anchor: &str, style: &str, fill: &str, stroke: Option<&str>) -> String {
    let visibility = if visible { "visible" } else { "hidden" };
    let shown = if visible { "<x:Visible/>" } else { "" };
    let stroke = stroke.map(|color| format!(" strokecolor=\"{color}\"")).unwrap_or_default();
    format!(
        r##"<v:shape id="_x0000_s{id}" type="#_x0000_t202" style="{style};z-index:{n};visibility:{visibility}" fillcolor="{fill}"{stroke} o:insetmode="auto"><v:fill color2="{fill}"/><v:shadow on="t" color="black" obscured="t"/><v:path o:connecttype="none"/><v:textbox style="mso-direction-alt:auto"><div style="text-align:left"></div></v:textbox><x:ClientData ObjectType="Note"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{row}</x:Row><x:Column>{column}</x:Column>{shown}</x:ClientData></v:shape>"##,
        id = 1024 + n
    )
}

fn vml(shapes: &[String]) -> String {
    format!(
        r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout><v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/><v:path gradientshapeok="t" o:connecttype="rect"/></v:shapetype>{}</xml>"#,
        shapes.concat()
    )
}

const BOX: &str = "position:absolute;margin-left:120pt;margin-top:20pt;width:140pt;height:70pt";

/// Threaded comments with their persons (one with a directory user id, one without), a resolved
/// thread whose reply mentions a person, an open thread, each thread's placeholder note, a shown
/// note in runs (a bold writer's line, then italic and coloured text) and a hidden plain note.
pub fn threads() -> Result<Vec<u8>, String> {
    let rows = r#"<row r="2"><c r="B2"><v>120</v></c><c r="C2"><v>80</v></c></row><row r="3"><c r="C3"><v>200</v></c></row><row r="4"><c r="D4" t="inlineStr"><is><t>Total</t></is></c></row><row r="6"><c r="F6"><v>7</v></c></row>"#;
    let persons = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><personList xmlns="{THREADED_NS}" xmlns:x="{MAIN}"><person displayName="Ann Lee" id="{{3F2A0C11-7D41-4E2B-9A61-0000000000A1}}" userId="ann.lee@example.org" providerId="AD"/><person displayName="Bo Chen" id="{{3F2A0C11-7D41-4E2B-9A61-0000000000B2}}" userId="Bo Chen" providerId="None"/></personList>"#
    );
    let threaded = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><ThreadedComments xmlns="{THREADED_NS}" xmlns:x="{MAIN}"><threadedComment ref="B2" dT="2026-05-04T09:10:11.12" personId="{{3F2A0C11-7D41-4E2B-9A61-0000000000A1}}" id="{{8E10B7D2-5C3A-4F19-B0D4-0000000000C1}}" done="1"><text>Where does 120 come from?</text></threadedComment><threadedComment ref="B2" dT="2026-05-04T10:00:00.00" personId="{{3F2A0C11-7D41-4E2B-9A61-0000000000B2}}" id="{{8E10B7D2-5C3A-4F19-B0D4-0000000000C2}}" parentId="{{8E10B7D2-5C3A-4F19-B0D4-0000000000C1}}"><text>@Ann Lee from the March orders</text><mentions><mention mentionpersonId="{{3F2A0C11-7D41-4E2B-9A61-0000000000A1}}" mentionId="{{1D7E9A40-2B6C-4C8D-8E5F-0000000000D1}}" startIndex="0" length="8"/></mentions></threadedComment><threadedComment ref="B2" dT="2026-05-05T08:30:00.00" personId="{{3F2A0C11-7D41-4E2B-9A61-0000000000A1}}" id="{{8E10B7D2-5C3A-4F19-B0D4-0000000000C3}}" parentId="{{8E10B7D2-5C3A-4F19-B0D4-0000000000C1}}"><text>Thanks, done</text></threadedComment><threadedComment ref="C3" dT="2026-05-06T14:00:00.00" personId="{{3F2A0C11-7D41-4E2B-9A61-0000000000B2}}" id="{{8E10B7D2-5C3A-4F19-B0D4-0000000000C4}}"><text>Should this be 210?</text></threadedComment></ThreadedComments>"#
    );
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><comments xmlns="{MAIN}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="xr" xmlns:xr="http://schemas.microsoft.com/office/spreadsheetml/2014/revision"><authors><author>tc={{8E10B7D2-5C3A-4F19-B0D4-0000000000C1}}</author><author>tc={{8E10B7D2-5C3A-4F19-B0D4-0000000000C4}}</author><author>Cy Park</author></authors><commentList><comment ref="B2" authorId="0" shapeId="0" xr:uid="{{8E10B7D2-5C3A-4F19-B0D4-0000000000C1}}"><text><t>[Threaded comment] Where does 120 come from?</t></text></comment><comment ref="C3" authorId="1" shapeId="0" xr:uid="{{8E10B7D2-5C3A-4F19-B0D4-0000000000C4}}"><text><t>[Threaded comment] Should this be 210?</t></text></comment><comment ref="D4" authorId="2" shapeId="0" xr:uid="{{52C4E8A0-9F13-4B7A-A2D6-0000000000E1}}"><text><r><rPr><b/><sz val="10"/><color rgb="FF1F3864"/><rFont val="Arial"/><family val="2"/></rPr><t>Cy Park:</t></r><r><rPr><sz val="10"/><color rgb="FF1F3864"/><rFont val="Arial"/><family val="2"/></rPr><t xml:space="preserve">
The total leaves out </t></r><r><rPr><i/><sz val="10"/><color rgb="FFB00020"/><rFont val="Arial"/><family val="2"/></rPr><t>returns</t></r></text></comment><comment ref="F6" authorId="2" shapeId="0" xr:uid="{{52C4E8A0-9F13-4B7A-A2D6-0000000000E2}}"><text><t>Seven boxes counted twice</t></text></comment></commentList></comments>"#
    );
    let shapes = [
        shape(1, 1, 1, false, "2, 15, 0, 10, 4, 15, 4, 4", BOX, "#ffffe1", None),
        shape(2, 2, 2, false, "3, 15, 1, 10, 5, 15, 5, 4", BOX, "#ffffe1", None),
        shape(
            3,
            3,
            3,
            true,
            "5, 10, 1, 4, 8, 20, 8, 6",
            "position:absolute;margin-left:300pt;margin-top:40pt;width:150pt;height:80pt",
            "#dbe8f5",
            Some("#1f3864"),
        ),
        shape(4, 5, 5, false, "6, 15, 4, 10, 8, 15, 8, 4", BOX, "#ffffe1", None),
    ];
    package("Review", rows, comments, vml(&shapes), Some((threaded, persons)))
}

/// Notes only: one in runs (a bold writer's line, then plain and underlined text), shown in a box
/// of its own size; one plain, hidden; one of several lines, hidden.
pub fn notes() -> Result<Vec<u8>, String> {
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Region</t></is></c><c r="B1" t="inlineStr"><is><t>Sales</t></is></c></row><row r="3"><c r="B3"><v>4500</v></c></row><row r="5"><c r="C5"><v>12</v></c></row>"#;
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><comments xmlns="{MAIN}"><authors><author>Dana Ruiz</author><author>Eli Moss</author></authors><commentList><comment ref="A1" authorId="0" shapeId="0"><text><r><rPr><b/><sz val="9"/><rFont val="Arial"/><family val="2"/></rPr><t>Dana Ruiz:</t></r><r><rPr><sz val="9"/><rFont val="Arial"/><family val="2"/></rPr><t xml:space="preserve">
Regions as of </t></r><r><rPr><u/><sz val="9"/><color rgb="FF00704A"/><rFont val="Arial"/><family val="2"/></rPr><t>April</t></r></text></comment><comment ref="B3" authorId="1" shapeId="0"><text><t>Includes the online shop</t></text></comment><comment ref="C5" authorId="0" shapeId="0"><text><t xml:space="preserve">Line one
Line two
Line three</t></text></comment></commentList></comments>"#
    );
    let shapes = [
        shape(
            1,
            0,
            0,
            true,
            "1, 15, 0, 5, 4, 30, 6, 10",
            "position:absolute;margin-left:80pt;margin-top:4pt;width:180pt;height:90pt",
            "#e2efda",
            None,
        ),
        shape(2, 2, 1, false, "2, 15, 1, 10, 4, 15, 5, 4", BOX, "#ffffe1", None),
        shape(3, 4, 2, false, "3, 15, 3, 10, 5, 15, 7, 4", BOX, "#ffffe1", None),
    ];
    package("Notes", rows, comments, vml(&shapes), None)
}
