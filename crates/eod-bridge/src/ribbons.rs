//! Lays markings and roads on the running game's ground and hands them over as models
//! (`WF2-DECALS-01`, `WF2-SPLINE-01`).

use crate::live_link::{LiveLinkClient, LiveLinkError};
use crate::world_query::ground_heights_on;
use eod_core::Ribbon;
use eod_formats::{lengths, right_of, smooth_curve, MeshVertex, ModelAlpha, ModelFile, ModelPart, ModelTexture, MAT4_IDENTITY};
use serde_json::{json, Value};
use std::time::Duration;

/// Close enough together to follow bumps, but no more than this many rows for a long road.
const ROW_M: f32 = 1.0;
const MOST_ROWS: f32 = 1500.0;
const COLUMN_M: f32 = 1.5;

/// Shows one ribbon in the game under its group's name, in place of what the group held before.
pub(crate) fn show_ribbon(client: &mut LiveLinkClient, group: &str, ribbon: &Ribbon, timeout: Duration) -> Result<Value, LiveLinkError> {
    let texture = ribbon.texture_key.as_deref().and_then(|key| client.models.texture(key));
    let mut grid = Grid::new(ribbon);
    if ribbon.on_ground {
        let spots: Vec<[f32; 2]> = grid.spots.iter().map(|p| [p[0], p[2]]).collect();
        let top = grid.spots.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        // From just above the line first, so that a marking under a bridge stays there.
        let near = ground_heights_on(client, &spots, top + 5.0, timeout)?;
        let far = if near.contains(&None) { ground_heights_on(client, &spots, top + 250.0, timeout)? } else { Vec::new() };
        for (i, p) in grid.spots.iter_mut().enumerate() {
            p[1] = near[i].or(far.get(i).copied().flatten()).unwrap_or(p[1]) + ribbon.lift_m;
        }
    }
    let key = format!("gen/{group}");
    let path = std::env::temp_dir().join(format!("eod_{}_{}.eodmodel", std::process::id(), group.replace('/', "_")));
    std::fs::write(&path, grid.model(ribbon, texture).to_bytes())?;
    let loaded = client.send_request(&json!({"cmd": "model.load", "asset_key": key, "path": path}), timeout);
    let _ = std::fs::remove_file(&path);
    let loaded = loaded?;
    if loaded.get("ok").and_then(Value::as_bool) != Some(true) {
        return Ok(loaded);
    }
    let items = json!([{"asset_key": key, "transform": MAT4_IDENTITY}]);
    client.send_request(&json!({"cmd": "group.set", "group": group, "solid": ribbon.solid, "items": items}), timeout)
}

struct Grid {
    spots: Vec<[f32; 3]>,
    along: Vec<f32>,
    columns: usize,
}

impl Grid {
    fn new(r: &Ribbon) -> Self {
        let rough: f32 = r.points.windows(2).map(|w| (0..3).map(|k| (w[1][k] - w[0][k]).powi(2)).sum::<f32>().sqrt()).sum();
        let line = smooth_curve(&r.points, r.closed, ROW_M.max(rough / MOST_ROWS));
        let columns = if r.on_ground { (r.width_m / COLUMN_M).ceil().clamp(1.0, 24.0) as usize + 1 } else { 2 };
        let right = right_of(&line, r.closed);
        let spots = line.iter().zip(&right).flat_map(|(p, side)| {
            (0..columns).map(move |c| {
                let off = (c as f32 / (columns - 1) as f32 - 0.5) * r.width_m;
                [p[0] + side[0] * off, p[1], p[2] + side[1] * off]
            })
        });
        Self { spots: spots.collect(), along: lengths(&line), columns }
    }

    /// The picture repeats along the way in its own proportions, a whole number of times.
    fn model(&self, r: &Ribbon, texture: Option<ModelTexture>) -> ModelFile {
        let texture = texture.unwrap_or_else(|| ModelTexture {
            name: "white line".into(),
            width: 1,
            height: 1,
            alpha: ModelAlpha::Opaque,
            rgba: vec![226, 226, 220, 255],
        });
        let total = self.along.last().copied().unwrap_or(1.0).max(1e-3);
        let tile = r.width_m * texture.height as f32 / texture.width.max(1) as f32;
        let repeats = (total / tile.max(1e-3)).round().clamp(1.0, 4096.0);
        let vertices = self.spots.iter().enumerate().map(|(i, p)| {
            let (row, column) = (i / self.columns, i % self.columns);
            MeshVertex {
                pos: *p,
                normal: [0.0, 1.0, 0.0],
                uv: [column as f32 / (self.columns - 1) as f32, self.along[row] / total * repeats],
            }
        });
        let mut indices = Vec::new();
        for row in 0..self.along.len().saturating_sub(1) {
            for c in 0..self.columns - 1 {
                let a = (row * self.columns + c) as u32;
                let b = a + self.columns as u32;
                indices.extend([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
        ModelFile {
            textures: vec![texture],
            parts: vec![ModelPart { texture: Some(0), vertices: vertices.collect(), indices }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ribbon_keeps_its_width_and_faces_up() {
        let r = Ribbon {
            points: vec![[0.0, 1.0, 0.0], [0.0, 1.0, 20.0], [20.0, 1.0, 40.0]],
            closed: false,
            width_m: 4.0,
            texture_key: None,
            on_ground: true,
            lift_m: 0.02,
            solid: false,
        };
        let grid = Grid::new(&r);
        for row in grid.spots.chunks(grid.columns) {
            let (a, b) = (row[0], row[grid.columns - 1]);
            assert!(((a[0] - b[0]).hypot(a[2] - b[2]) - 4.0).abs() < 1e-3);
        }
        assert!(grid.spots[0][0] < 0.0, "the left edge comes first");
        let m = grid.model(&r, None);
        let part = &m.parts[0];
        assert!((part.vertices.last().unwrap().uv[1] - part.vertices.last().unwrap().uv[1].round()).abs() < 1e-3);
        for t in part.indices.chunks(3) {
            let p = |i: usize| part.vertices[t[i] as usize].pos;
            let (a, b, c) = (p(0), p(1), p(2));
            let up = (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]);
            assert!(up > 0.0, "a triangle faces down");
        }
    }
}
