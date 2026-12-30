//! Hybrid JSON/binary Live Link client, `eod` process supervisor, and shared viewport frame contract.

pub mod agent_hook;
pub mod agent_socket;
pub mod canvas;
mod canvas_drag;
mod canvas_marks;
mod canvas_math;
pub mod canvas_tools;
pub mod delta_codec;
pub mod frame_stream;
pub mod input_socket;
mod launch_env;
mod live_models;
pub mod live_cars;
pub mod live_link;
pub mod live_sync;
mod live_terrain;
pub mod mp_lobby;
pub mod mp_lobby_client;
mod ribbons;
pub mod supervisor;
mod tool_marks;
pub mod world_query;

pub use agent_hook::{
    detect_agent_providers, register_mcp_server_config, run_stripped_api_key_subprocess,
    AgentHookError, AgentProvider, DetectedAgentProvider, McpRegistrationResult,
    STRIPPED_API_KEY_VARS,
};
pub use agent_socket::{send_studio_agent_request, AgentSocketError, StudioAgentSocketServer};
pub use canvas_tools::{CanvasTool, NavPick};
pub use canvas::{Canvas, CanvasCamera, CanvasOp, CanvasReply, CanvasTarget};
pub use delta_codec::{
    coalesce_deltas, decode_batch_spawn_binary, decode_bvh_patch_binary,
    encode_batch_spawn_binary, encode_bvh_patch_binary, DeltaCodecError,
    EODB_MAGIC, EODB_VERSION, OPCODE_BATCH_SPAWN, OPCODE_BVH_PATCH,
};

pub use frame_stream::{
    parse_eodf_header, EodfHeader, FrameStreamError, ViewportSurfaceDescriptor, EODF_HEADER_SIZE,
    EODF_MAGIC, EODF_MAX_HEIGHT, EODF_MAX_WIDTH, EODF_VERSION,
};
pub use input_socket::{
    encode_input_packet, EditorInputSender, InputSocketError, INPUT_PACKET_SIZE,
    MAX_UNIX_SOCKET_PATH_BYTES,
};
pub use live_cars::LiveCarState;
pub use live_link::{
    apply_sim_mode, ping, query_world_telemetry, read_frame, send_request, set_freecam,
    write_frame, FreecamHandle, FreecamStreamer, LiveLinkClient, LiveLinkError, LiveWorldTelemetry,
    SimMode, DEFAULT_LIVE_PORT, MAX_FRAME_BYTES,
};
pub use live_sync::{flush_deltas_over_client, DeltaSyncReport};
pub use mp_lobby::{
    DirectorLobbyHost, DriverPingMarker, LobbyConfig, LobbyDeltaEntry, LobbyError, LobbyMember,
    LobbyRole, LobbySnapshot,
};
pub use mp_lobby_client::DriverLobbyClient;
pub use supervisor::{EodSupervisor, LiveSessionStatus};
pub use world_query::{
    game_view, ground_heights, pick_world, preview_asset, show_marks, track_objects, CameraLens, GameLink, GameView,
    GroundSamples, WorldHit,
};
