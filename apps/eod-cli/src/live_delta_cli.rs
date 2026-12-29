//! Headless CLI subcommands for `EOD-LIVE-02` (`batch-spawn` and `live-delta-smoke`).

use anyhow::{bail, Result};
use eod_bridge::{
    flush_deltas_over_client, register_mcp_server_config, send_studio_agent_request,
    DirectorLobbyHost, DriverLobbyClient, LiveLinkClient, LobbyConfig, StudioAgentSocketServer,
    DEFAULT_LIVE_PORT,
};
use eod_core::{BatchSpawnItem, LiveDeltaOp, StudioCommand, StudioState};
use eod_formats::{compose_affine_mat4, EntityKind, EntityLayer, SceneEntity};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn cmd_batch_spawn(args: &[String]) -> Result<()> {
    let bundle = PathBuf::from(require_flag(args, "--bundle")?);
    let count: usize = opt_flag(args, "--count")
        .unwrap_or_else(|| "100".into())
        .parse()?;
    let layer = match opt_flag(args, "--layer").as_deref().unwrap_or("chaos") {
        "permanent" => EntityLayer::Permanent,
        "chaos" => EntityLayer::Chaos,
        other => bail!("invalid --layer `{other}`"),
    };
    let asset_key = opt_flag(args, "--asset-key").or_else(|| Some("obj::haybale".into()));

    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::OpenProject { bundle_dir: bundle })?;
    let items: Vec<BatchSpawnItem> = (0..count)
        .map(|i| BatchSpawnItem {
            name: format!("BatchProp_{i}"),
            kind: EntityKind::AssetProp,
            asset_key: asset_key.clone(),
            transform: compose_affine_mat4(
                [(i % 50) as f32 * 1.5, 1.0, (i / 50) as f32 * 1.5],
                [0.0; 3],
                [1.0; 3],
                [0.0; 3],
            ),
        })
        .collect();
    let outcome = studio.dispatch(StudioCommand::BatchSpawnEntities { layer, items })?;

    if let Some(port_s) = opt_flag(args, "--live-port") {
        let port: u16 = port_s.parse().unwrap_or(DEFAULT_LIVE_PORT);
        let deltas = studio.take_pending_deltas();
        let mut client = LiveLinkClient::new(port);
        let report = flush_deltas_over_client(&mut client, &deltas, Duration::from_secs(2))?;
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "outcome": outcome,
                "live_sync": report
            }))?
        );
    } else {
        println!("{}", serde_json::to_string_pretty(&outcome)?);
    }
    Ok(())
}

fn opt_flag(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn require_flag(args: &[String], flag: &str) -> Result<String> {
    opt_flag(args, flag).ok_or_else(|| anyhow::anyhow!("missing required flag `{flag}`"))
}

/// Real loopback smoke test for `EOD-LIVE-MP-01` Director-vs-Driver lobby.
pub fn cmd_lobby_smoke(_args: &[String]) -> Result<()> {
    let t0 = Instant::now();
    let host = DirectorLobbyHost::start(
        "127.0.0.1:0",
        LobbyConfig {
            host_name: "Director".into(),
            track_name: "Afton Live".into(),
            join_code: "EOD-QA".into(),
            max_drivers: 4,
            target_grid_size: 8,
        },
    )?;
    host.register_asset_hash("sha256:qa_ramp_01");
    let mut d1 = DriverLobbyClient::join(host.addr(), "EOD-QA", "DriverA", 0)?;
    host.broadcast_delta(LiveDeltaOp::EntitySpawn {
        entity: SceneEntity {
            id: 1,
            name: "LiveRamp".into(),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Chaos,
            visible: true,
            frozen: false,
            retail_object: None,
            asset_key: Some("obj::ramp".into()),
            transform: compose_affine_mat4([5.0, 0.0, 5.0], [0.0; 3], [1.0; 3], [0.0; 3]),
        },
    })?;
    let (_seq, _ev) = d1.recv_delta(Duration::from_secs(2))?;
    let mut d2 = DriverLobbyClient::join(host.addr(), "EOD-QA", "LateDriverB", 0)?;
    host.broadcast_clean_chaos()?;
    let (_, c1) = d1.recv_delta(Duration::from_secs(2))?;
    let (_, c2) = d2.recv_delta(Duration::from_secs(2))?;
    let snap = host.snapshot();
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ok": c1 == LiveDeltaOp::ChaosClean && c2 == LiveDeltaOp::ChaosClean,
            "connected_drivers": snap.connected_drivers,
            "ai_backfill_count": snap.ai_backfill_count,
            "late_joiner_synced_deltas": d2.initial_deltas.len(),
            "active_chaos_count": snap.active_chaos_count,
            "elapsed_ms": t0.elapsed().as_secs_f64() * 1000.0
        }))?
    );
    Ok(())
}

/// Real Unix socket & `.bak`-safe MCP registration smoke test for `PLAT-AGENT-01`.
pub fn cmd_agent_smoke(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(require_flag(args, "--dir")?);
    let sock = dir.join("studio.sock");
    let mcp_cfg = dir.join("mcp_config.json");
    std::fs::write(&mcp_cfg, r#"{"mcpServers":{}}"#)?;

    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::CreateProject {
        parent_dir: dir.clone(),
        project_name: "AgentSmoke".into(),
        description: String::new(),
        author: "QA".into(),
        version: "1.0.0".into(),
        first_track_name: "Track1".into(),
        game_mode: eod_formats::GameMode::Racing,
        weather: eod_formats::WeatherPreset::BrightDay,
        origin: eod_formats::TrackOrigin::Blank {
            initial_ground_plane: eod_formats::InitialGroundPlanePreset::Km5,
        },
    })?;
    let shared = std::sync::Arc::new(std::sync::Mutex::new(studio));
    let _srv = StudioAgentSocketServer::start(sock.clone(), std::sync::Arc::clone(&shared))?;

    let t0 = Instant::now();
    let exec_resp = send_studio_agent_request(
        &sock,
        &serde_json::json!({
            "op": "studio/exec",
            "command": {
                "cmd": "spawn_entity",
                "name": "AgentCone",
                "kind": "asset_prop",
                "layer": "chaos",
                "asset_key": "obj::cone"
            }
        }),
    )?;
    let rtt_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let reg = register_mcp_server_config(&mcp_cfg, &PathBuf::from("/usr/local/bin/eod-kit-mcp"), &sock)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ok": exec_resp["ok"].as_bool() == Some(true),
            "rtt_ms": rtt_ms,
            "backup_created": reg.backup_path.as_ref().is_some_and(|p| p.exists()),
            "server_name": reg.server_name,
        }))?
    );
    Ok(())
}

/// Headless smoke test for `PLAT-PLUGIN-01` (PluginHost + drop-in importer sandbox).
pub fn cmd_plugin_smoke(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(require_flag(args, "--dir")?);
    let mut studio = StudioState::new();
    let out = studio.dispatch(StudioCommand::CreateProject {
        parent_dir: dir,
        project_name: "PluginSmoke".into(),
        description: String::new(),
        author: "QA".into(),
        version: "1.0.0".into(),
        first_track_name: "Track1".into(),
        game_mode: eod_formats::GameMode::Racing,
        weather: eod_formats::WeatherPreset::BrightDay,
        origin: eod_formats::TrackOrigin::Blank {
            initial_ground_plane: eod_formats::InitialGroundPlanePreset::Km5,
        },
    })?;
    let bundle = out.bundle_dir.expect("bundle_dir");

    let mut host = eod_plugin_api::PluginHost::new();
    host.register(Box::new(eod_plugin_api::ReferenceChaosAuditPlugin::default()));
    let hook_out = host.dispatch_hook(&eod_plugin_api::PluginHookContext {
        hook: eod_plugin_api::LifecycleHook::OnValidate,
        project_name: "PluginSmoke".into(),
        active_track_id: "track_1".into(),
        entity_count: 1,
        chaos_count: 1,
    })?;

    let script = r#"cat > "$EOD_IMPORTER_RESULT_JSON" <<'EOF'
{"schema_version":1,"job_id":"qa_imp","source_format":"foreign_obj","commands":[{"cmd":"spawn_entity","name":"SandboxedProp","kind":"asset_prop","layer":"permanent","asset_key":"obj::ramp"}]}
EOF"#;
    let report = eod_plugin_api::stage_and_run_importer(
        &bundle,
        "qa_imp",
        std::path::Path::new("/bin/sh"),
        &["-c", script],
        Duration::from_secs(3),
        &mut studio,
    )?;

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ok": report.commands_applied == 1 && hook_out.len() == 1,
            "commands_applied": report.commands_applied,
            "webhooks_logged": host.webhook_log().len(),
        }))?
    );
    Ok(())
}
