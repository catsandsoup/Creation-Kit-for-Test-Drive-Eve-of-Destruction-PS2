//! Snapping & Forge piece socket proximity helpers (`WF2-VIEW-01`).

use eod_core::SnappingSettings;

/// Quantizes a 3D translation vector when snapping is enabled.
pub fn snap_translation(pos: [f32; 3], settings: &SnappingSettings) -> [f32; 3] {
    if !settings.enabled {
        return pos;
    }
    [
        quantize(pos[0], settings.move_step[0]),
        quantize(pos[1], settings.move_step[1]),
        quantize(pos[2], settings.move_step[2]),
    ]
}

/// Quantizes an Euler rotation (degrees) when snapping is enabled.
pub fn snap_rotation_deg(rot_deg: [f32; 3], settings: &SnappingSettings) -> [f32; 3] {
    if !settings.enabled {
        return rot_deg;
    }
    let step = settings.rotate_deg;
    [
        quantize(rot_deg[0], step),
        quantize(rot_deg[1], step),
        quantize(rot_deg[2], step),
    ]
}

/// Quantizes a 3D scale vector (clamped >= 0.05) when snapping is enabled.
pub fn snap_scale(scale: [f32; 3], settings: &SnappingSettings) -> [f32; 3] {
    if !settings.enabled {
        return scale;
    }
    [
        quantize(scale[0], settings.scale_step[0]).max(0.05),
        quantize(scale[1], settings.scale_step[1]).max(0.05),
        quantize(scale[2], settings.scale_step[2]).max(0.05),
    ]
}

/// Finds the nearest candidate Forge snap target within `radius_m` (excluding `entity_id`).
pub fn find_nearest_forge_target(
    entity_id: u64,
    pos: [f32; 3],
    candidates: &[(u64, [f32; 3])],
    radius_m: f32,
) -> Option<(u64, [f32; 3], f32)> {
    if !radius_m.is_finite() || radius_m <= 0.0 {
        return None;
    }
    let mut best: Option<(u64, [f32; 3], f32)> = None;
    for &(cand_id, cand_pos) in candidates {
        if cand_id == entity_id {
            continue;
        }
        let dx = cand_pos[0] - pos[0];
        let dy = cand_pos[1] - pos[1];
        let dz = cand_pos[2] - pos[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist <= radius_m && best.is_none_or(|b| dist < b.2) {
            best = Some((cand_id, cand_pos, dist));
        }
    }
    best
}

fn quantize(val: f32, step: f32) -> f32 {
    if !val.is_finite() || !step.is_finite() || step <= 1e-6 {
        return val;
    }
    (val / step).round() * step
}
