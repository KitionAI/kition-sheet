//! Every colour a cell, sheet, rule, table style or theme command takes is a colour object, the
//! one its readout answers: what is read goes back unchanged and reads the same. A colour given
//! as a string is refused with the object it stands for.

use kition_sheet_engine::Session;
use serde_json::{Value as Json, json};

fn session() -> Session {
    let mut s = Session::new();
    s.new_workbook();
    s
}

fn font_colour(s: &mut Session, cell: &str) -> Json {
    s.execute("cell.get", json!({"cell": cell})).unwrap()["style"]["font"]["color"].clone()
}

fn tab_colour(s: &mut Session) -> Json {
    s.execute("file.inspect", json!({})).unwrap()["sheets"][0]["tabColor"].clone()
}

#[test]
fn a_cell_colour_read_goes_back_unchanged() {
    let mut s = session();
    let darker = json!({"theme": "accent2", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}]});
    s.execute("format.color", json!({"range": "A1", "color": darker})).unwrap();
    let read = font_colour(&mut s, "A1");
    assert_eq!(read, darker);
    s.execute("format.color", json!({"range": "B1", "color": read})).unwrap();
    assert_eq!(font_colour(&mut s, "B1"), darker, "written back, it reads the same");
    s.execute("format.color", json!({"range": "B1", "color": {"auto": true}})).unwrap();
    assert_eq!(font_colour(&mut s, "B1"), Json::Null, "automatic is left out");
}

#[test]
fn the_tab_and_gridline_colours_read_back_as_written() {
    let mut s = session();
    let lighter = json!({"theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.6}, {"kind": "luminanceOffset", "amount": 0.4}]});
    s.execute("sheet.tabColor", json!({"color": lighter})).unwrap();
    let read = tab_colour(&mut s);
    assert_eq!(read, lighter);
    s.execute("sheet.tabColor", json!({"color": null})).unwrap();
    assert_eq!(tab_colour(&mut s), Json::Null);
    s.execute("sheet.tabColor", json!({"color": read})).unwrap();
    assert_eq!(tab_colour(&mut s), lighter);
    let answered = s.execute("view.gridlineColor", json!({"color": {"rgb": "#3366FF"}})).unwrap()["color"].clone();
    assert_eq!(answered, json!({"rgb": "#3366FF"}));
    s.execute("view.gridlineColor", json!({"color": answered})).unwrap();
    assert!(s.execute("view.gridlineColor", json!({"color": {"theme": "accent1"}})).is_err(), "gridlines are an RGB value");
}

#[test]
fn a_colour_scale_and_a_table_style_read_go_back_unchanged() {
    let mut s = session();
    let stops = json!([{"rgb": "#F8696B"}, {"theme": "accent1"}, {"rgb": "#63BE7B"}]);
    let thresholds = [json!({"kind": "min"}), json!({"kind": "percentile", "value": 0.5}), json!({"kind": "max"})];
    let given: Vec<Json> =
        thresholds.iter().zip(stops.as_array().unwrap()).map(|(threshold, color)| json!({"threshold": threshold, "color": color})).collect();
    s.execute("conditionalFormat.apply", json!({"range": "A1:A5", "rule": {"kind": "colorScale", "stops": given}})).unwrap();
    let rules = s.execute("conditionalFormat.manageRules", json!({})).unwrap();
    let colours: Vec<Json> = rules["rules"][0]["rule"]["stops"].as_array().unwrap().iter().map(|stop| stop["color"].clone()).collect();
    assert_eq!(Json::Array(colours), stops);
    let elements = json!({"headerRow": {"fill": {"theme": "accent3", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}]}, "color": {"rgb": "#FFFFFF"}, "bold": true}, "wholeTable": {"border": {"rgb": "#654321"}}});
    s.execute("table.newStyle", json!({"name": "Mine", "elements": elements})).unwrap();
    let read = |s: &mut Session| s.execute("table.styles", json!({})).unwrap()["custom"][0]["elements"].clone();
    let first = read(&mut s);
    assert_eq!(first, elements);
    s.execute("table.newStyle", json!({"name": "Mine", "replace": "Mine", "elements": first})).unwrap();
    assert_eq!(read(&mut s), elements, "written back, it reads the same");
}

#[test]
fn the_theme_colours_are_colour_objects() {
    let mut s = session();
    let colours: Vec<Json> = (0..12).map(|i| json!({"rgb": format!("#{:02X}{:02X}{:02X}", i * 20, 255 - i * 20, 128)})).collect();
    s.execute("theme.colors", json!({"colors": colours})).unwrap();
    assert_eq!(font_colour(&mut s, "A1"), Json::Null);
    s.execute("format.color", json!({"range": "A1", "color": {"theme": "accent1"}})).unwrap();
    // Accent 1 is the fifth theme colour.
    let shown = s.execute("cell.get", json!({"cell": "A1"})).unwrap();
    assert_eq!(shown["style"]["font"]["color"], json!({"theme": "accent1"}), "{shown}");
    assert!(s.execute("theme.colors", json!({"colors": vec![json!("#000000"); 12]})).is_err());
    assert!(s.execute("theme.colors", json!({"colors": vec![json!({"theme": "accent1"}); 12]})).is_err(), "a theme colour is defined, not referred");
}

#[test]
fn a_colour_string_is_refused_with_its_object() {
    let mut s = session();
    for (command, params, says) in [
        ("format.color", json!({"range": "A1", "color": "#C00000"}), r##"{"rgb": "#C00000"}"##),
        ("format.fillColor", json!({"range": "A1", "color": "none"}), r#"{"auto": true}"#),
        ("format.borders", json!({"range": "A1", "preset": "outside", "color": "accent1"}), r#"{"theme": "accent1"}"#),
        ("sheet.tabColor", json!({"color": "#FF0000"}), r##"{"rgb": "#FF0000"}"##),
        ("view.gridlineColor", json!({"color": "auto"}), r#"{"auto": true}"#),
        ("format.set", json!({"range": "A1", "style": {"font": {"color": "#C00000"}}}), "font.color"),
        ("format.set", json!({"range": "A1", "style": {"fill": "#FFC7CE"}}), r##"{"color": {"rgb": "#FFC7CE"}}"##),
        ("cell.formatText", json!({"cell": "A1", "color": "#C00000"}), r##"{"rgb": "#C00000"}"##),
        ("conditionalFormat.apply", json!({"range": "A1", "rule": {"kind": "dataBar", "color": "#638EC6"}}), r##"{"rgb": "#638EC6"}"##),
        ("table.newStyle", json!({"name": "X", "elements": {"headerRow": {"fill": "#123456"}}}), "headerRow.fill"),
    ] {
        s.execute("cell.set", json!({"cell": "A1", "input": "text"})).unwrap();
        let e = s.execute(command, params).unwrap_err().to_string();
        assert!(e.contains(says), "{command}: {e}");
    }
}
