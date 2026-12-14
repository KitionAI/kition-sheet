//! What a file's comments say is kept through open and save (ISO/IEC 29500-1 18.7, [MS-XLSX]
//! 2.1.17 and 2.6.203 to 2.6.212): a thread's comments keep their ids, writers' persons, times
//! and mentions, the persons keep their user and provider ids, a reply's id does not change when
//! another reply goes, a note keeps its runs and its box, and the box moves with the note's cell.
//! The parts here are written by hand from the specifications.

use std::io::Read;

use kition_sheet_core::CellRef;

use super::minimal;
use crate::{read_xlsx, write_xlsx};

fn at(a1: &str) -> CellRef {
    CellRef::parse(a1).unwrap()
}

fn part(package: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap_or_else(|_| panic!("no {name}")).read_to_string(&mut out).unwrap();
    out
}

const PERSON_REL: &str =
    r#"<Relationship Id="rId9" Type="http://schemas.microsoft.com/office/2017/10/relationships/person" Target="persons/person.xml"/>"#;

const PERSONS: &str = r#"<personList xmlns="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments" xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><person displayName="Ann Lee" id="{0B6C2B1E-1111-4A2B-9C3D-000000000001}" userId="ann@example.org" providerId="AD"/><person displayName="Bo" id="{0B6C2B1E-1111-4A2B-9C3D-000000000002}" userId="Bo" providerId="None"/></personList>"#;

const THREADED: &str = r#"<ThreadedComments xmlns="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments" xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><threadedComment ref="B2" dT="2026-03-04T05:06:07.89" personId="{0B6C2B1E-1111-4A2B-9C3D-000000000001}" id="{5A1D7C00-0000-4000-8000-0000000000A1}" done="1"><text>Is the total right?</text></threadedComment><threadedComment ref="B2" dT="2026-03-04T06:00:00.00" personId="{0B6C2B1E-1111-4A2B-9C3D-000000000002}" id="{5A1D7C00-0000-4000-8000-0000000000A2}" parentId="{5A1D7C00-0000-4000-8000-0000000000A1}"><text>@Ann Lee yes</text><mentions><mention mentionpersonId="{0B6C2B1E-1111-4A2B-9C3D-000000000001}" mentionId="{6B000000-0000-4000-8000-0000000000B1}" startIndex="0" length="8"/></mentions></threadedComment><threadedComment ref="B2" dT="2026-03-05T07:00:00.00" personId="{0B6C2B1E-1111-4A2B-9C3D-000000000001}" id="{5A1D7C00-0000-4000-8000-0000000000A3}" parentId="{5A1D7C00-0000-4000-8000-0000000000A1}"><text>Thanks</text></threadedComment></ThreadedComments>"#;

const COMMENTS: &str = r#"<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="xr" xmlns:xr="http://schemas.microsoft.com/office/spreadsheetml/2014/revision"><authors><author>tc={5A1D7C00-0000-4000-8000-0000000000A1}</author><author>Cy</author></authors><commentList><comment ref="B2" authorId="0" shapeId="0" xr:uid="{5A1D7C00-0000-4000-8000-0000000000A1}"><text><t>[Threaded comment] Is the total right?</t></text></comment><comment ref="D4" authorId="1" shapeId="0" xr:uid="{7C000000-0000-4000-8000-0000000000C1}"><text><r><rPr><b/><sz val="9"/><color indexed="81"/><rFont val="Tahoma"/><family val="2"/></rPr><t>Cy:</t></r><r><rPr><sz val="9"/><color indexed="81"/><rFont val="Tahoma"/><family val="2"/></rPr><t xml:space="preserve">
Count the </t></r><r><rPr><i/><sz val="9"/><color rgb="FFC00000"/><rFont val="Tahoma"/><family val="2"/></rPr><t>boxes</t></r></text></comment></commentList></comments>"#;

const VML: &str = r##"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout><v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/><v:path gradientshapeok="t" o:connecttype="rect"/></v:shapetype><v:shape id="_x0000_s1025" type="#_x0000_t202" style="position:absolute;margin-left:300pt;margin-top:40pt;width:150pt;height:80pt;z-index:2;visibility:visible" fillcolor="#e2efda" o:insetmode="auto"><v:fill color2="#e2efda"/><v:textbox style="mso-direction-alt:auto"><div style="text-align:left"></div></v:textbox><x:ClientData ObjectType="Note"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>5, 10, 1, 4, 8, 20, 8, 6</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>3</x:Row><x:Column>3</x:Column><x:Visible/></x:ClientData></v:shape></xml>"##;

const SHEET_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.xml"/><Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2017/10/relationships/threadedComment" Target="../threadedComments/threadedComment1.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/></Relationships>"#;

fn package() -> Vec<u8> {
    minimal(
        r#"<sheetData/><legacyDrawing r:id="rId3"/>"#,
        &[
            ("xl/worksheets/_rels/sheet1.xml.rels", SHEET_RELS),
            ("xl/comments1.xml", COMMENTS),
            ("xl/threadedComments/threadedComment1.xml", THREADED),
            ("xl/drawings/vmlDrawing1.vml", VML),
            ("xl/persons/person.xml", PERSONS),
        ],
        PERSON_REL,
        "",
    )
}

#[test]
fn a_thread_keeps_its_ids_persons_times_and_mentions() {
    let (wb, _) = read_xlsx(&package()).unwrap();
    let thread = wb.sheets[0].comments.get(&at("B2")).expect("the thread");
    assert_eq!((thread.author.as_str(), thread.text.as_str(), thread.resolved), ("Ann Lee", "Is the total right?", true));
    assert_eq!(thread.info.id, "{5A1D7C00-0000-4000-8000-0000000000A1}");
    assert_eq!(thread.info.created, "2026-03-04T05:06:07.89");
    assert_eq!(thread.info.person, "{0B6C2B1E-1111-4A2B-9C3D-000000000001}");
    assert_eq!(thread.replies, [("Bo".to_owned(), "@Ann Lee yes".to_owned()), ("Ann Lee".to_owned(), "Thanks".to_owned())]);
    let reply = thread.reply_info(0);
    assert_eq!((reply.id.as_str(), reply.created.as_str()), ("{5A1D7C00-0000-4000-8000-0000000000A2}", "2026-03-04T06:00:00.00"));
    assert_eq!(reply.mentions.len(), 1);
    assert_eq!((reply.mentions[0].start, reply.mentions[0].length), (0, 8));
    assert_eq!(wb.persons.len(), 2, "{:?}", wb.persons);

    let saved = write_xlsx(&wb).unwrap();
    let threaded = part(&saved, "xl/threadedComments/threadedComment1.xml");
    for kept in [
        r#"ref="B2" dT="2026-03-04T05:06:07.89" personId="{0B6C2B1E-1111-4A2B-9C3D-000000000001}" id="{5A1D7C00-0000-4000-8000-0000000000A1}" done="1""#,
        r#"id="{5A1D7C00-0000-4000-8000-0000000000A2}" parentId="{5A1D7C00-0000-4000-8000-0000000000A1}""#,
        r#"<mention mentionpersonId="{0B6C2B1E-1111-4A2B-9C3D-000000000001}" mentionId="{6B000000-0000-4000-8000-0000000000B1}" startIndex="0" length="8"/>"#,
        r#"id="{5A1D7C00-0000-4000-8000-0000000000A3}""#,
    ] {
        assert!(threaded.contains(kept), "{kept} in {threaded}");
    }
    let persons = part(&saved, "xl/persons/person.xml");
    assert!(
        persons.contains(r#"<person displayName="Ann Lee" id="{0B6C2B1E-1111-4A2B-9C3D-000000000001}" userId="ann@example.org" providerId="AD"/>"#),
        "{persons}"
    );
    assert!(persons.contains(r#"<person displayName="Bo" id="{0B6C2B1E-1111-4A2B-9C3D-000000000002}" userId="Bo" providerId="None"/>"#), "{persons}");
    assert_eq!(persons.matches("<person ").count(), 2, "{persons}");
    let (back, _) = read_xlsx(&saved).unwrap();
    assert_eq!(back.sheets[0].comments, wb.sheets[0].comments, "read again, the same");
    assert_eq!(back.persons, wb.persons);
}

#[test]
fn a_reply_keeps_its_id_when_another_goes_and_new_writers_are_added_by_name() {
    let (mut wb, _) = read_xlsx(&package()).unwrap();
    let sheet = wb.sheet_mut(0).unwrap();
    let thread = sheet.comments.get_mut(&at("B2")).unwrap();
    thread.remove_reply(0);
    thread.push_reply("Di".into(), "Agreed".into(), Default::default());
    let saved = write_xlsx(&wb).unwrap();
    let threaded = part(&saved, "xl/threadedComments/threadedComment1.xml");
    assert!(!threaded.contains("0000000000A2"), "the deleted reply is gone: {threaded}");
    assert!(threaded.contains(r#"id="{5A1D7C00-0000-4000-8000-0000000000A3}" parentId="{5A1D7C00-0000-4000-8000-0000000000A1}""#), "{threaded}");
    // A writer known only by name is a person with no provider, their name as the user id.
    let persons = part(&saved, "xl/persons/person.xml");
    assert!(persons.contains(r#"displayName="Di""#) && persons.contains(r#"userId="Di" providerId="None""#), "{persons}");
    assert!(persons.contains(r#"userId="ann@example.org" providerId="AD""#), "{persons}");
}

#[test]
fn a_threads_placeholder_names_the_thread() {
    let (wb, _) = read_xlsx(&package()).unwrap();
    let saved = write_xlsx(&wb).unwrap();
    let comments = part(&saved, "xl/comments1.xml");
    assert!(comments.contains("<author>tc={5A1D7C00-0000-4000-8000-0000000000A1}</author>"), "{comments}");
    assert!(comments.contains(r#"<comment ref="B2" authorId="0" shapeId="0" xr:uid="{5A1D7C00-0000-4000-8000-0000000000A1}">"#), "{comments}");
    assert!(comments.contains("mc:Ignorable=\"xr\""), "{comments}");
    assert!(comments.contains("[Threaded comment]"), "{comments}");
    assert!(comments.contains("Comment:\n    Is the total right?\nReply:\n    @Ann Lee yes\nReply:\n    Thanks"), "{comments}");
}

#[test]
fn a_note_keeps_its_runs_and_its_box_which_moves_with_its_cell() {
    let (mut wb, _) = read_xlsx(&package()).unwrap();
    let note = wb.sheets[0].comments.get(&at("D4")).expect("the note").clone();
    assert_eq!((note.author.as_str(), note.text.as_str(), note.threaded, note.hidden), ("Cy", "Count the boxes", false, false));
    assert_eq!(note.info.id, "{7C000000-0000-4000-8000-0000000000C1}");
    let rich = note.rich.as_ref().expect("the runs");
    assert_eq!(rich.text(), "Cy:\nCount the boxes");
    assert_eq!(rich.runs.len(), 3);
    let shape = note.shape.as_ref().expect("the box the file gave it");
    assert_eq!(shape.anchor, [2, 10, -2, 4, 5, 20, 5, 6]);
    assert_eq!(
        (shape.style.as_str(), shape.fill.as_str()),
        ("position:absolute;margin-left:300pt;margin-top:40pt;width:150pt;height:80pt", "#e2efda")
    );

    let saved = write_xlsx(&wb).unwrap();
    let comments = part(&saved, "xl/comments1.xml");
    assert!(comments.contains(r#"<comment ref="D4" authorId="1" shapeId="0" xr:uid="{7C000000-0000-4000-8000-0000000000C1}">"#), "{comments}");
    assert!(comments.contains("<rPr><b/><sz val=\"9\"/>") && comments.contains(">Cy:</t>"), "the bold name line: {comments}");
    assert!(comments.contains("<i/>") && comments.contains(">boxes</t>"), "{comments}");
    let vml = part(&saved, "xl/drawings/vmlDrawing1.vml");
    assert!(vml.contains("<x:Anchor>5, 10, 1, 4, 8, 20, 8, 6</x:Anchor>"), "{vml}");
    assert!(
        vml.contains("width:150pt;height:80pt;z-index:2;visibility:visible") && vml.contains("fillcolor=\"#e2efda\"") && vml.contains("<x:Visible/>"),
        "{vml}"
    );
    let (back, _) = read_xlsx(&saved).unwrap();
    assert_eq!(back.sheets[0].comments.get(&at("D4")), Some(&note), "read again, the same");

    // Edited, the runs keep their fonts and the name line stays.
    let sheet = wb.sheet_mut(0).unwrap();
    let mut moved = sheet.comments.remove(&at("D4")).unwrap();
    moved.set_text("Count the red boxes".into());
    assert_eq!(moved.rich.as_ref().map(|r| r.text()), Some("Cy:\nCount the red boxes".to_owned()));
    // Its cell three rows down, the box goes with it.
    sheet.comments.insert(at("D7"), moved);
    let vml = part(&write_xlsx(&wb).unwrap(), "xl/drawings/vmlDrawing1.vml");
    assert!(vml.contains("<x:Anchor>5, 10, 4, 4, 8, 20, 11, 6</x:Anchor>") && vml.contains("<x:Row>6</x:Row>"), "{vml}");
}
