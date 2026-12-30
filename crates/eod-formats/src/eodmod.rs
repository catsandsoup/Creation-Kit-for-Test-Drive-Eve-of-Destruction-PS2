//! `.eodmod` Schema 2 USTAR Packager, Manifest Validator & Workshop Pre-Upload Guards
//! matching `reference/eod_contracts/mod_types.h` (`WF2-PUBLISH-01`).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const MOD_MANIFEST_SCHEMA: u32 = 2;
pub const MAX_MOD_FILES: usize = 100_000;
pub const MAX_MOD_TOTAL_BYTES: u64 = 8u64 << 30;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EodModError {
    #[error("I/O error: {0}")]
    Io(String),
    #[error("JSON error: {0}")]
    Json(String),
    #[error("invalid mod manifest: {0}")]
    InvalidManifest(String),
    #[error("workshop upload requires GitHub Device Flow OAuth authentication")]
    UnauthenticatedWorkshopUpload,
    #[error("copyrighted retail disc asset `{0}` cannot be bundled — use SHA-256 `retail_refs` only")]
    BundledRetailDiscAsset(String),
    #[error("invalid USTAR archive: {0}")]
    InvalidArchive(String),
}

impl From<std::io::Error> for EodModError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModKind {
    Track,
    Car,
    Skin,
    Mode,
    Gameplay,
    Texture,
    Music,
    Audio,
    Interface,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModFileEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModManifest {
    pub schema: u32,
    pub id: String,
    pub version: u32,
    pub kind: ModKind,
    pub title: String,
    pub author: String,
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub game_min: String,
    #[serde(default)]
    pub depends: Vec<String>,
    #[serde(default)]
    pub retail_refs: Vec<String>,
    pub files: Vec<ModFileEntry>,
    #[serde(default)]
    pub has_preview: bool,
}

pub fn is_mod_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_safe_content_path(p: &str) -> bool {
    if p.is_empty() || p.starts_with('/') || p.ends_with('/') {
        return false;
    }
    if p.contains('\\') || p.contains(':') || p.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return false;
    }
    if p.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return false;
    }
    true
}

pub fn is_forbidden_retail_disc_file(path: &str) -> bool {
    let upper = path.to_ascii_uppercase();
    upper.ends_with(".TRK")
        || upper.ends_with(".RES")
        || upper.ends_with(".CAR")
        || upper.ends_with(".ISO")
        || upper.contains("SLUS_209.10")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Validates every invariant from `reference/eod_contracts/mod_types.h` plus retail copyright guard.
pub fn validate_mod_manifest(m: &ModManifest) -> Result<(), EodModError> {
    if m.schema != MOD_MANIFEST_SCHEMA {
        return Err(EodModError::InvalidManifest(format!("expected schema 2, got {}", m.schema)));
    }
    if !is_mod_id(&m.id) {
        return Err(EodModError::InvalidManifest("id must be 32 lowercase hex chars".into()));
    }
    if m.version == 0 {
        return Err(EodModError::InvalidManifest("version must be >= 1".into()));
    }
    if m.files.len() > MAX_MOD_FILES {
        return Err(EodModError::InvalidManifest("file count exceeds limit".into()));
    }
    for r in &m.retail_refs {
        if !is_sha256_hex(r) {
            return Err(EodModError::InvalidManifest(format!("invalid retail_ref sha256 `{r}`")));
        }
    }
    let mut seen = HashSet::new();
    let mut total_bytes = 0u64;
    for f in &m.files {
        if !is_safe_content_path(&f.path) {
            return Err(EodModError::InvalidManifest(format!("unsafe content path `{}`", f.path)));
        }
        if is_forbidden_retail_disc_file(&f.path) {
            return Err(EodModError::BundledRetailDiscAsset(f.path.clone()));
        }
        if !is_sha256_hex(&f.sha256) {
            return Err(EodModError::InvalidManifest(format!("invalid sha256 for `{}`", f.path)));
        }
        if !seen.insert(f.path.to_ascii_lowercase()) {
            return Err(EodModError::InvalidManifest(format!("duplicate path `{}`", f.path)));
        }
        total_bytes = total_bytes.saturating_add(f.size);
    }
    if total_bytes > MAX_MOD_TOTAL_BYTES {
        return Err(EodModError::InvalidManifest("total package size exceeds 8 GiB".into()));
    }
    Ok(())
}

/// Validates pre-upload Workshop submission gate (GitHub Device Flow OAuth + zero retail assets).
pub fn validate_workshop_submission(
    manifest: &ModManifest,
    github_oauth_token: Option<&str>,
) -> Result<(), EodModError> {
    let token_ok = github_oauth_token.is_some_and(|t| !t.trim().is_empty());
    if !token_ok {
        return Err(EodModError::UnauthenticatedWorkshopUpload);
    }
    validate_mod_manifest(manifest)
}

/// Packages `manifest` + `content_files` (and optional `preview_png`) into a POSIX USTAR `.eodmod`.
pub fn write_eodmod_ustar(
    out_path: &Path,
    manifest: &ModManifest,
    content_files: &[(String, Vec<u8>)],
    preview_png: Option<&[u8]>,
) -> Result<(), EodModError> {
    validate_mod_manifest(manifest)?;
    let mut tar = Vec::new();
    let manifest_json = serde_json::to_vec_pretty(manifest).map_err(|e| EodModError::Json(e.to_string()))?;
    append_ustar_entry(&mut tar, "mod.json", &manifest_json)?;
    if let Some(png) = preview_png {
        append_ustar_entry(&mut tar, "preview.png", png)?;
    }
    for (rel, data) in content_files {
        if is_forbidden_retail_disc_file(rel) {
            return Err(EodModError::BundledRetailDiscAsset(rel.clone()));
        }
        append_ustar_entry(&mut tar, &format!("content/{rel}"), data)?;
    }
    tar.resize(tar.len() + 1024, 0); // two 512-byte EOF zero blocks
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_path, tar)?;
    Ok(())
}

/// Reads and verifies `mod.json` and all content file SHA-256 hashes from a `.eodmod` USTAR archive.
pub fn read_and_verify_eodmod_ustar(path: &Path) -> Result<ModManifest, EodModError> {
    let bytes = fs::read(path)?;
    let mut off = 0usize;
    let mut manifest: Option<ModManifest> = None;
    let mut hashes: std::collections::HashMap<String, (String, u64)> = std::collections::HashMap::new();

    while off + 512 <= bytes.len() {
        let hdr = &bytes[off..off + 512];
        if hdr.iter().all(|&b| b == 0) {
            break;
        }
        let name_end = hdr[..100].iter().position(|&b| b == 0).unwrap_or(100);
        let name = std::str::from_utf8(&hdr[..name_end])
            .map_err(|_| EodModError::InvalidArchive("non-UTF-8 tar entry name".into()))?;
        let size_str = std::str::from_utf8(&hdr[124..136])
            .map_err(|_| EodModError::InvalidArchive("invalid tar size field".into()))?
            .trim_matches(|c: char| c == '\0' || c == ' ');
        let size = u64::from_str_radix(size_str, 8)
            .map_err(|_| EodModError::InvalidArchive(format!("bad octal size `{size_str}`")))? as usize;
        off += 512;
        if off + size > bytes.len() {
            return Err(EodModError::InvalidArchive("truncated tar entry data".into()));
        }
        let data = &bytes[off..off + size];
        if name == "mod.json" {
            let m: ModManifest = serde_json::from_slice(data)
                .map_err(|e| EodModError::Json(e.to_string()))?;
            manifest = Some(m);
        } else if let Some(rel) = name.strip_prefix("content/") {
            hashes.insert(rel.to_string(), (sha256_hex(data), size as u64));
        }
        off += size.div_ceil(512) * 512;
    }

    let m = manifest.ok_or_else(|| EodModError::InvalidArchive("missing mod.json".into()))?;
    validate_mod_manifest(&m)?;
    for f in &m.files {
        let (actual_hash, actual_size) = hashes
            .get(&f.path)
            .ok_or_else(|| EodModError::InvalidArchive(format!("missing content/{}", f.path)))?;
        if actual_hash != &f.sha256 || *actual_size != f.size {
            return Err(EodModError::InvalidArchive(format!("SHA-256 mismatch for {}", f.path)));
        }
    }
    Ok(m)
}

fn append_ustar_entry(tar: &mut Vec<u8>, name: &str, data: &[u8]) -> Result<(), EodModError> {
    if name.len() >= 100 {
        return Err(EodModError::InvalidArchive(format!("tar path too long: `{name}`")));
    }
    let mut hdr = [0u8; 512];
    hdr[..name.len()].copy_from_slice(name.as_bytes());
    hdr[100..108].copy_from_slice(b"0000644\0");
    hdr[108..116].copy_from_slice(b"0000000\0");
    hdr[116..124].copy_from_slice(b"0000000\0");
    let size_oct = format!("{:011o}\0", data.len());
    hdr[124..136].copy_from_slice(size_oct.as_bytes());
    hdr[136..148].copy_from_slice(b"00000000000\0");
    hdr[148..156].fill(b' ');
    hdr[156] = b'0';
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");
    let cksum: u32 = hdr.iter().map(|&b| b as u32).sum();
    let cksum_oct = format!("{cksum:06o}\0 ");
    hdr[148..156].copy_from_slice(cksum_oct.as_bytes());

    tar.extend_from_slice(&hdr);
    tar.extend_from_slice(data);
    let pad = (512 - (data.len() % 512)) % 512;
    tar.resize(tar.len() + pad, 0);
    Ok(())
}
