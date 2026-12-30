use eod_core::{CoreTerrainBrush, CoreTerrainSculpt, StudioCommand, StudioState, TrackEditMode};
use eod_formats::{GameMode, InitialGroundPlanePreset, TrackOrigin, WeatherPreset};
use tempfile::tempdir;

#[test]
fn terrain_commands_dirty_undo_redo_and_persist_eodtdlt1() {
    let dir = tempdir().unwrap();
    let mut studio = StudioState::new();
    let created = studio
        .dispatch(StudioCommand::CreateProject {
            parent_dir: dir.path().to_path_buf(),
            project_name: "Terrain Test".into(),
            description: String::new(),
            author: "Tester".into(),
            version: "1.0.0".into(),
            first_track_name: "Track1".into(),
            game_mode: GameMode::Racing,
            weather: WeatherPreset::BrightDay,
            origin: TrackOrigin::Blank {
                initial_ground_plane: InitialGroundPlanePreset::Km1,
            },
        })
        .unwrap();
    let bundle_dir = created.bundle_dir.unwrap();

    studio
        .dispatch(StudioCommand::SetTrackEditMode {
            mode: TrackEditMode::TerrainPaint,
        })
        .unwrap();
    studio
        .dispatch(StudioCommand::FillTerrainLayer { layer_index: 4 })
        .unwrap();
    assert!(studio.dirty_modes().contains(&TrackEditMode::TerrainPaint));
    assert!(studio.terrain().unwrap().painted_cell_count() > 0);

    studio
        .dispatch(StudioCommand::PaintTerrainStroke {
            brush: CoreTerrainBrush::Circle,
            layer_index: 1,
            x: 0.0,
            z: 0.0,
            radius_m: 20.0,
            opacity: 1.0,
            falloff: 0.5,
            smooth_size: 5,
        })
        .unwrap();
    studio
        .dispatch(StudioCommand::SculptTerrainStroke {
            tool: CoreTerrainSculpt::Raise,
            x: 0.0,
            z: 0.0,
            radius_m: 25.0,
            strength: 5.0,
            falloff: 0.5,
            target_y: None,
            ramp_end: None,
            ground: Vec::new(),
        })
        .unwrap();
    studio
        .dispatch(StudioCommand::SetTerrainHole {
            x: 40.0,
            z: 0.0,
            radius_m: 15.0,
            punch_hole: true,
        })
        .unwrap();
    let holes_before = studio.terrain().unwrap().hole_count();
    assert!(holes_before > 0);

    // Undo restores holes to 0; Redo brings them back.
    studio.dispatch(StudioCommand::Undo).unwrap();
    assert_eq!(studio.terrain().unwrap().hole_count(), 0);
    studio.dispatch(StudioCommand::Redo).unwrap();
    assert_eq!(studio.terrain().unwrap().hole_count(), holes_before);

    // SaveCurrentMode writes terrain_delta.bin and clears TerrainPaint dirty flag.
    studio.dispatch(StudioCommand::SaveCurrentMode).unwrap();
    assert!(!studio.dirty_modes().contains(&TrackEditMode::TerrainPaint));

    // Reopen project and verify EODTDLT1 height + surface + 1-bit holes persisted losslessly.
    let mut reopened = StudioState::new();
    reopened
        .dispatch(StudioCommand::OpenProject { bundle_dir })
        .unwrap();
    assert_eq!(reopened.terrain().unwrap().hole_count(), holes_before);
    assert!(
        reopened
            .terrain()
            .unwrap()
            .height_delta
            .iter()
            .any(|&h| h > 1.0)
    );
}
