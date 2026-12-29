//! Multithreaded (`rayon`) Universal 24/7 Retail EOD Asset & Track Template Indexer.
//!
//! Permanent Invariant #1: Every 3D model, texture, material, sky, car, garage piece,
//! and retail track template across all `.TRK`, `.CAR`, and `.RES` archives under
//! `<disc_dir>/DATA` is indexed and available 24/7 on every map and template.

use crate::retail_mesh::{decode_model_file, parse_scene_graph, recenter_model_to_base_origin};
use crate::retail_query::{
    classify_asset_category, friendly_name, infer_surface_hint, is_decal_texture,
    retail_track_display_name,
};
use crate::retail_tex::decode_texture;
use crate::rst0::Rst0Archive;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use thiserror::Error;

pub const CATALOG_VERSION: u32 = 3;
/// Named after the version, so an older Kit on the same Mac keeps its own list.
pub const CATALOG_FILENAME: &str = "universal_catalog_3.json";

#[derive(Debug, Error)]
pub enum IndexError {
    #[error("retail DATA directory not found under `{0}`")]
    MissingDataDir(PathBuf),
    #[error("the saved asset list is from an older version and must be rebuilt")]
    OutdatedCatalog,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetailTrackTemplate {
    pub stem: String,
    pub display_name: String,
    pub archive_rel: String,
    pub sha256: String,
    pub has_scene: bool,
    pub has_collision: bool,
    pub has_ai_routes: bool,
    pub model_count: usize,
    pub texture_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogObjectEntry {
    pub key: String,
    pub name: String,
    pub category: String,
    pub archive_rel: String,
    pub archive_kind: String,
    pub member: String,
    pub model_offset: u32,
    pub subtype: u32,
    pub tri_count: u32,
    pub geometry_hash: String,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub radius: f32,
    pub textures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogTextureEntry {
    pub key: String,
    pub name: String,
    pub archive_rel: String,
    pub archive_kind: String,
    pub member: String,
    pub width: u32,
    pub height: u32,
    pub bits_per_pixel: u32,
    pub alpha_kind: String,
    pub average_rgb: [u8; 3],
    pub content_sha256: String,
    pub is_decal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogMaterialEntry {
    pub key: String,
    pub name: String,
    pub texture_key: String,
    pub alpha_kind: String,
    pub surface_hint: String,
    pub is_decal: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UniversalCatalog {
    pub version: u32,
    pub archives_scanned: usize,
    pub raw_models_found: usize,
    pub elapsed_ms: f64,
    pub track_templates: Vec<RetailTrackTemplate>,
    pub objects: Vec<CatalogObjectEntry>,
    pub textures: Vec<CatalogTextureEntry>,
    pub materials: Vec<CatalogMaterialEntry>,
}

struct ArchiveTask {
    abs_path: PathBuf,
    rel_path: String,
    kind: String,
    stem: String,
}

struct ArchiveScan {
    template: Option<RetailTrackTemplate>,
    objects: Vec<CatalogObjectEntry>,
    textures: Vec<CatalogTextureEntry>,
    raw_models: usize,
}

/// Scans all `.TRK`, `.CAR`, and `.RES` retail archives in parallel and writes [`CATALOG_FILENAME`].
pub fn scan_universal_library(
    disc_dir: &Path,
    cache_dir: Option<&Path>,
) -> Result<UniversalCatalog, IndexError> {
    let t0 = Instant::now();
    let data_dir = disc_dir.join("DATA");
    if !data_dir.is_dir() {
        return Err(IndexError::MissingDataDir(disc_dir.to_path_buf()));
    }

    let mut tasks = Vec::new();
    collect_retail_archives(&data_dir, disc_dir, &mut tasks)?;
    tasks.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let scans: Vec<ArchiveScan> = tasks.par_iter().map(process_archive).collect();

    let mut track_templates = Vec::new();
    let mut obj_dedup: HashMap<String, CatalogObjectEntry> = HashMap::new();
    let mut tex_dedup: HashMap<String, CatalogTextureEntry> = HashMap::new();
    let mut raw_models_found = 0usize;

    for scan in scans {
        raw_models_found += scan.raw_models;
        if let Some(tpl) = scan.template {
            track_templates.push(tpl);
        }
        for obj in scan.objects {
            obj_dedup.entry(obj.geometry_hash.clone()).or_insert(obj);
        }
        for tex in scan.textures {
            tex_dedup.entry(tex.content_sha256.clone()).or_insert(tex);
        }
    }

    track_templates.sort_by(|a, b| a.stem.cmp(&b.stem));
    let mut objects: Vec<CatalogObjectEntry> = obj_dedup.into_values().collect();
    objects.sort_by(|a, b| (&a.category, &a.name, &a.key).cmp(&(&b.category, &b.name, &b.key)));
    number_repeated_names(&mut objects);

    let mut textures: Vec<CatalogTextureEntry> = tex_dedup.into_values().collect();
    textures.sort_by(|a, b| a.name.cmp(&b.name));

    let mut mat_map: BTreeMap<String, CatalogMaterialEntry> = BTreeMap::new();
    for tex in &textures {
        let base_name = tex.name.to_ascii_lowercase();
        mat_map
            .entry(base_name.clone())
            .or_insert_with(|| CatalogMaterialEntry {
                key: format!("mat/{base_name}"),
                name: tex.name.clone(),
                texture_key: tex.key.clone(),
                alpha_kind: tex.alpha_kind.clone(),
                surface_hint: infer_surface_hint(&base_name).to_string(),
                is_decal: tex.is_decal,
            });
    }
    let materials: Vec<CatalogMaterialEntry> = mat_map.into_values().collect();

    let catalog = UniversalCatalog {
        version: CATALOG_VERSION,
        archives_scanned: tasks.len(),
        raw_models_found,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        track_templates,
        objects,
        textures,
        materials,
    };

    if let Some(dir) = cache_dir {
        save_catalog_cache(dir, &catalog)?;
    }
    Ok(catalog)
}

pub fn save_catalog_cache(
    cache_dir: &Path,
    catalog: &UniversalCatalog,
) -> Result<PathBuf, IndexError> {
    fs::create_dir_all(cache_dir)?;
    let path = cache_dir.join(CATALOG_FILENAME);
    let tmp = cache_dir.join(format!(".{CATALOG_FILENAME}.{}.tmp", std::process::id()));
    let json = serde_json::to_string_pretty(catalog)?;
    fs::write(&tmp, json)?;
    fs::rename(&tmp, &path)?;
    Ok(path)
}

pub fn load_catalog_cache(cache_dir: &Path) -> Result<UniversalCatalog, IndexError> {
    let raw = fs::read_to_string(cache_dir.join(CATALOG_FILENAME))?;
    let catalog: UniversalCatalog = serde_json::from_str(&raw)?;
    if catalog.version != CATALOG_VERSION {
        return Err(IndexError::OutdatedCatalog);
    }
    Ok(catalog)
}

/// Many retail models share one name. Number them so every entry in the library can be told apart.
fn number_repeated_names(objects: &mut [CatalogObjectEntry]) {
    let mut totals: HashMap<String, usize> = HashMap::new();
    for o in objects.iter() {
        *totals.entry(o.name.clone()).or_default() += 1;
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for o in objects.iter_mut().filter(|o| totals[&o.name] > 1) {
        let n = seen.entry(o.name.clone()).or_default();
        *n += 1;
        o.name = format!("{} {n}", o.name);
    }
}

fn collect_retail_archives(
    dir: &Path,
    disc_dir: &Path,
    out: &mut Vec<ArchiveTask>,
) -> Result<(), IndexError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            if entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("mods"))
            {
                continue;
            }
            collect_retail_archives(&path, disc_dir, out)?;
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_uppercase();
            let kind = match ext.as_str() {
                "TRK" => "TRK",
                "CAR" => "CAR",
                "RES" => "RES",
                _ => continue,
            };
            let rel_path = path
                .strip_prefix(disc_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("UNKNOWN")
                .to_ascii_uppercase();
            out.push(ArchiveTask {
                abs_path: path,
                rel_path,
                kind: kind.to_string(),
                stem,
            });
        }
    }
    Ok(())
}

fn process_archive(task: &ArchiveTask) -> ArchiveScan {
    let mut scan = ArchiveScan {
        template: None,
        objects: Vec::new(),
        textures: Vec::new(),
        raw_models: 0,
    };
    let Ok(raw_bytes) = fs::read(&task.abs_path) else {
        return scan;
    };
    let archive_sha = sha256_hex(&raw_bytes);
    let Ok(arc) = Rst0Archive::from_bytes(raw_bytes, false) else {
        return scan;
    };
    let (mut has_scene, mut has_collision, mut has_ai_routes) = (false, false, false);

    for entry in arc.entries() {
        let nl = entry.name.to_ascii_lowercase();
        let Some(bytes) = arc.member_bytes(entry) else {
            continue;
        };
        if entry.fourcc == "SCOL" || entry.fourcc == "SOBL" || nl.ends_with(".bsc") {
            has_collision = true;
            continue;
        }
        if entry.fourcc == "ILIN" || nl.ends_with(".ild") {
            has_ai_routes = true;
            continue;
        }
        if entry.fourcc == "TEX " || nl.ends_with(".tex") {
            if let Ok(tex) = decode_texture(bytes, true) {
                let stem = entry.name.trim_end_matches(".tex").trim_end_matches(".TEX");
                    let is_vehicle_pack = task.kind == "CAR" || task.stem == "CT";
                    scan.textures.push(CatalogTextureEntry {
                        key: format!("tex/{}/{}/{}", task.kind, task.stem, entry.name),
                        name: stem.to_string(),
                        archive_rel: task.rel_path.clone(),
                        archive_kind: task.kind.clone(),
                        member: entry.name.clone(),
                        width: tex.width,
                        height: tex.height,
                        bits_per_pixel: tex.bits_per_pixel,
                        alpha_kind: tex.alpha_kind.clone(),
                        average_rgb: tex.average_rgb,
                        content_sha256: sha256_hex(bytes),
                        is_decal: !is_vehicle_pack && is_decal_texture(&nl, &tex.alpha_kind),
                    });
            }
            continue;
        }
        if entry.fourcc == "GRAF" || nl == "track.grf" {
            has_scene = true;
            if let Some(scene) = parse_scene_graph(bytes, false) {
                for mut dm in scene.unique_models {
                    if dm.tri_count == 0 || dm.parts.is_empty() {
                        continue;
                    }
                    let dx = dm.bbox_max[0] - dm.bbox_min[0];
                    let dz = dm.bbox_max[2] - dm.bbox_min[2];
                    let is_sky = dm.subtype == 4;
                    let is_large_terrain = !is_sky && dx > 280.0 && dz > 280.0;
                    if !is_sky && !is_large_terrain {
                        recenter_model_to_base_origin(&mut dm);
                    }
                    scan.raw_models += 1;
                    let textures = unique_part_textures(&dm.parts);
                    let category = if is_sky {
                        "Skies & Environments".to_string()
                    } else if is_large_terrain {
                        "Track Terrain".to_string()
                    } else {
                        classify_asset_category(&task.kind, &entry.name, &textures)
                    };
                    let name = friendly_name(&entry.name, &textures, &task.stem, &task.kind);
                    scan.objects.push(CatalogObjectEntry {
                        key: format!(
                            "univ/{}/{}/graf_0x{:x}",
                            task.kind, task.stem, dm.model_offset
                        ),
                        name,
                        category,
                        archive_rel: task.rel_path.clone(),
                        archive_kind: task.kind.clone(),
                        member: entry.name.clone(),
                        model_offset: dm.model_offset,
                        subtype: dm.subtype,
                        tri_count: dm.tri_count,
                        geometry_hash: format!("{:016x}", dm.geometry_hash),
                        bbox_min: dm.bbox_min,
                        bbox_max: dm.bbox_max,
                        radius: dm.radius,
                        textures,
                    });
                }
            }
        } else if entry.fourcc == "MODL" || nl.ends_with(".mod") {
            if let Some(dm) = decode_model_file(bytes) {
                if dm.tri_count == 0 {
                    continue;
                }
                scan.raw_models += 1;
                let textures = unique_part_textures(&dm.parts);
                let category = classify_asset_category(&task.kind, &entry.name, &textures);
                let name = friendly_name(&entry.name, &textures, &task.stem, &task.kind);
                scan.objects.push(CatalogObjectEntry {
                    key: format!("univ/{}/{}/{}", task.kind, task.stem, entry.name),
                    name,
                    category,
                    archive_rel: task.rel_path.clone(),
                    archive_kind: task.kind.clone(),
                    member: entry.name.clone(),
                    model_offset: 0,
                    subtype: 0,
                    tri_count: dm.tri_count,
                    geometry_hash: format!("{:016x}", dm.geometry_hash),
                    bbox_min: dm.bbox_min,
                    bbox_max: dm.bbox_max,
                    radius: dm.radius,
                    textures,
                });
            }
        }
    }

    if task.kind == "TRK" {
        scan.template = Some(RetailTrackTemplate {
            stem: task.stem.clone(),
            display_name: retail_track_display_name(&task.stem),
            archive_rel: task.rel_path.clone(),
            sha256: archive_sha,
            has_scene,
            has_collision,
            has_ai_routes,
            model_count: scan.objects.len(),
            texture_count: scan.textures.len(),
        });
    }
    scan
}

fn unique_part_textures(parts: &[crate::retail_mesh::DecodedPart]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in parts {
        if !p.texture.is_empty() && seen.insert(p.texture.clone()) {
            out.push(p.texture.clone());
        }
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_version_keeps_its_own_saved_list() {
        assert!(CATALOG_FILENAME.contains(&format!("_{CATALOG_VERSION}.")));
    }
}
