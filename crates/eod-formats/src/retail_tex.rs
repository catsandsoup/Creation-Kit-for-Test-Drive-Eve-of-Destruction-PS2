//! Pure-Rust `.tex` decoder (4/8-bit swizzled/linear indexed, RGB555, RGBA32) and PNG writer.

use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

const BLOCK_TABLE_32: [[u32; 8]; 4] = [
    [0, 1, 4, 5, 16, 17, 20, 21],
    [2, 3, 6, 7, 18, 19, 22, 23],
    [8, 9, 12, 13, 24, 25, 28, 29],
    [10, 11, 14, 15, 26, 27, 30, 31],
];

const COLUMN_TABLE_32: [[u32; 8]; 8] = [
    [0, 1, 4, 5, 8, 9, 12, 13],
    [2, 3, 6, 7, 10, 11, 14, 15],
    [16, 17, 20, 21, 24, 25, 28, 29],
    [18, 19, 22, 23, 26, 27, 30, 31],
    [32, 33, 36, 37, 40, 41, 44, 45],
    [34, 35, 38, 39, 42, 43, 46, 47],
    [48, 49, 52, 53, 56, 57, 60, 61],
    [50, 51, 54, 55, 58, 59, 62, 63],
];

const BLOCK_TABLE_8: [[u32; 8]; 4] = BLOCK_TABLE_32;

const COLUMN_TABLE_8: [[u32; 16]; 16] = [
    [0, 4, 16, 20, 32, 36, 48, 52, 2, 6, 18, 22, 34, 38, 50, 54],
    [8, 12, 24, 28, 40, 44, 56, 60, 10, 14, 26, 30, 42, 46, 58, 62],
    [33, 37, 49, 53, 1, 5, 17, 21, 35, 39, 51, 55, 3, 7, 19, 23],
    [41, 45, 57, 61, 9, 13, 25, 29, 43, 47, 59, 63, 11, 15, 27, 31],
    [96, 100, 112, 116, 64, 68, 80, 84, 98, 102, 114, 118, 66, 70, 82, 86],
    [104, 108, 120, 124, 72, 76, 88, 92, 106, 110, 122, 126, 74, 78, 90, 94],
    [65, 69, 81, 85, 97, 101, 113, 117, 67, 71, 83, 87, 99, 103, 115, 119],
    [73, 77, 89, 93, 105, 109, 121, 125, 75, 79, 91, 95, 107, 111, 123, 127],
    [128, 132, 144, 148, 160, 164, 176, 180, 130, 134, 146, 150, 162, 166, 178, 182],
    [136, 140, 152, 156, 168, 172, 184, 188, 138, 142, 154, 158, 170, 174, 186, 190],
    [161, 165, 177, 181, 129, 133, 145, 149, 163, 167, 179, 183, 131, 135, 147, 151],
    [169, 173, 185, 189, 137, 141, 153, 157, 171, 175, 187, 191, 139, 143, 155, 159],
    [224, 228, 240, 244, 192, 196, 208, 212, 226, 230, 242, 246, 194, 198, 210, 214],
    [232, 236, 248, 252, 200, 204, 216, 220, 234, 238, 250, 254, 202, 206, 218, 222],
    [193, 197, 209, 213, 225, 229, 241, 245, 195, 199, 211, 215, 227, 231, 243, 247],
    [201, 205, 217, 221, 233, 237, 249, 253, 203, 207, 219, 223, 235, 239, 251, 255],
];

const BLOCK_TABLE_4: [[u32; 4]; 8] = [
    [0, 2, 8, 10],
    [1, 3, 9, 11],
    [4, 6, 12, 14],
    [5, 7, 13, 15],
    [16, 18, 24, 26],
    [17, 19, 25, 27],
    [20, 22, 28, 30],
    [21, 23, 29, 31],
];

const COLUMN_TABLE_4: [[u32; 32]; 16] = [
    [0, 8, 32, 40, 64, 72, 96, 104, 2, 10, 34, 42, 66, 74, 98, 106, 4, 12, 36, 44, 68, 76, 100, 108, 6, 14, 38, 46, 70, 78, 102, 110],
    [16, 24, 48, 56, 80, 88, 112, 120, 18, 26, 50, 58, 82, 90, 114, 122, 20, 28, 52, 60, 84, 92, 116, 124, 22, 30, 54, 62, 86, 94, 118, 126],
    [65, 73, 97, 105, 1, 9, 33, 41, 67, 75, 99, 107, 3, 11, 35, 43, 69, 77, 101, 109, 5, 13, 37, 45, 71, 79, 103, 111, 7, 15, 39, 47],
    [81, 89, 113, 121, 17, 25, 49, 57, 83, 91, 115, 123, 19, 27, 51, 59, 85, 93, 117, 125, 21, 29, 53, 61, 87, 95, 119, 127, 23, 31, 55, 63],
    [192, 200, 224, 232, 128, 136, 160, 168, 194, 202, 226, 234, 130, 138, 162, 170, 196, 204, 228, 236, 132, 140, 164, 172, 198, 206, 230, 238, 134, 142, 166, 174],
    [208, 216, 240, 248, 144, 152, 176, 184, 210, 218, 242, 250, 146, 154, 178, 186, 212, 220, 244, 252, 148, 156, 180, 188, 214, 222, 246, 254, 150, 158, 182, 190],
    [129, 137, 161, 169, 193, 201, 225, 233, 131, 139, 163, 171, 195, 203, 227, 235, 133, 141, 165, 173, 197, 205, 229, 237, 135, 143, 167, 175, 199, 207, 231, 239],
    [145, 153, 177, 185, 209, 217, 241, 249, 147, 155, 179, 187, 211, 219, 243, 251, 149, 157, 181, 189, 213, 221, 245, 253, 151, 159, 183, 191, 215, 223, 247, 255],
    [256, 264, 288, 296, 320, 328, 352, 360, 258, 266, 290, 298, 322, 330, 354, 362, 260, 268, 292, 300, 324, 332, 356, 364, 262, 270, 294, 302, 326, 334, 358, 366],
    [272, 280, 304, 312, 336, 344, 368, 376, 274, 282, 306, 314, 338, 346, 370, 378, 276, 284, 308, 316, 340, 348, 372, 380, 278, 286, 310, 318, 342, 350, 374, 382],
    [321, 329, 353, 361, 257, 265, 289, 297, 323, 331, 355, 363, 259, 267, 291, 299, 325, 333, 357, 365, 261, 269, 293, 301, 327, 335, 359, 367, 263, 271, 295, 303],
    [337, 345, 369, 377, 273, 281, 305, 313, 339, 347, 371, 379, 275, 283, 307, 315, 341, 349, 373, 381, 277, 285, 309, 317, 343, 351, 375, 383, 279, 287, 311, 319],
    [448, 456, 480, 488, 384, 392, 416, 424, 450, 458, 482, 490, 386, 394, 418, 426, 452, 460, 484, 492, 388, 396, 420, 428, 454, 462, 486, 494, 390, 398, 422, 430],
    [464, 472, 496, 504, 400, 408, 432, 440, 466, 474, 498, 506, 402, 410, 434, 442, 468, 476, 500, 508, 404, 412, 436, 444, 470, 478, 502, 510, 406, 414, 438, 446],
    [385, 393, 417, 425, 449, 457, 481, 489, 387, 395, 419, 427, 451, 459, 483, 491, 389, 397, 421, 429, 453, 461, 485, 493, 391, 399, 423, 431, 455, 463, 487, 495],
    [401, 409, 433, 441, 465, 473, 497, 505, 403, 411, 435, 443, 467, 475, 499, 507, 405, 413, 437, 445, 469, 477, 501, 509, 407, 415, 439, 447, 471, 479, 503, 511],
];

#[derive(Debug, Error)]
pub enum TexError {
    #[error("invalid TEX blob: {0}")]
    Invalid(String),
    #[error("PNG export error: {0}")]
    Png(String),
}

#[derive(Debug, Clone)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub format: u32,
    pub bits_per_pixel: u32,
    pub alpha_kind: String,
    pub average_rgb: [u8; 3],
    pub rgba: Vec<u8>,
}

pub fn decode_texture(data: &[u8], expand_half_alpha: bool) -> Result<DecodedTexture, TexError> {
    if data.len() < 32 {
        return Err(TexError::Invalid("truncated TEX header".into()));
    }
    let width = rd_u32(data, 0);
    let height = rd_u32(data, 4);
    let levels = rd_u32(data, 8);
    let fmt = rd_u32(data, 12);
    let pal = rd_u32(data, 24) as usize;
    let mip = rd_u32(data, 28) as usize;

    let is_pow2 = |n: u32| (1..=8192).contains(&n) && (n & (n - 1)) == 0;
    if !is_pow2(width) || !is_pow2(height) {
        return Err(TexError::Invalid("dimensions must be powers of two (1..8192)".into()));
    }
    if !(1..=24).contains(&levels) || 28 + (levels as usize) * 4 > 128 {
        return Err(TexError::Invalid("invalid mip count".into()));
    }
    let kind = fmt & 0xFF;
    if kind > 3 {
        return Err(TexError::Invalid(format!("unsupported pixel format {kind}")));
    }
    let bits = [4u32, 8, 16, 32][kind as usize];
    let npx = (width as usize) * (height as usize);
    let data_bytes = (npx * (bits as usize) + 7) / 8;

    let mut rgba = vec![0u8; npx * 4];
    if kind >= 2 {
        if pal != 0 || mip < 128 || mip + data_bytes > data.len() {
            return Err(TexError::Invalid("invalid direct-color TEX extent".into()));
        }
        let body = &data[mip..mip + data_bytes];
        if bits == 32 {
            rgba.copy_from_slice(&body[..npx * 4]);
        } else {
            for i in 0..npx {
                let v = u16::from_le_bytes([body[i * 2], body[i * 2 + 1]]);
                rgba[i * 4] = ((v & 31) << 3) as u8;
                rgba[i * 4 + 1] = (((v >> 5) & 31) << 3) as u8;
                rgba[i * 4 + 2] = (((v >> 10) & 31) << 3) as u8;
                rgba[i * 4 + 3] = 255;
            }
        }
    } else {
        if width > 1024 || height > 1024 {
            return Err(TexError::Invalid("indexed TEX limited to 1024px".into()));
        }
        if pal < 32 || pal + 1024 > data.len() || mip < pal + 1024 || mip + data_bytes > data.len() {
            return Err(TexError::Invalid("invalid indexed TEX palette/mip extent".into()));
        }
        decode_indexed_lanes(
            width,
            height,
            bits,
            &data[mip..mip + data_bytes],
            &data[pal..pal + 1024],
            &mut rgba,
        )?;
        if expand_half_alpha {
            let max_a = rgba.iter().skip(3).step_by(4).copied().max().unwrap_or(0);
            if max_a <= 128 {
                for a in rgba.iter_mut().skip(3).step_by(4) {
                    *a = (*a).saturating_mul(2);
                }
            }
        }
    }

    let (alpha_kind, average_rgb) = classify_and_avg(&rgba);
    Ok(DecodedTexture {
        width,
        height,
        levels,
        format: fmt,
        bits_per_pixel: bits,
        alpha_kind,
        average_rgb,
        rgba,
    })
}

/// Writes an RGBA8 thumbnail PNG (box-downsampled to fit `max_dim`) to disk.
pub fn write_png_thumbnail(
    tex: &DecodedTexture,
    max_dim: u32,
    out_path: &Path,
) -> Result<(), TexError> {
    std::fs::write(out_path, png_bytes(tex, max_dim)?).map_err(|e| TexError::Png(e.to_string()))
}

/// The picture as a PNG no wider or higher than `max_dim`.
pub fn png_bytes(tex: &DecodedTexture, max_dim: u32) -> Result<Vec<u8>, TexError> {
    let (dst_w, dst_h, pixels) = if tex.width <= max_dim && tex.height <= max_dim {
        (tex.width, tex.height, tex.rgba.clone())
    } else {
        let scale = (max_dim as f32 / tex.width.max(tex.height) as f32).min(1.0);
        let dw = ((tex.width as f32 * scale).round() as u32).max(1);
        let dh = ((tex.height as f32 * scale).round() as u32).max(1);
        (dw, dh, downsample_rgba_box(&tex.rgba, tex.width, tex.height, dw, dh))
    };

    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, dst_w, dst_h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| TexError::Png(e.to_string()))?;
    writer
        .write_image_data(&pixels)
        .map_err(|e| TexError::Png(e.to_string()))?;
    drop(writer);
    Ok(out)
}

pub fn downsample_rgba_box(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<u8> {
    let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    for y in 0..dst_h {
        let y0 = (y * src_h) / dst_h;
        let y1 = (((y + 1) * src_h) / dst_h).max(y0 + 1);
        for x in 0..dst_w {
            let x0 = (x * src_w) / dst_w;
            let x1 = (((x + 1) * src_w) / dst_w).max(x0 + 1);
            let (mut sr, mut sg, mut sb, mut sa, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = ((sy as usize) * (src_w as usize) + (sx as usize)) * 4;
                    sr += u32::from(rgba[p]);
                    sg += u32::from(rgba[p + 1]);
                    sb += u32::from(rgba[p + 2]);
                    sa += u32::from(rgba[p + 3]);
                    n += 1;
                }
            }
            let dp = ((y as usize) * (dst_w as usize) + (x as usize)) * 4;
            if n > 0 {
                out[dp] = (sr / n) as u8;
                out[dp + 1] = (sg / n) as u8;
                out[dp + 2] = (sb / n) as u8;
                out[dp + 3] = (sa / n) as u8;
            }
        }
    }
    out
}

fn decode_indexed_lanes(
    width: u32,
    height: u32,
    bits: u32,
    src: &[u8],
    pal_argb: &[u8],
    rgba_out: &mut [u8],
) -> Result<(), TexError> {
    let npx = (width as usize) * (height as usize);
    let mut indices = vec![0u8; npx];

    if height < 32 {
        if bits == 8 {
            if src.len() < npx {
                return Err(TexError::Invalid("truncated linear 8-bit TEX".into()));
            }
            indices.copy_from_slice(&src[..npx]);
        } else {
            if src.len() < npx / 2 {
                return Err(TexError::Invalid("truncated linear 4-bit TEX".into()));
            }
            for i in 0..npx / 2 {
                indices[i * 2] = src[i] & 0x0F;
                indices[i * 2 + 1] = src[i] >> 4;
            }
        }
    } else {
        let (upload_w, upload_h, upload_pitch) = if bits == 8 {
            (width / 2, height / 2, width.div_ceil(64) / 2)
        } else if width >= 128 && height >= 128 {
            (width / 2, height / 4, (width.div_ceil(64) + 1) / 2)
        } else {
            (height / 2, width / 4, (height.div_ceil(64) + 1) / 2)
        };
        let mut source_words = HashMap::with_capacity((upload_w as usize) * (upload_h as usize));
        for y in 0..upload_h {
            for x in 0..upload_w {
                source_words.insert(word32(x, y, upload_pitch), (y * upload_w + x) * 4);
            }
        }
        let pitch = width.div_ceil(64) / 2;
        for y in 0..height {
            for x in 0..width {
                let (byte_off, nibble) = if bits == 8 {
                    let page = (y >> 6) * pitch + (x >> 7);
                    let block = BLOCK_TABLE_8[((y >> 4) & 3) as usize][((x >> 4) & 7) as usize];
                    let off = (page * 32 + block) * 256
                        + COLUMN_TABLE_8[(y & 15) as usize][(x & 15) as usize];
                    (off, 0u32)
                } else {
                    let page = (y >> 7) * pitch + (x >> 7);
                    let block = BLOCK_TABLE_4[((y >> 4) & 7) as usize][((x >> 5) & 3) as usize];
                    let addr = (page * 32 + block) * 512
                        + COLUMN_TABLE_4[(y & 15) as usize][(x & 31) as usize];
                    (addr >> 1, addr & 1)
                };
                let &base_word = source_words
                    .get(&(byte_off >> 2))
                    .ok_or_else(|| TexError::Invalid("swizzle address out of upload range".into()))?;
                let sb = (base_word + (byte_off & 3)) as usize;
                if sb >= src.len() {
                    return Err(TexError::Invalid("indexed TEX pixel OOB".into()));
                }
                indices[(y as usize) * (width as usize) + (x as usize)] = if bits == 8 {
                    src[sb]
                } else if nibble != 0 {
                    src[sb] >> 4
                } else {
                    src[sb] & 0x0F
                };
            }
        }
    }

    for (i, &idx) in indices.iter().enumerate() {
        let p = (idx as usize) * 4;
        rgba_out[i * 4] = pal_argb[p + 1];
        rgba_out[i * 4 + 1] = pal_argb[p + 2];
        rgba_out[i * 4 + 2] = pal_argb[p + 3];
        rgba_out[i * 4 + 3] = pal_argb[p];
    }
    Ok(())
}

fn word32(x: u32, y: u32, pitch: u32) -> u32 {
    let page = (y >> 5) * pitch + (x >> 6);
    let block = BLOCK_TABLE_32[((y >> 3) & 3) as usize][((x >> 3) & 7) as usize];
    (page * 32 + block) * 64 + COLUMN_TABLE_32[(y & 7) as usize][(x & 7) as usize]
}

fn classify_and_avg(rgba: &[u8]) -> (String, [u8; 3]) {
    let (mut sr, mut sg, mut sb, mut cnt) = (0u64, 0u64, 0u64, 0u64);
    let (mut any_trans, mut any_partial) = (false, false);
    for px in rgba.chunks_exact(4) {
        let a = px[3];
        if a < 250 {
            any_trans = true;
            if a > 12 {
                any_partial = true;
            }
        }
        if a >= 16 {
            sr += u64::from(px[0]);
            sg += u64::from(px[1]);
            sb += u64::from(px[2]);
            cnt += 1;
        }
    }
    let kind = if !any_trans {
        "opaque"
    } else if any_partial {
        "blend"
    } else {
        "cutout"
    };
    let avg = if cnt > 0 {
        [(sr / cnt) as u8, (sg / cnt) as u8, (sb / cnt) as u8]
    } else {
        [176, 181, 184]
    };
    (kind.to_string(), avg)
}

fn rd_u32(bytes: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
}
