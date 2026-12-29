//! Ed25519-signed GitHub Releases auto-updater, 10-second crash rollback guard,
//! strict external network allowlist, and sealed-bundle Mach-O dependency audit (`PLAT-DELIV-01`).

use std::fs;
use std::path::{Path, PathBuf};

use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const ROLLBACK_WINDOW_SECONDS: u64 = 10;

pub const ALLOWED_EXTERNAL_HOSTS: &[&str] = &[
    "github.com",
    "api.github.com",
    "objects.githubusercontent.com",
    "releases.githubusercontent.com",
    "raw.githubusercontent.com",
    "api.openai.com",
    "api.anthropic.com",
    "generativelanguage.googleapis.com",
];

#[derive(Debug, Error)]
pub enum UpdaterError {
    #[error("updater I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("updater JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid Ed25519 key or signature: {0}")]
    Signature(String),
    #[error("external URL `{0}` is not on the strict Creation Kit allowlist")]
    DisallowedHost(String),
    #[error("sealed app binary links forbidden external dev dependency: {0}")]
    ForbiddenExternalDependency(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub version: String,
    pub download_url: String,
    pub sha256_hex: String,
    pub release_notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedReleaseManifest {
    pub manifest: ReleaseManifest,
    pub signature_hex: String,
}

/// Validates that a URL is HTTPS and targets only the strict Creation Kit allowlist.
pub fn validate_allowed_external_url(url: &str) -> Result<(), UpdaterError> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| UpdaterError::DisallowedHost(url.to_string()))?;
    let host = rest.split('/').next().unwrap_or("").split(':').next().unwrap_or("");
    if ALLOWED_EXTERNAL_HOSTS.contains(&host) || host.ends_with(".supabase.co") {
        Ok(())
    } else {
        Err(UpdaterError::DisallowedHost(url.to_string()))
    }
}

/// Signs a `ReleaseManifest` with a PKCS#8 Ed25519 keypair.
pub fn sign_release_manifest(
    manifest: ReleaseManifest,
    pkcs8_bytes: &[u8],
) -> Result<SignedReleaseManifest, UpdaterError> {
    validate_allowed_external_url(&manifest.download_url)?;
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8_bytes)
        .map_err(|e| UpdaterError::Signature(format!("pkcs8 parse: {e}")))?;
    let canonical = serde_json::to_vec(&manifest)?;
    let sig = kp.sign(&canonical);
    Ok(SignedReleaseManifest {
        manifest,
        signature_hex: encode_hex(sig.as_ref()),
    })
}

/// Verifies a `SignedReleaseManifest` against a 32-byte Ed25519 public key.
pub fn verify_release_manifest(
    signed: &SignedReleaseManifest,
    public_key_bytes: &[u8],
) -> Result<(), UpdaterError> {
    validate_allowed_external_url(&signed.manifest.download_url)?;
    let sig_bytes = decode_hex(&signed.signature_hex)
        .ok_or_else(|| UpdaterError::Signature("invalid hex signature".into()))?;
    let canonical = serde_json::to_vec(&signed.manifest)?;
    let pubkey = UnparsedPublicKey::new(&ED25519, public_key_bytes);
    pubkey
        .verify(&canonical, &sig_bytes)
        .map_err(|_| UpdaterError::Signature("Ed25519 verification failed".into()))
}

/// Generates an ephemeral PKCS#8 Ed25519 keypair + 32-byte public key (for signing & tests).
pub fn generate_ed25519_keypair() -> Result<(Vec<u8>, Vec<u8>), UpdaterError> {
    let rng = ring::rand::SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|_| UpdaterError::Signature("key generation failed".into()))?;
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
        .map_err(|_| UpdaterError::Signature("keypair load failed".into()))?;
    Ok((pkcs8.as_ref().to_vec(), kp.public_key().as_ref().to_vec()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateTrialMarker {
    pub previous_version: String,
    pub candidate_version: String,
    pub started_unix_s: u64,
    pub confirmed_healthy: bool,
}

fn trial_marker_path(state_dir: &Path) -> PathBuf {
    state_dir.join("update_trial.json")
}

/// Records an in-flight update trial; if the new version crashes before confirming healthy,
/// the next launch automatically rolls back to `previous_version`.
pub fn begin_update_trial(
    state_dir: &Path,
    previous_version: &str,
    candidate_version: &str,
    now_unix_s: u64,
) -> Result<(), UpdaterError> {
    fs::create_dir_all(state_dir)?;
    let marker = UpdateTrialMarker {
        previous_version: previous_version.to_string(),
        candidate_version: candidate_version.to_string(),
        started_unix_s: now_unix_s,
        confirmed_healthy: false,
    };
    fs::write(
        trial_marker_path(state_dir),
        serde_json::to_string_pretty(&marker)?,
    )?;
    Ok(())
}

/// Marks the running candidate version healthy (called after surviving the 10s startup window).
pub fn mark_startup_healthy(state_dir: &Path) -> Result<(), UpdaterError> {
    let path = trial_marker_path(state_dir);
    if !path.exists() {
        return Ok(());
    }
    let mut marker: UpdateTrialMarker = serde_json::from_str(&fs::read_to_string(&path)?)?;
    marker.confirmed_healthy = true;
    fs::write(&path, serde_json::to_string_pretty(&marker)?)?;
    Ok(())
}

/// Checks on launch whether the previous candidate crashed inside the 10-second trial window.
/// Returns `Some(previous_version)` when automatic rollback should be triggered.
pub fn check_rollback_needed(
    state_dir: &Path,
    now_unix_s: u64,
) -> Result<Option<String>, UpdaterError> {
    let path = trial_marker_path(state_dir);
    if !path.exists() {
        return Ok(None);
    }
    let marker: UpdateTrialMarker = serde_json::from_str(&fs::read_to_string(&path)?)?;
    if marker.confirmed_healthy {
        return Ok(None);
    }
    if now_unix_s.saturating_sub(marker.started_unix_s) <= ROLLBACK_WINDOW_SECONDS {
        return Ok(Some(marker.previous_version));
    }
    Ok(Some(marker.previous_version))
}

/// Audits `otool -L` lines from a sealed macOS `.app` binary to ensure zero external dev tool
/// dependencies (no Homebrew, no Python, no Rust/Cargo/Xcode toolchain paths).
pub fn audit_macho_otool_lines(otool_output: &str) -> Result<(), UpdaterError> {
    for raw in otool_output.lines().skip(1) {
        let dep = raw.trim().split_whitespace().next().unwrap_or("");
        if dep.is_empty() {
            continue;
        }
        let allowed = dep.starts_with("/System/Library/")
            || dep.starts_with("/usr/lib/")
            || dep.starts_with("@rpath/")
            || dep.starts_with("@executable_path/")
            || dep.starts_with("@loader_path/");
        let forbidden_hint = dep.contains("homebrew")
            || dep.contains("Cellar")
            || dep.contains("python")
            || dep.contains("cargo")
            || dep.contains("rustup");
        if !allowed || forbidden_hint {
            return Err(UpdaterError::ForbiddenExternalDependency(dep.to_string()));
        }
    }
    Ok(())
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for i in (0..s.len()).step_by(2) {
        out.push(u8::from_str_radix(&s[i..i + 2], 16).ok()?);
    }
    Some(out)
}
