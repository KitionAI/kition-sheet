//! An icon and an ink stroke are drawing objects from the moment they are there: read, moved and
//! deleted by the id their command answers, and described as the saved file reads when it is opened.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn workbook() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

fn objects(s: &mut Session) -> Vec<Json> {
    s.execute("drawing.describe", json!({})).unwrap()["objects"].as_array().unwrap().clone()
}

fn object(s: &mut Session, id: &str) -> Json {
    s.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0].clone()
}

fn reopened(s: &mut Session) -> Session {
    let b64 = s.execute("file.saveBytes", json!({ "format": "xlsx" })).unwrap()["base64"].as_str().unwrap().to_string();
    let mut back = Session::new();
    back.execute("file.open", json!({ "name": "k.xlsx", "base64": b64 })).unwrap();
    back
}

#[test]
fn an_icon_is_read_and_changed_as_soon_as_it_is_inserted() {
    let mut s = workbook();
    let icon = json!({ "name": "chart", "at": "E2", "size": 36, "color": { "rgb": "#1F5FC9" } });
    let id = s.execute("icon.insert", icon).unwrap()["id"].to_string();
    // Read with the others, and by its id, as after opening the saved file.
    let read = objects(&mut s);
    assert_eq!(read.iter().map(|o| o["id"].as_str().unwrap()).collect::<Vec<_>>(), [id.as_str()]);
    assert_eq!(read[0], object(&mut s, &id));
    assert_eq!((&read[0]["kind"], &read[0]["fill"]["color"]), (&json!("shape"), &json!({ "rgb": "#1F5FC9" })));
    assert_eq!(objects(&mut reopened(&mut s)), read);
    // Moved and sized, filled, and both again in the file.
    s.execute("drawing.transform", json!({ "ids": [id], "dx": 30, "dy": 12 })).unwrap();
    let moved = object(&mut s, &id);
    let near = |a: &Json, b: &Json, by: f64| assert!((a.as_f64().unwrap() - b.as_f64().unwrap() - by).abs() < 0.01, "{a} {b} {by}");
    near(&moved["frame"]["x"], &read[0]["frame"]["x"], 30.0);
    near(&moved["frame"]["y"], &read[0]["frame"]["y"], 12.0);
    s.execute("drawing.transform", json!({ "ids": [id], "frame": { "x": 100, "y": 50, "width": 60, "height": 48 } })).unwrap();
    s.execute("drawing.format", json!({ "ids": [id], "fill": { "color": { "rgb": "#C00000" } } })).unwrap();
    let changed = object(&mut s, &id);
    assert_eq!(changed["fill"]["color"], json!({ "rgb": "#C00000" }));
    near(&changed["frame"]["width"], &json!(60), 0.0);
    near(&changed["frame"]["height"], &json!(48), 0.0);
    assert_eq!(objects(&mut reopened(&mut s)), [changed]);
    // Its name is not a text on the sheet; a text it is given is, as in any shape.
    let drawn = |s: &Session| kition_sheet_xlsx::shape_text(&s.doc().unwrap().wb.sheets[0].shapes[0]).paras.len();
    assert_eq!(drawn(&s), 0);
    s.execute("drawing.text", json!({ "ids": [id], "text": "Up" })).unwrap();
    assert_eq!(drawn(&s), 1);
    s.execute("drawing.delete", json!({ "ids": [id] })).unwrap();
    assert!(objects(&mut s).is_empty());
}

#[test]
fn only_words_are_written_on_an_icon() {
    let drawn = |s: &Session| kition_sheet_xlsx::shape_text(&s.doc().unwrap().wb.sheets[0].shapes[0]).paras.len();
    let paragraphs = |run: Json| json!({ "paragraphs": [{ "runs": [run] }] });
    // A look or a layout of the name, which is not drawn: refused with what to give instead.
    let mut s = workbook();
    let id = s.execute("icon.insert", json!({ "name": "chart", "at": "E2" })).unwrap()["id"].to_string();
    let icon = object(&mut s, &id);
    for change in [
        json!({ "text": paragraphs(json!({ "text": "chart", "bold": true })) }),
        json!({ "text": { "verticalAlign": "bottom" } }),
        json!({ "warp": "textArchUp" }),
    ] {
        let mut params = change;
        params["ids"] = json!([id]);
        let e = s.execute("drawing.text", params.clone()).expect_err(&params.to_string()).to_string();
        assert!(e.contains("is an icon") && e.contains("`text: "), "{params}: {e}");
        assert_eq!((object(&mut s, &id), drawn(&s)), (icon.clone(), 0), "{params}");
    }
    // Words are, its name's as any others'.
    for words in [json!("chart"), json!("Up"), paragraphs(json!({ "text": "Up", "bold": true }))] {
        let mut s = workbook();
        let id = s.execute("icon.insert", json!({ "name": "chart", "at": "E2" })).unwrap()["id"].to_string();
        s.execute("drawing.text", json!({ "ids": [id], "text": words })).unwrap();
        assert_eq!(drawn(&s), 1, "{words}");
        assert_eq!(objects(&mut reopened(&mut s)), objects(&mut s), "{words}");
    }
}

#[test]
fn ink_is_read_and_moved_and_says_how_it_is_changed() {
    let mut s = workbook();
    let stroke = json!({ "tool": "pen", "color": { "rgb": "#C00000" }, "width": 2, "points": [[40, 40], [80, 60], [120, 40]] });
    let id = s.execute("drawing.ink", json!({ "strokes": [stroke] })).unwrap()["ids"][0].as_str().unwrap().to_string();
    let read = objects(&mut s);
    assert_eq!((read.len(), read[0]["id"].as_str(), &read[0]["kind"]), (1, Some(id.as_str()), &json!("ink")));
    assert_eq!(objects(&mut reopened(&mut s))[0]["frame"], read[0]["frame"]);
    s.execute("drawing.transform", json!({ "ids": [id], "dx": 10 })).unwrap();
    for (command, change) in [
        ("drawing.transform", json!({ "ids": [id], "rotateBy": 30 })),
        ("drawing.format", json!({ "ids": [id], "fill": { "color": { "rgb": "#000000" } } })),
        ("drawing.format", json!({ "ids": [id], "stroke": { "color": { "rgb": "#000000" }, "width": 4 } })),
    ] {
        let e = s.execute(command, change).unwrap_err().to_string();
        assert!(e.contains("drawing.ink"), "{command}: {e}");
    }
    s.execute("drawing.delete", json!({ "ids": [id] })).unwrap();
    assert!(objects(&mut s).is_empty());
}
