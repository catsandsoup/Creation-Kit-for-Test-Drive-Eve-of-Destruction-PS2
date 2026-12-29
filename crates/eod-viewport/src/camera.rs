//! Read-only freecam pose, MacBook trackpad orbit/pan/dolly math, and 3D->NDC projection
//! matching `eod-recomp/src/live_link.cpp` camera basis conventions.

use serde::{Deserialize, Serialize};

pub const MIN_PITCH_RAD: f32 = -1.45;
pub const MAX_PITCH_RAD: f32 = 1.45;

/// Editor freecam pose synchronized with `eod-recomp` Live Link at 60 Hz.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FreecamPose {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    #[serde(default = "default_fov_deg")]
    pub fov_deg: f32,
    #[serde(default = "default_move_speed")]
    pub move_speed: f32,
}

fn default_fov_deg() -> f32 {
    60.0
}

fn default_move_speed() -> f32 {
    24.0
}

impl Default for FreecamPose {
    fn default() -> Self {
        Self {
            pos: [0.0, 12.0, -24.0],
            yaw: 0.0,
            pitch: -0.25,
            fov_deg: default_fov_deg(),
            move_speed: default_move_speed(),
        }
    }
}

impl FreecamPose {
    pub fn is_valid(&self) -> bool {
        self.pos.iter().all(|v| v.is_finite())
            && self.yaw.is_finite()
            && self.pitch.is_finite()
            && self.fov_deg.is_finite()
            && self.fov_deg > 5.0
            && self.fov_deg < 170.0
    }

    /// Basis vectors `(right, up, forward)` matching `eod-recomp/src/live_link.cpp:910-916`.
    pub fn basis(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.clamp(MIN_PITCH_RAD, MAX_PITCH_RAD).sin_cos();
        let right = [cy, 0.0, -sy];
        let up = [-sy * sp, cp, -cy * sp];
        let forward = [sy * cp, sp, cy * cp];
        (right, up, forward)
    }

    /// Applies `RMB + WASD / Q / E` fly movement (`dt` in seconds).
    pub fn apply_fly_input(&mut self, forward_in: f32, right_in: f32, up_in: f32, dt: f32, boost: bool) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let (right, _up, forward) = self.basis();
        let speed = self.move_speed * if boost { 3.0 } else { 1.0 } * dt;
        self.pos[0] += (forward[0] * forward_in + right[0] * right_in) * speed;
        self.pos[1] += (forward[1] * forward_in + up_in) * speed;
        self.pos[2] += (forward[2] * forward_in + right[2] * right_in) * speed;
    }

    /// Applies `RMB` mouse-look delta in radians.
    pub fn apply_look_delta(&mut self, dyaw: f32, dpitch: f32) {
        if dyaw.is_finite() {
            self.yaw += dyaw;
        }
        if dpitch.is_finite() {
            self.pitch = (self.pitch + dpitch).clamp(MIN_PITCH_RAD, MAX_PITCH_RAD);
        }
    }

    /// Applies MacBook `Option + Two-Finger Drag` orbit around `pivot`.
    pub fn apply_orbit_delta(&mut self, pivot: [f32; 3], dyaw: f32, dpitch: f32) {
        if !pivot.iter().all(|v| v.is_finite()) {
            return;
        }
        // The pivot keeps its place in the picture, wherever that is, so nothing jumps.
        let arm = [0, 1, 2].map(|k| self.pos[k] - pivot[k]);
        let along = |b: [f32; 3]| arm[0] * b[0] + arm[1] * b[1] + arm[2] * b[2];
        let (r, u, f) = self.basis();
        let (x, y, z) = (along(r), along(u), along(f));
        self.apply_look_delta(dyaw, dpitch);
        let (r, u, f) = self.basis();
        self.pos = [0, 1, 2].map(|k| pivot[k] + r[k] * x + u[k] * y + f[k] * z);
    }

    /// Applies MacBook `Shift + Two-Finger Drag` camera-plane pan.
    pub fn apply_pan_delta(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let (right, up, _) = self.basis();
        self.pos[0] += right[0] * dx + up[0] * dy;
        self.pos[1] += right[1] * dx + up[1] * dy;
        self.pos[2] += right[2] * dx + up[2] * dy;
    }

    /// Applies MacBook `Pinch` or scroll-wheel dolly along the camera forward axis.
    pub fn apply_dolly(&mut self, delta: f32) {
        if !delta.is_finite() {
            return;
        }
        let (_, _, fwd) = self.basis();
        self.pos[0] += fwd[0] * delta;
        self.pos[1] += fwd[1] * delta;
        self.pos[2] += fwd[2] * delta;
    }

    /// Projects a world-space point into Metal NDC (`x in [-1, 1], y in [-1, 1]`, `z > 0` in front).
    /// Returns `None` if behind the near plane or inputs are invalid.
    pub fn project_world_to_ndc(&self, world: [f32; 3], aspect: f32) -> Option<[f32; 3]> {
        if !self.is_valid() || !aspect.is_finite() || aspect <= 0.01 {
            return None;
        }
        if !world.iter().all(|v| v.is_finite()) {
            return None;
        }
        let (right, up, fwd) = self.basis();
        let rel = [
            world[0] - self.pos[0],
            world[1] - self.pos[1],
            world[2] - self.pos[2],
        ];
        let cx = rel[0] * right[0] + rel[1] * right[1] + rel[2] * right[2];
        let cy = rel[0] * up[0] + rel[1] * up[1] + rel[2] * up[2];
        let cz = rel[0] * fwd[0] + rel[1] * fwd[1] + rel[2] * fwd[2];

        const NEAR: f32 = 0.2;
        if cz <= NEAR {
            return None;
        }
        let tan_half_fov = (self.fov_deg.to_radians() * 0.5).tan();
        let ndc_y = cy / (cz * tan_half_fov);
        let ndc_x = cx / (cz * tan_half_fov * aspect);
        Some([ndc_x, ndc_y, cz])
    }

    /// Raycasts a screen NDC cursor (`ndc_x, ndc_y in [-1, 1]`) onto `y = ground_y`.
    /// Per WF2 `scene_view.md`, if the ray points at the sky or exceeds 180 m, places the
    /// object 20 m in front of the camera along the cursor ray.
    pub fn raycast_cursor_placement(
        &self,
        ndc_x: f32,
        ndc_y: f32,
        aspect: f32,
        ground_y: f32,
    ) -> Option<[f32; 3]> {
        if !self.is_valid()
            || !ndc_x.is_finite()
            || !ndc_y.is_finite()
            || !aspect.is_finite()
            || aspect <= 0.01
            || !ground_y.is_finite()
        {
            return None;
        }
        let tan_half = (self.fov_deg.to_radians() * 0.5).tan();
        let (r, u, f) = self.basis();
        let raw = [
            f[0] + r[0] * (ndc_x * tan_half * aspect) + u[0] * (ndc_y * tan_half),
            f[1] + r[1] * (ndc_x * tan_half * aspect) + u[1] * (ndc_y * tan_half),
            f[2] + r[2] * (ndc_x * tan_half * aspect) + u[2] * (ndc_y * tan_half),
        ];
        let len = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2]).sqrt();
        if len < 1e-5 {
            return None;
        }
        let dir = [raw[0] / len, raw[1] / len, raw[2] / len];
        if dir[1].abs() > 1e-4 {
            let t = (ground_y - self.pos[1]) / dir[1];
            if t > 0.5 && t <= 180.0 {
                return Some([
                    self.pos[0] + dir[0] * t,
                    ground_y,
                    self.pos[2] + dir[2] * t,
                ]);
            }
        }
        // Sky or distant horizon fallback: 20 m along the cursor ray (WF2 rule).
        Some([
            self.pos[0] + dir[0] * 20.0,
            self.pos[1] + dir[1] * 20.0,
            self.pos[2] + dir[2] * 20.0,
        ])
    }
}
