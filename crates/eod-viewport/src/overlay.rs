//! Read-only 3D overlay primitive generator (gizmos, ruler lines/labels, Forge snap guides)
//! rendered on top of the live `eod-recomp` Metal viewport (`WF2-VIEW-01`).

use crate::camera::FreecamPose;
use crate::snap::find_nearest_forge_target;
use eod_core::{handle_size, handles, ActiveSceneSnapshot, SelectionDisplayMode, ViewportTool};
use serde::{Deserialize, Serialize};

/// A single 2D NDC line segment for the Metal overlay pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayLine {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub color: [f32; 4],
}

/// A projected 2D normalized-screen label (`u, v in [0, 1]`, top-left origin) for SwiftUI HUD.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayLabel {
    pub u: f32,
    pub v: f32,
    pub text: String,
    pub color: [f32; 4],
}

/// Complete read-only overlay frame for one viewport render tick.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OverlayFrame {
    pub lines: Vec<OverlayLine>,
    pub labels: Vec<OverlayLabel>,
    pub gizmo_disabled: bool,
    pub forge_snap_target_id: Option<u64>,
}

const COLOR_X: [f32; 4] = [0.98, 0.26, 0.26, 1.0];
const COLOR_Y: [f32; 4] = [0.22, 0.90, 0.38, 1.0];
const COLOR_Z: [f32; 4] = [0.24, 0.58, 1.00, 1.0];
const COLOR_GRAY: [f32; 4] = [0.55, 0.57, 0.62, 0.85];
const COLOR_ORANGE: [f32; 4] = [1.0, 0.58, 0.14, 1.0];
/// The handle under the cursor.
const COLOR_HOT: [f32; 4] = [1.0, 0.95, 0.35, 1.0];
const COLOR_WHITE: [f32; 4] = [1.0, 1.0, 1.0, 0.95];
const COLOR_FORGE_GUIDE: [f32; 4] = [0.20, 0.90, 0.96, 0.95];

/// Builds all 3D overlay lines and labels from immutable `ActiveSceneSnapshot` + `FreecamPose`.
pub fn build_overlay_frame(
    scene: &ActiveSceneSnapshot,
    camera: &FreecamPose,
    selected_entity_id: Option<u64>,
    hot_handle: Option<usize>,
    aspect: f32,
) -> OverlayFrame {
    let mut frame = OverlayFrame::default();
    if !camera.is_valid() || !aspect.is_finite() || aspect <= 0.01 {
        return frame;
    }

    // Respect WF2 Selection Display = None (clean in-game view).
    if scene.viewport.selection_display == SelectionDisplayMode::None {
        return frame;
    }

    // The running game outlines objects and draws the ruler itself, so those lines fit the real
    // shapes and hide behind solid things. Only what sits on top of the picture is made here.
    // 1. Selected entity gizmo & Forge snap guide.
    if let Some(sel_id) = selected_entity_id {
        if let Some(ent) = scene.entities.iter().find(|e| e.id == sel_id) {
            let origin = [ent.transform[12], ent.transform[13], ent.transform[14]];
            frame.gizmo_disabled = ent.frozen;

            if scene.viewport.tool == ViewportTool::Select {
                push_cross_marker(&mut frame.lines, camera, aspect, origin, 0.35 * handle_size(&ent.transform, camera.pos), COLOR_ORANGE);
            }
            for h in handles(scene.viewport.tool, scene.viewport.gizmo_space, &ent.transform, camera.pos) {
                let color = if ent.frozen { COLOR_GRAY } else if hot_handle == Some(h.axis) { COLOR_HOT } else { [COLOR_X, COLOR_Y, COLOR_Z][h.axis] };
                for pair in h.points.windows(2) {
                    push_world_line(&mut frame.lines, camera, aspect, pair[0], pair[1], color);
                }
                push_tip(&mut frame.lines, camera, aspect, scene.viewport.tool, &h.points, color);
            }

            // Forge snap proximity guide to nearest other entity.
            if scene.viewport.snapping.forge_snap && !ent.frozen {
                let candidates: Vec<(u64, [f32; 3])> = scene
                    .entities
                    .iter()
                    .filter(|e| e.visible)
                    .map(|e| (e.id, [e.transform[12], e.transform[13], e.transform[14]]))
                    .collect();
                if let Some((tid, tpos, d)) = find_nearest_forge_target(
                    ent.id,
                    origin,
                    &candidates,
                    scene.viewport.snapping.forge_snap_radius_m,
                ) {
                    frame.forge_snap_target_id = Some(tid);
                    push_world_line(&mut frame.lines, camera, aspect, origin, tpos, COLOR_FORGE_GUIDE);
                    let mid = [
                        (origin[0] + tpos[0]) * 0.5,
                        (origin[1] + tpos[1]) * 0.5 + 0.3,
                        (origin[2] + tpos[2]) * 0.5,
                    ];
                    push_label(&mut frame.labels, camera, aspect, mid, format!("Snap {d:.2} m"), COLOR_FORGE_GUIDE);
                }
            }
        }
    }

    // 2. Ruler segment lengths.
    for seg in scene.viewport.ruler.segments() {
        let mid = [seg.midpoint[0], seg.midpoint[1] + 0.28, seg.midpoint[2]];
        push_label(
            &mut frame.labels,
            camera,
            aspect,
            mid,
            format!("{:.2} m", seg.length_m),
            COLOR_WHITE,
        );
    }

    frame
}

/// Arrows for Move, boxes for Scale, crossbars for Skew. Rings need none.
fn push_tip(lines: &mut Vec<OverlayLine>, camera: &FreecamPose, aspect: f32, tool: ViewportTool, points: &[[f32; 3]], color: [f32; 4]) {
    let (Some(&from), Some(&tip)) = (points.first(), points.last()) else { return };
    let len = dist3(from, tip);
    let dir = norm3([tip[0] - from[0], tip[1] - from[1], tip[2] - from[2]]);
    let side = if dir[1].abs() < 0.9 { norm3([dir[2], 0.0, -dir[0]]) } else { [1.0, 0.0, 0.0] };
    let r = len * 0.07;
    let corner = |back: f32, out: f32| add_scaled(add_scaled(tip, dir, -back * r), side, out * r);
    let shape: Vec<[f32; 3]> = match tool {
        ViewportTool::Move => vec![corner(2.6, 1.0), tip, corner(2.6, -1.0), corner(2.6, 1.0)],
        ViewportTool::Scale => vec![corner(0.0, 1.0), corner(2.0, 1.0), corner(2.0, -1.0), corner(0.0, -1.0), corner(0.0, 1.0)],
        ViewportTool::Skew => vec![corner(0.0, 1.6), corner(0.0, -1.6)],
        _ => return,
    };
    for pair in shape.windows(2) {
        push_world_line(lines, camera, aspect, pair[0], pair[1], color);
    }
}

fn push_cross_marker(
    lines: &mut Vec<OverlayLine>,
    camera: &FreecamPose,
    aspect: f32,
    center: [f32; 3],
    r: f32,
    color: [f32; 4],
) {
    push_world_line(lines, camera, aspect, [center[0] - r, center[1], center[2]], [center[0] + r, center[1], center[2]], color);
    push_world_line(lines, camera, aspect, [center[0], center[1] - r, center[2]], [center[0], center[1] + r, center[2]], color);
    push_world_line(lines, camera, aspect, [center[0], center[1], center[2] - r], [center[0], center[1], center[2] + r], color);
}

fn push_world_line(
    lines: &mut Vec<OverlayLine>,
    camera: &FreecamPose,
    aspect: f32,
    a: [f32; 3],
    b: [f32; 3],
    color: [f32; 4],
) {
    let (Some(pa), Some(pb)) = (
        camera.project_world_to_ndc(a, aspect),
        camera.project_world_to_ndc(b, aspect),
    ) else {
        return;
    };
    lines.push(OverlayLine {
        x0: pa[0],
        y0: pa[1],
        x1: pb[0],
        y1: pb[1],
        color,
    });
}

fn push_label(
    labels: &mut Vec<OverlayLabel>,
    camera: &FreecamPose,
    aspect: f32,
    world: [f32; 3],
    text: String,
    color: [f32; 4],
) {
    if let Some(p) = camera.project_world_to_ndc(world, aspect) {
        if p[0].abs() <= 1.05 && p[1].abs() <= 1.05 {
            labels.push(OverlayLabel {
                u: (p[0] + 1.0) * 0.5,
                v: (1.0 - p[1]) * 0.5,
                text,
                color,
            });
        }
    }
}

fn add_scaled(a: [f32; 3], b: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-5 {
        [1.0, 0.0, 0.0]
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}
