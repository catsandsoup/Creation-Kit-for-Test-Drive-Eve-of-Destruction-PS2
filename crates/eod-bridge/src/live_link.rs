//! Length-prefixed JSON-over-TCP client for `eod-recomp` Live Link (`127.0.0.1:47777`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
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
    let fps = resp.get("fps").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let frame_time_ms = resp
        .get("frame_time_ms")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as f32;
    let paused = resp
        .get("paused")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    Ok(LiveWorldTelemetry {
        screen,
        map_name,
        renderer_backend,
        fps,
        frame_time_ms,
        paused,
    })
}

/// Applies `SimMode` (`edit_live` | `edit_paused` | `drive`) over Live Link (`F4` toggle).
pub fn apply_sim_mode(port: u16, mode: SimMode, timeout: Duration) -> Result<Value, LiveLinkError> {
    match mode {
        SimMode::EditPaused => send_request(port, &json!({ "cmd": "sim", "op": "pause" }), timeout),
        SimMode::EditLive => {
            let _ = send_request(port, &json!({ "cmd": "sim", "op": "resume" }), timeout)?;
            send_request(port, &json!({ "cmd": "freecam", "enabled": true }), timeout)
        }
        SimMode::Drive => {
            let _ = send_request(port, &json!({ "cmd": "freecam", "enabled": false }), timeout);
            send_request(port, &json!({ "cmd": "sim", "op": "resume" }), timeout)
        }
    }
}
