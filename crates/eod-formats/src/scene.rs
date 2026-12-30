//! Versioned track scene graph (`source/tracks/<slug>/scene.json`) with full `mat4` affine
//! transforms (move, rotate, non-uniform scale, and skew/shear) and Permanent vs. Chaos layers.

use crate::project::EntityLayer;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const SCENE_SCHEMA_VERSION: u32 = 1;
pub const SCENE_FILENAME: &str = "scene.json";

#[derive(Debug, Error)]
pub enum SceneError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid affine transform matrix (NaN, infinite, or singular)")]
    InvalidTransform,
}

/// Column-major 4x4 affine transform matrix (`m[col * 4 + row]`).
pub type Mat4 = [f32; 16];

/// Identity 4x4 matrix.
pub const MAT4_IDENTITY: Mat4 = [
    1.0, 0.0, 0.0, 0.0,
    0.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    0.0, 0.0, 0.0, 1.0,
];

/// Validates that a `Mat4` has all finite entries, an affine bottom row `[0, 0, 0, 1]`,
/// and a non-singular upper-left 3x3 linear part (`|det| > 1e-6`).
pub fn is_valid_affine_mat4(m: &Mat4) -> bool {
    if m.iter().any(|v| !v.is_finite()) {
        return false;
    }
    if m[3].abs() > 1e-4 || m[7].abs() > 1e-4 || m[11].abs() > 1e-4 || (m[15] - 1.0).abs() > 1e-4 {
        return false;
    }
    let det = m[0] * (m[5] * m[10] - m[6] * m[9])
        - m[4] * (m[1] * m[10] - m[2] * m[9])
        + m[8] * (m[1] * m[6] - m[2] * m[5]);
    det.is_finite() && det.abs() > 1e-6
}

/// Composes a column-major `Mat4` from translation, XYZ Euler degrees, non-uniform scale,
/// and 3D shear/skew `(xy, xz, yz)`.
pub fn compose_affine_mat4(
    pos: [f32; 3],
    rot_deg: [f32; 3],
    scale: [f32; 3],
    skew: [f32; 3],
) -> Mat4 {
    let (rx, ry, rz) = (
        rot_deg[0].to_radians(),
        rot_deg[1].to_radians(),
        rot_deg[2].to_radians(),
    );
    let (sx, cx) = rx.sin_cos();
    let (sy, cy) = ry.sin_cos();
    let (sz, cz) = rz.sin_cos();

    // R = Rz * Ry * Rx (column-major 3x3)
    let r00 = cy * cz;
    let r01 = cy * sz;
    let r02 = -sy;

    let r10 = sx * sy * cz - cx * sz;
    let r11 = sx * sy * sz + cx * cz;
    let r12 = sx * cy;

    let r20 = cx * sy * cz + sx * sz;
    let r21 = cx * sy * sz - sx * cz;
    let r22 = cx * cy;

    // Linear = R * Shear(xy, xz, yz) * Scale(sx, sy, sz)
    // Shear matrix columns: c0=(1,0,0), c1=(xy,1,0), c2=(xz,yz,1)
    let sh0 = [scale[0], 0.0, 0.0];
    let sh1 = [skew[0] * scale[1], scale[1], 0.0];
    let sh2 = [skew[1] * scale[2], skew[2] * scale[2], scale[2]];

    let mul_r = |v: [f32; 3]| -> [f32; 3] {
        [
            r00 * v[0] + r10 * v[1] + r20 * v[2],
            r01 * v[0] + r11 * v[1] + r21 * v[2],
            r02 * v[0] + r12 * v[1] + r22 * v[2],
        ]
    };
    let c0 = mul_r(sh0);
    let c1 = mul_r(sh1);
    let c2 = mul_r(sh2);

    [
        c0[0], c0[1], c0[2], 0.0,
        c1[0], c1[1], c1[2], 0.0,
        c2[0], c2[1], c2[2], 0.0,
        pos[0], pos[1], pos[2], 1.0,
    ]
}

/// Kind of entity in the track Scene Hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    /// Placed retail or imported 3D asset.
    AssetProp,
    /// Selectable and deletable invisible side/track boundary barrier.
    InvisibleTrackBarrier,
    /// Selectable and deletable invisible ceiling/height barrier.
    InvisibleHeightBarrier,
    /// Logical folder/group node.
    Group,
}

/// Ties an entity to an object the retail track already ships with, so moving or deleting the
/// entity edits that object instead of adding a second one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RetailObjectRef {
    /// The game's lasting number for the object. For scenery that is its model's offset.
    pub model_offset: u32,
    /// Where the object stands on the untouched track (middle of its base).
    pub origin: [f32; 3],
    /// How the untouched track turns it: the three axes of its transform. Absent when not turned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axes: Option<[[f32; 3]; 3]>,
}

impl RetailObjectRef {
    pub fn at(model_offset: u32, home: &Mat4) -> Self {
        let axis = |c: usize| [home[c * 4], home[c * 4 + 1], home[c * 4 + 2]];
        let axes = [axis(0), axis(1), axis(2)];
        let straight = axes == [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        Self { model_offset, origin: axis(3), axes: (!straight).then_some(axes) }
    }

    /// The object's transform on the untouched track.
    pub fn home(&self) -> Mat4 {
        let mut home = MAT4_IDENTITY;
        for (c, axis) in self.axes.iter().flatten().enumerate() {
            home[c * 4..c * 4 + 3].copy_from_slice(axis);
        }
        home[12..15].copy_from_slice(&self.origin);
        home
    }
}

/// A single entity in a track scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneEntity {
    pub id: u64,
    pub name: String,
    pub kind: EntityKind,
    pub layer: EntityLayer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_key: Option<String>,
    pub transform: Mat4,
    pub visible: bool,
    pub frozen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retail_object: Option<RetailObjectRef>,
}

impl SceneEntity {
    /// True for a retail object that still stands exactly where the retail track put it.
    pub fn is_untouched_retail(&self) -> bool {
        self.retail_object.is_some_and(|r| self.visible && self.transform == r.home())
    }
}

/// Persisted scene file stored at `<bundle>/source/tracks/<slug>/scene.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackSceneFile {
    pub schema_version: u32,
    pub track_id: String,
    pub next_entity_id: u64,
    pub entities: Vec<SceneEntity>,
    /// Retail objects the author deleted from the track, by model offset.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed_retail: Vec<u32>,
}

impl TrackSceneFile {
    pub fn empty(track_id: impl Into<String>) -> Self {
        Self {
            schema_version: SCENE_SCHEMA_VERSION,
            track_id: track_id.into(),
            next_entity_id: 1,
            entities: Vec::new(),
            removed_retail: Vec::new(),
        }
    }
}

/// Loads `scene.json` for a track, returning an empty scene if none has been saved yet.
pub fn load_track_scene(
    bundle_dir: &Path,
    track_folder: &str,
    track_id: &str,
) -> Result<TrackSceneFile, SceneError> {
    let path = bundle_dir.join(track_folder).join(SCENE_FILENAME);
    if !path.exists() {
        return Ok(TrackSceneFile::empty(track_id));
    }
    let raw = fs::read_to_string(&path)?;
    let scene: TrackSceneFile = serde_json::from_str(&raw)?;
    Ok(scene)
}

/// Atomically writes `scene.json`, persisting ONLY `EntityLayer::Permanent` entities
/// so temporary `Chaos` clutter never pollutes the saved track file.
pub fn save_track_scene(
    bundle_dir: &Path,
    track_folder: &str,
    scene: &TrackSceneFile,
) -> Result<(), SceneError> {
    let dir = bundle_dir.join(track_folder);
    fs::create_dir_all(&dir)?;

    let permanent_only = TrackSceneFile {
        schema_version: SCENE_SCHEMA_VERSION,
        track_id: scene.track_id.clone(),
        next_entity_id: scene.next_entity_id,
        entities: scene
            .entities
            .iter()
            .filter(|e| e.layer == EntityLayer::Permanent)
            .cloned()
            .collect(),
        removed_retail: scene.removed_retail.clone(),
    };

    let path = dir.join(SCENE_FILENAME);
    let tmp = dir.join(".scene.json.tmp");
    let json = serde_json::to_string_pretty(&permanent_only)?;
    fs::write(&tmp, format!("{json}\n"))?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
