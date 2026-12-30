//! Terrain Decals (`WF2-DECALS-01`) command handlers.

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::TerrainDecal;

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
        let was = self.loose_parts();
        let id = self.decals.next_id;
        self.decals.next_id += 1;
        let priority = self.decals.decals.iter().map(|d| d.priority + 1).max().unwrap_or(0);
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
        self.record_group_change(&was);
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
        let was = self.loose_parts();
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
        self.record_group_change(&was);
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
        let was = self.loose_parts();
        self.decals.decals.retain(|d| d.id != decal_id);
        self.record_group_change(&was);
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
}
