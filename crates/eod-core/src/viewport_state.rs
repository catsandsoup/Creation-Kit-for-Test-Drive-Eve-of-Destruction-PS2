//! Scene View tool, gizmo space, snapping, display, and 3D ruler state (`WF2-VIEW-01`).

use serde::{Deserialize, Serialize};

/// Active Scene View tool (`Q`/`W`/`E`/`R`, Skew, Ruler).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViewportTool {
    Select,
    Move,
    Rotate,
    Scale,
    Skew,
    Ruler,
}

impl Default for ViewportTool {
    fn default() -> Self {
        Self::Select
    }
}

/// Transform gizmo coordinate frame (`X` toggles World/Local).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GizmoSpace {
    World,
    Local,
}

impl Default for GizmoSpace {
    fn default() -> Self {
        Self::World
    }
}

/// WF2 Selection display mode (`Full` shows helpers/gizmos; `None` shows clean in-game view).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SelectionDisplayMode {
    Full,
    None,
}

impl Default for SelectionDisplayMode {
    fn default() -> Self {
        Self::Full
    }
}

/// WF2 Scene View projection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViewportProjection {
    Perspective,
    Orthographic,
}

impl Default for ViewportProjection {
    fn default() -> Self {
        Self::Perspective
    }
}

/// WF2 Snapping settings (`K` toggles enabled; defaults 1.0m / 15° / 1.0 + Forge piece snap).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnappingSettings {
    pub enabled: bool,
    pub move_step: [f32; 3],
    pub rotate_deg: f32,
    pub scale_step: [f32; 3],
    pub forge_snap: bool,
    pub forge_snap_radius_m: f32,
}

impl Default for SnappingSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            move_step: [1.0, 1.0, 1.0],
            rotate_deg: 15.0,
            scale_step: [1.0, 1.0, 1.0],
            forge_snap: true,
            forge_snap_radius_m: 1.5,
        }
    }
}

/// Single measured segment between consecutive 3D Ruler points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RulerSegment {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub midpoint: [f32; 3],
    pub length_m: f32,
}

/// Session-scoped 3D Ruler state (non-undoable and unsaved per WF2 `scene_view.md`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RulerState {
    pub points: Vec<[f32; 3]>,
}

impl RulerState {
    /// Returns per-segment measurements in meters with midpoints for overlay labels.
    pub fn segments(&self) -> Vec<RulerSegment> {
        self.points
            .windows(2)
            .map(|pair| {
                let a = pair[0];
                let b = pair[1];
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let dz = b[2] - a[2];
                let length_m = (dx * dx + dy * dy + dz * dz).sqrt();
                RulerSegment {
                    start: a,
                    end: b,
                    midpoint: [
                        (a[0] + b[0]) * 0.5,
                        (a[1] + b[1]) * 0.5,
                        (a[2] + b[2]) * 0.5,
                    ],
                    length_m,
                }
            })
            .collect()
    }
}

/// Complete Scene View tool & helper state mirrored into `ActiveSceneSnapshot`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewportToolState {
    pub tool: ViewportTool,
    pub gizmo_space: GizmoSpace,
    pub snapping: SnappingSettings,
    pub selection_display: SelectionDisplayMode,
    pub projection: ViewportProjection,
    pub ruler: RulerState,
}
