//! Sans-IO encoder and decoder for the OpenRGB SDK network protocol, version 6.
//!
//! Written from OpenRGB's published SDK documentation (`Documentation/OpenRGBSDK.md` and
//! `Documentation/RGBControllerAPI.md`), not from OpenRGB's source. Where the
//! documentation is silent, behaviour was settled by observing a real server; see
//! `docs/protocol-notes.md` in the PromitRGB repository.
//!
//! This crate does no I/O. [`FrameDecoder`] turns received bytes into [`Frame`]s;
//! [`ClientPacket`] and [`ServerPacket`] convert frames to and from typed packets.

mod flags;
mod frame;
mod ids;
mod info;
mod model;
mod packet;
pub mod wire;

pub use flags::{ClientFlags, ControllerFlags, ModeFlags, SegmentFlags, ServerFlags, ZoneFlags};
pub use frame::{DEFAULT_MAX_PAYLOAD, Frame, FrameDecoder, HEADER_LEN, Header, MAGIC};
pub use ids::{AckStatus, PacketId};
pub use info::{HidDeviceInfo, LogEntry, Plugin, UsbDeviceInfo, UsbSerialPortInfo};
pub use model::{
    Color, ColorMode, Controller, DeviceType, Direction, Led, MatrixMap, Mode, Segment,
    UpdateReason, Zone, ZoneType,
};
pub use packet::{ClientPacket, ControllerUpdate, PROTOCOL_VERSION, ServerPacket};

/// The default SDK server port ("ORGB" on a phone keypad).
pub const DEFAULT_PORT: u16 = 6742;

/// Decode errors. Encoding can't fail except by exceeding protocol limits, which panics.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("bad magic {0:?}, expected \"ORGB\"")]
    BadMagic([u8; 4]),
    #[error("payload of {size} bytes exceeds the {max}-byte limit")]
    TooLarge { size: usize, max: usize },
    #[error("truncated at byte {at}: needed {needed}, {available} left")]
    Truncated {
        at: usize,
        needed: usize,
        available: usize,
    },
    #[error("{count} unexpected trailing bytes at byte {at}")]
    TrailingBytes { at: usize, count: usize },
    #[error("data_size at byte {at} says {declared}, but {actual} bytes follow it")]
    BadDataSize {
        at: usize,
        declared: usize,
        actual: usize,
    },
    #[error("invalid data at byte {at}: {what}")]
    Invalid { at: usize, what: &'static str },
    #[error("in {packet:?}: {source}")]
    InPacket {
        packet: PacketId,
        #[source]
        source: Box<Error>,
    },
}

impl Error {
    fn in_packet(self, packet: PacketId) -> Self {
        Error::InPacket {
            packet,
            source: Box::new(self),
        }
    }
}
