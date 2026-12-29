//! v1 Live Synchronous Director-vs-Driver Lobby (`EOD-LIVE-MP-01`).
//!
//! Host-authoritative TCP delta broadcast server:
//! - Streams live `LiveDeltaEvent` updates (roads, props, transforms, Clean Chaos) to all
//!   connected drivers over `TCP_NODELAY` with zero PIE reload.
//! - Computes AI backfill (`target_grid_size - connected_human_drivers`) dynamically.
//! - Catches up late-joining drivers via `lobby.sync_log` + asset manifest hashes.
//! - Receives `driver.ping` markers from connected drivers so the Director can drop ramps/chaos
//!   right where friends point.

use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use eod_core::LiveDeltaOp;
use eod_formats::EntityLayer;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::live_link::{read_frame, write_frame, LiveLinkError};

#[derive(Debug, Error)]
pub enum LobbyError {
    #[error("lobby I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("lobby framing error: {0}")]
    Frame(#[from] LiveLinkError),
    #[error("lobby JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("lobby rejected request: {0}")]
    Rejected(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LobbyRole {
    Director,
    Driver,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyMember {
    pub peer_id: u64,
    pub display_name: String,
    pub role: LobbyRole,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriverPingMarker {
    pub seq: u64,
    pub peer_id: u64,
    pub display_name: String,
    pub pos: [f32; 3],
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LobbyDeltaEntry {
    pub seq: u64,
    pub layer_chaos: bool,
    pub event: LiveDeltaOp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LobbyConfig {
    pub host_name: String,
    pub track_name: String,
    pub join_code: String,
    pub max_drivers: u32,
    pub target_grid_size: u32,
}

impl Default for LobbyConfig {
    fn default() -> Self {
        Self {
            host_name: "Director".into(),
            track_name: "Afton Remix".into(),
            join_code: "EOD-LIVE".into(),
            max_drivers: 8,
            target_grid_size: 8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LobbySnapshot {
    pub join_code: String,
    pub listen_port: u16,
    pub host_name: String,
    pub track_name: String,
    pub max_drivers: u32,
    pub target_grid_size: u32,
    pub connected_drivers: u32,
    pub ai_backfill_count: u32,
    pub delta_seq: u64,
    pub active_chaos_count: usize,
    pub asset_manifest_hashes: Vec<String>,
    pub members: Vec<LobbyMember>,
    pub recent_pings: Vec<DriverPingMarker>,
}

struct PeerHandle {
    peer_id: u64,
    display_name: String,
    writer: Mutex<TcpStream>,
}

struct LobbyInner {
    config: LobbyConfig,
    listen_port: u16,
    next_peer_id: u64,
    next_seq: u64,
    next_ping_seq: u64,
    delta_log: Vec<LobbyDeltaEntry>,
    asset_hashes: Vec<String>,
    peers: Vec<Arc<PeerHandle>>,
    pings: Vec<DriverPingMarker>,
}

impl LobbyInner {
    fn snapshot(&self) -> LobbySnapshot {
        let connected_drivers = self.peers.len() as u32;
        let ai_backfill_count = self.config.target_grid_size.saturating_sub(connected_drivers);
        let mut members = Vec::with_capacity(self.peers.len() + 1);
        members.push(LobbyMember {
            peer_id: 0,
            display_name: self.config.host_name.clone(),
            role: LobbyRole::Director,
            connected: true,
        });
        for p in &self.peers {
            members.push(LobbyMember {
                peer_id: p.peer_id,
                display_name: p.display_name.clone(),
                role: LobbyRole::Driver,
                connected: true,
            });
        }
        let active_chaos_count = self.delta_log.iter().filter(|e| e.layer_chaos).count();
        LobbySnapshot {
            join_code: self.config.join_code.clone(),
            listen_port: self.listen_port,
            host_name: self.config.host_name.clone(),
            track_name: self.config.track_name.clone(),
            max_drivers: self.config.max_drivers,
            target_grid_size: self.config.target_grid_size,
            connected_drivers,
            ai_backfill_count,
            delta_seq: self.next_seq,
            active_chaos_count,
            asset_manifest_hashes: self.asset_hashes.clone(),
            members,
            recent_pings: self.pings.clone(),
        }
    }
}

/// Host-authoritative Director-vs-Driver Lobby server running on loopback or LAN TCP.
pub struct DirectorLobbyHost {
    inner: Arc<Mutex<LobbyInner>>,
    running: Arc<AtomicBool>,
    addr: SocketAddr,
    accept_thread: Option<JoinHandle<()>>,
    _total_broadcasts: Arc<AtomicU64>,
}

impl DirectorLobbyHost {
    /// Start a live lobby host bound to `bind_addr` (pass `"127.0.0.1:0"` for ephemeral port).
    pub fn start(bind_addr: &str, config: LobbyConfig) -> Result<Self, LobbyError> {
        let listener = TcpListener::bind(bind_addr)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;

        let inner = Arc::new(Mutex::new(LobbyInner {
            config,
            listen_port: addr.port(),
            next_peer_id: 1,
            next_seq: 0,
            next_ping_seq: 0,
            delta_log: Vec::new(),
            asset_hashes: Vec::new(),
            peers: Vec::new(),
            pings: Vec::new(),
        }));
        let running = Arc::new(AtomicBool::new(true));
        let inner_bg = Arc::clone(&inner);
        let running_bg = Arc::clone(&running);

        let accept_thread = thread::Builder::new()
            .name("eod-mp-lobby-accept".into())
            .spawn(move || {
                while running_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _peer_addr)) => {
                            let _ = stream.set_nodelay(true);
                            let _ = stream.set_nonblocking(false);
                            let inner_c = Arc::clone(&inner_bg);
                            let running_c = Arc::clone(&running_bg);
                            let _ = thread::Builder::new()
                                .name("eod-mp-lobby-peer".into())
                                .spawn(move || handle_peer(stream, inner_c, running_c));
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(10));
                        }
                    }
                }
            })?;

        Ok(Self {
            inner,
            running,
            addr,
            accept_thread: Some(accept_thread),
            _total_broadcasts: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn register_asset_hash(&self, hash: impl Into<String>) {
        if let Ok(mut g) = self.inner.lock() {
            let h = hash.into();
            if !g.asset_hashes.contains(&h) {
                g.asset_hashes.push(h);
            }
        }
    }

    pub fn snapshot(&self) -> LobbySnapshot {
        self.inner.lock().expect("lobby mutex").snapshot()
    }

    /// Broadcast a single live delta to all connected drivers with zero reload.
    pub fn broadcast_delta(&self, event: LiveDeltaOp) -> Result<u64, LobbyError> {
        let is_clean_chaos = matches!(event, LiveDeltaOp::ChaosClean);
        let layer_chaos = matches!(
            &event,
            LiveDeltaOp::EntitySpawn { entity } if entity.layer == EntityLayer::Chaos
        );
        let (seq, peers) = {
            let mut g = self.inner.lock().expect("lobby mutex");
            g.next_seq += 1;
            let seq = g.next_seq;
            if is_clean_chaos {
                g.delta_log.retain(|e| !e.layer_chaos);
            }
            g.delta_log.push(LobbyDeltaEntry {
                seq,
                layer_chaos,
                event: event.clone(),
            });
            (seq, g.peers.clone())
        };

        let payload = serde_json::json!({
            "op": "delta",
            "seq": seq,
            "event": event,
        });
        let mut dead_ids = Vec::new();
        for peer in &peers {
            if let Ok(mut w) = peer.writer.lock() {
                if write_frame(&mut *w, &payload).is_err() {
                    dead_ids.push(peer.peer_id);
                }
            }
        }
        if !dead_ids.is_empty() {
            if let Ok(mut g) = self.inner.lock() {
                g.peers.retain(|p| !dead_ids.contains(&p.peer_id));
            }
        }
        self._total_broadcasts.fetch_add(1, Ordering::Relaxed);
        Ok(seq)
    }

    pub fn broadcast_clean_chaos(&self) -> Result<u64, LobbyError> {
        self.broadcast_delta(LiveDeltaOp::ChaosClean)
    }
}

impl Drop for DirectorLobbyHost {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.accept_thread.take() {
            let _ = h.join();
        }
    }
}

fn handle_peer(mut stream: TcpStream, inner: Arc<Mutex<LobbyInner>>, running: Arc<AtomicBool>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let join_req = match read_frame(&mut stream) {
        Ok(v) => v,
        Err(_) => {
            let _ = write_json(
                &mut stream,
                &serde_json::json!({"ok": false, "error": "malformed_json"}),
            );
            return;
        }
    };
    if join_req.get("op").and_then(|v| v.as_str()) != Some("join") {
        let _ = write_json(
            &mut stream,
            &serde_json::json!({"ok": false, "error": "expected_join_op"}),
        );
        return;
    }
    let code = join_req
        .get("join_code")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let name = join_req
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Driver")
        .to_string();
    let since_seq = join_req
        .get("since_seq")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let writer_clone = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };

    let (peer_id, sync_msg) = {
        let mut g = inner.lock().expect("lobby mutex");
        if code != g.config.join_code {
            let _ = write_json(
                &mut stream,
                &serde_json::json!({"ok": false, "error": "invalid_join_code"}),
            );
            return;
        }
        if g.peers.len() as u32 >= g.config.max_drivers {
            let _ = write_json(
                &mut stream,
                &serde_json::json!({"ok": false, "error": "lobby_full"}),
            );
            return;
        }
        let peer_id = g.next_peer_id;
        g.next_peer_id += 1;
        let peer = Arc::new(PeerHandle {
            peer_id,
            display_name: name.clone(),
            writer: Mutex::new(writer_clone),
        });
        g.peers.push(peer);
        let missed: Vec<LobbyDeltaEntry> = g
            .delta_log
            .iter()
            .filter(|e| e.seq > since_seq)
            .cloned()
            .collect();
        let snap = g.snapshot();
        let msg = serde_json::json!({
            "ok": true,
            "op": "lobby.sync_log",
            "peer_id": peer_id,
            "deltas": missed,
            "asset_manifest_hashes": snap.asset_manifest_hashes,
            "ai_backfill_count": snap.ai_backfill_count,
            "delta_seq": snap.delta_seq,
        });
        (peer_id, msg)
    };

    if write_json(&mut stream, &sync_msg).is_err() {
        remove_peer(&inner, peer_id);
        return;
    }

    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    while running.load(Ordering::Relaxed) {
        match read_frame(&mut stream) {
            Ok(val) => {
                if val.get("op").and_then(|v| v.as_str()) == Some("driver.ping") {
                    let pos_arr = val.get("pos").and_then(|v| v.as_array());
                    if let Some(arr) = pos_arr {
                        if arr.len() == 3 {
                            let pos = [
                                arr[0].as_f64().unwrap_or(0.0) as f32,
                                arr[1].as_f64().unwrap_or(0.0) as f32,
                                arr[2].as_f64().unwrap_or(0.0) as f32,
                            ];
                            let label = val
                                .get("label")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Ping")
                                .to_string();
                            if let Ok(mut g) = inner.lock() {
                                g.next_ping_seq += 1;
                                let seq = g.next_ping_seq;
                                g.pings.push(DriverPingMarker {
                                    seq,
                                    peer_id,
                                    display_name: name.clone(),
                                    pos,
                                    label,
                                });
                                if g.pings.len() > 32 {
                                    g.pings.remove(0);
                                }
                            }
                        }
                    }
                }
            }
            Err(LiveLinkError::Io(ref e))
                if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
    remove_peer(&inner, peer_id);
}

fn remove_peer(inner: &Arc<Mutex<LobbyInner>>, peer_id: u64) {
    if let Ok(mut g) = inner.lock() {
        g.peers.retain(|p| p.peer_id != peer_id);
    }
}

fn write_json(stream: &mut TcpStream, val: &serde_json::Value) -> Result<(), LobbyError> {
    crate::mp_lobby_client::write_json_frame(stream, val)
}
