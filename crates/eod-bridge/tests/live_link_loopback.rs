use eod_bridge::{
    apply_sim_mode, parse_eodf_header, ping, query_world_telemetry, read_frame, write_frame,
    FrameStreamError, LiveLinkError, SimMode, EODF_MAGIC,
};
use serde_json::json;
use std::io::Write;
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

#[test]
fn loopback_live_link_roundtrip_and_f4_mode_toggle() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().unwrap().port();

    let server = thread::spawn(move || {
        for _ in 0..5 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let req = read_frame(&mut stream).expect("read request frame");
            let cmd = req.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
            let reply = match cmd {
                "hello" => json!({"ok": true, "version": 1}),
                "world.full_state" => json!({
                    "ok": true,
                    "screen": "race",
                    "map_name": "ANOKA",
                    "renderer_backend": "plume_vulkan",
                    "fps": 120.0,
                    "frame_time_ms": 8.3,
                    "paused": false
                }),
                "sim" | "freecam" => json!({"ok": true}),
                _ => json!({"ok": false}),
            };
            write_frame(&mut stream, &reply).expect("write reply frame");
        }
    });

    let timeout = Duration::from_secs(2);
    let hello = ping(port, timeout).expect("ping loopback server");
    assert_eq!(hello["ok"], true);

    let telemetry = query_world_telemetry(port, timeout).expect("query telemetry");
    assert_eq!(telemetry.map_name, "ANOKA");
    assert_eq!(telemetry.renderer_backend, "plume_vulkan");
    assert!(telemetry.fps >= 60.0);

    apply_sim_mode(port, SimMode::EditPaused, timeout).expect("pause sim");
    apply_sim_mode(port, SimMode::Drive, timeout).expect("drive sim");
    server.join().unwrap();
}

#[test]
fn negative_live_link_rejects_oversized_frame_and_unreachable_port() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let bad_server = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = read_frame(&mut stream);
            // Send an illegal 256 MiB length header (> 16 MiB cap).
            let bogus_len: u32 = 256 * 1024 * 1024;
            let _ = stream.write_all(&bogus_len.to_le_bytes());
        }
    });

    let err = ping(port, Duration::from_secs(2)).unwrap_err();
    assert!(matches!(err, LiveLinkError::InvalidFrameLength(_)));
    bad_server.join().unwrap();

    // Verify connecting to an unused port fails cleanly with Connect error.
    let closed_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let unused_port = closed_listener.local_addr().unwrap().port();
    drop(closed_listener);
    let conn_err = ping(unused_port, Duration::from_millis(300)).unwrap_err();
    assert!(matches!(conn_err, LiveLinkError::Connect { .. }));
}

#[test]
fn eodf_frame_header_parses_valid_and_rejects_corrupt() {
    let mut hdr = [0u8; 32];
    hdr[0..4].copy_from_slice(&EODF_MAGIC);
    hdr[4..8].copy_from_slice(&1u32.to_le_bytes());
    hdr[8..12].copy_from_slice(&32u32.to_le_bytes());
    hdr[12..16].copy_from_slice(&1280u32.to_le_bytes());
    hdr[16..20].copy_from_slice(&720u32.to_le_bytes());
    hdr[20..24].copy_from_slice(&(1280u32 * 4).to_le_bytes());
    hdr[24..32].copy_from_slice(&42u64.to_le_bytes());

    let parsed = parse_eodf_header(&hdr).expect("parse valid EODF header");
    assert_eq!(parsed.width, 1280);
    assert_eq!(parsed.height, 720);
    assert_eq!(parsed.sequence, 42);

    assert_eq!(parse_eodf_header(&[0u8; 8]), Err(FrameStreamError::TooSmall(8)));
    let mut bad_magic = hdr;
    bad_magic[0] = b'X';
    assert_eq!(parse_eodf_header(&bad_magic), Err(FrameStreamError::BadMagic));
}
