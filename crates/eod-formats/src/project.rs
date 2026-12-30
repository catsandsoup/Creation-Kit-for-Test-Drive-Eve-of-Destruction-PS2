//! Versioned `.eodproj` project manifest schema (`schema_version = 1`).
//!
//! Permanent Invariant #3 (Unbounded World): Any blank-track size option is strictly an
//! initial starting ground-plane preset (`InitialGroundPlanePreset`) and NEVER a hard
//! boundary, clamp, or cap on entity placement or world expansion.

use serde::{Deserialize, Serialize};

/// Current `.eodproj` schema version.
pub const EODPROJ_SCHEMA_VERSION: u32 = 1;

/// Authoring layer for every entity in a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntityLayer {
    /// Saved home transforms persisted into `.eodproj`.
    Permanent,
    /// Temporary live-sandbox clutter wiped by 1-click Clean Chaos unless frozen.
    Chaos,
}

/// WF2-parity track AI / event layout mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GameMode {
    Racing,
    Derby,
}

/// Weather preset for a track (matches WF2 Start Project form).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WeatherPreset {
    BrightDay,
    Overcast,
    Sunset,
    Night,
    SameAsTemplate,
}

/// Initial starting ground-plane preset for a Blank Track.
///
/// Permanent Invariant #3: This ONLY controls the size of the initial flat grid mesh
/// created on Day 1. Placement, splines, terrain, and expansion are always unbounded.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "preset", rename_all = "snake_case")]
pub enum InitialGroundPlanePreset {
    Km1,
    Km5,
    Km10,
    Custom { extent_km: f32 },
}

impl InitialGroundPlanePreset {
    /// Returns the initial visual ground-plane side length in kilometers (never a world cap).
    pub fn initial_extent_km(self) -> f32 {
        match self {
            Self::Km1 => 1.0,
            Self::Km5 => 5.0,
            Self::Km10 => 10.0,
            Self::Custom { extent_km } => extent_km.max(0.1),
        }
    }
}

/// How a track inside the project was initialized.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrackOrigin {
    Blank {
        initial_ground_plane: InitialGroundPlanePreset,
    },
    Template {
        environment: String,
        route: String,
        copy_placed_objects: bool,
        copy_foliage_paint: bool,
    },
}

/// Optional track menu pictures (Track Icon + Loading Screen).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuPictures {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level_icon_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loading_screen_path: Option<String>,
}

/// Mod-level project metadata (only `name` / `slug` are permanent after creation).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSettings {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_github: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_url: Option<String>,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_path: Option<String>,
}

/// A single track inside a `.eodproj` bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackEntry {
    pub name: String,
    pub track_id: String,
    pub folder: String,
    pub game_mode: GameMode,
    pub weather: WeatherPreset,
    pub origin: TrackOrigin,
    #[serde(default)]
    pub menu_pictures: MenuPictures,
}

/// Root manifest stored at `<project_slug>.eodproj/project.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EodProjectFile {
    pub schema_version: u32,
    pub settings: ProjectSettings,
    pub tracks: Vec<TrackEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_track_id: Option<String>,
}

impl EodProjectFile {
    /// Creates a new v1 project manifest with its first track.
    pub fn new(
        project_name: impl Into<String>,
        description: impl Into<String>,
        author: impl Into<String>,
        version: impl Into<String>,
        first_track_name: impl Into<String>,
        game_mode: GameMode,
        weather: WeatherPreset,
        origin: TrackOrigin,
    ) -> Self {
        let project_name = project_name.into();
        let proj_slug = slugify(&project_name);
        let track_name = first_track_name.into();
        let tid = track_id(&proj_slug, &track_name);
        let track_slug = slugify(&track_name);
        let folder = format!("source/tracks/{track_slug}/");

        let first_track = TrackEntry {
            name: track_name,
            track_id: tid.clone(),
            folder,
            game_mode,
            weather,
            origin,
            menu_pictures: MenuPictures::default(),
        };

        Self {
            schema_version: EODPROJ_SCHEMA_VERSION,
            settings: ProjectSettings {
                name: project_name,
                slug: proj_slug,
                description: description.into(),
                author: author.into(),
                author_github: None,
                author_url: None,
                version: version.into(),
                thumbnail_path: None,
            },
            tracks: vec![first_track],
            active_track_id: Some(tid),
        }
    }
}

/// Converts a display name into a WF2-style lowercase underscore slug (`My Cool Track` -> `my_cool_track`).
pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_underscore = false;

    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }

    while out.ends_with('_') {
        out.pop();
    }

    if out.is_empty() {
        "untitled".to_string()
    } else {
        out
    }
}

/// Builds the canonical WF2-parity track ID: `<project_slug>__<track_slug>`.
pub fn track_id(project_slug: &str, track_name: &str) -> String {
    format!("{}__{}", slugify(project_slug), slugify(track_name))
}
