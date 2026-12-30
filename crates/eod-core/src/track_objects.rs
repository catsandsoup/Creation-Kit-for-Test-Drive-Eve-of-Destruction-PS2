//! Makes every object of the running track part of the scene: scenery, barriers, breakables,
//! animated and camera-facing ones, so all of them can be selected, moved and deleted.

use crate::query::resolve_catalog;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{
    is_valid_affine_mat4, EntityKind, EntityLayer, Mat4, RetailObjectRef, SceneEntity, TrackSceneFile,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// One object of the track as the running game reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TrackObjectInfo {
    /// The game's lasting number for it.
    pub number: u32,
    pub name: String,
    /// `scenery`, `display` (moves or animates by itself) or `breakable` (physical).
    pub kind: String,
    /// Which model of the track it shows; 0 when the model comes from a shared archive.
    #[serde(default)]
    pub model_offset: u32,
    /// Where the untouched track has it.
    pub transform: Mat4,
    /// Some objects only appear in other race types.
    pub in_race: bool,
}

impl StudioState {
    /// Adds the objects the scene does not have yet. Not an Undo step, since nothing changes on
    /// the track; the Undo steps already taken learn about the objects too, so none of them
    /// makes an object disappear again.
    pub(crate) fn exec_adopt_track_objects(
        &mut self,
        environment: String,
        objects: Vec<TrackObjectInfo>,
    ) -> Result<CommandOutcome, StudioError> {
        let ours = self.active_environment();
        if !environment.eq_ignore_ascii_case(&ours) {
            return Err(StudioError::OtherTrack { ours, theirs: environment });
        }
        if objects.iter().any(|o| !is_valid_affine_mat4(&o.transform)) {
            return Err(StudioError::InvalidTransform);
        }
        let scene = self.scene.as_ref().ok_or(StudioError::NoProjectOpen)?;
        let known = known_numbers(scene);
        let mut seen = HashSet::new();
        let new: Vec<TrackObjectInfo> = objects
            .into_iter()
            .filter(|o| o.in_race && !known.contains(&o.number) && seen.insert(o.number))
            .collect();
        if new.is_empty() {
            return Ok(self.outcome("Every track object is already in the scene".to_string()));
        }
        let shared = if new.iter().any(|o| o.model_offset == 0) { self.shared_models() } else { HashMap::new() };
        let env = ours.to_ascii_uppercase();
        let mut names = highest_name_numbers(scene);
        let first_id = self.history_scenes().map(|s| s.next_entity_id).chain([scene.next_entity_id]).max().unwrap_or(1);
        let adopted: Vec<SceneEntity> = new
            .iter()
            .zip(first_id..)
            .map(|(o, id)| {
                let label = label(o);
                let n = names.entry(label.to_string()).or_default();
                *n += 1;
                let t = &o.transform;
                SceneEntity {
                    id,
                    name: format!("{label} {n}"),
                    kind: EntityKind::AssetProp,
                    layer: EntityLayer::Permanent,
                    asset_key: if o.model_offset != 0 {
                        Some(format!("univ/TRK/{env}/graf_0x{:x}", o.model_offset))
                    } else {
                        shared.get(&o.name.to_ascii_lowercase()).cloned()
                    },
                    transform: o.transform,
                    visible: true,
                    frozen: false,
                    retail_object: Some(RetailObjectRef::at(o.number, t)),
                }
            })
            .collect();
        let next_id = first_id + adopted.len() as u64;
        for scene in self.history_scenes_mut() {
            let known = known_numbers(scene);
            let missing = adopted.iter().filter(|e| e.retail_object.is_some_and(|r| !known.contains(&r.model_offset)));
            scene.entities.extend(missing.cloned());
            scene.next_entity_id = next_id;
        }
        let count = adopted.len();
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        scene.entities.extend(adopted);
        scene.next_entity_id = next_id;
        self.record_full_resync();
        Ok(self.outcome(format!("Added {count} track objects to the scene")))
    }

    /// Library keys of the models that all tracks share, by lower-case name.
    fn shared_models(&self) -> HashMap<String, String> {
        let Ok(catalog) = resolve_catalog(self.catalog(), None) else { return HashMap::new() };
        let mut keys = HashMap::new();
        for o in catalog.objects.iter().filter(|o| o.archive_kind.eq_ignore_ascii_case("RES")) {
            let Some(file) = o.key.rsplit('/').next().and_then(|f| f.strip_suffix(".mod")) else { continue };
            keys.entry(file.to_ascii_lowercase()).or_insert_with(|| o.key.clone());
        }
        keys
    }
}

/// Track objects the scene lists or whose removal it remembers.
fn known_numbers(scene: &TrackSceneFile) -> HashSet<u32> {
    let listed = scene.entities.iter().filter_map(|e| e.retail_object.map(|r| r.model_offset));
    listed.chain(scene.removed_retail.iter().copied()).collect()
}

/// `fence2_2a66e8` is the texture and place in the file; people only care about `fence2`.
fn label(o: &TrackObjectInfo) -> &str {
    let name = o.name.trim();
    let short = match name.rsplit_once('_') {
        Some((head, tail)) if !head.is_empty() && u32::from_str_radix(tail, 16).is_ok_and(|v| v == o.model_offset) => head,
        _ => name,
    };
    if short.is_empty() { "object" } else { short }
}

fn highest_name_numbers(scene: &TrackSceneFile) -> HashMap<String, usize> {
    let mut highest: HashMap<String, usize> = HashMap::new();
    for (label, n) in scene.entities.iter().filter_map(|e| e.name.rsplit_once(' ')) {
        if let Ok(n) = n.parse::<usize>() {
            let top = highest.entry(label.to_string()).or_default();
            *top = n.max(*top);
        }
    }
    highest
}
