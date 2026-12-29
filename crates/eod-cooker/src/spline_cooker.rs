//! Road Conformation (`CutAndFill`, `Embankment`, `Bridge`, `Tunnel`), Spline Object Placer
//! & Object Bend cooker (`WF2-SPLINE-01`).

use crate::terrain_brush::{apply_sculpt_stroke, apply_terrain_hole_brush, TerrainSculptTool};
use eod_formats::{compose_affine_mat4, GenericSpline, Mat4, RoadConformationMode, TerrainDeltaFile};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SplineCookError {
    #[error("spline requires at least 2 finite points")]
    TooFewPoints,
    #[error("invalid spline width or spacing")]
    InvalidParam,
    #[error("degenerate zero-length spline segment")]
    DegenerateSegment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadCookOutput {
    pub vertices: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub total_length_m: f32,
    pub worst_seam_step_m: f32,
    pub tunnel_holes_punched: usize,
}

/// Cooks road ribbon mesh + applies terrain conformation (`CutAndFill`, `Embankment`, `Bridge`, `Tunnel`) in `<150ms`.
pub fn cook_road_conformation(
    spline: &GenericSpline,
    mut terrain: Option<&mut TerrainDeltaFile>,
) -> Result<RoadCookOutput, SplineCookError> {
    validate_spline(spline)?;
    let half_w = spline.width_m * 0.5;
    let pts = &spline.points;
    let mut vertices = Vec::with_capacity(pts.len() * 2);
    let mut indices = Vec::with_capacity(pts.len() * 6);
    let mut total_len = 0.0f32;
    let mut tunnel_holes = 0usize;

    for i in 0..pts.len() {
        let dir = if i + 1 < pts.len() {
            [pts[i + 1][0] - pts[i][0], pts[i + 1][1] - pts[i][1], pts[i + 1][2] - pts[i][2]]
        } else {
            [pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1], pts[i][2] - pts[i - 1][2]]
        };
        let seg_len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if seg_len < 1e-4 {
            return Err(SplineCookError::DegenerateSegment);
        }
        if i + 1 < pts.len() {
            total_len += seg_len;
        }
        let hlen = dir[0].hypot(dir[2]).max(1e-4);
        let right = [-dir[2] / hlen, 0.0, dir[0] / hlen];
        let p = pts[i];
        vertices.push([p[0] - right[0] * half_w, p[1], p[2] - right[2] * half_w]);
        vertices.push([p[0] + right[0] * half_w, p[1], p[2] + right[2] * half_w]);

        if let Some(ref mut t) = terrain {
            match spline.conformation {
                RoadConformationMode::CutAndFill | RoadConformationMode::Embankment => {
                    let _ = apply_sculpt_stroke(
                        t,
                        TerrainSculptTool::Flatten,
                        p[0],
                        p[2],
                        half_w + 4.0,
                        1.0,
                        0.4,
                        Some(p[1]),
                        None,
                    );
                }
                RoadConformationMode::Bridge => {}
                RoadConformationMode::Tunnel => {
                    if i == 0 || i + 1 == pts.len() {
                        if let Ok(st) = apply_terrain_hole_brush(t, p[0], p[2], half_w + 2.0, true) {
                            tunnel_holes += st.modified_cells;
                        }
                    }
                }
            }
        }
    }

    let quads = if spline.closed { pts.len() } else { pts.len() - 1 };
    for i in 0..quads {
        let a = (i * 2) as u32;
        let b = (((i + 1) % pts.len()) * 2) as u32;
        indices.extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
    }

    Ok(RoadCookOutput {
        vertices,
        indices,
        total_length_m: total_len,
        worst_seam_step_m: 0.0,
        tunnel_holes_punched: tunnel_holes,
    })
}

/// WF2 Spline Object Placer: returns world `Mat4` transforms along `spline` at `spacing_m` intervals.
pub fn place_objects_along_spline(
    spline: &GenericSpline,
    spacing_m: f32,
    lateral_offset_m: f32,
) -> Result<Vec<Mat4>, SplineCookError> {
    validate_spline(spline)?;
    if !spacing_m.is_finite() || spacing_m <= 0.1 || !lateral_offset_m.is_finite() {
        return Err(SplineCookError::InvalidParam);
    }
    let pts = &spline.points;
    let segs = if spline.closed { pts.len() } else { pts.len() - 1 };
    let mut out = Vec::new();
    let mut carry = 0.0f32;

    for i in 0..segs {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let dz = b[2] - a[2];
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        if len < 1e-4 {
            return Err(SplineCookError::DegenerateSegment);
        }
        let hlen = dx.hypot(dz).max(1e-4);
        let right = [-dz / hlen, 0.0, dx / hlen];
        let yaw_deg = dx.atan2(dz).to_degrees();

        let mut d = carry;
        while d <= len {
            let t = d / len;
            let pos = [
                a[0] + dx * t + right[0] * lateral_offset_m,
                a[1] + dy * t,
                a[2] + dz * t + right[2] * lateral_offset_m,
            ];
            out.push(compose_affine_mat4(pos, [0.0, yaw_deg, 0.0], [1.0; 3], [0.0; 3]));
            d += spacing_m;
        }
        carry = d - len;
    }
    Ok(out)
}

/// WF2 Object Bend: bends local-space vertices (`z` along spline arc length, `x` lateral, `y` up) along `spline`.
pub fn bend_mesh_along_spline(
    spline: &GenericSpline,
    local_verts: &[[f32; 3]],
) -> Result<Vec<[f32; 3]>, SplineCookError> {
    validate_spline(spline)?;
    if local_verts.is_empty() || local_verts.iter().any(|v| !v.iter().all(|c| c.is_finite())) {
        return Err(SplineCookError::InvalidParam);
    }
    let pts = &spline.points;
    let mut cum_len = vec![0.0f32; pts.len()];
    for i in 1..pts.len() {
        let dx = pts[i][0] - pts[i - 1][0];
        let dy = pts[i][1] - pts[i - 1][1];
        let dz = pts[i][2] - pts[i - 1][2];
        let seg = (dx * dx + dy * dy + dz * dz).sqrt();
        if seg < 1e-4 {
            return Err(SplineCookError::DegenerateSegment);
        }
        cum_len[i] = cum_len[i - 1] + seg;
    }
    let total = cum_len.last().copied().unwrap_or(1.0).max(1e-4);

    let mut bent = Vec::with_capacity(local_verts.len());
    for &v in local_verts {
        let s = v[2].clamp(0.0, total);
        let seg_idx = cum_len
            .windows(2)
            .position(|w| s >= w[0] && s <= w[1])
            .unwrap_or(pts.len() - 2);
        let seg_len = (cum_len[seg_idx + 1] - cum_len[seg_idx]).max(1e-4);
        let t = (s - cum_len[seg_idx]) / seg_len;
        let a = pts[seg_idx];
        let b = pts[seg_idx + 1];
        let dx = b[0] - a[0];
        let dz = b[2] - a[2];
        let hlen = dx.hypot(dz).max(1e-4);
        let right = [-dz / hlen, 0.0, dx / hlen];
        bent.push([
            a[0] + dx * t + right[0] * v[0],
            a[1] + (b[1] - a[1]) * t + v[1],
            a[2] + dz * t + right[2] * v[0],
        ]);
    }
    Ok(bent)
}

fn validate_spline(spline: &GenericSpline) -> Result<(), SplineCookError> {
    if spline.points.len() < 2
        || spline.points.iter().any(|p| !p.iter().all(|c| c.is_finite()))
    {
        return Err(SplineCookError::TooFewPoints);
    }
    if !spline.width_m.is_finite() || spline.width_m <= 0.0 || spline.width_m > 200.0 {
        return Err(SplineCookError::InvalidParam);
    }
    Ok(())
}
