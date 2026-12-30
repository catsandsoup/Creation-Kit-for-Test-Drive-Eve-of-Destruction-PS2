//! Commands that follow the ground need its heights, and only the running game has them all.

use crate::world_query::{ground_heights, GameLink};
use eod_core::{foliage_spots, road_corners, spline_spots, CellRect, CoreTerrainSculpt, StudioCommand, StudioState};
use eod_formats::GenericSpline;
use std::sync::{Mutex, MutexGuard};

type Studio = Mutex<StudioState>;

fn lock(studio: &Studio) -> Result<MutexGuard<'_, StudioState>, String> {
    studio.lock().map_err(|_| "studio lock poisoned".to_string())
}

/// The command with the heights it needs filled in. Other commands come back as they are.
pub(crate) fn with_ground(command: StudioCommand, studio: &Studio, link: &GameLink) -> Result<StudioCommand, String> {
    let mut command = command;
    match &mut command {
        StudioCommand::FitGroundToSpline { spline_id, ground } if ground.is_empty() => {
            let road = spline(studio, *spline_id)?;
            let spots: Vec<[f32; 2]> = {
                let guard = lock(studio)?;
                let t = guard.terrain().ok_or("no project is open")?;
                let (wide, place) = (t.grid_n + 1, |c: u32| c as f32 * t.cell_m() - t.extent_m);
                road_corners(t, &road).iter().map(|c| [place(c.corner % wide), place(c.corner / wide)]).collect()
            };
            *ground = ground_heights(link, &spots, highest(&road))?.heights;
        }
        StudioCommand::PlaceObjectsAlongSpline { spline_id, spacing_m, lateral_offset_m, ground, .. } if ground.is_empty() => {
            let guide = spline(studio, *spline_id)?;
            let spots = spline_spots(&guide, spacing_m.max(0.1), *lateral_offset_m);
            let spots: Vec<[f32; 2]> = spots.iter().map(|(p, _)| [p[0], p[2]]).collect();
            *ground = ground_heights(link, &spots, highest(&guide))?.heights;
        }
        StudioCommand::SculptTerrainStroke { tool, x, z, radius_m, target_y, ramp_end, ground, .. }
            if ground.is_empty() && !matches!(tool, CoreTerrainSculpt::Raise | CoreTerrainSculpt::Lower) =>
        {
            let y = target_y.or(surface(link, *x, *z)?).unwrap_or(0.0);
            *ground = corner_heights(studio, link, [*x, y, *z], *radius_m, *ramp_end)?;
        }
        StudioCommand::PaintFoliageStroke { x, z, radius_m, density, seed, ground, spacing, .. } if ground.is_empty() => {
            let spots: Vec<[f32; 2]> = foliage_spots(*x, *z, *radius_m, *density, *seed).iter().map(|s| [s.x, s.z]).collect();
            let top = surface(link, *x, *z)?.unwrap_or(0.0) + *radius_m + 10.0;
            *ground = steepness(link, &spots, top)?;
            *spacing = spacing.or(Some(*density));
        }
        _ => {}
    }
    Ok(command)
}

/// The highest ground at a point.
pub(crate) fn surface(link: &GameLink, x: f32, z: f32) -> Result<Option<f32>, String> {
    const ABOVE_EVERYTHING: f32 = 5000.0;
    Ok(ground_heights(link, &[[x, z]], ABOVE_EVERYTHING)?.heights.first().copied().flatten())
}

/// Height and steepness in degrees at each point.
pub(crate) fn steepness(link: &GameLink, spots: &[[f32; 2]], from_y: f32) -> Result<Vec<Option<[f32; 2]>>, String> {
    let found = ground_heights(link, spots, from_y)?;
    let both = found.heights.iter().zip(&found.normals);
    Ok(both.map(|(h, n)| h.zip(*n).map(|(h, n)| [h, n[1].clamp(-1.0, 1.0).acos().to_degrees()])).collect())
}

/// The ground at every corner a sculpting brush can reach.
pub(crate) fn corner_heights(
    studio: &Studio,
    link: &GameLink,
    at: [f32; 3],
    radius_m: f32,
    end: Option<[f32; 3]>,
) -> Result<Vec<Option<f32>>, String> {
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

fn spline(studio: &Mutex<StudioState>, id: u64) -> Result<GenericSpline, String> {
    let found = lock(studio)?.splines().splines.iter().find(|s| s.id == id && s.points.len() > 1).cloned();
    found.ok_or_else(|| "Draw at least two points first".to_string())
}

/// Ground above this belongs to something over the line, such as a bridge.
fn highest(line: &GenericSpline) -> f32 {
    line.points.iter().map(|p| p[1]).fold(f32::MIN, f32::max) + 30.0
}
