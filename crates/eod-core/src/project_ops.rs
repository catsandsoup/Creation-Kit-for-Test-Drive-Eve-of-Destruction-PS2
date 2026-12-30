//! Project lifecycle & track management command handlers (`WF2-START-01`).

use crate::commands::TrackEditMode;
use crate::scene_ops::{active_track_folder, initial_scene_for_project};
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{
    create_project_bundle, load_decal_container, load_foliage_painter, load_navigation,
    load_project_bundle, load_splines, load_terrain_delta, load_track_scene, move_bundle_to_trash,
    save_decal_container, save_foliage_painter, save_navigation, save_project_bundle, save_splines,
    save_terrain_delta, save_track_scene, slugify, track_id, DecalContainerFile, EodProjectFile,
    GameMode, MenuPictures, NavigationFile, SplineFile, TerrainDeltaFile,
    TrackEntry, TrackOrigin, TrackSceneFile, WeatherPreset, DEFAULT_TERRAIN_EXTENT_M, DEFAULT_TERRAIN_GRID_N,
};
use std::path::PathBuf;
use std::sync::Arc;

impl StudioState {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exec_create_project(
        &mut self,
        parent_dir: PathBuf,
        project_name: String,
        description: String,
        author: String,
        version: String,
        first_track_name: String,
        game_mode: GameMode,
        weather: WeatherPreset,
        origin: TrackOrigin,
    ) -> Result<CommandOutcome, StudioError> {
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
        let terrain = TerrainDeltaFile::empty(DEFAULT_TERRAIN_GRID_N, DEFAULT_TERRAIN_EXTENT_M);
        save_track_scene(&bundle_dir, &folder, &scene)?;
        save_terrain_delta(&bundle_dir, &folder, &terrain)?;
        self.reset_open_project(bundle_dir.clone(), project, scene, terrain);
        Ok(self.outcome(format!("Created project bundle at {}", bundle_dir.display())))
    }

    pub(crate) fn exec_open_project(
        &mut self,
        bundle_dir: PathBuf,
    ) -> Result<CommandOutcome, StudioError> {
        let project = load_project_bundle(&bundle_dir)?;
        let tid = project.active_track_id.clone().unwrap_or_default();
        let folder = active_track_folder(&project);
        let mut scene = load_track_scene(&bundle_dir, &folder, &tid)?;
        if scene.entities.is_empty() && scene.removed_retail.is_empty() {
            let seeded = initial_scene_for_project(&project, &tid);
            if !seeded.entities.is_empty() {
                scene = seeded;
                let _ = save_track_scene(&bundle_dir, &folder, &scene);
            }
        }
        let terrain = load_terrain_delta(&bundle_dir, &folder)?;
        let decals = load_decal_container(&bundle_dir, &folder)?;
        let foliage = load_foliage_painter(&bundle_dir, &folder)?;
        let navigation = load_navigation(&bundle_dir, &folder)?;
        let splines = load_splines(&bundle_dir, &folder)?;
        self.reset_open_project(bundle_dir.clone(), project, scene, terrain);
        self.decals = decals;
        self.foliage = Arc::new(foliage);
        self.navigation = navigation;
        self.splines = splines;
        Ok(self.outcome(format!("Opened project bundle at {}", bundle_dir.display())))
    }

    pub(crate) fn exec_update_project_settings(
        &mut self,
        description: Option<String>,
        author: Option<String>,
        version: Option<String>,
        thumbnail_path: Option<Option<String>>,
    ) -> Result<CommandOutcome, StudioError> {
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

    pub(crate) fn exec_add_track(
        &mut self,
        track_name: String,
        game_mode: GameMode,
        weather: WeatherPreset,
        origin: TrackOrigin,
    ) -> Result<CommandOutcome, StudioError> {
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
        self.scene = Some(initial_scene_for_project(proj, &tid));
        self.terrain = Some(Arc::new(TerrainDeltaFile::empty(DEFAULT_TERRAIN_GRID_N, DEFAULT_TERRAIN_EXTENT_M)));
        self.decals = DecalContainerFile::default();
        self.foliage = Arc::default();
        self.navigation = NavigationFile::default();
        self.splines = SplineFile::default();
        self.dirty = true;
        self.record_new_track();
        Ok(self.outcome(format!("Added track `{tid}`")))
    }

    pub(crate) fn exec_remove_track(&mut self, track_id: String) -> Result<CommandOutcome, StudioError> {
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

    pub(crate) fn exec_save_project(&mut self) -> Result<CommandOutcome, StudioError> {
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
            if let Some(terrain) = &self.terrain {
                save_terrain_delta(&bundle_dir, &folder, terrain)?;
            }
            save_decal_container(&bundle_dir, &folder, &self.decals)?;
            save_foliage_painter(&bundle_dir, &folder, &self.foliage)?;
            save_navigation(&bundle_dir, &folder, &self.navigation)?;
            save_splines(&bundle_dir, &folder, &self.splines)?;
        }
        self.dirty_modes.clear();
        self.dirty = false;
        Ok(self.outcome(format!("Saved project to {}", bundle_dir.display())))
    }

    pub(crate) fn exec_remove_project_to_trash(
        &mut self,
        bundle_dir: PathBuf,
        trash_dir: Option<PathBuf>,
    ) -> Result<CommandOutcome, StudioError> {
        let trashed = move_bundle_to_trash(&bundle_dir, trash_dir.as_deref())?;
        if self.bundle_dir.as_deref() == Some(bundle_dir.as_path()) {
            self.clear_open_project();
        }
        Ok(CommandOutcome {
            message: format!("Moved project to Trash: {}", trashed.display()),
            bundle_dir: Some(trashed),
            dirty: false,
            search_result: None,
        })
    }

    fn reset_open_project(
        &mut self,
        bundle_dir: PathBuf,
        project: EodProjectFile,
        scene: TrackSceneFile,
        terrain: TerrainDeltaFile,
    ) {
        self.bundle_dir = Some(bundle_dir);
        self.project = Some(project);
        self.scene = Some(scene);
        self.terrain = Some(Arc::new(terrain));
        self.decals = DecalContainerFile::default();
        self.foliage = Arc::default();
        self.navigation = NavigationFile::default();
        self.splines = SplineFile::default();
        self.active_mode = TrackEditMode::SceneEdit;
        self.dirty_modes.clear();
        self.dirty = false;
        self.clear_undo_history();
    }
}
