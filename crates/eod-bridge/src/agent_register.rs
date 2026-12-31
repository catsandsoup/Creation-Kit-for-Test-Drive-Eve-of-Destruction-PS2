//! Connects the person's own assistant apps to the editor by adding one entry to their settings,
//! after keeping a copy of the file (`PLAT-AGENT-01`).

use crate::agent_hook::AgentProvider;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{value, Array, DocumentMut, Item, Table};

const SERVER: &str = "eod-creation-kit";

/// The settings file that lists an app's tools, under `home`.
pub fn settings_file(provider: AgentProvider, home: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    let rel = match provider {
        AgentProvider::ClaudeCode => "AppData/Roaming/Claude/claude_desktop_config.json",
        AgentProvider::Codex => ".codex/config.toml",
        AgentProvider::Antigravity => ".gemini/config/mcp_config.json",
    };
    #[cfg(not(target_os = "windows"))]
    let rel = match provider {
        AgentProvider::ClaudeCode => "Library/Application Support/Claude/claude_desktop_config.json",
        AgentProvider::Codex => ".codex/config.toml",
        AgentProvider::Antigravity => ".gemini/config/mcp_config.json",
    };
    home.join(rel)
}

/// Whether the app's settings already name this helper.
pub fn is_connected(provider: AgentProvider, home: &Path, helper: &Path) -> bool {
    let text = fs::read_to_string(settings_file(provider, home)).unwrap_or_default();
    with_helper(provider, &text, helper).is_ok_and(|new| new.is_none())
}

/// Adds the helper to an app's settings. Everything else in the file stays as it was, and a copy of
/// the old file is left beside it. Returns that copy, if there was a file and it changed.
pub fn connect(provider: AgentProvider, home: &Path, helper: &Path) -> Result<Option<PathBuf>, String> {
    let file = settings_file(provider, home);
    let at = |e: std::io::Error| format!("{}: {e}", file.display());
    let old = match fs::read_to_string(&file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(at(e)),
    };
    let new = with_helper(provider, old.as_deref().unwrap_or_default(), helper)
        .map_err(|why| format!("{} was left alone: {why}", file.display()))?;
    let Some(new) = new else { return Ok(None) };
    fs::create_dir_all(file.parent().unwrap_or(home)).map_err(at)?;
    let beside = |ending: &str| PathBuf::from(format!("{}.{ending}", file.display()));
    let copy = old.is_some().then(|| beside("bak"));
    if let Some(copy) = &copy {
        fs::copy(&file, copy).map_err(at)?;
    }
    // Written aside first, so the app never reads half a file. The settings may hold secrets.
    let part = beside("part");
    fs::write(&part, new).map_err(at)?;
    if let Ok(meta) = fs::metadata(&file) {
        fs::set_permissions(&part, meta.permissions()).map_err(at)?;
    }
    fs::rename(&part, &file).map_err(at)?;
    Ok(copy)
}

/// The settings with the helper in them, or `None` when it is there already.
fn with_helper(provider: AgentProvider, text: &str, helper: &Path) -> Result<Option<String>, String> {
    let helper = helper.to_string_lossy().into_owned();
    if provider == AgentProvider::Codex {
        let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.message().to_string())?;
        let servers = doc.entry("mcp_servers").or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        let servers = servers.as_table_like_mut().ok_or("mcp_servers is not a table")?;
        if servers.get(SERVER).and_then(|s| s.get("command")).and_then(Item::as_str) == Some(helper.as_str()) {
            return Ok(None);
        }
        let mut entry = Table::new();
        entry["command"] = value(helper);
        entry["args"] = value(Array::new());
        servers.insert(SERVER, Item::Table(entry));
        return Ok(Some(doc.to_string()));
    }
    let mut root: Map<String, Value> = if text.trim().is_empty() {
        Map::new()
    } else {
        serde_json::from_str(text).map_err(|e| format!("it cannot be read ({e})"))?
    };
    let servers = root.entry("mcpServers").or_insert_with(|| json!({}));
    let servers = servers.as_object_mut().ok_or("mcpServers is not a list of tools")?;
    if servers.get(SERVER).and_then(|s| s["command"].as_str()) == Some(helper.as_str()) {
        return Ok(None);
    }
    servers.insert(SERVER.into(), json!({"command": helper, "args": []}));
    let text = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    Ok(Some(text + "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELPER: &str = "/Applications/EOD Creation Kit.app/Contents/MacOS/eod-kit-mcp";

    fn home_with(provider: AgentProvider, text: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let file = settings_file(provider, home.path());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
        home
    }

    #[test]
    fn connecting_keeps_everything_else_and_a_copy() {
        let helper = Path::new(HELPER);
        let claude = r#"{"theme":"dark","mcpServers":{"mine":{"command":"/bin/true"}}}"#;
        let codex = "# my notes\nmodel = \"x\"\n\n[mcp_servers.mine]\ncommand = \"/bin/true\"\n";
        for (provider, text) in [(AgentProvider::ClaudeCode, claude), (AgentProvider::Codex, codex)] {
            let home = home_with(provider, text);
            assert!(!is_connected(provider, home.path(), helper));
            let copy = connect(provider, home.path(), helper).unwrap().unwrap();
            assert_eq!(fs::read_to_string(copy).unwrap(), text);
            let now = fs::read_to_string(settings_file(provider, home.path())).unwrap();
            assert!(now.contains("/bin/true") && now.contains(HELPER), "{now}");
            assert!(now.contains("dark") || now.contains("# my notes\nmodel = \"x\""), "{now}");
            assert!(is_connected(provider, home.path(), helper));
            assert_eq!(connect(provider, home.path(), helper), Ok(None), "a second time changes nothing");
        }
    }

    #[test]
    fn connecting_an_app_without_settings_makes_them() {
        let home = tempfile::tempdir().unwrap();
        for provider in AgentProvider::ALL {
            assert_eq!(connect(provider, home.path(), Path::new(HELPER)), Ok(None));
            assert!(is_connected(provider, home.path(), Path::new(HELPER)));
        }
    }

    #[test]
    fn negative_damaged_settings_are_left_alone() {
        let bad = [
            (AgentProvider::ClaudeCode, "{not json"),
            (AgentProvider::ClaudeCode, r#"{"mcpServers":3}"#),
            (AgentProvider::Codex, "[mcp_servers\n"),
            (AgentProvider::Codex, "mcp_servers = 3\n"),
        ];
        for (provider, text) in bad {
            let home = home_with(provider, text);
            let why = connect(provider, home.path(), Path::new(HELPER)).unwrap_err();
            assert!(why.contains("left alone"), "{why}");
            assert_eq!(fs::read_to_string(settings_file(provider, home.path())).unwrap(), text);
        }
    }
}
