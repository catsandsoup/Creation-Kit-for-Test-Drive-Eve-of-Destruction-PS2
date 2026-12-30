//! Undo/Redo history. One entry per user action: a whole drag is a single step.

use crate::live_delta::LiveDeltaOp;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{
    DecalContainerFile, EodProjectFile, FoliagePainterFile, Mat4, NavigationFile, SplineFile,
    TerrainDeltaFile, TrackSceneFile,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Oldest steps are dropped past this, so a long session cannot eat all memory.
const MAX_UNDO_STEPS: usize = 200;

#[derive(Debug, Clone)]
struct Snapshot {
    project: EodProjectFile,
    scene: Option<TrackSceneFile>,
    /// Shared until the next brush stroke, so steps that leave the ground alone cost no memory.
    terrain: Option<Arc<TerrainDeltaFile>>,
    decals: DecalContainerFile,
    foliage: Arc<FoliagePainterFile>,
    navigation: NavigationFile,
    splines: SplineFile,
}

#[derive(Debug, Default)]
pub(crate) struct UndoHistory {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// A drag or brush stroke in progress: its first change already took the snapshot.
    gesture_open: bool,
    /// Steps made minus steps taken back; unlike `undo.len()` it does not stop at the limit.
    mark: u64,
}

impl StudioState {
    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    /// Goes up with every step and down with every Undo, so a later state can be compared to now.
    pub fn undo_mark(&self) -> u64 {
        self.history.mark
    }

    /// A drag or brush stroke has begun and not ended.
    pub fn gesture_is_open(&self) -> bool {
        self.history.gesture_open
    }

    fn moved_since_last_step(&self) -> Vec<(u64, Mat4)> {
        let before = self.history.undo.last().and_then(|s| s.scene.as_ref());
        let (Some(before), Some(now)) = (before, self.scene.as_ref()) else {
            return Vec::new();
        };
        let old: HashMap<u64, &Mat4> = before.entities.iter().map(|e| (e.id, &e.transform)).collect();
        let moved = now.entities.iter().filter(|e| old.get(&e.id).is_some_and(|t| **t != e.transform));
        moved.map(|e| (e.id, e.transform)).collect()
    }

    fn snapshot(&self) -> Result<Snapshot, StudioError> {
        Ok(Snapshot {
            project: self.project.clone().ok_or(StudioError::NoProjectOpen)?,
            scene: self.scene.clone(),
            terrain: self.terrain.clone(),
            decals: self.decals.clone(),
            foliage: self.foliage.clone(),
            navigation: self.navigation.clone(),
            splines: self.splines.clone(),
        })
    }

    fn restore(&mut self, s: Snapshot) {
        self.project = Some(s.project);
        self.scene = s.scene;
        let ground = std::mem::replace(&mut self.terrain, s.terrain);
        let parts = self.loose_parts();
        self.decals = s.decals;
        self.foliage = s.foliage;
        self.navigation = s.navigation;
        self.splines = s.splines;
        self.mark_mode_dirty(self.active_mode);
        self.record_full_resync();
        match (ground, &self.terrain) {
            (Some(was), Some(now)) if Arc::ptr_eq(&was, now) => {}
            (Some(was), _) => self.record_terrain_change(&was, None),
            (None, _) => {}
        }
        self.record_group_change(&parts);
    }

    /// Call before every change. Inside an open gesture only the first call records a step.
    pub(crate) fn push_undo_snapshot(&mut self) -> Result<(), StudioError> {
        if self.history.gesture_open {
            return Ok(());
        }
        let snap = self.snapshot()?;
        if self.history.undo.len() == MAX_UNDO_STEPS {
            self.history.undo.remove(0);
        }
        self.history.undo.push(snap);
        self.history.mark += 1;
        self.history.redo.clear();
        Ok(())
    }

    /// Takes the one snapshot for a drag or stroke; later changes join it until it ends.
    pub(crate) fn exec_begin_gesture(&mut self) -> Result<CommandOutcome, StudioError> {
        self.history.gesture_open = false;
        self.push_undo_snapshot()?;
        self.history.gesture_open = true;
        Ok(self.outcome("Started edit".to_string()))
    }

    /// Ends the gesture. `cancel` puts everything back and leaves no Undo or Redo entry.
    pub(crate) fn exec_end_gesture(&mut self, cancel: bool) -> Result<CommandOutcome, StudioError> {
        if !std::mem::take(&mut self.history.gesture_open) {
            return Err(StudioError::NothingToUndo);
        }
        if cancel {
            if let Some(prev) = self.history.undo.pop() {
                self.history.mark -= 1;
                self.restore(prev);
            }
            return Ok(self.outcome("Cancelled".to_string()));
        }
        // Positions sent mid-drag skipped the collision update; send where things came to rest.
        for (entity_id, transform) in self.moved_since_last_step() {
            self.record_delta(LiveDeltaOp::EntityTransform { entity_id, transform, grabbing: false });
        }
        Ok(self.outcome("Finished edit".to_string()))
    }

    pub(crate) fn exec_undo(&mut self) -> Result<CommandOutcome, StudioError> {
        self.history.gesture_open = false;
        let prev = self.history.undo.pop().ok_or(StudioError::NothingToUndo)?;
        let current = self.snapshot()?;
        self.history.mark -= 1;
        self.history.redo.push(current);
        self.restore(prev);
        Ok(self.outcome("Undid last change".to_string()))
    }

    pub(crate) fn exec_redo(&mut self) -> Result<CommandOutcome, StudioError> {
        self.history.gesture_open = false;
        let next = self.history.redo.pop().ok_or(StudioError::NothingToRedo)?;
        let current = self.snapshot()?;
        self.history.undo.push(current);
        self.history.mark += 1;
        self.restore(next);
        Ok(self.outcome("Redid change".to_string()))
    }

    /// The scene as every Undo and Redo step remembers it.
    pub(crate) fn history_scenes(&self) -> impl Iterator<Item = &TrackSceneFile> {
        self.history.undo.iter().chain(&self.history.redo).filter_map(|s| s.scene.as_ref())
    }

    pub(crate) fn history_scenes_mut(&mut self) -> impl Iterator<Item = &mut TrackSceneFile> {
        let history = &mut self.history;
        history.undo.iter_mut().chain(&mut history.redo).filter_map(|s| s.scene.as_mut())
    }

    pub(crate) fn clear_undo_history(&mut self) {
        self.history = UndoHistory::default();
    }
}
