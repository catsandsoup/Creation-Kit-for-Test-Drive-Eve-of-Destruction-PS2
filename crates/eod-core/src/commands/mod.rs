//! `StudioCommand` definitions.
//!
//! Every enum variant added here MUST carry a `/// ledger: <ID>` doc-comment tag
//! referencing `reference/PARITY_LEDGER.toml` (enforced by `cargo xtask harness-check`).

use eod_formats::{AssetQuery, GameMode, TrackOrigin, WeatherPreset};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
    QueryAssetCatalog {
        query: AssetQuery,
    },
}

fn default_version() -> String {
    "1.0.0".to_string()
}
