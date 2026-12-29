//! Pure-Rust reader for retail `"0TSR"` (RST0 v6) `.TRK`, `.CAR`, and `.RES` archives.

use std::fs;
use std::path::Path;
use thiserror::Error;

const CRC_TABLE: [u32; 256] = build_crc_table();

const fn build_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = (i as u32) << 24;
        let mut b = 0;
        while b < 8 {
            if (c & 0x8000_0000) != 0 {
                c = (c << 1) ^ 0x04C1_1DB7;
            } else {
                c <<= 1;
            }
            b += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

/// Computes the MSB-first CRC32 (poly `0x04C11DB7`) stored in `"0TSR"` archive headers/entries.
pub fn archive_crc32(data: &[u8]) -> u32 {
    let (mut c, start) = if data.len() < 4 {
        (CRC_TABLE[0x80], 0)
    } else {
        let w = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
        (!w, 4)
    };
    for &byte in &data[start..] {
        let idx = ((c >> 24) & 0xFF) as usize;
        c = ((c << 8) | u32::from(byte)) ^ CRC_TABLE[idx];
    }
    !c
}

#[derive(Debug, Error)]
pub enum Rst0Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid 0TSR archive: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rst0Entry {
    pub name: String,
    pub fourcc: String,
    pub version: u32,
    pub size: u32,
    pub rel_offset: u32,
    pub abs_offset: u32,
    pub crc: u32,
}

#[derive(Debug, Clone)]
pub struct Rst0Archive {
    version: u32,
    bytes: Vec<u8>,
    entries: Vec<Rst0Entry>,
}

impl Rst0Archive {
    pub fn open(path: &Path, verify_crc: bool) -> Result<Self, Rst0Error> {
        let bytes = fs::read(path)?;
        Self::from_bytes(bytes, verify_crc)
    }

    pub fn from_bytes(bytes: Vec<u8>, verify_crc: bool) -> Result<Self, Rst0Error> {
        if bytes.len() < 0x28 {
            return Err(Rst0Error::Invalid("truncated 0TSR header".into()));
        }
        if &bytes[0..4] != b"0TSR" {
            return Err(Rst0Error::Invalid("missing 0TSR magic".into()));
        }
        let version = rd_u32(&bytes, 8);
        if version != 6 {
            return Err(Rst0Error::Invalid(format!(
                "unsupported 0TSR version {version} (expected 6)"
            )));
        }
        let dir_offset = rd_u32(&bytes, 20);
        let entry_count = rd_u32(&bytes, 24);
        let hdr_crc = rd_u32(&bytes, 0x24);
        if verify_crc && archive_crc32(&bytes[..0x24]) != hdr_crc {
            return Err(Rst0Error::Invalid("0TSR header CRC mismatch".into()));
        }
        let dir_end = (dir_offset as u64) + (entry_count as u64) * 0x44;
        if dir_offset < 0x28 || dir_end > bytes.len() as u64 {
            return Err(Rst0Error::Invalid("truncated 0TSR directory".into()));
        }

        let mut entries = Vec::with_capacity(entry_count as usize);
        for i in 0..entry_count as usize {
            let base = (dir_offset as usize) + i * 0x44;
            let name_slice = &bytes[base..base + 32];
            let name_len = name_slice.iter().position(|&b| b == 0).unwrap_or(32);
            let name = String::from_utf8_lossy(&name_slice[..name_len]).into_owned();
            // FourCC is stored reversed on disc.
            let fcc_bytes = [
                bytes[base + 0x23],
                bytes[base + 0x22],
                bytes[base + 0x21],
                bytes[base + 0x20],
            ];
            let fourcc = String::from_utf8_lossy(&fcc_bytes).into_owned();
            let ver = rd_u32(&bytes, base + 0x24);
            let size = rd_u32(&bytes, base + 0x28);
            let rel_offset = rd_u32(&bytes, base + 0x2C);
            let crc = rd_u32(&bytes, base + 0x30);
            let abs_end = (dir_offset as u64) + (rel_offset as u64) + (size as u64);
            if abs_end > bytes.len() as u64 {
                return Err(Rst0Error::Invalid(format!("truncated member `{name}`")));
            }
            let abs_offset = dir_offset + rel_offset;
            if verify_crc {
                let actual = archive_crc32(&bytes[abs_offset as usize..(abs_offset + size) as usize]);
                if actual != crc {
                    return Err(Rst0Error::Invalid(format!("CRC mismatch on `{name}`")));
                }
            }
            entries.push(Rst0Entry {
                name,
                fourcc,
                version: ver,
                size,
                rel_offset,
                abs_offset,
                crc,
            });
        }

        Ok(Self {
            version,
            bytes,
            entries,
        })
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn entries(&self) -> &[Rst0Entry] {
        &self.entries
    }

    pub fn member_bytes(&self, entry: &Rst0Entry) -> Option<&[u8]> {
        let start = entry.abs_offset as usize;
        let end = start.checked_add(entry.size as usize)?;
        self.bytes.get(start..end)
    }

    pub fn find(&self, name: &str) -> Option<&Rst0Entry> {
        self.entries
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
    }
}

fn rd_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}
