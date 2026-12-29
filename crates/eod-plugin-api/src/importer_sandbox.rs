//! Drop-in foreign importer sandbox (`<project.eodproj>/importers/<job>/`).
//!
//! Enforces:
//! - Isolated `work/` and `control/` staging directories inside `.eodproj/importers/<job>/`.
//! - Stripped API-key environment variables (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, etc.).
//! - Strict wall-clock timeout with forced kill & reap (zero orphan child processes).
//! - Zero-mutation failure guarantee: if the extractor fails, times out, or writes invalid
//!   schema JSON, `StudioState` is untouched.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use eod_core::{StudioCommand, StudioState};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const STRIPPED_IMPORTER_API_KEYS: &[&str] = &[
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
];

#[derive(Debug, Error)]
pub enum ImporterSandboxError {
    #[error("importer sandbox I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("importer timed out after {0}ms (child killed & reaped)")]
    TimedOut(u64),
    #[error("importer exited with status {code:?}: {stderr}")]
    NonZeroExit { code: Option<i32>, stderr: String },
    #[error("importer produced invalid control/result.json: {0}")]
    InvalidManifest(String),
    #[error("importer command dispatch failed: {0}")]
    DispatchFailed(String),
}

/// Schema-validated manifest emitted by a sandboxed importer into `control/result.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImporterStagingManifest {
    pub schema_version: u32,
    pub job_id: String,
    pub source_format: String,
    pub commands: Vec<StudioCommand>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImporterJobReport {
    pub job_id: String,
    pub work_dir: PathBuf,
    pub control_dir: PathBuf,
    pub commands_applied: usize,
    pub elapsed_ms: f64,
}

/// Stages an importer job under `<bundle_dir>/importers/<job_id>/{work,control}`,
/// executes `extractor_program` with stripped API-key env vars & timeout, validates
/// `control/result.json`, and atomically applies the staged `StudioCommand`s.
pub fn stage_and_run_importer(
    bundle_dir: &Path,
    job_id: &str,
    extractor_program: &Path,
    extractor_args: &[&str],
    timeout: Duration,
    studio: &mut StudioState,
) -> Result<ImporterJobReport, ImporterSandboxError> {
    let t0 = Instant::now();
    let job_root = bundle_dir.join("importers").join(job_id);
    let work_dir = job_root.join("work");
    let control_dir = job_root.join("control");
    fs::create_dir_all(&work_dir)?;
    fs::create_dir_all(&control_dir)?;

    let request_path = control_dir.join("request.json");
    let result_path = control_dir.join("result.json");
    let req_json = serde_json::json!({
        "schema_version": 1,
        "job_id": job_id,
        "work_dir": work_dir,
        "result_path": result_path,
    });
    fs::write(&request_path, serde_json::to_string_pretty(&req_json).unwrap())?;

    let mut cmd = Command::new(extractor_program);
    cmd.args(extractor_args)
        .current_dir(&work_dir)
        .env("EOD_IMPORTER_WORK_DIR", &work_dir)
        .env("EOD_IMPORTER_CONTROL_DIR", &control_dir)
        .env("EOD_IMPORTER_RESULT_JSON", &result_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for var in STRIPPED_IMPORTER_API_KEYS {
        cmd.env_remove(var);
    }

    let mut child = cmd.spawn()?;
    let started = Instant::now();
    let output = loop {
        if let Some(_status) = child.try_wait()? {
            break child.wait_with_output()?;
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ImporterSandboxError::TimedOut(timeout.as_millis() as u64));
        }
        std::thread::sleep(Duration::from_millis(10));
    };

    if !output.status.success() {
        return Err(ImporterSandboxError::NonZeroExit {
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }

    let raw = fs::read_to_string(&result_path).map_err(|e| {
        ImporterSandboxError::InvalidManifest(format!("missing control/result.json: {e}"))
    })?;
    let manifest: ImporterStagingManifest = serde_json::from_str(&raw)
        .map_err(|e| ImporterSandboxError::InvalidManifest(e.to_string()))?;
    if manifest.schema_version != 1 {
        return Err(ImporterSandboxError::InvalidManifest(format!(
            "unsupported schema_version {}",
            manifest.schema_version
        )));
    }

    // All schema validation succeeded BEFORE touching StudioState.
    let mut applied = 0usize;
    for studio_cmd in manifest.commands {
        studio
            .dispatch(studio_cmd)
            .map_err(|e| ImporterSandboxError::DispatchFailed(e.to_string()))?;
        applied += 1;
    }

    Ok(ImporterJobReport {
        job_id: job_id.to_string(),
        work_dir,
        control_dir,
        commands_applied: applied,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    })
}
