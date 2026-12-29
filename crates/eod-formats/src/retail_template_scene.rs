//! Populates a `TrackSceneFile` with existing retail `.TRK` world objects & invisible barriers
//! when creating or opening a `From Template` project.

use crate::project::EntityLayer;
use crate::retail_detect::detect_retail_install;
use crate::retail_mesh::parse_scene_graph;
use crate::rst0::Rst0Archive;
use crate::scene::{compose_affine_mat4, EntityKind, SceneEntity, TrackSceneFile};
use std::fs;
use std::path::{Path, PathBuf};

/// Loads existing placed world objects and invisible barriers from a retail `.TRK` archive
/// (e.g. `AFTON`, `ANOKA`, `SPRING_1`) into a `TrackSceneFile`.
pub fn populate_scene_from_retail_template(
    disc_dir_override: Option<&Path>,
    environment: &str,
    track_id: &str,
) -> TrackSceneFile {
    let mut scene = TrackSceneFile::empty(track_id);
    let disc_dir = match disc_dir_override {
        Some(p) => p.to_path_buf(),
        None => match detect_retail_install(None).disc_dir {
            Some(p) => p,
            None => return scene,
        },
    };
    let Some(trk_path) = find_trk_archive(&disc_dir, environment) else {
        return scene;
    };
    let Ok(arc) = Rst0Archive::open(&trk_path, false) else {
        return scene;
    };
    let Some(graf_entry) = arc.entries().iter().find(|e| {
        e.name.eq_ignore_ascii_case("GRAF") || e.name.to_ascii_uppercase().ends_with(".GRF")
    }) else {
        return scene;
    };
    let Some(graf_bytes) = arc.member_bytes(graf_entry) else {
        return scene;
    };
    let Some(decoded) = parse_scene_graph(graf_bytes, false) else {
        return scene;
    };

    let mut min_world = [f32::INFINITY; 3];
    let mut max_world = [f32::NEG_INFINITY; 3];
    let env_upper = environment.to_ascii_uppercase();

    for m in &decoded.unique_models {
        if m.tri_count == 0
            || !m.center.iter().all(|c| c.is_finite())
            || !m.bbox_min.iter().all(|c| c.is_finite())
            || !m.bbox_max.iter().all(|c| c.is_finite())
        {
            continue;
        }
        // Skip sky domes from ground prop picking.
        if m.subtype_name.eq_ignore_ascii_case("Sky") || m.radius > 400.0 {
            continue;
        }
        let sx = (m.bbox_max[0] - m.bbox_min[0]).clamp(0.8, 80.0);
        let sy = (m.bbox_max[1] - m.bbox_min[1]).clamp(0.8, 60.0);
        let sz = (m.bbox_max[2] - m.bbox_min[2]).clamp(0.8, 80.0);

        for i in 0..3 {
            min_world[i] = min_world[i].min(m.bbox_min[i]);
            max_world[i] = max_world[i].max(m.bbox_max[i]);
        }

        let tex_label = m
            .parts
            .first()
            .map(|p| p.texture.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("part_{:x}", m.model_offset));
        let name = format!("{tex_label} [{}]", m.subtype_name);
        let id = scene.next_entity_id;
        scene.next_entity_id += 1;
        scene.entities.push(SceneEntity {
            id,
            name,
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: Some(format!("trk::{env_upper}::0x{:x}", m.model_offset)),
            transform: compose_affine_mat4(m.center, [0.0; 3], [sx, sy, sz], [0.0; 3]),
            visible: true,
            frozen: false,
        });
    }

    // Add selectable & deletable retail Track Perimeter & Height-Limit barriers.
    if min_world[0].is_finite() && max_world[0].is_finite() {
        let cx = (min_world[0] + max_world[0]) * 0.5;
        let cz = (min_world[2] + max_world[2]) * 0.5;
        let span_x = (max_world[0] - min_world[0]).clamp(40.0, 2000.0);
        let span_z = (max_world[2] - min_world[2]).clamp(40.0, 2000.0);
        let top_y = (max_world[1] + 25.0).clamp(25.0, 150.0);

        let track_barrier_id = scene.next_entity_id;
        scene.next_entity_id += 1;
        scene.entities.push(SceneEntity {
            id: track_barrier_id,
            name: format!("{env_upper} Track Perimeter Barrier"),
            kind: EntityKind::InvisibleTrackBarrier,
            layer: EntityLayer::Permanent,
            asset_key: None,
            transform: compose_affine_mat4([cx, 4.0, cz], [0.0; 3], [span_x, 8.0, span_z], [0.0; 3]),
            visible: true,
            frozen: false,
        });

        let height_barrier_id = scene.next_entity_id;
        scene.next_entity_id += 1;
        scene.entities.push(SceneEntity {
            id: height_barrier_id,
            name: format!("{env_upper} Height-Limit Barrier"),
            kind: EntityKind::InvisibleHeightBarrier,
            layer: EntityLayer::Permanent,
            asset_key: None,
            transform: compose_affine_mat4([cx, top_y, cz], [0.0; 3], [span_x, 2.0, span_z], [0.0; 3]),
            visible: true,
            frozen: false,
        });
    }

    scene
}

fn find_trk_archive(disc_dir: &Path, environment: &str) -> Option<PathBuf> {
    let target = format!("{}.TRK", environment.trim().to_ascii_uppercase());
    for sub in ["univ/TRK", "UNIV/TRK", "TRK", "trk", ""] {
        let dir = if sub.is_empty() {
            disc_dir.to_path_buf()
        } else {
            disc_dir.join(sub)
        };
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.filter_map(Result::ok) {
                let p = entry.path();
                if p.is_file()
                    && p.file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case(&target))
                {
                    return Some(p);
                }
            }
        }
    }
    None
}
