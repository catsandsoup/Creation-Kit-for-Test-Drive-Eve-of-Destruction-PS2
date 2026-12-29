//! Single-owner `StudioState` executing `StudioCommand`s with dirty tracking and atomic Undo/Redo.

use crate::commands::StudioCommand;
use eod_formats::{
    create_project_bundle, detect_retail_install, load_project_bundle, move_bundle_to_trash,
    query_catalog, save_project_bundle, scan_universal_library, slugify, track_id,
    AssetSearchResult, BundleError, EodProjectFile, IndexError, MenuPictures, TrackEntry,
    UniversalCatalog,
};
use serde::{Deserialize, Serialize};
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

/// Single-owner document state for EOD Creation Kit.
#[derive(Debug, Default)]
pub struct StudioState {
    bundle_dir: Option<PathBuf>,
    project: Option<EodProjectFile>,
    catalog: Option<UniversalCatalog>,
    dirty: bool,
    undo_stack: Vec<EodProjectFile>,
    redo_stack: Vec<EodProjectFile>,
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

    pub fn catalog(&self) -> Option<&UniversalCatalog> {
        self.catalog.as_ref()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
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
                self.bundle_dir = Some(bundle_dir.clone());
                self.project = Some(project);
                self.dirty = false;
                self.undo_stack.clear();
                self.redo_stack.clear();
                Ok(CommandOutcome {
                    message: format!("Created project bundle at {}", bundle_dir.display()),
                    bundle_dir: Some(bundle_dir),
                    dirty: false,
                    search_result: None,
                })
            }
            StudioCommand::OpenProject { bundle_dir } => {
                let project = load_project_bundle(&bundle_dir)?;
                self.bundle_dir = Some(bundle_dir.clone());
                self.project = Some(project);
                self.dirty = false;
                self.undo_stack.clear();
                self.redo_stack.clear();
                Ok(CommandOutcome {
                    message: format!("Opened project bundle at {}", bundle_dir.display()),
                    bundle_dir: Some(bundle_dir),
                    dirty: false,
                    search_result: None,
                })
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
                Ok(CommandOutcome {
                    message: "Updated project settings".to_string(),
                    bundle_dir: self.bundle_dir.clone(),
                    dirty: true,
                    search_result: None,
                })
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
                self.dirty = true;
                Ok(CommandOutcome {
                    message: format!("Added track `{tid}`"),
                    bundle_dir: self.bundle_dir.clone(),
                    dirty: true,
                    search_result: None,
                })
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
                Ok(CommandOutcome {
                    message: format!("Removed track `{track_id}`"),
                    bundle_dir: self.bundle_dir.clone(),
                    dirty: true,
                    search_result: None,
                })
            }
            StudioCommand::SaveProject => {
                let bundle_dir = self
                    .bundle_dir
                    .as_ref()
                    .ok_or(StudioError::NoProjectOpen)?;
                let proj = self.project.as_ref().ok_or(StudioError::NoProjectOpen)?;
                save_project_bundle(bundle_dir, proj)?;
                self.dirty = false;
                Ok(CommandOutcome {
                    message: format!("Saved project to {}", bundle_dir.display()),
                    bundle_dir: Some(bundle_dir.clone()),
                    dirty: false,
                    search_result: None,
                })
            }
            StudioCommand::RemoveProjectToTrash {
                bundle_dir,
                trash_dir,
            } => {
                let trashed = move_bundle_to_trash(&bundle_dir, trash_dir.as_deref())?;
                if self.bundle_dir.as_deref() == Some(bundle_dir.as_path()) {
                    self.bundle_dir = None;
                    self.project = None;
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
                if let Some(curr) = self.project.replace(prev) {
                    self.redo_stack.push(curr);
                }
                self.dirty = true;
                Ok(CommandOutcome {
                    message: "Undid last change".to_string(),
                    bundle_dir: self.bundle_dir.clone(),
                    dirty: true,
                    search_result: None,
                })
            }
            StudioCommand::Redo => {
                let next = self.redo_stack.pop().ok_or(StudioError::NothingToRedo)?;
                if let Some(curr) = self.project.replace(next) {
                    self.undo_stack.push(curr);
                }
                self.dirty = true;
                Ok(CommandOutcome {
                    message: "Redid change".to_string(),
                    bundle_dir: self.bundle_dir.clone(),
                    dirty: true,
                    search_result: None,
                })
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
                Ok(CommandOutcome {
                    message: msg,
                    bundle_dir: self.bundle_dir.clone(),
                    dirty: self.dirty,
                    search_result: None,
                })
            }
            StudioCommand::QueryAssetCatalog { query } => {
                let catalog = self.catalog.as_ref().ok_or(StudioError::CatalogNotIndexed)?;
                let result = query_catalog(catalog, &query);
                Ok(CommandOutcome {
                    message: format!("{} / {} matched", result.matched_count, result.total_in_tab),
                    bundle_dir: self.bundle_dir.clone(),
                    dirty: self.dirty,
                    search_result: Some(result),
                })
            }
        }
    }

    fn push_undo_snapshot(&mut self) -> Result<(), StudioError> {
        let curr = self.project.as_ref().ok_or(StudioError::NoProjectOpen)?;
        self.undo_stack.push(curr.clone());
        self.redo_stack.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eod_formats::{GameMode, InitialGroundPlanePreset, TrackOrigin, WeatherPreset};
    use tempfile::tempdir;

    #[test]
    fn command_lifecycle_dirty_undo_redo_save_and_trash() {
        let tmp = tempdir().unwrap();
        let mut studio = StudioState::new();

        let create_cmd = StudioCommand::CreateProject {
            parent_dir: tmp.path().to_path_buf(),
            project_name: "Forest Rally".into(),
            description: "Initial".into(),
            author: "Modder".into(),
            version: "1.0.0".into(),
            first_track_name: "Track 1".into(),
            game_mode: GameMode::Racing,
            weather: WeatherPreset::BrightDay,
            origin: TrackOrigin::Blank {
                initial_ground_plane: InitialGroundPlanePreset::Km5,
            },
        };
        // Verify JSON serialization round-trip of StudioCommand.
        let serialized = serde_json::to_string(&create_cmd).unwrap();
        let deserialized: StudioCommand = serde_json::from_str(&serialized).unwrap();
        assert_eq!(create_cmd, deserialized);

        let created = studio.dispatch(create_cmd).unwrap();
        assert!(!created.dirty);
        let bundle_dir = created.bundle_dir.unwrap();

        studio
            .dispatch(StudioCommand::UpdateProjectSettings {
                description: Some("Edited".into()),
                author: None,
                version: Some("1.1.0".into()),
                thumbnail_path: None,
            })
            .unwrap();
        assert!(studio.is_dirty());
        assert_eq!(studio.project().unwrap().settings.description, "Edited");

        studio.dispatch(StudioCommand::Undo).unwrap();
        assert_eq!(studio.project().unwrap().settings.description, "Initial");

        studio.dispatch(StudioCommand::Redo).unwrap();
        assert_eq!(studio.project().unwrap().settings.description, "Edited");

        studio
            .dispatch(StudioCommand::AddTrack {
                track_name: "Stage2".into(),
                game_mode: GameMode::Derby,
                weather: WeatherPreset::Sunset,
                origin: TrackOrigin::Blank {
                    initial_ground_plane: InitialGroundPlanePreset::Km10,
                },
            })
            .unwrap();
        assert_eq!(studio.project().unwrap().tracks.len(), 2);

        studio.dispatch(StudioCommand::SaveProject).unwrap();
        assert!(!studio.is_dirty());

        let trash_dir = tmp.path().join("trash");
        studio
            .dispatch(StudioCommand::RemoveProjectToTrash {
                bundle_dir: bundle_dir.clone(),
                trash_dir: Some(trash_dir),
            })
            .unwrap();
        assert!(studio.project().is_none());
        assert!(!bundle_dir.exists());
    }
}
