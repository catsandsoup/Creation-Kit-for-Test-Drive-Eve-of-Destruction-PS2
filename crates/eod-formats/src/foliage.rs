//! Instanced Foliage Paint storage (`source/tracks/<slug>/foliage.json`) kept outside
//! the Scene Hierarchy per WF2 `edit_track.md` (`WF2-FOLIAGE-01`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const FOLIAGE_SCHEMA_VERSION: u32 = 1;
pub const FOLIAGE_FILENAME: &str = "foliage.json";

#[derive(Debug, Error)]
pub enum FoliageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoliageInstance {
    pub asset_key: String,
    pub pos: [f32; 3],
    pub yaw_deg: f32,
    pub scale: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoliagePainterFile {
    pub schema_version: u32,
    pub instances: Vec<FoliageInstance>,
}

impl Default for FoliagePainterFile {
    fn default() -> Self {
        Self {
            schema_version: FOLIAGE_SCHEMA_VERSION,
            instances: Vec::new(),
        }
    }
}

pub fn load_foliage_painter(
    bundle_dir: &Path,
    track_folder: &str,
) -> Result<FoliagePainterFile, FoliageError> {
    let path = bundle_dir.join(track_folder).join(FOLIAGE_FILENAME);
    if !path.exists() {
        return Ok(FoliagePainterFile::default());
    }
    let raw = fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn save_foliage_painter(
    bundle_dir: &Path,
    track_folder: &str,
    foliage: &FoliagePainterFile,
) -> Result<(), FoliageError> {
    let dir = bundle_dir.join(track_folder);
    fs::create_dir_all(&dir)?;
    let path = dir.join(FOLIAGE_FILENAME);
    let tmp = dir.join(".foliage.json.tmp");
    let json = serde_json::to_string_pretty(foliage)?;
    fs::write(&tmp, format!("{json}\n"))?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
