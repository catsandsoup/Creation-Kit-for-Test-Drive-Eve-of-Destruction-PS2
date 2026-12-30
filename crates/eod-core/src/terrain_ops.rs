//! Terrain Paint (`Circle`/`Bitmap`/`Smooth`/`Fill`), Sculpt (`Raise`/`Lower`/`Smooth`/`Flatten`/`Ramp`)
//! and 1-Bit Tunnel Hole command handlers (`WF2-TERRAIN-01`).

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use crate::terrain_delta::CellRect;
use eod_formats::{TerrainDeltaFile, TerrainLayerDef, SURFACE_AUTO};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CoreTerrainBrush {
    Circle,
    Bitmap,
    Smooth,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// Runs one edit on the ground inside `area` and queues what it changed for the game.
    pub(crate) fn edit_terrain(&mut self, area: Option<CellRect>, edit: impl FnOnce(&mut TerrainDeltaFile)) -> Result<(), StudioError> {
        self.push_undo_snapshot()?;
        let ground = self.terrain.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let was = Arc::clone(ground);
        edit(Arc::make_mut(ground));
        self.mark_mode_dirty(TrackEditMode::TerrainPaint);
        self.record_terrain_change(&was, area);
        Ok(())
    }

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
        let area = self.terrain().and_then(|t| CellRect::around(t, x, z, radius_m)).ok_or_else(outside)?;
        let mut modified = 0usize;
        self.edit_terrain(Some(area), |t| {
            let n = t.grid_n as i32;
            let snap = (brush == CoreTerrainBrush::Smooth).then(|| t.clone());
            let sr = smooth_size.clamp(1, 8) as i32;
            for cz in area.z0 as i32..area.z1 as i32 {
                for cx in area.x0 as i32..area.x1 as i32 {
                    let wx = -t.extent_m + (cx as f32 + 0.5) * t.cell_m();
                    let wz = -t.extent_m + (cz as f32 + 0.5) * t.cell_m();
                    let d = (wx - x).hypot(wz - z);
                    if d > radius_m {
                        continue;
                    }
                    let w = falloff_weight(d, radius_m, opacity, falloff);
                    let idx = (cz * n + cx) as usize;
                    let changed = match (brush, &snap) {
                        (CoreTerrainBrush::Smooth, Some(src)) => smooth_cell(t, src, idx, (cx, cz), sr),
                        (CoreTerrainBrush::Bitmap, _) => {
                            let noise = ((cx as u32).wrapping_mul(73856093) ^ (cz as u32).wrapping_mul(19349663)) & 0xFF;
                            noise as f32 / 255.0 <= w && cover_cell(t, idx, code, 1.0)
                        }
                        _ => cover_cell(t, idx, code, w),
                    };
                    modified += usize::from(changed);
                }
            }
        })?;
        Ok(self.outcome(format!("Painted {modified} m² of ground")))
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
        self.edit_terrain(None, |t| {
            t.surface_override.fill(code);
            t.paint_strength.fill(255);
        })?;
        Ok(self.outcome(format!("Filled the ground with {name}")))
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
        ground: Vec<Option<f32>>,
    ) -> Result<CommandOutcome, StudioError> {
        validate_terrain_brush(x, z, radius_m, strength, falloff)?;
        if target_y.is_some_and(|v| !v.is_finite())
            || ramp_end.is_some_and(|r| !r.iter().all(|c| c.is_finite()))
        {
            return Err(StudioError::InvalidViewportParam(
                "target_y and ramp_end must be finite".into(),
            ));
        }
        let area = self.terrain().and_then(|t| CellRect::brush(t, x, z, radius_m, ramp_end)).ok_or_else(outside)?;
        let (wide, high) = ((area.x1 - area.x0 + 1) as usize, (area.z1 - area.z0 + 1) as usize);
        if !ground.is_empty() && ground.len() != wide * high {
            return Err(StudioError::InvalidViewportParam("the ground heights do not match the brush".into()));
        }
        self.edit_terrain(Some(area), |t| {
            let spots: Vec<usize> = area.corners(t.grid_n).collect();
            // Where nothing is known about the track's own ground, only earlier edits count.
            let now: Vec<f32> = spots
                .iter()
                .enumerate()
                .map(|(i, &c)| ground.get(i).copied().flatten().unwrap_or(t.height_delta[c]))
                .collect();
            let at = |v: f32, first: u32, count: usize| {
                (((v + t.extent_m) / t.cell_m()).round() as i64 - i64::from(first)).clamp(0, count as i64 - 1) as usize
            };
            let middle = now[at(z, area.z0, high) * wide + at(x, area.x0, wide)];
            let level = target_y.unwrap_or(middle);
            for (i, &c) in spots.iter().enumerate() {
                let (col, row) = (i % wide, i / wide);
                let wx = -t.extent_m + (area.x0 as usize + col) as f32 * t.cell_m();
                let wz = -t.extent_m + (area.z0 as usize + row) as f32 * t.cell_m();
                let end = ramp_end.filter(|_| tool == CoreTerrainSculpt::Ramp).unwrap_or([x, level, z]);
                let (rx, rz) = (end[0] - x, end[2] - z);
                let along = (((wx - x) * rx + (wz - z) * rz) / (rx * rx + rz * rz).max(1e-4)).clamp(0.0, 1.0);
                let d = (wx - x - rx * along).hypot(wz - z - rz * along);
                if d > radius_m {
                    continue;
                }
                let w = falloff_weight(d, radius_m, 1.0, falloff);
                let pull = w * strength.min(1.0);
                t.height_delta[c] += match tool {
                    CoreTerrainSculpt::Raise => strength * w,
                    CoreTerrainSculpt::Lower => -strength * w,
                    CoreTerrainSculpt::Flatten => (level - now[i]) * pull,
                    CoreTerrainSculpt::Smooth => {
                        let near = (row.saturating_sub(2)..=(row + 2).min(high - 1))
                            .flat_map(|r| (col.saturating_sub(2)..=(col + 2).min(wide - 1)).map(move |c| r * wide + c));
                        let (sum, count) = near.fold((0.0, 0.0), |(s, k), j| (s + now[j], k + 1.0));
                        (sum / count - now[i]) * pull
                    }
                    CoreTerrainSculpt::Ramp => (level + (end[1] - level) * along - now[i]) * w,
                };
            }
        })?;
        Ok(self.outcome(match tool {
            CoreTerrainSculpt::Raise => "Raised the ground",
            CoreTerrainSculpt::Lower => "Lowered the ground",
            CoreTerrainSculpt::Smooth => "Smoothed the ground",
            CoreTerrainSculpt::Flatten => "Flattened the ground",
            CoreTerrainSculpt::Ramp => "Built a ramp",
        }.to_string()))
    }

    pub(crate) fn exec_set_terrain_hole(
        &mut self,
        x: f32,
        z: f32,
        radius_m: f32,
        punch_hole: bool,
    ) -> Result<CommandOutcome, StudioError> {
        validate_terrain_brush(x, z, radius_m, 1.0, 0.0)?;
        let area = self.terrain().and_then(|t| CellRect::around(t, x, z, radius_m)).ok_or_else(outside)?;
        self.edit_terrain(Some(area), |t| {
            for cz in area.z0..area.z1 {
                for cx in area.x0..area.x1 {
                    let wx = -t.extent_m + (cx as f32 + 0.5) * t.cell_m();
                    let wz = -t.extent_m + (cz as f32 + 0.5) * t.cell_m();
                    if (wx - x).hypot(wz - z) <= radius_m {
                        t.set_hole(cx, cz, punch_hole);
                    }
                }
            }
        })?;
        Ok(self.outcome(if punch_hole { "Cut a hole in the ground" } else { "Closed the hole" }.to_string()))
    }
}

fn outside() -> StudioError {
    StudioError::InvalidViewportParam("the brush is outside the map".into())
}

/// Covers one cell with a surface, or takes paint off it with `SURFACE_AUTO`. True when it changed.
fn cover_cell(t: &mut TerrainDeltaFile, idx: usize, code: u8, weight: f32) -> bool {
    const FAINT: u8 = 8;
    let before = (t.surface_override[idx], t.paint_strength[idx]);
    let want = (weight * 255.0).round().clamp(0.0, 255.0) as u8;
    let after = match before {
        (SURFACE_AUTO, _) if code == SURFACE_AUTO || want < FAINT => before,
        (SURFACE_AUTO, _) => (code, want),
        (has, s) if code == SURFACE_AUTO => {
            let left = s.min(255 - want);
            if left < FAINT { (SURFACE_AUTO, 255) } else { (has, left) }
        }
        (has, s) if has == code => (code, s.max(want)),
        (_, s) if want >= 128 => (code, s.max(want)),
        _ => before,
    };
    (t.surface_override[idx], t.paint_strength[idx]) = after;
    after != before
}

/// Gives a cell the surface most of its neighbours have, and their average strength.
fn smooth_cell(t: &mut TerrainDeltaFile, src: &TerrainDeltaFile, idx: usize, (cx, cz): (i32, i32), reach: i32) -> bool {
    let n = src.grid_n as i32;
    let mut counts = [0u32; 256];
    let (mut strength, mut cells) = (0u32, 0u32);
    for nz in (cz - reach).max(0)..=(cz + reach).min(n - 1) {
        for nx in (cx - reach).max(0)..=(cx + reach).min(n - 1) {
            let c = (nz * n + nx) as usize;
            counts[src.surface_override[c] as usize] += 1;
            strength += if src.surface_override[c] == SURFACE_AUTO { 0 } else { u32::from(src.paint_strength[c]) };
            cells += 1;
        }
    }
    let painted = (0..=254u8).max_by_key(|&s| counts[s as usize]).filter(|&s| counts[s as usize] > 0);
    let average = (strength / cells.max(1)) as u8;
    let after = match painted {
        Some(s) if average >= 8 => (s, average),
        _ => (SURFACE_AUTO, 255),
    };
    let before = std::mem::replace(&mut t.surface_override[idx], after.0);
    let was = std::mem::replace(&mut t.paint_strength[idx], after.1);
    (before, was) != after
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
