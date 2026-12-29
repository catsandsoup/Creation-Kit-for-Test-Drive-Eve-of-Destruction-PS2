use eod_core::{StudioCommand, StudioError, StudioState, TrackEditMode};
use eod_formats::{
    compose_affine_mat4, EntityKind, EntityLayer, GameMode, InitialGroundPlanePreset, TrackOrigin,
    WeatherPreset, MAT4_IDENTITY,
};
use tempfile::tempdir;

fn make_open_studio(tmp: &tempfile::TempDir) -> (StudioState, std::path::PathBuf) {
    let mut studio = StudioState::new();
    let res = studio
        .dispatch(StudioCommand::CreateProject {
            parent_dir: tmp.path().to_path_buf(),
            project_name: "Forest Rally".into(),
            description: "Scene edit test".into(),
            author: "Modder".into(),
            version: "1.0.0".into(),
            first_track_name: "Track 1".into(),
            game_mode: GameMode::Racing,
            weather: WeatherPreset::BrightDay,
            origin: TrackOrigin::Blank {
                initial_ground_plane: InitialGroundPlanePreset::Km5,
            },
        })
        .unwrap();
    (studio, res.bundle_dir.unwrap())
}

#[test]
fn scene_edit_mat4_skew_layers_clean_chaos_and_save_all() {
    let tmp = tempdir().unwrap();
    let (mut studio, bundle_dir) = make_open_studio(&tmp);

    // Spawn a Permanent prop and a Permanent selectable invisible height barrier.
    studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Water Tower".into(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: Some("univ/TRK/ANOKA/graf_0x123".into()),
            transform: MAT4_IDENTITY,
        })
        .unwrap();
    studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Ceiling Cap".into(),
            kind: EntityKind::InvisibleHeightBarrier,
            layer: EntityLayer::Permanent,
            asset_key: None,
            transform: compose_affine_mat4([0.0, 20.0, 0.0], [0.0, 0.0, 0.0], [50.0, 1.0, 50.0], [0.0; 3]),
        })
        .unwrap();
    assert!(studio.dirty_modes().contains(&TrackEditMode::SceneEdit));

    // Apply full mat4 affine transform with non-uniform scale + skew.
    let skewed = compose_affine_mat4(
        [12.5, 0.0, -8.25],
        [5.0, 45.0, 0.0],
        [2.0, 1.5, 0.75],
        [0.25, -0.1, 0.15],
    );
    studio
        .dispatch(StudioCommand::SetEntityTransform {
            entity_id: 1,
            transform: skewed,
        })
        .unwrap();
    assert_eq!(studio.scene().unwrap().entities[0].transform, skewed);

    // Spawn a Chaos haybale and verify SaveAll persists ONLY Permanent entities.
    studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Chaos Haybale".into(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Chaos,
            asset_key: Some("univ/RES/RACE/W_haybl".into()),
            transform: MAT4_IDENTITY,
        })
        .unwrap();
    assert_eq!(studio.scene().unwrap().entities.len(), 3);

    studio.dispatch(StudioCommand::SaveAll).unwrap();
    assert!(!studio.is_dirty());

    // Reloading from disk must contain only the 2 Permanent entities (zero Chaos pollution).
    let mut reloaded = StudioState::new();
    reloaded
        .dispatch(StudioCommand::OpenProject {
            bundle_dir: bundle_dir.clone(),
        })
        .unwrap();
    assert_eq!(reloaded.scene().unwrap().entities.len(), 2);
    assert_eq!(reloaded.scene().unwrap().entities[0].transform, skewed);

    // 1-click CleanChaos + 1-step Undo restores the Chaos entity cleanly.
    studio.dispatch(StudioCommand::CleanChaos).unwrap();
    assert_eq!(studio.scene().unwrap().entities.len(), 2);
    studio.dispatch(StudioCommand::Undo).unwrap();
    assert_eq!(studio.scene().unwrap().entities.len(), 3);

    // Invisible height barrier is freely deletable.
    studio
        .dispatch(StudioCommand::DeleteEntity { entity_id: 2 })
        .unwrap();
    assert_eq!(studio.scene().unwrap().entities.len(), 2);
}

#[test]
fn negative_scene_edit_guards_reject_singular_nan_and_frozen_edits() {
    let tmp = tempdir().unwrap();
    let (mut studio, _) = make_open_studio(&tmp);

    // Reject NaN transform.
    let mut nan_mat = MAT4_IDENTITY;
    nan_mat[12] = f32::NAN;
    let err = studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Bad".into(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: None,
            transform: nan_mat,
        })
        .unwrap_err();
    assert!(matches!(err, StudioError::InvalidTransform));

    // Reject singular (zero-scale) transform.
    let zero_scale = compose_affine_mat4([0.0; 3], [0.0; 3], [0.0, 1.0, 1.0], [0.0; 3]);
    let err = studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Zero".into(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: None,
            transform: zero_scale,
        })
        .unwrap_err();
    assert!(matches!(err, StudioError::InvalidTransform));

    // Spawn and freeze an entity, then verify transform and delete are rejected.
    studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Locked Barrier".into(),
            kind: EntityKind::InvisibleTrackBarrier,
            layer: EntityLayer::Permanent,
            asset_key: None,
            transform: MAT4_IDENTITY,
        })
        .unwrap();
    studio
        .dispatch(StudioCommand::UpdateEntityMeta {
            entity_id: 1,
            name: None,
            visible: None,
            frozen: Some(true),
            layer: None,
        })
        .unwrap();
    assert!(matches!(
        studio.dispatch(StudioCommand::DeleteEntity { entity_id: 1 }),
        Err(StudioError::EntityFrozen(1))
    ));
    assert!(matches!(
        studio.dispatch(StudioCommand::SetEntityTransform {
            entity_id: 1,
            transform: MAT4_IDENTITY,
        }),
        Err(StudioError::EntityFrozen(1))
    ));
}

#[test]
fn command_lifecycle_dirty_undo_redo_save_and_trash() {
    let tmp = tempdir().unwrap();
    let mut studio = StudioState::new();

    let create_cmd = StudioCommand::CreateProject {
        parent_dir: tmp.path().to_path_buf(),
        project_name: "Forest Rally".into(),
        description: "Initial".into(),
        author: "Modder".into(),
        version: "1.0.0".into(),
        first_track_name: "Track 1".into(),
        game_mode: GameMode::Racing,
        weather: WeatherPreset::BrightDay,
        origin: TrackOrigin::Blank {
            initial_ground_plane: InitialGroundPlanePreset::Km5,
        },
    };
    let serialized = serde_json::to_string(&create_cmd).unwrap();
    let deserialized: StudioCommand = serde_json::from_str(&serialized).unwrap();
    assert_eq!(create_cmd, deserialized);

    let created = studio.dispatch(create_cmd).unwrap();
    assert!(!created.dirty);
    let bundle_dir = created.bundle_dir.unwrap();

    studio
        .dispatch(StudioCommand::UpdateProjectSettings {
            description: Some("Edited".into()),
            author: None,
            version: Some("1.1.0".into()),
            thumbnail_path: None,
        })
        .unwrap();
    assert!(studio.is_dirty());
    assert_eq!(studio.project().unwrap().settings.description, "Edited");

    studio.dispatch(StudioCommand::Undo).unwrap();
    assert_eq!(studio.project().unwrap().settings.description, "Initial");

    studio.dispatch(StudioCommand::Redo).unwrap();
    assert_eq!(studio.project().unwrap().settings.description, "Edited");

    studio
        .dispatch(StudioCommand::AddTrack {
            track_name: "Stage2".into(),
            game_mode: GameMode::Derby,
            weather: WeatherPreset::Sunset,
            origin: TrackOrigin::Blank {
                initial_ground_plane: InitialGroundPlanePreset::Km10,
            },
        })
        .unwrap();
    assert_eq!(studio.project().unwrap().tracks.len(), 2);

    studio.dispatch(StudioCommand::SaveProject).unwrap();
    assert!(!studio.is_dirty());

    let trash_dir = tmp.path().join("trash");
    studio
        .dispatch(StudioCommand::RemoveProjectToTrash {
            bundle_dir: bundle_dir.clone(),
            trash_dir: Some(trash_dir),
        })
        .unwrap();
    assert!(studio.project().is_none());
    assert!(!bundle_dir.exists());
}
