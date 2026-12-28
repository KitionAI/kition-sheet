//! File differences import atomically into the retained model.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::json;

#[test]
fn premise_fork_retains_the_format_painter_snapshot() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({"cell":"B2","input":"destination"})).unwrap();
    doc.execute("format.bold", json!({"range":"A1","bold":true})).unwrap();
    doc.execute("select.set", json!({"range":"A1"})).unwrap();
    doc.execute("edit.formatPainter", json!({"sticky":true})).unwrap();
    doc.version().unwrap();
    let mut fork = doc.fork_for_premises().unwrap();
    for target in [&mut doc, &mut fork] {
        target.execute("edit.formatPainter", json!({"apply":"B2"})).unwrap();
        let (wb, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &target.save(None).unwrap()).unwrap();
        let at = kition_sheet_engine::core::CellRef::new(1, 1);
        assert!(wb.styles.get(wb.sheets[0].style_id(at)).font.bold, "the retained painter source must format B2");
    }
    assert_eq!(doc.save(Some("Book.json")).unwrap(), fork.save(Some("Book.json")).unwrap());
}

#[test]
fn axis_content_regions_compare_stored_and_derived_fields() {
    for (command, params) in [("row.setHeight", json!({"rows":"3","height":30})), ("row.autofitHeight", json!({"rows":"3"}))] {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        doc.execute("cell.set", json!({"cell":"B3","input":"before"})).unwrap();
        doc.version().unwrap();
        let held = doc.under_step(command, &params, &Default::default()).unwrap().unwrap();
        let content = held.content.iter().find(|content| content.region["axis"].as_str().is_some_and(|id| id.starts_with("row:"))).unwrap();
        let before = doc.derived(std::slice::from_ref(&content.id), &["contents".into()]).unwrap();
        let before = before.iter().find(|value| value.id == content.id).unwrap().values["contents"].clone();
        let complete = doc.derived(&[], &[]).unwrap();
        assert_eq!(
            before,
            complete.iter().find(|value| value.id == content.id).unwrap().values["contents"],
            "targeted and complete axis facts agree"
        );
        if command == "row.setHeight" {
            doc.execute("row.setHeight", json!({"rows":"3","height":45})).unwrap();
        } else {
            doc.execute("cell.set", json!({"cell":"B3","input":"after\nnew line"})).unwrap();
        }
        assert_eq!(
            doc.content_at(&kition_kit::ContentAsk { premise: content.clone(), before, step: Default::default() }, &NoBlobs).unwrap(),
            Some(true),
            "{command}: {content:?}"
        );
    }
}

struct NoBlobs;
impl kition_kit::HistoricalBlobs for NoBlobs {
    fn read(&self, _hash: &str, _offset: usize, _length: usize) -> Result<Vec<u8>, String> {
        Err("axis facts do not read blobs".into())
    }
}

#[test]
fn historical_logical_coverage_does_not_turn_padding_into_a_relocation() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({"cell":"B3","input":"7"})).unwrap();
    doc.version().unwrap();
    let all = doc.derived(&[], &[]).unwrap();
    let unique: std::collections::BTreeSet<_> = all.iter().map(|value| value.id.to_string()).collect();
    assert_eq!(unique.len(), all.len(), "each object's derived facts must occupy one record");
    assert!(all.iter().find(|value| value.id == "sheet:1").unwrap().values.contains_key("axisOrder"));
    let values = doc.derived(&[json!("sheet:1")], &["axisOrder".into()]).unwrap();
    let before = values.iter().find(|value| value.id == "sheet:1").unwrap().values["axisOrder"].clone();
    assert_eq!(before, json!({"rows":{},"columns":{}}), "padding is the implicit identity order");
    let mut fresh = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    fresh.execute("cell.set", json!({"cell":"Z20","input":"outside"})).unwrap();
    let fresh = SheetDocument::open("Book.xlsx", &fresh.save(None).unwrap()).unwrap();
    doc.reconcile_reread(&fresh).unwrap();
    let params = json!({"cell":"H5","input":"agent"});
    let now = doc.under_step("cell.set", &params, &Default::default()).unwrap().unwrap();
    let covered = doc
        .covered(
            "cell.set",
            &params,
            &[kition_kit::CoveredAsk {
                id: json!("sheet:1"),
                before: serde_json::Map::from_iter([("~axisOrder".into(), before)]),
                ..Default::default()
            }],
        )
        .unwrap()
        .unwrap();
    assert_eq!(covered.under, now.objects);
}

#[test]
fn reread_imports_new_referenced_objects() {
    for (command, params) in [
        ("table.insert", json!({"range":"Z20:AA22","name":"ReceiptTable","header":true})),
        ("format.bold", json!({"range":"B7","bold":true})),
        ("name.define", json!({"name":"Rate","refersTo":"0.2"})),
    ] {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        doc.execute("cell.set", json!({"cell":"B7","input":"7"})).unwrap();
        doc.version().unwrap();
        let mut fresh = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        fresh.execute(command, params).unwrap();
        let fresh = SheetDocument::open("Book.xlsx", &fresh.save(None).unwrap()).unwrap();
        assert!(doc.reconcile_reread(&fresh).unwrap_or_else(|error| panic!("{command}: {error}")));
        let (saved, _) = kition_sheet_engine::io::open_bytes("Book.xlsx", &doc.save(None).unwrap()).unwrap();
        assert_eq!(saved.sheets[0].value(kition_sheet_engine::core::CellRef::new(6, 1)), kition_sheet_engine::core::Value::Number(7.0));
        match command {
            "table.insert" => assert_eq!(saved.sheets[0].tables[0].name, "ReceiptTable"),
            "format.bold" => assert!(saved.styles.get(saved.sheets[0].style_id(kition_sheet_engine::core::CellRef::new(6, 1))).font.bold),
            "name.define" => assert!(saved.names.iter().any(|name| name.name == "Rate")),
            _ => panic!("unreviewed fixture"),
        }
    }
}

#[test]
fn reread_refuses_a_deleted_active_sheet_without_mutating_the_retained_document() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("sheet.insert", json!({"name":"Active"})).unwrap();
    doc.version().unwrap();
    let mut fresh = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    fresh.execute("sheet.delete", json!({"sheet":"Active"})).unwrap();
    let fresh = SheetDocument::open("Book.xlsx", &fresh.save(None).unwrap()).unwrap();
    let before = doc.save(Some("Book.json")).unwrap();
    assert_eq!(doc.reconcile_reread(&fresh).unwrap_err(), "deleted active sheet");
    assert_eq!(doc.save(Some("Book.json")).unwrap(), before);
}

/// A format set on every column to the last one is on 16,384 lines: they share one entry of
/// `contents`, and a line on its own has the same values as among all of them.
#[test]
fn a_format_on_every_column_is_held_once() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("cell.set", json!({"cell":"G3","input":"one"})).unwrap();
    doc.execute("format.bold", json!({"range":"E:XFD","bold":true})).unwrap();
    doc.execute("column.setWidth", json!({"cols":"J","width":90})).unwrap();
    let mut doc = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    doc.version().unwrap();
    let all = doc.derived(&[], &[]).unwrap();
    let contents = &all.iter().find(|value| value.id == "axis:all").unwrap().values["contents"];
    let (lines, held) = (contents["lines"].as_object().unwrap(), contents["held"].as_array().unwrap());
    assert!(lines.len() > 16_000, "every column has a format: {}", lines.len());
    assert!(held.len() < 40, "columns alike share what they hold: {}", held.len());
    let fields = |id: &str| held[usize::try_from(lines[id].as_u64().unwrap()).unwrap()].as_object().unwrap();
    let columns: Vec<_> = all.iter().filter(|value| value.id.as_str().is_some_and(|id| id.starts_with("column:"))).collect();
    let mut kinds = std::collections::BTreeSet::new();
    for column in &columns {
        let Some(id) = column.id.as_str().filter(|id| lines.contains_key(*id)) else { continue };
        for (name, value) in &column.values {
            assert_eq!(fields(id)[&format!("~{name}")], *value, "{id} {name}");
        }
        // The first of each kind, computed alone, has the values it has among the others.
        if kinds.insert(column.values["layout"].to_string()) {
            let alone = doc.derived(std::slice::from_ref(&column.id), &[]).unwrap();
            let alone = alone.iter().find(|value| value.id == column.id).unwrap();
            for name in ["layout", "style", "outline", "hidden", "insertFormat"] {
                assert_eq!(alone.values[name], column.values[name], "{id} {name}");
            }
        }
    }
    assert!((3..12).contains(&kinds.len()), "plain, with a cell and wider columns differ: {kinds:?}");
}

/// Another program writes the file, and it is read again: a thread without a cell, which no `.xlsx`
/// has a place for, stays with its answers, and so do the comments of a workbook whose file gives none.
// regressions/issue-comment-of-deleted-cells
#[test]
fn what_the_file_cannot_say_stays_when_it_is_read_again() {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({"range":"A1:B5","values":[["Region","Sales"],["North",10],["South",20],["East",42],["West",40]]})).unwrap();
    let thread = doc.execute("comment.add", json!({"anchor":{"label":"Sheet1!B4"},"body":"Is this right?","author":"Ann"})).unwrap()["id"].clone();
    doc.execute("comment.reply", json!({"id":thread,"body":"Yes","author":"Bo"})).unwrap();
    doc.version().unwrap();
    doc.execute("row.delete", json!({"rows":"4:4"})).unwrap();
    let listed = doc.execute("comment.list", json!({})).unwrap();
    assert_eq!((&listed[0]["id"], &listed[0]["orphaned"]), (&thread, &json!(true)));
    let mut other = SheetDocument::open("Book.xlsx", &doc.save(None).unwrap()).unwrap();
    other.execute("cell.set", json!({"cell":"A1","input":"Theirs"})).unwrap();
    let fresh = SheetDocument::open("Book.xlsx", &other.save(None).unwrap()).unwrap();
    assert!(doc.reconcile_reread(&fresh).unwrap());
    assert_eq!(doc.execute("cell.get", json!({"cell":"A1"})).unwrap()["value"], json!("Theirs"));
    assert_eq!(doc.execute("comment.list", json!({})).unwrap(), listed);
    // Read again a second time, and answered.
    assert!(doc.reconcile_reread(&fresh).unwrap());
    doc.execute("comment.reply", json!({"id":thread,"body":"It was East's","author":"Ann"})).unwrap();
    let listed = doc.execute("comment.list", json!({})).unwrap();
    let bodies: Vec<&str> = listed[0]["comments"].as_array().unwrap().iter().filter_map(|comment| comment["body"].as_str()).collect();
    assert_eq!((listed.as_array().map(Vec::len), bodies), (Some(1), vec!["Is this right?", "Yes", "It was East's"]));

    let page = |sales: u32| {
        format!("<html><body><table><tr><td>Region</td><td>Sales</td></tr><tr><td>North</td><td>{sales}</td></tr></table></body></html>")
    };
    let mut doc = SheetDocument::open("Report.xls", page(10).as_bytes()).unwrap();
    doc.execute("comment.add", json!({"cell":"B2","body":"Is this right?","author":"Ann"})).unwrap();
    doc.version().unwrap();
    let listed = doc.execute("comment.list", json!({})).unwrap();
    assert!(doc.reconcile_reread(&SheetDocument::open("Report.xls", page(12).as_bytes()).unwrap()).unwrap());
    assert_eq!(doc.execute("cell.get", json!({"cell":"B2"})).unwrap()["value"].as_f64(), Some(12.0));
    let kept = doc.execute("comment.list", json!({})).unwrap();
    assert_eq!((&kept[0]["id"], &kept[0]["comments"]), (&listed[0]["id"], &listed[0]["comments"]), "{kept}");
}

/// The threads of `doc`: what each is on, whether that is no cell any more, and what is said in it.
fn said(doc: &mut SheetDocument) -> Vec<(String, bool, Vec<String>)> {
    let listed = doc.execute("comment.list", json!({})).unwrap();
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    let thread = |thread: &serde_json::Value| {
        let bodies = thread["comments"].as_array().unwrap().iter().map(|comment| text(&comment["body"])).collect();
        (text(&thread["anchor"]["label"]), thread["orphaned"] == json!(true), bodies)
    };
    listed.as_array().unwrap().iter().map(thread).collect()
}

/// A thread lost its cell here and was answered, while the file still has it on that cell, answered by
/// another: read again, the thread is on its cell with what both wrote, and what the file lacks is unsaved.
// regressions/issue-answer-to-a-lost-thread
#[test]
fn an_answer_the_file_lacks_stays_in_a_thread_that_it_has() {
    let mut first = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    first
        .execute("range.setValues", json!({"range":"A1:B5","values":[["Region","Sales"],["North",10],["South",20],["East",42],["West",40]]}))
        .unwrap();
    let thread = first.execute("comment.add", json!({"anchor":{"label":"Sheet1!B4"},"body":"Is this right?","author":"Ann"})).unwrap()["id"].clone();
    first.execute("comment.reply", json!({"id":thread,"body":"Yes","author":"Bo"})).unwrap();
    let file = first.save(None).unwrap();
    for opener_deleted in [false, true] {
        let mut doc = SheetDocument::open("Book.xlsx", &file).unwrap();
        doc.version().unwrap();
        doc.execute("row.delete", json!({"rows":"4:4"})).unwrap();
        doc.execute("comment.reply", json!({"id":thread,"body":"It was East's","author":"Ann"})).unwrap();
        if opener_deleted {
            let opener = doc.execute("comment.list", json!({})).unwrap()[0]["comments"][0]["id"].clone();
            doc.execute("comment.delete", json!({"id":opener})).unwrap();
        }
        assert!(said(&mut doc)[0].1, "{:?}", said(&mut doc));
        // An edit elsewhere, by somebody whose workbook has the thread on its cell.
        let mut other = SheetDocument::open("Book.xlsx", &file).unwrap();
        other.execute("cell.set", json!({"cell":"A1","input":"Theirs"})).unwrap();
        other.execute("comment.reply", json!({"id":thread,"body":"Ask Cy","author":"Bo"})).unwrap();
        let fresh = SheetDocument::open("Book.xlsx", &other.save(None).unwrap()).unwrap();
        assert!(doc.reconcile_reread(&fresh).unwrap());
        assert_eq!(doc.execute("cell.get", json!({"cell":"B4"})).unwrap()["value"].as_f64(), Some(42.0));
        let all = |doc: &mut SheetDocument| {
            let threads = said(doc);
            let [(at, orphaned, bodies)] = threads.as_slice() else { panic!("one thread: {threads:?}") };
            assert_eq!((at.as_str(), *orphaned, &bodies[..2]), ("Sheet1!B4", false, &["Is this right?".to_owned(), "Yes".to_owned()][..]));
            // The last two were written in the same second.
            let mut rest = bodies[2..].to_vec();
            rest.sort();
            assert_eq!(rest, ["Ask Cy", "It was East's"]);
        };
        all(&mut doc);
        assert_eq!(doc.execute("comment.list", json!({})).unwrap()[0]["id"], thread);
        assert!(doc.dirty(), "the file lacks an answer");
        // Read again before it is saved, by somebody else's edit of that file: the answer is in no file yet.
        let mut other = SheetDocument::open("Book.xlsx", &other.save(None).unwrap()).unwrap();
        other.execute("cell.set", json!({"cell":"A2","input":"Theirs too"})).unwrap();
        assert!(doc.reconcile_reread(&SheetDocument::open("Book.xlsx", &other.save(None).unwrap()).unwrap()).unwrap());
        assert_eq!(doc.execute("cell.get", json!({"cell":"A2"})).unwrap()["value"], "Theirs too");
        all(&mut doc);
        assert!(doc.dirty(), "the file still lacks an answer");
        let saved = doc.save(None).unwrap();
        doc.mark_saved();
        assert!(!doc.dirty());
        all(&mut SheetDocument::open("Book.xlsx", &saved).unwrap());
        assert!(doc.reconcile_reread(&SheetDocument::open("Book.xlsx", &saved).unwrap()).unwrap());
        all(&mut doc);
        assert!(!doc.dirty(), "the file has all of it");
    }
}

/// An `.ods` file whose sheets each hold one word, in A1.
fn ods(sheets: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let table = |(name, word): &(&str, &str)| {
        let cell = format!("<table:table-cell office:value-type=\"string\"><text:p>{word}</text:p></table:table-cell>");
        format!("<table:table table:name=\"{name}\"><table:table-row>{cell}</table:table-row></table:table>")
    };
    let ns = "urn:oasis:names:tc:opendocument:xmlns";
    let content = format!(
        "<?xml version=\"1.0\"?><office:document-content xmlns:office=\"{ns}:office:1.0\" xmlns:table=\"{ns}:table:1.0\" xmlns:text=\"{ns}:text:1.0\"><office:body><office:spreadsheet>{}</office:spreadsheet></office:body></office:document-content>",
        sheets.iter().map(table).collect::<String>()
    );
    let mime = "application/vnd.oasis.opendocument.spreadsheet";
    let entry = |path: &str, kind: &str| format!("<manifest:file-entry manifest:full-path=\"{path}\" manifest:media-type=\"{kind}\"/>");
    let manifest = format!(
        "<manifest:manifest xmlns:manifest=\"{ns}:manifest:1.0\">{}{}</manifest:manifest>",
        entry("/", mime),
        entry("content.xml", "text/xml")
    );
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in [("mimetype", mime), ("META-INF/manifest.xml", &manifest), ("content.xml", &content)] {
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(data.as_bytes()).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// A file that has no place for comments, nor for which sheet one is: the comments stay on the sheet that
/// has the name, wherever it stands now, and those of a sheet that is there no more are on no cell.
// regressions/issue-comments-on-their-sheet
#[test]
fn the_comments_of_a_file_without_a_place_for_them_stay_on_their_sheet() {
    let mut doc = SheetDocument::open("Book.ods", &ods(&[("Plan", "one"), ("Actual", "two")])).unwrap();
    doc.execute("comment.add", json!({"anchor":{"label":"Plan!A1"},"body":"Of the plan","author":"Ann"})).unwrap();
    doc.execute("comment.add", json!({"anchor":{"label":"Actual!A1"},"body":"Of what was","author":"Ann"})).unwrap();
    doc.execute("comment.addNote", json!({"cell":"Plan!B2","body":"A note"})).unwrap();
    doc.version().unwrap();
    let on = |label: &str, orphaned: bool, body: &str| (label.to_owned(), orphaned, vec![body.to_owned()]);
    let sorted = |doc: &mut SheetDocument| {
        let mut all = said(doc);
        all.sort();
        all
    };
    let read = |doc: &mut SheetDocument, sheets: &[(&str, &str)]| {
        assert!(doc.reconcile_reread(&SheetDocument::open("Book.ods", &ods(sheets)).unwrap()).unwrap());
        sorted(doc)
    };
    // The two changed places.
    let all = [on("Actual!A1", false, "Of what was"), on("Plan!A1", false, "Of the plan"), on("Plan!B2", false, "A note")];
    assert_eq!(read(&mut doc, &[("Actual", "two"), ("Plan", "one")]), all);
    // One is gone, and there is another one.
    let left = [on("Actual!A1", false, "Of what was"), on("Plan!A1", true, "Of the plan"), on("Plan!B2", true, "A note")];
    assert_eq!(read(&mut doc, &[("Actual", "two"), ("Next", "three")]), left);
    assert_eq!(read(&mut doc, &[("Next", "three"), ("Actual", "two")]), left, "and again");
    // The same where the file is opened beside what was stored for it.
    let mut doc = SheetDocument::open("Book.ods", &ods(&[("Plan", "one"), ("Actual", "two")])).unwrap();
    doc.execute("comment.add", json!({"anchor":{"label":"Actual!A1"},"body":"Of what was","author":"Ann"})).unwrap();
    let (stored, blobs) = (doc.snapshot().unwrap(), doc.blobs().unwrap());
    let mut again = SheetDocument::open_with_kdm_state("Book.ods", &ods(&[("Actual", "two")]), &stored, &blobs).unwrap();
    assert_eq!(sorted(&mut again), [on("Actual!A1", false, "Of what was")]);
}

#[test]
fn a_sort_checks_links_only_in_its_body() {
    for (orientation, header) in [("rows", "B1"), ("columns", "A2")] {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        for cell in ["B2", "D4", header] {
            doc.execute("link.insert", json!({"cell":cell, "target":"https://example.com/old"})).unwrap();
        }
        doc.version().unwrap();
        let params = json!({"range":"A1:C3","header":true,"orientation":orientation,"keys":[{"column":"B","row":2}]});
        let held = doc.under_step("data.sort", &params, &Default::default()).unwrap().unwrap();
        let premise = held.content.iter().find(|p| p.field == "~sortObjects").unwrap();
        assert!(!held.premises.iter().any(|p| p.fields.iter().flatten().any(|f| f == "~sortObjects")));
        let old = doc.derived(std::slice::from_ref(&premise.id), &["sortObjects".into()]).unwrap();
        let before = old.iter().find(|v| v.id == premise.id).unwrap().values["sortObjects"].clone();
        let ask = kition_kit::ContentAsk { premise: premise.clone(), before, step: Default::default() };
        for (cell, conflict) in [("D4", false), (header, false), ("B2", true)] {
            doc.execute("link.insert", json!({"cell":cell, "target":"https://example.com/new"})).unwrap();
            assert_eq!(doc.content_at(&ask, &NoBlobs).unwrap(), Some(conflict), "{orientation} {cell}");
        }
    }
}
