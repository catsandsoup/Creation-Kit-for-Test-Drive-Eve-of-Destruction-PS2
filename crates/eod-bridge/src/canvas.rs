//! What the mouse does in the Scene View (`WF2-VIEW-01`): highlight, click, drag and drop.
//!
//! The running game answers what is under the cursor and draws the outlines, so highlights fit the
//! real shapes and hide behind solid things.

use crate::canvas_math::{at, box_path, normal, ray_box};
use crate::live_sync::{flush_deltas_over_client, DeltaSyncReport};
use crate::world_query::{
    game_view, ground_heights, pick_world, preview_asset, show_marks, CameraLens, GameLink, GameView,
};
use eod_core::{SelectionDisplayMode, StudioCommand, StudioState, ViewportTool};
use eod_formats::{EntityKind, Mat4, SceneEntity};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

const HOVER: [f32; 4] = [1.0, 1.0, 1.0, 0.85];
const SELECTED: [f32; 4] = [1.0, 0.58, 0.14, 1.0];
const BARRIER: [f32; 4] = [0.45, 0.8, 1.0, 0.45];
const RULER: [f32; 4] = [0.35, 0.65, 1.0, 1.0];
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
        /// Keep it on the ground under the cursor.
        #[serde(default)]
        on_ground: bool,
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
    /// How the game's camera projects.
    Lens,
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

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CanvasReply {
    pub target: Option<CanvasTarget>,
    /// A car nearer than anything else under the cursor.
    pub car_slot: Option<u32>,
    pub pos: Option<[f32; 3]>,
    pub transform: Option<Mat4>,
    pub lens: Option<CameraLens>,
    pub sync: Option<DeltaSyncReport>,
}

struct Drag {
    entity_id: u64,
    start: Mat4,
    from: (f32, f32),
    view: GameView,
    /// How far in front of the camera the object stands.
    depth: f64,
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
        let mut reply = CanvasReply::default();
        match op {
            CanvasOp::Hover { u, v } => {
                let (target, _) = me.target(studio, link, u, v, &[])?;
                me.hovered = target.as_ref().and_then(|t| t.entity_id);
                let ruler = lock(studio)?.viewport().tool == ViewportTool::Ruler;
                me.ruler_spot = target.as_ref().filter(|_| ruler).map(|t| t.pos);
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
                reply.car_slot = view.and_then(|view| car_under(link, &view, u, v, reach));
                reply.target = target;
            }
            CanvasOp::Click { u, v } => {
                reply.target = me.click(studio, link, u, v)?;
                me.selected = reply.target.as_ref().and_then(|t| t.entity_id);
                me.draw(studio, link)?;
            }
            CanvasOp::Drag { entity_id, u, v, on_ground } => {
                let transform = me.drag(studio, link, entity_id, u, v, on_ground)?;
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
            CanvasOp::Lens => reply.lens = game_view(link)?.lens(),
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
        let shows_helpers = guard.viewport().selection_display == SelectionDisplayMode::Full;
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
        u: f32,
        v: f32,
        on_ground: bool,
    ) -> Result<Mat4, String> {
        if self.drag.as_ref().is_none_or(|d| d.entity_id != entity_id) {
            let entity = find(studio, entity_id)?;
            if entity.frozen {
                return Err(format!("{} is frozen. Unfreeze it to move it.", entity.name));
            }
            let view = game_view(link)?;
            let ahead = normal([view.w[0], view.w[1], view.w[2]]);
            let m = entity.transform;
            let depth = (0..3).map(|k| (f64::from(m[12 + k]) - view.eye[k]) * ahead[k]).sum::<f64>().max(0.5);
            lock(studio)?.dispatch(StudioCommand::BeginGesture).map_err(|e| e.to_string())?;
            self.drag = Some(Drag { entity_id, start: m, from: (u, v), view, depth });
        }
        let d = self.drag.as_ref().ok_or("no drag in progress")?;
        let viewport = lock(studio)?.viewport().clone();
        let snap = |value: f32, step: f32| {
            if viewport.snapping.enabled && step > 1e-4 { (value / step).round() * step } else { value }
        };
        let (du, dv) = (u - d.from.0, v - d.from.1);
        let mut m = d.start;
        match viewport.tool {
            ViewportTool::Move if on_ground => {
                let hit = pick_world(link, u.clamp(0.0, 1.0), v.clamp(0.0, 1.0), &[entity_id])?;
                if hit.hit {
                    let step = viewport.snapping.move_step;
                    m[12] = snap(hit.pos[0], step[0]);
                    m[13] = hit.pos[1];
                    m[14] = snap(hit.pos[2], step[2]);
                }
            }
            ViewportTool::Move => {
                let ahead = normal([d.view.w[0], d.view.w[1], d.view.w[2]]);
                let on_plane = |u: f32, v: f32| {
                    let ray = d.view.ray(u, v);
                    let along = (ray[0] * ahead[0] + ray[1] * ahead[1] + ray[2] * ahead[2]).max(1e-3);
                    ray.map(|c| c * d.depth / along)
                };
                let (a, b) = (on_plane(d.from.0, d.from.1), on_plane(u, v));
                for k in 0..3 {
                    m[12 + k] += snap((b[k] - a[k]) as f32, viewport.snapping.move_step[k]);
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
            marks(entities, self, guard.viewport().selection_display == SelectionDisplayMode::Full)
        };
        if marks != self.shown {
            show_marks(link, &marks)?;
            self.shown = marks;
        }
        Ok(())
    }
}

fn marks(entities: &[SceneEntity], on: &Inner, helpers: bool) -> Value {
    let mut outlines = Vec::new();
    let mut lines = Vec::new();
    let paint = |id: u64| {
        if on.selected == Some(id) {
            Some((SELECTED, 3.0))
        } else {
            (on.hovered == Some(id)).then_some((HOVER, 2.0))
        }
    };
    for e in entities.iter().filter(|e| e.visible) {
        if is_barrier(e) {
            let faint = helpers.then_some((BARRIER, 1.5));
            if let Some((color, width)) = paint(e.id).or(faint) {
                lines.push(json!({"points": box_path(&e.transform), "color": color, "width": width}));
            }
        } else if let Some((color, width)) = paint(e.id) {
            outlines.push(json!({"entity_id": e.id, "color": color, "width": width}));
        }
    }
    if let Some(c) = on.ruler_spot {
        let ring: Vec<f32> = (0..=24)
            .flat_map(|i| {
                let (s, k) = (i as f32 / 24.0 * std::f32::consts::TAU).sin_cos();
                [c[0] + 0.35 * k, c[1], c[2] + 0.35 * s]
            })
            .collect();
        lines.push(json!({"points": ring, "color": RULER, "width": 2.5, "drape": true}));
    }
    json!({"outlines": outlines, "lines": lines})
}

/// The nearest car the ray passes through before `reach`.
fn car_under(link: &GameLink, view: &GameView, u: f32, v: f32, reach: f64) -> Option<u32> {
    let cars = link.lock().ok()?.query_race_cars(Duration::from_millis(200)).ok()?;
    let dir = view.ray(u, v);
    let hits = cars.iter().filter_map(|car| {
        let to = [0, 1, 2].map(|k| f64::from(car.pos[k]) + if k == 1 { 0.7 } else { 0.0 } - view.eye[k]);
        let along = to[0] * dir[0] + to[1] * dir[1] + to[2] * dir[2];
        let off = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2] - along * along).max(0.0).sqrt();
        (off < 1.6 && along > 0.0 && along - 1.6 < reach).then_some((along, car.slot))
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

fn is_barrier(e: &SceneEntity) -> bool {
    matches!(e.kind, EntityKind::InvisibleTrackBarrier | EntityKind::InvisibleHeightBarrier)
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
