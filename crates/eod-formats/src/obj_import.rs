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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedObjMesh {
    pub triangles: Vec<[[f32; 3]; 3]>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub oversized_warning: bool,
}

/// Parses a Wavefront `.obj` buffer into world triangles with strict bounds validation.
pub fn parse_obj_mesh(bytes: &[u8]) -> Result<ImportedObjMesh, ObjImportError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ObjImportError::InvalidUtf8)?;
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut triangles: Vec<[[f32; 3]; 3]> = Vec::new();
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];

    for (line_idx, raw_line) in text.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let x: f32 = parts
                    .next()
                    .and_then(|s| s.parse().ok())
                    .filter(|v: &f32| v.is_finite())
                    .ok_or(ObjImportError::MalformedVertex(line_no))?;
                let y: f32 = parts
                    .next()
                    .and_then(|s| s.parse().ok())
                    .filter(|v: &f32| v.is_finite())
                    .ok_or(ObjImportError::MalformedVertex(line_no))?;
                let z: f32 = parts
                    .next()
                    .and_then(|s| s.parse().ok())
                    .filter(|v: &f32| v.is_finite())
                    .ok_or(ObjImportError::MalformedVertex(line_no))?;
                verts.push([x, y, z]);
                for (i, c) in [x, y, z].into_iter().enumerate() {
                    bmin[i] = bmin[i].min(c);
                    bmax[i] = bmax[i].max(c);
                }
            }
            Some("f") => {
                let mut face_idx = Vec::new();
                for tok in parts {
                    let v_str = tok.split('/').next().unwrap_or("");
                    let raw_i: i64 = v_str
                        .parse()
                        .map_err(|_| ObjImportError::IndexOutOfBounds(line_no))?;
                    let resolved = if raw_i > 0 {
                        (raw_i - 1) as usize
                    } else if raw_i < 0 {
                        let back = (-raw_i) as usize;
                        if back > verts.len() {
                            return Err(ObjImportError::IndexOutOfBounds(line_no));
                        }
                        verts.len() - back
                    } else {
                        return Err(ObjImportError::IndexOutOfBounds(line_no));
                    };
                    if resolved >= verts.len() {
                        return Err(ObjImportError::IndexOutOfBounds(line_no));
                    }
                    face_idx.push(resolved);
                }
                if face_idx.len() < 3 {
                    return Err(ObjImportError::IndexOutOfBounds(line_no));
                }
                // Fan-triangulate polygons/quads.
                for i in 1..(face_idx.len() - 1) {
                    triangles.push([verts[face_idx[0]], verts[face_idx[i]], verts[face_idx[i + 1]]]);
                }
            }
            _ => {}
        }
    }

    if triangles.is_empty() {
        return Err(ObjImportError::EmptyMesh);
    }
    let oversized_warning = triangles.len() > OVERSIZED_TRI_WARNING_THRESHOLD;
    Ok(ImportedObjMesh {
        triangles,
        bounds_min: bmin,
        bounds_max: bmax,
        oversized_warning,
    })
}
