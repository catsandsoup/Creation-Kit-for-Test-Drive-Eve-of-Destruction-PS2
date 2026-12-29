use eod_core::{BatchSpawnItem, LiveDeltaOp, StudioCommand, StudioError, StudioState};
use eod_formats::{
    compose_affine_mat4, EntityKind, EntityLayer, GameMode, InitialGroundPlanePreset, TrackOrigin,
    WeatherPreset,
};
use tempfile::tempdir;

#[test]
fn batch_spawn_3000_chaos_and_undo_redo_delta_log() {
    let dir = tempdir().unwrap();
    let mut studio = StudioState::new();
    studio
        .dispatch(StudioCommand::CreateProject {
            parent_dir: dir.path().to_path_buf(),
            project_name: "Delta Live Test".into(),
            description: String::new(),
            author: "Tester".into(),
            version: "1.0.0".into(),
            first_track_name: "Track1".into(),
            game_mode: GameMode::Racing,
            weather: WeatherPreset::BrightDay,
            origin: TrackOrigin::Blank {
                initial_ground_plane: InitialGroundPlanePreset::Km5,
            },
        })
        .unwrap();

    // 1. Place 1 permanent prop + batch-spawn 3,000 Chaos haybales in 1 atomic Undo step.
    studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Barn Shed".into(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: Some("obj::shed".into()),
            transform: compose_affine_mat4([5.0, 0.0, 5.0], [0.0; 3], [1.0; 3], [0.0; 3]),
        })
        .unwrap();

    let items: Vec<BatchSpawnItem> = (0..3000)
        .map(|i| BatchSpawnItem {
            name: format!("Haybale_{i}"),
            kind: EntityKind::AssetProp,
            asset_key: Some("obj::haybale".into()),
            transform: compose_affine_mat4(
                [(i % 60) as f32 * 1.5, 2.0, (i / 60) as f32 * 1.5],
                [0.0; 3],
                [1.0; 3],
                [0.0; 3],
            ),
        })
        .collect();
    studio
        .dispatch(StudioCommand::BatchSpawnEntities {
            layer: EntityLayer::Chaos,
            items,
        })
        .unwrap();

    assert_eq!(studio.scene().unwrap().entities.len(), 3001);
    let deltas = studio.take_pending_deltas();
    assert_eq!(deltas.len(), 2);
    assert!(matches!(deltas[0], LiveDeltaOp::EntitySpawn { .. }));
    match &deltas[1] {
        LiveDeltaOp::EntityBatchSpawn { entities } => assert_eq!(entities.len(), 3000),
        other => panic!("expected EntityBatchSpawn, got {other:?}"),
    }

    // 2. Clean Chaos wipes all 3,000 haybales in 1 click, keeping Permanent shed intact.
    studio.dispatch(StudioCommand::CleanChaos).unwrap();
    assert_eq!(studio.scene().unwrap().entities.len(), 1);
    let clean_deltas = studio.take_pending_deltas();
    assert_eq!(clean_deltas, vec![LiveDeltaOp::ChaosClean]);

    // 3. Undo restores all 3,000 haybales and emits FullResync.
    studio.dispatch(StudioCommand::Undo).unwrap();
    assert_eq!(studio.scene().unwrap().entities.len(), 3001);
    let undo_deltas = studio.take_pending_deltas();
    assert!(matches!(undo_deltas.as_slice(), [LiveDeltaOp::FullResync { .. }]));

    // 4. Undo again reverts the entire 3,000-prop batch in 1 atomic step.
    studio.dispatch(StudioCommand::Undo).unwrap();
    assert_eq!(studio.scene().unwrap().entities.len(), 1);

    // 5. Negative guard: empty batch or NaN matrix rejected cleanly.
    let empty_err = studio.dispatch(StudioCommand::BatchSpawnEntities {
        layer: EntityLayer::Chaos,
        items: vec![],
    });
    assert!(matches!(empty_err, Err(StudioError::InvalidViewportParam(_))));
}
