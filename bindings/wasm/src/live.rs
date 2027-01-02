//! The geometry and identities the embedded editor shares with other sessions.
use super::*;
use kition_kit::kdm::ObjectId;
#[cfg(target_arch = "wasm32")]
use kition_sheet_engine::model::Anchor;

fn single(cell: CellRef) -> RangeRef {
    RangeRef::new(cell, cell)
}

/// Commands that only create a drawing object, under a new id (Q11: they take no lease).
#[cfg(target_arch = "wasm32")]
const CREATES_OBJECT: &[&str] = &[
    "drawing.insert",
    "shape.insert",
    "chart.insert",
    "image.insert",
    "drawing.ink",
    "insert.equation",
    "insert.smartGraphic",
    "insert.screenshot",
    "insert.signatureLine",
];

impl SheetDocument {
    pub(super) fn range_id(&self, sheet: usize, range: RangeRef) -> Option<String> {
        let kdm = self.session.kdm()?;
        let ids = kdm.model().ids().sheets.get(sheet)?;
        if range.start == range.end {
            let cell = range.start;
            let token = |lines: &[ObjectId], index: u32| lines.get(index as usize).map_or_else(|| format!("#{index}"), |id| id.as_str().to_owned());
            let key = format!("{}:{}", token(&ids.rows, cell.row), token(&ids.cols, cell.col));
            if let Some(id) = kdm.kdm_state().map_get(&ids.object, "cells", &key).ok()?.as_str() {
                return Some(id.to_owned());
            }
        }
        // Empty grid positions and ranges have no Cell object. The same line tokens
        // also locate host comments after structural changes.
        Some(format!("range:{}", kdm.comment_anchor(sheet, range)?.join("/")))
    }

    pub(super) fn drawing_id(&self, si: usize, id: u32) -> Option<String> {
        let sheet = self.session.doc().ok()?.wb.sheet(si)?;
        let kdm = self.session.kdm()?;
        let ids = kdm.model().ids().sheets.get(si)?;
        let object = sheet
            .shapes
            .iter()
            .position(|o| o.id == id)
            .and_then(|i| ids.shapes.get(i))
            .or_else(|| sheet.charts.iter().position(|o| o.id == id).and_then(|i| ids.charts.get(i)))
            .or_else(|| sheet.images.iter().position(|o| o.id == id).and_then(|i| ids.images.get(i)));
        if let Some(object) = object {
            return Some(object.as_str().to_owned());
        }
        let group = kdm
            .kdm_state()
            .list(&ids.object, "groups")
            .ok()?
            .into_iter()
            .find(|o| kdm.kdm_state().get(o, "key").is_ok_and(|v| v.as_u64() == Some(u64::from(id))))?;
        Some(group.as_str().to_owned())
    }

    /// Viewers can point at cells and drawings without entering an editing tool. `id` names a drawing of the
    /// active sheet instead of a point (the Selection Pane: also one that lies under another).
    pub(super) fn select_grid_points(&mut self, params: &Json) -> Result<Json, String> {
        if let Some(id) = params.get("id").and_then(Json::as_str) {
            let wb = &self.doc_state()?.wb;
            let drawing = id.parse().ok().filter(|id| ids::drawing_sheet(wb, *id).is_some_and(|(sheet, _)| sheet == wb.active_sheet));
            let drawing = drawing.ok_or_else(|| format!("the active sheet has no drawing object `{id}`"))?;
            // A shape in a group is selected with it, as by a click.
            let drawing = wb.active().and_then(|sheet| ids::group_of(sheet, drawing)).unwrap_or(drawing);
            self.commit()?;
            self.select_drawing(Some(drawing));
            return Ok(json!({ "selection": self.doc_state()?.selection.a1(), "drawing": drawing }));
        }
        let coordinate = |key: &str| params[key].as_f64().ok_or_else(|| format!("missing grid coordinate {key}"));
        let (x, y) = (coordinate("x")?, coordinate("y")?);
        let area = |x, y| match self.hit(x, y) {
            Hit::Cell(cell) => Some(single(cell)),
            Hit::Row(row) => Some(RangeRef::rows(row, row)),
            Hit::Column(col) => Some(RangeRef::cols(col, col)),
            Hit::All => Some(RangeRef::all()),
            _ => None,
        };
        let drawing = self.drawing_at(x, y, 3.0).and_then(|o| o.id.parse().ok());
        if drawing.is_none()
            && let (Some(from), Some(to)) = (area(x, y), area(coordinate("endX")?, coordinate("endY")?))
        {
            self.select(from.union(&to), from.start)?;
        }
        self.select_drawing(drawing);
        Ok(json!({ "selection": self.doc_state()?.selection.a1(), "drawing": drawing }))
    }

    /// Selects `drawing` alone, or no drawing.
    fn select_drawing(&mut self, drawing: Option<u32>) {
        self.session.selected_shape = drawing;
        self.also_selected.clear();
        self.gone = None;
        self.edits += 1;
    }
}

#[cfg(target_arch = "wasm32")]
impl SheetDocument {
    pub(super) fn local_presence(&self) -> Json {
        let Ok(state) = self.doc_state() else { return json!({"selection":[]}) };
        let si = state.wb.active_sheet;
        let mut selection: Vec<String> =
            self.session.selected_shape.into_iter().chain(self.also_selected.iter().copied()).filter_map(|id| self.drawing_id(si, id)).collect();
        if selection.is_empty() {
            selection.extend(state.selection.ranges.iter().take(256).filter_map(|r| self.range_id(si, *r)));
        }
        let mut out = json!({"selection": selection});
        let positions = if let Some(edit) = &self.shape_edit {
            self.drawing_id(si, edit.id).map(|id| (id, edit.text.chars().count(), edit.text.chars().count()))
        } else {
            self.editing.as_ref().and_then(|edit| {
                let (home, at) = self.edit_home();
                Some((self.range_id(home, single(at))?, edit.anchor, edit.caret))
            })
        };
        if let Some((id, anchor, focus)) = positions {
            let position = |offset| json!({"object":id,"field":"text","offset":offset});
            out["caret"] = position(focus);
            if anchor != focus {
                out["textRange"] = json!({"anchor":position(anchor),"focus":position(focus)});
            }
        }
        out
    }

    fn visible_range(&self, id: &str) -> Option<RangeRef> {
        let (wb, sheet) = self.sheet()?;
        let kdm = self.session.kdm()?;
        let ids = kdm.model().ids().sheets.get(wb.active_sheet)?;
        if let Some(tokens) = id.strip_prefix("range:") {
            let (si, range) = kdm.find_comment_anchor(&tokens.split('/').map(str::to_owned).collect::<Vec<_>>())?;
            return (si == wb.active_sheet).then_some(range);
        }
        let object = ObjectId::from_string(id);
        let range = |r0, c0, r1, c1| RangeRef::new(CellRef::new(r0, c0), CellRef::new(r1, c1));
        if id == ids.object.as_str() || id == "*" || kdm.kdm_state().root_id().as_ref() == Some(&object) {
            return Some(range(0, 0, MAX_ROWS - 1, MAX_COLS - 1));
        }
        if let Ok(address) = kdm.kdm_state().get(&object, "address")
            && let Some((sid, at)) = address.as_str().and_then(|value| value.split_once('!'))
            && sid.parse::<u32>().ok() == Some(sheet.sheet_id)
        {
            return CellRef::parse(at).map(single);
        }
        if let Some(i) = ids.rows.iter().position(|o| o == &object) {
            return Some(range(i as u32, 0, i as u32, MAX_COLS - 1));
        }
        if let Some(i) = ids.cols.iter().position(|o| o == &object) {
            return Some(range(0, i as u32, MAX_ROWS - 1, i as u32));
        }
        let f = &ids.features;
        if let Some(i) = f.tables.iter().position(|o| o == &object) {
            return Some(sheet.tables.get(i)?.range);
        }
        if let Some(i) = f.pivots.iter().position(|o| o == &object) {
            let p = sheet.pivots.get(i)?;
            return Some(p.last_range.unwrap_or(single(p.anchor)));
        }
        if let Some(i) = f.sparklines.iter().position(|o| o == &object) {
            return Some(single(sheet.sparklines.get(i)?.cell));
        }
        if let Some(i) = f.merges.iter().position(|o| o == &object) {
            return sheet.merges.get(i).copied();
        }
        None
    }

    fn drawing_anchor(&self, id: &str) -> Option<&Anchor> {
        let (wb, sheet) = self.sheet()?;
        let ids = self.session.kdm()?.model().ids().sheets.get(wb.active_sheet)?;
        let index = |objects: &[ObjectId]| objects.iter().position(|o| o.as_str() == id);
        index(&ids.shapes)
            .and_then(|i| sheet.shapes.get(i).map(|o| &o.anchor))
            .or_else(|| index(&ids.charts).and_then(|i| sheet.charts.get(i).map(|o| &o.anchor)))
            .or_else(|| index(&ids.images).and_then(|i| sheet.images.get(i).map(|o| &o.anchor)))
    }

    pub(super) fn collaboration_rects(&self, target: &Json) -> Option<Vec<[f64; 4]>> {
        let (_, sheet) = self.sheet()?;
        let focus = target.get("focus").unwrap_or(target);
        let raw = focus.as_str().or_else(|| focus.get("object")?.as_str())?;
        let scope = if raw.starts_with('{') { Some(serde_json::from_str::<Json>(raw).ok()?) } else { None };
        let mut id = raw;
        if let Some(ref scope) = scope {
            let sheet_id = self.session.kdm()?.model().ids().sheets.get(self.sheet()?.0.active_sheet)?.object.as_str();
            if scope["sheet"].as_str()? != sheet_id {
                return None;
            }
            match scope["type"].as_str()? {
                "sheet" => id = sheet_id,
                "item" => id = scope["id"].as_str()?,
                "range" => {
                    let axis = |v: &Json, limit: u32| {
                        let a = u32::try_from(v.get(0)?.as_u64()?).ok()?;
                        let b = u32::try_from(v.get(1)?.as_u64()?).ok()?;
                        (a < b && b <= limit).then(|| (a, b - 1))
                    };
                    let (r0, r1) = axis(&scope["rows"], MAX_ROWS)?;
                    let (c0, c1) = axis(&scope["cols"], MAX_COLS)?;
                    let (x, y, r, b) = Self::cell_rect(sheet, RangeRef::new(CellRef::new(r0, c0), CellRef::new(r1, c1)));
                    return Some(vec![[x, y, r - x, b - y]]);
                }
                _ => return None,
            }
        }
        let offset = focus.get("offset").and_then(Json::as_u64).map(|offset| offset as usize);
        let anchor = target.get("anchor");
        if anchor.is_some_and(|a| a["object"] != focus["object"] || a["field"] != focus["field"]) {
            return None;
        }
        let start = anchor.and_then(|a| a["offset"].as_u64()).map(|v| v as usize);
        if let Some(frame) = self.drawing_anchor(id) {
            let (x, y) = Self::canvas_place(sheet, frame.cell, frame.dx, frame.dy);
            if let Some(offset) = offset {
                let shape = sheet.shapes.iter().find(|s| std::ptr::eq(&s.anchor, frame))?;
                return Some(self.shape_text_rects(shape, x, y, start, offset));
            }
            return Some(vec![[x, y, f64::from(frame.width), f64::from(frame.height)]]);
        }
        // Rule ranges may be disjoint. A table column and a thread's comment
        // belong to the geometry of the table column and thread they appear in.
        let (wb, _) = self.sheet()?;
        let kdm = self.session.kdm()?;
        let ids = kdm.model().ids().sheets.get(wb.active_sheet)?;
        let object = ObjectId::from_string(id);
        let rect = |r| {
            let (x, y, right, bottom) = Self::cell_rect(sheet, r);
            [x, y, right - x, bottom - y]
        };
        match kdm.kdm_state().object_type(&object).ok().as_deref() {
            Some("ConditionalFormat") => {
                let i = ids.features.cond_formats.iter().position(|o| o == &object)?;
                return Some(sheet.cond_formats.get(i)?.ranges.iter().copied().map(rect).collect());
            }
            Some("Validation") => {
                let i = ids.features.validations.iter().position(|o| o == &object)?;
                return Some(sheet.validations.get(i)?.ranges.iter().copied().map(rect).collect());
            }
            Some("TableColumn") => {
                for (table, tid) in sheet.tables.iter().zip(&ids.features.tables) {
                    if let Some(i) = kdm.kdm_state().list(tid, "columns").ok()?.iter().position(|o| o == &object) {
                        let col = table.range.start.col.checked_add(u32::try_from(i).ok()?)?;
                        return Some(vec![rect(RangeRef::new(CellRef::new(table.range.start.row, col), CellRef::new(table.range.end.row, col)))]);
                    }
                }
            }
            Some("Group") if kdm.kdm_state().get(&object, "sheet").ok()?.as_str() == Some(ids.object.as_str()) => {
                let key = u32::try_from(kdm.kdm_state().get(&object, "key").ok()?.as_u64()?).ok()?;
                let frame = kition_sheet_engine::cmd::drawing::group_object(sheet, key)?.frame;
                let (left, top) = sheet_corner(sheet);
                return Some(vec![[left + frame.x, top + frame.y, frame.width, frame.height]]);
            }
            // A thread's comment is drawn where its thread is.
            Some("Comment") => {
                for thread in kdm.kdm_state().objects_of_type("CommentThread") {
                    if kdm.kdm_state().list(&thread, "comments").is_ok_and(|items| items.contains(&object)) {
                        return self.visible_range(thread.as_str()).map(|r| vec![rect(r)]);
                    }
                }
            }
            _ => {}
        }
        let range = self.visible_range(id)?;
        if let Some(end) = offset {
            let cell = range.start;
            let edit = Edit::new(&self.content(cell), sheet.cell(cell).and_then(|c| c.rich.as_deref()), true);
            let layout = self.cell_edit_layout(&edit, cell, 0.0, 0.0, 1.0)?;
            let (from, to) = start.map_or((end, end), |n| (n.min(end), n.max(end)));
            if from == to {
                let line = layout.line_of(end)?;
                return Some(vec![[layout.start + line.x(end), line.baseline - layout.ascent, 1.0, layout.ascent + layout.descent]]);
            }
            return Some(
                layout
                    .lines
                    .iter()
                    .filter_map(|line| {
                        let lo = from.max(line.first);
                        let hi = to.min(line.first + line.stops.len().saturating_sub(1));
                        (lo < hi).then(|| {
                            [layout.start + line.x(lo), line.baseline - layout.ascent, line.x(hi) - line.x(lo), layout.ascent + layout.descent]
                        })
                    })
                    .collect(),
            );
        }
        let range = sheet.merges.iter().find(|m| range.start == range.end && m.contains(range.start)).copied().unwrap_or(range);
        let (x, y, r, b) = Self::cell_rect(sheet, range);
        Some(vec![[x, y, r - x, b - y]])
    }

    fn shape_text_rects(&self, shape: &kition_sheet_engine::model::Shape, x: f64, y: f64, start: Option<usize>, end: usize) -> Vec<[f64; 4]> {
        let Some((wb, _)) = self.sheet() else { return Vec::new() };
        let text = kition_sheet_engine::shape_text::shape_text(shape);
        let measure = |run: &kition_sheet_engine::shape_text::ShapeTextRun, size: f32, s: &str| {
            Line { font: &self.shape_face(&wb.theme, run).face, size, text: s }.width() as f32
        };
        let pieces = kition_sheet_engine::shape_text::layout(&text, shape.anchor.width, shape.anchor.height, &measure);
        let mut seen = 0;
        let mut rects = Vec::new();
        for piece in &pieces {
            let next = seen + piece.text.chars().count();
            let point = |offset: usize| {
                let prefix: String = piece.text.chars().take(offset.saturating_sub(seen)).collect();
                x + f64::from(piece.x + measure(piece.run, piece.size, &prefix))
            };
            let from = start.unwrap_or(end).min(end).max(seen);
            let to = start.unwrap_or(end).max(end).min(next);
            if from < to || (start.is_none() && end >= seen && end <= next) {
                rects.push([point(from), y + f64::from(piece.baseline - piece.size), (point(to) - point(from)).max(1.0), f64::from(piece.size)]);
                if start.is_none() {
                    break;
                }
            }
            seen = next;
        }
        if rects.is_empty() && start.is_none() {
            rects.push([x + 2.0, y + 2.0, 1.0, 14.0]);
        }
        rects
    }

    /// The lease a request needs: `Ok(None)` when it needs none (a query, a plain move of the
    /// cell cursor, a new object that nobody else can be editing), `Err` when the scope cannot be
    /// computed (no KDM state yet, an unknown sheet or object). The editor refuses an `Err` while
    /// the host coordinates leases rather than running the edit unleased (L4).
    pub(super) fn lease_target(&self, params: &Json) -> Result<Option<String>, String> {
        let unknown = |what: &str| format!("cannot compute the lease scope: {what}");
        let (wb, _) = self.sheet().ok_or_else(|| unknown("no sheet"))?;
        let kind = params["kind"].as_str().ok_or_else(|| unknown("no request kind"))?;
        let command = params["command"].as_str().unwrap_or("");
        if kind == "write" && !kition_sheet_engine::find_command(command).is_some_and(|spec| spec.undoable && changes_document(command, true)) {
            return Ok(None);
        }
        // A new drawing object gets a new id: nobody else can be editing it, so it takes no lease
        // (Q11). Erasing ink changes strokes that exist, and keeps the sheet's lease.
        if CREATES_OBJECT.contains(&command) {
            return Ok(None);
        }
        let drawing_key =
            |value: &Json| value.as_u64().and_then(|n| u32::try_from(n).ok()).or_else(|| value.as_str()?.trim_start_matches("drawing:").parse().ok());
        let drawing = ["id", "chart", "from"]
            .into_iter()
            .find_map(|key| drawing_key(&params[key]))
            .or_else(|| params["ids"].as_array()?.first().and_then(drawing_key));
        let named = self
            .command_target_sheet(command, params, None)
            .or_else(|| params["sheet"].as_str()?.strip_prefix("sheet:")?.parse().ok().and_then(|id| ids::sheet_index(wb, id)));
        let named_cell = (command == "cell.set")
            .then(|| kition_sheet_engine::cmd::formulas::named_cell(wb, named.unwrap_or(wb.active_sheet), params["name"].as_str()?).ok())
            .flatten();
        let editing_cell = self.editing.as_ref().filter(|_| kind == "edit" || kind == "key").map(|_| self.edit_home());
        let si = editing_cell
            .map(|(si, _)| si)
            .or_else(|| named_cell.as_ref().map(|cell| cell.sheet))
            .or_else(|| drawing.and_then(|id| ids::drawing_sheet(wb, id).map(|(si, _)| si)))
            .or(named)
            .unwrap_or(wb.active_sheet);
        let sheet = wb.sheet(si).ok_or_else(|| unknown("no such sheet"))?;
        let kdm = self.session.kdm().ok_or_else(|| unknown("no KDM state"))?;
        let ids = kdm.model().ids().sheets.get(si).ok_or_else(|| unknown("no sheet object"))?;
        let sid = ids.object.as_str();
        let whole = || json!({"type":"sheet","sheet":sid}).to_string();
        let item = |id: String| json!({"type":"item","sheet":sid,"id":id}).to_string();
        if let Some(scope) = self.structural_scope(command, params, si, sid) {
            return Ok(Some(scope));
        }
        if kind == "sheet"
            || kind == "write"
            || matches!(command, "edit.paste" | "edit.pasteSpecial" | "edit.replace" | "drawing.connect" | "drawing.reconnect")
        {
            return Ok(Some(whole()));
        }
        let key = params["key"].as_str().unwrap_or("");
        let selected_drawing = self.session.selected_shape;
        if kind == "key" && selected_drawing.is_none() && self.editing.is_none() {
            if key == "Enter" && self.copy_live().is_some() {
                return Ok(Some(self.structural_scope("edit.paste", &json!({}), si, sid).unwrap_or_else(whole)));
            }
            if !matches!(key, "F2" | "Delete" | "Backspace") {
                return Ok(None);
            }
        }
        let mut cell = editing_cell.map(|(_, at)| at).or_else(|| named_cell.map(|target| target.at)).unwrap_or_else(|| self.active());
        if kind == "release" {
            return match &self.drag {
                Drag::Fill(drag) => match drag.aim {
                    filling::Aim::Clear(r) => Ok(Some(structural_scope::rectangle(sid, r))),
                    filling::Aim::Fill(target) => self
                        .structural_scope("edit.autoFill", &json!({"source":drag.source.a1(),"target":target.a1()}), si, sid)
                        .map(Some)
                        .ok_or_else(|| unknown("fill target")),
                    filling::Aim::Stay => Ok(None),
                },
                Drag::Move(drag) => {
                    let event = serde_json::from_value(params.clone()).map_err(|e| unknown(&e.to_string()))?;
                    let moved = self.move_release_params(drag, &event).ok_or_else(|| unknown("move target"))?;
                    self.structural_scope("edit.moveCells", &moved, si, sid).map(Some).ok_or_else(|| unknown("move target"))
                }
                Drag::Select { paint: true } => {
                    let selection = self.session.active().ok_or_else(|| unknown("no selection"))?.selection.current();
                    Ok(Some(structural_scope::rectangle(sid, selection)))
                }
                // A drawing's drag ends under the lease its press took; the editor reconfirms
                // that lease before the release commits (L2).
                _ => Ok(None),
            };
        }
        if let (Some(x), Some(y)) = (params["x"].as_f64(), params["y"].as_f64()) {
            let zoom = params["zoom"].as_f64().unwrap_or(1.0);
            // A pen stroke or a shape being drawn is a new object (Q11); the eraser and the lasso
            // touch objects that exist.
            if self.session.draw_shape.is_some() || kition_office_core::ink::InkTool::parse(&self.session.draw_tool).is_some() {
                return Ok(None);
            }
            if !self.session.draw_tool.is_empty() {
                return Ok(Some(whole()));
            }
            if let Some(id) = self.drawing_handle_at(x, y, zoom) {
                return self.drawing_id(si, id).map(|id| Some(item(id))).ok_or_else(|| unknown("drawing object"));
            }
            if let Some(id) = self.drawing_at(x, y, 4.0 / zoom.max(0.05)).and_then(|o| o.id.parse::<u32>().ok()) {
                return self.drawing_id(si, id).map(|id| Some(item(id))).ok_or_else(|| unknown("drawing object"));
            }
            if let Some((rows, line)) = self.heading_edge(x, y, zoom) {
                let spans = self.resize_lines(rows, line);
                let (command, key) = if rows { ("row.setHeight", "rows") } else { ("column.setWidth", "cols") };
                return Ok(Some(self.structural_scope(command, &json!({(key):spans}), si, sid).unwrap_or_else(whole)));
            }
            if self.on_fill_handle(x, y, zoom) {
                if params["action"] == "doubleClick" {
                    // No source or nothing beside it: the double-click fills nothing.
                    let Some(src) = self.fill_source() else { return Ok(None) };
                    let Some(dest) = self.fill_beside_target(src) else { return Ok(None) };
                    return self
                        .structural_scope("edit.autoFill", &json!({"source":src.a1(),"target":dest.a1()}), si, sid)
                        .map(Some)
                        .ok_or_else(|| unknown("fill target"));
                }
                return Ok(None);
            }
            if self.on_selection_border(x, y, zoom) || self.session.format_painter.is_some() {
                return Ok(None);
            }
            match self.hit(x, y) {
                Hit::Group { rows, start, end, hidden } => {
                    return self
                        .structural_scope(if hidden { "data.showDetail" } else { "data.hideDetail" }, &Self::outline_range(rows, start, end), si, sid)
                        .map(Some)
                        .ok_or_else(|| unknown("outline group"));
                }
                Hit::Level { rows, level } => {
                    let lines = if rows { &sheet.rows } else { &sheet.cols };
                    let areas = (1..=outline_levels(lines)).flat_map(|l| {
                        outline_groups(lines, l).into_iter().filter_map(move |(start, end, hidden)| ((l >= level) != hidden).then_some((start, end)))
                    });
                    return Ok(structural_scope::line_scopes(sid, rows, areas));
                }
                _ => {}
            }
            if kind == "pointer" && self.checkbox_at(x, y).is_none() {
                return Ok(None);
            }
            if let Hit::Cell(at) = self.hit(x, y) {
                cell = at;
            }
        } else if kind == "object" || (selected_drawing.is_some() && (matches!(kind, "edit" | "key") || command.starts_with("format."))) {
            if params["ids"].as_array().is_some_and(|ids| ids.len() > 1) || (drawing.is_none() && !self.also_selected.is_empty()) {
                return Ok(Some(whole()));
            }
            return Ok(Some(drawing.or(self.session.selected_shape).and_then(|id| self.drawing_id(si, id)).map(item).unwrap_or_else(whole)));
        }
        let explicit = params["range"].as_str().or(params["cell"].as_str()).or(params["at"].as_str()).and_then(crate::place::area);
        let selected_range = kind == "range" || (kind == "key" && self.editing.is_none() && matches!(key, "Backspace" | "Delete"));
        let mut range = explicit
            .or_else(|| selected_range.then(|| self.session.doc().ok()?.selection.ranges.iter().copied().reduce(|a, b| a.union(&b))).flatten())
            .unwrap_or_else(|| single(cell));
        if let Some(values) = params["values"].as_array() {
            let rows = u32::try_from(values.len()).unwrap_or(MAX_ROWS).saturating_sub(1);
            let cols = values.iter().map(|v| v.as_array().map_or(1, Vec::len)).max().unwrap_or(1).saturating_sub(1);
            range.end.row = (range.start.row.saturating_add(rows)).min(MAX_ROWS - 1);
            range.end.col = (range.start.col.saturating_add(u32::try_from(cols).unwrap_or(MAX_COLS))).min(MAX_COLS - 1);
        }
        for merged in &sheet.merges {
            if range.intersects(merged) {
                range = range.union(merged);
            }
        }
        Ok(Some(json!({"type":"range","sheet":sid,"rows":[range.start.row,range.end.row+1],"cols":[range.start.col,range.end.col+1]}).to_string()))
    }
}
