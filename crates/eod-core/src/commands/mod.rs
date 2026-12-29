//! `StudioCommand` definitions.
//!
//! Every enum variant added here MUST carry a `/// ledger: <ID>` doc-comment tag
//! referencing `reference/PARITY_LEDGER.toml` (enforced by `cargo xtask harness-check`).

use eod_formats::{
    AssetQuery, EntityKind, EntityLayer, GameMode, Mat4, TrackOrigin, WeatherPreset,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// WF2-parity 5 Track-Edit Modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackEditMode {
    SceneEdit,
    TerrainPaint,
    TerrainDecals,
    FoliagePaint,
    Navigation,
}

/// Typed, JSON-serializable mutations for `eod-core`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum StudioCommand {
    /// ledger: WF2-START-01
    CreateProject {
        parent_dir: PathBuf,
        project_name: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        author: String,
        #[serde(default = "default_version")]
        version: String,
        first_track_name: String,
        game_mode: GameMode,
        weather: WeatherPreset,
        origin: TrackOrigin,
    },
    /// ledger: WF2-START-01
    OpenProject { bundle_dir: PathBuf },
    /// ledger: WF2-START-01
    UpdateProjectSettings {
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        author: Option<String>,
        #[serde(default)]
        version: Option<String>,
        #[serde(default)]
        thumbnail_path: Option<Option<String>>,
    },
    /// ledger: WF2-START-01
    AddTrack {
        track_name: String,
        game_mode: GameMode,
        weather: WeatherPreset,
        origin: TrackOrigin,
    },
    /// ledger: WF2-START-01
    RemoveTrack { track_id: String },
    /// ledger: WF2-START-01
    SaveProject,
    /// ledger: WF2-START-01
    RemoveProjectToTrash {
        bundle_dir: PathBuf,
        #[serde(default)]
        trash_dir: Option<PathBuf>,
    },
    /// ledger: WF2-START-01
    Undo,
    /// ledger: WF2-START-01
    Redo,
    /// ledger: EOD-RETAIL-01
    IndexRetailAssets {
        #[serde(default)]
        disc_dir: Option<PathBuf>,
        #[serde(default)]
        cache_dir: Option<PathBuf>,
    },
    /// ledger: EOD-RETAIL-01
    QueryAssetCatalog { query: AssetQuery },
    /// ledger: WF2-EDIT-01
    SetTrackEditMode { mode: TrackEditMode },
    /// ledger: WF2-EDIT-01
    SpawnEntity {
        name: String,
        kind: EntityKind,
        layer: EntityLayer,
        #[serde(default)]
        asset_key: Option<String>,
        #[serde(default = "default_mat4")]
        transform: Mat4,
    },
    /// ledger: WF2-EDIT-01
    SetEntityTransform { entity_id: u64, transform: Mat4 },
    /// ledger: WF2-EDIT-01
    UpdateEntityMeta {
        entity_id: u64,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        visible: Option<bool>,
        #[serde(default)]
        frozen: Option<bool>,
        #[serde(default)]
        layer: Option<EntityLayer>,
    },
    /// ledger: WF2-EDIT-01
    DuplicateEntity { entity_id: u64 },
    /// ledger: WF2-EDIT-01
    DeleteEntity { entity_id: u64 },
    /// ledger: WF2-EDIT-01
    CleanChaos,
    /// ledger: WF2-EDIT-01
    SaveCurrentMode,
    /// ledger: WF2-EDIT-01
    SaveAll,
}

fn default_version() -> String {
    "1.0.0".to_string()
}

fn default_mat4() -> Mat4 {
    eod_formats::MAT4_IDENTITY
}
