//! Priority-ordered Terrain Decal ribbon/bend geometry cooker (`WF2-DECALS-01`).

use eod_formats::TerrainDecal;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DecalCookError {
    #[error("decal requires at least 2 finite bend points")]
    TooFewBendPoints,
    #[error("decal width must be finite and > 0")]
    InvalidWidth,
    #[error("degenerate zero-length decal bend segment")]
    DegenerateSegment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedDecalMesh {
    pub decal_id: u64,
    pub priority: i32,
    pub vertices: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// Cooks a priority-tagged ribbon mesh along a `TerrainDecal`'s bend handles (`<50ms`).
pub fn cook_decal_strip_mesh(decal: &TerrainDecal) -> Result<CookedDecalMesh, DecalCookError> {
    if !decal.width_m.is_finite() || decal.width_m <= 0.0 || decal.width_m > 500.0 {
        return Err(DecalCookError::InvalidWidth);
    }
    if decal.bend_points.len() < 2
        || decal
            .bend_points
            .iter()
            .any(|p| !p.iter().all(|c| c.is_finite()))
    {
        return Err(DecalCookError::TooFewBendPoints);
    }

    let half_w = decal.width_m * 0.5;
    let pts = &decal.bend_points;
    let mut vertices = Vec::with_capacity(pts.len() * 2);
    let mut indices = Vec::with_capacity((pts.len() - 1) * 6);

    for i in 0..pts.len() {
        let dir = if i + 1 < pts.len() {
            [pts[i + 1][0] - pts[i][0], 0.0, pts[i + 1][2] - pts[i][2]]
        } else {
            [pts[i][0] - pts[i - 1][0], 0.0, pts[i][2] - pts[i - 1][2]]
        };
        let len = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
        if len < 1e-4 {
            return Err(DecalCookError::DegenerateSegment);
        }
        let side = [-dir[2] / len, 0.0, dir[0] / len];
        let p = pts[i];
        // Lift slightly (+0.02m + priority bias) to prevent z-fighting on terrain.
        let y = p[1] + 0.02 + (decal.priority as f32) * 0.001;
        vertices.push([p[0] - side[0] * half_w, y, p[2] - side[2] * half_w]);
        vertices.push([p[0] + side[0] * half_w, y, p[2] + side[2] * half_w]);
    }

    for i in 0..(pts.len() - 1) {
        let b = (i * 2) as u32;
        indices.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
    }

    Ok(CookedDecalMesh {
        decal_id: decal.id,
        priority: decal.priority,
        vertices,
        indices,
    })
}

/// Cooks all visible decals sorted ascending by `priority` (higher priority draws on top).
pub fn cook_decal_container(decals: &[TerrainDecal]) -> Result<Vec<CookedDecalMesh>, DecalCookError> {
    let mut visible: Vec<&TerrainDecal> = decals.iter().filter(|d| d.visible).collect();
    visible.sort_by_key(|d| (d.priority, d.id));
    visible.into_iter().map(cook_decal_strip_mesh).collect()
}
