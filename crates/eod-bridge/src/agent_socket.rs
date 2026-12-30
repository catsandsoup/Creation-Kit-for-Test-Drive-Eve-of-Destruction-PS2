//! The private door through which `eod-kit-mcp` reaches the open editor (`PLAT-AGENT-01`).

use crate::agent_desk::{AgentDesk, ToolAnswer};
use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Longest request; a list of 500 edits is far smaller.
const MOST_BYTES: u64 = 8 << 20;
/// An answer may wait for the person's drag and for a model to load.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(90);

/// Where the editor listens unless another one already does.
pub fn studio_socket() -> PathBuf {
    let given = std::env::var_os("EOD_STUDIO_SOCKET").map(PathBuf::from);
    given.unwrap_or_else(|| eod_formats::default_kit_cache_dir().with_file_name("studio.sock"))
}

pub struct StudioAgentSocketServer {
    path: PathBuf,
    running: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
}

impl StudioAgentSocketServer {
    /// Listens at `path`, or beside it when another open editor has it.
    pub fn start(path: PathBuf, desk: Arc<AgentDesk>) -> io::Result<Self> {
        let taken = ask(&path, &json!({"op": "ping"}), Duration::from_secs(2)).is_ok();
        let path = if taken { path.with_extension(format!("{}.sock", std::process::id())) } else { path };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let _ = std::fs::remove_file(&path);
        let door = UnixListener::bind(&path)?;
        // Only this user may edit their track.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        door.set_nonblocking(true)?;
        let running = Arc::new(AtomicBool::new(true));
        let open = Arc::clone(&running);
        let listener = thread::Builder::new().name("eod-agent-door".into()).spawn(move || {
            while open.load(Ordering::Relaxed) {
                match door.accept() {
                    Ok((guest, _)) => {
                        let desk = Arc::clone(&desk);
                        thread::spawn(move || serve(&guest, &desk));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(10)),
                }
            }
        })?;
        Ok(Self { path, running, listener: Some(listener) })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for StudioAgentSocketServer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(l) = self.listener.take() {
            let _ = l.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

fn serve(guest: &UnixStream, desk: &AgentDesk) {
    let _ = guest.set_nonblocking(false);
    let _ = guest.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = guest.set_write_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    if BufReader::new(guest.take(MOST_BYTES)).read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut guest = guest;
    let _ = writeln!(guest, "{}", answer(&line, desk));
}

fn answer(line: &str, desk: &AgentDesk) -> Value {
    let request: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": format!("unreadable request: {e}")}),
    };
    match request["op"].as_str() {
        Some("ping") => json!({"ok": true}),
        Some("call") => {
            let said = desk.call(request["name"].as_str().unwrap_or_default(), &request["arguments"]);
            json!({"ok": true, "text": said.text, "failed": said.failed, "png": said.png.map(|p| BASE64_STANDARD.encode(p))})
        }
        _ => json!({"ok": false, "error": "unknown request"}),
    }
}

fn ask(path: &Path, request: &Value, patience: Duration) -> io::Result<Value> {
    let mut door = UnixStream::connect(path)?;
    door.set_read_timeout(Some(patience))?;
    door.set_write_timeout(Some(patience))?;
    writeln!(door, "{request}")?;
    let mut line = String::new();
    BufReader::new(door).read_line(&mut line)?;
    serde_json::from_str(&line).map_err(io::Error::other)
}

/// Runs a tool in the open editor.
pub fn call_studio_tool(path: &Path, name: &str, arguments: &Value) -> Result<ToolAnswer, String> {
    let said = ask(path, &json!({"op": "call", "name": name, "arguments": arguments}), ANSWER_TIMEOUT).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => "EOD Creation Kit is not open. Ask the person to open it and a track.".to_string(),
        _ => format!("The editor did not answer: {e}"),
    })?;
    if let Some(why) = said["error"].as_str() {
        return Err(why.to_string());
    }
    let png = said["png"].as_str().map(|p| BASE64_STANDARD.decode(p)).transpose().map_err(|e| e.to_string())?;
    Ok(ToolAnswer { text: said["text"].as_str().unwrap_or_default().into(), png, failed: said["failed"] == true })
}
