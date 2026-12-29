//! Real loopback TCP multi-client tests for `EOD-LIVE-MP-01` (Director-vs-Driver Lobby).

use std::io::Write;
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use eod_bridge::{DirectorLobbyHost, DriverLobbyClient, LobbyConfig, LobbyError};
use eod_core::LiveDeltaOp;
use eod_formats::{compose_affine_mat4, EntityKind, EntityLayer, SceneEntity};

#[test]
fn host_lobby_broadcasts_deltas_backfills_ai_and_catches_up_late_joiner() {
    let host = DirectorLobbyHost::start(
        "127.0.0.1:0",
        LobbyConfig {
            host_name: "MontyDirector".into(),
            track_name: "Afton Chaos".into(),
            join_code: "EOD-7777".into(),
            max_drivers: 4,
            target_grid_size: 8,
        },
    )
    .expect("start loopback lobby");
    host.register_asset_hash("sha256:ramp_v1_deadbeef");

    assert_eq!(host.snapshot().ai_backfill_count, 8);

    let mut driver1 =
        DriverLobbyClient::join(host.addr(), "EOD-7777", "DriverOne", 0).expect("driver1 join");
    assert_eq!(driver1.ai_backfill_count, 7);
    assert_eq!(driver1.asset_manifest_hashes, vec!["sha256:ramp_v1_deadbeef"]);

    let permanent_ramp = LiveDeltaOp::EntitySpawn {
        entity: SceneEntity {
            id: 101,
            name: "Big Ramp".into(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            visible: true,
            frozen: false,
            retail_object: None,
            asset_key: Some("obj::ramp".into()),
            transform: compose_affine_mat4([10.0, 0.0, 20.0], [0.0; 3], [1.0; 3], [0.0; 3]),
        },
    };
    let chaos_barrel = LiveDeltaOp::EntitySpawn {
        entity: SceneEntity {
            id: 102,
            name: "Chaos Barrel".into(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Chaos,
            visible: true,
            frozen: false,
            retail_object: None,
            asset_key: Some("obj::barrel".into()),
            transform: compose_affine_mat4([12.0, 4.0, 20.0], [0.0; 3], [1.0; 3], [0.0; 3]),
        },
    };

    let seq1 = host.broadcast_delta(permanent_ramp.clone()).unwrap();
    let seq2 = host.broadcast_delta(chaos_barrel.clone()).unwrap();
    assert_eq!(seq1, 1);
    assert_eq!(seq2, 2);

    let (r1, ev1) = driver1.recv_delta(Duration::from_secs(2)).unwrap();
    let (r2, ev2) = driver1.recv_delta(Duration::from_secs(2)).unwrap();
    assert_eq!((r1, ev1), (1, permanent_ramp));
    assert_eq!((r2, ev2), (2, chaos_barrel));

    // Late-joining Driver 2 receives full lobby.sync_log + asset hashes + updated AI backfill (6)
    let mut driver2 =
        DriverLobbyClient::join(host.addr(), "EOD-7777", "LateDriver", 0).expect("driver2 join");
    assert_eq!(driver2.ai_backfill_count, 6);
    assert_eq!(driver2.initial_deltas.len(), 2);
    assert_eq!(driver2.asset_manifest_hashes, vec!["sha256:ramp_v1_deadbeef"]);

    // Driver 1 sends a ping marker for the Director
    driver1
        .send_driver_ping([42.0, 1.5, -18.0], "Drop jump here!")
        .unwrap();
    for _ in 0..30 {
        if !host.snapshot().recent_pings.is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let snap = host.snapshot();
    assert_eq!(snap.recent_pings.len(), 1);
    assert_eq!(snap.recent_pings[0].label, "Drop jump here!");
    assert_eq!(snap.active_chaos_count, 1);

    // Clean Chaos fans out identically to both drivers and clears chaos count
    let seq3 = host.broadcast_clean_chaos().unwrap();
    assert_eq!(seq3, 3);
    let (_, c1) = driver1.recv_delta(Duration::from_secs(2)).unwrap();
    let (_, c2) = driver2.recv_delta(Duration::from_secs(2)).unwrap();
    assert_eq!(c1, LiveDeltaOp::ChaosClean);
    assert_eq!(c2, LiveDeltaOp::ChaosClean);
    assert_eq!(host.snapshot().active_chaos_count, 0);
}

#[test]
fn negative_lobby_rejects_bad_join_code_full_capacity_and_corrupt_frames() {
    let host = DirectorLobbyHost::start(
        "127.0.0.1:0",
        LobbyConfig {
            host_name: "Host".into(),
            track_name: "Test".into(),
            join_code: "SECRET-99".into(),
            max_drivers: 1,
            target_grid_size: 4,
        },
    )
    .expect("start loopback lobby");

    // 1. Bad join code rejected cleanly
    let err = DriverLobbyClient::join(host.addr(), "WRONG-CODE", "Intruder", 0)
        .err()
        .expect("bad code must fail");
    assert!(matches!(err, LobbyError::Rejected(ref s) if s == "invalid_join_code"));

    // 2. First valid driver succeeds; second driver exceeds max_drivers=1
    let _driver1 =
        DriverLobbyClient::join(host.addr(), "SECRET-99", "Driver1", 0).expect("driver1 join");
    let full_err = DriverLobbyClient::join(host.addr(), "SECRET-99", "Driver2", 0)
        .err()
        .expect("full lobby must reject");
    assert!(matches!(full_err, LobbyError::Rejected(ref s) if s == "lobby_full"));

    // 3. Corrupt raw TCP frame does not crash host or disconnect healthy driver1
    let mut bad = TcpStream::connect(host.addr()).unwrap();
    let bogus = b"{not-valid-json";
    let len = (bogus.len() as u32).to_le_bytes();
    let _ = bad.write_all(&len);
    let _ = bad.write_all(bogus);
    drop(bad);

    thread::sleep(Duration::from_millis(30));
    assert_eq!(host.snapshot().connected_drivers, 1);
    assert_eq!(host.snapshot().ai_backfill_count, 3);
}
