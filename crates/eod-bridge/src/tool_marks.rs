//! Lines on the ground for the tools of each editing mode: the brush, points of lines, and the road
//! of the Navigation mode with its yellow and orange edges.

use crate::canvas_tools::CanvasTool;
use eod_core::{PathRef, StudioState, TrackEditMode};
use eod_formats::{right_of, smooth_curve, NavRoute};
use serde_json::{json, Value};

const BRUSH: [f32; 4] = [1.0, 1.0, 1.0, 0.95];
const BRUSH_CORE: [f32; 4] = [1.0, 1.0, 1.0, 0.4];
const LINE: [f32; 4] = [0.35, 0.65, 1.0, 1.0];
const POINT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const CHOSEN: [f32; 4] = [1.0, 0.58, 0.14, 1.0];
const RACE_EDGE: [f32; 4] = [1.0, 0.85, 0.1, 1.0];
const OUTER_EDGE: [f32; 4] = [1.0, 0.45, 0.05, 0.9];
const ALT_LINE: [f32; 4] = [0.6, 0.45, 1.0, 1.0];
const START: [f32; 4] = [0.2, 0.95, 0.35, 1.0];
const CHECKPOINT: [f32; 4] = [0.2, 0.85, 1.0, 1.0];
const OBSTACLE: [f32; 4] = [1.0, 0.25, 0.2, 1.0];
/// Distance between the points of a drawn curve.
const STEP_M: f32 = 2.0;

pub(crate) struct ToolView<'a> {
    pub tool: &'a CanvasTool,
    pub spot: Option<[f32; 3]>,
    pub path: Option<PathRef>,
    pub point: Option<usize>,
    /// Where a ramp or a new stretch of line starts.
    pub from: Option<[f32; 3]>,
    pub eye: [f32; 3],
}

fn line(points: impl IntoIterator<Item = [f32; 3]>, color: [f32; 4], width: f32) -> Value {
    json!({"points": points.into_iter().flatten().collect::<Vec<f32>>(), "color": color, "width": width, "drape": true})
}

fn ring(c: [f32; 3], radius: f32, color: [f32; 4], width: f32) -> Value {
    let sides = (12.0 + radius * 2.0).min(72.0) as usize;
    let at = |i: usize| (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
    line((0..=sides).map(|i| [c[0] + radius * at(i).1, c[1], c[2] + radius * at(i).0]), color, width)
}

/// Points keep about the same size on the picture, near and far.
fn point_size(p: &[f32; 3], eye: &[f32; 3]) -> f32 {
    let away = (0..3).map(|k| (p[k] - eye[k]).powi(2)).sum::<f32>().sqrt();
    (away * 0.011).clamp(0.2, 8.0)
}

fn route_lines(route: &NavRoute, center: [f32; 4], out: &mut Vec<Value>) {
    let points: Vec<[f32; 5]> =
        route.points.iter().map(|p| [p.pos[0], p.pos[1], p.pos[2], p.race_half_width_m, p.outer_half_width_m]).collect();
    let curve = smooth_curve(&points, route.closed, STEP_M);
    if curve.len() < 2 {
        return;
    }
    let middle: Vec<[f32; 3]> = curve.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let right = right_of(&middle, route.closed);
    let edge = |k: usize, side: f32| {
        curve.iter().zip(&right).map(move |(p, r)| [p[0] + r[0] * p[k] * side, p[1], p[2] + r[1] * p[k] * side])
    };
    for side in [-1.0, 1.0] {
        out.push(line(edge(4, side), OUTER_EDGE, 1.5));
        out.push(line(edge(3, side), RACE_EDGE, 2.0));
    }
    out.push(line(middle, center, 1.5));
}

/// A gate across the road at one of its points.
fn gate(route: &NavRoute, index: usize, color: [f32; 4], arrow: bool, out: &mut Vec<Value>) {
    let Some(p) = route.points.get(index) else { return };
    let middle: Vec<[f32; 3]> = route.points.iter().map(|p| p.pos).collect();
    let n = middle.len();
    let near = |i: usize, back: bool| match (back, route.closed) {
        (true, true) => (i + n - 1) % n,
        (true, false) => i.saturating_sub(1),
        (false, true) => (i + 1) % n,
        (false, false) => (i + 1).min(n - 1),
    };
    let (a, b) = (middle[near(index, true)], middle[near(index, false)]);
    let (x, z) = (b[0] - a[0], b[2] - a[2]);
    let len = x.hypot(z);
    if len < 1e-3 {
        return;
    }
    let (ahead, right) = ([x / len, z / len], [z / len, -x / len]);
    let w = p.race_half_width_m;
    let at = |r: f32, f: f32| [p.pos[0] + right[0] * r + ahead[0] * f, p.pos[1], p.pos[2] + right[1] * r + ahead[1] * f];
    out.push(line([at(-w, 0.0), at(-0.5 * w, 0.0), at(0.0, 0.0), at(0.5 * w, 0.0), at(w, 0.0)], color, 4.0));
    if arrow {
        out.push(line([at(-1.5, 2.0), at(0.0, 5.0), at(1.5, 2.0)], color, 3.0));
    }
}

/// Everything the current mode draws on the ground.
pub(crate) fn tool_lines(studio: &StudioState, view: &ToolView) -> Vec<Value> {
    let mut out = Vec::new();
    let mode = studio.active_mode();
    if let (Some(c), Some((radius, core))) = (view.spot, view.tool.circle()) {
        out.push(ring(c, radius, BRUSH, 2.0));
        if core > 0.05 && core < 0.95 {
            out.push(ring(c, radius * core, BRUSH_CORE, 1.0));
        }
    }
    if let (Some(a), Some(b)) = (view.from, view.spot) {
        let part = |t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
        out.push(line((0..=32).map(|i| part(i as f32 / 32.0)), CHOSEN, 2.0));
    }
    if mode == TrackEditMode::Navigation {
        let nav = studio.navigation();
        for alt in &nav.alt_routes {
            route_lines(alt, ALT_LINE, &mut out);
        }
        route_lines(&nav.main_route, LINE, &mut out);
        nav.checkpoints.iter().for_each(|&c| gate(&nav.main_route, c, CHECKPOINT, false, &mut out));
        gate(&nav.main_route, nav.start_sector_index, START, true, &mut out);
        out.extend(nav.obstacles.iter().map(|o| ring(o.pos, o.radius_m, OBSTACLE, 2.0)));
        out.extend(nav.pit_point.iter().map(|p| ring(*p, 2.0, START, 2.5)));
    }
    if let Some((points, closed)) = view.path.and_then(|p| studio.path_points(p)) {
        if mode != TrackEditMode::Navigation {
            out.push(line(smooth_curve(&points, closed, STEP_M), LINE, 2.0));
        }
        for (i, p) in points.iter().enumerate() {
            let chosen = view.point == Some(i);
            let size = point_size(p, &view.eye);
            out.push(ring(*p, size, if chosen { CHOSEN } else { POINT }, if chosen { 4.0 } else { 2.5 }));
        }
    }
    out
}
