//! The handles of the selected object (`WF2-VIEW-01`): where they are and what pulling one does.
//! What is drawn and what the mouse can grab come from the same place.

use crate::viewport_state::{GizmoSpace, ViewportTool};
use eod_formats::Mat4;

type V3 = [f32; 3];

/// A handle for axis 0 to 2 (X, Y, Z), as a line through these places.
#[derive(Debug, Clone, PartialEq)]
pub struct Handle {
    pub axis: usize,
    pub points: Vec<V3>,
}

fn column(m: &Mat4, k: usize) -> V3 {
    [m[4 * k], m[4 * k + 1], m[4 * k + 2]]
}

fn length(v: V3) -> f32 {
    v.iter().map(|c| c * c).sum::<f32>().sqrt()
}

/// Directions of the three handles. Scale and Skew follow the object, as in Wreckfest.
pub fn handle_axes(tool: ViewportTool, space: GizmoSpace, m: &Mat4) -> [V3; 3] {
    let world = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    if space == GizmoSpace::World && !matches!(tool, ViewportTool::Scale | ViewportTool::Skew) {
        return world;
    }
    [0, 1, 2].map(|k| {
        let (v, len) = (column(m, k), length(column(m, k)));
        if len < 1e-5 { world[k] } else { v.map(|c| c / len) }
    })
}

/// Handles keep about the same size on the picture, near and far.
pub fn handle_size(m: &Mat4, eye: V3) -> f32 {
    (length([m[12] - eye[0], m[13] - eye[1], m[14] - eye[2]]).max(2.0) * 0.14).clamp(0.8, 60.0)
}

pub fn handles(tool: ViewportTool, space: GizmoSpace, m: &Mat4, eye: V3) -> Vec<Handle> {
    let (axes, size) = (handle_axes(tool, space, m), handle_size(m, eye));
    let from = [m[12], m[13], m[14]];
    let point = |parts: &[(V3, f32)]| parts.iter().fold(from, |p, (d, s)| [0, 1, 2].map(|k| p[k] + d[k] * s));
    match tool {
        ViewportTool::Move | ViewportTool::Scale | ViewportTool::Skew => (0..3)
            .map(|axis| Handle { axis, points: (0..=8).map(|i| point(&[(axes[axis], size * i as f32 / 8.0)])).collect() })
            .collect(),
        ViewportTool::Rotate => (0..3)
            .map(|axis| {
                let (a, b) = (axes[(axis + 1) % 3], axes[(axis + 2) % 3]);
                let at = |i: i32| (i as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
                let points = (0..=48).map(|i| point(&[(a, 0.85 * size * at(i).1), (b, 0.85 * size * at(i).0)])).collect();
                Handle { axis, points }
            })
            .collect(),
        ViewportTool::Select | ViewportTool::Ruler => Vec::new(),
    }
}

/// `m` after its handle was pulled by `amount`: metres for Move, degrees for Rotate, and lengths of
/// the handle for Scale and Skew.
pub fn pull_handle(tool: ViewportTool, space: GizmoSpace, m: &Mat4, axis: usize, amount: f32) -> Mat4 {
    let mut out = *m;
    let Some(dir) = handle_axes(tool, space, m).get(axis).copied().filter(|_| amount.is_finite()) else { return out };
    match tool {
        ViewportTool::Move => (0..3).for_each(|k| out[12 + k] += dir[k] * amount),
        ViewportTool::Rotate => {
            let (s, c) = amount.to_radians().sin_cos();
            for col in 0..3 {
                let v = column(m, col);
                let along = (0..3).map(|k| dir[k] * v[k]).sum::<f32>() * (1.0 - c);
                let across = [dir[1] * v[2] - dir[2] * v[1], dir[2] * v[0] - dir[0] * v[2], dir[0] * v[1] - dir[1] * v[0]];
                (0..3).for_each(|k| out[4 * col + k] = v[k] * c + across[k] * s + dir[k] * along);
            }
        }
        ViewportTool::Scale => {
            let grow = (1.0 + amount).clamp(0.02, 100.0);
            (0..3).for_each(|k| out[4 * axis + k] *= grow);
        }
        ViewportTool::Skew => {
            // Sideways handles push the top over; the upright one lifts the right side.
            let leans = if axis == 1 { 0 } else { 1 };
            let tall = length(column(m, leans));
            (0..3).for_each(|k| out[4 * leans + k] += dir[k] * tall * amount);
        }
        ViewportTool::Select | ViewportTool::Ruler => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eod_formats::compose_affine_mat4;

    #[test]
    fn each_handle_changes_only_its_own_axis() {
        let m = compose_affine_mat4([5.0, 1.0, -3.0], [0.0, 90.0, 0.0], [2.0, 1.0, 1.0], [0.0; 3]);
        let near = |a: &Mat4, b: &Mat4| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4);
        let moved = pull_handle(ViewportTool::Move, GizmoSpace::World, &m, 0, 4.0);
        assert!((moved[12] - 9.0).abs() < 1e-5 && moved[13..15] == m[13..15] && moved[..12] == m[..12]);
        let own = pull_handle(ViewportTool::Move, GizmoSpace::Local, &m, 0, 4.0);
        assert!((own[12] - 5.0).abs() < 1e-4 && (own[14] + 3.0).abs() > 3.9, "along the object's own side");
        let turned = pull_handle(ViewportTool::Rotate, GizmoSpace::World, &m, 1, 90.0);
        assert!(!near(&turned, &m) && (4..7).all(|k| (turned[k] - m[k]).abs() < 1e-5) && turned[12..15] == m[12..15]);
        let back = (0..3).fold(turned, |t, _| pull_handle(ViewportTool::Rotate, GizmoSpace::World, &t, 1, 90.0));
        assert!(near(&back, &m), "four quarter turns end where they began");
        let tall = pull_handle(ViewportTool::Scale, GizmoSpace::World, &m, 1, 1.0);
        assert!((tall[5] - 2.0 * m[5]).abs() < 1e-5 && tall[..4] == m[..4] && tall[8..] == m[8..]);
        let lean = pull_handle(ViewportTool::Skew, GizmoSpace::World, &m, 0, 0.5);
        assert!(lean[..4] == m[..4] && lean[4..7] != m[4..7] && lean[8..] == m[8..]);
        assert_eq!(pull_handle(ViewportTool::Move, GizmoSpace::World, &m, 0, f32::NAN), m);
    }

    #[test]
    fn handles_start_at_the_object_and_grow_with_distance() {
        let m = compose_affine_mat4([5.0, 1.0, -3.0], [0.0; 3], [1.0; 3], [0.0; 3]);
        let arrows = handles(ViewportTool::Move, GizmoSpace::World, &m, [5.0, 1.0, -33.0]);
        assert_eq!(arrows.len(), 3);
        assert_eq!(arrows[2].points[0], [5.0, 1.0, -3.0]);
        assert!((arrows[2].points[8][2] - (-3.0 + 30.0 * 0.14)).abs() < 1e-4);
        let rings = handles(ViewportTool::Rotate, GizmoSpace::World, &m, [5.0, 1.0, -33.0]);
        assert!(rings[1].points.iter().all(|p| (p[1] - 1.0).abs() < 1e-5), "the Y ring lies flat");
        assert!(handles(ViewportTool::Ruler, GizmoSpace::World, &m, [0.0; 3]).is_empty());
    }
}
