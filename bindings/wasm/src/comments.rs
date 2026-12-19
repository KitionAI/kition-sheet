//! Comment threads a host keeps itself (Kit UI protocol 2.6 section 7k, capability
//! `comment-anchors`; Kition One): the editor asks the engine for the selection's anchor to send
//! with `comment.create` (`editor.commentAnchor`), and where the host's threads' anchors are now,
//! to mark them and to answer `comments/locate` (`editor.commentPlaces`).
//!
//! An anchor names its range by the KDM state's sheet, row and column objects (`kdm-model`'s
//! `anchors`), so it follows rows and columns inserted or deleted before it and its sheet's
//! renames and moves. The workbook's own threads (`comment.list`) are anchored on their cell by
//! its reference (`label`, `Sheet1!B4`), which `editor.commentPlaces` finds as well, for their
//! markers (a thread about a range: its range, and its own cell's area for its marker), and a
//! note's box: where the file places it and how it looks. Neither command changes
//! the workbook.

use kition_sheet_engine::core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};
use kition_sheet_engine::model::{Comment, RichText, RunColor, Sheet, Underline, Workbook};
use serde_json::{Value as Json, json};

use crate::SheetDocument;

/// At most this many of a host's anchors (by their ids) are looked for in one call (the host
/// shows at most a few hundred). The workbook's own threads, named by their cell, are all found:
/// a workbook may hold thousands, and each is found without a search.
const PLACES_LIMIT: usize = 1000;
/// The protocol's limit on an anchor's ids, and on a label's characters.
const IDS_LIMIT: usize = 256;
const LABEL_LIMIT: usize = 500;

/// A label the host shows as plain text (UI-V6): no control or bidirectional formatting
/// characters, at most 500 characters.
fn plain(text: &str) -> String {
    let bidi = |c: char| matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}');
    text.chars().filter(|c| !c.is_control() && !bidi(*c)).take(LABEL_LIMIT).collect()
}

impl SheetDocument {
    /// Runs `editor.commentAnchor` and `editor.commentPlaces`; `None` for any other command.
    pub(crate) fn comment_command(&mut self, command: &str, params: &Json) -> Option<Result<Json, String>> {
        match command {
            "editor.commentAnchor" => Some(self.comment_anchor()),
            "editor.commentPlaces" => Some(Ok(self.comment_places(params))),
            _ => None,
        }
    }

    /// The anchor of the selected range that holds the active cell, on the active sheet: its ids
    /// and a label (`Sheet1!B3:D7`). One cell of a thread's range (not a cell with a comment of
    /// its own) answers the thread's range, as a new comment there goes to that thread. Makes the
    /// workbook's KDM state if it has none yet.
    fn comment_anchor(&mut self) -> Result<Json, String> {
        let (sheet, range, name) = {
            let st = self.doc_state()?;
            let selection = &st.selection;
            let range = selection.ranges.iter().rev().find(|range| range.contains(selection.active)).or(selection.ranges.last()).copied();
            let range = range.ok_or("nothing is selected")?;
            let shown = st.wb.sheets.get(st.wb.active_sheet).ok_or("the workbook has no sheets")?;
            let covered = range.is_single() && !shown.comments.contains_key(&range.start);
            let thread = covered.then(|| shown.comments.values().find_map(|c| c.range.filter(|r| c.threaded && r.contains(range.start)))).flatten();
            let range = thread.unwrap_or(range);
            (st.wb.active_sheet, range, shown.name.clone())
        };
        // The KDM state names the range's lines; it is made lazily, so make it now.
        self.session.version().map_err(crate::engine_error)?;
        let ids = self
            .session
            .kdm()
            .and_then(|kdm| kdm.comment_anchor(sheet, range))
            .ok_or("the workbook's cells have no objects to anchor a comment to")?;
        let label = plain(&format!("{}!{}", kition_sheet_engine::formula::printer::quote_sheet(&name), range.a1()));
        Ok(json!({ "anchor": { "ids": ids, "label": label } }))
    }

    /// Where each anchor of `params.anchors` (`{ ids }`, as `editor.commentAnchor` gave them) is
    /// now: its sheet, its range, and, on the active sheet, its rectangle in document pixels
    /// (`[x, y, width, height]`, the canvas the editor draws). An anchor not found (its sheet or
    /// its cells deleted, malformed, from another workbook) answers `found: false`.
    fn comment_places(&self, params: &Json) -> Json {
        let anchors = params.get("anchors").and_then(Json::as_array).map(Vec::as_slice).unwrap_or_default();
        let mut searched = 0;
        let places: Vec<Json> = anchors
            .iter()
            .map_while(|anchor| {
                if anchor.get("ids").is_some() {
                    searched += 1;
                }
                (searched <= PLACES_LIMIT).then(|| self.comment_place(anchor))
            })
            .collect();
        json!({ "places": places })
    }

    fn comment_place(&self, anchor: &Json) -> Json {
        let ids: Option<Vec<String>> = anchor
            .get("ids")
            .and_then(Json::as_array)
            .filter(|ids| ids.len() <= IDS_LIMIT)
            .and_then(|ids| ids.iter().map(|id| id.as_str().map(str::to_owned)).collect());
        let Ok(st) = self.doc_state() else { return json!({ "found": false }) };
        // The workbook's own threads (`comment.list`) name their cell in `label` (`Sheet1!B4`) and
        // carry no ids; a host's anchors are found by their ids alone.
        let found = match ids {
            Some(ids) => self.session.kdm().and_then(|kdm| kdm.find_comment_anchor(&ids)),
            None if anchor.get("ids").is_none() => anchor.get("label").and_then(Json::as_str).and_then(|label| {
                let (name, body) =
                    label.rsplit_once('!').map_or((None, label), |(name, body)| (Some(name.trim_matches('\'').replace("''", "'")), body));
                let sheet = match name.or_else(|| anchor.get("page").and_then(Json::as_str).map(str::to_owned)) {
                    Some(name) => st.wb.sheet_index(&name)?,
                    None => st.wb.active_sheet,
                };
                Some((sheet, kition_sheet_engine::core::RangeRef::parse(body)?))
            }),
            None => None,
        };
        // A workbook's own thread or note (named by its cell), not a host's anchor.
        let own = anchor.get("ids").is_none();
        let Some((sheet, range)) = found else { return json!({ "found": false }) };
        let Some(shown) = st.wb.sheets.get(sheet) else { return json!({ "found": false }) };
        let active = sheet == st.wb.active_sheet;
        let mut place = json!({ "found": true, "sheet": shown.name, "range": range.a1(), "active": active });
        if active {
            // The range's area on the canvas (after the row and column headings), read only: no
            // command writes it. In points, the sheet's length unit (the grid keeps pixels at 96 dpi).
            let (x0, y0, x1, y1) = Self::cell_rect(shown, range);
            let pt = |px: f64| px * 0.75;
            place["area"] = json!({ "x": pt(x0), "y": pt(y0), "width": pt(x1 - x0), "height": pt(y1 - y0) });
            if own && let Some(note) = shown.comments.get(&range.start).filter(|c| !c.threaded) {
                place["note"] = Self::note_look(&st.wb, shown, range.start, note);
            }
            // A thread about a range (its anchor's label is the range): its own cell's area, where
            // its marker goes.
            if own
                && !range.is_single()
                && let Some((cell, _)) = shown.comments.iter().find(|(_, c)| c.threaded && c.range == Some(range))
            {
                let (x0, y0, x1, y1) = Self::cell_rect(shown, RangeRef::cell(*cell));
                place["cell"] = json!({ "x": pt(x0), "y": pt(y0), "width": pt(x1 - x0), "height": pt(y1 - y0) });
            }
        }
        place
    }

    /// A note's box as the grid draws it: `box`, its rectangle in points (as `area`) where the
    /// file's legacy drawing places it (`x:Anchor`, counted from the note's cell, so it moves with
    /// the cell), left out for a note without one (the default box beside its cell); `fill` and
    /// `stroke`, its colours (`#rrggbb`) when the file gives them; `runs`, its text's runs when it
    /// has them (the writer's line, fonts, colours).
    fn note_look(wb: &Workbook, sheet: &Sheet, at: CellRef, note: &Comment) -> Json {
        let mut look = json!({});
        if let Some(shape) = &note.shape {
            if let Some((x0, y0, x1, y1)) = Self::note_rect(sheet, at, shape.anchor) {
                let pt = |px: f64| px * 0.75;
                look["box"] = json!({ "x": pt(x0), "y": pt(y0), "width": pt(x1 - x0), "height": pt(y1 - y0) });
            }
            if let Some(fill) = vml_color(&shape.fill) {
                look["fill"] = json!(fill);
            }
            if let Some(stroke) = vml_color(&shape.stroke) {
                look["stroke"] = json!(stroke);
            }
        }
        if let Some(rich) = &note.rich {
            look["runs"] = runs(wb, rich);
        }
        look
    }

    /// The rectangle (document pixels) a note's `x:Anchor` names: left column and its offset, top
    /// row and its offset, right column and its offset, bottom row and its offset (the columns and
    /// rows counted from the note's cell, the offsets in pixels). An offset stays inside its column
    /// or row, so a hidden one adds nothing; `None` when nothing is left of the box.
    fn note_rect(sheet: &Sheet, at: CellRef, anchor: [i64; 8]) -> Option<(f64, f64, f64, f64)> {
        let [left, left_off, top, top_off, right, right_off, bottom, bottom_off] = anchor;
        let col = |rel: i64| u32::try_from((i64::from(at.col) + rel).clamp(0, i64::from(MAX_COLS - 1))).ok();
        let row = |rel: i64| u32::try_from((i64::from(at.row) + rel).clamp(0, i64::from(MAX_ROWS - 1))).ok();
        let x = |c: u32, off: i64| {
            let start = Self::col_x(sheet, c);
            start + (off as f64).clamp(0.0, (Self::col_x(sheet, c + 1) - start).max(0.0))
        };
        let y = |r: u32, off: i64| {
            let start = Self::row_y(sheet, r);
            start + (off as f64).clamp(0.0, (Self::row_y(sheet, r + 1) - start).max(0.0))
        };
        let (x0, y0, x1, y1) = (x(col(left)?, left_off), y(row(top)?, top_off), x(col(right)?, right_off), y(row(bottom)?, bottom_off));
        (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
    }
}

/// A note's runs as its box draws them: each run's text, and what it sets: `bold`, `italic`,
/// `underline`, `strike`, `color` (`#rrggbb`, the workbook's theme resolved), `size` (points),
/// `font` (the face).
fn runs(wb: &Workbook, rich: &RichText) -> Json {
    let all = rich.runs.iter().map(|run| {
        let font = &run.font;
        let mut out = json!({ "text": run.text });
        if font.bold == Some(true) {
            out["bold"] = json!(true);
        }
        if font.italic == Some(true) {
            out["italic"] = json!(true);
        }
        if font.underline.is_some_and(|u| u != Underline::None) {
            out["underline"] = json!(true);
        }
        if font.strike == Some(true) {
            out["strike"] = json!(true);
        }
        if let Some([r, g, b, _]) = font.color.as_ref().and_then(RunColor::to_color).and_then(|c| crate::resolve(c, wb)) {
            out["color"] = json!(format!("#{r:02x}{g:02x}{b:02x}"));
        }
        if let Some(size) = font.size.filter(|size| size.is_finite() && *size > 0.0) {
            out["size"] = json!(size);
        }
        if let Some(name) = font.name.as_deref().filter(|name| !name.is_empty()) {
            out["font"] = json!(plain(name));
        }
        out
    });
    Json::Array(all.collect())
}

/// A VML colour (`fillcolor`, `strokecolor`) as `#rrggbb`: `#rgb`, `#rrggbb`, `rgb(r,g,b)` or one
/// of the sixteen named colours, with or without a trailing palette index (`#ffffe1 [80]`).
/// `None` for anything else (a system colour such as `infoBackground`, a colour made from
/// another): the box keeps its default colour.
fn vml_color(text: &str) -> Option<String> {
    let value = text.split('[').next().unwrap_or_default().trim().to_ascii_lowercase();
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            6 => Some(format!("#{hex}")),
            3 => Some(hex.chars().fold(String::from("#"), |mut out, c| {
                out.push(c);
                out.push(c);
                out
            })),
            _ => None,
        };
    }
    if let Some(inner) = value.strip_prefix("rgb(").and_then(|rest| rest.strip_suffix(')')) {
        let parts: Vec<u8> = inner.split(',').filter_map(|n| n.trim().parse::<u8>().ok()).collect();
        return match parts.as_slice() {
            [r, g, b] => Some(format!("#{r:02x}{g:02x}{b:02x}")),
            _ => None,
        };
    }
    const NAMED: [(&str, &str); 16] = [
        ("black", "#000000"),
        ("silver", "#c0c0c0"),
        ("gray", "#808080"),
        ("white", "#ffffff"),
        ("maroon", "#800000"),
        ("red", "#ff0000"),
        ("purple", "#800080"),
        ("fuchsia", "#ff00ff"),
        ("green", "#008000"),
        ("lime", "#00ff00"),
        ("olive", "#808000"),
        ("yellow", "#ffff00"),
        ("navy", "#000080"),
        ("blue", "#0000ff"),
        ("teal", "#008080"),
        ("aqua", "#00ffff"),
    ];
    NAMED.iter().find(|(name, _)| *name == value).map(|(_, hex)| (*hex).to_owned())
}

#[cfg(test)]
mod tests {
    use super::vml_color;

    #[test]
    fn vml_colours_read_as_hex_and_system_colours_keep_the_default() {
        assert_eq!(vml_color("#DBE8F5").as_deref(), Some("#dbe8f5"));
        assert_eq!(vml_color("#ffffe1 [80]").as_deref(), Some("#ffffe1"));
        assert_eq!(vml_color("#c00").as_deref(), Some("#cc0000"));
        assert_eq!(vml_color("rgb(192, 0, 0)").as_deref(), Some("#c00000"));
        assert_eq!(vml_color("Navy").as_deref(), Some("#000080"));
        for kept in ["", "infoBackground [80]", "fill darken(118)", "#12345", "#gg0000", "rgb(300,0,0)"] {
            assert_eq!(vml_color(kept), None, "{kept}");
        }
    }
}
