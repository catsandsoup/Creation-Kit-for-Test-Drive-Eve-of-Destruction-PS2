//! Navigation road sector builder & Track Check (Track Doctor) validator (`WF2-NAV-01`).

use eod_formats::{NavRoute, NavigationFile, TrackCheckIssue, TrackCheckSeverity};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum NavCookError {
    #[error("navigation route requires at least 2 finite points")]
    TooFewPoints,
    #[error("invalid sector width or zero-length segment")]
    InvalidGeometry,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavSector {
    pub index: usize,
    pub center: [f32; 3],
    pub forward: [f32; 3],
    pub left_race: [f32; 3],
    pub right_race: [f32; 3],
    pub left_outer: [f32; 3],
    pub right_outer: [f32; 3],
    pub length_m: f32,
}

/// Builds yellow race-edge & orange outer-edge sectors along `route` (`<150ms`).
pub fn build_nav_sectors(route: &NavRoute, max_sector_len_m: f32) -> Result<Vec<NavSector>, NavCookError> {
    if route.points.len() < 2 {
        return Err(NavCookError::TooFewPoints);
    }
    let max_len = if max_sector_len_m.is_finite() && max_sector_len_m >= 2.0 {
        max_sector_len_m
    } else {
        20.0
    };
    for p in &route.points {
        if !p.pos.iter().all(|c| c.is_finite())
            || !p.race_half_width_m.is_finite()
            || p.race_half_width_m <= 0.0
            || !p.outer_half_width_m.is_finite()
            || p.outer_half_width_m < p.race_half_width_m
        {
            return Err(NavCookError::InvalidGeometry);
        }
    }

    let seg_count = if route.closed {
        route.points.len()
    } else {
        route.points.len() - 1
    };
    let mut sectors = Vec::new();

    for i in 0..seg_count {
        let a = &route.points[i];
        let b = &route.points[(i + 1) % route.points.len()];
        let dx = b.pos[0] - a.pos[0];
        let dy = b.pos[1] - a.pos[1];
        let dz = b.pos[2] - a.pos[2];
        let seg_len = (dx * dx + dy * dy + dz * dz).sqrt();
        if seg_len < 1e-3 {
            return Err(NavCookError::InvalidGeometry);
        }
        let steps = (seg_len / max_len).ceil().max(1.0) as usize;
        let fwd = [dx / seg_len, dy / seg_len, dz / seg_len];
        let h_len = (dx * dx + dz * dz).sqrt().max(1e-4);
        let right = [-dz / h_len, 0.0, dx / h_len];

        for s in 0..steps {
            let t = (s as f32 + 0.5) / (steps as f32);
            let c = [a.pos[0] + dx * t, a.pos[1] + dy * t, a.pos[2] + dz * t];
            let rw = a.race_half_width_m + (b.race_half_width_m - a.race_half_width_m) * t;
            let ow = a.outer_half_width_m + (b.outer_half_width_m - a.outer_half_width_m) * t;
            sectors.push(NavSector {
                index: sectors.len(),
                center: c,
                forward: fwd,
                left_race: [c[0] - right[0] * rw, c[1], c[2] - right[2] * rw],
                right_race: [c[0] + right[0] * rw, c[1], c[2] + right[2] * rw],
                left_outer: [c[0] - right[0] * ow, c[1], c[2] - right[2] * ow],
                right_outer: [c[0] + right[0] * ow, c[1], c[2] + right[2] * ow],
                length_m: seg_len / (steps as f32),
            });
        }
    }
    Ok(sectors)
}

/// Runs WF2 Track Check (Track Doctor) returning actionable errors/warnings with click-to-jump locations.
pub fn run_track_check(nav: &NavigationFile) -> Vec<TrackCheckIssue> {
    let mut issues = Vec::new();
    let pts = &nav.main_route.points;
    if pts.len() < 3 {
        issues.push(TrackCheckIssue {
            code: "NAV_NO_ROAD".into(),
            severity: TrackCheckSeverity::Error,
            message: "Main road spline needs at least 3 points.".into(),
            location: pts.first().map(|p| p.pos).unwrap_or([0.0; 3]),
            auto_fixable: false,
        });
        return issues;
    }

    // Check for overly sharp turns (>135 deg) — matches WF2 orange spline warning.
    for i in 0..pts.len() {
        let prev = pts[(i + pts.len() - 1) % pts.len()].pos;
        let curr = pts[i].pos;
        let next = pts[(i + 1) % pts.len()].pos;
        let v1 = [curr[0] - prev[0], curr[2] - prev[2]];
        let v2 = [next[0] - curr[0], next[2] - curr[2]];
        let l1 = v1[0].hypot(v1[1]);
        let l2 = v2[0].hypot(v2[1]);
        if l1 < 1e-3 || l2 < 1e-3 {
            issues.push(TrackCheckIssue {
                code: "NAV_DEGENERATE_SEGMENT".into(),
                severity: TrackCheckSeverity::Error,
                message: format!("Road point #{i} overlaps its neighbor."),
                location: curr,
                auto_fixable: true,
            });
            continue;
        }
        let dot = ((v1[0] * v2[0] + v1[1] * v2[1]) / (l1 * l2)).clamp(-1.0, 1.0);
        let turn_deg = dot.acos().to_degrees();
        if turn_deg > 135.0 {
            issues.push(TrackCheckIssue {
                code: "NAV_SHARP_CORNER".into(),
                severity: TrackCheckSeverity::Warning,
                message: format!("Sharp corner ({turn_deg:.0}°) at point #{i} — AI may overshoot."),
                location: curr,
                auto_fixable: false,
            });
        }
    }

    if nav.checkpoints.is_empty() {
        issues.push(TrackCheckIssue {
            code: "NAV_NO_CHECKPOINTS".into(),
            severity: TrackCheckSeverity::Error,
            message: "No checkpoints defined — add checkpoints evenly along the road.".into(),
            location: pts[0].pos,
            auto_fixable: true,
        });
    }

    if nav.pit_point.is_none() {
        issues.push(TrackCheckIssue {
            code: "NAV_NO_PIT_POINT".into(),
            severity: TrackCheckSeverity::Warning,
            message: "No pit point placed — player car will fall back to starting grid.".into(),
            location: pts[0].pos,
            auto_fixable: true,
        });
    }

    issues
}
