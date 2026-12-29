//! Opt-in crash report & `k >= 3` k-anonymous telemetry library (`PLAT-DELIV-01`).
//!
//! - Both crash reports and usage metrics default strictly OFF (opt-in).
//! - Maintains a fixed 25-entry ring buffer of sanitized `StudioCommand` names.
//! - Scrubs home directories, usernames, and email-like strings before serialization.

use std::collections::VecDeque;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const COMMAND_RING_CAPACITY: usize = 25;
pub const MIN_K_ANONYMITY: u32 = 3;

#[derive(Debug, Error)]
pub enum TelemetryError {
    #[error("telemetry I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("telemetry JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("telemetry upload blocked: user has not opted in")]
    ConsentDisabled,
    #[error("telemetry upload blocked: k-anonymity cohort {0} is below minimum {MIN_K_ANONYMITY}")]
    CohortBelowKAnonymity(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryConsent {
    pub crash_reports_enabled: bool,
    pub usage_metrics_enabled: bool,
    pub k_anonymity_min: u32,
}

impl Default for TelemetryConsent {
    fn default() -> Self {
        Self {
            crash_reports_enabled: false,
            usage_metrics_enabled: false,
            k_anonymity_min: MIN_K_ANONYMITY,
        }
    }
}

pub fn load_consent(path: &Path) -> Result<TelemetryConsent, TelemetryError> {
    if !path.exists() {
        return Ok(TelemetryConsent::default());
    }
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn save_consent(path: &Path, consent: &TelemetryConsent) -> Result<(), TelemetryError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(consent)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandBreadcrumb {
    pub command_name: String,
    pub unix_s: u64,
}

/// Fixed 25-entry ring buffer of recent `StudioCommand` names (zero user paths or PII).
#[derive(Debug, Clone, Default)]
pub struct CommandRingBuffer {
    entries: VecDeque<CommandBreadcrumb>,
}

impl CommandRingBuffer {
    pub fn push(&mut self, command_name: impl Into<String>, unix_s: u64) {
        if self.entries.len() >= COMMAND_RING_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(CommandBreadcrumb {
            command_name: scrub_pii(&command_name.into()),
            unix_s,
        });
    }

    pub fn snapshot(&self) -> Vec<CommandBreadcrumb> {
        self.entries.iter().cloned().collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrashReportEnvelope {
    pub app_version: String,
    pub os_arch: String,
    pub panic_summary: String,
    pub last_25_commands: Vec<CommandBreadcrumb>,
}

impl CrashReportEnvelope {
    pub fn build(
        app_version: &str,
        os_arch: &str,
        panic_summary: &str,
        ring: &CommandRingBuffer,
    ) -> Self {
        Self {
            app_version: app_version.to_string(),
            os_arch: os_arch.to_string(),
            panic_summary: scrub_pii(panic_summary),
            last_25_commands: ring.snapshot(),
        }
    }
}

/// Prepares a crash report JSON payload ONLY if `consent.crash_reports_enabled` is true.
pub fn prepare_crash_upload_payload(
    consent: &TelemetryConsent,
    envelope: &CrashReportEnvelope,
) -> Result<String, TelemetryError> {
    if !consent.crash_reports_enabled {
        return Err(TelemetryError::ConsentDisabled);
    }
    Ok(serde_json::to_string_pretty(envelope)?)
}

/// Prepares an anonymous usage metric payload ONLY if opt-in is enabled AND cohort >= 3.
pub fn prepare_metric_payload(
    consent: &TelemetryConsent,
    metric_name: &str,
    cohort_size: u32,
) -> Result<String, TelemetryError> {
    if !consent.usage_metrics_enabled {
        return Err(TelemetryError::ConsentDisabled);
    }
    let min_k = consent.k_anonymity_min.max(MIN_K_ANONYMITY);
    if cohort_size < min_k {
        return Err(TelemetryError::CohortBelowKAnonymity(cohort_size));
    }
    Ok(serde_json::to_string_pretty(&serde_json::json!({
        "metric": scrub_pii(metric_name),
        "cohort_size": cohort_size,
    }))?)
}

/// Scrubs macOS/Linux/Windows home directory paths and email addresses from diagnostic text.
pub fn scrub_pii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for token in input.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        if token.contains("/Users/") || token.contains("/home/") || token.contains("C:\\Users\\") {
            out.push_str("<redacted_path>");
        } else if token.contains('@') && token.contains('.') {
            out.push_str("<redacted_email>");
        } else {
            out.push_str(token);
        }
    }
    out
}
