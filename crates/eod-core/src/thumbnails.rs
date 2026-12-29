//! Pictures for the Asset Library, kept in the kit's cache folder.
//! They need no open project, so a slow one never holds up editing.
//!
//! ledger: EOD-RETAIL-01

use crate::query::{StudioQuery, StudioQueryResponse};
use eod_formats::{
    decode_texture, default_kit_cache_dir, detect_retail_install, draw_archive_models, picture_file,
    write_png_thumbnail, Rst0Archive,
};
use std::fs;
use std::path::{Path, PathBuf};

/// Answers `query` if it asks for a picture.
pub fn picture_query(query: &StudioQuery) -> Option<Result<StudioQueryResponse, String>> {
    let (disc_dir, cache_dir, archive_rel, name, object) = match query {
        StudioQuery::TextureThumbnail { disc_dir, cache_dir, archive_rel, member } => {
            (disc_dir, cache_dir, archive_rel, member, false)
        }
        StudioQuery::ObjectThumbnail { disc_dir, cache_dir, archive_rel, key } => {
            (disc_dir, cache_dir, archive_rel, key, true)
        }
        _ => return None,
    };
    let picture = detect_retail_install(disc_dir.as_deref())
        .disc_dir
        .ok_or_else(|| "retail disc directory not found".to_string())
        .and_then(|disc| {
            let pictures = cache_dir.clone().unwrap_or_else(default_kit_cache_dir).join("thumbs");
            if object {
                object_picture(&disc, &pictures, archive_rel, name)
            } else {
                texture_picture(&disc, &pictures, archive_rel, name)
            }
        });
    Some(picture.map(|png_path| StudioQueryResponse::Thumbnail { png_path }))
}

fn file_safe(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

/// The first object asked for from an archive draws the whole archive, since reading it is the slow part.
fn object_picture(disc: &Path, pictures: &Path, archive_rel: &str, key: &str) -> Result<PathBuf, String> {
    let member = key.splitn(4, '/').nth(3).ok_or_else(|| format!("`{key}` is not a retail object"))?;
    // Pictures from before models were turned upright.
    let _ = fs::remove_dir_all(pictures.join("objects"));
    let dir = pictures.join("objects_2").join(file_safe(archive_rel));
    let done = dir.join("done");
    if !done.is_file() {
        let archive = Rst0Archive::open(&disc.join(archive_rel), false).map_err(|e| e.to_string())?;
        let drawn = draw_archive_models(&archive, &dir).map_err(|e| e.to_string())?;
        fs::write(&done, drawn.to_string()).map_err(|e| e.to_string())?;
    }
    let png = dir.join(picture_file(member));
    if png.is_file() { Ok(png) } else { Err(format!("`{key}` has nothing to draw")) }
}

fn texture_picture(disc: &Path, pictures: &Path, archive_rel: &str, member: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(pictures).map_err(|e| e.to_string())?;
    let out_path = pictures.join(format!("{}.png", file_safe(&format!("{archive_rel}__{member}"))));
    if out_path.is_file() {
        return Ok(out_path);
    }
    let arc = Rst0Archive::open(&disc.join(archive_rel), false).map_err(|e| e.to_string())?;
    let entry = arc
        .find(member)
        .ok_or_else(|| format!("member `{member}` not found in `{archive_rel}`"))?;
    let bytes = arc
        .member_bytes(entry)
        .ok_or_else(|| format!("member `{member}` out of bounds"))?;
    let decoded = decode_texture(bytes, true).map_err(|e| e.to_string())?;
    write_png_thumbnail(&decoded, 128, &out_path).map_err(|e| e.to_string())?;
    Ok(out_path)
}
