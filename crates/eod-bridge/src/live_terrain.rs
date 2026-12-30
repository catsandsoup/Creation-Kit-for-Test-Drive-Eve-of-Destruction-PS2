//! Ground changes in the game's own words (`WF2-TERRAIN-01`, `EOD-LIVE-02`).

use eod_core::{LiveDeltaOp, TerrainPatch};
use eod_formats::{TerrainLayerDef, SURFACE_AUTO};
use serde::Serialize;
use serde_json::{json, Value};

/// Corners in one message: enough to be quick, few enough that the game keeps drawing in between.
const MESSAGE_CORNERS: usize = 160_000;

/// The run of ground patches at the start of `ops`.
pub(crate) fn patches_at(ops: &[LiveDeltaOp]) -> Vec<&TerrainPatch> {
    ops.iter()
        .map_while(|op| match op {
            LiveDeltaOp::TerrainPatch { patch } => Some(patch),
            _ => None,
        })
        .collect()
}

/// Messages for the game, each with how many patches it carries.
pub(crate) fn patch_requests(patches: &[&TerrainPatch]) -> Vec<(Value, usize)> {
    let mut out = Vec::new();
    let (mut batch, mut corners) = (Vec::new(), 0);
    for p in patches {
        batch.push(patch_json(p));
        corners += (p.w as usize + 1) * (p.h as usize + 1);
        if corners >= MESSAGE_CORNERS {
            out.push((json!({"cmd": "terrain.patch", "patches": std::mem::take(&mut batch)}), 0));
            corners = 0;
        }
    }
    if !batch.is_empty() {
        out.push((json!({"cmd": "terrain.patch", "patches": batch}), 0));
    }
    for (request, count) in &mut out {
        *count = request["patches"].as_array().map_or(0, Vec::len);
    }
    out
}

fn patch_json(p: &TerrainPatch) -> Value {
    let mut out = json!({"x": p.x, "z": p.z, "w": p.w, "h": p.h});
    let mut put = |key: &str, list: Option<Value>| {
        if let Some(list) = list {
            out[key] = list;
        }
    };
    put("heights", short(&p.heights));
    put("surface", short(&p.surface));
    put("strength", short(&p.strength));
    put("holes", short(&p.holes));
    out
}

/// One number when all of them are the same, nothing for no change.
fn short<T: PartialEq + Serialize>(list: &[T]) -> Option<Value> {
    let first = list.first()?;
    Some(if list.iter().all(|v| v == first) { json!(first) } else { json!(list) })
}

/// What each painted surface looks like. A layer without its own surface cannot be painted.
pub(crate) fn layers_request(layers: &[TerrainLayerDef], extent_m: f32) -> Value {
    let looks: Vec<Value> = layers
        .iter()
        .filter(|l| l.surface.to_code() != SURFACE_AUTO)
        .map(|l| json!({"surface": l.surface.to_code(), "key": l.look(), "tile": 2.0 * extent_m / l.tiling[0].max(1.0)}))
        .collect();
    json!({"cmd": "terrain.layers", "layers": looks})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_travel_together_and_even_patches_stay_short() {
        let patch = |x| TerrainPatch { x, w: 64, h: 64, heights: vec![2.0; 65 * 65], ..Default::default() };
        let all: Vec<TerrainPatch> = (0..100).map(patch).collect();
        let sent = patch_requests(&all.iter().collect::<Vec<_>>());
        assert_eq!(sent.iter().map(|(_, n)| n).sum::<usize>(), 100);
        assert!(sent.len() > 1 && sent.len() < 5, "{} messages", sent.len());
        assert_eq!(sent[0].0["patches"][0], json!({"x": 0, "z": 0, "w": 64, "h": 64, "heights": 2.0}));
        assert!(patch_requests(&[]).is_empty());
    }
}
