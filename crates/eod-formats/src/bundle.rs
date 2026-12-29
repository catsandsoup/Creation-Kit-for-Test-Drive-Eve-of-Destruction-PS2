//! Single-bundle `.eodproj` filesystem operations (`project.json`, `source/`, `importers/`,
//! `cooked/`, `build/`), automatic `.bak` forward-migration, and Recycle Bin soft-delete.

use crate::project::{EodProjectFile, EODPROJ_SCHEMA_VERSION};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Canonical manifest filename inside a `.eodproj` bundle.
pub const PROJECT_MANIFEST_FILENAME: &str = "project.json";

/// Canonical subdirectories inside every `.eodproj` bundle.
pub const BUNDLE_SUBDIRS: &[&str] = &["source", "importers", "cooked", "build"];

#[derive(Debug, Error)]
pub enum BundleError {
    #[error("project bundle already exists at `{0}`")]
    AlreadyExists(PathBuf),
    #[error("project manifest missing at `{0}`")]
    MissingManifest(PathBuf),
    #[error("unsupported future schema_version {found} (max supported {supported})")]
    UnsupportedFutureSchema { found: u32, supported: u32 },
    #[error("invalid project manifest: {0}")]
    InvalidManifest(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Creates a new `<slug>.eodproj/` bundle directory with all canonical subfolders and `project.json`.
pub fn create_project_bundle(
    parent_dir: &Path,
    project: &EodProjectFile,
) -> Result<PathBuf, BundleError> {
    let bundle_dir = parent_dir.join(format!("{}.eodproj", project.settings.slug));
    if bundle_dir.exists() {
        return Err(BundleError::AlreadyExists(bundle_dir));
    }

    fs::create_dir_all(&bundle_dir)?;
    for sub in BUNDLE_SUBDIRS {
        fs::create_dir_all(bundle_dir.join(sub))?;
    }
    for track in &project.tracks {
        fs::create_dir_all(bundle_dir.join(&track.folder))?;
    }

    save_project_bundle(&bundle_dir, project)?;
    Ok(bundle_dir)
}

/// Loads `project.json` from a `.eodproj` bundle, running forward-migration with `.bak` backup if needed.
pub fn load_project_bundle(bundle_dir: &Path) -> Result<EodProjectFile, BundleError> {
    let manifest_path = bundle_dir.join(PROJECT_MANIFEST_FILENAME);
    if !manifest_path.exists() {
        return Err(BundleError::MissingManifest(manifest_path));
    }

    let raw = fs::read_to_string(&manifest_path)?;
    let mut val: Value = serde_json::from_str(&raw)?;
    let found_version = val
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| BundleError::InvalidManifest("missing integer `schema_version`".into()))?
        as u32;

    if found_version > EODPROJ_SCHEMA_VERSION {
        return Err(BundleError::UnsupportedFutureSchema {
            found: found_version,
            supported: EODPROJ_SCHEMA_VERSION,
        });
    }

    if found_version < EODPROJ_SCHEMA_VERSION {
        // Automatic .bak backup before upgrading older projects.
        let backup_path = bundle_dir.join(format!("project.v{found_version}.json.bak"));
        fs::write(&backup_path, &raw)?;
        migrate_manifest_value(&mut val, found_version)?;
        let migrated: EodProjectFile = serde_json::from_value(val)?;
        save_project_bundle(bundle_dir, &migrated)?;
        return Ok(migrated);
    }

    let project: EodProjectFile = serde_json::from_value(val)?;
    Ok(project)
}

/// Atomically writes `project.json` and ensures all canonical bundle subdirectories exist.
pub fn save_project_bundle(
    bundle_dir: &Path,
    project: &EodProjectFile,
) -> Result<(), BundleError> {
    for sub in BUNDLE_SUBDIRS {
        fs::create_dir_all(bundle_dir.join(sub))?;
    }
    for track in &project.tracks {
        fs::create_dir_all(bundle_dir.join(&track.folder))?;
    }

    let manifest_path = bundle_dir.join(PROJECT_MANIFEST_FILENAME);
    let tmp_path = bundle_dir.join(".project.json.tmp");
    let json = serde_json::to_string_pretty(project)?;
    fs::write(&tmp_path, format!("{json}\n"))?;
    fs::rename(&tmp_path, &manifest_path)?;
    Ok(())
}

/// Soft-deletes a `.eodproj` bundle by moving it into the Recycle Bin / Trash directory.
pub fn move_bundle_to_trash(
    bundle_dir: &Path,
    trash_dir: Option<&Path>,
) -> Result<PathBuf, BundleError> {
    if !bundle_dir.exists() {
        return Err(BundleError::MissingManifest(bundle_dir.to_path_buf()));
    }

    let target_root = match trash_dir {
        Some(dir) => dir.to_path_buf(),
        None => default_os_trash_dir()?,
    };
    fs::create_dir_all(&target_root)?;

    let file_name = bundle_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("project.eodproj");

    let mut dest = target_root.join(file_name);
    let mut suffix = 1u32;
    while dest.exists() {
        dest = target_root.join(format!("{file_name}.{suffix}"));
        suffix += 1;
    }

    fs::rename(bundle_dir, &dest)?;
    Ok(dest)
}

fn default_os_trash_dir() -> Result<PathBuf, BundleError> {
    if let Ok(home) = std::env::var("HOME") {
        return Ok(PathBuf::from(home).join(".Trash"));
    }
    Err(BundleError::InvalidManifest(
        "cannot determine OS Trash directory (HOME not set)".into(),
    ))
}

fn migrate_manifest_value(val: &mut Value, from_version: u32) -> Result<(), BundleError> {
    if from_version == 0 {
        val["schema_version"] = Value::from(EODPROJ_SCHEMA_VERSION);
        return Ok(());
    }
    Err(BundleError::InvalidManifest(format!(
        "no migration path from schema_version {from_version}"
    )))
}
