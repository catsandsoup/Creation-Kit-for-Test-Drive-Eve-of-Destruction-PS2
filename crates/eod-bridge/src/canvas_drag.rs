//! Moving, turning, stretching and skewing the selected object with the mouse, freely or by one of
//! its handles (`WF2-VIEW-01`).

use crate::canvas::{find, lock, Inner};
use crate::canvas_math::slide;
use crate::canvas_tools::on_picture;
use crate::world_query::{game_view, ground_heights, GameLink, GameView};
use eod_core::{
    align_mat4_up, handle_axes, handle_size, handles, pull_handle, SelectionDisplayMode, StudioCommand, StudioState, ViewportTool,
    ViewportToolState,
};
use eod_formats::Mat4;
use std::sync::Mutex;

/// How near the cursor must be to a handle, as a part of the picture's height.
const REACH: f32 = 0.018;

pub(crate) struct Drag {
    entity_id: u64,
    start: Mat4,
    from: (f32, f32),
    view: GameView,
    handle: Option<usize>,
}

type V3 = [f64; 3];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Which handle of an object is under the cursor.
pub(crate) fn handle_at(view: &GameView, tools: &ViewportToolState, m: &Mat4, (u, v): (f32, f32)) -> Option<usize> {
    if tools.selection_display == SelectionDisplayMode::None {
        return None;
    }
    let wide = 16.0 / 9.0;
    let off = |a: (f32, f32), b: (f32, f32)| {
        let (px, py, dx, dy) = ((u - a.0) * wide, v - a.1, (b.0 - a.0) * wide, b.1 - a.1);
        let t = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
        (px - dx * t).hypot(py - dy * t)
    };
    let mut best: Option<(usize, f32)> = None;
    for h in handles(tools.tool, tools.gizmo_space, m, view.eye.map(|c| c as f32)) {
        // The middle belongs to all three arrows, so it moves the object freely instead.
        let skip = if tools.tool == ViewportTool::Rotate { 0 } else { 2 };
        for pair in h.points[skip..].windows(2) {
            let (Some(a), Some(b)) = (on_picture(view, &pair[0]), on_picture(view, &pair[1])) else { continue };
            let d = off(a, b);
            if d < REACH && best.is_none_or(|x| d < x.1) {
                best = Some((h.axis, d));
            }
        }
    }
    best.map(|b| b.0)
}

/// How far along the line through `at` the cursor points, in metres.
fn along(view: &GameView, at: V3, dir: V3, (u, v): (f32, f32)) -> Option<f64> {
    let ray = view.ray(u, v);
    let w = [0, 1, 2].map(|k| at[k] - view.eye[k]);
    let b = dot(dir, ray);
    let straight = 1.0 - b * b;
    // An arrow that points at the viewer has no direction on the picture.
    (straight > 1e-3).then(|| (b * dot(ray, w) - dot(dir, w)) / straight)
}

/// The angle in degrees at which the cursor points at a ring around `axis`.
fn around(view: &GameView, at: V3, axis: V3, (u, v): (f32, f32)) -> Option<f64> {
    let ray = view.ray(u, v);
    let facing = dot(ray, axis);
    if facing.abs() < 0.08 {
        return None;
    }
    let t = dot([0, 1, 2].map(|k| at[k] - view.eye[k]), axis) / facing;
    let p = [0, 1, 2].map(|k| view.eye[k] + ray[k] * t - at[k]);
    let a = if axis[1].abs() < 0.9 { [axis[2], 0.0, -axis[0]] } else { [1.0, 0.0, 0.0] };
    let len = dot(a, axis);
    let a = crate::canvas_math::normal([0, 1, 2].map(|k| a[k] - axis[k] * len));
    let b = [axis[1] * a[2] - axis[2] * a[1], axis[2] * a[0] - axis[0] * a[2], axis[0] * a[1] - axis[1] * a[0]];
    (t > 0.0).then(|| dot(p, b).atan2(dot(p, a)).to_degrees())
}

/// How far a handle has been pulled, in the units of `pull_handle`.
fn pulled(d: &Drag, tools: &ViewportToolState, axis: usize, to: (f32, f32)) -> f32 {
    let at = [d.start[12], d.start[13], d.start[14]].map(f64::from);
    let dir = handle_axes(tools.tool, tools.gizmo_space, &d.start)[axis].map(f64::from);
    if tools.tool == ViewportTool::Rotate {
        return match (around(&d.view, at, dir, d.from), around(&d.view, at, dir, to)) {
            (Some(a), Some(b)) => ((b - a + 540.0).rem_euclid(360.0) - 180.0) as f32,
            // Seen from its edge, a ring is a line: left and right turn it.
            _ => (to.0 - d.from.0) * 360.0,
        };
    }
    let metres = match (along(&d.view, at, dir, d.from), along(&d.view, at, dir, to)) {
        (Some(a), Some(b)) => (b - a) as f32,
        _ => 0.0,
    };
    if tools.tool == ViewportTool::Move { metres } else { metres / handle_size(&d.start, d.view.eye.map(|c| c as f32)) }
}

impl Inner {
    /// Remembers which handle of the selected object the mouse went down on.
    pub(crate) fn grab_handle(&mut self, studio: &Mutex<StudioState>, link: &GameLink, id: u64, at: (f32, f32)) -> Result<bool, String> {
        let entity = find(studio, id)?;
        let tools = lock(studio)?.viewport().clone();
        self.handle = if entity.frozen { None } else { handle_at(&game_view(link)?, &tools, &entity.transform, at) };
        Ok(self.handle.is_some())
    }

    /// Where the dragged object belongs now. The first call opens the one Undo step of the drag.
    pub(crate) fn drag(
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
            lock(studio)?.dispatch(StudioCommand::BeginGesture).map_err(|e| e.to_string())?;
            let from = self.pressed.take().unwrap_or((u, v));
            self.drag = Some(Drag { entity_id, start: entity.transform, from, view, handle: self.handle.take() });
        }
        let d = self.drag.as_ref().ok_or("no drag in progress")?;
        let viewport = lock(studio)?.viewport().clone();
        let steps = &viewport.snapping;
        let snap = |value: f32, step: f32| if steps.enabled && step > 1e-4 { (value / step).round() * step } else { value };
        let (du, dv) = (u - d.from.0, v - d.from.1);
        let mut m = d.start;
        if let Some(axis) = d.handle {
            let step = match viewport.tool {
                ViewportTool::Move => steps.move_step[axis],
                ViewportTool::Rotate => steps.rotate_deg,
                _ => steps.scale_step[axis],
            };
            m = pull_handle(viewport.tool, viewport.gizmo_space, &m, axis, snap(pulled(d, &viewport, axis, (u, v)), step));
        } else {
            match viewport.tool {
                ViewportTool::Move => {
                    let from = [m[12], m[13], m[14]].map(f64::from);
                    let to = slide(&d.view, from, (du, dv));
                    for k in [0, 2] {
                        m[12 + k] += snap((to[k] - from[k]) as f32, steps.move_step[k]);
                    }
                }
                ViewportTool::Rotate => {
                    m = pull_handle(ViewportTool::Rotate, eod_core::GizmoSpace::World, &m, 1, snap(du * 360.0, steps.rotate_deg));
                }
                ViewportTool::Scale => {
                    let grow = snap((2.5 * (du - dv)).exp(), steps.scale_step[0]).clamp(0.05, 100.0);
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
        }
        if on_ground && viewport.tool == ViewportTool::Move && d.handle != Some(1) {
            let below = ground_heights(link, &[[d.start[12], d.start[14]], [m[12], m[14]]], d.start[13] + 3.0)?;
            if let [Some(was), Some(now)] = below.heights[..] {
                m[13] = d.start[13] + now - was;
            }
            if let Some(up) = below.normals.get(1).copied().flatten().filter(|_| align) {
                m = align_mat4_up(&m, up);
            }
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas_math::at;

    /// Eye at the origin looking along +z, 90 degrees across and down.
    fn view() -> GameView {
        GameView { u: [0.5, 0.0, 0.5, 0.0], v: [0.0, -0.5, 0.5, 0.0], w: [0.0, 0.0, 1.0, 0.0], eye: [0.0; 3] }
    }

    #[test]
    fn a_handle_is_found_where_it_is_drawn_and_follows_the_cursor() {
        let m = at([0.0, 0.0, 20.0]);
        let mut tools = ViewportToolState { tool: ViewportTool::Move, ..Default::default() };
        // The arrows are 2.8 m long, so X ends at u = 0.5 + 0.5 * 2.8 / 20.
        assert_eq!(handle_at(&view(), &tools, &m, (0.56, 0.5)), Some(0));
        assert_eq!(handle_at(&view(), &tools, &m, (0.5, 0.44)), Some(1));
        assert_eq!(handle_at(&view(), &tools, &m, (0.62, 0.5)), None);
        let drag = |handle| Drag { entity_id: 1, start: m, from: (0.56, 0.5), view: view(), handle: Some(handle) };
        assert!((pulled(&drag(0), &tools, 0, (0.66, 0.53)) - 4.0).abs() < 0.05, "0.1 of the picture is 4 m there");
        assert_eq!(pulled(&drag(2), &tools, 2, (0.7, 0.5)).is_finite(), true);
        tools.tool = ViewportTool::Rotate;
        let half = Drag { from: (0.55, 0.5), ..drag(2) };
        let turn = pulled(&half, &tools, 2, (0.5, 0.45));
        assert!((turn - 90.0).abs() < 0.5, "a quarter of the ring turned {turn}");
        tools.selection_display = SelectionDisplayMode::None;
        assert_eq!(handle_at(&view(), &tools, &m, (0.56, 0.5)), None, "what is not shown cannot be grabbed");
    }
}
