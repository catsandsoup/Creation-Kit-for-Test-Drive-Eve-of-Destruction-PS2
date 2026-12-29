//! Hybrid JSON/binary Live Link client, `eod` process supervisor, and shared viewport frame contract.

pub mod frame_stream;
pub mod live_link;
pub mod supervisor;

pub use frame_stream::{
    parse_eodf_header, EodfHeader, FrameStreamError, ViewportSurfaceDescriptor, EODF_HEADER_SIZE,
    EODF_MAGIC, EODF_MAX_HEIGHT, EODF_MAX_WIDTH, EODF_VERSION,
};
pub use live_link::{
    apply_sim_mode, ping, query_world_telemetry, read_frame, send_request, write_frame,
    LiveLinkError, LiveWorldTelemetry, SimMode, DEFAULT_LIVE_PORT, MAX_FRAME_BYTES,
};
pub use supervisor::{EodSupervisor, LiveSessionStatus};
