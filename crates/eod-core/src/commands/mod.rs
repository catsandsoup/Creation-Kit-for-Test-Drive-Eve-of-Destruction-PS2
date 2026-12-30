//! `StudioCommand` definitions.
//!
//! Every enum variant added here MUST carry a `/// ledger: <ID>` doc-comment tag
//! referencing `reference/PARITY_LEDGER.toml` (enforced by `cargo xtask harness-check`).

use crate::track_objects::TrackObjectInfo;
use crate::live_delta::BatchSpawnItem;
use crate::path_ops::{NewPath, PathEdit, PathRef};
use crate::terrain_ops::{CoreTerrainBrush, CoreTerrainSculpt};
use crate::viewport_state::{
    GizmoSpace, SelectionDisplayMode, ViewportProjection, ViewportTool,
};
use eod_formats::{
    AssetQuery, EntityKind, EntityLayer, GameMode, Mat4, ModKind, NavSplinePoint,
    RoadConformationMode, TrackOrigin, WeatherPreset,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// WF2-parity 5 Track-Edit Modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrackEditMode {
    SceneEdit,
    TerrainPaint,
    TerrainDecals,
    FoliagePaint,
    Navigation,
}

/// Typed, JSON-serializable mutations for `eod-core`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// ledger: WF2-VIEW-01
    BeginGesture,
    /// ledger: WF2-VIEW-01
    EndGesture {
        #[serde(default)]
        cancel: bool,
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
    CopyEntity { entity_id: u64 },
    /// ledger: WF2-EDIT-01
    CutEntity { entity_id: u64 },
    /// ledger: WF2-EDIT-01
    PasteEntity {
        #[serde(default)]
        position: Option<[f32; 3]>,
    },
    /// ledger: WF2-EDIT-01
    CleanChaos,
    /// ledger: WF2-EDIT-01
    SaveCurrentMode,
    /// ledger: WF2-EDIT-01
    SaveAll,
    /// ledger: WF2-VIEW-01
    SetViewportTool { tool: ViewportTool },
    /// ledger: WF2-VIEW-01
    SetGizmoSpace { space: GizmoSpace },
    /// ledger: WF2-VIEW-01
    ToggleGizmoSpace,
    /// ledger: WF2-VIEW-01
    SetSnapping {
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default)]
        move_step: Option<[f32; 3]>,
        #[serde(default)]
        rotate_deg: Option<f32>,
        #[serde(default)]
        scale_step: Option<[f32; 3]>,
        #[serde(default)]
        forge_snap: Option<bool>,
    },
    /// ledger: WF2-VIEW-01
    ToggleSnapping,
    /// ledger: WF2-VIEW-01
    DropEntityToGround {
        entity_id: u64,
        ground_y: f32,
        #[serde(default)]
        align_normal: Option<[f32; 3]>,
    },
    /// ledger: WF2-VIEW-01
    SnapEntityToForgeSocket {
        entity_id: u64,
        target_entity_id: u64,
        offset_local: [f32; 3],
    },
    /// ledger: WF2-VIEW-01
    AddRulerPoint { point: [f32; 3] },
    /// ledger: WF2-VIEW-01
    MoveRulerPoint { index: usize, point: [f32; 3] },
    /// ledger: WF2-VIEW-01
    ClearRuler,
    /// ledger: WF2-VIEW-01
    SetViewportDisplay {
        #[serde(default)]
        selection_display: Option<SelectionDisplayMode>,
        #[serde(default)]
        projection: Option<ViewportProjection>,
    },
    /// Lists every object of the running track in the scene, so each can be selected and edited.
    /// ledger: WF2-VIEW-01
    AdoptTrackObjects {
        environment: String,
        objects: Vec<TrackObjectInfo>,
    },
    /// ledger: EOD-LIVE-02
    BatchSpawnEntities {
        layer: EntityLayer,
        items: Vec<BatchSpawnItem>,
    },
    /// ledger: WF2-TERRAIN-01
    PaintTerrainStroke {
        brush: CoreTerrainBrush,
        layer_index: usize,
        x: f32,
        z: f32,
        radius_m: f32,
        #[serde(default = "default_one")]
        opacity: f32,
        #[serde(default = "default_half")]
        falloff: f32,
        #[serde(default = "default_smooth_size")]
        smooth_size: u32,
    },
    /// ledger: WF2-TERRAIN-01
    FillTerrainLayer { layer_index: usize },
    /// ledger: WF2-TERRAIN-01
    SculptTerrainStroke {
        tool: CoreTerrainSculpt,
        x: f32,
        z: f32,
        radius_m: f32,
        #[serde(default = "default_one")]
        strength: f32,
        #[serde(default = "default_half")]
        falloff: f32,
        #[serde(default)]
        target_y: Option<f32>,
        #[serde(default)]
        ramp_end: Option<[f32; 3]>,
        /// How high the ground is now at every corner of `CellRect::around` the brush, row by row.
        /// With it, Flatten, Smooth and Ramp shape the ground one sees, not just earlier edits.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ground: Vec<Option<f32>>,
    },
    /// ledger: WF2-TERRAIN-01
    SetTerrainHole {
        x: f32,
        z: f32,
        radius_m: f32,
        #[serde(default = "default_true")]
        punch_hole: bool,
    },
    /// ledger: WF2-DECALS-01
    AddTerrainDecal {
        name: String,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        material_key: Option<String>,
        position: [f32; 3],
        #[serde(default = "default_decal_width")]
        width_m: f32,
        #[serde(default)]
        bend_points: Vec<[f32; 3]>,
    },
    /// ledger: WF2-DECALS-01
    UpdateTerrainDecal {
        decal_id: u64,
        #[serde(default)]
        priority: Option<i32>,
        #[serde(default)]
        material_key: Option<String>,
        #[serde(default)]
        width_m: Option<f32>,
        #[serde(default)]
        visible: Option<bool>,
    },
    /// ledger: WF2-DECALS-01
    DeleteTerrainDecal { decal_id: u64 },
    /// ledger: WF2-DECALS-01
    AddDecalGroup { name: String },
    /// ledger: WF2-FOLIAGE-01
    PaintFoliageStroke {
        asset_key: String,
        x: f32,
        z: f32,
        radius_m: f32,
        #[serde(default = "default_one")]
        density: f32,
        #[serde(default = "default_seed")]
        seed: u64,
        #[serde(default = "default_slope")]
        max_slope_deg: f32,
        #[serde(default = "default_min_scale")]
        min_scale: f32,
        #[serde(default = "default_max_scale")]
        max_scale: f32,
        /// Height and steepness in degrees at each of `foliage_spots`, `None` where there is no ground.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ground: Vec<Option<[f32; 2]>>,
        /// Plants keep the distance of this density, when a resting brush sows a few at a time.
        #[serde(default)]
        spacing: Option<f32>,
    },
    /// ledger: WF2-FOLIAGE-01
    EraseFoliageStroke { x: f32, z: f32, radius_m: f32 },
    /// ledger: WF2-FOLIAGE-01
    SetFoliageHeights { heights: Vec<(usize, f32)> },
    /// ledger: WF2-FOLIAGE-01
    ClearFoliage,
    /// Also draws and bends markings and race routes.
    /// ledger: WF2-SPLINE-01
    StartPath { path: NewPath, pos: [f32; 3] },
    /// Also draws and bends markings and race routes.
    /// ledger: WF2-SPLINE-01
    EditPath { path: PathRef, change: PathEdit },
    /// Also draws and bends markings and race routes.
    /// ledger: WF2-SPLINE-01
    DeletePath { path: PathRef },
    /// ledger: WF2-NAV-01
    ToggleNavCheckpoint { index: usize },
    /// ledger: WF2-NAV-01
    DeleteNavObstacle { obstacle_id: u64 },
    /// ledger: WF2-NAV-01
    SetNavMainRoute {
        closed: bool,
        points: Vec<NavSplinePoint>,
    },
    /// ledger: WF2-NAV-01
    AddNavAltRoute {
        name: String,
        points: Vec<NavSplinePoint>,
    },
    /// ledger: WF2-NAV-01
    AddNavCheckpointsEvenly { count: usize },
    /// ledger: WF2-NAV-01
    SetNavStartAndPit {
        #[serde(default)]
        start_sector_index: Option<usize>,
        #[serde(default)]
        pit_point: Option<[f32; 3]>,
    },
    /// ledger: WF2-NAV-01
    AddNavObstacle { pos: [f32; 3], radius_m: f32 },
    /// ledger: WF2-SPLINE-01
    AddGenericSpline {
        name: String,
        closed: bool,
        width_m: f32,
        conformation: RoadConformationMode,
        points: Vec<[f32; 3]>,
        #[serde(default)]
        road: bool,
    },
    /// ledger: WF2-SPLINE-01
    SetSplineRoad {
        spline_id: u64,
        road: bool,
        conformation: RoadConformationMode,
        #[serde(default)]
        material_key: Option<String>,
    },
    /// ledger: WF2-SPLINE-01
    FitGroundToSpline {
        spline_id: u64,
        /// How high the ground is now at each of `road_corners`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ground: Vec<Option<f32>>,
    },
    /// ledger: WF2-SPLINE-01
    PlaceObjectsAlongSpline {
        spline_id: u64,
        asset_key: String,
        spacing_m: f32,
        #[serde(default)]
        lateral_offset_m: f32,
        layer: EntityLayer,
        /// How high the ground is at each of `spline_spots`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ground: Vec<Option<f32>>,
    },
    /// ledger: WF2-IMPORT-01
    ImportCustomModel {
        obj_path: PathBuf,
        name: String,
        layer: EntityLayer,
        /// Where the middle of its base goes. Left out, it stays where the file has it.
        #[serde(default)]
        position: Option<[f32; 3]>,
    },
    /// ledger: WF2-PUBLISH-01
    ExportEodModPackage {
        out_path: PathBuf,
        mod_id: String,
        kind: ModKind,
        #[serde(default)]
        retail_refs: Vec<String>,
    },
}

fn default_decal_width() -> f32 {
    3.0
}
fn default_seed() -> u64 {
    42
}
fn default_slope() -> f32 {
    35.0
}
fn default_min_scale() -> f32 {
    0.8
}
fn default_max_scale() -> f32 {
    1.3
}

fn default_one() -> f32 {
    1.0
}
fn default_half() -> f32 {
    0.5
}
fn default_smooth_size() -> u32 {
    5
}
fn default_true() -> bool {
    true
}

fn default_version() -> String {
    "1.0.0".to_string()
}

fn default_mat4() -> Mat4 {
    eod_formats::MAT4_IDENTITY
}
