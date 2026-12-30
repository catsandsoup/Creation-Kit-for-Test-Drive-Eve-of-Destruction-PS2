//! Stands objects on the ground (`WF2-VIEW-01`). Pieces of a track have their origin in the middle
//! of their base; the game's loose objects, such as cones and tires, turn around their middle.

use eod_formats::{default_kit_cache_dir, load_catalog_cache, Mat4};
use std::collections::HashMap;
use std::sync::OnceLock;

/// How far below its origin a library object begins.
fn depth(asset_key: &str) -> f32 {
    static LOOSE: OnceLock<HashMap<String, f32>> = OnceLock::new();
    if !asset_key.ends_with(".mod") {
        return 0.0;
    }
    if let Some(known) = LOOSE.get() {
        return known.get(asset_key).copied().unwrap_or(0.0);
    }
    // Without a library yet, ask again next time.
    let Ok(library) = load_catalog_cache(&default_kit_cache_dir()) else { return 0.0 };
    let loose = library.objects.into_iter().filter(|o| o.key.ends_with(".mod") && o.bbox_min[1].is_finite());
    let known = LOOSE.get_or_init(|| loose.map(|o| (o.key, -o.bbox_min[1])).collect());
    known.get(asset_key).copied().unwrap_or(0.0)
}

fn raised(mut m: Mat4, by: f32) -> Mat4 {
    for k in 0..3 {
        m[12 + k] += m[4 + k] * by;
    }
    m
}

/// The place an object must have for its base to be where `m` puts its origin.
pub fn stand(m: Mat4, asset_key: Option<&str>) -> Mat4 {
    raised(m, asset_key.map_or(0.0, depth))
}

/// The other way round: where the middle of the base of an object at `m` is.
pub fn base_of(m: &Mat4, asset_key: Option<&str>) -> [f32; 3] {
    let m = raised(*m, -asset_key.map_or(0.0, depth));
    [m[12], m[13], m[14]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use eod_formats::compose_affine_mat4;

    #[test]
    fn a_big_or_tilted_object_is_raised_along_its_own_height() {
        let place = |turn: f32, size: f32| raised(compose_affine_mat4([1.0, 2.0, 3.0], [turn, 0.0, 0.0], [1.0, size, 1.0], [0.0; 3]), 0.5);
        let near = |m: Mat4, p: [f32; 3]| (0..3).all(|k| (m[12 + k] - p[k]).abs() < 1e-5);
        assert!(near(place(0.0, 1.0), [1.0, 2.5, 3.0]));
        assert!(near(place(0.0, 4.0), [1.0, 4.0, 3.0]));
        assert!(near(place(180.0, 1.0), [1.0, 1.5, 3.0]));
        assert_eq!(depth("univ/TRK/AFTON/graf_0x10"), 0.0);
    }
}
