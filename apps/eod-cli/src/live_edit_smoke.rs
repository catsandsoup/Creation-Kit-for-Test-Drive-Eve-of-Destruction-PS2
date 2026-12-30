//! `live-edit-smoke`: edits a real running game and checks the result by looking into its world.

use crate::live_car_check::check_car_grab;
use anyhow::{ensure, Context, Result};
use eod_bridge::{
    ground_heights, pick_world, set_freecam, Canvas, CanvasOp, CanvasReply, DeltaSyncReport,
    EodSupervisor, GameLink, SimMode,
};
use eod_core::{BatchSpawnItem, StudioCommand, StudioState, ViewportTool};
use eod_formats::{
    compose_affine_mat4, EntityKind, EntityLayer, GameMode, Mat4, TrackOrigin, WeatherPreset,
};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A flat 3 m high bridge deck from Home Base, which is not the track being edited.
const PROP: &str = "univ/TRK/HOMEBASE/graf_0x196918";
const PROP_HEIGHT: f32 = 3.09;
const PROP_COUNT: usize = 3000;

pub struct Session {
    pub studio: Mutex<StudioState>,
    pub canvas: Canvas,
    pub game: EodSupervisor,
    pub link: GameLink,
}

impl Session {
    /// Opens a throwaway Afton project in a game of its own, paused.
    pub fn start(dir: PathBuf, port: u16) -> Result<Self> {
        let mut studio = StudioState::new();
        studio.dispatch(StudioCommand::CreateProject {
            parent_dir: dir,
            project_name: "LiveEditSmoke".into(),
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

        let mut game = EodSupervisor::new(port);
        let status = game.connect_or_launch(&studio.active_environment()).map_err(anyhow::Error::msg)?;
        ensure!(status.port == port, "port {port} is in use by another program");
        let start = Instant::now();
        loop {
            let status = game.poll_status();
            ensure!(!status.crashed, "the game stopped: {:?} {:?}", status.last_error, status.stderr_tail);
            if status.connected {
                ensure!(status.sim_mode == SimMode::EditPaused, "editing must start paused");
                break;
            }
            ensure!(start.elapsed() < Duration::from_secs(40), "the game did not show the track in 40 s");
            std::thread::sleep(Duration::from_millis(200));
        }
        let link = game.game_link();
        Ok(Session { studio: Mutex::new(studio), canvas: Canvas::default(), game, link })
    }

    /// Sends the whole scene, as often as the game needs to get its track on screen.
    pub fn sync_scene(&self) -> Result<DeltaSyncReport> {
        let start = Instant::now();
        loop {
            let sync = self.game.sync_whole_scene(&self.studio).map_err(anyhow::Error::msg)?;
            if !sync.track_loading {
                return Ok(sync);
            }
            ensure!(start.elapsed() < Duration::from_secs(40), "the game did not show the track in 40 s");
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    pub fn canvas(&self, op: CanvasOp) -> Result<CanvasReply> {
        self.canvas.run(op, &self.studio, &self.link).map_err(anyhow::Error::msg)
    }

    pub fn edit(&self, command: StudioCommand) -> Result<DeltaSyncReport> {
        let mut studio = self.studio.lock().expect("studio lock");
        studio.dispatch(command)?;
        let deltas = studio.take_pending_deltas();
        let bundle = studio.bundle_dir().map(std::path::Path::to_path_buf);
        drop(studio);
        self.game.flush_deltas(bundle.as_deref(), &deltas).map_err(anyhow::Error::msg)
    }

    fn entity_at_center(&self) -> Result<Option<u64>> {
        self.entity_at(0.5, 0.5)
    }

    fn name_at_center(&self) -> Result<Option<String>> {
        Ok(self.canvas(CanvasOp::Hover { u: 0.5, v: 0.5 })?.target.and_then(|t| t.name))
    }

    pub fn entity_at(&self, u: f32, v: f32) -> Result<Option<u64>> {
        Ok(self.canvas(CanvasOp::Hover { u, v })?.target.and_then(|t| t.entity_id))
    }

    fn position(&self, id: u64) -> Result<[f32; 3]> {
        let t = self.transform(id)?;
        Ok([t[12], t[13], t[14]])
    }

    pub fn transform(&self, id: u64) -> Result<Mat4> {
        let studio = self.studio.lock().expect("studio lock");
        let entities = &studio.scene().context("no scene")?.entities;
        let e = entities.iter().find(|e| e.id == id).context("entity is gone")?;
        Ok(e.transform)
    }

    pub fn look_at(&self, port: u16, target: [f32; 3]) -> Result<()> {
        let eye = [target[0], target[1] + 7.0, target[2] - 12.0];
        let pitch = -(7.0f32).atan2(12.0);
        set_freecam(port, true, Some((eye, 0.0, pitch)), Duration::from_secs(2))?;
        std::thread::sleep(Duration::from_millis(250));
        Ok(())
    }

    /// A game that just took a whole scene answers its first question late.
    pub fn first_car(&self) -> Result<[f32; 3]> {
        let start = Instant::now();
        loop {
            match self.game.query_race_cars() {
                Ok(cars) => return Ok(cars.first().context("no cars")?.pos),
                Err(e) => ensure!(start.elapsed() < Duration::from_secs(5), "the game does not answer: {e}"),
            }
        }
    }

    /// An open, level spot near the start line.
    pub fn open_spot(&self, port: u16) -> Result<[f32; 3]> {
        let car = self.first_car()?;
        let near: Vec<[f32; 2]> =
            (0..64).map(|i| [car[0] + (i % 8) as f32 * 12.0 - 42.0, car[2] + (i / 8) as f32 * 12.0 - 42.0]).collect();
        let ground = ground_heights(&self.link, &near, car[1] + 3.0).map_err(anyhow::Error::msg)?;
        for (at, y) in near.iter().zip(&ground.heights) {
            let Some(y) = *y else { continue };
            self.look_at(port, [at[0], y, at[1]])?;
            let hit = pick_world(&self.link, 0.5, 0.5, &[]).map_err(anyhow::Error::msg)?;
            if hit.is_ground && (hit.pos[1] - y).abs() < 0.3 && self.clear_view()? {
                return Ok([at[0], y, at[1]]);
            }
        }
        anyhow::bail!("no open ground near the start line")
    }

    /// Nothing but ground in the middle of the picture.
    fn clear_view(&self) -> Result<bool> {
        for (u, v) in [(0.35, 0.4), (0.65, 0.4), (0.35, 0.6), (0.65, 0.6), (0.5, 0.75)] {
            if !pick_world(&self.link, u, v, &[]).map_err(anyhow::Error::msg)?.is_ground {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Drops the player's car onto a spot with the race running. Returns its height after `settle`.
    pub fn drop_car(&mut self, at: [f32; 3], height: f32, settle: Duration) -> Result<f32> {
        let cars = |s: &Self| s.game.query_race_cars().map_err(anyhow::Error::msg);
        let slot = cars(self)?.iter().find(|c| c.human).context("no player car")?.slot;
        let put = |s: &Self, pos| s.game.set_car_pose(slot, pos, None, true).map_err(anyhow::Error::msg);
        self.game.set_sim_mode(SimMode::EditLive).map_err(anyhow::Error::msg)?;
        put(self, [at[0], at[1] + height + 1.5, at[2]])?;
        std::thread::sleep(settle);
        let rest = cars(self)?.iter().find(|c| c.slot == slot).context("the car is gone")?.pos[1];
        put(self, [at[0] + 40.0, at[1] + 1.0, at[2] + 40.0])?;
        self.game.set_sim_mode(SimMode::EditPaused).map_err(anyhow::Error::msg)?;
        Ok(rest)
    }
}

/// Runs one check in a game of its own and prints the result: `--dir <empty dir> --port <n>`.
pub fn run_live(args: &[String], check: impl FnOnce(&mut Session, u16) -> Result<serde_json::Value>) -> Result<()> {
    let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let dir = PathBuf::from(flag("--dir").context("missing required flag `--dir`")?);
    let port: u16 = flag("--port").context("missing required flag `--port`")?.parse()?;
    let mut s = Session::start(dir, port)?;
    let sync = s.sync_scene()?;
    ensure!(sync.failed_count == 0, "scene sync failed: {:?}", sync.problems);
    println!("{}", serde_json::to_string_pretty(&check(&mut s, port)?)?);
    Ok(())
}

pub fn cmd_live_edit_smoke(args: &[String]) -> Result<()> {
    run_live(args, check)
}

fn check(s: &mut Session, port: u16) -> Result<serde_json::Value> {
    let car_grab = check_car_grab(s, port)?;

    let spot = s.open_spot(port)?;
    s.look_at(port, spot)?;
    let under = s.canvas(CanvasOp::Hover { u: 0.5, v: 0.5 })?.target.context("nothing under the cursor")?;
    ensure!(under.is_ground && under.name.is_some(), "the cursor does not name the ground piece: {under:?}");

    let place = s.canvas(CanvasOp::PlaceAt { u: 0.5, v: 0.5, asset_key: None })?.pos.context("no landing spot")?;
    let placed = s.edit(spawn(PROP, place))?;
    ensure!((placed.applied_count, placed.failed_count) == (1, 0), "placing failed: {:?}", placed.problems);
    let id = s.studio.lock().expect("studio lock").scene().and_then(|sc| sc.entities.last().map(|e| e.id)).context("no entity")?;
    ensure!(s.entity_at_center()? == Some(id), "the cursor does not find the placed object");
    ensure!(s.canvas(CanvasOp::Click { u: 0.5, v: 0.5, alt: false })?.target.and_then(|t| t.entity_id) == Some(id), "clicking did not select it");
    s.canvas(CanvasOp::Select { entity_id: None })?;
    ensure!(s.canvas(CanvasOp::Click { u: 0.5, v: 0.5, alt: false })?.target.and_then(|t| t.entity_id) == Some(id), "clicking a deselected object again picked what is behind it");
    let rest = s.drop_car(place, PROP_HEIGHT, Duration::from_millis(1800))? - place[1];
    ensure!(rest > PROP_HEIGHT - 0.5, "a car dropped on the object came to rest {rest:.2} m up, so it is not solid");

    // One drag in several steps, then one Undo.
    s.edit(StudioCommand::SetViewportTool { tool: ViewportTool::Move })?;
    let mut slowest = Duration::ZERO;
    for step in 1..=6 {
        let t = Instant::now();
        let u = 0.5 + step as f32 * 0.05;
        s.canvas(CanvasOp::Drag { entity_id: id, u, v: 0.5, on_ground: true, align: false })?;
        slowest = slowest.max(t.elapsed());
    }
    s.canvas(CanvasOp::EndDrag { cancel: false })?;
    let moved = s.position(id)?;
    ensure!((moved[0] - place[0]).abs() > 1.0, "dragging did not move the object");
    ensure!(s.entity_at_center()? != Some(id), "the game still shows the object in its old place");
    s.edit(StudioCommand::Undo)?;
    ensure!(s.position(id)? == place, "one Undo must take back the whole drag");
    ensure!(s.entity_at_center()? == Some(id), "Undo did not reach the game");

    // Cancelled drags leave nothing behind.
    s.canvas(CanvasOp::Drag { entity_id: id, u: 0.8, v: 0.5, on_ground: false, align: false })?;
    s.canvas(CanvasOp::EndDrag { cancel: true })?;
    ensure!(s.position(id)? == place && s.entity_at_center()? == Some(id), "cancelling did not put it back");

    // The game must refuse what it cannot show.
    let bad = s.edit(spawn("univ/TRK/ANOKA/graf_0x1", [spot[0] + 5.0, spot[1], spot[2]]))?;
    ensure!((bad.applied_count, bad.failed_count) == (0, 1), "an unknown model was reported as placed");
    s.edit(StudioCommand::Undo)?;

    check_custom_model(s, port, spot)?;

    let items = (0..PROP_COUNT)
        .map(|i| BatchSpawnItem {
            name: format!("Batch {i}"),
            kind: EntityKind::AssetProp,
            asset_key: Some(PROP.into()),
            transform: compose_affine_mat4(
                [spot[0] + (i % 60) as f32 * 2.0, spot[1] + 40.0, spot[2] + (i / 60) as f32 * 2.0],
                [0.0; 3],
                [1.0; 3],
                [0.0; 3],
            ),
        })
        .collect();
    let batch = s.edit(StudioCommand::BatchSpawnEntities { layer: EntityLayer::Chaos, items })?;
    ensure!((batch.applied_count, batch.failed_count) == (PROP_COUNT, 0), "batch: {:?}", batch.problems);
    ensure!(sees_batch(s, port, spot)?, "the batch is not in the game");
    s.edit(StudioCommand::CleanChaos)?;
    ensure!(!sees_batch(s, port, spot)?, "Clean Chaos left objects in the game");

    s.look_at(port, spot)?;
    s.edit(StudioCommand::DeleteEntity { entity_id: id })?;
    ensure!(s.entity_at_center()? != Some(id), "the deleted object is still in the game");

    // The game never draws a barrier, but the cursor finds it and cars cannot pass it.
    let wall = StudioCommand::SpawnEntity {
        name: "Smoke Barrier".into(),
        kind: EntityKind::InvisibleTrackBarrier,
        layer: EntityLayer::Permanent,
        asset_key: None,
        transform: compose_affine_mat4(spot, [0.0; 3], [20.0, 2.0, 20.0], [0.0; 3]),
    };
    let made = s.edit(wall)?;
    ensure!((made.applied_count, made.failed_count) == (1, 0), "barrier: {:?}", made.problems);
    ensure!(s.name_at_center()?.as_deref() == Some("Smoke Barrier"), "the cursor does not find the barrier");
    let on_barrier = s.drop_car(spot, 3.0, Duration::from_millis(1800))? - spot[1];
    ensure!(on_barrier > 2.5, "a car dropped on a barrier fell to {on_barrier:.2} m");
    Ok(json!({
        "ok": true,
        "car_grab": car_grab,
        "car_rests_m": rest,
        "car_rests_on_barrier_m": on_barrier,
        "slowest_drag_step_ms": slowest.as_secs_f64() * 1000.0,
        "batch_count": batch.applied_count,
        "batch_ms": batch.elapsed_ms,
    }))
}

/// Looks straight at the first object of the batch, which floats high above the spot.
fn sees_batch(s: &Session, port: u16, spot: [f32; 3]) -> Result<bool> {
    s.look_at(port, [spot[0], spot[1] + 41.0, spot[2]])?;
    Ok(s.name_at_center()?.is_some_and(|n| n.starts_with("Batch ")))
}

fn spawn(asset_key: &str, p: [f32; 3]) -> StudioCommand {
    StudioCommand::SpawnEntity {
        name: "Smoke Prop".into(),
        kind: EntityKind::AssetProp,
        layer: EntityLayer::Permanent,
        asset_key: Some(asset_key.into()),
        transform: compose_affine_mat4(p, [0.0; 3], [1.0; 3], [0.0; 3]),
    }
}

/// A player's own model must reach the game with its colours: red towards us, green on top.
fn check_custom_model(s: &Session, port: u16, spot: [f32; 3]) -> Result<()> {
    // High up, clear of everything on the track.
    let spot = [spot[0], spot[1] + 60.0, spot[2]];
    let folder = s.studio.lock().expect("studio lock").bundle_dir().context("no project")?.to_path_buf();
    let (obj, mtl) = (folder.join("smoke_box.obj"), folder.join("smoke_box.mtl"));
    std::fs::write(&mtl, "newmtl red\nKd 1 0 0\nnewmtl green\nKd 0 1 0\n")?;
    let corners = "v -4 0 -4\nv 4 0 -4\nv 4 0 4\nv -4 0 4\nv -4 5 -4\nv 4 5 -4\nv 4 5 4\nv -4 5 4\n";
    let faces = "usemtl red\nf 4 3 7 8\nf 2 1 5 6\nf 3 2 6 7\nf 1 4 8 5\nusemtl green\nf 5 8 7 6\n";
    std::fs::write(&obj, format!("mtllib smoke_box.mtl\n{corners}{faces}"))?;
    let made = s.edit(StudioCommand::ImportCustomModel {
        obj_path: obj,
        name: "Smoke Box".into(),
        layer: EntityLayer::Chaos,
        position: Some(spot),
    })?;
    ensure!(made.failed_count == 0, "the game refused an imported model: {:?}", made.problems);
    s.look_at(port, [spot[0], spot[1] + 1.0, spot[2]])?;
    ensure!(s.name_at_center()?.as_deref() == Some("Smoke Box"), "the cursor does not find the imported model");
    let photo = s.photo()?;
    let at = |u: f32, v: f32| {
        let i = ((v * photo.height as f32) as u32 * photo.width + (u * photo.width as f32) as u32) as usize * 4;
        [0, 1, 2].map(|c| i32::from(photo.rgba[i + c]))
    };
    let middle = at(0.5, 0.5);
    ensure!(middle[0] > 60 && middle[0] > 2 * middle[1], "the imported model is not red in front: {middle:?}");
    let greens = (0..50).filter(|v| { let p = at(0.5, *v as f32 / 100.0); p[1] > 60 && p[1] > 2 * p[0] }).count();
    ensure!(greens > 0, "the imported model has no green top");
    s.edit(StudioCommand::CleanChaos)?;
    Ok(())
}
