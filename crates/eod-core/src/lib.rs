//! Single-owner scene graph, WF2 5-mode state, and `StudioCommand` bus.

mod clipboard_ops;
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
mod thumbnails;
mod track_objects;
mod undo;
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
pub use thumbnails::picture_query;
pub use track_objects::TrackObjectInfo;
pub use viewport_ops::align_mat4_up;
pub use viewport_state::{
    GizmoSpace, RulerSegment, RulerState, SelectionDisplayMode, SnappingSettings,
    ViewportProjection, ViewportTool, ViewportToolState,
};

impl StudioState {
    /// Retail archive name of the world the active track is built on. A blank track uses the
    /// game's own empty track.
    pub fn active_environment(&self) -> String {
        let track = self.project().and_then(|proj| {
            let active = proj.active_track_id.as_deref();
            proj.tracks
                .iter()
                .find(|t| Some(t.track_id.as_str()) == active)
                .or_else(|| proj.tracks.first())
        });
        match track.map(|t| &t.origin) {
            Some(eod_formats::TrackOrigin::Template { environment, .. }) => {
                environment.trim().to_ascii_uppercase()
            }
            _ => "EMPTYT_1".to_string(),
        }
    }
}
