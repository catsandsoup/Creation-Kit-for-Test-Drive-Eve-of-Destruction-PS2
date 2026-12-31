//! Golden round-trip, lifecycle hook, and drop-in importer sandbox tests for `PLAT-PLUGIN-01`.

use std::path::Path;
use std::time::Duration;

use eod_core::{execute_query, StudioCommand, StudioQuery, StudioQueryResponse, StudioState};
use eod_formats::{GameMode, InitialGroundPlanePreset, TrackOrigin, WeatherPreset};
use eod_plugin_api::{
    stage_and_run_importer, validate_wasm_module_bytes, ImporterSandboxError,
    ImporterStagingManifest, LifecycleHook, PluginError, PluginHookContext, PluginHost,
    PluginManifest, ReferenceChaosAuditPlugin,
};

fn new_temp_studio(dir: &Path) -> (StudioState, std::path::PathBuf) {
    let mut studio = StudioState::new();
    let out = studio
        .dispatch(StudioCommand::CreateProject {
            parent_dir: dir.to_path_buf(),
            project_name: "PluginTrack".into(),
            description: String::new(),
            author: "QA".into(),
            version: "1.0.0".into(),
            first_track_name: "Track1".into(),
            game_mode: GameMode::Racing,
            weather: WeatherPreset::BrightDay,
            origin: TrackOrigin::Blank {
                initial_ground_plane: InitialGroundPlanePreset::Km5,
            },
        })
        .unwrap();
    let bundle = out.bundle_dir.unwrap();
    (studio, bundle)
}

#[test]
fn plugin_host_hooks_and_importer_sandbox_commit_atomically() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut studio, bundle) = new_temp_studio(tmp.path());

    // 1. Validate WASM module magic + PluginManifest golden round-trip
    validate_wasm_module_bytes("ref", b"\0asm\x01\x00\x00\x00").unwrap();
    let mut host = PluginHost::new();
    host.register(Box::new(ReferenceChaosAuditPlugin::default()));
    let manifest_json = serde_json::to_string(&host.manifests()[0]).unwrap();
    let decoded: PluginManifest = serde_json::from_str(&manifest_json).unwrap();
    assert_eq!(decoded, host.manifests()[0]);

    // 2. Dispatch OnPublish hook when chaos_count > 0 -> suggests CleanChaos + logs webhook
    let outputs = host
        .dispatch_hook(&PluginHookContext {
            hook: LifecycleHook::OnPublish,
            project_name: "PluginTrack".into(),
            active_track_id: "track_1".into(),
            entity_count: 3,
            chaos_count: 2,
        })
        .unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].commands, vec![StudioCommand::CleanChaos]);
    assert_eq!(host.webhook_log().len(), 1);

    // 3. Stage & run a real subprocess importer writing control/result.json
    let payload = r#"{"schema_version":1,"job_id":"job_ok","source_format":"wreckfest_obj","commands":[{"cmd":"spawn_entity","name":"ImportedRamp","kind":"asset_prop","layer":"permanent","asset_key":"obj::ramp"}]}"#;
    #[cfg(unix)]
    let report = {
        let script = format!("cat > \"$EOD_IMPORTER_RESULT_JSON\" <<'EOF'\n{payload}\nEOF");
        stage_and_run_importer(
            &bundle,
            "job_ok",
            Path::new("/bin/sh"),
            &["-c", &script],
            Duration::from_secs(5),
            &mut studio,
        )
        .unwrap()
    };
    #[cfg(windows)]
    let report = {
        let ps = format!("[System.IO.File]::WriteAllText($env:EOD_IMPORTER_RESULT_JSON, '{payload}')");
        stage_and_run_importer(
            &bundle,
            "job_ok",
            Path::new("powershell.exe"),
            &["-NoProfile", "-Command", &ps],
            Duration::from_secs(10),
            &mut studio,
        )
        .unwrap()
    };
    assert_eq!(report.commands_applied, 1);
    assert!(report.work_dir.exists());
    assert!(report.control_dir.join("request.json").exists());

    // Verify 1-step Undo reverses the imported entity cleanly
    let snap = match execute_query(&studio, StudioQuery::ActiveSceneSnapshot).unwrap() {
        StudioQueryResponse::SceneSnapshot { snapshot } => snapshot,
        _ => panic!("expected ActiveScene"),
    };
    assert_eq!(snap.permanent_count, 1);
    studio.dispatch(StudioCommand::Undo).unwrap();
    let snap_after = match execute_query(&studio, StudioQuery::ActiveSceneSnapshot).unwrap() {
        StudioQueryResponse::SceneSnapshot { snapshot } => snapshot,
        _ => panic!("expected ActiveScene"),
    };
    assert_eq!(snap_after.permanent_count, 0);

    // Golden round-trip of ImporterStagingManifest
    let manifest_raw = std::fs::read_to_string(report.control_dir.join("result.json")).unwrap();
    let parsed: ImporterStagingManifest = serde_json::from_str(&manifest_raw).unwrap();
    assert_eq!(parsed.source_format, "wreckfest_obj");
}

#[test]
fn negative_failed_timed_out_or_invalid_importer_leaves_zero_project_mutation() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut studio, bundle) = new_temp_studio(tmp.path());
    let rev_before = studio.scene_revision();

    // 1. Corrupt WASM header rejected cleanly
    assert!(matches!(
        validate_wasm_module_bytes("bad", b"NOT_WASM"),
        Err(PluginError::InvalidWasmMagic(_))
    ));

    // 2. Non-zero exit importer -> error, zero mutation
    #[cfg(unix)]
    let err_exit = stage_and_run_importer(
        &bundle,
        "job_fail",
        Path::new("/bin/sh"),
        &["-c", "echo boom >&2; exit 42"],
        Duration::from_secs(3),
        &mut studio,
    )
    .unwrap_err();
    #[cfg(windows)]
    let err_exit = stage_and_run_importer(
        &bundle,
        "job_fail",
        Path::new("cmd.exe"),
        &["/C", "echo boom 1>&2 & exit /b 42"],
        Duration::from_secs(5),
        &mut studio,
    )
    .unwrap_err();
    assert!(matches!(err_exit, ImporterSandboxError::NonZeroExit { code: Some(42), .. }));
    assert_eq!(studio.scene_revision(), rev_before);

    // 3. Timed-out importer -> killed & reaped cleanly, zero mutation
    #[cfg(unix)]
    let err_timeout = stage_and_run_importer(
        &bundle,
        "job_timeout",
        Path::new("/bin/sleep"),
        &["5"],
        Duration::from_millis(120),
        &mut studio,
    )
    .unwrap_err();
    #[cfg(windows)]
    let err_timeout = stage_and_run_importer(
        &bundle,
        "job_timeout",
        Path::new("ping.exe"),
        &["-n", "20", "127.0.0.1"],
        Duration::from_millis(150),
        &mut studio,
    )
    .unwrap_err();
    assert!(matches!(err_timeout, ImporterSandboxError::TimedOut(_)));
    assert_eq!(studio.scene_revision(), rev_before);

    // 4. Schema-invalid control/result.json -> rejected cleanly, zero mutation
    #[cfg(unix)]
    let err_schema = stage_and_run_importer(
        &bundle,
        "job_bad_json",
        Path::new("/bin/sh"),
        &["-c", r#"echo '{"schema_version":999,"commands":[]}' > "$EOD_IMPORTER_RESULT_JSON""#],
        Duration::from_secs(3),
        &mut studio,
    )
    .unwrap_err();
    #[cfg(windows)]
    let err_schema = stage_and_run_importer(
        &bundle,
        "job_bad_json",
        Path::new("powershell.exe"),
        &["-NoProfile", "-Command", r#"[System.IO.File]::WriteAllText($env:EOD_IMPORTER_RESULT_JSON, '{"schema_version":999,"commands":[]}')"#],
        Duration::from_secs(10),
        &mut studio,
    )
    .unwrap_err();
    assert!(matches!(err_schema, ImporterSandboxError::InvalidManifest(_)));
    assert_eq!(studio.scene_revision(), rev_before);
}
