//! Brushes, lines, plants and roads: what they change, what the game is sent, and one Undo step each.

use eod_core::{
    base_of, foliage_spots, road_corners, spline_spots, CoreTerrainBrush, CoreTerrainSculpt, LiveDeltaOp, NewPath, PathEdit, PathRef,
    StudioCommand, StudioState, TrackEditMode,
};
use eod_formats::{EntityLayer, GameMode, InitialGroundPlanePreset, RoadConformationMode, TerrainDeltaFile, TerrainSurface, TrackOrigin, WeatherPreset};

fn studio() -> (tempfile::TempDir, StudioState) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = StudioState::new();
    s.dispatch(StudioCommand::CreateProject {
        parent_dir: dir.path().to_path_buf(),
        project_name: "Ground".into(),
        description: String::new(),
        author: "t".into(),
        version: "1.0.0".into(),
        first_track_name: "Hill".into(),
        game_mode: GameMode::Racing,
        weather: WeatherPreset::BrightDay,
        origin: TrackOrigin::Blank { initial_ground_plane: InitialGroundPlanePreset::Km1 },
    })
    .unwrap();
    s.take_pending_deltas();
    (dir, s)
}

fn sculpt(tool: CoreTerrainSculpt, x: f32, strength: f32) -> StudioCommand {
    StudioCommand::SculptTerrainStroke { tool, x, z: 0.0, radius_m: 8.0, strength, falloff: 0.5, target_y: None, ramp_end: None, ground: vec![] }
}

fn height(t: &TerrainDeltaFile, x: f32, z: f32) -> f32 {
    let at = |v: f32| ((v + t.extent_m) / t.cell_m()).round() as usize;
    t.height_delta[at(z) * (t.grid_n as usize + 1) + at(x)]
}

fn groups(ops: &[LiveDeltaOp]) -> Vec<(String, usize)> {
    ops.iter()
        .filter_map(|op| match op {
            LiveDeltaOp::GroupSet { group, items, .. } => Some((group.clone(), items.len())),
            LiveDeltaOp::RibbonSet { group, .. } => Some((group.clone(), 1)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_stroke_sends_only_its_surroundings_and_undo_sends_them_back() {
    let (_dir, mut s) = studio();
    s.dispatch(StudioCommand::BeginGesture).unwrap();
    for i in 0..5 {
        s.dispatch(sculpt(CoreTerrainSculpt::Raise, i as f32 * 2.0, 1.0)).unwrap();
    }
    s.dispatch(StudioCommand::EndGesture { cancel: false }).unwrap();
    assert!(height(s.terrain().unwrap(), 4.0, 0.0) > 2.0);
    let sent = s.take_pending_deltas();
    let cells: u32 = sent.iter().map(|op| if let LiveDeltaOp::TerrainPatch { patch } = op { patch.w * patch.h } else { 0 }).sum();
    assert!(cells > 0 && cells < 5 * 24 * 24, "{cells} cells for a small stroke");

    s.dispatch(StudioCommand::Undo).unwrap();
    assert!(s.terrain().unwrap().is_untouched(), "one Undo takes the whole stroke back");
    let back = s.take_pending_deltas();
    let flat = back.iter().filter_map(|op| if let LiveDeltaOp::TerrainPatch { patch } = op { Some(&patch.heights) } else { None });
    let flat: Vec<f32> = flat.flatten().copied().collect();
    assert!(!flat.is_empty() && flat.iter().all(|h| *h == 0.0));
}

#[test]
fn flatten_and_ramp_shape_the_ground_one_sees() {
    let (_dir, mut s) = studio();
    // A track that slopes one in ten: the edit has to cancel that out.
    let own = |x: f32| x * 0.1;
    let area = eod_core::CellRect::brush(s.terrain().unwrap(), 0.0, 0.0, 6.0, None).unwrap();
    let wide = (area.x1 - area.x0 + 1) as usize;
    let ground: Vec<Option<f32>> = area.corners(s.terrain().unwrap().grid_n).enumerate().map(|(i, _)| Some(own((i % wide) as f32 + area.x0 as f32 - 512.0))).collect();
    let flat = StudioCommand::SculptTerrainStroke {
        tool: CoreTerrainSculpt::Flatten, x: 0.0, z: 0.0, radius_m: 6.0, strength: 1.0, falloff: 0.2, target_y: Some(2.0), ramp_end: None, ground,
    };
    s.dispatch(flat).unwrap();
    for x in [-3.0, 0.0, 3.0] {
        assert!((height(s.terrain().unwrap(), x, 0.0) + own(x) - 2.0).abs() < 1e-3);
    }
    let ramp = StudioCommand::SculptTerrainStroke {
        tool: CoreTerrainSculpt::Ramp, x: 100.0, z: 0.0, radius_m: 4.0, strength: 1.0, falloff: 0.0, target_y: Some(0.0),
        ramp_end: Some([140.0, 8.0, 0.0]), ground: vec![],
    };
    s.dispatch(ramp).unwrap();
    assert!((height(s.terrain().unwrap(), 120.0, 2.0) - 4.0).abs() < 1e-3);
    assert_eq!(height(s.terrain().unwrap(), 120.0, 9.0), 0.0);
}

#[test]
fn paint_has_real_opacity_and_projects_keep_it() {
    let (dir, mut s) = studio();
    let paint = |layer_index, opacity| StudioCommand::PaintTerrainStroke {
        brush: CoreTerrainBrush::Circle, layer_index, x: 0.0, z: 0.0, radius_m: 5.0, opacity, falloff: 0.0, smooth_size: 3,
    };
    s.dispatch(paint(1, 0.4)).unwrap();
    let t = s.terrain().unwrap();
    let mid = (512 * t.grid_n + 512) as usize;
    assert_eq!((t.surface_override[mid], t.paint_strength[mid]), (TerrainSurface::Sand.to_code(), 102));
    s.dispatch(paint(1, 0.4)).unwrap();
    assert_eq!(s.terrain().unwrap().paint_strength[mid], 102, "painting again at the same opacity adds nothing");
    s.dispatch(StudioCommand::SaveProject).unwrap();
    let mut again = StudioState::new();
    again.dispatch(StudioCommand::OpenProject { bundle_dir: s.bundle_dir().unwrap().to_path_buf() }).unwrap();
    assert_eq!(again.terrain(), s.terrain());
    // Layer 0 is the track's own ground: it takes paint off.
    s.dispatch(paint(0, 1.0)).unwrap();
    assert_eq!(s.terrain().unwrap().painted_cell_count(), 0);
    drop(dir);
}

#[test]
fn plants_stand_on_the_ground_keep_apart_and_travel_by_neighbourhood() {
    let (_dir, mut s) = studio();
    let paint = |seed: u64, slope: f32| {
        let ground = foliage_spots(200.0, 10.0, 10.0, 2.0, seed).iter().map(|p| Some([p.x * 0.01, slope])).collect();
        StudioCommand::PaintFoliageStroke {
            asset_key: "univ/TRK/AFTON/graf_0x10".into(), x: 200.0, z: 10.0, radius_m: 10.0, density: 2.0, seed, max_slope_deg: 30.0,
            min_scale: 0.8, max_scale: 1.2, ground, spacing: None,
        }
    };
    s.dispatch(paint(1, 45.0)).unwrap();
    assert!(s.foliage().instances.is_empty(), "too steep");
    for seed in 1..60 {
        s.dispatch(paint(seed, 5.0)).unwrap();
    }
    let all = s.foliage().instances.clone();
    assert!(all.len() > 5 && all.len() < 40, "{} plants: a resting brush must stop", all.len());
    for (i, a) in all.iter().enumerate() {
        assert!((a.pos[1] - a.pos[0] * 0.01).abs() < 1e-4);
        assert!(all[..i].iter().all(|b| (a.pos[0] - b.pos[0]).hypot(a.pos[2] - b.pos[2]) > 2.9));
    }
    assert!(groups(&s.take_pending_deltas()).iter().all(|(g, _)| g.starts_with("foliage/")));
    s.dispatch(StudioCommand::EraseFoliageStroke { x: 200.0, z: 10.0, radius_m: 20.0 }).unwrap();
    assert!(s.foliage().instances.is_empty());
    let sent = groups(&s.take_pending_deltas());
    assert!(!sent.is_empty() && sent.iter().all(|(_, n)| *n == 0), "emptied places are cleared: {sent:?}");
}

#[test]
fn lines_are_drawn_bent_and_undone_point_by_point() {
    let (_dir, mut s) = studio();
    let like = NewPath::Decal { name: "Line".into(), width_m: 1.0, material_key: None };
    s.dispatch(StudioCommand::StartPath { path: like.clone(), pos: [0.0; 3] }).unwrap();
    let path = s.newest_path(&like).unwrap();
    assert!(groups(&s.take_pending_deltas()).is_empty(), "one point is not a line yet");
    let edit = |change| StudioCommand::EditPath { path, change };
    s.dispatch(edit(PathEdit::Add { pos: [10.0, 0.0, 0.0], after: None })).unwrap();
    s.dispatch(edit(PathEdit::Add { pos: [5.0, 0.0, 3.0], after: Some(0) })).unwrap();
    assert_eq!(s.path_points(path).unwrap().0[1], [5.0, 0.0, 3.0]);
    assert_eq!(groups(&s.take_pending_deltas()).len(), 2);
    // The ground moves under it, so it is laid again.
    s.dispatch(sculpt(CoreTerrainSculpt::Raise, 5.0, 2.0)).unwrap();
    assert_eq!(groups(&s.take_pending_deltas()), [(format!("decal/{}", 1), 1)]);
    s.dispatch(sculpt(CoreTerrainSculpt::Raise, 300.0, 2.0)).unwrap();
    assert!(groups(&s.take_pending_deltas()).is_empty(), "far away ground does not matter");
    s.dispatch(StudioCommand::DeletePath { path }).unwrap();
    assert_eq!(groups(&s.take_pending_deltas()), [("decal/1".to_string(), 0)]);
    s.dispatch(StudioCommand::Undo).unwrap();
    assert_eq!(s.path_points(path).unwrap().0.len(), 3);
}

#[test]
fn start_line_and_checkpoints_stay_at_their_place_when_points_come_and_go() {
    let (_dir, mut s) = studio();
    s.dispatch(StudioCommand::StartPath { path: NewPath::MainRoute, pos: [0.0; 3] }).unwrap();
    let edit = |change| StudioCommand::EditPath { path: PathRef::MainRoute, change };
    for i in 1..6 {
        s.dispatch(edit(PathEdit::Add { pos: [i as f32 * 10.0, 0.0, 0.0], after: None })).unwrap();
    }
    s.dispatch(StudioCommand::SetNavStartAndPit { start_sector_index: Some(3), pit_point: None }).unwrap();
    s.dispatch(StudioCommand::ToggleNavCheckpoint { index: 4 }).unwrap();
    s.dispatch(edit(PathEdit::Add { pos: [5.0, 0.0, 0.0], after: Some(0) })).unwrap();
    assert_eq!((s.navigation().start_sector_index, &s.navigation().checkpoints[..]), (4, &[5][..]));
    s.dispatch(edit(PathEdit::Remove { index: 5 })).unwrap();
    assert_eq!((s.navigation().start_sector_index, s.navigation().checkpoints.len()), (4, 0));
    s.dispatch(edit(PathEdit::Reverse)).unwrap();
    assert_eq!(s.navigation().main_route.points[s.navigation().start_sector_index].pos[0], 30.0);
    s.dispatch(edit(PathEdit::SetWidth { width_m: 20.0, outer_m: Some(10.0), index: None })).unwrap();
    assert!(s.navigation().main_route.points.iter().all(|p| p.outer_half_width_m >= p.race_half_width_m));
}

#[test]
fn roads_cut_and_fill_and_objects_line_up_beside_them() {
    let (_dir, mut s) = studio();
    let like = NewPath::Spline { name: "Pass".into(), width_m: 8.0, conformation: RoadConformationMode::CutAndFill, road: true };
    s.dispatch(StudioCommand::StartPath { path: like, pos: [-30.0, 5.0, 100.0] }).unwrap();
    s.dispatch(StudioCommand::EditPath { path: PathRef::Spline { id: 1 }, change: PathEdit::Add { pos: [30.0, 5.0, 100.0], after: None } }).unwrap();
    let road = s.splines().splines[0].clone();
    // The ground is 3 m high there, so the road needs 2 m more.
    let ground: Vec<Option<f32>> = road_corners(s.terrain().unwrap(), &road).iter().map(|_| Some(3.0)).collect();
    s.dispatch(StudioCommand::FitGroundToSpline { spline_id: 1, ground }).unwrap();
    assert!((height(s.terrain().unwrap(), 0.0, 103.0) - 2.0).abs() < 1e-3);
    assert_eq!(height(s.terrain().unwrap(), 0.0, 120.0), 0.0);

    let spots = spline_spots(&road, 10.0, 6.0);
    assert_eq!(spots.len(), 7);
    // Travel is along +X, so right is -Z.
    assert!(spots.iter().all(|(p, yaw)| (p[2] - 94.0).abs() < 1e-3 && (yaw - 90.0).abs() < 1e-2), "{spots:?}");
    let ground = vec![Some(1.5); 7];
    s.dispatch(StudioCommand::PlaceObjectsAlongSpline {
        spline_id: 1, asset_key: "univ/RES/RACE/cone.mod".into(), spacing_m: 10.0, lateral_offset_m: 6.0, layer: EntityLayer::Permanent, ground,
    }).unwrap();
    assert!(s.scene().unwrap().entities.iter().all(|e| (base_of(&e.transform, e.asset_key.as_deref())[1] - 1.5).abs() < 1e-4));
}

#[test]
fn negative_ground_tools_refuse_nonsense_without_leaving_an_undo_step() {
    let (_dir, mut s) = studio();
    s.dispatch(StudioCommand::SetTrackEditMode { mode: TrackEditMode::Navigation }).unwrap();
    s.take_pending_deltas();
    let had = s.can_undo();
    let bad = [
        StudioCommand::EditPath { path: PathRef::Decal { id: 9 }, change: PathEdit::Remove { index: 0 } },
        StudioCommand::EditPath { path: PathRef::MainRoute, change: PathEdit::Move { index: 0, pos: [0.0; 3] } },
        StudioCommand::EditPath { path: PathRef::MainRoute, change: PathEdit::Add { pos: [f32::NAN, 0.0, 0.0], after: None } },
        StudioCommand::EditPath { path: PathRef::AltRoute { index: 3 }, change: PathEdit::Reverse },
        StudioCommand::StartPath { path: NewPath::Decal { name: "x".into(), width_m: 0.0, material_key: None }, pos: [0.0; 3] },
        StudioCommand::DeletePath { path: PathRef::Spline { id: 1 } },
        StudioCommand::ToggleNavCheckpoint { index: 0 },
        StudioCommand::DeleteNavObstacle { obstacle_id: 5 },
        StudioCommand::SetFoliageHeights { heights: vec![(0, 1.0)] },
        StudioCommand::FitGroundToSpline { spline_id: 1, ground: vec![] },
        sculpt(CoreTerrainSculpt::Raise, 9.0e5, 1.0),
        StudioCommand::SculptTerrainStroke {
            tool: CoreTerrainSculpt::Flatten, x: 0.0, z: 0.0, radius_m: 5.0, strength: 1.0, falloff: 0.5, target_y: None, ramp_end: None,
            ground: vec![Some(1.0); 3],
        },
    ];
    for command in bad {
        let shown = format!("{command:?}");
        assert!(s.dispatch(command).is_err(), "accepted {shown}");
        assert!(s.take_pending_deltas().is_empty(), "{shown} was sent to the game");
    }
    assert_eq!(s.can_undo(), had);
}
