use eod_bridge::{
    decode_batch_spawn_binary, encode_batch_spawn_binary, flush_deltas_over_client, pick_world,
    read_frame, write_frame, DeltaCodecError, LiveLinkClient, EODB_MAGIC, OPCODE_BATCH_SPAWN,
};
use eod_core::LiveDeltaOp;
use eod_formats::{compose_affine_mat4, EntityKind, EntityLayer, RetailObjectRef, SceneEntity};
use serde_json::{json, Value};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Listens like the game does, answers each request with `answer`, and returns what it was sent.
fn game(count: usize, answer: fn(&Value) -> Value) -> (u16, JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        (0..count)
            .map(|_| {
                let req = read_frame(&mut stream).expect("read request");
                write_frame(&mut stream, &answer(&req)).unwrap();
                req
            })
            .collect()
    });
    (port, server)
}

fn prop(id: u64, layer: EntityLayer) -> SceneEntity {
    SceneEntity {
        id,
        name: format!("Prop {id}"),
        kind: EntityKind::AssetProp,
        layer,
        asset_key: Some("univ/TRK/ANOKA/graf_0x123c18".into()),
        transform: compose_affine_mat4([id as f32, 0.0, 10.0], [0.0; 3], [1.0; 3], [0.0; 3]),
        visible: true,
        frozen: false,
        retail_object: None,
    }
}

#[test]
fn edits_reach_the_game_in_order_without_reloading_the_track() {
    let (port, server) = game(6, |req| match req["cmd"].as_str() {
        Some("entity.spawn_batch") => json!({"ok": true, "applied": 3000, "failed": 0, "problems": []}),
        _ => json!({"ok": true}),
    });
    let moved = |x: f32, grabbing| LiveDeltaOp::EntityTransform {
        entity_id: 1,
        transform: compose_affine_mat4([x, 0.0, 10.0], [0.0; 3], [1.0; 3], [0.2, 0.0, 0.0]),
        grabbing,
    };
    let mut retail = prop(7, EntityLayer::Permanent);
    let origin = [7.0, 0.0, 10.0];
    retail.retail_object = Some(RetailObjectRef { model_offset: 0x123c18, origin, axes: None });
    let folder = SceneEntity { kind: EntityKind::Group, asset_key: None, ..prop(8, EntityLayer::Permanent) };
    let barrier = SceneEntity { kind: EntityKind::InvisibleTrackBarrier, asset_key: None, ..prop(9, EntityLayer::Permanent) };
    let deltas = vec![
        LiveDeltaOp::EntitySpawn { entity: folder.clone() },
        LiveDeltaOp::EntitySpawn { entity: prop(1, EntityLayer::Permanent) },
        moved(10.0, true),
        moved(12.0, false),
        LiveDeltaOp::EntityBatchSpawn { entities: (0..3000).map(|i| prop(2 + i, EntityLayer::Chaos)).collect() },
        LiveDeltaOp::ChaosClean,
    ];
    let mut client = LiveLinkClient::new(port);
    let wait = Duration::from_secs(2);
    let report = flush_deltas_over_client(&mut client, &deltas, wait).expect("send edits");
    assert_eq!((report.applied_count, report.failed_count, report.coalesced_count), (3003, 0, 1));
    assert!(report.problems.is_empty());

    let resync = [LiveDeltaOp::FullResync {
        track_id: "track_1".into(),
        environment: "ANOKA".into(),
        entities: vec![prop(1, EntityLayer::Permanent), retail, folder, barrier],
        removed_retail: vec![0x2af0],
    }];
    flush_deltas_over_client(&mut client, &resync, wait).expect("send whole scene");

    let sent = server.join().unwrap();
    let cmds: Vec<&str> = sent.iter().filter_map(|r| r["cmd"].as_str()).collect();
    // The game is asked once whether it has the model, not once per object.
    assert_eq!(cmds, ["model.have", "entity.spawn", "entity.transform", "entity.spawn_batch", "chaos.clean", "scene.resync"]);
    assert_eq!(sent[2]["transform"][12], 12.0, "only the newest drag position travels");
    // An untouched retail object is named to the game but not placed a second time.
    assert_eq!(sent[5]["environment"], "ANOKA");
    // Folders stay in the editor; invisible barriers are solid in the game, so they travel.
    let ids: Vec<_> = sent[5]["entities"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect();
    assert_eq!(ids, [json!(1), json!(9)]);
    assert_eq!(sent[5]["retail_ids"], json!([7, 0x123c18]));
    assert_eq!(sent[5]["removed_retail"], json!([0x2af0]));
}

#[test]
fn negative_refused_edits_are_never_reported_as_applied() {
    let (port, server) = game(5, |req| match req["cmd"].as_str() {
        Some("entity.spawn") => json!({"ok": false, "error": "Unknown command: entity.spawn"}),
        Some("entity.spawn_batch") => json!({"ok": false, "applied": 1, "failed": 1, "error": "The game has no model for x",
            "problems": [{"entity_id": 3, "error": "The game has no model for x"}]}),
        Some("world.raycast") => json!({"ok": false, "error": "The game has not drawn the track yet"}),
        _ => json!({"ok": false, "error": "That object is not in the game"}),
    });
    let deltas = [
        LiveDeltaOp::EntitySpawn { entity: prop(1, EntityLayer::Permanent) },
        LiveDeltaOp::EntityBatchSpawn { entities: vec![prop(2, EntityLayer::Chaos), prop(3, EntityLayer::Chaos)] },
        LiveDeltaOp::EntityDelete { entity_id: 9 },
    ];
    let link = Arc::new(Mutex::new(LiveLinkClient::new(port)));
    let report = flush_deltas_over_client(&mut link.lock().unwrap(), &deltas, Duration::from_secs(2)).unwrap();
    assert_eq!((report.applied_count, report.failed_count), (1, 3));
    assert_eq!(report.problems.len(), 3, "{:?}", report.problems);
    assert!(report.problems[0].contains("Update the game"));

    assert!(pick_world(&link, 0.5, 0.5, &[]).unwrap_err().contains("not drawn"));
    assert!(pick_world(&link, 1.5, 0.5, &[]).is_err());
    assert_eq!(server.join().unwrap().len(), 5);
}

/// Camera rows recorded from the running game (Anoka, free camera).
#[test]
fn cursor_pick_reads_the_games_own_camera_lens() {
    let (port, server) = game(1, |_| json!({
        "ok": true, "hit": true, "pos": [90.98, 6.57, -33.01], "normal": [0, 1, 0], "distance": 51.0, "entity_id": 7,
        "view": {
            "u": [0.002130239962799113, -0.0005434630311518814, 0.0003465252782284623, -0.07493844514682714],
            "v": [0.00037539711723032963, -0.0028038656515734436, 0.0005487163853528402, 0.04855030931299596],
            "w": [0.0016786832082691383, -0.0010852303898196691, 0.002453724360431231, 0.07966943230679124],
            "eye": [48.0, 30.0, -52.0]
        }
    }));
    let link = Arc::new(Mutex::new(LiveLinkClient::new(port)));
    let hit = pick_world(&link, 0.72, 0.32, &[]).unwrap();
    server.join().unwrap();
    assert_eq!(hit.entity_id, Some(7));
    let lens = hit.view.and_then(|v| v.lens()).expect("camera lens");
    assert!((lens.fov_deg - 66.7).abs() < 0.1, "{lens:?}");
    assert!((lens.aspect - 1.54).abs() < 0.01, "{lens:?}");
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

/// A player's model goes to the game as a file from the project, again after every reconnect.
#[test]
fn imported_models_are_handed_to_the_game_before_they_are_placed() {
    let key = eod_formats::custom_model_key(b"model");
    let bundle = std::env::temp_dir().join(format!("eod_model_supply_{}", std::process::id()));
    let file = eod_formats::custom_model_file(Some(&bundle), &key).unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"model").unwrap();
    let entity = SceneEntity { asset_key: Some(key.clone()), ..prop(1, EntityLayer::Permanent) };
    let deltas = [LiveDeltaOp::EntitySpawn { entity }];
    let wait = Duration::from_secs(2);
    let answer = |req: &Value| match req["cmd"].as_str() {
        Some("model.have") => json!({"ok": true, "missing": req["keys"]}),
        _ => json!({"ok": true}),
    };

    let (port, server) = game(4, answer);
    let mut client = LiveLinkClient::new(port);
    client.set_project_folder(Some(&bundle));
    flush_deltas_over_client(&mut client, &deltas, wait).unwrap();
    flush_deltas_over_client(&mut client, &deltas, wait).unwrap();
    let sent = server.join().unwrap();
    let cmds: Vec<&str> = sent.iter().filter_map(|r| r["cmd"].as_str()).collect();
    assert_eq!(cmds, ["model.have", "model.load", "entity.spawn", "entity.spawn"]);
    assert_eq!((sent[1]["asset_key"].as_str(), sent[1]["path"].as_str()), (Some(key.as_str()), file.to_str()));

    // A key that tries to leave the project is no model at all.
    assert!(eod_formats::custom_model_file(Some(&bundle), "custom/../../etc/passwd").is_none());
    std::fs::remove_dir_all(&bundle).unwrap();
}
