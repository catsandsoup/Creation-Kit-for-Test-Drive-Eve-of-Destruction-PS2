use eod_cooker::{
    bend_mesh_along_spline, build_nav_sectors, cook_road_conformation, place_objects_along_spline,
    run_track_check, NavCookError, SplineCookError,
};
use eod_formats::{
    GenericSpline, NavRoute, NavSplinePoint, NavigationFile, RoadConformationMode,
    TerrainDeltaFile,
};
use std::time::Instant;

#[test]
fn nav_sectors_and_track_check_run_under_150ms() {
    let route = NavRoute {
        id: "main".into(),
        name: "Main".into(),
        closed: true,
        points: vec![
            NavSplinePoint { pos: [0.0, 0.0, 0.0], race_half_width_m: 8.0, outer_half_width_m: 12.0 },
            NavSplinePoint { pos: [80.0, 0.0, 0.0], race_half_width_m: 8.0, outer_half_width_m: 12.0 },
            NavSplinePoint { pos: [80.0, 0.0, 80.0], race_half_width_m: 8.0, outer_half_width_m: 12.0 },
            NavSplinePoint { pos: [0.0, 0.0, 80.0], race_half_width_m: 8.0, outer_half_width_m: 12.0 },
        ],
    };
    let mut nav = NavigationFile::default();
    nav.main_route = route;
    nav.checkpoints = vec![0, 1, 2, 3];
    nav.pit_point = Some([-15.0, 0.0, 0.0]);

    let t0 = Instant::now();
    let sectors = build_nav_sectors(&nav.main_route, 20.0).unwrap();
    let issues = run_track_check(&nav);
    let ms = t0.elapsed().as_secs_f32() * 1000.0;

    assert!(sectors.len() >= 16);
    assert!(issues.is_empty(), "expected clean Track Check, got {issues:?}");
    assert!(ms < 150.0, "nav sector rebuild + Track Check took {ms:.2}ms");
}

#[test]
fn negative_nav_reports_sharp_hairpin_and_rejects_degenerate() {
    let empty_route = NavRoute {
        id: "main".into(),
        name: "Main".into(),
        closed: true,
        points: vec![],
    };
    assert_eq!(build_nav_sectors(&empty_route, 20.0), Err(NavCookError::TooFewPoints));

    // Hairpin >135 deg must report NAV_SHARP_CORNER warning without panicking.
    let mut nav = NavigationFile::default();
    nav.main_route.points = vec![
        NavSplinePoint { pos: [0.0, 0.0, 0.0], race_half_width_m: 6.0, outer_half_width_m: 10.0 },
        NavSplinePoint { pos: [50.0, 0.0, 0.0], race_half_width_m: 6.0, outer_half_width_m: 10.0 },
        NavSplinePoint { pos: [10.0, 0.0, 2.0], race_half_width_m: 6.0, outer_half_width_m: 10.0 },
    ];
    let issues = run_track_check(&nav);
    assert!(issues.iter().any(|i| i.code == "NAV_SHARP_CORNER"));
}

#[test]
fn spline_conformation_object_placer_and_bend_under_150ms() {
    let mut terrain = TerrainDeltaFile::empty(64, 200.0);
    let tunnel = GenericSpline {
        road: true,
        material_key: None,
        id: 1,
        name: "Mountain Tunnel".into(),
        closed: false,
        width_m: 12.0,
        conformation: RoadConformationMode::Tunnel,
        points: vec![[0.0, 0.0, 0.0], [30.0, 2.0, 0.0], [60.0, 0.0, 10.0]],
    };

    let t0 = Instant::now();
    let road = cook_road_conformation(&tunnel, Some(&mut terrain)).unwrap();
    let placed = place_objects_along_spline(&tunnel, 10.0, 6.5).unwrap();
    let bent = bend_mesh_along_spline(&tunnel, &[[-1.0, 0.0, 0.0], [1.0, 0.0, 30.0], [0.0, 2.0, 55.0]]).unwrap();
    let ms = t0.elapsed().as_secs_f32() * 1000.0;

    assert_eq!(road.vertices.len(), 6);
    assert!(road.tunnel_holes_punched > 0);
    assert!(placed.len() >= 5);
    assert_eq!(bent.len(), 3);
    assert!(ms < 150.0, "spline conformation + placer + bend took {ms:.2}ms");
}

#[test]
fn negative_spline_rejects_zero_length_and_invalid_spacing() {
    let degen = GenericSpline {
        road: true,
        material_key: None,
        id: 1,
        name: "Bad".into(),
        closed: false,
        width_m: 10.0,
        conformation: RoadConformationMode::Bridge,
        points: vec![[5.0, 0.0, 5.0], [5.0, 0.0, 5.0]],
    };
    assert_eq!(cook_road_conformation(&degen, None), Err(SplineCookError::DegenerateSegment));
    assert_eq!(place_objects_along_spline(&degen, 0.0, 0.0), Err(SplineCookError::InvalidParam));
}
