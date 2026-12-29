//! Length-prefixed JSON-over-TCP client for `eod-recomp` Live Link (`127.0.0.1:47777`).

use crate::live_models::ModelSupply;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use thiserror::Error;

pub const DEFAULT_LIVE_PORT: u16 = 47777;
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimMode {
    EditLive,
    EditPaused,
    Drive,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveWorldTelemetry {
    pub screen: String,
    pub map_name: String,
    pub renderer_backend: String,
    pub fps: f32,
    pub frame_time_ms: f32,
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_pos: Option<[f32; 3]>,
}

#[derive(Debug, Error)]
pub enum LiveLinkError {
    #[error("connection failed on 127.0.0.1:{port}: {source}")]
    Connect {
        port: u16,
        #[source]
        source: std::io::Error,
    },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid Live Link frame length: {0} bytes (max {MAX_FRAME_BYTES})")]
    InvalidFrameLength(usize),
    #[error("invalid JSON payload: {0}")]
    Json(#[from] serde_json::Error),
}

/// Persistent `TCP_NODELAY` client for `eod-recomp`'s single-client `serve_client` loop.
/// Reuses one open loopback socket across requests and reconnects automatically on drop.
pub struct LiveLinkClient {
    port: u16,
    stream: Option<TcpStream>,
    pub(crate) models: ModelSupply,
}

impl LiveLinkClient {
    pub fn new(port: u16) -> Self {
        Self { port, stream: None, models: ModelSupply::default() }
    }

    pub fn disconnect(&mut self) {
        self.stream = None;
    }

    /// Opens the connection if it is not open.
    pub(crate) fn connect(&mut self, timeout: Duration) -> Result<(), LiveLinkError> {
        if self.stream.is_none() {
            let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
            let s = TcpStream::connect_timeout(&addr, timeout)
                .map_err(|source| LiveLinkError::Connect { port: self.port, source })?;
            let _ = s.set_nodelay(true);
            self.stream = Some(s);
            // Another game may answer now, so ask it again which models it has.
            self.models.forget();
        }
        Ok(())
    }

    pub fn send_request(
        &mut self,
        payload: &Value,
        timeout: Duration,
    ) -> Result<Value, LiveLinkError> {
        let bytes = serde_json::to_vec(payload)?;
        self.send_raw_frame(&bytes, timeout)
    }

    /// Sends one length-prefixed raw frame (JSON or `EODB` binary) over the persistent `TCP_NODELAY` socket.
    pub fn send_raw_frame(
        &mut self,
        bytes: &[u8],
        timeout: Duration,
    ) -> Result<Value, LiveLinkError> {
        if bytes.is_empty() || bytes.len() > MAX_FRAME_BYTES {
            return Err(LiveLinkError::InvalidFrameLength(bytes.len()));
        }
        for attempt in 0..2 {
            self.connect(timeout)?;
            if let Some(ref mut s) = self.stream {
                let _ = s.set_read_timeout(Some(timeout));
                let _ = s.set_write_timeout(Some(timeout));
                let len = bytes.len() as u32;
                let res = s
                    .write_all(&len.to_le_bytes())
                    .and_then(|_| s.write_all(bytes))
                    .and_then(|_| s.flush())
                    .map_err(LiveLinkError::from)
                    .and_then(|_| read_frame(s));
                match res {
                    Ok(resp) => return Ok(resp),
                    Err(e) => {
                        self.stream = None;
                        if attempt == 1 || matches!(e, LiveLinkError::InvalidFrameLength(_)) {
                            return Err(e);
                        }
                    }
                }
            }
        }
        Err(LiveLinkError::Io(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "persistent Live Link reconnect failed",
        )))
    }

    pub fn query_world_telemetry(
        &mut self,
        timeout: Duration,
    ) -> Result<LiveWorldTelemetry, LiveLinkError> {
        // Prefer lightweight `state` over heavy `world.full_state` to avoid 750ms EE-thread hitches.
        let resp = self
            .send_request(&json!({ "cmd": "state" }), timeout)
            .or_else(|_| self.send_request(&json!({ "cmd": "world.full_state" }), timeout))?;
        Ok(parse_world_telemetry(&resp))
    }

    pub fn set_freecam(
        &mut self,
        on: bool,
        pose: Option<([f32; 3], f32, f32)>,
        timeout: Duration,
    ) -> Result<Value, LiveLinkError> {
        let payload = build_freecam_payload(on, pose)?;
        self.send_request(&payload, timeout)
    }

    pub fn apply_sim_mode(
        &mut self,
        mode: SimMode,
        timeout: Duration,
    ) -> Result<Value, LiveLinkError> {
        match mode {
            SimMode::EditPaused => {
                let _ = self.send_request(&json!({ "cmd": "sim", "op": "pause" }), timeout)?;
                self.set_freecam(true, None, timeout)
            }
            SimMode::EditLive => {
                let _ = self.send_request(&json!({ "cmd": "sim", "op": "resume" }), timeout)?;
                self.set_freecam(true, None, timeout)
            }
            SimMode::Drive => {
                let _ = self.set_freecam(false, None, timeout);
                self.send_request(&json!({ "cmd": "sim", "op": "resume" }), timeout)
            }
        }
    }
}

struct FreecamSlotState {
    latest: Option<([f32; 3], f32, f32)>,
    shutdown: bool,
}

/// Cloneable, contention-free handle to overwrite the single latest freecam pose slot.
#[derive(Clone)]
pub struct FreecamHandle {
    slot: Arc<(Mutex<FreecamSlotState>, Condvar)>,
}

impl FreecamHandle {
    /// Overwrites the single latest pose slot immediately (non-blocking, drops stale poses).
    pub fn push_pose(&self, pos: [f32; 3], yaw: f32, pitch: f32) -> Result<(), LiveLinkError> {
        if !pos.iter().all(|v| v.is_finite()) || !yaw.is_finite() || !pitch.is_finite() {
            return Err(LiveLinkError::InvalidFrameLength(0));
        }
        let (lock, cvar) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            guard.latest = Some((pos, yaw, pitch.clamp(-1.45, 1.45)));
            cvar.notify_one();
        }
        Ok(())
    }

    pub fn clear_pending(&self) {
        let (lock, _) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            guard.latest = None;
        }
    }
}

/// Single-slot latest-pose coalescing background streamer sharing a persistent `TCP_NODELAY`
/// `LiveLinkClient`. Calling `push_pose` overwrites the single slot in O(1) with zero backlog.
pub struct FreecamStreamer {
    handle: FreecamHandle,
    worker: Option<JoinHandle<()>>,
}

impl FreecamStreamer {
    pub fn start(client: Arc<Mutex<LiveLinkClient>>) -> Self {
        let slot = Arc::new((
            Mutex::new(FreecamSlotState {
                latest: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let slot_bg = Arc::clone(&slot);
        let worker = thread::spawn(move || {
            let (lock, cvar) = &*slot_bg;
            loop {
                let pose = {
                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    while guard.latest.is_none() && !guard.shutdown {
                        guard = match cvar.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                    if guard.shutdown {
                        return;
                    }
                    guard.latest.take()
                };
                if let Some((pos, yaw, pitch)) = pose {
                    if let Ok(mut cli) = client.lock() {
                        let _ = cli.set_freecam(
                            true,
                            Some((pos, yaw, pitch)),
                            Duration::from_millis(80),
                        );
                    }
                }
            }
        });
        Self {
            handle: FreecamHandle { slot },
            worker: Some(worker),
        }
    }

    pub fn handle(&self) -> FreecamHandle {
        self.handle.clone()
    }

    pub fn push_pose(&self, pos: [f32; 3], yaw: f32, pitch: f32) -> Result<(), LiveLinkError> {
        self.handle.push_pose(pos, yaw, pitch)
    }

    pub fn clear_pending(&self) {
        self.handle.clear_pending();
    }
}

impl Drop for FreecamStreamer {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.handle.slot;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn build_freecam_payload(
    on: bool,
    pose: Option<([f32; 3], f32, f32)>,
) -> Result<Value, LiveLinkError> {
    let mut payload = json!({ "cmd": "freecam", "on": on });
    if let Some((pos, yaw, pitch)) = pose {
        if !pos.iter().all(|v| v.is_finite()) || !yaw.is_finite() || !pitch.is_finite() {
            return Err(LiveLinkError::InvalidFrameLength(0));
        }
        payload["pos"] = json!(pos);
        payload["yaw"] = json!(yaw);
        payload["pitch"] = json!(pitch.clamp(-1.45, 1.45));
    }
    Ok(payload)
}

fn parse_world_telemetry(resp: &Value) -> LiveWorldTelemetry {
    let screen = resp
        .get("screen")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let map_name = resp
        .get("map_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let renderer_backend = resp
        .get("renderer_backend")
        .and_then(|v| v.as_str())
        .unwrap_or("plume_vulkan")
        .to_string();
    let raw_fps = resp.get("fps").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let frame_time_ms = resp
        .get("frame_time_ms")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as f32;
    let fps = if raw_fps > 0.1 {
        raw_fps
    } else if frame_time_ms > 0.1 {
        (1000.0 / frame_time_ms).min(240.0)
    } else {
        0.0
    };
    let paused = resp
        .get("paused")
        .and_then(|v| v.as_bool().or_else(|| v.as_i64().map(|n| n != 0)))
        .unwrap_or(false);
    let camera_pos = extract_vec3(resp.pointer("/camera/pos"))
        .or_else(|| extract_vec3(resp.pointer("/state/camera/pos")))
        .or_else(|| extract_vec3(resp.get("pos")))
        .or_else(|| {
            extract_vec3(resp.pointer("/cars/0/pos")).map(|p| [p[0], p[1] + 8.0, p[2] - 18.0])
        });

    LiveWorldTelemetry {
        screen,
        map_name,
        renderer_backend,
        fps,
        frame_time_ms,
        paused,
        camera_pos,
    }
}

fn extract_vec3(v: Option<&Value>) -> Option<[f32; 3]> {
    let arr = v?.as_array()?;
    if arr.len() < 3 {
        return None;
    }
    let out = [
        arr[0].as_f64()? as f32,
        arr[1].as_f64()? as f32,
        arr[2].as_f64()? as f32,
    ];
    out.iter().all(|c| c.is_finite()).then_some(out)
}

/// Sends a single length-prefixed JSON request (`[u32 LE len][UTF-8 JSON]`) to `127.0.0.1:port`.
pub fn send_request(
    port: u16,
    payload: &Value,
    timeout: Duration,
) -> Result<Value, LiveLinkError> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|source| LiveLinkError::Connect { port, source })?;
    let _ = stream.set_nodelay(true);
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

    write_frame(&mut stream, payload)?;
    read_frame(&mut stream)
}

/// Writes one `[u32 LE len][UTF-8 JSON]` frame to a stream.
pub fn write_frame<W: Write>(writer: &mut W, payload: &Value) -> Result<(), LiveLinkError> {
    let bytes = serde_json::to_vec(payload)?;
    if bytes.is_empty() || bytes.len() > MAX_FRAME_BYTES {
        return Err(LiveLinkError::InvalidFrameLength(bytes.len()));
    }
    let len = bytes.len() as u32;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(&bytes)?;
    writer.flush()?;
    Ok(())
}

/// Reads one `[u32 LE len][UTF-8 JSON]` frame from a stream.
pub fn read_frame<R: Read>(reader: &mut R) -> Result<Value, LiveLinkError> {
    let mut hdr = [0u8; 4];
    reader.read_exact(&mut hdr)?;
    let len = u32::from_le_bytes(hdr) as usize;
    if len == 0 || len > MAX_FRAME_BYTES {
        return Err(LiveLinkError::InvalidFrameLength(len));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let val: Value = serde_json::from_slice(&buf)?;
    Ok(val)
}

/// Pings `eod-recomp` Live Link with `{"cmd":"hello"}`.
pub fn ping(port: u16, timeout: Duration) -> Result<Value, LiveLinkError> {
    send_request(port, &json!({ "cmd": "hello" }), timeout)
}

/// Queries live world/renderer telemetry from `eod-recomp`.
pub fn query_world_telemetry(
    port: u16,
    timeout: Duration,
) -> Result<LiveWorldTelemetry, LiveLinkError> {
    let resp = send_request(port, &json!({ "cmd": "world.full_state" }), timeout)
        .or_else(|_| send_request(port, &json!({ "cmd": "state" }), timeout))?;
    Ok(parse_world_telemetry(&resp))
}

/// Enables or disables `eod-recomp` freecam (`{"cmd":"freecam","on":...}` per `live_link.cpp:929`),
/// optionally updating `[x, y, z]`, `yaw`, and `pitch` in the same frame.
pub fn set_freecam(
    port: u16,
    on: bool,
    pose: Option<([f32; 3], f32, f32)>,
    timeout: Duration,
) -> Result<Value, LiveLinkError> {
    let payload = build_freecam_payload(on, pose)?;
    send_request(port, &payload, timeout)
}

/// Applies `SimMode` (`edit_live` | `edit_paused` | `drive`) over Live Link (`F4` toggle).
pub fn apply_sim_mode(port: u16, mode: SimMode, timeout: Duration) -> Result<Value, LiveLinkError> {
    match mode {
        SimMode::EditPaused => {
            let _ = send_request(port, &json!({ "cmd": "sim", "op": "pause" }), timeout)?;
            set_freecam(port, true, None, timeout)
        }
        SimMode::EditLive => {
            let _ = send_request(port, &json!({ "cmd": "sim", "op": "resume" }), timeout)?;
            set_freecam(port, true, None, timeout)
        }
        SimMode::Drive => {
            let _ = set_freecam(port, false, None, timeout);
            send_request(port, &json!({ "cmd": "sim", "op": "resume" }), timeout)
        }
    }
}
