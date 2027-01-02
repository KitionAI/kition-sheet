//! What the editor's field panel reads: the pivot table the active cell is in (`inspect().pivotInfo`),
//! every item of a field (`editor.pivotItems`); and a field taken out leaves every box it is in.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_kit::KitDocument;
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

/// A workbook of `Sheet1!A1:C5`, with one pivot table at `H3` (rows by region) and one at `L20` (columns by product).
fn two_pivots() -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    let rows = [["Region", "Product", "Amount"], ["North", "Tea", "10"], ["South", "Rice", "20"], ["North", "Rice", "30"], ["South", "Tea", "40"]];
    for (r, row) in rows.iter().enumerate() {
        for (c, input) in row.iter().enumerate() {
            doc.execute("cell.set", json!({"cell": format!("{}{}", ["A", "B", "C"][c], r + 1), "input": input})).unwrap();
        }
    }
    let source = "Sheet1!$A$1:$C$5";
    doc.execute("pivot.insert", json!({"source": source, "destination": "Sheet1!H3", "rows": ["Region"], "values": ["Amount"]})).unwrap();
    doc.execute("pivot.insert", json!({"source": source, "destination": "Sheet1!L20", "columns": ["Product"], "values": ["Amount"]})).unwrap();
    doc
}

fn at(doc: &mut SheetDocument, cell: &str) -> Value {
    doc.execute("select.set", json!({"range": cell})).unwrap();
    doc.inspect().unwrap()["pivotInfo"].clone()
}

#[test]
fn the_active_cell_names_its_pivot_table() {
    let mut doc = two_pivots();
    let first = at(&mut doc, "H4");
    assert_eq!(first, json!({"id": 1, "name": "Pivot table 1", "sheet": "Sheet1", "range": "H3:I6", "source": source_of(&mut doc, 1)}));
    assert_eq!(at(&mut doc, "L21")["id"], 2, "the second table answers for its own cells");
    assert_eq!(at(&mut doc, "A1"), Value::Null, "the data are in none");
    assert_eq!(at(&mut doc, "H12"), Value::Null, "nor are the cells between the two");
}

/// What `pivot.fields` says the source of table `id` is, so that both name it alike.
fn source_of(doc: &mut SheetDocument, id: u32) -> Value {
    doc.execute("pivot.fields", json!({"pivot": id})).unwrap()["source"].clone()
}

#[test]
fn a_pivot_table_without_fields_is_one_too() {
    let mut doc = two_pivots();
    doc.execute("pivot.insert", json!({"source": "Sheet1!$A$1:$C$5", "destination": "Sheet1!M3"})).unwrap();
    assert_eq!(at(&mut doc, "M3")["id"], 3, "the cell that says to choose fields");
}

#[test]
fn the_cells_of_its_report_filter_are_the_tables() {
    let mut doc = two_pivots();
    doc.execute("pivot.addField", json!({"pivot": 1, "field": "Product", "area": "filters"})).unwrap();
    let range = doc.execute("pivot.fields", json!({"pivot": 1})).unwrap()["range"].as_str().unwrap().to_owned();
    assert_eq!(range, "H1:I6", "the filter is above the table");
    assert_eq!(at(&mut doc, "H1")["id"], 1);
}

#[test]
fn a_deleted_pivot_table_is_no_more() {
    let mut doc = two_pivots();
    assert_eq!(at(&mut doc, "H4")["id"], 1);
    doc.execute("pivot.delete", json!({"pivot": 1})).unwrap();
    assert_eq!(at(&mut doc, "H4"), Value::Null);
    doc.undo().unwrap();
    assert_eq!(at(&mut doc, "H4")["id"], 1, "Undo brings it back");
}

fn items(doc: &mut SheetDocument, pivot: u32, field: &str) -> Value {
    doc.execute("editor.pivotItems", json!({"pivot": pivot, "field": field})).unwrap()
}

#[test]
fn a_field_lists_every_item_and_those_it_shows() {
    let mut doc = two_pivots();
    assert_eq!(items(&mut doc, 1, "Region"), json!({"items": ["North", "South"], "selected": null}));
    for row in 6..=30 {
        doc.execute("cell.set", json!({"cell": format!("A{row}"), "input": format!("Town {row:02}")})).unwrap();
    }
    doc.execute("pivot.changeSource", json!({"pivot": 1, "source": "Sheet1!$A$1:$C$30"})).unwrap();
    let all = items(&mut doc, 1, "Region");
    assert_eq!(all["items"].as_array().unwrap().len(), 27, "all of them, not a sample: {all}");
    doc.execute("pivot.filter", json!({"pivot": 1, "field": "Region", "selected": ["North", "Town 08"]})).unwrap();
    let some = items(&mut doc, 1, "Region");
    assert_eq!(some["selected"], json!(["North", "Town 08"]));
    assert_eq!(some["items"], all["items"], "the items not shown are listed too");
    assert!(doc.execute("editor.pivotItems", json!({"pivot": 1, "field": "Nowhere"})).is_err());
}

#[test]
fn the_items_of_a_grouped_date_are_its_groups() {
    let mut doc = two_pivots();
    for (row, input) in ["Day", "2026-01-15", "2026-02-15", "2026-05-15", "2027-05-15"].iter().enumerate() {
        doc.execute("cell.set", json!({"cell": format!("D{}", row + 1), "input": input})).unwrap();
    }
    doc.execute("pivot.changeSource", json!({"pivot": 1, "source": "Sheet1!$A$1:$D$5"})).unwrap();
    doc.execute("pivot.addField", json!({"pivot": 1, "field": "Day", "area": "rows"})).unwrap();
    doc.execute("pivot.group", json!({"pivot": 1, "field": "Day", "by": "quarters"})).unwrap();
    let quarters = items(&mut doc, 1, "Day")["items"].clone();
    assert_eq!(quarters.as_array().unwrap().len(), 2, "{quarters}");
    let first = quarters[0].clone();
    let before = doc.execute("pivot.fields", json!({"pivot": 1})).unwrap()["range"].clone();
    doc.execute("pivot.filter", json!({"pivot": 1, "field": "Day", "selected": [first]})).unwrap();
    assert_ne!(doc.execute("pivot.fields", json!({"pivot": 1})).unwrap()["range"], before, "an item it lists is one it can show alone");
}

#[test]
fn items_that_look_alike_are_listed_once() {
    let mut doc = two_pivots();
    for (row, input) in ["Price", "1.001", "1.004", "2", "1"].iter().enumerate() {
        doc.execute("cell.set", json!({"cell": format!("D{}", row + 1), "input": input})).unwrap();
    }
    doc.execute("format.set", json!({"range": "D2:D5", "style": {"numberFormat": "0.00"}})).unwrap();
    doc.execute("pivot.changeSource", json!({"pivot": 1, "source": "Sheet1!$A$1:$D$5"})).unwrap();
    assert_eq!(items(&mut doc, 1, "Price")["items"], json!(["1.00", "2.00"]), "a filter names items by what is shown");
}

#[test]
fn a_field_taken_out_leaves_every_value_made_of_it() {
    let mut doc = two_pivots();
    doc.execute("pivot.addField", json!({"pivot": 1, "field": "Amount", "area": "values", "function": "average"})).unwrap();
    doc.execute("pivot.addField", json!({"pivot": 1, "field": "Product", "area": "values"})).unwrap();
    let values = |doc: &mut SheetDocument| doc.execute("pivot.fields", json!({"pivot": 1})).unwrap()["values"].as_array().unwrap().len();
    assert_eq!(values(&mut doc), 3);
    doc.execute("pivot.removeField", json!({"pivot": 1, "field": "Amount"})).unwrap();
    assert_eq!(values(&mut doc), 1, "both the sum and the average went");
    doc.undo().unwrap();
    assert_eq!(values(&mut doc), 3, "in one step");
    doc.execute("pivot.removeField", json!({"pivot": 1, "field": "Average of Amount"})).unwrap();
    assert_eq!(values(&mut doc), 2, "named by its heading, it goes alone");
}
