//! Single-owner scene graph, WF2 5-mode state, and `StudioCommand` bus.

mod clipboard_ops;
pub mod commands;
mod decal_ops;
mod foliage_ops;
mod groups;
mod handles;
mod import_publish_ops;
pub mod live_delta;
mod nav_spline_ops;
mod path_info;
mod path_ops;
mod project_ops;
pub mod query;
mod road_ops;
mod scene_ops;
mod stand;
pub mod state;
pub mod terrain_delta;
pub mod terrain_ops;
mod thumbnails;
mod track_objects;
mod undo;
mod viewport_ops;
pub mod viewport_state;

pub mod tools;
pub use commands::{StudioCommand, TrackEditMode};
pub use foliage_ops::{foliage_spots, FoliageSpot};
pub use groups::{GroupItem, Ribbon};
pub use handles::{handle_axes, handle_size, handles, pull_handle, Handle};
pub use live_delta::{BatchSpawnItem, LiveDeltaOp, MAX_BATCH_SPAWN_COUNT};
pub use path_info::{NavInfo, PathInfo};
pub use path_ops::{NewPath, PathEdit, PathRef};
pub use query::{
    default_projects_dir, execute_query, ActiveSceneSnapshot, CatalogSummary, ProjectCardSummary,
    StudioQuery, StudioQueryResponse,
};
pub use road_ops::{road_corners, spline_spots, RoadCorner};
pub use stand::{base_of, stand};
pub use state::{CommandOutcome, StudioError, StudioState};
pub use terrain_delta::{CellRect, TerrainPatch};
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
pub use tools::{command_from_tool, command_tools, ToolInfo};
