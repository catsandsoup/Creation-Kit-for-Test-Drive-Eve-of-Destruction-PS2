//! Read-only 3D overlay primitive generator (gizmos, ruler lines/labels, Forge snap guides)
//! rendered on top of the live `eod-recomp` Metal viewport (`WF2-VIEW-01`).

use crate::camera::FreecamPose;
use crate::snap::find_nearest_forge_target;
use eod_core::{ActiveSceneSnapshot, GizmoSpace, SelectionDisplayMode, ViewportTool};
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
const COLOR_PROXY_PERM: [f32; 4] = [0.88, 0.92, 0.98, 0.55];
const COLOR_PROXY_CHAOS: [f32; 4] = [1.0, 0.56, 0.16, 0.72];
const COLOR_WHITE: [f32; 4] = [1.0, 1.0, 1.0, 0.95];
const COLOR_RULER_PT: [f32; 4] = [0.08, 0.22, 0.88, 1.0];
const COLOR_FORGE_GUIDE: [f32; 4] = [0.20, 0.90, 0.96, 0.95];

/// Builds all 3D overlay lines and labels from immutable `ActiveSceneSnapshot` + `FreecamPose`.
pub fn build_overlay_frame(
    scene: &ActiveSceneSnapshot,
    camera: &FreecamPose,
    selected_entity_id: Option<u64>,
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

    // 0. 3D proxy bounding boxes for all visible placed entities so dropped props are immediately visible.
    for ent in &scene.entities {
        if !ent.visible {
            continue;
        }
        let is_sel = selected_entity_id == Some(ent.id);
        let box_color = if is_sel {
            COLOR_ORANGE
        } else if format!("{:?}", ent.layer) == "Chaos" {
            COLOR_PROXY_CHAOS
        } else {
            COLOR_PROXY_PERM
        };
        push_entity_box(&mut frame.lines, camera, aspect, &ent.transform, box_color);
        if is_sel {
            let label_pt = [ent.transform[12], ent.transform[13] + 1.35, ent.transform[14]];
            push_label(&mut frame.labels, camera, aspect, label_pt, ent.name.clone(), COLOR_ORANGE);
        }
    }

    // 1. Selected entity gizmo & Forge snap guide.
    if let Some(sel_id) = selected_entity_id {
        if let Some(ent) = scene.entities.iter().find(|e| e.id == sel_id) {
            let origin = [ent.transform[12], ent.transform[13], ent.transform[14]];
            frame.gizmo_disabled = ent.frozen;

            let (ax_x, ax_y, ax_z) = match scene.viewport.gizmo_space {
                GizmoSpace::World => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
                GizmoSpace::Local => (
                    norm3([ent.transform[0], ent.transform[1], ent.transform[2]]),
                    norm3([ent.transform[4], ent.transform[5], ent.transform[6]]),
                    norm3([ent.transform[8], ent.transform[9], ent.transform[10]]),
                ),
            };

            let dist = dist3(origin, camera.pos).max(2.0);
            let gizmo_len = (dist * 0.14).clamp(0.8, 12.0);
            let (cx, cy, cz) = if ent.frozen {
                (COLOR_GRAY, COLOR_GRAY, COLOR_GRAY)
            } else {
                (COLOR_X, COLOR_Y, COLOR_Z)
            };

            match scene.viewport.tool {
                ViewportTool::Select => {
                    push_cross_marker(&mut frame.lines, camera, aspect, origin, gizmo_len * 0.35, COLOR_ORANGE);
                }
                ViewportTool::Move | ViewportTool::Scale | ViewportTool::Skew => {
                    push_axis(&mut frame.lines, camera, aspect, origin, ax_x, gizmo_len, cx);
                    push_axis(&mut frame.lines, camera, aspect, origin, ax_y, gizmo_len, cy);
                    push_axis(&mut frame.lines, camera, aspect, origin, ax_z, gizmo_len, cz);
                    if scene.viewport.tool == ViewportTool::Skew {
                        // Diagonal shear guide between X and Y axes.
                        let p1 = add_scaled(origin, ax_x, gizmo_len * 0.6);
                        let p2 = add_scaled(origin, ax_y, gizmo_len * 0.6);
                        push_world_line(&mut frame.lines, camera, aspect, p1, p2, COLOR_ORANGE);
                    }
                }
                ViewportTool::Rotate => {
                    push_ring(&mut frame.lines, camera, aspect, origin, ax_y, ax_z, gizmo_len * 0.85, cx);
                    push_ring(&mut frame.lines, camera, aspect, origin, ax_x, ax_z, gizmo_len * 0.85, cy);
                    push_ring(&mut frame.lines, camera, aspect, origin, ax_x, ax_y, gizmo_len * 0.85, cz);
                }
                ViewportTool::Ruler => {}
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

    // 2. 3D Ruler polyline & segment labels (raised 10cm above terrain per WF2 scene_view.md).
    let lifted: Vec<[f32; 3]> = scene
        .viewport
        .ruler
        .points
        .iter()
        .map(|p| [p[0], p[1] + 0.10, p[2]])
        .collect();
    for pt in &lifted {
        push_cross_marker(&mut frame.lines, camera, aspect, *pt, 0.25, COLOR_RULER_PT);
    }
    for seg in scene.viewport.ruler.segments() {
        let a = [seg.start[0], seg.start[1] + 0.10, seg.start[2]];
        let b = [seg.end[0], seg.end[1] + 0.10, seg.end[2]];
        push_world_line(&mut frame.lines, camera, aspect, a, b, COLOR_WHITE);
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

fn push_axis(
    lines: &mut Vec<OverlayLine>,
    camera: &FreecamPose,
    aspect: f32,
    origin: [f32; 3],
    dir: [f32; 3],
    len: f32,
    color: [f32; 4],
) {
    let tip = add_scaled(origin, dir, len);
    push_world_line(lines, camera, aspect, origin, tip, color);
    // Arrowhead barbs so X/Y/Z gizmo directions read clearly at any distance.
    let back = add_scaled(origin, dir, len * 0.82);
    let side = if dir[1].abs() < 0.9 {
        norm3([dir[2], 0.0, -dir[0]])
    } else {
        [1.0, 0.0, 0.0]
    };
    let head_r = len * 0.09;
    push_world_line(lines, camera, aspect, tip, add_scaled(back, side, head_r), color);
    push_world_line(lines, camera, aspect, tip, add_scaled(back, side, -head_r), color);
}

fn push_entity_box(
    lines: &mut Vec<OverlayLine>,
    camera: &FreecamPose,
    aspect: f32,
    m: &[f32; 16],
    color: [f32; 4],
) {
    let xform = |lx: f32, ly: f32, lz: f32| -> [f32; 3] {
        [
            m[0] * lx + m[4] * ly + m[8] * lz + m[12],
            m[1] * lx + m[5] * ly + m[9] * lz + m[13],
            m[2] * lx + m[6] * ly + m[10] * lz + m[14],
        ]
    };
    let h = 0.75f32;
    let c = [
        xform(-h, 0.0, -h), xform(h, 0.0, -h), xform(h, 0.0, h), xform(-h, 0.0, h),
        xform(-h, 1.5, -h), xform(h, 1.5, -h), xform(h, 1.5, h), xform(-h, 1.5, h),
    ];
    let edges = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for (i, j) in edges {
        push_world_line(lines, camera, aspect, c[i], c[j], color);
    }
}

fn push_ring(
    lines: &mut Vec<OverlayLine>,
    camera: &FreecamPose,
    aspect: f32,
    origin: [f32; 3],
    u: [f32; 3],
    v: [f32; 3],
    radius: f32,
    color: [f32; 4],
) {
    const SEGMENTS: usize = 24;
    let mut prev = add_scaled(origin, u, radius);
    for i in 1..=SEGMENTS {
        let theta = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        let (s, c) = theta.sin_cos();
        let next = [
            origin[0] + (u[0] * c + v[0] * s) * radius,
            origin[1] + (u[1] * c + v[1] * s) * radius,
            origin[2] + (u[2] * c + v[2] * s) * radius,
        ];
        push_world_line(lines, camera, aspect, prev, next, color);
        prev = next;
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
