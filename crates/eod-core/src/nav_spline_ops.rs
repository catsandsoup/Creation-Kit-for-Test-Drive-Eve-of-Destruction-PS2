//! Navigation (`WF2-NAV-01`) and Generic Spline / Object Placer (`WF2-SPLINE-01`) command handlers.

use crate::commands::TrackEditMode;
use crate::live_delta::LiveDeltaOp;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{
    compose_affine_mat4, EntityKind, EntityLayer, GenericSpline, NavObstacle, NavRoute,
    NavSplinePoint, RoadConformationMode, SceneEntity,
};

impl StudioState {
    pub(crate) fn exec_set_nav_main_route(
        &mut self,
        closed: bool,
        points: Vec<NavSplinePoint>,
    ) -> Result<CommandOutcome, StudioError> {
        if points.len() < 2
            || points.iter().any(|p| {
                !p.pos.iter().all(|c| c.is_finite())
                    || !p.race_half_width_m.is_finite()
                    || p.race_half_width_m <= 0.0
                    || !p.outer_half_width_m.is_finite()
                    || p.outer_half_width_m < p.race_half_width_m
            })
        {
            return Err(StudioError::InvalidViewportParam(
                "invalid navigation main route points or widths".into(),
            ));
        }
        self.push_undo_snapshot()?;
        let n = points.len();
        self.navigation.main_route.closed = closed;
        self.navigation.main_route.points = points;
        self.mark_mode_dirty(TrackEditMode::Navigation);
        Ok(self.outcome(format!("Updated main navigation route ({n} points)")))
    }

    pub(crate) fn exec_add_nav_alt_route(
        &mut self,
        name: String,
        points: Vec<NavSplinePoint>,
    ) -> Result<CommandOutcome, StudioError> {
        if points.len() < 2 || points.iter().any(|p| !p.pos.iter().all(|c| c.is_finite())) {
            return Err(StudioError::InvalidViewportParam(
                "alt route requires at least 2 finite points".into(),
            ));
        }
        self.push_undo_snapshot()?;
        let idx = self.navigation.alt_routes.len() + 1;
        self.navigation.alt_routes.push(NavRoute {
            id: format!("alt_{idx}"),
            name: if name.trim().is_empty() {
                format!("Alt {idx}")
            } else {
                name
            },
            closed: false,
            points,
        });
        self.mark_mode_dirty(TrackEditMode::Navigation);
        Ok(self.outcome(format!("Added alternative route Alt {idx}")))
    }

    pub(crate) fn exec_add_nav_checkpoints_evenly(
        &mut self,
        count: usize,
    ) -> Result<CommandOutcome, StudioError> {
        let total = self.navigation.main_route.points.len();
        if total < 2 || count == 0 || count > 256 {
            return Err(StudioError::InvalidViewportParam(
                "cannot place checkpoints evenly (need >=2 road points and 1..=256 count)".into(),
            ));
        }
        self.push_undo_snapshot()?;
        self.navigation.checkpoints = (0..count).map(|i| (i * total) / count).collect();
        self.mark_mode_dirty(TrackEditMode::Navigation);
        Ok(self.outcome(format!("Placed {count} checkpoints evenly along road")))
    }

    pub(crate) fn exec_set_nav_start_and_pit(
        &mut self,
        start_sector_index: Option<usize>,
        pit_point: Option<[f32; 3]>,
    ) -> Result<CommandOutcome, StudioError> {
        if let Some(p) = pit_point {
            if !p.iter().all(|c| c.is_finite()) {
                return Err(StudioError::InvalidViewportParam("pit_point must be finite".into()));
            }
        }
        self.push_undo_snapshot()?;
        if let Some(s) = start_sector_index {
            self.navigation.start_sector_index = s;
        }
        if let Some(p) = pit_point {
            self.navigation.pit_point = Some(p);
        }
        self.mark_mode_dirty(TrackEditMode::Navigation);
        Ok(self.outcome("Updated navigation start line / pit point".into()))
    }

    pub(crate) fn exec_add_nav_obstacle(
        &mut self,
        pos: [f32; 3],
        radius_m: f32,
    ) -> Result<CommandOutcome, StudioError> {
        if !pos.iter().all(|c| c.is_finite()) || !radius_m.is_finite() || radius_m <= 0.0 {
            return Err(StudioError::InvalidViewportParam("invalid AI obstacle".into()));
        }
        self.push_undo_snapshot()?;
        let id = self.navigation.next_obstacle_id;
        self.navigation.next_obstacle_id += 1;
        self.navigation.obstacles.push(NavObstacle { id, pos, radius_m });
        self.mark_mode_dirty(TrackEditMode::Navigation);
        Ok(self.outcome(format!("Added AI obstacle #{id} (r={radius_m:.1}m)")))
    }

    pub(crate) fn exec_add_generic_spline(
        &mut self,
        name: String,
        closed: bool,
        width_m: f32,
        conformation: RoadConformationMode,
        points: Vec<[f32; 3]>,
    ) -> Result<CommandOutcome, StudioError> {
        if points.len() < 2
            || points.iter().any(|p| !p.iter().all(|c| c.is_finite()))
            || !width_m.is_finite()
            || width_m <= 0.0
        {
            return Err(StudioError::InvalidViewportParam("invalid generic spline".into()));
        }
        self.push_undo_snapshot()?;
        let id = self.splines.next_id;
        self.splines.next_id += 1;
        self.splines.splines.push(GenericSpline {
            id,
            name: name.clone(),
            closed,
            width_m,
            conformation,
            points,
        });
        self.mark_mode_dirty(TrackEditMode::SceneEdit);
        Ok(self.outcome(format!("Added spline `{name}` (#{id}, {conformation:?})")))
    }

    pub(crate) fn exec_place_objects_along_spline(
        &mut self,
        spline_id: u64,
        asset_key: String,
        spacing_m: f32,
        lateral_offset_m: f32,
        layer: EntityLayer,
    ) -> Result<CommandOutcome, StudioError> {
        if !spacing_m.is_finite() || spacing_m <= 0.1 || !lateral_offset_m.is_finite() {
            return Err(StudioError::InvalidViewportParam("invalid spline placer spacing".into()));
        }
        let spline = self
            .splines
            .splines
            .iter()
            .find(|s| s.id == spline_id)
            .cloned()
            .ok_or(StudioError::EntityNotFound(spline_id))?;

        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let pts = &spline.points;
        let segs = if spline.closed { pts.len() } else { pts.len() - 1 };
        let mut placed = Vec::new();
        let mut carry = 0.0f32;
        for i in 0..segs {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
            let len = (dx * dx + dy * dy + dz * dz).sqrt();
            if len < 1e-4 {
                continue;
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
                let id = scene.next_entity_id;
                scene.next_entity_id += 1;
                let entity = SceneEntity {
                    id,
                    name: format!("SplineProp_{id}"),
                    kind: EntityKind::AssetProp,
                    layer,
                    asset_key: Some(asset_key.clone()),
                    transform: compose_affine_mat4(pos, [0.0, yaw_deg, 0.0], [1.0; 3], [0.0; 3]),
                    visible: true,
                    frozen: false,
                    retail_object: None,
                };
                scene.entities.push(entity.clone());
                placed.push(entity);
                d += spacing_m;
            }
            carry = d - len;
        }
        if layer == EntityLayer::Permanent {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        let count = placed.len();
        self.record_delta(LiveDeltaOp::EntityBatchSpawn { entities: placed });
        Ok(self.outcome(format!("Placed {count} objects along spline #{spline_id}")))
    }
}
