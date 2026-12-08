//! A drawing command's object comes from its `id` or `ids`, on whichever sheet holds it; the
//! active sheet does not choose it, and a shape command given neither an id nor a selected shape
//! is refused, naming `id`.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn fill_of(s: &mut Session, id: &str) -> Json {
    s.execute("drawing.describe", json!({"ids": [id]})).unwrap()["objects"][0]["fill"].clone()
}

#[test]
fn drawing_commands_find_their_objects_on_any_sheet() {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("sheet.insert", json!({"name": "Two"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": "Two"})).unwrap();
    let id =
        s.execute("drawing.insert", json!({"geometry": {"preset": "rect"}, "frame": {"x": 10, "y": 10, "width": 80, "height": 40}})).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
    s.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    s.execute("drawing.format", json!({"ids": [id], "fill": {"color": {"rgb": "#C00000"}}})).unwrap();
    assert_eq!(fill_of(&mut s, &id), json!({"color": {"rgb": "#C00000"}}), "formatted on its own sheet, from another");
    s.execute("drawing.transform", json!({"ids": [id], "dx": 5})).unwrap();
    s.execute("chart.shapeFill", json!({"kind": "shape", "id": id.parse::<u32>().unwrap(), "color": {"rgb": "#00B050"}})).unwrap();
    assert_eq!(fill_of(&mut s, &id), json!({"color": {"rgb": "#00B050"}}));
    s.execute("chart.shapeOutline", json!({"id": id.parse::<u32>().unwrap(), "color": {"rgb": "#000000"}})).unwrap();
    assert_eq!(s.doc().unwrap().wb.active_sheet, 0, "the active sheet stays");
    // Without an id and with no shape selected, a shape command is refused, naming `id`.
    s.selected_shape = None;
    let e = s.execute("chart.shapeFill", json!({"kind": "shape", "color": {"rgb": "#000000"}})).unwrap_err().to_string();
    assert!(e.contains("`id`"), "{e}");
    let e = s.execute("drawing.format", json!({"ids": ["4242"], "fill": {"none": true}})).unwrap_err().to_string();
    assert!(e.contains("not-found"), "{e}");
}
