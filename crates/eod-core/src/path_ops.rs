//! Drawing and bending lines point by point: terrain decals, splines and navigation routes
//! (`WF2-DECALS-01`, `WF2-SPLINE-01`, `WF2-NAV-01`).

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{GenericSpline, NavRoute, NavSplinePoint, NavigationFile, RoadConformationMode, TerrainDecal};
use serde::{Deserialize, Serialize};

/// Half widths of a new road: the yellow race area and the orange outer area.
const NEW_ROAD_HALF_WIDTHS: (f32, f32) = (6.0, 9.0);
const MAX_WIDTH_M: f32 = 500.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PathRef {
    Decal { id: u64 },
    Spline { id: u64 },
    MainRoute,
    /// Alternative routes by place in the list, from 0.
    AltRoute { index: usize },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NewPath {
    Decal {
        name: String,
        width_m: f32,
        #[serde(default)]
        material_key: Option<String>,
    },
    Spline {
        name: String,
        width_m: f32,
        conformation: RoadConformationMode,
        #[serde(default)]
        road: bool,
    },
    MainRoute,
    AltRoute,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "edit", rename_all = "snake_case")]
pub enum PathEdit {
    /// Adds a point behind point `after`, or at the end.
    Add {
        pos: [f32; 3],
        #[serde(default)]
        after: Option<usize>,
    },
    Move { index: usize, pos: [f32; 3] },
    Remove { index: usize },
    SetClosed { closed: bool },
    /// Whole width in metres. Routes take one for the race area and one for the outer area, at one
    /// point or at all of them.
    SetWidth {
        width_m: f32,
        #[serde(default)]
        outer_m: Option<f32>,
        #[serde(default)]
        index: Option<usize>,
    },
    Reverse,
}

fn bad(why: &str) -> StudioError {
    StudioError::InvalidViewportParam(why.to_string())
}

fn real(pos: &[f32; 3]) -> Result<(), StudioError> {
    if pos.iter().all(|c| c.is_finite() && c.abs() < 1.0e6) { Ok(()) } else { Err(bad("a point must be a real place")) }
}

fn nav_point(pos: [f32; 3], like: Option<&NavSplinePoint>) -> NavSplinePoint {
    let (race, outer) = like.map_or(NEW_ROAD_HALF_WIDTHS, |p| (p.race_half_width_m, p.outer_half_width_m));
    NavSplinePoint { pos, race_half_width_m: race, outer_half_width_m: outer }
}

/// Start line and checkpoints name points by number, so they move along with the points.
fn renumber(nav: &mut NavigationFile, new: impl Fn(usize) -> Option<usize>) {
    nav.start_sector_index = new(nav.start_sector_index).unwrap_or(0);
    nav.checkpoints = nav.checkpoints.iter().filter_map(|&c| new(c)).collect();
    nav.checkpoints.sort_unstable();
    nav.checkpoints.dedup();
}

fn edit_places(points: &mut Vec<[f32; 3]>, edit: &PathEdit) -> Result<(), StudioError> {
    let len = points.len();
    let known = |i: usize| if i < len { Ok(i) } else { Err(bad("there is no such point")) };
    match edit {
        PathEdit::Add { pos, after } => points.insert(after.map(known).transpose()?.map_or(len, |i| i + 1), *pos),
        PathEdit::Move { index, pos } => points[known(*index)?] = *pos,
        PathEdit::Remove { index } => drop(points.remove(known(*index)?)),
        PathEdit::Reverse => points.reverse(),
        PathEdit::SetClosed { .. } | PathEdit::SetWidth { .. } => {}
    }
    Ok(())
}

fn edit_route(route: &mut NavRoute, edit: &PathEdit) -> Result<(), StudioError> {
    let len = route.points.len();
    let known = |i: usize| if i < len { Ok(i) } else { Err(bad("there is no such point")) };
    match edit {
        PathEdit::Add { pos, after } => {
            let at = after.map(known).transpose()?.map_or(len, |i| i + 1);
            let point = nav_point(*pos, route.points.get(at.saturating_sub(1)));
            route.points.insert(at, point);
        }
        PathEdit::Move { index, pos } => route.points[known(*index)?].pos = *pos,
        PathEdit::Remove { index } => drop(route.points.remove(known(*index)?)),
        PathEdit::Reverse => route.points.reverse(),
        PathEdit::SetClosed { closed } => route.closed = *closed,
        PathEdit::SetWidth { width_m, outer_m, index } => {
            let which = index.map(known).transpose()?.map_or(0..len, |i| i..i + 1);
            for p in &mut route.points[which] {
                p.race_half_width_m = 0.5 * width_m;
                p.outer_half_width_m = outer_m.map_or(p.outer_half_width_m, |o| 0.5 * o).max(p.race_half_width_m);
            }
        }
    }
    Ok(())
}

impl PathRef {
    fn mode(self) -> TrackEditMode {
        match self {
            Self::Decal { .. } => TrackEditMode::TerrainDecals,
            Self::Spline { .. } => TrackEditMode::SceneEdit,
            Self::MainRoute | Self::AltRoute { .. } => TrackEditMode::Navigation,
        }
    }
}

impl StudioState {
    /// The points of a line, and whether it is a loop. `None` when there is no such line.
    pub fn path_points(&self, path: PathRef) -> Option<(Vec<[f32; 3]>, bool)> {
        let route = |r: &NavRoute| (r.points.iter().map(|p| p.pos).collect(), r.closed);
        match path {
            PathRef::Decal { id } => self.decals.decals.iter().find(|d| d.id == id).map(|d| (d.bend_points.clone(), false)),
            PathRef::Spline { id } => self.splines.splines.iter().find(|s| s.id == id).map(|s| (s.points.clone(), s.closed)),
            PathRef::MainRoute => Some(route(&self.navigation.main_route)),
            PathRef::AltRoute { index } => self.navigation.alt_routes.get(index).map(route),
        }
    }

    /// The lines that can be edited in the current mode.
    pub fn paths_of_mode(&self) -> Vec<PathRef> {
        match self.active_mode {
            TrackEditMode::TerrainDecals => self.decals.decals.iter().map(|d| PathRef::Decal { id: d.id }).collect(),
            TrackEditMode::Navigation => {
                let alt = (0..self.navigation.alt_routes.len()).map(|index| PathRef::AltRoute { index });
                std::iter::once(PathRef::MainRoute).chain(alt).collect()
            }
            _ => self.splines.splines.iter().map(|s| PathRef::Spline { id: s.id }).collect(),
        }
    }

    /// The line that `StartPath` made last.
    pub fn newest_path(&self, like: &NewPath) -> Option<PathRef> {
        match like {
            NewPath::Decal { .. } => self.decals.decals.last().map(|d| PathRef::Decal { id: d.id }),
            NewPath::Spline { .. } => self.splines.splines.last().map(|s| PathRef::Spline { id: s.id }),
            NewPath::MainRoute => Some(PathRef::MainRoute),
            NewPath::AltRoute => self.navigation.alt_routes.len().checked_sub(1).map(|index| PathRef::AltRoute { index }),
        }
    }

    /// The first click of a new line. More points follow with `EditPath`; it draws from two.
    pub(crate) fn exec_start_path(&mut self, path: NewPath, pos: [f32; 3]) -> Result<CommandOutcome, StudioError> {
        real(&pos)?;
        if let NewPath::Decal { width_m, .. } | NewPath::Spline { width_m, .. } = &path {
            check_width(*width_m)?;
        }
        self.push_undo_snapshot()?;
        let made = match path {
            NewPath::Decal { name, width_m, material_key } => {
                let id = self.decals.next_id;
                self.decals.next_id += 1;
                let priority = self.decals.decals.iter().map(|d| d.priority + 1).max().unwrap_or(0);
                let bend_points = vec![pos];
                let decal = TerrainDecal { id, name, group: None, priority, material_key, position: pos, yaw_deg: 0.0, width_m, bend_points, visible: true };
                self.decals.decals.push(decal);
                PathRef::Decal { id }
            }
            NewPath::Spline { name, width_m, conformation, road } => {
                let id = self.splines.next_id;
                self.splines.next_id += 1;
                let points = vec![pos];
                self.splines.splines.push(GenericSpline { id, name, closed: false, width_m, conformation, points, road, material_key: None });
                PathRef::Spline { id }
            }
            NewPath::MainRoute => {
                self.navigation.main_route.points = vec![nav_point(pos, None)];
                self.navigation.main_route.closed = false;
                self.navigation.start_sector_index = 0;
                self.navigation.checkpoints.clear();
                PathRef::MainRoute
            }
            NewPath::AltRoute => {
                let index = self.navigation.alt_routes.len();
                let like = self.navigation.main_route.points.first();
                let points = vec![nav_point(pos, like)];
                self.navigation.alt_routes.push(NavRoute { id: format!("alt_{}", index + 1), name: format!("Alt {}", index + 1), closed: false, points });
                PathRef::AltRoute { index }
            }
        };
        self.mark_mode_dirty(made.mode());
        Ok(self.outcome("Started a line. Click to add points, press Return to finish.".to_string()))
    }

    pub(crate) fn exec_edit_path(&mut self, path: PathRef, edit: PathEdit) -> Result<CommandOutcome, StudioError> {
        match &edit {
            PathEdit::Add { pos, .. } | PathEdit::Move { pos, .. } => real(pos)?,
            PathEdit::SetWidth { width_m, outer_m, .. } => {
                check_width(*width_m)?;
                outer_m.map_or(Ok(()), check_width)?;
            }
            _ => {}
        }
        // Try it on a copy first: a refused edit leaves no Undo step.
        let mut decals = self.decals.clone();
        let mut splines = self.splines.clone();
        let mut nav = self.navigation.clone();
        let gone = || bad("that line is no longer there");
        match path {
            PathRef::Decal { id } => {
                let d = decals.decals.iter_mut().find(|d| d.id == id).ok_or_else(gone)?;
                edit_places(&mut d.bend_points, &edit)?;
                if let PathEdit::SetWidth { width_m, .. } = edit {
                    d.width_m = width_m;
                }
                d.position = d.bend_points.first().copied().unwrap_or(d.position);
            }
            PathRef::Spline { id } => {
                let s = splines.splines.iter_mut().find(|s| s.id == id).ok_or_else(gone)?;
                edit_places(&mut s.points, &edit)?;
                match edit {
                    PathEdit::SetWidth { width_m, .. } => s.width_m = width_m,
                    PathEdit::SetClosed { closed } => s.closed = closed,
                    _ => {}
                }
            }
            PathRef::MainRoute => {
                let len = nav.main_route.points.len();
                edit_route(&mut nav.main_route, &edit)?;
                match edit {
                    PathEdit::Add { after: Some(a), .. } => renumber(&mut nav, |i| Some(if i > a { i + 1 } else { i })),
                    PathEdit::Remove { index } => renumber(&mut nav, |i| (i != index).then_some(if i > index { i - 1 } else { i })),
                    PathEdit::Reverse => renumber(&mut nav, |i| len.checked_sub(i + 1)),
                    _ => {}
                }
            }
            PathRef::AltRoute { index } => edit_route(nav.alt_routes.get_mut(index).ok_or_else(gone)?, &edit)?,
        }
        self.push_undo_snapshot()?;
        let was = self.loose_parts();
        (self.decals, self.splines, self.navigation) = (decals, splines, nav);
        self.record_group_change(&was);
        self.mark_mode_dirty(path.mode());
        Ok(self.outcome(match edit {
            PathEdit::Add { .. } => "Added a point",
            PathEdit::Move { .. } => "Moved a point",
            PathEdit::Remove { .. } => "Removed a point",
            PathEdit::SetClosed { closed: true } => "Closed the line to a loop",
            PathEdit::SetClosed { closed: false } => "Opened the loop",
            PathEdit::SetWidth { .. } => "Changed the width",
            PathEdit::Reverse => "Turned the direction around",
        }.to_string()))
    }

    pub(crate) fn exec_delete_path(&mut self, path: PathRef) -> Result<CommandOutcome, StudioError> {
        if self.path_points(path).is_none() {
            return Err(bad("that line is no longer there"));
        }
        self.push_undo_snapshot()?;
        let was = self.loose_parts();
        match path {
            PathRef::Decal { id } => self.decals.decals.retain(|d| d.id != id),
            PathRef::Spline { id } => self.splines.splines.retain(|s| s.id != id),
            PathRef::MainRoute => {
                self.navigation.main_route.points.clear();
                self.navigation.checkpoints.clear();
                self.navigation.start_sector_index = 0;
            }
            PathRef::AltRoute { index } => drop(self.navigation.alt_routes.remove(index)),
        }
        self.record_group_change(&was);
        self.mark_mode_dirty(path.mode());
        Ok(self.outcome("Deleted the line".to_string()))
    }

    /// A checkpoint at a road point, or away with the one that is there.
    pub(crate) fn exec_toggle_nav_checkpoint(&mut self, index: usize) -> Result<CommandOutcome, StudioError> {
        if index >= self.navigation.main_route.points.len() {
            return Err(bad("there is no such road point"));
        }
        self.push_undo_snapshot()?;
        let list = &mut self.navigation.checkpoints;
        let had = list.len();
        list.retain(|c| *c != index);
        let added = list.len() == had;
        if added {
            list.push(index);
            list.sort_unstable();
        }
        self.mark_mode_dirty(TrackEditMode::Navigation);
        Ok(self.outcome(if added { "Added a checkpoint" } else { "Removed the checkpoint" }.to_string()))
    }

    pub(crate) fn exec_delete_nav_obstacle(&mut self, obstacle_id: u64) -> Result<CommandOutcome, StudioError> {
        if !self.navigation.obstacles.iter().any(|o| o.id == obstacle_id) {
            return Err(StudioError::EntityNotFound(obstacle_id));
        }
        self.push_undo_snapshot()?;
        self.navigation.obstacles.retain(|o| o.id != obstacle_id);
        self.mark_mode_dirty(TrackEditMode::Navigation);
        Ok(self.outcome("Removed the obstacle".to_string()))
    }

    /// Whether a spline is a road, how it meets the ground and what it is made of.
    pub(crate) fn exec_set_spline_road(
        &mut self,
        spline_id: u64,
        road: bool,
        conformation: RoadConformationMode,
        material_key: Option<String>,
    ) -> Result<CommandOutcome, StudioError> {
        if !self.splines.splines.iter().any(|s| s.id == spline_id) {
            return Err(StudioError::EntityNotFound(spline_id));
        }
        self.push_undo_snapshot()?;
        let was = self.loose_parts();
        for s in self.splines.splines.iter_mut().filter(|s| s.id == spline_id) {
            s.road = road;
            s.conformation = conformation;
            s.material_key = material_key.clone();
        }
        self.record_group_change(&was);
        self.mark_mode_dirty(TrackEditMode::SceneEdit);
        Ok(self.outcome(if road { "This spline is a road" } else { "This spline is only a guide" }.to_string()))
    }
}

fn check_width(w: f32) -> Result<(), StudioError> {
    if w.is_finite() && w > 0.0 && w <= MAX_WIDTH_M { Ok(()) } else { Err(bad("the width must be between 0 and 500 m")) }
}
