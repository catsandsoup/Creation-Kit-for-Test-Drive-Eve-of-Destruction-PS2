//! The editing tools against a real running game: brushes, plants, decals, roads, routes, handles,
//! and every kind of object a retail track is made of.

use crate::qa_gate::probes_live::{game_command, has_game, NO_GAME};
use crate::qa_gate::sandbox::{ProcessGroupGuard, QaSandbox};
use crate::qa_gate::ProbeResult;
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::path::Path;
use std::time::{Duration, Instant};

const GROUND: &str = "eod_live_ground_tools_and_handles_in_the_real_game";
const TRACK: &str = "eod_live_every_kind_of_track_object_moves_and_goes";

/// Both checks at once, each in its own game.
pub fn run_live_tool_probes(cli: &Path, sandbox: &QaSandbox) -> Vec<ProbeResult> {
    if !has_game(cli, sandbox) {
        return vec![
            ProbeResult::precondition_missing(GROUND, "live_viewport", "WF2-TERRAIN-01", 0, NO_GAME),
            ProbeResult::precondition_missing(TRACK, "live_viewport", "WF2-EDIT-01", 0, NO_GAME),
        ];
    }
    std::thread::scope(|s| {
        let ground = s.spawn(|| timed(GROUND, "WF2-TERRAIN-01", || ground_tools(cli, sandbox)));
        let track = timed(TRACK, "WF2-EDIT-01", || track_objects(cli, sandbox));
        let ground = ground.join().unwrap_or_else(|_| {
            ProbeResult::fail(GROUND, "live_viewport", "WF2-TERRAIN-01", 0, "the check stopped".into())
        });
        vec![ground, track]
    })
}

fn timed(id: &str, ledger: &str, check: impl FnOnce() -> Result<String>) -> ProbeResult {
    let start = Instant::now();
    let res = check();
    let ms = start.elapsed().as_millis() as u64;
    match res {
        Ok(msg) => ProbeResult::pass(id, "live_viewport", ledger, ms, msg),
        Err(e) => ProbeResult::fail(id, "live_viewport", ledger, ms, e.to_string()),
    }
}

fn real_game(cli: &Path, sandbox: &QaSandbox, args: &[&str], folder: &str) -> Result<Value> {
    let dir = sandbox.projects_dir.join(folder);
    std::fs::create_dir_all(&dir)?;
    let port = QaSandbox::pick_ephemeral_port()?;
    let mut cmd = game_command(cli, sandbox);
    cmd.args(args).args(["--port", &port.to_string(), "--dir", &dir.to_string_lossy()]);
    let out = ProcessGroupGuard::spawn(cmd)?.wait_with_timeout(Duration::from_secs(180))?;
    ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr).trim());
    let val: Value = serde_json::from_slice(&out.stdout).with_context(|| format!("reading {}", args[0]))?;
    ensure!(val["ok"].as_bool() == Some(true), "{} said {val}", args[0]);
    Ok(val)
}

fn ground_tools(cli: &Path, sandbox: &QaSandbox) -> Result<String> {
    let val = real_game(cli, sandbox, &["live-ground-check"], "live_ground_probe")?;
    let number = |key: &str| val[key].as_f64().with_context(|| format!("no {key} in the result"));
    let (raised, step, plants) = (number("raised_m")?, number("raise_step_ms")?, number("plants")?);
    ensure!(raised > 1.0, "the brush raised the ground by only {raised:.2} m");
    ensure!(plants >= 1.0, "no plants were painted");
    ensure!(step < 250.0, "one brush step took {step:.0} ms (limit 250)");
    Ok(format!("Real game: ground up {raised:.1} m, brush step {step:.0} ms, {plants:.0} plants, decal, road, route and handles seen"))
}

fn track_objects(cli: &Path, sandbox: &QaSandbox) -> Result<String> {
    // One after the other: the ground check runs beside them, and more games at once skew the timing.
    for (part, kinds) in ["scenery,display", "breakable,fixed"].iter().enumerate() {
        real_game(cli, sandbox, &["live-track-check", "--kinds", kinds], &format!("live_track_probe_{part}"))?;
    }
    Ok("Real game: scenery, signs, breakable and fixed objects select, move, delete and come back".into())
}

/// Hosts an online race and joins it from a second game, over a private meeting point on this computer.
pub fn run_live_mp_lobby_probe(cli: &Path, sandbox: &QaSandbox) -> ProbeResult {
    const ID: &str = "eod_live_mp_director_lobby_sync";
    if !has_game(cli, sandbox) {
        return ProbeResult::precondition_missing(ID, "live_viewport", "EOD-LIVE-MP-01", 0, NO_GAME);
    }
    timed(ID, "EOD-LIVE-MP-01", || {
        let val = real_game(cli, sandbox, &["lobby-check"], "live_lobby_probe")?;
        let ms = |key: &str| val[key].as_u64().with_context(|| format!("no {key} in the result"));
        let (late, live) = (ms("late_joiner_ms")?, ms("live_edit_ms")?);
        ensure!(live < 3000, "an edit took {live} ms to reach the friend (limit 3000)");
        Ok(format!("Two real games: a late friend had every edit after {late} ms, a new object after {live} ms, Clean Chaos kept permanent ones"))
    })
}
