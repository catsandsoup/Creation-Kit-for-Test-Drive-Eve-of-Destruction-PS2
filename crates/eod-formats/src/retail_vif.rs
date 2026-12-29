//! Pure-Rust VIF / `4SPS` mesh part stream decoder for retail EOD models.

use crate::retail_mesh::{fnv1a64, rd_u32, read_cstr, DecodedPart, MeshVertex, FNV_OFFSET};

pub(crate) fn decode_mesh_part(data: &[u8], off: usize) -> Option<DecodedPart> {
    if off + 0x38 > data.len() || &data[off..off + 4] != b"4SPS" {
        return None;
    }
    let part_size = rd_u32(data, off + 4) as usize;
    if part_size < 0x38 || off + part_size > data.len() {
        return None;
    }
    let mut part = DecodedPart {
        texture: read_cstr(data, off + 8, 16),
        group: rd_u32(data, off + 24),
        ..Default::default()
    };
    decode_part_stream(data, off + 0x38, off + part_size, &mut part);
    let mut h = fnv1a64(part.texture.as_bytes(), FNV_OFFSET);
    for v in &part.vertices {
        for c in v.pos {
            h = fnv1a64(&c.to_bits().to_le_bytes(), h);
        }
    }
    for i in &part.indices {
        h = fnv1a64(&i.to_le_bytes(), h);
    }
    part.geometry_hash = h;
    Some(part)
}

fn decode_part_stream(buf: &[u8], start: usize, end: usize, part: &mut DecodedPart) {
    const SLOTS: usize = 1024;
    let mut slot_data = vec![[0u32; 4]; SLOTS];
    let mut raw_data = vec![[0u32; 4]; SLOTS];
    let mut slot_valid = vec![false; SLOTS];
    let mut raw_valid = vec![0u8; SLOTS];

    let (mut cl, mut wl, mut mode, mut mask) = (1u32, 1u32, 0u32, 0u32);
    let (mut row_reg, mut col_reg) = ([0u32; 4], [0u32; 4]);
    let mut last_program: i32 = -1;

    let mut cursor = start;
    while cursor + 4 <= end {
        let code = rd_u32(buf, cursor);
        cursor += 4;
        let cmd = (code >> 24) & 0x7F;
        let num = (code >> 16) & 0xFF;
        let imm = code & 0xFFFF;

        match cmd {
            0x00 | 0x02 | 0x03 | 0x04 | 0x06 | 0x07 | 0x10 | 0x11 | 0x13 => {}
            0x01 => {
                cl = (imm & 0xFF).max(1);
                wl = ((imm >> 8) & 0xFF).max(1);
            }
            0x05 => mode = imm & 3,
            0x20 if cursor + 4 <= end => {
                mask = rd_u32(buf, cursor);
                cursor += 4;
            }
            0x30 if cursor + 16 <= end => {
                for (k, r) in row_reg.iter_mut().enumerate() {
                    *r = rd_u32(buf, cursor + k * 4);
                }
                cursor += 16;
            }
            0x31 if cursor + 16 <= end => {
                for (k, c) in col_reg.iter_mut().enumerate() {
                    *c = rd_u32(buf, cursor + k * 4);
                }
                cursor += 16;
            }
            0x14 | 0x15 | 0x17 => {
                if cmd != 0x17 {
                    last_program = imm as i32;
                }
                if slot_valid[0] && last_program != 4 {
                    flush_strip_batch(&slot_data, &raw_data, &slot_valid, &raw_valid, part);
                }
                slot_valid[..198].fill(false);
                raw_valid[..198].fill(0);
            }
            0x4A => cursor += (if num != 0 { num } else { 256 } as usize) * 8,
            0x50 | 0x51 => cursor += (if imm != 0 { imm } else { 65536 } as usize) * 16,
            0x60..=0x7F => {
                let vn = (cmd >> 2) & 3;
                let vl = cmd & 3;
                let masked = ((cmd >> 4) & 1) != 0;
                let comps = (vn + 1) as usize;
                let n = if num != 0 { num } else { 256 };
                let bpe = if vl == 3 {
                    2
                } else {
                    [4, 2, 1][vl as usize] * comps
                };
                let byte_len = (n as usize * bpe + 3) & !3;
                if cursor + byte_len > end {
                    break;
                }
                let base_addr = imm & 0x3FF;
                let usn = ((imm >> 14) & 1) != 0;
                let mut dp = cursor;
                for i in 0..n {
                    let mut e = [0u32; 4];
                    let e_len = unpack_element(buf, &mut dp, vl, comps, usn, &mut e);
                    let dst = if wl <= cl {
                        base_addr + (i / wl) * cl + (i % wl)
                    } else {
                        base_addr + i
                    } as usize;
                    let cyc = (if wl <= cl { i % wl } else { i }).min(3);
                    if dst < SLOTS {
                        for c in 0..4 {
                            let mut m = if masked {
                                (mask >> (cyc * 8 + c as u32 * 2)) & 3
                            } else {
                                0
                            };
                            if c >= e_len {
                                if masked {
                                    m = 1;
                                } else {
                                    continue;
                                }
                            }
                            match m {
                                0 => {
                                    let mut v = e[c];
                                    raw_data[dst][c] = v;
                                    raw_valid[dst] |= 1u8 << c;
                                    if mode == 1 {
                                        v = v.wrapping_add(row_reg[c]);
                                    } else if mode == 2 {
                                        v = v.wrapping_add(row_reg[c]);
                                        row_reg[c] = v;
                                    }
                                    slot_data[dst][c] = v;
                                }
                                1 => slot_data[dst][c] = row_reg[c],
                                2 => slot_data[dst][c] = col_reg[cyc as usize],
                                _ => {}
                            }
                        }
                        slot_valid[dst] = true;
                    }
                }
                cursor += byte_len;
            }
            _ => break,
        }
    }
}

fn unpack_element(
    buf: &[u8],
    dp: &mut usize,
    vl: u32,
    comps: usize,
    usn: bool,
    e: &mut [u32; 4],
) -> usize {
    if vl == 3 {
        let pk = u16::from_le_bytes([buf[*dp], buf[*dp + 1]]);
        *dp += 2;
        *e = [
            u32::from(pk & 0x1F) << 3,
            u32::from((pk >> 5) & 0x1F) << 3,
            u32::from((pk >> 10) & 0x1F) << 3,
            u32::from((pk >> 15) & 1) << 7,
        ];
        return 4;
    }
    for ec in e.iter_mut().take(comps) {
        *ec = match vl {
            0 => {
                let v = rd_u32(buf, *dp);
                *dp += 4;
                v
            }
            1 => {
                let h = u16::from_le_bytes([buf[*dp], buf[*dp + 1]]);
                *dp += 2;
                if usn {
                    u32::from(h)
                } else {
                    (h as i16 as i32) as u32
                }
            }
            _ => {
                let b = buf[*dp];
                *dp += 1;
                if usn {
                    u32::from(b)
                } else {
                    (b as i8 as i32) as u32
                }
            }
        };
    }
    comps
}

fn flush_strip_batch(
    slot_data: &[[u32; 4]],
    raw_data: &[[u32; 4]],
    slot_valid: &[bool],
    raw_valid: &[u8],
    part: &mut DecodedPart,
) {
    let nverts = (slot_data[0][0] & 0x7FFF) as usize;
    if !(3..=256).contains(&nverts) {
        return;
    }
    let (soff, toff) = if slot_valid[198] {
        let su = f32::from_bits(slot_data[198][0]);
        let sv = f32::from_bits(slot_data[198][1]);
        (
            if su.is_finite() { su } else { 0.0 },
            if sv.is_finite() { sv } else { 0.0 },
        )
    } else {
        (0.0, 0.0)
    };
    let mut off = [0.0f32; 3];
    if slot_valid[199] {
        for (k, o) in off.iter_mut().enumerate() {
            let f = f32::from_bits(slot_data[199][k]);
            if f.is_finite() {
                *o = f;
            }
        }
    }
    let mut strip: Vec<(MeshVertex, bool)> = Vec::with_capacity(nverts);
    for i in 0..nverts {
        let (q_nrm, q_pos, q_uv) = (1 + 3 * i, 2 + 3 * i, 3 + 3 * i);
        if q_pos >= slot_data.len() || !slot_valid[q_pos] {
            break;
        }
        let pos = [0, 1, 2].map(|k| {
            let f = f32::from_bits(slot_data[q_pos][k]);
            (if f.is_finite() { f } else { 0.0 }) + off[k]
        });
        let adc = q_nrm < raw_valid.len()
            && (raw_valid[q_nrm] & 8) != 0
            && (raw_data[q_nrm][3] & 0x80) != 0;
        let normal = if q_nrm < raw_valid.len()
            && (raw_valid[q_nrm] & 1) != 0
            && (slot_data[q_nrm][0] & 0xFFFF_FF00) == 0x4780_0000
        {
            [0, 1, 2].map(|k| ((raw_data[q_nrm][k] & 0xFF) as f32 - 128.0) / 127.0)
        } else {
            [0.0, 1.0, 0.0]
        };
        let uv = if q_uv < slot_valid.len() && slot_valid[q_uv] {
            let u = f32::from_bits(slot_data[q_uv][0]);
            let w = f32::from_bits(slot_data[q_uv][1]);
            [
                (if u.is_finite() { u } else { 0.0 }) + soff,
                (if w.is_finite() { w } else { 0.0 }) + toff,
            ]
        } else {
            [0.0, 0.0]
        };
        strip.push((MeshVertex { pos, normal, uv }, adc));
    }
    if strip.len() < 3 {
        return;
    }
    let base_v = part.vertices.len() as u32;
    part.vertices.extend(strip.iter().map(|(v, _)| *v));

    let mut run_start = 0usize;
    for i in 0..strip.len() {
        if strip[i].1 && (i == 0 || !strip[i - 1].1) {
            run_start = i;
        }
        if i >= 2 && !strip[i].1 {
            let (mut a, mut b, c) = (i - 2, i - 1, i);
            if ((i - run_start) & 1) != 0 {
                std::mem::swap(&mut a, &mut b);
            }
            let (pa, pb, pc) = (strip[a].0.pos, strip[b].0.pos, strip[c].0.pos);
            if pa == pb || pb == pc || pa == pc {
                continue;
            }
            let e1 = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
            let e2 = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
            let gx = e1[1] * e2[2] - e1[2] * e2[1];
            let gy = e1[2] * e2[0] - e1[0] * e2[2];
            let gz = e1[0] * e2[1] - e1[1] * e2[0];
            if gx * gx + gy * gy + gz * gz < 1e-12 {
                continue;
            }
            part.indices
                .extend_from_slice(&[base_v + a as u32, base_v + b as u32, base_v + c as u32]);
        }
    }
}
