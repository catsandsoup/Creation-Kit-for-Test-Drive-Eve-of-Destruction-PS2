//! Geometry behind the Scene View cursor (`canvas`).

use crate::canvas::CanvasCamera;
use crate::world_query::GameView;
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

/// Where the object standing at `from` goes when the cursor has moved by `(du, dv)`: always level,
/// so a plain drag never lifts it or pushes it into the ground.
pub(crate) fn slide(view: &GameView, from: [f64; 3], (du, dv): (f32, f32)) -> [f64; 3] {
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let held = [0, 1, 2].map(|k| from[k] - view.eye[k]);
    let reach = dot(held, held).sqrt();
    let on_screen = |row: &[f64; 4]| dot([row[0], row[1], row[2]], from) + row[3];
    let depth = on_screen(&view.w);
    if depth <= 1e-3 {
        return from;
    }
    let (u, v) = ((on_screen(&view.u) / depth) as f32, (on_screen(&view.v) / depth) as f32);
    let ray = view.ray(u + du, v + dv);
    let ahead = normal([view.w[0], view.w[1], view.w[2]]);
    // Something at eye height has no floor to slide on; it goes sideways only.
    let floor = (held[1] / reach.max(1e-9)).abs() > 0.02;
    let t = if floor { held[1] / ray[1] } else { dot(held, ahead) / dot(ray, ahead).max(1e-3) };
    // Past the horizon the floor never comes; stop at a sensible distance instead of flying off.
    let far = 8.0 * reach + 50.0;
    let t = if t.is_finite() && t > 0.0 { t.min(far) } else { far };
    [view.eye[0] + ray[0] * t, from[1], view.eye[2] + ray[2] * t]
}

pub(crate) fn camera(view: &GameView) -> Option<CanvasCamera> {
    let lens = view.lens()?;
    let ahead = normal([view.w[0], view.w[1], view.w[2]]);
    Some(CanvasCamera {
        pos: view.eye.map(|c| c as f32),
        yaw: ahead[0].atan2(ahead[2]) as f32,
        pitch: ahead[1].asin() as f32,
        fov_deg: lens.fov_deg,
        aspect: lens.aspect,
    })
}

/// The same view, moved so that the box fills most of the picture.
pub(crate) fn framed(mut c: CanvasCamera, min: [f32; 3], max: [f32; 3]) -> CanvasCamera {
    let middle = [0, 1, 2].map(|k| 0.5 * (min[k] + max[k]));
    let radius = (0..3).map(|k| (max[k] - min[k]).powi(2)).sum::<f32>().sqrt() * 0.5;
    let narrow = (0.5 * c.fov_deg).to_radians().tan() * c.aspect.min(1.0);
    let away = (1.25 * radius / narrow.atan().sin().max(0.05)).max(2.5);
    // From level or below, most things would be hidden by the ground.
    c.pitch = c.pitch.min(-0.2);
    let ahead = [c.yaw.sin() * c.pitch.cos(), c.pitch.sin(), c.yaw.cos() * c.pitch.cos()];
    c.pos = [0, 1, 2].map(|k| middle[k] - ahead[k] * away);
    c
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

    /// A camera 10 m up looking down +z at 45 degrees, with a 90 degree lens.
    fn looking_down() -> GameView {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let row = |a: [f64; 3], b: [f64; 3], sign: f64| {
            let r = [0, 1, 2].map(|k| 0.5 * a[k] + 0.5 * sign * b[k]);
            [r[0], r[1], r[2], -10.0 * r[1]]
        };
        let (right, up, ahead) = ([1.0, 0.0, 0.0], [0.0, s, s], [0.0, -s, s]);
        GameView {
            u: row(ahead, right, 1.0),
            v: row(ahead, up, -1.0),
            w: [ahead[0], ahead[1], ahead[2], -10.0 * ahead[1]],
            eye: [0.0, 10.0, 0.0],
        }
    }

    #[test]
    fn framing_shows_small_and_large_objects_whole() {
        let c = camera(&looking_down()).unwrap();
        for half in [0.3f32, 6.0, 150.0] {
            let f = framed(c, [10.0 - half, 0.0, -half], [10.0 + half, half, half]);
            let away = ((f.pos[0] - 10.0).powi(2) + (f.pos[1] - half * 0.5).powi(2) + f.pos[2].powi(2)).sqrt();
            assert!(away > half * 1.5 && away < half * 5.0 + 3.0, "{half}: {away}");
            assert!(f.yaw == c.yaw && f.pos[1] > 0.0);
        }
    }

    #[test]
    fn dragging_stays_level_under_the_cursor_and_never_flies_off() {
        let view = looking_down();
        let cam = camera(&view).unwrap();
        assert!(cam.yaw.abs() < 1e-5 && (cam.pitch + 0.7854).abs() < 1e-3 && (cam.fov_deg - 90.0).abs() < 1e-3, "{cam:?}");
        let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6);
        let grip = [0.0, 0.0, 10.0];
        assert!(close(slide(&view, grip, (0.0, 0.0)), grip), "no movement, no change");
        let right = slide(&view, grip, (0.25, 0.0));
        assert!(right[0] > 5.0 && right[1] == 0.0, "{right:?}");
        // At and above the horizon it stays level and within reach.
        for dv in [-0.5, -1.0] {
            let up = slide(&view, grip, (0.0, dv));
            assert!(up.iter().all(|c| c.is_finite() && c.abs() < 200.0) && up[1] == 0.0, "{up:?}");
        }
        // Pulling something far away towards the viewer keeps it on its floor, even near eye height.
        for y in [10.0, 9.9, 9.0] {
            let near = slide(&view, [0.0, y, 25.0], (0.1, 0.2));
            assert!(near[1] == y && near.iter().all(|c| c.is_finite()), "{near:?}");
        }
        assert!(close(slide(&view, [0.0, 0.0, -30.0], (0.1, 0.1)), [0.0, 0.0, -30.0]), "behind the camera");
    }
}
