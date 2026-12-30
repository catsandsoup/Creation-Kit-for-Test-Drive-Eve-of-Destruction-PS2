//! Ground changes on their way to the running game (`WF2-TERRAIN-01`, `EOD-LIVE-02`): only the
//! patch that changed travels, and Undo sends just the difference.

use crate::live_delta::LiveDeltaOp;
use crate::state::StudioState;
use eod_formats::{TerrainDeltaFile, SURFACE_AUTO};
use serde::{Deserialize, Serialize};

/// Whole maps travel in squares of this many cells, leaving out the untouched ones.
const TILE: u32 = 64;

/// `w` by `h` cells from cell `(x, z)`, with their `(w + 1)` by `(h + 1)` corner heights.
/// What did not change is left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TerrainPatch {
    pub x: u32,
    pub z: u32,
    pub w: u32,
    pub h: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heights: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub surface: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strength: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<u8>,
}

/// Cells `x0..x1` by `z0..z1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRect {
    pub x0: u32,
    pub z0: u32,
    pub x1: u32,
    pub z1: u32,
}

impl CellRect {
    /// Every cell and corner a round brush can reach, or `None` outside the map.
    pub fn around(t: &TerrainDeltaFile, x: f32, z: f32, radius_m: f32) -> Option<Self> {
        let cell = t.cell_m();
        let low = |v: f32| ((v - radius_m + t.extent_m) / cell).floor() - 1.0;
        let high = |v: f32| ((v + radius_m + t.extent_m) / cell).ceil() + 1.0;
        let n = t.grid_n as f32;
        if low(x) >= n || low(z) >= n || high(x) <= 0.0 || high(z) <= 0.0 {
            return None;
        }
        let fit = |v: f32| v.clamp(0.0, n) as u32;
        Some(Self { x0: fit(low(x)), z0: fit(low(z)), x1: fit(high(x)), z1: fit(high(z)) })
    }

    /// What a sculpting brush can reach: a circle, or for a ramp everything up to its end.
    pub fn brush(t: &TerrainDeltaFile, x: f32, z: f32, radius_m: f32, ramp_end: Option<[f32; 3]>) -> Option<Self> {
        let first = Self::around(t, x, z, radius_m);
        let last = ramp_end.and_then(|e| Self::around(t, e[0], e[2], radius_m));
        match (first, last) {
            (Some(a), Some(b)) => Some(Self { x0: a.x0.min(b.x0), z0: a.z0.min(b.z0), x1: a.x1.max(b.x1), z1: a.z1.max(b.z1) }),
            (a, b) => a.or(b),
        }
    }

    fn whole(t: &TerrainDeltaFile) -> Self {
        Self { x0: 0, z0: 0, x1: t.grid_n, z1: t.grid_n }
    }

    fn cells(self, n: u32) -> impl Iterator<Item = usize> {
        (self.z0..self.z1).flat_map(move |z| (self.x0..self.x1).map(move |x| (z * n + x) as usize))
    }

    /// Corner numbers, row by row.
    pub fn corners(self, n: u32) -> impl Iterator<Item = usize> {
        (self.z0..=self.z1).flat_map(move |z| (self.x0..=self.x1).map(move |x| (z * (n + 1) + x) as usize))
    }

    fn tiles(self) -> impl Iterator<Item = Self> {
        let steps = |a: u32, b: u32| (a..b).step_by(TILE as usize).map(move |s| (s, (s + TILE).min(b)));
        steps(self.z0, self.z1).flat_map(move |(z0, z1)| steps(self.x0, self.x1).map(move |(x0, x1)| Self { x0, z0, x1, z1 }))
    }
}

/// The patches that turn `old` into `new`, looking only inside `area`.
fn difference(old: Option<&TerrainDeltaFile>, new: &TerrainDeltaFile, area: CellRect) -> Vec<TerrainPatch> {
    let n = new.grid_n;
    let hole = |t: &TerrainDeltaFile, c: usize| t.hole_mask[c / 8] >> (c % 8) & 1;
    let mut out = Vec::new();
    for r in area.tiles() {
        let heights = r.corners(n).any(|c| new.height_delta[c] != old.map_or(0.0, |o| o.height_delta[c]));
        let paint = r.cells(n).any(|c| match old {
            Some(o) => new.surface_override[c] != o.surface_override[c] || new.paint_strength[c] != o.paint_strength[c],
            None => new.surface_override[c] != SURFACE_AUTO,
        });
        let holes = r.cells(n).any(|c| hole(new, c) != old.map_or(0, |o| hole(o, c)));
        if !(heights || paint || holes) {
            continue;
        }
        let cells = |on: bool, f: &dyn Fn(usize) -> u8| if on { r.cells(n).map(f).collect() } else { Vec::new() };
        out.push(TerrainPatch {
            x: r.x0,
            z: r.z0,
            w: r.x1 - r.x0,
            h: r.z1 - r.z0,
            heights: if heights { r.corners(n).map(|c| new.height_delta[c]).collect() } else { Vec::new() },
            surface: cells(paint, &|c| new.surface_override[c]),
            strength: cells(paint, &|c| new.paint_strength[c]),
            holes: cells(holes, &|c| hole(new, c)),
        });
    }
    out
}

impl StudioState {
    /// The whole changed ground, for a game or a guest that has just joined.
    pub fn build_terrain_deltas(&self) -> Vec<LiveDeltaOp> {
        let Some(t) = self.terrain() else { return Vec::new() };
        let mut ops = vec![LiveDeltaOp::TerrainReset { grid_n: t.grid_n, extent_m: t.extent_m, layers: t.layers.clone() }];
        ops.extend(difference(None, t, CellRect::whole(t)).into_iter().map(|patch| LiveDeltaOp::TerrainPatch { patch }));
        ops
    }

    /// Queues what changed since `old`. `area` is where to look; `None` is everywhere.
    pub(crate) fn record_terrain_change(&mut self, old: &TerrainDeltaFile, area: Option<CellRect>) {
        let Some(new) = self.terrain() else { return };
        if (old.grid_n, old.extent_m) != (new.grid_n, new.extent_m) || old.layers != new.layers {
            for op in self.build_terrain_deltas() {
                self.record_delta(op);
            }
            self.relay_ribbons(old, None);
            return;
        }
        for patch in difference(Some(old), new, area.unwrap_or(CellRect::whole(new))) {
            self.record_delta(LiveDeltaOp::TerrainPatch { patch });
        }
        self.relay_ribbons(old, area);
    }
}
