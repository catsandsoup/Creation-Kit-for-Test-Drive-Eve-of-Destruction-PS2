//! Cut, copy, paste and duplicate: one Undo step each.

use eod_core::{StudioCommand as C, StudioError, StudioState};
use eod_formats::{EntityKind, EntityLayer, GameMode, InitialGroundPlanePreset, TrackOrigin, WeatherPreset, MAT4_IDENTITY};
use std::path::Path;

fn studio(dir: &Path, name: &str) -> StudioState {
    let mut s = StudioState::new();
    open_new(&mut s, dir, name);
    s
}

fn open_new(s: &mut StudioState, dir: &Path, name: &str) {
    s.dispatch(C::CreateProject {
        parent_dir: dir.to_path_buf(),
        project_name: name.into(),
        description: String::new(),
        author: "Tester".into(),
        version: "1.0.0".into(),
        first_track_name: "Track1".into(),
        game_mode: GameMode::Racing,
        weather: WeatherPreset::BrightDay,
        origin: TrackOrigin::Blank { initial_ground_plane: InitialGroundPlanePreset::Km5 },
    })
    .expect("create project");
}

fn place(s: &mut StudioState, key: &str, x: f32) -> u64 {
    let mut transform = MAT4_IDENTITY;
    transform[12] = x;
    s.dispatch(C::SpawnEntity {
        name: "Cone".into(),
        kind: EntityKind::AssetProp,
        layer: EntityLayer::Permanent,
        asset_key: Some(key.into()),
        transform,
    })
    .expect("place");
    s.scene().expect("scene").entities.last().expect("placed").id
}

fn spots(s: &StudioState) -> Vec<f32> {
    s.scene().expect("scene").entities.iter().map(|e| e.transform[12]).collect()
}

#[test]
fn cut_copy_paste_and_duplicate_are_one_undo_step_each() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut s = studio(dir.path(), "One");
    let id = place(&mut s, "univ/RES/RACE/W_Cone.mod", 10.0);

    s.dispatch(C::CopyEntity { entity_id: id }).expect("copy");
    s.dispatch(C::PasteEntity { position: None }).expect("paste");
    s.dispatch(C::PasteEntity { position: None }).expect("paste again");
    assert_eq!(spots(&s), [10.0, 12.0, 14.0], "copies stand beside the original, not inside it");
    s.dispatch(C::PasteEntity { position: Some([50.0, 1.0, 2.0]) }).expect("paste under the cursor");
    assert_eq!(spots(&s)[3], 50.0);
    s.dispatch(C::DuplicateEntity { entity_id: id }).expect("duplicate");
    assert_eq!(spots(&s).len(), 5);
    for left in (1..5).rev() {
        s.dispatch(C::Undo).expect("undo");
        assert_eq!(spots(&s).len(), left);
    }

    s.dispatch(C::CutEntity { entity_id: id }).expect("cut");
    assert!(spots(&s).is_empty());
    s.dispatch(C::PasteEntity { position: None }).expect("paste what was cut");
    assert_eq!(spots(&s), [10.0], "a cut object goes back to its own place");
    s.dispatch(C::Undo).expect("undo paste");
    s.dispatch(C::Undo).expect("undo cut");
    assert_eq!(spots(&s), [10.0]);
}

#[test]
fn negative_paste_refuses_nothing_bad_places_and_other_projects_models() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut s = studio(dir.path(), "One");
    assert!(matches!(s.dispatch(C::PasteEntity { position: None }), Err(StudioError::NothingCopied)));
    let id = place(&mut s, "custom/abc", 1.0);
    s.dispatch(C::UpdateEntityMeta { entity_id: id, name: None, visible: None, frozen: Some(true), layer: None }).expect("freeze");
    assert!(matches!(s.dispatch(C::CutEntity { entity_id: id }), Err(StudioError::EntityFrozen(_))));
    assert!(!s.can_paste(), "a refused cut leaves nothing to paste");
    s.dispatch(C::CopyEntity { entity_id: id }).expect("copying a frozen object is fine");
    let nowhere = Some([f32::NAN, 0.0, 0.0]);
    assert!(matches!(s.dispatch(C::PasteEntity { position: nowhere }), Err(StudioError::InvalidTransform)));
    open_new(&mut s, dir.path(), "Two");
    assert!(matches!(s.dispatch(C::PasteEntity { position: None }), Err(StudioError::ModelOfAnotherProject(_))));
    assert!(spots(&s).is_empty());
}
