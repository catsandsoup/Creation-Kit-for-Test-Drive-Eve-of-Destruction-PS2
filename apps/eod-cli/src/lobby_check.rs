//! `lobby-check`: two real games on this computer, one hosted by an editor and one driven by a
//! friend. The friend comes late, and still gets every edit. Nothing leaves this computer.

use crate::live_edit_smoke::Session;
use anyhow::{ensure, Context, Result};
use eod_bridge::{
    pick_world, Canvas, DeltaSyncReport, EodSupervisor, LobbyOp, LobbyStage, LobbyStatus, SimMode,
};
use eod_core::{StudioCommand, StudioState};
use eod_formats::{compose_affine_mat4, EntityKind, EntityLayer, GameMode, TrackOrigin, WeatherPreset};
use serde_json::json;
use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const DECK: &str = "univ/TRK/HOMEBASE/graf_0x196918";
const DECK_HEIGHT: f32 = 3.09;

/// The private meeting point for the two games, gone when the check ends.
struct Relay(Child);

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Relay {
    fn start() -> Result<Self> {
        let game = PathBuf::from(std::env::var_os("EOD_BIN").context("EOD_BIN is not set")?);
        let program = game.with_file_name("garage_relay");
        ensure!(program.is_file(), "the private relay is not built: {}", program.display());
        let port = UdpSocket::bind("127.0.0.1:0")?.local_addr()?.port().to_string();
        let relay = Command::new(program)
            .args(["--bind", "127.0.0.1", "--port", &port])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // Both games inherit these. No other thread is running yet.
        std::env::set_var("EOD_NETPLAY_RELAY", format!("127.0.0.1:{port}"));
        for name in ["EOD_NETPLAY_NO_LAN", "EOD_NETPLAY_NO_MAPPING", "EOD_NETPLAY_TEST_EPHEMERAL_PORT", "EOD_MUTE"] {
            std::env::set_var(name, "1");
        }
        Ok(Relay(relay))
    }
}

pub fn cmd_lobby_check(args: &[String]) -> Result<()> {
    let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let dir = PathBuf::from(flag("--dir").context("missing required flag `--dir`")?);
    let port: u16 = flag("--port").context("missing required flag `--port`")?.parse()?;
    let _relay = Relay::start()?;
    println!("{}", serde_json::to_string_pretty(&check(dir, port)?)?);
    Ok(())
}

fn check(dir: PathBuf, port: u16) -> Result<serde_json::Value> {
    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::CreateProject {
        parent_dir: dir,
        project_name: "LobbyCheck".into(),
        description: String::new(),
        author: "QA".into(),
        version: "1.0.0".into(),
        first_track_name: "Track1".into(),
        game_mode: GameMode::Racing,
        weather: WeatherPreset::SameAsTemplate,
        origin: TrackOrigin::Template {
            environment: "AFTON".into(),
            route: String::new(),
            copy_placed_objects: true,
            copy_foliage_paint: false,
        },
    })?;
    let environment = studio.active_environment();
    let mut game = EodSupervisor::new(port);
    let link = game.game_link();

    game.run_lobby(LobbyOp::Host { cars: 4, laps: 9 }, &environment).map_err(anyhow::Error::msg)?;
    let open = wait(&mut game, "opening the lobby", |l| l.stage == LobbyStage::Waiting && l.can_start && !l.code.is_empty())?;
    ensure!(open.invite_link.ends_with(&open.code), "no invite link");

    // The host starts alone and builds.
    let mut host = Session { studio: Mutex::new(studio), canvas: Canvas::default(), game, link };
    race(&mut host.game)?;
    ensure!(host.game.set_sim_mode(SimMode::EditPaused).map_err(anyhow::Error::msg)?.sim_mode == SimMode::EditLive, "an online race was paused");
    let sync = host.sync_scene()?;
    ensure!(sync.failed_count == 0, "scene sync failed: {:?}", sync.problems);
    let spot = host.open_spot(port)?;
    let above = [spot[0], spot[1] + 40.0, spot[2]];
    let kept = place(&host, EntityLayer::Permanent, spot)?;

    // A friend arrives in the middle of it, and drives in the next race.
    let friend_port = port + 1;
    let game = EodSupervisor::new(friend_port);
    let link = game.game_link();
    let mut friend = Session { studio: Mutex::new(StudioState::new()), canvas: Canvas::default(), game, link };
    let wrong = friend.game.run_lobby(LobbyOp::Join { code: "EOD-LIVE-4777".into() }, &environment);
    ensure!(wrong.is_err(), "a made-up code was accepted");
    friend.game.run_lobby(LobbyOp::Join { code: open.code.to_lowercase() }, &environment).map_err(anyhow::Error::msg)?;
    wait(&mut friend.game, "joining", |l| l.stage == LobbyStage::Waiting)?;
    wait(&mut host.game, "seeing the friend", |l| l.players.len() == 2)?;
    host.game.run_lobby(LobbyOp::EndRace, &environment).map_err(anyhow::Error::msg)?;
    wait(&mut host.game, "returning to the lobby", |l| {
        l.stage == LobbyStage::Waiting && l.can_start && l.players.iter().all(|p| p.ready)
    })?;
    race(&mut host.game)?;
    wait(&mut friend.game, "racing", |l| l.stage == LobbyStage::Racing)?;
    host.sync_scene()?;
    let late_ms = settled(&mut host.game)?;
    ensure!(sees(&friend, friend_port, spot)? == Some(kept), "the friend who came late does not have the first object");
    let rest = friend.drop_car(spot, DECK_HEIGHT, Duration::from_millis(1800))? - spot[1];
    ensure!(rest > DECK_HEIGHT - 0.5, "the friend's car came to rest {rest:.2} m up, so the object is not solid there");


    // Edits while both drive.
    let chaos = place(&host, EntityLayer::Chaos, above)?;
    let live_ms = settled(&mut host.game)?;
    ensure!(sees(&friend, friend_port, above)? == Some(chaos), "a new object did not reach the friend");
    accepted(host.edit(StudioCommand::CleanChaos)?)?;
    settled(&mut host.game)?;
    ensure!(sees(&friend, friend_port, above)? != Some(chaos), "Clean Chaos left the object in the friend's game");
    ensure!(sees(&friend, friend_port, spot)? == Some(kept), "Clean Chaos removed a permanent object from the friend's game");

    // A guest does not edit, and is seen to leave.
    ensure!(friend.game.run_lobby(LobbyOp::EndRace, &environment).is_err(), "a guest ended the race");
    let refused = friend.game.sync_whole_scene(&host.studio).map_err(anyhow::Error::msg)?;
    ensure!(refused.applied_count == 0, "a guest edited the track");
    friend.game.stop();
    wait(&mut host.game, "noticing that the friend left", |l| l.players.len() == 1)?;
    Ok(json!({"ok": true, "late_joiner_ms": late_ms, "live_edit_ms": live_ms, "friend_car_rests_m": rest, "code": open.code}))
}

fn wait(game: &mut EodSupervisor, what: &str, there: impl Fn(&LobbyStatus) -> bool) -> Result<LobbyStatus> {
    let start = Instant::now();
    loop {
        let status = game.poll_status();
        ensure!(status.process_running, "{what}: the game stopped: {:?}", status.stderr_tail);
        let lobby = status.lobby.context("the game is in no lobby")?;
        if there(&lobby) {
            return Ok(lobby);
        }
        ensure!(lobby.stage != LobbyStage::Failed, "{what}: {}", lobby.message);
        ensure!(start.elapsed() < Duration::from_secs(45), "{what} took over 45 s: {lobby:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Starts the race, and waits until the track can be edited.
fn race(game: &mut EodSupervisor) -> Result<()> {
    game.run_lobby(LobbyOp::Start, "").map_err(anyhow::Error::msg)?;
    let start = Instant::now();
    while !game.poll_status().connected {
        ensure!(start.elapsed() < Duration::from_secs(45), "the race did not start in 45 s");
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Waits until every guest shows every edit.
fn settled(host: &mut EodSupervisor) -> Result<u128> {
    let start = Instant::now();
    let lobby = wait(host, "sending the edits", |l| {
        l.edits > 0 && l.players.iter().filter(|p| !p.host).all(|p| p.edits_shown == Some(l.edits))
    })?;
    ensure!(lobby.players.iter().all(|p| p.edits_refused == 0), "the friend's game refused edits: {lobby:?}");
    Ok(start.elapsed().as_millis())
}

fn accepted(report: DeltaSyncReport) -> Result<DeltaSyncReport> {
    ensure!(report.applied_count > 0 && report.failed_count == 0, "the host's game refused: {:?}", report.problems);
    Ok(report)
}

/// Puts a bridge deck there and returns its number.
fn place(host: &Session, layer: EntityLayer, at: [f32; 3]) -> Result<u64> {
    accepted(host.edit(StudioCommand::SpawnEntity {
        name: "Lobby Deck".into(),
        kind: EntityKind::AssetProp,
        layer,
        asset_key: Some(DECK.into()),
        transform: compose_affine_mat4(at, [0.0; 3], [1.0; 3], [0.0; 3]),
    })?)?;
    let studio = host.studio.lock().expect("studio lock");
    studio.scene().and_then(|s| s.entities.last().map(|e| e.id)).context("no object was placed")
}

/// The placed object in the middle of this game's picture, looking at a spot.
fn sees(game: &Session, port: u16, at: [f32; 3]) -> Result<Option<u64>> {
    game.look_at(port, [at[0], at[1] + 1.0, at[2]])?;
    Ok(pick_world(&game.link, 0.5, 0.5, &[]).map_err(anyhow::Error::msg)?.entity_id)
}
