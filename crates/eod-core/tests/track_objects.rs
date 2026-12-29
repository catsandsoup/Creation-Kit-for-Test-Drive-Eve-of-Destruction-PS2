//! Track objects reported by the running game become ordinary, editable scene objects.

use eod_core::{StudioCommand, StudioState, TrackObjectInfo};
use eod_formats::{EntityLayer, GameMode, InitialGroundPlanePreset, Mat4, TrackOrigin, WeatherPreset, MAT4_IDENTITY};

fn at(x: f32) -> Mat4 {
    let mut m = MAT4_IDENTITY;
    m[12] = x;
    m
}

fn object(number: u32, name: &str, kind: &str, x: f32) -> TrackObjectInfo {
    let model_offset = if kind == "breakable" { 0 } else { number };
    TrackObjectInfo { number, name: name.into(), kind: kind.into(), model_offset, transform: at(x), in_race: true }
}

fn studio(dir: &std::path::Path) -> StudioState {
    let mut s = StudioState::new();
    s.dispatch(StudioCommand::CreateProject {
            parent_dir: dir.to_path_buf(),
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
    .expect("create project");
    s
}

fn adopt(s: &mut StudioState, objects: Vec<TrackObjectInfo>) -> Result<(), eod_core::StudioError> {
    let environment = s.active_environment();
    s.dispatch(StudioCommand::AdoptTrackObjects { environment, objects }).map(|_| ())
}

fn names(s: &StudioState) -> Vec<String> {
    s.scene().expect("scene").entities.iter().map(|e| e.name.clone()).collect()
}

#[test]
fn every_kind_of_track_object_joins_the_scene_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut s = studio(dir.path());
    let mut turned = object(0x8000_0002, "W_tire", "breakable", 3.0);
    turned.transform[0] = 0.0;
    turned.transform[2] = -1.0;
    turned.transform[8] = 1.0;
    turned.transform[10] = 0.0;
    let mut elsewhere = object(9, "other_9", "scenery", 9.0);
    elsewhere.in_race = false;
    let list = vec![
        object(0x2a66e8, "fence2_2a66e8", "scenery", 1.0),
        object(0x2a85f8, "fence2_2a85f8", "scenery", 2.0),
        object(0x1541e8, "l-flag_1541e8", "display", 4.0),
        turned,
        elsewhere,
    ];
    adopt(&mut s, list.clone()).expect("adopt");
    assert_eq!(names(&s), ["fence2 1", "fence2 2", "l-flag 1", "W_tire 1"]);
    assert!(s.scene().expect("scene").entities.iter().all(|e| e.is_untouched_retail()));
    assert!(!s.can_undo(), "nothing changed on the track, so there is nothing to undo");
    assert_eq!(s.take_pending_deltas().len(), 1, "the game must learn the new ids");

    adopt(&mut s, list).expect("adopt again");
    assert_eq!(names(&s).len(), 4);
    assert_eq!(s.pending_delta_count(), 0, "a second time must not disturb the game");
}

#[test]
fn deleted_and_undone_objects_keep_their_identity() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut s = studio(dir.path());
    s.dispatch(StudioCommand::SpawnEntity {
        name: "Mine".into(),
        kind: eod_formats::EntityKind::AssetProp,
        layer: EntityLayer::Permanent,
        asset_key: None,
        transform: at(0.0),
    })
    .expect("spawn");
    let list = vec![object(1, "wall_1", "scenery", 1.0), object(2, "wall_2", "scenery", 2.0)];
    adopt(&mut s, list.clone()).expect("adopt");
    let first = s.scene().expect("scene").entities[1].id;

    s.dispatch(StudioCommand::DeleteEntity { entity_id: first }).expect("delete");
    adopt(&mut s, list).expect("adopt again");
    assert_eq!(names(&s), ["Mine", "wall 2"], "a deleted object must not come back by itself");

    s.dispatch(StudioCommand::Undo).expect("undo delete");
    assert_eq!(names(&s), ["Mine", "wall 1", "wall 2"]);
    s.dispatch(StudioCommand::Undo).expect("undo spawn");
    assert_eq!(names(&s), ["wall 1", "wall 2"], "undoing older work must not take track objects away");
    s.dispatch(StudioCommand::Redo).expect("redo spawn");
    let ids: std::collections::HashSet<u64> = s.scene().expect("scene").entities.iter().map(|e| e.id).collect();
    assert_eq!((names(&s).len(), ids.len()), (3, 3), "every object needs its own id");
}

#[test]
fn negative_adopting_another_track_or_a_broken_position_changes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut s = studio(dir.path());
    let other = StudioCommand::AdoptTrackObjects {
        environment: "NOT_THIS_ONE".into(),
        objects: vec![object(1, "wall_1", "scenery", 1.0)],
    };
    assert!(s.dispatch(other).is_err());
    let mut broken = object(2, "wall_2", "scenery", 2.0);
    broken.transform[13] = f32::NAN;
    assert!(adopt(&mut s, vec![object(1, "wall_1", "scenery", 1.0), broken]).is_err());
    assert!(names(&s).is_empty());
}
