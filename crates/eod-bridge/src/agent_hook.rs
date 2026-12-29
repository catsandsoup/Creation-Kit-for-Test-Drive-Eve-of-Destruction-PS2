//! Pure-Rust subscription CLI auto-detection, stripped-API-key subprocess runner,
//! and `.bak`-safe 1-click MCP config registration (`PLAT-AGENT-01`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

pub const STRIPPED_API_KEY_VARS: &[&str] = &[
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
];

#[derive(Debug, Error)]
pub enum AgentHookError {
    #[error("agent I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid JSON in config `{path}`: {source}")]
    InvalidConfigJson {
        path: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("config root in `{0}` must be a JSON object")]
    NonObjectConfig(String),
    #[error("agent subprocess timed out after {0}ms")]
    TimedOut(u64),
    #[error("agent subprocess exited with code {code:?}: {stderr}")]
    NonZeroExit { code: Option<i32>, stderr: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentProvider {
    Antigravity,
    ClaudeCode,
    Codex,
}

impl AgentProvider {
    pub fn cli_binary_name(self) -> &'static str {
        match self {
            Self::Antigravity => "agy",
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    /// Standard user config file path for 1-click MCP registration.
    pub fn default_mcp_config_path(self, home_dir: &Path) -> PathBuf {
        match self {
            Self::Antigravity => home_dir.join(".gemini/config/mcp_config.json"),
            Self::ClaudeCode => {
                home_dir.join("Library/Application Support/Claude/claude_desktop_config.json")
            }
            Self::Codex => home_dir.join(".codex/config.json"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedAgentProvider {
    pub provider: AgentProvider,
    pub display_name: String,
    pub binary_path: Option<PathBuf>,
    pub available: bool,
}

/// Auto-detect installed subscription agent CLIs (`agy`, `claude`, `codex`).
pub fn detect_agent_providers() -> Vec<DetectedAgentProvider> {
    let mut search_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for extra in ["/opt/homebrew/bin", "/usr/local/bin"] {
        search_dirs.push(PathBuf::from(extra));
    }
    if let Ok(home) = std::env::var("HOME") {
        search_dirs.push(PathBuf::from(&home).join(".local/bin"));
        search_dirs.push(PathBuf::from(&home).join(".cargo/bin"));
    }

    [
        AgentProvider::Antigravity,
        AgentProvider::ClaudeCode,
        AgentProvider::Codex,
    ]
    .into_iter()
    .map(|provider| {
        let bin = provider.cli_binary_name();
        let found = search_dirs
            .iter()
            .map(|d| d.join(bin))
            .find(|p| p.is_file());
        DetectedAgentProvider {
            provider,
            display_name: provider.display_name().to_string(),
            available: found.is_some(),
            binary_path: found,
        }
    })
    .collect()
}

/// Runs a subprocess with all billed API-key environment variables stripped so local
/// subscription CLIs authenticate via the user's logged-in account only.
pub fn run_stripped_api_key_subprocess(
    program: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<String, AgentHookError> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for var in STRIPPED_API_KEY_VARS {
        cmd.env_remove(var);
    }

    let mut child = cmd.spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let output = child.wait_with_output()?;
            if status.success() {
                return Ok(String::from_utf8_lossy(&output.stdout).trim().to_string());
            }
            return Err(AgentHookError::NonZeroExit {
                code: status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AgentHookError::TimedOut(timeout.as_millis() as u64));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpRegistrationResult {
    pub config_path: PathBuf,
    pub backup_path: Option<PathBuf>,
    pub server_name: String,
}

/// Safely registers `eod-creation-kit` in an MCP JSON config file, creating a `.bak`
/// copy of any pre-existing file and using atomic temp-file + rename writes.
pub fn register_mcp_server_config(
    config_path: &Path,
    mcp_binary: &Path,
    socket_path: &Path,
) -> Result<McpRegistrationResult, AgentHookError> {
    let mut root_obj: Map<String, Value> = if config_path.exists() {
        let raw = fs::read_to_string(config_path)?;
        let parsed: Value = serde_json::from_str(&raw).map_err(|source| {
            AgentHookError::InvalidConfigJson {
                path: config_path.display().to_string(),
                source,
            }
        })?;
        match parsed {
            Value::Object(map) => map,
            _ => {
                return Err(AgentHookError::NonObjectConfig(
                    config_path.display().to_string(),
                ))
            }
        }
    } else {
        Map::new()
    };

    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let backup_path = if config_path.exists() {
        let bak = PathBuf::from(format!("{}.bak", config_path.display()));
        fs::copy(config_path, &bak)?;
        Some(bak)
    } else {
        None
    };

    let servers_val = root_obj
        .entry("mcpServers".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let servers = servers_val.as_object_mut().ok_or_else(|| {
        AgentHookError::NonObjectConfig(format!("{}#mcpServers", config_path.display()))
    })?;

    servers.insert(
        "eod-creation-kit".to_string(),
        serde_json::json!({
            "command": mcp_binary.to_string_lossy(),
            "args": ["--socket", socket_path.to_string_lossy()],
        }),
    );

    let tmp_path = PathBuf::from(format!("{}.tmp", config_path.display()));
    let serialized = serde_json::to_string_pretty(&Value::Object(root_obj))
        .expect("serializing valid JSON map");
    fs::write(&tmp_path, format!("{serialized}\n"))?;
    fs::rename(&tmp_path, config_path)?;

    Ok(McpRegistrationResult {
        config_path: config_path.to_path_buf(),
        backup_path,
        server_name: "eod-creation-kit".to_string(),
    })
}
