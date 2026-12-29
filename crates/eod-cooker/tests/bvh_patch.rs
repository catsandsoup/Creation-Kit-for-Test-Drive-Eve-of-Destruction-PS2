use eod_cooker::{box_triangles, cook_local_bvh_patch, BvhCookError};
use eod_formats::compose_affine_mat4;
use std::time::Instant;

#[test]
fn local_bvh_patch_cooks_under_2ms_with_skew() {
    // 2x3x2m shed box with non-uniform scale + XY skew/shear.
    let tris = box_triangles([1.0, 1.5, 1.0]);
    let transform = compose_affine_mat4([20.0, 1.5, -10.0], [0.0, 30.0, 0.0], [2.0, 1.0, 1.5], [0.4, 0.0, 0.0]);

    let start = Instant::now();
    let patch = cook_local_bvh_patch(42, &tris, &transform).expect("cook skewed shed BVH");
    let elapsed_us = start.elapsed().as_micros();

    assert_eq!(patch.entity_id, 42);
    assert_eq!(patch.triangles.len(), 12);
    assert!(patch.nodes.len() >= 3);
    assert!(patch.world_bounds.min[0] < 20.0 && patch.world_bounds.max[0] > 20.0);
    // Strict <2ms budget (in practice <100 µs).
    assert!(
        elapsed_us < 2000,
        "local BVH patch took {elapsed_us}µs (budget <2000µs)"
    );
}

#[test]
fn negative_bvh_patch_rejects_degenerate_and_singular_transform() {
    let tris = box_triangles([1.0, 1.0, 1.0]);
    let singular = [0.0f32; 16];
    assert_eq!(
        cook_local_bvh_patch(1, &tris, &singular),
        Err(BvhCookError::InvalidTransform)
    );

    let identity = eod_formats::MAT4_IDENTITY;
    assert_eq!(
        cook_local_bvh_patch(1, &[], &identity),
        Err(BvhCookError::DegenerateMesh)
    );

    let nan_tri = [[[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]];
    assert_eq!(
        cook_local_bvh_patch(1, &nan_tri, &identity),
        Err(BvhCookError::NonFiniteVertex)
    );
}
