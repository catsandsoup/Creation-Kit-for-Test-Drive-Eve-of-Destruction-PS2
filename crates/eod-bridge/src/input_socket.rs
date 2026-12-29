//! 33-byte Unix datagram keyboard input channel matching `eod-recomp/runtime/core/editor_input.cpp`.
//!
//! Packet layout (`kPacketSize = 33` bytes):
//! - `packet[0]`: `1` if viewport is focused for driving, `0` otherwise
//! - `packet[1..33]`: 256-bit bitset indexed by Windows VK codes (`packet[1 + vk/8] |= 1 << (vk%8)`)

use std::path::{Path, PathBuf};
use thiserror::Error;

pub const INPUT_PACKET_SIZE: usize = 33;
/// macOS `sockaddr_un.sun_path` max length (including NUL terminator).
pub const MAX_UNIX_SOCKET_PATH_BYTES: usize = 104;

#[derive(Debug, Error)]
pub enum InputSocketError {
    #[error("Unix socket path `{0}` exceeds {MAX_UNIX_SOCKET_PATH_BYTES}-byte OS limit")]
    PathTooLong(String),
    #[error("I/O error on editor input socket: {0}")]
    Io(#[from] std::io::Error),
}

/// Encodes a 33-byte `EOD_EDITOR_INPUT_SOCKET` snapshot packet.
/// When `focused == false`, all key bits are cleared so key-up and focus loss are atomic.
pub fn encode_input_packet(focused: bool, vk_keys: &[u8]) -> [u8; INPUT_PACKET_SIZE] {
    let mut packet = [0u8; INPUT_PACKET_SIZE];
    if focused {
        packet[0] = 1;
        for &vk in vk_keys {
            let byte_idx = 1 + (vk as usize) / 8;
            let bit = 1u8 << (vk % 8);
            packet[byte_idx] |= bit;
        }
    }
    packet
}

/// Non-blocking `AF_UNIX` `SOCK_DGRAM` sender targeting `eod-recomp`'s `EOD_EDITOR_INPUT_SOCKET`.
pub struct EditorInputSender {
    socket_path: PathBuf,
    #[cfg(unix)]
    sock: Option<std::os::unix::net::UnixDatagram>,
}

impl EditorInputSender {
    pub fn new(socket_path: PathBuf) -> Result<Self, InputSocketError> {
        let path_bytes = socket_path.as_os_str().as_encoded_bytes().len();
        if path_bytes >= MAX_UNIX_SOCKET_PATH_BYTES {
            return Err(InputSocketError::PathTooLong(
                socket_path.display().to_string(),
            ));
        }
        #[cfg(unix)]
        let sock = {
            let s = std::os::unix::net::UnixDatagram::unbound()?;
            s.set_nonblocking(true)?;
            Some(s)
        };
        Ok(Self {
            socket_path,
            #[cfg(unix)]
            sock,
        })
    }

    pub fn path(&self) -> &Path {
        &self.socket_path
    }

    /// Sends one 33-byte snapshot packet. Returns `Ok(true)` if delivered, `Ok(false)` if
    /// `eod` has not bound the socket yet (`ENOENT` / `ECONNREFUSED` / `EAGAIN`).
    pub fn send_snapshot(&self, focused: bool, vk_keys: &[u8]) -> Result<bool, InputSocketError> {
        let packet = encode_input_packet(focused, vk_keys);
        #[cfg(unix)]
        {
            let Some(ref sock) = self.sock else {
                return Ok(false);
            };
            match sock.send_to(&packet, &self.socket_path) {
                Ok(_) => Ok(true),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::NotFound
                            | std::io::ErrorKind::ConnectionRefused
                            | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    Ok(false)
                }
                Err(e) => Err(InputSocketError::Io(e)),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = packet;
            Ok(false)
        }
    }
}
