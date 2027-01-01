//! A saved Excel file keeps what nobody changed as it was (`sheet.file.workbooks`, kition-sdk
//! `kition_office_core::original`): the very file when nothing was changed, and the very bytes of
//! the other sheets, charts and pictures when one sheet was, also in a file another program wrote
//! with names, ids and content this kit does not know.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const NAME: &str = "Book.xlsx";
const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
const STRINGS: &str = "xl/sharedStrings.xml";
const STYLES: &str = "xl/styles.xml";

type Parts = BTreeMap<String, Vec<u8>>;

fn parts(bytes: &[u8]) -> Parts {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            (entry.name().to_string(), data)
        })
        .collect()
}

fn package(parts: &Parts) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        out.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn text(parts: &Parts, name: &str) -> String {
    String::from_utf8(parts.get(name).unwrap_or_else(|| panic!("no {name} in {:?}", parts.keys())).clone()).unwrap()
}

fn run(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn set(doc: &mut SheetDocument, cell: &str, input: &str) {
    run(doc, "cell.set", json!({"cell": cell, "input": input}));
}

fn get(doc: &mut SheetDocument, cell: &str) -> Value {
    run(doc, "cell.get", json!({"cell": cell}))["value"].clone()
}

/// Four sheets: a table with a chart and a picture beside it, words with a note, a sum of the first
/// sheet's numbers, and words in bold.
fn book() -> Vec<u8> {
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap();
    run(&mut doc, "sheet.rename", json!({"name": "Data"}));
    for (cell, input) in [("A1", "Item"), ("B1", "Cost"), ("A2", "Rent"), ("B2", "1200"), ("A3", "Food"), ("B3", "450")] {
        set(&mut doc, cell, input);
    }
    run(&mut doc, "table.insert", json!({"range": "A1:B3", "name": "Costs", "header": true}));
    run(&mut doc, "chart.insert", json!({"range": "A1:B3", "kind": "column"}));
    run(&mut doc, "image.insert", json!({"base64": RED, "mime": "image/png", "at": "H2"}));
    run(&mut doc, "sheet.insert", json!({"name": "Words"}));
    set(&mut doc, "Words!A1", "Harbour");
    set(&mut doc, "Words!A2", "Rent");
    run(&mut doc, "comment.addNote", json!({"cell": "Words!A1", "body": "Check this"}));
    run(&mut doc, "sheet.insert", json!({"name": "Sums"}));
    set(&mut doc, "Sums!A1", "=SUM(Data!B2:B3)");
    run(&mut doc, "sheet.insert", json!({"name": "Bold"}));
    set(&mut doc, "Bold!A1", "Total");
    run(&mut doc, "format.bold", json!({"range": "Bold!A1", "bold": true}));
    doc.save(Some(NAME)).unwrap()
}

/// The workbook as another program has it: its sheets, drawing, chart, table and picture under other
/// names, other relationship ids, a comment in each part that no kit keeps, a shared string and a
/// cell format no cell has, a part of its own and a property of its own.
fn foreign() -> Vec<u8> {
    let renamed = |text: String| {
        text.replace("worksheets/sheet", "worksheets/tab")
            .replace("worksheets/_rels/sheet", "worksheets/_rels/tab")
            .replace("rId", "link")
            .replace("media/", "media/by-hand-")
            .replace("drawings/drawing", "drawings/art")
            .replace("drawings/_rels/drawing", "drawings/_rels/art")
            .replace("tables/table", "tables/list")
            .replace("charts/chart", "charts/graph")
            .replace("charts/_rels/chart", "charts/_rels/graph")
    };
    let ids = |piece: &&str| !piece.contains("kition/identities");
    let mut out = Parts::new();
    for (name, data) in parts(&book()) {
        if name.contains("kition/") {
            continue;
        }
        let data = match String::from_utf8(data) {
            Ok(text) if name.ends_with(".xml") || name.ends_with(".rels") => {
                let mut text: String = renamed(text).split_inclusive('>').filter(ids).collect();
                for root in ["</worksheet>", "</workbook>", "</a:theme>", "</styleSheet>", "</c:chartSpace>", "</xdr:wsDr>"] {
                    text = text.replace(root, &format!("<!-- by hand -->\n{root}"));
                }
                match name.as_str() {
                    "docProps/app.xml" => text = text.replace("</Properties>", "<Manager>R. Lee</Manager></Properties>"),
                    STRINGS => text = text.replace("</sst>", "<si><t>No cell says this</t><phoneticPr fontId=\"0\"/></si></sst>"),
                    "xl/_rels/workbook.xml.rels" => {
                        let own = "<Relationship Id=\"own\" Type=\"http://example.com/relationships/own\" Target=\"own/state.xml\"/>";
                        text = text.replace("</Relationships>", &format!("{own}</Relationships>"));
                    }
                    _ => {}
                }
                text.into_bytes()
            }
            Ok(text) => text.into_bytes(),
            Err(binary) => binary.into_bytes(),
        };
        out.insert(renamed(name), data);
    }
    out.insert("xl/own/state.xml".into(), b"<state xmlns=\"urn:example\">kept</state>".to_vec());
    package(&out)
}

/// What is not the same in two packages: the parts of both that differ, those only the first has,
/// those only the second has. The part with the ids of Kition's objects is no content, and a part
/// that changed has its relationships from Kition.
fn differences(before: &[u8], after: &[u8]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let of_ids = |name: &str| name.contains("kition/identities");
    let content = |bytes: &[u8]| {
        let mut all = parts(bytes);
        all.retain(|name, _| !of_ids(name));
        for list in ["[Content_Types].xml", "xl/_rels/workbook.xml.rels"] {
            let without: String = text(&all, list).split_inclusive('>').map(str::trim).filter(|piece| !of_ids(piece)).collect();
            all.insert(list.to_owned(), without.into_bytes());
        }
        all
    };
    let (before, after) = (content(before), content(after));
    let differs = |name: &str| before.get(name).is_some_and(|data| after.get(name).is_some_and(|other| other != data));
    let of_changed = |name: &str| name.strip_suffix(".rels").is_some_and(|name| name.contains("worksheets/") && differs(&name.replace("_rels/", "")));
    let changed = before.keys().filter(|name| differs(name) && !of_changed(name)).cloned().collect();
    let gone = before.keys().filter(|name| !after.contains_key(*name)).cloned().collect();
    let new = after.keys().filter(|name| !before.contains_key(*name)).cloned().collect();
    (changed, gone, new)
}

fn changed(before: &[u8], after: &[u8]) -> Vec<String> {
    let (changed, gone, new) = differences(before, after);
    assert_eq!((gone, new), (vec![], vec![]), "no part comes or goes");
    changed
}

fn open(bytes: &[u8]) -> SheetDocument {
    SheetDocument::open(NAME, bytes).unwrap()
}

fn save(doc: &SheetDocument) -> Vec<u8> {
    doc.save(Some(NAME)).unwrap()
}

/// What the cells that matter here hold.
fn cells(bytes: &[u8], cells: &[&str]) -> Vec<Value> {
    let mut doc = open(bytes);
    cells.iter().map(|cell| get(&mut doc, cell)).collect()
}

#[test]
fn a_file_nobody_changed_is_saved_as_it_is() {
    for file in [book(), foreign()] {
        let mut doc = open(&file);
        assert!(save(&doc) == file, "opened and saved");
        // Reading changes nothing, and what was undone is not there.
        get(&mut doc, "Sums!A1");
        assert!(save(&doc) == file, "read");
        set(&mut doc, "Words!A1", "Quay");
        assert!(save(&doc) != file);
        run(&mut doc, "edit.undo", json!({}));
        assert!(save(&doc) == file, "changed and undone: {:?}", differences(&file, &save(&doc)));
    }
}

/// The host was given the file, and a copy goes elsewhere before it says that the file was saved: the
/// next save goes by the file still.
#[test]
fn a_copy_made_during_a_save_is_not_the_workbooks_file() {
    let mut stored = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let plain = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in parts(&foreign()) {
        stored.start_file(name.as_str(), plain).unwrap();
        stored.write_all(&data).unwrap();
    }
    let file = stored.finish().unwrap().into_inner();
    let mut doc = open(&file);
    assert!(save(&doc) == file);
    run(&mut doc, "file.export", json!({"format": "xltx"}));
    doc.bytes_as("Copy.xltx").unwrap();
    doc.mark_saved();
    assert!(save(&doc) == file, "{:?}", differences(&file, &save(&doc)));
}

#[test]
fn a_number_changed_leaves_every_other_part_as_it_was() {
    let file = foreign();
    let mut doc = open(&file);
    set(&mut doc, "Words!C4", "7");
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), ["xl/worksheets/tab2.xml"]);
    let after = parts(&saved);
    assert!(text(&after, "docProps/app.xml").contains("<Manager>R. Lee</Manager>"), "a property the kit does not know stays");
    assert_eq!(cells(&saved, &["Words!C4", "Words!A1", "Data!A2", "Sums!A1"]), [json!(7.0), json!("Harbour"), json!("Rent"), json!(1650.0)]);

    // One another sheet reads: that sheet's result is written too, and the chart's numbers.
    let mut doc = open(&file);
    set(&mut doc, "Data!B2", "1300");
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), ["xl/charts/graph1.xml", "xl/worksheets/tab1.xml", "xl/worksheets/tab3.xml"]);
    assert_eq!(cells(&saved, &["Data!B2", "Sums!A1"]), [json!(1300.0), json!(1750.0)]);
}

/// A sheet that changed is not written anew: its other cells, and what this kit does not know of it,
/// are as the file has them, for as long as its rows and columns are where they were.
#[test]
fn in_a_changed_sheet_the_rest_is_as_it_was() {
    const WORDS: &str = "xl/worksheets/tab2.xml";
    let mut all = parts(&foreign());
    let sheet = text(&all, WORDS)
        .replace("<worksheet ", "<worksheet xmlns:own=\"urn:example\" own:id=\"7\" ")
        .replace("<row r=\"1\"", "<row own:descent=\"0.25\" r=\"1\"")
        .replace("</sheetData>", "<row r=\"20\" ht=\"33\"/></sheetData><phoneticPr fontId=\"0\"/>")
        .replace("<pageSetup ", "<pageSetup horizontalDpi=\"600\" ")
        .replace("<!-- by hand -->", "<extLst><ext uri=\"{own}\"><own:cell at=\"A1\"/></ext></extLst>");
    let known = ["own:id", "own:descent", "ht=\"33\"", "phoneticPr", "horizontalDpi", "own:cell"];
    for piece in known {
        assert!(sheet.contains(piece), "{piece}: {sheet}");
    }
    all.insert(WORDS.into(), sheet.clone().into_bytes());
    let file = package(&all);
    let rent = {
        let at = sheet.find("<c r=\"A2\"").unwrap();
        &sheet[at..at + sheet[at..].find("</c>").unwrap() + 4]
    };

    let mut doc = open(&file);
    assert!(save(&doc) == file);
    set(&mut doc, "Words!A2", "5");
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), [WORDS]);
    assert_eq!(text(&parts(&saved), WORDS), sheet.replace(rent, "<c r=\"A2\"><v>5</v></c>"));
    // Saved, the next change is one to that file. The rows a cell far below brings are at their end.
    doc.mark_saved();
    set(&mut doc, "Words!A30", "6");
    let after = text(&parts(&save(&doc)), WORDS);
    assert!(known.iter().all(|piece| after.contains(piece)) && after.find("r=\"20\"") < after.find("r=\"30\""), "{after}");

    // A row goes in: what the file says of a row or a cell by its place is no longer true.
    let mut doc = open(&file);
    run(&mut doc, "row.insert", json!({"sheet": "Words", "rows": "2:2"}));
    let saved = save(&doc);
    let after = text(&parts(&saved), WORDS);
    for piece in ["own:id", "phoneticPr", "horizontalDpi"] {
        assert!(after.contains(piece), "{piece}: {after}");
    }
    for piece in ["own:descent", "ht=\"33\"", "own:cell"] {
        assert!(!after.contains(piece), "{piece}: {after}");
    }
    assert_eq!(cells(&saved, &["Words!A1", "Words!A2", "Words!A3"]), [json!("Harbour"), json!(null), json!("Rent")]);
    run(&mut doc, "edit.undo", json!({}));
    assert!(save(&doc) == file, "{:?}", differences(&file, &save(&doc)));
    set(&mut doc, "Words!A2", "5");
    assert_eq!(text(&parts(&save(&doc)), WORDS), sheet.replace(rent, "<c r=\"A2\"><v>5</v></c>"), "taken out again");

    // As Kition Desktop opens a file it has seen before.
    let mut first = open(&file);
    let (snapshot, blobs) = (first.snapshot().unwrap(), first.blobs().unwrap());
    for unchanged in [true, false] {
        let mut doc = SheetDocument::open_with_kdm_state_keeping(NAME, &file, &snapshot, &blobs, unchanged).unwrap();
        set(&mut doc, "Words!A2", "5");
        assert_eq!(text(&parts(&save(&doc)), WORDS), sheet.replace(rent, "<c r=\"A2\"><v>5</v></c>"), "file unchanged: {unchanged}");
    }
}

/// A table keeps what this kit does not know of it: of its columns for as long as they are the same.
#[test]
fn in_a_changed_table_the_rest_is_as_it_was() {
    const LIST: &str = "xl/tables/list1.xml";
    let mut all = parts(&foreign());
    let table = text(&all, LIST)
        .replace("<table ", "<table xmlns:own=\"urn:example\" own:id=\"9\" ")
        .replace("<autoFilter ref=\"A1:B3\"/>", "<autoFilter ref=\"A1:B3\"><sortState ref=\"A2:B3\"/></autoFilter>")
        .replace("name=\"Cost\"", "own:unit=\"EUR\" name=\"Cost\"")
        .replace("</table>", "<extLst><ext uri=\"{own}\"><own:text>All costs</own:text></ext></extLst></table>");
    assert!(table.contains("sortState") && table.contains("own:unit") && table.contains("All costs"), "{table}");
    all.insert(LIST.into(), table.clone().into_bytes());
    let file = package(&all);

    let mut doc = open(&file);
    assert!(save(&doc) == file);
    set(&mut doc, "Data!B1", "Price");
    let named = table.replace("name=\"Cost\"", "name=\"Price\"");
    assert_eq!(text(&parts(&save(&doc)), LIST), named);
    run(&mut doc, "sheet.activate", json!({"sheet": "Data"}));
    run(&mut doc, "table.resize", json!({"table": "Costs", "range": "A1:B4"}));
    assert_eq!(text(&parts(&save(&doc)), LIST), named.replace("A1:B3", "A1:B4").replace("<sortState ref=\"A2:B3\"/>", ""), "sorted no more");
    // With another column nothing holds by its place.
    run(&mut doc, "table.resize", json!({"table": "Costs", "range": "A1:C4"}));
    let after = text(&parts(&save(&doc)), LIST);
    assert!(after.contains("own:id") && after.contains("All costs") && !after.contains("own:unit") && after.contains("count=\"3\""), "{after}");
}

/// A filter's condition on dates is the file's own until somebody changes it, and gone once it is taken
/// away: in the sheet's filter and in a table's.
#[test]
fn a_filter_by_date_is_kept_changed_and_taken_away() {
    const BUTTONS: &str = "<autoFilter ref=\"A1:B3\"/>";
    const MONTH: &str = "<dynamicFilter type=\"M12\" val=\"1\" maxVal=\"2\"/>";
    const DAYS: &str = "<filters><dateGroupItem year=\"2026\" month=\"12\" dateTimeGrouping=\"month\"/></filters>";
    for (command, folder) in [("data.filter", "xl/worksheets/"), ("table.insert", "xl/tables/")] {
        let mut doc = SheetDocument::create(NAME, 0, 0).unwrap();
        for (cell, input) in [("A1", "Item"), ("B1", "Paid"), ("A2", "Rent"), ("B2", "2026-12-01"), ("A3", "Food"), ("B3", "2026-11-02")] {
            set(&mut doc, cell, input);
        }
        run(&mut doc, command, json!({"range": "A1:B3"}));
        let plain = parts(&doc.save(Some(NAME)).unwrap());
        let place = plain.keys().find(|name| name.starts_with(folder)).unwrap().clone();
        assert!(text(&plain, &place).contains(BUTTONS), "{}", text(&plain, &place));
        for condition in [MONTH, DAYS] {
            let column = format!("<filterColumn colId=\"1\">{condition}</filterColumn>");
            let mut all = plain.clone();
            let filtered = text(&plain, &place).replace(BUTTONS, &format!("<autoFilter ref=\"A1:B3\">{column}</autoFilter>"));
            all.insert(place.clone(), filtered.into_bytes());
            let file = package(&all);

            let mut doc = open(&file);
            assert!(doc.check().iter().all(|told| told.code != "sheet.not-kept"), "it is read: {:?}", doc.check());
            assert!(save(&doc) == file);
            set(&mut doc, "D9", "beside");
            assert!(text(&parts(&save(&doc)), &place).contains(&column), "nobody changed it");
            run(&mut doc, "data.filterBy", json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": "thisYear"}}));
            let after = text(&parts(&save(&doc)), &place);
            assert!(after.contains("<dynamicFilter type=\"thisYear\"/>") && !after.contains(condition), "{after}");
            run(&mut doc, "data.filterBy", json!({"cell": "B1", "clear": true}));
            assert!(!text(&parts(&save(&doc)), &place).contains("filterColumn"));

            // Taken away at once, as it came from the file.
            let mut doc = open(&file);
            run(&mut doc, "data.clearFilter", json!({"cell": "B1"}));
            assert!(!text(&parts(&save(&doc)), &place).contains("filterColumn"));
        }
    }
}

/// The rows a filter by date hid in the file are its own: another condition hides those that it does
/// not hold for and shows the rest, and all of them show once it is taken away, in the open workbook,
/// in the file that is saved and in that file opened again.
#[test]
fn the_rows_that_a_filter_by_date_hides_go_by_its_condition() {
    const ROWS: [u32; 3] = [2, 3, 4];
    const BUTTONS: &str = "<autoFilter ref=\"A1:B4\"/>";
    let in_file = |bytes: &[u8]| -> Vec<u32> {
        let all = parts(bytes);
        let sheet = text(&all, "xl/worksheets/sheet1.xml");
        let row = |r: &u32| sheet.split_once(&format!("<row r=\"{r}\"")).and_then(|(_, rest)| rest.split_once('>')).unwrap().0;
        ROWS.into_iter().filter(|r| row(r).contains(" hidden=\"1\"")).collect()
    };
    let on_screen = |doc: &mut SheetDocument| -> Vec<u32> {
        let shows = |doc: &mut SheetDocument, r: u32| run(doc, "formula.evaluate", json!({"cell": "D1", "formula": format!("=SUBTOTAL(103,A{r})")}));
        ROWS.into_iter().filter(|r| shows(doc, *r).as_f64() == Some(0.0)).collect()
    };
    for (command, folder) in [("data.filter", "xl/worksheets/sheet"), ("table.insert", "xl/tables/table")] {
        let mut doc = SheetDocument::create(NAME, 0, 0).unwrap();
        for (cell, input) in [
            ("A1", "Item"),
            ("B1", "Paid"),
            ("A2", "Rent"),
            ("B2", "2026-12-01"),
            ("A3", "Food"),
            ("B3", "2026-11-02"),
            ("A4", "Heat"),
            ("B4", "2025-12-05"),
        ] {
            set(&mut doc, cell, input);
        }
        run(&mut doc, command, json!({"range": "A1:B4"}));
        let plain = parts(&doc.save(Some(NAME)).unwrap());
        let place = plain.keys().find(|name| name.starts_with(folder)).unwrap().clone();
        for (condition, hidden) in [
            ("<dynamicFilter type=\"M12\"/>", vec![3]),
            ("<filters><dateGroupItem year=\"2026\" month=\"12\" dateTimeGrouping=\"month\"/></filters>", vec![3, 4]),
        ] {
            let mut all = plain.clone();
            let mut change = |part: &str, from: &str, to: &str| {
                let was = text(&all, part);
                assert_eq!(was.matches(from).count(), 1, "{from}: {was}");
                all.insert(part.to_owned(), was.replace(from, to).into_bytes());
            };
            change(&place, BUTTONS, &format!("<autoFilter ref=\"A1:B4\"><filterColumn colId=\"1\">{condition}</filterColumn></autoFilter>"));
            for r in &hidden {
                change("xl/worksheets/sheet1.xml", &format!("<row r=\"{r}\""), &format!("<row r=\"{r}\" hidden=\"1\""));
            }
            let file = package(&all);
            let mut doc = open(&file);
            assert_eq!((on_screen(&mut doc), in_file(&save(&doc))), (hidden.clone(), hidden), "{command} {condition}");
            for (call, hidden) in [
                (json!({"cell": "B1", "criterion": {"kind": "timePeriod", "period": "november"}}), vec![2, 4]),
                (json!({"cell": "B1", "clear": true}), vec![]),
            ] {
                run(&mut doc, "data.filterBy", call.clone());
                let saved = save(&doc);
                let seen = (on_screen(&mut doc), in_file(&saved), on_screen(&mut open(&saved)));
                assert_eq!(seen, (hidden.clone(), hidden.clone(), hidden), "{command} {condition} {call}");
            }
        }
    }
}

/// The objects of a drawing are told apart by their numbers: one that comes, goes or moves leaves the
/// others as the file has them, and in the file's order.
#[test]
fn in_a_changed_drawing_the_rest_is_as_it_was() {
    const ART: &str = "xl/drawings/art1.xml";
    let mut all = parts(&foreign());
    let drawing = text(&all, ART);
    let (head, rest) = drawing.split_at(drawing.find("<xdr:twoCellAnchor").unwrap());
    let (picture, rest) = rest.split_at(rest.rfind("<xdr:twoCellAnchor").unwrap());
    let (chart, tail) = rest.split_at(rest.find("<!-- by hand -->").unwrap());
    let head = head.replace("<xdr:wsDr ", "<xdr:wsDr xmlns:own=\"urn:example\" own:id=\"8\" ");
    let chart = chart
        .replace("name=\"Chart 2\"", "name=\"Costs by hand\" own:by=\"hand\"")
        .replace("<xdr:clientData/>", "<xdr:clientData fPrintsWithSheet=\"0\"/>");
    let picture = picture.replace("name=\"Picture 1\"", "name=\"Harbour\" title=\"Red\"").replace("<a:stretch>", "<a:srcRect/><a:stretch>");
    for (piece, known) in [(&chart, "own:by"), (&chart, "fPrints"), (&picture, "title="), (&picture, "srcRect")] {
        assert!(piece.contains(known), "{known}: {piece}");
    }
    all.insert(ART.into(), format!("{head}{chart}{picture}{tail}").into_bytes());
    let file = package(&all);

    let mut doc = open(&file);
    assert!(save(&doc) == file);
    run(&mut doc, "image.insert", json!({"base64": RED, "mime": "image/png", "at": "Data!H9"}));
    let after = text(&parts(&save(&doc)), ART);
    let new = after.strip_prefix(&format!("{head}{chart}{picture}")).and_then(|rest| rest.strip_suffix(tail)).unwrap_or_else(|| panic!("{after}"));
    assert_eq!((new.matches("<xdr:pic>").count(), new.matches("Anchor").count()), (1, 2), "{new}");
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(text(&parts(&save(&doc)), ART), text(&all, ART));
    run(&mut doc, "sheet.activate", json!({"sheet": "Data"}));
    run(&mut doc, "object.delete", json!({"kind": "image", "id": 3}));
    assert_eq!(text(&parts(&save(&doc)), ART), format!("{head}{chart}{tail}"));

    let mut doc = open(&file);
    run(&mut doc, "sheet.activate", json!({"sheet": "Data"}));
    run(&mut doc, "object.move", json!({"kind": "chart", "id": 2, "dx": 64, "dy": 40}));
    let after = text(&parts(&save(&doc)), ART);
    assert!(after.contains(&picture) && !after.contains(&chart), "{after}");
    assert!(after.contains("name=\"Costs by hand\" own:by=\"hand\"") && after.contains("fPrintsWithSheet=\"0\""), "{after}");
}

/// Cells written and cleared again, and a row deleted below the others: the sheets are as they were,
/// and their rows and cells are not the ones a reader of the file would number, so the file says
/// which they are and nothing else in it changes.
#[test]
fn an_edit_that_leaves_the_sheets_as_they_were_adds_the_ids_alone() {
    let file = foreign();
    let mut doc = open(&file);
    run(&mut doc, "range.setValues", json!({"range": "Bold!X1:Y3", "values": [[1, 2], [3, 4], [5, 6]]}));
    run(&mut doc, "edit.clearContents", json!({"range": "Bold!X1:Y3"}));
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), Vec::<String>::new());
    let ids = text(&parts(&saved), "xl/kition/identities.json");
    assert!(ids.contains("\"X2\""), "{ids}");
    // They are in the file now: saved again it is the same one.
    doc.mark_saved();
    assert!(save(&doc) == saved);
    assert!(save(&open(&saved)) == saved, "opened and saved");
}

/// The other sheets say their words and their looks by number: a new text and a new format get new
/// numbers, and none of the file's changes.
#[test]
fn a_new_text_and_a_new_format_are_added_and_the_others_keep_their_numbers() {
    let file = foreign();
    let mut doc = open(&file);
    set(&mut doc, "Words!A1", "Quay");
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), [STRINGS, "xl/worksheets/tab2.xml"]);
    let (before, after) = (parts(&file), parts(&saved));
    let strings = text(&after, STRINGS);
    assert!(strings.contains("Quay") && strings.contains("<si><t>No cell says this</t><phoneticPr fontId=\"0\"/></si>"), "{strings}");
    assert!(!strings.contains("Harbour"), "a text that was taken out is not left in the file: {strings}");
    assert!(strings.find("Total") < strings.find("Quay"), "at the end: {strings}");
    let count = |text: &str| text.matches("<si").count();
    assert_eq!(count(&strings), count(&text(&before, STRINGS)) + 1);
    assert_eq!(cells(&saved, &["Words!A1", "Words!A2", "Data!A1", "Data!A3", "Bold!A1"]), ["Quay", "Rent", "Item", "Food", "Total"]);

    let mut doc = open(&file);
    run(&mut doc, "format.italic", json!({"range": "Words!A2", "italic": true}));
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), [STYLES, "xl/worksheets/tab2.xml"]);
    let mut again = open(&saved);
    let style = |doc: &mut SheetDocument, cell: &str| run(doc, "cell.get", json!({"cell": cell}))["style"]["font"].clone();
    assert_eq!((style(&mut again, "Words!A2")["italic"].clone(), style(&mut again, "Bold!A1")["bold"].clone()), (json!(true), json!(true)));
    assert_ne!(style(&mut again, "Words!A1")["italic"], json!(true));
}

#[test]
fn sheets_keep_their_parts_when_others_go_come_or_move() {
    let file = foreign();
    let list = ["[Content_Types].xml", "docProps/app.xml", "xl/_rels/workbook.xml.rels", "xl/workbook.xml"];
    let but = |mut changed: Vec<String>| {
        changed.retain(|name| !list.contains(&name.as_str()));
        changed
    };

    // The second goes: its part does with its notes, and the others are the parts they were.
    let mut doc = open(&file);
    run(&mut doc, "sheet.delete", json!({"sheet": "Words"}));
    let saved = save(&doc);
    let (differ, gone, new) = differences(&file, &saved);
    assert_eq!(but(differ), [STRINGS], "what only that sheet said is gone");
    assert!(gone.iter().any(|name| name == "xl/worksheets/tab2.xml") && gone.iter().any(|name| name.contains("comments")), "{gone:?}");
    assert_eq!(new, Vec::<String>::new());
    assert!(!text(&parts(&saved), "[Content_Types].xml").contains("tab2.xml"));
    assert_eq!(cells(&saved, &["Data!A2", "Sums!A1", "Bold!A1"]), [json!("Rent"), json!(1650.0), json!("Total")]);
    // Taken back, the file is the one it was.
    run(&mut doc, "edit.undo", json!({}));
    assert!(save(&doc) == file, "{:?}", differences(&file, &save(&doc)));

    // A new one in its place is another part under that name, which has nothing of the old.
    let mut doc = open(&file);
    run(&mut doc, "sheet.delete", json!({"sheet": "Words"}));
    run(&mut doc, "sheet.insert", json!({"name": "Other"}));
    set(&mut doc, "Other!A1", "9");
    let saved = save(&doc);
    assert_eq!(cells(&saved, &["Other!A1", "Data!A2", "Sums!A1", "Bold!A1"]), [json!(9.0), json!("Rent"), json!(1650.0), json!("Total")]);
    assert!(!parts(&saved).values().any(|data| String::from_utf8_lossy(data).contains("Harbour")), "nothing of it is left");

    // One more is a part of its own.
    let mut doc = open(&file);
    run(&mut doc, "sheet.insert", json!({"name": "More", "before": 0}));
    let saved = save(&doc);
    let (differ, gone, new) = differences(&file, &saved);
    assert_eq!(but(differ), ["xl/worksheets/tab4.xml"], "the sheet that was shown is not the one shown now");
    assert_eq!((gone.len(), new.len()), (0, 1), "{gone:?} {new:?}");
    assert_eq!(cells(&saved, &["Words!A1", "Sums!A1"]), [json!("Harbour"), json!(1650.0)]);
    assert!(text(&parts(&saved), "xl/_rels/workbook.xml.rels").contains("own/state.xml"), "what the workbook leads to beside");
}

#[test]
fn a_new_name_of_a_sheet_reaches_what_names_it() {
    let file = foreign();
    let mut doc = open(&file);
    run(&mut doc, "sheet.rename", json!({"sheet": "Data", "name": "Costs of May"}));
    let saved = save(&doc);
    let changed = changed(&file, &saved);
    assert!(changed.contains(&"xl/worksheets/tab3.xml".to_owned()) && changed.contains(&"xl/charts/graph1.xml".to_owned()), "{changed:?}");
    assert!(!changed.iter().any(|name| ["xl/worksheets/tab2.xml", "xl/worksheets/tab4.xml", STYLES].contains(&name.as_str())), "{changed:?}");
    assert_eq!(cells(&saved, &["'Costs of May'!A2", "Sums!A1"]), [json!("Rent"), json!(1650.0)]);
}

#[test]
fn a_save_that_did_not_reach_the_file_is_no_file() {
    let file = foreign();
    let mut doc = open(&file);
    set(&mut doc, "Words!A1", "Quay");
    // Given to the host, which could not write it: the next save is over the file still.
    assert_eq!(changed(&file, &save(&doc)), [STRINGS, "xl/worksheets/tab2.xml"]);
    run(&mut doc, "edit.undo", json!({}));
    assert!(save(&doc) == file);

    // Written: the next is over the new one, which has all the first had.
    set(&mut doc, "Words!A1", "Quay");
    let first = save(&doc);
    doc.mark_saved();
    assert!(save(&doc) == first, "saved again with nothing changed");
    set(&mut doc, "Bold!B1", "5");
    let second = save(&doc);
    assert_eq!(changed(&first, &second), ["xl/worksheets/tab4.xml"]);
    doc.mark_saved();
    run(&mut doc, "edit.undo", json!({}));
    set(&mut doc, "Bold!A2", "Harbour");
    let third = save(&doc);
    assert_eq!(cells(&third, &["Words!A1", "Bold!A1", "Bold!A2", "Bold!B1"]), [json!("Quay"), json!("Total"), json!("Harbour"), json!(null)]);
}

#[test]
fn a_template_of_a_workbook_has_its_sheets_as_they_were() {
    let file = foreign();
    let saved = open(&file).save(Some("Book.xltx")).unwrap();
    let (mut differ, gone, new) = differences(&file, &saved);
    differ.retain(|name| !["[Content_Types].xml", "xl/workbook.xml", "xl/_rels/workbook.xml.rels"].contains(&name.as_str()));
    assert_eq!((differ, gone, new), (vec![], vec![], vec![]));
    assert!(text(&parts(&saved), "[Content_Types].xml").contains("spreadsheetml.template.main+xml"));
}

/// As Kition Desktop opens a file it has seen before: with the KDM state stored beside it.
#[test]
fn a_file_opened_with_its_kdm_state_is_saved_over_it() {
    let file = foreign();
    let mut first = open(&file);
    let (snapshot, blobs) = (first.snapshot().unwrap(), first.blobs().unwrap());
    for unchanged in [true, false] {
        let mut doc = SheetDocument::open_with_kdm_state_keeping(NAME, &file, &snapshot, &blobs, unchanged).unwrap();
        assert!(save(&doc) == file, "nothing changed ({unchanged}): {:?}", differences(&file, &save(&doc)));
        set(&mut doc, "Words!C4", "7");
        assert_eq!(changed(&file, &save(&doc)), ["xl/worksheets/tab2.xml"], "file unchanged: {unchanged}");
    }
    // Changed by another program since: that file is the one saved over.
    let mut other = open(&file);
    set(&mut other, "Bold!B1", "5");
    let newer = save(&other);
    let mut doc = SheetDocument::open_with_kdm_state_keeping(NAME, &newer, &snapshot, &blobs, false).unwrap();
    set(&mut doc, "Words!C4", "7");
    let saved = save(&doc);
    assert_eq!(changed(&newer, &saved), ["xl/worksheets/tab2.xml"]);
    assert_eq!(cells(&saved, &["Bold!B1", "Words!C4"]), [json!(5.0), json!(7.0)]);
}

/// The file does not say that a filter hid its rows, and the KDM state does: what Sheet does not show of the
/// file stays all the same.
#[test]
fn a_file_with_filtered_rows_keeps_what_sheet_does_not_show_beside_its_kdm_state() {
    const TAB: &str = "xl/worksheets/sheet1.xml";
    const VIEWS: &str = "<customSheetViews><customSheetView guid=\"{5E8C1A2B-0000-4000-8000-000000000001}\"/></customSheetViews>";
    let mut doc = SheetDocument::create(NAME, 0, 0).unwrap();
    run(&mut doc, "range.setValues", json!({"range": "A1", "values": [["State", "Cost"], ["Paid", 10], ["Void", 20]]}));
    run(&mut doc, "range.setValues", json!({"range": "D1", "values": [["State"], ["Paid"]]}));
    // A result that hangs on what hid a row.
    set(&mut doc, "F1", "=SUBTOTAL(9,B2:B3)");
    let mut with_views = parts(&save(&doc));
    let sheet = text(&with_views, TAB).replace("<pageMargins", &format!("{VIEWS}<pageMargins"));
    with_views.insert(TAB.to_owned(), sheet.into_bytes());
    let filters: [(&str, Value); 2] =
        [("data.advancedFilter", json!({"range": "A1:B3", "criteria": "D1:D2"})), ("data.filterBy", json!({"column": "A", "values": ["Paid"]}))];
    for (command, params) in filters {
        let mut first = open(&package(&with_views));
        if command == "data.filterBy" {
            run(&mut first, "data.filter", json!({"range": "A1:B3"}));
        }
        run(&mut first, command, params);
        let file = save(&first);
        assert!(text(&parts(&file), TAB).contains(VIEWS), "{command}");
        // The KDM state holds what the file does, then a comment more.
        for more in [false, true] {
            if more {
                run(&mut first, "comment.add", json!({"cell": "A2", "body": "Which one?", "author": "user:ann", "name": "Ann"}));
            }
            let (snapshot, blobs) = (first.snapshot().unwrap(), first.blobs().unwrap());
            for unchanged in [true, false] {
                let mut doc = SheetDocument::open_with_kdm_state_keeping(NAME, &file, &snapshot, &blobs, unchanged).unwrap();
                assert!(more || save(&doc) == file, "{command}: nothing changed ({unchanged})");
                set(&mut doc, "B2", "12");
                assert!(text(&parts(&save(&doc)), TAB).contains(VIEWS), "{command}: a comment more: {more}, file unchanged: {unchanged}");
            }
        }
    }
}

/// The comments of someone who may only comment are in the KDM state and not in the file: whoever
/// saves the workbook next writes them into it.
#[test]
fn comments_the_file_has_not_yet_are_written() {
    let file = foreign();
    let mut commenter = open(&file);
    run(&mut commenter, "comment.add", json!({"cell": "Bold!A1", "body": "Which total?", "author": "user:ann", "name": "Ann"}));
    let (snapshot, blobs) = (commenter.snapshot().unwrap(), commenter.blobs().unwrap());
    let doc = SheetDocument::open_with_kdm_state_keeping(NAME, &file, &snapshot, &blobs, true).unwrap();
    let saved = save(&doc);
    let (differ, gone, new) = differences(&file, &saved);
    assert_eq!(gone, Vec::<String>::new());
    assert!(new.iter().any(|name| name.starts_with("xl/threadedComments/")), "{new:?}");
    assert!(differ.contains(&"xl/worksheets/tab4.xml".to_owned()), "{differ:?}");
    for part in ["xl/worksheets/tab1.xml", "xl/worksheets/tab2.xml", "xl/worksheets/tab3.xml", "xl/charts/graph1.xml", STRINGS, STYLES] {
        assert!(!differ.iter().any(|name| name == part), "{part} is as it was");
    }
    let said = run(&mut open(&saved), "comment.list", json!({}));
    assert!(said.to_string().contains("Which total?"), "{said}");
}

/// A file read again while it is open is the one saved over from then on.
#[test]
fn a_file_read_again_is_saved_over() {
    let file = foreign();
    let mut doc = open(&file);
    doc.version().unwrap();
    let mut other = open(&file);
    set(&mut other, "Bold!B1", "5");
    let newer = save(&other);
    let fresh = open(&newer);
    assert_eq!(doc.reconcile_reread(&fresh), Ok(true));
    assert!(save(&doc) == newer, "read again and saved: {:?}", differences(&newer, &save(&doc)));
    set(&mut doc, "Words!C4", "7");
    assert_eq!(changed(&newer, &save(&doc)), ["xl/worksheets/tab2.xml"]);
}

/// A new workbook made from a file has its sheets as they are, and nothing of the file's past: not
/// what was said about its cells either.
#[test]
fn a_new_workbook_from_a_file_has_its_sheets_as_they_were() {
    let file = foreign();
    let params = serde_json::from_value(json!({"now": "2026-12-26T10:00:00Z"})).unwrap();
    let made = SheetDocument::instantiate_format(&file, "xlsx", &params).unwrap().bytes;
    let (differ, gone, new) = differences(&file, &made);
    assert!(gone.iter().all(|name| name.contains("comments") || name.contains("vmlDrawing") || name.contains("tab2.xml.rels")), "{gone:?}");
    assert_eq!((gone.len(), new), (3, vec![]));
    let of_the_file = ["[Content_Types].xml", "xl/workbook.xml", "xl/_rels/workbook.xml.rels", "xl/worksheets/tab2.xml"];
    assert!(
        differ.iter().all(|name| name.starts_with("docProps/") || name.starts_with("_rels/") || of_the_file.contains(&name.as_str())),
        "{differ:?}"
    );
    let made = parts(&made);
    assert!(text(&made, "docProps/core.xml").contains("2026-12-26T10:00:00Z"));
    assert!(!text(&made, "docProps/app.xml").contains("R. Lee"), "what the file's properties said besides stays behind");
}
