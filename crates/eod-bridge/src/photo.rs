//! Takes a picture out of the running game's picture stream.

use crate::frame_stream::{parse_eodf_header, EODF_HEADER_SIZE};
use eod_formats::DecodedTexture;
use std::path::Path;
use std::time::Duration;

/// Pictures to let pass first, so that edits and camera moves sent before now are in it.
const PICTURES_IN_WORK: u64 = 4;

/// The next picture the game finishes.
pub fn next_photo(stream: &Path) -> Result<DecodedTexture, String> {
    let read = || -> Result<_, String> {
        let bytes = std::fs::read(stream).map_err(|_| "the game shows no picture yet".to_string())?;
        let header = parse_eodf_header(&bytes).map_err(|e| e.to_string())?;
        Ok((header, bytes))
    };
    let first = read()?.0.sequence;
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(10));
        let (h, bytes) = read()?;
        if h.sequence < first + PICTURES_IN_WORK {
            continue;
        }
        let mut rgba = Vec::with_capacity((h.width * h.height * 4) as usize);
        for y in 0..h.height as usize {
            let start = EODF_HEADER_SIZE + y * h.stride as usize;
            let row = bytes.get(start..start + h.width as usize * 4).ok_or("the picture is cut off")?;
            rgba.extend(row.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]));
        }
        return Ok(DecodedTexture {
            width: h.width,
            height: h.height,
            levels: 1,
            format: 0,
            bits_per_pixel: 32,
            alpha_kind: "opaque".into(),
            average_rgb: [0; 3],
            rgba,
        });
    }
    Err("the game stopped sending pictures".into())
}
