//! Tools that work directly on the ground in the picture: brushes, drawing lines, and placing the
//! parts of a race (`WF2-TERRAIN-01`, `WF2-FOLIAGE-01`, `WF2-DECALS-01`, `WF2-SPLINE-01`,
//! `WF2-NAV-01`). A whole stroke or drag is one Undo step.

use crate::canvas::{lock, send_edits, CanvasOp, CanvasReply, Inner};
use crate::tool_marks::ToolView;
use crate::world_query::{game_view, ground_heights, pick_ground, GameLink, GameView};
use eod_core::{
    foliage_spots, CellRect, CoreTerrainBrush, CoreTerrainSculpt, NewPath, PathEdit, PathRef, StudioCommand, StudioState,
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::Instant;

/// How near the cursor must be to a point or a line, as a part of the picture's height.
const NEAR: f32 = 0.022;
/// A step of a resting brush counts for at most this long, so a stutter leaves no spike.
const LONGEST_STEP_S: f32 = 0.1;
const FIRST_STEP_S: f32 = 1.0 / 30.0;
const MOST_DABS: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavPick {
    StartLine,
    Checkpoint,
    PitPoint,
    Obstacle,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum CanvasTool {
    /// The mouse picks and moves objects.
    #[default]
    None,
    Paint {
        brush: CoreTerrainBrush,
        layer_index: usize,
        radius_m: f32,
        opacity: f32,
        falloff: f32,
        smooth_size: u32,
    },
    /// `strength` is metres a second for Raise and Lower, and 0 to 1 for the others.
    Sculpt { sculpt: CoreTerrainSculpt, radius_m: f32, strength: f32, falloff: f32 },
    Hole { radius_m: f32, punch: bool },
    Plant { asset_keys: Vec<String>, radius_m: f32, density: f32, max_slope_deg: f32, min_scale: f32, max_scale: f32 },
    Unplant { radius_m: f32 },
    DropPlants { radius_m: f32 },
    /// Moves the points of `path`. With `start`, the next clicks draw a new line.
    Path {
        #[serde(default)]
        path: Option<PathRef>,
        #[serde(default)]
        start: Option<NewPath>,
        /// Clicks go on adding points to `path`.
        #[serde(default)]
        drawing: bool,
    },
    Nav { pick: NavPick },
}

impl CanvasTool {
    /// Radius of the brush, and the part of it that works at full strength.
    pub(crate) fn circle(&self) -> Option<(f32, f32)> {
        match self {
            Self::Paint { radius_m, falloff, .. } | Self::Sculpt { radius_m, falloff, .. } => Some((*radius_m, 1.0 - falloff)),
            Self::Hole { radius_m, .. } | Self::Plant { radius_m, .. } | Self::Unplant { radius_m } | Self::DropPlants { radius_m } => {
                Some((*radius_m, 1.0))
            }
            _ => None,
        }
    }
}

struct Stroke {
    from: [f32; 3],
    last: [f32; 3],
    at: Instant,
}

#[derive(Default)]
pub(crate) struct Tools {
    pub tool: CanvasTool,
    spot: Option<[f32; 3]>,
    eye: [f32; 3],
    stroke: Option<Stroke>,
    point: Option<usize>,
    /// The mouse holds the chosen point.
    holds_point: bool,
    /// An Undo step is open.
    gesture: bool,
    seed: u64,
}

impl Tools {
    pub(crate) fn view(&self) -> ToolView<'_> {
        let ramp = matches!(self.tool, CanvasTool::Sculpt { sculpt: CoreTerrainSculpt::Ramp, .. });
        let path = match &self.tool {
            CanvasTool::Path { path, .. } => *path,
            _ => None,
        };
        let from = self.stroke.as_ref().filter(|_| ramp).map(|s| s.from);
        ToolView { tool: &self.tool, spot: self.spot, path, point: self.point, from, eye: self.eye }
    }
}

type Studio = Mutex<StudioState>;

fn run(studio: &Studio, command: StudioCommand) -> Result<(), String> {
    lock(studio)?.dispatch(command).map(|_| ()).map_err(|e| e.to_string())
}

/// Where a place lands on the picture, or `None` behind the camera.
pub(crate) fn on_picture(view: &GameView, p: &[f32; 3]) -> Option<(f32, f32)> {
    let dot = |r: &[f64; 4]| r[0] * f64::from(p[0]) + r[1] * f64::from(p[1]) + r[2] * f64::from(p[2]) + r[3];
    let depth = dot(&view.w);
    (depth > 0.01).then(|| ((dot(&view.u) / depth) as f32, (dot(&view.v) / depth) as f32))
}

/// Which of `points` is under the cursor, and how far off it is on the picture.
fn nearest(view: &GameView, points: impl Iterator<Item = [f32; 3]>, u: f32, v: f32) -> Option<(usize, f32)> {
    let wide = 16.0 / 9.0;
    points
        .enumerate()
        .filter_map(|(i, p)| on_picture(view, &p).map(|(pu, pv)| (i, ((pu - u) * wide).hypot(pv - v))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

impl Inner {
    /// Handles `op` when a tool is active. `None` leaves it to picking and moving objects.
    pub(crate) fn run_tool(&mut self, op: &CanvasOp, studio: &Studio, link: &GameLink) -> Result<Option<CanvasReply>, String> {
        if let CanvasOp::Use { tool } = op {
            if *tool == self.tools.tool {
                return Ok(Some(self.tool_reply()));
            }
            self.finish(studio, link, true)?;
            let same_line = matches!((&self.tools.tool, tool), (CanvasTool::Path { path: a, .. }, CanvasTool::Path { path: b, .. }) if a == b);
            if !same_line {
                self.tools.point = None;
            }
            self.tools.tool = tool.clone();
            self.draw(studio, link)?;
            return Ok(Some(self.tool_reply()));
        }
        if self.tools.tool == CanvasTool::None {
            return Ok(None);
        }
        let mut sync = None;
        match *op {
            CanvasOp::Hover { u, v } => self.tools.spot = pick_ground(link, u, v)?,
            CanvasOp::Leave => self.tools.spot = None,
            CanvasOp::Press { u, v } => sync = self.press(studio, link, u, v)?,
            CanvasOp::ToolDrag { u, v } => sync = self.pull(studio, link, u, v)?,
            CanvasOp::Click { u, v, alt } => {
                self.click_tool(studio, link, u, v, alt)?;
                sync = Some(send_edits(studio, link)?);
            }
            CanvasOp::EndDrag { cancel } => sync = Some(self.finish(studio, link, cancel)?),
            CanvasOp::DeletePoint => {
                if let (CanvasTool::Path { path: Some(path), .. }, Some(index)) = (&self.tools.tool, self.tools.point.take()) {
                    run(studio, StudioCommand::EditPath { path: *path, change: PathEdit::Remove { index } })?;
                    sync = Some(send_edits(studio, link)?);
                }
            }
            _ => return Ok(None),
        }
        if let Ok(view) = game_view(link) {
            self.tools.eye = view.eye.map(|c| c as f32);
        }
        self.draw(studio, link)?;
        Ok(Some(CanvasReply { sync, ..self.tool_reply() }))
    }

    fn tool_reply(&self) -> CanvasReply {
        let (path, drawing) = match &self.tools.tool {
            CanvasTool::Path { path, drawing, start } => (*path, *drawing || start.is_some()),
            _ => (None, false),
        };
        let tool_held = self.tools.stroke.is_some() || self.tools.holds_point;
        CanvasReply { pos: self.tools.spot, tool_held, path, point: self.tools.point, drawing, ..Default::default() }
    }

    fn press(&mut self, studio: &Studio, link: &GameLink, u: f32, v: f32) -> Result<Option<crate::live_sync::DeltaSyncReport>, String> {
        self.tools.spot = pick_ground(link, u, v)?;
        if let CanvasTool::Path { path: Some(path), .. } = self.tools.tool {
            let points = lock(studio)?.path_points(path).map(|(p, _)| p).unwrap_or_default();
            let hit = nearest(&game_view(link)?, points.into_iter(), u, v).filter(|(_, off)| *off < NEAR);
            if let Some((i, _)) = hit {
                self.tools.point = Some(i);
                self.tools.holds_point = true;
            }
            return Ok(None);
        }
        let (Some(spot), Some(_)) = (self.tools.spot, self.tools.tool.circle()) else { return Ok(None) };
        run(studio, StudioCommand::BeginGesture)?;
        self.tools.gesture = true;
        self.tools.stroke = Some(Stroke { from: spot, last: spot, at: Instant::now() });
        self.dabs(studio, link, vec![spot], FIRST_STEP_S)?;
        send_edits(studio, link).map(Some)
    }

    /// The mouse moved with the button down, or rests with it down.
    fn pull(&mut self, studio: &Studio, link: &GameLink, u: f32, v: f32) -> Result<Option<crate::live_sync::DeltaSyncReport>, String> {
        let Some(spot) = pick_ground(link, u, v)? else { return Ok(None) };
        self.tools.spot = Some(spot);
        if let (true, Some(index), CanvasTool::Path { path: Some(path), .. }) = (self.tools.holds_point, self.tools.point, &self.tools.tool) {
            let path = *path;
            if !self.tools.gesture {
                run(studio, StudioCommand::BeginGesture)?;
                self.tools.gesture = true;
            }
            run(studio, StudioCommand::EditPath { path, change: PathEdit::Move { index, pos: spot } })?;
            return send_edits(studio, link).map(Some);
        }
        let Some(stroke) = &mut self.tools.stroke else { return Ok(None) };
        let dt = stroke.at.elapsed().as_secs_f32().min(LONGEST_STEP_S);
        stroke.at = Instant::now();
        let last = std::mem::replace(&mut stroke.last, spot);
        // Dabs in between, so that a fast hand leaves no gaps.
        let radius = self.tools.tool.circle().map_or(1.0, |c| c.0);
        let far = (spot[0] - last[0]).hypot(spot[2] - last[2]);
        let count = ((far / (0.35 * radius)).ceil() as usize).clamp(1, MOST_DABS);
        let dabs = (1..=count).map(|i| [0, 1, 2].map(|k| last[k] + (spot[k] - last[k]) * i as f32 / count as f32)).collect();
        self.dabs(studio, link, dabs, dt)?;
        send_edits(studio, link).map(Some)
    }

    fn dabs(&mut self, studio: &Studio, link: &GameLink, dabs: Vec<[f32; 3]>, dt: f32) -> Result<(), String> {
        let share = dt / dabs.len() as f32;
        for p in dabs {
            let [x, y, z] = p;
            let command = match self.tools.tool.clone() {
                CanvasTool::Paint { brush, layer_index, radius_m, opacity, falloff, smooth_size } => {
                    StudioCommand::PaintTerrainStroke { brush, layer_index, x, z, radius_m, opacity, falloff, smooth_size }
                }
                CanvasTool::Sculpt { sculpt: CoreTerrainSculpt::Ramp, .. } => continue,
                CanvasTool::Sculpt { sculpt, radius_m, strength, falloff } => {
                    let level = matches!(sculpt, CoreTerrainSculpt::Smooth | CoreTerrainSculpt::Flatten);
                    let from = self.tools.stroke.as_ref().map_or(y, |s| s.from[1]);
                    StudioCommand::SculptTerrainStroke {
                        tool: sculpt,
                        x,
                        z,
                        radius_m,
                        strength: if level { 1.0 - (-8.0 * strength * share).exp() } else { strength * share },
                        falloff,
                        target_y: (sculpt == CoreTerrainSculpt::Flatten).then_some(from),
                        ramp_end: None,
                        ground: if level { corner_heights(studio, link, p, radius_m, None)? } else { Vec::new() },
                    }
                }
                CanvasTool::Hole { radius_m, punch } => StudioCommand::SetTerrainHole { x, z, radius_m, punch_hole: punch },
                CanvasTool::Plant { asset_keys, radius_m, density, max_slope_deg, min_scale, max_scale } => {
                    self.tools.seed = self.tools.seed.wrapping_add(1);
                    let seed = self.tools.seed;
                    // Enough tries to fill the circle while the brush rests, but only a few at a time.
                    let few = (density * share * 6.0).max(density * 0.02);
                    let spots: Vec<[f32; 2]> = foliage_spots(x, z, radius_m, few, seed).iter().map(|s| [s.x, s.z]).collect();
                    let found = ground_heights(link, &spots, y + radius_m + 10.0)?;
                    let ground = found.heights.iter().zip(&found.normals);
                    let ground = ground.map(|(h, n)| h.zip(*n).map(|(h, n)| [h, n[1].clamp(-1.0, 1.0).acos().to_degrees()]));
                    let key = asset_keys.get(seed as usize % asset_keys.len().max(1)).cloned();
                    let asset_key = key.ok_or("Choose what to plant in the Asset Library first")?;
                    let spacing = Some(density);
                    StudioCommand::PaintFoliageStroke {
                        asset_key, x, z, radius_m, density: few, seed, max_slope_deg, min_scale, max_scale, ground: ground.collect(), spacing,
                    }
                }
                CanvasTool::Unplant { radius_m } => StudioCommand::EraseFoliageStroke { x, z, radius_m },
                CanvasTool::DropPlants { radius_m } => {
                    let under: Vec<(usize, [f32; 3])> = {
                        let guard = lock(studio)?;
                        let all = guard.foliage().instances.iter().enumerate();
                        all.filter(|(_, i)| (i.pos[0] - x).hypot(i.pos[2] - z) <= radius_m).map(|(n, i)| (n, i.pos)).collect()
                    };
                    let spots: Vec<[f32; 2]> = under.iter().map(|(_, q)| [q[0], q[2]]).collect();
                    let found = ground_heights(link, &spots, y + radius_m + 10.0)?;
                    let moved = under.iter().zip(&found.heights).filter_map(|((n, q), h)| h.filter(|h| (h - q[1]).abs() > 0.01).map(|h| (*n, h)));
                    let heights: Vec<(usize, f32)> = moved.collect();
                    if heights.is_empty() {
                        continue;
                    }
                    StudioCommand::SetFoliageHeights { heights }
                }
                CanvasTool::None | CanvasTool::Path { .. } | CanvasTool::Nav { .. } => return Ok(()),
            };
            run(studio, command)?;
        }
        Ok(())
    }

    fn click_tool(&mut self, studio: &Studio, link: &GameLink, u: f32, v: f32, alt: bool) -> Result<(), String> {
        let spot = pick_ground(link, u, v)?;
        self.tools.spot = spot;
        match self.tools.tool.clone() {
            CanvasTool::Path { start: Some(like), .. } => {
                let pos = spot.ok_or("Click on the ground")?;
                run(studio, StudioCommand::StartPath { path: like.clone(), pos })?;
                let path = lock(studio)?.newest_path(&like);
                self.tools.tool = CanvasTool::Path { path, start: None, drawing: true };
                self.tools.point = Some(0);
            }
            CanvasTool::Path { path: Some(path), drawing: true, .. } => {
                let pos = spot.ok_or("Click on the ground")?;
                run(studio, StudioCommand::EditPath { path, change: PathEdit::Add { pos, after: None } })?;
                self.tools.point = lock(studio)?.path_points(path).and_then(|(p, _)| p.len().checked_sub(1));
            }
            CanvasTool::Path { path, .. } => {
                let view = game_view(link)?;
                let known = lock(studio)?.paths_of_mode();
                let mut best: Option<(PathRef, usize, f32)> = None;
                for p in known {
                    let Some((points, closed)) = lock(studio)?.path_points(p) else { continue };
                    let (spots, owner) = along(&points, closed);
                    if let Some((i, off)) = nearest(&view, spots.into_iter(), u, v).filter(|(_, off)| *off < NEAR) {
                        if best.is_none_or(|b| off < b.2) {
                            best = Some((p, owner[i], off));
                        }
                    }
                }
                self.tools.point = None;
                let chosen = best.map(|b| b.0);
                if let (true, Some((p, after, _)), Some(pos)) = (alt && chosen == path, best, spot) {
                    run(studio, StudioCommand::EditPath { path: p, change: PathEdit::Add { pos, after: Some(after) } })?;
                    self.tools.point = Some(after + 1);
                }
                self.tools.tool = CanvasTool::Path { path: chosen, start: None, drawing: false };
            }
            CanvasTool::Nav { pick } => self.place_nav(studio, link, pick, spot, (u, v))?,
            _ => {}
        }
        Ok(())
    }

    fn place_nav(&mut self, studio: &Studio, link: &GameLink, pick: NavPick, spot: Option<[f32; 3]>, (u, v): (f32, f32)) -> Result<(), String> {
        let pos = spot.ok_or("Click on the ground")?;
        let command = match pick {
            NavPick::PitPoint => StudioCommand::SetNavStartAndPit { start_sector_index: None, pit_point: Some(pos) },
            NavPick::Obstacle => {
                let here = |o: &&eod_formats::NavObstacle| (o.pos[0] - pos[0]).hypot(o.pos[2] - pos[2]) < o.radius_m;
                let old = lock(studio)?.navigation().obstacles.iter().find(here).map(|o| o.id);
                match old {
                    Some(obstacle_id) => StudioCommand::DeleteNavObstacle { obstacle_id },
                    None => StudioCommand::AddNavObstacle { pos, radius_m: 2.0 },
                }
            }
            NavPick::StartLine | NavPick::Checkpoint => {
                let points: Vec<[f32; 3]> = lock(studio)?.navigation().main_route.points.iter().map(|p| p.pos).collect();
                let near = nearest(&game_view(link)?, points.into_iter(), u, v).filter(|(_, off)| *off < 4.0 * NEAR);
                let (index, _) = near.ok_or("Click near a point of the road")?;
                if pick == NavPick::Checkpoint {
                    StudioCommand::ToggleNavCheckpoint { index }
                } else {
                    StudioCommand::SetNavStartAndPit { start_sector_index: Some(index), pit_point: None }
                }
            }
        };
        run(studio, command)
    }

    /// The button went up, or the stroke was given up.
    fn finish(&mut self, studio: &Studio, link: &GameLink, cancel: bool) -> Result<crate::live_sync::DeltaSyncReport, String> {
        let held = std::mem::take(&mut self.tools.holds_point);
        let stroke = self.tools.stroke.take();
        let mut done = Ok(());
        if let (CanvasTool::Sculpt { sculpt: CoreTerrainSculpt::Ramp, radius_m, falloff, .. }, Some(s), false) =
            (&self.tools.tool, &stroke, cancel)
        {
            let (a, b) = (s.from, s.last);
            if (a[0] - b[0]).hypot(a[2] - b[2]) > 1.0 {
                done = corner_heights(studio, link, a, *radius_m, Some(b)).and_then(|ground| {
                    run(studio, StudioCommand::SculptTerrainStroke {
                        tool: CoreTerrainSculpt::Ramp, x: a[0], z: a[2], radius_m: *radius_m, strength: 1.0, falloff: *falloff,
                        target_y: Some(a[1]), ramp_end: Some(b), ground,
                    })
                });
            }
        }
        if std::mem::take(&mut self.tools.gesture) {
            run(studio, StudioCommand::EndGesture { cancel: cancel || done.is_err() })?;
        } else if let (true, false, CanvasTool::Path { path: Some(path), drawing: true, .. }, Some(0)) =
            (held, cancel, &self.tools.tool, self.tools.point)
        {
            // Clicking the first point again closes the line.
            let path = *path;
            if lock(studio)?.path_points(path).is_some_and(|(p, _)| p.len() > 2) && !matches!(path, PathRef::Decal { .. }) {
                run(studio, StudioCommand::EditPath { path, change: PathEdit::SetClosed { closed: true } })?;
                self.tools.tool = CanvasTool::Path { path: Some(path), start: None, drawing: false };
            }
        }
        done?;
        send_edits(studio, link)
    }
}

/// Spots along a line, and which point each of them follows.
fn along(points: &[[f32; 3]], closed: bool) -> (Vec<[f32; 3]>, Vec<usize>) {
    let n = points.len();
    let (mut spots, mut owner) = (points.to_vec(), (0..n).collect::<Vec<_>>());
    for i in 0..if closed { n } else { n.saturating_sub(1) } {
        let (a, b) = (points[i], points[(i + 1) % n]);
        for s in 1..24 {
            spots.push([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * s as f32 / 24.0));
            owner.push(i);
        }
    }
    (spots, owner)
}

/// The ground at every corner a sculpting brush can reach.
fn corner_heights(studio: &Studio, link: &GameLink, at: [f32; 3], radius_m: f32, end: Option<[f32; 3]>) -> Result<Vec<Option<f32>>, String> {
    let spots: Vec<[f32; 2]> = {
        let guard = lock(studio)?;
        let t = guard.terrain().ok_or("no project is open")?;
        let Some(area) = CellRect::brush(t, at[0], at[2], radius_m, end) else { return Ok(Vec::new()) };
        let place = |c: usize| c as f32 * t.cell_m() - t.extent_m;
        let wide = t.grid_n as usize + 1;
        area.corners(t.grid_n).map(|c| [place(c % wide), place(c / wide)]).collect()
    };
    let top = at[1].max(end.map_or(f32::MIN, |e| e[1]));
    ground_heights(link, &spots, top + 1.5 * radius_m + 10.0).map(|g| g.heights)
}
