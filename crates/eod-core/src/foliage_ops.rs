//! Foliage Paint (`WF2-FOLIAGE-01`): plants and rocks scattered with a brush, outside the hierarchy.

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{FoliageInstance, FoliagePainterFile};
use std::sync::Arc;

/// Plants for each square metre at density 1.
const PER_M2: f32 = 0.02;
const MOST_IN_ONE_STEP: usize = 2000;

/// A plant that a brush wants to put down, before anyone has looked at the ground there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoliageSpot {
    pub x: f32,
    pub z: f32,
    yaw_deg: f32,
    size: f32,
}

/// The same numbers always give the same spots, so the ground can be asked about them first.
pub fn foliage_spots(x: f32, z: f32, radius_m: f32, density: f32, seed: u64) -> Vec<FoliageSpot> {
    let area = std::f32::consts::PI * radius_m * radius_m;
    let count = ((area * density * PER_M2).round() as usize).clamp(1, MOST_IN_ONE_STEP);
    let mut rng = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).max(1);
    (0..count)
        .map(|_| {
            let (r, turn) = (radius_m * next_u(&mut rng).sqrt(), next_u(&mut rng) * std::f32::consts::TAU);
            FoliageSpot { x: x + r * turn.cos(), z: z + r * turn.sin(), yaw_deg: next_u(&mut rng) * 360.0, size: next_u(&mut rng) }
        })
        .collect()
}

fn next_u(state: &mut u64) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    ((x >> 40) as f32) / ((1u64 << 24) as f32)
}

impl StudioState {
    fn edit_foliage<T>(&mut self, edit: impl FnOnce(&mut FoliagePainterFile) -> T) -> Result<T, StudioError> {
        self.push_undo_snapshot()?;
        let was = self.loose_parts();
        let done = edit(Arc::make_mut(&mut self.foliage));
        self.record_group_change(&was);
        self.mark_mode_dirty(TrackEditMode::FoliagePaint);
        Ok(done)
    }

    /// `ground` has height and steepness (degrees) at each of `foliage_spots`; spots without ground
    /// stay empty. Without it everything is level. Plants keep apart, so a resting brush fills its
    /// circle and then stops. No plants land on the road of the Navigation mode.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exec_paint_foliage_stroke(
        &mut self,
        asset_key: String,
        x: f32,
        z: f32,
        radius_m: f32,
        density: f32,
        seed: u64,
        max_slope_deg: f32,
        min_scale: f32,
        max_scale: f32,
        ground: Vec<Option<[f32; 2]>>,
        spacing: Option<f32>,
    ) -> Result<CommandOutcome, StudioError> {
        let real = [x, z, radius_m, density, max_slope_deg, min_scale, max_scale].iter().all(|v| v.is_finite());
        if asset_key.trim().is_empty()
            || !real
            || !(0.0..=500.0).contains(&radius_m)
            || radius_m == 0.0
            || !(0.0..=50.0).contains(&density)
            || density == 0.0
            || !(0.0..=90.0).contains(&max_slope_deg)
            || min_scale <= 0.0
            || max_scale < min_scale
        {
            return Err(StudioError::InvalidViewportParam("invalid foliage scatter parameter".into()));
        }
        let spots = foliage_spots(x, z, radius_m, density, seed);
        if !ground.is_empty() && ground.len() != spots.len() {
            return Err(StudioError::InvalidViewportParam("the ground heights do not match the brush".into()));
        }
        let apart = 0.6 / (spacing.filter(|d| *d > 0.0).unwrap_or(density) * PER_M2).sqrt();
        let road: Vec<[f32; 4]> =
            self.navigation.main_route.points.iter().map(|p| [p.pos[0], p.pos[1], p.pos[2], p.race_half_width_m]).collect();
        let road = eod_formats::smooth_curve(&road, self.navigation.main_route.closed, 3.0);
        let on_road = |s: &FoliageSpot| road.iter().any(|p| (p[0] - s.x).hypot(p[2] - s.z) < p[3]);
        let near = |i: &&FoliageInstance| (i.pos[0] - x).hypot(i.pos[2] - z) < radius_m + apart;
        let mut taken: Vec<[f32; 2]> = self.foliage.instances.iter().filter(near).map(|i| [i.pos[0], i.pos[2]]).collect();
        let mut new = Vec::new();
        for (i, s) in spots.iter().enumerate() {
            let Some([y, slope]) = ground.get(i).copied().unwrap_or(Some([0.0, 0.0])) else { continue };
            if slope > max_slope_deg || on_road(s) || taken.iter().any(|t| (t[0] - s.x).hypot(t[1] - s.z) < apart) {
                continue;
            }
            taken.push([s.x, s.z]);
            let scale = min_scale + (max_scale - min_scale) * s.size;
            new.push(FoliageInstance { asset_key: asset_key.clone(), pos: [s.x, y, s.z], yaw_deg: s.yaw_deg, scale });
        }
        let added = new.len();
        if added > 0 {
            self.edit_foliage(|f| f.instances.extend(new))?;
        }
        Ok(self.outcome(format!("Planted {added}")))
    }

    pub(crate) fn exec_erase_foliage_stroke(&mut self, x: f32, z: f32, radius_m: f32) -> Result<CommandOutcome, StudioError> {
        if !x.is_finite() || !z.is_finite() || !radius_m.is_finite() || radius_m <= 0.0 {
            return Err(StudioError::InvalidViewportParam("invalid erase brush".into()));
        }
        let inside = |i: &FoliageInstance| (i.pos[0] - x).hypot(i.pos[2] - z) <= radius_m;
        let removed = self.foliage.instances.iter().filter(|i| inside(i)).count();
        if removed > 0 {
            self.edit_foliage(|f| f.instances.retain(|i| !inside(i)))?;
        }
        Ok(self.outcome(format!("Removed {removed}")))
    }

    /// Puts plants at new heights, by their place in the list: the Drop brush, after sculpting.
    pub(crate) fn exec_set_foliage_heights(&mut self, heights: Vec<(usize, f32)>) -> Result<CommandOutcome, StudioError> {
        let count = self.foliage.instances.len();
        if heights.iter().any(|(i, y)| *i >= count || !y.is_finite()) {
            return Err(StudioError::InvalidViewportParam("invalid plant height".into()));
        }
        let moved = heights.len();
        self.edit_foliage(|f| heights.into_iter().for_each(|(i, y)| f.instances[i].pos[1] = y))?;
        Ok(self.outcome(format!("Dropped {moved} to the ground")))
    }

    pub(crate) fn exec_clear_foliage(&mut self) -> Result<CommandOutcome, StudioError> {
        let n = self.edit_foliage(|f| std::mem::take(&mut f.instances).len())?;
        Ok(self.outcome(format!("Removed all {n} plants")))
    }
}
