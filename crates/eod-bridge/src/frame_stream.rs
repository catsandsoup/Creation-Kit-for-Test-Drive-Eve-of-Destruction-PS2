//! Shared GPU viewport frame contract (`EODF` mmap stream + zero-copy `IOSurface` descriptor).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

pub const EODF_MAGIC: [u8; 4] = *b"EODF";
pub const EODF_VERSION: u32 = 1;
pub const EODF_HEADER_SIZE: usize = 32;
pub const EODF_MAX_WIDTH: u32 = 1280;
pub const EODF_MAX_HEIGHT: u32 = 720;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FrameStreamError {
    #[error("EODF buffer too small ({0} bytes, need at least 32)")]
    TooSmall(usize),
    #[error("invalid EODF magic")]
    BadMagic,
    #[error("unsupported EODF version {0}")]
    UnsupportedVersion(u32),
    #[error("invalid EODF dimensions {width}x{height} (stride {stride})")]
    InvalidDimensions {
        width: u32,
        height: u32,
        stride: u32,
    },
}

/// Decoded 32-byte `FrameHeader` from `eod-recomp/runtime/core/editor_frame_stream.cpp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EodfHeader {
    pub version: u32,
    pub header_size: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub sequence: u64,
}

/// Active viewport surface descriptor shared with the native Metal/WinUI renderer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewportSurfaceDescriptor {
    pub backend: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iosurface_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_stream_path: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
}

/// Parses and validates a 32-byte `EODF` shared-memory frame header.
pub fn parse_eodf_header(bytes: &[u8]) -> Result<EodfHeader, FrameStreamError> {
    if bytes.len() < EODF_HEADER_SIZE {
        return Err(FrameStreamError::TooSmall(bytes.len()));
    }
    if bytes[0..4] != EODF_MAGIC {
        return Err(FrameStreamError::BadMagic);
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != EODF_VERSION {
        return Err(FrameStreamError::UnsupportedVersion(version));
    }
    let header_size = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let width = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let height = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let stride = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    let sequence = u64::from_le_bytes([
        bytes[24], bytes[25], bytes[26], bytes[27], bytes[28], bytes[29], bytes[30], bytes[31],
    ]);

    if width == 0
        || height == 0
        || width > EODF_MAX_WIDTH
        || height > EODF_MAX_HEIGHT
        || stride < width * 4
    {
        return Err(FrameStreamError::InvalidDimensions {
            width,
            height,
            stride,
        });
    }

    Ok(EodfHeader {
        version,
        header_size,
        width,
        height,
        stride,
        sequence,
    })
}
