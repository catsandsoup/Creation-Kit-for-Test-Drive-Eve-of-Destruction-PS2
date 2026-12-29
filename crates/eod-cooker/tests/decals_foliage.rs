use eod_cooker::{
    cook_decal_container, cook_decal_strip_mesh, scatter_foliage_stroke, DecalCookError,
    FoliageCookError,
};
use eod_formats::{TerrainDecal, TerrainDeltaFile};
use std::time::Instant;

#[test]
fn decals_priority_sort_bend_cook_under_50ms() {
    let d_low = TerrainDecal {
        id: 1,
        name: "Road Line".into(),
        group: Some("Road Markings".into()),
        priority: 1,
        material_key: Some("mtrl::asphalt_line".into()),
        position: [0.0, 0.0, 0.0],
        yaw_deg: 0.0,
        width_m: 1.5,
        bend_points: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 2.0], [20.0, 0.0, 6.0]],
        visible: true,
    };
    let d_high = TerrainDecal {
        id: 2,
        name: "Skid Marks".into(),
        group: Some("Tire Marks".into()),
        priority: 5,
        material_key: Some("mtrl::skid".into()),
        position: [0.0, 0.0, 0.0],
        yaw_deg: 0.0,
        width_m: 2.0,
        bend_points: vec![[5.0, 0.0, 0.0], [15.0, 0.0, 0.0]],
        visible: true,
    };

    let t0 = Instant::now();
    let cooked = cook_decal_container(&[d_high, d_low]).unwrap();
    let ms = t0.elapsed().as_secs_f32() * 1000.0;

    assert_eq!(cooked.len(), 2);
    assert_eq!(cooked[0].decal_id, 1);
    assert_eq!(cooked[1].decal_id, 2);
    assert_eq!(cooked[0].vertices.len(), 6);
    assert_eq!(cooked[0].indices.len(), 12);
    assert!(ms < 50.0, "decal cook took {ms:.2}ms");
}

#[test]
fn negative_decals_reject_degenerate_and_zero_width() {
    let empty = TerrainDecal {
        id: 1,
        name: "Empty".into(),
        group: None,
        priority: 0,
        material_key: None,
        position: [0.0; 3],
        yaw_deg: 0.0,
        width_m: 2.0,
        bend_points: vec![[0.0; 3]],
        visible: true,
    };
    assert_eq!(cook_decal_strip_mesh(&empty), Err(DecalCookError::TooFewBendPoints));

    let zero_len = TerrainDecal {
        bend_points: vec![[1.0, 0.0, 1.0], [1.0, 0.0, 1.0]],
        ..empty
    };
    assert_eq!(cook_decal_strip_mesh(&zero_len), Err(DecalCookError::DegenerateSegment));
}

#[test]
fn foliage_deterministic_scatter_respects_road_mask_and_slope_under_50ms() {
    let terrain = TerrainDeltaFile::empty(64, 200.0);
    let road = [([0.0f32, 0.0], 8.0f32)];

    let t0 = Instant::now();
    let a = scatter_foliage_stroke("obj::pine", 0.0, 0.0, 30.0, 1.5, 1337, 30.0, 0.8, 1.4, Some(&terrain), &road).unwrap();
    let b = scatter_foliage_stroke("obj::pine", 0.0, 0.0, 30.0, 1.5, 1337, 30.0, 0.8, 1.4, Some(&terrain), &road).unwrap();
    let ms = t0.elapsed().as_secs_f32() * 1000.0;

    assert_eq!(a, b, "scatter must be 100% deterministic for same seed");
    assert!(!a.is_empty());
    assert!(a.iter().all(|inst| (inst.pos[0].hypot(inst.pos[2])) >= 8.0), "road avoidance mask violated");
    assert!(ms < 50.0, "foliage scatter took {ms:.2}ms");
}

#[test]
fn negative_foliage_rejects_invalid_density_and_radius() {
    assert!(matches!(
        scatter_foliage_stroke("obj::pine", 0.0, 0.0, -5.0, 1.0, 1, 30.0, 0.8, 1.2, None, &[]),
        Err(FoliageCookError::InvalidParam(_))
    ));
    assert!(matches!(
        scatter_foliage_stroke("obj::pine", 0.0, 0.0, 10.0, 0.0, 1, 30.0, 0.8, 1.2, None, &[]),
        Err(FoliageCookError::InvalidParam(_))
    ));
}
