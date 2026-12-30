//! Navigation (`WF2-NAV-01`) and splines from outside the picture (`WF2-SPLINE-01`) command handlers.

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{GenericSpline, NavObstacle, NavRoute, NavSplinePoint, RoadConformationMode};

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
        road: bool,
    ) -> Result<CommandOutcome, StudioError> {
        if points.len() < 2
            || points.iter().any(|p| !p.iter().all(|c| c.is_finite()))
            || !width_m.is_finite()
            || width_m <= 0.0
        {
            return Err(StudioError::InvalidViewportParam("invalid generic spline".into()));
        }
        self.push_undo_snapshot()?;
        let was = self.loose_parts();
        let id = self.splines.next_id;
        self.splines.next_id += 1;
        self.splines.splines.push(GenericSpline {
            id,
            name: name.clone(),
            closed,
            width_m,
            conformation,
            points,
            road,
            material_key: None,
        });
        self.record_group_change(&was);
        self.mark_mode_dirty(TrackEditMode::SceneEdit);
        Ok(self.outcome(format!("Added spline `{name}` (#{id})")))
    }
}
