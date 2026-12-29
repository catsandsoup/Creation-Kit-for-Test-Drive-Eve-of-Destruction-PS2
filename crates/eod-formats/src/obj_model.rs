//! Turns an `.obj` with its `.mtl` materials and pictures into a model the game can show.
//!
//! `.obj` files have z pointing at the viewer and pictures that start at the bottom; the game's
//! world and pictures are the other way round, so both are flipped here.
//!
//! ledger: WF2-IMPORT-01

use crate::model_file::{ModelAlpha, ModelFile, ModelPart, ModelTexture, LARGEST_TEXTURE};
use crate::obj_import::{parse_obj, ObjCorner, ObjFile, ObjImportError};
use crate::retail_mesh::MeshVertex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ObjModel {
    /// Standing on its origin, which is the middle of its base.
    pub model: ModelFile,
    /// Where that origin was in the `.obj`, in the game's axes.
    pub origin: [f32; 3],
    /// Plain-language notes about pictures that could not be found or read.
    pub notes: Vec<String>,
}

#[derive(Default)]
struct Material {
    color: Option<[f32; 3]>,
    opacity: Option<f32>,
    picture: Option<PathBuf>,
}

pub fn import_obj_model(path: &Path) -> Result<ObjModel, ObjImportError> {
    let bytes = std::fs::read(path).map_err(|e| ObjImportError::Unreadable(e.to_string()))?;
    let obj = parse_obj(std::str::from_utf8(&bytes).map_err(|_| ObjImportError::InvalidUtf8)?)?;
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut notes = Vec::new();
    let mut materials: HashMap<String, Material> = HashMap::new();
    for name in &obj.material_files {
        match find_beside(folder, name).and_then(|p| Some((std::fs::read(&p).ok()?, p))) {
            Some((text, file)) => read_materials(&String::from_utf8_lossy(&text), file.parent().unwrap_or(folder), &mut materials, &mut notes),
            None => notes.push(format!("The material file {name} was not found")),
        }
    }
    let mut model = build_parts(&obj);
    for (slot, name) in obj.materials.iter().enumerate() {
        let Some(part) = model.parts.get_mut(slot).filter(|p| !p.indices.is_empty()) else { continue };
        let Some(material) = materials.get(name) else {
            if !name.is_empty() && !materials.is_empty() {
                notes.push(format!("The material {name} is not described"));
            }
            continue;
        };
        if let Some(texture) = texture_of(name, material, &mut notes) {
            part.texture = Some(model.textures.len() as u32);
            model.textures.push(texture);
        }
    }
    model.parts.retain(|p| !p.indices.is_empty());
    let (low, high) = model.bounds();
    let origin = [(low[0] + high[0]) / 2.0, low[1], (low[2] + high[2]) / 2.0];
    for v in model.parts.iter_mut().flat_map(|p| &mut p.vertices) {
        for k in 0..3 {
            v.pos[k] -= origin[k];
        }
    }
    Ok(ObjModel { model, origin, notes })
}

/// One part per material, in material order; some may be empty.
fn build_parts(obj: &ObjFile) -> ModelFile {
    let mut parts: Vec<ModelPart> = obj.materials.iter().map(|_| ModelPart::default()).collect();
    let mut placed: HashMap<(u32, ObjCorner), u32> = HashMap::new();
    for (corners, material) in &obj.triangles {
        let at = corners.map(|c| flip(obj.positions[c.pos as usize]));
        let flat = face_normal(at);
        let part = &mut parts[*material as usize];
        // Mirroring turns every triangle inside out, so its corners go the other way round.
        for k in [0, 2, 1] {
            let corner = corners[k];
            let vertex = MeshVertex {
                pos: at[k],
                normal: corner.normal.map_or(flat, |n| flip(obj.normals[n as usize])),
                uv: corner.uv.map(|t| obj.uvs[t as usize]).map_or([0.0; 2], |[u, v]| [u, 1.0 - v]),
            };
            let push = |part: &mut ModelPart| {
                part.vertices.push(vertex);
                part.vertices.len() as u32 - 1
            };
            // Without a normal each face keeps its own, so its corners cannot be shared.
            let index = match corner.normal {
                Some(_) => *placed.entry((*material, corner)).or_insert_with(|| push(part)),
                None => push(part),
            };
            part.indices.push(index);
        }
    }
    ModelFile { textures: Vec::new(), parts }
}

fn flip(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[1], -p[2]]
}

/// The way a mirrored triangle faces once its corners are put back in order.
fn face_normal([a, b, c]: [[f32; 3]; 3]) -> [f32; 3] {
    let (u, v) = ([0, 1, 2].map(|k| c[k] - a[k]), [0, 1, 2].map(|k| b[k] - a[k]));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 1e-20 && len.is_finite() { n.map(|c| c / len) } else { [0.0, 1.0, 0.0] }
}

fn read_materials(text: &str, folder: &Path, out: &mut HashMap<String, Material>, notes: &mut Vec<String>) {
    let mut name = String::new();
    for line in text.lines() {
        let (kind, rest) = line.trim().split_once(char::is_whitespace).unwrap_or((line.trim(), ""));
        let rest = rest.trim();
        if kind == "newmtl" {
            name = rest.to_string();
            out.insert(name.clone(), Material::default());
            continue;
        }
        let Some(material) = out.get_mut(&name) else { continue };
        let first = || rest.split_whitespace().next()?.parse::<f32>().ok().filter(|v| v.is_finite());
        match kind {
            "Kd" => {
                let c: Vec<f32> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
                material.color = c.try_into().ok();
            }
            "d" => material.opacity = first(),
            "Tr" => material.opacity = first().map(|t| 1.0 - t),
            "map_Kd" => match picture_path(rest, folder) {
                Some(p) => material.picture = Some(p),
                None => notes.push(format!("The picture {rest} was not found")),
            },
            _ => {}
        }
    }
}

/// The value may start with options such as `-s 1 1 1`, and the name itself may hold spaces.
fn picture_path(value: &str, folder: &Path) -> Option<PathBuf> {
    let mut rest = value;
    loop {
        if let Some(found) = find_beside(folder, rest) {
            return Some(found);
        }
        rest = rest.split_once(char::is_whitespace)?.1.trim_start();
    }
}

/// Files written on another computer name folders that are not here, so the bare name counts too.
fn find_beside(folder: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim_matches('"').replace('\\', "/");
    let bare = name.rsplit('/').next().filter(|n| !n.is_empty())?;
    let direct = folder.join(&name);
    if direct.is_file() {
        return Some(direct);
    }
    let places = [folder.to_path_buf(), folder.join("textures"), folder.join("Textures")];
    places.iter().find_map(|place| {
        let files = std::fs::read_dir(place).ok()?;
        files.flatten().map(|f| f.path()).find(|p| {
            p.is_file() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(bare))
        })
    })
}

fn texture_of(name: &str, material: &Material, notes: &mut Vec<String>) -> Option<ModelTexture> {
    let opacity = material.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
    if let Some(path) = &material.picture {
        match read_picture(path) {
            Ok((width, height, mut rgba)) => {
                if opacity < 1.0 {
                    rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = (f32::from(*a) * opacity) as u8);
                }
                let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                return Some(ModelTexture { name: stem, width, height, alpha: alpha_of(&rgba), rgba });
            }
            Err(e) => notes.push(format!("The picture {} could not be read: {e}", path.display())),
        }
    }
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let c = material.color?;
    let rgba = vec![byte(c[0]), byte(c[1]), byte(c[2]), byte(opacity)];
    Some(ModelTexture { name: name.to_string(), width: 1, height: 1, alpha: alpha_of(&rgba), rgba })
}

fn read_picture(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let picture = image::ImageReader::open(path).map_err(|e| e.to_string())?;
    let mut picture = picture.with_guessed_format().map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    if picture.width() > LARGEST_TEXTURE || picture.height() > LARGEST_TEXTURE {
        picture = picture.thumbnail(LARGEST_TEXTURE, LARGEST_TEXTURE);
    }
    let picture = picture.into_rgba8();
    if picture.width() == 0 || picture.height() == 0 {
        return Err("it is empty".into());
    }
    Ok((picture.width(), picture.height(), picture.into_raw()))
}

/// Pictures with mostly hard edges are holes, as in fences; others are glass.
fn alpha_of(rgba: &[u8]) -> ModelAlpha {
    let (mut clear, mut partly) = (0usize, 0usize);
    for a in rgba.iter().skip(3).step_by(4) {
        clear += usize::from(*a < 250);
        partly += usize::from((13..250).contains(a));
    }
    match (clear, partly) {
        (0, _) => ModelAlpha::Opaque,
        (clear, partly) if partly * 4 < clear => ModelAlpha::Cutout,
        _ => ModelAlpha::Blend,
    }
}
