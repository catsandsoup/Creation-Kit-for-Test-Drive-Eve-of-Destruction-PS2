//! Sandboxed WASM plugin host traits, lifecycle hooks, webhook DTOs, and
//! `.eodproj/importers/<job>/` drop-in foreign importer sandbox (`PLAT-PLUGIN-01`).

pub mod importer_sandbox;

pub use importer_sandbox::{
    stage_and_run_importer, ImporterJobReport, ImporterSandboxError, ImporterStagingManifest,
    STRIPPED_IMPORTER_API_KEYS,
};

use eod_core::StudioCommand;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("plugin `{0}` lacks required capability `{1:?}`")]
    MissingCapability(String, PluginCapability),
    #[error("plugin `{0}` execution failed: {1}")]
    ExecutionFailed(String, String),
    #[error("invalid WASM module header for plugin `{0}` (expected \\0asm magic)")]
    InvalidWasmMagic(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginCapability {
    ReadScene,
    EmitCommands,
    ValidateTrack,
    WebhookNotify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleHook {
    PreSave,
    PostSave,
    PreCook,
    PostCook,
    OnValidate,
    OnPublish,
}

/// Serializable plugin manifest shared across WASM modules and native reference plugins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub capabilities: Vec<PluginCapability>,
    pub hooks: Vec<LifecycleHook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wasm_entry: Option<String>,
}

/// Context passed into a plugin hook invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginHookContext {
    pub hook: LifecycleHook,
    pub project_name: String,
    pub active_track_id: String,
    pub entity_count: usize,
    pub chaos_count: usize,
}

/// Structured output returned by a plugin hook.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PluginHookOutput {
    pub plugin_id: String,
    pub warnings: Vec<String>,
    pub commands: Vec<StudioCommand>,
}

/// Webhook payload emitted when lifecycle hooks complete.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebhookPayload {
    pub event: LifecycleHook,
    pub project_name: String,
    pub active_track_id: String,
    pub plugin_warnings: Vec<String>,
}

/// Validates a WASM binary's 4-byte magic (`\0asm`) and version (`\x01\0\0\0`) header
/// before loading into the sandboxed runtime.
pub fn validate_wasm_module_bytes(plugin_id: &str, bytes: &[u8]) -> Result<(), PluginError> {
    if bytes.len() < 8 || &bytes[0..4] != b"\0asm" || &bytes[4..8] != b"\x01\x00\x00\x00" {
        return Err(PluginError::InvalidWasmMagic(plugin_id.to_string()));
    }
    Ok(())
}

/// Host trait implemented by WASM-backed and built-in reference plugins.
pub trait StudioPlugin: Send + Sync {
    fn manifest(&self) -> &PluginManifest;
    fn on_hook(&self, ctx: &PluginHookContext) -> Result<PluginHookOutput, PluginError>;
}

/// Sandboxed plugin host enforcing declared capabilities and hook subscriptions.
#[derive(Default)]
pub struct PluginHost {
    plugins: Vec<Box<dyn StudioPlugin>>,
    webhook_log: Vec<WebhookPayload>,
}

impl PluginHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, plugin: Box<dyn StudioPlugin>) {
        self.plugins.push(plugin);
    }

    pub fn manifests(&self) -> Vec<PluginManifest> {
        self.plugins.iter().map(|p| p.manifest().clone()).collect()
    }

    pub fn webhook_log(&self) -> &[WebhookPayload] {
        &self.webhook_log
    }

    /// Runs every registered plugin subscribed to `ctx.hook`, enforcing capabilities.
    pub fn dispatch_hook(&mut self, ctx: &PluginHookContext) -> Result<Vec<PluginHookOutput>, PluginError> {
        let mut results = Vec::new();
        let mut all_warnings = Vec::new();
        for plugin in &self.plugins {
            let m = plugin.manifest();
            if !m.hooks.contains(&ctx.hook) {
                continue;
            }
            let out = plugin.on_hook(ctx)?;
            if !out.commands.is_empty() && !m.capabilities.contains(&PluginCapability::EmitCommands) {
                return Err(PluginError::MissingCapability(
                    m.id.clone(),
                    PluginCapability::EmitCommands,
                ));
            }
            all_warnings.extend(out.warnings.iter().cloned());
            results.push(out);
        }
        self.webhook_log.push(WebhookPayload {
            event: ctx.hook,
            project_name: ctx.project_name.clone(),
            active_track_id: ctx.active_track_id.clone(),
            plugin_warnings: all_warnings,
        });
        Ok(results)
    }
}

/// Reference plugin validating Chaos layer cleanliness before publish/save.
pub struct ReferenceChaosAuditPlugin {
    manifest: PluginManifest,
}

impl Default for ReferenceChaosAuditPlugin {
    fn default() -> Self {
        Self {
            manifest: PluginManifest {
                id: "com.eod.reference.chaos_audit".into(),
                name: "Chaos Layer Audit".into(),
                version: "1.0.0".into(),
                capabilities: vec![
                    PluginCapability::ReadScene,
                    PluginCapability::ValidateTrack,
                    PluginCapability::EmitCommands,
                ],
                hooks: vec![LifecycleHook::OnValidate, LifecycleHook::OnPublish],
                wasm_entry: None,
            },
        }
    }
}

impl StudioPlugin for ReferenceChaosAuditPlugin {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    fn on_hook(&self, ctx: &PluginHookContext) -> Result<PluginHookOutput, PluginError> {
        let mut out = PluginHookOutput {
            plugin_id: self.manifest.id.clone(),
            warnings: Vec::new(),
            commands: Vec::new(),
        };
        if ctx.chaos_count > 0 {
            out.warnings.push(format!(
                "Track `{}` still has {} Chaos entity(s) before {:?}; suggesting CleanChaos",
                ctx.active_track_id, ctx.chaos_count, ctx.hook
            ));
            out.commands.push(StudioCommand::CleanChaos);
        }
        Ok(out)
    }
}
