//! Read-only studio queries exposed to `eod-ffi` (projects, retail templates, asset search,
//! thumbnails, and active track scene snapshot).

use crate::commands::TrackEditMode;
use crate::state::StudioState;
use crate::terrain_ops::TerrainSummary;
use crate::viewport_state::ViewportToolState;
use eod_formats::{
    decode_texture, default_kit_cache_dir, detect_retail_install, load_catalog_cache,
    load_project_bundle, query_catalog, write_png_thumbnail, AssetQuery, AssetSearchResult,
    EntityLayer, EodProjectFile, RetailInstallStatus, RetailTrackTemplate, Rst0Archive,
    SceneEntity, UniversalCatalog,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "query", rename_all = "snake_case")]
pub enum StudioQuery {
    DetectRetail {
        #[serde(default)]
        disc_dir: Option<PathBuf>,
    },
    CatalogSummary {
        #[serde(default)]
        cache_dir: Option<PathBuf>,
    },
    ListTemplates {
        #[serde(default)]
        cache_dir: Option<PathBuf>,
    },
    QueryAssets {
        #[serde(default)]
        cache_dir: Option<PathBuf>,
        asset_query: AssetQuery,
    },
    ListProjects {
        #[serde(default)]
        projects_dir: Option<PathBuf>,
    },
    TextureThumbnail {
        #[serde(default)]
        disc_dir: Option<PathBuf>,
        #[serde(default)]
        cache_dir: Option<PathBuf>,
        archive_rel: String,
        member: String,
    },
    ActiveSceneSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSummary {
    pub indexed: bool,
    pub archives_scanned: usize,
    pub templates_count: usize,
    pub objects_count: usize,
    pub materials_count: usize,
    pub textures_count: usize,
    pub decals_count: usize,
    pub object_categories: Vec<String>,
    pub elapsed_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectCardSummary {
    pub bundle_dir: PathBuf,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub track_count: usize,
    pub active_track_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveSceneSnapshot {
    pub bundle_dir: PathBuf,
    pub project_name: String,
    pub active_track_id: String,
    pub mode: TrackEditMode,
    pub dirty: bool,
    pub dirty_modes: Vec<TrackEditMode>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub permanent_count: usize,
    pub chaos_count: usize,
    pub entities: Vec<SceneEntity>,
    pub viewport: ViewportToolState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terrain: Option<TerrainSummary>,
    #[serde(default)]
    pub decal_count: usize,
    #[serde(default)]
    pub foliage_count: usize,
    #[serde(default)]
    pub nav_point_count: usize,
    #[serde(default)]
    pub nav_checkpoint_count: usize,
    #[serde(default)]
    pub nav_has_pit: bool,
    #[serde(default)]
    pub spline_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StudioQueryResponse {
    RetailStatus { status: RetailInstallStatus },
    CatalogSummary { summary: CatalogSummary },
    Templates { templates: Vec<RetailTrackTemplate> },
    Assets { result: AssetSearchResult },
    Projects { projects_dir: PathBuf, projects: Vec<ProjectCardSummary> },
    Thumbnail { png_path: PathBuf },
    Project { project: EodProjectFile },
    SceneSnapshot { snapshot: ActiveSceneSnapshot },
}

pub fn default_projects_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join("Library/Application Support/EODCreationKit/Projects");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/EODCreationKit/Projects");
    }
    PathBuf::from("Projects")
}

pub fn execute_query(state: &StudioState, query: StudioQuery) -> Result<StudioQueryResponse, String> {
    match query {
        StudioQuery::DetectRetail { disc_dir } => Ok(StudioQueryResponse::RetailStatus {
            status: detect_retail_install(disc_dir.as_deref()),
        }),
        StudioQuery::CatalogSummary { cache_dir } => {
            let loaded;
            let cat = match state.catalog() {
                Some(c) => Some(c),
                None => {
                    let dir = cache_dir.unwrap_or_else(default_kit_cache_dir);
                    loaded = load_catalog_cache(&dir).ok();
                    loaded.as_ref()
                }
            };
            let summary = match cat {
                Some(c) => summarize_catalog(c),
                None => CatalogSummary {
                    indexed: false,
                    archives_scanned: 0,
                    templates_count: 0,
                    objects_count: 0,
                    materials_count: 0,
                    textures_count: 0,
                    decals_count: 0,
                    object_categories: Vec::new(),
                    elapsed_ms: 0.0,
                },
            };
            Ok(StudioQueryResponse::CatalogSummary { summary })
        }
        StudioQuery::ListTemplates { cache_dir } => {
            let cat = resolve_catalog(state.catalog(), cache_dir)?;
            Ok(StudioQueryResponse::Templates {
                templates: cat.track_templates.clone(),
            })
        }
        StudioQuery::QueryAssets {
            cache_dir,
            asset_query,
        } => {
            let cat = resolve_catalog(state.catalog(), cache_dir)?;
            Ok(StudioQueryResponse::Assets {
                result: query_catalog(&cat, &asset_query),
            })
        }
        StudioQuery::ListProjects { projects_dir } => {
            let dir = projects_dir.unwrap_or_else(default_projects_dir);
            let projects = scan_projects_dir(&dir);
            Ok(StudioQueryResponse::Projects {
                projects_dir: dir,
                projects,
            })
        }
        StudioQuery::TextureThumbnail {
            disc_dir,
            cache_dir,
            archive_rel,
            member,
        } => {
            let status = detect_retail_install(disc_dir.as_deref());
            let disc = status
                .disc_dir
                .ok_or_else(|| "retail disc directory not found".to_string())?;
            let cache = cache_dir.unwrap_or_else(default_kit_cache_dir);
            let png_path = export_texture_thumb(&disc, &cache, &archive_rel, &member)?;
            Ok(StudioQueryResponse::Thumbnail { png_path })
        }
        StudioQuery::ActiveSceneSnapshot => {
            let bundle_dir = state
                .bundle_dir()
                .ok_or_else(|| "no project is currently open".to_string())?
                .to_path_buf();
            let proj = state
                .project()
                .ok_or_else(|| "no project is currently open".to_string())?;
            let scene = state
                .scene()
                .ok_or_else(|| "no active track scene loaded".to_string())?;
            let permanent_count = scene
                .entities
                .iter()
                .filter(|e| e.layer == EntityLayer::Permanent)
                .count();
            let chaos_count = scene
                .entities
                .iter()
                .filter(|e| e.layer == EntityLayer::Chaos)
                .count();
            Ok(StudioQueryResponse::SceneSnapshot {
                snapshot: ActiveSceneSnapshot {
                    bundle_dir,
                    project_name: proj.settings.name.clone(),
                    active_track_id: scene.track_id.clone(),
                    mode: state.active_mode(),
                    dirty: state.is_dirty(),
                    dirty_modes: state.dirty_modes().iter().copied().collect(),
                    can_undo: state.can_undo(),
                    can_redo: state.can_redo(),
                    permanent_count,
                    chaos_count,
                    entities: scene.entities.clone(),
                    viewport: state.viewport().clone(),
                    terrain: state.terrain().map(TerrainSummary::from_delta),
                    decal_count: state.decals().decals.len(),
                    foliage_count: state.foliage().instances.len(),
                    nav_point_count: state.navigation().main_route.points.len(),
                    nav_checkpoint_count: state.navigation().checkpoints.len(),
                    nav_has_pit: state.navigation().pit_point.is_some(),
                    spline_count: state.splines().splines.len(),
                },
            })
        }
    }
}

fn resolve_catalog(
    cached: Option<&UniversalCatalog>,
    cache_dir: Option<PathBuf>,
) -> Result<UniversalCatalog, String> {
    if let Some(c) = cached {
        return Ok(c.clone());
    }
    let dir = cache_dir.unwrap_or_else(default_kit_cache_dir);
    load_catalog_cache(&dir).map_err(|e| format!("catalog not indexed yet: {e}"))
}

fn summarize_catalog(c: &UniversalCatalog) -> CatalogSummary {
    let decals_count = c.textures.iter().filter(|t| t.is_decal).count();
    let cats: BTreeSet<String> = c.objects.iter().map(|o| o.category.clone()).collect();
    CatalogSummary {
        indexed: true,
        archives_scanned: c.archives_scanned,
        templates_count: c.track_templates.len(),
        objects_count: c.objects.len(),
        materials_count: c.materials.len(),
        textures_count: c.textures.len(),
        decals_count,
        object_categories: cats.into_iter().collect(),
        elapsed_ms: c.elapsed_ms,
    }
}

fn scan_projects_dir(dir: &Path) -> Vec<ProjectCardSummary> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() && path.extension().and_then(|s| s.to_str()) == Some("eodproj") {
            if let Ok(proj) = load_project_bundle(&path) {
                out.push(ProjectCardSummary {
                    bundle_dir: path,
                    name: proj.settings.name,
                    slug: proj.settings.slug,
                    description: proj.settings.description,
                    author: proj.settings.author,
                    version: proj.settings.version,
                    track_count: proj.tracks.len(),
                    active_track_id: proj.active_track_id,
                });
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn export_texture_thumb(
    disc_dir: &Path,
    cache_dir: &Path,
    archive_rel: &str,
    member: &str,
) -> Result<PathBuf, String> {
    let thumbs_dir = cache_dir.join("thumbs");
    fs::create_dir_all(&thumbs_dir).map_err(|e| e.to_string())?;
    let safe_key: String = format!("{archive_rel}__{member}")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let out_path = thumbs_dir.join(format!("{safe_key}.png"));
    if out_path.is_file() {
        return Ok(out_path);
    }

    let arc_path = disc_dir.join(archive_rel);
    let arc = Rst0Archive::open(&arc_path, false).map_err(|e| e.to_string())?;
    let entry = arc
        .find(member)
        .ok_or_else(|| format!("member `{member}` not found in `{archive_rel}`"))?;
    let bytes = arc
        .member_bytes(entry)
        .ok_or_else(|| format!("member `{member}` out of bounds"))?;
    let decoded = decode_texture(bytes, true).map_err(|e| e.to_string())?;
    write_png_thumbnail(&decoded, 128, &out_path).map_err(|e| e.to_string())?;
    Ok(out_path)
}
