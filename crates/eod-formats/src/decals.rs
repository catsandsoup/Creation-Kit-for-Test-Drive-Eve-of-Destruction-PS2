//! Terrain Decals container (`source/tracks/<slug>/decals.json`) with priority groups,
//! material drops, and bend handles (`WF2-DECALS-01`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const DECALS_SCHEMA_VERSION: u32 = 1;
pub const DECALS_FILENAME: &str = "decals.json";

#[derive(Debug, Error)]
pub enum DecalError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainDecal {
    pub id: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub priority: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_key: Option<String>,
    pub position: [f32; 3],
    pub yaw_deg: f32,
    pub width_m: f32,
    pub bend_points: Vec<[f32; 3]>,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecalContainerFile {
    pub schema_version: u32,
    pub next_id: u64,
    pub groups: Vec<String>,
    pub decals: Vec<TerrainDecal>,
}

impl Default for DecalContainerFile {
    fn default() -> Self {
        Self {
            schema_version: DECALS_SCHEMA_VERSION,
            next_id: 1,
            groups: vec!["Road Markings".into(), "Tire Marks".into()],
            decals: Vec::new(),
        }
    }
}

pub fn load_decal_container(
    bundle_dir: &Path,
    track_folder: &str,
) -> Result<DecalContainerFile, DecalError> {
    let path = bundle_dir.join(track_folder).join(DECALS_FILENAME);
    if !path.exists() {
        return Ok(DecalContainerFile::default());
    }
    let raw = fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn save_decal_container(
    bundle_dir: &Path,
    track_folder: &str,
    container: &DecalContainerFile,
) -> Result<(), DecalError> {
    let dir = bundle_dir.join(track_folder);
    fs::create_dir_all(&dir)?;
    let path = dir.join(DECALS_FILENAME);
    let tmp = dir.join(".decals.json.tmp");
    let json = serde_json::to_string_pretty(container)?;
    fs::write(&tmp, format!("{json}\n"))?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
