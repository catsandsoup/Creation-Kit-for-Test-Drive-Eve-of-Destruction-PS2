use eod_core::{ActiveSceneSnapshot, SnappingSettings, TrackEditMode, ViewportTool, ViewportToolState};
use eod_viewport::{
    build_overlay_frame, snap_rotation_deg, snap_scale, snap_translation, FreecamPose,
};
use std::path::PathBuf;

fn sample_snapshot(tool: ViewportTool) -> ActiveSceneSnapshot {
    let mut viewport = ViewportToolState::default();
    viewport.tool = tool;
    viewport.ruler.points = vec![[0.0, 0.0, 5.0], [3.0, 0.0, 5.0]];
    ActiveSceneSnapshot {
        bundle_dir: PathBuf::from("/tmp/test.eodproj"),
        project_name: "Overlay Test".into(),
        active_track_id: "overlay_track1".into(),
        mode: TrackEditMode::SceneEdit,
        dirty: false,
        dirty_modes: Vec::new(),
        can_undo: false,
        can_redo: false,
        permanent_count: 0,
        chaos_count: 0,
        entities: Vec::new(),
        viewport,
        terrain: None,
        decal_count: 0,
        foliage_count: 0,
        nav_point_count: 0,
        nav_checkpoint_count: 0,
        nav_has_pit: false,
        spline_count: 0,
        paths: Vec::new(),
        nav: Default::default(),
    }
}

#[test]
fn freecam_fly_orbit_pan_dolly_and_overlay_projection() {
    let mut cam = FreecamPose {
        pos: [0.0, 5.0, -10.0],
        yaw: 0.0,
        pitch: 0.0,
        fov_deg: 60.0,
        move_speed: 10.0,
    };
    cam.apply_fly_input(1.0, 0.0, 0.0, 0.5, false);
    assert!((cam.pos[2] - (-5.0)).abs() < 1e-4);

    cam.apply_dolly(1.0);
    assert!((cam.pos[2] - (-4.0)).abs() < 1e-4);

    let ndc = cam
        .project_world_to_ndc([0.0, 5.0, 10.0], 16.0 / 9.0)
        .expect("point in front of camera should project");
    assert!(ndc[0].abs() < 1e-4);
    assert!(ndc[1].abs() < 1e-4);

    // The game draws the ruler line itself; the overlay adds its length.
    let snap = sample_snapshot(ViewportTool::Ruler);
    let overlay = build_overlay_frame(&snap, &cam, None, None, 16.0 / 9.0);
    assert!(overlay.lines.is_empty());
    assert_eq!(overlay.labels.len(), 1);
    assert_eq!(overlay.labels[0].text, "3.00 m");

    // Orbit around origin keeps distance constant.
    let pivot = [0.0, 0.0, 0.0];
    let dist_before = (cam.pos[0].powi(2) + cam.pos[1].powi(2) + cam.pos[2].powi(2)).sqrt();
    let corner = [4.0, 1.0, 10.0];
    cam.apply_orbit_delta(pivot, 0.5, -0.1);
    let dist_after = (cam.pos[0].powi(2) + cam.pos[1].powi(2) + cam.pos[2].powi(2)).sqrt();
    assert!((dist_before - dist_after).abs() < 1e-3);
    let mut turning = FreecamPose { pos: [0.0, 5.0, -10.0], ..cam.clone() };
    turning.yaw = 0.0;
    turning.pitch = 0.0;
    let before = turning.project_world_to_ndc(corner, 1.5).expect("in view");
    turning.apply_orbit_delta(corner, 0.5, -0.1);
    let after = turning.project_world_to_ndc(corner, 1.5).expect("in view");
    assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3, "the pivot jumped");

    // Snapping math (1.0m move, 15 deg rotate, 1.0 scale).
    let settings = SnappingSettings {
        enabled: true,
        ..SnappingSettings::default()
    };
    assert_eq!(snap_translation([1.4, -2.6, 0.49], &settings), [1.0, -3.0, 0.0]);
    assert_eq!(snap_rotation_deg([22.0, -8.0, 44.0], &settings), [15.0, -15.0, 45.0]);
    assert_eq!(snap_scale([1.6, 0.1, 2.4], &settings), [2.0, 0.05, 2.0]);
}

#[test]
fn negative_viewport_rejects_behind_camera_and_invalid_aspect() {
    let cam = FreecamPose {
        pos: [0.0, 5.0, 0.0],
        yaw: 0.0,
        pitch: 0.0,
        fov_deg: 60.0,
        move_speed: 10.0,
    };
    assert!(cam.project_world_to_ndc([0.0, 5.0, -5.0], 1.5).is_none());
    assert!(cam.project_world_to_ndc([0.0, 5.0, 5.0], 0.0).is_none());
    assert!(cam.project_world_to_ndc([0.0, 5.0, 5.0], f32::NAN).is_none());

    let snap = sample_snapshot(ViewportTool::Move);
    let bad_cam = FreecamPose {
        pos: [f32::NAN, 0.0, 0.0],
        ..FreecamPose::default()
    };
    let frame = build_overlay_frame(&snap, &bad_cam, None, None, 16.0 / 9.0);
    assert!(frame.lines.is_empty());
    assert!(frame.labels.is_empty());

    // Negative cursor raycast tests: NaN cursor or zero aspect must return None.
    assert!(cam.raycast_cursor_placement(f32::NAN, 0.0, 1.6, 0.0).is_none());
    assert!(cam.raycast_cursor_placement(0.0, 0.0, 0.0, 0.0).is_none());
}

#[test]
fn cursor_drop_raycast_ground_and_sky_fallback_and_visible_entity_gizmo() {
    let cam = FreecamPose {
        pos: [0.0, 10.0, -20.0],
        yaw: 0.0,
        pitch: -0.35,
        fov_deg: 60.0,
        move_speed: 24.0,
    };
    // Center cursor looking down hits ground y = 0.0 cleanly in front of camera.
    let ground_hit = cam
        .raycast_cursor_placement(0.0, 0.0, 16.0 / 9.0, 0.0)
        .expect("center downward ray hits ground");
    assert!((ground_hit[1] - 0.0).abs() < 1e-4);
    assert!(ground_hit[2] > cam.pos[2]);

    // Cursor aimed at the sky falls back to exactly 20 m ahead along the cursor ray (WF2 rule).
    let sky_cam = FreecamPose {
        pos: [0.0, 10.0, -20.0],
        yaw: 0.0,
        pitch: 0.5,
        fov_deg: 60.0,
        move_speed: 24.0,
    };
    let sky_hit = sky_cam
        .raycast_cursor_placement(0.0, 0.2, 16.0 / 9.0, 0.0)
        .expect("sky ray falls back to 20m");
    let dx = sky_hit[0] - sky_cam.pos[0];
    let dy = sky_hit[1] - sky_cam.pos[1];
    let dz = sky_hit[2] - sky_cam.pos[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    assert!((dist - 20.0).abs() < 1e-2);

    // Spawned entity at ground_hit produces a Move gizmo and nothing that hides it.
    let mut snap = sample_snapshot(ViewportTool::Move);
    let mut m = [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        ground_hit[0], ground_hit[1], ground_hit[2], 1.0,
    ];
    m[12] = ground_hit[0];
    let ent_json = serde_json::json!({
        "id": 7,
        "name": "Dropped Ramp",
        "kind": "asset_prop",
        "layer": "permanent",
        "transform": m,
        "visible": true,
        "frozen": false
    });
    snap.entities.push(serde_json::from_value(ent_json).unwrap());
    let overlay = build_overlay_frame(&snap, &cam, Some(7), None, 16.0 / 9.0);
    // Three arrows, each 8 short pieces the mouse can grab and 3 lines for its tip.
    // No stand-in box: the game outlines the real shape.
    assert_eq!(overlay.lines.len(), 3 * (8 + 3));
    let colors: std::collections::BTreeSet<String> = overlay.lines.iter().map(|l| format!("{:?}", l.color)).collect();
    assert_eq!(colors.len(), 3, "each arrow has its own color");
    assert!(overlay.labels.iter().all(|l| l.text != "Dropped Ramp"), "no name tag covers the selected object");
}
