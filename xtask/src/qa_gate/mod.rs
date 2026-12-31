//! Pure-Rust collect-all E2E `cargo xtask qa-gate` orchestrator.

pub mod probes_bundle;
pub mod probes_core;
pub mod probes_live;
pub mod probes_tools;
pub mod sandbox;

use crate::harness_check;
use anyhow::{bail, Context, Result};
use sandbox::QaSandbox;
use serde::Serialize;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

/// Static registry of every real E2E QA probe ID verified by `harness-check`.
pub const REGISTERED_QA_PROBES: &[&str] = &[
    "wf2_start_project_lifecycle",
    "eod_retail_catalog_sanity",
    "eod_library_objects_show_textured_in_the_real_game",
    "wf2_edit_scene_skew_and_clean_chaos",
    "wf2_view_tools_drop_forge_and_ruler",
    "wf2_terrain_paint_sculpt_holes_and_eodtdlt1",
    "wf2_decals_and_foliage_persistence",
    "wf2_nav_and_spline_conformation",
    "wf2_import_obj_and_publish_eodmod_schema2",
    "eod_live_stripped_env_eodf_and_f4",
    "wf2_view_live_freecam_and_input_socket",
    "eod_live_delta_gizmo_batch_bvh_and_clean_chaos",
    "eod_live_ground_tools_and_handles_in_the_real_game",
    "eod_live_every_kind_of_track_object_moves_and_goes",
    "eod_live_mp_director_lobby_sync",
    "plat_agent_edits_the_real_game_through_its_helper",
    "plat_plugin_host_and_importer_sandbox",
    "macos_bundle_dylib_plist_and_smoke",
    "windows_bundle_dll_and_smoke",
    "wf2_view_real_trackpad_mouse_and_key_events",
    "eod_live_game_quits_when_the_kit_crashes",
];

/// Verifies that a `done` ledger item declares at least one registered `qa_probe`.
pub fn verify_ledger_qa_probes(id: &str, qa_probes: &[String], errors: &mut Vec<String>) {
    if qa_probes.is_empty() {
        errors.push(format!("[Check 5: Ledger] `{id}` is marked `done` with empty `qa_probes`"));
        return;
    }
    for probe in qa_probes {
        if !REGISTERED_QA_PROBES.contains(&probe.as_str()) {
            errors.push(format!("[Check 5: Ledger] `{id}` references unregistered qa_probe `{probe}`"));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeStatus {
    Pass,
    Fail,
    Skipped,
    PreconditionMissing,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProbeResult {
    pub id: String,
    pub lane: String,
    pub ledger_id: String,
    pub status: ProbeStatus,
    pub duration_ms: u64,
    pub fingerprint: String,
    pub detail: String,
}

impl ProbeResult {
    pub fn pass(id: &str, lane: &str, ledger_id: &str, duration_ms: u64, detail: String) -> Self {
        Self {
            id: id.to_string(),
            lane: lane.to_string(),
            ledger_id: ledger_id.to_string(),
            status: ProbeStatus::Pass,
            duration_ms,
            fingerprint: String::new(),
            detail,
        }
    }

    pub fn fail(id: &str, lane: &str, ledger_id: &str, duration_ms: u64, detail: String) -> Self {
        let first_line = detail.lines().next().unwrap_or("error").trim();
        let short_sig: String = first_line.chars().take(64).collect();
        Self {
            id: id.to_string(),
            lane: lane.to_string(),
            ledger_id: ledger_id.to_string(),
            status: ProbeStatus::Fail,
            duration_ms,
            fingerprint: format!("{lane}:{id}:{short_sig}"),
            detail,
        }
    }

    pub fn skipped(id: &str, lane: &str, ledger_id: &str, reason: &str) -> Self {
        Self {
            id: id.to_string(),
            lane: lane.to_string(),
            ledger_id: ledger_id.to_string(),
            status: ProbeStatus::Skipped,
            duration_ms: 0,
            fingerprint: String::new(),
            detail: reason.to_string(),
        }
    }

    pub fn precondition_missing(
        id: &str,
        lane: &str,
        ledger_id: &str,
        duration_ms: u64,
        detail: &str,
    ) -> Self {
        Self {
            id: id.to_string(),
            lane: lane.to_string(),
            ledger_id: ledger_id.to_string(),
            status: ProbeStatus::PreconditionMissing,
            duration_ms,
            fingerprint: format!("{lane}:{id}:precondition_missing"),
            detail: detail.to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
struct QaReport {
    mode: String,
    passed: usize,
    failed: usize,
    skipped: usize,
    precondition_missing: usize,
    total_ms: u64,
    results: Vec<ProbeResult>,
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let release_mode = args.iter().any(|a| a == "--release");
    let json_stdout = args.iter().any(|a| a == "--json");
    let started = Instant::now();

    let sandbox = QaSandbox::new()?;
    let mut results = Vec::new();

    // Lane 1: Static Harness Guardrails
    results.push(probes_core::run_timed("harness_check", "harness", "HARNESS", || {
        harness_check::run(root)?;
        Ok("All 7 guardrails passed".to_string())
    }));

    // Lane 2: Rust Workspace Unit & Integration Tests
    results.push(run_workspace_tests_lane(root, release_mode));

    // Build eod-cli once for Lanes 3, 4, 5
    match probes_core::build_eod_cli(root) {
        Ok(cli) => {
            // Lane 3: Headless CLI Authoring (WF2-START-01, WF2-EDIT-01, WF2-VIEW-01)
            results.extend(probes_core::run_cli_authoring_lane(&cli, &sandbox));
            // Lane 4: Retail Asset Indexer (EOD-RETAIL-01)
            results.push(probes_core::run_retail_index_lane(&cli, &sandbox, release_mode));
            // Lane 5: Live eod Stripped-Env Viewport + Freecam + F4 + Input Socket + Hybrid Delta
            results.extend(probes_live::run_live_viewport_lane(&cli, &sandbox));
            results.push(probes_live::run_live_delta_probe(&cli, &sandbox));
            results.extend(probes_tools::run_live_tool_probes(&cli, &sandbox));
            results.push(probes_live::run_crash_probe(&cli, &sandbox));
            results.push(probes_live::run_library_probe(&cli, &sandbox, release_mode));
            results.push(probes_tools::run_live_mp_lobby_probe(&cli, &sandbox));
            results.push(probes_live::run_agent_probe(&cli, &sandbox));
        }
        Err(e) => {
            results.push(ProbeResult::fail(
                "build_eod_cli",
                "cli_authoring",
                "WF2-START-01",
                0,
                e.to_string(),
            ));
        }
    }

    // Lane 6: Native OS Bundle Audit & Stripped-Env --qa-smoke (--release only)
    results.push(probes_bundle::run_platform_bundle_lane(root, &sandbox, release_mode));
    results.push(probes_bundle::run_viewport_input(root));

    let passed = results.iter().filter(|r| r.status == ProbeStatus::Pass).count();
    let failed = results.iter().filter(|r| r.status == ProbeStatus::Fail).count();
    let skipped = results.iter().filter(|r| r.status == ProbeStatus::Skipped).count();
    let precondition_missing = results
        .iter()
        .filter(|r| r.status == ProbeStatus::PreconditionMissing)
        .count();

    let report = QaReport {
        mode: if release_mode { "release" } else { "dev" }.to_string(),
        passed,
        failed,
        skipped,
        precondition_missing,
        total_ms: started.elapsed().as_millis() as u64,
        results,
    };

    let report_path = root.join("target/qa_gate_report.json");
    if let Some(parent) = report_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json_text = serde_json::to_string_pretty(&report)?;
    fs::write(&report_path, format!("{json_text}\n"))
        .with_context(|| format!("writing {}", report_path.display()))?;

    if json_stdout {
        println!("{json_text}");
    } else {
        print_summary(&report, &report_path);
    }

    if failed > 0 {
        bail!("qa-gate FAILED ({failed} failure(s)); fix all collected failures and re-run");
    }
    if precondition_missing > 0 {
        std::process::exit(2);
    }
    Ok(())
}

fn run_workspace_tests_lane(root: &Path, release_mode: bool) -> ProbeResult {
    let start = Instant::now();
    let mut cmd = Command::new("cargo");
    cmd.args(["test", "--workspace"]);
    if !release_mode {
        // Fast dev gate skips the 20s cold full-disc test (covered in --release gate).
        cmd.args(["--", "--skip", "real_local_retail_disc"]);
    }
    let out = cmd.current_dir(root).output();
    let ms = start.elapsed().as_millis() as u64;
    match out {
        Ok(o) if o.status.success() => ProbeResult::pass(
            "cargo_test_workspace",
            "unit_tests",
            "WORKSPACE",
            ms,
            if release_mode {
                "Full workspace tests passed (including cold retail disc scan)".to_string()
            } else {
                "Fast workspace tests passed".to_string()
            },
        ),
        Ok(o) => {
            let tail = String::from_utf8_lossy(&o.stderr);
            let out_tail = String::from_utf8_lossy(&o.stdout);
            ProbeResult::fail(
                "cargo_test_workspace",
                "unit_tests",
                "WORKSPACE",
                ms,
                format!("cargo test --workspace failed:\n{}\n{}", tail.trim(), out_tail.trim()),
            )
        }
        Err(e) => ProbeResult::fail("cargo_test_workspace", "unit_tests", "WORKSPACE", ms, e.to_string()),
    }
}

fn print_summary(report: &QaReport, report_path: &Path) {
    println!(
        "\n=== EOD Creation Kit QA Gate ({}) — {:.2}s ===",
        report.mode,
        report.total_ms as f64 / 1000.0
    );
    for r in &report.results {
        let tag = match r.status {
            ProbeStatus::Pass => "PASS",
            ProbeStatus::Fail => "FAIL",
            ProbeStatus::Skipped => "SKIP",
            ProbeStatus::PreconditionMissing => "PRECOND",
        };
        println!("  [{tag:<7}] {:<40} ({:>5}ms) {}", r.id, r.duration_ms, r.detail);
        if r.status == ProbeStatus::Fail {
            println!("            fingerprint: {}", r.fingerprint);
        }
    }
    println!(
        "Summary: {} passed, {} failed, {} skipped, {} precondition_missing | Report: {}\n",
        report.passed,
        report.failed,
        report.skipped,
        report.precondition_missing,
        report_path.display()
    );
}
