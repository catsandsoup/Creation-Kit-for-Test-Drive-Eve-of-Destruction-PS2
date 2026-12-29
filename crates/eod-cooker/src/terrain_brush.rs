//! Pure-Rust Terrain Paint (`Circle`/`Bitmap`/`Smooth`/`Fill`), Terrain Sculpt
//! (`Raise`/`Lower`/`Smooth`/`Flatten`/`Ramp`) & 1-Bit Tunnel Hole brush cooker (`WF2-TERRAIN-01`).

use eod_formats::TerrainDeltaFile;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TerrainCookError {
    #[error("invalid brush parameter: {0}")]
    InvalidParam(String),
    #[error("terrain layer index {0} out of bounds")]
    LayerOutOfBounds(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainPaintBrush {
    Circle,
    Bitmap,
    Smooth,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainSculptTool {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Ramp,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerrainPatchStats {
    pub modified_cells: usize,
    pub modified_vertices: usize,
}

/// Fills the entire terrain with `layer_index`'s surface material (`Fill terrain with this layer`).
pub fn fill_terrain_layer(
    terrain: &mut TerrainDeltaFile,
    layer_index: usize,
) -> Result<TerrainPatchStats, TerrainCookError> {
    let layer = terrain
        .layers
        .get(layer_index)
        .ok_or(TerrainCookError::LayerOutOfBounds(layer_index))?;
    let code = layer.surface.to_code();
    let count = terrain.surface_override.len();
    terrain.surface_override.fill(code);
    Ok(TerrainPatchStats {
        modified_cells: count,
        modified_vertices: 0,
    })
}

/// Applies one WF2 Terrain Paint brush stroke (`Circle`, `Bitmap`, `Smooth`, or `Fill`).
#[allow(clippy::too_many_arguments)]
pub fn apply_paint_stroke(
    terrain: &mut TerrainDeltaFile,
    brush: TerrainPaintBrush,
    layer_index: usize,
    world_x: f32,
    world_z: f32,
    radius_m: f32,
    opacity: f32,
    falloff: f32,
    smooth_size: u32,
) -> Result<TerrainPatchStats, TerrainCookError> {
    if brush == TerrainPaintBrush::Fill {
        return fill_terrain_layer(terrain, layer_index);
    }
    validate_brush(world_x, world_z, radius_m, opacity, falloff)?;
    let layer = terrain
        .layers
        .get(layer_index)
        .ok_or(TerrainCookError::LayerOutOfBounds(layer_index))?;
    let code = layer.surface.to_code();

    let n = terrain.grid_n as i32;
    let ext = terrain.extent_m;
    let cell_size = (2.0 * ext) / (n as f32);
    let r_cells = (radius_m / cell_size).ceil() as i32 + 1;
    let cx0 = (((world_x + ext) / cell_size).floor() as i32).clamp(0, n - 1);
    let cz0 = (((world_z + ext) / cell_size).floor() as i32).clamp(0, n - 1);

    let snapshot = if brush == TerrainPaintBrush::Smooth {
        Some(terrain.surface_override.clone())
    } else {
        None
    };
    let smooth_r = smooth_size.clamp(1, 8) as i32;
    let mut modified = 0usize;

    for cz in (cz0 - r_cells).max(0)..=(cz0 + r_cells).min(n - 1) {
        for cx in (cx0 - r_cells).max(0)..=(cx0 + r_cells).min(n - 1) {
            let wx = -ext + (cx as f32 + 0.5) * cell_size;
            let wz = -ext + (cz as f32 + 0.5) * cell_size;
            let d = ((wx - world_x).powi(2) + (wz - world_z).powi(2)).sqrt();
            if d > radius_m {
                continue;
            }
            let w = brush_weight(d, radius_m, opacity, falloff);
            let idx = (cz * n + cx) as usize;
            match brush {
                TerrainPaintBrush::Circle => {
                    if w >= 0.25 {
                        terrain.surface_override[idx] = code;
                        modified += 1;
                    }
                }
                TerrainPaintBrush::Bitmap => {
                    // Deterministic stipple pattern simulating WF2 Bitmap stamp texture.
                    let hash = ((cx as u32).wrapping_mul(73856093) ^ (cz as u32).wrapping_mul(19349663)) & 0xFF;
                    if (hash as f32 / 255.0) <= w {
                        terrain.surface_override[idx] = code;
                        modified += 1;
                    }
                }
                TerrainPaintBrush::Smooth => {
                    if let Some(ref src) = snapshot {
                        // Majority neighbor surface filter within smooth_r.
                        let mut counts = [0u16; 256];
                        for nz in (cz - smooth_r).max(0)..=(cz + smooth_r).min(n - 1) {
                            for nx in (cx - smooth_r).max(0)..=(cx + smooth_r).min(n - 1) {
                                let c = src[(nz * n + nx) as usize] as usize;
                                counts[c] = counts[c].saturating_add(1);
                            }
                        }
                        if let Some((best, _)) = counts.iter().enumerate().max_by_key(|&(_, &c)| c) {
                            if terrain.surface_override[idx] != best as u8 {
                                terrain.surface_override[idx] = best as u8;
                                modified += 1;
                            }
                        }
                    }
                }
                TerrainPaintBrush::Fill => unreachable!(),
            }
        }
    }

    Ok(TerrainPatchStats {
        modified_cells: modified,
        modified_vertices: 0,
    })
}

/// Applies one Terrain Sculpt brush stroke (`Raise`, `Lower`, `Smooth`, `Flatten`, `Ramp`).
#[allow(clippy::too_many_arguments)]
pub fn apply_sculpt_stroke(
    terrain: &mut TerrainDeltaFile,
    tool: TerrainSculptTool,
    world_x: f32,
    world_z: f32,
    radius_m: f32,
    strength: f32,
    falloff: f32,
    target_y: Option<f32>,
    ramp_end: Option<[f32; 3]>,
) -> Result<TerrainPatchStats, TerrainCookError> {
    validate_brush(world_x, world_z, radius_m, strength.abs().max(0.01), falloff)?;
    if !strength.is_finite() || strength <= 0.0 {
        return Err(TerrainCookError::InvalidParam(
            "sculpt strength must be finite and > 0".to_string(),
        ));
    }
    if let Some(ty) = target_y {
        if !ty.is_finite() {
            return Err(TerrainCookError::InvalidParam("target_y must be finite".into()));
        }
    }
    if let Some(re) = ramp_end {
        if !re.iter().all(|c| c.is_finite()) {
            return Err(TerrainCookError::InvalidParam("ramp_end must be finite".into()));
        }
    }

    let n = terrain.grid_n as i32;
    let stride = n + 1;
    let ext = terrain.extent_m;
    let step = (2.0 * ext) / (n as f32);
    let r_verts = (radius_m / step).ceil() as i32 + 1;
    let vx0 = (((world_x + ext) / step).round() as i32).clamp(0, n);
    let vz0 = (((world_z + ext) / step).round() as i32).clamp(0, n);

    let snapshot = if tool == TerrainSculptTool::Smooth {
        Some(terrain.height_delta.clone())
    } else {
        None
    };
    let center_h = terrain.height_delta[(vz0 * stride + vx0) as usize];
    let flat_target = target_y.unwrap_or(center_h);
    let mut modified = 0usize;

    for vz in (vz0 - r_verts).max(0)..=(vz0 + r_verts).min(n) {
        for vx in (vx0 - r_verts).max(0)..=(vx0 + r_verts).min(n) {
            let wx = -ext + (vx as f32) * step;
            let wz = -ext + (vz as f32) * step;
            let d = ((wx - world_x).powi(2) + (wz - world_z).powi(2)).sqrt();
            if d > radius_m {
                continue;
            }
            let w = brush_weight(d, radius_m, 1.0, falloff);
            let idx = (vz * stride + vx) as usize;
            match tool {
                TerrainSculptTool::Raise => {
                    terrain.height_delta[idx] += strength * w;
                }
                TerrainSculptTool::Lower => {
                    terrain.height_delta[idx] -= strength * w;
                }
                TerrainSculptTool::Flatten => {
                    let cur = terrain.height_delta[idx];
                    terrain.height_delta[idx] = cur + (flat_target - cur) * (w * strength.min(1.0));
                }
                TerrainSculptTool::Smooth => {
                    if let Some(ref src) = snapshot {
                        let mut sum = 0.0f32;
                        let mut cnt = 0.0f32;
                        for nz in (vz - 1).max(0)..=(vz + 1).min(n) {
                            for nx in (vx - 1).max(0)..=(vx + 1).min(n) {
                                sum += src[(nz * stride + nx) as usize];
                                cnt += 1.0;
                            }
                        }
                        let avg = sum / cnt.max(1.0);
                        let cur = src[idx];
                        terrain.height_delta[idx] = cur + (avg - cur) * (w * strength.min(1.0));
                    }
                }
                TerrainSculptTool::Ramp => {
                    let end = ramp_end.unwrap_or([world_x + radius_m, flat_target + strength, world_z]);
                    let rx = end[0] - world_x;
                    let rz = end[2] - world_z;
                    let rlen2 = (rx * rx + rz * rz).max(1e-4);
                    let t = (((wx - world_x) * rx + (wz - world_z) * rz) / rlen2).clamp(0.0, 1.0);
                    let desired = flat_target + (end[1] - flat_target) * t;
                    let cur = terrain.height_delta[idx];
                    terrain.height_delta[idx] = cur + (desired - cur) * w;
                }
            }
            modified += 1;
        }
    }

    Ok(TerrainPatchStats {
        modified_cells: 0,
        modified_vertices: modified,
    })
}

/// Punches or restores 1-bit tunnel portal holes inside `radius_m`.
pub fn apply_terrain_hole_brush(
    terrain: &mut TerrainDeltaFile,
    world_x: f32,
    world_z: f32,
    radius_m: f32,
    punch_hole: bool,
) -> Result<TerrainPatchStats, TerrainCookError> {
    validate_brush(world_x, world_z, radius_m, 1.0, 0.0)?;
    let n = terrain.grid_n as i32;
    let ext = terrain.extent_m;
    let cell_size = (2.0 * ext) / (n as f32);
    let r_cells = (radius_m / cell_size).ceil() as i32 + 1;
    let cx0 = (((world_x + ext) / cell_size).floor() as i32).clamp(0, n - 1);
    let cz0 = (((world_z + ext) / cell_size).floor() as i32).clamp(0, n - 1);

    let mut modified = 0usize;
    for cz in (cz0 - r_cells).max(0)..=(cz0 + r_cells).min(n - 1) {
        for cx in (cx0 - r_cells).max(0)..=(cx0 + r_cells).min(n - 1) {
            let wx = -ext + (cx as f32 + 0.5) * cell_size;
            let wz = -ext + (cz as f32 + 0.5) * cell_size;
            let d = ((wx - world_x).powi(2) + (wz - world_z).powi(2)).sqrt();
            if d <= radius_m {
                terrain.set_hole(cx as u32, cz as u32, punch_hole);
                modified += 1;
            }
        }
    }
    Ok(TerrainPatchStats {
        modified_cells: modified,
        modified_vertices: 0,
    })
}

fn validate_brush(x: f32, z: f32, radius_m: f32, opacity: f32, falloff: f32) -> Result<(), TerrainCookError> {
    if !x.is_finite() || !z.is_finite() {
        return Err(TerrainCookError::InvalidParam("brush world position must be finite".into()));
    }
    if !radius_m.is_finite() || radius_m <= 0.0 || radius_m > 2000.0 {
        return Err(TerrainCookError::InvalidParam("brush radius must be in (0, 2000]".into()));
    }
    if !opacity.is_finite() || opacity <= 0.0 {
        return Err(TerrainCookError::InvalidParam("brush opacity must be > 0".into()));
    }
    if !falloff.is_finite() || !(0.0..=1.0).contains(&falloff) {
        return Err(TerrainCookError::InvalidParam("brush falloff must be in [0, 1]".into()));
    }
    Ok(())
}

fn brush_weight(dist: f32, radius: f32, opacity: f32, falloff: f32) -> f32 {
    let norm = (dist / radius).clamp(0.0, 1.0);
    let inner = (1.0 - falloff).clamp(0.0, 1.0);
    let atten = if norm <= inner {
        1.0
    } else {
        let t = ((norm - inner) / (1.0 - inner).max(1e-4)).clamp(0.0, 1.0);
        // Smoothstep falloff
        1.0 - (t * t * (3.0 - 2.0 * t))
    };
    (atten * opacity).clamp(0.0, 1.0)
}
