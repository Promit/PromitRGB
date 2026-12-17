//! Packet headers and stream framing.
//!
//! Every packet is a 16-byte header (`"ORGB"`, device ID, packet ID, payload size, all
//! `u32` little-endian after the magic) followed by `size` bytes of payload.
//! [`FrameDecoder`] turns a byte stream into whole frames without doing any I/O.

use crate::Error;
use crate::ids::PacketId;

pub const MAGIC: [u8; 4] = *b"ORGB";
pub const HEADER_LEN: usize = 16;

/// Largest payload [`FrameDecoder`] accepts by default. Real packets are far smaller
/// (a full keyboard description is a few kilobytes); the cap stops a corrupt size field
/// from making us allocate gigabytes.
pub const DEFAULT_MAX_PAYLOAD: usize = 16 * 1024 * 1024;

/// A packet header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub dev_id: u32,
    pub id: PacketId,
    pub size: u32,
}

impl Header {
    pub fn encode(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        out[0..4].copy_from_slice(&MAGIC);
        out[4..8].copy_from_slice(&self.dev_id.to_le_bytes());
        out[8..12].copy_from_slice(&self.id.as_u32().to_le_bytes());
        out[12..16].copy_from_slice(&self.size.to_le_bytes());
        out
    }

    pub fn decode(b: &[u8; HEADER_LEN]) -> Result<Self, Error> {
        if b[0..4] != MAGIC {
            return Err(Error::BadMagic([b[0], b[1], b[2], b[3]]));
        }
        let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        Ok(Self {
            dev_id: u(4),
            id: PacketId::from_u32(u(8)),
            size: u(12),
        })
    }
}

/// A header with its payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub header: Header,
    pub payload: Vec<u8>,
}

impl Frame {
    pub fn new(dev_id: u32, id: PacketId, payload: Vec<u8>) -> Self {
        let size = u32::try_from(payload.len()).expect("payload larger than 4 GiB");
        Self {
            header: Header { dev_id, id, size },
            payload,
        }
    }

    /// Header and payload as they go on the wire.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER_LEN + self.payload.len());
        out.extend_from_slice(&self.header.encode());
        out.extend_from_slice(&self.payload);
        out
    }
}

/// Accumulates bytes from a stream and yields complete frames.
#[derive(Debug)]
pub struct FrameDecoder {
    buf: Vec<u8>,
    max_payload: usize,
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self::with_max_payload(DEFAULT_MAX_PAYLOAD)
    }

    pub fn with_max_payload(max_payload: usize) -> Self {
        Self {
            buf: Vec::new(),
            max_payload,
        }
    }

    /// Adds bytes read from the stream.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Bytes received but not yet returned as part of a frame.
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    /// The next complete frame, or `None` if more bytes are needed.
    ///
    /// After an error the stream is out of sync and the connection should be dropped.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, Error> {
        if self.buf.len() < HEADER_LEN {
            return Ok(None);
        }
        let mut hb = [0u8; HEADER_LEN];
        hb.copy_from_slice(&self.buf[..HEADER_LEN]);
        let header = Header::decode(&hb)?;
        let size = header.size as usize;
        if size > self.max_payload {
            return Err(Error::TooLarge {
                size,
                max: self.max_payload,
            });
        }
        if self.buf.len() < HEADER_LEN + size {
            return Ok(None);
        }
        let payload = self.buf[HEADER_LEN..HEADER_LEN + size].to_vec();
        self.buf.drain(..HEADER_LEN + size);
        Ok(Some(Frame { header, payload }))
    }
}
