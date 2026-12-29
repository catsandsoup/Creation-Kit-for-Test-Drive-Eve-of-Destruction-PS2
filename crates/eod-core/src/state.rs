//! Single-owner `StudioState` executing `StudioCommand`s with per-mode dirty tracking and atomic Undo/Redo.

use crate::commands::{StudioCommand, TrackEditMode};
use crate::live_delta::LiveDeltaOp;
use crate::scene_ops::{active_track_folder, initial_scene_for_project};
use crate::viewport_state::ViewportToolState;
use eod_formats::{
    create_project_bundle, detect_retail_install, load_project_bundle, load_track_scene,
    move_bundle_to_trash, query_catalog, save_project_bundle, save_track_scene,
    scan_universal_library, slugify, track_id, AssetSearchResult, BundleError, EodProjectFile,
    IndexError, MenuPictures, SceneError, TrackEntry, TrackSceneFile, UniversalCatalog,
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
}

/// Single-owner document state for EOD Creation Kit.
#[derive(Debug)]
pub struct StudioState {
    pub(crate) bundle_dir: Option<PathBuf>,
    pub(crate) project: Option<EodProjectFile>,
    pub(crate) scene: Option<TrackSceneFile>,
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
        });
        self.redo_stack.clear();
        Ok(())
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
            } => {
                let project = EodProjectFile::new(
                    project_name,
                    description,
                    author,
                    version,
                    first_track_name,
                    game_mode,
                    weather,
                    origin,
                );
                let bundle_dir = create_project_bundle(&parent_dir, &project)?;
                let tid = project.active_track_id.clone().unwrap_or_default();
                let folder = active_track_folder(&project);
                let scene = initial_scene_for_project(&project, &tid);
                save_track_scene(&bundle_dir, &folder, &scene)?;
                self.bundle_dir = Some(bundle_dir.clone());
                self.project = Some(project);
                self.scene = Some(scene);
                self.active_mode = TrackEditMode::SceneEdit;
                self.dirty_modes.clear();
                self.dirty = false;
                self.undo_stack.clear();
                self.redo_stack.clear();
                Ok(self.outcome(format!("Created project bundle at {}", bundle_dir.display())))
            }
            StudioCommand::OpenProject { bundle_dir } => {
                let project = load_project_bundle(&bundle_dir)?;
                let tid = project.active_track_id.clone().unwrap_or_default();
                let folder = active_track_folder(&project);
                let mut scene = load_track_scene(&bundle_dir, &folder, &tid)?;
                if scene.entities.is_empty() {
                    let seeded = initial_scene_for_project(&project, &tid);
                    if !seeded.entities.is_empty() {
                        scene = seeded;
                        let _ = save_track_scene(&bundle_dir, &folder, &scene);
                    }
                }
                self.bundle_dir = Some(bundle_dir.clone());
                self.project = Some(project);
                self.scene = Some(scene);
                self.active_mode = TrackEditMode::SceneEdit;
                self.dirty_modes.clear();
                self.dirty = false;
                self.undo_stack.clear();
                self.redo_stack.clear();
                Ok(self.outcome(format!("Opened project bundle at {}", bundle_dir.display())))
            }
            StudioCommand::UpdateProjectSettings {
                description,
                author,
                version,
                thumbnail_path,
            } => {
                self.push_undo_snapshot()?;
                let proj = self.project.as_mut().ok_or(StudioError::NoProjectOpen)?;
                if let Some(d) = description {
                    proj.settings.description = d;
                }
                if let Some(a) = author {
                    proj.settings.author = a;
                }
                if let Some(v) = version {
                    proj.settings.version = v;
                }
                if let Some(t) = thumbnail_path {
                    proj.settings.thumbnail_path = t;
                }
                self.dirty = true;
                Ok(self.outcome("Updated project settings".to_string()))
            }
            StudioCommand::AddTrack {
                track_name,
                game_mode,
                weather,
                origin,
            } => {
                if track_name.trim().is_empty() || track_name.contains(' ') {
                    return Err(StudioError::InvalidTrackName(track_name));
                }
                let proj_slug = self
                    .project
                    .as_ref()
                    .ok_or(StudioError::NoProjectOpen)?
                    .settings
                    .slug
                    .clone();
                let tid = track_id(&proj_slug, &track_name);
                if self
                    .project
                    .as_ref()
                    .unwrap()
                    .tracks
                    .iter()
                    .any(|t| t.track_id == tid)
                {
                    return Err(StudioError::DuplicateTrack(tid));
                }
                self.push_undo_snapshot()?;
                let track_slug = slugify(&track_name);
                let entry = TrackEntry {
                    name: track_name,
                    track_id: tid.clone(),
                    folder: format!("source/tracks/{track_slug}/"),
                    game_mode,
                    weather,
                    origin,
                    menu_pictures: MenuPictures::default(),
                };
                let proj = self.project.as_mut().unwrap();
                proj.tracks.push(entry);
                proj.active_track_id = Some(tid.clone());
                self.scene = Some(TrackSceneFile::empty(&tid));
                self.dirty = true;
                Ok(self.outcome(format!("Added track `{tid}`")))
            }
            StudioCommand::RemoveTrack { track_id } => {
                let proj = self.project.as_ref().ok_or(StudioError::NoProjectOpen)?;
                if proj.active_track_id.as_deref() == Some(track_id.as_str()) {
                    return Err(StudioError::CannotRemoveActiveTrack(track_id));
                }
                if !proj.tracks.iter().any(|t| t.track_id == track_id) {
                    return Err(StudioError::TrackNotFound(track_id));
                }
                self.push_undo_snapshot()?;
                self.project
                    .as_mut()
                    .unwrap()
                    .tracks
                    .retain(|t| t.track_id != track_id);
                self.dirty = true;
                Ok(self.outcome(format!("Removed track `{track_id}`")))
            }
            StudioCommand::SaveProject => {
                let bundle_dir = self
                    .bundle_dir
                    .as_ref()
                    .ok_or(StudioError::NoProjectOpen)?
                    .clone();
                let proj = self.project.as_ref().ok_or(StudioError::NoProjectOpen)?;
                save_project_bundle(&bundle_dir, proj)?;
                if let Some(scene) = &self.scene {
                    let folder = active_track_folder(proj);
                    save_track_scene(&bundle_dir, &folder, scene)?;
                }
                self.dirty_modes.clear();
                self.dirty = false;
                Ok(self.outcome(format!("Saved project to {}", bundle_dir.display())))
            }
            StudioCommand::RemoveProjectToTrash {
                bundle_dir,
                trash_dir,
            } => {
                let trashed = move_bundle_to_trash(&bundle_dir, trash_dir.as_deref())?;
                if self.bundle_dir.as_deref() == Some(bundle_dir.as_path()) {
                    self.bundle_dir = None;
                    self.project = None;
                    self.scene = None;
                    self.dirty_modes.clear();
                    self.dirty = false;
                    self.undo_stack.clear();
                    self.redo_stack.clear();
                }
                Ok(CommandOutcome {
                    message: format!("Moved project to Trash: {}", trashed.display()),
                    bundle_dir: Some(trashed),
                    dirty: false,
                    search_result: None,
                })
            }
            StudioCommand::Undo => {
                let prev = self.undo_stack.pop().ok_or(StudioError::NothingToUndo)?;
                if let Some(curr_proj) = self.project.replace(prev.project) {
                    let curr_scene = self.scene.take();
                    self.redo_stack.push(UndoSnapshot {
                        project: curr_proj,
                        scene: curr_scene,
                    });
                }
                self.scene = prev.scene;
                self.mark_mode_dirty(self.active_mode);
                self.record_full_resync();
                Ok(self.outcome("Undid last change".to_string()))
            }
            StudioCommand::Redo => {
                let next = self.redo_stack.pop().ok_or(StudioError::NothingToRedo)?;
                if let Some(curr_proj) = self.project.replace(next.project) {
                    let curr_scene = self.scene.take();
                    self.undo_stack.push(UndoSnapshot {
                        project: curr_proj,
                        scene: curr_scene,
                    });
                }
                self.scene = next.scene;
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
        }
    }
}
