//! Draws a small picture of a retail model with its own textures, for the Asset Library.
//!
//! ledger: EOD-RETAIL-01

use crate::retail_mesh::{decode_model_file, parse_scene_graph, DecodedModel, DecodedPart, MeshVertex};
use crate::retail_tex::{decode_texture, downsample_rgba_box, write_png_thumbnail, DecodedTexture};
use crate::rst0::Rst0Archive;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;

pub const MODEL_PICTURE_SIZE: u32 = 192;
/// Drawn larger and shrunk, so edges come out smooth.
const OVERSAMPLE: u32 = 3;
/// Seen from the front right and a little above.
const TURN_DEG: f32 = 35.0;
const TILT_DEG: f32 = 20.0;
const LIGHT: [f32; 3] = [0.35, 0.8, 0.5];

/// Draws every object in one archive into `out_dir`, one PNG each, named as in the catalog key.
/// Returns how many it drew.
pub fn draw_archive_models(archive: &Rst0Archive, out_dir: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(out_dir)?;
    let mut models: Vec<(String, DecodedModel)> = Vec::new();
    let mut texture_files = Vec::new();
    for entry in archive.entries() {
        let Some(bytes) = archive.member_bytes(entry) else { continue };
        let name = entry.name.to_ascii_lowercase();
        if entry.fourcc == "GRAF" || name == "track.grf" {
            let scene = parse_scene_graph(bytes, false).unwrap_or_default();
            models.extend(scene.unique_models.into_iter().map(|m| (format!("graf_0x{:x}", m.model_offset), m)));
        } else if entry.fourcc == "MODL" || name.ends_with(".mod") {
            models.extend(decode_model_file(bytes).map(|m| (entry.name.clone(), m)));
        } else {
            texture_files.push((name, bytes));
        }
    }
    let textures: HashMap<String, DecodedTexture> = texture_files
        .par_iter()
        .filter_map(|(name, bytes)| {
            let texture = decode_texture(bytes, true).ok()?;
            Some((name.trim_end_matches(".tex").to_string(), texture))
        })
        .collect();
    let drawn = models
        .par_iter()
        .filter_map(|(name, model)| {
            let picture = draw_model(model, &textures, MODEL_PICTURE_SIZE)?;
            write_png_thumbnail(&picture, MODEL_PICTURE_SIZE, &out_dir.join(picture_file(name))).ok()
        })
        .count();
    Ok(drawn)
}

/// The picture's file name for the last part of a catalog key.
pub fn picture_file(member: &str) -> String {
    let safe: String = member.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("{safe}.png")
}

/// Draws one model on a clear background. `None` when it has nothing to show.
pub fn draw_model(
    model: &DecodedModel,
    textures: &HashMap<String, DecodedTexture>,
    size: u32,
) -> Option<DecodedTexture> {
    draw(model, textures, size, false).or_else(|| {
        // Only a painted shadow, or something just as faint: show its shape in plain grey.
        let used: Vec<String> = model.parts.iter().map(texture_name).collect();
        let mut textures: HashMap<_, _> =
            used.into_iter().filter_map(|n| Some((n.clone(), textures.get(&n)?.clone()))).collect();
        for t in textures.values_mut().filter(|t| t.alpha_kind != "opaque") {
            let most = t.rgba.iter().skip(3).step_by(4).copied().max().unwrap_or(0).max(1);
            for p in t.rgba.chunks_exact_mut(4) {
                p[3] = (u16::from(p[3]) * 230 / u16::from(most)) as u8;
                if p[..3].iter().all(|c| *c < 90) {
                    p[..3].fill(90);
                }
            }
        }
        draw(model, &textures, size, true)
    })
}

fn draw(
    model: &DecodedModel,
    textures: &HashMap<String, DecodedTexture>,
    size: u32,
    shadows: bool,
) -> Option<DecodedTexture> {
    // Shadows painted on the ground are not part of the object.
    let shown = |p: &DecodedPart| shadows || texture_name(p) != "shadow";
    let corners: Vec<[f32; 3]> = model.parts.iter().filter(|p| shown(p)).flat_map(corner_points).collect();
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in &corners {
        for k in 0..2 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    let span = (high[0] - low[0]).max(high[1] - low[1]);
    if corners.is_empty() || !span.is_finite() || span <= 0.0 {
        return None;
    }

    let side = size * OVERSAMPLE;
    let scale = side as f32 * 0.94 / span;
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    let mut canvas = Canvas {
        side: side as usize,
        rgba: vec![0; (side * side * 4) as usize],
        depth: vec![f32::MIN; (side * side) as usize],
    };
    // Solid parts first, so see-through ones have something behind them.
    let (solid, clear): (Vec<_>, Vec<_>) = model
        .parts
        .iter()
        .filter(|p| shown(p))
        .map(|p| (p, textures.get(texture_name(p).as_str())))
        .partition(|(_, t)| t.is_none_or(|t| t.alpha_kind != "blend"));
    for (part, texture) in solid.into_iter().chain(clear) {
        for tri in part.indices.chunks_exact(3) {
            let at = |i: u32| part.vertices.get(i as usize);
            let (Some(a), Some(b), Some(c)) = (at(tri[0]), at(tri[1]), at(tri[2])) else { continue };
            canvas.triangle([a, b, c], texture, |p| {
                let p = turn(p);
                let half = side as f32 / 2.0;
                [half + (p[0] - middle[0]) * scale, half - (p[1] - middle[1]) * scale, p[2]]
            });
        }
    }
    if canvas.rgba.chunks_exact(4).all(|p| p[3] == 0) {
        return None;
    }
    Some(DecodedTexture {
        width: size,
        height: size,
        levels: 1,
        format: 0,
        bits_per_pixel: 32,
        alpha_kind: "blend".into(),
        average_rgb: [0; 3],
        rgba: downsample_rgba_box(&canvas.rgba, side, side, size, size),
    })
}

fn texture_name(part: &DecodedPart) -> String {
    part.texture.to_ascii_lowercase().trim_end_matches(".tex").to_string()
}

fn corner_points(part: &DecodedPart) -> impl Iterator<Item = [f32; 3]> + '_ {
    part.indices.iter().filter_map(|i| part.vertices.get(*i as usize)).map(|v| turn(v.pos))
}

/// Turns the model to face the viewer: x right, y up, z towards the viewer.
fn turn(p: [f32; 3]) -> [f32; 3] {
    let (sy, cy) = TURN_DEG.to_radians().sin_cos();
    let (sx, cx) = TILT_DEG.to_radians().sin_cos();
    // In the game's world, z runs away from someone who has x on their right.
    let (x, z) = (p[0] * cy + p[2] * sy, p[0] * sy - p[2] * cy);
    [x, p[1] * cx - z * sx, p[1] * sx + z * cx]
}

struct Canvas {
    side: usize,
    rgba: Vec<u8>,
    depth: Vec<f32>,
}

impl Canvas {
    fn triangle(
        &mut self,
        corners: [&MeshVertex; 3],
        texture: Option<&DecodedTexture>,
        place: impl Fn([f32; 3]) -> [f32; 3],
    ) {
        let [a, b, c] = corners.map(|v| place(v.pos));
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if !area.is_finite() || area.abs() < 1e-6 {
            return;
        }
        let light = brightness(corners);
        let side = self.side;
        let limit = move |v: f32| (v.max(0.0) as usize).min(side);
        let range = |k: usize| limit(a[k].min(b[k]).min(c[k]).floor())..limit(a[k].max(b[k]).max(c[k]).ceil() + 1.0);
        for y in range(1) {
            for x in range(0) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let wb = ((px - a[0]) * (c[1] - a[1]) - (py - a[1]) * (c[0] - a[0])) / area;
                let wc = ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area;
                let wa = 1.0 - wb - wc;
                if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                    continue;
                }
                let depth = wa * a[2] + wb * b[2] + wc * c[2];
                let mix = |k: usize| wa * corners[0].uv[k] + wb * corners[1].uv[k] + wc * corners[2].uv[k];
                self.put(y * side + x, depth, sample(texture, mix(0), mix(1)), light);
            }
        }
    }

    fn put(&mut self, at: usize, depth: f32, color: [u8; 4], light: f32) {
        // A faint pixel is a hole, as in a fence or between leaves.
        if color[3] < 40 || depth <= self.depth[at] {
            return;
        }
        let alpha = f32::from(color[3]) / 255.0;
        let pixel = &mut self.rgba[at * 4..at * 4 + 4];
        let behind = if pixel[3] == 0 { 0.0 } else { 1.0 - alpha };
        for k in 0..3 {
            let lit = f32::from(color[k]) * light;
            pixel[k] = (lit * (1.0 - behind) + f32::from(pixel[k]) * behind).min(255.0) as u8;
        }
        pixel[3] = pixel[3].max(color[3]);
        if alpha > 0.5 {
            self.depth[at] = depth;
        }
    }
}

/// Both sides are lit alike, because the game's thin walls face either way.
fn brightness(corners: [&MeshVertex; 3]) -> f32 {
    let [a, b, c] = corners.map(|v| v.pos);
    let (u, v) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let length = |p: [f32; 3]| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-12);
    let facing = (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]) / (length(n) * length(LIGHT));
    0.75 + 0.45 * facing.abs()
}

fn sample(texture: Option<&DecodedTexture>, u: f32, v: f32) -> [u8; 4] {
    let Some(t) = texture.filter(|t| t.width > 0 && t.height > 0 && u.is_finite() && v.is_finite()) else {
        return [150, 150, 150, 255];
    };
    let texel = |f: f32, n: u32| ((f.rem_euclid(1.0) * n as f32) as usize).min(n as usize - 1);
    let at = (texel(v, t.height) * t.width as usize + texel(u, t.width)) * 4;
    match t.rgba.get(at..at + 4) {
        Some(p) => [p[0], p[1], p[2], p[3]],
        None => [150, 150, 150, 255],
    }
}
