//! Where a shape lands on a sheet with connectors, transcribed from the handlers: `drawing::apply` puts a frame
//! into the cell under its corner, and `reroute_connectors` does so for every connector, from the shapes at
//! its ends. The sizes held are those of the rows and columns as far as these cells.
use kition_kit::{KitDocument, session::model::Exchange};
use kition_sheet_kit::SheetDocument;
use serde_json::{Value, json};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

/// A sheet whose first twelve rows are 15 points high and whose columns A to H are 48 points wide.
fn sheet() -> SheetDocument {
    let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
    doc.execute("range.setValues", json!({"range":"A1","values":[["Name","Value"],["One",1],["Two",2]]})).unwrap();
    doc.execute("row.setHeight", json!({"rows":"1:12","height":15})).unwrap();
    doc.execute("column.setWidth", json!({"cols":"A:H","width":48})).unwrap();
    doc
}

fn made(doc: &mut SheetDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))["id"].clone()
}

/// Two shapes with a connector between them, in A1 and in D4, and one of its own in H11.
fn connected(doc: &mut SheetDocument) -> [Value; 3] {
    let shapes = [(10, 5, 10), (150, 50, 20), (340, 160, 10)]
        .map(|(x, y, height)| made(doc, "drawing.insert", json!({"kind":"shape","frame":{"x":x,"y":y,"width":40,"height":height}})));
    made(doc, "drawing.connect", json!({"from":shapes[0],"to":shapes[1]}));
    shapes
}

/// The rows and the columns, from 0, whose size the call holds.
fn sized(doc: &mut SheetDocument, command: &str, params: &Value) -> [Vec<usize>; 2] {
    doc.version().unwrap();
    let under = doc.under(command, params).unwrap().unwrap();
    [("rows", "info.height"), ("columns", "info.width")].map(|(field, size)| {
        let loaded = Exchange::new().batch(doc, &json!({"load":[{"target":"sheet:1","fields":[field]}]}), true).unwrap();
        let lines = loaded["loaded"][0]["fields"][field].as_array().unwrap();
        let held = |id: &Value| {
            under.premises.iter().any(|premise| {
                premise.id == *id && premise.fields.as_ref().is_none_or(|fields| fields.iter().any(|field| field == size || field == "info"))
            })
        };
        lines.iter().enumerate().filter(|(_, id)| held(id)).map(|(at, _)| at).collect()
    })
}

// regressions/issue-connector-sizes-held
#[test]
fn a_shape_beside_connectors_holds_the_sizes_it_and_they_are_placed_by() {
    let mut doc = sheet();
    let [first, second, alone] = connected(&mut doc);
    let picture = made(&mut doc, "image.insert", json!({"base64":PNG,"mime":"image/png","at":"B2"}));
    let through = |last: usize| (0..=last).collect::<Vec<_>>();
    for (command, params, row, column) in [
        ("drawing.transform", json!({"ids":[first],"dx":5}), 3, 3),
        ("drawing.transform", json!({"ids":[first],"dy":98}), 6, 3),
        ("drawing.transform", json!({"ids":[second],"dx":100}), 3, 5),
        ("drawing.transform", json!({"ids":[alone],"dx":5}), 10, 7),
        ("drawing.transform", json!({"ids":[picture],"dy":60}), 5, 3),
    ] {
        assert_eq!(sized(&mut doc, command, &params), [through(row), through(column)], "{command} {params}");
    }
    let shapes: Vec<u32> = [&first, &second].map(|id| id.as_str().unwrap().parse().unwrap()).to_vec();
    let aligned = json!({"kind":"shape","ids":shapes,"horizontal":"left"});
    assert_eq!(sized(&mut doc, "arrange.align", &aligned), [through(3), through(3)]);
}

// regressions/issue-connector-sizes-held
#[test]
fn a_row_set_far_below_the_shapes_and_their_connectors_is_not_held() {
    let mut doc = sheet();
    let [first, ..] = connected(&mut doc);
    doc.execute("row.setHeight", json!({"rows":"100001:100001","height":30})).unwrap();
    doc.version().unwrap();
    let under = doc.under("drawing.transform", &json!({"ids":[first],"dx":5})).unwrap().unwrap();
    // The rows as far as the shapes and the connector are, of 100,001.
    assert_eq!(under.premises.iter().filter(|premise| premise.id.as_str().is_some_and(|id| id.starts_with("row:"))).count(), 4);
}
