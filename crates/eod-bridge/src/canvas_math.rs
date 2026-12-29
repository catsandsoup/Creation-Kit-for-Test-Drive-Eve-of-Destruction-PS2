//! Geometry behind the Scene View cursor (`canvas`).

use eod_formats::Mat4;

/// Barriers are boxes 1.5 m a side before scaling, standing on their origin.
const HALF: f32 = 0.75;

/// One stroke along all twelve edges.
pub(crate) fn box_path(m: &Mat4) -> Vec<f32> {
    const ORDER: [usize; 16] = [0, 1, 2, 3, 0, 4, 5, 1, 5, 6, 2, 6, 7, 3, 7, 4];
    ORDER
        .iter()
        .flat_map(|i| {
            let x = if matches!(i % 4, 1 | 2) { HALF } else { -HALF };
            let z = if i % 4 >= 2 { HALF } else { -HALF };
            let y = if *i >= 4 { 2.0 * HALF } else { 0.0 };
            [0, 1, 2].map(|r| m[r] * x + m[4 + r] * y + m[8 + r] * z + m[12 + r])
        })
        .collect()
}

/// Distance along the ray to a barrier's box, through any move, turn, stretch or skew.
pub(crate) fn ray_box(eye: &[f64; 3], dir: &[f64; 3], m: &Mat4) -> Option<f64> {
    let col = |c: usize| [0, 1, 2].map(|r| f64::from(m[c * 4 + r]));
    let (a, b, c, o) = (col(0), col(1), col(2), col(3));
    let cross = |p: [f64; 3], q: [f64; 3]| {
        [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]
    };
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let det = dot(a, cross(b, c));
    if det.abs() < 1e-9 {
        return None;
    }
    let from = [eye[0] - o[0], eye[1] - o[1], eye[2] - o[2]];
    let half = f64::from(HALF);
    let sides = [(cross(b, c), -half, half), (cross(c, a), 0.0, 2.0 * half), (cross(a, b), -half, half)];
    let (mut near, mut far) = (0.0f64, f64::MAX);
    for (row, lo, hi) in sides {
        let (p, d) = (dot(row, from) / det, dot(row, *dir) / det);
        if d.abs() < 1e-12 {
            if p < lo || p > hi {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((lo - p) / d, (hi - p) / d);
        near = near.max(t0.min(t1));
        far = far.min(t0.max(t1));
    }
    // From inside a barrier there is nothing to point at.
    (near <= far && near > 0.0).then_some(near)
}

pub(crate) fn at(p: [f32; 3]) -> Mat4 {
    let mut m = eod_formats::MAT4_IDENTITY;
    m[12..15].copy_from_slice(&p);
    m
}

pub(crate) fn normal(v: [f64; 3]) -> [f64; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-30);
    v.map(|c| c / len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eod_formats::compose_affine_mat4;

    #[test]
    fn cursor_hits_a_turned_and_skewed_barrier_only_where_it_is() {
        let wall = compose_affine_mat4([10.0, 0.0, 30.0], [0.0, 90.0, 0.0], [12.0, 4.0, 1.0], [0.3, 0.0, 0.0]);
        let ahead = [0.0, 0.0, 1.0];
        let t = ray_box(&[10.0, 1.0, 0.0], &ahead, &wall).expect("ray meets the wall");
        assert!(t > 15.0 && t < 30.0, "{t}");
        assert!(ray_box(&[10.0, 1.0, 0.0], &[0.0, 0.0, -1.0], &wall).is_none(), "behind the camera");
        assert!(ray_box(&[10.0, 20.0, 0.0], &ahead, &wall).is_none(), "over the top");
        assert!(ray_box(&[10.0, 1.0, 30.0], &ahead, &wall).is_none(), "from inside");
        let flat = compose_affine_mat4([0.0; 3], [0.0; 3], [1.0, 0.0, 1.0], [0.0; 3]);
        assert!(ray_box(&[0.0, 1.0, -5.0], &ahead, &flat).is_none(), "squashed flat");
        assert_eq!(box_path(&wall).len(), 16 * 3);
    }
}
