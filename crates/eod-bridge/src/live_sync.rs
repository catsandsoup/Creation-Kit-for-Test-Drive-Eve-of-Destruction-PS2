//! Sends scene edits to the running game, and reports exactly what the game accepted
//! (`EOD-LIVE-02`). Nothing here counts as applied until the game says so.

use crate::delta_codec::coalesce_deltas;
use crate::live_link::{LiveLinkClient, LiveLinkError};
use crate::live_terrain::{layers_request, patch_requests, patches_at};
use crate::ribbons::show_ribbon;
use crate::supervisor::EodSupervisor;
use crate::world_query::track_objects;
use eod_core::{LiveDeltaOp, StudioCommand, StudioState};
use eod_formats::{EntityKind, SceneEntity};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The first use of a retail archive loads its models, which takes the game a moment.
const LOAD_TIMEOUT: Duration = Duration::from_secs(10);
/// The game's answer while it is still starting.
const NO_TRACK_YET: &str = "No track is loaded";
const MAX_PROBLEMS: usize = 8;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DeltaSyncReport {
    /// Changes the game confirmed.
    pub applied_count: usize,
    /// Changes the game refused; the project still has them.
    pub failed_count: usize,
    pub coalesced_count: usize,
    pub elapsed_ms: f32,
    /// Plain-language reasons for the first few refusals.
    pub problems: Vec<String>,
    /// The game has no track on screen yet, so the whole scene has to be sent again.
    #[serde(default)]
    pub track_loading: bool,
}

impl DeltaSyncReport {
    fn refuse(&mut self, count: usize, reason: &str) {
        self.failed_count += count;
        if self.problems.len() < MAX_PROBLEMS && !self.problems.iter().any(|p| p == reason) {
            self.problems.push(reason.to_string());
        }
    }

    /// Reads a game reply for `count` changes. Lists come back with their own tally.
    fn record(&mut self, reply: &Value, count: usize) {
        let failed = reply.get("failed").and_then(Value::as_u64);
        for p in reply.get("problems").and_then(Value::as_array).into_iter().flatten() {
            let text = p.as_str().or_else(|| p.get("error").and_then(Value::as_str));
            self.refuse(0, text.unwrap_or("The game refused an object"));
        }
        if let Some(failed) = failed {
            self.failed_count += failed as usize;
            self.applied_count += reply.get("applied").and_then(Value::as_u64).unwrap_or(0) as usize;
        } else if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            self.applied_count += count;
            return;
        }
        if let Some(e) = reply.get("error").and_then(Value::as_str) {
            let count = if failed.is_some() { 0 } else { count };
            if e.starts_with("Unknown command") {
                self.refuse(count, "This version of the game cannot show live edits. Update the game.");
            } else {
                self.refuse(count, e);
            }
        } else if failed.is_none() {
            self.refuse(count, "The game did not confirm the change");
        }
    }
}

/// Sends queued edits in order over the open game connection, without reloading the track.
pub fn flush_deltas_over_client(
    client: &mut LiveLinkClient,
    deltas: &[LiveDeltaOp],
    timeout: Duration,
) -> Result<DeltaSyncReport, LiveLinkError> {
    let start = Instant::now();
    let (ops, coalesced_count) = coalesce_deltas(deltas);
    let mut report = DeltaSyncReport { coalesced_count, ..Default::default() };
    let load_timeout = timeout.max(LOAD_TIMEOUT);

    let models = ops.iter().flat_map(|op| match op {
        LiveDeltaOp::EntitySpawn { entity } => std::slice::from_ref(entity),
        LiveDeltaOp::EntityBatchSpawn { entities } | LiveDeltaOp::FullResync { entities, .. } => entities,
        _ => &[],
    });
    let models = models.filter(|e| e.retail_object.is_none()).filter_map(|e| e.asset_key.as_deref());
    let looks = ops.iter().flat_map(|op| match op {
        LiveDeltaOp::TerrainReset { layers, .. } => layers.as_slice(),
        _ => &[],
    });
    let plants = ops.iter().flat_map(|op| match op {
        LiveDeltaOp::GroupSet { items, .. } => items.as_slice(),
        _ => &[],
    });
    let models = models.chain(looks.map(|l| l.look())).chain(plants.map(|i| i.asset_key.as_str()));
    client.supply_models(models, load_timeout)?;

    for (i, op) in ops.iter().enumerate() {
        let (request, count, wait) = match op {
            // The game has nothing to show for a folder.
            LiveDeltaOp::EntitySpawn { entity } if !in_game(entity) => continue,
            LiveDeltaOp::EntitySpawn { entity } => {
                (json!({"cmd": "entity.spawn", "entity": entity}), 1, load_timeout)
            }
            LiveDeltaOp::EntityBatchSpawn { entities } => (
                json!({"cmd": "entity.spawn_batch", "entities": entities}),
                entities.len(),
                load_timeout,
            ),
            LiveDeltaOp::EntityTransform { entity_id, transform, grabbing } => (
                json!({"cmd": "entity.transform", "entity_id": entity_id,
                       "transform": transform, "grabbing": grabbing}),
                1,
                timeout,
            ),
            LiveDeltaOp::EntityMeta { entity_id, visible, layer, .. } => (
                json!({"cmd": "entity.meta", "entity_id": entity_id,
                       "visible": visible, "layer": layer}),
                1,
                timeout,
            ),
            LiveDeltaOp::EntityDelete { entity_id } => {
                (json!({"cmd": "entity.delete", "entity_id": entity_id}), 1, timeout)
            }
            LiveDeltaOp::ChaosClean => (json!({"cmd": "chaos.clean"}), 1, timeout),
            LiveDeltaOp::TerrainReset { grid_n, extent_m, layers } => {
                let fresh = json!({"cmd": "terrain.new", "n": grid_n, "extent": extent_m});
                report.record(&client.send_request(&fresh, load_timeout)?, 1);
                (layers_request(layers, *extent_m), 1, load_timeout)
            }
            LiveDeltaOp::TerrainPatch { .. } => {
                // Neighbours travel together, so a whole map is a handful of messages.
                if i > 0 && matches!(ops[i - 1], LiveDeltaOp::TerrainPatch { .. }) {
                    continue;
                }
                for (request, count) in patch_requests(&patches_at(&ops[i..])) {
                    report.record(&client.send_request(&request, load_timeout)?, count);
                }
                continue;
            }
            LiveDeltaOp::GroupsClear => (json!({"cmd": "group.clear"}), 1, timeout),
            LiveDeltaOp::GroupSet { group, solid, items } => {
                (json!({"cmd": "group.set", "group": group, "solid": solid, "items": items}), 1, load_timeout)
            }
            LiveDeltaOp::RibbonSet { group, ribbon } => {
                report.record(&show_ribbon(client, group, ribbon, load_timeout)?, 1);
                continue;
            }
            LiveDeltaOp::FullResync { environment, entities, removed_retail, .. } => {
                (resync_request(environment, entities, removed_retail), 1, load_timeout)
            }
        };
        let reply = client.send_request(&request, wait)?;
        report.record(&reply, count);
    }
    report.elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
    Ok(report)
}

fn in_game(e: &SceneEntity) -> bool {
    e.kind != EntityKind::Group
}

/// The whole scene in one message. Untouched retail objects are already on the track, so only
/// their ids travel; that lets the game name them when they are clicked.
fn resync_request(environment: &str, entities: &[SceneEntity], removed_retail: &[u32]) -> Value {
    let retail_ids: Vec<u64> = entities
        .iter()
        .filter_map(|e| e.retail_object.map(|r| [e.id, u64::from(r.model_offset)]))
        .flatten()
        .collect();
    let changed: Vec<&SceneEntity> = entities
        .iter()
        .filter(|e| in_game(e) && !e.is_untouched_retail())
        .collect();
    json!({
        "cmd": "scene.resync",
        "environment": environment,
        "entities": changed,
        "retail_ids": retail_ids,
        "removed_retail": removed_retail,
    })
}

impl EodSupervisor {
    /// In somebody else's lobby, whose track is theirs to edit.
    pub fn is_guest(&self) -> bool {
        self.lobby.as_ref().is_some_and(|l| !l.is_host())
    }

    /// Sends the whole scene after connecting, then adds the track's own objects to it so each of
    /// them can be edited.
    pub fn sync_whole_scene(&self, studio: &Mutex<StudioState>) -> Result<DeltaSyncReport, String> {
        if self.is_guest() {
            return Ok(DeltaSyncReport::default());
        }
        let lock = || studio.lock().map_err(|_| "studio lock poisoned".to_string());
        let (bundle, whole) = {
            let mut st = lock()?;
            // The whole scene already contains every waiting edit.
            st.take_pending_deltas();
            let whole: Vec<_> = st.build_full_resync_delta().into_iter().chain(st.build_ground_deltas()).collect();
            (st.bundle_dir().map(Path::to_path_buf), whole)
        };
        let report = self.flush_deltas(bundle.as_deref(), &whole)?;
        if whole.is_empty() {
            return Ok(report);
        }
        let (environment, objects) = match track_objects(&self.game_link()) {
            Err(why) if why == NO_TRACK_YET => return Ok(DeltaSyncReport { track_loading: true, ..report }),
            found => found?,
        };
        let news = {
            let mut st = lock()?;
            st.dispatch(StudioCommand::AdoptTrackObjects { environment, objects }).map_err(|e| e.to_string())?;
            st.take_pending_deltas()
        };
        if news.is_empty() { Ok(report) } else { self.flush_deltas(bundle.as_deref(), &news) }
    }

    /// Sends pending edits of the project at `bundle` to the running game (zero track reload).
    pub fn flush_deltas(&self, bundle: Option<&Path>, deltas: &[LiveDeltaOp]) -> Result<DeltaSyncReport, String> {
        // A guest's track is the host's; only the host edits it.
        if deltas.is_empty() || self.is_guest() {
            return Ok(DeltaSyncReport::default());
        }
        let link = self.game_link();
        let mut cli = link.lock().map_err(|_| "live client lock poisoned".to_string())?;
        cli.set_project_folder(bundle);
        flush_deltas_over_client(&mut cli, deltas, Duration::from_millis(1500))
            .map_err(|e| e.to_string())
    }
}
