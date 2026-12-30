//! Cut, copy, paste and duplicate (`WF2-EDIT-01`). Every one that changes the track is one Undo step.

use crate::commands::TrackEditMode;
use crate::live_delta::LiveDeltaOp;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{EntityLayer, SceneEntity};
use std::path::PathBuf;

/// How far beside the original a copy goes, so that it can be seen.
const BESIDE_M: f32 = 2.0;

#[derive(Debug, Clone)]
pub(crate) struct Clipboard {
    entity: SceneEntity,
    /// Imported models live inside their project.
    from: Option<PathBuf>,
    /// Copies that already stand next to where the object was taken from.
    taken: u32,
}

impl StudioState {
    pub fn can_paste(&self) -> bool {
        self.clipboard.is_some()
    }

    pub(crate) fn exec_copy_entity(&mut self, entity_id: u64) -> Result<CommandOutcome, StudioError> {
        let entity = self.entity(entity_id)?.clone();
        let name = entity.name.clone();
        self.clipboard = Some(Clipboard { entity, from: self.bundle_dir.clone(), taken: 1 });
        Ok(self.outcome(format!("Copied `{name}`")))
    }

    pub(crate) fn exec_cut_entity(&mut self, entity_id: u64) -> Result<CommandOutcome, StudioError> {
        let entity = self.entity(entity_id)?.clone();
        self.exec_delete_entity(entity_id)?;
        let name = entity.name.clone();
        // Its place is free, so the first paste goes right back there.
        self.clipboard = Some(Clipboard { entity, from: self.bundle_dir.clone(), taken: 0 });
        Ok(self.outcome(format!("Cut `{name}`")))
    }

    /// Puts the object at `position`, or next to where it was taken from.
    pub(crate) fn exec_paste_entity(&mut self, position: Option<[f32; 3]>) -> Result<CommandOutcome, StudioError> {
        if position.is_some_and(|p| p.iter().any(|c| !c.is_finite())) {
            return Err(StudioError::InvalidTransform);
        }
        let mut clip = self.clipboard.clone().ok_or(StudioError::NothingCopied)?;
        let imported = clip.entity.asset_key.as_deref().is_some_and(|k| k.starts_with("custom/"));
        if imported && clip.from != self.bundle_dir {
            return Err(StudioError::ModelOfAnotherProject(clip.entity.name));
        }
        let mut copy = clip.entity.clone();
        match position {
            Some(p) => {
                copy.transform[12..15].copy_from_slice(&p);
                copy.transform = crate::stand::stand(copy.transform, copy.asset_key.as_deref());
            }
            None => {
                copy.transform[12] += BESIDE_M * clip.taken as f32;
                clip.taken += 1;
            }
        }
        let name = copy.name.clone();
        self.insert_copy(copy)?;
        self.clipboard = Some(clip);
        Ok(self.outcome(format!("Pasted {name}")))
    }

    pub(crate) fn exec_duplicate_entity(&mut self, entity_id: u64) -> Result<CommandOutcome, StudioError> {
        let mut copy = self.entity(entity_id)?.clone();
        let message = format!("Duplicated {}", copy.name);
        copy.name = format!("{} Copy", copy.name);
        copy.transform[12] += BESIDE_M;
        self.insert_copy(copy)?;
        Ok(self.outcome(message))
    }

    fn entity(&self, id: u64) -> Result<&SceneEntity, StudioError> {
        let scene = self.scene.as_ref().ok_or(StudioError::NoProjectOpen)?;
        scene.entities.iter().find(|e| e.id == id).ok_or(StudioError::EntityNotFound(id))
    }

    fn insert_copy(&mut self, mut copy: SceneEntity) -> Result<u64, StudioError> {
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        copy.id = scene.next_entity_id;
        scene.next_entity_id += 1;
        copy.frozen = false;
        copy.retail_object = None; // the copy is a new object, not the track's own
        let id = copy.id;
        scene.entities.push(copy.clone());
        if copy.layer == EntityLayer::Permanent {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntitySpawn { entity: copy });
        Ok(id)
    }
}
