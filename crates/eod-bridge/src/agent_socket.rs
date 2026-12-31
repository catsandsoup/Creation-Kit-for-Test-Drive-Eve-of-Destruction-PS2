//! The private door through which `eod-kit-mcp` reaches the open editor (`PLAT-AGENT-01`).
//! Uses a `0600` Unix domain socket on macOS/Linux and an authenticated loopback TCP endpoint
//! recorded in `studio.sock` inside the user's private profile directory on Windows.

use crate::agent_desk::{AgentDesk, ToolAnswer};
use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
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
    #[cfg(unix)]
    pub fn start(path: PathBuf, desk: Arc<AgentDesk>) -> io::Result<Self> {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;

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
                        thread::spawn(move || serve_unix(&guest, &desk));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(10)),
                }
            }
        })?;
        Ok(Self { path, running, listener: Some(listener) })
    }

    /// Listens on `127.0.0.1:0` with a per-session secret stored in `path` on Windows.
    #[cfg(windows)]
    pub fn start(path: PathBuf, desk: Arc<AgentDesk>) -> io::Result<Self> {
        use std::net::TcpListener;

        let taken = ask(&path, &json!({"op": "ping"}), Duration::from_secs(2)).is_ok();
        let path = if taken { path.with_extension(format!("{}.sock", std::process::id())) } else { path };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let door = TcpListener::bind("127.0.0.1:0")?;
        let addr = door.local_addr()?;
        let token = generate_windows_token(addr.port());
        std::fs::write(&path, format!("{addr} {token}\n"))?;
        door.set_nonblocking(true)?;
        let running = Arc::new(AtomicBool::new(true));
        let open = Arc::clone(&running);
        let listener = thread::Builder::new().name("eod-agent-door".into()).spawn(move || {
            while open.load(Ordering::Relaxed) {
                match door.accept() {
                    Ok((guest, _)) => {
                        let desk = Arc::clone(&desk);
                        let expected = token.clone();
                        thread::spawn(move || serve_tcp(guest, &expected, &desk));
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

#[cfg(unix)]
fn serve_unix(guest: &std::os::unix::net::UnixStream, desk: &AgentDesk) {
    let _ = guest.set_nonblocking(false);
    let _ = guest.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = guest.set_write_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    if BufReader::new(guest.take(MOST_BYTES)).read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut guest = guest;
    let _ = writeln!(guest, "{}", answer(&line, None, desk));
}

#[cfg(windows)]
fn serve_tcp(mut guest: std::net::TcpStream, expected_token: &str, desk: &AgentDesk) {
    let _ = guest.set_nonblocking(false);
    let _ = guest.set_nodelay(true);
    let _ = guest.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = guest.set_write_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    if BufReader::new((&mut guest).take(MOST_BYTES)).read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let _ = writeln!(guest, "{}", answer(&line, Some(expected_token), desk));
}

#[cfg(windows)]
fn generate_windows_token(port: u16) -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::time::SystemTime;

    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let h1 = RandomState::new().build_hasher().finish();
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(nanos);
    hasher.write_u32(std::process::id());
    hasher.write_u16(port);
    let h2 = hasher.finish();
    format!("{h1:016x}{h2:016x}")
}

fn answer(line: &str, expected_token: Option<&str>, desk: &AgentDesk) -> Value {
    let request: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": format!("unreadable request: {e}")}),
    };
    if let Some(expected) = expected_token {
        if request["token"].as_str() != Some(expected) {
            return json!({"ok": false, "error": "unauthorized local socket token"});
        }
    }
    match request["op"].as_str() {
        Some("ping") => json!({"ok": true}),
        Some("call") => {
            let said = desk.call(request["name"].as_str().unwrap_or_default(), &request["arguments"]);
            json!({"ok": true, "text": said.text, "failed": said.failed, "png": said.png.map(|p| BASE64_STANDARD.encode(p))})
        }
        _ => json!({"ok": false, "error": "unknown request"}),
    }
}

#[cfg(unix)]
fn ask(path: &Path, request: &Value, patience: Duration) -> io::Result<Value> {
    let mut door = std::os::unix::net::UnixStream::connect(path)?;
    door.set_read_timeout(Some(patience))?;
    door.set_write_timeout(Some(patience))?;
    writeln!(door, "{request}")?;
    let mut line = String::new();
    BufReader::new(door).read_line(&mut line)?;
    serde_json::from_str(&line).map_err(io::Error::other)
}

#[cfg(windows)]
fn ask(path: &Path, request: &Value, patience: Duration) -> io::Result<Value> {
    use std::net::{SocketAddr, TcpStream};

    let raw = std::fs::read_to_string(path)?;
    let mut parts = raw.split_whitespace();
    let addr_str = parts
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing socket address"))?;
    let token = parts
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing socket token"))?;
    let addr: SocketAddr = addr_str
        .parse()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut door = TcpStream::connect_timeout(&addr, patience)?;
    let _ = door.set_nodelay(true);
    door.set_read_timeout(Some(patience))?;
    door.set_write_timeout(Some(patience))?;
    let mut authed = request.clone();
    if let Some(obj) = authed.as_object_mut() {
        obj.insert("token".to_string(), Value::String(token.to_string()));
    }
    writeln!(door, "{authed}")?;
    let mut line = String::new();
    BufReader::new(door).read_line(&mut line)?;
    serde_json::from_str(&line).map_err(io::Error::other)
}

/// Runs a tool in the open editor.
pub fn call_studio_tool(path: &Path, name: &str, arguments: &Value) -> Result<ToolAnswer, String> {
    let said = ask(path, &json!({"op": "call", "name": name, "arguments": arguments}), ANSWER_TIMEOUT).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused | io::ErrorKind::TimedOut => {
            "EOD Creation Kit is not open. Ask the person to open it and a track.".to_string()
        }
        _ => format!("The editor did not answer: {e}"),
    })?;
    if let Some(why) = said["error"].as_str() {
        return Err(why.to_string());
    }
    let png = said["png"].as_str().map(|p| BASE64_STANDARD.decode(p)).transpose().map_err(|e| e.to_string())?;
    Ok(ToolAnswer { text: said["text"].as_str().unwrap_or_default().into(), png, failed: said["failed"] == true })
}
