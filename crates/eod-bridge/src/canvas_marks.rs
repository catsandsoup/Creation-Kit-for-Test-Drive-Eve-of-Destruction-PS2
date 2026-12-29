//! The lines the running game draws for the Scene View (`canvas`).

use crate::canvas_math::box_path;
use eod_core::{SelectionDisplayMode, ViewportToolState};
use eod_formats::{EntityKind, SceneEntity};
use serde_json::{json, Value};

const HOVER: [f32; 4] = [1.0, 1.0, 1.0, 0.85];
const SELECTED: [f32; 4] = [1.0, 0.58, 0.14, 1.0];
const BARRIER: [f32; 4] = [0.45, 0.8, 1.0, 0.45];
const RULER: [f32; 4] = [0.35, 0.65, 1.0, 1.0];
/// The ruler floats this far above the ground so it does not sink into it.
const RULER_LIFT: f32 = 0.1;

/// Everything drawn for one state of the cursor and selection.
pub(crate) fn marks(
    entities: &[SceneEntity],
    selected: Option<u64>,
    hovered: Option<u64>,
    ruler_spot: Option<[f32; 3]>,
    viewport: &ViewportToolState,
) -> Value {
    let helpers = viewport.selection_display == SelectionDisplayMode::Full;
    let mut outlines = Vec::new();
    let mut lines = Vec::new();
    let paint = |id: u64| {
        if selected == Some(id) {
            helpers.then_some((SELECTED, 3.0))
        } else {
            (hovered == Some(id)).then_some((HOVER, 2.0))
        }
    };
    for e in entities.iter().filter(|e| e.visible) {
        if is_barrier(e) {
            let faint = helpers.then_some((BARRIER, 1.5));
            if let Some((color, width)) = paint(e.id).or(faint) {
                lines.push(json!({"points": box_path(&e.transform), "color": color, "width": width}));
            }
        } else if let Some((color, width)) = paint(e.id) {
            outlines.push(json!({"entity_id": e.id, "color": color, "width": width}));
        }
    }
    let path: Vec<f32> = viewport.ruler.points.iter().flat_map(|p| [p[0], p[1] + RULER_LIFT, p[2]]).collect();
    if path.len() >= 6 {
        lines.push(json!({"points": path, "color": RULER, "width": 2.5}));
    }
    for c in viewport.ruler.points.iter().chain(&ruler_spot) {
        lines.push(json!({"points": ring(*c, 0.35), "color": RULER, "width": 2.5, "drape": true}));
    }
    json!({"outlines": outlines, "lines": lines})
}

fn ring(c: [f32; 3], radius: f32) -> Vec<f32> {
    (0..=24)
        .flat_map(|i| {
            let (s, k) = (i as f32 / 24.0 * std::f32::consts::TAU).sin_cos();
            [c[0] + radius * k, c[1], c[2] + radius * s]
        })
        .collect()
}

pub(crate) fn is_barrier(e: &SceneEntity) -> bool {
    matches!(e.kind, EntityKind::InvisibleTrackBarrier | EntityKind::InvisibleHeightBarrier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eod_formats::{EntityLayer, MAT4_IDENTITY};

    #[test]
    fn outlines_follow_hover_and_selection_and_none_hides_helpers() {
        let entity = |id, kind| SceneEntity {
            id,
            name: String::new(),
            kind,
            layer: EntityLayer::Permanent,
            asset_key: None,
            transform: MAT4_IDENTITY,
            visible: true,
            frozen: false,
            retail_object: None,
        };
        let scene = [
            entity(1, EntityKind::AssetProp),
            entity(2, EntityKind::AssetProp),
            entity(3, EntityKind::InvisibleTrackBarrier),
        ];
        let mut view = ViewportToolState::default();
        let m = marks(&scene, Some(1), Some(2), None, &view);
        assert_eq!(m["outlines"].as_array().unwrap().len(), 2);
        assert_eq!(m["outlines"][0]["color"], json!(SELECTED));
        assert_eq!(m["outlines"][1]["color"], json!(HOVER));
        assert_eq!(m["lines"].as_array().unwrap().len(), 1, "the barrier shows as a box");

        // Hovering a selected object does not hide that it is selected.
        assert_eq!(marks(&scene, Some(1), Some(1), None, &view)["outlines"][0]["color"], json!(SELECTED));

        view.selection_display = SelectionDisplayMode::None;
        let m = marks(&scene, Some(1), None, None, &view);
        assert!(m["outlines"].as_array().unwrap().is_empty() && m["lines"].as_array().unwrap().is_empty());

        view.ruler.points = vec![[0.0, 1.0, 0.0], [3.0, 1.0, 0.0]];
        let m = marks(&[], None, None, None, &view);
        assert_eq!(m["lines"][0]["points"], json!([0.0f32, 1.1f32, 0.0f32, 3.0f32, 1.1f32, 0.0f32]));
        assert_eq!(m["lines"].as_array().unwrap().len(), 3, "a line and a ring at each end");
    }
}
