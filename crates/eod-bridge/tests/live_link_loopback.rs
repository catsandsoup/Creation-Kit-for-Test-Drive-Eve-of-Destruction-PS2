use eod_bridge::{
    apply_sim_mode, encode_input_packet, parse_eodf_header, ping, query_world_telemetry,
    read_frame, set_freecam, write_frame, EditorInputSender, FrameStreamError, InputSocketError,
    LiveLinkError, SimMode, EODF_MAGIC, INPUT_PACKET_SIZE,
};
use serde_json::json;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

#[test]
fn loopback_live_link_roundtrip_and_f4_mode_toggle() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().unwrap().port();

    let server = thread::spawn(move || {
        let mut seen = Vec::new();
        for _ in 0..6 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let req = read_frame(&mut stream).expect("read request frame");
            let cmd = req.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
            let reply = match cmd {
                "hello" => json!({"ok": true, "version": 1}),
                "state" | "world.full_state" => json!({
                    "ok": true,
                    "screen": "race",
                    "map_name": "ANOKA",
                    "renderer_backend": "plume_vulkan",
                    "fps": 120.0,
                    "frame_time_ms": 8.3,
                    "paused": false,
                    "camera": {"pos": [120.0, 14.0, -340.0]}
                }),
                "sim" | "freecam" => json!({"ok": true}),
                _ => json!({"ok": false}),
            };
            write_frame(&mut stream, &reply).expect("write reply frame");
            seen.push(format!("{cmd} {}{}", req["op"].as_str().unwrap_or(""), req["on"]));
        }
        seen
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
    // Pausing frees the camera for editing; driving hands it back to the car before resuming.
    let seen = server.join().unwrap();
    assert_eq!(seen[2..], ["sim pausenull", "freecam true", "freecam false", "sim resumenull"]);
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

#[test]
fn loopback_freecam_stream_and_unix_drive_input_socket() {
    // 1. Verify freecam uses exact `on: true/false` + `pos`/`yaw`/`pitch` over real loopback TCP.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let mut received = Vec::new();
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_frame(&mut stream).unwrap();
            received.push(req);
            write_frame(&mut stream, &json!({"ok": true, "free_cam": true})).unwrap();
        }
        received
    });

    let timeout = Duration::from_secs(2);
    set_freecam(port, true, Some(([12.5, 8.0, -4.0], 1.2, -0.3)), timeout).unwrap();
    set_freecam(port, false, None, timeout).unwrap();
    let reqs = server.join().unwrap();
    assert_eq!(reqs[0]["cmd"], "freecam");
    assert_eq!(reqs[0]["on"], true);
    assert_eq!(reqs[0]["pos"][0], 12.5);
    assert_eq!(reqs[1]["on"], false);

    // 1b. Verify persistent TCP_NODELAY LiveLinkClient + single-slot FreecamStreamer coalescing
    // delivers the latest pose over a SINGLE accepted TCP connection with zero stale backlog.
    let p_listener = TcpListener::bind("127.0.0.1:0").expect("bind persistent loopback listener");
    let p_port = p_listener.local_addr().unwrap().port();
    let p_server = thread::spawn(move || {
        let (mut stream, _) = p_listener.accept().unwrap();
        let mut seen = Vec::new();
        while let Ok(req) = read_frame(&mut stream) {
            let x = req["pos"][0].as_f64().unwrap_or(0.0);
            seen.push(x);
            write_frame(&mut stream, &json!({"ok": true, "free_cam": true})).unwrap();
            if (x - 99.0).abs() < 1e-3 {
                break;
            }
        }
        seen
    });
    let client = std::sync::Arc::new(std::sync::Mutex::new(eod_bridge::LiveLinkClient::new(p_port)));
    let streamer = eod_bridge::FreecamStreamer::start(client);
    // Burst 50 rapid poses; single-slot coalescer must finish with 99.0 without queueing all 50.
    for i in 0..50 {
        streamer.push_pose([i as f32, 5.0, 0.0], 0.1, -0.1).unwrap();
    }
    streamer.push_pose([99.0, 5.0, 0.0], 0.1, -0.1).unwrap();
    let seen = p_server.join().unwrap();
    assert_eq!(seen.last().copied(), Some(99.0));
    assert!(seen.len() < 50, "expected single-slot coalescing, got {} frames", seen.len());
    drop(streamer);

    // 2. Verify 33-byte Unix datagram drive input packet over a real AF_UNIX socket.
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixDatagram;
        let sock_path = PathBuf::from(format!("/tmp/eod_ck_test_in_{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock_path);
        let receiver = UnixDatagram::bind(&sock_path).expect("bind test UnixDatagram");
        receiver
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();

        let sender = EditorInputSender::new(sock_path.clone()).expect("create input sender");
        // Press W (0x57), A (0x41), Space (0x20), Up Arrow (0x26).
        assert!(sender.send_snapshot(true, &[0x57, 0x41, 0x20, 0x26]).unwrap());
        let mut buf = [0u8; 64];
        let n = receiver.recv(&mut buf).expect("recv 33-byte packet");
        assert_eq!(n, INPUT_PACKET_SIZE);
        assert_eq!(buf[0], 1);
        assert_ne!(buf[1 + (0x57 / 8)] & (1 << (0x57 % 8)), 0);
        assert_ne!(buf[1 + (0x41 / 8)] & (1 << (0x41 % 8)), 0);
        assert_ne!(buf[1 + (0x20 / 8)] & (1 << (0x20 % 8)), 0);
        assert_ne!(buf[1 + (0x26 / 8)] & (1 << (0x26 % 8)), 0);

        // Unfocused snapshot clears all key bits atomically.
        assert!(sender.send_snapshot(false, &[0x57]).unwrap());
        let n2 = receiver.recv(&mut buf).expect("recv unfocused packet");
        assert_eq!(n2, INPUT_PACKET_SIZE);
        assert_eq!(buf[..INPUT_PACKET_SIZE], [0u8; INPUT_PACKET_SIZE]);
        let _ = std::fs::remove_file(&sock_path);
    }
}

#[test]
fn negative_freecam_and_input_socket_reject_nan_and_overlong_path() {
    let err = set_freecam(
        47777,
        true,
        Some(([f32::NAN, 0.0, 0.0], 0.0, 0.0)),
        Duration::from_millis(100),
    );
    assert!(matches!(err, Err(LiveLinkError::InvalidFrameLength(0))));

    let overlong = PathBuf::from(format!("/tmp/{}.sock", "a".repeat(120)));
    let path_err = EditorInputSender::new(overlong);
    assert!(matches!(path_err, Err(InputSocketError::PathTooLong(_))));

    // Unfocused packet must never leak key bits.
    let pkt = encode_input_packet(false, &[0x57, 0x44, 0x20]);
    assert_eq!(pkt, [0u8; INPUT_PACKET_SIZE]);
}
