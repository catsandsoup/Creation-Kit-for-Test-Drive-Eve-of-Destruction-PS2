//! Pure-Rust `EODTDLT1` terrain heightfield, surface paint & 1-bit tunnel hole mask codec
//! matching `reference/eod_contracts/open_world.h` (`WF2-TERRAIN-01`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const EODTDLT1_MAGIC: [u8; 8] = *b"EODTDLT1";
pub const TERRAIN_DELTA_FILENAME: &str = "terrain_delta.bin";
pub const TERRAIN_LAYERS_FILENAME: &str = "terrain_layers.json";
/// One metre a cell, wide enough for every retail track.
pub const DEFAULT_TERRAIN_GRID_N: u32 = 1024;
pub const DEFAULT_TERRAIN_EXTENT_M: f32 = 512.0;
pub const MAX_TERRAIN_GRID_N: u32 = 1024;
pub const SURFACE_AUTO: u8 = 0xFF;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TerrainError {
    #[error("I/O error: {0}")]
    Io(String),
    #[error("invalid EODTDLT1 magic header")]
    BadMagic,
    #[error("invalid terrain grid resolution {0} (expected 1..={MAX_TERRAIN_GRID_N})")]
    InvalidGridSize(u32),
    #[error("invalid terrain extent (must be finite and > 0)")]
    InvalidExtent,
    #[error("truncated EODTDLT1 payload ({0} bytes)")]
    Truncated(usize),
    #[error("non-finite height value in EODTDLT1 payload")]
    NonFiniteHeight,
}

impl From<std::io::Error> for TerrainError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// EOD surface physics material IDs matching `open_world.h` `surface_override`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainSurface {
    Auto,
    Asphalt,
    Dirt,
    Mud,
    Grass,
    Sand,
    Gravel,
    Rock,
    Ice,
    Metal,
}

impl TerrainSurface {
    pub fn to_code(self) -> u8 {
        match self {
            Self::Auto => SURFACE_AUTO,
            Self::Asphalt => 0,
            Self::Dirt => 2,
            Self::Mud => 3,
            Self::Grass => 5,
            Self::Sand => 6,
            Self::Gravel => 7,
            Self::Rock => 14,
            Self::Ice => 15,
            Self::Metal => 16,
        }
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Asphalt,
            2 => Self::Dirt,
            3 => Self::Mud,
            5 => Self::Grass,
            6 => Self::Sand,
            7 => Self::Gravel,
            14 => Self::Rock,
            15 => Self::Ice,
            16 => Self::Metal,
            _ => Self::Auto,
        }
    }
}

/// WF2 Terrain Paint layer entry (default Blank Track layers: Grid, Sand, Gravel, Asphalt, Grass).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainLayerDef {
    pub name: String,
    pub surface: TerrainSurface,
    pub tiling: [f32; 2],
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_key: Option<String>,
}

impl TerrainLayerDef {
    /// The library texture this layer shows: the chosen one, or a picture of the disc that suits it.
    pub fn look(&self) -> &str {
        self.texture_key.as_deref().unwrap_or(match self.surface {
            TerrainSurface::Asphalt => "tex/RES/TRKEDIT/road.tm0",
            TerrainSurface::Mud => "tex/TRK/BEMIDJI/mud3.tm0",
            TerrainSurface::Grass => "tex/TRK/ANOKA/an-grs07.tm0",
            TerrainSurface::Sand => "tex/TRK/AFTON/dirt01.tm0",
            TerrainSurface::Gravel => "tex/TRK/KENYON/grav.tm0",
            TerrainSurface::Rock => "tex/TRK/SPRING_1/rock1.tm0",
            TerrainSurface::Ice => "tex/TRK/MANKATO/btsice.tex",
            TerrainSurface::Metal => "tex/TRK/SPRING_1/jpmetal.tm0",
            TerrainSurface::Auto | TerrainSurface::Dirt => "tex/TRK/HOMEBASE/j-dirt1.tm0",
        })
    }
}

pub fn default_wf2_terrain_layers() -> Vec<TerrainLayerDef> {
    vec![
        TerrainLayerDef {
            name: "Grid".into(),
            surface: TerrainSurface::Auto,
            tiling: [256.0, 256.0],
            visible: true,
            texture_key: None,
        },
        TerrainLayerDef {
            name: "Sand".into(),
            surface: TerrainSurface::Sand,
            tiling: [64.0, 64.0],
            visible: true,
            texture_key: None,
        },
        TerrainLayerDef {
            name: "Gravel".into(),
            surface: TerrainSurface::Gravel,
            tiling: [64.0, 64.0],
            visible: true,
            texture_key: None,
        },
        TerrainLayerDef {
            name: "Asphalt".into(),
            surface: TerrainSurface::Asphalt,
            tiling: [64.0, 64.0],
            visible: true,
            texture_key: None,
        },
        TerrainLayerDef {
            name: "Grass".into(),
            surface: TerrainSurface::Grass,
            tiling: [64.0, 64.0],
            visible: true,
            texture_key: None,
        },
    ]
}

/// In-memory representation of `terrain_delta.bin` (`EODTDLT1`) + optional 1-bit tunnel hole mask.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainDeltaFile {
    pub grid_n: u32,
    pub extent_m: f32,
    pub height_delta: Vec<f32>,
    pub surface_override: Vec<u8>,
    /// How strongly each painted cell covers the track's own ground, 255 for fully.
    #[serde(default)]
    pub paint_strength: Vec<u8>,
    pub hole_mask: Vec<u8>,
    pub layers: Vec<TerrainLayerDef>,
}

impl TerrainDeltaFile {
    pub fn empty(grid_n: u32, extent_m: f32) -> Self {
        let g = grid_n.clamp(1, MAX_TERRAIN_GRID_N);
        let verts = ((g + 1) * (g + 1)) as usize;
        let cells = (g * g) as usize;
        let hole_bytes = cells.div_ceil(8);
        Self {
            grid_n: g,
            extent_m: if extent_m.is_finite() && extent_m > 0.0 {
                extent_m
            } else {
                500.0
            },
            height_delta: vec![0.0; verts],
            surface_override: vec![SURFACE_AUTO; cells],
            paint_strength: vec![255; cells],
            hole_mask: vec![0u8; hole_bytes],
            layers: default_wf2_terrain_layers(),
        }
    }

    pub fn cell_m(&self) -> f32 {
        2.0 * self.extent_m / self.grid_n as f32
    }

    /// Nothing sculpted, painted or cut out.
    pub fn is_untouched(&self) -> bool {
        self.height_delta.iter().all(|h| *h == 0.0) && self.painted_cell_count() == 0 && self.hole_count() == 0
    }

    pub fn is_hole(&self, cx: u32, cz: u32) -> bool {
        if cx >= self.grid_n || cz >= self.grid_n {
            return false;
        }
        let idx = (cz * self.grid_n + cx) as usize;
        (self.hole_mask[idx / 8] & (1u8 << (idx % 8))) != 0
    }

    pub fn set_hole(&mut self, cx: u32, cz: u32, hole: bool) {
        if cx >= self.grid_n || cz >= self.grid_n {
            return;
        }
        let idx = (cz * self.grid_n + cx) as usize;
        let bit = 1u8 << (idx % 8);
        if hole {
            self.hole_mask[idx / 8] |= bit;
        } else {
            self.hole_mask[idx / 8] &= !bit;
        }
    }

    pub fn hole_count(&self) -> usize {
        self.hole_mask.iter().map(|b| b.count_ones() as usize).sum()
    }

    pub fn painted_cell_count(&self) -> usize {
        self.surface_override
            .iter()
            .filter(|&&c| c != SURFACE_AUTO)
            .count()
    }
}

/// Encodes `TerrainDeltaFile` into backward-compatible `EODTDLT1` binary format + 1-bit hole mask.
pub fn encode_eodtdlt1(t: &TerrainDeltaFile) -> Result<Vec<u8>, TerrainError> {
    if t.grid_n == 0 || t.grid_n > MAX_TERRAIN_GRID_N {
        return Err(TerrainError::InvalidGridSize(t.grid_n));
    }
    if !t.extent_m.is_finite() || t.extent_m <= 0.0 {
        return Err(TerrainError::InvalidExtent);
    }
    let verts = ((t.grid_n + 1) * (t.grid_n + 1)) as usize;
    let cells = (t.grid_n * t.grid_n) as usize;
    let hole_bytes = cells.div_ceil(8);
    if t.height_delta.len() != verts || t.surface_override.len() != cells {
        return Err(TerrainError::Truncated(0));
    }

    let mut out = Vec::with_capacity(16 + verts * 4 + cells + hole_bytes);
    out.extend_from_slice(&EODTDLT1_MAGIC);
    out.extend_from_slice(&t.grid_n.to_le_bytes());
    out.extend_from_slice(&t.extent_m.to_le_bytes());
    for &h in &t.height_delta {
        if !h.is_finite() {
            return Err(TerrainError::NonFiniteHeight);
        }
        out.extend_from_slice(&h.to_le_bytes());
    }
    out.extend_from_slice(&t.surface_override);
    if t.hole_mask.len() == hole_bytes {
        out.extend_from_slice(&t.hole_mask);
    } else {
        out.resize(out.len() + hole_bytes, 0);
    }
    if t.paint_strength.len() == cells {
        out.extend_from_slice(&t.paint_strength);
    } else {
        out.resize(out.len() + cells, 255);
    }
    Ok(out)
}

/// Decodes `EODTDLT1` binary payload (supports both legacy files without hole mask and extended files with 1-bit hole mask).
pub fn decode_eodtdlt1(bytes: &[u8]) -> Result<TerrainDeltaFile, TerrainError> {
    if bytes.len() < 16 {
        return Err(TerrainError::Truncated(bytes.len()));
    }
    if bytes[0..8] != EODTDLT1_MAGIC {
        return Err(TerrainError::BadMagic);
    }
    let grid_n = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if grid_n == 0 || grid_n > MAX_TERRAIN_GRID_N {
        return Err(TerrainError::InvalidGridSize(grid_n));
    }
    let extent_m = f32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    if !extent_m.is_finite() || extent_m <= 0.0 {
        return Err(TerrainError::InvalidExtent);
    }

    let verts = ((grid_n + 1) * (grid_n + 1)) as usize;
    let cells = (grid_n * grid_n) as usize;
    let hole_bytes = cells.div_ceil(8);
    let base_len = 16 + verts * 4 + cells;
    if bytes.len() < base_len {
        return Err(TerrainError::Truncated(bytes.len()));
    }

    let mut height_delta = Vec::with_capacity(verts);
    let mut off = 16;
    for _ in 0..verts {
        let h = f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]);
        if !h.is_finite() {
            return Err(TerrainError::NonFiniteHeight);
        }
        height_delta.push(h);
        off += 4;
    }
    let surface_override = bytes[off..off + cells].to_vec();
    off += cells;

    let strength_at = base_len + hole_bytes;
    let paint_strength = match bytes.get(strength_at..strength_at + cells) {
        Some(b) => b.to_vec(),
        None => vec![255; cells],
    };
    let hole_mask = if bytes.len() >= base_len + hole_bytes {
        bytes[off..off + hole_bytes].to_vec()
    } else {
        vec![0u8; hole_bytes]
    };

    Ok(TerrainDeltaFile {
        grid_n,
        extent_m,
        height_delta,
        surface_override,
        paint_strength,
        hole_mask,
        layers: default_wf2_terrain_layers(),
    })
}

pub fn load_terrain_delta(
    bundle_dir: &Path,
    track_folder: &str,
) -> Result<TerrainDeltaFile, TerrainError> {
    let dir = bundle_dir.join(track_folder);
    let bin_path = dir.join(TERRAIN_DELTA_FILENAME);
    let mut terrain = if bin_path.exists() {
        let bytes = fs::read(&bin_path)?;
        let found = decode_eodtdlt1(&bytes)?;
        // Projects made before the finer grid start over on it, unless their ground was edited.
        if found.grid_n < DEFAULT_TERRAIN_GRID_N && found.is_untouched() {
            TerrainDeltaFile::empty(DEFAULT_TERRAIN_GRID_N, DEFAULT_TERRAIN_EXTENT_M)
        } else {
            found
        }
    } else {
        TerrainDeltaFile::empty(DEFAULT_TERRAIN_GRID_N, DEFAULT_TERRAIN_EXTENT_M)
    };
    let layers_path = dir.join(TERRAIN_LAYERS_FILENAME);
    if layers_path.exists() {
        if let Ok(raw) = fs::read_to_string(&layers_path) {
            if let Ok(layers) = serde_json::from_str::<Vec<TerrainLayerDef>>(&raw) {
                if !layers.is_empty() {
                    terrain.layers = layers;
                }
            }
        }
    }
    Ok(terrain)
}

pub fn save_terrain_delta(
    bundle_dir: &Path,
    track_folder: &str,
    terrain: &TerrainDeltaFile,
) -> Result<(), TerrainError> {
    let dir = bundle_dir.join(track_folder);
    fs::create_dir_all(&dir)?;

    let bytes = encode_eodtdlt1(terrain)?;
    let bin_path = dir.join(TERRAIN_DELTA_FILENAME);
    let tmp_bin = dir.join(".terrain_delta.bin.tmp");
    fs::write(&tmp_bin, bytes)?;
    fs::rename(&tmp_bin, &bin_path)?;

    if let Ok(json) = serde_json::to_string_pretty(&terrain.layers) {
        let layers_path = dir.join(TERRAIN_LAYERS_FILENAME);
        let tmp_json = dir.join(".terrain_layers.json.tmp");
        fs::write(&tmp_json, format!("{json}\n"))?;
        fs::rename(&tmp_json, &layers_path)?;
    }
    Ok(())
}
