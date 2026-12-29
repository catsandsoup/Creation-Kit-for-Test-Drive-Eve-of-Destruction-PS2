//! `library-check`: puts Asset Library objects into a real running game, photographs them and
//! reports the ones that do not show up or come out black.

use crate::live_edit_smoke::Session;
use anyhow::{ensure, Context, Result};
use eod_bridge::{parse_eodf_header, pick_world, set_freecam, GameView, EODF_HEADER_SIZE};
use eod_core::{BatchSpawnItem, StudioCommand};
use eod_formats::{
    compose_affine_mat4, default_kit_cache_dir, detect_retail_install, load_catalog_cache, scan_universal_library, write_png_thumbnail, CatalogObjectEntry,
    DecodedTexture, EntityKind, EntityLayer,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const COLUMNS: usize = 8;
const ROWS: usize = 5;
const SPACING: f32 = 2.0;
const FILL: f32 = 1.5;
/// How far the picture must change for an object to count as drawn there.
const CHANGED: i32 = 14;
const BLACK: f32 = 14.0;
/// Its sides use the solid black corner of their picture, so it is black in the original game too.
const BLACK_ON_DISC: &str = "univ/RES/RACE/box2.mod";
/// Whole stretches of ground do not fit a cell.
const LARGEST: f32 = 70.0;

pub fn cmd_library_check(args: &[String]) -> Result<()> {
    let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let dir = PathBuf::from(flag("--dir").context("missing required flag `--dir`")?);
    let port: u16 = flag("--port").context("missing required flag `--port`")?.parse()?;
    let every: usize = flag("--every").map_or(Ok(1), |v| v.parse())?;
    // `--part 2/4` checks the second quarter, so several games can share the work.
    let part = flag("--part").unwrap_or("1/1".into());
    let (part, parts) = part.split_once('/').context("--part looks like 2/4")?;
    let (part, parts): (usize, usize) = (part.parse()?, part_count(parts)?);
    ensure!((1..=parts).contains(&part), "--part is out of range");
    let subtype: Option<u32> = flag("--subtype").map(|v| v.parse()).transpose()?;
    let find = flag("--find").unwrap_or_default();
    let photos = flag("--photos").map(PathBuf::from);
    if let Some(p) = &photos {
        std::fs::create_dir_all(p)?;
    }
    let cache = default_kit_cache_dir();
    let catalog = load_catalog_cache(&cache).or_else(|_| {
        let disc = detect_retail_install(None).disc_dir.context("the game disc is not installed")?;
        Ok::<_, anyhow::Error>(scan_universal_library(&disc, Some(&cache))?)
    })?;
    let objects: Vec<&CatalogObjectEntry> =
        catalog
        .objects
        .iter()
        .filter(|o| (o.key.contains(&find) || o.name.contains(&find)) && size(o) < LARGEST)
        .filter(|o| subtype.is_none_or(|s| o.subtype == s))
        .step_by(every.max(1))
        .skip(part - 1)
        .step_by(parts)
        .collect();
    ensure!(!objects.is_empty(), "no library object matches");
    let s = Session::start(dir, port)?;
    println!("{}", serde_json::to_string_pretty(&photograph(&s, port, &objects, photos.as_deref())?)?);
    Ok(())
}

fn part_count(text: &str) -> Result<usize> {
    Ok(text.parse::<usize>()?.max(1))
}

fn photograph(s: &Session, port: u16, objects: &[&CatalogObjectEntry], photos: Option<&Path>) -> Result<Value> {
    let car = s.game.query_race_cars().map_err(anyhow::Error::msg)?.first().context("no cars")?.pos;
    let eye = [car[0], car[1] + 350.0, car[2]];
    let distance = 11.0;
    set_freecam(port, true, Some((eye, 0.0, 0.0)), Duration::from_secs(2))?;
    std::thread::sleep(Duration::from_millis(400));
    let view = pick_world(&s.link, 0.5, 0.5, &[]).map_err(anyhow::Error::msg)?.view.context("no camera")?;
    let ahead = view.ray(0.5, 0.5).map(|c| c as f32);
    ensure!(ahead[2].abs() > 0.99, "the camera does not look along the track: {ahead:?}");
    let empty = s.still_photo()?;
    let mut black = Vec::new();
    let mut missing = Vec::new();
    let mut refused = Vec::new();
    for (page, group) in objects.chunks(COLUMNS * ROWS).enumerate() {
        let spots: Vec<[f32; 3]> = (0..group.len())
            .map(|i| {
                let across = (i % COLUMNS) as f32 - (COLUMNS - 1) as f32 / 2.0;
                let up = (ROWS - 1) as f32 / 2.0 - (i / COLUMNS) as f32;
                [eye[0] + across * SPACING, eye[1] + up * SPACING, eye[2] + distance * ahead[2].signum()]
            })
            .collect();
        let items = group.iter().zip(&spots).map(|(o, at)| BatchSpawnItem {
            name: o.name.clone(),
            kind: EntityKind::AssetProp,
            asset_key: Some(o.key.clone()),
            transform: fitted(o, *at),
        });
        let sent = s.edit(StudioCommand::BatchSpawnEntities { layer: EntityLayer::Chaos, items: items.collect() })?;
        refused.extend(sent.problems.iter().map(|p| format!("page {page}: {p}")));
        std::thread::sleep(Duration::from_millis(120));
        let photo = s.photo()?;
        if let Some(dir) = photos {
            write_png_thumbnail(&photo, photo.width, &dir.join(format!("page_{page:03}.png")))?;
        }
        for (o, at) in group.iter().zip(&spots) {
            match brightness(&empty, &photo, &view, *at) {
                None => missing.push(o.key.clone()),
                Some(light) if light < BLACK && o.key != BLACK_ON_DISC => black.push(o.key.clone()),
                Some(_) => {}
            }
        }
        s.edit(StudioCommand::CleanChaos)?;
        let now = pick_world(&s.link, 0.5, 0.5, &[]).map_err(anyhow::Error::msg)?.view.context("no camera")?;
        ensure!((0..3).all(|k| (now.eye[k] - view.eye[k]).abs() < 0.01), "the camera moved during the check");
    }
    // Everything above compares with the empty picture, so it must still be what an empty scene shows.
    let after = s.still_photo()?;
    let changed = changed_pixels(&empty, &after);
    ensure!(changed * 200 < empty.rgba.len() / 4, "the empty scene changed during the check ({changed} pixels)");
    Ok(json!({
        "ok": refused.is_empty(),
        "checked": objects.len(),
        "refused": refused, "refused_count": refused.len(),
        "not_seen_count": missing.len(), "not_seen": missing,
        "black_count": black.len(), "black": black,
    }))
}

fn size(o: &CatalogObjectEntry) -> f32 {
    (0..3).map(|k| o.bbox_max[k] - o.bbox_min[k]).fold(1e-3f32, f32::max)
}

/// Turned to show three sides, scaled to one cell and centred on it.
fn fitted(o: &CatalogObjectEntry, at: [f32; 3]) -> [f32; 16] {
    let scale = [FILL / size(o); 3];
    let turned = compose_affine_mat4([0.0; 3], [-25.0, 35.0, 0.0], scale, [0.0; 3]);
    let middle: Vec<f32> = (0..3).map(|k| (o.bbox_max[k] + o.bbox_min[k]) / 2.0).collect();
    let mut m = turned;
    for k in 0..3 {
        m[12 + k] = at[k] - (turned[k] * middle[0] + turned[4 + k] * middle[1] + turned[8 + k] * middle[2]);
    }
    m
}

/// Average light of what appeared around `at`, or `None` when nothing did.
fn brightness(before: &DecodedTexture, after: &DecodedTexture, view: &GameView, at: [f32; 3]) -> Option<f32> {
    let place = |p: [f32; 3]| {
        let dot = |r: &[f64; 4]| r[0] * f64::from(p[0]) + r[1] * f64::from(p[1]) + r[2] * f64::from(p[2]) + r[3];
        let w = dot(&view.w);
        [dot(&view.u) / w * f64::from(after.width), dot(&view.v) / w * f64::from(after.height)]
    };
    let half = SPACING / 2.0;
    let (a, b) = (place([at[0] - half, at[1] - half, at[2]]), place([at[0] + half, at[1] + half, at[2]]));
    let span = |k: usize, limit: u32| {
        (a[k].min(b[k]).max(0.0) as u32)..(a[k].max(b[k]).max(0.0) as u32).min(limit)
    };
    let (mut light, mut count) = (0u64, 0u64);
    for y in span(1, after.height) {
        for x in span(0, after.width) {
            let i = ((y * after.width + x) * 4) as usize;
            let differs = (0..3).any(|c| (i32::from(before.rgba[i + c]) - i32::from(after.rgba[i + c])).abs() > CHANGED);
            if differs {
                light += u64::from(*after.rgba[i..i + 3].iter().max().expect("three colours"));
                count += 1;
            }
        }
    }
    (count >= 12).then(|| light as f32 / count as f32)
}

fn changed_pixels(a: &DecodedTexture, b: &DecodedTexture) -> usize {
    let pairs = a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4));
    pairs.filter(|(a, b)| (0..3).any(|c| (i32::from(a[c]) - i32::from(b[c])).abs() > CHANGED)).count()
}

impl Session {
    /// A picture of a scene that has stopped changing.
    fn still_photo(&self) -> Result<DecodedTexture> {
        let mut last = self.photo()?;
        let mut same = 0;
        for _ in 0..60 {
            let next = self.photo()?;
            same = if changed_pixels(&last, &next) * 1000 < next.rgba.len() / 4 { same + 1 } else { 0 };
            if same == 5 {
                return Ok(next);
            }
            last = next;
        }
        anyhow::bail!("the picture never came to rest")
    }

    /// The next picture the game finishes.
    pub fn photo(&self) -> Result<DecodedTexture> {
        let path = self.game.frame_stream_path();
        let read = || -> Result<(u64, Vec<u8>, u32, u32, usize)> {
            let bytes = std::fs::read(path)?;
            let h = parse_eodf_header(&bytes)?;
            Ok((h.sequence, bytes, h.width, h.height, h.stride as usize))
        };
        let first = read()?.0;
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(10));
            let (sequence, bytes, width, height, stride) = read()?;
            if sequence < first + 4 {
                continue;
            }
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            for y in 0..height as usize {
                let row = &bytes[EODF_HEADER_SIZE + y * stride..][..width as usize * 4];
                rgba.extend(row.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]));
            }
            return Ok(DecodedTexture {
                width,
                height,
                levels: 1,
                format: 0,
                bits_per_pixel: 32,
                alpha_kind: "opaque".into(),
                average_rgb: [0; 3],
                rgba,
            });
        }
        anyhow::bail!("the game stopped sending pictures")
    }
}
