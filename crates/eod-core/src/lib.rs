//! Single-owner scene graph, WF2 5-mode state, and `StudioCommand` bus.

pub mod commands;
mod decal_foliage_ops;
mod import_publish_ops;
pub mod live_delta;
mod nav_spline_ops;
mod project_ops;
pub mod query;
mod scene_ops;
pub mod state;
pub mod terrain_ops;
mod viewport_ops;
pub mod viewport_state;

pub use commands::{StudioCommand, TrackEditMode};
pub use live_delta::{BatchSpawnItem, LiveDeltaOp, MAX_BATCH_SPAWN_COUNT};
pub use query::{
    default_projects_dir, execute_query, ActiveSceneSnapshot, CatalogSummary, ProjectCardSummary,
    StudioQuery, StudioQueryResponse,
};
pub use state::{CommandOutcome, StudioError, StudioState};
pub use terrain_ops::{CoreTerrainBrush, CoreTerrainSculpt, TerrainSummary};
pub use viewport_state::{
    GizmoSpace, RulerSegment, RulerState, SelectionDisplayMode, SnappingSettings,
    ViewportProjection, ViewportTool, ViewportToolState,
};

/// Lightweight view of a track's origin for `eod-ffi` (avoids direct `eod-formats` dep).
pub enum TrackOriginRef {
    Blank,
    Template(String),
}

impl StudioState {
    pub fn active_template_environment(&self) -> Option<String> {
        let proj = self.project()?;
        let active_id = proj.active_track_id.as_deref();
        let trk = proj
            .tracks
            .iter()
            .find(|t| active_id.is_some_and(|id| t.track_id == id))
            .or_else(|| proj.tracks.first())?;
        match &trk.origin {
            eod_formats::TrackOrigin::Template { environment, .. } => Some(environment.clone()),
            eod_formats::TrackOrigin::Blank { .. } => None,
        }
    }
}
