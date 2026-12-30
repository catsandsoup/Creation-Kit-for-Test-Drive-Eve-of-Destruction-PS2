//! Fits the ground to a road and lines objects up along a spline (`WF2-SPLINE-01`).

use crate::commands::TrackEditMode;
use crate::live_delta::LiveDeltaOp;
use crate::stand::stand;
use crate::state::{CommandOutcome, StudioError, StudioState};
use crate::terrain_delta::CellRect;
use eod_formats::{
    compose_affine_mat4, lengths, right_of, smooth_curve, EntityKind, EntityLayer, GenericSpline, RoadConformationMode, SceneEntity,
    TerrainDeltaFile,
};
use std::collections::BTreeMap;

/// The ground meets the road's edge a little outside of it, and runs back into the hillside over this far.
const SHOULDER_M: f32 = 0.75;
const SLOPE_M: f32 = 6.0;
/// Room for a car, from the road up.
const TUNNEL_M: std::ops::Range<f32> = -0.6..4.5;
const MAX_ALONG: usize = 10_000;

/// A corner of the ground near a road: which one, how high the road is there, and how much it counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadCorner {
    pub corner: u32,
    pub road_y: f32,
    pub weight: f32,
}

/// Every ground corner that a road can change.
pub fn road_corners(t: &TerrainDeltaFile, road: &GenericSpline) -> Vec<RoadCorner> {
    let (flat, reach) = (0.5 * road.width_m + SHOULDER_M, 0.5 * road.width_m + SHOULDER_M + SLOPE_M);
    let mut near: BTreeMap<u32, (f32, f32)> = BTreeMap::new();
    let at = |c: u32| c as f32 * t.cell_m() - t.extent_m;
    for p in smooth_curve(&road.points, road.closed, 0.5 * t.cell_m()) {
        let Some(r) = CellRect::around(t, p[0], p[2], reach) else { continue };
        for z in r.z0..=r.z1 {
            for x in r.x0..=r.x1 {
                let d = (at(x) - p[0]).hypot(at(z) - p[2]);
                let best = near.entry(z * (t.grid_n + 1) + x).or_insert((f32::MAX, 0.0));
                if d < best.0 {
                    *best = (d, p[1]);
                }
            }
        }
    }
    near.into_iter()
        .filter(|(_, (d, _))| *d < reach)
        .map(|(corner, (d, road_y))| {
            let s = ((reach - d) / (reach - flat)).clamp(0.0, 1.0);
            RoadCorner { corner, road_y, weight: s * s * (3.0 - 2.0 * s) }
        })
        .collect()
}

/// Where objects stand along a spline: place and heading in degrees.
pub fn spline_spots(spline: &GenericSpline, spacing_m: f32, lateral_offset_m: f32) -> Vec<([f32; 3], f32)> {
    let line = smooth_curve(&spline.points, spline.closed, 0.5);
    let (along, right) = (lengths(&line), right_of(&line, spline.closed));
    let total = along.last().copied().unwrap_or(0.0);
    let count = ((total / spacing_m) as usize + 1).min(MAX_ALONG);
    // On a loop the last object would stand on the first one.
    let count = if spline.closed && total - (count - 1) as f32 * spacing_m < 0.5 * spacing_m { count.max(2) - 1 } else { count };
    let mut i = 0;
    (0..count)
        .map(|k| {
            let s = k as f32 * spacing_m;
            while i + 2 < line.len() && along[i + 1] < s {
                i += 1;
            }
            let j = (i + 1).min(line.len() - 1);
            let t = ((s - along[i]) / (along[j] - along[i]).max(1e-6)).clamp(0.0, 1.0);
            let r = right[if t < 0.5 { i } else { j }];
            let mut pos = [0, 1, 2].map(|c| line[i][c] + (line[j][c] - line[i][c]) * t);
            pos[0] += r[0] * lateral_offset_m;
            pos[2] += r[1] * lateral_offset_m;
            // Ahead is a quarter turn left of right.
            (pos, (-r[1]).atan2(r[0]).to_degrees())
        })
        .collect()
}

impl StudioState {
    fn spline(&self, id: u64) -> Result<GenericSpline, StudioError> {
        let found = self.splines.splines.iter().find(|s| s.id == id).filter(|s| s.points.len() > 1);
        found.cloned().ok_or(StudioError::EntityNotFound(id))
    }

    /// `ground` is how high the ground is now at each of `road_corners`; without it only earlier
    /// edits are known.
    pub(crate) fn exec_fit_ground_to_spline(&mut self, spline_id: u64, ground: Vec<Option<f32>>) -> Result<CommandOutcome, StudioError> {
        let road = self.spline(spline_id)?;
        let corners = road_corners(self.terrain().ok_or(StudioError::NoProjectOpen)?, &road);
        if !ground.is_empty() && ground.len() != corners.len() {
            return Err(StudioError::InvalidViewportParam("the ground heights do not match the road".into()));
        }
        if road.conformation == RoadConformationMode::Bridge {
            return Ok(self.outcome("A bridge leaves the ground as it is".to_string()));
        }
        self.edit_terrain(None, |t| {
            for (i, c) in corners.iter().enumerate() {
                let at = c.corner as usize;
                let now = ground.get(i).copied().flatten().unwrap_or(t.height_delta[at]);
                let change = c.road_y - now;
                match road.conformation {
                    RoadConformationMode::Tunnel => {
                        let (x, z) = (c.corner % (t.grid_n + 1), c.corner / (t.grid_n + 1));
                        if c.weight >= 1.0 && TUNNEL_M.contains(&-change) && x < t.grid_n && z < t.grid_n {
                            t.set_hole(x, z, true);
                        }
                    }
                    RoadConformationMode::Embankment => t.height_delta[at] += change.max(0.0) * c.weight,
                    _ => t.height_delta[at] += change * c.weight,
                }
            }
        })?;
        Ok(self.outcome("Fitted the ground to the road".to_string()))
    }

    /// `ground` is how high the ground is at each of `spline_spots`; without it objects keep the
    /// height of the line.
    pub(crate) fn exec_place_objects_along_spline(
        &mut self,
        spline_id: u64,
        asset_key: String,
        spacing_m: f32,
        lateral_offset_m: f32,
        layer: EntityLayer,
        ground: Vec<Option<f32>>,
    ) -> Result<CommandOutcome, StudioError> {
        if !spacing_m.is_finite() || spacing_m <= 0.1 || !lateral_offset_m.is_finite() {
            return Err(StudioError::InvalidViewportParam("invalid spline placer spacing".into()));
        }
        let spots = spline_spots(&self.spline(spline_id)?, spacing_m, lateral_offset_m);
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let label = asset_key.rsplit('/').next().unwrap_or("Object").trim_end_matches(".mod").to_string();
        let mut placed = Vec::with_capacity(spots.len());
        for (i, (mut pos, yaw_deg)) in spots.into_iter().enumerate() {
            pos[1] = ground.get(i).copied().flatten().unwrap_or(pos[1]);
            let id = scene.next_entity_id;
            scene.next_entity_id += 1;
            placed.push(SceneEntity {
                id,
                name: format!("{label} {}", i + 1),
                kind: EntityKind::AssetProp,
                layer,
                asset_key: Some(asset_key.clone()),
                transform: stand(compose_affine_mat4(pos, [0.0, yaw_deg, 0.0], [1.0; 3], [0.0; 3]), Some(&asset_key)),
                visible: true,
                frozen: false,
                retail_object: None,
            });
        }
        scene.entities.extend(placed.iter().cloned());
        if layer == EntityLayer::Permanent {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        let count = placed.len();
        self.record_delta(LiveDeltaOp::EntityBatchSpawn { entities: placed });
        Ok(self.outcome(format!("Placed {count} objects along the spline")))
    }
}
