//! The smooth line through the points of a road, a marking or a route (`WF2-SPLINE-01`).

/// Points at most about `step` metres apart along a curve that passes through every one of `points`.
/// The first three numbers of a point are its place; anything after them (such as widths) is blended.
pub fn smooth_curve<const N: usize>(points: &[[f32; N]], closed: bool, step: f32) -> Vec<[f32; N]> {
    let n = points.len();
    if n < 2 {
        return points.to_vec();
    }
    let closed = closed && n > 2;
    let at = |i: isize| -> [f32; N] {
        if closed {
            return points[i.rem_euclid(n as isize) as usize];
        }
        // Beyond an open end the line goes on straight.
        let end = |a: [f32; N], b: [f32; N]| std::array::from_fn(|k| 2.0 * a[k] - b[k]);
        match i {
            -1 => end(points[0], points[1]),
            i if i as usize == n => end(points[n - 1], points[n - 2]),
            i => points[i as usize],
        }
    };
    let step = if step.is_finite() { step.max(0.1) } else { 1.0 };
    let mut out = vec![points[0]];
    for i in 0..if closed { n } else { n - 1 } as isize {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let steps = (distance(&b, &c) / step).ceil().clamp(1.0, 4096.0) as usize;
        // Uneven spacing would make a plain Catmull-Rom curve loop; this one weighs by distance.
        let gap = |p: &[f32; N], q: &[f32; N]| distance(p, q).sqrt().max(1e-3);
        let (t0, t1, t2) = (gap(&a, &b), gap(&b, &c), gap(&c, &d));
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            out.push(std::array::from_fn(|k| {
                let m1 = t1 * ((b[k] - a[k]) / t0 - (c[k] - a[k]) / (t0 + t1) + (c[k] - b[k]) / t1);
                let m2 = t1 * ((c[k] - b[k]) / t1 - (d[k] - b[k]) / (t1 + t2) + (d[k] - c[k]) / t2);
                let (t2, t3) = (t * t, t * t * t);
                (2.0 * t3 - 3.0 * t2 + 1.0) * b[k] + (t3 - 2.0 * t2 + t) * m1 + (3.0 * t2 - 2.0 * t3) * c[k] + (t3 - t2) * m2
            }));
        }
    }
    out
}

fn distance<const N: usize>(a: &[f32; N], b: &[f32; N]) -> f32 {
    (0..N.min(3)).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

/// Metres from the start to each point.
pub fn lengths(line: &[[f32; 3]]) -> Vec<f32> {
    let mut sum = 0.0;
    let steps = line.windows(2).map(|w| distance(&w[0], &w[1]));
    std::iter::once(0.0)
        .chain(steps.map(|d| {
            sum += d;
            sum
        }))
        .collect()
}

/// The level direction to the right of travel at each point of a line.
pub fn right_of(line: &[[f32; 3]], closed: bool) -> Vec<[f32; 2]> {
    let n = line.len();
    (0..n)
        .map(|i| {
            // A closed line repeats its first point at the end.
            let (a, b) = match (closed && n > 3, i) {
                (true, 0) => (line[n - 2], line[1]),
                (true, i) if i + 1 == n => (line[n - 2], line[1]),
                (_, i) => (line[i.saturating_sub(1)], line[(i + 1).min(n - 1)]),
            };
            let (x, z) = (b[0] - a[0], b[2] - a[2]);
            let len = x.hypot(z);
            // The world is left-handed: right of +Z is +X.
            if len > 1e-6 { [z / len, -x / len] } else { [1.0, 0.0] }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_pass_through_every_point_and_stay_close() {
        let p = [[0.0f32, 0.0, 0.0], [10.0, 1.0, 0.0], [12.0, 2.0, 0.5], [12.0, 0.0, 30.0]];
        for closed in [false, true] {
            let c = smooth_curve(&p, closed, 1.0);
            for q in p {
                assert!(c.iter().any(|r| distance(r, &q) < 1e-3), "{q:?} is missing");
            }
            assert!(c.windows(2).all(|w| distance(&w[0], &w[1]) < 2.0));
            assert!(c.iter().flatten().all(|v| v.is_finite() && v.abs() < 60.0));
            assert_eq!(closed, distance(&c[0], &c[c.len() - 1]) < 1e-3);
        }
        let straight = smooth_curve(&[[0.0f32, 0.0, 0.0], [0.0, 0.0, 9.0]], false, 1.0);
        assert!(straight.iter().all(|q| q[0].abs() < 1e-4));
        assert_eq!(right_of(&straight, false)[3], [1.0, 0.0]);
        assert!((lengths(&straight).last().unwrap() - 9.0).abs() < 1e-3);
    }

    #[test]
    fn negative_curves_survive_points_on_top_of_each_other() {
        let same = [[1.0f32, 2.0, 3.0]; 4];
        assert!(smooth_curve(&same, true, 0.0).iter().flatten().all(|v| v.is_finite()));
        assert_eq!(smooth_curve::<3>(&[], true, 1.0).len(), 0);
        assert_eq!(smooth_curve(&same[..1], false, f32::NAN).len(), 1);
    }
}
