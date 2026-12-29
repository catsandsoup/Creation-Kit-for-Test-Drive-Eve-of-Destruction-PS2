//! Scene-graph mutation handlers for `WF2-EDIT-01`.

use crate::commands::TrackEditMode;
use crate::live_delta::LiveDeltaOp;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{
    is_valid_affine_mat4, save_decal_container, save_foliage_painter, save_navigation,
    save_project_bundle, save_splines, save_terrain_delta, save_track_scene, EntityKind,
    EntityLayer, Mat4, SceneEntity,
};

impl StudioState {
    pub(crate) fn exec_set_mode(&mut self, mode: TrackEditMode) -> Result<CommandOutcome, StudioError> {
        self.active_mode = mode;
        Ok(self.outcome(format!("Switched mode to {mode:?}")))
    }

    pub(crate) fn exec_spawn_entity(
        &mut self,
        name: String,
        kind: EntityKind,
        layer: EntityLayer,
        asset_key: Option<String>,
        transform: Mat4,
    ) -> Result<CommandOutcome, StudioError> {
        if !is_valid_affine_mat4(&transform) {
            return Err(StudioError::InvalidTransform);
        }
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let id = scene.next_entity_id;
        scene.next_entity_id += 1;
        let entity = SceneEntity {
            id,
            name: name.clone(),
            kind,
            layer,
            asset_key,
            transform,
            visible: true,
            frozen: false,
            retail_object: None,
        };
        scene.entities.push(entity.clone());
        if layer == EntityLayer::Permanent {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntitySpawn { entity });
        Ok(self.outcome(format!("Placed `{name}` (#{id})")))
    }

    pub(crate) fn exec_set_transform(
        &mut self,
        entity_id: u64,
        transform: Mat4,
    ) -> Result<CommandOutcome, StudioError> {
        if !is_valid_affine_mat4(&transform) {
            return Err(StudioError::InvalidTransform);
        }
        {
            let scene = self.scene.as_ref().ok_or(StudioError::NoProjectOpen)?;
            let ent = scene
                .entities
                .iter()
                .find(|e| e.id == entity_id)
                .ok_or(StudioError::EntityNotFound(entity_id))?;
            if ent.frozen {
                return Err(StudioError::EntityFrozen(entity_id));
            }
        }
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let ent = scene
            .entities
            .iter_mut()
            .find(|e| e.id == entity_id)
            .ok_or(StudioError::EntityNotFound(entity_id))?;
        ent.transform = transform;
        let is_perm = ent.layer == EntityLayer::Permanent;
        if is_perm {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntityTransform {
            entity_id,
            transform,
            grabbing: self.gesture_is_open(),
        });
        Ok(self.outcome(format!("Updated transform for entity #{entity_id}")))
    }

    pub(crate) fn exec_update_entity_meta(
        &mut self,
        entity_id: u64,
        name: Option<String>,
        visible: Option<bool>,
        frozen: Option<bool>,
        layer: Option<EntityLayer>,
    ) -> Result<CommandOutcome, StudioError> {
        {
            let scene = self.scene.as_ref().ok_or(StudioError::NoProjectOpen)?;
            if !scene.entities.iter().any(|e| e.id == entity_id) {
                return Err(StudioError::EntityNotFound(entity_id));
            }
        }
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let ent = scene
            .entities
            .iter_mut()
            .find(|e| e.id == entity_id)
            .ok_or(StudioError::EntityNotFound(entity_id))?;
        let was_perm = ent.layer == EntityLayer::Permanent;
        if let Some(n) = name {
            ent.name = n;
        }
        if let Some(v) = visible {
            ent.visible = v;
        }
        if let Some(f) = frozen {
            ent.frozen = f;
        }
        if let Some(l) = layer {
            ent.layer = l;
        }
        let (m_name, m_vis, m_frz, m_layer) = (ent.name.clone(), ent.visible, ent.frozen, ent.layer);
        let now_perm = ent.layer == EntityLayer::Permanent;
        if was_perm || now_perm {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntityMeta {
            entity_id,
            name: m_name,
            visible: m_vis,
            frozen: m_frz,
            layer: m_layer,
        });
        Ok(self.outcome(format!("Updated entity #{entity_id}")))
    }

    pub(crate) fn exec_duplicate_entity(
        &mut self,
        entity_id: u64,
    ) -> Result<CommandOutcome, StudioError> {
        let orig = self
            .scene
            .as_ref()
            .ok_or(StudioError::NoProjectOpen)?
            .entities
            .iter()
            .find(|e| e.id == entity_id)
            .cloned()
            .ok_or(StudioError::EntityNotFound(entity_id))?;
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let new_id = scene.next_entity_id;
        scene.next_entity_id += 1;
        let mut copy = orig;
        copy.id = new_id;
        copy.name = format!("{} Copy", copy.name);
        copy.frozen = false;
        copy.retail_object = None; // the copy is a new object, not the track's own
        copy.transform[12] += 2.0; // offset +2m along X so duplicate is immediately visible
        let is_perm = copy.layer == EntityLayer::Permanent;
        scene.entities.push(copy.clone());
        if is_perm {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntitySpawn { entity: copy });
        Ok(self.outcome(format!("Duplicated entity #{entity_id} -> #{new_id}")))
    }

    pub(crate) fn exec_delete_entity(
        &mut self,
        entity_id: u64,
    ) -> Result<CommandOutcome, StudioError> {
        let (frozen, is_perm) = {
            let scene = self.scene.as_ref().ok_or(StudioError::NoProjectOpen)?;
            let ent = scene
                .entities
                .iter()
                .find(|e| e.id == entity_id)
                .ok_or(StudioError::EntityNotFound(entity_id))?;
            (ent.frozen, ent.layer == EntityLayer::Permanent)
        };
        if frozen {
            return Err(StudioError::EntityFrozen(entity_id));
        }
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        if let Some(at) = scene.entities.iter().position(|e| e.id == entity_id) {
            let gone = scene.entities.remove(at);
            scene.removed_retail.extend(gone.retail_object.map(|r| r.model_offset));
        }
        if is_perm {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntityDelete { entity_id });
        Ok(self.outcome(format!("Deleted entity #{entity_id}")))
    }

    pub(crate) fn exec_clean_chaos(&mut self) -> Result<CommandOutcome, StudioError> {
        let chaos_count = self
            .scene
            .as_ref()
            .ok_or(StudioError::NoProjectOpen)?
            .entities
            .iter()
            .filter(|e| e.layer == EntityLayer::Chaos)
            .count();
        if chaos_count == 0 {
            return Ok(self.outcome("No Chaos entities to clean".to_string()));
        }
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        scene.entities.retain(|e| e.layer != EntityLayer::Chaos);
        self.record_delta(LiveDeltaOp::ChaosClean);
        Ok(self.outcome(format!("Cleaned {chaos_count} Chaos entit{}", if chaos_count == 1 { "y" } else { "ies" })))
    }

    pub(crate) fn exec_save_current_mode(&mut self) -> Result<CommandOutcome, StudioError> {
        let bundle_dir = self
            .bundle_dir
            .as_ref()
            .ok_or(StudioError::NoProjectOpen)?
            .clone();
        let proj = self.project.as_ref().ok_or(StudioError::NoProjectOpen)?;
        let active_folder = active_track_folder(proj);

        if self.active_mode == TrackEditMode::SceneEdit {
            if let Some(scene) = &self.scene {
                save_track_scene(&bundle_dir, &active_folder, scene)?;
            }
        } else if self.active_mode == TrackEditMode::TerrainPaint {
            if let Some(terrain) = &self.terrain {
                save_terrain_delta(&bundle_dir, &active_folder, terrain)?;
            }
        } else if self.active_mode == TrackEditMode::TerrainDecals {
            save_decal_container(&bundle_dir, &active_folder, &self.decals)?;
        } else if self.active_mode == TrackEditMode::FoliagePaint {
            save_foliage_painter(&bundle_dir, &active_folder, &self.foliage)?;
        } else if self.active_mode == TrackEditMode::Navigation {
            save_navigation(&bundle_dir, &active_folder, &self.navigation)?;
        }
        save_project_bundle(&bundle_dir, proj)?;
        self.dirty_modes.remove(&self.active_mode);
        self.dirty = !self.dirty_modes.is_empty();
        Ok(self.outcome(format!("Saved {:?} changes", self.active_mode)))
    }

    pub(crate) fn exec_save_all(&mut self) -> Result<CommandOutcome, StudioError> {
        let bundle_dir = self
            .bundle_dir
            .as_ref()
            .ok_or(StudioError::NoProjectOpen)?
            .clone();
        let proj = self.project.as_ref().ok_or(StudioError::NoProjectOpen)?;
        let active_folder = active_track_folder(proj);

        if let Some(scene) = &self.scene {
            save_track_scene(&bundle_dir, &active_folder, scene)?;
        }
        if let Some(terrain) = &self.terrain {
            save_terrain_delta(&bundle_dir, &active_folder, terrain)?;
        }
        save_decal_container(&bundle_dir, &active_folder, &self.decals)?;
        save_foliage_painter(&bundle_dir, &active_folder, &self.foliage)?;
        save_navigation(&bundle_dir, &active_folder, &self.navigation)?;
        save_splines(&bundle_dir, &active_folder, &self.splines)?;
        save_project_bundle(&bundle_dir, proj)?;
        self.dirty_modes.clear();
        self.dirty = false;
        Ok(self.outcome("Saved all track and project changes".to_string()))
    }
}

pub(crate) fn active_track_folder(proj: &eod_formats::EodProjectFile) -> String {
    if let Some(tid) = &proj.active_track_id {
        if let Some(t) = proj.tracks.iter().find(|t| &t.track_id == tid) {
            return t.folder.clone();
        }
    }
    proj.tracks
        .first()
        .map(|t| t.folder.clone())
        .unwrap_or_else(|| "source/tracks/track_1/".to_string())
}

pub(crate) fn initial_scene_for_project(
    proj: &eod_formats::EodProjectFile,
    tid: &str,
) -> eod_formats::TrackSceneFile {
    let active = proj
        .tracks
        .iter()
        .find(|t| t.track_id == tid)
        .or_else(|| proj.tracks.first());
    if let Some(trk) = active {
        if let eod_formats::TrackOrigin::Template { environment, .. } = &trk.origin {
            return eod_formats::populate_scene_from_retail_template(None, environment, tid);
        }
    }
    eod_formats::TrackSceneFile::empty(tid)
}
