//! Live-Link delta journal & `BatchSpawnEntities` handler (`EOD-LIVE-02`).

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use crate::groups::{GroupItem, Ribbon};
use crate::terrain_delta::TerrainPatch;
use eod_formats::{is_valid_affine_mat4, EntityKind, EntityLayer, Mat4, SceneEntity, TerrainLayerDef};
use serde::{Deserialize, Serialize};

pub const MAX_BATCH_SPAWN_COUNT: usize = 10_000;

/// Single item in `StudioCommand::BatchSpawnEntities`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BatchSpawnItem {
    pub name: String,
    pub kind: EntityKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_key: Option<String>,
    pub transform: Mat4,
}

/// Ordered delta emitted by `eod-core` for zero-reload live sync over `eod-bridge`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LiveDeltaOp {
    EntitySpawn {
        entity: SceneEntity,
    },
    EntityBatchSpawn {
        entities: Vec<SceneEntity>,
    },
    EntityTransform {
        entity_id: u64,
        transform: Mat4,
        #[serde(default)]
        grabbing: bool,
    },
    EntityMeta {
        entity_id: u64,
        name: String,
        visible: bool,
        frozen: bool,
        layer: EntityLayer,
    },
    EntityDelete {
        entity_id: u64,
    },
    ChaosClean,
    /// The track's own ground again, and what each painted surface looks like.
    TerrainReset {
        grid_n: u32,
        extent_m: f32,
        layers: Vec<TerrainLayerDef>,
    },
    TerrainPatch {
        patch: TerrainPatch,
    },
    /// Takes away every group.
    GroupsClear,
    /// Everything in one group of plants; no items removes the group.
    GroupSet {
        group: String,
        solid: bool,
        items: Vec<GroupItem>,
    },
    RibbonSet {
        group: String,
        ribbon: Ribbon,
    },
    FullResync {
        track_id: String,
        /// Retail archive name of the track the scene belongs to (e.g. `ANOKA`).
        environment: String,
        entities: Vec<SceneEntity>,
        #[serde(default)]
        removed_retail: Vec<u32>,
    },
}

impl LiveDeltaOp {
    /// Ground, plants, markings and roads: what a fresh list of objects does not replace.
    pub fn is_ground(&self) -> bool {
        matches!(self, Self::TerrainReset { .. } | Self::TerrainPatch { .. } | Self::GroupsClear | Self::GroupSet { .. } | Self::RibbonSet { .. })
    }
}

impl StudioState {
    pub fn scene_revision(&self) -> u64 {
        self.scene_revision
    }

    pub fn pending_delta_count(&self) -> usize {
        self.pending_deltas.len()
    }

    /// Drains all queued `LiveDeltaOp`s in order for `eod-bridge` transmission.
    pub fn take_pending_deltas(&mut self) -> Vec<LiveDeltaOp> {
        std::mem::take(&mut self.pending_deltas)
    }

    /// Builds an atomic `FullResync` delta representing the entire active scene (for reconnect/relaunch).
    pub fn build_full_resync_delta(&self) -> Option<LiveDeltaOp> {
        let scene = self.scene.as_ref()?;
        Some(LiveDeltaOp::FullResync {
            track_id: scene.track_id.clone(),
            environment: self.active_environment(),
            removed_retail: scene.removed_retail.clone(),
            entities: scene.entities.clone(),
        })
    }

    pub(crate) fn record_delta(&mut self, op: LiveDeltaOp) {
        self.scene_revision = self.scene_revision.wrapping_add(1);
        self.pending_deltas.push(op);
    }

    /// Another project or track: everything the game shows is replaced.
    pub(crate) fn record_new_track(&mut self) {
        self.pending_deltas.clear();
        self.record_full_resync();
        for op in self.build_ground_deltas() {
            self.record_delta(op);
        }
    }

    /// Every object again. Ground changes that are still waiting stay in line.
    pub(crate) fn record_full_resync(&mut self) {
        if let Some(resync) = self.build_full_resync_delta() {
            self.pending_deltas.retain(LiveDeltaOp::is_ground);
            self.record_delta(resync);
        }
    }

    pub(crate) fn exec_batch_spawn_entities(
        &mut self,
        layer: EntityLayer,
        items: Vec<BatchSpawnItem>,
    ) -> Result<CommandOutcome, StudioError> {
        if items.is_empty() {
            return Err(StudioError::InvalidViewportParam(
                "batch spawn requires at least 1 item".to_string(),
            ));
        }
        if items.len() > MAX_BATCH_SPAWN_COUNT {
            return Err(StudioError::InvalidViewportParam(format!(
                "batch spawn count {} exceeds max {}",
                items.len(),
                MAX_BATCH_SPAWN_COUNT
            )));
        }
        for item in &items {
            if !is_valid_affine_mat4(&item.transform) {
                return Err(StudioError::InvalidTransform);
            }
        }
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let mut spawned = Vec::with_capacity(items.len());
        for item in items {
            let id = scene.next_entity_id;
            scene.next_entity_id += 1;
            let ent = SceneEntity {
                id,
                name: item.name,
                kind: item.kind,
                layer,
                asset_key: item.asset_key,
                transform: item.transform,
                visible: true,
                frozen: false,
                retail_object: None,
            };
            spawned.push(ent.clone());
            scene.entities.push(ent);
        }
        let count = spawned.len();
        if layer == EntityLayer::Permanent {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        self.record_delta(LiveDeltaOp::EntityBatchSpawn { entities: spawned });
        Ok(self.outcome(format!("Batch-spawned {count} entities ({layer:?} layer)")))
    }
}
