//! Track Navigation data (`source/tracks/<slug>/navigation.json`): road spline, yellow/orange
//! sector widths, alt routes, checkpoints, pit point, obstacles & Track Check (`WF2-NAV-01`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const NAV_SCHEMA_VERSION: u32 = 1;
pub const NAV_FILENAME: &str = "navigation.json";

#[derive(Debug, Error)]
pub enum NavigationError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct NavSplinePoint {
    pub pos: [f32; 3],
    /// Yellow race-area half-width in meters.
    pub race_half_width_m: f32,
    /// Orange outer-area half-width in meters.
    pub outer_half_width_m: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavRoute {
    pub id: String,
    pub name: String,
    pub closed: bool,
    pub points: Vec<NavSplinePoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavObstacle {
    pub id: u64,
    pub pos: [f32; 3],
    pub radius_m: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackCheckSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackCheckIssue {
    pub code: String,
    pub severity: TrackCheckSeverity,
    pub message: String,
    pub location: [f32; 3],
    pub auto_fixable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavigationFile {
    pub schema_version: u32,
    pub main_route: NavRoute,
    pub alt_routes: Vec<NavRoute>,
    pub start_sector_index: usize,
    pub checkpoints: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pit_point: Option<[f32; 3]>,
    pub grid_per_row: u32,
    pub grid_cars: u32,
    pub next_obstacle_id: u64,
    pub obstacles: Vec<NavObstacle>,
}

impl Default for NavigationFile {
    fn default() -> Self {
        Self {
            schema_version: NAV_SCHEMA_VERSION,
            main_route: NavRoute {
                id: "main".into(),
                name: "Main".into(),
                closed: true,
                points: Vec::new(),
            },
            alt_routes: Vec::new(),
            start_sector_index: 0,
            checkpoints: Vec::new(),
            pit_point: None,
            grid_per_row: 3,
            grid_cars: 12,
            next_obstacle_id: 1,
            obstacles: Vec::new(),
        }
    }
}

pub fn load_navigation(bundle_dir: &Path, track_folder: &str) -> Result<NavigationFile, NavigationError> {
    let path = bundle_dir.join(track_folder).join(NAV_FILENAME);
    if !path.exists() {
        return Ok(NavigationFile::default());
    }
    let raw = fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn save_navigation(
    bundle_dir: &Path,
    track_folder: &str,
    nav: &NavigationFile,
) -> Result<(), NavigationError> {
    let dir = bundle_dir.join(track_folder);
    fs::create_dir_all(&dir)?;
    let path = dir.join(NAV_FILENAME);
    let tmp = dir.join(".navigation.json.tmp");
    let json = serde_json::to_string_pretty(nav)?;
    fs::write(&tmp, format!("{json}\n"))?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
