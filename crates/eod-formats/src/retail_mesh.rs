//! Pure-Rust decoder for retail `GRAF` scene graphs and `MODL` models.

use crate::retail_vif::decode_mesh_part;
use std::collections::{HashMap, HashSet};

const EMPTY_SLOT: u32 = 0xE3E3_E3E3;
const NODE_GROUP: u32 = 0x000;
const NODE_LEAF: u32 = 0x004;
const NODE_COND_A: u32 = 0x101;
const NODE_SPHERE: u32 = 0x102;
const NODE_COND_B: u32 = 0x103;
pub(crate) const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01B3;

#[derive(Debug, Clone, Copy)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, Default)]
pub struct DecodedPart {
    pub texture: String,
    pub group: u32,
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
    pub geometry_hash: u64,
}

#[derive(Debug, Clone, Default)]
pub struct DecodedModel {
    pub model_offset: u32,
    pub subtype: u32,
    pub subtype_name: String,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub center: [f32; 3],
    pub radius: f32,
    pub geometry_hash: u64,
    pub tri_count: u32,
    pub parts: Vec<DecodedPart>,
}

#[derive(Debug, Clone, Default)]
pub struct DecodedScene {
    pub unique_models: Vec<DecodedModel>,
    pub mlist_textures: Vec<String>,
}

pub fn scene_subtype_name(subtype: u32) -> &'static str {
    const NAMES: &[&str] = &[
        "Simple Model", "Point-Facing", "Axis-Facing", "Dyno", "Sky", "Multi-Facing", "Old Flag",
        "Rotator", "Crowd", "Sun", "People", "People-Zone", "Animation", "Pit-Arm", "Unknown",
        "Ambient", "Shadow", "SunBright", "FogColor", "NamedPoint", "Optional Terrain",
        "Old Banner", "Linear Path", "Linear Drone", "Leader Board", "Cross Fader",
        "Flare Source", "Fireworks", "Water", "Effect source", "Hermite path", "Hermite drone",
        "Fabric", "Facing Test",
    ];
    NAMES.get(subtype as usize).copied().unwrap_or("Unknown")
}

pub fn decode_model_file(data: &[u8]) -> Option<DecodedModel> {
    if data.len() < 0x58 {
        return None;
    }
    let rec_tbl = rd_u32(data, 0x14) as usize;
    if rec_tbl < 0x58 || rec_tbl > data.len() || !(rec_tbl - 0x58).is_multiple_of(4) {
        return None;
    }
    let mut model = DecodedModel {
        radius: rd_f32(data, 0x18),
        center: [rd_f32(data, 0x1C), rd_f32(data, 0x20), rd_f32(data, 0x24)],
        bbox_min: [rd_f32(data, 0x28), rd_f32(data, 0x30), rd_f32(data, 0x38)],
        bbox_max: [rd_f32(data, 0x2C), rd_f32(data, 0x34), rd_f32(data, 0x3C)],
        ..Default::default()
    };
    let nslots = (rec_tbl - 0x58) / 4;
    for i in 0..nslots {
        let o = rd_u32(data, 0x58 + i * 4);
        if o == EMPTY_SLOT || (o as usize) + 8 > data.len() {
            continue;
        }
        if &data[o as usize..o as usize + 4] == b"4SPS" {
            if let Some(part) = decode_mesh_part(data, o as usize) {
                if !part.indices.is_empty() || !part.vertices.is_empty() {
                    model.parts.push(part);
                }
            }
        }
    }
    compute_model_bounds(&mut model);
    Some(model)
}

pub fn parse_scene_graph(data: &[u8], include_lod_siblings: bool) -> Option<DecodedScene> {
    if data.len() < 12 {
        return None;
    }
    let mut out = DecodedScene::default();
    let root = rd_u32(data, 0);
    let mlist_a = rd_u32(data, 4) as usize;
    if mlist_a > 0 && mlist_a + 0x98 <= data.len() {
        let tex_cnt = rd_u32(data, mlist_a + 48) as usize;
        let tex_off = rd_u32(data, mlist_a + 52) as usize;
        if tex_cnt <= 2048 && mlist_a + tex_off + tex_cnt * 0x1C <= data.len() {
            for i in 0..tex_cnt {
                out.mlist_textures
                    .push(read_cstr(data, mlist_a + tex_off + i * 0x1C, 16));
            }
        }
    }

    let mut stack = Vec::new();
    if root != 0 {
        stack.push(root);
    }
    let mut visited = HashSet::new();
    let mut seen_models: HashMap<u32, usize> = HashMap::new();

    while let Some(start_node) = stack.pop() {
        let mut n = start_node;
        let mut children = Vec::new();
        while n != 0 {
            let nu = n as usize;
            if (n & 3) != 0 || nu + 8 > data.len() || !visited.insert(n) {
                break;
            }
            let node_type = rd_u32(data, nu);
            let next_sib = rd_u32(data, nu + 4);
            match node_type {
                NODE_GROUP => {
                    if nu + 0x18 > data.len() {
                        break;
                    }
                    let count = rd_u32(data, nu + 0x14).min(4096) as usize;
                    for i in 0..count {
                        if !include_lod_siblings && i > 0 {
                            break;
                        }
                        if nu + 0x20 + i * 8 > data.len() {
                            break;
                        }
                        let child = rd_u32(data, nu + 0x1C + i * 8);
                        if child != 0 {
                            children.push(child);
                        }
                    }
                }
                NODE_COND_A | NODE_SPHERE | NODE_COND_B => {
                    if nu + 0x20 > data.len() {
                        break;
                    }
                    let child = rd_u32(data, nu + 8);
                    if child != 0 {
                        children.push(child);
                    }
                }
                NODE_LEAF => {
                    let m = rd_u32(data, nu + 8) as usize;
                    if m != 0 && m + 0x18 <= data.len() {
                        let kind = rd_u32(data, m);
                        let mod_rel = rd_u32(data, m + 8);
                        let model_off = (m as u32).saturating_add(mod_rel);
                        let subtype = if kind == 1 { rd_u32(data, m + 0x10) } else { 0 };
                        if mod_rel != 0
                            && (model_off as usize) < data.len()
                            && !seen_models.contains_key(&model_off)
                        {
                            if let Some(mut dm) = decode_scene_model(data, model_off, subtype) {
                                if let Some(turn) = upright_turn(data, m, &dm) {
                                    turn_model(&mut dm, turn);
                                }
                                if !dm.parts.is_empty() {
                                    seen_models.insert(model_off, out.unique_models.len());
                                    out.unique_models.push(dm);
                                }
                            }
                        }
                    }
                }
                _ => break,
            }
            n = next_sib;
        }
        for c in children.into_iter().rev() {
            stack.push(c);
        }
    }
    Some(out)
}

/// Models that are not stored the way they stand on the track: how to turn them (columns of a matrix).
fn upright_turn(data: &[u8], record: usize, model: &DecodedModel) -> Option<[[f32; 3]; 3]> {
    const DYNO: u32 = 3;
    const NEVER_USED: u32 = u32::MAX;
    if model.subtype == DYNO && record + 0x5C <= data.len() {
        // Ones the disc never uses have no matrix. They are stored with z pointing down.
        if rd_u32(data, record + 0x2C) == NEVER_USED {
            return Some([[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]]);
        }
        let turn = [0, 1, 2].map(|col| [0, 1, 2].map(|row| rd_f32(data, record + 0x38 + (col * 3 + row) * 4)));
        return turn.iter().flatten().all(|v| v.is_finite()).then_some(turn);
    }
    // Afton's unused digger lies on its roof.
    let digger = model.model_offset == 0x1b_ceb8 && model.parts.first().is_some_and(|p| p.texture == "5-scoop2.tex");
    digger.then_some([[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]])
}

fn turn_model(model: &mut DecodedModel, turn: [[f32; 3]; 3]) {
    let apply = |p: [f32; 3]| [0, 1, 2].map(|r| turn[0][r] * p[0] + turn[1][r] * p[1] + turn[2][r] * p[2]);
    for v in model.parts.iter_mut().flat_map(|p| &mut p.vertices) {
        v.pos = apply(v.pos);
        v.normal = apply(v.normal);
    }
    compute_model_bounds(model);
}

pub fn recenter_model_to_base_origin(model: &mut DecodedModel) {
    if model.parts.is_empty() {
        return;
    }
    let sx = 0.5 * (model.bbox_min[0] + model.bbox_max[0]);
    let sy = model.bbox_min[1];
    let sz = 0.5 * (model.bbox_min[2] + model.bbox_max[2]);
    for part in &mut model.parts {
        for v in &mut part.vertices {
            v.pos[0] -= sx;
            v.pos[1] -= sy;
            v.pos[2] -= sz;
        }
    }
    compute_model_bounds(model);
    let mut mh = FNV_OFFSET;
    let mut tex_names: Vec<String> = model
        .parts
        .iter()
        .map(|p| p.texture.to_ascii_lowercase())
        .collect();
    tex_names.sort();
    for t in &tex_names {
        mh = fnv1a64(t.as_bytes(), mh);
        mh = fnv1a64(&[0xFF], mh);
    }
    let total_verts: u32 = model.parts.iter().map(|p| p.vertices.len() as u32).sum();
    let height_q = ((model.bbox_max[1] - model.bbox_min[1]) * 2.0).round() as i32;
    let radius_q = (model.radius * 2.0).round() as i32;
    mh = fnv1a64(&(model.parts.len() as u32).to_le_bytes(), mh);
    mh = fnv1a64(&model.tri_count.to_le_bytes(), mh);
    mh = fnv1a64(&total_verts.to_le_bytes(), mh);
    mh = fnv1a64(&height_q.to_le_bytes(), mh);
    mh = fnv1a64(&radius_q.to_le_bytes(), mh);
    model.geometry_hash = mh;
}

fn decode_scene_model(data: &[u8], model_offset: u32, subtype: u32) -> Option<DecodedModel> {
    let mo = model_offset as usize;
    if mo + 0x40 > data.len() {
        return None;
    }
    let n_parts = rd_u32(data, mo) as usize;
    let part_tbl = rd_u32(data, mo + 4) as usize;
    let n_extra = rd_u32(data, mo + 8);
    let n_inst = rd_u32(data, mo + 16);
    if n_parts > 4096 || n_extra > 256 || n_inst > 8192 || mo + part_tbl + n_parts * 4 > data.len()
    {
        return None;
    }
    let mut model = DecodedModel {
        model_offset,
        subtype,
        subtype_name: scene_subtype_name(subtype).to_string(),
        radius: rd_f32(data, mo + 0x18),
        center: [
            rd_f32(data, mo + 0x1C),
            rd_f32(data, mo + 0x20),
            rd_f32(data, mo + 0x24),
        ],
        bbox_min: [
            rd_f32(data, mo + 0x28),
            rd_f32(data, mo + 0x30),
            rd_f32(data, mo + 0x38),
        ],
        bbox_max: [
            rd_f32(data, mo + 0x2C),
            rd_f32(data, mo + 0x34),
            rd_f32(data, mo + 0x3C),
        ],
        ..Default::default()
    };
    for i in 0..n_parts {
        let rel = rd_u32(data, mo + part_tbl + i * 4);
        if rel == 0 || rel == EMPTY_SLOT {
            continue;
        }
        if let Some(part) = decode_mesh_part(data, mo + (rel as usize)) {
            if !part.indices.is_empty() || !part.vertices.is_empty() {
                model.parts.push(part);
            }
        }
    }
    compute_model_bounds(&mut model);
    Some(model)
}

fn compute_model_bounds(m: &mut DecodedModel) {
    let mut any = false;
    let (mut lo, mut hi) = ([0.0f32; 3], [0.0f32; 3]);
    let (mut gh, mut tris) = (FNV_OFFSET, 0u32);
    for part in &m.parts {
        tris += (part.indices.len() / 3) as u32;
        gh = fnv1a64(&part.geometry_hash.to_le_bytes(), gh);
        for v in &part.vertices {
            if !any {
                lo = v.pos;
                hi = v.pos;
                any = true;
            } else {
                for k in 0..3 {
                    lo[k] = lo[k].min(v.pos[k]);
                    hi[k] = hi[k].max(v.pos[k]);
                }
            }
        }
    }
    m.tri_count = tris;
    m.geometry_hash = gh;
    if any {
        m.bbox_min = lo;
        m.bbox_max = hi;
        m.center = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
        let mut max_r2 = 0.0f32;
        for part in &m.parts {
            for v in &part.vertices {
                let d2 = (v.pos[0] - m.center[0]).powi(2)
                    + (v.pos[1] - m.center[1]).powi(2)
                    + (v.pos[2] - m.center[2]).powi(2);
                max_r2 = max_r2.max(d2);
            }
        }
        m.radius = max_r2.sqrt();
    }
}

pub(crate) fn fnv1a64(bytes: &[u8], mut h: u64) -> u64 {
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

pub(crate) fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn rd_f32(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

pub(crate) fn read_cstr(b: &[u8], o: usize, max_len: usize) -> String {
    let slice = &b[o..(o + max_len).min(b.len())];
    let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..len]).into_owned()
}
