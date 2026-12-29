//! Real Unix socket, stripped-API-key subprocess, and `.bak`-safe MCP registration tests
//! for `PLAT-AGENT-01`.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eod_bridge::{
    register_mcp_server_config, run_stripped_api_key_subprocess, send_studio_agent_request,
    AgentHookError, StudioAgentSocketServer,
};
use eod_core::{StudioCommand, StudioState};
use eod_formats::{GameMode, InitialGroundPlanePreset, TrackOrigin, WeatherPreset};
use serde_json::json;

#[test]
fn unix_socket_agent_bridge_executes_studio_commands_and_registers_mcp_with_bak() {
    let tmp = tempfile::tempdir().unwrap();
    let mut studio = StudioState::new();
    studio
        .dispatch(StudioCommand::CreateProject {
            parent_dir: tmp.path().to_path_buf(),
            project_name: "AgentTrack".into(),
            description: String::new(),
            author: "Tester".into(),
            version: "1.0.0".into(),
            first_track_name: "Track1".into(),
            game_mode: GameMode::Racing,
            weather: WeatherPreset::BrightDay,
            origin: TrackOrigin::Blank {
                initial_ground_plane: InitialGroundPlanePreset::Km5,
            },
        })
        .unwrap();

    let shared = Arc::new(Mutex::new(studio));
    let sock_path = tmp.path().join("studio.sock");
    let _server = StudioAgentSocketServer::start(sock_path.clone(), Arc::clone(&shared)).unwrap();

    // Local round-trip executes a schema-validated StudioCommand live (<20ms target)
    let t0 = Instant::now();
    let spawn_resp = send_studio_agent_request(
        &sock_path,
        &json!({
            "op": "studio/exec",
            "command": {
                "cmd": "spawn_entity",
                "name": "AgentRamp",
                "kind": "asset_prop",
                "layer": "chaos",
                "asset_key": "obj::ramp"
            }
        }),
    )
    .unwrap();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(spawn_resp["ok"], true);
    assert!(elapsed_ms < 250.0, "local Unix socket round-trip too slow: {elapsed_ms}ms");

    // Verify 1 atomic Undo step reverses the agent command cleanly
    let undo_resp = send_studio_agent_request(
        &sock_path,
        &json!({"op": "studio/exec", "command": {"cmd": "undo"}}),
    )
    .unwrap();
    assert_eq!(undo_resp["ok"], true);
    let status_resp = send_studio_agent_request(&sock_path, &json!({"op": "studio/status"})).unwrap();
    assert_eq!(status_resp["ok"], true);
    let snap = &status_resp["result"]["snapshot"];
    assert_eq!(snap["chaos_count"].as_u64(), Some(0));
    assert_eq!(snap["permanent_count"].as_u64(), Some(0));

    // 1-click .bak-safe MCP config registration preserves existing servers
    let cfg_path = tmp.path().join("mcp_config.json");
    fs::write(
        &cfg_path,
        r#"{"mcpServers":{"existing":{"command":"/bin/true"}}}"#,
    )
    .unwrap();
    let reg = register_mcp_server_config(&cfg_path, Path::new("/usr/local/bin/eod-kit-mcp"), &sock_path)
        .unwrap();
    assert!(reg.backup_path.as_ref().is_some_and(|p| p.exists()));
    let updated: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&cfg_path).unwrap()).unwrap();
    assert!(updated["mcpServers"]["existing"].is_object());
    assert_eq!(
        updated["mcpServers"]["eod-creation-kit"]["command"],
        "/usr/local/bin/eod-kit-mcp"
    );

    // Stripped-API-key subprocess runner strips OPENAI/ANTHROPIC/GEMINI keys
    let out = run_stripped_api_key_subprocess(
        Path::new("/usr/bin/env"),
        &[],
        Duration::from_secs(2),
    )
    .unwrap();
    assert!(!out.contains("OPENAI_API_KEY="));
    assert!(!out.contains("ANTHROPIC_API_KEY="));
    assert!(!out.contains("GEMINI_API_KEY="));
}

#[test]
fn negative_agent_bridge_rejects_corrupt_mcp_config_and_invalid_studio_command() {
    let tmp = tempfile::tempdir().unwrap();
    let shared = Arc::new(Mutex::new(StudioState::new()));
    let sock_path = tmp.path().join("studio_neg.sock");
    let _server = StudioAgentSocketServer::start(sock_path.clone(), Arc::clone(&shared)).unwrap();

    // 1. Invalid StudioCommand payload rejected cleanly without panicking
    let bad_cmd = send_studio_agent_request(
        &sock_path,
        &json!({"op": "studio/exec", "command": {"cmd": "nonexistent_op_xyz"}}),
    )
    .unwrap();
    assert_eq!(bad_cmd["ok"], false);
    assert!(bad_cmd["error"]
        .as_str()
        .unwrap_or("")
        .contains("invalid_studio_command"));

    // 2. Corrupt MCP config JSON fails cleanly without clobbering file
    let bad_cfg = tmp.path().join("corrupt_mcp.json");
    let original = "{not valid json!!!";
    fs::write(&bad_cfg, original).unwrap();
    let err = register_mcp_server_config(&bad_cfg, Path::new("/bin/eod-kit-mcp"), &sock_path)
        .err()
        .expect("corrupt JSON must return typed error");
    assert!(matches!(err, AgentHookError::InvalidConfigJson { .. }));
    assert_eq!(fs::read_to_string(&bad_cfg).unwrap(), original);
}
