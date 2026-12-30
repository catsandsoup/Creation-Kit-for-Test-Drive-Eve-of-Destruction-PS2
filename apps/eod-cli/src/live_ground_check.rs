//! `live-ground-check`: uses the ground tools on a running game the way a mouse would, and measures
//! the result in the game's world and picture.

use crate::live_edit_smoke::{run_live, Session};
use crate::live_car_check::on_picture;
use anyhow::{bail, ensure, Context, Result};
use eod_bridge::{game_view, ground_heights, CanvasOp, CanvasReply, CanvasTool, NavPick};
use eod_core::{handles, CoreTerrainBrush, CoreTerrainSculpt, GizmoSpace, NewPath, PathEdit, PathRef, StudioCommand, ViewportTool};
use eod_formats::{EntityKind, EntityLayer, write_png_thumbnail, DecodedTexture, RoadConformationMode};
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MID: (f32, f32) = (0.5, 0.5);
const PLANT: &str = "univ/TRK/HOMEBASE/graf_0x196918";

pub fn cmd_live_ground_check(args: &[String]) -> Result<()> {
    let photos = args.windows(2).find(|w| w[0] == "--photos").map(|w| PathBuf::from(&w[1]));
    run_live(args, |s, port| check(s, port, photos))
}

fn applied(reply: &CanvasReply, what: &str) -> Result<()> {
    if let Some(sync) = &reply.sync {
        ensure!(sync.failed_count == 0, "{what}: the game refused it: {:?}", sync.problems);
    }
    Ok(())
}

/// A press that rests on one spot for a while. Returns the slowest step.
fn stroke(s: &Session, at: (f32, f32), to: (f32, f32), steps: usize, what: &str) -> Result<Duration> {
    let pressed = s.canvas(CanvasOp::Press { u: at.0, v: at.1 })?;
    applied(&pressed, what)?;
    ensure!(pressed.tool_held, "{what}: the brush did not take hold");
    let mut slowest = Duration::ZERO;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let start = Instant::now();
        applied(&s.canvas(CanvasOp::ToolDrag { u: at.0 + (to.0 - at.0) * t, v: at.1 + (to.1 - at.1) * t })?, what)?;
        slowest = slowest.max(start.elapsed());
    }
    applied(&s.canvas(CanvasOp::EndDrag { cancel: false })?, what)?;
    Ok(slowest)
}

/// How different the middle of two pictures is, 0 to 255.
fn change(a: &DecodedTexture, b: &DecodedTexture) -> f32 {
    let (w, h) = (a.width as usize, a.height as usize);
    let mut sum = 0u64;
    let mut count = 0u64;
    for y in h * 45 / 100..h * 55 / 100 {
        for x in w * 45 / 100..w * 55 / 100 {
            let i = (y * w + x) * 4;
            sum += (0..3).map(|c| u64::from(a.rgba[i + c].abs_diff(b.rgba[i + c]))).sum::<u64>();
            count += 3;
        }
    }
    sum as f32 / count.max(1) as f32
}

struct Look<'a> {
    s: &'a Session,
    photos: Option<PathBuf>,
}

impl Look<'_> {
    /// A picture without brush rings or points in it.
    fn photo(&self, name: &str) -> Result<DecodedTexture> {
        self.s.canvas(CanvasOp::Use { tool: CanvasTool::None })?;
        self.s.canvas(CanvasOp::Leave)?;
        std::thread::sleep(Duration::from_millis(300));
        let photo = self.s.photo()?;
        if let Some(dir) = &self.photos {
            std::fs::create_dir_all(dir)?;
            write_png_thumbnail(&photo, photo.width, &dir.join(format!("{name}.png")))?;
        }
        Ok(photo)
    }
}

fn check(s: &mut Session, port: u16, photos: Option<PathBuf>) -> Result<serde_json::Value> {
    let spot = s.open_spot(port)?;
    s.look_at(port, spot)?;
    let height = |s: &Session| -> Result<f32> {
        let g = ground_heights(&s.link, &[[spot[0], spot[2]]], spot[1] + 40.0).map_err(anyhow::Error::msg)?;
        g.heights[0].context("no ground at the spot")
    };
    let before = height(s)?;
    let look = Look { s, photos: photos.clone() };
    let plain = look.photo("0_plain")?;
    let use_tool = |tool| s.canvas(CanvasOp::Use { tool });

    // Raise, and one Undo for the whole stroke.
    use_tool(sculpt(CoreTerrainSculpt::Raise, 7.0, 6.0))?;
    let raise_step = stroke(s, MID, MID, 14, "raising")?;
    let raised = height(s)? - before;
    ensure!(raised > 0.5, "raising moved the ground by {raised:.2} m");
    look.photo("1_raised")?;
    s.edit(StudioCommand::Undo)?;
    ensure!((height(s)? - before).abs() < 0.02, "one Undo must take the whole stroke back");

    // Paint shows in the picture, and Undo takes it off.
    use_tool(CanvasTool::Paint {
        brush: CoreTerrainBrush::Circle, layer_index: 1, radius_m: 5.0, opacity: 1.0, falloff: 0.2, smooth_size: 3,
    })?;
    let paint_step = stroke(s, MID, MID, 3, "painting")?;
    let painted = change(&plain, &look.photo("2_painted")?);
    ensure!(painted > 4.0, "painting changed the picture by only {painted:.1}");
    s.edit(StudioCommand::Undo)?;
    let cleaned = change(&plain, &look.photo("3_paint_undone")?);
    ensure!(cleaned < painted / 3.0, "Undo left paint behind ({cleaned:.1} of {painted:.1})");

    // A hole lets things fall through.
    use_tool(CanvasTool::Hole { radius_m: 4.0, punch: true })?;
    stroke(s, MID, MID, 2, "cutting a hole")?;
    let g = ground_heights(&s.link, &[[spot[0], spot[2]]], spot[1] + 40.0).map_err(anyhow::Error::msg)?;
    ensure!(g.heights[0].is_none_or(|h| h < before - 0.5), "the hole still has ground at {:?}", g.heights[0]);
    s.edit(StudioCommand::Undo)?;
    ensure!((height(s)? - before).abs() < 0.02, "Undo did not close the hole");

    // Plants stand on the ground.
    use_tool(CanvasTool::Plant {
        asset_keys: vec![PLANT.into()], radius_m: 6.0, density: 4.0, max_slope_deg: 40.0, min_scale: 0.1, max_scale: 0.15,
    })?;
    stroke(s, MID, MID, 10, "planting")?;
    let plants: Vec<[f32; 3]> = s.studio.lock().expect("studio lock").foliage().instances.iter().map(|i| i.pos).collect();
    ensure!(!plants.is_empty(), "nothing was planted");
    ensure!(plants.iter().all(|p| (p[1] - spot[1]).abs() < 2.0), "plants do not stand on the ground: {plants:?}");
    let planted = change(&plain, &look.photo("4_planted")?);
    s.edit(StudioCommand::Undo)?;

    // A marking and a road, drawn point by point.
    let line = NewPath::Decal { name: "Line".into(), width_m: 2.0, material_key: None };
    let marked = draw_line(s, line, &[(0.3, 0.5), (0.5, 0.5), (0.7, 0.5)])?;
    let marking = change(&plain, &look.photo("5_marking")?);
    ensure!(marking > 4.0, "the marking changed the picture by only {marking:.1}");
    s.edit(StudioCommand::DeletePath { path: marked })?;
    let gone = change(&plain, &look.photo("6_marking_deleted")?);
    ensure!(gone < marking / 3.0, "the deleted marking is still there ({gone:.1} of {marking:.1})");
    let road = NewPath::Spline { name: "Road".into(), width_m: 6.0, conformation: RoadConformationMode::CutAndFill, road: true };
    let road = draw_line(s, road, &[(0.3, 0.55), (0.5, 0.5), (0.7, 0.45)])?;
    let road_shown = change(&plain, &look.photo("7_road")?);
    ensure!(road_shown > 4.0, "the road changed the picture by only {road_shown:.1}");

    check_spline_tools(s, road)?;
    check_handles(s, spot)?;

    // The driving route with its start line.
    draw_line(s, NewPath::MainRoute, &[(0.25, 0.6), (0.4, 0.5), (0.6, 0.5), (0.75, 0.6)])?;
    use_tool(CanvasTool::Nav { pick: NavPick::StartLine })?;
    applied(&s.canvas(CanvasOp::Click { u: 0.6, v: 0.5, alt: false })?, "the start line")?;
    use_tool(CanvasTool::Nav { pick: NavPick::PitPoint })?;
    applied(&s.canvas(CanvasOp::Click { u: 0.5, v: 0.6, alt: false })?, "the pit point")?;
    let nav = s.studio.lock().expect("studio lock").navigation().clone();
    ensure!(nav.main_route.points.len() == 4 && nav.start_sector_index == 2, "the route is wrong: {nav:?}");
    ensure!(nav.pit_point.is_some(), "no pit point");

    // Ramps are built on release and lead from the first height to the last.
    s.edit(StudioCommand::DeletePath { path: PathRef::MainRoute })?;
    ensure!(s.canvas(CanvasOp::Press { u: 0.5, v: 0.02 }).is_ok(), "pressing on the sky must not fail");
    use_tool(CanvasTool::None)?;

    // Raised ground carries a car.
    use_tool(sculpt(CoreTerrainSculpt::Raise, 16.0, 10.0))?;
    stroke(s, MID, MID, 14, "raising a hill")?;
    use_tool(CanvasTool::None)?;
    let hill = height(s)?;
    // Soon after it lands: the spot may slope, so the car rolls off in the end.
    let rest = s.drop_car([spot[0], hill, spot[2]], 0.0, Duration::from_millis(700))? - before;
    ensure!(rest > 0.6 * (hill - before), "a car dropped on the {:.1} m hill fell to {rest:.2} m", hill - before);
    Ok(json!({
        "ok": true,
        "raised_m": raised,
        "hill_m": hill - before,
        "car_rests_m": rest,
        "raise_step_ms": raise_step.as_secs_f64() * 1000.0,
        "paint_step_ms": paint_step.as_secs_f64() * 1000.0,
        "plants": plants.len(),
        "picture_changes": {"paint": painted, "plants": planted, "marking": marking, "road": road_shown},
    }))
}

/// Objects along a spline stand on the ground, and the ground follows a road.
fn check_spline_tools(s: &Session, road: PathRef) -> Result<()> {
    let PathRef::Spline { id: spline_id } = road else { bail!("{road:?} is not a spline") };
    let count = || s.studio.lock().expect("studio lock").scene().map_or(0, |scene| scene.entities.len());
    let before = count();
    let along = CanvasOp::PlaceAlong {
        spline_id, asset_key: PLANT.into(), spacing_m: 4.0, lateral_offset_m: 5.0, layer: EntityLayer::Chaos,
    };
    applied(&s.canvas(along)?, "placing along a spline")?;
    ensure!(count() > before + 1, "only {} objects along the spline", count() - before);
    s.edit(StudioCommand::Undo)?;
    ensure!(count() == before, "one Undo must remove all of them");
    // Lift the middle of the road by 3 m; the ground under it has to come along.
    let middle = {
        let guard = s.studio.lock().expect("studio lock");
        guard.path_points(road).context("the road is gone")?.0[1]
    };
    let pos = [middle[0], middle[1] + 3.0, middle[2]];
    s.edit(StudioCommand::EditPath { path: road, change: PathEdit::Move { index: 1, pos } })?;
    applied(&s.canvas(CanvasOp::FitGround { spline_id })?, "fitting the ground")?;
    let ground = ground_heights(&s.link, &[[pos[0], pos[2]]], pos[1] + 20.0).map_err(anyhow::Error::msg)?.heights[0];
    let ground = ground.context("no ground under the road")?;
    ensure!((ground - pos[1]).abs() < 0.3, "the ground is at {ground:.2} m and the road at {:.2} m", pos[1]);
    s.edit(StudioCommand::Undo)?;
    s.edit(StudioCommand::Undo)?;
    s.edit(StudioCommand::DeletePath { path: road })?;
    Ok(())
}

/// Pulls the X, Y and Z arrows of an object: each moves it along its own direction only.
fn check_handles(s: &Session, spot: [f32; 3]) -> Result<()> {
    let mut transform = eod_formats::MAT4_IDENTITY;
    transform[12..15].copy_from_slice(&[spot[0], spot[1] + 0.5, spot[2]]);
    s.edit(StudioCommand::SpawnEntity {
        name: "Handle test".into(), kind: EntityKind::AssetProp, layer: EntityLayer::Chaos, asset_key: Some(PLANT.into()), transform,
    })?;
    s.edit(StudioCommand::SetViewportTool { tool: ViewportTool::Move })?;
    let now = || {
        let guard = s.studio.lock().expect("studio lock");
        let e = guard.scene().and_then(|scene| scene.entities.last()).expect("the new object");
        (e.id, e.transform)
    };
    let (id, _) = now();
    s.canvas(CanvasOp::Select { entity_id: Some(id) })?;
    for axis in 0..3 {
        let before = now().1;
        let view = game_view(&s.link).map_err(anyhow::Error::msg)?;
        let eye = view.eye.map(|c| c as f32);
        let arrow = handles(ViewportTool::Move, GizmoSpace::World, &before, eye).swap_remove(axis);
        let from = on_picture(&view, arrow.points[6]).context("the handle is not in the picture")?;
        let tip = on_picture(&view, arrow.points[8]).context("the handle is not in the picture")?;
        let grabbed = s.canvas(CanvasOp::Press { u: from.0, v: from.1 })?;
        ensure!(grabbed.grab_id == Some(id) && grabbed.handle == Some(axis), "pressing on handle {axis} took {:?}", grabbed.handle);
        let (u, v) = (from.0 + 2.0 * (tip.0 - from.0), from.1 + 2.0 * (tip.1 - from.1));
        s.canvas(CanvasOp::Drag { entity_id: id, u, v, on_ground: false, align: false })?;
        applied(&s.canvas(CanvasOp::EndDrag { cancel: false })?, "moving by a handle")?;
        let after = now().1;
        for k in 0..3 {
            let moved = after[12 + k] - before[12 + k];
            ensure!(if k == axis { moved > 0.2 } else { moved.abs() < 1e-3 }, "handle {axis} moved axis {k} by {moved:.2} m");
        }
    }
    s.edit(StudioCommand::DeleteEntity { entity_id: id })?;
    s.edit(StudioCommand::SetViewportTool { tool: ViewportTool::Select })?;
    Ok(())
}

fn sculpt(sculpt: CoreTerrainSculpt, radius_m: f32, strength: f32) -> CanvasTool {
    CanvasTool::Sculpt { sculpt, radius_m, strength, falloff: 0.35 }
}

fn draw_line(s: &Session, like: NewPath, clicks: &[(f32, f32)]) -> Result<PathRef> {
    s.canvas(CanvasOp::Use { tool: CanvasTool::Path { path: None, start: Some(like), drawing: false } })?;
    let mut path = None;
    for &(u, v) in clicks {
        let reply = s.canvas(CanvasOp::Click { u, v, alt: false })?;
        applied(&reply, "drawing a line")?;
        ensure!(reply.drawing, "the line stopped after a click");
        path = reply.path;
    }
    let path = path.context("no line was made")?;
    let points = s.studio.lock().expect("studio lock").path_points(path).map_or(0, |p| p.0.len());
    ensure!(points == clicks.len(), "{} clicks made {points} points", clicks.len());
    Ok(path)
}
