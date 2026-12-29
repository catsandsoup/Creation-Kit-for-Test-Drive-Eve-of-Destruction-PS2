//! Driver-side TCP lobby client for `EOD-LIVE-MP-01`.

use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use eod_core::LiveDeltaOp;

use crate::live_link::{read_frame, write_frame};
use crate::mp_lobby::{LobbyDeltaEntry, LobbyError};

/// Driver-side TCP lobby client used by peers and real loopback E2E tests.
pub struct DriverLobbyClient {
    stream: TcpStream,
    pub peer_id: u64,
    pub initial_deltas: Vec<LobbyDeltaEntry>,
    pub asset_manifest_hashes: Vec<String>,
    pub ai_backfill_count: u32,
}

impl DriverLobbyClient {
    pub fn join(
        addr: SocketAddr,
        join_code: &str,
        name: &str,
        since_seq: u64,
    ) -> Result<Self, LobbyError> {
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;

        write_json_frame(
            &mut stream,
            &serde_json::json!({
                "op": "join",
                "join_code": join_code,
                "name": name,
                "since_seq": since_seq,
            }),
        )?;

        let reply = read_frame(&mut stream)?;
        if reply.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            let err = reply
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("join_rejected");
            return Err(LobbyError::Rejected(err.to_string()));
        }
        let peer_id = reply.get("peer_id").and_then(|v| v.as_u64()).unwrap_or(0);
        let initial_deltas: Vec<LobbyDeltaEntry> =
            serde_json::from_value(reply.get("deltas").cloned().unwrap_or(serde_json::json!([])))?;
        let asset_manifest_hashes: Vec<String> = serde_json::from_value(
            reply
                .get("asset_manifest_hashes")
                .cloned()
                .unwrap_or(serde_json::json!([])),
        )?;
        let ai_backfill_count = reply
            .get("ai_backfill_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;

        Ok(Self {
            stream,
            peer_id,
            initial_deltas,
            asset_manifest_hashes,
            ai_backfill_count,
        })
    }

    pub fn send_driver_ping(&mut self, pos: [f32; 3], label: &str) -> Result<(), LobbyError> {
        write_json_frame(
            &mut self.stream,
            &serde_json::json!({
                "op": "driver.ping",
                "pos": pos,
                "label": label,
            }),
        )
    }

    pub fn recv_delta(&mut self, timeout: Duration) -> Result<(u64, LiveDeltaOp), LobbyError> {
        self.stream.set_read_timeout(Some(timeout))?;
        let start = Instant::now();
        loop {
            let val = read_frame(&mut self.stream)?;
            if val.get("op").and_then(|v| v.as_str()) == Some("delta") {
                let seq = val.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);
                let ev: LiveDeltaOp =
                    serde_json::from_value(val.get("event").cloned().unwrap_or_default())?;
                return Ok((seq, ev));
            }
            if start.elapsed() > timeout {
                return Err(LobbyError::Rejected("timeout_waiting_for_delta".into()));
            }
        }
    }
}

pub(crate) fn write_json_frame(
    stream: &mut TcpStream,
    val: &serde_json::Value,
) -> Result<(), LobbyError> {
    write_frame(stream, val)?;
    Ok(())
}
