//! Terrain Decals (`WF2-DECALS-01`) and Foliage Paint (`WF2-FOLIAGE-01`) command handlers.

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{FoliageInstance, TerrainDecal};

impl StudioState {
    pub(crate) fn exec_add_terrain_decal(
        &mut self,
        name: String,
        group: Option<String>,
        material_key: Option<String>,
        position: [f32; 3],
        width_m: f32,
        bend_points: Vec<[f32; 3]>,
    ) -> Result<CommandOutcome, StudioError> {
        if !position.iter().all(|c| c.is_finite()) || !width_m.is_finite() || width_m <= 0.0 {
            return Err(StudioError::InvalidViewportParam("invalid decal position or width".into()));
        }
        let pts = if bend_points.len() >= 2 {
            if bend_points.iter().any(|p| !p.iter().all(|c| c.is_finite())) {
                return Err(StudioError::InvalidViewportParam("non-finite decal bend point".into()));
            }
            bend_points
        } else {
            vec![position, [position[0] + 6.0, position[1], position[2]]]
        };
        self.push_undo_snapshot()?;
        let id = self.decals.next_id;
        self.decals.next_id += 1;
        let priority = self.decals.decals.len() as i32;
        self.decals.decals.push(TerrainDecal {
            id,
            name: name.clone(),
            group,
            priority,
            material_key,
            position,
            yaw_deg: 0.0,
            width_m,
            bend_points: pts,
            visible: true,
        });
        self.mark_mode_dirty(TrackEditMode::TerrainDecals);
        Ok(self.outcome(format!("Added terrain decal `{name}` (#{id})")))
    }

    pub(crate) fn exec_update_terrain_decal(
        &mut self,
        decal_id: u64,
        priority: Option<i32>,
        material_key: Option<String>,
        width_m: Option<f32>,
        visible: Option<bool>,
    ) -> Result<CommandOutcome, StudioError> {
        if let Some(w) = width_m {
            if !w.is_finite() || w <= 0.0 {
                return Err(StudioError::InvalidViewportParam("decal width must be > 0".into()));
            }
        }
        if !self.decals.decals.iter().any(|d| d.id == decal_id) {
            return Err(StudioError::EntityNotFound(decal_id));
        }
        self.push_undo_snapshot()?;
        if let Some(d) = self.decals.decals.iter_mut().find(|d| d.id == decal_id) {
            if let Some(p) = priority {
                d.priority = p;
            }
            if let Some(m) = material_key {
                d.material_key = Some(m);
            }
            if let Some(w) = width_m {
                d.width_m = w;
            }
            if let Some(v) = visible {
                d.visible = v;
            }
        }
        self.mark_mode_dirty(TrackEditMode::TerrainDecals);
        Ok(self.outcome(format!("Updated terrain decal #{decal_id}")))
    }

    pub(crate) fn exec_delete_terrain_decal(
        &mut self,
        decal_id: u64,
    ) -> Result<CommandOutcome, StudioError> {
        if !self.decals.decals.iter().any(|d| d.id == decal_id) {
            return Err(StudioError::EntityNotFound(decal_id));
        }
        self.push_undo_snapshot()?;
        self.decals.decals.retain(|d| d.id != decal_id);
        self.mark_mode_dirty(TrackEditMode::TerrainDecals);
        Ok(self.outcome(format!("Deleted terrain decal #{decal_id}")))
    }

    pub(crate) fn exec_add_decal_group(&mut self, name: String) -> Result<CommandOutcome, StudioError> {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err(StudioError::InvalidViewportParam("decal group name cannot be empty".into()));
        }
        self.push_undo_snapshot()?;
        if !self.decals.groups.contains(&trimmed) {
            self.decals.groups.push(trimmed.clone());
        }
        self.mark_mode_dirty(TrackEditMode::TerrainDecals);
        Ok(self.outcome(format!("Added decal group `{trimmed}`")))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exec_paint_foliage_stroke(
        &mut self,
        asset_key: String,
        x: f32,
        z: f32,
        radius_m: f32,
        density: f32,
        seed: u64,
        max_slope_deg: f32,
        min_scale: f32,
        max_scale: f32,
    ) -> Result<CommandOutcome, StudioError> {
        if asset_key.trim().is_empty()
            || !x.is_finite()
            || !z.is_finite()
            || !radius_m.is_finite()
            || radius_m <= 0.0
            || !density.is_finite()
            || density <= 0.0
            || !max_slope_deg.is_finite()
            || !(0.0..=90.0).contains(&max_slope_deg)
            || !min_scale.is_finite()
            || !max_scale.is_finite()
            || min_scale <= 0.0
            || max_scale < min_scale
        {
            return Err(StudioError::InvalidViewportParam("invalid foliage scatter parameter".into()));
        }
        self.push_undo_snapshot()?;
        let area = std::f32::consts::PI * radius_m * radius_m;
        let count = ((area * density * 0.02).round() as usize).clamp(1, 2000);
        let mut rng = seed.max(1);
        let mut added = 0usize;
        for _ in 0..count {
            let u1 = next_u(&mut rng);
            let u2 = next_u(&mut rng);
            let u3 = next_u(&mut rng);
            let u4 = next_u(&mut rng);
            let r = radius_m * u1.sqrt();
            let th = u2 * std::f32::consts::TAU;
            self.foliage.instances.push(FoliageInstance {
                asset_key: asset_key.clone(),
                pos: [x + r * th.cos(), 0.0, z + r * th.sin()],
                yaw_deg: u3 * 360.0,
                scale: min_scale + (max_scale - min_scale) * u4,
            });
            added += 1;
        }
        self.mark_mode_dirty(TrackEditMode::FoliagePaint);
        Ok(self.outcome(format!("Scattered {added} foliage instances")))
    }

    pub(crate) fn exec_erase_foliage_stroke(
        &mut self,
        x: f32,
        z: f32,
        radius_m: f32,
    ) -> Result<CommandOutcome, StudioError> {
        if !x.is_finite() || !z.is_finite() || !radius_m.is_finite() || radius_m <= 0.0 {
            return Err(StudioError::InvalidViewportParam("invalid erase brush".into()));
        }
        self.push_undo_snapshot()?;
        let before = self.foliage.instances.len();
        let r2 = radius_m * radius_m;
        self.foliage.instances.retain(|i| {
            let dx = i.pos[0] - x;
            let dz = i.pos[2] - z;
            dx * dx + dz * dz > r2
        });
        let removed = before - self.foliage.instances.len();
        self.mark_mode_dirty(TrackEditMode::FoliagePaint);
        Ok(self.outcome(format!("Erased {removed} foliage instances")))
    }

    pub(crate) fn exec_clear_foliage(&mut self) -> Result<CommandOutcome, StudioError> {
        self.push_undo_snapshot()?;
        let n = self.foliage.instances.len();
        self.foliage.instances.clear();
        self.mark_mode_dirty(TrackEditMode::FoliagePaint);
        Ok(self.outcome(format!("Cleared {n} foliage instances")))
    }
}

fn next_u(state: &mut u64) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    ((x >> 40) as f32) / ((1u64 << 24) as f32)
}
