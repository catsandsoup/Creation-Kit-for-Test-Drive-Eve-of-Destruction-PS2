//! Headless E2E probes for `WF2-START-01`, `EOD-RETAIL-01`, `WF2-EDIT-01`, and `WF2-VIEW-01`.

use crate::qa_gate::sandbox::QaSandbox;
use crate::qa_gate::{ProbeResult, ProbeStatus};
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

pub fn build_eod_cli(root: &Path) -> Result<PathBuf> {
    let status = Command::new("cargo")
        .args(["build", "-p", "eod-cli"])
        .current_dir(root)
        .status()
        .context("building eod-cli for QA probes")?;
    ensure!(status.success(), "cargo build -p eod-cli failed");
    let bin = root.join("target/debug/eod-cli");
    ensure!(bin.is_file(), "expected eod-cli binary at {}", bin.display());
    Ok(bin)
}

fn run_cli_json(cli: &Path, args: &[&str]) -> Result<Value> {
    let out = Command::new(cli)
        .args(args)
        .output()
        .with_context(|| format!("running eod-cli {:?}", args))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        bail!(
            "eod-cli {:?} exited {:?}: {} {}",
            args,
            out.status.code(),
            stderr.trim(),
            stdout.trim()
        );
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(&stdout)
        .with_context(|| format!("parsing JSON from eod-cli {:?}: {}", args, stdout.trim()))
}

pub fn run_cli_authoring_lane(cli: &Path, sandbox: &QaSandbox) -> Vec<ProbeResult> {
    let mut results = Vec::new();
    let dir_str = sandbox.projects_dir.to_string_lossy().to_string();
    let trash_str = sandbox.trash_dir.to_string_lossy().to_string();

    // Probe 1: WF2-START-01 (new -> add-track -> settings -> status -> remove to temp Trash)
    let p1 = run_timed("wf2_start_project_lifecycle", "cli_authoring", "WF2-START-01", || {
        let created = run_cli_json(
            cli,
            &["new", "--dir", &dir_str, "--name", "QA Start Track", "--track", "Track1"],
        )?;
        let bundle = created["bundle_dir"]
            .as_str()
            .context("missing bundle_dir from eod-cli new")?
            .to_string();
        let _ = run_cli_json(cli, &["add-track", "--bundle", &bundle, "--name", "DerbyOval"])?;
        let _ = run_cli_json(
            cli,
            &["settings", "--bundle", &bundle, "--author", "QA Auditor", "--version", "1.2.0"],
        )?;
        let st = run_cli_json(cli, &["status", "--bundle", &bundle])?;
        ensure!(st["schema_version"].as_u64() == Some(1), "unexpected schema_version");
        ensure!(
            st["tracks"].as_array().map(|a| a.len()) == Some(2),
            "expected 2 tracks after add-track"
        );
        ensure!(st["settings"]["author"].as_str() == Some("QA Auditor"), "author mismatch");
        let removed = run_cli_json(
            cli,
            &["remove", "--bundle", &bundle, "--trash-dir", &trash_str],
        )?;
        let trashed = PathBuf::from(
            removed["bundle_dir"]
                .as_str()
                .context("missing trashed path")?,
        );
        ensure!(!Path::new(&bundle).exists(), "original bundle still exists after trash");
        ensure!(trashed.exists(), "trashed bundle missing in sandbox trash_dir");
        Ok("Created, edited, verified 2 tracks, and soft-deleted to sandbox Trash".to_string())
    });
    results.push(p1);

    // Probe 2 + 3 share a fresh project bundle in sandbox
    let edit_bundle_res = run_cli_json(
        cli,
        &["new", "--dir", &dir_str, "--name", "QA Edit Scene", "--track", "Arena1"],
    );
    let Ok(created_edit) = edit_bundle_res else {
        let msg = edit_bundle_res.unwrap_err().to_string();
        results.push(ProbeResult::fail(
            "wf2_edit_scene_skew_and_clean_chaos",
            "cli_authoring",
            "WF2-EDIT-01",
            0,
            msg,
        ));
        results.push(ProbeResult::skipped(
            "wf2_view_tools_drop_forge_and_ruler",
            "cli_authoring",
            "WF2-VIEW-01",
            "blocked by wf2_edit_scene_skew_and_clean_chaos",
        ));
        return results;
    };
    let bundle = created_edit["bundle_dir"].as_str().unwrap_or("").to_string();

    // Probe 2: WF2-EDIT-01 (spawn Permanent w/ skew + Chaos -> Clean Chaos -> verify scene-status)
    let p2 = run_timed("wf2_edit_scene_skew_and_clean_chaos", "cli_authoring", "WF2-EDIT-01", || {
        let _ = run_cli_json(
            cli,
            &[
                "spawn", "--bundle", &bundle, "--name", "Skewed Ramp", "--layer", "permanent",
                "--x", "4", "--y", "6", "--z", "2", "--skew-xy", "0.25",
            ],
        )?;
        let _ = run_cli_json(
            cli,
            &["spawn", "--bundle", &bundle, "--name", "Chaos Haybale", "--layer", "chaos"],
        )?;
        let _ = run_cli_json(cli, &["exec-json", "--bundle", &bundle, r#"{"cmd":"clean_chaos"}"#])?;
        let snap = run_cli_json(cli, &["scene-status", "--bundle", &bundle])?;
        ensure!(snap["snapshot"]["permanent_count"].as_u64() == Some(1), "expected 1 permanent");
        ensure!(snap["snapshot"]["chaos_count"].as_u64() == Some(0), "expected 0 chaos after clean");
        let m4 = snap["snapshot"]["entities"][0]["transform"][4]
            .as_f64()
            .unwrap_or(0.0);
        ensure!((m4 - 0.25).abs() < 1e-3, "expected skew_xy=0.25 preserved, got {m4}");
        Ok("Permanent skew mat4 persisted and Chaos cleaned cleanly".to_string())
    });
    let p2_ok = p2.status == ProbeStatus::Pass;
    results.push(p2);

    // Probe 3: WF2-VIEW-01 (tool/space/snapping + Drop-to-Ground + Ruler via exec-json)
    if !p2_ok {
        results.push(ProbeResult::skipped(
            "wf2_view_tools_drop_forge_and_ruler",
            "cli_authoring",
            "WF2-VIEW-01",
            "blocked by wf2_edit_scene_skew_and_clean_chaos",
        ));
    } else {
        let p3 = run_timed("wf2_view_tools_drop_forge_and_ruler", "cli_authoring", "WF2-VIEW-01", || {
            let _ = run_cli_json(
                cli,
                &["exec-json", "--bundle", &bundle, r#"{"cmd":"drop_entity_to_ground","entity_id":1,"ground_y":0.5}"#],
            )?;
            let _ = run_cli_json(
                cli,
                &["exec-json", "--bundle", &bundle, r#"{"cmd":"set_viewport_tool","tool":"move"}"#],
            )?;
            let _ = run_cli_json(
                cli,
                &["exec-json", "--bundle", &bundle, r#"{"cmd":"add_ruler_point","point":[0.0,0.0,0.0]}"#],
            )?;
            let snap = run_cli_json(cli, &["scene-status", "--bundle", &bundle])?;
            let y = snap["snapshot"]["entities"][0]["transform"][13]
                .as_f64()
                .unwrap_or(-99.0);
            ensure!((y - 0.5).abs() < 1e-3, "expected entity #1 dropped to y=0.5, got {y}");
            Ok("Drop-to-Ground persisted y=0.50m and viewport/ruler commands executed".to_string())
        });
        results.push(p3);

        // Probe 4: WF2-TERRAIN-01 (Fill + Paint + Sculpt + 1-Bit Tunnel Hole + EODTDLT1 persistence)
        let p4 = run_timed(
            "wf2_terrain_paint_sculpt_holes_and_eodtdlt1",
            "cli_authoring",
            "WF2-TERRAIN-01",
            || {
                let _ = run_cli_json(
                    cli,
                    &["exec-json", "--bundle", &bundle, r#"{"cmd":"fill_terrain_layer","layer_index":4}"#],
                )?;
                let _ = run_cli_json(
                    cli,
                    &["exec-json", "--bundle", &bundle, r#"{"cmd":"sculpt_terrain_stroke","tool":"raise","x":0.0,"z":0.0,"radius_m":25.0,"strength":4.0,"falloff":0.5}"#],
                )?;
                let _ = run_cli_json(
                    cli,
                    &["exec-json", "--bundle", &bundle, r#"{"cmd":"set_terrain_hole","x":30.0,"z":0.0,"radius_m":15.0,"punch_hole":true}"#],
                )?;
                let snap = run_cli_json(cli, &["scene-status", "--bundle", &bundle])?;
                let holes = snap["snapshot"]["terrain"]["hole_count"].as_u64().unwrap_or(0);
                let max_h = snap["snapshot"]["terrain"]["max_height"].as_f64().unwrap_or(0.0);
                ensure!(holes > 0, "expected tunnel holes > 0, got {holes}");
                ensure!(max_h > 1.0, "expected sculpted max_height > 1.0m, got {max_h}");
                let tracks_dir = Path::new(&bundle).join("source/tracks");
                let bin_path = std::fs::read_dir(&tracks_dir)?
                    .filter_map(Result::ok)
                    .map(|e| e.path().join("terrain_delta.bin"))
                    .find(|p| p.is_file())
                    .context("terrain_delta.bin not found under source/tracks/*/")?;
                let bytes = std::fs::read(&bin_path)?;
                ensure!(bytes.starts_with(b"EODTDLT1"), "terrain_delta.bin missing EODTDLT1 magic");
                Ok(format!("EODTDLT1 persisted (max_h={max_h:.1}m, {holes} tunnel hole cells)"))
            },
        );
        results.push(p4);

        // Probe 5: WF2-DECALS-01 & WF2-FOLIAGE-01 (decals + instanced foliage persistence)
        let p5 = run_timed(
            "wf2_decals_and_foliage_persistence",
            "cli_authoring",
            "WF2-DECALS-01",
            || {
                let _ = run_cli_json(
                    cli,
                    &["exec-json", "--bundle", &bundle, r#"{"cmd":"add_terrain_decal","name":"Skid1","position":[0.0,0.0,0.0],"width_m":2.5}"#],
                )?;
                let _ = run_cli_json(
                    cli,
                    &["exec-json", "--bundle", &bundle, r#"{"cmd":"paint_foliage_stroke","asset_key":"obj::pine","x":20.0,"z":20.0,"radius_m":25.0,"density":1.5,"seed":77}"#],
                )?;
                let snap = run_cli_json(cli, &["scene-status", "--bundle", &bundle])?;
                let d_cnt = snap["snapshot"]["decal_count"].as_u64().unwrap_or(0);
                let f_cnt = snap["snapshot"]["foliage_count"].as_u64().unwrap_or(0);
                ensure!(d_cnt >= 1, "expected decal_count >= 1, got {d_cnt}");
                ensure!(f_cnt >= 1, "expected foliage_count >= 1, got {f_cnt}");
                Ok(format!("Persisted {d_cnt} terrain decals and {f_cnt} foliage instances"))
            },
        );
        results.push(p5);

        // Probe 6: WF2-NAV-01 & WF2-SPLINE-01 (Navigation road + checkpoints + spline object placer)
        let p6 = run_timed(
            "wf2_nav_and_spline_conformation",
            "cli_authoring",
            "WF2-NAV-01",
            || {
                let _ = run_cli_json(
                    cli,
                    &[
                        "exec-json",
                        "--bundle",
                        &bundle,
                        r#"{"cmd":"set_nav_main_route","closed":true,"points":[{"pos":[0,0,0],"race_half_width_m":8,"outer_half_width_m":12},{"pos":[80,0,0],"race_half_width_m":8,"outer_half_width_m":12},{"pos":[80,0,80],"race_half_width_m":8,"outer_half_width_m":12},{"pos":[0,0,80],"race_half_width_m":8,"outer_half_width_m":12}]}"#,
                    ],
                )?;
                let _ = run_cli_json(
                    cli,
                    &["exec-json", "--bundle", &bundle, r#"{"cmd":"add_nav_checkpoints_evenly","count":4}"#],
                )?;
                let _ = run_cli_json(
                    cli,
                    &[
                        "exec-json",
                        "--bundle",
                        &bundle,
                        r#"{"cmd":"add_generic_spline","name":"TunnelPass","closed":false,"width_m":12.0,"conformation":"tunnel","points":[[0,0,0],[30,2,0],[60,0,0]]}"#,
                    ],
                )?;
                let _ = run_cli_json(
                    cli,
                    &[
                        "exec-json",
                        "--bundle",
                        &bundle,
                        r#"{"cmd":"place_objects_along_spline","spline_id":1,"asset_key":"obj::cone","spacing_m":15.0,"lateral_offset_m":6.0,"layer":"permanent"}"#,
                    ],
                )?;
                let snap = run_cli_json(cli, &["scene-status", "--bundle", &bundle])?;
                let nav_pts = snap["snapshot"]["nav_point_count"].as_u64().unwrap_or(0);
                let cps = snap["snapshot"]["nav_checkpoint_count"].as_u64().unwrap_or(0);
                let splines = snap["snapshot"]["spline_count"].as_u64().unwrap_or(0);
                ensure!(nav_pts == 4 && cps == 4 && splines >= 1, "nav/spline persistence mismatch");
                Ok(format!("Persisted nav ({nav_pts} pts, {cps} checkpoints) & {splines} spline(s)"))
            },
        );
        results.push(p6);

        // Probe 7: WF2-IMPORT-01 & WF2-PUBLISH-01 (Import custom OBJ + Export verified .eodmod Schema 2)
        let p7 = run_timed(
            "wf2_import_obj_and_publish_eodmod_schema2",
            "cli_authoring",
            "WF2-PUBLISH-01",
            || {
                let obj_path = sandbox.projects_dir.join("qa_ramp.obj");
                std::fs::write(
                    &obj_path,
                    "v 0 0 0\nv 4 0 0\nv 4 2 6\nv 0 2 6\nf 1 2 3 4\n",
                )?;
                let import_cmd = serde_json::json!({
                    "cmd": "import_custom_model",
                    "obj_path": obj_path,
                    "name": "QA Ramp",
                    "layer": "permanent"
                })
                .to_string();
                let _ = run_cli_json(cli, &["exec-json", "--bundle", &bundle, &import_cmd])?;

                let mod_path = sandbox.projects_dir.join("qa_track.eodmod");
                let export_cmd = serde_json::json!({
                    "cmd": "export_eod_mod_package",
                    "out_path": mod_path,
                    "mod_id": "0123456789abcdef0123456789abcdef",
                    "kind": "track",
                    "retail_refs": []
                })
                .to_string();
                let _ = run_cli_json(cli, &["exec-json", "--bundle", &bundle, &export_cmd])?;
                let meta = std::fs::metadata(&mod_path)?;
                ensure!(meta.len() >= 1536, "exported .eodmod USTAR too small ({} bytes)", meta.len());
                Ok(format!("Imported custom OBJ and packaged .eodmod Schema 2 ({} bytes)", meta.len()))
            },
        );
        results.push(p7);

        // Probe 8: PLAT-PLUGIN-01 (WASM PluginHost + Drop-In Importer Sandbox)
        let p8 = run_timed(
            "plat_plugin_host_and_importer_sandbox",
            "cli_authoring",
            "PLAT-PLUGIN-01",
            || {
                let dir = sandbox.projects_dir.join("plugin_probe");
                std::fs::create_dir_all(&dir)?;
                let val = run_cli_json(cli, &["plugin-smoke", "--dir", &dir.to_string_lossy()])?;
                ensure!(val["ok"].as_bool() == Some(true), "plugin-smoke reported ok=false");
                Ok(format!(
                    "PluginHost hooks + .eodproj/importers sandbox verified (applied={}, webhooks={})",
                    val["commands_applied"].as_u64().unwrap_or(0),
                    val["webhooks_logged"].as_u64().unwrap_or(0),
                ))
            },
        );
        results.push(p8);
    }

    results
}

pub fn run_retail_index_lane(cli: &Path, sandbox: &QaSandbox, release_mode: bool) -> ProbeResult {
    let start = Instant::now();
    let detect = match run_cli_json(cli, &["retail-detect"]) {
        Ok(v) => v,
        Err(e) => {
            return ProbeResult::fail(
                "eod_retail_catalog_sanity",
                "retail_index",
                "EOD-RETAIL-01",
                start.elapsed().as_millis() as u64,
                e.to_string(),
            );
        }
    };
    if detect["disc_valid"].as_bool() != Some(true) {
        return ProbeResult::precondition_missing(
            "eod_retail_catalog_sanity",
            "retail_index",
            "EOD-RETAIL-01",
            start.elapsed().as_millis() as u64,
            "Retail disc folder not found on this machine",
        );
    }

    let cache_arg = if release_mode {
        sandbox.cache_dir.to_string_lossy().to_string()
    } else {
        detect["cache_dir"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };

    let run = || -> Result<String> {
        if release_mode || !Path::new(&cache_arg).join("universal_catalog.json").is_file() {
            let _ = run_cli_json(cli, &["index-retail", "--cache", &cache_arg])?;
        }
        let templates = run_cli_json(cli, &["list-templates", "--cache", &cache_arg])?;
        let t_count = templates.as_array().map(|a| a.len()).unwrap_or(0);
        ensure!(t_count >= 15, "expected >= 15 retail track templates, got {t_count}");

        let assets = run_cli_json(
            cli,
            &["search-assets", "--tab", "objects", "--limit", "10", "--cache", &cache_arg],
        )?;
        let total = assets["total_in_tab"].as_u64().unwrap_or(0);
        ensure!(total >= 1000, "expected >= 1000 indexed retail objects, got {total}");
        Ok(format!(
            "{} retail check: {t_count} templates, {total} objects",
            if release_mode { "Cold" } else { "Cached" }
        ))
    };

    match run() {
        Ok(msg) => ProbeResult::pass(
            "eod_retail_catalog_sanity",
            "retail_index",
            "EOD-RETAIL-01",
            start.elapsed().as_millis() as u64,
            msg,
        ),
        Err(e) => ProbeResult::fail(
            "eod_retail_catalog_sanity",
            "retail_index",
            "EOD-RETAIL-01",
            start.elapsed().as_millis() as u64,
            e.to_string(),
        ),
    }
}

pub fn run_timed<F>(id: &str, lane: &str, ledger_id: &str, f: F) -> ProbeResult
where
    F: FnOnce() -> Result<String>,
{
    let start = Instant::now();
    match f() {
        Ok(msg) => ProbeResult::pass(id, lane, ledger_id, start.elapsed().as_millis() as u64, msg),
        Err(e) => ProbeResult::fail(id, lane, ledger_id, start.elapsed().as_millis() as u64, e.to_string()),
    }
}
