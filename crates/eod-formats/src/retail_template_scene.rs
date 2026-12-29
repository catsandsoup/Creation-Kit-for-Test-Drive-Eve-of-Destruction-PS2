//! Lists the objects a retail track already ships with as editable scene entities, when a
//! project is created from that track.

use crate::project::EntityLayer;
use crate::retail_detect::detect_retail_install;
use crate::retail_mesh::{parse_scene_graph, DecodedModel};
use crate::rst0::Rst0Archive;
use crate::scene::{EntityKind, RetailObjectRef, SceneEntity, TrackSceneFile, MAT4_IDENTITY};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Plain model, optional terrain and moving-target model: the kinds the game can move live.
/// Skies, crowds, flags and everything else that animates itself keeps its retail behavior.
const EDITABLE_SUBTYPES: [u32; 3] = [0, 20, 33];

/// Loads the placed objects of a retail `.TRK` archive (e.g. `AFTON`, `ANOKA`, `SPRING_1`).
pub fn populate_scene_from_retail_template(
    disc_dir_override: Option<&Path>,
    environment: &str,
    track_id: &str,
) -> TrackSceneFile {
    let mut scene = TrackSceneFile::empty(track_id);
    let disc_dir = match disc_dir_override {
        Some(p) => Some(p.to_path_buf()),
        None => detect_retail_install(None).disc_dir,
    };
    let models = disc_dir
        .and_then(|dir| find_trk_archive(&dir, environment))
        .and_then(|path| read_track_models(&path))
        .unwrap_or_default();

    let env_upper = environment.to_ascii_uppercase();
    let mut name_counts: HashMap<String, usize> = HashMap::new();
    for m in models.iter().filter(|m| is_editable(m)) {
        let label = object_label(m);
        let n = name_counts.entry(label.clone()).or_default();
        *n += 1;
        let origin = base_center(m);
        let mut transform = MAT4_IDENTITY;
        transform[12..15].copy_from_slice(&origin);
        scene.entities.push(SceneEntity {
            id: scene.next_entity_id,
            name: format!("{label} {n}"),
            kind: EntityKind::AssetProp,
            layer: EntityLayer::Permanent,
            asset_key: Some(format!("univ/TRK/{env_upper}/graf_0x{:x}", m.model_offset)),
            transform,
            visible: true,
            frozen: false,
            retail_object: Some(RetailObjectRef { model_offset: m.model_offset, origin }),
        });
        scene.next_entity_id += 1;
    }
    scene
}

fn read_track_models(path: &Path) -> Option<Vec<DecodedModel>> {
    let arc = Rst0Archive::open(path, false).ok()?;
    let entry = arc.entries().iter().find(|e| {
        e.name.eq_ignore_ascii_case("GRAF") || e.name.to_ascii_uppercase().ends_with(".GRF")
    })?;
    Some(parse_scene_graph(arc.member_bytes(entry)?, false)?.unique_models)
}

fn is_editable(m: &DecodedModel) -> bool {
    m.tri_count > 0
        && EDITABLE_SUBTYPES.contains(&m.subtype)
        && m.bbox_min.iter().chain(&m.bbox_max).all(|c| c.is_finite())
}

/// Middle of the object's base: the point a placed object stands on.
fn base_center(m: &DecodedModel) -> [f32; 3] {
    [
        (m.bbox_min[0] + m.bbox_max[0]) * 0.5,
        m.bbox_min[1],
        (m.bbox_min[2] + m.bbox_max[2]) * 0.5,
    ]
}

fn object_label(m: &DecodedModel) -> String {
    m.parts
        .iter()
        .map(|p| p.texture.trim())
        .find(|t| !t.is_empty() && !t.eq_ignore_ascii_case("shadow") && !t.eq_ignore_ascii_case("white"))
        .map(|t| t.trim_end_matches(".tex").to_string())
        .unwrap_or_else(|| "object".to_string())
}

fn find_trk_archive(disc_dir: &Path, environment: &str) -> Option<PathBuf> {
    let target = format!("{}.TRK", environment.trim());
    ["DATA/TRACKS", "data/tracks", "univ/TRK", "UNIV/TRK", "TRK", "trk", ""]
        .iter()
        .filter_map(|sub| fs::read_dir(disc_dir.join(sub)).ok())
        .flat_map(|rd| rd.filter_map(Result::ok))
        .map(|e| e.path())
        .find(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(&target))
        })
}
