//! Read-only 3D camera, snapping, and Metal/wgpu overlay geometry generator (`WF2-VIEW-01`).
//!
//! Never mutates document state — consumes immutable `ActiveSceneSnapshot` views only.

pub mod camera;
pub mod overlay;
pub mod snap;

pub use camera::{FreecamPose, MAX_PITCH_RAD, MIN_PITCH_RAD};
pub use overlay::{build_overlay_frame, OverlayFrame, OverlayLabel, OverlayLine};
pub use snap::{find_nearest_forge_target, snap_rotation_deg, snap_scale, snap_translation};
