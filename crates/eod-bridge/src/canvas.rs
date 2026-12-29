//! What the mouse does in the Scene View (`WF2-VIEW-01`): highlight, click, drag and drop.
//!
//! The running game answers what is under the cursor and draws the outlines, so highlights fit the
//! real shapes and hide behind solid things.

use crate::canvas_marks::{is_barrier, marks};
use crate::canvas_math::{at, camera, ray_box, slide};
use crate::live_sync::{flush_deltas_over_client, DeltaSyncReport};
use crate::world_query::{
    game_view, ground_heights, pick_world, preview_asset, show_marks, GameLink, GameView,
};
use eod_core::{align_mat4_up, SelectionDisplayMode, StudioCommand, StudioState, TrackEditMode, ViewportTool};
use eod_formats::{Mat4, SceneEntity};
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
    /// A click without a drag. Clicking the same spot again steps through what lies behind.
    Click { u: f32, v: f32 },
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
    /// Ends a drag. `cancel` puts the object back.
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
    /// Where the game's camera is and how it projects.
    Camera,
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
    /// A car nearer than anything else under the cursor.
    pub car_slot: Option<u32>,
    pub pos: Option<[f32; 3]>,
    pub transform: Option<Mat4>,
    pub camera: Option<CanvasCamera>,
    pub sync: Option<DeltaSyncReport>,
}

struct Drag {
    entity_id: u64,
    start: Mat4,
    from: (f32, f32),
    view: GameView,
}

#[derive(Default)]
struct Inner {
    selected: Option<u64>,
    hovered: Option<u64>,
    ruler_spot: Option<[f32; 3]>,
    shown: Value,
    last_click: Option<((f32, f32), Vec<u64>)>,
    drag: Option<Drag>,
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
        let mut reply = CanvasReply::default();
        match op {
            CanvasOp::Hover { u, v } => {
                let (target, _) = me.target(studio, link, u, v, &[])?;
                me.hovered = target.as_ref().and_then(|t| t.entity_id);
                let ruler = lock(studio)?.viewport().tool == ViewportTool::Ruler;
                me.ruler_spot = target.as_ref().filter(|t| ruler && t.is_ground).map(|t| t.pos);
                reply.target = target;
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
                let (target, view) = me.target(studio, link, u, v, &[])?;
                let reach = target.as_ref().map_or(f64::MAX, |t| f64::from(t.distance));
                let under = target.as_ref().and_then(|t| t.entity_id);
                let moves = !matches!(lock(studio)?.viewport().tool, ViewportTool::Select | ViewportTool::Ruler);
                reply.grab_id = under.filter(|id| moves && me.selected == Some(*id));
                // The selected object wins over a car next to it.
                if reply.grab_id.is_none() {
                    reply.car_slot = view.and_then(|view| car_under(link, &view, u, v, reach));
                }
                reply.target = target;
            }
            CanvasOp::Click { u, v } if lock(studio)?.viewport().tool == ViewportTool::Ruler => {
                let (target, _) = me.target(studio, link, u, v, &[])?;
                let spot = target.filter(|t| t.is_ground).ok_or("The ruler measures between points on the ground")?;
                lock(studio)?.dispatch(StudioCommand::AddRulerPoint { point: spot.pos }).map_err(|e| e.to_string())?;
                me.draw(studio, link)?;
            }
            CanvasOp::Click { u, v } => {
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
            CanvasOp::EndDrag { cancel } => {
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
            CanvasOp::Camera => reply.camera = camera(&game_view(link)?),
        }
        Ok(reply)
    }
}

impl Inner {
    /// What lies under the cursor. Ground has a position but nothing to highlight.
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
            entity_id: hit.entity_id.filter(|_| !hit.is_ground),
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
        let mut seen = match self.last_click.take() {
            Some(((x, y), seen)) if (x - u).hypot(y - v) < SAME_SPOT => seen,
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

    /// Where the dragged object belongs now. The first call opens the one Undo step of the drag.
    fn drag(
        &mut self,
        studio: &Mutex<StudioState>,
        link: &GameLink,
        entity_id: u64,
        (u, v): (f32, f32),
        on_ground: bool,
        align: bool,
    ) -> Result<Mat4, String> {
        if self.drag.as_ref().is_none_or(|d| d.entity_id != entity_id) {
            let entity = find(studio, entity_id)?;
            if entity.frozen {
                return Err(format!("{} is frozen. Unfreeze it to move it.", entity.name));
            }
            let view = game_view(link)?;
            let m = entity.transform;
            lock(studio)?.dispatch(StudioCommand::BeginGesture).map_err(|e| e.to_string())?;
            self.drag = Some(Drag { entity_id, start: m, from: (u, v), view });
        }
        let d = self.drag.as_ref().ok_or("no drag in progress")?;
        let viewport = lock(studio)?.viewport().clone();
        let snap = |value: f32, step: f32| {
            if viewport.snapping.enabled && step > 1e-4 { (value / step).round() * step } else { value }
        };
        let (du, dv) = (u - d.from.0, v - d.from.1);
        let mut m = d.start;
        match viewport.tool {
            ViewportTool::Move => {
                let from = [m[12], m[13], m[14]].map(f64::from);
                let to = slide(&d.view, from, (du, dv));
                for k in [0, 2] {
                    m[12 + k] += snap((to[k] - from[k]) as f32, viewport.snapping.move_step[k]);
                }
                if on_ground {
                    let below = ground_heights(link, &[[d.start[12], d.start[14]], [m[12], m[14]]], d.start[13] + 3.0)?;
                    if let [Some(was), Some(now)] = below.heights[..] {
                        m[13] = d.start[13] + now - was;
                    }
                    if let Some(up) = below.normals.get(1).copied().flatten().filter(|_| align) {
                        m = align_mat4_up(&m, up);
                    }
                }
            }
            ViewportTool::Rotate => {
                let (s, c) = snap(du * 360.0, viewport.snapping.rotate_deg).to_radians().sin_cos();
                for col in 0..3 {
                    let (x, z) = (d.start[col * 4], d.start[col * 4 + 2]);
                    m[col * 4] = c * x + s * z;
                    m[col * 4 + 2] = c * z - s * x;
                }
            }
            ViewportTool::Scale => {
                let grow = snap((2.5 * (du - dv)).exp(), viewport.snapping.scale_step[0]).clamp(0.05, 100.0);
                (0..12).filter(|i| i % 4 != 3).for_each(|i| m[i] *= grow);
            }
            ViewportTool::Skew => {
                for r in 0..3 {
                    m[4 + r] += d.start[r] * du * 2.0;
                    m[8 + r] -= d.start[r] * dv * 2.0;
                }
            }
            ViewportTool::Select | ViewportTool::Ruler => {}
        }
        Ok(m)
    }

    /// Sends the outlines, unless the game already shows exactly these.
    fn draw(&mut self, studio: &Mutex<StudioState>, link: &GameLink) -> Result<(), String> {
        let marks = {
            let guard = lock(studio)?;
            let entities = guard.scene().map(|s| s.entities.as_slice()).unwrap_or_default();
            marks(entities, self.selected, self.hovered, self.ruler_spot, guard.viewport())
        };
        if marks != self.shown {
            show_marks(link, &marks)?;
            self.shown = marks;
        }
        Ok(())
    }
}

/// The nearest car the ray passes through before `reach`.
fn car_under(link: &GameLink, view: &GameView, u: f32, v: f32, reach: f64) -> Option<u32> {
    let cars = link.lock().ok()?.query_race_cars(Duration::from_millis(200)).ok()?;
    let dir = view.ray(u, v);
    let hits = cars.iter().filter_map(|car| {
        let to = [0, 1, 2].map(|k| f64::from(car.pos[k]) + if k == 1 { 0.7 } else { 0.0 } - view.eye[k]);
        let along = to[0] * dir[0] + to[1] * dir[1] + to[2] * dir[2];
        let off = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2] - along * along).max(0.0).sqrt();
        (off < 1.2 && along > 0.0 && along - 1.6 < reach).then_some((along, car.slot))
    });
    hits.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, slot)| slot)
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

fn lock(studio: &Mutex<StudioState>) -> Result<MutexGuard<'_, StudioState>, String> {
    studio.lock().map_err(|_| "studio lock poisoned".to_string())
}

fn find(studio: &Mutex<StudioState>, id: u64) -> Result<SceneEntity, String> {
    let guard = lock(studio)?;
    let found = guard.scene().and_then(|s| s.entities.iter().find(|e| e.id == id));
    found.cloned().ok_or_else(|| "That object is no longer in the scene".to_string())
}

fn send_edits(studio: &Mutex<StudioState>, link: &GameLink) -> Result<DeltaSyncReport, String> {
    let deltas = lock(studio)?.take_pending_deltas();
    if deltas.is_empty() {
        return Ok(DeltaSyncReport::default());
    }
    let mut client = link.lock().map_err(|_| "live client lock poisoned".to_string())?;
    flush_deltas_over_client(&mut client, &deltas, Duration::from_millis(1500)).map_err(|e| e.to_string())
}
