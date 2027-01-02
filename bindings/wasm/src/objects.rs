//! Drawing objects under the select tool: a press on a shape selects it, a drag moves it, its
//! handles resize and turn it, its adjust handles (the yellow dots) reshape it (through the
//! gestures Kition's kits share, `kition_office_core::edit`), and typing on a selected shape edits its
//! text. A gesture changes nothing while it runs: its preview is an overlay, and the release runs
//! one `drawing.transform` or, for an adjust handle, one `drawing.format` (one undo step); Escape
//! drops it. The shape's text being typed is drawn with the shape, as the cell being typed is.

use kition_kit::tools::{PointerAction, ToolMods, ToolOverlay, ToolPointer};
use kition_office_core::edit::{Gesture, HandleHit, Mods, Preview, adjust_handles, box_handles, hit_adjust, hit_handle};
use kition_office_core::ink::{EraserGesture, InkGesture, InkTool};
use kition_office_core::kurbo::{Affine, Vec2};
use kition_office_core::model::{DrawingObject, ObjectKind};
use kition_office_core::ops::{DrawingOp, FrameChange};
use kition_office_core::{Point, Xfrm};
use kition_sheet_engine::Selection;
use kition_sheet_engine::cmd::lengths;
use kition_sheet_engine::model::{Shape, ShapeKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::{ACCENT, Drag, SheetDocument, engine_error, header_h, header_w, ids, sheet_corner};

/// Handle hit radius in screen pixels.
const REACH_PX: f64 = 4.0;
const HANDLE: [u8; 4] = [255, 255, 255, 255];
/// Adjust handles are yellow.
const ADJUST: [u8; 4] = [255, 214, 0, 255];

/// An object that had the keyboard is gone, and the person used no cell since and chose nothing: what they press next may
/// be meant for it. A command of theirs ends it where [`SheetDocument::used_cells`] says so.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Gone {
    /// They deleted it with a key. Another Delete is not for the cell under it; typing is for the cell, as it shows.
    Deleted,
    /// Someone else deleted it: nothing pressed or typed is for the cell.
    Lost,
}

/// Said of a cell or an object that was being typed in.
pub(crate) const REMOVED: &str = "Another editor removed the object you were editing.";
const LOST: &str = "The object you had selected isn't there any more. To type in a cell, click the cell first.";
const DELETED: &str = "No object is selected now. To clear cells, click them first.";

/// The text of a shape being typed, before it is set.
#[derive(Clone, PartialEq)]
pub(crate) struct ShapeEdit {
    pub id: u32,
    pub text: String,
}

impl ShapeEdit {
    /// Shape `of` as it looks with the text typed so far; an icon shows words once it has some.
    pub(crate) fn shown(&self, of: &Shape) -> Shape {
        let mut shape = of.clone();
        shape.set_text(&self.text);
        if shape.kind == ShapeKind::Icon && !self.text.is_empty() {
            shape.kind = ShapeKind::Shape;
        }
        shape
    }
}

/// A gesture under way and its latest preview.
/// A pen stroke or an eraser drag under way (`KitDrawing 1.2`, DR20): previewed while the pointer
/// moves, one `drawing.ink` or `drawing.erase` on release, nothing on Escape.
pub(crate) enum InkDrag {
    Pen { gesture: InkGesture, zoom: f64 },
    Eraser { gesture: EraserGesture },
}

pub(crate) struct ObjectDrag {
    gesture: Gesture,
    preview: Preview,
    /// A connector's end being dragged (instead of `gesture`), and its frame now.
    end: Option<(kition_office_core::connect::EndDrag, Xfrm)>,
    /// A shape from Insert › Shapes being drawn (instead of `gesture`), and its frame now.
    create: Option<(kition_office_core::connect::CreateDrag, Xfrm)>,
}

/// Whether an object of `kind` has the handle that turns it: the engine turns shapes and text boxes alone.
fn turns(kind: &ObjectKind) -> bool {
    !matches!(kind, ObjectKind::Chart | ObjectKind::Ink | ObjectKind::Group | ObjectKind::Picture)
}

/// Holds the frame of a chart resized from `was` by `handle` at the smallest a chart is given: an
/// edge dragged further, or past the one across from it, stops there (a chart does not mirror).
/// `centred`: both edges move.
fn hold_chart(now: &mut Xfrm, was: &Xfrm, handle: u8, centred: bool) {
    let least = lengths::smallest_chart();
    let hold = |start: f64, size: f64, first_edge: bool| match (centred, first_edge) {
        (true, _) => start + (size - least) / 2.0,
        (_, true) => start + size - least,
        _ => start,
    };
    if now.flip_h || now.width != was.width && now.width < least {
        (now.x, now.width, now.flip_h) = (hold(was.x, was.width, matches!(handle, 0 | 6 | 7)), least, false);
    }
    if now.flip_v || now.height != was.height && now.height < least {
        (now.y, now.height, now.flip_v) = (hold(was.y, was.height, matches!(handle, 0..=2)), least, false);
    }
}

impl SheetDocument {
    /// Where the active sheet's corner is on the canvas ([`sheet_corner`]): what objects' places on
    /// the sheet are from.
    fn corner(&self) -> Vec2 {
        self.sheet().map(|(_, sheet)| sheet_corner(sheet)).unwrap_or_default().into()
    }

    /// The place on the sheet under a place on the canvas.
    fn sheet_point(&self, x: f64, y: f64) -> Point {
        Point::new(x, y) - self.corner()
    }

    /// The topmost object under a place on the canvas, but not behind the headings.
    pub(crate) fn drawing_at(&self, x: f64, y: f64, reach: f64) -> Option<DrawingObject> {
        let (_, sheet) = self.sheet()?;
        if x < header_w(sheet) || y < header_h(sheet) {
            return None;
        }
        kition_office_core::edit::hit_topmost(&self.drawing_objects(), self.sheet_point(x, y), reach).cloned()
    }

    /// Runs a gesture's command, whose lengths are the canvas's pixels.
    fn run_in_pixels(&mut self, command: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
        self.session.execute(command, lengths::in_points(command, params)).map_err(engine_error)
    }

    /// The active sheet's drawing objects (shapes, then the charts over them), bottom to top, as
    /// the shared model describes them, their frames in the canvas's pixels.
    pub(crate) fn drawing_objects(&self) -> Vec<DrawingObject> {
        let Ok(doc) = self.session.doc() else { return Vec::new() };
        let mut objects = kition_sheet_engine::cmd::drawing::placed_objects(&doc.wb);
        // A picture on hidden rows or columns alone does not show, and nothing can be done to it there.
        let Some(sheet) = doc.wb.active() else { return objects };
        let unseen = sheet.images.iter().filter(|image| {
            let (_, _, width, height) = sheet.shown_box(&image.anchor);
            width <= 0.0 || height <= 0.0
        });
        let unseen: std::collections::HashSet<String> = unseen.map(|image| image.id.to_string()).collect();
        objects.retain(|object| unseen.is_empty() || !unseen.contains(&object.id));
        objects
    }

    /// What a button that arranges the selected objects runs: a command and its values. `None` for the others.
    pub(crate) fn on_selected(&self, id: &str) -> Option<(&'static str, Json)> {
        let chosen = || self.session.selected_shape.into_iter().chain(self.also_selected.iter().copied());
        let ids = || chosen().map(|id| id.to_string()).collect::<Vec<_>>();
        Some(match id {
            "arrange.bringForward" => ("drawing.arrange", json!({ "ids": ids(), "order": "forward" })),
            "arrange.sendBackward" => ("drawing.arrange", json!({ "ids": ids(), "order": "backward" })),
            "arrange.rotate" => ("drawing.transform", json!({ "ids": ids(), "rotateBy": 90 })),
            "arrange.group" => ("drawing.group", json!({ "ids": ids() })),
            // Its window asks for the edge. Objects of one kind line up with each other.
            "arrange.align" => {
                let kind = chosen().next().zip(self.sheet()).and_then(|(id, (_, sheet))| ids::drawing_kind(sheet, id));
                let kind = if kind == Some("picture") { "image" } else { kind.unwrap_or("shape") };
                ("arrange.align", json!({ "kind": kind, "ids": chosen().collect::<Vec<_>>(), "horizontal": "left" }))
            }
            _ => return None,
        })
    }

    /// Whether `id` arranges selected objects and its command would refuse those selected, or too few are: an
    /// editor shows it grey.
    pub(crate) fn wants_objects(&self, id: &str) -> bool {
        let Some((command, params)) = self.on_selected(id) else { return false };
        let Some((wb, _)) = self.sheet() else { return false };
        let chosen = self.also_selected.len() + usize::from(self.session.selected_shape.is_some());
        chosen == 0 || (id == "arrange.align" && !self.of_one_kind()) || kition_sheet_engine::cmd::drawing::refusal(wb, command, &params).is_some()
    }

    fn of_one_kind(&self) -> bool {
        let Some((_, sheet)) = self.sheet() else { return false };
        let mut kinds = self.session.selected_shape.into_iter().chain(self.also_selected.iter().copied()).map(|id| ids::drawing_kind(sheet, id));
        let first = kinds.next();
        kinds.all(|kind| Some(kind) == first)
    }

    /// Selects nothing in place of an object that is not on the sheet shown any more, or is in a group now: a key
    /// pressed next is for the cells again, as they show.
    pub(crate) fn drop_lost_objects(&mut self) {
        if self.session.selected_shape.is_none() && self.also_selected.is_empty() {
            return;
        }
        let Ok(doc) = self.session.doc() else { return };
        let Some(sheet) = doc.wb.active() else { return };
        let (chosen, also) = (self.session.selected_shape, std::mem::take(&mut self.also_selected));
        let mut kept = chosen.into_iter().chain(also.iter().copied()).filter(|id| ids::selectable(sheet, *id));
        let first = kept.next();
        let rest: Vec<u32> = kept.collect();
        if first != chosen || rest != also {
            self.edits += 1;
        }
        (self.session.selected_shape, self.also_selected) = (first, rest);
    }

    /// Whether the object selected is gone without this person's doing (someone else deleted it). The others selected with
    /// it stay so. With none, nothing is selected, and [`Gone::Lost`] keeps what they press and type from the cells.
    pub(crate) fn object_lost(&mut self) -> bool {
        let there = |id| self.session.doc().ok().and_then(|doc| doc.wb.active()).is_some_and(|sheet| ids::selectable(sheet, id));
        if self.session.selected_shape.is_none_or(there) {
            return false;
        }
        self.drop_lost_objects();
        if self.session.selected_shape.is_some() {
            return false;
        }
        self.gone = Some(Gone::Lost);
        true
    }

    /// Someone else's change came in: of several objects selected, those still there stay selected, at once.
    pub(crate) fn keep_the_others_selected(&mut self) {
        let sheet = self.session.doc().ok().and_then(|doc| doc.wb.active());
        if sheet.is_some_and(|sheet| self.also_selected.iter().any(|id| ids::selectable(sheet, *id))) {
            self.drop_lost_objects();
        }
    }

    /// The sheet shown and the cells selected on it.
    pub(crate) fn chosen_cells(&self) -> Option<(usize, Selection)> {
        let doc = self.session.doc().ok()?;
        Some((doc.wb.active_sheet, doc.selection.clone()))
    }

    /// Whether this person used the cells by `command`, which answered `answer` (`None` when refused), so that the keys are
    /// for them again ([`Gone`]): other cells are selected than before it (`chosen`), one is being typed in, or it is a
    /// command for cells, also for the ones selected already. Undo is none. Every command of theirs is asked here alone.
    pub(crate) fn used_cells(&self, command: &str, params: &Json, answer: Option<&Json>, chosen: Option<(usize, Selection)>) -> bool {
        if self.editing.is_some() || chosen != self.chosen_cells() {
            return true;
        }
        let Some(answer) = answer else { return false };
        match command {
            // The formula bar, which also enters with one call (its tick); `peek` is the editor asking.
            "editor.formula" => params.get("peek").and_then(Json::as_bool) != Some(true),
            // Nothing was there to paste, or the press was on no cell.
            "edit.paste" | "edit.pasteSpecial" => answer.get("pasted") != Some(&Json::Null),
            "editor.contextMenu" => answer.get("target").is_some_and(Json::is_string),
            "edit.find" => answer.get("cell").is_some(),
            "edit.goTo" | "edit.goToSpecial" | "edit.selectAll" | "cell.set" => true,
            _ => command.starts_with("select.") && command != "select.stats",
        }
    }

    /// Whether a key (`Some`) or typed text is for an object that is gone, so for no cell; the person is told. Any other
    /// key is for the cells again.
    fn for_gone_object(&mut self, key: Option<&str>) -> bool {
        let just_lost = self.object_lost();
        if self.session.selected_shape.is_some() {
            self.gone = None;
        }
        let delete = matches!(key, Some("Delete" | "Backspace"));
        let why = match self.gone {
            Some(Gone::Lost) if just_lost || delete || key.is_none() => LOST,
            Some(Gone::Deleted) if delete => DELETED,
            _ => {
                self.gone = None;
                return false;
            }
        };
        self.notify(why);
        true
    }

    /// The drawing object's gesture under way.
    fn object_gesture(&self) -> Option<&ObjectDrag> {
        match &self.drag {
            Drag::Object(drag) => Some(drag.as_ref()),
            _ => None,
        }
    }

    fn selected_object(&self) -> Option<DrawingObject> {
        let id = self.session.selected_shape?.to_string();
        self.drawing_objects().into_iter().find(|o| o.id == id)
    }

    /// Selected-object handles protrude beyond the shape hit by a normal press.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn drawing_handle_at(&self, x: f64, y: f64, zoom: f64) -> Option<u32> {
        let object = self.selected_object()?;
        let point = self.sheet_point(x, y);
        let tolerance = REACH_PX / zoom.max(0.05);
        let rotate = turns(&object.kind);
        let handle =
            hit_handle(&object.frame, point, tolerance, rotate).is_some() || hit_adjust(&object.frame, &object.geometry, point, tolerance).is_some();
        handle.then_some(self.session.selected_shape).flatten()
    }

    /// Whether object `id` is an icon, whose text is its name and is not drawn.
    fn is_icon(&self, id: &str) -> bool {
        self.sheet().is_some_and(|(_, sheet)| sheet.shapes.iter().any(|s| s.kind == ShapeKind::Icon && s.id.to_string() == id))
    }

    /// The words an object shows.
    fn shown_text(&self, o: &DrawingObject) -> String {
        o.text.as_ref().filter(|_| !self.is_icon(&o.id)).map(|t| t.text()).unwrap_or_default()
    }

    /// Sets the shape being typed, entering what was typed into the shape before.
    pub(crate) fn finish_shape_text(&mut self) -> Result<(), String> {
        if let Some(edit) = self.shape_edit.take() {
            self.edits += 1;
            // An icon given no words stays an icon; any words, its name's too, are written on it.
            let id = edit.id.to_string();
            let shown = self.drawing_objects().iter().find(|o| o.id == id).map(|o| self.shown_text(o));
            if shown.as_ref() != Some(&edit.text) {
                self.session.execute("drawing.text", json!({ "ids": [id], "text": edit.text })).map_err(engine_error)?;
            }
        }
        Ok(())
    }

    /// A press or a double-click for drawing objects (a pen's or the eraser's first); `true`
    /// when it was theirs.
    pub(crate) fn object_press(&mut self, event: &ToolPointer) -> Result<bool, String> {
        let p = self.sheet_point(event.x, event.y);
        if let Some(handled) = self.ink_press(event, p)? {
            return Ok(handled);
        }
        let tol = REACH_PX / event.zoom.max(0.05);
        match event.action {
            PointerAction::Down => {
                // A selected shape's adjust handles, then its other handles, then the topmost shape
                // under the pointer.
                // A shape chosen in Insert › Shapes: this drag draws it.
                if let Some(preset) = self.session.draw_shape.clone() {
                    self.finish_shape_text()?;
                    let drag = kition_office_core::connect::CreateDrag::start(&preset, p, &self.drawing_objects(), tol * 1.5);
                    let frame = drag.frame();
                    self.drag = Drag::Object(Box::new(ObjectDrag {
                        gesture: Gesture::moving(Vec::new(), p),
                        preview: Preview { frames: Vec::new() },
                        end: None,
                        create: Some((drag, frame)),
                    }));
                    return Ok(true);
                }
                // A selected connector's end first: it drags onto another shape's site, or off.
                if let Some(o) = self.selected_object()
                    && let Some(end) = kition_office_core::connect::hit_end(&o, p, tol)
                {
                    self.finish_shape_text()?;
                    let drag = kition_office_core::connect::EndDrag::start(&o, end, &self.drawing_objects());
                    let frame = drag.frame();
                    self.drag = Drag::Object(Box::new(ObjectDrag {
                        gesture: Gesture::moving(Vec::new(), p),
                        preview: Preview { frames: Vec::new() },
                        end: Some((drag, frame)),
                        create: None,
                    }));
                    return Ok(true);
                }
                if let Some(o) = self.selected_object().filter(|o| matches!(o.kind, ObjectKind::Shape | ObjectKind::TextBox))
                    && let Some(index) = hit_adjust(&o.frame, &o.geometry, p, tol)
                {
                    self.finish_shape_text()?;
                    let gesture = Gesture::adjusting(o.id.clone(), o.frame, o.geometry.clone(), index);
                    self.drag = Drag::Object(Box::new(ObjectDrag { gesture, preview: Preview { frames: Vec::new() }, end: None, create: None }));
                    return Ok(true);
                }
                if let Some(o) = self.selected_object().filter(|o| o.kind != ObjectKind::Ink)
                    && let Some(h) = hit_handle(&o.frame, p, tol, turns(&o.kind))
                {
                    self.finish_shape_text()?;
                    let gesture = match h {
                        HandleHit::Resize(i) => Gesture::resizing(o.id.clone(), i, o.frame, p),
                        HandleHit::Rotate => Gesture::rotating(vec![(o.id.clone(), o.frame)], &o.frame, p),
                    };
                    self.drag = Drag::Object(Box::new(ObjectDrag { gesture, preview: Preview { frames: Vec::new() }, end: None, create: None }));
                    return Ok(true);
                }
                let Some(hit) = self.drawing_at(event.x, event.y, tol) else {
                    self.also_selected.clear();
                    self.finish_shape_text()?;
                    if self.session.selected_shape.take().is_some() {
                        self.edits += 1;
                    }
                    return Ok(false);
                };
                let id: u32 = hit.id.parse().map_err(|_| "a shape id is a number".to_string())?;
                // A click in the shape being typed keeps typing.
                if self.shape_edit.as_ref().is_some_and(|e| e.id == id) {
                    return Ok(true);
                }
                // Shift adds the object to the selection (for Group); it does not drag.
                if event.mods.shift && self.session.selected_shape.is_some_and(|s| s != id) {
                    if !self.also_selected.contains(&id) {
                        self.also_selected.push(id);
                        self.edits += 1;
                    }
                    return Ok(true);
                }
                self.also_selected.clear();
                self.finish_shape_text()?;
                self.commit()?;
                self.session.selected_shape = Some(id);
                self.edits += 1;
                self.drag = Drag::Object(Box::new(ObjectDrag {
                    gesture: Gesture::moving(vec![(hit.id.clone(), hit.frame)], p),
                    preview: Preview { frames: Vec::new() },
                    end: None,
                    create: None,
                }));
                Ok(true)
            }
            PointerAction::DoubleClick => {
                let Some(hit) = self.drawing_at(event.x, event.y, tol) else { return Ok(false) };
                // A chart has no text of a shape's: its titles are set in Chart Design.
                if matches!(hit.kind, ObjectKind::Chart | ObjectKind::Ink) {
                    return Ok(true);
                }
                let id: u32 = hit.id.parse().map_err(|_| "a shape id is a number".to_string())?;
                self.session.selected_shape = Some(id);
                if self.shape_edit.is_none() {
                    self.shape_edit = Some(ShapeEdit { id, text: self.shown_text(&hit) });
                }
                self.edits += 1;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// A drawing object's gesture follows the pointer: its preview changes, the object does not.
    pub(crate) fn object_drag_to(&mut self, event: &ToolPointer) {
        let p = self.sheet_point(event.x, event.y);
        let tol = REACH_PX / event.zoom.max(0.05);
        let mods = Mods { shift: event.mods.shift, alt: event.mods.alt };
        let chart = self.selected_object().is_some_and(|o| o.kind == ObjectKind::Chart);
        let Drag::Object(drag) = &mut self.drag else { return };
        if let Some((end, frame)) = drag.end.as_mut() {
            *frame = end.drag(p, tol * 1.5).0;
        } else if let Some((create, frame)) = drag.create.as_mut() {
            *frame = create.drag(p, tol * 1.5, mods.shift);
        } else {
            drag.preview = drag.gesture.drag(p, mods, tol, None);
            if let Gesture::Resize { handle, orig, .. } = &drag.gesture
                && chart
            {
                for (_, frame) in &mut drag.preview.frames {
                    hold_chart(frame, orig, *handle, mods.alt);
                }
            }
        }
        self.edits += 1;
    }

    /// The release runs the gesture's one command: a reconnected end, the shape drawn, or the
    /// object's new frame or geometry.
    pub(crate) fn object_release(&mut self, drag: ObjectDrag) -> Result<(), String> {
        self.edits += 1;
        if let Some((end, _)) = &drag.end {
            self.run_in_pixels("drawing.reconnect", end.release())?;
            return Ok(());
        }
        if let Some((create, _)) = &drag.create {
            self.session.draw_shape = None;
            let (command, params, ends) = create.release();
            let params = lengths::in_points(command, params);
            // A line glued at one end is made and glued: one undo step takes both back.
            let id = self
                .session
                .one_step("Insert Drawing Object", |session| {
                    let made = session.execute(command, params)?;
                    let id = made.get("id").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
                    for (end, at) in ends {
                        let which = if end == 0 { "start" } else { "end" };
                        session.execute("drawing.reconnect", json!({ "ids": [id], "end": which, "to": at.id, "site": at.site }))?;
                    }
                    Ok(id)
                })
                .map_err(engine_error)?;
            // The new object is selected.
            self.session.selected_shape = id.parse().ok();
            return Ok(());
        }
        match drag.gesture.release(&drag.preview) {
            Some(DrawingOp::Transform(FrameChange::Set(frames))) => {
                if let Some((id, frame)) = frames.first() {
                    self.run_in_pixels("drawing.transform", json!({ "ids": [id], "frame": frame }))?;
                }
            }
            Some(DrawingOp::Format { ids, format }) => {
                self.session.execute("drawing.format", json!({ "ids": ids, "geometry": format.geometry })).map_err(engine_error)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// A press while the Draw tab holds a pen or the eraser begins a stroke or an erasing path
    /// instead of selecting; other events with no stroke under way do nothing. `None` when no pen
    /// or eraser is in use.
    fn ink_press(&mut self, event: &ToolPointer, p: Point) -> Result<Option<bool>, String> {
        let tool = self.session.draw_tool.clone();
        let pen = InkTool::parse(&tool);
        if pen.is_none() && tool != "eraser" {
            return Ok(None);
        }
        if event.action != PointerAction::Down {
            return Ok(Some(false));
        }
        self.finish_shape_text()?;
        let pressure = f64::from(event.pressure);
        self.drag = Drag::Ink(match pen {
            Some(tool) => {
                let state = kition_sheet_engine::cmd::draw::draw_state(&self.session);
                let color = kition_office_core::model::color_param(&state["color"]).ok();
                let width = state["width"].as_f64().unwrap_or(2.0);
                InkDrag::Pen { gesture: InkGesture::start(tool, color, width, p, pressure), zoom: event.zoom }
            }
            None => InkDrag::Eraser { gesture: EraserGesture::start(p, kition_sheet_engine::cmd::ink::ERASER_RADIUS) },
        });
        self.edits += 1;
        Ok(Some(true))
    }

    /// The stroke (the eraser's path) follows the pointer.
    pub(crate) fn ink_drag_to(&mut self, event: &ToolPointer) {
        let p = self.sheet_point(event.x, event.y);
        let pressure = f64::from(event.pressure);
        match &mut self.drag {
            Drag::Ink(InkDrag::Pen { gesture, .. }) => gesture.drag(p, pressure),
            Drag::Ink(InkDrag::Eraser { gesture }) => gesture.drag(p),
            _ => return,
        }
        self.edits += 1;
    }

    /// The release draws the stroke (`drawing.ink`) or erases along the path (`drawing.erase`). A
    /// click that did not move draws nothing: no dot is left where the pen was only pressed.
    pub(crate) fn ink_release(&mut self, drag: InkDrag) -> Result<(), String> {
        self.edits += 1;
        match drag {
            InkDrag::Pen { gesture, .. } => {
                let stroke = gesture.release();
                if stroke.points.len() < 2 {
                    return Ok(());
                }
                self.run_in_pixels("drawing.ink", json!({ "strokes": [stroke] }))?;
            }
            InkDrag::Eraser { gesture } => {
                let path: Vec<[f64; 2]> = gesture.path().iter().map(|q| [q.x, q.y]).collect();
                self.run_in_pixels("drawing.erase", json!({ "path": path, "radius": gesture.radius }))?;
            }
        }
        Ok(())
    }

    /// The stroke being drawn, or the eraser's path.
    pub(crate) fn ink_overlays(&self, out: &mut Vec<ToolOverlay>) {
        let Drag::Ink(drag) = &self.drag else { return };
        let corner = self.corner();
        let path = |pts: &mut dyn Iterator<Item = Point>| {
            let mut d = String::new();
            for (i, q) in pts.enumerate() {
                let Point { x, y } = q + corner;
                d.push_str(&format!("{}{x:.1},{y:.1} ", if i == 0 { "M" } else { "L" }));
            }
            d
        };
        match drag {
            InkDrag::Pen { gesture, zoom } => {
                let s = gesture.preview();
                // As the stroke is drawn once it is on the sheet: its colour as see-through as it
                // and its pen are, its width points.
                let [r, g, b, a] = match (s.color.as_ref(), self.session.doc()) {
                    (Some(c), Ok(d)) => kition_sheet_chart::paint_rgba(c, &d.wb.theme),
                    _ => None,
                }
                .unwrap_or([0, 0, 0, 255]);
                let alpha = (f64::from(a) * s.tool.alpha()).round() as u8;
                let width = (lengths::to_px(s.width) * zoom).max(1.0) as f32;
                let mut pts = s.path().into_iter();
                out.push(ToolOverlay::Path { d: path(&mut pts), color: [r, g, b, alpha], width, dashed: false });
            }
            InkDrag::Eraser { gesture } => {
                let mut pts = gesture.path().iter().copied();
                out.push(ToolOverlay::Path { d: path(&mut pts), color: [120, 120, 120, 160], width: 2.0, dashed: true });
            }
        }
    }

    /// Whether Escape cancels something: typing in a cell (`key`), or in `object_key` a gesture,
    /// a shape chosen to draw, typing in a shape, or a selected object.
    pub(crate) fn escape_cancels(&self) -> bool {
        self.editing.is_some()
            || self.shape_edit.is_some()
            || self.drag.cancels()
            || self.session.draw_shape.is_some()
            || !self.session.draw_tool.is_empty()
            || self.selected_object().is_some()
            || self.session.format_painter.is_some()
            || self.copy_live().is_some()
    }

    pub(crate) fn object_key(&mut self, key: &str, mods: ToolMods) -> Result<bool, String> {
        // Escape puts down a shape chosen to draw, or the Draw tab's pen or eraser: the grid's
        // select tool is in hand again.
        if key == "Escape" && (self.session.draw_shape.is_some() || !self.session.draw_tool.is_empty()) {
            self.session.draw_shape = None;
            self.session.draw_tool.clear();
            self.edits += 1;
            return Ok(true);
        }
        if let Some(edit) = self.shape_edit.as_mut() {
            match key {
                "Backspace" => {
                    edit.text.pop();
                }
                "Enter" if !mods.shift => edit.text.push('\n'),
                "Enter" => edit.text.push('\n'),
                "Escape" => self.finish_shape_text()?,
                _ => return Ok(true),
            }
            self.edits += 1;
            return Ok(true);
        }
        if self.for_gone_object(Some(key)) {
            return Ok(true);
        }
        let Some(id) = self.session.selected_shape else { return Ok(false) };
        // Every object selected, less one added with Shift that someone else deleted.
        self.drop_lost_objects();
        let all: Vec<String> = std::iter::once(&id).chain(&self.also_selected).map(u32::to_string).collect();
        let step = if mods.alt { 1.0 } else { 6.0 };
        let nudge = match key {
            "ArrowLeft" => Some((-step, 0.0)),
            "ArrowRight" => Some((step, 0.0)),
            "ArrowUp" => Some((0.0, -step)),
            "ArrowDown" => Some((0.0, step)),
            _ => None,
        };
        if let Some((dx, dy)) = nudge {
            self.run_in_pixels("drawing.transform", json!({ "ids": all, "dx": dx, "dy": dy }))?;
            return Ok(true);
        }
        match key {
            "Delete" | "Backspace" => {
                self.session.execute("drawing.delete", json!({ "ids": all })).map_err(engine_error)?;
                self.also_selected.clear();
                self.gone = Some(Gone::Deleted);
            }
            "Escape" => {
                self.session.selected_shape = None;
                self.also_selected.clear();
            }
            "Enter" | "F2" if self.selected_object().is_some_and(|o| !matches!(o.kind, ObjectKind::Chart | ObjectKind::Ink)) => {
                let text = self.selected_object().map(|o| self.shown_text(&o)).unwrap_or_default();
                self.shape_edit = Some(ShapeEdit { id, text });
            }
            _ => return Ok(false),
        }
        self.edits += 1;
        Ok(true)
    }

    /// Text inserted (Insert › Symbol) into drawing objects: at the end of the shape being typed,
    /// or after the selected shape's text, the shape then being typed. `true` when it was theirs.
    pub(crate) fn object_insert(&mut self, text: &str) -> bool {
        if self.shape_edit.is_none() && self.for_gone_object(None) {
            return true;
        }
        if self.shape_edit.is_none()
            && let Some(o) = self.selected_object().filter(|o| !matches!(o.kind, ObjectKind::Chart | ObjectKind::Ink))
            && let Some(id) = self.session.selected_shape
        {
            self.shape_edit = Some(ShapeEdit { id, text: self.shown_text(&o) });
        }
        let Some(edit) = self.shape_edit.as_mut() else { return false };
        if edit.text.chars().count() + text.chars().count() <= 32_767 {
            edit.text.push_str(text);
        }
        self.edits += 1;
        true
    }

    /// A font command (bold, italic, underline, font, size, colour) with shapes selected or one
    /// being typed: it formats all of their text (`None`: not theirs). The
    /// shape being typed takes its text first.
    pub(crate) fn shape_font(&mut self, command: &str, params: &serde_json::Value) -> Option<Result<serde_json::Value, String>> {
        if !matches!(command, "format.bold" | "format.italic" | "format.underline" | "format.fontName" | "format.fontSize" | "format.color") {
            return None;
        }
        let mut ids: Vec<u32> = self.shape_edit.as_ref().map(|e| e.id).into_iter().collect();
        if ids.is_empty() {
            ids.extend(self.session.selected_shape.filter(|_| self.selected_object().is_some()));
            ids.extend(self.also_selected.iter().copied());
        }
        // What is being typed goes in first and takes the format too: an icon given words is a shape.
        if let Err(e) = self.finish_shape_text() {
            return Some(Err(e));
        }
        let objects: Vec<DrawingObject> = self
            .drawing_objects()
            .into_iter()
            .filter(|o| {
                ids.iter().any(|id| o.id == id.to_string()) && matches!(o.kind, ObjectKind::Shape | ObjectKind::TextBox) && !self.is_icon(&o.id)
            })
            .collect();
        if objects.is_empty() {
            return None;
        }
        Some(self.format_shapes(command, params, objects))
    }

    fn format_shapes(&mut self, command: &str, params: &serde_json::Value, objects: Vec<DrawingObject>) -> Result<serde_json::Value, String> {
        // A toggle turns on unless every run already has it.
        let on = crate::edit::switch_name(command).and_then(|name| params.get(name)).and_then(serde_json::Value::as_bool);
        let all = |test: &dyn Fn(&kition_office_core::model::Run) -> bool| {
            objects.iter().flat_map(|o| o.text.iter().flat_map(|t| t.paragraphs.iter().flat_map(|p| p.runs.iter()))).all(test)
        };
        let set: Box<dyn Fn(&mut kition_office_core::model::Run)> = match command {
            "format.bold" => {
                let v = on.unwrap_or_else(|| !all(&|r| r.bold == Some(true)));
                Box::new(move |r| r.bold = v.then_some(true))
            }
            "format.italic" => {
                let v = on.unwrap_or_else(|| !all(&|r| r.italic == Some(true)));
                Box::new(move |r| r.italic = v.then_some(true))
            }
            "format.underline" => {
                let v = on.unwrap_or_else(|| {
                    params
                        .get("style")
                        .and_then(serde_json::Value::as_str)
                        .map_or_else(|| !all(&|r| r.underline.is_some_and(|u| u != kition_office_core::stored::Underline::None)), |s| s != "none")
                });
                Box::new(move |r| r.underline = v.then_some(kition_office_core::stored::Underline::Single))
            }
            "format.fontName" => {
                let name = params
                    .get("fontFamily")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .ok_or("format.fontName: missing `fontFamily` (the face, such as \"Calibri\")")?
                    .to_owned();
                Box::new(move |r| r.font_family = Some(name.clone()))
            }
            "format.fontSize" => {
                let size = params
                    .get("fontSize")
                    .and_then(serde_json::Value::as_f64)
                    .filter(|n| (1.0..=409.0).contains(n))
                    .ok_or("format.fontSize: `fontSize` is 1 to 409 points")?;
                Box::new(move |r| r.font_size = Some(size))
            }
            _ => {
                let color = kition_office_core::model::color_param(params.get("color").unwrap_or(&serde_json::Value::Null))
                    .map_err(|e| format!("format.color: `color`: {e}"))?;
                Box::new(move |r| r.color = Some(color.clone()))
            }
        };
        for o in objects {
            let Some(mut body) = o.text else { continue };
            for run in body.paragraphs.iter_mut().flat_map(|p| p.runs.iter_mut()) {
                set(run);
            }
            let paragraphs = serde_json::to_value(&body.paragraphs).map_err(|e| e.to_string())?;
            self.session.execute("drawing.text", json!({ "ids": [o.id], "text": { "paragraphs": paragraphs } })).map_err(engine_error)?;
        }
        self.edits += 1;
        Ok(json!({ "shapes": true }))
    }

    /// Typed text for drawing objects: into the shape being typed, or (a shape selected) its
    /// text replaced, as typing on a selected shape does. `true` when it was theirs.
    pub(crate) fn object_text(&mut self, text: &str) -> bool {
        if self.shape_edit.is_none() && self.for_gone_object(None) {
            return true;
        }
        if self.shape_edit.is_none()
            && let Some(id) =
                self.session.selected_shape.filter(|_| self.selected_object().is_some_and(|o| !matches!(o.kind, ObjectKind::Chart | ObjectKind::Ink)))
        {
            self.shape_edit = Some(ShapeEdit { id, text: String::new() });
        }
        let Some(edit) = self.shape_edit.as_mut() else { return false };
        if edit.text.chars().count() + text.chars().count() <= 32_767 {
            edit.text.push_str(text);
        }
        self.edits += 1;
        true
    }

    /// The selected shape's frame and handles, a gesture's preview, and the caret of the shape
    /// being typed.
    pub(crate) fn object_overlays(&self, out: &mut Vec<ToolOverlay>) {
        let corner = self.corner();
        let canvas = |p: Point| {
            let at = p + corner;
            [at.x, at.y]
        };
        // A shape being drawn: its outline (a line, or its box) as it would be.
        if let Some((create, f)) = self.object_gesture().and_then(|d| d.create.as_ref()) {
            let d = if kition_office_core::connect::is_line_preset(&create.preset) {
                let (p0, p1) = kition_office_core::connect::line_ends(f);
                let ([x0, y0], [x1, y1]) = (canvas(p0), canvas(p1));
                format!("M{x0:.1},{y0:.1} L{x1:.1},{y1:.1}")
            } else {
                let o = DrawingObject { frame: *f, geometry: kition_office_core::model::Geometry::preset(&create.preset), ..Default::default() };
                let path = kition_office_core::edit::outline(&o).outline();
                (Affine::translate(corner) * f.affine() * path).to_svg()
            };
            out.push(ToolOverlay::Path { d, color: ACCENT, width: 1.5, dashed: false });
            return;
        }
        let Some(o) = self.selected_object() else { return };
        let quad = |f: &Xfrm| {
            let a = f.affine();
            let pts = [(0.0, 0.0), (f.width, 0.0), (f.width, f.height), (0.0, f.height)].map(|(x, y)| canvas(a * Point::new(x, y)));
            format!(
                "M{:.1},{:.1} L{:.1},{:.1} L{:.1},{:.1} L{:.1},{:.1} Z",
                pts[0][0], pts[0][1], pts[1][0], pts[1][1], pts[2][0], pts[2][1], pts[3][0], pts[3][1]
            )
        };
        // A connector's end under way: the line as it would be.
        if let Some((_, f)) = self.object_gesture().and_then(|d| d.end.as_ref()) {
            let (p0, p1) = kition_office_core::connect::line_ends(f);
            let ([x0, y0], [x1, y1]) = (canvas(p0), canvas(p1));
            out.push(ToolOverlay::Path { d: format!("M{x0:.1},{y0:.1} L{x1:.1},{y1:.1}"), color: ACCENT, width: 1.5, dashed: false });
            for [x, y] in [[x0, y0], [x1, y1]] {
                out.push(ToolOverlay::Anchor { x, y, color: ADJUST, filled: true, size: 8.0 });
            }
            return;
        }
        // An adjust handle under way: the shape's new outline.
        if let Some((_, path)) = self.object_gesture().and_then(|d| d.gesture.preview_outline()) {
            let shifted = Affine::translate(corner) * path;
            out.push(ToolOverlay::Path { d: quad(&o.frame), color: ACCENT, width: 1.0, dashed: true });
            out.push(ToolOverlay::Path { d: shifted.to_svg(), color: ACCENT, width: 1.5, dashed: false });
            return;
        }
        let preview = self.object_gesture().and_then(|d| d.preview.frames.first().map(|(_, f)| *f));
        out.push(ToolOverlay::Path { d: quad(&o.frame), color: ACCENT, width: 1.0, dashed: preview.is_some() });
        if let Some(f) = preview {
            out.push(ToolOverlay::Path { d: quad(&f), color: ACCENT, width: 1.5, dashed: false });
            return;
        }
        // Objects added with Shift: their frames.
        let objects = self.drawing_objects();
        for id in &self.also_selected {
            if let Some(other) = objects.iter().find(|x| x.id == id.to_string()) {
                out.push(ToolOverlay::Path { d: quad(&other.frame), color: ACCENT, width: 1.0, dashed: false });
            }
        }
        // Ink only moves: its frame, without handles.
        if self.shape_edit.is_none() && o.kind != ObjectKind::Ink {
            let (pts, rot) = box_handles(&o.frame);
            for q in pts {
                let [x, y] = canvas(q);
                out.push(ToolOverlay::Anchor { x, y, color: HANDLE, filled: true, size: 8.0 });
            }
            if turns(&o.kind) {
                let [x, y] = canvas(rot);
                out.push(ToolOverlay::Anchor { x, y, color: ACCENT, filled: true, size: 8.0 });
            }
            // A connector's ends, which drag onto other shapes' sites.
            if kition_office_core::connect::is_connector(&o) {
                let (p0, p1) = kition_office_core::connect::line_ends(&o.frame);
                for q in [p0, p1] {
                    let [x, y] = canvas(q);
                    out.push(ToolOverlay::Anchor { x, y, color: ADJUST, filled: false, size: 9.0 });
                }
            }
            if matches!(o.kind, ObjectKind::Shape | ObjectKind::TextBox) {
                for (_, q) in adjust_handles(&o.frame, &o.geometry) {
                    let [x, y] = canvas(q);
                    out.push(ToolOverlay::Anchor { x, y, color: ADJUST, filled: true, size: 8.0 });
                }
            }
        } else if let Some([x, y0, y1]) = self.shape_caret() {
            out.push(ToolOverlay::Line { ax: x, ay: y0, bx: x, by: y1, color: ACCENT, dashed: false });
        }
    }

    /// Where the caret of the shape being typed is (after its text): canvas x and the line's
    /// top and bottom.
    fn shape_caret(&self) -> Option<[f64; 3]> {
        let edit = self.shape_edit.as_ref()?;
        let (_, sheet) = self.sheet()?;
        let shape = edit.shown(sheet.shapes.iter().find(|s| s.id == edit.id)?);
        let (w, h) = (shape.anchor.width.max(0.0), shape.anchor.height.max(0.0));
        let at = Self::canvas_place(sheet, shape.anchor.cell, shape.anchor.dx, shape.anchor.dy);
        let text = kition_sheet_engine::shape_text::shape_text(&shape);
        let theme = &self.sheet()?.0.theme;
        let measure = |run: &kition_sheet_engine::shape_text::ShapeTextRun, size: f32, s: &str| {
            crate::Line { font: &self.shape_face(theme, run).face, size, text: s }.width() as f32
        };
        let pieces = kition_sheet_engine::shape_text::layout(&text, w, h, &measure);
        // Where a line without text starts, by the alignment of the last paragraph.
        let [left, top, across, down] = kition_sheet_engine::shape_text::text_area(&text, w, h);
        let empty = f64::from(match text.paras.last().map(|para| para.align) {
            Some(kition_sheet_engine::shape_text::TextPlace::Start) => left,
            Some(kition_sheet_engine::shape_text::TextPlace::End) => left + across,
            _ => left + across / 2.0,
        });
        match pieces.last() {
            Some(piece) => {
                let width = crate::Line { font: &self.shape_face(theme, piece.run).face, size: piece.size, text: &piece.text }.width();
                let x = at.0 + f64::from(piece.x) + width;
                let size = f64::from(piece.size);
                // A new line after the text starts below it.
                let (x, base) =
                    if edit.text.ends_with('\n') { (at.0 + empty, f64::from(piece.baseline) + size * 1.2) } else { (x, f64::from(piece.baseline)) };
                Some([x, at.1 + base - size, at.1 + base + size * 0.25])
            }
            None => {
                let middle = at.1 + f64::from(top + down / 2.0);
                Some([at.0 + empty, middle - 8.0, middle + 8.0])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use kition_kit::KitDocument;
    use kition_kit::tools::KitTools;
    use kition_kit::tools::{PointerAction, PointerButton, ToolMods, ToolPointer};
    use kition_office_core::model::DrawingObject;
    use serde_json::json;

    use crate::{HEADER_H, HEADER_W, SheetDocument};

    fn ev(action: PointerAction, x: f64, y: f64) -> ToolPointer {
        ToolPointer {
            action,
            x: x + HEADER_W,
            y: y + HEADER_H,
            mods: ToolMods::default(),
            pressure: 1.0,
            zoom: 1.0,
            button: PointerButton::default(),
            clicks: 1,
        }
    }

    /// The object as the canvas has it: its frame in pixels, as the pointer's places are.
    fn shape(doc: &mut SheetDocument, id: &str) -> DrawingObject {
        doc.drawing_objects().into_iter().find(|o| o.id == id).unwrap()
    }

    /// The same object as the workbook's read has it: `drawing.describe`, whose lengths are points.
    fn described(doc: &mut SheetDocument, id: &str) -> DrawingObject {
        let read = doc.execute("drawing.describe", json!({ "ids": [id] })).unwrap();
        serde_json::from_value(read["objects"][0].clone()).unwrap()
    }

    /// That `drawing.describe` has the object at this place and of this size, in points.
    #[track_caller]
    fn reads(doc: &mut SheetDocument, id: &str, [x, y, width, height]: [f64; 4]) {
        let f = described(doc, id).frame;
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        assert!(near(f.x, x) && near(f.y, y) && near(f.width, width) && near(f.height, height), "{f:?}");
    }

    /// `drawing.insert` of an object whose frame is given in the canvas's pixels; its id.
    fn insert(doc: &mut SheetDocument, params: serde_json::Value) -> String {
        doc.run_in_pixels("drawing.insert", params).unwrap()["id"].as_str().unwrap().to_string()
    }

    fn with_shape() -> (SheetDocument, String) {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let id = insert(&mut doc, json!({ "geometry": { "preset": "ellipse" }, "frame": { "x": 100, "y": 60, "width": 120, "height": 60 } }));
        doc.session.selected_shape = None;
        (doc, id)
    }

    fn undo_steps(doc: &SheetDocument) -> usize {
        doc.session.active().map_or(0, |st| st.undo.len())
    }

    #[test]
    fn a_shape_chosen_in_insert_shapes_is_drawn_by_a_drag_and_a_line_between_shapes_glues() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let count = |doc: &SheetDocument| doc.session.doc().unwrap().wb.active().unwrap().shapes.len();
        doc.execute("ink.shape", json!({ "preset": "ellipse" })).unwrap();
        doc.pointer(&ev(PointerAction::Down, 100.0, 60.0)).unwrap();
        let r = doc.pointer(&ev(PointerAction::Drag, 220.0, 120.0)).unwrap();
        assert!(r.overlays.iter().any(|o| matches!(o, kition_kit::tools::ToolOverlay::Path { width, .. } if *width == 1.5)), "the outline previews");
        assert_eq!(count(&doc), 0, "nothing is made before the release");
        doc.pointer(&ev(PointerAction::Up, 220.0, 120.0)).unwrap();
        let ellipse = doc.session.selected_shape.unwrap().to_string();
        let e = shape(&mut doc, &ellipse);
        assert_eq!(e.geometry, kition_office_core::model::Geometry::preset("ellipse"));
        assert!((e.frame.x - 100.0).abs() < 1.0 && (e.frame.width - 120.0).abs() < 1.0 && (e.frame.height - 60.0).abs() < 1.0, "{:?}", e.frame);
        reads(&mut doc, &ellipse, [75.0, 45.0, 90.0, 45.0]);
        assert_eq!(described(&mut doc, &ellipse).geometry, e.geometry);
        assert_eq!(doc.session.draw_shape, None);
        let rect = insert(&mut doc, json!({ "geometry": { "preset": "rect" }, "frame": { "x": 100, "y": 300, "width": 120, "height": 50 } }));
        let from = kition_office_core::connect::sites(&shape(&mut doc, &ellipse)).into_iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        let to = kition_office_core::connect::sites(&shape(&mut doc, &rect)).into_iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        let before = count(&doc);
        doc.execute("ink.shape", json!({ "preset": "line" })).unwrap();
        doc.pointer(&ev(PointerAction::Down, from.x + 2.0, from.y)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, to.x, to.y - 3.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, to.x, to.y - 3.0)).unwrap();
        let made = doc.session.selected_shape.unwrap().to_string();
        let line = shape(&mut doc, &made);
        let conn = line.connection.clone().expect("glued");
        let read = described(&mut doc, &made).connection.expect("glued");
        assert_eq!((read.start.unwrap().id, read.end.unwrap().id), (ellipse.clone(), rect.clone()));
        assert_eq!((conn.start.unwrap().id, conn.end.unwrap().id), (ellipse, rect));
        assert_eq!(count(&doc), before + 1);
        doc.execute("edit.undo", json!({})).unwrap();
        assert_eq!(count(&doc), before);
        doc.execute("ink.shape", json!({ "preset": "rect" })).unwrap();
        doc.key("Escape", kition_kit::tools::ToolMods::default(), 1.0).unwrap();
        assert_eq!(doc.session.draw_shape, None);
        assert!(doc.execute("ink.shape", json!({ "preset": "notAShape" })).is_err());
    }

    #[test]
    fn a_connectors_end_drags_onto_another_shape_in_one_step() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let ins = |doc: &mut SheetDocument, x: f64, y: f64| -> String {
            insert(doc, json!({ "geometry": { "preset": "rect" }, "frame": { "x": x, "y": y, "width": 80, "height": 40 } }))
        };
        let (a, b, c) = (ins(&mut doc, 40.0, 40.0), ins(&mut doc, 300.0, 200.0), ins(&mut doc, 40.0, 300.0));
        let k = doc.execute("drawing.connect", json!({ "from": a, "to": b })).unwrap()["id"].as_str().unwrap().to_string();
        doc.session.selected_shape = Some(k.parse().unwrap());
        let o = shape(&mut doc, &k);
        let (p0, p1) = kition_office_core::connect::line_ends(&o.frame);
        let r = doc.pointer(&ev(PointerAction::Move, 500.0, 500.0)).unwrap();
        assert!(
            r.overlays.iter().filter(|o| matches!(o, kition_kit::tools::ToolOverlay::Anchor { color, .. } if *color == super::ADJUST)).count() >= 2,
            "its ends show"
        );
        let target = kition_office_core::connect::sites(&shape(&mut doc, &c)).into_iter().min_by(|x, y| x.y.total_cmp(&y.y)).unwrap();
        let before = doc.session.active().map_or(0, |st| st.undo.len());
        doc.pointer(&ev(PointerAction::Down, p1.x, p1.y)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, target.x + 2.0, target.y + 3.0)).unwrap();
        assert_eq!(shape(&mut doc, &k).frame, o.frame, "the drag previews only");
        doc.pointer(&ev(PointerAction::Up, target.x + 2.0, target.y + 3.0)).unwrap();
        let now = shape(&mut doc, &k);
        let conn = now.connection.clone().unwrap();
        assert_eq!((conn.start.unwrap().id, conn.end.unwrap().id), (a.clone(), c.clone()));
        let (q0, q1) = kition_office_core::connect::line_ends(&now.frame);
        assert!((q0 - p0).hypot() < 1.0 && (q1 - target).hypot() < 1.0, "{q0:?} {q1:?} {target:?}");
        assert_eq!(doc.session.active().map_or(0, |st| st.undo.len()), before + 1);
        // The read has the same ends, in points.
        let points = |p: kition_office_core::Point| kition_office_core::Point::new(p.x * 0.75, p.y * 0.75);
        let read = described(&mut doc, &k);
        let (r0, r1) = kition_office_core::connect::line_ends(&read.frame);
        assert!((r0 - points(p0)).hypot() < 0.75 && (r1 - points(target)).hypot() < 0.75, "{r0:?} {r1:?}");
        let conn = read.connection.unwrap();
        assert_eq!((conn.start.unwrap().id, conn.end.unwrap().id), (a.clone(), c.clone()));
        // Dropped in the open: the end comes free there.
        doc.pointer(&ev(PointerAction::Down, q1.x, q1.y)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, 500.0, 420.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 500.0, 420.0)).unwrap();
        let free = shape(&mut doc, &k);
        assert_eq!(free.connection.unwrap().end, None);
        assert!((kition_office_core::connect::line_ends(&free.frame).1 - kition_office_core::Point::new(500.0, 420.0)).hypot() < 1.0);
        let read = described(&mut doc, &k);
        assert_eq!(read.connection.unwrap().end, None);
        assert!((kition_office_core::connect::line_ends(&read.frame).1 - kition_office_core::Point::new(375.0, 315.0)).hypot() < 0.75);
    }

    #[test]
    fn a_pen_draws_a_stroke_and_the_eraser_takes_it_back_with_the_pointer() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let inks = |doc: &mut SheetDocument| -> Vec<DrawingObject> {
            doc.drawing_objects().into_iter().filter(|o| o.kind == kition_office_core::model::ObjectKind::Ink).collect()
        };
        // The same as the workbook's read has them, in points.
        let read = |doc: &mut SheetDocument| -> Vec<DrawingObject> {
            // All of them, whatever is selected.
            doc.session.selected_shape = None;
            let read = doc.execute("drawing.describe", json!({})).unwrap();
            serde_json::from_value(read["objects"].clone()).unwrap()
        };
        doc.execute("ink.pen", json!({ "color": { "rgb": "#C00000" }, "width": 3 })).unwrap();
        let steps = undo_steps(&doc);
        doc.pointer(&ev(PointerAction::Down, 100.0, 80.0)).unwrap();
        for i in 1..=10 {
            let r = doc.pointer(&ev(PointerAction::Drag, 100.0 + f64::from(i) * 10.0, 80.0)).unwrap();
            assert!(!r.overlays.is_empty(), "the stroke shows while it is drawn");
        }
        assert!(inks(&mut doc).is_empty(), "nothing is added before the pointer lifts");
        doc.pointer(&ev(PointerAction::Up, 200.0, 80.0)).unwrap();
        let drawn = inks(&mut doc);
        assert_eq!(drawn.len(), 1);
        assert_eq!(undo_steps(&doc), steps + 1, "one undo step");
        let st = &drawn[0].ink.as_ref().unwrap()[0];
        assert_eq!(st.width, 3.0);
        assert!((st.points[0][0] - 100.0).abs() < 1.0 && (st.points.last().unwrap()[0] - 200.0).abs() < 1.0, "{:?}", st.points);
        let described = read(&mut doc);
        assert_eq!((described.len(), described[0].kind), (1, kition_office_core::model::ObjectKind::Ink));
        let st = &described[0].ink.as_ref().unwrap()[0];
        assert_eq!(st.width, 3.0);
        let (first, last) = (st.points[0], *st.points.last().unwrap());
        assert!((first[0] - 75.0).abs() < 0.75 && (first[1] - 60.0).abs() < 0.75, "{:?}", st.points);
        assert!((last[0] - 150.0).abs() < 0.75 && (last[1] - 60.0).abs() < 0.75, "{:?}", st.points);
        // Escape drops a stroke being drawn.
        doc.pointer(&ev(PointerAction::Down, 100.0, 150.0)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, 180.0, 150.0)).unwrap();
        doc.key("Escape", ToolMods::default(), 1.0).unwrap();
        doc.pointer(&ev(PointerAction::Up, 180.0, 150.0)).unwrap();
        assert_eq!((inks(&mut doc).len(), read(&mut doc).len()), (1, 1));
        // The eraser's drag across the stroke takes it.
        doc.execute("ink.eraser", json!({})).unwrap();
        doc.pointer(&ev(PointerAction::Down, 150.0, 60.0)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, 150.0, 100.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 150.0, 100.0)).unwrap();
        assert!(inks(&mut doc).is_empty() && read(&mut doc).is_empty());
        // Back to selecting: the pointer selects cells again.
        doc.execute("ink.select", json!({})).unwrap();
        doc.pointer(&ev(PointerAction::Down, 100.0, 200.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 140.0, 200.0)).unwrap();
        assert!(inks(&mut doc).is_empty());
    }

    /// A pointer event at a place on the sheet, wherever the sheet's corner is on the canvas.
    fn over(doc: &SheetDocument, action: PointerAction, x: f64, y: f64) -> ToolPointer {
        let (left, top) = crate::sheet_corner(doc.sheet().unwrap().1);
        ToolPointer { x: left + x, y: top + y, ..ev(action, 0.0, 0.0) }
    }

    /// Drags what is under `from` to `to`, places on the sheet in pixels.
    fn drag(doc: &mut SheetDocument, from: [f64; 2], to: [f64; 2]) {
        for (action, [x, y]) in [(PointerAction::Down, from), (PointerAction::Drag, to), (PointerAction::Up, to)] {
            let event = over(doc, action, x, y);
            doc.pointer(&event).unwrap();
        }
    }

    /// Whether the middle of the shape, `[x, y]` on the sheet, is painted red.
    fn red_at(doc: &SheetDocument, [x, y]: [f64; 2]) -> bool {
        let (left, top) = crate::sheet_corner(doc.sheet().unwrap().1);
        let pixels = doc.render(left + x, top + y, 1.0, 1, 1).unwrap();
        pixels[0] > 200 && pixels[1] < 60
    }

    #[test]
    fn a_shape_is_grabbed_where_it_is_drawn_beside_outline_groups_and_frozen_panes() {
        let red = json!({ "color": { "rgb": "#FF0000" } });
        let shape_at = |doc: &mut SheetDocument, x: f64, y: f64| -> String {
            insert(doc, json!({ "geometry": { "preset": "rect" }, "frame": { "x": x, "y": y, "width": 60, "height": 40 }, "fill": red }))
        };
        // Outline groups put a gutter before the headings.
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let id = shape_at(&mut doc, 100.0, 60.0);
        doc.execute("data.group", json!({ "rows": "12:14" })).unwrap();
        doc.execute("data.group", json!({ "cols": "F:G" })).unwrap();
        assert!(crate::sheet_corner(doc.sheet().unwrap().1).0 > HEADER_W, "there is a gutter");
        assert!(red_at(&doc, [130.0, 80.0]) && !red_at(&doc, [170.0, 80.0]));
        drag(&mut doc, [130.0, 80.0], [170.0, 100.0]);
        reads(&mut doc, &id, [105.0, 60.0, 45.0, 30.0]);
        assert!(red_at(&doc, [170.0, 100.0]) && !red_at(&doc, [110.0, 70.0]), "and is drawn where it went");
        // Beside it, nothing is grabbed.
        doc.session.selected_shape = None;
        let beside = over(&doc, PointerAction::Down, 210.0, 100.0);
        doc.pointer(&beside).unwrap();
        assert_eq!(doc.session.selected_shape, None);
        // Panes frozen in a scrolled view start at its first cell: C11 here.
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let id = shape_at(&mut doc, 200.0, 260.0);
        let hidden = shape_at(&mut doc, 200.0, 20.0);
        doc.execute("view.freezePanes", json!({ "cell": "D13", "top": "C11" })).unwrap();
        doc.session.selected_shape = None;
        assert!(crate::sheet_corner(doc.sheet().unwrap().1).1 < 0.0, "the rows above are out of view");
        assert!(red_at(&doc, [230.0, 280.0]));
        drag(&mut doc, [230.0, 280.0], [270.0, 300.0]);
        reads(&mut doc, &id, [180.0, 210.0, 45.0, 30.0]);
        assert!(red_at(&doc, [270.0, 300.0]));
        // One in the rows out of view is behind the headings, and is not grabbed there.
        let (left, top) = crate::sheet_corner(doc.sheet().unwrap().1);
        assert!(doc.drawing_at(left + 230.0, HEADER_H - 2.0, 400.0).is_none());
        assert!(doc.drawing_at(left + 270.0, top + 300.0, 3.0).is_some());
        reads(&mut doc, &hidden, [150.0, 15.0, 45.0, 30.0]);
    }

    /// Drags from one place of the canvas to another at `zoom`. A place is in the document's pixels at
    /// every zoom, counted by hand in the tests below: headings of 46 by 21, columns of 69, rows of 19.
    fn drag_on_canvas(doc: &mut SheetDocument, zoom: f64, from: [f64; 2], to: [f64; 2]) {
        for (action, [x, y]) in [(PointerAction::Down, from), (PointerAction::Drag, to), (PointerAction::Up, to)] {
            doc.pointer(&ToolPointer { x, y, zoom, ..ev(action, 0.0, 0.0) }).unwrap();
        }
    }

    #[test]
    fn a_shape_is_grabbed_at_its_place_on_the_canvas_at_every_zoom() {
        let red_on = |doc: &SheetDocument, [x, y]: [f64; 2]| {
            let pixels = doc.render(x, y, 1.0, 1, 1).unwrap();
            pixels[0] > 200 && pixels[1] < 60
        };
        // The commands that place the sheet on the canvas, the shape's corner on the sheet and on the
        // canvas, and where `drawing.describe` has it, in points, 40 to the right and 20 down.
        let layouts = [
            (vec![], [100.0, 60.0], [146.0, 81.0], [105.0, 60.0]),
            // Column B and row 2, before the shape, take no place.
            (
                vec![("column.hide", json!({ "cols": "B:B" })), ("row.hide", json!({ "rows": "2:2" }))],
                [200.0, 100.0],
                [177.0, 102.0],
                [128.25, 75.75],
            ),
            // One level of groups on both sides: gutters of 32 before the headings.
            (
                vec![("data.group", json!({ "rows": "12:14" })), ("data.group", json!({ "cols": "F:G" }))],
                [100.0, 60.0],
                [178.0, 113.0],
                [105.0, 60.0],
            ),
            // The panes start at C11: two columns and ten rows are out of view.
            (vec![("view.freezePanes", json!({ "cell": "D13", "top": "C11" }))], [200.0, 260.0], [108.0, 91.0], [180.0, 210.0]),
        ];
        for zoom in [0.5, 1.0, 2.0] {
            for (steps, [left, top], [x, y], [now_left, now_top]) in &layouts {
                let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
                let frame = json!({ "x": left, "y": top, "width": 60, "height": 40 });
                let red = json!({ "geometry": { "preset": "rect" }, "frame": frame, "fill": { "color": { "rgb": "#FF0000" } } });
                let id = insert(&mut doc, red);
                for (command, params) in steps {
                    doc.execute(command, params.clone()).unwrap();
                }
                doc.session.selected_shape = None;
                let near = [x + 3.0, y + 3.0];
                assert!(red_on(&doc, near) && !red_on(&doc, [x + 70.0, y + 50.0]), "{steps:?}");
                drag_on_canvas(&mut doc, zoom, [x + 30.0, y + 20.0], [x + 70.0, y + 40.0]);
                reads(&mut doc, &id, [*now_left, *now_top, 45.0, 30.0]);
                assert!(!red_on(&doc, near) && red_on(&doc, [x + 70.0, y + 50.0]), "{steps:?} at {zoom}");
            }
        }
    }

    /// A handle is reached from as far on the screen at every zoom: 5 of the screen's pixels beside it,
    /// not 9.
    #[test]
    fn a_handle_is_reached_from_as_far_on_the_screen_at_every_zoom() {
        for (zoom, near, far) in [(0.5, 10.0, 18.0), (1.0, 5.0, 9.0), (2.0, 2.5, 4.5)] {
            // The ellipse's bottom right corner is at 220, 120 of the sheet.
            let (mut doc, id) = with_shape();
            drag_on_canvas(&mut doc, zoom, [206.0, 111.0], [206.0, 111.0]);
            assert_eq!(doc.session.selected_shape.map(|i| i.to_string()), Some(id.clone()), "{zoom}");
            drag_on_canvas(&mut doc, zoom, [266.0 + near, 141.0], [306.0 + near, 161.0]);
            reads(&mut doc, &id, [75.0, 45.0, 120.0, 60.0]);
            let (mut doc, id) = with_shape();
            drag_on_canvas(&mut doc, zoom, [206.0, 111.0], [206.0, 111.0]);
            drag_on_canvas(&mut doc, zoom, [266.0 + far, 141.0], [306.0 + far, 161.0]);
            reads(&mut doc, &id, [75.0, 45.0, 90.0, 45.0]);
            assert_eq!(doc.session.selected_shape, None, "{zoom}: the press is on the cells");
        }
    }

    #[test]
    fn a_line_glued_at_one_end_is_one_undo_step() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let rect = insert(&mut doc, json!({ "geometry": { "preset": "rect" }, "frame": { "x": 100, "y": 100, "width": 120, "height": 50 } }));
        let count = |doc: &SheetDocument| doc.session.doc().unwrap().wb.active().unwrap().shapes.len();
        let site = kition_office_core::connect::sites(&shape(&mut doc, &rect)).into_iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        doc.execute("ink.shape", json!({ "preset": "line" })).unwrap();
        let steps = undo_steps(&doc);
        drag(&mut doc, [site.x + 1.0, site.y], [400.0, 320.0]);
        let made = doc.session.selected_shape.unwrap().to_string();
        let ends = described(&mut doc, &made).connection.unwrap();
        assert_eq!((ends.start.map(|end| end.id), ends.end), (Some(rect), None));
        assert_eq!((count(&doc), undo_steps(&doc)), (2, steps + 1));
        doc.execute("edit.undo", json!({})).unwrap();
        assert_eq!(count(&doc), 1, "one step takes the line back");
        doc.execute("edit.redo", json!({})).unwrap();
        assert!(described(&mut doc, &made).connection.is_some_and(|ends| ends.start.is_some()), "and brings it back glued");
    }

    #[test]
    fn a_stroke_shows_as_it_will_be_while_it_is_drawn() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        doc.execute("ink.pen", json!({ "color": { "rgb": "#C00000", "alpha": 0.5 }, "width": 6 })).unwrap();
        let down = over(&doc, PointerAction::Down, 100.0, 80.0);
        doc.pointer(&down).unwrap();
        let to = over(&doc, PointerAction::Drag, 160.0, 80.0);
        let shown = doc.pointer(&to).unwrap();
        let strokes = shown.overlays.iter().filter_map(|overlay| match overlay {
            kition_kit::tools::ToolOverlay::Path { color, width, .. } if color[..3] == [192, 0, 0] => Some((*width, color[3])),
            _ => None,
        });
        // Six points are eight pixels; half see-through.
        assert_eq!(strokes.collect::<Vec<_>>(), [(8.0, 128)], "{:?}", shown.overlays);
    }

    #[test]
    fn a_chart_dragged_smaller_than_a_chart_is_stays_at_the_smallest() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        doc.execute("range.setValues", json!({ "range": "A1", "values": [[1], [2], [3]] })).unwrap();
        let id = doc.execute("chart.insert", json!({ "range": "A1:A3", "kind": "column" })).unwrap()["id"].clone();
        let id = id.as_str().map_or_else(|| id.to_string(), str::to_string);
        doc.session.selected_shape = id.parse().ok();
        let frame = shape(&mut doc, &id).frame;
        let points = |v: f64| v * 0.75;
        // Its right edge, dragged far past the left one.
        let middle = frame.y + frame.height / 2.0;
        drag(&mut doc, [frame.x + frame.width, middle], [frame.x - 200.0, middle]);
        reads(&mut doc, &id, [points(frame.x), points(frame.y), 20.0, points(frame.height)]);
        // Its top edge, dragged down past the bottom one: the bottom one stays.
        let now = shape(&mut doc, &id).frame;
        let across = now.x + now.width / 2.0;
        drag(&mut doc, [across, now.y], [across, now.y + now.height + 90.0]);
        reads(&mut doc, &id, [points(frame.x), points(frame.y + frame.height) - 20.0, 20.0, 20.0]);
    }

    #[test]
    fn a_shapes_adjust_handle_reshapes_it_in_one_step() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let id = insert(&mut doc, json!({ "geometry": { "preset": "roundRect" }, "frame": { "x": 100, "y": 60, "width": 200, "height": 100 } }));
        doc.session.selected_shape = None;
        // Select it: its yellow handle shows on the top edge.
        doc.pointer(&ev(PointerAction::Down, 200.0, 110.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 200.0, 110.0)).unwrap();
        let o = shape(&mut doc, &id);
        let (_, at) = kition_office_core::edit::adjust_handles(&o.frame, &o.geometry)[0];
        assert!((at.y - o.frame.y).abs() < 0.1, "{at:?} {:?}", o.frame);
        let r = doc.pointer(&ev(PointerAction::Move, 600.0, 400.0)).unwrap();
        assert!(r.overlays.iter().any(|o| matches!(o, kition_kit::tools::ToolOverlay::Anchor { color, .. } if *color == super::ADJUST)));
        // Dragging it in rounds the corners more, in one undo step; the preview changes nothing.
        let steps = undo_steps(&doc);
        doc.pointer(&ev(PointerAction::Down, at.x, at.y)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, at.x + 25.0, at.y)).unwrap();
        assert_eq!(shape(&mut doc, &id).geometry, o.geometry);
        doc.pointer(&ev(PointerAction::Up, at.x + 25.0, at.y)).unwrap();
        let after = shape(&mut doc, &id);
        let v = after.geometry.adjust_values()[0];
        assert!((v - (16_667.0 + 25.0 / o.frame.height.min(o.frame.width) * 100_000.0)).abs() <= 1.0, "{:?}", after.geometry);
        assert_eq!(after.frame, o.frame);
        reads(&mut doc, &id, [75.0, 45.0, 150.0, 75.0]);
        assert_eq!(described(&mut doc, &id).geometry, after.geometry);
        assert_eq!(undo_steps(&doc), steps + 1);
        // It is saved and reads back.
        let bytes = doc.save(Some("Book.xlsx")).unwrap();
        let mut back = SheetDocument::open("Book.xlsx", &bytes).unwrap();
        let ids: Vec<String> = back.session.doc().unwrap().wb.active().unwrap().shapes.iter().map(|x| x.id.to_string()).collect();
        let reopened = shape(&mut back, &ids[0]);
        assert!((reopened.geometry.adjust_values()[0] - v).abs() <= 1.0, "{:?}", reopened.geometry);
    }

    /// The canvas is pixels and a command points: the object a drag drops is where the pointer
    /// dropped it, and `drawing.describe` and the workbook's `frame` say that place in points.
    #[test]
    fn a_drag_lands_under_the_pointer_and_reads_in_points() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        // 72 x 36 points at (96, 48): 96 x 48 pixels at (128, 64).
        let made = doc.execute("drawing.insert", json!({ "frame": { "x": 96, "y": 48, "width": 72, "height": 36 } })).unwrap();
        let id = made["id"].as_str().unwrap().to_string();
        let f = shape(&mut doc, &id).frame;
        assert_eq!((f.x, f.y, f.width, f.height), (128.0, 64.0, 96.0, 48.0), "on the canvas");
        doc.pointer(&ev(PointerAction::Down, 170.0, 90.0)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, 210.0, 110.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 210.0, 110.0)).unwrap();
        let f = shape(&mut doc, &id).frame;
        assert_eq!((f.x, f.y), (168.0, 84.0), "moved by the pointer's 40 and 20 pixels");
        let read = doc.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0]["frame"].clone();
        assert_eq!(read, json!({ "x": 126.0, "y": 63.0, "width": 72.0, "height": 36.0 }));
        // Its bottom right corner is where the handle was dropped.
        doc.pointer(&ev(PointerAction::Down, 264.0, 132.0)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, 288.0, 152.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 288.0, 152.0)).unwrap();
        let read = doc.execute("drawing.describe", json!({ "ids": [id] })).unwrap()["objects"][0]["frame"].clone();
        assert_eq!(read, json!({ "x": 126.0, "y": 63.0, "width": 90.0, "height": 51.0 }));
        // An arrow key moves it by six pixels, with Alt by one.
        doc.key("ArrowRight", ToolMods::default(), 1.0).unwrap();
        doc.key("ArrowDown", ToolMods { alt: true, ..ToolMods::default() }, 1.0).unwrap();
        let f = shape(&mut doc, &id).frame;
        assert_eq!((f.x, f.y), (174.0, 85.0));
    }

    #[test]
    fn a_drag_moves_a_shape_in_one_step_and_leaves_the_cells_alone() {
        let (mut doc, id) = with_shape();
        let selection = doc.session.active().unwrap().selection.clone();
        let steps = undo_steps(&doc);
        doc.pointer(&ev(PointerAction::Down, 160.0, 90.0)).unwrap();
        assert_eq!(doc.session.selected_shape.map(|i| i.to_string()), Some(id.clone()));
        doc.pointer(&ev(PointerAction::Drag, 180.0, 95.0)).unwrap();
        // The preview is an overlay: the shape has not moved yet.
        assert_eq!(shape(&mut doc, &id).frame.x, 100.0);
        let r = doc.pointer(&ev(PointerAction::Drag, 200.0, 100.0)).unwrap();
        assert!(r.overlays.len() > 2);
        doc.pointer(&ev(PointerAction::Up, 200.0, 100.0)).unwrap();
        let f = shape(&mut doc, &id).frame;
        assert!((f.x - 140.0).abs() < 0.01 && (f.y - 70.0).abs() < 0.01, "{f:?}");
        reads(&mut doc, &id, [105.0, 52.5, 90.0, 45.0]);
        assert_eq!(undo_steps(&doc), steps + 1, "one gesture, one undo step");
        assert_eq!(doc.session.active().unwrap().selection, selection, "the cell selection stays");
        doc.execute("edit.undo", json!({})).unwrap();
        assert_eq!(shape(&mut doc, &id).frame.x, 100.0);
        reads(&mut doc, &id, [75.0, 45.0, 90.0, 45.0]);
    }

    #[test]
    fn handles_resize_and_turn_and_escape_cancels() {
        let (mut doc, id) = with_shape();
        doc.pointer(&ev(PointerAction::Down, 160.0, 90.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 160.0, 90.0)).unwrap();
        // The bottom-right handle.
        doc.pointer(&ev(PointerAction::Down, 220.0, 120.0)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, 250.0, 140.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 250.0, 140.0)).unwrap();
        let f = shape(&mut doc, &id).frame;
        assert!((f.width - 150.0).abs() < 0.01 && (f.height - 80.0).abs() < 0.01, "{f:?}");
        reads(&mut doc, &id, [75.0, 45.0, 112.5, 60.0]);
        // The rotation handle, 20 pt above the top centre; a drag to the right of the centre turns
        // it a quarter.
        let (cx, cy) = (f.x + f.width / 2.0, f.y + f.height / 2.0);
        doc.pointer(&ev(PointerAction::Down, cx, f.y - 20.0)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, cx + 100.0, cy)).unwrap();
        doc.pointer(&ev(PointerAction::Up, cx + 100.0, cy)).unwrap();
        assert!((shape(&mut doc, &id).frame.rotation - 90.0).abs() < 0.5);
        assert!((described(&mut doc, &id).frame.rotation - 90.0).abs() < 0.5);
        // A move cancelled with Escape changes nothing.
        let before = shape(&mut doc, &id).frame;
        doc.pointer(&ev(PointerAction::Down, cx, cy)).unwrap();
        doc.pointer(&ev(PointerAction::Drag, cx + 50.0, cy)).unwrap();
        doc.key("Escape", ToolMods::default(), 1.0).unwrap();
        doc.pointer(&ev(PointerAction::Up, cx + 50.0, cy)).unwrap();
        assert_eq!(shape(&mut doc, &id).frame, before);
        reads(&mut doc, &id, [before.x, before.y, before.width, before.height].map(|px| px * 0.75));
    }

    #[test]
    fn a_selected_picture_has_no_handle_that_turns_it() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
        doc.execute("image.insert", json!({ "base64": png, "at": "C5", "width": 90, "height": 45 })).unwrap();
        let object = doc.drawing_objects().remove(0);
        let (cx, cy) = (object.frame.x + object.frame.width / 2.0, object.frame.y + object.frame.height / 2.0);
        doc.pointer(&ev(PointerAction::Down, cx, cy)).unwrap();
        let shown = doc.pointer(&ev(PointerAction::Up, cx, cy)).unwrap();
        assert_eq!(doc.selected_object().map(|o| o.id), Some(object.id.clone()));
        let handles = shown.overlays.iter().filter(|o| matches!(o, kition_kit::tools::ToolOverlay::Anchor { .. })).count();
        assert_eq!(handles, 8, "those that resize it, and no other");
        // Where a shape is turned from, the cells are pressed.
        doc.pointer(&ev(PointerAction::Down, cx, object.frame.y - 20.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, cx, object.frame.y - 20.0)).unwrap();
        assert!(doc.selected_object().is_none());
    }

    #[test]
    fn typing_on_a_selected_shape_sets_its_text_and_keys_nudge_and_delete() {
        let (mut doc, id) = with_shape();
        doc.pointer(&ev(PointerAction::Down, 160.0, 90.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 160.0, 90.0)).unwrap();
        let steps = undo_steps(&doc);
        KitTools::text(&mut doc, "Q", 1.0).unwrap();
        // An input method's composed text arrives whole.
        KitTools::text(&mut doc, "3 增长", 1.0).unwrap();
        doc.key("Backspace", ToolMods::default(), 1.0).unwrap();
        let r = doc.key("Escape", ToolMods::default(), 1.0).unwrap();
        assert_eq!(shape(&mut doc, &id).text.unwrap().text(), "Q3 增");
        assert_eq!(described(&mut doc, &id).text.unwrap().text(), "Q3 增");
        assert_eq!(undo_steps(&doc), steps + 1, "the typing is one step");
        assert!(!r.overlays.is_empty());
        // The cell under the shape got nothing.
        assert_eq!(doc.execute("cell.get", json!({ "cell": "C4" })).unwrap()["input"], json!(""));
        doc.key("ArrowRight", ToolMods::default(), 1.0).unwrap();
        assert!((shape(&mut doc, &id).frame.x - 106.0).abs() < 0.01);
        reads(&mut doc, &id, [79.5, 45.0, 90.0, 45.0]);
        doc.key("Delete", ToolMods::default(), 1.0).unwrap();
        assert!(doc.execute("drawing.describe", json!({})).unwrap()["objects"].as_array().unwrap().is_empty());
        // Clicking a cell afterwards selects the cell as before.
        doc.pointer(&ev(PointerAction::Down, 10.0, 10.0)).unwrap();
        assert!(doc.session.selected_shape.is_none());
    }

    #[test]
    fn a_shape_edited_with_the_pointer_saves_and_reopens() {
        let (mut doc, id) = with_shape();
        doc.pointer(&ev(PointerAction::DoubleClick, 160.0, 90.0)).unwrap();
        KitTools::text(&mut doc, "Hi", 1.0).unwrap();
        doc.pointer(&ev(PointerAction::Down, 10.0, 10.0)).unwrap();
        doc.pointer(&ev(PointerAction::Up, 10.0, 10.0)).unwrap();
        let bytes = doc.save(Some("Book.xlsx")).unwrap();
        let mut back = SheetDocument::open("Book.xlsx", &bytes).unwrap();
        let o = shape(&mut back, &id);
        assert_eq!(o.text.unwrap().text(), "Hi");
        assert_eq!(o.geometry, kition_office_core::model::Geometry::preset("ellipse"));
        let read = described(&mut back, &id);
        assert_eq!((read.text.unwrap().text(), read.geometry), ("Hi".into(), o.geometry));
        reads(&mut back, &id, [o.frame.x, o.frame.y, o.frame.width, o.frame.height].map(|px| px * 0.75));
    }
}

#[cfg(test)]
mod paint_tests {
    use kition_kit::KitDocument;
    use serde_json::json;

    use crate::SheetDocument;

    /// A shape drawn in two tiles is the shape drawn whole: no tile cuts it off.
    #[test]
    fn a_shape_split_across_tiles_paints_the_same() {
        let mut doc = SheetDocument::create("Book.xlsx", 0, 0).unwrap();
        // The frame in the canvas's pixels, as the pixels looked at.
        doc.run_in_pixels("drawing.insert", json!({ "geometry": { "preset": "ellipse" }, "frame": { "x": 100, "y": 60, "width": 180, "height": 120 }, "fill": { "color": { "rgb": "#FF0000" } }, "stroke": { "none": true } })).unwrap();
        let read = doc.execute("drawing.describe", json!({})).unwrap()["objects"][0]["frame"].clone();
        assert_eq!(read, json!({ "x": 75.0, "y": 45.0, "width": 135.0, "height": 90.0 }), "in points");
        let (w, h) = (400u32, 300u32);
        let whole = doc.render(0.0, 0.0, 1.0, w, h).unwrap();
        let top = doc.render(0.0, 0.0, 1.0, w, 150).unwrap();
        let bottom = doc.render(0.0, 150.0, 1.0, w, 150).unwrap();
        let px = |buf: &[u8], x: u32, y: u32, width: u32| {
            let i = ((y * width + x) * 4) as usize;
            [buf[i], buf[i + 1], buf[i + 2]]
        };
        let mut differ = 0;
        for y in 0..h {
            for x in 0..w {
                let tiled = if y < 150 { px(&top, x, y, w) } else { px(&bottom, x, y - 150, w) };
                if tiled != px(&whole, x, y, w) {
                    differ += 1;
                }
            }
        }
        assert_eq!(differ, 0, "{differ} pixels differ between the tiles and the whole");
        // The ellipse's lowest part (sheet y 170, canvas + header) is red.
        let [r, g, _] = px(&whole, 46 + 190, 21 + 170, w);
        assert!(r > 200 && g < 60, "the bottom of the shape is painted: {r},{g}");
    }
}
