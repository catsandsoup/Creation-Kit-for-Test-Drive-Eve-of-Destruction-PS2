use eod_core::{
    GizmoSpace, SelectionDisplayMode, StudioCommand, StudioError, StudioState, ViewportProjection,
    ViewportTool,
};
use eod_formats::{
    compose_affine_mat4, EntityKind, EntityLayer, GameMode, InitialGroundPlanePreset, TrackOrigin,
    WeatherPreset,
};
use tempfile::tempdir;

fn open_test_studio() -> (tempfile::TempDir, StudioState) {
    let dir = tempdir().unwrap();
    let mut studio = StudioState::new();
    studio
        .dispatch(StudioCommand::CreateProject {
            parent_dir: dir.path().to_path_buf(),
            project_name: "Scene View Test".to_string(),
            description: String::new(),
            author: "Tester".to_string(),
            version: "1.0.0".to_string(),
            first_track_name: "Track1".to_string(),
            game_mode: GameMode::Racing,
            weather: WeatherPreset::BrightDay,
            origin: TrackOrigin::Blank {
                initial_ground_plane: InitialGroundPlanePreset::Km5,
            },
        })
        .unwrap();
    (dir, studio)
}

#[test]
fn scene_view_tools_snapping_drop_to_ground_forge_snap_and_ruler() {
    let (_dir, mut studio) = open_test_studio();

    // Tool & Gizmo Space & Snapping toggles (Q/W/E/R, Skew, X, K).
    studio
        .dispatch(StudioCommand::SetViewportTool {
            tool: ViewportTool::Move,
        })
        .unwrap();
    assert_eq!(studio.viewport().tool, ViewportTool::Move);

    studio.dispatch(StudioCommand::ToggleGizmoSpace).unwrap();
    assert_eq!(studio.viewport().gizmo_space, GizmoSpace::Local);
    studio.dispatch(StudioCommand::ToggleGizmoSpace).unwrap();
    assert_eq!(studio.viewport().gizmo_space, GizmoSpace::World);

    studio.dispatch(StudioCommand::ToggleSnapping).unwrap();
    assert!(studio.viewport().snapping.enabled);
    assert_eq!(studio.viewport().snapping.move_step, [1.0, 1.0, 1.0]);
    assert_eq!(studio.viewport().snapping.rotate_deg, 15.0);
    assert_eq!(studio.viewport().snapping.scale_step, [1.0, 1.0, 1.0]);

    // Spawn two entities: target ramp (#1) and piece (#2) floating above ground.
    studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Ramp Base".to_string(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: Some("obj::ramp".to_string()),
            transform: compose_affine_mat4([10.0, 2.0, 0.0], [0.0; 3], [1.0; 3], [0.0; 3]),
        })
        .unwrap();
    studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Ramp Extension".to_string(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: Some("obj::ramp".to_string()),
            transform: compose_affine_mat4([18.0, 12.0, 3.0], [0.0; 3], [1.0; 3], [0.0; 3]),
        })
        .unwrap();

    // G / Alt+G Drop-to-Ground with surface normal alignment + atomic Undo/Redo.
    studio
        .dispatch(StudioCommand::DropEntityToGround {
            entity_id: 2,
            ground_y: 0.5,
            align_normal: Some([0.0, 0.96, 0.28]),
        })
        .unwrap();
    let ent2 = &studio.scene().unwrap().entities[1];
    assert!((ent2.transform[13] - 0.5).abs() < 1e-4);
    assert!((ent2.transform[5] - 0.96).abs() < 1e-2);

    studio.dispatch(StudioCommand::Undo).unwrap();
    assert!((studio.scene().unwrap().entities[1].transform[13] - 12.0).abs() < 1e-4);
    studio.dispatch(StudioCommand::Redo).unwrap();
    assert!((studio.scene().unwrap().entities[1].transform[13] - 0.5).abs() < 1e-4);

    // Forge piece snapping: snap #2 onto #1's +4m X socket.
    studio
        .dispatch(StudioCommand::SnapEntityToForgeSocket {
            entity_id: 2,
            target_entity_id: 1,
            offset_local: [4.0, 0.0, 0.0],
        })
        .unwrap();
    let snapped = &studio.scene().unwrap().entities[1];
    assert!((snapped.transform[12] - 14.0).abs() < 1e-4);
    assert!((snapped.transform[13] - 2.0).abs() < 1e-4);
    assert!((snapped.transform[14] - 0.0).abs() < 1e-4);

    // 3D Ruler measurements (session-scoped, non-undoable per WF2 scene_view.md).
    studio
        .dispatch(StudioCommand::AddRulerPoint {
            point: [0.0, 0.0, 0.0],
        })
        .unwrap();
    studio
        .dispatch(StudioCommand::AddRulerPoint {
            point: [3.0, 4.0, 0.0],
        })
        .unwrap();
    let segs = studio.viewport().ruler.segments();
    assert_eq!(segs.len(), 1);
    assert!((segs[0].length_m - 5.0).abs() < 1e-4);

    studio
        .dispatch(StudioCommand::MoveRulerPoint {
            index: 1,
            point: [0.0, 0.0, 10.0],
        })
        .unwrap();
    assert!((studio.viewport().ruler.segments()[0].length_m - 10.0).abs() < 1e-4);

    studio
        .dispatch(StudioCommand::SetViewportDisplay {
            selection_display: Some(SelectionDisplayMode::None),
            projection: Some(ViewportProjection::Orthographic),
        })
        .unwrap();
    assert_eq!(
        studio.viewport().selection_display,
        SelectionDisplayMode::None
    );
    assert_eq!(studio.viewport().projection, ViewportProjection::Orthographic);

    studio.dispatch(StudioCommand::ClearRuler).unwrap();
    assert!(studio.viewport().ruler.points.is_empty());
}

#[test]
fn negative_scene_view_rejects_invalid_snapping_ruler_and_frozen_drops() {
    let (_dir, mut studio) = open_test_studio();
    studio
        .dispatch(StudioCommand::SpawnEntity {
            name: "Frozen Prop".to_string(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: None,
            transform: eod_formats::MAT4_IDENTITY,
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

    // Non-positive or NaN snap steps must fail cleanly.
    let bad_move = studio.dispatch(StudioCommand::SetSnapping {
        enabled: Some(true),
        move_step: Some([0.0, 1.0, 1.0]),
        rotate_deg: None,
        scale_step: None,
        forge_snap: None,
    });
    assert!(matches!(bad_move, Err(StudioError::InvalidViewportParam(_))));

    let bad_rot = studio.dispatch(StudioCommand::SetSnapping {
        enabled: None,
        move_step: None,
        rotate_deg: Some(f32::NAN),
        scale_step: None,
        forge_snap: None,
    });
    assert!(matches!(bad_rot, Err(StudioError::InvalidViewportParam(_))));

    // Dropping or Forge-snapping a frozen entity must be rejected.
    let frozen_drop = studio.dispatch(StudioCommand::DropEntityToGround {
        entity_id: 1,
        ground_y: 0.0,
        align_normal: None,
    });
    assert!(matches!(frozen_drop, Err(StudioError::EntityFrozen(1))));

    let self_snap = studio.dispatch(StudioCommand::SnapEntityToForgeSocket {
        entity_id: 1,
        target_entity_id: 1,
        offset_local: [1.0, 0.0, 0.0],
    });
    assert!(matches!(self_snap, Err(StudioError::InvalidViewportParam(_))));

    // NaN ruler point or out-of-bounds move must fail cleanly.
    let nan_pt = studio.dispatch(StudioCommand::AddRulerPoint {
        point: [f32::NAN, 0.0, 0.0],
    });
    assert!(matches!(nan_pt, Err(StudioError::InvalidViewportParam(_))));

    let oob = studio.dispatch(StudioCommand::MoveRulerPoint {
        index: 99,
        point: [1.0, 2.0, 3.0],
    });
    assert!(matches!(oob, Err(StudioError::InvalidViewportParam(_))));
}

#[test]
fn one_drag_is_one_undo_step_and_cancel_leaves_nothing() {
    use eod_core::LiveDeltaOp;
    let (_dir, mut studio) = open_test_studio();
    let at = |x: f32| compose_affine_mat4([x, 0.0, 0.0], [0.0; 3], [1.0; 3], [0.0; 3]);
    let spawn = StudioCommand::SpawnEntity {
        name: "Crate".into(),
        kind: EntityKind::AssetProp,
        layer: EntityLayer::Permanent,
        asset_key: Some("univ/RES/RACE/W_tire.mod".into()),
        transform: at(0.0),
    };
    studio.dispatch(spawn).unwrap();
    let id = studio.scene().unwrap().entities[0].id;
    studio.take_pending_deltas();
    let x = |s: &StudioState| s.scene().unwrap().entities[0].transform[12];
    let drag = |s: &mut StudioState, to: &[f32]| {
        s.dispatch(StudioCommand::BeginGesture).unwrap();
        for &x in to {
            s.dispatch(StudioCommand::SetEntityTransform { entity_id: id, transform: at(x) }).unwrap();
        }
    };

    drag(&mut studio, &[1.0, 2.0, 3.0]);
    studio.dispatch(StudioCommand::EndGesture { cancel: false }).unwrap();
    // Mid-drag positions are marked as such; the last one asks the game to settle it.
    let grabbing: Vec<bool> = studio
        .take_pending_deltas()
        .iter()
        .map(|d| matches!(d, LiveDeltaOp::EntityTransform { grabbing: true, .. }))
        .collect();
    assert_eq!(grabbing, [true, true, true, false]);

    drag(&mut studio, &[9.0]);
    studio.dispatch(StudioCommand::EndGesture { cancel: true }).unwrap();
    assert_eq!(x(&studio), 3.0, "cancel puts it back");
    assert!(studio.dispatch(StudioCommand::Redo).is_err(), "a cancelled drag cannot be redone");
    assert!(studio.dispatch(StudioCommand::EndGesture { cancel: false }).is_err(), "nothing to end");

    studio.dispatch(StudioCommand::Undo).unwrap();
    assert_eq!(x(&studio), 0.0, "one Undo takes back the whole drag");
    studio.dispatch(StudioCommand::Redo).unwrap();
    assert_eq!(x(&studio), 3.0);
}
