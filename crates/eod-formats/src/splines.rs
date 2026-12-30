//! Generic Spline & Road Conformation storage (`source/tracks/<slug>/splines.json`)
//! for Mountain Cut-and-Fill, Embankment, Bridge, Tunnel, Object Placer & Object Bend (`WF2-SPLINE-01`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const SPLINES_SCHEMA_VERSION: u32 = 1;
pub const SPLINES_FILENAME: &str = "splines.json";

#[derive(Debug, Error)]
pub enum SplineFileError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoadConformationMode {
    CutAndFill,
    Embankment,
    Bridge,
    Tunnel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenericSpline {
    pub id: u64,
    pub name: String,
    pub closed: bool,
    pub width_m: f32,
    pub conformation: RoadConformationMode,
    pub points: Vec<[f32; 3]>,
    /// Draws a road along the line. Without it the line only guides objects.
    #[serde(default)]
    pub road: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplineFile {
    pub schema_version: u32,
    pub next_id: u64,
    pub splines: Vec<GenericSpline>,
}

impl Default for SplineFile {
    fn default() -> Self {
        Self {
            schema_version: SPLINES_SCHEMA_VERSION,
            next_id: 1,
            splines: Vec::new(),
        }
    }
}

pub fn load_splines(bundle_dir: &Path, track_folder: &str) -> Result<SplineFile, SplineFileError> {
    let path = bundle_dir.join(track_folder).join(SPLINES_FILENAME);
    if !path.exists() {
        return Ok(SplineFile::default());
    }
    let raw = fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn save_splines(
    bundle_dir: &Path,
    track_folder: &str,
    splines: &SplineFile,
) -> Result<(), SplineFileError> {
    let dir = bundle_dir.join(track_folder);
    fs::create_dir_all(&dir)?;
    let path = dir.join(SPLINES_FILENAME);
    let tmp = dir.join(".splines.json.tmp");
    let json = serde_json::to_string_pretty(splines)?;
    fs::write(&tmp, format!("{json}\n"))?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
