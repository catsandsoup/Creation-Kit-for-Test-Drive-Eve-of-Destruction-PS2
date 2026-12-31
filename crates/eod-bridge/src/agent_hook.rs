//! Finds the assistant programs on this computer (`PLAT-AGENT-01`). They run with the person's own
//! sign-in: keys that would bill an account separately are never passed on.

use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentProvider {
    ClaudeCode,
    Codex,
    Antigravity,
}

impl AgentProvider {
    pub const ALL: [Self; 3] = [Self::ClaudeCode, Self::Codex, Self::Antigravity];

    pub fn program(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "agy",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    /// Antigravity has no way to answer inside another app; it can only connect from its own.
    pub fn chats_here(self) -> bool {
        self != Self::Antigravity
    }
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Where programs live that a Finder/Explorer-started app does not find by itself.
fn program_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    #[cfg(unix)]
    dirs.extend(
        ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"]
            .map(PathBuf::from),
    );
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            dirs.push(appdata.join("npm"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            dirs.extend([
                local.join("Programs/Antigravity/bin"),
                local.join("Programs/claude"),
                local.join("Microsoft/WinGet/Links"),
            ]);
        }
        if let Some(sys) = std::env::var_os("SystemRoot").map(PathBuf::from) {
            dirs.push(sys.join("System32"));
            dirs.push(sys);
        }
    }
    if let Some(home) = user_home_dir() {
        dirs.extend(
            [".local/bin", ".claude/local", ".cargo/bin", ".npm-global/bin", ".volta/bin", ".bun/bin"]
                .map(|d| home.join(d)),
        );
        let nodes = std::fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten();
        dirs.extend(nodes.map(|n| n.path().join("bin")));
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| d.is_absolute() && seen.insert(d.clone()));
    dirs
}

pub fn find_program(provider: AgentProvider) -> Option<PathBuf> {
    let stem = provider.program();
    #[cfg(windows)]
    let candidates: [&str; 4] = ["exe", "cmd", "bat", ""];
    #[cfg(not(windows))]
    let candidates: [&str; 1] = [""];

    for dir in program_dirs() {
        for ext in candidates {
            let file_name = if ext.is_empty() {
                stem.to_string()
            } else {
                format!("{stem}.{ext}")
            };
            let full = dir.join(file_name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn is_private(name: &str) -> bool {
    const FAMILIES: [&str; 6] = [
        "ANTHROPIC_",
        "OPENAI_",
        "GEMINI_",
        "GOOGLE_API",
        "CLAUDE_CODE_",
        "CODEX_API",
    ];
    name == "CLAUDECODE" || FAMILIES.iter().any(|f| name.starts_with(f))
}

/// The program with its own sign-in only, and with the folders it needs to find its helpers.
pub fn assistant_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os().filter(|(n, _)| is_private(&n.to_string_lossy())) {
        command.env_remove(name);
    }
    let own = program.parent().map(Path::to_path_buf);
    let default_path = if cfg!(windows) {
        r"C:\Windows\System32;C:\Windows"
    } else {
        "/usr/bin:/bin"
    };
    let path = std::env::join_paths(own.into_iter().chain(program_dirs()))
        .unwrap_or_else(|_| OsString::from(default_path));
    command.env("PATH", path);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_cost_extra_are_never_passed_on() {
        for name in [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "OPENAI_API_KEY",
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "CLAUDECODE",
        ] {
            assert!(is_private(name), "{name}");
        }
        assert!(!is_private("HOME") && !is_private("PATH") && !is_private("CLAUDE_CONFIG_DIR"));
        std::env::set_var("ANTHROPIC_API_KEY", "must-not-leak");
        #[cfg(unix)]
        let seen = assistant_command(Path::new("/usr/bin/env")).output().unwrap();
        #[cfg(windows)]
        let seen = {
            let mut c = assistant_command(Path::new("cmd.exe"));
            c.args(["/C", "set"]);
            c.output().unwrap()
        };
        let seen = String::from_utf8_lossy(&seen.stdout).into_owned();
        assert!(
            seen.to_ascii_uppercase().contains("PATH=") && !seen.contains("must-not-leak"),
            "{seen}"
        );
    }
}
