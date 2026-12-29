//! Local Unix domain socket (`studio.sock`) bridge for live agent/MCP `StudioCommand`
//! execution (`PLAT-AGENT-01`).

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use eod_core::{execute_query, StudioCommand, StudioQuery, StudioState};
use serde_json::Value;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentSocketError {
    #[error("agent socket I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("agent socket JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Local Unix socket server that executes schema-validated `StudioCommand`s against
/// a shared `StudioState` off the main UI thread (<20ms local round-trip, 1 atomic Undo step).
pub struct StudioAgentSocketServer {
    socket_path: PathBuf,
    running: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl StudioAgentSocketServer {
    pub fn start(
        socket_path: PathBuf,
        state: Arc<Mutex<StudioState>>,
    ) -> Result<Self, AgentSocketError> {
        if socket_path.exists() {
            let _ = std::fs::remove_file(&socket_path);
        }
        if let Some(parent) = socket_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let listener = UnixListener::bind(&socket_path)?;
        listener.set_nonblocking(true)?;

        let running = Arc::new(AtomicBool::new(true));
        let running_bg = Arc::clone(&running);
        let handle = thread::Builder::new()
            .name("eod-agent-sock".into())
            .spawn(move || {
                while running_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                            handle_client(stream, &state);
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(10)),
                    }
                }
            })?;

        Ok(Self {
            socket_path,
            running,
            handle: Some(handle),
        })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

impl Drop for StudioAgentSocketServer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

fn handle_client(mut stream: UnixStream, state: &Arc<Mutex<StudioState>>) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap_or(0) > 0 {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            line.clear();
            continue;
        }
        let resp = process_request(trimmed, state);
        let out = format!("{resp}\n");
        if stream.write_all(out.as_bytes()).is_err() || stream.flush().is_err() {
            break;
        }
        line.clear();
    }
}

fn process_request(raw: &str, state: &Arc<Mutex<StudioState>>) -> Value {
    let req: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            return serde_json::json!({"ok": false, "error": format!("invalid_json: {e}")});
        }
    };
    let op = req.get("op").and_then(|v| v.as_str()).unwrap_or("");
    match op {
        "ping" => serde_json::json!({"ok": true, "pong": true}),
        "studio/status" => {
            let g = state.lock().expect("studio mutex");
            match execute_query(&g, StudioQuery::ActiveSceneSnapshot) {
                Ok(resp) => serde_json::json!({"ok": true, "result": resp}),
                Err(e) => serde_json::json!({"ok": false, "error": e.to_string()}),
            }
        }
        "studio/exec" => {
            let Some(cmd_val) = req.get("command").cloned() else {
                return serde_json::json!({"ok": false, "error": "missing_command_field"});
            };
            let cmd: StudioCommand = match serde_json::from_value(cmd_val) {
                Ok(c) => c,
                Err(e) => {
                    return serde_json::json!({
                        "ok": false,
                        "error": format!("invalid_studio_command: {e}")
                    });
                }
            };
            let mut g = state.lock().expect("studio mutex");
            match g.dispatch(cmd) {
                Ok(outcome) => serde_json::json!({
                    "ok": true,
                    "outcome": outcome,
                    "scene_revision": g.scene_revision(),
                }),
                Err(e) => serde_json::json!({
                    "ok": false,
                    "error": e.to_string(),
                }),
            }
        }
        other => serde_json::json!({"ok": false, "error": format!("unknown_op: {other}")}),
    }
}

/// Sends a single JSON request to `studio.sock` and returns the JSON response.
pub fn send_studio_agent_request(
    socket_path: &Path,
    request: &Value,
) -> Result<Value, AgentSocketError> {
    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let line = format!("{request}\n");
    stream.write_all(line.as_bytes())?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line)?;
    let val: Value = serde_json::from_str(resp_line.trim())?;
    Ok(val)
}
