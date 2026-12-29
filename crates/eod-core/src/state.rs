//! Single-owner `StudioState` executing `StudioCommand`s with per-mode dirty tracking and atomic Undo/Redo.

use crate::commands::{StudioCommand, TrackEditMode};
use crate::live_delta::LiveDeltaOp;
use crate::viewport_state::ViewportToolState;
use eod_formats::{
    detect_retail_install, query_catalog, scan_universal_library, AssetSearchResult, BundleError,
    DecalContainerFile, DecalError, EodProjectFile, FoliageError, FoliagePainterFile, IndexError,
    NavigationError, NavigationFile, SceneError, SplineFile, SplineFileError, TerrainDeltaFile,
    TerrainError, TrackSceneFile, UniversalCatalog,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StudioError {
    #[error("no project is currently open")]
    NoProjectOpen,
    #[error("track name `{0}` cannot contain spaces (WF2 rule)")]
    InvalidTrackName(String),
    #[error("track `{0}` already exists in this project")]
    DuplicateTrack(String),
    #[error("track `{0}` not found in this project")]
    TrackNotFound(String),
    #[error("cannot remove the currently active track `{0}` — switch tracks first")]
    CannotRemoveActiveTrack(String),
    #[error("entity #{0} not found in active scene")]
    EntityNotFound(u64),
    #[error("entity #{0} is frozen — unfreeze it before editing or deleting")]
    EntityFrozen(u64),
    #[error("invalid affine transform matrix (NaN, infinite, or singular)")]
    InvalidTransform,
    #[error("invalid viewport parameter: {0}")]
    InvalidViewportParam(String),
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
    #[error("retail disc folder not found — configure `eod-recomp` disc path first")]
    RetailDiscNotFound,
    #[error("retail asset catalog not indexed yet — run IndexRetailAssets first")]
    CatalogNotIndexed,
    #[error("bundle error: {0}")]
    Bundle(#[from] BundleError),
    #[error("scene error: {0}")]
    Scene(#[from] SceneError),
    #[error("terrain error: {0}")]
    Terrain(#[from] TerrainError),
    #[error("decal error: {0}")]
    Decal(#[from] DecalError),
    #[error("foliage error: {0}")]
    Foliage(#[from] FoliageError),
    #[error("navigation error: {0}")]
    Navigation(#[from] NavigationError),
    #[error("spline error: {0}")]
    Spline(#[from] SplineFileError),
    #[error("retail index error: {0}")]
    RetailIndex(#[from] IndexError),
}

/// Summary returned after executing a `StudioCommand`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_dir: Option<PathBuf>,
    pub dirty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_result: Option<AssetSearchResult>,
}

#[derive(Debug, Clone)]
struct UndoSnapshot {
    project: EodProjectFile,
    scene: Option<TrackSceneFile>,
    terrain: Option<TerrainDeltaFile>,
    decals: DecalContainerFile,
    foliage: FoliagePainterFile,
    navigation: NavigationFile,
    splines: SplineFile,
}

/// Single-owner document state for EOD Creation Kit.
#[derive(Debug)]
pub struct StudioState {
    pub(crate) bundle_dir: Option<PathBuf>,
    pub(crate) project: Option<EodProjectFile>,
    pub(crate) scene: Option<TrackSceneFile>,
    pub(crate) terrain: Option<TerrainDeltaFile>,
    pub(crate) decals: DecalContainerFile,
    pub(crate) foliage: FoliagePainterFile,
    pub(crate) navigation: NavigationFile,
    pub(crate) splines: SplineFile,
    pub(crate) catalog: Option<UniversalCatalog>,
    pub(crate) active_mode: TrackEditMode,
    pub(crate) dirty_modes: BTreeSet<TrackEditMode>,
    pub(crate) viewport: ViewportToolState,
    pub(crate) scene_revision: u64,
    pub(crate) pending_deltas: Vec<LiveDeltaOp>,
    pub(crate) dirty: bool,
    undo_stack: Vec<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
}

impl Default for StudioState {
    fn default() -> Self {
        Self {
            bundle_dir: None,
            project: None,
            scene: None,
            terrain: None,
            decals: DecalContainerFile::default(),
            foliage: FoliagePainterFile::default(),
            navigation: NavigationFile::default(),
            splines: SplineFile::default(),
            catalog: None,
            active_mode: TrackEditMode::SceneEdit,
            dirty_modes: BTreeSet::new(),
            viewport: ViewportToolState::default(),
            scene_revision: 0,
            pending_deltas: Vec::new(),
            dirty: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

impl StudioState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bundle_dir(&self) -> Option<&Path> {
        self.bundle_dir.as_deref()
    }

    pub fn project(&self) -> Option<&EodProjectFile> {
        self.project.as_ref()
    }

    pub fn scene(&self) -> Option<&TrackSceneFile> {
        self.scene.as_ref()
    }

    pub fn terrain(&self) -> Option<&TerrainDeltaFile> {
        self.terrain.as_ref()
    }

    pub fn decals(&self) -> &DecalContainerFile {
        &self.decals
    }

    pub fn foliage(&self) -> &FoliagePainterFile {
        &self.foliage
    }

    pub fn navigation(&self) -> &NavigationFile {
        &self.navigation
    }

    pub fn splines(&self) -> &SplineFile {
        &self.splines
    }

    pub fn catalog(&self) -> Option<&UniversalCatalog> {
        self.catalog.as_ref()
    }

    pub fn active_mode(&self) -> TrackEditMode {
        self.active_mode
    }

    pub fn viewport(&self) -> &ViewportToolState {
        &self.viewport
    }

    pub fn dirty_modes(&self) -> &BTreeSet<TrackEditMode> {
        &self.dirty_modes
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty || !self.dirty_modes.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub(crate) fn mark_mode_dirty(&mut self, mode: TrackEditMode) {
        self.dirty_modes.insert(mode);
        self.dirty = true;
    }

    pub(crate) fn outcome(&self, message: String) -> CommandOutcome {
        CommandOutcome {
            message,
            bundle_dir: self.bundle_dir.clone(),
            dirty: self.is_dirty(),
            search_result: None,
        }
    }

    pub(crate) fn push_undo_snapshot(&mut self) -> Result<(), StudioError> {
        let project = self.project.as_ref().ok_or(StudioError::NoProjectOpen)?.clone();
        self.undo_stack.push(UndoSnapshot {
            project,
            scene: self.scene.clone(),
            terrain: self.terrain.clone(),
            decals: self.decals.clone(),
            foliage: self.foliage.clone(),
            navigation: self.navigation.clone(),
            splines: self.splines.clone(),
        });
        self.redo_stack.clear();
        Ok(())
    }

    pub(crate) fn clear_undo_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub(crate) fn clear_open_project(&mut self) {
        self.bundle_dir = None;
        self.project = None;
        self.scene = None;
        self.terrain = None;
        self.dirty_modes.clear();
        self.dirty = false;
        self.clear_undo_history();
    }

    pub fn dispatch(&mut self, cmd: StudioCommand) -> Result<CommandOutcome, StudioError> {
        match cmd {
            StudioCommand::CreateProject {
                parent_dir,
                project_name,
                description,
                author,
                version,
                first_track_name,
                game_mode,
                weather,
                origin,
            } => self.exec_create_project(
                parent_dir,
                project_name,
                description,
                author,
                version,
                first_track_name,
                game_mode,
                weather,
                origin,
            ),
            StudioCommand::OpenProject { bundle_dir } => self.exec_open_project(bundle_dir),
            StudioCommand::UpdateProjectSettings {
                description,
                author,
                version,
                thumbnail_path,
            } => self.exec_update_project_settings(description, author, version, thumbnail_path),
            StudioCommand::AddTrack {
                track_name,
                game_mode,
                weather,
                origin,
            } => self.exec_add_track(track_name, game_mode, weather, origin),
            StudioCommand::RemoveTrack { track_id } => self.exec_remove_track(track_id),
            StudioCommand::SaveProject => self.exec_save_project(),
            StudioCommand::RemoveProjectToTrash {
                bundle_dir,
                trash_dir,
            } => self.exec_remove_project_to_trash(bundle_dir, trash_dir),
            StudioCommand::Undo => {
                let prev = self.undo_stack.pop().ok_or(StudioError::NothingToUndo)?;
                if let Some(curr_proj) = self.project.replace(prev.project) {
                    self.redo_stack.push(UndoSnapshot {
                        project: curr_proj,
                        scene: self.scene.take(),
                        terrain: self.terrain.take(),
                        decals: std::mem::take(&mut self.decals),
                        foliage: std::mem::take(&mut self.foliage),
                        navigation: std::mem::take(&mut self.navigation),
                        splines: std::mem::take(&mut self.splines),
                    });
                }
                self.scene = prev.scene;
                self.terrain = prev.terrain;
                self.decals = prev.decals;
                self.foliage = prev.foliage;
                self.navigation = prev.navigation;
                self.splines = prev.splines;
                self.mark_mode_dirty(self.active_mode);
                self.record_full_resync();
                Ok(self.outcome("Undid last change".to_string()))
            }
            StudioCommand::Redo => {
                let next = self.redo_stack.pop().ok_or(StudioError::NothingToRedo)?;
                if let Some(curr_proj) = self.project.replace(next.project) {
                    self.undo_stack.push(UndoSnapshot {
                        project: curr_proj,
                        scene: self.scene.take(),
                        terrain: self.terrain.take(),
                        decals: std::mem::take(&mut self.decals),
                        foliage: std::mem::take(&mut self.foliage),
                        navigation: std::mem::take(&mut self.navigation),
                        splines: std::mem::take(&mut self.splines),
                    });
                }
                self.scene = next.scene;
                self.terrain = next.terrain;
                self.decals = next.decals;
                self.foliage = next.foliage;
                self.navigation = next.navigation;
                self.splines = next.splines;
                self.mark_mode_dirty(self.active_mode);
                self.record_full_resync();
                Ok(self.outcome("Redid change".to_string()))
            }
            StudioCommand::IndexRetailAssets {
                disc_dir,
                cache_dir,
            } => {
                let status = detect_retail_install(disc_dir.as_deref());
                let resolved_disc = status.disc_dir.ok_or(StudioError::RetailDiscNotFound)?;
                let target_cache = cache_dir.unwrap_or(status.cache_dir);
                let catalog = scan_universal_library(&resolved_disc, Some(&target_cache))?;
                let msg = format!(
                    "Indexed {} retail archives: {} templates, {} objects, {} textures, {} materials in {:.0}ms",
                    catalog.archives_scanned,
                    catalog.track_templates.len(),
                    catalog.objects.len(),
                    catalog.textures.len(),
                    catalog.materials.len(),
                    catalog.elapsed_ms
                );
                self.catalog = Some(catalog);
                Ok(self.outcome(msg))
            }
            StudioCommand::QueryAssetCatalog { query } => {
                let catalog = self.catalog.as_ref().ok_or(StudioError::CatalogNotIndexed)?;
                let result = query_catalog(catalog, &query);
                Ok(CommandOutcome {
                    message: format!("{} / {} matched", result.matched_count, result.total_in_tab),
                    bundle_dir: self.bundle_dir.clone(),
                    dirty: self.is_dirty(),
                    search_result: Some(result),
                })
            }
            StudioCommand::SetTrackEditMode { mode } => self.exec_set_mode(mode),
            StudioCommand::SpawnEntity {
                name,
                kind,
                layer,
                asset_key,
                transform,
            } => self.exec_spawn_entity(name, kind, layer, asset_key, transform),
            StudioCommand::SetEntityTransform {
                entity_id,
                transform,
            } => self.exec_set_transform(entity_id, transform),
            StudioCommand::UpdateEntityMeta {
                entity_id,
                name,
                visible,
                frozen,
                layer,
            } => self.exec_update_entity_meta(entity_id, name, visible, frozen, layer),
            StudioCommand::DuplicateEntity { entity_id } => self.exec_duplicate_entity(entity_id),
            StudioCommand::DeleteEntity { entity_id } => self.exec_delete_entity(entity_id),
            StudioCommand::CleanChaos => self.exec_clean_chaos(),
            StudioCommand::SaveCurrentMode => self.exec_save_current_mode(),
            StudioCommand::SaveAll => self.exec_save_all(),
            StudioCommand::SetViewportTool { tool } => self.exec_set_viewport_tool(tool),
            StudioCommand::SetGizmoSpace { space } => self.exec_set_gizmo_space(space),
            StudioCommand::ToggleGizmoSpace => self.exec_toggle_gizmo_space(),
            StudioCommand::SetSnapping { enabled, move_step, rotate_deg, scale_step, forge_snap } => {
                self.exec_set_snapping(enabled, move_step, rotate_deg, scale_step, forge_snap)
            }
            StudioCommand::ToggleSnapping => self.exec_toggle_snapping(),
            StudioCommand::DropEntityToGround { entity_id, ground_y, align_normal } => {
                self.exec_drop_entity_to_ground(entity_id, ground_y, align_normal)
            }
            StudioCommand::SnapEntityToForgeSocket { entity_id, target_entity_id, offset_local } => {
                self.exec_snap_entity_to_forge_socket(entity_id, target_entity_id, offset_local)
            }
            StudioCommand::AddRulerPoint { point } => self.exec_add_ruler_point(point),
            StudioCommand::MoveRulerPoint { index, point } => self.exec_move_ruler_point(index, point),
            StudioCommand::ClearRuler => self.exec_clear_ruler(),
            StudioCommand::SetViewportDisplay { selection_display, projection } => {
                self.exec_set_viewport_display(selection_display, projection)
            }
            StudioCommand::BatchSpawnEntities { layer, items } => {
                self.exec_batch_spawn_entities(layer, items)
            }
            StudioCommand::PaintTerrainStroke { brush, layer_index, x, z, radius_m, opacity, falloff, smooth_size } => {
                self.exec_paint_terrain(brush, layer_index, x, z, radius_m, opacity, falloff, smooth_size)
            }
            StudioCommand::FillTerrainLayer { layer_index } => self.exec_fill_terrain_layer(layer_index),
            StudioCommand::SculptTerrainStroke { tool, x, z, radius_m, strength, falloff, target_y, ramp_end } => {
                self.exec_sculpt_terrain(tool, x, z, radius_m, strength, falloff, target_y, ramp_end)
            }
            StudioCommand::SetTerrainHole { x, z, radius_m, punch_hole } => {
                self.exec_set_terrain_hole(x, z, radius_m, punch_hole)
            }
            StudioCommand::AddTerrainDecal { name, group, material_key, position, width_m, bend_points } => {
                self.exec_add_terrain_decal(name, group, material_key, position, width_m, bend_points)
            }
            StudioCommand::UpdateTerrainDecal { decal_id, priority, material_key, width_m, visible } => {
                self.exec_update_terrain_decal(decal_id, priority, material_key, width_m, visible)
            }
            StudioCommand::DeleteTerrainDecal { decal_id } => self.exec_delete_terrain_decal(decal_id),
            StudioCommand::AddDecalGroup { name } => self.exec_add_decal_group(name),
            StudioCommand::PaintFoliageStroke { asset_key, x, z, radius_m, density, seed, max_slope_deg, min_scale, max_scale } => {
                self.exec_paint_foliage_stroke(asset_key, x, z, radius_m, density, seed, max_slope_deg, min_scale, max_scale)
            }
            StudioCommand::EraseFoliageStroke { x, z, radius_m } => self.exec_erase_foliage_stroke(x, z, radius_m),
            StudioCommand::ClearFoliage => self.exec_clear_foliage(),
            StudioCommand::SetNavMainRoute { closed, points } => self.exec_set_nav_main_route(closed, points),
            StudioCommand::AddNavAltRoute { name, points } => self.exec_add_nav_alt_route(name, points),
            StudioCommand::AddNavCheckpointsEvenly { count } => self.exec_add_nav_checkpoints_evenly(count),
            StudioCommand::SetNavStartAndPit { start_sector_index, pit_point } => {
                self.exec_set_nav_start_and_pit(start_sector_index, pit_point)
            }
            StudioCommand::AddNavObstacle { pos, radius_m } => self.exec_add_nav_obstacle(pos, radius_m),
            StudioCommand::AddGenericSpline { name, closed, width_m, conformation, points } => {
                self.exec_add_generic_spline(name, closed, width_m, conformation, points)
            }
            StudioCommand::PlaceObjectsAlongSpline { spline_id, asset_key, spacing_m, lateral_offset_m, layer } => {
                self.exec_place_objects_along_spline(spline_id, asset_key, spacing_m, lateral_offset_m, layer)
            }
            StudioCommand::ImportCustomModel { obj_path, name, layer } => {
                self.exec_import_custom_model(obj_path, name, layer)
            }
            StudioCommand::ExportEodModPackage { out_path, mod_id, kind, retail_refs } => {
                self.exec_export_eodmod_package(out_path, mod_id, kind, retail_refs)
            }
        }
    }
}
