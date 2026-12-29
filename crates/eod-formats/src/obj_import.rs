//! Pure-Rust Wavefront `.obj` mesh importer with >250k triangle decimation warning (`WF2-IMPORT-01`).

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const OVERSIZED_TRI_WARNING_THRESHOLD: usize = 250_000;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ObjImportError {
    #[error("invalid UTF-8 in OBJ file")]
    InvalidUtf8,
    #[error("OBJ contains no valid triangles")]
    EmptyMesh,
    #[error("malformed vertex coordinate on line {0}")]
    MalformedVertex(usize),
    #[error("out-of-bounds face vertex index on line {0}")]
    IndexOutOfBounds(usize),
    #[error("the file could not be read: {0}")]
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedObjMesh {
    pub triangles: Vec<[[f32; 3]; 3]>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub oversized_warning: bool,
}

/// Which position, texture coordinate and normal one corner of a face uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ObjCorner {
    pub pos: u32,
    pub uv: Option<u32>,
    pub normal: Option<u32>,
}

#[derive(Debug, Default)]
pub(crate) struct ObjFile {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub normals: Vec<[f32; 3]>,
    /// Material names in the order they are first used. The first is empty: "none given yet".
    pub materials: Vec<String>,
    /// Triangles, each with its place in `materials`.
    pub triangles: Vec<([ObjCorner; 3], u32)>,
    pub material_files: Vec<String>,
}

fn numbers<'a, const N: usize>(words: &mut impl Iterator<Item = &'a str>, line: usize) -> Result<[f32; N], ObjImportError> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = words
            .next()
            .and_then(|s| s.parse().ok())
            .filter(|v: &f32| v.is_finite())
            .ok_or(ObjImportError::MalformedVertex(line))?;
    }
    Ok(out)
}

/// `raw` counts from 1, or back from the end when negative.
fn resolve(raw: &str, count: usize, line: usize) -> Result<u32, ObjImportError> {
    let bad = ObjImportError::IndexOutOfBounds(line);
    let Ok(i) = raw.parse::<i64>() else { return Err(bad) };
    let at = if i > 0 { i - 1 } else { count as i64 + i };
    if i == 0 || at < 0 || at >= count as i64 {
        return Err(bad);
    }
    u32::try_from(at).map_err(|_| bad)
}

pub(crate) fn parse_obj(text: &str) -> Result<ObjFile, ObjImportError> {
    let mut out = ObjFile { materials: vec![String::new()], ..Default::default() };
    let mut material = 0u32;
    let mut face = Vec::new();
    for (line_idx, raw_line) in text.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.split('#').next().unwrap_or("").trim();
        let (kind, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let mut words = rest.split_whitespace();
        match kind {
            "v" => out.positions.push(numbers(&mut words, line_no)?),
            "vn" => out.normals.push(numbers(&mut words, line_no)?),
            "vt" => {
                let [u] = numbers(&mut words, line_no)?;
                // The second number may be left out.
                let v = words.next().and_then(|s| s.parse().ok()).filter(|v: &f32| v.is_finite());
                out.uvs.push([u, v.unwrap_or(0.0)]);
            }
            "mtllib" if !rest.is_empty() => out.material_files.push(rest.to_string()),
            "usemtl" => {
                material = match out.materials.iter().position(|m| m == rest) {
                    Some(i) => i as u32,
                    None => {
                        out.materials.push(rest.to_string());
                        out.materials.len() as u32 - 1
                    }
                };
            }
            "f" => {
                face.clear();
                for word in words {
                    let mut ids = word.split('/');
                    let pos = resolve(ids.next().unwrap_or(""), out.positions.len(), line_no)?;
                    let mut other = |count| match ids.next() {
                        None | Some("") => Ok(None),
                        Some(raw) => resolve(raw, count, line_no).map(Some),
                    };
                    let uv = other(out.uvs.len())?;
                    let normal = other(out.normals.len())?;
                    face.push(ObjCorner { pos, uv, normal });
                }
                if face.len() < 3 {
                    return Err(ObjImportError::IndexOutOfBounds(line_no));
                }
                // Polygons become a fan of triangles.
                for i in 1..face.len() - 1 {
                    out.triangles.push(([face[0], face[i], face[i + 1]], material));
                }
            }
            _ => {}
        }
    }
    if out.triangles.is_empty() {
        return Err(ObjImportError::EmptyMesh);
    }
    Ok(out)
}

/// Parses a Wavefront `.obj` buffer into world triangles with strict bounds validation.
pub fn parse_obj_mesh(bytes: &[u8]) -> Result<ImportedObjMesh, ObjImportError> {
    let obj = parse_obj(std::str::from_utf8(bytes).map_err(|_| ObjImportError::InvalidUtf8)?)?;
    let mut bounds_min = [f32::INFINITY; 3];
    let mut bounds_max = [f32::NEG_INFINITY; 3];
    for v in &obj.positions {
        for k in 0..3 {
            bounds_min[k] = bounds_min[k].min(v[k]);
            bounds_max[k] = bounds_max[k].max(v[k]);
        }
    }
    let triangles: Vec<_> =
        obj.triangles.iter().map(|(t, _)| t.map(|c| obj.positions[c.pos as usize])).collect();
    Ok(ImportedObjMesh {
        oversized_warning: triangles.len() > OVERSIZED_TRI_WARNING_THRESHOLD,
        triangles,
        bounds_min,
        bounds_max,
    })
}
