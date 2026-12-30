//! Scene View tool, gizmo, snapping, Drop-to-Ground (`G`/`Alt+G`), Forge snapping,
//! and 3D Ruler command handlers (`WF2-VIEW-01`).

use crate::commands::TrackEditMode;
use crate::live_delta::LiveDeltaOp;
use crate::state::{CommandOutcome, StudioError, StudioState};
use crate::viewport_state::{
    GizmoSpace, SelectionDisplayMode, ViewportProjection, ViewportTool,
};
use eod_formats::{is_valid_affine_mat4, EntityLayer, Mat4};

fn finite_vec3(v: [f32; 3]) -> bool {
    v.iter().all(|c| c.is_finite())
}

fn positive_finite_vec3(v: [f32; 3]) -> bool {
    v.iter().all(|c| c.is_finite() && *c > 0.0)
}

impl StudioState {
    pub(crate) fn exec_set_viewport_tool(
        &mut self,
        tool: ViewportTool,
    ) -> Result<CommandOutcome, StudioError> {
        self.viewport.tool = tool;
        Ok(self.outcome(format!("Active Scene View tool: {tool:?}")))
    }

    pub(crate) fn exec_set_gizmo_space(
        &mut self,
        space: GizmoSpace,
    ) -> Result<CommandOutcome, StudioError> {
        self.viewport.gizmo_space = space;
        Ok(self.outcome(format!("Gizmo space: {space:?}")))
    }

    pub(crate) fn exec_toggle_gizmo_space(&mut self) -> Result<CommandOutcome, StudioError> {
        self.viewport.gizmo_space = match self.viewport.gizmo_space {
            GizmoSpace::World => GizmoSpace::Local,
            GizmoSpace::Local => GizmoSpace::World,
        };
        Ok(self.outcome(format!("Gizmo space: {:?}", self.viewport.gizmo_space)))
    }

    pub(crate) fn exec_set_snapping(
        &mut self,
        enabled: Option<bool>,
        move_step: Option<[f32; 3]>,
        rotate_deg: Option<f32>,
        scale_step: Option<[f32; 3]>,
        forge_snap: Option<bool>,
    ) -> Result<CommandOutcome, StudioError> {
        if let Some(m) = move_step {
            if !positive_finite_vec3(m) {
                return Err(StudioError::InvalidViewportParam(
                    "move snap step must be finite and > 0".to_string(),
                ));
            }
            self.viewport.snapping.move_step = m;
        }
        if let Some(r) = rotate_deg {
            if !r.is_finite() || r <= 0.0 || r > 360.0 {
                return Err(StudioError::InvalidViewportParam(
                    "rotate snap angle must be finite in (0, 360]".to_string(),
                ));
            }
            self.viewport.snapping.rotate_deg = r;
        }
        if let Some(s) = scale_step {
            if !positive_finite_vec3(s) {
                return Err(StudioError::InvalidViewportParam(
                    "scale snap step must be finite and > 0".to_string(),
                ));
            }
            self.viewport.snapping.scale_step = s;
        }
        if let Some(e) = enabled {
            self.viewport.snapping.enabled = e;
        }
        if let Some(f) = forge_snap {
            self.viewport.snapping.forge_snap = f;
        }
        Ok(self.outcome(format!(
            "Snapping: {} (move {:.2}m, rot {:.1}°, forge {})",
            if self.viewport.snapping.enabled { "ON" } else { "OFF" },
            self.viewport.snapping.move_step[0],
            self.viewport.snapping.rotate_deg,
            if self.viewport.snapping.forge_snap { "ON" } else { "OFF" },
        )))
    }

    pub(crate) fn exec_toggle_snapping(&mut self) -> Result<CommandOutcome, StudioError> {
        self.viewport.snapping.enabled = !self.viewport.snapping.enabled;
        Ok(self.outcome(format!(
            "Snapping {}",
            if self.viewport.snapping.enabled { "enabled" } else { "disabled" }
        )))
    }

    pub(crate) fn exec_drop_entity_to_ground(
        &mut self,
        entity_id: u64,
        ground_y: f32,
        align_normal: Option<[f32; 3]>,
    ) -> Result<CommandOutcome, StudioError> {
        if !ground_y.is_finite() {
            return Err(StudioError::InvalidViewportParam(
                "ground_y must be finite".to_string(),
            ));
        }
        let normal = match align_normal {
            Some(n) => {
                if !finite_vec3(n) {
                    return Err(StudioError::InvalidViewportParam(
                        "align_normal must be finite".to_string(),
                    ));
                }
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if len < 1e-4 {
                    return Err(StudioError::InvalidViewportParam(
                        "align_normal cannot be zero length".to_string(),
                    ));
                }
                Some([n[0] / len, n[1] / len, n[2] / len])
            }
            None => None,
        };

        let (orig_transform, is_perm, asset_key) = {
            let scene = self.scene.as_ref().ok_or(StudioError::NoProjectOpen)?;
            let ent = scene
                .entities
                .iter()
                .find(|e| e.id == entity_id)
                .ok_or(StudioError::EntityNotFound(entity_id))?;
            if ent.frozen {
                return Err(StudioError::EntityFrozen(entity_id));
            }
            (ent.transform, ent.layer == EntityLayer::Permanent, ent.asset_key.clone())
        };

        let mut next = orig_transform;
        next[13] = ground_y;
        if let Some(up) = normal {
            next = align_mat4_up(&next, up);
        }
        next = crate::stand::stand(next, asset_key.as_deref());
        if !is_valid_affine_mat4(&next) {
            return Err(StudioError::InvalidTransform);
        }

        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let ent = scene
            .entities
            .iter_mut()
            .find(|e| e.id == entity_id)
            .ok_or(StudioError::EntityNotFound(entity_id))?;
        ent.transform = next;
        if is_perm {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntityTransform {
            entity_id,
            transform: next,
            grabbing: false,
        });
        let mode_str = if normal.is_some() {
            "Dropped & aligned to surface"
        } else {
            "Dropped to ground"
        };
        Ok(self.outcome(format!("{mode_str} (entity #{entity_id} -> y={ground_y:.2}m)")))
    }

    pub(crate) fn exec_snap_entity_to_forge_socket(
        &mut self,
        entity_id: u64,
        target_entity_id: u64,
        offset_local: [f32; 3],
    ) -> Result<CommandOutcome, StudioError> {
        if entity_id == target_entity_id {
            return Err(StudioError::InvalidViewportParam(
                "cannot Forge-snap an entity to itself".to_string(),
            ));
        }
        if !finite_vec3(offset_local) {
            return Err(StudioError::InvalidViewportParam(
                "offset_local must be finite".to_string(),
            ));
        }

        let (target_m, is_perm) = {
            let scene = self.scene.as_ref().ok_or(StudioError::NoProjectOpen)?;
            let ent = scene
                .entities
                .iter()
                .find(|e| e.id == entity_id)
                .ok_or(StudioError::EntityNotFound(entity_id))?;
            if ent.frozen {
                return Err(StudioError::EntityFrozen(entity_id));
            }
            let target = scene
                .entities
                .iter()
                .find(|e| e.id == target_entity_id)
                .ok_or(StudioError::EntityNotFound(target_entity_id))?;
            (target.transform, ent.layer == EntityLayer::Permanent)
        };

        // Transform target's local socket offset into world space while preserving entity's linear basis.
        let wx = target_m[0] * offset_local[0]
            + target_m[4] * offset_local[1]
            + target_m[8] * offset_local[2]
            + target_m[12];
        let wy = target_m[1] * offset_local[0]
            + target_m[5] * offset_local[1]
            + target_m[9] * offset_local[2]
            + target_m[13];
        let wz = target_m[2] * offset_local[0]
            + target_m[6] * offset_local[1]
            + target_m[10] * offset_local[2]
            + target_m[14];

        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let ent = scene
            .entities
            .iter_mut()
            .find(|e| e.id == entity_id)
            .ok_or(StudioError::EntityNotFound(entity_id))?;
        ent.transform[12] = wx;
        ent.transform[13] = wy;
        ent.transform[14] = wz;
        let updated = ent.transform;
        if is_perm {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntityTransform {
            entity_id,
            transform: updated,
            grabbing: false,
        });
        Ok(self.outcome(format!(
            "Forge-snapped entity #{entity_id} to #{target_entity_id}"
        )))
    }

    pub(crate) fn exec_add_ruler_point(
        &mut self,
        point: [f32; 3],
    ) -> Result<CommandOutcome, StudioError> {
        if !finite_vec3(point) {
            return Err(StudioError::InvalidViewportParam(
                "ruler point must be finite".to_string(),
            ));
        }
        // Per WF2 scene_view.md: ruler operations are session-only and non-undoable.
        self.viewport.ruler.points.push(point);
        let n = self.viewport.ruler.points.len();
        Ok(self.outcome(format!("Added ruler point #{n}")))
    }

    pub(crate) fn exec_move_ruler_point(
        &mut self,
        index: usize,
        point: [f32; 3],
    ) -> Result<CommandOutcome, StudioError> {
        if !finite_vec3(point) {
            return Err(StudioError::InvalidViewportParam(
                "ruler point must be finite".to_string(),
            ));
        }
        let slot = self
            .viewport
            .ruler
            .points
            .get_mut(index)
            .ok_or(StudioError::InvalidViewportParam(format!(
                "ruler point index {index} out of bounds"
            )))?;
        *slot = point;
        Ok(self.outcome(format!("Moved ruler point #{}", index + 1)))
    }

    pub(crate) fn exec_clear_ruler(&mut self) -> Result<CommandOutcome, StudioError> {
        self.viewport.ruler.points.clear();
        Ok(self.outcome("Cleared 3D ruler measurements".to_string()))
    }

    pub(crate) fn exec_set_viewport_display(
        &mut self,
        selection_display: Option<SelectionDisplayMode>,
        projection: Option<ViewportProjection>,
    ) -> Result<CommandOutcome, StudioError> {
        if let Some(sd) = selection_display {
            self.viewport.selection_display = sd;
        }
        if let Some(p) = projection {
            self.viewport.projection = p;
        }
        Ok(self.outcome(format!(
            "Viewport display: {:?} / {:?}",
            self.viewport.selection_display, self.viewport.projection
        )))
    }
}

/// Aligns the Y-up basis of an affine `Mat4` to `up` while preserving column scales and translation.
/// Turns a transform so its up direction follows `up`, keeping position and size.
pub fn align_mat4_up(m: &Mat4, up: [f32; 3]) -> Mat4 {
    let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-4);
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let norm = |v: [f32; 3]| {
        let l = len(v);
        [v[0] / l, v[1] / l, v[2] / l]
    };

    let sx = len([m[0], m[1], m[2]]);
    let sy = len([m[4], m[5], m[6]]);
    let sz = len([m[8], m[9], m[10]]);

    let mut fwd = [m[8] / sz, m[9] / sz, m[10] / sz];
    let right_raw = cross(up, fwd);
    let right = if len(right_raw) < 1e-3 {
        let alt = if up[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
        norm(cross(up, alt))
    } else {
        norm(right_raw)
    };
    fwd = norm(cross(right, up));

    [
        right[0] * sx, right[1] * sx, right[2] * sx, 0.0,
        up[0] * sy,    up[1] * sy,    up[2] * sy,    0.0,
        fwd[0] * sz,   fwd[1] * sz,   fwd[2] * sz,   0.0,
        m[12],         m[13],         m[14],         1.0,
    ]
}
