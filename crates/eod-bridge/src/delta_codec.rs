//! Hybrid JSON control + `EODB` compact little-endian binary delta codec (`EOD-LIVE-02`).

use crate::live_link::{LiveLinkClient, LiveLinkError, MAX_FRAME_BYTES};
use eod_cooker::{box_triangles, cook_local_bvh_patch, Aabb, BvhNode, LocalBvhPatch};
use eod_core::{LiveDeltaOp, MAX_BATCH_SPAWN_COUNT};
use eod_formats::{is_valid_affine_mat4, EntityKind, EntityLayer, Mat4, SceneEntity};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use thiserror::Error;

pub const EODB_MAGIC: [u8; 4] = *b"EODB";
pub const EODB_VERSION: u16 = 1;
pub const OPCODE_BATCH_SPAWN: u16 = 0x0001;
pub const OPCODE_BVH_PATCH: u16 = 0x0002;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DeltaCodecError {
    #[error("binary delta frame too small ({0} bytes)")]
    Truncated(usize),
    #[error("invalid EODB magic header")]
    BadMagic,
    #[error("unsupported EODB version {0}")]
    UnsupportedVersion(u16),
    #[error("unsupported EODB opcode 0x{0:04x}")]
    UnsupportedOpcode(u16),
    #[error("batch count {0} exceeds safety limit {MAX_BATCH_SPAWN_COUNT}")]
    BatchTooLarge(usize),
    #[error("invalid affine Mat4 in delta payload")]
    InvalidTransform,
    #[error("invalid UTF-8 string in binary delta payload")]
    InvalidUtf8,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DeltaSyncReport {
    pub applied_count: usize,
    pub coalesced_count: usize,
    pub bvh_patches_sent: usize,
    pub elapsed_ms: f32,
    pub engine_delta_supported: bool,
}

/// Encodes a batch of entities into compact little-endian `EODB` binary frame (opcode `0x0001`).
pub fn encode_batch_spawn_binary(entities: &[SceneEntity]) -> Result<Vec<u8>, DeltaCodecError> {
    if entities.len() > MAX_BATCH_SPAWN_COUNT {
        return Err(DeltaCodecError::BatchTooLarge(entities.len()));
    }
    let mut out = Vec::with_capacity(12 + entities.len() * 96);
    out.extend_from_slice(&EODB_MAGIC);
    out.extend_from_slice(&EODB_VERSION.to_le_bytes());
    out.extend_from_slice(&OPCODE_BATCH_SPAWN.to_le_bytes());
    out.extend_from_slice(&(entities.len() as u32).to_le_bytes());

    for ent in entities {
        if !is_valid_affine_mat4(&ent.transform) {
            return Err(DeltaCodecError::InvalidTransform);
        }
        out.extend_from_slice(&ent.id.to_le_bytes());
        out.push(match ent.layer {
            EntityLayer::Permanent => 0,
            EntityLayer::Chaos => 1,
        });
        out.push(match ent.kind {
            EntityKind::AssetProp => 0,
            EntityKind::InvisibleTrackBarrier => 1,
            EntityKind::InvisibleHeightBarrier => 2,
            EntityKind::Group => 3,
        });
        for f in ent.transform {
            out.extend_from_slice(&f.to_le_bytes());
        }
        let key_bytes = ent.asset_key.as_deref().unwrap_or("").as_bytes();
        let klen = key_bytes.len().min(u16::MAX as usize) as u16;
        out.extend_from_slice(&klen.to_le_bytes());
        out.extend_from_slice(&key_bytes[..klen as usize]);
    }
    Ok(out)
}

/// Decodes a compact `EODB` binary batch-spawn frame with full bounds & transform validation.
pub fn decode_batch_spawn_binary(bytes: &[u8]) -> Result<Vec<SceneEntity>, DeltaCodecError> {
    let (opcode, count, mut cur) = parse_eodb_header(bytes)?;
    if opcode != OPCODE_BATCH_SPAWN {
        return Err(DeltaCodecError::UnsupportedOpcode(opcode));
    }
    if count > MAX_BATCH_SPAWN_COUNT {
        return Err(DeltaCodecError::BatchTooLarge(count));
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let id = read_u64(bytes, &mut cur)?;
        let layer_b = read_u8(bytes, &mut cur)?;
        let kind_b = read_u8(bytes, &mut cur)?;
        let mut mat: Mat4 = [0.0; 16];
        for slot in &mut mat {
            *slot = read_f32(bytes, &mut cur)?;
        }
        if !is_valid_affine_mat4(&mat) {
            return Err(DeltaCodecError::InvalidTransform);
        }
        let klen = read_u16(bytes, &mut cur)? as usize;
        if cur + klen > bytes.len() {
            return Err(DeltaCodecError::Truncated(bytes.len()));
        }
        let key_str = std::str::from_utf8(&bytes[cur..cur + klen])
            .map_err(|_| DeltaCodecError::InvalidUtf8)?;
        cur += klen;

        out.push(SceneEntity {
            id,
            name: format!("Entity_{i}"),
            kind: match kind_b {
                1 => EntityKind::InvisibleTrackBarrier,
                2 => EntityKind::InvisibleHeightBarrier,
                3 => EntityKind::Group,
                _ => EntityKind::AssetProp,
            },
            layer: if layer_b == 1 {
                EntityLayer::Chaos
            } else {
                EntityLayer::Permanent
            },
            asset_key: if key_str.is_empty() {
                None
            } else {
                Some(key_str.to_string())
            },
            transform: mat,
            visible: true,
            frozen: false,
            retail_object: None,
        });
    }
    Ok(out)
}

/// Encodes a cooked `LocalBvhPatch` into a compact `EODB` binary frame (opcode `0x0002`).
pub fn encode_bvh_patch_binary(patch: &LocalBvhPatch) -> Result<Vec<u8>, DeltaCodecError> {
    let mut out = Vec::with_capacity(48 + patch.nodes.len() * 32 + patch.triangles.len() * 36);
    out.extend_from_slice(&EODB_MAGIC);
    out.extend_from_slice(&EODB_VERSION.to_le_bytes());
    out.extend_from_slice(&OPCODE_BVH_PATCH.to_le_bytes());
    out.extend_from_slice(&(patch.nodes.len() as u32).to_le_bytes());
    out.extend_from_slice(&patch.entity_id.to_le_bytes());
    write_aabb(&mut out, &patch.world_bounds);
    out.extend_from_slice(&(patch.triangles.len() as u32).to_le_bytes());
    for n in &patch.nodes {
        write_aabb(&mut out, &n.bounds);
        out.extend_from_slice(&n.first_or_left.to_le_bytes());
        out.extend_from_slice(&n.tri_count.to_le_bytes());
    }
    for tri in &patch.triangles {
        for v in tri {
            for c in v {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// Decodes a compact `EODB` binary `LocalBvhPatch` frame.
pub fn decode_bvh_patch_binary(bytes: &[u8]) -> Result<LocalBvhPatch, DeltaCodecError> {
    let (opcode, node_count, mut cur) = parse_eodb_header(bytes)?;
    if opcode != OPCODE_BVH_PATCH {
        return Err(DeltaCodecError::UnsupportedOpcode(opcode));
    }
    let entity_id = read_u64(bytes, &mut cur)?;
    let world_bounds = read_aabb(bytes, &mut cur)?;
    let tri_count = read_u32(bytes, &mut cur)? as usize;
    if node_count > 65_536 || tri_count > 250_000 {
        return Err(DeltaCodecError::BatchTooLarge(node_count.max(tri_count)));
    }
    let mut nodes = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        let bounds = read_aabb(bytes, &mut cur)?;
        let first_or_left = read_u32(bytes, &mut cur)?;
        let tc = read_u32(bytes, &mut cur)?;
        nodes.push(BvhNode {
            bounds,
            first_or_left,
            tri_count: tc,
        });
    }
    let mut triangles = Vec::with_capacity(tri_count);
    for _ in 0..tri_count {
        let mut tri = [[0.0f32; 3]; 3];
        for v in &mut tri {
            for c in v {
                *c = read_f32(bytes, &mut cur)?;
            }
        }
        triangles.push(tri);
    }
    Ok(LocalBvhPatch {
        entity_id,
        world_bounds,
        nodes,
        triangles,
    })
}

/// Coalesces consecutive `EntityTransform` deltas for the same entity while preserving order.
pub fn coalesce_deltas(deltas: &[LiveDeltaOp]) -> (Vec<LiveDeltaOp>, usize) {
    let mut out: Vec<LiveDeltaOp> = Vec::with_capacity(deltas.len());
    let mut last_tx_idx: HashMap<u64, usize> = HashMap::new();
    let mut coalesced = 0usize;

    for op in deltas {
        match op {
            LiveDeltaOp::FullResync { .. } => {
                out.clear();
                last_tx_idx.clear();
                out.push(op.clone());
            }
            LiveDeltaOp::EntityTransform { entity_id, .. } => {
                if let Some(&idx) = last_tx_idx.get(entity_id) {
                    out[idx] = op.clone();
                    coalesced += 1;
                } else {
                    last_tx_idx.insert(*entity_id, out.len());
                    out.push(op.clone());
                }
            }
            other => {
                last_tx_idx.clear();
                out.push(other.clone());
            }
        }
    }
    (out, coalesced)
}

/// Flushes a slice of `LiveDeltaOp`s over a persistent `TCP_NODELAY` `LiveLinkClient` using
/// hybrid JSON control frames + `EODB` binary batch/BVH frames (zero PIE reload).
pub fn flush_deltas_over_client(
    client: &mut LiveLinkClient,
    deltas: &[LiveDeltaOp],
    timeout: Duration,
) -> Result<DeltaSyncReport, LiveLinkError> {
    let start = Instant::now();
    let (ops, coalesced_count) = coalesce_deltas(deltas);
    let mut applied_count = 0usize;
    let mut bvh_patches_sent = 0usize;
    let mut engine_delta_supported = true;

    for op in &ops {
        match op {
            LiveDeltaOp::EntityBatchSpawn { entities } => {
                let bin = encode_batch_spawn_binary(entities)
                    .map_err(|_| LiveLinkError::InvalidFrameLength(0))?;
                if bin.len() > MAX_FRAME_BYTES {
                    return Err(LiveLinkError::InvalidFrameLength(bin.len()));
                }
                let reply = client.send_raw_frame(&bin, timeout)?;
                if reply.get("ok").and_then(Value::as_bool) == Some(false) {
                    engine_delta_supported = false;
                }
                applied_count += 1;
            }
            LiveDeltaOp::EntitySpawn { entity } => {
                let req = json!({
                    "cmd": "entity.spawn",
                    "entity": entity,
                });
                let reply = client.send_request(&req, timeout)?;
                if reply.get("ok").and_then(Value::as_bool) == Some(false) {
                    engine_delta_supported = false;
                }
                applied_count += 1;
                // Cook & send `<2ms` local BVH chunk for static Permanent props.
                if entity.layer == EntityLayer::Permanent {
                    let tris = box_triangles([1.0, 1.0, 1.0]);
                    if let Ok(patch) = cook_local_bvh_patch(entity.id, &tris, &entity.transform) {
                        if let Ok(bin) = encode_bvh_patch_binary(&patch) {
                            if client.send_raw_frame(&bin, timeout).is_ok() {
                                bvh_patches_sent += 1;
                            }
                        }
                    }
                }
            }
            LiveDeltaOp::EntityTransform {
                entity_id,
                transform,
                grabbing,
            } => {
                let req = json!({
                    "cmd": "entity.transform",
                    "entity_id": entity_id,
                    "transform": transform,
                    "grabbing": grabbing,
                });
                let reply = client.send_request(&req, timeout)?;
                if reply.get("ok").and_then(Value::as_bool) == Some(false) {
                    engine_delta_supported = false;
                }
                applied_count += 1;
            }
            LiveDeltaOp::EntityMeta {
                entity_id,
                name,
                visible,
                frozen,
                layer,
            } => {
                let req = json!({
                    "cmd": "entity.meta",
                    "entity_id": entity_id,
                    "name": name,
                    "visible": visible,
                    "frozen": frozen,
                    "layer": layer,
                });
                let reply = client.send_request(&req, timeout)?;
                if reply.get("ok").and_then(Value::as_bool) == Some(false) {
                    engine_delta_supported = false;
                }
                applied_count += 1;
            }
            LiveDeltaOp::EntityDelete { entity_id } => {
                let req = json!({ "cmd": "entity.delete", "entity_id": entity_id });
                let reply = client.send_request(&req, timeout)?;
                if reply.get("ok").and_then(Value::as_bool) == Some(false) {
                    engine_delta_supported = false;
                }
                applied_count += 1;
            }
            LiveDeltaOp::ChaosClean => {
                let req = json!({ "cmd": "chaos.clean" });
                let reply = client.send_request(&req, timeout)?;
                if reply.get("ok").and_then(Value::as_bool) == Some(false) {
                    engine_delta_supported = false;
                }
                applied_count += 1;
            }
            LiveDeltaOp::FullResync { track_id, entities } => {
                let req = json!({
                    "cmd": "scene.resync",
                    "track_id": track_id,
                    "entities": entities,
                });
                let reply = client.send_request(&req, timeout)?;
                if reply.get("ok").and_then(Value::as_bool) == Some(false) {
                    engine_delta_supported = false;
                }
                applied_count += 1;
            }
        }
    }

    Ok(DeltaSyncReport {
        applied_count,
        coalesced_count,
        bvh_patches_sent,
        elapsed_ms: start.elapsed().as_secs_f32() * 1000.0,
        engine_delta_supported,
    })
}

fn parse_eodb_header(bytes: &[u8]) -> Result<(u16, usize, usize), DeltaCodecError> {
    if bytes.len() < 12 {
        return Err(DeltaCodecError::Truncated(bytes.len()));
    }
    if bytes[0..4] != EODB_MAGIC {
        return Err(DeltaCodecError::BadMagic);
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != EODB_VERSION {
        return Err(DeltaCodecError::UnsupportedVersion(version));
    }
    let opcode = u16::from_le_bytes([bytes[6], bytes[7]]);
    let count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    Ok((opcode, count, 12))
}

fn write_aabb(out: &mut Vec<u8>, b: &Aabb) {
    for c in b.min {
        out.extend_from_slice(&c.to_le_bytes());
    }
    for c in b.max {
        out.extend_from_slice(&c.to_le_bytes());
    }
}

fn read_aabb(bytes: &[u8], cur: &mut usize) -> Result<Aabb, DeltaCodecError> {
    let mut min = [0.0f32; 3];
    let mut max = [0.0f32; 3];
    for c in &mut min {
        *c = read_f32(bytes, cur)?;
    }
    for c in &mut max {
        *c = read_f32(bytes, cur)?;
    }
    Ok(Aabb { min, max })
}

fn read_u8(bytes: &[u8], cur: &mut usize) -> Result<u8, DeltaCodecError> {
    if *cur + 1 > bytes.len() {
        return Err(DeltaCodecError::Truncated(bytes.len()));
    }
    let v = bytes[*cur];
    *cur += 1;
    Ok(v)
}

fn read_u16(bytes: &[u8], cur: &mut usize) -> Result<u16, DeltaCodecError> {
    if *cur + 2 > bytes.len() {
        return Err(DeltaCodecError::Truncated(bytes.len()));
    }
    let v = u16::from_le_bytes([bytes[*cur], bytes[*cur + 1]]);
    *cur += 2;
    Ok(v)
}

fn read_u32(bytes: &[u8], cur: &mut usize) -> Result<u32, DeltaCodecError> {
    if *cur + 4 > bytes.len() {
        return Err(DeltaCodecError::Truncated(bytes.len()));
    }
    let v = u32::from_le_bytes([bytes[*cur], bytes[*cur + 1], bytes[*cur + 2], bytes[*cur + 3]]);
    *cur += 4;
    Ok(v)
}

fn read_u64(bytes: &[u8], cur: &mut usize) -> Result<u64, DeltaCodecError> {
    if *cur + 8 > bytes.len() {
        return Err(DeltaCodecError::Truncated(bytes.len()));
    }
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[*cur..*cur + 8]);
    *cur += 8;
    Ok(u64::from_le_bytes(arr))
}

fn read_f32(bytes: &[u8], cur: &mut usize) -> Result<f32, DeltaCodecError> {
    let bits = read_u32(bytes, cur)?;
    Ok(f32::from_bits(bits))
}
