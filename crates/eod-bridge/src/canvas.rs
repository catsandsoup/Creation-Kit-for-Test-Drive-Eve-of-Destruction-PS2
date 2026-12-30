//! What the mouse does in the Scene View (`WF2-VIEW-01`): highlight, click, drag and drop.
//!
//! The running game answers what is under the cursor and draws the outlines, so highlights fit the
//! real shapes and hide behind solid things.

use crate::canvas_marks::{is_barrier, marks};
use crate::canvas_drag::{handle_at, Drag};
use crate::canvas_math::{at, camera, framed, ray_box};
use crate::canvas_tools::{CanvasTool, Tools};
use crate::live_sync::{flush_deltas_over_client, DeltaSyncReport};
use crate::tool_marks::tool_lines;
use crate::world_query::{
    entity_bounds, game_view, ground_heights, hold_car, pick_world, preview_asset, show_marks, CarHold, GameLink, GameView,
};
use eod_core::{road_corners, spline_spots, PathRef, SelectionDisplayMode, StudioCommand, StudioState, TrackEditMode, ViewportTool};
use eod_cooker::run_track_check;
use eod_formats::{EntityLayer, GenericSpline, Mat4, SceneEntity, TrackCheckIssue};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// Clicks this close together on the picture count as the same spot.
const SAME_SPOT: f32 = 0.006;
/// Where a drop lands when the cursor points at the sky.
const SKY_DROP_M: f64 = 20.0;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CanvasOp {
    /// The cursor moved to picture position `(u, v)`, 0 to 1 from the top left.
    Hover { u: f32, v: f32 },
    /// The cursor left the picture, or the camera started moving.
    Leave,
    /// Shows this object as selected, and redraws every outline.
    Select { entity_id: Option<u64> },
    /// The mouse button went down: what would a drag grab?
    Press { u: f32, v: f32 },
    /// A click without a drag. Clicking the same spot again steps through what lies behind. With
    /// `alt`, a click on a line adds a point there.
    Click {
        u: f32,
        v: f32,
        #[serde(default)]
        alt: bool,
    },
    /// What the mouse does from now on.
    Use { tool: CanvasTool },
    /// Goes on with what `Press` began when it said `tool_held`. Repeated while the mouse rests.
    ToolDrag { u: f32, v: f32 },
    /// Removes the chosen point of the line being edited.
    DeletePoint,
    /// Moves, turns or scales the selection with the active tool.
    Drag {
        entity_id: u64,
        u: f32,
        v: f32,
        /// Follow the ground, up and down.
        #[serde(default)]
        on_ground: bool,
        /// Follow the ground and lean with its slope.
        #[serde(default)]
        align: bool,
    },
    /// Moves the car that `Press` took hold of. Repeated while the mouse rests, or the game lets go.
    DragCar { u: f32, v: f32 },
    /// Ends a drag. `cancel` puts the object back, or sets the car down without a throw.
    EndDrag {
        #[serde(default)]
        cancel: bool,
    },
    DropToGround {
        entity_id: u64,
        #[serde(default)]
        align: bool,
    },
    /// Shows a see-through copy where a drop would land.
    Preview { asset_key: String, u: f32, v: f32 },
    /// Where a drop lands, and takes the see-through copy away.
    PlaceAt { u: f32, v: f32 },
    ClearPreview,
    /// Shapes the ground to a road.
    FitGround { spline_id: u64 },
    /// Puts copies of an object on the ground along a spline.
    PlaceAlong { spline_id: u64, asset_key: String, spacing_m: f32, lateral_offset_m: f32, layer: EntityLayer },
    /// Looks for problems in the race route.
    CheckTrack,
    /// Where the game's camera is and how it projects.
    Camera,
    /// Where the camera must stand to show the whole object, looking the way it looks now.
    Frame { entity_id: u64 },
}

/// The thing under the cursor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CanvasTarget {
    pub entity_id: Option<u64>,
    pub name: Option<String>,
    pub pos: [f32; 3],
    pub distance: f32,
    pub is_ground: bool,
}

/// The game's camera in the editor's terms.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CanvasCamera {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub fov_deg: f32,
    pub aspect: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CanvasReply {
    pub target: Option<CanvasTarget>,
    /// The object a drag from here would move.
    pub grab_id: Option<u64>,
    /// The car this press took hold of: one nearer than anything else under the cursor.
    pub car_slot: Option<u32>,
    pub pos: Option<[f32; 3]>,
    pub transform: Option<Mat4>,
    pub camera: Option<CanvasCamera>,
    pub sync: Option<DeltaSyncReport>,
    /// A brush stroke or a point of a line is in the mouse's hand.
    pub tool_held: bool,
    /// The line being edited, its chosen point, and whether clicks add to it.
    pub path: Option<PathRef>,
    pub point: Option<usize>,
    pub drawing: bool,
    /// The handle of the selected object under the cursor: 0 to 2 for X, Y, Z.
    pub handle: Option<usize>,
    pub issues: Vec<TrackCheckIssue>,
    pub message: Option<String>,
}

#[derive(Default)]
pub(crate) struct Inner {
    selected: Option<u64>,
    hovered: Option<u64>,
    ruler_spot: Option<[f32; 3]>,
    shown: Value,
    last_click: Option<((f32, f32), Vec<u64>)>,
    pub(crate) drag: Option<Drag>,
    /// The handle the mouse went down on.
    pub(crate) handle: Option<usize>,
    /// Where the mouse went down, which is what a drag is measured from.
    pub(crate) pressed: Option<(f32, f32)>,
    holds_car: bool,
    pub(crate) tools: Tools,
}

/// One Scene View's mouse state.
#[derive(Default)]
pub struct Canvas(Mutex<Inner>);

impl Canvas {
    /// Runs one mouse action. The studio is never locked while waiting for the game.
    pub fn run(&self, op: CanvasOp, studio: &Mutex<StudioState>, link: &GameLink) -> Result<CanvasReply, String> {
        let mut me = self.0.lock().map_err(|_| "canvas lock poisoned".to_string())?;
        let bundle = lock(studio)?.bundle_dir().map(Path::to_path_buf);
        link.lock().map_err(|_| "live client lock poisoned".to_string())?.set_project_folder(bundle.as_deref());
        if let Some(done) = me.run_tool(&op, studio, link)? {
            return Ok(done);
        }
        let mut reply = CanvasReply::default();
        match op {
            CanvasOp::Hover { u, v } => {
                let (target, view) = me.target(studio, link, u, v, &[])?;
                // The ground is named but not outlined, or it would light up wherever the cursor goes.
                me.hovered = target.as_ref().filter(|t| !t.is_ground).and_then(|t| t.entity_id);
                let ruler = lock(studio)?.viewport().tool == ViewportTool::Ruler;
                me.ruler_spot = target.as_ref().filter(|t| ruler && t.is_ground).map(|t| t.pos);
                reply.target = target;
                if let (Some(id), Some(view)) = (me.selected, view) {
                    let chosen = find(studio, id).ok().filter(|e| !e.frozen);
                    let tools = lock(studio)?.viewport().clone();
                    reply.handle = chosen.and_then(|e| handle_at(&view, &tools, &e.transform, (u, v)));
                }
                me.draw(studio, link)?;
            }
            CanvasOp::Leave => {
                me.hovered = None;
                me.ruler_spot = None;
                me.draw(studio, link)?;
            }
            CanvasOp::Select { entity_id } => {
                me.selected = entity_id;
                me.shown = Value::Null;
                me.draw(studio, link)?;
            }
            CanvasOp::Press { u, v } => {
                let moves = !matches!(lock(studio)?.viewport().tool, ViewportTool::Select | ViewportTool::Ruler);
                // The selected object wins over a car next to it.
                me.handle = None;
                me.pressed = Some((u, v));
                if let Some(selected) = me.selected.filter(|_| moves) {
                    if me.grab_handle(studio, link, selected, (u, v))? {
                        return Ok(CanvasReply { grab_id: Some(selected), handle: me.handle, ..reply });
                    }
                    reply.target = me.target(studio, link, u, v, &[])?.0;
                    reply.grab_id = reply.target.as_ref().and_then(|t| t.entity_id).filter(|id| *id == selected);
                }
                if reply.grab_id.is_none() {
                    reply.car_slot = hold_car(link, CarHold::Grab(u, v))?;
                    me.holds_car = reply.car_slot.is_some();
                }
            }
            CanvasOp::Click { u, v, .. } if lock(studio)?.viewport().tool == ViewportTool::Ruler => {
                let (target, _) = me.target(studio, link, u, v, &[])?;
                let spot = target.filter(|t| t.is_ground).ok_or("The ruler measures between points on the ground")?;
                lock(studio)?.dispatch(StudioCommand::AddRulerPoint { point: spot.pos }).map_err(|e| e.to_string())?;
                me.draw(studio, link)?;
            }
            CanvasOp::Click { u, v, .. } => {
                reply.target = me.click(studio, link, u, v)?;
                me.selected = reply.target.as_ref().and_then(|t| t.entity_id);
                me.draw(studio, link)?;
            }
            CanvasOp::Drag { entity_id, u, v, on_ground, align } => {
                let transform = me.drag(studio, link, entity_id, (u, v), on_ground || align, align)?;
                lock(studio)?
                    .dispatch(StudioCommand::SetEntityTransform { entity_id, transform })
                    .map_err(|e| e.to_string())?;
                reply.transform = Some(transform);
                reply.sync = Some(send_edits(studio, link)?);
            }
            CanvasOp::DragCar { u, v } => {
                if me.holds_car {
                    reply.car_slot = hold_car(link, CarHold::Move(u, v))?;
                    me.holds_car = reply.car_slot.is_some();
                }
            }
            CanvasOp::EndDrag { cancel } => {
                me.pressed = None;
                if std::mem::take(&mut me.holds_car) {
                    reply.car_slot = hold_car(link, CarHold::Drop { throw: !cancel })?;
                }
                if me.drag.take().is_some() {
                    lock(studio)?.dispatch(StudioCommand::EndGesture { cancel }).map_err(|e| e.to_string())?;
                    reply.sync = Some(send_edits(studio, link)?);
                    me.shown = Value::Null;
                    me.draw(studio, link)?;
                }
            }
            CanvasOp::DropToGround { entity_id, align } => {
                let at = find(studio, entity_id)?.transform;
                let below = ground_heights(link, &[[at[12], at[14]]], at[13] + 2.0)?;
                let ground_y = below.heights[0].ok_or("There is no ground under this object")?;
                let align_normal = below.normals.first().copied().flatten().filter(|_| align);
                lock(studio)?
                    .dispatch(StudioCommand::DropEntityToGround { entity_id, ground_y, align_normal })
                    .map_err(|e| e.to_string())?;
                reply.sync = Some(send_edits(studio, link)?);
            }
            CanvasOp::Preview { asset_key, u, v } => {
                let pos = landing(link, u, v)?;
                preview_asset(link, Some((&asset_key, at(pos))))?;
                reply.pos = Some(pos);
            }
            CanvasOp::PlaceAt { u, v } => {
                preview_asset(link, None)?;
                reply.pos = Some(landing(link, u, v)?);
            }
            CanvasOp::ClearPreview => preview_asset(link, None)?,
            CanvasOp::Use { .. } | CanvasOp::ToolDrag { .. } | CanvasOp::DeletePoint => {}
            CanvasOp::FitGround { spline_id } => {
                let road = spline(studio, spline_id)?;
                let spots: Vec<[f32; 2]> = {
                    let guard = lock(studio)?;
                    let t = guard.terrain().ok_or("no project is open")?;
                    let (wide, place) = (t.grid_n + 1, |c: u32| c as f32 * t.cell_m() - t.extent_m);
                    road_corners(t, &road).iter().map(|c| [place(c.corner % wide), place(c.corner / wide)]).collect()
                };
                let ground = ground_heights(link, &spots, highest(&road))?.heights;
                reply.message = Some(run(studio, StudioCommand::FitGroundToSpline { spline_id, ground })?);
                reply.sync = Some(send_edits(studio, link)?);
            }
            CanvasOp::PlaceAlong { spline_id, asset_key, spacing_m, lateral_offset_m, layer } => {
                let guide = spline(studio, spline_id)?;
                let spots: Vec<[f32; 2]> = spline_spots(&guide, spacing_m.max(0.1), lateral_offset_m).iter().map(|(p, _)| [p[0], p[2]]).collect();
                let ground = ground_heights(link, &spots, highest(&guide))?.heights;
                let command = StudioCommand::PlaceObjectsAlongSpline { spline_id, asset_key, spacing_m, lateral_offset_m, layer, ground };
                reply.message = Some(run(studio, command)?);
                reply.sync = Some(send_edits(studio, link)?);
            }
            CanvasOp::CheckTrack => reply.issues = run_track_check(lock(studio)?.navigation()),
            CanvasOp::Camera => reply.camera = camera(&game_view(link)?),
            CanvasOp::Frame { entity_id } => {
                let (min, max) = entity_bounds(link, entity_id)?;
                reply.camera = camera(&game_view(link)?).map(|c| framed(c, min, max));
            }
        }
        Ok(reply)
    }
}

impl Inner {
    /// What lies under the cursor, ground pieces included.
    fn target(
        &self,
        studio: &Mutex<StudioState>,
        link: &GameLink,
        u: f32,
        v: f32,
        skip: &[u64],
    ) -> Result<(Option<CanvasTarget>, Option<GameView>), String> {
        let hit = pick_world(link, u, v, skip)?;
        let guard = lock(studio)?;
        let entities = guard.scene().map(|s| s.entities.as_slice()).unwrap_or_default();
        let picks = guard.active_mode() == TrackEditMode::SceneEdit && guard.viewport().tool != ViewportTool::Ruler;
        let shows_helpers = picks && guard.viewport().selection_display == SelectionDisplayMode::Full;
        let mut best = hit.hit.then(|| CanvasTarget {
            entity_id: hit.entity_id,
            name: None,
            pos: hit.pos,
            distance: hit.distance,
            is_ground: hit.is_ground,
        });
        // The game does not know the invisible barriers; the editor finds those itself.
        if let Some(view) = hit.view.filter(|_| shows_helpers) {
            let dir = view.ray(u, v);
            for e in entities.iter().filter(|e| e.visible && is_barrier(e) && !skip.contains(&e.id)) {
                let Some(t) = ray_box(&view.eye, &dir, &e.transform) else { continue };
                if best.as_ref().is_none_or(|b| t < f64::from(b.distance)) {
                    best = Some(CanvasTarget {
                        entity_id: Some(e.id),
                        name: None,
                        pos: [0, 1, 2].map(|k| (view.eye[k] + dir[k] * t) as f32),
                        distance: t as f32,
                        is_ground: false,
                    });
                }
            }
        }
        if let Some(target) = &mut best {
            let known = target.entity_id.and_then(|id| entities.iter().find(|e| e.id == id));
            // Frozen objects cannot be clicked.
            let known = known.filter(|e| picks && !e.frozen);
            target.entity_id = known.map(|e| e.id);
            target.name = known.map(|e| e.name.clone());
        }
        Ok((best, hit.view))
    }

    fn click(&mut self, studio: &Mutex<StudioState>, link: &GameLink, u: f32, v: f32) -> Result<Option<CanvasTarget>, String> {
        // Clicking again picks what is behind, as long as the last pick is still selected.
        let mut seen = match self.last_click.take() {
            Some(((x, y), seen)) if (x - u).hypot(y - v) < SAME_SPOT && self.selected == seen.last().copied() => seen,
            _ => Vec::new(),
        };
        let mut target = self.target(studio, link, u, v, &seen)?.0;
        if target.as_ref().is_none_or(|t| t.entity_id.is_none()) && !seen.is_empty() {
            seen.clear();
            target = self.target(studio, link, u, v, &seen)?.0;
        }
        if let Some(id) = target.as_ref().and_then(|t| t.entity_id) {
            seen.push(id);
            self.last_click = Some(((u, v), seen));
        }
        Ok(target)
    }

    /// Sends the outlines, unless the game already shows exactly these.
    pub(crate) fn draw(&mut self, studio: &Mutex<StudioState>, link: &GameLink) -> Result<(), String> {
        let marks = {
            let guard = lock(studio)?;
            let entities = guard.scene().map(|s| s.entities.as_slice()).unwrap_or_default();
            let mut all = marks(entities, self.selected, self.hovered, self.ruler_spot, guard.viewport());
            if let Some(lines) = all["lines"].as_array_mut() {
                lines.extend(tool_lines(&guard, &self.tools.view()));
            }
            all
        };
        if marks != self.shown {
            show_marks(link, &marks)?;
            self.shown = marks;
        }
        Ok(())
    }
}

/// The spot under the cursor, or 20 m ahead when it points at the sky.
fn landing(link: &GameLink, u: f32, v: f32) -> Result<[f32; 3], String> {
    let hit = pick_world(link, u, v, &[])?;
    if hit.hit {
        return Ok(hit.pos);
    }
    let view = hit.view.ok_or("the game sent an unusable camera")?;
    let dir = view.ray(u, v);
    Ok([0, 1, 2].map(|k| (view.eye[k] + dir[k] * SKY_DROP_M) as f32))
}

pub(crate) fn lock(studio: &Mutex<StudioState>) -> Result<MutexGuard<'_, StudioState>, String> {
    studio.lock().map_err(|_| "studio lock poisoned".to_string())
}

fn run(studio: &Mutex<StudioState>, command: StudioCommand) -> Result<String, String> {
    lock(studio)?.dispatch(command).map(|done| done.message).map_err(|e| e.to_string())
}

fn spline(studio: &Mutex<StudioState>, id: u64) -> Result<GenericSpline, String> {
    let found = lock(studio)?.splines().splines.iter().find(|s| s.id == id && s.points.len() > 1).cloned();
    found.ok_or_else(|| "Draw at least two points first".to_string())
}

/// Ground above this belongs to something over the line, such as a bridge.
fn highest(line: &GenericSpline) -> f32 {
    line.points.iter().map(|p| p[1]).fold(f32::MIN, f32::max) + 30.0
}

pub(crate) fn find(studio: &Mutex<StudioState>, id: u64) -> Result<SceneEntity, String> {
    let guard = lock(studio)?;
    let found = guard.scene().and_then(|s| s.entities.iter().find(|e| e.id == id));
    found.cloned().ok_or_else(|| "That object is no longer in the scene".to_string())
}

pub(crate) fn send_edits(studio: &Mutex<StudioState>, link: &GameLink) -> Result<DeltaSyncReport, String> {
    let deltas = lock(studio)?.take_pending_deltas();
    if deltas.is_empty() {
        return Ok(DeltaSyncReport::default());
    }
    let mut client = link.lock().map_err(|_| "live client lock poisoned".to_string())?;
    flush_deltas_over_client(&mut client, &deltas, Duration::from_millis(1500)).map_err(|e| e.to_string())
}
