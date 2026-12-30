//! Headless CLI proving 100% of `StudioCommand`s execute with zero GUI/GPU dependencies.

mod agent_check;
mod library_check;
mod live_delta_cli;
mod live_edit_smoke;
mod live_car_check;
mod live_ground_check;
mod live_track_check;
mod lobby_check;

use anyhow::{bail, Context, Result};
use eod_bridge::{
    apply_sim_mode, parse_eodf_header, ping, set_freecam, EodSupervisor, SimMode, DEFAULT_LIVE_PORT,
};
use eod_core::{execute_query, StudioCommand, StudioQuery, StudioState};
use eod_formats::{
    choose_game, chosen_game_file, compose_affine_mat4, default_kit_cache_dir, detect_retail_install, load_catalog_cache,
    query_catalog, AssetQuery, AssetTab, EntityKind, EntityLayer, GameMode,
    InitialGroundPlanePreset, TrackOrigin, WeatherPreset,
};
use std::path::PathBuf;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(sub) = args.first().map(String::as_str) else {
        print_usage();
        return Ok(());
    };

    match sub {
        "new" => cmd_new(&args[1..]),
        "status" => cmd_status(&args[1..]),
        "add-track" => cmd_add_track(&args[1..]),
        "settings" => cmd_settings(&args[1..]),
        "remove" => cmd_remove(&args[1..]),
        "exec-json" => cmd_exec_json(&args[1..]),
        "retail-detect" => cmd_retail_detect(&args[1..]),
        "use-game" => cmd_use_game(&args[1..]),
        "index-retail" => cmd_index_retail(&args[1..]),
        "list-templates" => cmd_list_templates(&args[1..]),
        "search-assets" => cmd_search_assets(&args[1..]),
        "spawn" => cmd_spawn(&args[1..]),
        "batch-spawn" => live_delta_cli::cmd_batch_spawn(&args[1..]),
        "lobby-check" => lobby_check::cmd_lobby_check(&args[1..]),
        "agent-check" => agent_check::cmd_agent_check(&args[1..]),
        "plugin-smoke" => live_delta_cli::cmd_plugin_smoke(&args[1..]),
        "scene-status" => cmd_scene_status(&args[1..]),
        "live-ping" => cmd_live_ping(&args[1..]),
        "live-mode" => cmd_live_mode(&args[1..]),
        "live-freecam" => cmd_live_freecam(&args[1..]),
        "live-smoke" => cmd_live_smoke(&args[1..]),
        "library-check" => library_check::cmd_library_check(&args[1..]),
        "live-edit-smoke" => live_edit_smoke::cmd_live_edit_smoke(&args[1..]),
        "live-track-check" => live_track_check::cmd_live_track_check(&args[1..]),
        "live-ground-check" => live_ground_check::cmd_live_ground_check(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => bail!("unknown subcommand `{other}` (run `eod-cli --help`)"),
    }
}

fn print_usage() {
    println!(
        "eod-cli — Headless EOD Creation Kit CLI\n\
         Subcommands:\n\
         \x20 new            --dir <dir> --name <name> [--track <name>] [--ground-km 1|5|10|<f32>] [--mode racing|derby] [--weather ...]\n\
         \x20 status         --bundle <path.eodproj>\n\
         \x20 add-track      --bundle <path.eodproj> --name <track_no_spaces> [--ground-km ...] [--mode ...]\n\
         \x20 settings       --bundle <path.eodproj> [--description <text>] [--author <name>] [--version <ver>]\n\
         \x20 remove         --bundle <path.eodproj> [--trash-dir <dir>]\n\
         \x20 exec-json      [--bundle <path.eodproj>] '<json StudioCommand>'\n\
         \x20 retail-detect  [--disc <path>]\n\
         \x20 use-game       <path to eod>|--auto\n\
         \x20 index-retail   [--disc <path>] [--cache <dir>]\n\
         \x20 list-templates [--cache <dir>]\n\
         \x20 search-assets  --tab objects|materials|textures|decals|all [--q <query>] [--category <cat>] [--limit <n>] [--cache <dir>]\n\
         \x20 live-edit-smoke --dir <empty dir> --port <n>   (EOD_BIN=<game>) edits a running game and checks the result\n\
         \x20 live-track-check --dir <empty dir> --port <n> [--kinds <list>]   the same for the track's own objects\n\
         \x20 live-ground-check --dir <empty dir> --port <n> [--photos <dir>]   the same for terrain, plants, lines and roads\n\
         \x20 lobby-check    --dir <empty dir> --port <n>   hosts and joins an online race with two games on this computer\n\
         \x20 library-check  --dir <empty dir> --port <n> [--every <n>] [--find <text>] [--photos <dir>]"
    );
}

fn cmd_new(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(require_flag(args, "--dir")?);
    let name = require_flag(args, "--name")?;
    let track = opt_flag(args, "--track").unwrap_or_else(|| "Track 1".to_string());
    let author = opt_flag(args, "--author").unwrap_or_else(|| "Creator".to_string());
    let description = opt_flag(args, "--description").unwrap_or_default();
    let version = opt_flag(args, "--version").unwrap_or_else(|| "1.0.0".to_string());
    let mode = parse_mode(opt_flag(args, "--mode").as_deref().unwrap_or("racing"))?;
    let weather = parse_weather(opt_flag(args, "--weather").as_deref().unwrap_or("bright-day"))?;
    let ground = parse_ground(opt_flag(args, "--ground-km").as_deref().unwrap_or("5"))?;

    let mut studio = StudioState::new();
    let outcome = studio.dispatch(StudioCommand::CreateProject {
        parent_dir: dir,
        project_name: name,
        description,
        author,
        version,
        first_track_name: track,
        game_mode: mode,
        weather,
        origin: TrackOrigin::Blank {
            initial_ground_plane: ground,
        },
    })?;
    println!("{}", serde_json::to_string_pretty(&outcome)?);
    Ok(())
}

fn cmd_status(args: &[String]) -> Result<()> {
    let bundle = PathBuf::from(require_flag(args, "--bundle")?);
    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::OpenProject { bundle_dir: bundle })?;
    let project = studio.project().context("project missing after open")?;
    println!("{}", serde_json::to_string_pretty(project)?);
    Ok(())
}

fn cmd_add_track(args: &[String]) -> Result<()> {
    let bundle = PathBuf::from(require_flag(args, "--bundle")?);
    let name = require_flag(args, "--name")?;
    let mode = parse_mode(opt_flag(args, "--mode").as_deref().unwrap_or("racing"))?;
    let weather = parse_weather(opt_flag(args, "--weather").as_deref().unwrap_or("bright-day"))?;
    let ground = parse_ground(opt_flag(args, "--ground-km").as_deref().unwrap_or("5"))?;

    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::OpenProject { bundle_dir: bundle })?;
    studio.dispatch(StudioCommand::AddTrack {
        track_name: name,
        game_mode: mode,
        weather,
        origin: TrackOrigin::Blank {
            initial_ground_plane: ground,
        },
    })?;
    let saved = studio.dispatch(StudioCommand::SaveProject)?;
    println!("{}", serde_json::to_string_pretty(&saved)?);
    Ok(())
}

fn cmd_settings(args: &[String]) -> Result<()> {
    let bundle = PathBuf::from(require_flag(args, "--bundle")?);
    let description = opt_flag(args, "--description");
    let author = opt_flag(args, "--author");
    let version = opt_flag(args, "--version");

    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::OpenProject { bundle_dir: bundle })?;
    studio.dispatch(StudioCommand::UpdateProjectSettings {
        description,
        author,
        version,
        thumbnail_path: None,
    })?;
    let saved = studio.dispatch(StudioCommand::SaveProject)?;
    println!("{}", serde_json::to_string_pretty(&saved)?);
    Ok(())
}

fn cmd_remove(args: &[String]) -> Result<()> {
    let bundle = PathBuf::from(require_flag(args, "--bundle")?);
    let trash_dir = opt_flag(args, "--trash-dir").map(PathBuf::from);
    let mut studio = StudioState::new();
    let outcome = studio.dispatch(StudioCommand::RemoveProjectToTrash {
        bundle_dir: bundle,
        trash_dir,
    })?;
    println!("{}", serde_json::to_string_pretty(&outcome)?);
    Ok(())
}

fn cmd_exec_json(args: &[String]) -> Result<()> {
    let bundle = opt_flag(args, "--bundle").map(PathBuf::from);
    let json_payload = args.last().context("missing JSON StudioCommand argument")?;
    let cmd: StudioCommand = serde_json::from_str(json_payload)
        .with_context(|| format!("parsing StudioCommand JSON: {json_payload}"))?;
    let mut studio = StudioState::new();
    if let Some(bundle_dir) = bundle {
        studio.dispatch(StudioCommand::OpenProject { bundle_dir })?;
    }
    let outcome = studio.dispatch(cmd)?;
    if studio.is_dirty() {
        studio.dispatch(StudioCommand::SaveProject)?;
    }
    println!("{}", serde_json::to_string_pretty(&outcome)?);
    Ok(())
}

fn cmd_retail_detect(args: &[String]) -> Result<()> {
    let disc = opt_flag(args, "--disc").map(PathBuf::from);
    let status = detect_retail_install(disc.as_deref());
    println!("{}", serde_json::to_string_pretty(&status)?);
    Ok(())
}

/// Remembers which game build the kit runs.
fn cmd_use_game(args: &[String]) -> Result<()> {
    let game = args.first().context("use-game needs a path, or --auto")?;
    let path = (game != "--auto").then(|| PathBuf::from(game));
    choose_game(&chosen_game_file(), path.as_deref())?;
    cmd_retail_detect(&[])
}

fn cmd_index_retail(args: &[String]) -> Result<()> {
    let disc_dir = opt_flag(args, "--disc").map(PathBuf::from);
    let cache_dir = opt_flag(args, "--cache").map(PathBuf::from);
    let mut studio = StudioState::new();
    let outcome = studio.dispatch(StudioCommand::IndexRetailAssets {
        disc_dir,
        cache_dir,
    })?;
    println!("{}", serde_json::to_string_pretty(&outcome)?);
    Ok(())
}

fn cmd_list_templates(args: &[String]) -> Result<()> {
    let cache = opt_flag(args, "--cache")
        .map(PathBuf::from)
        .unwrap_or_else(default_kit_cache_dir);
    let catalog = load_catalog_cache(&cache)
        .with_context(|| format!("loading catalog from {} (run `index-retail` first)", cache.display()))?;
    println!("{}", serde_json::to_string_pretty(&catalog.track_templates)?);
    Ok(())
}

fn cmd_search_assets(args: &[String]) -> Result<()> {
    let cache = opt_flag(args, "--cache")
        .map(PathBuf::from)
        .unwrap_or_else(default_kit_cache_dir);
    let tab = parse_tab(opt_flag(args, "--tab").as_deref().unwrap_or("objects"))?;
    let search = opt_flag(args, "--q");
    let category = opt_flag(args, "--category");
    let limit = opt_flag(args, "--limit").and_then(|s| s.parse::<usize>().ok());

    let catalog = load_catalog_cache(&cache)
        .with_context(|| format!("loading catalog from {} (run `index-retail` first)", cache.display()))?;
    let res = query_catalog(
        &catalog,
        &AssetQuery {
            tab: Some(tab),
            search,
            category,
            limit,
        },
    );
    println!("{}", serde_json::to_string_pretty(&res)?);
    Ok(())
}

fn cmd_spawn(args: &[String]) -> Result<()> {
    let bundle = PathBuf::from(require_flag(args, "--bundle")?);
    let name = require_flag(args, "--name")?;
    let kind = match opt_flag(args, "--kind").as_deref().unwrap_or("prop") {
        "prop" => EntityKind::AssetProp,
        "track-barrier" => EntityKind::InvisibleTrackBarrier,
        "height-barrier" => EntityKind::InvisibleHeightBarrier,
        "group" => EntityKind::Group,
        other => bail!("invalid --kind `{other}`"),
    };
    let layer = match opt_flag(args, "--layer").as_deref().unwrap_or("permanent") {
        "permanent" => EntityLayer::Permanent,
        "chaos" => EntityLayer::Chaos,
        other => bail!("invalid --layer `{other}`"),
    };
    let asset_key = opt_flag(args, "--asset-key");
    let x: f32 = opt_flag(args, "--x").unwrap_or_else(|| "0".into()).parse()?;
    let y: f32 = opt_flag(args, "--y").unwrap_or_else(|| "0".into()).parse()?;
    let z: f32 = opt_flag(args, "--z").unwrap_or_else(|| "0".into()).parse()?;
    let skew_xy: f32 = opt_flag(args, "--skew-xy").unwrap_or_else(|| "0".into()).parse()?;

    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::OpenProject { bundle_dir: bundle })?;
    let transform = compose_affine_mat4([x, y, z], [0.0; 3], [1.0; 3], [skew_xy, 0.0, 0.0]);
    studio.dispatch(StudioCommand::SpawnEntity {
        name,
        kind,
        layer,
        asset_key,
        transform,
    })?;
    let saved = studio.dispatch(StudioCommand::SaveAll)?;
    println!("{}", serde_json::to_string_pretty(&saved)?);
    Ok(())
}

fn cmd_scene_status(args: &[String]) -> Result<()> {
    let bundle = PathBuf::from(require_flag(args, "--bundle")?);
    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::OpenProject { bundle_dir: bundle })?;
    let snap = execute_query(&studio, StudioQuery::ActiveSceneSnapshot)
        .map_err(|e| anyhow::anyhow!(e))?;
    println!("{}", serde_json::to_string_pretty(&snap)?);
    Ok(())
}

fn cmd_live_ping(args: &[String]) -> Result<()> {
    let port: u16 = opt_flag(args, "--port")
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_LIVE_PORT);
    let resp = ping(port, std::time::Duration::from_secs(2))?;
    println!("{}", serde_json::to_string_pretty(&resp)?);
    Ok(())
}

fn cmd_live_mode(args: &[String]) -> Result<()> {
    let port: u16 = opt_flag(args, "--port")
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_LIVE_PORT);
    let mode_str = args.first().map(String::as_str).unwrap_or("edit_live");
    let mode = match mode_str {
        "edit_live" => SimMode::EditLive,
        "edit_paused" => SimMode::EditPaused,
        "drive" => SimMode::Drive,
        other => bail!("invalid mode `{other}` (expected edit_live, edit_paused, or drive)"),
    };
    let resp = apply_sim_mode(port, mode, std::time::Duration::from_secs(2))?;
    println!("{}", serde_json::to_string_pretty(&resp)?);
    Ok(())
}

fn cmd_live_freecam(args: &[String]) -> Result<()> {
    let port: u16 = opt_flag(args, "--port")
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_LIVE_PORT);
    let on = opt_flag(args, "--on").map(|v| v != "false" && v != "0").unwrap_or(true);
    let pose = match (opt_flag(args, "--x"), opt_flag(args, "--y"), opt_flag(args, "--z")) {
        (Some(x), Some(y), Some(z)) => {
            let yaw = opt_flag(args, "--yaw").unwrap_or_else(|| "0".into()).parse()?;
            let pitch = opt_flag(args, "--pitch").unwrap_or_else(|| "0".into()).parse()?;
            Some(([x.parse()?, y.parse()?, z.parse()?], yaw, pitch))
        }
        _ => None,
    };
    let resp = set_freecam(port, on, pose, std::time::Duration::from_secs(2))?;
    println!("{}", serde_json::to_string_pretty(&resp)?);
    Ok(())
}

fn cmd_live_smoke(args: &[String]) -> Result<()> {
    let port: u16 = opt_flag(args, "--port")
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_LIVE_PORT);
    let track = opt_flag(args, "--track");
    let mut sup = EodSupervisor::new(port);
    sup.connect_or_launch(track.as_deref().unwrap_or("ANOKA"))
        .map_err(|e| anyhow::anyhow!(e))?;
    let mut final_status = sup.poll_status();
    let mut frame_seq = 0u64;
    // Two seconds on a quiet Mac, much longer on a busy one.
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        final_status = sup.poll_status();
        if let Some(ref p) = final_status.surface.frame_stream_path {
            if let Ok(bytes) = std::fs::read(p) {
                if bytes.len() >= 32 {
                    if let Ok(hdr) = parse_eodf_header(&bytes[..32]) {
                        frame_seq = hdr.sequence;
                    }
                }
            }
        }
        if final_status.crashed || (final_status.connected && frame_seq >= 10) {
            break;
        }
    }
    let mut freecam_ok = false;
    let mut f4_drive_ok = false;
    let mut input_socket_ok = false;
    if final_status.connected && !final_status.crashed {
        freecam_ok = sup.stream_freecam_pose([0.0, 12.0, -24.0], 0.1, -0.2).is_ok();
        let entered_drive = sup.set_sim_mode(SimMode::Drive).is_ok();
        if entered_drive {
            input_socket_ok = matches!(sup.send_drive_keys(true, &[0x57]), Ok(true));
            let _ = sup.send_drive_keys(false, &[]);
        }
        let back_to_edit = sup.set_sim_mode(SimMode::EditLive).is_ok();
        f4_drive_ok = entered_drive && back_to_edit;
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "status": final_status,
            "eodf_frame_sequence": frame_seq,
            "freecam_ok": freecam_ok,
            "f4_drive_ok": f4_drive_ok,
            "input_socket_ok": input_socket_ok
        }))?
    );
    sup.stop();
    if final_status.crashed || !final_status.connected {
        bail!("live-smoke failed: connected={}, crashed={}", final_status.connected, final_status.crashed);
    }
    Ok(())
}

fn opt_flag(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn require_flag(args: &[String], flag: &str) -> Result<String> {
    opt_flag(args, flag).with_context(|| format!("missing required flag `{flag}`"))
}

fn parse_mode(s: &str) -> Result<GameMode> {
    match s {
        "racing" => Ok(GameMode::Racing),
        "derby" => Ok(GameMode::Derby),
        other => bail!("invalid --mode `{other}`"),
    }
}

fn parse_weather(s: &str) -> Result<WeatherPreset> {
    match s {
        "bright-day" => Ok(WeatherPreset::BrightDay),
        "overcast" => Ok(WeatherPreset::Overcast),
        "sunset" => Ok(WeatherPreset::Sunset),
        "night" => Ok(WeatherPreset::Night),
        "same-as-template" => Ok(WeatherPreset::SameAsTemplate),
        other => bail!("invalid --weather `{other}`"),
    }
}

fn parse_ground(s: &str) -> Result<InitialGroundPlanePreset> {
    match s {
        "1" => Ok(InitialGroundPlanePreset::Km1),
        "5" => Ok(InitialGroundPlanePreset::Km5),
        "10" => Ok(InitialGroundPlanePreset::Km10),
        other => Ok(InitialGroundPlanePreset::Custom {
            extent_km: other.parse()?,
        }),
    }
}

fn parse_tab(s: &str) -> Result<AssetTab> {
    match s {
        "objects" => Ok(AssetTab::Objects),
        "materials" => Ok(AssetTab::Materials),
        "textures" => Ok(AssetTab::Textures),
        "decals" => Ok(AssetTab::Decals),
        "all" => Ok(AssetTab::All),
        other => bail!("invalid --tab `{other}`"),
    }
}
