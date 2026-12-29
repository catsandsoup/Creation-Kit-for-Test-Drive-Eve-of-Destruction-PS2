use eod_bridge::{
    decode_batch_spawn_binary, decode_bvh_patch_binary, encode_batch_spawn_binary,
    flush_deltas_over_client, write_frame, DeltaCodecError, LiveLinkClient, EODB_MAGIC,
    OPCODE_BATCH_SPAWN, OPCODE_BVH_PATCH,
};
use eod_core::LiveDeltaOp;
use eod_formats::{compose_affine_mat4, EntityKind, EntityLayer, SceneEntity};
use serde_json::{json, Value};
use std::io::Read;
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

fn read_raw_frame<R: Read>(r: &mut R) -> Option<Vec<u8>> {
    let mut hdr = [0u8; 4];
    r.read_exact(&mut hdr).ok()?;
    let len = u32::from_le_bytes(hdr) as usize;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).ok()?;
    Some(buf)
}

#[test]
fn loopback_hybrid_json_binary_deltas_and_resync() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().unwrap().port();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut json_cmds = Vec::new();
        let mut batch_count = 0usize;
        let mut bvh_count = 0usize;
        while let Some(buf) = read_raw_frame(&mut stream) {
            if buf.starts_with(&EODB_MAGIC) {
                let opcode = u16::from_le_bytes([buf[6], buf[7]]);
                if opcode == OPCODE_BATCH_SPAWN {
                    let ents = decode_batch_spawn_binary(&buf).expect("decode EODB batch");
                    batch_count += ents.len();
                } else if opcode == OPCODE_BVH_PATCH {
                    let patch = decode_bvh_patch_binary(&buf).expect("decode EODB BVH");
                    assert!(patch.triangles.len() == 12);
                    bvh_count += 1;
                }
                write_frame(&mut stream, &json!({"ok": true})).unwrap();
            } else {
                let v: Value = serde_json::from_slice(&buf).unwrap();
                let cmd = v["cmd"].as_str().unwrap_or("").to_string();
                let is_resync = cmd == "scene.resync";
                json_cmds.push(cmd);
                write_frame(&mut stream, &json!({"ok": true})).unwrap();
                if is_resync {
                    break;
                }
            }
        }
        (json_cmds, batch_count, bvh_count)
    });

    let shed = SceneEntity {
        id: 1,
        name: "Shed".into(),
        kind: EntityKind::AssetProp,
        layer: EntityLayer::Permanent,
        asset_key: Some("obj::shed".into()),
        transform: compose_affine_mat4([10.0, 0.0, 10.0], [0.0; 3], [1.0; 3], [0.2, 0.0, 0.0]),
        visible: true,
        frozen: false,
        retail_object: None,
    };
    let haybales: Vec<SceneEntity> = (0..3000)
        .map(|i| SceneEntity {
            id: 2 + i as u64,
            name: format!("Hay_{i}"),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Chaos,
            asset_key: Some("obj::haybale".into()),
            transform: compose_affine_mat4([i as f32 * 0.5, 1.0, 0.0], [0.0; 3], [1.0; 3], [0.0; 3]),
            visible: true,
            frozen: false,
            retail_object: None,
        })
        .collect();

    let mut client = LiveLinkClient::new(port);
    let timeout = Duration::from_secs(2);

    // 1. Sub-30ms gizmo drag coalescing + Permanent spawn (with local BVH patch) + 3,000-prop EODB batch + Clean Chaos.
    let deltas = vec![
        LiveDeltaOp::EntitySpawn { entity: shed.clone() },
        LiveDeltaOp::EntityTransform { entity_id: 1, transform: shed.transform, grabbing: true },
        LiveDeltaOp::EntityTransform { entity_id: 1, transform: compose_affine_mat4([12.0, 0.0, 10.0], [0.0; 3], [1.0; 3], [0.2, 0.0, 0.0]), grabbing: false },
        LiveDeltaOp::EntityBatchSpawn { entities: haybales },
        LiveDeltaOp::ChaosClean,
    ];
    let t0 = Instant::now();
    let report = flush_deltas_over_client(&mut client, &deltas, timeout).expect("flush hybrid deltas");
    let elapsed_ms = t0.elapsed().as_secs_f32() * 1000.0;
    assert!(report.engine_delta_supported);
    assert_eq!(report.coalesced_count, 1);
    assert_eq!(report.bvh_patches_sent, 1);
    assert!(elapsed_ms < 150.0, "hybrid 3,000-prop + BVH flush took {elapsed_ms:.1}ms");

    // 2. Full resync after reconnect (zero scene loss, zero map.load).
    let resync = vec![LiveDeltaOp::FullResync {
        track_id: "track_1".into(),
        entities: vec![shed],
    }];
    let resync_report = flush_deltas_over_client(&mut client, &resync, timeout).expect("flush resync");
    assert_eq!(resync_report.applied_count, 1);

    let (cmds, batch_count, bvh_count) = server.join().unwrap();
    assert_eq!(batch_count, 3000);
    assert_eq!(bvh_count, 1);
    assert!(!cmds.iter().any(|c| c == "map.load"), "zero PIE reload invariant violated");
    assert_eq!(
        cmds,
        vec!["entity.spawn", "entity.transform", "chaos.clean", "scene.resync"]
    );
}

#[test]
fn negative_delta_codec_rejects_corrupt_eodb_magic_oversized_batch_and_nan_mat4() {
    assert_eq!(
        decode_batch_spawn_binary(&[0u8; 4]),
        Err(DeltaCodecError::Truncated(4))
    );

    let mut bad_magic = vec![0u8; 16];
    bad_magic[0..4].copy_from_slice(b"NOPE");
    assert_eq!(
        decode_batch_spawn_binary(&bad_magic),
        Err(DeltaCodecError::BadMagic)
    );

    let mut bad_ent = SceneEntity {
        id: 1,
        name: "NaN".into(),
        kind: EntityKind::AssetProp,
        layer: EntityLayer::Chaos,
        asset_key: None,
        transform: eod_formats::MAT4_IDENTITY,
        visible: true,
        frozen: false,
        retail_object: None,
    };
    bad_ent.transform[12] = f32::NAN;
    assert_eq!(
        encode_batch_spawn_binary(&[bad_ent]),
        Err(DeltaCodecError::InvalidTransform)
    );

    let mut oversized = Vec::new();
    oversized.extend_from_slice(&EODB_MAGIC);
    oversized.extend_from_slice(&1u16.to_le_bytes());
    oversized.extend_from_slice(&OPCODE_BATCH_SPAWN.to_le_bytes());
    oversized.extend_from_slice(&(999_999u32).to_le_bytes());
    assert_eq!(
        decode_batch_spawn_binary(&oversized),
        Err(DeltaCodecError::BatchTooLarge(999_999))
    );
}
