//! What the panels show about every line of a track: markings, splines and race routes.

use crate::path_ops::PathRef;
use crate::state::StudioState;
use eod_formats::{lengths, smooth_curve, NavObstacle, RoadConformationMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathInfo {
    pub path: PathRef,
    pub name: String,
    pub points: usize,
    pub closed: bool,
    pub length_m: f32,
    pub width_m: f32,
    /// Whole width of a route's outer area.
    pub outer_m: Option<f32>,
    pub material_key: Option<String>,
    pub road: bool,
    pub conformation: Option<RoadConformationMode>,
    pub priority: i32,
    pub visible: bool,
}

/// The race parts that are not lines.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NavInfo {
    pub start_index: usize,
    pub checkpoints: Vec<usize>,
    pub pit_point: Option<[f32; 3]>,
    pub obstacles: Vec<NavObstacle>,
}

fn length_m(points: &[[f32; 3]], closed: bool) -> f32 {
    lengths(&smooth_curve(points, closed, 1.0)).last().copied().unwrap_or(0.0)
}

impl StudioState {
    pub fn path_list(&self) -> Vec<PathInfo> {
        let decals = self.decals().decals.iter().map(|d| PathInfo {
            path: PathRef::Decal { id: d.id },
            name: d.name.clone(),
            points: d.bend_points.len(),
            closed: false,
            length_m: length_m(&d.bend_points, false),
            width_m: d.width_m,
            outer_m: None,
            material_key: d.material_key.clone(),
            road: false,
            conformation: None,
            priority: d.priority,
            visible: d.visible,
        });
        let splines = self.splines().splines.iter().map(|s| PathInfo {
            path: PathRef::Spline { id: s.id },
            name: s.name.clone(),
            points: s.points.len(),
            closed: s.closed,
            length_m: length_m(&s.points, s.closed),
            width_m: s.width_m,
            outer_m: None,
            material_key: s.material_key.clone(),
            road: s.road,
            conformation: Some(s.conformation),
            priority: 0,
            visible: true,
        });
        let nav = self.navigation();
        let refs = std::iter::once(PathRef::MainRoute).chain((0..nav.alt_routes.len()).map(|index| PathRef::AltRoute { index }));
        let routes = std::iter::once(&nav.main_route).chain(&nav.alt_routes).zip(refs).filter(|(r, _)| !r.points.is_empty());
        let routes = routes.map(|(r, path)| {
            let points: Vec<[f32; 3]> = r.points.iter().map(|p| p.pos).collect();
            PathInfo {
                path,
                name: r.name.clone(),
                points: points.len(),
                closed: r.closed,
                length_m: length_m(&points, r.closed),
                width_m: 2.0 * r.points[0].race_half_width_m,
                outer_m: Some(2.0 * r.points[0].outer_half_width_m),
                material_key: None,
                road: false,
                conformation: None,
                priority: 0,
                visible: true,
            }
        });
        decals.chain(splines).chain(routes).collect()
    }

    pub fn nav_info(&self) -> NavInfo {
        let nav = self.navigation();
        NavInfo {
            start_index: nav.start_sector_index,
            checkpoints: nav.checkpoints.clone(),
            pit_point: nav.pit_point,
            obstacles: nav.obstacles.clone(),
        }
    }
}
