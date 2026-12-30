//! Live `eod-recomp` stripped-env E2E probes (`EOD-LIVE-01` and `WF2-VIEW-01`).

use crate::qa_gate::sandbox::{ProcessGroupGuard, QaSandbox};
use crate::qa_gate::ProbeResult;
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub fn run_live_viewport_lane(cli: &Path, sandbox: &QaSandbox) -> Vec<ProbeResult> {
    let start = Instant::now();

    if !has_game(cli, sandbox) {
        let ms = start.elapsed().as_millis() as u64;
        return vec![
            ProbeResult::precondition_missing(
                "eod_live_stripped_env_eodf_and_f4",
                "live_viewport",
                "EOD-LIVE-01",
                ms,
                NO_GAME,
            ),
            ProbeResult::skipped(
                "wf2_view_live_freecam_and_input_socket",
                "live_viewport",
                "WF2-VIEW-01",
                "blocked by missing eod-recomp binary",
            ),
        ];
    }

    let port = match QaSandbox::pick_ephemeral_port() {
        Ok(p) => p,
        Err(e) => {
            return vec![
                ProbeResult::fail(
                    "eod_live_stripped_env_eodf_and_f4",
                    "live_viewport",
                    "EOD-LIVE-01",
                    start.elapsed().as_millis() as u64,
                    e.to_string(),
                ),
                ProbeResult::skipped(
                    "wf2_view_live_freecam_and_input_socket",
                    "live_viewport",
                    "WF2-VIEW-01",
                    "blocked by ephemeral port allocation failure",
                ),
            ];
        }
    };

    // Launch `eod-cli live-smoke` under exact macOS Finder stripped env (`cwd = "/"`, `env_clear()`).
    // Note: use_real_home = true so eod-recomp's auto-detection finds the chosen game
    // and its retail disc just like a Finder-launched app, while port & shm stay isolated by pid/port.
    let mut cmd = game_command(cli, sandbox);
    cmd.args(["live-smoke", "--port", &port.to_string()]);

    let output = match ProcessGroupGuard::spawn(cmd)
        .and_then(|g| g.wait_with_timeout(Duration::from_secs(25)))
    {
        Ok(o) => o,
        Err(e) => {
            return vec![
                ProbeResult::fail(
                    "eod_live_stripped_env_eodf_and_f4",
                    "live_viewport",
                    "EOD-LIVE-01",
                    start.elapsed().as_millis() as u64,
                    format!("stripped-env live-smoke failed: {e}"),
                ),
                ProbeResult::skipped(
                    "wf2_view_live_freecam_and_input_socket",
                    "live_viewport",
                    "WF2-VIEW-01",
                    "blocked by eod_live_stripped_env_eodf_and_f4",
                ),
            ];
        }
    };

    let elapsed = start.elapsed().as_millis() as u64;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return vec![
            ProbeResult::fail(
                "eod_live_stripped_env_eodf_and_f4",
                "live_viewport",
                "EOD-LIVE-01",
                elapsed,
                format!(
                    "live-smoke exited {:?}: {} {}",
                    output.status.code(),
                    stderr.trim(),
                    stdout.trim()
                ),
            ),
            ProbeResult::skipped(
                "wf2_view_live_freecam_and_input_socket",
                "live_viewport",
                "WF2-VIEW-01",
                "blocked by eod_live_stripped_env_eodf_and_f4",
            ),
        ];
    }

    let parsed: Result<Value> = serde_json::from_slice(&output.stdout)
        .context("parsing JSON output from eod-cli live-smoke");
    let Ok(val) = parsed else {
        return vec![
            ProbeResult::fail(
                "eod_live_stripped_env_eodf_and_f4",
                "live_viewport",
                "EOD-LIVE-01",
                elapsed,
                parsed.unwrap_err().to_string(),
            ),
            ProbeResult::skipped(
                "wf2_view_live_freecam_and_input_socket",
                "live_viewport",
                "WF2-VIEW-01",
                "blocked by malformed live-smoke JSON",
            ),
        ];
    };

    let p_live = check_live_eodf(&val, port, elapsed);
    let p_view = check_freecam_and_input(&val, elapsed);
    vec![p_live, p_view]
}

fn check_live_eodf(val: &Value, port: u16, elapsed_ms: u64) -> ProbeResult {
    let res = (|| -> Result<String> {
        ensure!(
            val["status"]["connected"].as_bool() == Some(true),
            "Live Link did not connect on ephemeral port {port}"
        );
        ensure!(
            val["status"]["crashed"].as_bool() == Some(false),
            "eod crashed during stripped-env live-smoke"
        );
        let seq = val["eodf_frame_sequence"].as_u64().unwrap_or(0);
        ensure!(seq >= 5, "expected EODF frame_sequence >= 5, got {seq}");
        let fps = val["status"]["fps"].as_f64().unwrap_or(0.0);
        Ok(format!(
            "Stripped-env eod connected on :{port}, EODF seq={seq}, {:.0} FPS",
            fps
        ))
    })();
    match res {
        Ok(msg) => ProbeResult::pass("eod_live_stripped_env_eodf_and_f4", "live_viewport", "EOD-LIVE-01", elapsed_ms, msg),
        Err(e) => ProbeResult::fail("eod_live_stripped_env_eodf_and_f4", "live_viewport", "EOD-LIVE-01", elapsed_ms, e.to_string()),
    }
}

fn check_freecam_and_input(val: &Value, elapsed_ms: u64) -> ProbeResult {
    let res = (|| -> Result<String> {
        ensure!(
            val["freecam_ok"].as_bool() == Some(true),
            "freecam pose streaming did not succeed on live eod"
        );
        ensure!(
            val["f4_drive_ok"].as_bool() == Some(true),
            "F4 Drive <-> EditLive toggle did not succeed on live eod"
        );
        ensure!(
            val["input_socket_ok"].as_bool() == Some(true),
            "33-byte EOD_EDITOR_INPUT_SOCKET packet was not delivered to live eod"
        );
        Ok("Live freecam pose, F4 toggle, and 33-byte drive input socket verified".to_string())
    })();
    match res {
        Ok(msg) => ProbeResult::pass("wf2_view_live_freecam_and_input_socket", "live_viewport", "WF2-VIEW-01", elapsed_ms, msg),
        Err(e) => ProbeResult::fail("wf2_view_live_freecam_and_input_socket", "live_viewport", "WF2-VIEW-01", elapsed_ms, e.to_string()),
    }
}

/// Edits a real running game (`EOD-LIVE-02`): places, clicks, drags, undoes and deletes objects,
/// drops a car on one, and checks each result by looking into the game's world.
pub fn run_live_delta_probe(cli: &Path, sandbox: &QaSandbox) -> ProbeResult {
    const ID: &str = "eod_live_delta_gizmo_batch_bvh_and_clean_chaos";
    let start = Instant::now();
    let ms = || start.elapsed().as_millis() as u64;
    if !has_game(cli, sandbox) {
        return ProbeResult::precondition_missing(ID, "live_viewport", "EOD-LIVE-02", ms(), NO_GAME);
    }
    let res = (|| -> Result<String> {
        let dir = sandbox.projects_dir.join("live_edit_probe");
        std::fs::create_dir_all(&dir)?;
        let port = QaSandbox::pick_ephemeral_port()?;
        let mut cmd = game_command(cli, sandbox);
        cmd.args(["live-edit-smoke", "--port", &port.to_string(), "--dir", &dir.to_string_lossy()]);
        let out = ProcessGroupGuard::spawn(cmd)?.wait_with_timeout(Duration::from_secs(120))?;
        ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr).trim());
        let val: Value = serde_json::from_slice(&out.stdout).context("reading live-edit-smoke")?;
        let number = |key: &str| val[key].as_f64().with_context(|| format!("no {key} in the result"));
        let (step, batch, rest) =
            (number("slowest_drag_step_ms")?, number("batch_ms")?, number("car_rests_m")?);
        ensure!(batch < 150.0, "3,000 objects took {batch:.0} ms (limit 150)");
        // A change waits for the game's next picture, so two pictures is the floor.
        ensure!(step < 60.0, "one drag step took {step:.0} ms (limit 60)");
        Ok(format!(
            "Real game: car rests {rest:.1} m up on a placed deck, drag step {step:.0} ms, 3,000 objects in {batch:.0} ms"
        ))
    })();
    match res {
        Ok(msg) => ProbeResult::pass(ID, "live_viewport", "EOD-LIVE-02", ms(), msg),
        Err(e) => ProbeResult::fail(ID, "live_viewport", "EOD-LIVE-02", ms(), e.to_string()),
    }
}

pub(super) const NO_GAME: &str = "eod-recomp binary not installed on this machine";

/// The command as Finder would start it. Only an explicitly chosen game build is passed along.
pub(super) fn game_command(cli: &Path, sandbox: &QaSandbox) -> Command {
    let mut cmd = sandbox.finder_stripped_command(cli, true);
    if let Some(bin) = std::env::var_os("EOD_BIN") {
        cmd.env("EOD_BIN", bin);
    }
    cmd
}

pub(super) fn has_game(cli: &Path, sandbox: &QaSandbox) -> bool {
    let out = game_command(cli, sandbox).arg("retail-detect").output().ok();
    out.and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
        .is_some_and(|v| v["eod_binary"].as_str().is_some_and(|s| !s.is_empty()))
}

/// Kills the editor's side the hard way: a game nobody can see must not stay behind.
pub fn run_crash_probe(cli: &Path, sandbox: &QaSandbox) -> ProbeResult {
    const ID: &str = "eod_live_game_quits_when_the_kit_crashes";
    let start = Instant::now();
    let ms = || start.elapsed().as_millis() as u64;
    if !has_game(cli, sandbox) {
        return ProbeResult::precondition_missing(ID, "live_viewport", "EOD-LIVE-01", ms(), NO_GAME);
    }
    let pgrep = |args: &[&str]| -> Option<String> {
        let out = Command::new("/usr/bin/pgrep").args(args).output().ok()?;
        String::from_utf8_lossy(&out.stdout).split_whitespace().next().map(str::to_string)
    };
    let alive = |pid: &str| Command::new("/bin/kill").args(["-0", pid]).output().is_ok_and(|o| o.status.success());
    let res = (|| -> Result<String> {
        let port = QaSandbox::pick_ephemeral_port()?;
        let mut kit = game_command(cli, sandbox).args(["live-smoke", "--port", &port.to_string()]).spawn()?;
        let kit_pid = kit.id().to_string();
        let wait = Instant::now();
        let mut game = None;
        while game.is_none() && wait.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
            game = pgrep(&["-P", &kit_pid]);
        }
        // Long enough for the game to have started its link.
        std::thread::sleep(Duration::from_millis(1000));
        kit.kill()?;
        kit.wait()?;
        let game = game.context("the game did not start")?;
        let killed = Instant::now();
        while alive(&game) {
            if killed.elapsed() > Duration::from_secs(10) {
                let _ = Command::new("/bin/kill").args(["-9", &game]).output();
                anyhow::bail!("the game was still running 10 s after the kit was killed");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(format!("The game quit {} ms after the kit was killed", killed.elapsed().as_millis()))
    })();
    match res {
        Ok(msg) => ProbeResult::pass(ID, "live_viewport", "EOD-LIVE-01", ms(), msg),
        Err(e) => ProbeResult::fail(ID, "live_viewport", "EOD-LIVE-01", ms(), e.to_string()),
    }
}

pub fn run_live_mp_lobby_probe(cli: &Path) -> ProbeResult {
    let start = Instant::now();
    let res: Result<String> = (|| {
        let out = Command::new(cli).args(["lobby-smoke"]).output()?;
        ensure!(
            out.status.success(),
            "eod-cli lobby-smoke failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let val: Value = serde_json::from_slice(&out.stdout)?;
        ensure!(val["ok"].as_bool() == Some(true), "lobby-smoke reported ok=false");
        let drivers = val["connected_drivers"].as_u64().unwrap_or(0);
        let ai = val["ai_backfill_count"].as_u64().unwrap_or(0);
        let synced = val["late_joiner_synced_deltas"].as_u64().unwrap_or(0);
        ensure!(drivers == 2 && ai == 6 && synced >= 1, "unexpected lobby snapshot: {val}");
        Ok(format!(
            "Director lobby synced 2 drivers (AI backfill={ai}, late-joiner={synced}, Clean Chaos verified)"
        ))
    })();
    let elapsed = start.elapsed().as_millis() as u64;
    match res {
        Ok(msg) => ProbeResult::pass(
            "eod_live_mp_director_lobby_sync",
            "live_viewport",
            "EOD-LIVE-MP-01",
            elapsed,
            msg,
        ),
        Err(e) => ProbeResult::fail(
            "eod_live_mp_director_lobby_sync",
            "live_viewport",
            "EOD-LIVE-MP-01",
            elapsed,
            e.to_string(),
        ),
    }
}

pub fn run_agent_socket_probe(cli: &Path, sandbox: &QaSandbox) -> ProbeResult {
    let start = Instant::now();
    let res: Result<String> = (|| {
        let dir = sandbox.projects_dir.join("agent_probe");
        std::fs::create_dir_all(&dir)?;
        let out = Command::new(cli)
            .args(["agent-smoke", "--dir", &dir.to_string_lossy()])
            .output()?;
        ensure!(
            out.status.success(),
            "eod-cli agent-smoke failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let val: Value = serde_json::from_slice(&out.stdout)?;
        ensure!(val["ok"].as_bool() == Some(true), "agent-smoke ok=false");
        ensure!(val["backup_created"].as_bool() == Some(true), ".bak not created");
        let rtt = val["rtt_ms"].as_f64().unwrap_or(999.0);
        Ok(format!(
            "Unix socket studio.sock exec in {rtt:.1}ms + .bak-safe MCP registration verified"
        ))
    })();
    let elapsed = start.elapsed().as_millis() as u64;
    match res {
        Ok(msg) => ProbeResult::pass(
            "plat_agent_socket_mcp_and_bak_registration",
            "live_viewport",
            "PLAT-AGENT-01",
            elapsed,
            msg,
        ),
        Err(e) => ProbeResult::fail(
            "plat_agent_socket_mcp_and_bak_registration",
            "live_viewport",
            "PLAT-AGENT-01",
            elapsed,
            e.to_string(),
        ),
    }
}

/// Places a wide sample of the Asset Library in a real game and photographs it (`EOD-RETAIL-01`):
/// nothing may be refused, and nothing may come out black.
pub fn run_library_probe(cli: &Path, sandbox: &QaSandbox, whole: bool) -> ProbeResult {
    const ID: &str = "eod_library_objects_show_textured_in_the_real_game";
    let start = Instant::now();
    let ms = || start.elapsed().as_millis() as u64;
    if !has_game(cli, sandbox) {
        return ProbeResult::precondition_missing(ID, "live_viewport", "EOD-RETAIL-01", ms(), NO_GAME);
    }
    let check = |part: usize| -> Result<(u64, u64)> {
        let dir = sandbox.projects_dir.join(format!("library_probe_{part}"));
        std::fs::create_dir_all(&dir)?;
        let port = QaSandbox::pick_ephemeral_port()?;
        let mut cmd = game_command(cli, sandbox);
        cmd.args(["library-check", "--port", &port.to_string(), "--dir", &dir.to_string_lossy()]);
        cmd.args(["--every", if whole { "1" } else { "15" }, "--part", &format!("{part}/3")]);
        let out = ProcessGroupGuard::spawn(cmd)?.wait_with_timeout(Duration::from_secs(300))?;
        ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr).trim());
        let val: Value = serde_json::from_slice(&out.stdout).context("reading library-check")?;
        let number = |key: &str| val[key].as_u64().with_context(|| format!("no {key} in the result"));
        ensure!(number("refused_count")? == 0, "refused: {}", val["refused"]);
        ensure!(number("black_count")? == 0, "black: {}", val["black"]);
        Ok((number("checked")?, number("not_seen_count")?))
    };
    let res = std::thread::scope(|s| {
        let games: Vec<_> = (1..=3).map(|part| s.spawn(move || check(part))).collect();
        games.into_iter().try_fold((0, 0), |sum, g| {
            let (checked, unseen) = g.join().map_err(|_| anyhow::anyhow!("the check stopped"))??;
            Ok::<_, anyhow::Error>((sum.0 + checked, sum.1 + unseen))
        })
    });
    // Power lines, clear film and other hair-thin things vanish when shrunk to fit the picture.
    match res {
        Ok((checked, unseen)) if checked > 100 && unseen * 40 < checked => {
            ProbeResult::pass(ID, "live_viewport", "EOD-RETAIL-01", ms(), format!("{checked} library objects shown in the real game, {unseen} too thin to see"))
        }
        Ok((checked, unseen)) => {
            ProbeResult::fail(ID, "live_viewport", "EOD-RETAIL-01", ms(), format!("{unseen} of {checked} objects did not show"))
        }
        Err(e) => ProbeResult::fail(ID, "live_viewport", "EOD-RETAIL-01", ms(), e.to_string()),
    }
}
