//! Little-endian primitive readers and writers shared by every packet.
//!
//! All multi-byte integers in the protocol are little-endian. Strings are sent as a
//! `u16` length that counts a trailing NUL, followed by the bytes and the NUL.

use crate::Error;

/// Reads protocol primitives from a byte slice, tracking the position for error messages.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    /// Bytes not yet consumed.
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        if self.remaining() < n {
            return Err(Error::Truncated {
                at: self.pos,
                needed: n,
                available: self.remaining(),
            });
        }
        let out = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(out)
    }

    /// Everything that's left.
    pub fn rest(&mut self) -> &'a [u8] {
        let out = &self.buf[self.pos..];
        self.pos = self.buf.len();
        out
    }

    pub fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }

    pub fn bool(&mut self) -> Result<bool, Error> {
        Ok(self.u8()? != 0)
    }

    pub fn u16(&mut self) -> Result<u16, Error> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn u32(&mut self) -> Result<u32, Error> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn i32(&mut self) -> Result<i32, Error> {
        Ok(self.u32()? as i32)
    }

    /// A string whose `u16` length prefix counts the trailing NUL.
    pub fn string16(&mut self) -> Result<String, Error> {
        let len = self.u16()? as usize;
        self.string_bytes(len)
    }

    /// A string whose `u32` length prefix counts the trailing NUL.
    pub fn string32(&mut self) -> Result<String, Error> {
        let len = self.u32()? as usize;
        self.string_bytes(len)
    }

    /// `len` bytes holding a NUL-terminated string. Everything from the first NUL on is
    /// dropped; invalid UTF-8 is replaced rather than rejected, since device strings come
    /// from hardware and drivers we don't control.
    pub fn string_bytes(&mut self, len: usize) -> Result<String, Error> {
        let bytes = self.take(len)?;
        Ok(cstr_to_string(bytes))
    }

    /// A NUL-terminated string that fills the rest of the payload.
    pub fn string_rest(&mut self) -> String {
        cstr_to_string(self.rest())
    }

    /// Fails if anything is left over: packets must be consumed exactly.
    pub fn finish(&self) -> Result<(), Error> {
        if self.remaining() != 0 {
            return Err(Error::TrailingBytes {
                at: self.pos,
                count: self.remaining(),
            });
        }
        Ok(())
    }
}

fn cstr_to_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Writes protocol primitives into a growable buffer.
#[derive(Debug, Default, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn bytes(&mut self, b: &[u8]) {
        self.buf.extend_from_slice(b);
    }

    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.u8(v as u8);
    }

    pub fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn i32(&mut self, v: i32) {
        self.bytes(&v.to_le_bytes());
    }

    /// Length (`u16`, counting the NUL), bytes, NUL.
    pub fn string16(&mut self, s: &str) {
        let len = s.len() + 1;
        assert!(
            len <= u16::MAX as usize,
            "string too long for a u16 length prefix"
        );
        self.u16(len as u16);
        self.bytes(s.as_bytes());
        self.u8(0);
    }

    /// Length (`u32`, counting the NUL), bytes, NUL.
    pub fn string32(&mut self, s: &str) {
        self.u32((s.len() + 1) as u32);
        self.bytes(s.as_bytes());
        self.u8(0);
    }

    /// Bytes then NUL, with no length prefix (the packet size carries the length).
    pub fn cstr(&mut self, s: &str) {
        self.bytes(s.as_bytes());
        self.u8(0);
    }

    /// Reserves a `u32` to be filled in by [`Writer::finish_size`].
    pub fn begin_size(&mut self) -> usize {
        let at = self.buf.len();
        self.u32(0);
        at
    }

    /// Fills the `u32` reserved at `at` with the number of bytes written since then,
    /// including the size field itself (see `docs/protocol-notes.md`, "data_size").
    pub fn finish_size(&mut self, at: usize) {
        let size = (self.buf.len() - at) as u32;
        self.buf[at..at + 4].copy_from_slice(&size.to_le_bytes());
    }

    /// Writes a `u16` count, failing loudly if the collection is too big for the protocol.
    pub fn count16(&mut self, n: usize) {
        assert!(
            n <= u16::MAX as usize,
            "collection too large for a u16 count"
        );
        self.u16(n as u16);
    }
}

/// Reads a `data_size` field and checks it against the bytes actually present.
///
/// The SDK doc describes `data_size` as the "size of all data in packet" without saying
/// whether it counts its own four bytes. We accept both readings and report which one the
/// server used, so captures can settle the question (see `docs/protocol-notes.md`).
pub fn read_data_size(r: &mut Reader<'_>) -> Result<DataSize, Error> {
    let after_field = r.remaining().saturating_sub(4);
    let at = r.position();
    let declared = r.u32()? as usize;
    if declared == after_field + 4 {
        Ok(DataSize::IncludesField)
    } else if declared == after_field {
        Ok(DataSize::ExcludesField)
    } else {
        Err(Error::BadDataSize {
            at,
            declared,
            actual: after_field,
        })
    }
}

/// Which convention a received `data_size` field followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSize {
    IncludesField,
    ExcludesField,
}
