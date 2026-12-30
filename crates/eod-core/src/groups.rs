//! Plants, ground markings and roads: drawn by the running game but kept out of the Scene Hierarchy
//! (`WF2-FOLIAGE-01`, `WF2-DECALS-01`, `WF2-SPLINE-01`). The game holds them in named groups, and
//! only the groups that changed are sent.

use crate::live_delta::LiveDeltaOp;
use crate::stand::stand;
use crate::state::StudioState;
use crate::terrain_delta::CellRect;
use eod_formats::{
    compose_affine_mat4, DecalContainerFile, FoliageInstance, FoliagePainterFile, Mat4, RoadConformationMode, SplineFile,
    TerrainDeltaFile,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Plants travel in squares this wide, so a brush stroke only sends its surroundings.
const TILE_M: f32 = 32.0;
const PLAIN_ROAD: &str = "tex/RES/TRKEDIT/road.tm0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupItem {
    pub asset_key: String,
    pub transform: Mat4,
}

/// A textured strip along a line. The bridge lays it on the ground and builds its model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ribbon {
    pub points: Vec<[f32; 3]>,
    pub closed: bool,
    pub width_m: f32,
    pub texture_key: Option<String>,
    /// Follows the ground, this far above it. Otherwise it keeps the height of its points.
    pub on_ground: bool,
    pub lift_m: f32,
    pub solid: bool,
}

/// What the groups are made from, to compare before and after a change.
#[derive(Debug, Clone)]
pub(crate) struct LooseParts {
    foliage: Arc<FoliagePainterFile>,
    decals: DecalContainerFile,
    splines: SplineFile,
}

fn plants(foliage: &FoliagePainterFile) -> BTreeMap<(i32, i32), Vec<&FoliageInstance>> {
    let mut tiles: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for i in &foliage.instances {
        let tile = |v: f32| (v / TILE_M).floor() as i32;
        tiles.entry((tile(i.pos[0]), tile(i.pos[2]))).or_default().push(i);
    }
    tiles
}

fn ribbons(decals: &DecalContainerFile, splines: &SplineFile) -> BTreeMap<String, Ribbon> {
    let mut out = BTreeMap::new();
    for d in decals.decals.iter().filter(|d| d.visible && d.bend_points.len() > 1) {
        let ribbon = Ribbon {
            points: d.bend_points.clone(),
            closed: false,
            width_m: d.width_m,
            texture_key: d.material_key.clone(),
            on_ground: true,
            // Higher priority lies on top.
            lift_m: 0.03 + d.priority.clamp(0, 200) as f32 * 0.002,
            solid: false,
        };
        out.insert(format!("decal/{}", d.id), ribbon);
    }
    for s in splines.splines.iter().filter(|s| s.road && s.points.len() > 1) {
        let free = matches!(s.conformation, RoadConformationMode::Bridge | RoadConformationMode::Tunnel);
        let ribbon = Ribbon {
            points: s.points.clone(),
            closed: s.closed,
            width_m: s.width_m,
            texture_key: Some(s.material_key.clone().unwrap_or_else(|| PLAIN_ROAD.to_string())),
            on_ground: !free,
            lift_m: if free { 0.0 } else { 0.025 },
            solid: free,
        };
        out.insert(format!("road/{}", s.id), ribbon);
    }
    out
}

fn no_items(group: String) -> LiveDeltaOp {
    LiveDeltaOp::GroupSet { group, solid: false, items: Vec::new() }
}

/// The groups of `new` that differ from `old`.
fn changed_groups(old: Option<&LooseParts>, new: &LooseParts) -> Vec<LiveDeltaOp> {
    let mut out = Vec::new();
    if old.is_none_or(|o| !Arc::ptr_eq(&o.foliage, &new.foliage)) {
        let was = old.map(|o| plants(&o.foliage)).unwrap_or_default();
        let now = plants(&new.foliage);
        let name = |t: &(i32, i32)| format!("foliage/{}_{}", t.0, t.1);
        out.extend(was.keys().filter(|t| !now.contains_key(t)).map(|t| no_items(name(t))));
        for (tile, list) in now.iter().filter(|(t, list)| was.get(t) != Some(list)) {
            let item = |i: &&FoliageInstance| GroupItem {
                asset_key: i.asset_key.clone(),
                transform: stand(compose_affine_mat4(i.pos, [0.0, i.yaw_deg, 0.0], [i.scale; 3], [0.0; 3]), Some(&i.asset_key)),
            };
            out.push(LiveDeltaOp::GroupSet { group: name(tile), solid: true, items: list.iter().map(item).collect() });
        }
    }
    let was = old.map(|o| ribbons(&o.decals, &o.splines)).unwrap_or_default();
    let now = ribbons(&new.decals, &new.splines);
    out.extend(was.keys().filter(|g| !now.contains_key(*g)).map(|g| no_items(g.clone())));
    out.extend(now.into_iter().filter(|(g, r)| was.get(g) != Some(r)).map(|(group, ribbon)| LiveDeltaOp::RibbonSet { group, ribbon }));
    out
}

impl StudioState {
    pub(crate) fn loose_parts(&self) -> LooseParts {
        LooseParts { foliage: Arc::clone(&self.foliage), decals: self.decals.clone(), splines: self.splines.clone() }
    }

    pub(crate) fn record_group_change(&mut self, was: &LooseParts) {
        for op in changed_groups(Some(was), &self.loose_parts()) {
            self.record_delta(op);
        }
    }

    /// Strips on the ground move with it.
    pub(crate) fn relay_ribbons(&mut self, ground: &TerrainDeltaFile, area: Option<CellRect>) {
        let edge = |c: u32| c as f32 * ground.cell_m() - ground.extent_m;
        let near = |r: &Ribbon| {
            area.is_none_or(|a| {
                let far = r.width_m + 4.0;
                let span = |k: usize| {
                    let each = r.points.iter().map(move |p| p[k]);
                    (each.clone().fold(f32::MAX, f32::min) - far, each.fold(f32::MIN, f32::max) + far)
                };
                let ((x0, x1), (z0, z1)) = (span(0), span(2));
                x0 <= edge(a.x1) && x1 >= edge(a.x0) && z0 <= edge(a.z1) && z1 >= edge(a.z0)
            })
        };
        for (group, ribbon) in ribbons(&self.decals, &self.splines) {
            if ribbon.on_ground && near(&ribbon) {
                self.record_delta(LiveDeltaOp::RibbonSet { group, ribbon });
            }
        }
    }

    /// Everything besides the scene's objects, for a game or a guest that has just joined.
    pub fn build_ground_deltas(&self) -> Vec<LiveDeltaOp> {
        let mut ops = self.build_terrain_deltas();
        ops.push(LiveDeltaOp::GroupsClear);
        ops.extend(changed_groups(None, &self.loose_parts()));
        ops
    }
}
