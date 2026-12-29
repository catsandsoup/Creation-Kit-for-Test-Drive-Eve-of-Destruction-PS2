//! Deterministic instanced Foliage Paint scatterer respecting slope limits and
//! road-avoidance masks (`WF2-FOLIAGE-01`).

use eod_formats::{FoliageInstance, TerrainDeltaFile};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FoliageCookError {
    #[error("invalid foliage brush parameter: {0}")]
    InvalidParam(String),
}

/// Deterministically scatters instanced foliage within `radius_m`, filtering out steep slopes
/// (`> max_slope_deg`) and cells inside `road_avoid_corridors` (`(world_xz, half_width_m)`).
#[allow(clippy::too_many_arguments)]
pub fn scatter_foliage_stroke(
    asset_key: &str,
    center_x: f32,
    center_z: f32,
    radius_m: f32,
    density: f32,
    seed: u64,
    max_slope_deg: f32,
    min_scale: f32,
    max_scale: f32,
    terrain: Option<&TerrainDeltaFile>,
    road_corridors: &[([f32; 2], f32)],
) -> Result<Vec<FoliageInstance>, FoliageCookError> {
    if asset_key.trim().is_empty() {
        return Err(FoliageCookError::InvalidParam("asset_key cannot be empty".into()));
    }
    if !center_x.is_finite() || !center_z.is_finite() {
        return Err(FoliageCookError::InvalidParam("center must be finite".into()));
    }
    if !radius_m.is_finite() || radius_m <= 0.0 || radius_m > 500.0 {
        return Err(FoliageCookError::InvalidParam("radius must be in (0, 500]".into()));
    }
    if !density.is_finite() || density <= 0.0 || density > 50.0 {
        return Err(FoliageCookError::InvalidParam("density must be in (0, 50]".into()));
    }
    if !max_slope_deg.is_finite() || !(0.0..=90.0).contains(&max_slope_deg) {
        return Err(FoliageCookError::InvalidParam("max_slope_deg must be in [0, 90]".into()));
    }
    if !min_scale.is_finite() || !max_scale.is_finite() || min_scale <= 0.0 || max_scale < min_scale {
        return Err(FoliageCookError::InvalidParam("invalid scale range".into()));
    }

    let area = std::f32::consts::PI * radius_m * radius_m;
    let target_count = ((area * density * 0.02).round() as usize).clamp(1, 2000);
    let mut rng = seed.max(1);
    let mut out = Vec::with_capacity(target_count);

    for _ in 0..target_count {
        let u1 = next_f32(&mut rng);
        let u2 = next_f32(&mut rng);
        let u3 = next_f32(&mut rng);
        let u4 = next_f32(&mut rng);

        let r = radius_m * u1.sqrt();
        let theta = u2 * std::f32::consts::TAU;
        let x = center_x + r * theta.cos();
        let z = center_z + r * theta.sin();

        // Road-avoidance mask check.
        if road_corridors.iter().any(|&([rx, rz], hw)| {
            let dx = x - rx;
            let dz = z - rz;
            (dx * dx + dz * dz).sqrt() < hw
        }) {
            continue;
        }

        // Height & slope check against TerrainDeltaFile when available.
        let (y, slope_deg) = terrain
            .map(|t| sample_height_and_slope(t, x, z))
            .unwrap_or((0.0, 0.0));
        if slope_deg > max_slope_deg {
            continue;
        }

        out.push(FoliageInstance {
            asset_key: asset_key.to_string(),
            pos: [x, y, z],
            yaw_deg: u3 * 360.0,
            scale: min_scale + (max_scale - min_scale) * u4,
        });
    }

    Ok(out)
}

fn next_f32(state: &mut u64) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    ((x >> 40) as f32) / ((1u64 << 24) as f32)
}

fn sample_height_and_slope(t: &TerrainDeltaFile, wx: f32, wz: f32) -> (f32, f32) {
    let n = t.grid_n as i32;
    let stride = n + 1;
    let step = (2.0 * t.extent_m) / (n as f32);
    let vx = (((wx + t.extent_m) / step).round() as i32).clamp(0, n);
    let vz = (((wz + t.extent_m) / step).round() as i32).clamp(0, n);
    let h = t.height_delta[(vz * stride + vx) as usize];
    let hx0 = t.height_delta[(vz * stride + (vx - 1).max(0)) as usize];
    let hx1 = t.height_delta[(vz * stride + (vx + 1).min(n)) as usize];
    let hz0 = t.height_delta[((vz - 1).max(0) * stride + vx) as usize];
    let hz1 = t.height_delta[((vz + 1).min(n) * stride + vx) as usize];
    let gx = (hx1 - hx0) / (2.0 * step);
    let gz = (hz1 - hz0) / (2.0 * step);
    let slope_deg = (gx * gx + gz * gz).sqrt().atan().to_degrees();
    (h, slope_deg)
}
