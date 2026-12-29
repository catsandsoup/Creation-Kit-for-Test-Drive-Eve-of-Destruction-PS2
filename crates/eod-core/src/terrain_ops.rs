//! Terrain Paint (`Circle`/`Bitmap`/`Smooth`/`Fill`), Sculpt (`Raise`/`Lower`/`Smooth`/`Flatten`/`Ramp`)
//! and 1-Bit Tunnel Hole command handlers (`WF2-TERRAIN-01`).

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{TerrainDeltaFile, TerrainLayerDef};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreTerrainBrush {
    Circle,
    Bitmap,
    Smooth,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreTerrainSculpt {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Ramp,
}

/// Lightweight terrain status summary returned in `ActiveSceneSnapshot`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainSummary {
    pub grid_n: u32,
    pub extent_m: f32,
    pub min_height: f32,
    pub max_height: f32,
    pub painted_cells: usize,
    pub hole_count: usize,
    pub layers: Vec<TerrainLayerDef>,
}

impl TerrainSummary {
    pub fn from_delta(t: &TerrainDeltaFile) -> Self {
        let mut min_h = f32::INFINITY;
        let mut max_h = f32::NEG_INFINITY;
        for &h in &t.height_delta {
            if h < min_h {
                min_h = h;
            }
            if h > max_h {
                max_h = h;
            }
        }
        if !min_h.is_finite() {
            min_h = 0.0;
            max_h = 0.0;
        }
        Self {
            grid_n: t.grid_n,
            extent_m: t.extent_m,
            min_height: min_h,
            max_height: max_h,
            painted_cells: t.painted_cell_count(),
            hole_count: t.hole_count(),
            layers: t.layers.clone(),
        }
    }
}

impl StudioState {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exec_paint_terrain(
        &mut self,
        brush: CoreTerrainBrush,
        layer_index: usize,
        x: f32,
        z: f32,
        radius_m: f32,
        opacity: f32,
        falloff: f32,
        smooth_size: u32,
    ) -> Result<CommandOutcome, StudioError> {
        if brush == CoreTerrainBrush::Fill {
            return self.exec_fill_terrain_layer(layer_index);
        }
        validate_terrain_brush(x, z, radius_m, opacity, falloff)?;
        let code = {
            let t = self.terrain.as_ref().ok_or(StudioError::NoProjectOpen)?;
            t.layers
                .get(layer_index)
                .ok_or_else(|| {
                    StudioError::InvalidViewportParam(format!(
                        "terrain layer index {layer_index} out of bounds"
                    ))
                })?
                .surface
                .to_code()
        };
        self.push_undo_snapshot()?;
        let t = self.terrain.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let n = t.grid_n as i32;
        let ext = t.extent_m;
        let cell = (2.0 * ext) / (n as f32);
        let r_cells = (radius_m / cell).ceil() as i32 + 1;
        let cx0 = (((x + ext) / cell).floor() as i32).clamp(0, n - 1);
        let cz0 = (((z + ext) / cell).floor() as i32).clamp(0, n - 1);
        let snap = (brush == CoreTerrainBrush::Smooth).then(|| t.surface_override.clone());
        let sr = smooth_size.clamp(1, 8) as i32;
        let mut modified = 0usize;

        for cz in (cz0 - r_cells).max(0)..=(cz0 + r_cells).min(n - 1) {
            for cx in (cx0 - r_cells).max(0)..=(cx0 + r_cells).min(n - 1) {
                let wx = -ext + (cx as f32 + 0.5) * cell;
                let wz = -ext + (cz as f32 + 0.5) * cell;
                let d = ((wx - x).powi(2) + (wz - z).powi(2)).sqrt();
                if d > radius_m {
                    continue;
                }
                let w = falloff_weight(d, radius_m, opacity, falloff);
                let idx = (cz * n + cx) as usize;
                match brush {
                    CoreTerrainBrush::Circle if w >= 0.25 => {
                        t.surface_override[idx] = code;
                        modified += 1;
                    }
                    CoreTerrainBrush::Bitmap => {
                        let hash = ((cx as u32).wrapping_mul(73856093)
                            ^ (cz as u32).wrapping_mul(19349663))
                            & 0xFF;
                        if (hash as f32 / 255.0) <= w {
                            t.surface_override[idx] = code;
                            modified += 1;
                        }
                    }
                    CoreTerrainBrush::Smooth => {
                        if let Some(ref src) = snap {
                            let mut counts = [0u16; 256];
                            for nz in (cz - sr).max(0)..=(cz + sr).min(n - 1) {
                                for nx in (cx - sr).max(0)..=(cx + sr).min(n - 1) {
                                    let c = src[(nz * n + nx) as usize] as usize;
                                    counts[c] = counts[c].saturating_add(1);
                                }
                            }
                            if let Some((best, _)) = counts.iter().enumerate().max_by_key(|&(_, &c)| c) {
                                t.surface_override[idx] = best as u8;
                                modified += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        self.mark_mode_dirty(TrackEditMode::TerrainPaint);
        Ok(self.outcome(format!("Painted {modified} terrain cells ({brush:?})")))
    }

    pub(crate) fn exec_fill_terrain_layer(
        &mut self,
        layer_index: usize,
    ) -> Result<CommandOutcome, StudioError> {
        let (code, name) = {
            let t = self.terrain.as_ref().ok_or(StudioError::NoProjectOpen)?;
            let l = t.layers.get(layer_index).ok_or_else(|| {
                StudioError::InvalidViewportParam(format!(
                    "terrain layer index {layer_index} out of bounds"
                ))
            })?;
            (l.surface.to_code(), l.name.clone())
        };
        self.push_undo_snapshot()?;
        let t = self.terrain.as_mut().ok_or(StudioError::NoProjectOpen)?;
        t.surface_override.fill(code);
        self.mark_mode_dirty(TrackEditMode::TerrainPaint);
        Ok(self.outcome(format!("Filled terrain with layer `{name}`")))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exec_sculpt_terrain(
        &mut self,
        tool: CoreTerrainSculpt,
        x: f32,
        z: f32,
        radius_m: f32,
        strength: f32,
        falloff: f32,
        target_y: Option<f32>,
        ramp_end: Option<[f32; 3]>,
    ) -> Result<CommandOutcome, StudioError> {
        validate_terrain_brush(x, z, radius_m, strength, falloff)?;
        if target_y.is_some_and(|v| !v.is_finite())
            || ramp_end.is_some_and(|r| !r.iter().all(|c| c.is_finite()))
        {
            return Err(StudioError::InvalidViewportParam(
                "target_y and ramp_end must be finite".into(),
            ));
        }
        self.push_undo_snapshot()?;
        let t = self.terrain.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let n = t.grid_n as i32;
        let stride = n + 1;
        let ext = t.extent_m;
        let step = (2.0 * ext) / (n as f32);
        let r_verts = (radius_m / step).ceil() as i32 + 1;
        let vx0 = (((x + ext) / step).round() as i32).clamp(0, n);
        let vz0 = (((z + ext) / step).round() as i32).clamp(0, n);
        let snap = (tool == CoreTerrainSculpt::Smooth).then(|| t.height_delta.clone());
        let flat_target = target_y.unwrap_or(t.height_delta[(vz0 * stride + vx0) as usize]);
        let mut modified = 0usize;

        for vz in (vz0 - r_verts).max(0)..=(vz0 + r_verts).min(n) {
            for vx in (vx0 - r_verts).max(0)..=(vx0 + r_verts).min(n) {
                let wx = -ext + (vx as f32) * step;
                let wz = -ext + (vz as f32) * step;
                let d = ((wx - x).powi(2) + (wz - z).powi(2)).sqrt();
                if d > radius_m {
                    continue;
                }
                let w = falloff_weight(d, radius_m, 1.0, falloff);
                let idx = (vz * stride + vx) as usize;
                match tool {
                    CoreTerrainSculpt::Raise => t.height_delta[idx] += strength * w,
                    CoreTerrainSculpt::Lower => t.height_delta[idx] -= strength * w,
                    CoreTerrainSculpt::Flatten => {
                        let cur = t.height_delta[idx];
                        t.height_delta[idx] = cur + (flat_target - cur) * (w * strength.min(1.0));
                    }
                    CoreTerrainSculpt::Smooth => {
                        if let Some(ref src) = snap {
                            let (mut sum, mut cnt) = (0.0f32, 0.0f32);
                            for nz in (vz - 1).max(0)..=(vz + 1).min(n) {
                                for nx in (vx - 1).max(0)..=(vx + 1).min(n) {
                                    sum += src[(nz * stride + nx) as usize];
                                    cnt += 1.0;
                                }
                            }
                            let cur = src[idx];
                            t.height_delta[idx] =
                                cur + (sum / cnt.max(1.0) - cur) * (w * strength.min(1.0));
                        }
                    }
                    CoreTerrainSculpt::Ramp => {
                        let end = ramp_end.unwrap_or([x + radius_m, flat_target + strength, z]);
                        let (rx, rz) = (end[0] - x, end[2] - z);
                        let rlen2 = (rx * rx + rz * rz).max(1e-4);
                        let frac = (((wx - x) * rx + (wz - z) * rz) / rlen2).clamp(0.0, 1.0);
                        let desired = flat_target + (end[1] - flat_target) * frac;
                        let cur = t.height_delta[idx];
                        t.height_delta[idx] = cur + (desired - cur) * w;
                    }
                }
                modified += 1;
            }
        }
        self.mark_mode_dirty(TrackEditMode::TerrainPaint);
        Ok(self.outcome(format!("Sculpted {modified} vertices ({tool:?})")))
    }

    pub(crate) fn exec_set_terrain_hole(
        &mut self,
        x: f32,
        z: f32,
        radius_m: f32,
        punch_hole: bool,
    ) -> Result<CommandOutcome, StudioError> {
        validate_terrain_brush(x, z, radius_m, 1.0, 0.0)?;
        self.push_undo_snapshot()?;
        let t = self.terrain.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let n = t.grid_n as i32;
        let ext = t.extent_m;
        let cell = (2.0 * ext) / (n as f32);
        let r_cells = (radius_m / cell).ceil() as i32 + 1;
        let cx0 = (((x + ext) / cell).floor() as i32).clamp(0, n - 1);
        let cz0 = (((z + ext) / cell).floor() as i32).clamp(0, n - 1);
        let mut modified = 0usize;
        for cz in (cz0 - r_cells).max(0)..=(cz0 + r_cells).min(n - 1) {
            for cx in (cx0 - r_cells).max(0)..=(cx0 + r_cells).min(n - 1) {
                let wx = -ext + (cx as f32 + 0.5) * cell;
                let wz = -ext + (cz as f32 + 0.5) * cell;
                if ((wx - x).powi(2) + (wz - z).powi(2)).sqrt() <= radius_m {
                    t.set_hole(cx as u32, cz as u32, punch_hole);
                    modified += 1;
                }
            }
        }
        self.mark_mode_dirty(TrackEditMode::TerrainPaint);
        Ok(self.outcome(format!(
            "{} {modified} tunnel hole cells",
            if punch_hole { "Punched" } else { "Restored" }
        )))
    }
}

fn validate_terrain_brush(
    x: f32,
    z: f32,
    radius_m: f32,
    strength: f32,
    falloff: f32,
) -> Result<(), StudioError> {
    if !x.is_finite() || !z.is_finite() {
        return Err(StudioError::InvalidViewportParam(
            "terrain brush position must be finite".into(),
        ));
    }
    if !radius_m.is_finite() || radius_m <= 0.0 || radius_m > 2000.0 {
        return Err(StudioError::InvalidViewportParam(
            "terrain brush radius must be in (0, 2000]".into(),
        ));
    }
    if !strength.is_finite() || strength <= 0.0 {
        return Err(StudioError::InvalidViewportParam(
            "terrain brush opacity/strength must be > 0".into(),
        ));
    }
    if !falloff.is_finite() || !(0.0..=1.0).contains(&falloff) {
        return Err(StudioError::InvalidViewportParam(
            "terrain brush falloff must be in [0, 1]".into(),
        ));
    }
    Ok(())
}

fn falloff_weight(dist: f32, radius: f32, opacity: f32, falloff: f32) -> f32 {
    let norm = (dist / radius).clamp(0.0, 1.0);
    let inner = (1.0 - falloff).clamp(0.0, 1.0);
    let atten = if norm <= inner {
        1.0
    } else {
        let t = ((norm - inner) / (1.0 - inner).max(1e-4)).clamp(0.0, 1.0);
        1.0 - (t * t * (3.0 - 2.0 * t))
    };
    (atten * opacity).clamp(0.0, 1.0)
}
