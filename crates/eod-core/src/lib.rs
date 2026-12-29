//! Single-owner scene graph, WF2 5-mode state, and `StudioCommand` bus.

pub mod commands;
pub mod query;
mod scene_ops;
pub mod state;

pub use commands::{StudioCommand, TrackEditMode};
pub use query::{
    default_projects_dir, execute_query, ActiveSceneSnapshot, CatalogSummary, ProjectCardSummary,
    StudioQuery, StudioQueryResponse,
};
pub use state::{CommandOutcome, StudioError, StudioState};
