//! Runs `claude` or `codex` for one request and reads what it says while it says it.

use crate::agent_hook::{assistant_command, AgentProvider};
use crate::agent_tools::GUIDE;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

pub(crate) struct Request {
    pub provider: AgentProvider,
    pub program: PathBuf,
    /// The bundled `eod-kit-mcp`.
    pub helper: PathBuf,
    pub socket: PathBuf,
    /// The only folder the assistant may write to.
    pub folder: PathBuf,
    pub prompt: String,
    /// Continues this talk.
    pub session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    Session(String),
    Words(String),
    Paragraph,
    Failed(String),
}

impl Request {
    fn command(&self) -> Command {
        let mut c = assistant_command(&self.program);
        let (helper, socket) = (self.helper.to_string_lossy(), self.socket.to_string_lossy());
        match self.provider {
            AgentProvider::Codex => {
                c.args(["exec", "--json", "--skip-git-repo-check", "-s", "workspace-write", "-C"]).arg(&self.folder);
                c.args(["-c", &format!("mcp_servers.eod.command={}", json!(helper))]);
                c.args(["-c", &format!("mcp_servers.eod.args={}", json!(["--socket", socket]))]);
                c.arg("-");
            }
            _ => {
                let tools = json!({"mcpServers": {"eod": {"command": helper, "args": ["--socket", socket]}}});
                let private = ["~/Documents", "~/Downloads", "~/Desktop", "~/Pictures", "~/Movies", "~/Music", "~/.ssh", "~/Library/Keychains"];
                let rules = json!({
                    "sandbox": {
                        "enabled": true, "autoAllowBashIfSandboxed": true, "allowUnsandboxedCommands": false,
                        "filesystem": {"denyRead": private},
                    }
                });
                c.args(["-p", "--verbose", "--output-format", "stream-json", "--include-partial-messages", "--strict-mcp-config"]);
                c.args(["--mcp-config", &tools.to_string(), "--settings", &rules.to_string(), "--setting-sources", ""]);
                c.args(["--tools", "Bash,Read,Write,Edit,Glob,Grep", "--allowedTools", "mcp__eod", "--permission-mode", "acceptEdits"]);
                c.args(["--append-system-prompt", GUIDE]);
                if let Some(session) = &self.session {
                    c.args(["--resume", session]);
                }
                // The tools are few enough to be known from the start.
                c.env("ENABLE_TOOL_SEARCH", "false");
            }
        }
        c.current_dir(&self.folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // A group of its own, so that stopping also reaches everything it started.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            c.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NEW_PROCESS_GROUP (0x0000_0200) | CREATE_NO_WINDOW (0x0800_0000)
            c.creation_flags(0x0000_0200 | 0x0800_0000);
        }
        c
    }

    pub fn start(&self) -> Result<Child, String> {
        let name = self.provider.display_name();
        let mut child = self.command().spawn().map_err(|e| format!("{name} could not start: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("no way to talk to the assistant")?;
        let prompt = self.prompt.clone();
        std::thread::spawn(move || stdin.write_all(prompt.as_bytes()));
        Ok(child)
    }
}

/// Reads the assistant until it ends. The error is why it ended without finishing.
pub(crate) fn listen(provider: AgentProvider, child: &mut Child, mut heard: impl FnMut(Event)) -> Result<(), String> {
    let errors = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut all = Vec::new();
            let _ = e.read_to_end(&mut all);
            String::from_utf8_lossy(&all).into_owned()
        })
    });
    let mut failure = None;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).split(b'\n').map_while(Result::ok) {
            let Ok(line) = serde_json::from_slice::<Value>(&line) else { continue };
            for event in events(provider, &line) {
                match event {
                    Event::Failed(why) => failure = Some(why),
                    other => heard(other),
                }
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let errors = errors.and_then(|e| e.join().ok()).unwrap_or_default();
    if status.success() && failure.is_none() {
        return Ok(());
    }
    let last_words = || errors.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.trim().chars().take(300).collect::<String>());
    Err(explain(provider, &failure.or_else(last_words).unwrap_or_else(|| "it ended without an answer".into())))
}

fn explain(provider: AgentProvider, why: &str) -> String {
    let (name, program) = (provider.display_name(), provider.program());
    let low = why.to_lowercase();
    if ["login", "log in", "logged in", "401", "unauthorized", "authenticat", "oauth"].iter().any(|w| low.contains(w)) {
        return format!("{name} is not signed in. Open Terminal, run “{program}”, sign in, and send your message again. It said: {why}");
    }
    format!("{name} stopped: {why}")
}

/// What one line of the program's output means for the chat.
fn events(provider: AgentProvider, line: &Value) -> Vec<Event> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    if provider == AgentProvider::Codex {
        // Older versions wrap everything in `msg`.
        let message = if line["msg"].is_object() { &line["msg"] } else { line };
        return match message["type"].as_str() {
            Some("agent_message") => vec![Event::Paragraph, Event::Words(text(&message["message"]))],
            Some("item.completed") if message["item"]["type"] == "agent_message" => {
                vec![Event::Paragraph, Event::Words(text(&message["item"]["text"]))]
            }
            Some("error") => vec![Event::Failed(text(&message["message"]))],
            Some("turn.failed") => vec![Event::Failed(text(&message["error"]["message"]))],
            _ => Vec::new(),
        };
    }
    match line["type"].as_str() {
        Some("system") if line["subtype"] == "init" => vec![Event::Session(text(&line["session_id"]))],
        Some("stream_event") => {
            let event = &line["event"];
            match event["type"].as_str() {
                Some("content_block_start") if event["content_block"]["type"] == "text" => vec![Event::Paragraph],
                Some("content_block_delta") if event["delta"]["type"] == "text_delta" => vec![Event::Words(text(&event["delta"]["text"]))],
                _ => Vec::new(),
            }
        }
        Some("result") if line["is_error"] == true => {
            let why = line["result"].as_str().or(line["errors"][0].as_str()).or(line["subtype"].as_str());
            vec![Event::Failed(why.unwrap_or("it gave no reason").to_string())]
        }
        _ => Vec::new(),
    }
}

#[cfg(unix)]
fn signal(group: u32, signal: i32) -> bool {
    // SAFETY: `kill` only takes numbers; the group is one this program started.
    i32::try_from(group).is_ok_and(|g| g > 1 && unsafe { libc::kill(-g, signal) } == 0)
}

/// Ends the program and everything it started.
#[cfg(unix)]
pub(crate) fn end(group: u32) {
    const GRACE: Duration = Duration::from_millis(1500);
    signal(group, libc::SIGTERM);
    let start = Instant::now();
    while start.elapsed() < GRACE && signal(group, 0) {
        std::thread::sleep(Duration::from_millis(20));
    }
    signal(group, libc::SIGKILL);
}

/// Ends the program and its entire Windows child process tree (`taskkill /T /F`).
#[cfg(windows)]
pub(crate) fn end(group: u32) {
    use std::os::windows::process::CommandExt;
    if group > 1 {
        let _ = Command::new("taskkill")
            .args(["/PID", &group.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_programs_are_understood() {
        let claude = |v: Value| events(AgentProvider::ClaudeCode, &v);
        assert_eq!(claude(json!({"type": "system", "subtype": "init", "session_id": "s1"})), [Event::Session("s1".into())]);
        let delta = json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type":"text_delta", "text": "Hi"}}});
        assert_eq!(claude(delta), [Event::Words("Hi".into())]);
        assert_eq!(claude(json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Hi"}]}})), [], "already streamed");
        assert_eq!(claude(json!({"type": "result", "is_error": true, "result": "limit"})), [Event::Failed("limit".into())]);
        let codex = |v: Value| events(AgentProvider::Codex, &v);
        let hi = [Event::Paragraph, Event::Words("Hi".into())];
        assert_eq!(codex(json!({"id": "0", "msg": {"type": "agent_message", "message": "Hi"}})), hi);
        assert_eq!(codex(json!({"type": "item.completed", "item": {"type": "agent_message", "text": "Hi"}})), hi);
        assert_eq!(codex(json!({"type": "turn.failed", "error": {"message": "no"}})), [Event::Failed("no".into())]);
    }

    #[test]
    fn a_missing_sign_in_says_what_to_do() {
        let said = explain(AgentProvider::ClaudeCode, "Invalid API key · Please run /login");
        assert!(said.contains("not signed in") && said.contains("run “claude”"), "{said}");
        assert_eq!(explain(AgentProvider::Codex, "too busy"), "Claude".replace("Claude", "Codex") + " stopped: too busy");
    }
}
