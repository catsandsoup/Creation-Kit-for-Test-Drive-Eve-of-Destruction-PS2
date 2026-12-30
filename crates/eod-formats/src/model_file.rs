//! One textured model in the form the running game loads (`model.load`), whether it comes from the
//! disc or from a player's own file.
//!
//! Little endian: `EODMODEL`, u32 version, u32 textures, u32 parts; each texture: u32 name length,
//! name, u32 width, u32 height, u32 alpha kind, RGBA8; each part: u32 texture or `!0`, u32
//! vertices, u32 indices, vertices (position, normal, uv as f32), u32 indices.
//!
//! ledger: EOD-RETAIL-01

use crate::retail_mesh::{
    decode_model_file, parse_scene_graph, recenter_model_to_base_origin, DecodedModel, DecodedPart, MeshVertex,
};
use crate::retail_tex::{decode_texture, DecodedTexture};
use crate::rst0::Rst0Archive;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAGIC: &[u8; 8] = b"EODMODEL";
pub const MODEL_FILE_VERSION: u32 = 1;
pub const LARGEST_TEXTURE: u32 = 4096;
const MOST_TEXTURES: usize = 4096;
const MOST_PARTS: usize = 65536;
const NO_TEXTURE: u32 = u32::MAX;
const VERTEX_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ModelAlpha {
    Opaque = 0,
    Cutout = 1,
    Blend = 2,
}

impl ModelAlpha {
    fn of(kind: &str) -> Self {
        match kind {
            "blend" => Self::Blend,
            "cutout" => Self::Cutout,
            _ => Self::Opaque,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelTexture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub alpha: ModelAlpha,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct ModelPart {
    pub texture: Option<u32>,
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct ModelFile {
    pub textures: Vec<ModelTexture>,
    pub parts: Vec<ModelPart>,
}

impl ModelFile {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let word = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        word(&mut out, MODEL_FILE_VERSION);
        word(&mut out, self.textures.len() as u32);
        word(&mut out, self.parts.len() as u32);
        for t in &self.textures {
            let mut end = t.name.len().min(256);
            while !t.name.is_char_boundary(end) {
                end -= 1;
            }
            word(&mut out, end as u32);
            out.extend_from_slice(&t.name.as_bytes()[..end]);
            word(&mut out, t.width);
            word(&mut out, t.height);
            word(&mut out, t.alpha as u32);
            out.extend_from_slice(&t.rgba);
        }
        for p in &self.parts {
            word(&mut out, p.texture.unwrap_or(NO_TEXTURE));
            word(&mut out, p.vertices.len() as u32);
            word(&mut out, p.indices.len() as u32);
            for v in &p.vertices {
                for f in v.pos.iter().chain(&v.normal).chain(&v.uv) {
                    out.extend_from_slice(&f.to_le_bytes());
                }
            }
            for i in &p.indices {
                word(&mut out, *i);
            }
        }
        out
    }

    /// Reads a file back, refusing anything the game would refuse.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        if r.take(8)? != MAGIC || r.word()? != MODEL_FILE_VERSION {
            return None;
        }
        let (textures, parts) = (r.word()? as usize, r.word()? as usize);
        if textures > MOST_TEXTURES || parts > MOST_PARTS {
            return None;
        }
        let mut out = Self::default();
        for _ in 0..textures {
            let len = r.word()? as usize;
            let name = String::from_utf8_lossy(r.take((len <= 256).then_some(len)?)?).into_owned();
            let (width, height) = (r.word()?, r.word()?);
            let alpha = match r.word()? {
                0 => ModelAlpha::Opaque,
                1 => ModelAlpha::Cutout,
                2 => ModelAlpha::Blend,
                _ => return None,
            };
            if !(1..=LARGEST_TEXTURE).contains(&width) || !(1..=LARGEST_TEXTURE).contains(&height) {
                return None;
            }
            let rgba = r.take(width as usize * height as usize * 4)?.to_vec();
            out.textures.push(ModelTexture { name, width, height, alpha, rgba });
        }
        for _ in 0..parts {
            let texture = Some(r.word()?).filter(|t| *t != NO_TEXTURE);
            let (vertices, indices) = (r.word()? as usize, r.word()? as usize);
            if indices % 3 != 0 || texture.is_some_and(|t| t as usize >= textures) {
                return None;
            }
            let floats = words(r.take(vertices.checked_mul(VERTEX_BYTES)?)?).map(f32::from_bits);
            let floats: Vec<f32> = floats.collect();
            let indices: Vec<u32> = words(r.take(indices.checked_mul(4)?)?).collect();
            if floats.iter().any(|f| !f.is_finite()) || indices.iter().any(|i| *i as usize >= vertices) {
                return None;
            }
            let vertices = floats.chunks_exact(8).map(|f| MeshVertex {
                pos: [f[0], f[1], f[2]],
                normal: [f[3], f[4], f[5]],
                uv: [f[6], f[7]],
            });
            out.parts.push(ModelPart { texture, vertices: vertices.collect(), indices });
        }
        (r.0.is_empty() && out.triangles() > 0).then_some(out)
    }

    pub fn triangles(&self) -> usize {
        self.parts.iter().map(|p| p.indices.len() / 3).sum()
    }

    /// Lowest and highest corner of everything in the model.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut box_ = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in self.parts.iter().flat_map(|p| &p.vertices) {
            for k in 0..3 {
                box_.0[k] = box_.0[k].min(v.pos[k]);
                box_.1[k] = box_.1[k].max(v.pos[k]);
            }
        }
        box_
    }

    /// The same model in the form the picture drawer takes.
    pub fn for_picture(&self) -> (DecodedModel, HashMap<String, DecodedTexture>) {
        let name = |i: u32| format!("texture {i}");
        let parts = self.parts.iter().map(|p| DecodedPart {
            texture: p.texture.map(name).unwrap_or_default(),
            vertices: p.vertices.clone(),
            indices: p.indices.clone(),
            ..Default::default()
        });
        let textures = self.textures.iter().enumerate().map(|(i, t)| {
            let texture = DecodedTexture {
                width: t.width,
                height: t.height,
                levels: 1,
                format: 0,
                bits_per_pixel: 32,
                alpha_kind: if t.alpha == ModelAlpha::Blend { "blend" } else { "opaque" }.into(),
                average_rgb: [0; 3],
                rgba: t.rgba.clone(),
            };
            (name(i as u32), texture)
        });
        (DecodedModel { parts: parts.collect(), ..Default::default() }, textures.collect())
    }

    fn from_retail(model: &DecodedModel, mut texture: impl FnMut(&str) -> Option<DecodedTexture>) -> Self {
        let mut out = Self::default();
        let mut slots: HashMap<String, Option<u32>> = HashMap::new();
        for part in model.parts.iter().filter(|p| p.indices.len() >= 3) {
            let name = texture_stem(&part.texture);
            let slot = *slots.entry(name.clone()).or_insert_with(|| {
                let t = texture(&name).filter(|_| !name.is_empty())?;
                out.textures.push(ModelTexture {
                    alpha: ModelAlpha::of(&t.alpha_kind),
                    name,
                    width: t.width,
                    height: t.height,
                    rgba: t.rgba,
                });
                Some(out.textures.len() as u32 - 1)
            });
            out.parts.push(ModelPart {
                texture: slot,
                vertices: part.vertices.clone(),
                indices: part.indices.clone(),
            });
        }
        out
    }
}

fn texture_stem(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    name.strip_suffix(".tex").unwrap_or(&name).to_string()
}

/// Imported models are named after their contents: `custom/<hash>`.
pub fn custom_model_key(model_bytes: &[u8]) -> String {
    format!("custom/{}", crate::eodmod::sha256_hex(model_bytes))
}

/// Where a project keeps an imported model. `None` for keys that are not imported models.
pub fn custom_model_file(bundle: Option<&Path>, key: &str) -> Option<PathBuf> {
    let hash = key.strip_prefix("custom/").filter(|h| crate::eodmod::is_sha256_hex(h))?;
    Some(bundle?.join("source/models").join(format!("{hash}.eodmodel")))
}

/// Reads library models from the game disc, keeping the archives it has opened.
pub struct DiscModels {
    disc: PathBuf,
    archives: HashMap<PathBuf, Option<Arc<Rst0Archive>>>,
}

impl DiscModels {
    pub fn new(disc: &Path) -> Self {
        Self { disc: disc.to_path_buf(), archives: HashMap::new() }
    }

    /// A library texture such as `tex/TRK/AFTON/dirt01.tm0`, on a square metre lying flat.
    fn texture(&mut self, kind: &str, stem: &str, member: &str) -> Option<ModelFile> {
        let home = self.archive(kind, stem)?;
        let entry = home.entries().iter().find(|e| e.name.eq_ignore_ascii_case(member))?;
        let t = decode_texture(home.member_bytes(entry)?, true).ok()?;
        let corner = |x: f32, z: f32| MeshVertex { pos: [x - 0.5, 0.0, z - 0.5], normal: [0.0, 1.0, 0.0], uv: [x, z] };
        Some(ModelFile {
            textures: vec![ModelTexture {
                name: texture_stem(member),
                alpha: ModelAlpha::of(&t.alpha_kind),
                width: t.width,
                height: t.height,
                rgba: t.rgba,
            }],
            parts: vec![ModelPart {
                texture: Some(0),
                vertices: vec![corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)],
                indices: vec![0, 2, 1, 0, 3, 2],
            }],
        })
    }

    /// The model behind a library key such as `univ/RES/RACE/W_hayg1.mod`, or a texture's.
    pub fn read(&mut self, key: &str) -> Option<ModelFile> {
        if let Some([kind, stem, member]) = key.strip_prefix("tex/").and_then(|k| <[&str; 3]>::try_from(k.split('/').collect::<Vec<_>>()).ok()) {
            return self.texture(kind, stem, member);
        }
        let mut words = key.split('/');
        let (Some("univ"), Some(kind), Some(stem), Some(member), None) =
            (words.next(), words.next(), words.next(), words.next(), words.next())
        else {
            return None;
        };
        let home = self.archive(kind, stem)?;
        let model = match member.strip_prefix("graf_0x") {
            Some(hex) => {
                let offset = u32::from_str_radix(hex, 16).ok()?;
                let graphs = home.entries().iter().filter(|e| e.fourcc == "GRAF" || e.name.eq_ignore_ascii_case("track.grf"));
                let mut model = graphs
                    .filter_map(|e| parse_scene_graph(home.member_bytes(e)?, false))
                    .flat_map(|scene| scene.unique_models)
                    .find(|m| m.model_offset == offset)?;
                // The library stands these on the ground; the disc has them where the track does.
                recenter_model_to_base_origin(&mut model);
                model
            }
            None => {
                let entry = home.entries().iter().find(|e| e.name.eq_ignore_ascii_case(member))?;
                decode_model_file(home.member_bytes(entry)?)?
            }
        };
        let shared: Vec<_> = ["RACE", "COMMON", "CT"].iter().filter_map(|s| self.archive("RES", s)).collect();
        let file = ModelFile::from_retail(&model, |name| {
            std::iter::once(&home).chain(&shared).find_map(|archive| {
                let entry = archive.entries().iter().find(|e| {
                    (e.fourcc == "TEX " || e.name.to_ascii_lowercase().ends_with(".tex")) && texture_stem(&e.name) == name
                })?;
                decode_texture(archive.member_bytes(entry)?, true).ok()
            })
        });
        (file.triangles() > 0).then_some(file)
    }

    fn archive(&mut self, kind: &str, stem: &str) -> Option<Arc<Rst0Archive>> {
        let folder = match kind {
            "TRK" => "TRACKS",
            "RES" => "RES",
            "CAR" => "CAR",
            _ => return None,
        };
        let path = find_file(&self.disc.join("DATA").join(folder), stem, kind)?;
        let open = |path: &PathBuf| Rst0Archive::open(path, false).ok().map(Arc::new);
        self.archives.entry(path).or_insert_with_key(open).clone()
    }
}

/// The disc's file names are upper case, but copies of it are not always.
fn find_file(folder: &Path, stem: &str, extension: &str) -> Option<PathBuf> {
    let plain = folder.join(format!("{stem}.{extension}"));
    if plain.is_file() {
        return Some(plain);
    }
    let same = |a: Option<&std::ffi::OsStr>, b: &str| a.is_some_and(|a| a.eq_ignore_ascii_case(b));
    let files = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path());
    let mut deeper = Vec::new();
    for path in files {
        if path.is_dir() {
            deeper.push(path);
        } else if same(path.file_stem(), stem) && same(path.extension(), extension) {
            return Some(path);
        }
    }
    deeper.iter().find_map(|d| find_file(d, stem, extension))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
    fn word(&mut self) -> Option<u32> {
        words(self.take(4)?).next()
    }
}

fn words(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
