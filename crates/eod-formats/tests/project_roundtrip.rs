use eod_formats::{
    create_project_bundle, load_project_bundle, move_bundle_to_trash, save_project_bundle,
    slugify, track_id, BundleError, EodProjectFile, GameMode, InitialGroundPlanePreset,
    TrackOrigin, WeatherPreset, BUNDLE_SUBDIRS, EODPROJ_SCHEMA_VERSION,
};
use std::fs;
use tempfile::tempdir;

#[test]
fn slug_and_track_id_match_wf2_rules() {
    assert_eq!(slugify("My Cool Track"), "my_cool_track");
    assert_eq!(slugify("  Forest   Rally! "), "forest_rally");
    assert_eq!(track_id("Forest Rally", "Track 1"), "forest_rally__track_1");
}

#[test]
fn golden_fixture_roundtrip_is_lossless() {
    let raw = include_str!("fixtures/blank_track_v1.eodproj.json");
    let parsed: EodProjectFile = serde_json::from_str(raw).expect("parse golden fixture");
    assert_eq!(parsed.schema_version, EODPROJ_SCHEMA_VERSION);
    assert_eq!(parsed.settings.slug, "forest_rally");
    assert_eq!(parsed.tracks.len(), 1);
    assert_eq!(parsed.tracks[0].track_id, "forest_rally__track_1");

    let constructed = EodProjectFile::new(
        "Forest Rally",
        "A rally through a dense forest",
        "Modder",
        "1.0.0",
        "Track 1",
        GameMode::Racing,
        WeatherPreset::BrightDay,
        TrackOrigin::Blank {
            initial_ground_plane: InitialGroundPlanePreset::Km5,
        },
    );
    assert_eq!(parsed, constructed);
}

#[test]
fn single_bundle_layout_and_trash_roundtrip() {
    let tmp = tempdir().unwrap();
    let project = EodProjectFile::new(
        "Figure 8 Chaos",
        "Unbounded dirt sandbox",
        "Monty",
        "0.1.0",
        "Main Bowl",
        GameMode::Derby,
        WeatherPreset::Overcast,
        TrackOrigin::Blank {
            initial_ground_plane: InitialGroundPlanePreset::Custom { extent_km: 25.0 },
        },
    );

    let bundle_dir = create_project_bundle(tmp.path(), &project).unwrap();
    assert!(bundle_dir.ends_with("figure_8_chaos.eodproj"));
    assert!(bundle_dir.join("project.json").is_file());
    for sub in BUNDLE_SUBDIRS {
        assert!(bundle_dir.join(sub).is_dir(), "missing bundle subdir {sub}");
    }
    assert!(bundle_dir.join("source/tracks/main_bowl").is_dir());

    let mut loaded = load_project_bundle(&bundle_dir).unwrap();
    assert_eq!(loaded, project);

    loaded.settings.description = "Updated description".into();
    save_project_bundle(&bundle_dir, &loaded).unwrap();
    let reloaded = load_project_bundle(&bundle_dir).unwrap();
    assert_eq!(reloaded.settings.description, "Updated description");

    let trash_dir = tmp.path().join("trash");
    let trashed = move_bundle_to_trash(&bundle_dir, Some(&trash_dir)).unwrap();
    assert!(!bundle_dir.exists());
    assert!(trashed.join("project.json").is_file());
}

#[test]
fn older_schema_creates_bak_and_migrates_forward() {
    let tmp = tempdir().unwrap();
    let bundle_dir = tmp.path().join("legacy.eodproj");
    fs::create_dir_all(&bundle_dir).unwrap();
    let legacy_json = include_str!("fixtures/blank_track_v1.eodproj.json")
        .replace("\"schema_version\": 1", "\"schema_version\": 0");
    fs::write(bundle_dir.join("project.json"), &legacy_json).unwrap();

    let migrated = load_project_bundle(&bundle_dir).unwrap();
    assert_eq!(migrated.schema_version, EODPROJ_SCHEMA_VERSION);
    assert!(bundle_dir.join("project.v0.json.bak").is_file());
}

#[test]
fn future_schema_is_rejected_cleanly() {
    let tmp = tempdir().unwrap();
    let bundle_dir = tmp.path().join("future.eodproj");
    fs::create_dir_all(&bundle_dir).unwrap();
    let future_json = include_str!("fixtures/blank_track_v1.eodproj.json")
        .replace("\"schema_version\": 1", "\"schema_version\": 99");
    fs::write(bundle_dir.join("project.json"), &future_json).unwrap();

    let err = load_project_bundle(&bundle_dir).unwrap_err();
    assert!(matches!(
        err,
        BundleError::UnsupportedFutureSchema { found: 99, .. }
    ));
}
